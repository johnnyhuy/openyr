//! Local battlefield contact visibility for rendering and input.

use yr_sim::{Building, CellKnowledge, Fix, Sim, Unit, OWNER_PLAYER};

pub fn cell_in_sight(sim: &Sim, x: i32, y: i32) -> bool {
    sim.exploration_sight().is_none()
        || u16::try_from(x)
            .ok()
            .zip(u16::try_from(y).ok())
            .and_then(|(x, y)| sim.cell_knowledge(OWNER_PLAYER, x, y))
            == Some(CellKnowledge::Visible)
}

pub fn point_in_sight(sim: &Sim, x: Fix, y: Fix) -> bool {
    cell_in_sight(sim, x.to_int_floor(), y.to_int_floor())
}

pub fn unit_visible(sim: &Sim, unit: &Unit) -> bool {
    unit.owner == OWNER_PLAYER || point_in_sight(sim, unit.x, unit.y)
}

pub fn building_visible(sim: &Sim, building: &Building) -> bool {
    building.owner == OWNER_PLAYER
        || sim.exploration_sight().is_none()
        || (0..i32::from(building.size.1)).any(|dy| {
            (0..i32::from(building.size.0)).any(|dx| {
                cell_in_sight(
                    sim,
                    i32::from(building.cell.0) + dx,
                    i32::from(building.cell.1) + dy,
                )
            })
        })
}

pub fn target_position(sim: &Sim, id: u32) -> Option<(Fix, Fix)> {
    sim.units()
        .iter()
        .find(|u| u.id == id && u.hp > 0 && unit_visible(sim, u))
        .map(|u| (u.x, u.y))
        .or_else(|| {
            sim.buildings()
                .iter()
                .find(|b| b.id == id && b.hp > 0 && building_visible(sim, b))
                .map(Building::centre)
        })
}
