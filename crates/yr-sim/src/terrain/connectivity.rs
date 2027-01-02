//! Derived connected-component labels for fast unreachability checks.
//!
//! Labels are never serialised, hashed, compared or copied into clones.
//! Every passable cell receives a non-zero component identifier shared with
//! every cell it can reach using the exact same eight-neighbour, height, ramp
//! and diagonal-corner rules as `path::legal_step`. Impassable and absent
//! cells carry label zero.

use super::{Cell, Flattens, Ground, Loco, Mover, Overlay, TerrainGrid};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::BTreeMap;

/// Derived cache key for reachable clear-line firing stands around a target.
type StandKey = (usize, u32, (i32, i32), i32, i32, u8);
pub(crate) const MAX_CACHED_STANDS: usize = 256;

#[derive(Debug, Default)]
struct StandCache {
    clock: u64,
    entries: BTreeMap<StandKey, (u64, Vec<(u16, u16)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Layer {
    FootBuildings = 0,
    FootGround = 1,
    TrackBuildings = 2,
    TrackGround = 3,
    ShipBuildings = 4,
    ShipGround = 5,
    Fly = 6,
    /// Crushers, on a map with fences or sandbags.
    FenceBuildings = 7,
    FenceGround = 8,
    /// Vehicles that flatten every wall.
    WallBuildings = 9,
    WallGround = 10,
    HoverBuildings = 11,
    HoverGround = 12,
    HoverFenceBuildings = 13,
    HoverFenceGround = 14,
    HoverWallBuildings = 15,
    HoverWallGround = 16,
}

const LAYER_COUNT: usize = 17;

const ALL_GROUNDS: [Ground; 8] = [
    Ground::Clear,
    Ground::Water,
    Ground::Beach,
    Ground::Paved,
    Ground::Road,
    Ground::Rough,
    Ground::Cliff,
    Ground::Absent,
];

const fn ground_index(ground: Ground) -> usize {
    match ground {
        Ground::Clear => 0,
        Ground::Water => 1,
        Ground::Beach => 2,
        Ground::Paved => 3,
        Ground::Road => 4,
        Ground::Rough => 5,
        Ground::Cliff => 6,
        Ground::Absent => 7,
    }
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static RELABELS: StdCell<usize> = const { StdCell::new(0) };
}

#[derive(Debug, Default)]
pub(super) struct TerrainCache {
    fingerprint: StdCell<Option<u64>>,
    layers: RefCell<[Option<Vec<u32>>; LAYER_COUNT]>,
    present: RefCell<Option<Vec<u64>>>,
    /// Whether any fence and any other wall stands on the map.
    walls: StdCell<Option<(bool, bool)>>,
    /// Derived reachable firing stands, cleared whenever walls or buildings change.
    stands: RefCell<StandCache>,
}

impl Clone for TerrainCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl TerrainCache {
    pub(super) fn fingerprint(&self) -> Option<u64> {
        self.fingerprint.get()
    }

    pub(super) fn set_fingerprint(&self, hash: u64) {
        self.fingerprint.set(Some(hash));
    }

    pub(super) fn invalidate_all(&mut self) {
        self.fingerprint.set(None);
        self.layers.get_mut().fill(None);
        *self.present.get_mut() = None;
        self.walls.set(None);
        let stands = self.stands.get_mut();
        stands.entries.clear();
        stands.clock = 0;
    }

    pub(super) fn copy_present(&self, cells: &[Cell], out: &mut [u64]) {
        let mut slot = self.present.borrow_mut();
        let bits = slot.get_or_insert_with(|| {
            let mut words = vec![0u64; cells.len().div_ceil(64)];
            for (i, cell) in cells.iter().enumerate() {
                if cell.ground != Ground::Absent {
                    words[i / 64] |= 1u64 << (i % 64);
                }
            }
            words
        });
        out.copy_from_slice(bits);
    }

    pub(super) fn invalidate_buildings(&mut self) {
        self.fingerprint.set(None);
        let layers = self.layers.get_mut();
        layers[Layer::FootBuildings as usize] = None;
        layers[Layer::TrackBuildings as usize] = None;
        layers[Layer::ShipBuildings as usize] = None;
        layers[Layer::FenceBuildings as usize] = None;
        layers[Layer::WallBuildings as usize] = None;
        layers[Layer::HoverBuildings as usize] = None;
        layers[Layer::HoverFenceBuildings as usize] = None;
        layers[Layer::HoverWallBuildings as usize] = None;
        let stands = self.stands.get_mut();
        stands.entries.clear();
        stands.clock = 0;
    }

    pub(super) fn invalidate_resource_only(&mut self) {
        self.fingerprint.set(None);
    }
}

#[inline]
fn height_allows(loco: Loco, a: &Cell, b: &Cell) -> bool {
    if matches!(loco, Loco::Fly | Loco::Ship) {
        return true;
    }
    a.height.abs_diff(b.height) <= 1 || a.ramp != 0 || b.ramp != 0
}

#[inline]
fn find_root(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        let grand = parent[parent[x as usize] as usize];
        parent[x as usize] = grand;
        x = grand;
    }
    x
}

#[inline]
fn merge_root(parent: &mut [u32], root: &mut u32, other: u32) {
    let r = find_root(parent, other);
    if *root == 0 {
        *root = r;
    } else if *root != r {
        let (lo, hi) = if *root < r { (*root, r) } else { (r, *root) };
        parent[hi as usize] = lo;
        *root = lo;
    }
}

impl TerrainGrid {
    fn foot_and_track_share_passability(&self) -> bool {
        ALL_GROUNDS.iter().all(|&g| {
            self.ground_speed(g, Loco::Foot).is_some()
                == self.ground_speed(g, Loco::Track).is_some()
        })
    }

