//! Where a computer puts a defence. The rules give only how far a building
//! may stand from the base. The rest of this file is an OpenYR choice.
use super::BasePlan;
use crate::{terrain::Loco, BuildingSpec, Harvest, Role, Sim, TerrainGrid, Unit};
use std::collections::BTreeSet;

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

    fn meets(self, other: Self) -> bool {
        self.0 < other.2 && other.0 < self.2 && self.1 < other.3 && other.1 < self.3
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
        let kept = kept_clear(sim, grid, owner);
        let mut sites: Vec<_> = self
            .candidates(sim, owner, spec)
            .into_iter()
            .filter(|&site| {
                let near = |&(x, y): &(u16, u16)| x.abs_diff(site.0).max(y.abs_diff(site.1));
                let area = Area::of(site, size);
                self.losses.iter().all(|l| near(&l.cell) > DEAD)
                    && !kept.iter().any(|k| area.meets(*k))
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
    pub(super) fn candidates(
        &self,
        sim: &Sim,
        owner: u8,
        spec: &BuildingSpec,
    ) -> BTreeSet<(u16, u16)> {
        let reach = u16::from(spec.adjacent.min(MOST_REACH));
        let mut out = BTreeSet::new();
        let bases = (sim.buildings.iter())
            .filter(|b| b.owner == owner && b.base_normal && b.hp > 0)
            .take(MOST_BASES);
        for b in bases {
            let from = |at: u16, size: u16| at.saturating_sub(reach.saturating_add(size.max(1)));
            let to = |at: u16, size: u16| at.saturating_add(size).saturating_add(reach);
            for y in from(b.cell.1, spec.h)..=to(b.cell.1, b.size.1) {
                for x in from(b.cell.0, spec.w)..=to(b.cell.0, b.size.0) {
                    if out.len() == MOST_SITES {
                        return out;
                    }
                    out.insert((x, y));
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
pub(super) fn kept_clear(sim: &Sim, grid: &TerrainGrid, owner: u8) -> Vec<Area> {
    let mut out = Vec::new();
    let mut refineries = 0;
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
            Role::WarFactory => out.push(Area(a.2, a.1 - 1, a.2 + LANE, a.3 + 1)),
            Role::Barracks => out.push(Area(a.0 - 1, a.3, a.2 + 1, a.3 + LANE)),
            Role::Refinery => {
                out.push(a.grown(DOCK));
                refineries += 1;
                if refineries > MOST_REFINERIES {
                    continue;
                }
                let from = (b.cell.0 + b.size.0 / 2, b.cell.1 + b.size.1 / 2);
                let nearest = grid.nearest_resource(from).map(|(x, y, _)| (x, y));
                for to in nearest.into_iter().chain(working.iter().copied()) {
                    out.extend(line(from, to).map(|c| Area::of(c, (1, 1)).grown(1)));
                }
            }
            _ => {}
        }
    }
    out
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
