//! Area damage from travelling rounds and instant flak. The slot survives
//! the loss of the shooter and never depends on a presentation identifier.
use crate::{
    combat::{instant_fire, slot, types, InstantFire, Types, ARMOR_COUNT, OCCUPANT},
    hash::Hasher,
    save::{require, SaveError, MAX_PROJECTILE_DAMAGE},
    veterancy::Veterancy,
    Blow, Building, Fix, ShotOrigin, Sim, Unit, WeaponSpec, LEPTONS_PER_CELL,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Armor, Decimal, Rules};

pub(crate) const MAX_RADIUS: i64 = 256 * LEPTONS_PER_CELL as i64;
pub(crate) const SCALE: i64 = Decimal::ONE.units();
/// Marks the profile a rank with `FIREPOWER` fires from the same slot. A key
/// with it keeps that damage after the shooter is promoted or lost.
const BOOSTED: u8 = 128;
/// Marks a key into the profiles of the weapons an elite fires.
const ELITE: u16 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Key(u16, u16);

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Blasts(BTreeMap<u16, BTreeMap<u8, Profile>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    airburst: bool,
    radius: i64,
    edge: i64,
    damage: [i64; ARMOR_COUNT],
}

impl Profile {
    fn load(rules: &Rules, name: &str, w: WeaponSpec, elite: bool) -> Option<Self> {
        let weapon = rules.weapons.get(name)?;
        let wh = rules.warheads.get(weapon.impact_warhead_for(elite)?)?;
        let radius = wh.cell_spread?.to_leptons();
        if !(1..=MAX_RADIUS).contains(&radius) {
            return None;
        }
        let airburst = w.projectile_speed == Fix::ZERO;
        if w.damage <= 0 || (airburst && instant_fire(rules, weapon) != Some(InstantFire::Flak)) {
            return None;
        }
        Some(Self {
            airburst,
            radius,
            edge: wh
                .percent_at_max
                .unwrap_or_default()
                .units()
                .clamp(0, SCALE),
            damage: std::array::from_fn(|i| w.damage_against(i as u8)),
        })
    }

    /// Death weapons often omit Range and fire an invisible ground burst.
    /// Damage still uses the same falloff as a travelling round.
    pub(crate) fn load_death(rules: &Rules, name: &str, modifier: Decimal) -> Option<Self> {
        let weapon = rules.weapons.get(name)?;
        let damage = weapon.damage.filter(|&v| v > 0)?;
        Self::load_blast(rules, weapon.impact_warhead()?, modifier.mul_int(damage))
    }

    /// An area explosion of `damage` through that warhead.
    pub(crate) fn load_blast(rules: &Rules, warhead: &str, damage: i64) -> Option<Self> {
        let wh = rules.warheads.get(warhead)?;
        let radius = wh.cell_spread?.to_leptons();
        if !(1..=MAX_RADIUS).contains(&radius) {
            return None;
        }
        if damage <= 0 {
            return None;
        }
        Some(Self {
            airburst: false,
            radius,
            edge: wh
                .percent_at_max
                .unwrap_or_default()
                .units()
                .clamp(0, SCALE),
            // Saves reject anything outside this range.
            damage: std::array::from_fn(|i| {
                let damage = wh.verse(Armor::ALL[i]).mul_int(damage);
                damage.clamp(-MAX_PROJECTILE_DAMAGE, MAX_PROJECTILE_DAMAGE)
            }),
        })
    }

    pub(crate) fn from_weapon(w: WeaponSpec, radius: i64, edge: i64) -> Self {
        Self {
            airburst: false,
            radius,
            edge: edge.clamp(0, SCALE),
            damage: std::array::from_fn(|i| {
                w.damage_against(i as u8)
                    .clamp(-MAX_PROJECTILE_DAMAGE, MAX_PROJECTILE_DAMAGE)
            }),
        }
    }

