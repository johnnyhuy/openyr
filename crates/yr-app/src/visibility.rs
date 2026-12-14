//! Local battlefield visibility for presentation and input.

use crate::session::Session;
use yr_sim::{Building, Fix, PlayerSight, Sim, Unit, OWNER_PLAYER};

/// A session can show live contacts on scouted ground after the scout leaves.
/// The simulation still distinguishes current sight from explored ground.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub(crate) sim: &'a Sim,
    pub(crate) policy: PlayerSight,
    buildings: Option<&'a crate::selection::BuildingUi>,
}

impl Session {
    pub fn sight(&self) -> Sight<'_> {
        Sight {
            buildings: Some(&self.building_ui),
            ..Sight::new(&self.sim, self.explored_terrain_fog)
        }
    }
}

impl<'a> Sight<'a> {
    pub(crate) fn new(sim: &'a Sim, fog: bool) -> Self {
        Self {
            sim,
            policy: if fog {
                PlayerSight::Current
            } else {
                PlayerSight::Explored
            },
            buildings: None,
        }
    }

    pub fn cell(self, x: i32, y: i32) -> bool {
        self.policy.cell(self.sim, x, y)
    }

    pub fn point(self, x: Fix, y: Fix) -> bool {
        self.cell(x.to_int_floor(), y.to_int_floor())
    }

    pub fn unit(self, unit: &Unit) -> bool {
        unit.owner == OWNER_PLAYER || self.point(unit.x, unit.y)
    }

    pub(crate) fn hidden_building(self, b: &Building) -> bool {
        self.buildings.is_some_and(|ui| ui.hidden(b.kind))
    }

    pub fn building(self, building: &Building) -> bool {
        !self.hidden_building(building) && self.policy.building(self.sim, building)
    }

    /// A neutral roof can project onto explored ground before the player
    /// discovers its foundation. It grants no sight or targeting rights.
    pub fn neutral_exterior(self, building: &Building) -> bool {
        self.policy == PlayerSight::Explored
            && building.owner == yr_sim::OWNER_NEUTRAL
            && !self.hidden_building(building)
    }

    pub fn target_position(self, id: u32) -> Option<(Fix, Fix)> {
        self.sim
            .units()
            .iter()
            .find(|u| u.id == id && u.hp > 0 && self.unit(u))
            .map(|u| (u.x, u.y))
            .or_else(|| {
                self.sim
                    .buildings()
                    .iter()
                    .find(|b| b.id == id && b.hp > 0 && self.building(b))
                    .map(Building::centre)
            })
    }
}