    /// Crushers share the ordinary layers until something that they can
    /// flatten stands on the map.
    fn flattens_here(&self, mover: Mover) -> Flattens {
        if mover.flattens == Flattens::Nothing {
            return Flattens::Nothing;
        }
        let (fence, wall) = self.cache.walls.get().unwrap_or_else(|| {
            let any = |kind| self.cells.iter().any(|c| c.overlay == kind);
            let found = (any(Overlay::Fence), any(Overlay::Wall));
            self.cache.walls.set(Some(found));
            found
        });
        match mover.flattens {
            Flattens::Walls if wall => Flattens::Walls,
            _ if fence => Flattens::Fences,
            _ => Flattens::Nothing,
        }
    }

    fn layer_for(&self, mover: Mover, ignore_buildings: bool) -> Layer {
        if mover.loco == Loco::Hover {
            return match (self.flattens_here(mover), ignore_buildings) {
                (Flattens::Nothing, false) => Layer::HoverBuildings,
                (Flattens::Nothing, true) => Layer::HoverGround,
                (Flattens::Fences, false) => Layer::HoverFenceBuildings,
                (Flattens::Fences, true) => Layer::HoverFenceGround,
                (Flattens::Walls, false) => Layer::HoverWallBuildings,
                (Flattens::Walls, true) => Layer::HoverWallGround,
            };
        }
        match (self.flattens_here(mover), ignore_buildings) {
            (Flattens::Nothing, _) => {}
            (Flattens::Fences, false) => return Layer::FenceBuildings,
            (Flattens::Fences, true) => return Layer::FenceGround,
            (Flattens::Walls, false) => return Layer::WallBuildings,
            (Flattens::Walls, true) => return Layer::WallGround,
        }
        match mover.loco {
            Loco::Fly => Layer::Fly,
            Loco::Hover => unreachable!(),
            Loco::Ship => {
                if ignore_buildings {
                    Layer::ShipGround
                } else {
                    Layer::ShipBuildings
                }
            }
            Loco::Foot => {
                if ignore_buildings {
                    Layer::FootGround
                } else {
                    Layer::FootBuildings
                }
            }
            Loco::Track => {
                if self.foot_and_track_share_passability() {
                    if ignore_buildings {
                        Layer::FootGround
                    } else {
                        Layer::FootBuildings
                    }
                } else if ignore_buildings {
                    Layer::TrackGround
                } else {
                    Layer::TrackBuildings
                }
            }
        }
    }