    pub(crate) fn scaled(mut self, multiplier: Decimal) -> Self {
        if multiplier != Decimal::ONE {
            for d in &mut self.damage {
                *d = multiplier
                    .mul_int(*d)
                    .clamp(-MAX_PROJECTILE_DAMAGE, MAX_PROJECTILE_DAMAGE);
            }
        }
        self
    }

    pub(crate) fn valid(&self) -> bool {
        (1..=MAX_RADIUS).contains(&self.radius)
            && (0..=SCALE).contains(&self.edge)
            && self
                .damage
                .iter()
                .all(|n| (-MAX_PROJECTILE_DAMAGE..=MAX_PROJECTILE_DAMAGE).contains(n))
    }

    pub(crate) fn hash_into(&self, h: &mut Hasher) {
        if self.airburst {
            h.write_u64(u64::from_be_bytes(*b"AIRBURST"));
        }
        h.write_i64(self.radius);
        h.write_i64(self.edge);
        for n in self.damage {
            h.write_i64(n);
        }
    }

    /// A blast that nobody fired keeps no strength of its own, and some
    /// armour always takes all of it.
    pub(crate) fn blow(&self, damage: i64, origin: Option<ShotOrigin>) -> Blow {
        Blow {
            damage,
            strength: origin.map_or_else(
                || self.damage.into_iter().max().unwrap_or_default(),
                |o| o.damage,
            ),
            origin,
        }
    }

    /// Test the exact circle before rounding distance to whole leptons.
    pub(crate) fn damage_at(&self, centre: (Fix, Fix), pos: (Fix, Fix), armor: u8) -> i64 {
        let damage = self.damage.get(usize::from(armor)).copied();
        damage.and_then(|d| self.share(d, centre, pos)).unwrap_or(0)
    }

    /// What is left of `damage` at `pos`, or nothing outside the blast.
    pub(crate) fn share(&self, damage: i64, centre: (Fix, Fix), pos: (Fix, Fix)) -> Option<i64> {
        let delta = |a: Fix, b: Fix| (i64::from(a.raw()) - i64::from(b.raw())).abs();
        let dx = delta(centre.0, pos.0);
        let dy = delta(centre.1, pos.1);
        if damage <= 0 || dx > self.radius || dy > self.radius {
            return None;
        }
        let square = dx * dx + dy * dy;
        if square > self.radius * self.radius {
            return None;
        }
        let full = self.radius * SCALE;
        let strength = full - square.isqrt() * (SCALE - self.edge);
        Some((i128::from(damage) * i128::from(strength) / i128::from(full)) as i64)
    }
}

