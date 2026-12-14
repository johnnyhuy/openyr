//! Turn and travel on the simulation clock. The renderer reads the resulting pose.

use crate::{native, terrain::Loco, Fix, Sim, TerrainGrid, Unit};

/// Use the same destination for the order cursor and the simulation.
pub(super) fn move_goal(
    grid: crate::path::Grid<'_>,
    loco: Loco,
    cell: (u16, u16),
) -> Option<(u16, u16)> {
    if grid.passable(loco, cell.0, cell.1) {
        Some(cell)
    } else if grid.terrain.blocked_destination(loco, cell) {
        None
    } else {
        crate::path::nearest(grid, loco, cell, crate::GOAL_SEARCH_CELLS)
    }
}

impl Unit {
    /// Only after a full detour fails, follow the terrain route to the first
    /// blocked edge. Check diagonal corners against the actual foundations.
    pub(super) fn approach_obstruction(
        &mut self,
        grid: &TerrainGrid,
        start: (u16, u16),
        goal: (u16, u16),
    ) -> Option<(u16, u16)> {
        use crate::path;
        if self.owner != crate::OWNER_PLAYER
            || self.attack.is_some()
            || self.harvest != crate::Harvest::Idle
        {
            return None;
        }
        let route =
            path::find_path_until(path::Grid::ground(grid), self.loco, start, goal, &[], |p| {
                p == goal
            })?;
        let mut stop = start;
        for next in route {
            if !path::legal_step(grid.into(), self.loco, stop, next) {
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

/// Distribute a fractional step over the 256 phases of the fixed-point
/// clock. Using the match tick keeps the phase across save and restore.
fn scaled_step(delta: Fix, factor: Fix, tick: u64) -> Fix {
    let phase = (tick % 256) as i64;
    let step = i64::from(delta.raw()) * i64::from(factor.raw());
    Fix::from_raw(((phase + 1) * step / 256 - phase * step / 256) as i32)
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
    },
}

impl Unit {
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

    /// Turn once along the shorter arc. Break an exact half turn clockwise.
    pub(super) fn align_for_move(&mut self, x: Fix, y: Fix, rate: u8) -> bool {
        if (self.x, self.y) == (x, y) {
            return true;
        }
        let goal = native::facing((x - self.x).raw(), (y - self.y).raw());
        self.turn_towards(goal, rate)
    }

    pub(super) fn turn_towards(&mut self, goal: u8, rate: u8) -> bool {
        let clockwise = goal.wrapping_sub(self.facing);
        self.facing = if rate == 0 {
            goal
        } else if clockwise <= 128 {
            self.facing.wrapping_add(clockwise.min(rate))
        } else {
            self.facing
                .wrapping_sub(self.facing.wrapping_sub(goal).min(rate))
        };
        self.facing == goal
    }
}

impl Sim {
    /// Indexed by the same kind tags as spawned and produced units. A zero
    /// rate turns instantly. None preserves the route rules of older saves.
    pub fn set_vehicle_turn_rates(&mut self, rates: Option<Vec<u8>>) {
        self.vehicle_turn_rates = rates.map(VehicleTiming::Unscaled);
    }

    pub fn set_calibrated_vehicle_timing(&mut self, rates: Vec<u8>) {
        self.vehicle_turn_rates = Some(VehicleTiming::Calibrated { rates });
    }

    pub fn set_field_timing(&mut self, field_rates: Vec<u8>) {
        self.vehicle_turn_rates = Some(VehicleTiming::Field {
            field_rates,
            yard_turns: false,
        });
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
        let u = &self.units[i];
        let rate = self
            .vehicle_turn_rates()
            .filter(|_| u.loco == Loco::Track)
            .and_then(|rates| rates.get(usize::from(u.kind)))
            .copied()
            .unwrap_or(0);
        if self.uses_field_timing() {
            // A half turn at ROT 5 takes about 32 steps. The recorded
            // diagonal advances 20 leptons on each axis per step.
            let turn = ((u16::from(rate) * 4 + 2) / 5).min(128) as u8;
            let stored = i64::from(u.speed.raw());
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
            return (rate, u.speed);
        }

        // At 15 Hz the measured half turn takes eight steps at ROT 5.
        // A Speed 7 vehicle covers five diagonal cells in about 16 steps.
        // Keep the stored Speed/10 budget for old saves and production.
        let turn = ((u16::from(rate) * 16 + 2) / 5).min(128) as u8;
        let distance = (i64::from(u.speed.raw()) * 5 + 4) / 8;
        (turn, Fix::from_raw(distance as i32))
    }

    pub(super) fn walk_out(&mut self, i: usize, landing: (u16, u16)) {
        // Use the open cell's rate for both vehicle exits and barracks doors.
        let factor = self
            .terrain
            .as_ref()
            .and_then(|grid| grid.speed_factor(Loco::Foot, landing.0, landing.1))
            .unwrap_or(Fix::ONE);
        let (_, speed) = self.drive_step(i);
        let u = &mut self.units[i];
        let target = crate::garrison::centre(landing);
        u.advance_stride(target, speed, factor, self.tick);
        if (u.x, u.y) == target {
            u.landing = None;
            u.exit_from = None;
        }
    }

    pub(super) fn follow_route(
        &mut self,
        i: usize,
        grid: &TerrainGrid,
        goal: (u16, u16),
        target: (Fix, Fix),
    ) {
        let (rate, mut remaining) = self.drive_step(i);
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        let mut factor = Fix::ONE;
        let mut moved = false;
        loop {
            let u = &self.units[i];
            let start = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
            let waypoint = u.path.front().copied().unwrap_or(goal);
            let (px, py) = if waypoint == goal {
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
                return;
            }
            let u = &mut self.units[i];
            u.blocked = 0;
            if !u.align_for_move(px, py, rate) {
                return;
            }
            // Convert the unused part of this tick at the new ground speed.
            let next = grid
                .speed_factor(u.loco, start.0, start.1)
                .unwrap_or(Fix::ONE);
            if !moved && grid.uses_land_rules() {
                remaining = u.advance_stride((px, py), remaining, next, self.tick);
            } else {
                remaining = Fix::from_raw(
                    (i64::from(remaining.raw()) * i64::from(next.raw()) / i64::from(factor.raw()))
                        as i32,
                );
                (u.x, u.y) = native::approach(u.x, u.y, px, py, remaining);
            }
            factor = next;
            if (u.x, u.y) != (px, py) {
                return;
            }
            u.path.pop_front();
            if waypoint == goal {
                u.target = None;
                return;
            }
            let squared = (i64::from(dx).pow(2) + i64::from(dy).pow(2)) as u64;
            remaining = remaining - Fix::from_raw(native::ceil_distance(squared) as i32);
            if remaining <= Fix::ZERO {
                return;
            }
            moved |= squared != 0;
        }
    }
}

#[cfg(test)]
mod tests;
