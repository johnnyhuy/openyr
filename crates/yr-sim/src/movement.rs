//! Turn and travel on the simulation clock. The renderer reads the resulting pose.

mod groups;

use std::collections::BTreeSet;

use crate::{
    aim::{heading_step, turn_step},
    native,
    terrain::{Loco, Mover},
    Fix, Sim, TerrainGrid, Unit,
};

/// At 1x the trio projects to (0,5), (-15,-2) and (15,-2). Its
/// offsets sum to zero on each axis. A pair uses any two slots.
pub const INFANTRY_OFFSETS: [(i32, i32); 3] = [(40, 40), (-84, 44), (44, -84)];

pub(super) fn infantry_positions(p: (u16, u16)) -> [(Fix, Fix); 3] {
    let (x, y) = crate::garrison::centre(p);
    INFANTRY_OFFSETS.map(|(dx, dy)| (x + Fix::from_raw(dx), y + Fix::from_raw(dy)))
}

impl Unit {
    // Only a stationary friendly walker at a known position can share
    // the final step. The doorway and intermediate waypoints stay exclusive.
    pub(super) fn infantry_place(&self, owner: u8, places: &[(Fix, Fix); 3]) -> Option<usize> {
        if self.owner != owner
            || self.loco != Loco::Foot
            || self.walking_out()
            || self.target.is_some()
            || self.role != crate::Role::Combat
            || self.master().is_some()
        {
            return None;
        }
        places.iter().position(|&p| p == (self.x, self.y))
    }

    pub(super) fn heading_for_place(&self, p: (u16, u16)) -> bool {
        self.loco == Loco::Foot
            && self.speed > Fix::ZERO
            && self
                .target
                .is_some_and(|pos| infantry_positions(p).contains(&pos))
    }

    // A converging walker may be inside the tile but still a few
    // steps short of its place. Wait outside until it settles.
    pub(super) fn approaching_together(&self, other: &Unit, goal: (u16, u16)) -> bool {
        let (Some(here), Some(there)) = (self.target, other.target) else {
            return false;
        };
        let places = infantry_positions(goal);
        here != there
            && self.owner == other.owner
            && [self, other].iter().all(|u| {
                u.loco == Loco::Foot
                    && u.role == crate::Role::Combat
                    && u.master().is_none()
                    && !u.walking_out()
                    && u.speed > Fix::ZERO
            })
            && places.contains(&here)
            && places.contains(&there)
    }

    pub(super) fn can_stand_beside(&self, other: &Unit, goal: (u16, u16)) -> bool {
        if self.loco != Loco::Foot || self.role != crate::Role::Combat || self.master().is_some() {
            return false;
        }
        let places = infantry_positions(goal);
        self.target.is_some_and(|pos| {
            pos != (other.x, other.y)
                && places.contains(&pos)
                && other.infantry_place(self.owner, &places).is_some()
        })
    }
}

/// Use the same destination for the order cursor and the simulation.
pub(super) fn move_goal(
    grid: crate::path::Grid<'_>,
    mover: impl Into<Mover>,
    cell: (u16, u16),
) -> Option<(u16, u16)> {
    let mover = mover.into();
    if grid.passable(mover, cell.0, cell.1) {
        Some(cell)
    } else if grid.terrain.blocked_destination(mover.loco, cell) {
        None
    } else {
        crate::path::nearest(grid, mover, cell, crate::GOAL_SEARCH_CELLS)
    }
}

impl Unit {
    /// Only after a full detour fails, follow the terrain route to the first
    /// blocked edge. Check diagonal corners against the actual foundations.
    pub(super) fn approach_obstruction(
        &mut self,
        grid: &TerrainGrid,
        mover: Mover,
        start: (u16, u16),
        goal: (u16, u16),
    ) -> Option<(u16, u16)> {
        use crate::path;
        if self.owner != crate::OWNER_PLAYER
            || self.attack.is_some()
            || self.harvest != crate::Harvest::Idle
            || !grid.can_reach(mover, true, start, goal)
        {
            return None;
        }
        let route =
            path::find_path_until(path::Grid::ground(grid), mover, start, goal, &[], |p| {
                p == goal
            })?;
        let mut stop = start;
        for next in route {
            if !path::legal_step(grid.into(), mover, stop, next) {
                break;
            }
            self.path.push_back(next);
            stop = next;
        }
        if stop == start {
            self.guard = None;
            return None;
        }
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        self.target = Some((centre(stop.0), centre(stop.1)));
        if self.guard.is_some() {
            self.guard = self.target;
        }
        Some(stop)
    }
}

