//! Share the cost of a long detour during one movement phase. Only terrain
//! is fixed for the phase. Replans around mobile units still search afresh.
use super::{clear_edge, enter_cost, search, Grid, Loco, MovePreviews, Target, TerrainGrid, DIRS};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Cell = (u16, u16);

pub(crate) struct MoveRoutes<'a> {
    grid: &'a TerrainGrid,
    candidate: Option<(Loco, Cell)>,
    costs: Option<Costs>,
    failed: Option<(Loco, Cell)>,
    ground: MovePreviews,
}

impl<'a> MoveRoutes<'a> {
    pub(crate) fn new(grid: &'a TerrainGrid) -> Self {
        Self {
            grid,
            candidate: None,
            costs: None,
            failed: None,
            ground: MovePreviews::default(),
        }
    }

    pub(crate) fn terrain(&self) -> &'a TerrainGrid {
        self.grid
    }

    // A failed route can still approach a building. Only reject another
    // start if it cannot reach the goal even with all foundations removed.
    pub(crate) fn disconnected(&self, loco: Loco, from: Cell, to: Cell) -> bool {
        self.failed == Some((loco, to))
            && !self
                .ground
                .can_reach(Grid::ground(self.grid), loco, from, to)
    }

    pub(crate) fn route(&mut self, loco: Loco, from: Cell, to: Cell) -> Option<Vec<Cell>> {
        let grid = self.grid;
        if self.candidate == Some((loco, to)) && grid.passable(loco, from.0, from.1) {
            let start = grid.local_index(from.0, from.1)?;
            let goal = grid.local_index(to.0, to.1)?;
            let costs = self.costs.get_or_insert_with(|| Costs::new(grid, goal));
            let Some(guide) = costs.guide(grid, loco, start) else {
                self.failed.get_or_insert((loco, to));
                return None;
            };
            if let Some(route) = search(grid.into(), loco, from, to, &[], Target::Guided(guide)) {
                return Some(route.path);
            }
            // A faster surface or a long diagonal can change the heap order.
            // Stop filtering for this tick if a skipped step could win a tie.
            self.candidate = None;
        }
        let Some(route) = search(grid.into(), loco, from, to, &[], Target::Exact) else {
            self.failed.get_or_insert((loco, to));
            return None;
        };
        // Only allocate distances after one route has already
        // explored a substantial part of the map. Keep one field per tick.
        if self.costs.is_none()
            && self.candidate.is_none()
            && route.expanded >= 1024.max(grid.width() * grid.height() / 8)
        {
            self.candidate = Some((loco, to));
        }
        Some(route.path)
    }
}

struct Costs {
    distance: Vec<i64>,
    open: BinaryHeap<Reverse<(i64, usize)>>,
}

impl Costs {
    fn new(grid: &TerrainGrid, goal: usize) -> Self {
        let mut distance = vec![i64::MAX; grid.width() * grid.height()];
        distance[goal] = 0;
        Self {
            distance,
            open: BinaryHeap::from([Reverse((0, goal))]),
        }
    }

    // Extend reverse Dijkstra just far enough for the next start. Charge
    // the speed of the cell entered in the original direction of travel.
    fn guide(&mut self, grid: &TerrainGrid, loco: Loco, start: usize) -> Option<Guide<'_>> {
        let (w, h) = (grid.width(), grid.height());
        while let Some(&Reverse((cost, cur))) = self.open.peek() {
            if cost > self.distance[start] {
                break;
            }
            self.open.pop();
            if cost != self.distance[cur] {
                continue;
            }
            let (x, y) = (cur % w, cur / w);
            let to = grid.cell_at_local(x, y);
            let speed = grid.speed_factor(loco, to.0, to.1)?;
            let straight = cost + enter_cost(speed, false);
            let diagonal = cost + enter_cost(speed, true);
            for (dx, dy) in DIRS {
                let (px, py) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                if px >= w || py >= h {
                    continue;
                }
                let prev = py * w + px;
                let next = if dx != 0 && dy != 0 {
                    diagonal
                } else {
                    straight
                };
                if next >= self.distance[prev] {
                    continue;
                }
                let from = grid.cell_at_local(px, py);
                if grid.passable(loco, from.0, from.1) && clear_edge(grid.into(), loco, from, to) {
                    self.distance[prev] = next;
                    self.open.push(Reverse((next, prev)));
                }
            }
        }
        (self.distance[start] != i64::MAX).then_some(Guide {
            distance: &self.distance,
            min_extra: i64::MAX,
            peak: 0,
        })
    }
}

