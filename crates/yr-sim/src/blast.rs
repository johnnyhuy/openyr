//! Ground damage from a travelling round. The saved firing slot survives
//! the loss of the shooter and never depends on a presentation identifier.
use crate::{
    combat::{slot, ARMOR_COUNT, PRIMARY, SECONDARY},
    hash::Hasher,
    save::{require, SaveError, MAX_PROJECTILE_DAMAGE},
    terrain::Loco,
    Building, Fix, ShotOrigin, Sim, WeaponSpec, LEPTONS_PER_CELL,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules};

const OCCUPANT: u8 = 66;
const MAX_RADIUS: i64 = 256 * LEPTONS_PER_CELL as i64;
const SCALE: i64 = Decimal::ONE.units();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Key(u16, u8);

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Blasts(BTreeMap<u16, BTreeMap<u8, Profile>>);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    radius: i64,
    edge: i64,
    damage: [i64; ARMOR_COUNT],
}

impl Profile {
    fn load(rules: &Rules, name: &str, occupant: Option<WeaponSpec>) -> Option<Self> {
        let weapon = rules.weapons.get(name)?;
        let wh = rules.warheads.get(weapon.impact_warhead()?)?;
        let radius = wh.cell_spread?.to_leptons();
        if !(1..=MAX_RADIUS).contains(&radius) {
            return None;
        }
        let w = occupant.or_else(|| WeaponSpec::from_rules(rules, name))?;
        if w.damage <= 0 || w.projectile_speed <= Fix::ZERO {
            return None;
        }
        Some(Self {
            radius,
            edge: wh
                .percent_at_max
                .unwrap_or_default()
                .units()
                .clamp(0, SCALE),
            damage: std::array::from_fn(|i| w.damage_against(i as u8)),
        })
    }

    /// Test the exact circle before rounding distance to whole leptons.
    fn damage_at(&self, centre: (Fix, Fix), pos: (Fix, Fix), armor: u8) -> i64 {
        let Some(&damage) = self.damage.get(usize::from(armor)) else {
            return 0;
        };
        let delta = |a: Fix, b: Fix| (i64::from(a.raw()) - i64::from(b.raw())).abs();
        let dx = delta(centre.0, pos.0);
        let dy = delta(centre.1, pos.1);
        if damage <= 0 || dx > self.radius || dy > self.radius {
            return 0;
        }
        let square = dx * dx + dy * dy;
        if square > self.radius * self.radius {
            return 0;
        }
        let full = self.radius * SCALE;
        let strength = full - square.isqrt() * (SCALE - self.edge);
        (i128::from(damage) * i128::from(strength) / i128::from(full)) as i64
    }
}

// Adjacent buildings take one hit at the nearest occupied cell centre.
fn nearest_cell(building: &Building, centre: (Fix, Fix)) -> (Fix, Fix) {
    let axis = |v: Fix, start: u16, size: u16| {
        let low = i32::from(start);
        let high = low + i32::from(size.saturating_sub(1));
        Fix::from_int(v.to_int_floor().clamp(low, high)) + Fix::from_raw(LEPTONS_PER_CELL / 2)
    };
    (
        axis(centre.0, building.cell.0, building.size.0),
        axis(centre.1, building.cell.1, building.size.1),
    )
}

impl Sim {
    /// Configure once after the garrison profiles. Old saves without this
    /// table keep direct damage on both live and future shots.
    pub fn configure_blasts(&mut self, kinds: &[String], rules: &Rules) {
        let mut table = BTreeMap::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            let mut slots = BTreeMap::new();
            for (index, name) in [(PRIMARY, &t.primary), (SECONDARY, &t.secondary)]
                .into_iter()
                .filter_map(|(index, id)| Some((index, id.as_ref()?)))
                .chain(
                    t.weapons
                        .iter()
                        .filter(|(n, _)| **n < PRIMARY)
                        .map(|(&n, id)| (n, id)),
                )
            {
                if let Some(p) = Profile::load(rules, name, None) {
                    slots.insert(index, p);
                }
            }
            if let Some(w) = self
                .garrison_fire_rules()
                .and_then(|r| r.occupant_weapon(kind))
            {
                if let Some(p) = t
                    .occupy_weapon
                    .as_ref()
                    .or(t.primary.as_ref())
                    .and_then(|id| Profile::load(rules, id, Some(w)))
                {
                    slots.insert(OCCUPANT, p);
                }
            }
            if !slots.is_empty() {
                table.insert(kind, slots);
            }
        }
        self.blasts = Blasts(table);
    }

    pub(crate) fn apply_blast(
        &mut self,
        key: Key,
        target: u32,
        centre: (Fix, Fix),
        origin: Option<ShotOrigin>,
    ) {
        let Some(&profile) = self.blasts.get(key) else {
            return;
        };
        if self
            .units
            .iter()
            .any(|u| u.id == target && u.loco == Loco::Fly)
        {
            return;
        }
        for u in &mut self.units {
            if u.id != target && u.hp > 0 && u.loco != Loco::Fly {
                let damage = profile.damage_at(centre, (u.x, u.y), u.armor);
                Self::hit_unit(&mut self.events, u, damage, origin);
            }
        }
        for b in &mut self.buildings {
            if b.id != target && b.hp > 0 {
                let damage = profile.damage_at(centre, nearest_cell(b, centre), b.armor);
                Self::hit_building(&mut self.events, b, damage, origin);
            }
        }
    }
}

impl Blasts {
    fn get(&self, Key(kind, slot): Key) -> Option<&Profile> {
        self.0.get(&kind)?.get(&slot)
    }

    pub(crate) fn key(
        &self,
        kind: u16,
        mode: Option<u8>,
        secondary: bool,
        weapon: WeaponSpec,
    ) -> Option<Key> {
        let key = Key(kind, slot(mode, secondary));
        // Custom spawn commands may supply a different weapon from the type.
        let profile = self.get(key)?;
        profile
            .damage
            .iter()
            .enumerate()
            .all(|(i, &d)| weapon.damage_against(i as u8) == d)
            .then_some(key)
    }

    pub(crate) fn occupant(&self, kind: u16) -> Option<Key> {
        let key = Key(kind, OCCUPANT);
        self.get(key).map(|_| key)
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        require(
            self.0.values().all(|slots| {
                !slots.is_empty()
                    && slots.iter().all(|(&slot, p)| {
                        slot <= OCCUPANT
                            && (1..=MAX_RADIUS).contains(&p.radius)
                            && (0..=SCALE).contains(&p.edge)
                            && p.damage.iter().all(|n| {
                                (-MAX_PROJECTILE_DAMAGE..=MAX_PROJECTILE_DAMAGE).contains(n)
                            })
                    })
            }),
            "invalid projectile blast profile",
        )
    }

    pub(crate) fn validate_flight(&self, p: &crate::Projectile) -> Result<(), SaveError> {
        require(
            p.blast.is_none_or(|key| {
                p.speed > Fix::ZERO
                    && self
                        .get(key)
                        .is_some_and(|profile| profile.damage.contains(&p.damage))
            }),
            "invalid projectile blast slot",
        )
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"BLAST001"));
        h.write_u64(self.0.len() as u64);
        for (&kind, slots) in &self.0 {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for (&index, p) in slots {
                h.write_u64(index.into());
                h.write_i64(p.radius);
                h.write_i64(p.edge);
                for n in p.damage {
                    h.write_i64(n);
                }
            }
        }
    }
}

impl Key {
    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"BLASTKEY"));
        h.write_u64(self.0.into());
        h.write_u64(self.1.into());
    }
}

#[cfg(test)]
mod tests;
