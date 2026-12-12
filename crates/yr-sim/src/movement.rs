//! Turn and travel on the simulation clock. The renderer reads the resulting pose.

use crate::{native, terrain::Loco, Fix, Sim, TerrainGrid, Unit};

impl Unit {
    /// Turn once along the shorter arc. Break an exact half turn clockwise.
    pub(super) fn align_for_move(&mut self, x: Fix, y: Fix, rate: u8) -> bool {
        if (self.x, self.y) == (x, y) {
            return true;
        }
        let goal = native::facing((x - self.x).raw(), (y - self.y).raw());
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
        self.vehicle_turn_rates = rates;
    }

    pub fn vehicle_turn_rates(&self) -> Option<&[u8]> {
        self.vehicle_turn_rates.as_deref()
    }

    pub(super) fn turn_rate(&self, i: usize) -> u8 {
        let unit = &self.units[i];
        if unit.loco != Loco::Track {
            return 0;
        }
        self.vehicle_turn_rates()
            .and_then(|rates| rates.get(usize::from(unit.kind)))
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn follow_route(
        &mut self,
        i: usize,
        grid: &TerrainGrid,
        goal: (u16, u16),
        target: (Fix, Fix),
    ) {
        let rate = self.turn_rate(i);
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        let mut remaining = self.units[i].speed;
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
