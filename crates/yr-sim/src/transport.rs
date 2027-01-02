//! Reservations follow a moving carrier. Only arrival takes a unit off the map.
#[cfg(test)]
use crate::OWNER_PLAYER;
use crate::{
    garrison::{cell, centre, stop_entry},
    hash::{unit, Hasher},
    path,
    save::{require, SaveError},
    terrain::Loco,
    Event, Fix, Role, Sim, Unit, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

pub(crate) mod gunner;
pub(crate) mod open_topped;
use gunner::Gunners;

type Cell = (u16, u16);

// A carrier pointing along -y turns one eighth clockwise as the passenger
// leaves. The observed release is mid-turn. See docs/formats/rules.md.
const EXIT_TURN: u8 = 32;
// Use the centre of the observed 14 to 16 tick range. See passenger
// exit timing in docs/formats/rules.md.
const DEFAULT_RELEASE_TICKS: u32 = 15;
// Earlier saves can still have a longer countdown in progress.
const LEGACY_RELEASE_TICKS: u32 = 19;

fn release_ticks(rules: &Rules) -> u32 {
    // Convert millionths of a game minute, rounding up to a whole tick.
    rules
        .globals
        .unload_rate
        .and_then(|rate| u64::try_from(rate.units()).ok())
        .and_then(|units| units.checked_mul(60 * 15))
        .and_then(|scaled| u32::try_from(scaled.div_ceil(1_000_000)).ok())
        .filter(|&ticks| ticks > 0)
        .unwrap_or(DEFAULT_RELEASE_TICKS)
}

struct Exit {
    first: Cell,
    onward: Option<(Fix, Fix)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seats {
    capacity: u8,
    limit: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransportRules {
    sizes: BTreeMap<u16, u8>,
    carriers: BTreeMap<u16, Seats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_ticks: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gunners: Option<Gunners>,
}

impl TransportRules {
    pub(crate) fn has_carrier(&self, kind: u16) -> bool {
        self.carriers.contains_key(&kind)
    }

    pub(crate) fn has_passenger(&self, kind: u16) -> bool {
        self.sizes.contains_key(&kind)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Boarding {
    carrier: u32,
    goal: Cell,
    // The walker follows the carrier without claiming space twice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    waiting: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transports {
    rules: Option<TransportRules>,
    pub orders: BTreeMap<u32, Boarding>,
    pub inside: BTreeMap<u32, Vec<Unit>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unloading: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub exit_turns: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    release_wait: BTreeMap<u32, u32>,
}

impl Transports {
    pub(crate) fn empty(&self) -> bool {
        self.rules.is_none()
            && self.orders.is_empty()
            && self.inside.is_empty()
            && self.unloading.is_empty()
            && self.exit_turns.is_empty()
            && self.release_wait.is_empty()
    }

    pub(super) fn cancel_unload(&mut self, id: u32) {
        self.unloading.remove(&id);
        self.exit_turns.remove(&id);
        self.release_wait.remove(&id);
    }

    pub(crate) fn same_carrier(&self, a: u32, b: u32) -> bool {
        self.orders
            .get(&a)
            .is_some_and(|o| self.approaching(b, o.carrier))
    }

    fn approaching(&self, id: u32, carrier: u32) -> bool {
        self.orders.get(&id).is_some_and(|o| o.carrier == carrier)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        let Some(rules) = &self.rules else { return };
        h.write_u64(0x5345_4154);
        h.write_u64(rules.sizes.len() as u64);
        for (&kind, &size) in &rules.sizes {
            h.write_u64(kind.into());
            h.write_u64(size.into());
        }
        h.write_u64(rules.carriers.len() as u64);
        for (&kind, seats) in &rules.carriers {
            h.write_u64(kind.into());
            h.write_u64(seats.capacity.into());
            h.write_u64(seats.limit.into());
        }
        if let Some(ticks) = rules.release_ticks {
            h.write_u64(u64::from_be_bytes(*b"EXITRATE"));
            h.write_u64(ticks.into());
        }
        if let Some(gunners) = &rules.gunners {
            gunners.hash(h);
        }
        h.write_u64(self.orders.len() as u64);
        for (&id, o) in &self.orders {
            h.write_u64(id.into());
            h.write_u64(o.carrier.into());
            h.write_u64(o.goal.0.into());
            h.write_u64(o.goal.1.into());
            if o.waiting {
                h.write_u64(0x5741_4954);
            }
        }
        if !self.unloading.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"UNLOADID"));
            h.write_u64(self.unloading.len() as u64);
            for &carrier in &self.unloading {
                h.write_u64(carrier.into());
            }
        }
        if !self.exit_turns.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"EXITTURN"));
            h.write_u64(self.exit_turns.len() as u64);
            for &id in &self.exit_turns {
                h.write_u64(id.into());
            }
        }
        if !self.release_wait.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"EXITWAIT"));
            h.write_u64(self.release_wait.len() as u64);
            for (&id, &ticks) in &self.release_wait {
                h.write_u64(id.into());
                h.write_u64(ticks.into());
            }
        }
        h.write_u64(self.inside.len() as u64);
        for (&id, group) in &self.inside {
            h.write_u64(id.into());
            h.write_u64(group.len() as u64);
            for guest in group {
                unit(h, guest);
            }
        }
    }
}

