//! A* pathfinding over the terrain grid.
//!
//! Deterministic by construction: fixed neighbour order, integer costs,
//! and heap ties broken by (f, h, y, x), never by hash or insertion
//! order. Diagonal steps cost 141% and may not cut corners past
//! impassable orthogonal neighbours.

use crate::terrain::{Loco, TerrainGrid};
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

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

    fn speed_factor(self, loco: Loco, x: u16, y: u16) -> Option<crate::Fix> {
        self.terrain
            .route_speed(loco, x, y, || match self.buildings {
                Buildings::All => false,
                Buildings::Visible(r) => r.hidden(x, y),
                Buildings::Ignore => true,
            })
    }

    pub fn passable(self, loco: Loco, x: u16, y: u16) -> bool {
        self.speed_factor(loco, x, y).is_some()
    }
}

// Reuse the destination speed for the cost calculation after checking the step.
fn step_speed(
    grid: Grid<'_>,
    loco: Loco,
    (x, y): (u16, u16),
    (nx, ny): (u16, u16),
) -> Option<crate::Fix> {
    let speed = grid.speed_factor(loco, nx, ny)?;
    let clear = grid.terrain.height_allows_step(loco, x, y, nx, ny)
        && (x == nx || y == ny || (grid.passable(loco, nx, y) && grid.passable(loco, x, ny)));
    clear.then_some(speed)
}

pub(crate) fn legal_step(grid: Grid<'_>, loco: Loco, from: (u16, u16), to: (u16, u16)) -> bool {
    step_speed(grid, loco, from, to).is_some()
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
    loco: Loco,
    from: (u16, u16),
    to: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    find_path_avoiding(grid, loco, from, to, &[])
}

/// Nearest cell to `to` that `loco` may stand on, searching square rings
/// out to `max_r` in fixed (y, x) order; `to` itself when passable.
pub fn nearest_passable(
    grid: &TerrainGrid,
    loco: Loco,
    to: (u16, u16),
    max_r: i32,
) -> Option<(u16, u16)> {
    nearest(grid.into(), loco, to, max_r)
}

pub(crate) fn nearest(
    grid: Grid<'_>,
    loco: Loco,
    to: (u16, u16),
    max_r: i32,
) -> Option<(u16, u16)> {
    for r in 0..=max_r {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let (x, y) = (i32::from(to.0) + dx, i32::from(to.1) + dy);
                let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                    continue;
                };
                if grid.passable(loco, x, y) {
                    return Some((x, y));
                }
            }
        }
    }
    None
}

