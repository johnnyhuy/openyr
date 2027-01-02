//! Production queues: each owner's factories turn credits into units.
//!
//! Observed RA2 behaviour this follows: the cost is drawn from the
//! credit pool gradually as the build progresses (not up front), the
//! build halts while the pool cannot cover the next slice, a queue
//! builds one item at a time per factory kind, cancelling refunds what
//! was spent, and low power slows progress by the production factor.
//! A queue with no live factory building of its kind does not progress.
//! Structures build at the construction yard and, once done, wait at the
//! head of their queue until placed on the map (`Command::PlaceProduced`).
//!
//! Each owner has a separate credit pool and independent factory queues.

use crate::combat::WeaponSpec;
use crate::{terrain::Loco, Fix, Role};
use std::num::NonZeroU32;

/// One production queue. Both construction queues use the same yard.
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum Factory {
    /// War factory: vehicles.
    Vehicle,
    /// Barracks: infantry.
    Infantry,
    /// Structures awaiting manual placement.
    Building,
    /// Defences have a separate clock and also await manual placement.
    Defence,
    /// Shipyard: naval vessels.
    Naval,
    /// Airfield / helipad: aircraft.
    Aircraft,
}

impl Factory {
    // Keep prior discriminants and payment priority stable.
    pub const ALL: [Factory; 6] = [
        Self::Vehicle,
        Self::Infantry,
        Self::Building,
        Self::Defence,
        Self::Naval,
        Self::Aircraft,
    ];

    pub fn uses_yard(self) -> bool {
        matches!(self, Self::Building | Self::Defence)
    }

    /// Each yard queue can hold one order, including a held or finished one.
    pub fn yard_queue_full(self, orders: &[BuildOrder]) -> bool {
        self.uses_yard() && orders.iter().any(|o| o.factory == self)
    }

    /// Old setup fingerprints describe the physical host of each order.
    pub fn setup_host(self) -> Self {
        if self.uses_yard() {
            Self::Building
        } else {
            self
        }
    }

    /// The building role that hosts this queue.
    pub fn role(self) -> Role {
        match self {
            Factory::Vehicle => Role::WarFactory,
            Factory::Infantry => Role::Barracks,
            Factory::Building | Factory::Defence => Role::ConstructionYard,
            Factory::Naval => Role::Shipyard,
            Factory::Aircraft => Role::Airfield,
        }
    }
}

/// Retail slave-miner roster copied onto a structure that gathers with slaves.
/// Counts and rates are bounded before they reach the sim.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SlaveSpec {
    pub kind: u16,
    pub unit: UnitSpec,
    /// `SlavesNumber=`, already clamped to 1..=16.
    pub count: u8,
    /// `SlaveReloadRate=` ticks between releases.
    pub reload: u32,
    /// `SlaveRegenRate=` ticks before a lost slave can return.
    pub regen: u32,
    /// `Storage=` bails on the slave.
    pub capacity: u8,
    /// `HarvestRate=` ticks to take one bail.
    pub gather_ticks: u32,
}

impl SlaveSpec {
    /// Reject a roster that could not have come from the bounded rules reader.
    pub fn sane(&self) -> bool {
        (1..=16).contains(&self.count)
            && (1..=10_000).contains(&self.reload)
            && (1..=10_000).contains(&self.regen)
            && (1..=crate::HARVESTER_CAPACITY).contains(&self.capacity)
            && (1..=10_000).contains(&self.gather_ticks)
            && self.unit.hp > 0
            && self.unit.hp <= i64::from(i32::MAX)
    }
}

pub(crate) fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

pub(crate) fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

/// Everything the sim needs to spawn a produced unit.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UnitSpec {
    pub loco: Loco,
    pub speed: Fix,
    pub hp: i64,
    pub armor: u8,
    pub weapon: Option<WeaponSpec>,
    /// `Role::Harvester` units start their harvest loop on exit.
    pub role: Role,
}