fn beside(grid: path::Grid<'_>, from: Cell, goal: Cell) -> bool {
    from == goal
        || (from.0.abs_diff(goal.0) <= 1
            && from.1.abs_diff(goal.1) <= 1
            && path::legal_step(grid, Loco::Foot, from, goal))
}

fn route_to_carrier(
    grid: path::Grid<'_>,
    start: Cell,
    goal: Cell,
    occupied: impl IntoIterator<Item = Cell>,
) -> Option<Vec<Cell>> {
    let arrived = |p| beside(grid, p, goal);
    if arrived(start) {
        return Some(Vec::new());
    }
    let avoid: Vec<_> = occupied.into_iter().collect();
    // Even a route onto the carrier's own tile must pass through a
    // usable neighbour. Skip the search if every approach is blocked.
    if !crate::footprint_perimeter(goal, (1, 1)).any(|p| {
        grid.passable(Loco::Foot, p.0, p.1)
            && arrived(p)
            && !avoid.contains(&p)
            && grid.may_reach(Loco::Foot, start, p)
    }) {
        return None;
    }
    path::find_path_until(grid, Loco::Foot, start, goal, &avoid, arrived)
}

fn available(u: &Unit, loco: Loco) -> bool {
    u.loco == loco
        && u.owner != OWNER_NEUTRAL
        && u.hp > 0
        && u.role == Role::Combat
        && u.master().is_none()
        && u.stance.is_none()
        && u.pending_yard.is_none()
        && u.speed > Fix::ZERO
}

