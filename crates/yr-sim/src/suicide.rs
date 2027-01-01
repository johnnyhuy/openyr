//! Suicide weapons (`Suicide=yes`) and target discipline (`CanPassiveAquire=no`,
//! `CanRetaliate=no`) for new matches only. Older saves omit this table and keep
//! their earlier behaviour, bytes and state hashes.
use crate::{
    blast::{self, Profile, MAX_RADIUS, SCALE},
    combat::{self, types, SECONDARY},
    hash::Hasher,
    save::{require, SaveError},
    veterancy::Rank,
    Fix, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::Rules;

/// High bit marks an elite weapon slot override (`ElitePrimary`, `EliteSecondary`, `EliteWeaponN`).
const ELITE_SLOT: u8 = 128;

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlastShape {
    pub(crate) radius: i64,
    pub(crate) edge: i64,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub(crate) affects_allies: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SuicideSlot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) blast: Option<BlastShape>,
}

impl SuicideSlot {
    fn load(rules: &Rules, name: &str) -> Self {
        let blast = rules
            .weapons
            .get(name)
            .and_then(|w| w.impact_warhead())
            .and_then(|id| rules.warheads.get(id))
            .and_then(|wh| {
                let radius = wh.cell_spread?.to_leptons();
                (1..=MAX_RADIUS).contains(&radius).then(|| BlastShape {
                    radius,
                    edge: wh
                        .percent_at_max
                        .unwrap_or_default()
                        .units()
                        .clamp(0, SCALE),
                    affects_allies: wh.affects_allies.unwrap_or(true),
                })
            });
        Self { blast }
    }

    pub(crate) fn profile(self, weapon: WeaponSpec, owner: u8) -> Option<(Profile, Option<u8>)> {
        let shape = self.blast?;
        let profile = Profile::from_weapon(weapon, shape.radius, shape.edge);
        let skip_owner = (!shape.affects_allies).then_some(owner);
        Some((profile, skip_owner))
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Suicides {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    weapons: BTreeMap<u16, BTreeMap<u8, SuicideSlot>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    no_passive_acquire: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    no_retaliate: BTreeSet<u16>,
}

impl Suicides {
    pub(crate) fn empty(&self) -> bool {
        self.weapons.is_empty()
            && self.no_passive_acquire.is_empty()
            && self.no_retaliate.is_empty()
    }

    pub(crate) fn load(kinds: &[String], rules: &Rules) -> Self {
        let mut out = Self::default();
        for (kind, t) in types(kinds, rules) {
            if t.can_passive_acquire == Some(false) {
                out.no_passive_acquire.insert(kind);
            }
            if t.can_retaliate == Some(false) {
                out.no_retaliate.insert(kind);
            }
            let mut slots = BTreeMap::new();
            for (slot, name) in combat::slots(t) {
                if rules
                    .weapons
                    .get(name)
                    .is_some_and(|w| w.suicide == Some(true))
                {
                    slots.insert(slot, SuicideSlot::load(rules, name));
                }
            }
            if let Some(et) = crate::elite::elite_type(rules, t) {
                for (slot, name) in combat::slots(&et) {
                    if rules
                        .weapons
                        .get(name)
                        .is_some_and(|w| w.suicide == Some(true))
                    {
                        slots.insert(slot | ELITE_SLOT, SuicideSlot::load(rules, name));
                    }
                }
            }
            if !slots.is_empty() {
                out.weapons.insert(kind, slots);
            }
        }
        out
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"SUICID01"));
        h.write_u64(self.weapons.len() as u64);
        for (&kind, slots) in &self.weapons {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for (&slot, spec) in slots {
                h.write_u64(slot.into());
                match spec.blast {
                    Some(b) => {
                        h.write_u64(1);
                        h.write_i64(b.radius);
                        h.write_i64(b.edge);
                        h.write_u64(u64::from(b.affects_allies));
                    }
                    None => h.write_u64(0),
                }
            }
        }
        h.write_u64(self.no_passive_acquire.len() as u64);
        for &kind in &self.no_passive_acquire {
            h.write_u64(kind.into());
        }
        h.write_u64(self.no_retaliate.len() as u64);
        for &kind in &self.no_retaliate {
            h.write_u64(kind.into());
        }
    }