// Project once before a tile centre can split the stride. The largest
// equal displacement on both axes satisfies 2 * axis^2 <= speed^2.
fn diagonal_step(speed: Fix, factor: Fix, tick: u64) -> Option<i32> {
    let axis = (i64::from(speed.raw()).pow(2) / 2).isqrt() as i32;
    // A one-lepton budget needs the minimum-step fallback. Strides that
    // can cover a whole tile need the multi-cell distance accounting.
    if axis == 0 {
        return None;
    }
    let step = scaled_step(Fix::from_raw(axis), factor, tick);
    (step < Fix::ONE).then_some(step.raw())
}

/// Distribute a fractional step over the 256 phases of the fixed-point
/// clock. Using the match tick keeps the phase across save and restore.
fn scaled_step(delta: Fix, factor: Fix, tick: u64) -> Fix {
    let phase = (tick % 256) as i64;
    let step = i64::from(delta.raw()) * i64::from(factor.raw());
    Fix::from_raw(((phase + 1) * step / 256 - phase * step / 256) as i32)
}

fn stride_length(dx: i32, dy: i32) -> Fix {
    let squared = (i64::from(dx).pow(2) + i64::from(dy).pow(2)) as u64;
    Fix::from_raw(native::ceil_distance(squared) as i32)
}

// First point inside the destination cell on each axis.
fn entry_corner(from: (u16, u16), to: (u16, u16)) -> (Fix, Fix) {
    let edge =
        |a: u16, b: u16| Fix::from_int(i32::from(b)) + Fix::from_raw(if a < b { 0 } else { 255 });
    (edge(from.0, to.0), edge(from.1, to.1))
}

// Older matches store just the rates array and keep their original timing.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum VehicleTiming {
    Unscaled(Vec<u8>),
    Calibrated {
        rates: Vec<u8>,
    },
    Field {
        field_rates: Vec<u8>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        yard_turns: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        measured_steering: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        nearest_refinery: bool,
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        turret_kinds: BTreeSet<u16>,
        /// Weapons that need no aim. Older matches omit the list and
        /// point every vehicle's gun at once.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        free_aim: Option<BTreeSet<u64>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drive {
    Turned,
    Start,
    Continue((Fix, Fix)),
}

impl Unit {
    // Integer steps truncate each axis separately. A short remainder can
    // point across the route even though the waypoint has not changed.
    pub(super) fn course_drift(&self, (x, y): (Fix, Fix)) -> bool {
        let heading = native::facing((x - self.x).raw(), (y - self.y).raw());
        let delta = heading.wrapping_sub(self.facing);
        // Rounding can change the slope, but cannot reverse either axis.
        matches!(delta, 1..=64 | 192..=255)
    }

    // Only the exact waypoint checked in align_for_drive can reuse the
    // previous heading. A refinery route ends at a free perimeter cell.
    pub(super) fn can_hold_course(&self) -> bool {
        use crate::Harvest;
        let Some(target) = self.target else {
            return false;
        };
        if self.harvest == Harvest::Idle {
            return self.attack.is_some()
                || self.attack_ground.is_some()
                || self.guard.is_none()
                || self.guard == Some(target);
        }
        let Some(&end) = self.path.back() else {
            return false;
        };
        self.role == crate::Role::Harvester
            && self.attack.is_none()
            && self.guard.is_none()
            && target == crate::garrison::centre(end)
            && match self.harvest {
                Harvest::ToOre(x, y) => end == (x, y),
                Harvest::ToRefinery(..) => self.bails > 0,
                _ => false,
            }
    }

    pub(super) fn keep_course(&mut self, waypoint: (Fix, Fix)) {
        if self.can_hold_course() && self.course_drift(waypoint) {
            self.drive_leg = Some(waypoint);
        }
    }

    /// Project before scaling so slow diagonals keep their fractional motion.
    /// Return the available distance for a route that crosses a waypoint.
    fn advance_stride(&mut self, target: (Fix, Fix), speed: Fix, factor: Fix, tick: u64) -> Fix {
        let (tx, ty) = target;
        let (x, y) = native::approach(self.x, self.y, tx, ty, speed);
        if factor == Fix::ONE {
            (self.x, self.y) = (x, y);
            return speed;
        }
        if (x, y) != target {
            self.x += scaled_step(x - self.x, factor, tick);
            self.y += scaled_step(y - self.y, factor, tick);
            return Fix::ZERO;
        }
        let budget = scaled_step(speed, factor, tick);
        (self.x, self.y) = native::approach(self.x, self.y, tx, ty, budget);
        budget
    }