impl Sim {
    pub fn configure_transports(&mut self, kinds: &[String], rules: &Rules) {
        if !self.transports.empty() {
            return;
        }
        let positive = |n: Option<i64>| u8::try_from(n?).ok().filter(|&n| n > 0);
        let mut table = TransportRules::default();
        for (i, id) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(id).filter(|t| t.defined))
            else {
                continue;
            };
            if t.kind == TechnoKind::Infantry {
                let size = t.passenger_size.or_else(|| t.ifv_mode.map(|_| 1));
                if let Some(size) = positive(size) {
                    table.sizes.insert(kind, size);
                }
            } else if t.ground_vehicle && t.deploys_into.is_none() && t.harvester != Some(true) {
                if let (Some(capacity), Some(limit)) =
                    (positive(t.passengers), positive(t.size_limit))
                {
                    table.carriers.insert(kind, Seats { capacity, limit });
                }
            }
        }
        if !table.sizes.is_empty() && !table.carriers.is_empty() {
            table.gunners = Gunners::resolve(&table, kinds, rules);
            table.release_ticks = Some(release_ticks(rules));
            self.transports.rules = Some(table);
        }
    }

    pub fn transport_rules(&self) -> Option<&TransportRules> {
        self.transports.rules.as_ref()
    }

    pub fn restore_transports(&mut self, expected: Option<&TransportRules>) -> bool {
        if self.transports.empty() {
            self.transports.rules = expected.cloned();
        }
        // The app checks the old state hash before filling in the missing
        // rate. Keep a wait already in progress, including its final tick.
        if let (Some(saved), Some(current)) = (&mut self.transports.rules, expected) {
            if saved.sizes == current.sizes && saved.carriers == current.carriers {
                if saved.release_ticks.is_none() {
                    saved.release_ticks = current.release_ticks;
                }
                if saved.gunners.is_none() {
                    saved.gunners.clone_from(&current.gunners);
                }
            }
        }
        self.transport_rules() == expected
    }

    pub(crate) fn ground_unit(&self, id: u32) -> Option<&Unit> {
        self.units
            .binary_search_by_key(&id, |u| u.id)
            .ok()
            .map(|i| &self.units[i])
    }

    /// A carrier can keep turning after its last passenger steps out.
    pub fn turning_to_unload(&self, id: u32) -> bool {
        self.transports.exit_turns.contains(&id)
    }

    pub fn passengers(&self, id: u32) -> &[Unit] {
        self.transports.inside.get(&id).map_or(&[], Vec::as_slice)
    }

    fn seats(&self, host: &Unit) -> Option<Seats> {
        if !(available(host, Loco::Track) || available(host, Loco::Hover))
            || self.mind.holds(host.id)
            || self.is_bunkered(host.id)
            || self.is_deactivated(host.id)
        {
            return None;
        }
        self.transport_rules()?.carriers.get(&host.kind).copied()
    }

    pub fn transport_capacity(&self, host: &Unit) -> Option<usize> {
        Some(self.seats(host)?.capacity.into())
    }

    pub fn passenger_size(&self, u: &Unit) -> Option<usize> {
        if !available(u, Loco::Foot) || self.mind_linked(u) {
            return None;
        }
        self.transport_rules()?
            .sizes
            .get(&u.kind)
            .copied()
            .map(usize::from)
    }

    /// Size of an infantry unit already riding inside `carrier_kind`. A
    /// mind controller inside an open-topped carrier may hold a victim.
    fn passenger_size_inside(&self, u: &Unit, carrier_kind: u16) -> Option<usize> {
        if !available(u, Loco::Foot)
            || self.mind.holds(u.id)
            || (!self.open_topped.is_carrier(carrier_kind) && self.mind_linked(u))
        {
            return None;
        }
        self.transport_rules()?
            .sizes
            .get(&u.kind)
            .copied()
            .map(usize::from)
    }

    pub fn occupied_seats(&self, host: &Unit) -> usize {
        self.passengers(host.id)
            .iter()
            .filter_map(|u| self.passenger_size_inside(u, host.kind))
            .sum()
    }

    fn empty_places(&self, host: &Unit) -> usize {
        self.transport_capacity(host)
            .unwrap_or(0)
            .saturating_sub(self.occupied_seats(host))
    }

    /// Places still available for a new reservation.
    pub fn free_seats(&self, host: &Unit) -> usize {
        let promised = self
            .transports
            .orders
            .iter()
            .filter(|(_, o)| o.carrier == host.id && !o.waiting)
            .filter_map(|(&id, _)| self.passenger_size(self.ground_unit(id)?))
            .sum();
        self.empty_places(host).saturating_sub(promised)
    }

    fn boarding_size(&self, u: &Unit, host: &Unit) -> Option<usize> {
        let size = self.passenger_size(u)?;
        (u.owner == host.owner
            && !self.transports.unloading.contains(&host.id)
            && size <= usize::from(self.seats(host)?.limit))
        .then_some(size)
    }

    pub fn boarding_group<'a>(
        &self,
        host: &Unit,
        walkers: impl Iterator<Item = &'a Unit>,
    ) -> Vec<u32> {
        self.routes().boarding_group(host, walkers)
    }
}

