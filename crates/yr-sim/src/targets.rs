//! Air and ground permissions belong to a firing slot. They do not depend
//! on the projectile image or whether a weapon draws a trail.
use crate::{
    combat::{slot, OCCUPANT, PRIMARY, SECONDARY},
    hash::Hasher,
    save::{require, SaveError},
    Sim, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::Rules;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Targets {
    Neither,
    Ground,
    Air,
    Both,
}

impl Targets {
    fn load(rules: &Rules, name: &str) -> Option<Self> {
        let weapon = rules.weapons.get(name)?;
        let p = rules.projectiles.get(weapon.projectile.as_deref()?)?;
        if !p.defined {
            return None;
        }
        Some(
            match (p.anti_ground.unwrap_or(true), p.anti_air.unwrap_or(false)) {
                (false, false) => Self::Neither,
                (true, false) => Self::Ground,
                (false, true) => Self::Air,
                (true, true) => Self::Both,
            },
        )
    }

    fn allows(self, air: bool) -> bool {
        self == Self::Both || self == if air { Self::Air } else { Self::Ground }
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Profile {
    slots: BTreeMap<u8, Targets>,
    air_weapon: Option<WeaponSpec>,
}

impl Profile {
    fn dedicated_air_slot(&self) -> bool {
        self.slots.get(&PRIMARY) == Some(&Targets::Ground)
            && self.slots.get(&SECONDARY) == Some(&Targets::Air)
    }

    /// A passenger or deployed soldier has already chosen a specific weapon.
    pub(crate) fn select<'a>(
        profile: Option<&'a Self>,
        mode: Option<u8>,
        secondary: bool,
        weapon: &'a WeaponSpec,
        air: bool,
    ) -> Option<(&'a WeaponSpec, bool)> {
        let Some(profile) = profile else {
            return Some((weapon, secondary));
        };
        if air && mode.is_none() && !secondary && weapon.damage > 0 {
            if let Some(w) = &profile.air_weapon {
                return Some((w, true));
            }
        }
        profile
            .slots
            .get(&slot(mode, secondary))
            .is_none_or(|t| t.allows(air))
            .then_some((weapon, secondary))
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct TargetRules(BTreeMap<u16, Profile>);

impl Sim {
    /// Missing tables preserve the target selection of older matches.
    pub fn configure_target_rules(&mut self, kinds: &[String], rules: &Rules) {
        let mut table = BTreeMap::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            let mut profile = Profile::default();
            for (slot, name) in crate::combat::slots(t) {
                if let Some(mask) = Targets::load(rules, name) {
                    profile.slots.insert(slot, mask);
                }
            }
            if t.occupier == Some(true) {
                if let Some(mask) = t
                    .occupy_weapon
                    .as_ref()
                    .or(t.primary.as_ref())
                    .and_then(|name| Targets::load(rules, name))
                {
                    profile.slots.insert(OCCUPANT, mask);
                }
            }
            if profile.dedicated_air_slot() && t.firing_stance.is_none() {
                profile.air_weapon = t
                    .secondary
                    .as_deref()
                    .filter(|id| rules.weapons.get(id).is_some_and(|w| w.missile.is_none()))
                    .and_then(|id| WeaponSpec::trigger(rules, id))
                    .filter(valid_air_weapon);
            }
            if !profile.slots.is_empty() {
                table.insert(kind, profile);
            }
        }
        self.target_rules = TargetRules(table);
    }
}

fn valid_air_weapon(w: &WeaponSpec) -> bool {
    w.damage > 0 && w.range.raw() > 0 && w.rof_ticks > 0
}

impl TargetRules {
    pub(crate) fn get(&self, kind: u16) -> Option<&Profile> {
        self.0.get(&kind)
    }

    pub(crate) fn primary(&self, kind: u16, air: bool) -> bool {
        self.get(kind)
            .and_then(|p| p.slots.get(&PRIMARY))
            .is_some_and(|t| t.allows(air))
    }

    pub(crate) fn occupant(&self, kind: u16, air: bool) -> bool {
        self.get(kind)
            .and_then(|p| p.slots.get(&OCCUPANT))
            .map_or(!air, |t| t.allows(air))
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for p in self.0.values() {
            require(
                !p.slots.is_empty() && p.slots.keys().all(|&s| s <= OCCUPANT),
                "invalid projectile target slots",
            )?;
            if let Some(w) = p.air_weapon {
                require(
                    p.dedicated_air_slot() && valid_air_weapon(&w),
                    "invalid air weapon",
                )?;
                crate::save::weapon(w)?;
            }
        }
        Ok(())
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"TARGET01"));
        h.write_u64(self.0.len() as u64);
        for (&kind, p) in &self.0 {
            h.write_u64(kind.into());
            h.write_u64(p.slots.len() as u64);
            for (&s, &mask) in &p.slots {
                h.write_u64(s.into());
                h.write_u64(mask as u64);
            }
            h.write_u64(u64::from(p.air_weapon.is_some()));
            if let Some(w) = &p.air_weapon {
                w.hash(h);
            }
        }
    }
}

#[cfg(test)]
mod tests;