    /// The hull is turning for a drive order, independently of weapon aim.
    pub fn steering(&self) -> bool {
        self.drive_turn.is_some()
    }

    pub(super) fn align_for_move(&mut self, x: Fix, y: Fix, rate: u8) -> bool {
        if (self.x, self.y) == (x, y) {
            return true;
        }
        let goal = native::facing((x - self.x).raw(), (y - self.y).raw());
        self.turn_towards(goal, rate)
    }

    pub(super) fn turn_towards(&mut self, goal: u8, rate: u8) -> bool {
        self.turret_aim = None;
        self.facing = heading_step(self.facing, goal, rate);
        self.facing == goal
    }
}

impl Sim {
    /// Current occupants and friendly destinations leave only compatible
    /// infantry places free. A whole-cell stop rules out this tile.
    pub(super) fn infantry_places_taken(&self, owner: u8, dest: (u16, u16)) -> Option<[bool; 3]> {
        let places = infantry_positions(dest);
        let mut taken = [false; 3];
        for u in &self.units {
            if u.loco == Loco::Fly {
                continue;
            }
            if crate::garrison::cell(u) == dest {
                taken[u.infantry_place(owner, &places)?] = true;
            } else if let Some((goal, place)) = u.planned_stop(owner) {
                if goal == dest {
                    taken[place?] = true;
                }
            }
        }
        Some(taken)
    }

    /// Indexed by the same kind tags as spawned and produced units. A zero
    /// rate turns instantly. None preserves the route rules of older saves.
    pub fn set_vehicle_turn_rates(&mut self, rates: Option<Vec<u8>>) {
        self.vehicle_turn_rates = rates.map(VehicleTiming::Unscaled);
    }

    pub fn set_calibrated_vehicle_timing(&mut self, rates: Vec<u8>) {
        self.vehicle_turn_rates = Some(VehicleTiming::Calibrated { rates });
    }

    /// New matches use the measured ROT 5 turn for driving. Older saves
    /// omit the flag and keep the steering they started with.
    pub fn enable_measured_steering(&mut self) {
        if let Some(VehicleTiming::Field {
            field_rates,
            measured_steering,
            ..
        }) = &mut self.vehicle_turn_rates
        {
            *measured_steering = field_rates.contains(&5);
        }
    }

    pub fn uses_measured_steering(&self) -> bool {
        matches!(
            self.vehicle_turn_rates,
            Some(VehicleTiming::Field {
                measured_steering: true,
                ..
            })
        )
    }

    /// New matches send loaded harvesters to their nearest owned refinery.
    /// Older saves omit the flag and keep the first-built refinery choice.
    pub fn enable_nearest_refinery(&mut self) {
        if let Some(VehicleTiming::Field {
            nearest_refinery, ..
        }) = &mut self.vehicle_turn_rates
        {
            *nearest_refinery = true;
        }
    }

    pub fn uses_nearest_refinery(&self) -> bool {
        matches!(
            self.vehicle_turn_rates,
            Some(VehicleTiming::Field {
                nearest_refinery: true,
                ..
            })
        )
    }

    pub fn set_field_timing(&mut self, field_rates: Vec<u8>) {
        self.vehicle_turn_rates = Some(VehicleTiming::Field {
            field_rates,
            yard_turns: false,
            measured_steering: false,
            nearest_refinery: false,
            turret_kinds: BTreeSet::new(),
            free_aim: None,
        });
    }

    /// Store the resolved kinds with the movement profile. Older matches
    /// without this table continue to turn the whole vehicle when aiming.
    pub fn configure_turrets(&mut self, kinds: &[String], rules: &yr_rules::Rules) {
        let Some(VehicleTiming::Field {
            turret_kinds,
            field_rates,
            ..
        }) = &mut self.vehicle_turn_rates
        else {
            return;
        };
        *turret_kinds = kinds
            .iter()
            .take(field_rates.len())
            .enumerate()
            .filter_map(|(i, name)| {
                let t = rules.techno(name)?;
                (t.kind == yr_rules::TechnoKind::Vehicle && t.aimed_turret)
                    .then_some(u16::try_from(i).ok()?)
            })
            .collect();
    }