impl crate::Routes<'_> {
    fn boarding_path(&self, u: &Unit, host: &Unit) -> Option<Vec<Cell>> {
        let grid = self.grid(self.sim.terrain()?);
        let occupied = self
            .sim
            .units
            .iter()
            .filter(|o| {
                o.id != u.id
                    && o.loco != Loco::Fly
                    && self.knows(o)
                    && !self.sim.transports.approaching(o.id, host.id)
            })
            .map(cell);
        route_to_carrier(grid, cell(u), cell(host), occupied)
    }

    /// A promised seat still shows Enter until the passenger boards.
    /// Earlier movement profiles only admit as many walkers as will fit.
    pub fn boarding_group<'a>(
        &self,
        host: &Unit,
        walkers: impl Iterator<Item = &'a Unit>,
    ) -> Vec<u32> {
        let can_wait = self.sim.uses_field_timing();
        let mut free = if can_wait {
            self.sim.empty_places(host)
        } else {
            self.sim.free_seats(host)
        };
        walkers
            .filter_map(|u| {
                let cost = self.sim.boarding_size(u, host)?;
                if self.sim.transports.approaching(u.id, host.id) {
                    return Some(u.id);
                }
                if cost > free {
                    return None;
                }
                self.boarding_path(u, host)?;
                if !can_wait {
                    free -= cost;
                }
                Some(u.id)
            })
            .collect()
    }
}
impl Sim {
    pub(crate) fn order_boarding(&mut self, id: u32, carrier: u32) {
        let (Ok(i), Some(host)) = (
            self.units.binary_search_by_key(&id, |u| u.id),
            self.ground_unit(carrier),
        ) else {
            return;
        };
        let u = &self.units[i];
        let Some(size) = self.boarding_size(u, host) else {
            return;
        };
        if self.transports.approaching(id, carrier) {
            return;
        }
        let waiting = size > self.free_seats(host);
        if waiting && (!self.uses_field_timing() || size > self.empty_places(host)) {
            return;
        }
        let Some(route) = self.routes().boarding_path(u, host) else {
            return;
        };
        let goal = cell(host);
        self.cancel_entry(id);
        self.start_approach(i, route);
        self.transports.orders.insert(
            id,
            Boarding {
                carrier,
                goal,
                waiting,
            },
        );
    }

    /// Two walkers bound for the same vehicle can share a route. A waiter
    /// cannot free the last step until the reserved passenger gets aboard.
    pub(crate) fn try_boarding_detour(&mut self, i: usize, holder: u32, grid: &crate::TerrainGrid) {
        let walker = &self.units[i];
        let order = self.transports.orders[&walker.id];
        if order.waiting || !self.transports.orders[&holder].waiting {
            return;
        }
        // Try straight away, then use the normal retry interval if every
        // approach is blocked. Keep the reservation and the old route.
        if walker.blocked == 0 {
            let avoid = self.occupied_cells_except(i);
            if let Some(route) = route_to_carrier(grid.into(), cell(walker), order.goal, avoid) {
                self.start_approach(i, route);
                return;
            }
        }
        self.units[i].blocked = walker.blocked.saturating_add(1) % crate::BLOCKED_REPLAN_TICKS;
    }

