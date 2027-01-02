//! Service depots and shipyard repairs (#1885, #1881). A `UnitRepair=yes`
//! building has one dock, `DockingOffset0=` from its centre. A vehicle of the
//! same side drives onto it, gains `[General] RepairStep=` health every
//! `URepairRate=` minutes and drives off. A `Naval=yes` one takes ships.
//! A save without this table keeps the earlier behaviour, where a depot only
//! takes off a Terror Drone.

use crate::{
    garrison::{cell, centre, stop_entry},
    hash::Hasher,
    save::{require, SaveError, MAX_STAT},
    terrain::Loco,
    Building, Event, Fix, Sim, Unit,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind};

const TICKS_PER_MINUTE: i128 = 900;
/// A waiting vehicle that has stopped short of the building plans a new way
/// there this often.
const REPLAN_TICKS: u64 = 16;
/// Furthest a dock can be from the centre of its building, in leptons.
const MAX_OFFSET: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bay {
    naval: bool,
    /// `Powered=yes`: it does nothing while its side is short of power.
    powered: bool,
    offset: (i32, i32),
}

impl Bay {
    pub(crate) fn loco(self) -> Loco {
        if self.naval {
            Loco::Ship
        } else {
            Loco::Track
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    /// Driving in from beside the building.
    Entering,
    /// On the dock, `wait` ticks from the next step.
    Repairing { since: u64, wait: u32 },
    /// Driving out. The dock is busy until it is out.
    Leaving,
    /// Done with the dock, or called off it, with no way out yet.
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Visit {
    unit: u32,
    stage: Stage,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Docks {
    /// `UnitRepair=yes` building types.
    #[serde(default)]
    bays: BTreeMap<u16, Bay>,
    /// `Cost=` of every vehicle type a dock takes.
    #[serde(default)]
    costs: BTreeMap<u16, i64>,
    /// Hovercraft that a shipyard takes, and whether a depot on land takes
    /// them as well.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    hovercraft: BTreeMap<u16, bool>,
    step: i64,
    interval: u32,
    percent: Decimal,
    /// The vehicle on each busy dock, by building id.
    #[serde(default)]
    visits: BTreeMap<u32, Visit>,
}

impl Docks {
    pub(crate) fn empty(&self) -> bool {
        self.bays.is_empty() && self.visits.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"DEPOTS01"));
        h.write_i64(self.step);
        h.write_u64(self.interval.into());
        h.write_i64(self.percent.units());
        h.write_u64(self.bays.len() as u64);
        for (&kind, bay) in &self.bays {
            h.write_u64(kind.into());
            h.write_u64(bay.naval.into());
            h.write_u64(bay.powered.into());
            h.write_i64(bay.offset.0.into());
            h.write_i64(bay.offset.1.into());
        }
        h.write_u64(self.costs.len() as u64);
        for (&kind, &cost) in &self.costs {
            h.write_u64(kind.into());
            h.write_i64(cost);
        }
        if !self.hovercraft.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"DEPOTHOV"));
            h.write_u64(self.hovercraft.len() as u64);
            for (&kind, &both) in &self.hovercraft {
                h.write_u64(kind.into());
                h.write_u64(both.into());
            }
        }
        h.write_u64(self.visits.len() as u64);
        for (&host, visit) in &self.visits {
            h.write_u64(host.into());
            h.write_u64(visit.unit.into());
            match visit.stage {
                Stage::Entering => h.write_u64(0),
                Stage::Repairing { since, wait } => {
                    h.write_u64(1);
                    h.write_u64(since);
                    h.write_u64(wait.into());
                }
                Stage::Leaving => h.write_u64(2),
                Stage::Waiting => h.write_u64(3),
            }
        }
    }
}