    pub(crate) fn validate(&self, legacy: bool) -> Result<(), SaveError> {
        require(self.empty() || !legacy, "invalid suicide rules")?;
        for slots in self.weapons.values() {
            require(!slots.is_empty(), "empty suicide weapon slots")?;
            for (&slot, spec) in slots {
                let base = slot & !ELITE_SLOT;
                require(base <= SECONDARY, "invalid suicide weapon slot")?;
                if let Some(b) = spec.blast {
                    require(
                        (1..=MAX_RADIUS).contains(&b.radius) && (0..=SCALE).contains(&b.edge),
                        "invalid suicide blast",
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl Sim {
    /// New matches only. Older saves omit this table.
    pub fn configure_suicides(&mut self, kinds: &[String], rules: &Rules) {
        self.suicides = Suicides::load(kinds, rules);
    }

    pub fn has_suicide_rules(&self) -> bool {
        !self.suicides.empty()
    }

    pub(crate) fn suicide_slot(
        &self,
        u: &Unit,
        mode: Option<u8>,
        secondary: bool,
    ) -> Option<SuicideSlot> {
        if self.suicides.empty() {
            return None;
        }
        let slot = combat::slot(mode, secondary);
        let elite = self.rank(u) == Rank::Elite && self.elites.has_weapon(u.kind, slot);
        let key = if elite { slot | ELITE_SLOT } else { slot };
        self.suicides.weapons.get(&u.kind)?.get(&key).copied()
    }

    /// Whether this unit's currently armed weapon destroys it when fired.
    pub fn has_suicide_weapon(&self, u: &Unit) -> bool {
        let Some((mode, w)) = self.armament(u) else {
            return false;
        };
        w.hurts() && self.suicide_slot(u, mode, u.stance.is_some()).is_some()
    }

    /// Whether this unit may acquire targets on its own (idle or attack-move).
    pub(crate) fn can_passive_acquire(&self, u: &Unit) -> bool {
        if self.suicides.empty() {
            return true;
        }
        !self.suicides.no_passive_acquire.contains(&u.kind) && !self.has_suicide_weapon(u)
    }

    /// Whether a ground point can be targeted by a force-fire order on this unit.
    pub fn can_attack_ground(&self, u: &Unit, pos: (Fix, Fix)) -> bool {
        if self.suicides.empty() || u.hp <= 0 || self.is_repair_carrier(u.id) {
            return false;
        }
        if let Some(grid) = &self.terrain {
            let (Ok(cx), Ok(cy)) = (
                u16::try_from(pos.0.to_int_floor()),
                u16::try_from(pos.1.to_int_floor()),
            ) else {
                return false;
            };
            if grid.cell(cx, cy).is_none() {
                return false;
            }
        }
        let Some((mode, w)) = self.armament(u).filter(|(_, w)| w.hurts()) else {
            return false;
        };
        let Some(reach) = self.targeting(u, mode, &w)(pos, false) else {
            return false;
        };
        self.suicide_slot(u, reach.mode, reach.secondary).is_some()
            && !reach.too_close
            && (u.stance.is_none() || reach.in_range)
    }

    /// Measure range to a building's edge for short-range suicide weapons so
    /// 1-cell and 1.5-cell bombers can detonate against multi-cell structures.
    pub(crate) fn suicide_building_reach(
        &self,
        u: &Unit,
        mode: Option<u8>,
        w: &WeaponSpec,
        target: u32,
    ) -> Option<(Fix, Fix, bool)> {
        if self.suicide_slot(u, mode, u.stance.is_some()).is_none() {
            return None;
        }
        let b = self
            .buildings
            .binary_search_by_key(&target, |b| b.id)
            .ok()
            .map(|i| &self.buildings[i])?;
        let (dx, dy) = crate::overpower::edge_distance(u, b);
        let in_range = crate::weapon_reaches(dx, dy, w.range, self.rng.is_legacy());
        let (ax, ay) = blast::nearest_cell(b, (u.x, u.y));
        Some((ax, ay, in_range))
    }

    /// Target reach and armed weapon for an active `attack_ground` order.
    pub(crate) fn suicide_ground_reach(
        &self,
        u: &Unit,
        pos: (Fix, Fix),
    ) -> Option<(Option<u8>, bool, WeaponSpec, SuicideSlot, bool)> {
        let (mode, w) = self.armament(u).filter(|(_, w)| w.hurts())?;
        let reach = self.targeting(u, mode, &w)(pos, false)?;
        let slot = self.suicide_slot(u, reach.mode, reach.secondary)?;
        Some((
            reach.mode,
            reach.secondary,
            *reach.weapon,
            slot,
            reach.in_range,
        ))
    }
}

#[cfg(test)]
mod tests;