    pub(crate) fn admit_passengers(&mut self) {
        if self.transports.orders.is_empty() {
            return;
        }
        // A stop or a new destination can free a place while others wait.
        // Allocate it once per carrier, breaking ties by stable walker ID.
        let mut free = BTreeMap::new();
        let ids: Vec<_> = self.transports.orders.keys().copied().collect();
        for id in ids {
            let mut order = self.transports.orders[&id];
            let carrier = order.carrier;
            let (Ok(i), Ok(h)) = (
                self.units.binary_search_by_key(&id, |u| u.id),
                self.units.binary_search_by_key(&carrier, |u| u.id),
            ) else {
                self.cancel_entry(id);
                continue;
            };
            let u = &self.units[i];
            let host = &self.units[h];
            let Some(size) = self.boarding_size(u, host) else {
                self.cancel_entry(id);
                continue;
            };
            if order.waiting {
                let available = free.entry(carrier).or_insert_with(|| self.free_seats(host));
                if size <= *available {
                    *available -= size;
                    order.waiting = false;
                    self.transports.orders.insert(id, order);
                }
            }
            let goal = cell(host);
            let kind = host.kind;
            if u.walking_out()
                || !self
                    .terrain
                    .as_ref()
                    .is_some_and(|grid| beside(grid.into(), cell(u), goal))
                || !u.path.is_empty()
            {
                if order.goal != goal || u.target.is_none() {
                    if let Some(route) = self.routes().boarding_path(u, host) {
                        self.start_approach(i, route);
                        self.transports
                            .orders
                            .insert(id, Boarding { goal, ..order });
                    } else {
                        self.cancel_entry(id);
                    }
                }
                continue;
            }
            if order.waiting {
                // Keep the order active at the door while the reserved walker travels.
                if order.goal != goal {
                    self.transports
                        .orders
                        .insert(id, Boarding { goal, ..order });
                }
                let u = &mut self.units[i];
                u.target = Some((u.x, u.y));
                continue;
            }
            self.transports.orders.remove(&id);
            let mut guest = self.units.remove(i);
            if let (Some(grid), Some(sight)) = (&self.terrain, &mut self.exploration) {
                sight.remember_entry(grid, &guest, None);
            }
            stop_entry(&mut guest);
            self.transports
                .inside
                .entry(carrier)
                .or_default()
                .push(guest);
            let clear_attack = self.is_repair_carrier(carrier)
                || self
                    .ground_unit(carrier)
                    .is_some_and(|host| self.has_suicide_weapon(host));
            if clear_attack {
                let host = self.units.iter_mut().find(|u| u.id == carrier).unwrap();
                if host.attack.is_some() {
                    host.set_attack_target(None);
                    stop_entry(host);
                }
            }
            self.events.push(Event::Passenger {
                carrier,
                kind,
                entered: true,
            });
            for other in &mut self.units {
                if other.attack == Some(id) {
                    other.set_attack_target(None);
                    stop_entry(other);
                }
            }
        }
        // A later ID may have filled the last place on this same tick.
        if !free.is_empty() {
            let stop: Vec<_> = self
                .transports
                .orders
                .iter()
                .filter_map(|(&id, o)| {
                    if !o.waiting {
                        return None;
                    }
                    let size = self.passenger_size(self.ground_unit(id)?)?;
                    (size > self.empty_places(self.ground_unit(o.carrier)?)).then_some(id)
                })
                .collect();
            for id in stop {
                self.cancel_entry(id);
            }
        }
    }

    fn exit_step(&self, from: Cell, direction: usize) -> Option<Cell> {
        Self::exit_step_on(self.terrain.as_ref()?, from, direction)
    }

    fn exit_step_on(terrain: &crate::TerrainGrid, from: Cell, direction: usize) -> Option<Cell> {
        let (dx, dy) = path::DIRS[direction];
        let dest = (
            from.0.checked_add_signed(dx as i16)?,
            from.1.checked_add_signed(dy as i16)?,
        );
        path::legal_step(terrain.into(), Loco::Foot, from, dest).then_some(dest)
    }

