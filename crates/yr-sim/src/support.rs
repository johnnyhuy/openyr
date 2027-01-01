//! Support buildings in new matches: purifiers, factory plants, cloning
//! vats, grinders and bio reactors. Saves without this table keep the
//! earlier behaviour exactly, so every map defaults to `None` and the
//! table is omitted from saves and hashes while it is empty.

use crate::{Building, Factory, Sim};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Purifier {
    pub bonus: Decimal,
    pub powered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plant {
    /// Infantry, vehicle, building and defence shares, in that order.
    pub bonuses: [Decimal; 4],
    pub powered: bool,
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Support {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub purifiers: BTreeMap<u16, Purifier>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plants: BTreeMap<u16, Plant>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub clones: BTreeSet<u16>,
}

impl Support {
    pub(crate) fn empty(&self) -> bool {
        self.purifiers.is_empty() && self.plants.is_empty() && self.clones.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut crate::hash::Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"SUPPUR01"));
        h.write_u64(self.purifiers.len() as u64);
        for (&kind, p) in &self.purifiers {
            h.write_u64(u64::from(kind));
            h.write_i64(p.bonus.units());
            h.write_u64(u64::from(p.powered));
        }
        if !self.clones.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPCLN01"));
            h.write_u64(self.clones.len() as u64);
            for &kind in &self.clones {
                h.write_u64(u64::from(kind));
            }
        }
        if !self.plants.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPPLT01"));
            h.write_u64(self.plants.len() as u64);
            for (&kind, p) in &self.plants {
                h.write_u64(u64::from(kind));
                for bonus in p.bonuses {
                    h.write_i64(bonus.units());
                }
                h.write_u64(u64::from(p.powered));
            }
        }
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. A bonus outside
    /// 0..=10 or a missing global leaves the type out of the table.
    pub fn configure_support(&mut self, kinds: &[String], rules: &Rules) {
        let mut support = Support::default();
        let bonus = rules
            .globals
            .purifier_bonus
            .filter(|b| (Decimal::ZERO..=Decimal::from_int(10)).contains(b));
        let sane = |d: Option<Decimal>| {
            d.filter(|b| (Decimal::ZERO..=Decimal::from_int(10)).contains(b))
                .unwrap_or(Decimal::ONE)
        };
        for (index, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                continue;
            };
            if t.kind != TechnoKind::Building {
                continue;
            }
            if let (Some(bonus), true) = (bonus, t.ore_purifier == Some(true)) {
                support.purifiers.insert(
                    kind,
                    Purifier {
                        bonus,
                        powered: t.powered == Some(true),
                    },
                );
            }
            if t.cloning == Some(true) {
                support.clones.insert(kind);
            }
            if t.factory_plant == Some(true) {
                support.plants.insert(
                    kind,
                    Plant {
                        bonuses: [
                            sane(t.infantry_cost_bonus),
                            sane(t.units_cost_bonus),
                            sane(t.buildings_cost_bonus),
                            sane(t.defenses_cost_bonus),
                        ],
                        powered: t.powered == Some(true),
                    },
                );
            }
        }
        self.support = support;
    }

    pub fn has_support(&self) -> bool {
        !self.support.empty()
    }

    fn support_grid_online(&self, owner: u8) -> bool {
        let (supply, load) = self.power_of(owner);
        supply >= load
    }

    fn purifier_active(&self, owner: u8) -> bool {
        self.buildings.iter().any(|b: &Building| {
            b.owner == owner
                && b.hp > 0
                && self
                    .support
                    .purifiers
                    .get(&b.kind)
                    .is_some_and(|p| !p.powered || self.support_grid_online(owner))
        })
    }

    /// What a delivery of `cargo` credits is worth to `owner`. At most one
    /// purifier counts, however many stand, and the fraction truncates.
    pub(crate) fn ore_value(&self, owner: u8, cargo: i64) -> i64 {
        if cargo <= 0 || !self.purifier_active(owner) {
            return cargo.max(0);
        }
        let bonus = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0)
            .filter_map(|b| self.support.purifiers.get(&b.kind))
            .map(|p| p.bonus)
            .next()
            .unwrap_or(Decimal::ZERO);
        cargo.saturating_add(bonus.mul_int(cargo))
    }

    /// What `owner` pays for an order of `factory` at base `cost`. The
    /// first standing plant counts once. Build time is unchanged, and an
    /// order keeps the price it queued at.
    pub fn support_cost(&self, owner: u8, factory: Factory, cost: i64) -> i64 {
        let cost = cost.max(0);
        let slot = match factory {
            Factory::Infantry => 0,
            Factory::Vehicle => 1,
            Factory::Building => 2,
            Factory::Defence => 3,
        };
        let factor = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0)
            .filter_map(|b| self.support.plants.get(&b.kind))
            .find(|p| !p.powered || self.support_grid_online(owner))
            .map_or(Decimal::ONE, |p| p.bonuses[slot]);
        factor.mul_int(cost).max(0)
    }

    /// Spawn a free copy of a finished infantry order at the first live
    /// cloning building of `owner`, if one stands. One copy per order.
    pub(crate) fn clone_infantry(
        &mut self,
        owner: u8,
        kind: u16,
        spec: &crate::UnitSpec,
    ) -> Option<u32> {
        if self.support.clones.is_empty() {
            return None;
        }
        let vats = self
            .buildings
            .iter()
            .find(|b| b.owner == owner && b.hp > 0 && self.support.clones.contains(&b.kind))?;
        let (cell, size, vats_id) = (vats.cell, vats.size, vats.id);
        let exit = self.exit_cell(spec.loco, cell, size)?;
        let id = self.spawn_owned(kind, spec, exit, owner);
        self.events.push(crate::Event::Cloned {
            id,
            kind,
            vats: vats_id,
        });
        Some(id)
    }

    pub(crate) fn validate_support(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        for (&kind, p) in &self.support.purifiers {
            require(
                usize::from(kind) <= usize::from(u16::MAX)
                    && (Decimal::ZERO..=Decimal::from_int(10)).contains(&p.bonus),
                "invalid purifier",
            )?;
        }
        for p in self.support.plants.values() {
            require(
                p.bonuses
                    .iter()
                    .all(|b| (Decimal::ZERO..=Decimal::from_int(10)).contains(b)),
                "invalid factory plant",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