// Adjacent buildings take one hit at the nearest occupied cell centre.
pub(crate) fn nearest_cell(building: &Building, centre: (Fix, Fix)) -> (Fix, Fix) {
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
        let windows = self.garrison_fire_rules();
        let occupant = |kind| windows?.occupant_weapon(kind);
        self.blasts = Blasts::load(
            &types(kinds, rules),
            rules,
            &self.veterancy,
            occupant,
            false,
        );
    }

    fn blast_profile(&self, key: Key) -> Option<&Profile> {
        if key.elite() {
            self.elites.tables.blasts.get(Key(key.0, key.1 & !ELITE))
        } else {
            self.blasts.get(key)
        }
    }

    pub(crate) fn validate_blast(&self, p: &crate::Projectile) -> Result<(), SaveError> {
        let (base, crated) = p.boost.parts();
        let boost_ok = match base {
            crate::ShotBoost::OpenTopped => !self.open_topped.empty(),
            crate::ShotBoost::Bunker => !self.bunkers.empty(),
            _ => true,
        };
        require(
            boost_ok && (!crated || self.drops_crates()),
            "invalid projectile boost",
        )?;
        require(
            !p.penetrates_bunker || !self.bunkers.empty(),
            "invalid bunker penetration",
        )?;
        require(
            p.blast.is_none_or(|key| {
                p.speed > Fix::ZERO
                    && self.blast_profile(key).is_some_and(|profile| {
                        !profile.airburst
                            && (p.ground.is_some()
                                || if p.boost == crate::ShotBoost::None {
                                    profile.damage.contains(&p.damage)
                                } else {
                                    profile.damage.iter().any(|&d| {
                                        (d > 0 && p.damage > 0) || (d == 0 && p.damage == 0)
                                    })
                                })
                    })
                    && (!key.elite() || self.fired_by_elite(p.owner))
            }),
            "invalid projectile blast slot",
        )
    }

    pub(crate) fn apply_blast_boosted(
        &mut self,
        key: Key,
        target: u32,
        centre: (Fix, Fix),
        origin: Option<ShotOrigin>,
        boost: crate::ShotBoost,
        penetrates_bunker: bool,
    ) {
        let Some(&profile) = self.blast_profile(key) else {
            return;
        };
        let (base, crated) = boost.parts();
        let profile = match base {
            crate::ShotBoost::OpenTopped => profile.scaled(self.open_topped.damage_factor()),
            crate::ShotBoost::Bunker => profile.scaled(self.bunkers.damage_factor()),
            _ => profile,
        };
        let profile = if crated {
            profile.scaled(self.crates.firepower())
        } else {
            profile
        };
        self.apply_profile_bunker(
            profile,
            target,
            centre,
            origin,
            penetrates_bunker,
            |_, _| false,
        );
    }

    pub(crate) fn apply_profile(
        &mut self,
        profile: Profile,
        target: u32,
        centre: (Fix, Fix),
        origin: Option<ShotOrigin>,
    ) {
        self.apply_profile_bunker(profile, target, centre, origin, false, |_, _| false);
    }

    pub(crate) fn apply_profile_filtered(
        &mut self,
        profile: Profile,
        target: u32,
        centre: (Fix, Fix),
        origin: Option<ShotOrigin>,
        spares: impl Fn(u16, u8) -> bool,
    ) {
        self.apply_profile_bunker(profile, target, centre, origin, false, spares);
    }

    fn apply_profile_bunker(
        &mut self,
        profile: Profile,
        target: u32,
        centre: (Fix, Fix),
        origin: Option<ShotOrigin>,
        penetrates_bunker: bool,
        spares: impl Fn(u16, u8) -> bool,
    ) {
        let air = self.ground_unit(target).is_some_and(Unit::is_airborne);
        if air != profile.airburst {
            return;
        }
        let has_bunkers = !self.bunkers.inside.is_empty();
        let hurts = |armor: u8| profile.damage_at(centre, centre, armor) > 0;
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.id != target
                && u.hp > 0
                && u.is_airborne() == air
                && !spares(u.kind, u.owner)
                && !self.powers.as_ref().is_some_and(|p| p.covers(u.id))
                && (!has_bunkers
                    || self
                        .bunker_armor(u.id)
                        .is_none_or(|armor| penetrates_bunker && hurts(armor)))
            {
                let damage = profile.damage_at(centre, (u.x, u.y), u.armor);
                self.hit_nth(i, profile.blow(damage, origin));
            }
        }
        if air {
            return;
        }
        let covered = |id| self.powers.as_ref().is_some_and(|p| p.covers(id));
        let shield = &self.force_shield;
        let bunkers = &self.bunkers.inside;
        for b in &mut self.buildings {
            if b.id != target
                && b.hp > 0
                && !shield.blocks(b.id)
                && !spares(b.kind, b.owner)
                && !covered(b.id)
                && !(has_bunkers && penetrates_bunker && bunkers.contains_key(&b.id))
            {
                let damage = profile.damage_at(centre, nearest_cell(b, centre), b.armor);
                self.radiation
                    .hit_building(&mut self.events, b, damage, origin);
            }
        }
        if let Some(origin) = origin {
            if let Some(hit) = self.walls.weapon_hit(origin.weapon) {
                self.blast_walls(profile, centre, hit, origin.damage);
            }
        }
    }
}