    fn passenger_destination(&self, owner: u8, dest: Cell) -> Option<(Fix, Fix)> {
        if !self.uses_field_timing() {
            return self.free_exit(dest).then(|| centre(dest));
        }
        let places = crate::movement::infantry_positions(dest);
        let taken = self.infantry_places_taken(owner, dest)?;
        // The upper pair fills first in the clear-ground observation.
        [1, 2, 0]
            .into_iter()
            .find(|&i| !taken[i])
            .map(|i| places[i])
    }

    // A full or blocked group moves clockwise around the carrier.
    // Keep the first one-step exit for a confined space.
    fn exit(&self, host: &Unit, facing: u8) -> Option<Exit> {
        let rear = usize::from(facing.wrapping_add(128 + 16) / 32);
        let mut short = None;
        for offset in 0..8 {
            let direction = (rear + offset) % 8;
            let Some(first) = self
                .exit_step(cell(host), direction)
                .filter(|&p| self.free_exit(p))
            else {
                continue;
            };
            let onward = self
                .exit_step(first, direction)
                .and_then(|p| self.passenger_destination(host.owner, p));
            if onward.is_some() {
                return Some(Exit { first, onward });
            }
            short.get_or_insert(Exit {
                first,
                onward: None,
            });
        }
        short
    }

    pub fn can_unload(&self, host: &Unit) -> bool {
        !self.passengers(host.id).is_empty()
            && self.docked_at(host.id).is_none()
            && self.seats(host).is_some()
            && self.exit(host, host.facing).is_some()
    }

    pub(crate) fn unload(&mut self, id: u32) {
        if self.transports.unloading.contains(&id)
            || !self
                .ground_unit(id)
                .is_some_and(|host| self.can_unload(host))
        {
            return;
        }
        let host = self.interrupt_unit(id).unwrap();
        stop_entry(host);
        host.set_attack_target(None);
        host.attack_ground = None;
        host.guard = None;
        if host.facing == 0 {
            self.transports.exit_turns.insert(id);
        }
        self.cancel_boarders(id);
        self.transports.unloading.insert(id);
    }

