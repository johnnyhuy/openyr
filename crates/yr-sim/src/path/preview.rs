//! A move cursor only needs to know whether a route exists. Leave costs,
//! tie breaks and path reconstruction to the order that actually moves.
use super::{legal_step, Buildings, Grid, Loco, DIRS};
use std::cell::OnceCell;
use std::collections::VecDeque;

// Allocate one bit per cell in blocks of 64 words. A short
// preview on a large map needs only a few of these blocks.
const WORDS: usize = 64;
const BITS: usize = u64::BITS as usize;
struct Seen(Vec<Option<Box<[u64; WORDS]>>>);

impl Seen {
    fn new(cells: usize) -> Self {
        Self(vec![None; cells.div_ceil(BITS * WORDS)])
    }

    fn contains(&self, i: usize) -> bool {
        self.0[i / (BITS * WORDS)]
            .as_ref()
            .is_some_and(|block| block[i / BITS % WORDS] & (1 << (i % BITS)) != 0)
    }

    fn insert(&mut self, i: usize) {
        let block = self.0[i / (BITS * WORDS)].get_or_insert_with(|| Box::new([0; WORDS]));
        block[i / BITS % WORDS] |= 1 << (i % BITS);
    }
}

#[derive(PartialEq, Eq)]
struct Request {
    goal: (u16, u16),
    loco: Loco,
    ignore_buildings: bool,
}

// Sight and terrain stay fixed for this selection preview. Keep at most
// one result of each kind, so a short success cannot evict a costly failure.
#[derive(Default)]
pub(crate) struct MovePreviews {
    reached: OnceCell<(Request, Seen)>,
    failed: OnceCell<(Request, Seen)>,
}

impl MovePreviews {
    pub(crate) fn can_reach(
        &self,
        view: Grid<'_>,
        loco: Loco,
        from: (u16, u16),
        goal: (u16, u16),
    ) -> bool {
        let grid = view.terrain;
        let Some(start) = grid.local_index(from.0, from.1) else {
            return false;
        };
        let request = Request {
            goal,
            loco,
            ignore_buildings: matches!(view.buildings, Buildings::Ignore),
        };
        for (answer, previous) in [(true, &self.reached), (false, &self.failed)] {
            if previous
                .get()
                .is_some_and(|(key, cells)| *key == request && cells.contains(start))
            {
                return answer;
            }
        }

        let mut seen = Seen::new(grid.width() * grid.height());
        seen.insert(start);
        let reached = search(view, loco, from, goal, &mut seen);
        if !reached {
            // A route from any visited cell would have completed this search.
            self.failed.get_or_init(|| (request, seen));
        } else if view.passable(loco, from.0, from.1) {
            // Steps between passable cells are reversible, so any visited
            // cell can return to the start and follow the successful route.
            // A stranded unit can leave a blocked start but cannot return.
            self.reached.get_or_init(|| (request, seen));
        }
        reached
    }
}

fn search(view: Grid<'_>, loco: Loco, from: (u16, u16), goal: (u16, u16), seen: &mut Seen) -> bool {
    #[cfg(test)]
    super::SEARCHES.set(super::SEARCHES.get() + 1);
    let grid = view.terrain;
    let mut open = VecDeque::from([from]);
    let distance = |(x, y): (u16, u16)| x.abs_diff(goal.0).max(y.abs_diff(goal.1));
    while let Some(cell) = open.pop_front() {
        if cell == goal {
            return true;
        }
        for (dx, dy) in DIRS {
            let (Ok(x), Ok(y)) = (
                u16::try_from(i32::from(cell.0) + dx),
                u16::try_from(i32::from(cell.1) + dy),
            ) else {
                continue;
            };
            let Some(i) = grid.local_index(x, y) else {
                continue;
            };
            let next = (x, y);
            if seen.contains(i) || !legal_step(view, loco, cell, next) {
                continue;
            }
            seen.insert(i);
            // Try steps towards the pointer first. Keep every detour in
            // the queue, even when the only opening is at the map edge.
            if distance(next) < distance(cell) {
                open.push_front(next);
            } else {
                open.push_back(next);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::{find_path, TerrainGrid, INITIALISED_CELLS};

    #[test]
    fn a_stranded_start_cannot_connect_two_passable_banks() {
        let mut grid = TerrainGrid::new(0, 0, 5, 1);
        grid.set_building(2, 0, 1, 1, true);
        let moves = MovePreviews::default();
        let goal = (4, 0);
        assert!(moves.can_reach((&grid).into(), Loco::Track, (2, 0), goal));
        assert!(!moves.can_reach((&grid).into(), Loco::Track, (1, 0), goal));
        assert!(moves.can_reach(Grid::ground(&grid), Loco::Track, (1, 0), goal));
        let moves = MovePreviews::default();
        assert!(moves.can_reach(Grid::ground(&grid), Loco::Track, (1, 0), goal));
        assert!(!moves.can_reach((&grid).into(), Loco::Track, (1, 0), goal));
        assert!(moves.can_reach((&grid).into(), Loco::Fly, (1, 0), goal));
    }

    #[test]
    fn move_previews_need_no_weighted_route_records_even_for_a_far_detour() {
        let mut grid = TerrainGrid::new(7, 11, 131, 129);
        let start = (70, 12);
        let goal = (72, 12);
        for (wall_height, expected) in [(129, false), (128, true)] {
            grid.set_building(71, 11, 1, 129, false);
            grid.set_building(71, 11, 1, wall_height, true);
            let before = INITIALISED_CELLS.get();
            let reachable =
                MovePreviews::default().can_reach((&grid).into(), Loco::Track, start, goal);
            assert_eq!(reachable, expected);
            assert_eq!(
                INITIALISED_CELLS.get() - before,
                0,
                "weighted cells for wall height {wall_height}"
            );
            assert_eq!(
                find_path(&grid, Loco::Track, start, goal).is_some(),
                expected
            );
        }
    }

    #[test]
    fn movement_previews_match_routes_on_both_sides_of_a_ramp() {
        use crate::terrain::{Ground, Overlay};
        let mut grid = TerrainGrid::new(7, 11, 7, 5);
        let mut cells = Vec::new();
        for y in 11..16 {
            for x in 7..14 {
                let cell = grid.cell_mut(x, y).unwrap();
                cell.height = if x >= 10 { 3 } else { 0 };
                if y == 15 {
                    cell.ground = Ground::Water;
                }
                cells.push((x, y));
            }
        }
        grid.cell_mut(11, 12).unwrap().ground = Ground::Absent;
        grid.cell_mut(12, 11).unwrap().overlay = Overlay::Wall;
        grid.set_building(8, 13, 1, 1, true);
        for ramp in [0, 1] {
            grid.cell_mut(10, 13).unwrap().ramp = ramp;
            for loco in [Loco::Foot, Loco::Track, Loco::Ship, Loco::Fly] {
                for &goal in &cells {
                    let moves = MovePreviews::default();
                    for &start in &cells {
                        let expected = find_path(&grid, loco, start, goal).is_some();
                        assert_eq!(
                            moves.can_reach((&grid).into(), loco, start, goal),
                            expected,
                            "{loco:?} from {start:?} to {goal:?} with ramp {ramp}"
                        );
                    }
                }
            }
        }
    }
}
