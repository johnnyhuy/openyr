//! A selection shares one view of the footprints available to its route previews.
//! Executing an order always starts again on the real terrain.
use crate::{movement, path, Fix, PlayerSight, Sim, TerrainGrid, Unit, OWNER_PLAYER};
use std::cell::OnceCell;

pub struct Routes<'a> {
    pub(crate) sim: &'a Sim,
    sight: Option<PlayerSight>,
    hidden: OnceCell<Vec<bool>>,
    moves: path::MovePreviews,
}

impl Sim {
    pub fn player_routes(&self, sight: PlayerSight) -> Routes<'_> {
        Routes {
            sim: self,
            sight: Some(sight),
            hidden: OnceCell::new(),
            moves: path::MovePreviews::default(),
        }
    }

    pub(crate) fn routes(&self) -> Routes<'_> {
        Routes {
            sim: self,
            sight: None,
            hidden: OnceCell::new(),
            moves: path::MovePreviews::default(),
        }
    }
}

impl Routes<'_> {
    pub(crate) fn knows(&self, u: &Unit) -> bool {
        u.owner == OWNER_PLAYER
            || (!self.sim.conceals(OWNER_PLAYER, u)
                && self
                    .sight
                    .is_none_or(|s| s.cell(self.sim, u.x.to_int_floor(), u.y.to_int_floor())))
    }

    pub(crate) fn grid<'a>(&'a self, terrain: &'a TerrainGrid) -> path::Grid<'a> {
        path::Grid {
            terrain,
            buildings: self
                .sight
                .map_or(path::Buildings::All, |_| path::Buildings::Visible(self)),
        }
    }

    pub(crate) fn hidden(&self, x: u16, y: u16) -> bool {
        let (Some(sight), Some(grid)) = (self.sight, self.sim.terrain()) else {
            return false;
        };
        if sight.cell(self.sim, x.into(), y.into()) {
            return false;
        }
        // Seeing one corner identifies the entire building. Only build this mask
        // if the search reaches a foundation outside sight.
        let hidden = self.hidden.get_or_init(|| {
            let mut cells = vec![false; grid.width() * grid.height()];
            for b in self
                .sim
                .buildings()
                .iter()
                .filter(|b| !sight.building(self.sim, b))
            {
                for dy in 0..b.size.1 {
                    for dx in 0..b.size.0 {
                        if let Some(i) = grid.local_index(b.cell.0 + dx, b.cell.1 + dy) {
                            cells[i] = true;
                        }
                    }
                }
            }
            cells
        });
        grid.local_index(x, y).is_some_and(|i| hidden[i])
    }

    /// A gatherer must be able to stand on the deposit itself. An adjacent
    /// substitute, as used by Move, cannot yield a load.
    pub fn can_harvest_at(&self, unit: &Unit, (x, y): (u16, u16)) -> bool {
        let Some(grid) = self.sim.terrain() else {
            return false;
        };
        let start = crate::garrison::cell(unit);
        let view = self.grid(grid);
        let mover = self.sim.mover(unit);
        let goal = (x, y);
        unit.role == crate::Role::Harvester
            && unit.hp > 0
            && unit.stance.is_none()
            && self
                .sight
                .is_none_or(|s| s.cell(self.sim, x.into(), y.into()))
            && grid.cell(x, y).is_some_and(|c| {
                c.resource > 0
                    && matches!(
                        c.overlay,
                        crate::terrain::Overlay::Ore | crate::terrain::Overlay::Gem
                    )
            })
            && view.passable(mover, x, y)
            && (start == goal
                || match view.buildings {
                    path::Buildings::All => grid.can_reach(mover, false, start, goal),
                    path::Buildings::Ignore => grid.can_reach(mover, true, start, goal),
                    path::Buildings::Visible(_) => {
                        grid.can_reach(mover, false, start, goal)
                            || (grid.can_reach(mover, true, start, goal)
                                && self.moves.can_reach(view, mover, start, goal))
                    }
                })
    }

    /// The nearest ore or gem cell this gatherer can step onto, searching
    /// outwards from where it stands. Searches on one view share a dry
    /// result, so gatherers in the same enclosed area pay for one search.
    pub fn nearest_reachable_resource(&self, unit: &Unit) -> Option<(u16, u16)> {
        let grid = self.sim.terrain()?;
        if unit.role != crate::Role::Harvester || unit.hp <= 0 || unit.stance.is_some() {
            return None;
        }
        let start = crate::garrison::cell(unit);
        let view = self.grid(grid);
        let mover = self.sim.mover(unit);
        self.moves.nearest_resource(view, mover, start, |cell| {
            self.sight
                .is_none_or(|s| s.cell(self.sim, cell.0.into(), cell.1.into()))
                && grid.cell(cell.0, cell.1).is_some_and(|c| {
                    c.resource > 0
                        && matches!(
                            c.overlay,
                            crate::terrain::Overlay::Ore | crate::terrain::Overlay::Gem
                        )
                })
                && view.passable(mover, cell.0, cell.1)
        })
    }

    pub fn can_move_to(&self, id: u32, tx: Fix, ty: Fix) -> bool {
        let Some(unit) = self.sim.units.iter().find(|u| u.id == id && u.hp > 0) else {
            return false;
        };
        if unit.stance.is_some() || self.sim.is_deactivated(id) {
            return false;
        }
        let Some(grid) = self.sim.terrain() else {
            return tx.raw() >= 0 && ty.raw() >= 0;
        };
        let cell = |x: Fix, y: Fix| {
            u16::try_from(x.to_int_floor())
                .ok()
                .zip(u16::try_from(y.to_int_floor()).ok())
        };
        let Some(start) = cell(unit.x, unit.y) else {
            return false;
        };
        let Some(requested) = cell(tx, ty).filter(|&(x, y)| grid.cell(x, y).is_some()) else {
            return false;
        };
        let view = self.grid(grid);
        let mover = self.sim.mover(unit);
        let Some(goal) = movement::move_goal(view, mover, requested) else {
            return false;
        };
        // Clear ground inside an enclosure still offers a move. Terrain
        // connectivity and bank substitution keep their usual rules.
        let view =
            if unit.owner == OWNER_PLAYER && !self.sim.uses_legacy_kernels() && goal == requested {
                path::Grid::ground(grid)
            } else {
                view
            };
        start == goal || self.moves.can_reach(view, mover, start, goal)
    }
}