    /// A passenger reserves an adjacent stand and walks there at its own
    /// speed. Never release the next passenger through a walker in the doorway.
    pub(crate) fn release_passengers(&mut self) {
        // A release on the turning tick still uses the original rear, even
        // for an instant turn. Later ticks use the carrier's new heading.
        let mut turning = std::mem::take(&mut self.transports.exit_turns);
        turning.retain(|&id| {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                return false;
            };
            // Earlier saves kept completed turns until the last release.
            if self.units[i].facing == EXIT_TURN {
                return false;
            }
            let (rate, _) = self.exit_motion(i);
            if !self.units[i].turn_towards(EXIT_TURN, rate) {
                self.transports.exit_turns.insert(id);
            }
            true
        });
        for id in std::mem::take(&mut self.transports.unloading) {
            if let Some(wait) = self.transports.release_wait.get_mut(&id) {
                *wait -= 1;
                if *wait != 0 {
                    self.transports.unloading.insert(id);
                    continue;
                }
                self.transports.release_wait.remove(&id);
            }
            if self.units.iter().any(|u| u.exit_from == Some(id)) {
                self.transports.unloading.insert(id);
                continue;
            }
            let Some(host) = self.ground_unit(id) else {
                continue;
            };
            let facing = if turning.contains(&id) {
                if host.facing < EXIT_TURN / 2 {
                    self.transports.unloading.insert(id);
                    continue;
                }
                0
            } else {
                host.facing
            };
            let Some(Exit {
                first: dest,
                onward,
            }) = self.exit(host, facing)
            else {
                self.transports.exit_turns.remove(&id);
                continue;
            };
            let kind = host.kind;
            let origin = (host.x, host.y);
            let group = self.transports.inside.get_mut(&id).unwrap();
            let mut guest = group.pop().unwrap();
            if group.is_empty() {
                self.transports.inside.remove(&id);
            } else {
                self.transports.unloading.insert(id);
                if self.uses_field_timing() {
                    let ticks = self
                        .transport_rules()
                        .and_then(|rules| rules.release_ticks)
                        .unwrap_or(DEFAULT_RELEASE_TICKS);
                    self.transports.release_wait.insert(id, ticks);
                }
            }
            guest.burst = None;
            (guest.x, guest.y) = origin;
            let (tx, ty) = centre(dest);
            guest.align_for_move(tx, ty, 0);
            guest.landing = Some(dest);
            guest.target = onward;
            guest.exit_from = Some(id);
            let i = self.units.partition_point(|u| u.id < guest.id);
            self.units.insert(i, guest);
            self.events.push(Event::Passenger {
                carrier: id,
                kind,
                entered: false,
            });
        }
    }

    pub(crate) fn take_passengers(&mut self, id: u32) -> Vec<Unit> {
        self.transports.cancel_unload(id);
        self.cancel_boarders(id);
        self.transports.inside.remove(&id).unwrap_or_default()
    }

    // Removing or reassigning a host does not leave a wreck.
    pub(crate) fn lose_transport(&mut self, id: u32) {
        let group = self.take_passengers(id);
        self.events
            .extend(group.into_iter().map(|u| Event::Died { id: u.id }));
    }

    /// A destroyed carrier releases everyone at once. Try separate neighbours
    /// before sharing legal infantry places in a crowded area.
    pub(super) fn escape_transport(
        &mut self,
        id: u32,
        origin: Cell,
        facing: u8,
        movement_terrain: Option<&crate::TerrainGrid>,
    ) {
        let group = self.take_passengers(id);
        let Some(owner) = group.first().map(|u| u.owner) else {
            return;
        };
        let terrain = movement_terrain.or(self.terrain.as_ref());
        let rear = usize::from(facing.wrapping_add(128 + 16) / 32);
        // Index by how many infantry will already be in the cell.
        let mut places = [Vec::new(), Vec::new(), Vec::new()];
        for n in 0..8 {
            // Three eighth-turns spread successive riders around the wreck
            // while visiting every direction without drawing random numbers.
            let direction = (rear + n * 3) % 8;
            let Some(dest) = terrain.and_then(|grid| Self::exit_step_on(grid, origin, direction))
            else {
                continue;
            };
            if !self.uses_field_timing() {
                if self
                    .units
                    .iter()
                    .all(|u| u.loco == Loco::Fly || cell(u) != dest)
                {
                    places[0].push(centre(dest));
                }
                continue;
            }
            let Some(taken) = self.infantry_places_taken(owner, dest) else {
                continue;
            };
            let positions = crate::movement::infantry_positions(dest);
            let mut used = taken.iter().filter(|&&v| v).count();
            let first = match direction {
                1 | 3 => 2,
                5 | 7 => 1,
                _ => 0,
            };
            for i in 0..3 {
                let slot = (first + i) % 3;
                if !taken[slot] {
                    places[used].push(positions[slot]);
                    used += 1;
                }
            }
        }
        let mut stops = places.into_iter().flatten();
        let (x, y) = centre(origin);
        for mut guest in group {
            let Some((tx, ty)) = stops.next() else {
                self.die_inside(guest.id, x, y);
                continue;
            };
            guest.burst = None;
            (guest.x, guest.y) = (x, y);
            guest.align_for_move(tx, ty, 0);
            (guest.x, guest.y) = (tx, ty);
            let i = self.units.partition_point(|u| u.id < guest.id);
            self.units.insert(i, guest);
        }
    }

    pub(crate) fn cancel_boarders(&mut self, id: u32) {
        let walkers: Vec<_> = self
            .transports
            .orders
            .iter()
            .filter_map(|(&u, o)| (o.carrier == id).then_some(u))
            .collect();
        for u in walkers {
            self.cancel_entry(u);
        }
    }
}

