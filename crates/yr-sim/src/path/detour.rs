//! Share the cost of a long detour during one movement phase. Only terrain
//! is fixed for the phase. Replans around mobile units still search afresh.
use super::{clear_edge, enter_cost, search, Grid, Loco, MovePreviews, Target, TerrainGrid, DIRS};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Cell = (u16, u16);

#[derive(Default)]
struct Detour {
    candidate: Option<(Loco, Cell)>,
    costs: Option<Costs>,
    retried_anchor: bool,
}

pub(crate) struct MoveRoutes<'a> {
    grid: &'a TerrainGrid,
    // A mixed formation can use different speeds on the same ground.
    // Keep at most two distance fields, regardless of the number of stops.
    walkers: Detour,
    others: Detour,
    failed: Option<(Loco, Cell)>,
    ground: MovePreviews,
}

impl<'a> MoveRoutes<'a> {
    pub(crate) fn new(grid: &'a TerrainGrid) -> Self {
        Self {
            grid,
            walkers: Detour::default(),
            others: Detour::default(),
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
        let detour = if loco == Loco::Foot {
            &mut self.walkers
        } else {
            &mut self.others
        };
        let nearby = detour.candidate.filter(|&(kind, anchor)| {
            kind == loco
                && anchor.0.abs_diff(to.0).max(anchor.1.abs_diff(to.1))
                    <= crate::GOAL_SEARCH_CELLS as u16
                && grid.passable(loco, from.0, from.1)
        });
        if let Some((_, anchor)) = nearby {
            let start = grid.local_index(from.0, from.1)?;
            let goal = grid.local_index(to.0, to.1)?;
            let reference = grid.local_index(anchor.0, anchor.1)?;
            let costs = detour
                .costs
                .get_or_insert_with(|| Costs::new(grid, reference));
            if let Some(guide) = costs.guide(grid, loco, start, goal) {
                let widened = guide.limit > guide.base;
                if let Some(route) = search(grid.into(), loco, from, to, &[], Target::Guided(guide))
                {
                    detour.retried_anchor = false;
                    return Some(route.path);
                }
                // A fast road can upset the queue order for just one start.
                // Give the next start a chance after a widened search, but
                // stop paying for retries if two in a row fail at the anchor.
                if anchor == to {
                    if !widened || detour.retried_anchor {
                        detour.candidate = None;
                    }
                    detour.retried_anchor = true;
                }
            } else if anchor == to {
                // Failure to reach the reference says nothing about a
                // different destination across a wall.
                self.failed.get_or_insert((loco, to));
                return None;
            }
        }
        let Some(route) = search(grid.into(), loco, from, to, &[], Target::Exact) else {
            self.failed.get_or_insert((loco, to));
            return None;
        };
        // Only allocate distances after one route has already
        // explored a substantial part of the map.
        if detour.costs.is_none()
            && detour.candidate.is_none()
            && route.expanded >= 1024.max(grid.width() * grid.height() / 8)
        {
            detour.candidate = Some((loco, to));
        }
        Some(route.path)
    }
}

struct Costs {
    goal: usize,
    overestimate: i64,
    fast_surface: bool,
    distance: Vec<i64>,
    open: BinaryHeap<Reverse<(i64, usize)>>,
}

impl Costs {
    fn new(grid: &TerrainGrid, goal: usize) -> Self {
        let mut distance = vec![i64::MAX; grid.width() * grid.height()];
        distance[goal] = 0;
        Self {
            goal,
            overestimate: 0,
            fast_surface: false,
            distance,
            open: BinaryHeap::from([Reverse((0, goal))]),
        }
    }

    // Extend reverse Dijkstra just far enough for the next start. Charge
    // the speed of the cell entered in the original direction of travel.
    fn guide(
        &mut self,
        grid: &TerrainGrid,
        loco: Loco,
        start: usize,
        goal: usize,
    ) -> Option<Guide<'_>> {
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
            // A route crossing a fast road can start on ordinary ground.
            // Wait for a speed bonus before measuring settled cells so
            // diagonal rounding alone never widens a search.
            self.fast_surface |= speed > crate::Fix::ONE;
            if self.fast_surface {
                self.overestimate = self
                    .overestimate
                    .max(super::estimate(cur, self.goal, w) - cost);
            }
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
        // Distances through the start cost are final. If the new stop
        // lies beyond that range, use the ordinary search.
        let base = self.distance[start];
        let offset = self.distance[goal];
        if base == i64::MAX || offset > base {
            return None;
        }
        // Leave room for alternatives on a detour, capped by its extra
        // cost over a direct route. This is a search budget only. The
        // queue order check still decides whether the route is usable.
        let detour = (base - super::estimate(start, self.goal, w)).max(0);
        Some(Guide {
            distance: &self.distance,
            base,
            // Allow a round trip to a nearby stop. An exhausted or
            // unsafe search retries without the limit.
            limit: base + 2 * offset + self.overestimate.min(detour),
            min_skipped_bound: i64::MAX,
            min_skipped_priority: i64::MAX,
            peak: 0,
        })
    }
}

// Cost so far plus distance to the reference cannot decrease along a
// route, even when distances are capped at the settled start cost. Once
// a route exceeds the limit, every continuation stays above the limit.
// A* still orders the retained cells by (f, h, y, x).
pub(super) struct Guide<'a> {
    distance: &'a [i64],
    base: i64,
    limit: i64,
    min_skipped_bound: i64,
    min_skipped_priority: i64,
    peak: i64,
}

