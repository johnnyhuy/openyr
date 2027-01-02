//! A* pathfinding over the terrain grid.
//!
//! Deterministic by construction: fixed neighbour order, integer costs,
//! and heap ties broken by (f, h, y, x), never by hash or insertion
//! order. Diagonal steps cost 141% and may not cut corners past
//! impassable orthogonal neighbours.

mod detour;
mod preview;

use crate::terrain::{Mover, TerrainGrid};
pub(crate) use detour::MoveRoutes;
pub(crate) use preview::MovePreviews;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// Fixed neighbour order: N, NE, E, SE, S, SW, W, NW (map cells, y down).
pub(crate) const DIRS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

#[derive(Clone, Copy)]
pub(crate) struct Grid<'a> {
    pub terrain: &'a TerrainGrid,
    pub buildings: Buildings<'a>,
}

#[derive(Clone, Copy)]
pub(crate) enum Buildings<'a> {
    All,
    Visible(&'a crate::Routes<'a>),
    Ignore,
}

impl<'a> From<&'a TerrainGrid> for Grid<'a> {
    fn from(terrain: &'a TerrainGrid) -> Self {
        Self {
            terrain,
            buildings: Buildings::All,
        }
    }
}

impl<'a> Grid<'a> {
    pub fn ground(terrain: &'a TerrainGrid) -> Self {
        Self {
            terrain,
            buildings: Buildings::Ignore,
        }
    }

    fn speed_factor(self, mover: impl Into<Mover>, x: u16, y: u16) -> Option<crate::Fix> {
        self.terrain
            .route_speed(mover, x, y, || match self.buildings {
                Buildings::All => false,
                Buildings::Visible(r) => r.hidden(x, y),
                Buildings::Ignore => true,
            })
    }

    pub fn passable(self, mover: impl Into<Mover>, x: u16, y: u16) -> bool {
        self.speed_factor(mover, x, y).is_some()
    }

    pub(crate) fn may_reach(
        self,
        mover: impl Into<Mover>,
        from: (u16, u16),
        to: (u16, u16),
    ) -> bool {
        match self.buildings {
            Buildings::All => self.terrain.can_reach(mover, false, from, to),
            Buildings::Ignore | Buildings::Visible(_) => {
                self.terrain.can_reach(mover, true, from, to)
            }
        }
    }
}

// Reuse the destination speed for the cost calculation after checking the step.
fn step_speed(
    grid: Grid<'_>,
    mover: Mover,
    (x, y): (u16, u16),
    (nx, ny): (u16, u16),
) -> Option<crate::Fix> {
    let speed = grid.speed_factor(mover, nx, ny)?;
    clear_edge(grid, mover, (x, y), (nx, ny)).then_some(speed)
}

// The caller checks the destination surface. Several incoming steps
// can share that check when working backwards from the destination.
fn clear_edge(grid: Grid<'_>, mover: Mover, (x, y): (u16, u16), (nx, ny): (u16, u16)) -> bool {
    grid.terrain.height_allows_step(mover.loco, x, y, nx, ny)
        && (x == nx || y == ny || (grid.passable(mover, nx, y) && grid.passable(mover, x, ny)))
}

pub(crate) fn legal_step(
    grid: Grid<'_>,
    mover: impl Into<Mover>,
    from: (u16, u16),
    to: (u16, u16),
) -> bool {
    step_speed(grid, mover.into(), from, to).is_some()
}

fn enter_cost(speed: crate::Fix, diagonal: bool) -> i64 {
    // Cost inversely proportional to speed: 100% ground = 25600.
    let base = 6_553_600i64 / i64::from(speed.raw()).max(1);
    if diagonal {
        base * 141 / 100
    } else {
        base
    }
}

/// Path from `from` to `to` (both map cells), excluding `from`,
/// including `to`. `None` when unreachable or an endpoint is impassable.
pub fn find_path(
    grid: &TerrainGrid,
    mover: impl Into<Mover>,
    from: (u16, u16),
    to: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    find_path_avoiding(grid, mover, from, to, &[])
}

/// Nearest cell to `to` that `mover` may stand on, searching square rings
/// out to `max_r` in fixed (y, x) order; `to` itself when passable.
pub fn nearest_passable(
    grid: &TerrainGrid,
    mover: impl Into<Mover>,
    to: (u16, u16),
    max_r: i32,
) -> Option<(u16, u16)> {
    nearest(grid.into(), mover, to, max_r)
}