impl Sim {
    pub(crate) fn validate_transports(&self) -> Result<(), SaveError> {
        let state = &self.transports;
        let Some(table) = self.transport_rules() else {
            return require(state.empty(), "passengers without transport rules");
        };
        require(
            table.release_ticks != Some(0)
                && !table.sizes.is_empty()
                && !table.carriers.is_empty()
                && table
                    .sizes
                    .iter()
                    .all(|(k, &n)| n > 0 && !table.carriers.contains_key(k))
                && table
                    .carriers
                    .values()
                    .all(|s| s.capacity > 0 && s.limit > 0),
            "invalid transport rules",
        )?;
        if let Some(gunners) = &table.gunners {
            gunners.validate(table)?;
        }
        let mut used = BTreeMap::<u32, usize>::new();
        let mut reserve = |id, u: &Unit, waiting: bool, inside: bool| {
            let host = self.ground_unit(id)?;
            let cost = if inside {
                self.passenger_size_inside(u, host.kind)?
            } else {
                self.passenger_size(u)?
            };
            // Whoever rides in a bunkered carrier, or in one that changed sides
            // by mind control or with a depot, waits for it to return.
            let seats = if self.mind.holds(id)
                || (inside && (u.owner != host.owner || self.is_bunkered(id)))
            {
                *table.carriers.get(&host.kind)?
            } else {
                if !inside && u.owner != host.owner {
                    return None;
                }
                self.seats(host)?
            };
            let total = used.entry(id).or_default();
            if waiting {
                if !self.uses_field_timing() || cost > self.empty_places(host) {
                    return None;
                }
            } else {
                *total += cost;
            }
            (cost <= usize::from(seats.limit)
                && *total <= usize::from(seats.capacity)
                && u.attack.is_none()
                && u.guard.is_none())
            .then_some(cell(host))
        };
        for (&carrier, group) in &state.inside {
            require(
                !group.is_empty()
                    && group.iter().all(|u| {
                        !u.walking_out()
                            && u.target.is_none()
                            && u.path.is_empty()
                            && u.blocked == 0
                            && reserve(carrier, u, false, true).is_some()
                    }),
                "invalid passenger",
            )?;
        }
        for &id in &state.unloading {
            require(
                state.inside.contains_key(&id)
                    && self.ground_unit(id).is_some_and(|host| {
                        host.target.is_none()
                            && host.path.is_empty()
                            && host.guard.is_none()
                            && host.attack.is_none()
                    }),
                "invalid unloading carrier",
            )?;
        }
        let max_wait = table
            .release_ticks
            .unwrap_or_default()
            .max(LEGACY_RELEASE_TICKS);
        for (&id, &wait) in &state.release_wait {
            require(
                self.uses_field_timing()
                    && state.unloading.contains(&id)
                    && (1..=max_wait).contains(&wait),
                "invalid passenger release interval",
            )?;
        }
        for &id in &state.exit_turns {
            require(
                self.ground_unit(id).is_some_and(|u| {
                    self.seats(u).is_some()
                        && ((1..EXIT_TURN).contains(&u.facing)
                            || (u.facing == EXIT_TURN && state.unloading.contains(&id)))
                        && (u.facing >= EXIT_TURN / 2 || state.unloading.contains(&id))
                        && u.target.is_none()
                        && u.path.is_empty()
                        && u.guard.is_none()
                        && u.attack.is_none()
                }),
                "invalid transport turn",
            )?;
        }
        for (&id, o) in &state.orders {
            require(
                !state.unloading.contains(&o.carrier)
                    && !self.garrisons.orders.contains_key(&id)
                    && !self.engineers.orders.contains_key(&id)
                    && self.ground_unit(id).is_some_and(|u| {
                        u.target.is_some()
                            && reserve(o.carrier, u, o.waiting, false) == Some(o.goal)
                    })
                    && self
                        .terrain
                        .as_ref()
                        .is_some_and(|g| g.cell(o.goal.0, o.goal.1).is_some()),
                "invalid boarding order",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
