//! Where a computer puts a defence. The rules give only how far a building
//! may stand from the base. The rest of this file is an OpenYR choice.
use super::BasePlan;
use crate::{terrain::Loco, BuildingSpec, Harvest, Role, Sim, TerrainGrid, Unit};

/// Cells apart at which defences no longer get in each other's way.
const SPREAD: u16 = 6;
/// Cells around a lost defence that count as the same spot.
pub(super) const DEAD: u16 = 4;
/// Cells kept clear in front of a factory door.
const LANE: i32 = 3;
/// Cells kept clear all round a refinery.
const DOCK: i32 = 2;

// The search runs inside a tick.
const MOST_BASES: usize = 48;
const MOST_REFINERIES: usize = 4;
const MOST_MINERS: usize = 4;
const MOST_REACH: u8 = 8;
pub(super) const MOST_SITES: usize = 4096;

#[cfg(test)]
thread_local! {
    /// Searches made by this test so far.
    pub(super) static SEARCHES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Which side of the base to fill first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    Enemy,
    Away,
}

/// Cells from the first corner up to, but not including, the second.
#[derive(Clone, Copy)]
pub(super) struct Area(i32, i32, i32, i32);

impl Area {
    fn of((x, y): (u16, u16), (w, h): (u16, u16)) -> Self {
        let (x, y) = (i32::from(x), i32::from(y));
        Self(x, y, x + i32::from(w), y + i32::from(h))
    }

    fn grown(self, n: i32) -> Self {
        Self(self.0 - n, self.1 - n, self.2 + n, self.3 + n)
    }

    fn clipped(self, to: Self) -> Self {
        let (x, y) = (self.0.clamp(to.0, to.2), self.1.clamp(to.1, to.3));
        Self(x, y, self.2.clamp(x, to.2), self.3.clamp(y, to.3))
    }
}

/// Marked cells in the part of the map that a search covers. Marks outside it
/// are dropped, so a lane right across the map costs little.
struct Marks {
    around: Area,
    marked: Vec<bool>,
}