pub(crate) fn nearest(
    grid: Grid<'_>,
    mover: impl Into<Mover>,
    to: (u16, u16),
    max_r: i32,
) -> Option<(u16, u16)> {
    let mover = mover.into();
    rings(to, max_r).find(|&(x, y)| grid.passable(mover, x, y))
}

/// The cells around `to`, one square ring after another, in (y, x) order.
pub(crate) fn rings(to: (u16, u16), max_r: i32) -> impl Iterator<Item = (u16, u16)> {
    (0..=max_r)
        .flat_map(|r| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (r, dx, dy))))
        .filter(|&(r, dx, dy): &(i32, i32, i32)| dx.abs() == r || dy.abs() == r)
        .filter_map(move |(_, dx, dy)| {
            Some((
                u16::try_from(i32::from(to.0) + dx).ok()?,
                u16::try_from(i32::from(to.1) + dy).ok()?,
            ))
        })
}

/// As [`find_path`], additionally treating `avoid` cells (e.g. cells
/// other units stand on) as blocked, except the goal itself.
pub fn find_path_avoiding(
    grid: &TerrainGrid,
    mover: impl Into<Mover>,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
) -> Option<Vec<(u16, u16)>> {
    let mover = mover.into();
    if grid.cell(from.0, from.1).is_none() || grid.cell(to.0, to.1).is_none() {
        return None;
    }
    if from == to {
        return Some(Vec::new());
    }
    if !grid.passable(mover, to.0, to.1) {
        return None;
    }
    if !grid.can_reach(mover, false, from, to) {
        return None;
    }
    search(grid.into(), mover, from, to, avoid, Target::Exact).map(|route| route.path)
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static INITIALISED_CELLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// Allocate route records only in the parts of the map reached by the
// search or its avoid list.
const SIDE: usize = 16;
type Page = [Visit; SIDE * SIDE];

#[derive(Clone, Copy)]
struct Visit {
    cost: i64,
    // Every cell except the start gets a parent before it enters the heap.
    parent: usize,
    closed: bool,
    blocked: bool,
    reaches_goal: bool,
}

const UNSEEN: Visit = Visit {
    cost: i64::MAX,
    parent: usize::MAX,
    closed: false,
    blocked: false,
    reaches_goal: false,
};

struct SearchCells {
    columns: usize,
    pages: Vec<Option<Box<Page>>>,
}

impl SearchCells {
    fn new(width: usize, height: usize) -> Self {
        let columns = width.div_ceil(SIDE);
        Self {
            columns,
            pages: vec![None; columns * height.div_ceil(SIDE)],
        }
    }

    fn indices(&self, x: usize, y: usize) -> (usize, usize) {
        let slot = (y / SIDE) * self.columns + x / SIDE;
        (slot, (y % SIDE) * SIDE + x % SIDE)
    }

    fn at(&mut self, x: usize, y: usize) -> &mut Visit {
        let (slot, offset) = self.indices(x, y);
        let page = self.pages[slot].get_or_insert_with(|| {
            #[cfg(test)]
            INITIALISED_CELLS.set(INITIALISED_CELLS.get() + SIDE * SIDE);
            Box::new([UNSEEN; SIDE * SIDE])
        });
        &mut page[offset]
    }

    // Walk backwards from an exact destination. A* remains responsible for
    // every route and tie break. We can only prove that no route exists.
    fn goal_is_isolated(
        &mut self,
        view: Grid<'_>,
        mover: Mover,
        pending: &mut VecDeque<usize>,
    ) -> bool {
        let Some(next) = pending.pop_front() else {
            return false;
        };
        let grid = view.terrain;
        let w = grid.width();
        let (cx, cy) = (next % w, next / w);
        let cell = grid.cell_at_local(cx, cy);
        for (dx, dy) in DIRS {
            let (x, y) = (cx as i32 + dx, cy as i32 + dy);
            if x < 0 || y < 0 || x as usize >= w || y as usize >= grid.height() {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let visit = self.at(x, y);
            // Stop checking on contact with the forward search. Test this
            // first because even a blocked starting cell can have an exit.
            if visit.cost != i64::MAX {
                pending.clear();
                return false;
            }
            if visit.blocked || visit.reaches_goal {
                continue;
            }
            let previous = grid.cell_at_local(x, y);
            if view.passable(mover, previous.0, previous.1)
                && legal_step(view, mover, previous, cell)
            {
                visit.reaches_goal = true;
                pending.push_back(y * w + x);
            }
        }
        pending.is_empty()
    }
}

/// Search towards a reference cell and stop at the first acceptable stand.
/// A refinery centre can guide the search even though its footprint is blocked.
pub(crate) fn find_path_until(
    view: Grid<'_>,
    mover: impl Into<Mover>,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
    arrived: impl Fn((u16, u16)) -> bool,
) -> Option<Vec<(u16, u16)>> {
    search(view, mover.into(), from, to, avoid, Target::Stand(&arrived)).map(|route| route.path)
}

struct Route {
    path: Vec<(u16, u16)>,
    expanded: usize,
}

enum Target<'a> {
    Exact,
    Stand(&'a dyn Fn((u16, u16)) -> bool),
    Guided(detour::Guide<'a>),
}

// Octile distance used for queue order. Faster surfaces can cost less.
fn estimate(i: usize, goal: usize, width: usize) -> i64 {
    let dx = (i % width).abs_diff(goal % width) as i64;
    let dy = (i / width).abs_diff(goal / width) as i64;
    25_600 * (dx + dy) + (36_200 - 2 * 25_600) * dx.min(dy)
}

fn search(
    view: Grid<'_>,
    mover: Mover,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
    mut target: Target<'_>,
) -> Option<Route> {
    #[cfg(test)]
    SEARCHES.set(SEARCHES.get() + 1);
    let grid = view.terrain;
    let (w, h) = (grid.width(), grid.height());
    let start = grid.local_index(from.0, from.1)?;
    let goal = grid.local_index(to.0, to.1)?;
    let mut cells = SearchCells::new(w, h);
    for &(x, y) in avoid {
        if let Some(i) = grid.local_index(x, y) {
            cells.at(i % w, i / w).blocked = i != goal;
        }
    }
    let heuristic = |i: usize| estimate(i, goal, w);
    // A row-major index orders ties by y, then x.
    let mut open = BinaryHeap::new();
    cells.at(start % w, start / w).cost = 0;
    let h0 = heuristic(start);
    open.push(Reverse((h0, h0, start)));
    let mut expanded = 0usize;
    let mut pending = VecDeque::new();
    while let Some(Reverse((priority, _, cur))) = open.pop() {
        let current = cells.at(cur % w, cur / w);
        if current.closed {
            continue;
        }
        current.closed = true;
        let cost_so_far = current.cost;
        let from_cell = grid.cell_at_local(cur % w, cur / w);
        if let Target::Guided(guide) = &mut target {
            if !guide.order_is_safe(cur, cost_so_far, priority) {
                return None;
            }
        }
        let arrived = match &target {
            Target::Stand(stand) => stand(from_cell),
            _ => cur == goal,
        };
        if arrived {
            let mut path = Vec::new();
            let mut at = cur;
            while at != start {
                path.push(grid.cell_at_local(at % w, at / w));
                at = cells.at(at % w, at / w).parent;
            }
            path.reverse();
            return Some(Route { path, expanded });
        }
        // Leave short routes alone. A stand may be outside an enclosure
        // even if its reference cell is inaccessible. For longer exact
        // routes, check one cell from the goal for every eight from here.
        expanded += 1;
        if expanded == 64 && matches!(target, Target::Exact) {
            cells.at(goal % w, goal / w).reaches_goal = true;
            pending.push_back(goal);
        }
        if expanded.is_multiple_of(8) && cells.goal_is_isolated(view, mover, &mut pending) {
            return None;
        }
        let (cx, cy) = ((cur % w) as i32, (cur / w) as i32);
        for (dx, dy) in DIRS {
            let (nx, ny) = (cx + dx, cy + dy);
            if nx < 0 || ny < 0 || nx as usize >= w || ny as usize >= h {
                continue;
            }
            let to_cell = grid.cell_at_local(nx as usize, ny as usize);
            let Some(speed) = step_speed(view, mover, from_cell, to_cell) else {
                continue;
            };
            let ni = ny as usize * w + nx as usize;
            let ng = cost_so_far + enter_cost(speed, dx != 0 && dy != 0);
            if let Target::Guided(guide) = &mut target {
                if !guide.allows(ni, ng, ng + heuristic(ni)) {
                    continue;
                }
            }
            let next = cells.at(nx as usize, ny as usize);
            if next.blocked {
                continue;
            }
            if ng < next.cost {
                next.cost = ng;
                next.parent = cur;
                let hh = heuristic(ni);
                open.push(Reverse((ng + hh, hh, ni)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{Loco, TerrainGrid};

    fn grid_with_wall() -> TerrainGrid {
        // 5x5 clear, wall column x=2 except a gap at y=4 (raw 15 = cliff).
        let mut tiles = Vec::new();
        for y in 0..5u16 {
            for x in 0..5u16 {
                let raw = if x == 2 && y != 4 { 15 } else { 13 };
                tiles.push((x, y, 0, raw, 0));
            }
        }
        TerrainGrid::from_tiles(0, 0, 5, 5, tiles.into_iter())
    }

    #[test]
    fn a_sealed_courtyard_does_not_search_the_whole_outside() {
        let mut grid = TerrainGrid::new(7, 11, 256, 256);
        let (start, goal) = ((125, 139), (139, 139));
        grid.set_building(135, 135, 8, 2, true);
        grid.set_building(135, 141, 8, 2, true);
        grid.set_building(135, 137, 2, 4, true);
        grid.set_building(141, 137, 2, 4, true);
        let before = INITIALISED_CELLS.get();
        assert_eq!(find_path(&grid, Loco::Track, start, goal), None);
        let cells = INITIALISED_CELLS.get() - before;
        assert!(cells <= 4096, "closed ring initialised {cells} cells");

        let gate = (138, 135);
        grid.set_building(gate.0, gate.1, 1, 2, false);
        let route = find_path(&grid, Loco::Track, start, goal).unwrap();
        assert!(route.contains(&gate));
        assert_eq!(route.last(), Some(&goal));
        let before = INITIALISED_CELLS.get();
        assert_eq!(
            find_path_avoiding(&grid, Loco::Track, start, goal, &[gate]),
            None
        );
        let cells = INITIALISED_CELLS.get() - before;
        assert!(cells <= 4096, "occupied gate initialised {cells} cells");
    }

    #[test]
    fn a_large_enclosure_still_allows_a_distant_gate() {
        let mut grid = TerrainGrid::new(0, 0, 256, 256);
        let start = (20, 128);
        let goal = (128, 128);
        for x in [120, 135] {
            grid.set_building(x, 120, 1, 16, true);
        }
        for y in [120, 135] {
            grid.set_building(120, y, 16, 1, true);
        }
        let before = INITIALISED_CELLS.get();
        assert_eq!(find_path(&grid, Loco::Foot, start, goal), None);
        let cells = INITIALISED_CELLS.get() - before;
        assert!(cells < 8192, "large ring initialised {cells} cells");
        let gate = (135, 133);
        grid.set_building(gate.0, gate.1, 1, 1, false);
        let exact = find_path_avoiding(&grid, Loco::Foot, start, goal, &[start, goal]).unwrap();
        assert!(exact.contains(&gate));
        let full = find_path_until((&grid).into(), Loco::Foot, start, goal, &[], |p| p == goal);
        assert_eq!(Some(exact), full);
    }

    #[test]
    fn a_long_approach_can_stop_beside_an_isolated_reference_cell() {
        let mut grid = TerrainGrid::new(0, 0, 128, 5);
        grid.set_building(100, 0, 3, 5, true);
        grid.set_building(101, 2, 1, 1, false);
        let start = (0, 2);
        let reference = (101, 2);
        assert_eq!(find_path(&grid, Loco::Foot, start, reference), None);
        let stand = (99, 2);
        let route = find_path_until((&grid).into(), Loco::Foot, start, reference, &[], |p| {
            p == stand
        });
        assert_eq!(route.unwrap().last(), Some(&stand));
    }

    #[test]
    fn short_routes_only_initialise_nearby_cells() {
        let grid = TerrainGrid::new(7, 11, 512, 512);
        let before = INITIALISED_CELLS.get();
        let path = find_path(&grid, Loco::Track, (37, 41), (41, 45)).unwrap();
        assert_eq!(path, [(38, 42), (39, 43), (40, 44), (41, 45)]);
        let cells = INITIALISED_CELLS.get() - before;
        assert!(
            (path.len()..=1024).contains(&cells),
            "initialised {cells} cells"
        );
    }

    #[test]
    fn a_nearby_goal_can_require_a_detour_to_the_far_edge() {
        let mut grid = TerrainGrid::new(0, 0, 65, 65);
        grid.set_building(31, 0, 1, 64, true);
        let start = (30, 1);
        let goal = (32, 1);
        let gap = (31, 64);
        let route = find_path(&grid, Loco::Track, start, goal).unwrap();
        assert!(route.contains(&gap));
        assert_eq!(route.last(), Some(&goal));
        assert_eq!(
            find_path_avoiding(&grid, Loco::Track, start, goal, &[gap]),
            None
        );
    }

    #[test]
    fn a_detour_across_partial_blocks_keeps_tie_order_and_goal_access() {
        let grid = TerrainGrid::new(7, 11, 35, 37);
        let start = (37, 41);
        let goal = (41, 45);
        let path = find_path_avoiding(
            &grid,
            Loco::Track,
            start,
            goal,
            &[start, (38, 42), goal, (42, 45)],
        )
        .unwrap();
        assert_eq!(path, [(38, 41), (39, 42), (40, 43), (41, 44), goal]);
        let direct = find_path(&grid, Loco::Track, start, goal).unwrap();
        assert_eq!(direct, [(38, 42), (39, 43), (40, 44), goal]);
    }

    #[test]
    fn path_detours_through_the_gap() {
        let g = grid_with_wall();
        let path = find_path(&g, Loco::Track, (0, 0), (4, 0)).expect("path exists");
        assert!(path.contains(&(2, 4)), "must use the gap: {path:?}");
        assert_eq!(path.last(), Some(&(4, 0)));
        // Same request is deterministic.
        assert_eq!(path, find_path(&g, Loco::Track, (0, 0), (4, 0)).unwrap());
    }

    #[test]
    fn unreachable_returns_none() {
        let g = grid_with_wall();
        // Cliff cell itself is not a legal target.
        assert_eq!(find_path(&g, Loco::Foot, (0, 0), (2, 0)), None);
        // Ships go nowhere on land.
        assert_eq!(find_path(&g, Loco::Ship, (0, 0), (4, 0)), None);
    }

    #[test]
    fn sparse_map_paths_detour_and_reject_absent_endpoints_and_corners() {
        let grid = TerrainGrid::from_tiles(
            0,
            0,
            3,
            3,
            (0..3).flat_map(|y| {
                (0..3).filter_map(move |x| ((x, y) != (1, 1)).then_some((x, y, 0, 13, 0)))
            }),
        );
        for loco in [Loco::Foot, Loco::Track, Loco::Fly] {
            let path = find_path(&grid, loco, (0, 1), (2, 1)).unwrap();
            assert_eq!(path.len(), 4, "no diagonal corner cutting: {path:?}");
            assert!(path.iter().all(|&(x, y)| grid.cell(x, y).is_some()));
            assert_eq!(find_path(&grid, loco, (0, 1), (1, 1)), None);
            assert_eq!(find_path(&grid, loco, (1, 1), (0, 1)), None);
            assert_eq!(find_path(&grid, loco, (1, 1), (1, 1)), None);
        }
    }

    #[test]
    fn avoiding_routes_around_units_and_nearest_passable_skips_cliffs() {
        let g = grid_with_wall();
        // Block the direct row; the path must step off y=0.
        let p = find_path_avoiding(&g, Loco::Track, (0, 0), (1, 0), &[(1, 0)])
            .expect("goal itself never avoided");
        assert_eq!(p, vec![(1, 0)]);
        let p = find_path_avoiding(&g, Loco::Track, (0, 4), (4, 4), &[(2, 4)]);
        assert_eq!(p, None, "the only gap is held");
        // Cliff (2,0): nearest standable cell is a neighbour in ring order.
        assert_eq!(nearest_passable(&g, Loco::Track, (2, 0), 2), Some((1, 0)));
        assert_eq!(nearest_passable(&g, Loco::Track, (0, 0), 2), Some((0, 0)));
    }
}
