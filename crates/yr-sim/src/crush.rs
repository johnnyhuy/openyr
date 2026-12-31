//! Vehicles that drive over enemy infantry. Contact uses the same tiles as
//! blocking. A victim dies once the hull centre enters the tile it holds.
use crate::{
    garrison,
    hash::Hasher,
    save::{require, SaveError},
    stance::InfantryPhase,
    terrain::Loco,
    Event, Sim, Unit, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yr_rules::{Rules, TechnoKind};

/// Resolved kinds are stored with the match. An empty table is omitted, and
/// a match without one keeps every soldier as an obstacle.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Crushing {
    crushers: BTreeSet<u16>,
    /// Infantry on foot, including those setting up or packing a position.
    standing: BTreeSet<u16>,
    /// Infantry in a completed firing position.
    deployed: BTreeSet<u16>,
}

impl Crushing {
    pub(crate) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"CRUSH001"));
        for kinds in [&self.crushers, &self.standing, &self.deployed] {
            h.write_u64(kinds.len() as u64);
            for &kind in kinds {
                h.write_u64(kind.into());
            }
        }
    }
}

impl Sim {
    /// New matches only. Saves from before this table keep waiting on infantry.
    pub fn configure_crushing(&mut self, kinds: &[String], rules: &Rules) {
        let mut table = Crushing::default();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            match t.kind {
                TechnoKind::Vehicle if t.crusher == Some(true) => {
                    table.crushers.insert(kind);
                }
                TechnoKind::Infantry if t.defined => {
                    let standing = t.crushable != Some(false);
                    if standing {
                        table.standing.insert(kind);
                    }
                    if t.deployed_crushable.unwrap_or(standing) {
                        table.deployed.insert(kind);
                    }
                }
                _ => {}
            }
        }
        let useful =
            !table.crushers.is_empty() && !(table.standing.is_empty() && table.deployed.is_empty());
        self.crushing = if useful { table } else { Crushing::default() };
    }

    pub fn crushes_infantry(&self) -> bool {
        !self.crushing.empty()
    }

    pub(crate) fn validate_crushing(&self) -> Result<(), SaveError> {
        let t = &self.crushing;
        require(
            t.empty()
                || (!self.uses_legacy_kernels()
                    && !t.crushers.is_empty()
                    && !(t.standing.is_empty() && t.deployed.is_empty())
                    && t.crushers.is_disjoint(&t.standing)
                    && t.crushers.is_disjoint(&t.deployed)),
            "invalid crushing rules",
        )
    }

    /// Whether this vehicle drives over the unit instead of waiting for it.
    /// A soldier still stepping out of a host keeps its reserved tile.
    pub(crate) fn drives_over(&self, vehicle: &Unit, other: &Unit) -> bool {
        let t = &self.crushing;
        if vehicle.loco != Loco::Track
            || !t.crushers.contains(&vehicle.kind)
            || other.loco != Loco::Foot
            || other.landing.is_some()
            || other.owner == vehicle.owner
            || [vehicle.owner, other.owner].contains(&OWNER_NEUTRAL)
        {
            return false;
        }
        let kinds = if other.infantry_phase() == Some(InfantryPhase::Deployed) {
            &t.deployed
        } else {
            &t.standing
        };
        kinds.contains(&other.kind)
    }

    pub(crate) fn can_crush(&self, vehicle: &Unit) -> bool {
        vehicle.landing.is_none() && self.crushing.crushers.contains(&vehicle.kind)
    }

    /// Mark everyone under the hull. The movement phase removes them after
    /// the step, so indices hold while a fast vehicle crosses several tiles.
    pub(crate) fn crush_underneath(&mut self, i: usize) {
        let vehicle = &self.units[i];
        if !self.can_crush(vehicle) {
            return;
        }
        let (by, tile) = (vehicle.id, garrison::cell(vehicle));
        for j in 0..self.units.len() {
            let u = &self.units[j];
            if u.hp <= 0 || garrison::cell(u) != tile || !self.drives_over(&self.units[i], u) {
                continue;
            }
            let (kind, owner) = (u.kind, u.owner);
            self.events.push(Event::Crushed {
                id: u.id,
                by,
                kind,
                x: u.x,
                y: u.y,
            });
            self.units[j].hp = 0;
            self.credit_kill(by, kind, owner);
        }
    }
}

#[cfg(test)]
mod tests;