impl Blasts {
    pub(crate) fn load(
        types: &Types<'_>,
        rules: &Rules,
        ranks: &Veterancy,
        occupant: impl Fn(u16) -> Option<WeaponSpec>,
        elite: bool,
    ) -> Self {
        let mut table = BTreeMap::new();
        for &(kind, t) in types {
            let mut slots = BTreeMap::new();
            let add = |slots: &mut BTreeMap<_, _>, name: &str, slot, w| {
                let boosted = ranks.boosted(kind, w);
                for (slot, w) in [(slot, Some(w)), (slot | BOOSTED, boosted)] {
                    if let Some(p) = w.and_then(|w| Profile::load(rules, name, w, elite)) {
                        slots.insert(slot, p);
                    }
                }
            };
            for (index, name) in crate::combat::slots(t) {
                if let Some(w) = WeaponSpec::from_rules_for(rules, name, elite) {
                    add(&mut slots, name, index, w);
                }
            }
            if let Some(w) = occupant(kind) {
                if let Some(id) = t.occupy_weapon.as_ref().or(t.primary.as_ref()) {
                    add(&mut slots, id, OCCUPANT, w);
                }
            }
            if !slots.is_empty() {
                table.insert(kind, slots);
            }
        }
        Self(table)
    }

    fn get(&self, Key(kind, slot): Key) -> Option<&Profile> {
        self.0.get(&kind)?.get(&u8::try_from(slot).ok()?)
    }

    pub(crate) fn kinds(&self) -> impl Iterator<Item = &u16> {
        self.0.keys()
    }

    pub(crate) fn key(
        &self,
        kind: u16,
        mode: Option<u8>,
        secondary: bool,
        weapon: WeaponSpec,
    ) -> Option<Key> {
        self.matching(kind, slot(mode, secondary), weapon)
    }

    pub(crate) fn occupant(&self, kind: u16, weapon: WeaponSpec) -> Option<Key> {
        self.matching(kind, OCCUPANT, weapon)
    }

    /// The profile with this weapon's damage, from a rank or from the type.
    fn matching(&self, kind: u16, slot: u8, weapon: WeaponSpec) -> Option<Key> {
        [slot, slot | BOOSTED]
            .map(|slot| Key(kind, slot.into()))
            .into_iter()
            .find(|&key| self.fits(key, weapon))
    }

    /// Custom spawn commands may supply a different weapon from the type.
    fn fits(&self, key: Key, weapon: WeaponSpec) -> bool {
        self.get(key).is_some_and(|profile| {
            profile.airburst == (weapon.projectile_speed == Fix::ZERO)
                && (profile.damage.iter().enumerate())
                    .all(|(i, &d)| weapon.damage_against(i as u8) == d)
        })
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each profile of a kind that can gain `FIREPOWER` has a ranked one
    /// beside it that differs only in damage. No other kind has any.
    pub(crate) fn validate(&self, ranks: &Veterancy) -> Result<(), SaveError> {
        require(
            self.0.iter().all(|(&kind, slots)| {
                let boosts = ranks.boosts(kind);
                !slots.is_empty()
                    && slots.iter().all(|(&slot, p)| {
                        let paired = match slots.get(&(slot ^ BOOSTED)) {
                            Some(other) => {
                                boosts
                                    && (other.airburst, other.radius, other.edge)
                                        == (p.airburst, p.radius, p.edge)
                            }
                            None => !boosts && slot & BOOSTED == 0,
                        };
                        paired
                            && slot & !BOOSTED <= OCCUPANT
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
                if p.airburst {
                    h.write_u64(u64::from_be_bytes(*b"AIRBURST"));
                }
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
    pub(crate) fn for_elite(self) -> Self {
        Self(self.0, self.1 | ELITE)
    }

    fn elite(self) -> bool {
        self.1 & ELITE != 0
    }

    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"BLASTKEY"));
        h.write_u64(self.0.into());
        h.write_u64(self.1.into());
    }
}

#[cfg(test)]
mod tests;
