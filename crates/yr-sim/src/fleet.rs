//! What the second batch of ships brought to a new match (#1850).

use crate::{
    burst::Pending,
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    Fix, Sim, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, num::NonZeroU16};
use yr_rules::Rules;

/// Ticks between the two missiles of a volley. The original makes what a
/// carrier or launcher sends out at this pace, whatever its weapon says.
pub(crate) const MISSILE_GAP: NonZeroU16 = NonZeroU16::new(20).unwrap();

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fleet {
    /// Ships that fire while they sail.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    under_way: BTreeSet<u16>,
    /// Ships whose missiles fly to where the target stood when they left.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    at_cell: BTreeSet<u16>,
    /// Every other launcher whose missiles do the same (#1900).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    rockets: BTreeSet<u16>,
    /// The missiles of a volley leave `MISSILE_GAP` apart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    spaced: bool,
}

impl Fleet {
    pub(crate) fn empty(&self) -> bool {
        !self.has_ships() && self.rockets.is_empty()
    }

    fn has_ships(&self) -> bool {
        !self.under_way.is_empty() || !self.at_cell.is_empty() || self.spaced
    }

    pub(crate) fn fires_under_way(&self, kind: u16) -> bool {
        self.under_way.contains(&kind)
    }

    /// Whether this ship lobs its missiles at a cell. It has the reach to
    /// fire from far off and never picks a target by itself.
    pub(crate) fn lobs(&self, kind: u16) -> bool {
        self.at_cell.contains(&kind)
    }

    pub(crate) fn missile_gap(&self) -> Option<NonZeroU16> {
        self.spaced.then_some(MISSILE_GAP)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"FLEET001"));
        for kinds in [&self.under_way, &self.at_cell] {
            h.write_u64(kinds.len() as u64);
            for &kind in kinds {
                h.write_u64(kind.into());
            }
        }
        h.write_u64(self.spaced.into());
        if !self.rockets.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"ROCKETAT"));
            h.write_u64(self.rockets.len() as u64);
            for &kind in &self.rockets {
                h.write_u64(kind.into());
            }
        }
    }
}

impl Sim {
    /// Install the rules of the second ships after the setup fingerprint and
    /// the launchers.
    pub fn configure_fleet(&mut self, kinds: &[String], rules: &Rules) {
        let types = types(kinds, rules);
        let spaced = (types.iter()).any(|(_, t)| t.spawns_number == Some(2));
        // Each ship with the weapon it leads with.
        let ships: Vec<_> = (types.into_iter())
            .filter(|(_, t)| t.naval == Some(true))
            .filter_map(|(kind, t)| Some((kind, t, rules.weapons.get(t.primary.as_ref()?)?)))
            .collect();
        self.fleet = Fleet {
            // Only a weapon that needs no aim leaves the hull on its course.
            under_way: (ships.iter())
                .filter(|(_, t, w)| {
                    t.opportunity_fire == Some(true) && w.omni_fire && w.missile.is_none()
                })
                .map(|&(kind, ..)| kind)
                .collect(),
            at_cell: (ships.iter())
                .filter(|(kind, _, w)| w.missile.is_some() && self.launchers.has_kind(*kind))
                .map(|&(kind, ..)| kind)
                .collect(),
            spaced,
            rockets: BTreeSet::new(),
        };
    }

    /// Send the missiles of every other launcher to a cell as well, such as
    /// those of a V3 or a Boomer. Call it after `configure_fleet`.
    pub fn configure_rocket_aim(&mut self, kinds: &[String], rules: &Rules) {
        self.fleet.rockets = (types(kinds, rules).into_iter())
            .map(|(kind, _)| kind)
            .filter(|&kind| self.launchers.has_kind(kind) && !self.fleet.lobs(kind))
            .collect();
    }

    pub fn aims_rockets_at_cells(&self) -> bool {
        !self.fleet.rockets.is_empty()
    }

    pub fn uses_fleet_rules(&self) -> bool {
        self.fleet.has_ships()
    }

    pub(crate) fn validate_fleet(&self) -> Result<(), SaveError> {
        let f = &self.fleet;
        require(
            (f.at_cell.iter().chain(&f.rockets)).all(|&kind| self.launchers.has_kind(kind))
                && f.under_way.is_disjoint(&f.at_cell)
                && f.rockets.is_disjoint(&f.at_cell),
            "invalid fleet rules",
        )
    }

    /// Whom a sailing ship fires at without leaving its course. A round that
    /// follows another one goes to the same target, unless that one has
    /// changed sides since.
    pub(crate) fn passing_target(&self, i: usize, pending: Option<Pending>) -> Option<u32> {
        let u = &self.units[i];
        let free = self.fleet.fires_under_way(u.kind)
            && u.target.is_some()
            && u.guard.is_none()
            && u.attack.is_none()
            && u.attack_ground.is_none()
            && self.can_passive_acquire(u);
        let hostile = |&id: &u32| {
            (self.side_of(id)).is_some_and(|side| side != u.owner && side != OWNER_NEUTRAL)
        };
        free.then(|| match pending {
            Some(next) => Some(next.target()).filter(hostile),
            None => self.nearest_hostile_in_range(i),
        })?
    }

    /// Where a launcher's missile is to come down: the cell its target stands
    /// in, or the one in the middle of a structure.
    pub(crate) fn launch_point(&self, shooter: u16, target: u32) -> Option<(Fix, Fix)> {
        let at_cell = self.fleet.lobs(shooter) || self.fleet.rockets.contains(&shooter);
        if !(at_cell && self.ground_fire) {
            return None;
        }
        let (x, y) = self.target_pos(target)?;
        let centre = |v: Fix| Fix::from_int(v.to_int_floor()) + Fix::from_raw(128);
        let point = (centre(x), centre(y));
        // No save can hold a ground target that lies off the map.
        self.ground_point_valid(point).then_some(point)
    }
}

#[cfg(test)]
mod tests;
