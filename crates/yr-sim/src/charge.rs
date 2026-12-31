//! A charge turret uses `Weapon1` as its normal weapon and `EliteWeapon1` once
//! elite, without a gunner selecting a numbered slot. New matches store those
//! weapons by kind after the setup fingerprint, and the vehicles themselves
//! carry none. Older saves have no table, so their vehicles stay unarmed and
//! their setup keeps its key.
use crate::{
    combat::{types, Types},
    hash::Hasher,
    save::{require, SaveError},
    Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

/// Resolved with the match. An empty table is omitted from saves.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ChargeTurrets(BTreeMap<u16, WeaponSpec>);

impl ChargeTurrets {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn weapon(&self, kind: u16) -> Option<WeaponSpec> {
        self.0.get(&kind).copied()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"CHARGE01"));
        h.write_u64(self.0.len() as u64);
        for (&kind, w) in &self.0 {
            h.write_u64(kind.into());
            w.hash(h);
        }
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for w in self.0.values() {
            require(w.hurts(), "invalid charge turret weapon")?;
            crate::save::weapon(*w)?;
        }
        Ok(())
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. A save without this
    /// table keeps the earlier unarmed behaviour for numbered-only vehicles.
    pub fn configure_charge_turrets(&mut self, kinds: &[String], rules: &Rules) {
        self.charge_turrets = ChargeTurrets::load(&types(kinds, rules), rules);
    }

    pub fn arms_charge_turrets(&self) -> bool {
        !self.charge_turrets.empty()
    }

    /// The unit's current reload in ticks, including its rank bonus and
    /// elite weapon. Read-only: it leaves saves, hashes and events alone.
    pub fn unit_reload(&self, u: &Unit) -> Option<u32> {
        self.unit_weapon(u)
            .map(|w| self.veterancy.armed(u, w).rof_ticks)
            .filter(|&r| r > 0)
    }
}

impl ChargeTurrets {
    pub(crate) fn load(types: &Types<'_>, rules: &Rules) -> Self {
        let mut weapons = BTreeMap::new();
        for &(kind, t) in types {
            // A gunner already chooses among the numbered weapons.
            if !t.is_charge_turret || t.gunner || t.kind != TechnoKind::Vehicle {
                continue;
            }
            let Some(id) = t.normal_weapon() else {
                continue;
            };
            let Some(w) = WeaponSpec::from_rules(rules, id).filter(WeaponSpec::hurts) else {
                continue;
            };
            weapons.insert(kind, w);
        }
        Self(weapons)
    }
}

#[cfg(test)]
mod tests;
