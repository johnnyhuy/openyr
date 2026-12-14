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

    pub(super) fn begin_deployment(&mut self, order: YardOrder) {
        self.target = None;
        self.guard = None;
        self.attack = None;
        self.path.clear();
        self.blocked = 0;
        self.pending_yard = Some(Box::new(order));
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
