//! Support buildings in new matches: purifiers, factory plants, cloning
//! vats, grinders and bio reactors. Saves without this table keep the
//! earlier behaviour exactly, so every map defaults to `None` and the
//! table is omitted from saves and hashes while it is empty.

use crate::{Building, Sim};
use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules, TechnoKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Purifier {
    pub bonus: Decimal,
    pub powered: bool,
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Support {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub purifiers: BTreeMap<u16, Purifier>,
}

impl Support {
    pub(crate) fn empty(&self) -> bool {
        self.purifiers.is_empty()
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
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. A bonus outside
    /// 0..=10 or a missing global leaves the type out of the table.
    pub fn configure_support(&mut self, kinds: &[String], rules: &Rules) {
        let mut support = Support::default();
        if let Some(bonus) = rules
            .globals
            .purifier_bonus
            .filter(|b| (Decimal::ZERO..=Decimal::from_int(10)).contains(b))
        {
            for (index, name) in kinds.iter().enumerate() {
                let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                    continue;
                };
                if t.kind == TechnoKind::Building && t.ore_purifier == Some(true) {
                    support.purifiers.insert(
                        kind,
                        Purifier {
                            bonus,
                            powered: t.powered == Some(true),
                        },
                    );
                }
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

    pub(crate) fn validate_support(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        for (&kind, p) in &self.support.purifiers {
            require(
                usize::from(kind) <= usize::from(u16::MAX)
                    && (Decimal::ZERO..=Decimal::from_int(10)).contains(&p.bonus),
                "invalid purifier",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
