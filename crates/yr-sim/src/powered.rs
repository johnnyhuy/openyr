//! Units that stop without a powered building of their side (#1857).
//!
//! A vehicle with `PoweredUnit=yes` needs a standing building of its owner
//! whose `PowersUnit=` names it. Without one it sinks over water. On land it
//! stands still, holds its fire and takes no orders until one is back.
//!
//! Older saves omit this table and keep their bytes, hashes and behaviour.

use crate::{
    combat::types,
    garrison,
    hash::Hasher,
    save::{require, SaveError},
    terrain::Ground,
    Event, Sim, Unit,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

/// What a building with `PowersUnit=` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Centre {
    unit: u16,
    /// `Powered=yes` without `TogglePower=no`, so low power stops it.
    grid: bool,
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PoweredUnits {
    /// Vehicle kinds with `PoweredUnit=yes`.
    units: BTreeSet<u16>,
    /// Building kinds with `PowersUnit=` for one of them.
    centres: BTreeMap<u16, Centre>,
    /// Units that stand still.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) off: BTreeSet<u32>,
}

impl PoweredUnits {
    pub(crate) fn empty(&self) -> bool {
        self.units.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"PWRUNT01"));
        h.write_u64(self.units.len() as u64);
        for &kind in &self.units {
            h.write_u64(kind.into());
        }
        h.write_u64(self.centres.len() as u64);
        for (&kind, centre) in &self.centres {
            h.write_u64(kind.into());
            h.write_u64(centre.unit.into());
            h.write_u64(centre.grid.into());
        }
        h.write_u64(self.off.len() as u64);
        for &id in &self.off {
            h.write_u64(id.into());
        }
    }
}

impl Sim {
    /// Configure the units that need a building, for new matches.
    pub fn configure_powered(&mut self, kinds: &[String], rules: &Rules) {
        self.powered = PoweredUnits::default();
        if self.uses_legacy_kernels() {
            return;
        }
        let types = types(kinds, rules);
        let units: BTreeMap<&str, u16> = (types.iter())
            .filter(|(_, t)| t.kind == TechnoKind::Vehicle && t.powered_unit == Some(true))
            .map(|&(kind, t)| (t.id.as_str(), kind))
            .collect();
        self.powered.centres = (types.iter())
            .filter(|(_, t)| t.kind == TechnoKind::Building)
            .filter_map(|&(kind, t)| {
                let name = t.powers_unit.as_deref()?;
                let (_, &unit) = units.iter().find(|(id, _)| id.eq_ignore_ascii_case(name))?;
                let grid = t.powered == Some(true) && t.toggle_power != Some(false);
                Some((kind, Centre { unit, grid }))
            })
            .collect();
        self.powered.units = units.into_values().collect();
    }

    pub fn uses_powered_units(&self) -> bool {
        !self.powered.empty()
    }

    /// Whether this unit stands still because its side has no centre.
    pub fn is_deactivated(&self, id: u32) -> bool {
        self.powered.off.contains(&id)
    }

    pub(crate) fn forget_powered_unit(&mut self, id: u32) {
        self.powered.off.remove(&id);
    }

    fn on_water(&self, u: &Unit) -> bool {
        let cell = garrison::cell(u);
        (self.terrain.as_ref())
            .and_then(|grid| grid.cell(cell.0, cell.1))
            .is_some_and(|c| c.ground == Ground::Water)
    }

    /// Stop the units whose side has lost its last centre, and start those
    /// whose side has one again. One on its way out of a factory or across a
    /// dock finishes that first.
    pub(crate) fn sync_powered_units(&mut self) {
        let p = &self.powered;
        let needs = |u: &&Unit| u.hp > 0 && p.units.contains(&u.kind) && !u.walking_out();
        if p.empty() || !self.units.iter().any(|u| needs(&u)) {
            return;
        }
        let supplied: BTreeSet<(u8, u16)> = (self.buildings.iter())
            .filter(|b| b.hp > 0 && b.packing.is_none())
            .filter_map(|b| Some((b.owner, p.centres.get(&b.kind)?)))
            .filter(|&(owner, centre)| !(centre.grid && self.short_of_power(owner)))
            .map(|(owner, centre)| (owner, centre.unit))
            .collect();
        let changed: Vec<(u32, bool)> = (self.units.iter().filter(needs))
            .map(|u| (u.id, supplied.contains(&(u.owner, u.kind))))
            .filter(|(id, active)| *active == p.off.contains(id))
            .collect();
        for &(id, active) in &changed {
            if active {
                self.powered.off.remove(&id);
            } else {
                self.powered.off.insert(id);
                let water = self.ground_unit(id).is_some_and(|u| self.on_water(u));
                let Some(u) = self.interrupt_unit(id) else {
                    continue;
                };
                garrison::stop_entry(u);
                u.set_attack_target(None);
                u.attack_ground = None;
                u.guard = None;
                u.passing = None;
                u.burst = None;
                u.kept = None;
                u.hover_motion = None;
                if water {
                    u.hp = 0;
                }
                self.walls.ordered_hunters.remove(&id);
            }
            let Some(u) = self.units.iter().find(|u| u.id == id) else {
                continue;
            };
            let (kind, x, y) = (u.kind, u.x, u.y);
            self.events.push(Event::UnitPowerChanged {
                id,
                kind,
                x,
                y,
                active,
            });
        }
        if !changed.is_empty() {
            self.reap_dead();
        }
    }

    pub(crate) fn validate_powered(&self) -> Result<(), SaveError> {
        let p = &self.powered;
        require(
            p.empty() || !self.uses_legacy_kernels(),
            "powered units on legacy kernels",
        )?;
        require(
            p.centres.values().all(|c| p.units.contains(&c.unit)),
            "a centre for no powered unit",
        )?;
        for &id in &p.off {
            require(
                self.ground_unit(id).is_some_and(|u| {
                    p.units.contains(&u.kind)
                        && !self.on_water(u)
                        && u.target.is_none()
                        && u.path.is_empty()
                        && u.attack.is_none()
                        && u.attack_ground.is_none()
                        && u.guard.is_none()
                        && u.passing.is_none()
                        && u.drive_turn.is_none()
                        && u.drive_leg.is_none()
                        && u.burst.is_none()
                        && u.hover_motion.is_none()
                }),
                "a unit without power that does something",
            )?;
        }
        Ok(())
    }
}
