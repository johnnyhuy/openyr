//! Vehicles fire at what they drive past (#1897).

use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    Role, Sim, Unit, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yr_rules::Rules;

/// `NormalTargetingDelay` of rules that do not name one, as ModEnc lists it.
const TARGETING_DELAY: i64 = 27;
const MAX_TARGETING_DELAY: u16 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PassingFire {
    kinds: BTreeSet<u16>,
    /// Ticks from one look around for a target to the next.
    every: u16,
}

impl Sim {
    /// Keep the kinds with `OpportunityFire=yes` for a new match, after the
    /// turrets. The hull stays on its course, so they need a turret or a
    /// weapon that is fired without aim. Ships have a list of their own, and
    /// a rack of missiles needs a target that an order names.
    pub fn configure_passing_fire(&mut self, kinds: &[String], rules: &Rules) {
        self.passing_fire = (!self.uses_legacy_kernels()).then(|| {
            let kinds = (types(kinds, rules).into_iter())
                .filter(|(_, t)| t.opportunity_fire == Some(true))
                .filter(|(kind, t)| {
                    let turns = (self.turret_kinds()).is_some_and(|kinds| kinds.contains(kind));
                    (t.primary.as_ref())
                        .and_then(|id| rules.weapons.get(id))
                        .is_some_and(|w| {
                            w.missile.is_none() && (turns || w.omni_fire && t.naval != Some(true))
                        })
                })
                .map(|(kind, _)| kind)
                .collect();
            let delay = (rules.globals.normal_targeting_delay).unwrap_or(TARGETING_DELAY);
            PassingFire {
                kinds,
                every: delay.clamp(1, MAX_TARGETING_DELAY.into()) as u16,
            }
        });
    }

    pub fn uses_passing_fire(&self) -> bool {
        self.passing_fire.is_some()
    }

    pub(crate) fn fires_in_passing(&self, u: &Unit) -> bool {
        (self.passing_fire.as_ref()).is_some_and(|p| p.kinds.contains(&u.kind))
    }

    /// Choose whom each vehicle fires at on its way, once the hulls have
    /// moved. It stays with a target for as long as it can hit it, so the
    /// turret does not swing between two that are equally near, and looks for
    /// another every `NormalTargetingDelay` ticks. Vehicles take turns. A
    /// harvester does the same while it stands and loads.
    pub(crate) fn choose_passing_targets(&mut self) {
        let Some(every) = (self.passing_fire.as_ref())
            .filter(|p| !p.kinds.is_empty())
            .map(|p| u64::from(p.every))
        else {
            return;
        };
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let free = u.hp > 0
                && u.owner != OWNER_NEUTRAL
                && !self.is_deactivated(u.id)
                && self.fires_in_passing(u)
                && (u.target.is_some() || u.role == Role::Harvester)
                && u.guard.is_none()
                && u.firing_target().is_none()
                && !u.walking_out()
                && self.can_passive_acquire(u);
            let looks = (self.tick + u64::from(u.id)).is_multiple_of(every);
            let target = free
                .then(|| {
                    (u.passing.filter(|&id| self.still_passes(u, id)))
                        .or_else(|| looks.then(|| self.nearest_hostile_in_range(i))?)
                })
                .flatten();
            self.units[i].passing = target;
        }
    }

    fn still_passes(&self, u: &Unit, id: u32) -> bool {
        let side = (self.ground_unit(id).map(|o| o.owner)).or_else(|| {
            let b = (self.buildings).binary_search_by_key(&id, |b| b.id).ok()?;
            Some(self.visible_controller(&self.buildings[b], u.owner))
        });
        side.is_some_and(|side| side != u.owner && side != OWNER_NEUTRAL)
            && self.weapon_accepts(u, id, false)
            && self.vehicle_target(u).is_some_and(|(_, w)| w.is_some())
    }

    pub(crate) fn hash_passing_fire(&self, h: &mut Hasher) {
        if let Some(p) = &self.passing_fire {
            h.write_u64(u64::from_be_bytes(*b"PASSFIRE"));
            h.write_u64(p.every.into());
            h.write_u64(p.kinds.len() as u64);
            for &kind in &p.kinds {
                h.write_u64(kind.into());
            }
        }
    }

    pub(crate) fn validate_passing_fire(&self) -> Result<(), SaveError> {
        require(
            (self.passing_fire.as_ref()).is_none_or(|p| {
                !self.uses_legacy_kernels() && (1..=MAX_TARGETING_DELAY).contains(&p.every)
            }),
            "invalid rules for fire in passing",
        )
    }
}

#[cfg(test)]
mod tests;