/// As [`find_path`], additionally treating `avoid` cells (e.g. cells
/// other units stand on) as blocked, except the goal itself.
pub fn find_path_avoiding(
    grid: &TerrainGrid,
    loco: Loco,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
) -> Option<Vec<(u16, u16)>> {
    if grid.cell(from.0, from.1).is_none() || grid.cell(to.0, to.1).is_none() {
        return None;
    }
    if from == to {
        return Some(Vec::new());
    }
    if !grid.passable(loco, to.0, to.1) {
        return None;
    }
    find_path_until(grid.into(), loco, from, to, avoid, |cell| cell == to)
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static SEARCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INITIALISED_CELLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// A cursor preview can search once per selected unit. Allocate cell records
// only in the parts of the map reached by this search or its avoid list.
const SIDE: usize = 16;
type Page = [Visit; SIDE * SIDE];

#[derive(Clone, Copy)]
struct Visit {
    cost: i64,
    // Every cell except the start gets a parent before it enters the heap.
    parent: usize,
    closed: bool,
    blocked: bool,
}

const UNSEEN: Visit = Visit {
    cost: i64::MAX,
    parent: usize::MAX,
    closed: false,
    blocked: false,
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

    fn visited(&self, x: usize, y: usize) -> bool {
        let (slot, offset) = self.indices(x, y);
        self.pages[slot]
            .as_ref()
            .is_some_and(|page| page[offset].closed)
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
}

pub(crate) struct FailedMove {
    goal: (u16, u16),
    loco: Loco,
    ignore_buildings: bool,
    cells: SearchCells,
}

// One immutable route view has one sight policy. A direct move may also
// ignore buildings, unlike a move that substitutes a nearby destination.
pub(crate) fn can_reach(
    view: Grid<'_>,
    loco: Loco,
    from: (u16, u16),
    goal: (u16, u16),
    failed: &OnceCell<FailedMove>,
) -> bool {
    let ignore_buildings = matches!(view.buildings, Buildings::Ignore);
    // A path from any visited start would have let the first search
    // reach this goal. A different island still needs its own search.
    if failed.get().is_some_and(|first| {
        let w = view.terrain.width();
        first.goal == goal
            && first.loco == loco
            && first.ignore_buildings == ignore_buildings
            && view
                .terrain
                .local_index(from.0, from.1)
                .is_some_and(|i| first.cells.visited(i % w, i / w))
    }) {
        return false;
    }
    search(
        view,
        loco,
        from,
        goal,
        &[],
        |cell| cell == goal,
        |cells| {
            failed.get_or_init(|| FailedMove {
                goal,
                loco,
                ignore_buildings,
                cells,
            });
        },
    )
    .is_some()
}

/// Search towards a reference cell and stop at the first acceptable stand.
/// A refinery centre can guide the search even though its footprint is blocked.
pub(crate) fn find_path_until(
    view: Grid<'_>,
    loco: Loco,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
    arrived: impl Fn((u16, u16)) -> bool,
) -> Option<Vec<(u16, u16)>> {
    search(view, loco, from, to, avoid, arrived, |_| {})
}

fn search(
    view: Grid<'_>,
    loco: Loco,
    from: (u16, u16),
    to: (u16, u16),
    avoid: &[(u16, u16)],
    arrived: impl Fn((u16, u16)) -> bool,
    exhausted: impl FnOnce(SearchCells),
) -> Option<Vec<(u16, u16)>> {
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
    let heuristic = |i: usize| -> i64 {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let (gx, gy) = ((goal % w) as i64, (goal / w) as i64);
        let (dx, dy) = ((x - gx).abs(), (y - gy).abs());
        // Octile distance at the minimum cell cost scale.
        25_600 * (dx + dy) + (36_200 - 2 * 25_600) * dx.min(dy)
    };
    // (f, h, y, x) packed so Reverse gives a total, deterministic order.
    let key = |f: i64, hh: i64, i: usize| (Reverse(f), Reverse(hh), Reverse(i / w), Reverse(i % w));
    type HeapKey = (
        Reverse<i64>,
        Reverse<i64>,
        Reverse<usize>,
        Reverse<usize>,
        usize,
    );
    let mut open: BinaryHeap<HeapKey> = BinaryHeap::new();
    cells.at(start % w, start / w).cost = 0;
    let h0 = heuristic(start);
    let (a, b, c, d) = key(h0, h0, start);
    open.push((a, b, c, d, start));
    while let Some((_, _, _, _, cur)) = open.pop() {
        let current = cells.at(cur % w, cur / w);
        if current.closed {
            continue;
        }
        current.closed = true;
        let cost_so_far = current.cost;
        let from_cell = grid.cell_at_local(cur % w, cur / w);
        if arrived(from_cell) {
            let mut path = Vec::new();
            let mut at = cur;
            while at != start {
                path.push(grid.cell_at_local(at % w, at / w));
                at = cells.at(at % w, at / w).parent;
            }
            path.reverse();
            return Some(path);
        }
        let (cx, cy) = ((cur % w) as i32, (cur / w) as i32);
        for (dx, dy) in DIRS {
            let (nx, ny) = (cx + dx, cy + dy);
            if nx < 0 || ny < 0 || nx as usize >= w || ny as usize >= h {
                continue;
            }
            let to_cell = grid.cell_at_local(nx as usize, ny as usize);
            let Some(speed) = step_speed(view, loco, from_cell, to_cell) else {
                continue;
            };
            let next = cells.at(nx as usize, ny as usize);
            if next.blocked {
                continue;
            }
            let ng = cost_so_far + enter_cost(speed, dx != 0 && dy != 0);
            if ng < next.cost {
                next.cost = ng;
                next.parent = cur;
                let ni = ny as usize * w + nx as usize;
                let hh = heuristic(ni);
                let (a, b, c, d) = key(ng + hh, hh, ni);
                open.push((a, b, c, d, ni));
            }
        }
    }
    exhausted(cells);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::TerrainGrid;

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