/// Everything the sim needs to put a structure on the map.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BuildingSpec {
    /// Footprint in cells.
    pub w: u16,
    pub h: u16,
    pub hp: i64,
    pub armor: u8,
    /// Positive = produced, negative = drained.
    pub power: i64,
    pub role: Role,
    /// Rules `Adjacent=`: the most empty cells allowed between the
    /// footprint and a base building of the same owner.
    pub adjacent: u8,
    /// Rules `BaseNormal=`: whether it lets later buildings place
    /// against it (defences and walls do not).
    pub base_normal: bool,
    /// Rules `FreeUnit=`: a unit (kind tag, spec) that rolls out beside
    /// the building once it is placed.
    pub free_unit: Option<(u16, UnitSpec)>,
    /// `Enslaves=` roster. Absent for ordinary structures, and omitted from
    /// saves that never used it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slaves: Option<SlaveSpec>,
    /// Rules `WaterBound=yes` or `Naval=yes`: must stand on water tiles.
    #[serde(default, skip_serializing_if = "is_false")]
    pub water_bound: bool,
}

/// What a build order turns into when done.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    /// Rolls out of the factory by itself.
    Unit(UnitSpec),
    /// Waits for the player to place it.
    Building(BuildingSpec),
}

impl Product {
    /// Omit presentation metadata from the legacy setup compatibility key.
    pub fn without_weapon_source(mut self) -> Self {
        let unit = match &mut self {
            Self::Unit(unit) => Some(unit),
            Self::Building(building) => building.free_unit.as_mut().map(|(_, unit)| unit),
        };
        if let Some(weapon) = unit.and_then(|unit| unit.weapon.as_mut()) {
            weapon.source = None;
        }
        if let Self::Building(building) = &mut self {
            if let Some(weapon) = building
                .slaves
                .as_mut()
                .and_then(|slaves| slaves.unit.weapon.as_mut())
            {
                weapon.source = None;
            }
        }
        self
    }
}

/// One queued build. `kind` is a caller-chosen type index (the UI's
/// buildable slot) echoed back in events.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BuildOrder {
    pub factory: Factory,
    pub kind: u16,
    pub product: Product,
    pub cost: i64,
    /// Build time in ticks at full speed (>= 1).
    pub ticks: u32,
    /// Progress in 1/256 ticks; done at `ticks * 256`.
    pub progress: i64,
    /// Credits drawn so far.
    pub paid: i64,
    /// Explicit player suspension, separate from credit/power/factory stalls.
    #[serde(default, skip_serializing_if = "is_false")]
    pub held: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

impl BuildOrder {
    pub fn total(&self) -> i64 {
        i64::from(self.ticks.max(1)) * 256
    }

    /// Progress as (done, total) for UI clocks.
    pub fn fraction(&self) -> (i64, i64) {
        (self.progress, self.total())
    }

    /// Advance by one tick at `factor` if `credits` covers the slice.
    /// Held and finished orders draw zero. Only an unaffordable payment returns None.
    pub(crate) fn advance(&mut self, factor: Fix, credits: i64) -> Option<i64> {
        let total = self.total();
        if self.held || self.progress >= total {
            return Some(0);
        }
        let step = i64::from(factor.raw()).max(1);
        let next = (self.progress + step).min(total);
        let due = (i128::from(self.cost.max(0)) * i128::from(next) / i128::from(total)) as i64;
        let delta = due - self.paid;
        if delta > credits {
            return None;
        }
        self.progress = next;
        self.paid = due;
        Some(delta)
    }

    pub fn done(&self) -> bool {
        self.progress >= self.total()
    }
}

