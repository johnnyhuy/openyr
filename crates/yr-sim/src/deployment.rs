//! Mobile yards rotate in place before the foundation is committed.

use crate::{hash::Hasher, Product, Sim, Unit};

/// Cell +y projects towards the bottom left of the battlefield.
pub(super) const YARD_FACING: u8 = 128;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct YardOrder {
    pub(super) vehicle: u16,
    pub(super) yard: u16,
    pub(super) building: crate::BuildingSpec,
}

impl YardOrder {
    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(0x4d435600);
        h.write_u64(u64::from(self.vehicle));
        h.write_u64(u64::from(self.yard));
        Product::Building(self.building).hash(h);
    }
}

/// Even yard dimensions put the vehicle in the nearer cell to the
/// foundation origin. Packing must invert the same calculation.
pub(super) fn vehicle_offset(role: crate::Role, (w, h): (u16, u16)) -> (u16, u16) {
    if role == crate::Role::ConstructionYard {
        (w.saturating_sub(1) / 2, h.saturating_sub(1) / 2)
    } else {
        (w / 2, h / 2)
    }
}

impl crate::BuildingSpec {
    /// Shared by the start reservation and both deployment checks.
    pub fn deployment_origin(&self, (x, y): (u16, u16)) -> Option<(u16, u16)> {
        if self.w == 0 || self.h == 0 {
            return None;
        }
        let (dx, dy) = vehicle_offset(self.role, (self.w, self.h));
        Some((x.checked_sub(dx)?, y.checked_sub(dy)?))
    }
}

impl Unit {
    pub fn deploying(&self) -> bool {
        self.pending_yard.is_some()
    }

    fn reserves_foundation(&self, goal: (u16, u16)) -> bool {
        let Some(order) = &self.pending_yard else {
            return false;
        };
        let cell = (self.x.to_int_floor() as u16, self.y.to_int_floor() as u16);
        let Some((x, y)) = order.building.deployment_origin(cell) else {
            return false;
        };
        goal.0
            .checked_sub(x)
            .is_some_and(|dx| dx < order.building.w)
            && goal
                .1
                .checked_sub(y)
                .is_some_and(|dy| dy < order.building.h)
    }

    pub(super) fn begin_deployment(&mut self, order: YardOrder) {
        self.target = None;
        self.guard = None;
        self.attack = None;
        self.path.clear();
        self.blocked = 0;
        self.drive_turn = None;
        self.pending_yard = Some(Box::new(order));
    }
}

impl Sim {
    /// Preview the same route that is checked again before releasing the yard.
    pub fn can_relocate_yard(
        &self,
        id: u32,
        kind: u16,
        vehicle: &crate::UnitSpec,
        goal: (u16, u16),
    ) -> bool {
        self.routes().can_relocate_yard(id, kind, vehicle, goal)
    }
}

impl crate::Routes<'_> {
    pub fn can_relocate_yard(
        &self,
        id: u32,
        kind: u16,
        vehicle: &crate::UnitSpec,
        goal: (u16, u16),
    ) -> bool {
        let Some(yard) = self.sim.buildings.iter().find(|b| b.id == id) else {
            return false;
        };
        self.sim
            .undeploy_cell(yard, kind, vehicle)
            .and_then(|from| self.yard_route(yard, vehicle, from, goal))
            .is_some()
    }

    pub(super) fn yard_route(
        &self,
        yard: &crate::Building,
        vehicle: &crate::UnitSpec,
        from: (u16, u16),
        goal: (u16, u16),
    ) -> Option<Vec<(u16, u16)>> {
        let grid = self.sim.terrain()?;
        if yard.role != crate::Role::ConstructionYard
            || vehicle.speed <= crate::Fix::ZERO
            || !self.grid(grid).passable(vehicle.loco, goal.0, goal.1)
        {
            return None;
        }
        let at_goal = |(x, y): (crate::Fix, crate::Fix)| {
            x.to_int_floor() == i32::from(goal.0) && y.to_int_floor() == i32::from(goal.1)
        };
        if self.sim.units.iter().any(|u| {
            u.hp > 0
                && self.knows(u)
                && u.loco != crate::terrain::Loco::Fly
                && (at_goal((u.x, u.y))
                    || (u.owner == yard.owner
                        && (u.target.is_some_and(at_goal) || u.reserves_foundation(goal))))
        }) {
            return None;
        }
        // Plan through this foundation only. A failed path must leave the
        // real footprint, production host and health untouched.
        let mut open = grid.clone();
        open.set_building(yard.cell.0, yard.cell.1, yard.size.0, yard.size.1, false);
        crate::path::find_path_until(self.grid(&open), vehicle.loco, from, goal, &[], |p| {
            p == goal
        })
    }
}

impl Sim {
    pub(super) fn yard_turn_rate(&self, unit: &Unit) -> u8 {
        if !self.uses_yard_turns() {
            return 0;
        }
        // ROT 5 covers half a turn in about 26 steps during deployment.
        self.vehicle_turn_rates()
            .and_then(|rates| rates.get(usize::from(unit.kind)))
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn advance_yard_turns(&mut self) {
        if !self.uses_yard_turns() {
            return;
        }
        // Each order gets one turn per tick, even on repeated clicks. Finish
        // in unit id order so overlapping sites have a deterministic winner.
        let mut ready = Vec::new();
        for i in 0..self.units.len() {
            if !self.units[i].deploying() {
                continue;
            }
            let rate = self.yard_turn_rate(&self.units[i]);
            let unit = &mut self.units[i];
            if unit.turn_towards(YARD_FACING, rate) {
                ready.push((unit.owner, unit.id, unit.pending_yard.take().unwrap()));
            }
        }
        for (owner, id, order) in ready {
            // Use the normal placement check again. Another unit may have
            // entered the footprint since the order was accepted.
            self.deploy(owner, id, order.vehicle, order.yard, order.building);
        }
    }
}

#[cfg(test)]
mod tests;