    pub(super) fn turret_kinds(&self) -> Option<&BTreeSet<u16>> {
        match &self.vehicle_turn_rates {
            Some(VehicleTiming::Field { turret_kinds, .. }) if !turret_kinds.is_empty() => {
                Some(turret_kinds)
            }
            _ => None,
        }
    }

    /// Whether this unit can aim independently, even when its weapon
    /// currently points in the direction of travel.
    pub fn has_turret(&self, u: &Unit) -> bool {
        matches!(u.loco, Loco::Track | Loco::Ship | Loco::Hover)
            && self
                .turret_kinds()
                .is_some_and(|kinds| kinds.contains(&u.kind))
    }

    /// Current matches turn before deploying. Old field saves keep instant placement.
    /// Only the vehicles supplied by a mobile start begin facing cell -y.
    pub fn enable_yard_turns(&mut self, starting_vehicles: impl IntoIterator<Item = u32>) {
        let Some(VehicleTiming::Field { yard_turns, .. }) = &mut self.vehicle_turn_rates else {
            return;
        };
        *yard_turns = true;
        for id in starting_vehicles {
            if let Some(unit) = self.units.iter_mut().find(|u| u.id == id) {
                unit.facing = 0;
            }
        }
    }

    pub fn uses_yard_turns(&self) -> bool {
        matches!(
            self.vehicle_turn_rates,
            Some(VehicleTiming::Field {
                yard_turns: true,
                ..
            })
        )
    }

    /// Install the infantry movement rules after map setup. Existing saves
    /// carry their own terrain profile, including the old fixed costs.
    pub fn configure_infantry_movement(&mut self, rough: yr_rules::Decimal) {
        let units = rough.units().clamp(0, 1_000_000);
        let raw = (units * 256 / 1_000_000).max(i64::from(units > 0));
        if let Some(grid) = &mut self.terrain {
            grid.set_rough_foot(Fix::from_raw(raw as i32));
        }
    }

    pub fn uses_field_timing(&self) -> bool {
        matches!(self.vehicle_turn_rates, Some(VehicleTiming::Field { .. }))
    }

    pub fn calibrated_vehicle_timing(&self) -> bool {
        matches!(
            self.vehicle_turn_rates,
            Some(VehicleTiming::Calibrated { .. })
        )
    }

    pub fn vehicle_turn_rates(&self) -> Option<&[u8]> {
        match self.vehicle_turn_rates.as_ref()? {
            VehicleTiming::Unscaled(rates) | VehicleTiming::Calibrated { rates } => Some(rates),
            VehicleTiming::Field { field_rates, .. } => Some(field_rates),
        }
    }

    pub(super) fn drive_step(&self, i: usize) -> (u8, Fix) {
        self.vehicle_step(i, self.uses_measured_steering())
    }

    pub(super) fn exit_motion(&self, i: usize) -> (u8, Fix) {
        self.vehicle_step(i, false)
    }

    fn vehicle_step(&self, i: usize, measured_steering: bool) -> (u8, Fix) {
        let u = &self.units[i];
        let rate = self
            .vehicle_turn_rates()
            .filter(|_| matches!(u.loco, Loco::Track | Loco::Hover))
            .and_then(|rates| rates.get(usize::from(u.kind)))
            .copied()
            .unwrap_or(0);
        let speed = self.veterancy.speed(u);
        if self.uses_field_timing() {
            // Factory and transport exits keep the previous estimate.
            let turn = turn_step(rate, measured_steering);
            let stored = i64::from(speed.raw());
            let distance = if rate == 0 {
                // Keep the earlier real-time pace for unmeasured types.
                (stored + 2) / 4
            } else {
                (stored * 4 + 12) / 25
            };
            return (
                turn,
                Fix::from_raw(distance.max(i64::from(stored > 0)) as i32),
            );
        }
        if rate == 0 || !self.calibrated_vehicle_timing() {
            return (rate, speed);
        }

        // At 15 Hz the measured half turn takes eight steps at ROT 5.
        // A Speed 7 vehicle covers five diagonal cells in about 16 steps.
        // Keep the stored Speed/10 budget for old saves and production.
        let turn = ((u16::from(rate) * 16 + 2) / 5).min(128) as u8;
        let distance = (i64::from(speed.raw()) * 5 + 4) / 8;
        (turn, Fix::from_raw(distance as i32))
    }

