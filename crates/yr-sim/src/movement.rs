//! Turn and travel on the simulation clock. The renderer reads the resulting pose.

use crate::{native, terrain::Loco, Fix, Sim, TerrainGrid, Unit};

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
            grid.set_infantry_movement(Some(Fix::from_raw(raw as i32)));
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
            remaining = Fix::from_raw(
                (i64::from(remaining.raw()) * i64::from(next.raw()) / i64::from(factor.raw()))
                    as i32,
            );
            factor = next;
            (u.x, u.y) = native::approach(u.x, u.y, px, py, remaining);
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
