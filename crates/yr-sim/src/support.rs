//! Support buildings in new matches: purifiers, factory plants, cloning
//! vats, grinders and bio reactors. Saves without this table keep the
//! earlier behaviour exactly, so every map defaults to `None` and the
//! table is omitted from saves and hashes while it is empty.

use crate::{Factory, Sim};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reactor {
    pub capacity: u8,
    pub extra_power: i64,
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Support {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub purifiers: BTreeMap<u16, Decimal>,
    /// Infantry, vehicle, building and defence shares, in that order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plants: BTreeMap<u16, [Decimal; 4]>,
    /// Aircraft cost bonus for `FactoryPlant=yes` structures when not 1.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aircraft_plants: BTreeMap<u16, Decimal>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub clones: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reactors: BTreeMap<u16, Reactor>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub grinders: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub soylent: BTreeMap<u16, i64>,
    /// Units walking to a grinder or bio reactor, by unit id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub orders: BTreeMap<u32, u32>,
    /// Infantry inside a bio reactor, by building id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inside: BTreeMap<u32, Vec<crate::Unit>>,
    /// The side a soldier in a bio reactor goes back to when it comes out,
    /// by unit id. Only those who were under mind control have one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub homes: BTreeMap<u32, u8>,
}

impl Support {
    pub(crate) fn empty(&self) -> bool {
        self.purifiers.is_empty()
            && self.plants.is_empty()
            && self.aircraft_plants.is_empty()
            && self.clones.is_empty()
            && self.reactors.is_empty()
            && self.grinders.is_empty()
            && self.orders.is_empty()
            && self.inside.is_empty()
            && self.homes.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut crate::hash::Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"SUPPUR01"));
        h.write_u64(self.purifiers.len() as u64);
        for (&kind, bonus) in &self.purifiers {
            h.write_u64(u64::from(kind));
            h.write_i64(bonus.units());
        }
        if !self.clones.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPCLN01"));
            h.write_u64(self.clones.len() as u64);
            for &kind in &self.clones {
                h.write_u64(u64::from(kind));
            }
        }
        if !self.grinders.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPGRN01"));
            h.write_u64(self.grinders.len() as u64);
            for &kind in &self.grinders {
                h.write_u64(u64::from(kind));
            }
            h.write_u64(self.soylent.len() as u64);
            for (&kind, &value) in &self.soylent {
                h.write_u64(u64::from(kind));
                h.write_i64(value);
            }
        }
        if !self.reactors.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPBIO01"));
            h.write_u64(self.reactors.len() as u64);
            for (&kind, r) in &self.reactors {
                h.write_u64(u64::from(kind));
                h.write_u64(u64::from(r.capacity));
                h.write_i64(r.extra_power);
            }
        }
        if !self.orders.is_empty() || !self.inside.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPORD01"));
            h.write_u64(self.orders.len() as u64);
            for (&id, &host) in &self.orders {
                h.write_u64(u64::from(id));
                h.write_u64(u64::from(host));
            }
            h.write_u64(self.inside.len() as u64);
            for (&host, group) in &self.inside {
                h.write_u64(u64::from(host));
                h.write_u64(group.len() as u64);
                for u in group {
                    crate::hash::unit(h, u);
                }
            }
        }
        if !self.homes.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPHOM01"));
            h.write_u64(self.homes.len() as u64);
            for (&id, &side) in &self.homes {
                h.write_u64(u64::from(id));
                h.write_u64(u64::from(side));
            }
        }
        if !self.plants.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPPLT01"));
            h.write_u64(self.plants.len() as u64);
            for (&kind, bonuses) in &self.plants {
                h.write_u64(u64::from(kind));
                for bonus in bonuses {
                    h.write_i64(bonus.units());
                }
            }
        }
        if !self.aircraft_plants.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"SUPAIR01"));
            h.write_u64(self.aircraft_plants.len() as u64);
            for (&kind, bonus) in &self.aircraft_plants {
                h.write_u64(u64::from(kind));
                h.write_i64(bonus.units());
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
                // A type without its own refund is worth a share of its cost.
                let value = t.soylent.filter(|&v| v != 0).or_else(|| {
                    let share = rules.globals.refund_percent?;
                    (Decimal::ZERO..=Decimal::ONE)
                        .contains(&share)
                        .then(|| share.mul_int(t.cost.unwrap_or(0)))
                });
                if let Some(value) = value.filter(|v| (1..=crate::save::MAX_STAT).contains(v)) {
                    support.soylent.insert(kind, value);
                }
                continue;
            }
            if let (Some(bonus), true) = (bonus, t.ore_purifier == Some(true)) {
                support.purifiers.insert(kind, bonus);
            }
            if t.infantry_absorb == Some(true) {
                if let (Some(cap), Some(extra)) = (
                    t.passengers
                        .and_then(|n| u8::try_from(n).ok())
                        .filter(|n| (1..=16).contains(n)),
                    t.extra_power
                        .filter(|v| (0..=crate::save::MAX_STAT).contains(v)),
                ) {
                    support.reactors.insert(
                        kind,
                        Reactor {
                            capacity: cap,
                            extra_power: extra,
                        },
                    );
                }
            }
            if t.grinding == Some(true) {
                support.grinders.insert(kind);
            }
            if t.cloning == Some(true) {
                support.clones.insert(kind);
            }
            if t.factory_plant == Some(true) {
                support.plants.insert(
                    kind,
                    [
                        sane(t.infantry_cost_bonus),
                        sane(t.units_cost_bonus),
                        sane(t.buildings_cost_bonus),
                        sane(t.defenses_cost_bonus),
                    ],
                );
                let air_bonus = sane(t.aircraft_cost_bonus);
                if air_bonus != Decimal::ONE {
                    support.aircraft_plants.insert(kind, air_bonus);
                }
            }
        }
        self.support = support;
    }

    pub fn has_support(&self) -> bool {
        !self.support.empty()
    }

    /// What a delivery of `cargo` credits is worth to `owner`. Every
    /// standing purifier adds its own bonus, with or without power, and
    /// the fraction truncates.
    pub(crate) fn ore_value(&self, owner: u8, cargo: i64) -> i64 {
        let cargo = cargo.max(0);
        let bonus = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0 && b.packing.is_none())
            .filter_map(|b| self.support.purifiers.get(&b.kind))
            .fold(Decimal::ZERO, |sum, &bonus| sum.saturating_add(bonus));
        cargo
            .saturating_add(bonus.mul_int(cargo))
            .min(crate::save::MAX_STAT)
    }

    /// What `owner` pays for an order of `factory` at base `cost`. The
    /// first standing plant counts once, with or without power. Build time
    /// is unchanged, and an order keeps the price it queued at.
    pub fn support_cost(&self, owner: u8, factory: Factory, cost: i64) -> i64 {
        let cost = cost.max(0);
        if factory == Factory::Aircraft {
            let factor = self
                .buildings
                .iter()
                .filter(|b| b.owner == owner && b.hp > 0)
                .find_map(|b| self.support.aircraft_plants.get(&b.kind).copied())
                .unwrap_or(Decimal::ONE);
            return factor.mul_int(cost).max(0);
        }
        let slot = match factory {
            Factory::Infantry => 0,
            Factory::Vehicle | Factory::Naval => 1,
            Factory::Building => 2,
            Factory::Defence => 3,
            Factory::Aircraft => unreachable!(),
        };
        let factor = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0)
            .find_map(|b| self.support.plants.get(&b.kind))
            .map_or(Decimal::ONE, |bonuses| bonuses[slot]);
        factor.mul_int(cost).max(0)
    }

    /// Spawn a free copy of a finished infantry order at every live
    /// cloning building of `owner`, in building id order. A vat with no
    /// free exit loses only its own copy.
    pub(crate) fn clone_infantry(
        &mut self,
        owner: u8,
        kind: u16,
        spec: &crate::UnitSpec,
    ) -> Vec<u32> {
        if self.support.clones.is_empty() {
            return Vec::new();
        }
        let vats: Vec<crate::Building> = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0 && self.support.clones.contains(&b.kind))
            .cloned()
            .collect();
        let mut made = Vec::new();
        for at in vats {
            let Some(exit) = self.exit_cell(spec.loco, at.cell, at.size) else {
                continue;
            };
            let id = self.spawn_owned(kind, spec, exit, owner);
            self.events.push(crate::Event::Cloned {
                id,
                kind,
                vats: at.id,
            });
            made.push(id);
        }
        made
    }

    /// Whether `u` may walk into `b` for a support effect: an own ground
    /// unit for a grinder, an own soldier for a reactor with room, an own
    /// vehicle for a repair depot that can do something for it, or, in a
    /// match without repairs, one with a parasite in it.
    pub fn can_enter_support(&self, u: &crate::Unit, b: &crate::Building) -> bool {
        self.support_entry(u, b, false)
    }

    /// Whether an order already given to enter `b` still makes sense. The
    /// unit may be finishing a drive off another dock, and a bomb on it
    /// counts even if its side has lost sight of it.
    pub(crate) fn keeps_support_order(&self, u: &crate::Unit, b: &crate::Building) -> bool {
        self.support_entry(u, b, true)
    }

    fn support_entry(&self, u: &crate::Unit, b: &crate::Building, keeping: bool) -> bool {
        if b.hp <= 0
            || u.hp <= 0
            || u.owner != b.owner
            || u.master().is_some()
            || u.stance.is_some()
            || self.is_deactivated(u.id)
        {
            return false;
        }
        if let Some(bay) = self.bay(b.kind) {
            return self.dock_takes(u, bay, keeping);
        }
        if self.support.grinders.contains(&b.kind) {
            return matches!(
                u.loco,
                crate::terrain::Loco::Foot
                    | crate::terrain::Loco::Track
                    | crate::terrain::Loco::Hover
            ) && (keeping || !u.walking_out());
        }
        if let Some(r) = self.support.reactors.get(&b.kind) {
            return u.loco == crate::terrain::Loco::Foot
                && !u.walking_out()
                && self.support_occupants(b.id).len() < usize::from(r.capacity);
        }
        self.is_depot(b.kind) && self.parasite_in(u.id).is_some() && !u.walking_out()
    }

    pub fn support_occupants(&self, building: u32) -> &[crate::Unit] {
        self.support
            .inside
            .get(&building)
            .map_or(&[], Vec::as_slice)
    }

    pub fn can_evacuate_support(&self, b: &crate::Building) -> bool {
        b.owner == crate::OWNER_PLAYER && !self.support_occupants(b.id).is_empty()
    }

    pub(crate) fn reactor_power(&self, b: &crate::Building) -> i64 {
        self.support.reactors.get(&b.kind).map_or(0, |r| {
            r.extra_power * self.support_occupants(b.id).len() as i64
        })
    }

    pub(crate) fn evacuate_support(&mut self, building: u32) {
        let Some(host) = self.buildings.iter().find(|b| b.id == building).cloned() else {
            return;
        };
        let Some(group) = self.support.inside.remove(&building) else {
            return;
        };
        for mut u in group {
            let home = self.support.homes.remove(&u.id);
            let dest = crate::footprint_perimeter(host.cell, host.size)
                .find(|&cell| self.free_exit(cell))
                .or_else(|| self.exit_cell(crate::terrain::Loco::Foot, host.cell, host.size));
            if let Some(dest) = dest {
                (u.x, u.y) = crate::garrison::centre(dest);
                let (id, kind) = (u.id, u.kind);
                let at = self.units.partition_point(|o| o.id < u.id);
                self.units.insert(at, u);
                self.events.push(crate::Event::Absorbed {
                    id,
                    kind,
                    building,
                    entered: false,
                });
                if let Some(home) = home {
                    self.send_home(id, home);
                }
            } else {
                let (x, y) = host.centre();
                self.die_inside(&u, x, y);
            }
        }
    }

    pub(crate) fn order_support_entry(&mut self, id: u32, building: u32) -> bool {
        let Some(index) = self.units.iter().position(|u| u.id == id) else {
            return false;
        };
        // Already on that dock.
        if self.docked_at(id) == Some(building) {
            return true;
        }
        let u = &self.units[index];
        let Some(host) = self.buildings.iter().find(|b| b.id == building) else {
            return false;
        };
        if !self.can_enter_support(u, host) {
            return false;
        }
        // A vehicle on another dock plans from where it will come out.
        let path = match self.dock_way_out(id) {
            Some(exit) => {
                let mut out = u.clone();
                (out.x, out.y) = crate::garrison::centre(exit);
                out.landing = None;
                self.routes().approach_path(&out, host)
            }
            None => self.routes().approach_path(u, host),
        };
        let Some(path) = path else {
            return false;
        };
        if self.bay(host.kind).is_some() || self.docked_at(id).is_some() {
            // It comes off a dock, a miner stops mining and a carrier stops
            // letting people out.
            self.interrupt_route(id);
        }
        self.start_approach(index, path);
        let id = self.units[index].id;
        self.engineers.orders.remove(&id);
        self.transports.orders.remove(&id);
        self.garrisons.orders.remove(&id);
        self.demolitions.orders.remove(&id);
        self.bunkers.orders.remove(&id);
        self.support.orders.insert(id, building);
        true
    }

    /// Remove the unit at `i` from the field the way a transport boarding
    /// does: remember the entry, stop its walk, and clear every attacker
    /// that pointed at it.
    fn take_inside(&mut self, i: usize) -> crate::Unit {
        let id = self.units[i].id;
        let mut guest = self.units.remove(i);
        if let (Some(grid), Some(sight)) = (&self.terrain, &mut self.exploration) {
            sight.remember_entry(grid, &guest, None);
        }
        crate::garrison::stop_entry(&mut guest);
        guest.set_attack_target(None);
        guest.attack_ground = None;
        for other in &mut self.units {
            if other.attack == Some(id) {
                other.abandon_target();
            }
        }
        guest
    }

    pub(crate) fn admit_support(&mut self) {
        if self.support.orders.is_empty() {
            return;
        }
        for (id, building) in std::mem::take(&mut self.support.orders) {
            let Some(i) = self.units.iter().position(|u| u.id == id) else {
                continue;
            };
            let Some(host) = self
                .buildings
                .iter()
                .find(|b| b.id == building && b.hp > 0)
                .cloned()
            else {
                crate::garrison::stop_entry(&mut self.units[i]);
                continue;
            };
            if let Some(bay) = self.bay(host.kind) {
                if !self.keeps_support_order(&self.units[i], &host) {
                    crate::garrison::stop_entry(&mut self.units[i]);
                } else if !self.wait_at_dock(i, &host, bay) {
                    self.support.orders.insert(id, building);
                }
                continue;
            }
            let u = &self.units[i];
            if !self.keeps_support_order(u, &host)
                || u.walking_out()
                || !crate::beside_footprint(host.cell, host.size, crate::garrison::cell(u))
                || !u.path.is_empty()
            {
                if self.keeps_support_order(u, &host) {
                    self.support.orders.insert(id, building);
                } else {
                    crate::garrison::stop_entry(&mut self.units[i]);
                }
                continue;
            }
            if self.support.reactors.contains_key(&host.kind) {
                let kind = self.units[i].kind;
                if let Some(home) = self.shelter_mind(id) {
                    self.support.homes.insert(id, home);
                }
                let unit = self.take_inside(i);
                self.support.inside.entry(building).or_default().push(unit);
                self.events.push(crate::Event::Absorbed {
                    id,
                    kind,
                    building,
                    entered: true,
                });
                continue;
            }
            if self.is_depot(host.kind) {
                crate::garrison::stop_entry(&mut self.units[i]);
                self.cure(id);
                continue;
            }
            if self.support.grinders.contains(&host.kind) {
                let unit = self.take_inside(i);
                let riders = self.take_everybody_aboard(id);
                let value = std::iter::once(&unit)
                    .chain(&riders)
                    .filter_map(|u| self.support.soylent.get(&u.kind))
                    .sum();
                self.earn(unit.owner, value);
                for u in std::iter::once(&unit).chain(&riders) {
                    self.remember_side(u.id, u.owner);
                }
                let total = self.credits_of(unit.owner);
                self.events.push(crate::Event::Ground {
                    id: unit.id,
                    kind: unit.kind,
                    value,
                    total,
                    building,
                });
            }
        }
    }

    /// Forget orders aimed at a building that left, and let its reactor
    /// occupants out beside it.
    pub(crate) fn release_support(&mut self, building: &crate::Building) {
        if self.support.inside.contains_key(&building.id) {
            // The building may already be out of the list. Put a copy back
            // only for the exit search, then take it out again.
            let present = self.buildings.iter().any(|b| b.id == building.id);
            if !present {
                let at = self.buildings.partition_point(|b| b.id < building.id);
                self.buildings.insert(at, building.clone());
                self.evacuate_support(building.id);
                self.buildings.retain(|b| b.id != building.id);
            } else {
                self.evacuate_support(building.id);
            }
        }
        let stuck: Vec<u32> = self
            .support
            .orders
            .iter()
            .filter_map(|(&id, &host)| (host == building.id).then_some(id))
            .collect();
        for id in stuck {
            self.support.orders.remove(&id);
            if let Some(u) = self.units.iter_mut().find(|u| u.id == id) {
                crate::garrison::stop_entry(u);
            }
        }
    }

    pub(crate) fn validate_support(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        for bonus in self.support.purifiers.values() {
            require(
                (Decimal::ZERO..=Decimal::from_int(10)).contains(bonus),
                "invalid purifier",
            )?;
        }
        for (&id, &host) in &self.support.orders {
            let unit = self.units.iter().find(|u| u.id == id);
            let host_b = self.buildings.iter().find(|b| b.id == host);
            require(
                unit.is_some_and(|u| host_b.is_some_and(|b| self.keeps_support_order(u, b))),
                "invalid support entry order",
            )?;
        }
        let mut seen: std::collections::BTreeSet<u32> = self.units.iter().map(|u| u.id).collect();
        for (host, group) in &self.support.inside {
            let host_b = self.buildings.iter().find(|b| b.id == *host);
            require(
                host_b.is_some()
                    && !group.is_empty()
                    && host_b.is_some_and(|b| {
                        self.support
                            .reactors
                            .get(&b.kind)
                            .is_some_and(|r| group.len() <= usize::from(r.capacity))
                    })
                    && group.iter().all(|u| {
                        u.owner == host_b.unwrap().owner
                            && u.hp > 0
                            && u.loco == crate::terrain::Loco::Foot
                            && u.stance.is_none()
                            && seen.insert(u.id)
                    }),
                "invalid support occupants",
            )?;
        }
        require(
            self.support.homes.iter().all(|(id, &side)| {
                let mut inside = self.support.inside.values().flatten();
                inside.any(|u| u.id == *id && u.owner != side)
            }),
            "invalid side to go back to",
        )?;
        for r in self.support.reactors.values() {
            require(
                (1..=16).contains(&r.capacity)
                    && (0..=crate::save::MAX_STAT).contains(&r.extra_power),
                "invalid bio reactor",
            )?;
        }
        for bonuses in self.support.plants.values() {
            require(
                bonuses
                    .iter()
                    .all(|b| (Decimal::ZERO..=Decimal::from_int(10)).contains(b)),
                "invalid factory plant",
            )?;
        }
        for bonus in self.support.aircraft_plants.values() {
            require(
                (Decimal::ZERO..=Decimal::from_int(10)).contains(bonus) && *bonus != Decimal::ONE,
                "invalid aircraft factory plant",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