/// The cell a vehicle stands on while it is repaired.
fn dock_cell(host: &Building, bay: Bay) -> (u16, u16) {
    let (x, y) = host.centre();
    let at = (
        (x + Fix::from_raw(bay.offset.0)).to_int_floor(),
        (y + Fix::from_raw(bay.offset.1)).to_int_floor(),
    );
    let inside = |v: i32, from: u16, size: u16| {
        v >= i32::from(from) && v < i32::from(from) + i32::from(size)
    };
    if inside(at.0, host.cell.0, host.size.0) && inside(at.1, host.cell.1, host.size.1) {
        (at.0 as u16, at.1 as u16)
    } else {
        (x.to_int_floor() as u16, y.to_int_floor() as u16)
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. Without the three
    /// `[General]` numbers or any depot the table stays empty.
    pub fn configure_depots(&mut self, kinds: &[String], rules: &Rules) {
        let g = &rules.globals;
        let (Some(step), Some(minutes), Some(percent)) =
            (g.repair_step, g.urepair_rate, g.repair_percent)
        else {
            return;
        };
        let ticks = (i128::from(minutes.units()) * TICKS_PER_MINUTE + 999_999) / 1_000_000;
        let Ok(interval) = u32::try_from(ticks) else {
            return;
        };
        if interval == 0
            || !(1..=MAX_STAT).contains(&step)
            || !(Decimal::ZERO..=Decimal::from_int(10)).contains(&percent)
        {
            return;
        }
        let mut docks = Docks {
            step,
            interval,
            percent,
            ..Docks::default()
        };
        for (index, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                continue;
            };
            match t.kind {
                TechnoKind::Building if t.unit_repair == Some(true) => {
                    let offset = (t.art.as_ref())
                        .and_then(|a| a.docking_offsets.get(&0))
                        .map(|&(x, y, _)| (x, y))
                        .filter(|o| [o.0, o.1].iter().all(|v| v.unsigned_abs() <= MAX_OFFSET));
                    docks.bays.insert(
                        kind,
                        Bay {
                            naval: t.naval == Some(true),
                            powered: t.powered == Some(true),
                            offset: offset.unwrap_or_default(),
                        },
                    );
                }
                TechnoKind::Vehicle if t.considered_aircraft != Some(true) => {
                    let cost = t.cost.unwrap_or(0).clamp(0, MAX_STAT);
                    docks.costs.insert(kind, cost);
                }
                _ => {}
            }
        }
        if !docks.bays.is_empty() {
            self.docks = docks;
        }
    }

    /// Which docks take which hovercraft. `Naval=yes` ones use a shipyard, and
    /// `MovementZone=Amphibious` lets one use every dock.
    pub(crate) fn configure_hover_docks(&mut self, kinds: &[String], rules: &Rules) {
        if self.docks.bays.is_empty() {
            return;
        }
        self.docks.hovercraft = (crate::combat::types(kinds, rules).into_iter())
            .filter(|(kind, t)| t.is_hover_vehicle() && self.docks.costs.contains_key(kind))
            .filter_map(|(kind, t)| {
                let zone = t.movement_zone.as_deref().unwrap_or_default();
                let both = zone.eq_ignore_ascii_case("Amphibious");
                (both || t.naval == Some(true)).then_some((kind, both))
            })
            .collect();
    }

    /// Whether depots and shipyards repair in this match.
    pub fn repairs_units(&self) -> bool {
        !self.docks.bays.is_empty()
    }

    /// The building whose dock this vehicle is on, or driving to or from.
    pub fn docked_at(&self, unit: u32) -> Option<u32> {
        (self.docks.visits.iter()).find_map(|(&host, v)| (v.unit == unit).then_some(host))
    }

    /// Ticks since the repair now running at this building began.
    pub fn repair_time(&self, building: u32) -> Option<u64> {
        match self.docks.visits.get(&building)?.stage {
            Stage::Repairing { since, .. } => Some(self.tick.saturating_sub(since)),
            _ => None,
        }
    }

    pub(crate) fn bay(&self, kind: u16) -> Option<Bay> {
        self.docks.bays.get(&kind).copied()
    }

    fn bay_accepts(&self, u: &Unit, bay: Bay) -> bool {
        match u.loco {
            Loco::Track => !bay.naval,
            Loco::Ship => bay.naval,
            Loco::Hover => match self.docks.hovercraft.get(&u.kind) {
                Some(both) => bay.naval || *both,
                None => !bay.naval,
            },
            Loco::Foot | Loco::Fly => false,
        }
    }

    /// Whether the dock has anything to do for this vehicle. A bomb counts
    /// only once its side has seen it, or the cursor would give it away,
    /// but an order already given goes on if the bomb drops out of sight.
    pub(crate) fn dock_takes(&self, u: &Unit, bay: Bay, any_bomb: bool) -> bool {
        self.bay_accepts(u, bay)
            && self.docks.costs.contains_key(&u.kind)
            && (u.hp < u.max_hp
                || self.parasite_in(u.id).is_some()
                || if any_bomb {
                    self.bomb_on(u.id).is_some()
                } else {
                    self.sees_bomb_on(u.owner, u.id)
                })
    }

    pub(crate) fn short_of_power(&self, owner: u8) -> bool {
        let (produced, drained) = self.power_of(owner);
        drained > produced
    }

    /// A vehicle with an order for this dock: it drives on once it is beside
    /// the building and the dock is free, and `true` uses up the order.
    pub(crate) fn wait_at_dock(&mut self, i: usize, host: &Building, bay: Bay) -> bool {
        let u = &self.units[i];
        let id = u.id;
        if !u.path.is_empty()
            || u.target.is_some()
            || u.walking_out()
            || self.docked_at(id).is_some()
        {
            return false;
        }
        if !crate::beside_footprint(host.cell, host.size, cell(u)) {
            if u.attack.is_none() && (self.tick + u64::from(id)).is_multiple_of(REPLAN_TICKS) {
                if let Some(path) = self.routes().approach_path(u, host) {
                    self.start_approach(i, path);
                }
            }
            return false;
        }
        if self.docks.visits.contains_key(&host.id)
            || self.is_deactivated(id)
            || (bay.powered && self.short_of_power(host.owner))
        {
            return false;
        }
        let u = &mut self.units[i];
        stop_entry(u);
        u.drive_turn = None;
        u.attack = None;
        u.attack_ground = None;
        u.guard = None;
        u.burst = None;
        u.landing = Some(dock_cell(host, bay));
        self.docks.visits.insert(
            host.id,
            Visit {
                unit: id,
                stage: Stage::Entering,
            },
        );
        true
    }

    /// The cell beside the building that is nearest to the dock and that the
    /// vehicle can drive straight to from where it is. It takes a free one if
    /// it can, and else one where only soldiers stand that it drives over.
    fn dock_exit(&self, u: &Unit, host: &Building) -> Option<(u16, u16)> {
        let dock = self
            .bay(host.kind)
            .map_or(host.cell, |b| dock_cell(host, b));
        let mover = self.mover(u);
        let open =
            |&(x, y): &(u16, u16)| (self.terrain.as_ref()).is_none_or(|g| g.passable(mover, x, y));
        let held = |(x, y): (u16, u16)| {
            let at = (i32::from(x), i32::from(y));
            (self.units.iter())
                .filter(|o| o.loco != Loco::Fly && o.held_cell() == at)
                .map(|o| {
                    let under = o.loco == Loco::Foot && self.drives_over(u, o);
                    if under {
                        1
                    } else {
                        2
                    }
                })
                .max()
                .unwrap_or(0)
        };
        crate::footprint_perimeter(host.cell, host.size)
            .filter(open)
            .map(|to| (held(to), to))
            .filter(|&(held, to)| held < 2 && self.drives_out(u, host, to))
            .min_by_key(|&(held, (x, y))| {
                let (dx, dy) = (u32::from(x.abs_diff(dock.0)), u32::from(y.abs_diff(dock.1)));
                (held, dx * dx + dy * dy, y, x)
            })
            .map(|(_, to)| to)
    }

    /// Whether the straight line from `u` to the middle of `to` crosses no
    /// wall, cliff or other obstacle once it is off the building.
    fn drives_out(&self, u: &Unit, host: &Building, to: (u16, u16)) -> bool {
        let Some(grid) = &self.terrain else {
            return true;
        };
        let mover = self.mover(u);
        let open = |(x, y): (u16, u16)| {
            (x.wrapping_sub(host.cell.0) < host.size.0 && y.wrapping_sub(host.cell.1) < host.size.1)
                || grid.passable(mover, x, y)
        };
        let end = centre(to);
        let (dx, dy) = ((end.0 - u.x).raw(), (end.1 - u.y).raw());
        // Samples this close never jump over a cell.
        let samples = dx.abs().max(dy.abs()) / 32 + 1;
        let mut from = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
        (1..=samples).all(|k| {
            let at = (
                (u.x + Fix::from_raw(dx * k / samples)).to_int_floor() as u16,
                (u.y + Fix::from_raw(dy * k / samples)).to_int_floor() as u16,
            );
            let corner = at.0 != from.0 && at.1 != from.1;
            let clear = at == from
                || (open(at)
                    && grid.height_allows_step(u.loco, from.0, from.1, at.0, at.1)
                    && (!corner || (open((at.0, from.1)) && open((from.0, at.1)))));
            from = at;
            clear
        })
    }

    /// Whether another vehicle stands on the cell or has reserved it.
    fn held_by_another(&self, id: u32, cell: (i32, i32)) -> bool {
        (self.units.iter()).any(|o| o.id != id && o.loco != Loco::Fly && o.held_cell() == cell)
    }

    /// The dock went from under a vehicle. Between cells it has reserved only
    /// the one ahead, so where somebody else has the one it is in, it takes
    /// its own.
    fn stop_off_dock(&mut self, i: usize) {
        let u = &self.units[i];
        let Some(ahead) = u.landing else {
            return;
        };
        let taken = self.held_by_another(u.id, (u.x.to_int_floor(), u.y.to_int_floor()));
        let u = &mut self.units[i];
        u.landing = None;
        if taken {
            (u.x, u.y) = centre(ahead);
        }
    }

    /// Send the vehicle on this dock out, if there is a way. It keeps
    /// whatever order it has.
    fn drive_off(&mut self, host: u32) {
        let Some(visit) = self.docks.visits.get(&host).copied() else {
            return;
        };
        let Ok(i) = self.units.binary_search_by_key(&visit.unit, |u| u.id) else {
            return;
        };
        if self.is_deactivated(visit.unit) {
            self.docks.visits.insert(
                host,
                Visit {
                    stage: Stage::Waiting,
                    ..visit
                },
            );
            return;
        }
        let exit = (self.buildings.iter().find(|b| b.id == host))
            .and_then(|b| self.dock_exit(&self.units[i], b));
        let stage = match exit {
            Some(exit) => {
                let u = &mut self.units[i];
                u.landing = Some(exit);
                u.drive_turn = None;
                u.drive_leg = None;
                // A route planned while it waited starts on the building.
                u.path.clear();
                u.blocked = 0;
                Stage::Leaving
            }
            // It stays, or carries on to the dock, until a way opens.
            None => Stage::Waiting,
        };
        self.docks.visits.insert(host, Visit { stage, ..visit });
    }

    /// Where a vehicle would leave its dock for if it were ordered off now.
    pub(crate) fn dock_way_out(&self, unit: u32) -> Option<(u16, u16)> {
        let host = self.docked_at(unit)?;
        let b = self.buildings.iter().find(|b| b.id == host)?;
        self.dock_exit(self.ground_unit(unit)?, b)
    }

    /// A new order for a vehicle on or entering a dock sends it off.
    pub(crate) fn release_dock(&mut self, unit: u32) {
        // One that stands still without power stays, and is still repaired.
        if self.is_deactivated(unit) {
            return;
        }
        let host = (self.docks.visits.iter())
            .find_map(|(&host, v)| (v.unit == unit && v.stage != Stage::Leaving).then_some(host));
        if let Some(host) = host {
            self.drive_off(host);
        }
    }

    /// The repair is over: off the dock, and on to the rally point if the
    /// building has one and the vehicle has no order of its own.
    fn send_off(&mut self, host: u32) {
        let Some(unit) = self.docks.visits.get(&host).map(|v| v.unit) else {
            return;
        };
        self.drive_off(host);
        if self.is_deactivated(unit) {
            return;
        }
        let rally = (self.buildings.iter().find(|b| b.id == host)).and_then(|b| b.rally);
        if let (Some(at), Ok(i)) = (rally, self.units.binary_search_by_key(&unit, |u| u.id)) {
            let u = &mut self.units[i];
            if u.target.is_none() && u.attack.is_none() && u.attack_ground.is_none() {
                u.target = Some(centre(at));
                u.path.clear();
                u.blocked = 0;
            }
        }
    }

    /// A building that changes sides takes the vehicle standing on its dock
    /// along, as an airfield takes its parked planes. One that somebody holds
    /// by mind control stays with its controller.
    pub(crate) fn transfer_dock(&mut self, host: u32, old: u8, new: u8) {
        let Some(&visit) = self.docks.visits.get(&host) else {
            return;
        };
        let unit = visit.unit;
        let standing =
            (self.ground_unit(unit)).is_some_and(|u| u.owner == old && u.landing.is_none());
        if old == new || !standing || self.mind_controller(unit).is_some() {
            return;
        }
        // Set aside, or the fresh start on the new side would drive it off.
        self.docks.visits.remove(&host);
        self.change_sides(unit, new);
        self.settle_mind(unit);
        self.drop_attackers_of(unit);
        self.docks.visits.insert(host, visit);
    }

    /// After movement: arrivals, repair steps and departures, by building.
    pub(crate) fn service_docks(&mut self) {
        if self.docks.visits.is_empty() {
            return;
        }
        let hosts: Vec<u32> = self.docks.visits.keys().copied().collect();
        for host in hosts {
            self.service_dock(host);
        }
    }

    fn service_dock(&mut self, host: u32) {
        let Some(Visit { unit, stage }) = self.docks.visits.get(&host).copied() else {
            return;
        };
        let Ok(i) = self.units.binary_search_by_key(&unit, |u| u.id) else {
            return;
        };
        let Some((owner, powered, dock)) =
            (self.buildings.iter().find(|b| b.id == host)).and_then(|b| {
                let bay = self.bay(b.kind)?;
                Some((b.owner, bay.powered, dock_cell(b, bay)))
            })
        else {
            return;
        };
        if self.units[i].landing.is_some() {
            return;
        }
        // Out, or moved off the dock by something else.
        let u = &self.units[i];
        if stage == Stage::Leaving || (u.x, u.y) != centre(dock) {
            self.docks.visits.remove(&host);
            return;
        }
        // One that has to wait for a way out is still looked after, as long as
        // the dock works for its side.
        if u.owner == owner && !(powered && self.short_of_power(owner)) {
            self.cure(unit);
            self.defuse(unit);
        }
        if stage == Stage::Waiting {
            self.drive_off(host);
            return;
        }
        let u = &self.units[i];
        let (full, price) = (u.hp >= u.max_hp, self.repair_price(u));
        let next = match stage {
            Stage::Repairing { since, wait } if !full => {
                if wait > 1 {
                    Stage::Repairing {
                        since,
                        wait: wait - 1,
                    }
                } else if self.credits_of(owner) < price {
                    Stage::Repairing { since, wait: 1 }
                } else {
                    self.economies.entry(owner).or_default().credits -= price;
                    let u = &mut self.units[i];
                    u.hp = u.hp.saturating_add(self.docks.step).min(u.max_hp);
                    if u.hp < u.max_hp {
                        Stage::Repairing {
                            since,
                            wait: self.docks.interval,
                        }
                    } else {
                        self.finish_repair(unit, host);
                        return;
                    }
                }
            }
            Stage::Repairing { .. } => {
                self.finish_repair(unit, host);
                return;
            }
            _ if full => {
                self.send_off(host);
                return;
            }
            _ => {
                self.events.push(Event::DockStarted {
                    id: unit,
                    building: host,
                });
                Stage::Repairing {
                    since: self.tick + 1,
                    wait: self.docks.interval,
                }
            }
        };
        self.docks.visits.insert(host, Visit { unit, stage: next });
    }

    fn finish_repair(&mut self, unit: u32, host: u32) {
        self.events.push(Event::UnitRepaired {
            id: unit,
            building: host,
        });
        self.send_off(host);
    }

    /// `Cost / (Strength / RepairStep) * RepairPercent`, dropping fractions at
    /// both divisions, and never less than a credit.
    fn repair_price(&self, u: &Unit) -> i64 {
        let cost = self.docks.costs.get(&u.kind).copied().unwrap_or(0);
        let steps = (u.max_hp / self.docks.step.max(1)).max(1);
        self.docks.percent.mul_int(cost / steps).max(1)
    }

    /// The end of a tick: drop what the tick made impossible, so that every
    /// save in between loads.
    pub(crate) fn settle_docks(&mut self) {
        if !self.repairs_units() {
            return;
        }
        let stale: Vec<u32> = (self.support.orders.iter())
            .filter(|&(&id, &host)| {
                let b = self.buildings.iter().find(|b| b.id == host);
                b.is_some_and(|b| {
                    self.bay(b.kind).is_some()
                        && !self
                            .ground_unit(id)
                            .is_some_and(|u| self.keeps_support_order(u, b))
                })
            })
            .map(|(&id, _)| id)
            .collect();
        for id in stale {
            self.cancel_entry(id);
        }
        let hosts: Vec<u32> = self.docks.visits.keys().copied().collect();
        for host in hosts {
            let unit = self.docks.visits[&host].unit;
            let Ok(i) = self.units.binary_search_by_key(&unit, |u| u.id) else {
                self.docks.visits.remove(&host);
                continue;
            };
            let Some((owner, powered)) = (self.buildings.iter())
                .find(|b| b.id == host && b.hp > 0)
                .and_then(|b| Some((b.owner, self.bay(b.kind)?.powered)))
            else {
                // The building went, and the vehicle stands where it was.
                self.stop_off_dock(i);
                self.docks.visits.remove(&host);
                continue;
            };
            let stage = self.docks.visits[&host].stage;
            if matches!(stage, Stage::Entering | Stage::Repairing { .. })
                && (self.units[i].owner != owner || (powered && self.short_of_power(owner)))
            {
                self.drive_off(host);
            }
        }
    }

    pub(crate) fn validate_docks(&self) -> Result<(), SaveError> {
        let table = &self.docks;
        if table.bays.is_empty() {
            return require(
                table.costs.is_empty()
                    && table.hovercraft.is_empty()
                    && table.visits.is_empty()
                    && table.step == 0,
                "dock state without a depot",
            );
        }
        require(
            (1..=MAX_STAT).contains(&table.step)
                && table.interval > 0
                && (Decimal::ZERO..=Decimal::from_int(10)).contains(&table.percent)
                && table.costs.values().all(|c| (0..=MAX_STAT).contains(c))
                && table.bays.values().all(|b| {
                    b.offset.0.unsigned_abs() <= MAX_OFFSET
                        && b.offset.1.unsigned_abs() <= MAX_OFFSET
                }),
            "invalid repair depot",
        )?;
        // A soldier on the way out may have been one to drive over, who has
        // dug in since.
        let vehicle_on = |id: u32, (x, y): (u16, u16)| {
            self.units.iter().any(|o| {
                o.id != id
                    && !matches!(o.loco, Loco::Fly | Loco::Foot)
                    && o.held_cell() == (x.into(), y.into())
            })
        };
        let mut seen = BTreeSet::new();
        for (&host, visit) in &table.visits {
            let b = self.buildings.iter().find(|b| b.id == host);
            let found = b.and_then(|b| Some((b, self.bay(b.kind)?)));
            let (Some((b, bay)), Some(u)) = (found, self.ground_unit(visit.unit)) else {
                return require(false, "dock visit without a depot or a vehicle");
            };
            let dock = dock_cell(b, bay);
            let docked = u.owner == b.owner && !self.support.orders.contains_key(&u.id);
            require(
                seen.insert(u.id)
                    && self.bay_accepts(u, bay)
                    && table.costs.contains_key(&u.kind)
                    && match visit.stage {
                        Stage::Entering => docked && u.landing == Some(dock),
                        Stage::Repairing { since, wait } => {
                            docked
                                && u.landing.is_none()
                                && (u.x, u.y) == centre(dock)
                                && since <= self.tick
                                && (1..=table.interval).contains(&wait)
                        }
                        Stage::Leaving => u.landing.is_some_and(|c| {
                            crate::beside_footprint(b.cell, b.size, c)
                                && self
                                    .terrain
                                    .as_ref()
                                    .is_none_or(|g| g.passable(self.mover(u), c.0, c.1))
                                && !vehicle_on(u.id, c)
                        }),
                        Stage::Waiting => match u.landing {
                            Some(c) => c == dock,
                            None => (u.x, u.y) == centre(dock),
                        },
                    },
                "invalid dock visit",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