impl Guide<'_> {
    fn bound(&self, cell: usize, cost: i64) -> i64 {
        cost + self.distance[cell].min(self.base)
    }

    pub(super) fn allows(&mut self, next: usize, cost: i64, priority: i64) -> bool {
        let bound = self.bound(next, cost);
        if bound <= self.limit {
            return true;
        }
        self.min_skipped_bound = self.min_skipped_bound.min(bound);
        self.min_skipped_priority = self.min_skipped_priority.min(priority);
        false
    }

    pub(super) fn order_is_safe(&mut self, cur: usize, cost: i64, priority: i64) -> bool {
        // No discarded branch can run before its first skipped step
        // reaches the front of the queue. Count ties because the other
        // queue keys could put the skipped step first.
        if priority >= self.min_skipped_priority {
            self.peak = self.peak.max(priority);
        }
        // A discarded path arriving here has the same heuristic and
        // pays at least the difference in bounds. Retry if it could
        // have beaten or tied a pop since that branch became possible.
        self.peak - priority < self.min_skipped_bound - self.bound(cur, cost)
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
            assert_eq!(routes.others.costs.is_some(), index != 0);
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
    fn nearby_formation_stops_can_choose_opposite_ends_of_a_cliff() {
        let mut grid = TerrainGrid::new(7, 11, 64, 64);
        for y in 12..74 {
            grid.cell_mut(39, y).unwrap().ground = Ground::Cliff;
        }
        let mut routes = MoveRoutes::new(&grid);
        let start = (36, 42);
        let mut count = 0;
        for y in 40..=46 {
            let goal = (44, y);
            let expected = find_path(&grid, Loco::Foot, start, goal).unwrap();
            let before = SEARCHES.get();
            let path = routes.route(Loco::Foot, start, goal).unwrap();
            count += SEARCHES.get() - before;
            assert_eq!(path, expected);
            if y == 40 {
                assert!(path.contains(&(39, 11)));
            }
            if y == 46 {
                assert!(path.contains(&(39, 74)));
            }
        }
        assert!(routes.walkers.costs.is_some());
        assert_eq!(count, 7);
    }

    #[test]
    fn a_nearby_stop_can_be_reachable_across_a_wall_from_the_reference() {
        let mut grid = TerrainGrid::new(0, 0, 32, 32);
        for y in 0..32 {
            grid.cell_mut(16, y).unwrap().ground = Ground::Cliff;
        }
        let mut routes = MoveRoutes::new(&grid);
        let anchor = (15, 16);
        let goal = (17, 16);
        routes.walkers.candidate = Some((Loco::Foot, anchor));
        for (from, to) in [((4, 16), goal), ((29, 16), goal), ((4, 16), anchor)] {
            let path = routes.route(Loco::Foot, from, to);
            assert_eq!(path, find_path(&grid, Loco::Foot, from, to));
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
    fn diagonal_rounding_alone_does_not_widen_a_detour() {
        let mut grid = TerrainGrid::new(0, 0, 16, 16);
        for y in 0..15 {
            grid.cell_mut(8, y).unwrap().ground = Ground::Cliff;
            grid.cell_mut(9, y).unwrap().ground = Ground::Road;
        }
        let goal = grid.local_index(10, 8).unwrap();
        let start = grid.local_index(6, 8).unwrap();
        let mut costs = Costs::new(&grid, goal);
        let guide = costs.guide(&grid, Loco::Foot, start, goal).unwrap();
        assert_eq!(guide.limit, guide.base);
    }

    #[test]
    fn a_skipped_step_can_compete_from_its_first_priority_tie() {
        // The retained route costs 100. The skipped branch costs at
        // least 105 and its first step has queue priority 105.
        let mut guide = Guide {
            distance: &[100, 80, 60, 40, 0],
            base: 100,
            limit: 100,
            min_skipped_bound: i64::MAX,
            min_skipped_priority: i64::MAX,
            peak: 0,
        };
        assert!(guide.order_is_safe(0, 0, 110));
        assert!(!guide.allows(1, 25, 105));
        // The start has already left the queue. A priority of 104
        // still goes first, but the next pop can tie the skipped step.
        assert!(guide.order_is_safe(2, 40, 104));
        assert!(guide.order_is_safe(3, 60, 105));
        assert!(!guide.order_is_safe(4, 100, 100));
    }

    #[test]
    fn one_unsafe_road_route_does_not_disable_the_next_detour() {
        let mut grid = TerrainGrid::new(0, 0, 64, 64);
        for y in 0..64 {
            for x in 0..64 {
                if (x + 3 * y) % 9 == 0 {
                    grid.cell_mut(x, y).unwrap().ground = Ground::Road;
                }
            }
            if y != 63 {
                grid.cell_mut(32, y).unwrap().ground = Ground::Cliff;
            }
        }
        let goal = (36, 32);
        let mut routes = MoveRoutes::new(&grid);
        for (x, searches, enabled) in [
            (22, 1, true),
            // The initial priority at x = 23 predates any skipped step.
            (23, 1, true),
            (21, 2, true),
            (24, 1, true),
            (21, 2, true),
            (21, 2, false),
        ] {
            let start = (x, 30);
            let expected = find_path(&grid, Loco::Track, start, goal).unwrap();
            let before = SEARCHES.get();
            assert_eq!(routes.route(Loco::Track, start, goal), Some(expected));
            assert_eq!(SEARCHES.get() - before, searches, "start {start:?}");
            assert_eq!(routes.others.candidate.is_some(), enabled);
        }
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
        routes.others.candidate = Some((Loco::Track, goal));
        let before = SEARCHES.get();
        assert_eq!(routes.route(Loco::Track, start, goal), Some(expected));
        assert_eq!(SEARCHES.get() - before, 2, "retry with the original queue");
        assert!(routes.others.candidate.is_none());
    }
}