    pub(super) fn walk_out(
        &mut self,
        i: usize,
        landing: (u16, u16),
        terrain: Option<&TerrainGrid>,
    ) {
        // Use the open cell's rate for both vehicle exits and barracks doors.
        let mover = self.mover(&self.units[i]);
        let factor = terrain
            .and_then(|grid| grid.speed_factor(mover, landing.0, landing.1))
            .unwrap_or(Fix::ONE);
        let (rate, speed) = self.exit_motion(i);
        // A vehicle on its way on or off a repair dock turns before it drives.
        let docking = self.docked_at(self.units[i].id).is_some();
        let u = &mut self.units[i];
        let target = crate::garrison::centre(landing);
        if docking && !u.align_for_move(target.0, target.1, rate) {
            return;
        }
        if let Some(ramp) = u.rollout {
            let door = crate::garrison::centre(ramp.door);
            if u.x < door.0 {
                u.advance_stride(door, speed, Fix::ONE, self.tick);
                return;
            }
            if !u.align_for_move(target.0, target.1, rate) {
                return;
            }
        }
        u.advance_stride(target, speed, factor, self.tick);
        if (u.x, u.y) == target {
            u.landing = None;
            u.exit_from = None;
            u.rollout = None;
        }
    }

    pub(super) fn align_for_drive(
        &mut self,
        i: usize,
        (x, y): (Fix, Fix),
        rate: u8,
        drive: Drive,
    ) -> bool {
        let field = self.uses_field_timing();
        let u = &mut self.units[i];
        if (x, y) == (u.x, u.y)
            || (field && rate != 0 && drive == Drive::Continue((x, y)) && u.can_hold_course())
        {
            return true;
        }
        let heading = native::facing((x - u.x).raw(), (y - u.y).raw());
        if drive == Drive::Turned {
            return heading == u.facing;
        }
        if u.turn_towards(heading, rate) {
            return true;
        }
        // Only a regular move finishes a turn after the order ends.
        if field
            && u.guard.is_none()
            && u.attack.is_none()
            && u.attack_ground.is_none()
            && u.harvest == crate::Harvest::Idle
            && u.target.is_some()
        {
            u.drive_turn = Some(heading);
        }
        false
    }

    // An off-centre approach or an exact boundary can put a diagonal
    // stride in a third cell. Check holders only when that actually happens.
    fn avoid_occupied_side(
        &mut self,
        i: usize,
        start: (u16, u16),
        waypoint: (u16, u16),
        (x, y): (Fix, Fix),
    ) {
        let u = &self.units[i];
        let landed = crate::garrison::cell(u);
        if landed == start || landed == waypoint || u.loco == Loco::Fly {
            return;
        }
        if self.units.iter().any(|other| {
            other.id != u.id
                && other.loco != Loco::Fly
                && crate::garrison::cell(other) == landed
                && !self.drives_over(u, other)
        }) {
            // Redirect the ground-adjusted stride towards the shared corner.
            // Keep the waypoint and check occupancy again next tick.
            let u = &mut self.units[i];
            let (cx, cy) = entry_corner(start, waypoint);
            let stride = stride_length((u.x - x).raw(), (u.y - y).raw());
            (u.x, u.y) = native::approach(x, y, cx, cy, stride);
            if u.x == cx || u.y == cy {
                (u.x, u.y) = (cx, cy);
            }
        }
    }