/// Shared queue edits for tick application and pending UI intent previews.
/// A cancellation reports the paid amount so the caller can refund it.
pub(crate) fn apply(queue: &mut Vec<BuildOrder>, command: crate::Command) -> Option<crate::Event> {
    use crate::{Command, Event};
    match command {
        Command::Produce {
            factory,
            kind,
            product,
            cost,
            ticks,
        } => {
            if factory.yard_queue_full(queue) {
                return None;
            }
            queue.push(BuildOrder {
                factory,
                kind,
                product,
                cost: cost.max(0),
                ticks: ticks.max(1),
                progress: 0,
                paid: 0,
                held: false,
            });
        }
        Command::HoldProduce {
            factory,
            kind,
            held,
        } => {
            if let Some(order) = queue
                .iter_mut()
                .find(|o| o.factory == factory)
                .filter(|o| o.kind == kind && !o.done() && o.held != held)
            {
                order.held = held;
                if held {
                    return Some(Event::ProductionHeld);
                }
            }
        }
        Command::CancelProduce { factory, kind } => {
            let held_head = queue
                .iter()
                .position(|o| o.factory == factory)
                .filter(|&i| queue[i].kind == kind && queue[i].held);
            if let Some(i) = held_head.or_else(|| {
                queue
                    .iter()
                    .rposition(|o| o.factory == factory && o.kind == kind)
            }) {
                return Some(Event::ProductionCancelled {
                    refund: queue.remove(i).paid,
                });
            }
        }
        _ => {}
    }
    None
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Rollout {
    pub factory: u32,
    pub door: (u16, u16),
}

impl Rollout {
    fn start(self) -> (u16, u16) {
        (self.door.0 - 2, self.door.1)
    }
}

impl crate::Unit {
    /// A save on the production tick still owes the first movement sound.
    pub fn rollout_started(&self) -> bool {
        self.rollout
            .is_some_and(|r| self.x > crate::garrison::centre(r.start()).0)
    }
}

impl crate::Sim {
    /// Install a capacity for new matches, after computing the setup key.
    pub fn configure_production_queue_limit(&mut self, waiting: Option<i32>) {
        self.player_queue_capacity = waiting
            .filter(|_| !self.uses_legacy_kernels())
            .and_then(|n| u32::try_from(n).ok())
            .and_then(|n| NonZeroU32::new(n + 1));
    }

    pub fn has_production_queue_limit(&self) -> bool {
        self.player_queue_capacity.is_some()
    }

    pub fn unit_queue_full(&self, factory: Factory) -> bool {
        self.unit_queue_full_with(factory, self.production())
    }

    pub(crate) fn unit_queue_full_with(&self, factory: Factory, orders: &[BuildOrder]) -> bool {
        !factory.uses_yard()
            && self.player_queue_capacity.is_some_and(|capacity| {
                orders
                    .iter()
                    .filter(|o| o.factory == factory)
                    .nth((capacity.get() - 1) as usize)
                    .is_some()
            })
    }

    pub(super) fn produce_unit(
        &mut self,
        owner: u8,
        order: &BuildOrder,
        spec: &UnitSpec,
        factory: u32,
        origin: (u16, u16),
        size: (u16, u16),
    ) -> Option<u32> {
        let loco = spec.loco;
        if order.factory == Factory::Vehicle
            && size == (5, 3)
            && matches!(loco, Loco::Track | Loco::Hover)
            && spec.speed > Fix::ZERO
            && self
                .terrain
                .as_ref()
                .is_some_and(|g| g.rolls_from_factory())
        {
            return self.roll_vehicle(owner, order.kind, spec, factory, origin);
        }

        // Other foundations and older saves retain their existing exit search.
        if order.factory != Factory::Infantry
            || loco != Loco::Foot
            || size != (3, 2)
            || !self
                .terrain
                .as_ref()
                .is_some_and(|g| g.uses_infantry_routes())
        {
            let cell = self.exit_cell(loco, origin, size)?;
            return Some(self.spawn_owned(order.kind, spec, cell, owner));
        }

        let door = (i32::from(origin.0) + 1, i32::from(origin.1) + 1);
        let mut free = [(0, 0); 3];
        let mut count = 0;
        for dx in -1..=1 {
            if let Some(c) = self.standable_exit(loco, door.0 + dx, door.1 + 1) {
                free[count] = c;
                count += 1;
            }
        }
        let walks = self.terrain.as_ref().is_some_and(|g| g.walks_from_door());
        let exit = match count {
            // A recruit cannot cross a sealed perimeter to reach an open
            // tile in the wider search used by older movement profiles.
            0 if walks => crate::footprint_perimeter(origin, size)
                .filter_map(|(x, y)| self.standable_exit(loco, x.into(), y.into()))
                // Retain the ring search order for reachable exits.
                .min_by_key(|&(x, y)| {
                    let radius = (i32::from(x) - door.0)
                        .abs()
                        .max((i32::from(y) - door.1 - 1).abs());
                    (radius, y, x)
                })?,
            0 => self.exit_cell(loco, origin, size)?,
            1 => free[0],
            _ => free[self.next_random() as usize % count],
        };
        let id = self.spawn_owned(order.kind, spec, exit, owner);
        // A ring fallback can be on the opposite side of the building.
        // Only walk directly to an adjacent, reserved front cell.
        if count > 0 && spec.speed > Fix::ZERO && spec.role == Role::Combat && walks {
            let u = self.units.last_mut().unwrap();
            let (tx, ty) = (u.x, u.y);
            (u.x, u.y) = crate::garrison::centre((door.0 as u16, door.1 as u16));
            u.align_for_move(tx, ty, 0);
            u.landing = Some(exit);
        } else if let (Some(grid), Some(sight)) = (&self.terrain, &mut self.exploration) {
            sight.remember_passage(grid, owner, order.kind, door);
        }
        Some(id)
    }

    fn roll_vehicle(
        &mut self,
        owner: u8,
        kind: u16,
        spec: &UnitSpec,
        factory: u32,
        origin: (u16, u16),
    ) -> Option<u32> {
        // A paid order waits for the previous hull to clear this ramp.
        if self
            .units
            .iter()
            .any(|u| u.rolling_out_of() == Some(factory))
        {
            return None;
        }
        let door = (origin.0.checked_add(4)?, origin.1.checked_add(1)?);
        let x = i32::from(door.0) + 1;
        let y = i32::from(door.1);
        // A tank rolls over a fence in front of the door.
        let mover = self.kind_mover(kind, spec.loco);
        let mut free = [(0, 0); 3];
        let mut count = 0;
        for dy in -1..=1 {
            if let Some(cell) = self.standable_exit(mover, x, y + dy) {
                free[count] = cell;
                count += 1;
            }
        }
        let landing = match count {
            0 => {
                // Make room one cell further along the ramp. Leave hostile
                // units, active orders, deactivated units and impassable ground alone.
                if let Some(u) = self.units.iter().position(|u| {
                    u.owner == owner
                        && u.held_cell() == (x, y)
                        && matches!(u.loco, Loco::Track | Loco::Hover)
                        && !self.is_deactivated(u.id)
                        && u.role == Role::Combat
                        && u.speed > Fix::ZERO
                        && !u.walking_out()
                        && !u.deploying()
                        && !self.transports.unloading.contains(&u.id)
                        && !self.transports.exit_turns.contains(&u.id)
                        && u.path.is_empty()
                        && u.target.is_none()
                        && u.attack.is_none()
                        && u.guard.is_none()
                }) {
                    let blocker_mover = self.mover(&self.units[u]);
                    if let Some(clear) = self.standable_exit(blocker_mover, x + 1, y) {
                        self.units[u].target = Some(crate::garrison::centre(clear));
                    }
                }
                return None;
            }
            1 => free[0],
            _ => free[self.next_random() as usize % count],
        };
        let ramp = Rollout { factory, door };
        let id = self.spawn_owned(kind, spec, ramp.start(), owner);
        let u = self.units.last_mut().unwrap();
        let (tx, ty) = crate::garrison::centre(door);
        u.align_for_move(tx, ty, 0);
        u.landing = Some(landing);
        u.rollout = Some(ramp);
        Some(id)
    }
}

#[cfg(test)]
mod rollout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn order(cost: i64, ticks: u32) -> BuildOrder {
        BuildOrder {
            factory: Factory::Vehicle,
            kind: 0,
            product: Product::Unit(UnitSpec {
                loco: Loco::Track,
                speed: Fix::from_int(1),
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            }),
            cost,
            ticks,
            progress: 0,
            paid: 0,
            held: false,
        }
    }

    #[test]
    fn cost_is_drawn_gradually_and_sums_exactly() {
        let mut o = order(700, 441);
        let mut spent = 0;
        let mut n = 0;
        while !o.done() {
            spent += o.advance(Fix::ONE, i64::MAX).unwrap();
            n += 1;
        }
        assert_eq!((spent, n), (700, 441));
    }

    #[test]
    fn stalls_without_credits_and_slows_at_half_power() {
        let mut o = order(100, 10);
        assert_eq!(o.advance(Fix::ONE, 5), None);
        assert_eq!(o.progress, 0);
        let mut n = 0;
        while !o.done() {
            o.advance(Fix::from_raw(128), i64::MAX).unwrap();
            n += 1;
        }
        assert_eq!(n, 20);
    }
}

#[cfg(test)]
mod hold_tests;

#[cfg(test)]
mod recruit_tests;
