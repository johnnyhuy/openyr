//! Local battlefield visibility for presentation and input.

use crate::session::Session;
use yr_sim::{Building, CellKnowledge, Fix, Sim, Unit, OWNER_PLAYER};

/// A session can show live contacts on scouted ground after the scout leaves.
/// The simulation still distinguishes current sight from explored ground.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub(crate) sim: &'a Sim,
    fog: bool,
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
            fog,
            buildings: None,
        }
    }

    pub fn cell(self, x: i32, y: i32) -> bool {
        if self.sim.exploration_sight().is_none() {
            return true;
        }
        let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
            return false;
        };
        match self.sim.cell_knowledge(OWNER_PLAYER, x, y) {
            Some(CellKnowledge::Visible) => true,
            Some(CellKnowledge::Explored) => !self.fog,
            _ => false,
        }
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
        if self.hidden_building(building) {
            return false;
        }
        building.owner == OWNER_PLAYER
            || self.sim.exploration_sight().is_none()
            || (0..i32::from(building.size.1)).any(|dy| {
                (0..i32::from(building.size.0)).any(|dx| {
                    self.cell(
                        i32::from(building.cell.0) + dx,
                        i32::from(building.cell.1) + dy,
                    )
                })
            })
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