    pub(super) fn follow_route(
        &mut self,
        i: usize,
        grid: &TerrainGrid,
        goal: (u16, u16),
        target: (Fix, Fix),
        drive: Drive,
    ) {
        let (rate, mut remaining) = self.drive_step(i);
        let field = self.uses_field_timing();
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        let mover = self.mover(&self.units[i]);
        let mut factor = Fix::ONE;
        let mut moved = false;
        let mut axis_left = None;
        while axis_left != Some(0) {
            let u = &self.units[i];
            let start = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
            let waypoint = u.path.front().copied().unwrap_or(goal);
            // Construction can close the next tile or a diagonal corner
            // after planning. Keep the order and replan on the next tick.
            if field
                && !u.path.is_empty()
                && !crate::path::legal_step(grid.into(), mover, start, waypoint)
            {
                self.units[i].path.clear();
                self.units[i].blocked = 0;
                return;
            }
            // A straight line to an off-centre place can briefly occupy
            // either side of a diagonal. Cross the common corner first.
            let corner = waypoint == goal
                && start.0.abs_diff(goal.0) == 1
                && start.1.abs_diff(goal.1) == 1
                && u.loco == Loco::Foot
                && self.uses_field_timing()
                && infantry_positions(goal).contains(&target);
            let (px, py) = if corner {
                entry_corner(start, goal)
            } else if waypoint == goal {
                target
            } else {
                (centre(waypoint.0), centre(waypoint.1))
            };
            let (dx, dy) = ((px - u.x).raw(), (py - u.y).raw());
            // Carry unused distance through straight waypoints only. A bend
            // begins on the next tick, even if this tick finished a turn.
            if moved && native::facing(dx, dy) != u.facing {
                return;
            }
            if !u.path.is_empty() && self.waypoint_blocked(i, grid, start, waypoint, goal) {
                self.units[i].hover_motion = None;
                return;
            }
            self.units[i].blocked = 0;
            if !self.align_for_drive(i, (px, py), rate, drive) {
                self.units[i].hover_motion = None;
                return;
            }
            if !moved && self.units[i].loco == Loco::Hover {
                let heading = self.units[i].facing;
                let rem_dist = native::lepton_distance(
                    (target.0 - self.units[i].x).raw(),
                    (target.1 - self.units[i].y).raw(),
                );
                remaining = self.hover_step_budget(i, remaining, heading, rem_dist);
            }
            let diagonal_carry = moved && dx != 0 && dy != 0 && self.uses_field_timing();
            let u = &mut self.units[i];
            let previous = (u.x, u.y);
            // Convert the unused part of this tick at the new ground speed.
            let next = grid
                .speed_factor(mover, start.0, start.1)
                .unwrap_or(Fix::ONE);
            let diagonal = field && !corner && dx != 0 && dx.unsigned_abs() == dy.unsigned_abs();
            if !diagonal || (moved && next != factor) {
                axis_left = None;
            } else if !moved && (grid.uses_land_rules() || next == Fix::ONE) {
                axis_left = diagonal_step(remaining, next, self.tick);
            }
            if let Some(axis) = axis_left {
                let step = axis.min(dx.abs());
                if !moved && next != Fix::ONE && step < axis {
                    // The fractional clock can round the projected step up
                    // on a tick when the radial budget rounds down. Allow
                    // enough distance for the whole step before rescaling.
                    let cost = native::ceil_distance((2 * axis * axis) as u64);
                    remaining =
                        scaled_step(remaining, next, self.tick).max(Fix::from_raw(cost as i32));
                }
                u.x += Fix::from_raw(dx.signum() * step);
                u.y += Fix::from_raw(dy.signum() * step);
                axis_left = Some(axis - step);
            } else if !moved && grid.uses_land_rules() {
                remaining = u.advance_stride((px, py), remaining, next, self.tick);
            } else {
                remaining = Fix::from_raw(
                    (i64::from(remaining.raw()) * i64::from(next.raw()) / i64::from(factor.raw()))
                        as i32,
                );
                // A single lepton cannot advance both axes. We already
                // moved this tick, so a minimum step would push the hull
                // sideways off the line through the waypoint.
                if diagonal_carry && remaining.raw() == 1 {
                    return;
                }
                (u.x, u.y) = native::approach(u.x, u.y, px, py, remaining);
            }
            if corner {
                // A one-lepton stride can finish one axis a tick early.
                // Cross both boundaries together and keep the final target.
                if u.x == px || u.y == py {
                    (u.x, u.y) = (px, py);
                }
                return;
            }
            if field && start.0.abs_diff(waypoint.0) == 1 && start.1.abs_diff(waypoint.1) == 1 {
                self.avoid_occupied_side(i, start, waypoint, previous);
            }
            let u = &mut self.units[i];
            factor = next;
            if (u.x, u.y) != (px, py) {
                if field && rate != 0 {
                    u.keep_course((px, py));
                }
                return;
            }
            u.path.pop_front();
            if waypoint == goal {
                u.target = None;
                u.hover_motion = None;
                return;
            }
            // The rest of this step can carry the hull into another tile.
            self.crush_underneath(i);
            self.flatten_underneath(i);
            remaining = remaining - stride_length(dx, dy);
            if remaining <= Fix::ZERO {
                return;
            }
            moved |= dx != 0 || dy != 0;
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod group_tests;