// Keep every cheapest step. A* still visits them in the original (f,h,y,x)
// order, so equal costs choose the same parents. A discarded route costs
// at least min_extra more wherever it rejoins a cheapest route. It could
// close that cell first only if its priority can tie or beat a previous peak.
// In that case the caller must run the unfiltered search.
pub(super) struct Guide<'a> {
    distance: &'a [i64],
    min_extra: i64,
    peak: i64,
}

impl Guide<'_> {
    pub(super) fn allows(&mut self, cur: usize, next: usize, step: i64) -> bool {
        // All distances through the start cost are final. An unsettled
        // neighbour is at least as far away as the current cell.
        let saved = (self.distance[cur] - self.distance[next]).max(0);
        let extra = step - saved;
        if extra == 0 {
            return true;
        }
        self.min_extra = self.min_extra.min(extra);
        false
    }

    pub(super) fn order_is_safe(&mut self, priority: i64) -> bool {
        self.peak = self.peak.max(priority);
        self.peak - priority < self.min_extra
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::{find_path, SEARCHES};
    use crate::terrain::Ground;

    #[test]
    fn detours_use_the_cost_of_entering_each_cell_and_keep_both_openings() {
        let mut grid = TerrainGrid::new(7, 11, 64, 64);
        let goal = (44, 43);
        for y in 12..74 {
            grid.cell_mut(39, y).unwrap().ground = Ground::Cliff;
        }
        for x in 27..39 {
            grid.cell_mut(x, 62).unwrap().ground = Ground::Rough;
        }
        let mut routes = MoveRoutes::new(&grid);
        for (index, start) in [(33, 42), (36, 38), (28, 52), (34, 45)]
            .into_iter()
            .enumerate()
        {
            let expected = find_path(&grid, Loco::Track, start, goal).unwrap();
            let before = SEARCHES.get();
            let path = routes.route(Loco::Track, start, goal).unwrap();
            assert_eq!(path, expected);
            assert_eq!(SEARCHES.get() - before, 1);
            assert_eq!(routes.costs.is_some(), index != 0);
            if index == 1 {
                assert!(path.contains(&(39, 11)));
            }
            if index == 2 {
                assert!(path.contains(&(39, 74)));
            }
        }
        for (loco, from, to) in [
            (Loco::Fly, (36, 43), goal),
            (Loco::Track, (34, 43), (15, 43)),
            (Loco::Track, (39, 43), goal),
            (Loco::Track, (34, 44), goal),
        ] {
            assert_eq!(
                routes.route(loco, from, to),
                find_path(&grid, loco, from, to)
            );
        }
    }

    #[test]
    fn a_failed_detour_does_not_hide_an_approach_across_open_ground() {
        let mut grid = TerrainGrid::new(0, 0, 16, 16);
        grid.set_building(8, 0, 1, 16, true);
        let goal = (12, 6);
        let mut routes = MoveRoutes::new(&grid);
        assert!(routes.route(Loco::Track, (3, 6), goal).is_none());
        assert!(!routes.disconnected(Loco::Track, (4, 6), goal));
        assert!(routes.route(Loco::Track, (4, 6), goal).is_none());
        assert!(routes.route(Loco::Track, (10, 6), goal).is_some());
    }

    #[test]
    fn a_faster_parallel_road_can_require_the_original_queue_order() {
        let mut grid = TerrainGrid::new(0, 0, 24, 4);
        for x in 0..24 {
            grid.cell_mut(x, 1).unwrap().ground = Ground::Paved;
        }
        let (start, goal) = ((1, 2), (21, 2));
        let expected = find_path(&grid, Loco::Track, start, goal).unwrap();
        assert!(expected.iter().all(|&(_, y)| y == 2));
        let mut routes = MoveRoutes::new(&grid);
        routes.candidate = Some((Loco::Track, goal));
        let before = SEARCHES.get();
        assert_eq!(routes.route(Loco::Track, start, goal), Some(expected));
        assert_eq!(SEARCHES.get() - before, 2, "retry with the original queue");
        assert!(routes.candidate.is_none());
    }
}
