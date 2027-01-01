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
    pub purifiers: BTreeMap<u16, Purifier>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plants: BTreeMap<u16, Plant>,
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
}

impl Support {
    pub(crate) fn empty(&self) -> bool {
        self.purifiers.is_empty()
            && self.plants.is_empty()
            && self.clones.is_empty()
            && self.reactors.is_empty()
            && self.grinders.is_empty()
            && self.orders.is_empty()
            && self.inside.is_empty()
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
            if let Some(value) = t
                .soylent
                .filter(|v| (0..=crate::save::MAX_STAT).contains(v))
            {
                support.soylent.insert(kind, value);
            }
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
        let vats: Vec<(u32, (u16, u16), (u16, u16))> = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0 && self.support.clones.contains(&b.kind))
            .map(|b| (b.id, b.cell, b.size))
            .collect();
        let mut made = Vec::new();
        for (vats_id, cell, size) in vats {
            let Some(exit) = self.exit_cell(spec.loco, cell, size) else {
                continue;
            };
            let id = self.spawn_owned(kind, spec, exit, owner);
            self.events.push(crate::Event::Cloned {
                id,
                kind,
                vats: vats_id,
            });
            made.push(id);
        }
        made
    }

    /// Whether `u` may walk into `b` for a support effect: an own ground
    /// unit with no passengers for a grinder, in a match that has one.
    pub fn can_enter_support(&self, u: &crate::Unit, b: &crate::Building) -> bool {
        if b.hp <= 0 || u.hp <= 0 || u.owner != b.owner || u.master().is_some() {
            return false;
        }
        if self.support.grinders.contains(&b.kind) {
            return matches!(
                u.loco,
                crate::terrain::Loco::Foot | crate::terrain::Loco::Track
            ) && !u.walking_out()
                && self.passengers(u.id).is_empty();
        }
        if let Some(r) = self.support.reactors.get(&b.kind) {
            return u.loco == crate::terrain::Loco::Foot
                && !u.walking_out()
                && self.support_occupants(b.id).len() < usize::from(r.capacity);
        }
        false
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
            } else {
                self.events.push(crate::Event::Died { id: u.id });
            }
        }
    }

    pub(crate) fn order_support_entry(&mut self, id: u32, building: u32) -> bool {
        let Some(index) = self.units.iter().position(|u| u.id == id) else {
            return false;
        };
        let u = &self.units[index];
        let Some(host) = self.buildings.iter().find(|b| b.id == building) else {
            return false;
        };
        if !self.can_enter_support(u, host) {
            return false;
        }
        let Some(path) = self.routes().approach_path(u, host) else {
            return false;
        };
        self.start_approach(index, path);
        let id = self.units[index].id;
        self.engineers.orders.remove(&id);
        self.transports.orders.remove(&id);
        self.garrisons.orders.remove(&id);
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
        guest.attack = None;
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
            let u = &self.units[i];
            if !self.can_enter_support(u, &host)
                || u.walking_out()
                || !crate::beside_footprint(host.cell, host.size, crate::garrison::cell(u))
                || !u.path.is_empty()
            {
                if self.can_enter_support(u, &host) {
                    self.support.orders.insert(id, building);
                } else {
                    crate::garrison::stop_entry(&mut self.units[i]);
                }
                continue;
            }
            if self.support.reactors.contains_key(&host.kind) {
                let kind = self.units[i].kind;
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
            if self.support.grinders.contains(&host.kind) {
                let unit = self.take_inside(i);
                let value = self
                    .support
                    .soylent
                    .get(&unit.kind)
                    .copied()
                    .unwrap_or(0)
                    .max(0);
                let economy = self.economies.entry(unit.owner).or_default();
                economy.add_credits(value);
                let total = economy.credits;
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
        for p in self.support.purifiers.values() {
            require(
                (Decimal::ZERO..=Decimal::from_int(10)).contains(&p.bonus),
                "invalid purifier",
            )?;
        }
        for (&id, &host) in &self.support.orders {
            let unit = self.units.iter().find(|u| u.id == id);
            let host_b = self.buildings.iter().find(|b| b.id == host);
            require(
                unit.is_some_and(|u| host_b.is_some_and(|b| self.can_enter_support(u, b))),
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
                            && seen.insert(u.id)
                    }),
                "invalid support occupants",
            )?;
        }
        for r in self.support.reactors.values() {
            require(
                (1..=16).contains(&r.capacity)
                    && (0..=crate::save::MAX_STAT).contains(&r.extra_power),
                "invalid bio reactor",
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