impl Marks {
    /// Room for a footprint of this size at any cell between these.
    fn over(cells: impl Iterator<Item = (u16, u16)>, size: (u16, u16)) -> Self {
        let around = cells
            .map(|cell| Area::of(cell, size))
            .reduce(|a, b| Area(a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
            .unwrap_or(Area(0, 0, 0, 0));
        let cells = (around.2 - around.0) as usize * (around.3 - around.1) as usize;
        Self {
            around,
            marked: vec![false; cells],
        }
    }

    /// The part of each row of this area that is stored.
    fn rows(&self, area: Area) -> impl Iterator<Item = std::ops::Range<usize>> {
        let (all, a) = (self.around, area.clipped(self.around));
        (a.1..a.3).map(move |y| {
            let row = (y - all.1) as usize * (all.2 - all.0) as usize;
            row + (a.0 - all.0) as usize..row + (a.2 - all.0) as usize
        })
    }

    fn mark(&mut self, area: Area) {
        for row in self.rows(area) {
            self.marked[row].fill(true);
        }
    }

    fn meets(&self, area: Area) -> bool {
        self.rows(area)
            .any(|row| self.marked[row].iter().any(|&m| m))
    }
}

impl BasePlan {
    /// The best legal cell for a new structure, or none.
    pub(super) fn site(
        &self,
        sim: &Sim,
        owner: u8,
        spec: &BuildingSpec,
        facing: Facing,
        rival: impl Fn(u8) -> bool,
    ) -> Option<(u16, u16)> {
        let grid = sim.terrain.as_ref()?;
        let size = (spec.w.max(1), spec.h.max(1));
        let (middle, ahead) = outlook(sim, owner, rival)?;
        let candidates = self.candidates(sim, owner, spec);
        let mut clear = Marks::over(candidates.iter().copied(), size);
        kept_clear(sim, grid, owner, |area| clear.mark(area));
        let mut sites: Vec<_> = candidates
            .into_iter()
            .filter(|&site| {
                let near = |&(x, y): &(u16, u16)| x.abs_diff(site.0).max(y.abs_diff(site.1));
                self.losses.iter().all(|l| near(&l.cell) > DEAD)
                    && !clear.meets(Area::of(site, size))
            })
            .map(|site| {
                let forward = (i64::from(site.0) - middle.0) * ahead.0
                    + (i64::from(site.1) - middle.1) * ahead.1;
                let gap = (self.posts.values())
                    .map(|p| p.cell.0.abs_diff(site.0).max(p.cell.1.abs_diff(site.1)))
                    .min()
                    .map_or(SPREAD, |gap| gap.min(SPREAD));
                let rank = match facing {
                    Facing::Enemy => (SPREAD - gap, -forward),
                    Facing::Away => (0, forward),
                };
                (rank, site.1, site.0)
            })
            .collect();
        sites.sort_unstable();
        sites
            .into_iter()
            .map(|(_, y, x)| (x, y))
            .find(|&(x, y)| open_all_round(grid, (x, y), size) && sim.can_place(owner, spec, x, y))
    }

    /// Whether the ordinary rules allow this structure anywhere.
    pub(super) fn fits(&self, sim: &Sim, owner: u8, spec: &BuildingSpec) -> bool {
        (self.candidates(sim, owner, spec).into_iter())
            .any(|(x, y)| sim.can_place(owner, spec, x, y))
    }

    /// Cells within reach of the base, before any of them is checked.
    pub(super) fn candidates(&self, sim: &Sim, owner: u8, spec: &BuildingSpec) -> Vec<(u16, u16)> {
        #[cfg(test)]
        SEARCHES.set(SEARCHES.get() + 1);
        let reach = u16::from(spec.adjacent.min(MOST_REACH));
        let from = |at: u16, size: u16| at.saturating_sub(reach.saturating_add(size.max(1)));
        let to = |at: u16, size: u16| at.saturating_add(size).saturating_add(reach);
        let within: Vec<_> = (sim.buildings.iter())
            .filter(|b| b.owner == owner && b.base_normal && b.hp > 0)
            .take(MOST_BASES)
            .map(|b| {
                let (x, y) = (from(b.cell.0, spec.w), from(b.cell.1, spec.h));
                (x..=to(b.cell.0, b.size.0), y..=to(b.cell.1, b.size.1))
            })
            .collect();
        let corners =
            (within.iter()).flat_map(|(x, y)| [(*x.start(), *y.start()), (*x.end(), *y.end())]);
        let mut seen = Marks::over(corners, (1, 1));
        let mut out = Vec::new();
        for (xs, ys) in within {
            for y in ys {
                for x in xs.clone() {
                    let cell = Area::of((x, y), (1, 1));
                    if seen.meets(cell) {
                        continue;
                    }
                    if out.len() == MOST_SITES {
                        return out;
                    }
                    seen.mark(cell);
                    out.push((x, y));
                }
            }
        }
        out
    }
}

/// The middle of the base and the way to the nearest rival building, or unit
/// if none has one.
fn outlook(sim: &Sim, owner: u8, rival: impl Fn(u8) -> bool) -> Option<((i64, i64), (i64, i64))> {
    let cell = |(x, y): (crate::Fix, crate::Fix)| {
        (i64::from(x.to_int_floor()), i64::from(y.to_int_floor()))
    };
    let own: Vec<_> = (sim.buildings.iter())
        .filter(|b| b.owner == owner && b.base_normal)
        .map(|b| cell(b.centre()))
        .collect();
    let n = i64::try_from(own.len()).ok().filter(|&n| n > 0)?;
    let sum = own.iter().fold((0, 0), |a, c| (a.0 + c.0, a.1 + c.1));
    let middle = (sum.0 / n, sum.1 / n);
    let away = |c: (i64, i64)| (c.0 - middle.0, c.1 - middle.1);
    let far = |c: &(i64, i64)| c.0 * c.0 + c.1 * c.1;
    let buildings = (sim.buildings.iter())
        .filter(|b| rival(b.owner))
        .map(|b| away(cell(b.centre())));
    let units = (sim.units.iter())
        .filter(|u| rival(u.owner))
        .map(|u| away(cell((u.x, u.y))));
    let ahead = buildings.min_by_key(far).or_else(|| units.min_by_key(far));
    Some((middle, ahead.unwrap_or((0, 0))))
}

/// The lanes from the factory doors, the ground harvesters use beside a
/// refinery and the straight lines from it to the nearest ore and to the ore
/// that miners are working.
pub(super) fn kept_clear(sim: &Sim, grid: &TerrainGrid, owner: u8, mut keep: impl FnMut(Area)) {
    let mut refineries = Vec::new();
    // A miner often works a patch that is not the nearest one.
    let working: Vec<_> = (sim.units.iter())
        .filter(|u| u.owner == owner && u.role == Role::Harvester)
        .filter_map(|u| match u.harvest {
            Harvest::ToOre(x, y) => Some((x, y)),
            // Loading there or on the way back.
            _ => cell_of(u).filter(|_| u.cargo > 0),
        })
        .filter(|&(x, y)| grid.cell(x, y).is_some())
        .take(MOST_MINERS)
        .collect();
    for b in sim.buildings.iter().filter(|b| b.owner == owner) {
        let a = Area::of(b.cell, b.size);
        match b.role {
            // Vehicles leave by the right hand side and soldiers by the bottom.
            Role::WarFactory => keep(Area(a.2, a.1 - 1, a.2 + LANE, a.3 + 1)),
            Role::Barracks => keep(Area(a.0 - 1, a.3, a.2 + 1, a.3 + LANE)),
            Role::Refinery => {
                keep(a.grown(DOCK));
                if refineries.len() < MOST_REFINERIES {
                    refineries.push((b.cell.0 + b.size.0 / 2, b.cell.1 + b.size.1 / 2));
                }
            }
            _ => {}
        }
    }
    let nearest = grid.nearest_resources(&refineries);
    for (from, nearest) in refineries.into_iter().zip(nearest) {
        let nearest = nearest.map(|(x, y, _)| (x, y));
        for to in nearest.into_iter().chain(working.iter().copied()) {
            for at in line(from, to) {
                keep(Area::of(at, (1, 1)).grown(1));
            }
        }
    }
}

fn cell_of(u: &Unit) -> Option<(u16, u16)> {
    let (x, y) = (u.x.to_int_floor(), u.y.to_int_floor());
    Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
}

/// One cell for each step along the longer axis.
pub(super) fn line(from: (u16, u16), to: (u16, u16)) -> impl Iterator<Item = (u16, u16)> {
    let (dx, dy) = (
        i64::from(to.0) - i64::from(from.0),
        i64::from(to.1) - i64::from(from.1),
    );
    let steps = dx.abs().max(dy.abs()).max(1);
    (0..=steps).map(move |i| {
        let at = |from: u16, d: i64| (i64::from(from) + d * i / steps) as u16;
        (at(from.0, dx), at(from.1, dy))
    })
}

/// A tank can drive all the way round the footprint, so it cannot close a gap
/// however many others stand nearby. Buildings and walls block a cell of the
/// ring as well as the ground does. Units do not. The ring holds no ore.
pub(super) fn open_all_round(grid: &TerrainGrid, (x, y): (u16, u16), (w, h): (u16, u16)) -> bool {
    let (Some(left), Some(top)) = (x.checked_sub(1), y.checked_sub(1)) else {
        return false;
    };
    let (Some(right), Some(bottom)) = (x.checked_add(w), y.checked_add(h)) else {
        return false;
    };
    let ring: Vec<_> = (left..right)
        .map(|x| (x, top))
        .chain((top..bottom).map(|y| (right, y)))
        .chain((left + 1..=right).rev().map(|x| (x, bottom)))
        .chain((top + 1..=bottom).rev().map(|y| (left, y)))
        .collect();
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).all(|(&(x, y), &(nx, ny))| {
        grid.cell(x, y).is_some_and(|c| c.resource == 0)
            && grid.passable(Loco::Track, x, y)
            && grid.height_allows_step(Loco::Track, x, y, nx, ny)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_say_the_same_as_comparing_every_area() {
        let overlap = |a: Area, b: Area| a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3;
        // Every small area in and around the covered part, one at a time.
        let covered = [(5, 6), (8, 9)];
        for size in [(1, 1), (3, 2)] {
            for (x, y) in (-1..16).flat_map(|y| (-1..16).map(move |x| (x, y))) {
                for (w, h) in [(0, 0), (1, 1), (3, 3), (20, 1)] {
                    let area = Area(x, y, x + w, y + h);
                    let mut marks = Marks::over(covered.into_iter(), size);
                    marks.mark(area);
                    for at in (6..=9).flat_map(|y| (5..=8).map(move |x| (x, y))) {
                        let site = Area::of(at, size);
                        let hit = w > 0 && overlap(area, site);
                        assert_eq!(marks.meets(site), hit, "{x},{y} {w}x{h} at {at:?}");
                    }
                }
            }
        }
        let mut none = Marks::over(std::iter::empty(), (1, 1));
        none.mark(Area(0, 0, 9, 9));
        assert!(!none.meets(Area(0, 0, 9, 9)));
    }
}