    fn build_labels(&self, mover: Mover, ignore_buildings: bool) -> Vec<u32> {
        let loco = mover.loco;
        #[cfg(test)]
        RELABELS.set(RELABELS.get() + 1);
        let (w, h) = (self.width, self.height);
        let mut labels = vec![0u32; self.cells.len()];
        let mut ground_ok = [false; 8];
        for g in ALL_GROUNDS {
            ground_ok[ground_index(g)] = self.ground_speed(g, loco).is_some();
        }
        let is_fly = loco == Loco::Fly;
        let hover_tiberium = (loco == Loco::Hover)
            .then(|| self.hover.map(|h| h.tiberium > crate::Fix::ZERO))
            .flatten();
        let cell_passable = |c: &Cell| -> bool {
            let ground = if matches!(c.overlay, Overlay::Ore | Overlay::Gem) {
                hover_tiberium.unwrap_or(ground_ok[ground_index(c.ground)])
            } else {
                ground_ok[ground_index(c.ground)]
            };
            ground && !mover.stopped_by(c.overlay) && (is_fly || ignore_buildings || !c.building)
        };
        let mut parent = Vec::with_capacity((w + h).max(64));
        parent.push(0);

        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let i = row + x;
                let c = &self.cells[i];
                if !cell_passable(c) {
                    continue;
                }
                let mut root = 0u32;
                let west = if x > 0 { labels[i - 1] } else { 0 };
                if west != 0 && height_allows(loco, c, &self.cells[i - 1]) {
                    root = find_root(&mut parent, west);
                }
                let north = if y > 0 { labels[i - w] } else { 0 };
                if north != 0 && north != root && height_allows(loco, c, &self.cells[i - w]) {
                    merge_root(&mut parent, &mut root, north);
                }
                if west != 0 && north != 0 {
                    let nw = labels[i - w - 1];
                    if nw != 0 && nw != root && height_allows(loco, c, &self.cells[i - w - 1]) {
                        merge_root(&mut parent, &mut root, nw);
                    }
                }
                if north != 0 && x + 1 < w {
                    let ne = labels[i - w + 1];
                    if ne != 0
                        && ne != root
                        && cell_passable(&self.cells[i + 1])
                        && height_allows(loco, c, &self.cells[i - w + 1])
                    {
                        merge_root(&mut parent, &mut root, ne);
                    }
                }
                if root == 0 {
                    root = parent.len() as u32;
                    parent.push(root);
                }
                labels[i] = root;
            }
        }
        for k in 1..parent.len() {
            parent[k] = parent[parent[k] as usize];
        }
        for label in &mut labels {
            *label = parent[*label as usize];
        }
        labels
    }

    /// Exact connectivity check matching `path::legal_step` without running A*.
    /// Handles blocked starting cells by checking every legal first step.
    pub(crate) fn can_reach(
        &self,
        mover: impl Into<Mover>,
        ignore_buildings: bool,
        from: (u16, u16),
        to: (u16, u16),
    ) -> bool {
        let mover = mover.into();
        let (Some(start), Some(goal)) = (
            self.local_index(from.0, from.1),
            self.local_index(to.0, to.1),
        ) else {
            return false;
        };
        if start == goal {
            return true;
        }
        let slot = self.layer_for(mover, ignore_buildings) as usize;
        let mut layers = self.cache.layers.borrow_mut();
        let labels = layers[slot].get_or_insert_with(|| self.build_labels(mover, ignore_buildings));
        let goal_label = labels[goal];
        if goal_label == 0 {
            return false;
        }
        let start_label = labels[start];
        if start_label != 0 {
            return start_label == goal_label;
        }
        let (w, h) = (self.width, self.height);
        let (cx, cy) = (start % w, start / w);
        let origin = &self.cells[start];
        for (dx, dy) in crate::path::DIRS {
            let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
            if nx < 0 || ny < 0 || nx as usize >= w || ny as usize >= h {
                continue;
            }
            let (nx, ny) = (nx as usize, ny as usize);
            let ni = ny * w + nx;
            if labels[ni] != goal_label {
                continue;
            }
            if dx != 0 && dy != 0 && (labels[cy * w + nx] == 0 || labels[ny * w + cx] == 0) {
                continue;
            }
            if height_allows(mover.loco, origin, &self.cells[ni]) {
                return true;
            }
        }
        false
    }

    /// Look up or compute the reachable clear-line firing stands for a shooter
    /// in `start`'s connected component, without allocating on cache hits.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pick_cached_stand<R>(
        &self,
        mover: impl Into<Mover>,
        start: (u16, u16),
        target: (i32, i32),
        min_range: i32,
        max_range: i32,
        wall_tag: u8,
        compute: impl FnOnce(&[u32], u32) -> Vec<(u16, u16)>,
        pick: impl FnOnce(&[(u16, u16)]) -> R,
    ) -> Option<R> {
        let mover = mover.into();
        let start_idx = self.local_index(start.0, start.1)?;
        let slot = self.layer_for(mover, false) as usize;
        let mut layers = self.cache.layers.borrow_mut();
        let labels = layers[slot].get_or_insert_with(|| self.build_labels(mover, false));
        let start_label = labels[start_idx];
        if start_label == 0 {
            return None;
        }
        let key = (slot, start_label, target, min_range, max_range, wall_tag);
        let mut stands = self.cache.stands.borrow_mut();
        stands.clock = stands.clock.wrapping_add(1);
        let tick = stands.clock;
        if let Some((used, cached)) = stands.entries.get_mut(&key) {
            *used = tick;
            return Some(pick(cached));
        }
        let computed = compute(labels, start_label);
        let result = pick(&computed);
        if stands.entries.len() >= MAX_CACHED_STANDS {
            if let Some(evict) = stands
                .entries
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(k, _)| *k)
            {
                stands.entries.remove(&evict);
            }
        }
        stands.entries.insert(key, (tick, computed));
        Some(result)
    }

    #[cfg(test)]
    pub(crate) fn cached_stand_count(&self) -> usize {
        self.cache.stands.borrow().entries.len()
    }
}
