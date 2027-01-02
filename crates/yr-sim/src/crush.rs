//! Vehicles that drive over enemy units. Contact uses the same tiles as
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    omni: Option<OmniCrushing>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OmniCrushing {
    crushers: BTreeSet<u16>,
    targets: BTreeSet<u16>,
}

impl Crushing {
    pub(crate) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if !self.crushers.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"CRUSH001"));
            hash_kinds(h, [&self.crushers, &self.standing, &self.deployed]);
        }
        if let Some(omni) = &self.omni {
            h.write_u64(u64::from_be_bytes(*b"OMNICR01"));
            hash_kinds(h, [&omni.crushers, &omni.targets]);
        }
    }
}

fn hash_kinds<const N: usize>(h: &mut Hasher, lists: [&BTreeSet<u16>; N]) {
    for kinds in lists {
        h.write_u64(kinds.len() as u64);
        for &kind in kinds {
            h.write_u64(kind.into());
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

    pub fn configure_omni_crushing(&mut self, kinds: &[String], rules: &Rules) {
        let mut crushers = BTreeSet::new();
        let mut targets = BTreeSet::new();
        for (index, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                continue;
            };
            if t.kind == TechnoKind::Vehicle && t.omni_crusher == Some(true) {
                crushers.insert(kind);
            }
            if t.defined
                && matches!(t.kind, TechnoKind::Infantry | TechnoKind::Vehicle)
                && t.omni_crush_resistant != Some(true)
            {
                targets.insert(kind);
            }
        }
        self.crushing.omni = (!crushers.is_empty() && !targets.is_empty())
            .then_some(OmniCrushing { crushers, targets });
    }

    pub fn crushes_infantry(&self) -> bool {
        !self.crushing.crushers.is_empty()
    }

    pub fn crushes_with_omni_crushers(&self) -> bool {
        self.crushing.omni.is_some()
    }

    pub(crate) fn validate_crushing(&self) -> Result<(), SaveError> {
        let t = &self.crushing;
        let no_infantry = t.standing.is_empty() && t.deployed.is_empty();
        require(
            (t.empty() || !self.uses_legacy_kernels())
                && (t.crushers.is_empty() == no_infantry)
                && t.crushers.is_disjoint(&t.standing)
                && t.crushers.is_disjoint(&t.deployed)
                && t.omni.as_ref().is_none_or(|omni| {
                    !omni.crushers.is_empty()
                        && !omni.targets.is_empty()
                        && omni.crushers.is_disjoint(&t.standing)
                        && omni.crushers.is_disjoint(&t.deployed)
                }),
            "invalid crushing rules",
        )
    }

    /// Whether this vehicle drives over the unit instead of waiting for it.
    /// A unit still stepping out of a host keeps its reserved tile.
    pub(crate) fn drives_over(&self, vehicle: &Unit, other: &Unit) -> bool {
        let t = &self.crushing;
        if !matches!(vehicle.loco, Loco::Track | Loco::Hover)
            || self.curtain_ticks(other.id) > 0
            || other.landing.is_some()
            || other.owner == vehicle.owner
            || [vehicle.owner, other.owner].contains(&OWNER_NEUTRAL)
        {
            return false;
        }
        if let Some(omni) = t
            .omni
            .as_ref()
            .filter(|omni| omni.crushers.contains(&vehicle.kind))
        {
            return matches!(other.loco, Loco::Foot | Loco::Track | Loco::Hover)
                && omni.targets.contains(&other.kind);
        }
        if other.loco != Loco::Foot || !t.crushers.contains(&vehicle.kind) {
            return false;
        }
        let kinds = if other.infantry_phase() == Some(InfantryPhase::Deployed) {
            &t.deployed
        } else {
            &t.standing
        };
        kinds.contains(&other.kind)
    }

    pub(crate) fn can_omni_crush(&self, vehicle: &Unit) -> bool {
        vehicle.landing.is_none()
            && self
                .crushing
                .omni
                .as_ref()
                .is_some_and(|omni| omni.crushers.contains(&vehicle.kind))
    }

    pub(crate) fn can_crush(&self, vehicle: &Unit) -> bool {
        vehicle.landing.is_none()
            && (self.crushing.crushers.contains(&vehicle.kind) || self.can_omni_crush(vehicle))
    }

    /// Mark everyone under the hull. The movement phase removes them after
    /// the step, so indices hold while a fast vehicle crosses several tiles.
    pub(crate) fn crush_underneath(&mut self, i: usize) {
        let vehicle = &self.units[i];
        if !self.can_crush(vehicle) {
            return;
        }
        let (by, by_kind, tile) = (vehicle.id, vehicle.kind, garrison::cell(vehicle));
        for j in 0..self.units.len() {
            let u = &self.units[j];
            if u.hp <= 0 || garrison::cell(u) != tile || !self.drives_over(&self.units[i], u) {
                continue;
            }
            let (kind, owner) = (u.kind, u.owner);
            self.events.push(Event::Crushed {
                id: u.id,
                by,
                vehicle_crusher: matches!(u.loco, Loco::Track | Loco::Hover).then_some(by_kind),
                kind,
                x: u.x,
                y: u.y,
            });
            self.parasites.crush(self.units[j].id);
            self.units[j].hp = 0;
            self.count_kill(by, kind);
            self.credit_kill(by, kind, owner);
        }
    }
}

#[cfg(test)]
mod tests;
