//! Ordinary weapons can fire several travelling rounds before the reload.
//! Keep the count with the gameplay slot. Art source IDs stay presentation-only.
use crate::{
    combat::{slot, types, Types, PRIMARY, SECONDARY},
    hash::Hasher,
    save::{require, SaveError},
    Fix, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::Rules;

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Bursts(BTreeMap<u16, BTreeMap<u8, u8>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pending {
    target: u32,
    slot: u8,
    fired: u8,
}

impl Pending {
    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"NEXTSHOT"));
        h.write_u64(self.target.into());
        h.write_u64(self.slot.into());
        h.write_u64(self.fired.into());
    }

    pub(crate) fn target(self) -> u32 {
        self.target
    }

    pub(crate) fn slot(self) -> u8 {
        self.slot
    }

    pub(crate) fn fired(self) -> u8 {
        self.fired
    }

    fn matches(self, target: u32, slot: u8) -> bool {
        self.target == target && self.slot == slot
    }
}

pub(crate) fn travelling(w: WeaponSpec) -> bool {
    w.damage > 0 && w.rof_ticks > 0 && w.projectile_speed > Fix::ZERO
}

impl Sim {
    /// Configure only fresh matches. Existing saves with no burst table
    /// continue to fire single shots.
    pub fn configure_bursts(&mut self, kinds: &[String], rules: &Rules) {
        self.bursts = Bursts::load(&types(kinds, rules), rules);
    }

    /// Validate alternate firing points in restored effect history, even
    /// if the shooter has since been destroyed or changed passengers.
    pub fn has_projectile_burst(
        &self,
        kind: u16,
        mode: Option<u8>,
        secondary: bool,
        elite: bool,
    ) -> bool {
        mode.is_none_or(|m| !secondary && m < PRIMARY)
            && self
                .tables(kind, elite)
                .is_some_and(|t| t.bursts.count(kind, slot(mode, secondary)) > 1)
    }

    /// The last round can have left at any rank the unit has held, with the
    /// weapon, count and interval of that rank.
    pub(crate) fn validate_burst(&self, u: &Unit) -> Result<(), SaveError> {
        let Some(next) = u.burst else { return Ok(()) };
        if self.ground_unit(u.id).is_none() {
            return require(
                self.open_topped_burst_is_valid(u, next),
                "invalid pending burst inside",
            );
        }
        let air = self.ground_unit(next.target).is_some_and(Unit::is_airborne);
        let fired = |rank| {
            let tables = self.tables_at(u.kind, rank);
            let Some((mode, w)) = self.armament_against(u, rank, air) else {
                return false;
            };
            // A target that has moved ashore since leaves the burst as it is.
            let naval = (self.naval.secondary_weapon(u.kind))
                .filter(|_| mode.is_none() && u.stance.is_none())
                .map(|w| (w, true));
            let usual = crate::targets::Profile::select(
                tables.target_rules.get(u.kind),
                mode,
                u.stance.is_some(),
                &w,
                air,
            );
            // The target may have moved into the air or been removed.
            let armour = tables
                .target_rules
                .get(u.kind)
                .filter(|_| mode.is_none() && u.stance.is_none())
                .and_then(crate::targets::Profile::ground_secondary)
                .map(|w| (w, true));
            usual
                .into_iter()
                .chain(naval)
                .chain(armour)
                .any(|(w, secondary)| {
                    let selected = slot(mode, secondary);
                    let rof = self.veterancy.armed_at(u.kind, rank, *w).rof_ticks;
                    let rof_ok = rof == u.cooldown
                        || (!self.bunkers.empty()
                            && crate::bunker::reload_ticks(rof, self.bunkers.rof_factor())
                                == u.cooldown);
                    travelling(*w)
                        && rof_ok
                        && next.slot == selected
                        && (1..tables.bursts.count(u.kind, selected)).contains(&next.fired)
                })
        };
        // A sailing ship or a driving tank fires rounds that no order names.
        let passing = u.firing_target().is_none()
            && (u.target.is_some() && self.fleet.fires_under_way(u.kind)
                || u.passing == Some(next.target));
        require(
            self.held_ranks(u).any(fired)
                && (passing || u.firing_target() == Some(next.target))
                && ((1..self.next_id).contains(&next.target) && next.target != u.id
                    || (next.target == 0 && self.ground_fire && u.attack_ground.is_some()))
                && u.shots >= u32::from(next.fired),
            "invalid pending burst",
        )
    }
}

impl Bursts {
    pub(crate) fn load(types: &Types<'_>, rules: &Rules) -> Self {
        let mut table = BTreeMap::new();
        for &(kind, t) in types {
            let mut slots = BTreeMap::new();
            for (slot, name) in crate::combat::slots(t) {
                let Some(w) = rules.weapons.get(name) else {
                    continue;
                };
                let Some(count) = w.burst.and_then(|n| u8::try_from(n).ok()) else {
                    continue;
                };
                if count >= 2
                    && w.missile.is_none()
                    && WeaponSpec::trigger(rules, name).is_some_and(travelling)
                {
                    slots.insert(slot, count);
                }
            }
            if !slots.is_empty() {
                table.insert(kind, slots);
            }
        }
        Self(table)
    }

    pub(crate) fn kinds(&self) -> impl Iterator<Item = &u16> {
        self.0.keys()
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    fn count(&self, kind: u16, slot: u8) -> u8 {
        self.0
            .get(&kind)
            .and_then(|s| s.get(&slot))
            .copied()
            .unwrap_or(1)
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        require(
            self.0.values().all(|slots| {
                !slots.is_empty()
                    && slots
                        .iter()
                        .all(|(&slot, &count)| slot <= SECONDARY && count >= 2)
            }),
            "invalid projectile burst profile",
        )
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"BURST001"));
        h.write_u64(self.0.len() as u64);
        for (&kind, slots) in &self.0 {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for (&slot, &count) in slots {
                h.write_u64(slot.into());
                h.write_u64(count.into());
            }
        }
    }

    pub(crate) fn valid_primary(&self, kind: u16, p: Pending) -> bool {
        p.slot == PRIMARY && (1..self.count(kind, PRIMARY)).contains(&p.fired)
    }

    pub(crate) fn valid_slot(&self, kind: u16, p: Pending) -> bool {
        (1..self.count(kind, p.slot)).contains(&p.fired)
    }

    /// A pending round can bypass reload only on the very next firing
    /// phase, for the same target and slot. All normal range checks apply.
    pub(crate) fn round(
        &self,
        (kind, id): (u16, u32),
        slot: u8,
        target: u32,
        pending: Option<Pending>,
    ) -> Option<(bool, Option<Pending>)> {
        let count = self.count(kind, slot);
        let fired = match pending {
            Some(p) if p.matches(target, slot) && p.fired < count => p.fired + 1,
            Some(_) => return None,
            None => 1,
        };
        let next = (fired < count && target != id).then_some(Pending {
            target,
            slot,
            fired,
        });
        Some((fired.is_multiple_of(2), next))
    }
}

#[cfg(test)]
mod tests;
