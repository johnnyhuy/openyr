//! Terrain grid: per-cell ground, height and overlay for movement.
//!
//! Ground classes come from the TMP `terrain_type` byte. The mapping was
//! measured on the retail corpus (dominant type per tile-set filename
//! prefix, temperate/urban/snow, see docs/formats/map.md):
//! 9 water, 10 beach, 11 paved, 12 road, 13 clear, 14 rough, 15 cliff.
//! Rarer values (tunnels, bridge pieces) fall back to clear for now.
//!
//! New skirmishes share the merged land rules across starts, movement
//! and path search. Older snapshots retain their original costs.

mod connectivity;
mod land;

#[cfg(test)]
pub(crate) use connectivity::{MAX_CACHED_STANDS, RELABELS};

use crate::Fix;

/// Ground class of a cell's base tile.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Clear,
    Water,
    Beach,
    Paved,
    Road,
    Rough,
    Cliff,
    /// No authored tile at this coordinate inside the grid rectangle.
    Absent,
}

impl Ground {
    pub fn from_raw(raw: u8) -> Ground {
        match raw {
            9 => Ground::Water,
            10 => Ground::Beach,
            11 => Ground::Paved,
            12 => Ground::Road,
            14 => Ground::Rough,
            15 => Ground::Cliff,
            _ => Ground::Clear,
        }
    }
}

/// How a unit moves; decides passability and speed factor.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loco {
    Foot,
    Track,
    Ship,
    Fly,
    Hover,
}

/// What sits on the cell from the overlay packs.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Ore,
    Gem,
    Wall,
    Other,
    /// A wall that gives way under a crusher. Only matches with
    /// configured walls tell it apart.
    Fence,
}

impl Overlay {
    pub(crate) fn is_wall(self) -> bool {
        matches!(self, Self::Wall | Self::Fence)
    }
}

/// The walls a vehicle drives through, each step including the one before.
#[derive(
    serde::Serialize,
    serde::Deserialize,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
)]
pub enum Flattens {
    #[default]
    Nothing,
    Fences,
    Walls,
}

/// A unit as the ground sees it. Anything that only names a way to move
/// stops at every wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mover {
    pub(crate) loco: Loco,
    pub(crate) flattens: Flattens,
}

impl From<Loco> for Mover {
    fn from(loco: Loco) -> Self {
        Self {
            loco,
            flattens: Flattens::Nothing,
        }
    }
}

impl Mover {
    pub(crate) fn stopped_by(self, overlay: Overlay) -> bool {
        let needed = match overlay {
            Overlay::Wall => Flattens::Walls,
            Overlay::Fence => Flattens::Fences,
            _ => return false,
        };
        self.loco != Loco::Fly && self.flattens < needed
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub ground: Ground,
    pub height: u8,
    /// TMP ramp_type; non-zero means the cell slopes.
    pub ramp: u8,
    pub overlay: Overlay,
    pub building: bool,
    /// Remaining harvestable bails on resource cells (ore/gem).
    pub resource: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ground: Ground::Clear,
            height: 0,
            ramp: 0,
            overlay: Overlay::None,
            building: false,
            resource: 0,
        }
    }
}

/// Speed percentage (of the unit's base speed) or `None` = impassable.
fn speed_pct(ground: Ground, loco: Loco) -> Option<i32> {
    use Ground::*;
    use Loco::*;
    Some(match (ground, loco) {
        (Absent, _) => return None,
        (_, Fly) => 100,
        (Water, Ship) => 100,
        (Cliff, _) => return None,
        (_, Hover) => 100,
        (Water, _) => return None,
        (_, Ship) => return None,
        (Clear, _) => 100,
        (Rough, Foot) => 80,
        (Rough, Track) => 60,
        (Beach, Foot) => 70,
        (Beach, Track) => 40,
        (Road, Foot) => 100,
        (Road, Track) => 110,
        (Paved, Foot) => 100,
        (Paved, Track) => 120,
    })
}

/// Cell grid over a map rectangle. Coordinates are map cells; the grid
/// remembers the rectangle origin from the map's `Size=`.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TerrainGrid {
    origin_x: i32,
    origin_y: i32,
    width: usize,
    height: usize,
    cells: Vec<Cell>,
    /// Earlier snapshots used a fixed rough cost and a single barracks exit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    infantry: Option<InfantryMovement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    land: Option<land::LandMovement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hover: Option<land::HoverSurfaces>,
    #[serde(skip)]
    cache: connectivity::TerrainCache,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct InfantryMovement {
    rough: Fix,
}

/// A cell with ore or gems.
type Ore = (u16, u16, Overlay);

fn ore_distance(from: (u16, u16), (x, y, _): Ore) -> i64 {
    let (dx, dy) = (i64::from(x.abs_diff(from.0)), i64::from(y.abs_diff(from.1)));
    10 * (dx + dy) - 6 * dx.min(dy)
}

impl TerrainGrid {
    pub(crate) fn reset_movement(&mut self) {
        self.infantry = None;
        self.land = None;
        self.hover = None;
        self.cache.invalidate_all();
    }

    pub(crate) fn set_rough_foot(&mut self, rough: Fix) {
        if let Some(land) = &mut self.land {
            land.set_rough_foot(rough);
        } else {
            self.infantry = Some(InfantryMovement { rough });
        }
        self.cache.invalidate_all();
    }

    pub(crate) fn uses_infantry_routes(&self) -> bool {
        self.infantry.is_some() || self.land.is_some()
    }

    pub(crate) fn validate_save(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        require(
            self.infantry
                .is_none_or(|i| (Fix::ZERO..=Fix::ONE).contains(&i.rough)),
            "invalid infantry terrain speed",
        )?;
        require(
            self.land
                .as_ref()
                .is_none_or(|land| self.infantry.is_none() && land.valid()),
            "invalid land movement profile",
        )?;
        require(
            self.hover.is_none_or(land::HoverSurfaces::valid),
            "invalid hover terrain profile",
        )?;
        let valid_axis = |origin: i32, size: usize| {
            origin >= 0 && size > 0 && size <= 65536 && i64::from(origin) + size as i64 <= 65536
        };
        require(
            valid_axis(self.origin_x, self.width)
                && valid_axis(self.origin_y, self.height)
                && self.width.checked_mul(self.height) == Some(self.cells.len()),
            "terrain dimensions do not match its cells or coordinate range",
        )?;
        require(
            self.cells.iter().all(|c| {
                c.ground != Ground::Absent
                    || *c
                        == Cell {
                            ground: Ground::Absent,
                            ..Cell::default()
                        }
            }),
            "absent terrain cell contains mutable state",
        )
    }

    pub fn new(origin_x: i32, origin_y: i32, width: usize, height: usize) -> TerrainGrid {
        TerrainGrid {
            origin_x,
            origin_y,
            width,
            height,
            cells: vec![Cell::default(); width * height],
            infantry: None,
            land: None,
            hover: None,
            cache: connectivity::TerrainCache::default(),
        }
    }

    /// Build from map tiles: `(x, y, level, raw_terrain_type, ramp)`.
    /// Coordinates without an authored tile are absent, including for aircraft.
    pub fn from_tiles(
        origin_x: i32,
        origin_y: i32,
        width: usize,
        height: usize,
        tiles: impl Iterator<Item = (u16, u16, u8, u8, u8)>,
    ) -> TerrainGrid {
        let mut g = TerrainGrid::new(origin_x, origin_y, width, height);
        for c in &mut g.cells {
            c.ground = Ground::Absent;
        }
        for (x, y, level, raw, ramp) in tiles {
            if let Some(i) = g.index(x, y) {
                let c = &mut g.cells[i];
                c.height = level;
                c.ground = Ground::from_raw(raw);
                c.ramp = ramp;
            }
        }
        g
    }

    fn index(&self, x: u16, y: u16) -> Option<usize> {
        let (lx, ly) = (i32::from(x) - self.origin_x, i32::from(y) - self.origin_y);
        if lx < 0 || ly < 0 || lx as usize >= self.width || ly as usize >= self.height {
            return None;
        }
        Some(ly as usize * self.width + lx as usize)
    }

    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        self.index(x, y)
            .map(|i| &self.cells[i])
            .filter(|c| c.ground != Ground::Absent)
    }

    pub fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut Cell> {
        let i = self.local_index(x, y)?;
        self.cache.invalidate_all();
        Some(&mut self.cells[i])
    }

    pub fn set_overlay(&mut self, x: u16, y: u16, overlay: Overlay) {
        let Some(i) = self.local_index(x, y) else {
            return;
        };
        let previous = self.cells[i].overlay;
        if previous == overlay {
            return;
        }
        self.cells[i].overlay = overlay;
        if previous.is_wall() || overlay.is_wall() {
            self.cache.invalidate_all();
        } else {
            self.cache.invalidate_resource_only();
        }
    }

    /// Place (or clear) a resource cell with `bails` harvestable loads.
    pub fn set_resource(&mut self, x: u16, y: u16, kind: Overlay, bails: u8) {
        let Some(i) = self.local_index(x, y) else {
            return;
        };
        let previous = self.cells[i].overlay;
        if previous == kind && self.cells[i].resource == bails {
            return;
        }
        self.cells[i].overlay = kind;
        self.cells[i].resource = bails;
        if previous.is_wall() || kind.is_wall() {
            self.cache.invalidate_all();
        } else {
            self.cache.invalidate_resource_only();
        }
    }

    /// Take one bail from a resource cell; clears the overlay at zero.
    /// Returns the overlay kind taken, if any remained.
    pub fn take_bail(&mut self, x: u16, y: u16) -> Option<Overlay> {
        // An empty patch must not invalidate the cached terrain hash.
        let i = self.local_index(x, y)?;
        let c = &mut self.cells[i];
        if c.resource == 0 || !matches!(c.overlay, Overlay::Ore | Overlay::Gem) {
            return None;
        }
        let kind = c.overlay;
        c.resource -= 1;
        if c.resource == 0 {
            c.overlay = Overlay::None;
        }
        self.cache.invalidate_resource_only();
        Some(kind)
    }

    /// Nearest resource cell to `from` (octile distance; ties broken by
    /// scan order y-then-x, so the choice is deterministic).
    pub fn nearest_resource(&self, from: (u16, u16)) -> Option<(u16, u16, Overlay)> {
        self.nearest_resource_where(from, |_| true)
    }

    /// The same among the cells `accepts` agrees to. It is only asked about
    /// a cell that would win.
    pub fn nearest_resource_where(
        &self,
        from: (u16, u16),
        accepts: impl Fn((u16, u16)) -> bool,
    ) -> Option<(u16, u16, Overlay)> {
        let mut best: Option<(i64, Ore)> = None;
        for ore in self.resources() {
            let dist = ore_distance(from, ore);
            if best.is_none_or(|(b, _)| dist < b) && accepts((ore.0, ore.1)) {
                best = Some((dist, ore));
            }
        }
        best.map(|(_, ore)| ore)
    }

    /// The same for each of these cells, from one look over the map.
    pub fn nearest_resources(&self, from: &[(u16, u16)]) -> Vec<Option<(u16, u16, Overlay)>> {
        let mut best: Vec<Option<(i64, Ore)>> = vec![None; from.len()];
        for ore in self.resources() {
            for (from, best) in from.iter().zip(&mut best) {
                let dist = ore_distance(*from, ore);
                if best.is_none_or(|(b, _)| dist < b) {
                    *best = Some((dist, ore));
                }
            }
        }
        best.into_iter().map(|b| b.map(|(_, ore)| ore)).collect()
    }

    fn resources(&self) -> impl Iterator<Item = Ore> + '_ {
        let cells = (0..self.height).flat_map(move |y| (0..self.width).map(move |x| (x, y)));
        cells.filter_map(|(lx, ly)| {
            let (x, y) = self.cell_at_local(lx, ly);
            let c = self.cell(x, y)?;
            (c.resource != 0 && matches!(c.overlay, Overlay::Ore | Overlay::Gem))
                .then_some((x, y, c.overlay))
        })
    }

    /// Mark a building footprint (or clear it with `false`).
    pub fn set_building(&mut self, x: u16, y: u16, w: u16, h: u16, present: bool) {
        let mut changed = false;
        for dy in 0..h {
            for dx in 0..w {
                if let Some(i) = self.local_index(x + dx, y + dy) {
                    let c = &mut self.cells[i];
                    if c.building != present {
                        c.building = present;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.cache.invalidate_buildings();
        }
    }

    pub fn origin(&self) -> (i32, i32) {
        (self.origin_x, self.origin_y)
    }

    /// Grid-local index for pathfinding scratch arrays.
    pub fn local_index(&self, x: u16, y: u16) -> Option<usize> {
        self.index(x, y)
            .filter(|&i| self.cells[i].ground != Ground::Absent)
    }

    pub(crate) fn present_at_local(&self, index: usize) -> bool {
        self.cells[index].ground != Ground::Absent
    }

    pub(crate) fn copy_present_bits(&self, out: &mut [u64]) {
        self.cache.copy_present(&self.cells, out);
    }

    /// Map cell from grid-local coordinates.
    pub fn cell_at_local(&self, lx: usize, ly: usize) -> (u16, u16) {
        (
            (lx as i32 + self.origin_x) as u16,
            (ly as i32 + self.origin_y) as u16,
        )
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Hash the current cells, including edits through `cell_mut`.
    pub fn hash(&self) -> u64 {
        if let Some(hash) = self.cache.fingerprint() {
            return hash;
        }
        let mut h = crate::hash::Hasher::new();
        h.write_i64(i64::from(self.origin_x));
        h.write_i64(i64::from(self.origin_y));
        h.write_u64(self.width as u64);
        h.write_u64(self.height as u64);
        h.write_u64(self.cells.len() as u64);
        for c in &self.cells {
            h.write_u64(u64::from(c.ramp));
            h.write_u64(u64::from(c.height));
            h.write_u64(c.ground as u64);
            h.write_u64(c.overlay as u64);
            h.write_u64(u64::from(c.building));
            h.write_u64(u64::from(c.resource));
        }
        if let Some(infantry) = self.infantry {
            h.write_u64(u64::from_be_bytes(*b"INFANTRY"));
            h.write_i64(i64::from(infantry.rough.raw()));
        }
        if let Some(land) = &self.land {
            land.hash(&mut h);
        }
        if let Some(hover) = &self.hover {
            hover.hash(&mut h);
        }
        let hash = h.finish();
        self.cache.set_fingerprint(hash);
        hash
    }

    /// Speed factor for a unit entering this cell (`None` = cannot enter).
    /// Buildings block all ground movement, and so do walls that the unit
    /// does not flatten. Flying ignores everything except buildings'
    /// airspace (allowed in this model).
    pub fn speed_factor(&self, mover: impl Into<Mover>, x: u16, y: u16) -> Option<Fix> {
        self.route_speed(mover, x, y, || false)
    }

    pub(crate) fn route_speed(
        &self,
        mover: impl Into<Mover>,
        x: u16,
        y: u16,
        ignore_building: impl FnOnce() -> bool,
    ) -> Option<Fix> {
        let mover = mover.into();
        let loco = mover.loco;
        let c = self.cell(x, y)?;
        if c.building && loco != Loco::Fly && !ignore_building() {
            return None;
        }
        if mover.stopped_by(c.overlay) {
            return None;
        }
        if loco == Loco::Hover && matches!(c.overlay, Overlay::Ore | Overlay::Gem) {
            if let Some(hover) = self.hover {
                return (hover.tiberium > Fix::ZERO).then_some(hover.tiberium);
            }
        }
        self.ground_speed(c.ground, loco)
    }

    fn ground_speed(&self, ground: Ground, loco: Loco) -> Option<Fix> {
        // A shoreline stays outside the land movement zone even with
        // positive beach rates on the map. Hovercraft cross beaches.
        if self.land.is_some()
            && ground == Ground::Beach
            && !matches!(loco, Loco::Fly | Loco::Hover)
        {
            return None;
        }
        if loco == Loco::Hover {
            if let Some(speed) = self.hover.and_then(|h| h.speed(ground)) {
                return (speed > Fix::ZERO).then_some(speed);
            }
        }
        if let Some(speed) = self
            .land
            .as_ref()
            .and_then(|l| l.surface(ground))
            .and_then(|s| s.speed(loco))
        {
            return (speed > Fix::ZERO).then_some(speed);
        }
        if let (Some(infantry), Ground::Rough, Loco::Foot) = (self.infantry, ground, loco) {
            return (infantry.rough > Fix::ZERO).then_some(infantry.rough);
        }
        speed_pct(ground, loco).map(|pct| Fix::from_raw(pct * 256 / 100))
    }

    pub fn passable(&self, mover: impl Into<Mover>, x: u16, y: u16) -> bool {
        self.speed_factor(mover, x, y).is_some()
    }

    /// Check the terrain under a planned structure, before checking mobile occupants.
    pub fn supports_foundation(&self, x: u16, y: u16, w: u16, h: u16) -> bool {
        self.flat_area(x, y, w, h, |c| {
            c.overlay == Overlay::None
                && self.ground_speed(c.ground, Loco::Track).is_some()
                && self
                    .land
                    .as_ref()
                    .and_then(|l| l.surface(c.ground))
                    .is_none_or(|s| s.buildable)
        })
    }

    /// Check the water terrain under a planned water-bound structure.
    /// `WaterBound=yes` and `Naval=yes` ignore `Buildable` and require flat
    /// water tiles free of overlays and buildings.
    pub fn supports_water_foundation(&self, x: u16, y: u16, w: u16, h: u16) -> bool {
        self.flat_area(x, y, w, h, |c| {
            c.overlay == Overlay::None && self.ground_speed(c.ground, Loco::Ship).is_some()
        })
    }

    /// The vehicle itself must stand on a passable cell in a reserved yard.
    /// The outer cells at its preferred waypoint can include deposits or
    /// dry ground that prevents immediate deployment.
    pub fn supports_mobile_start(&self, x: u16, y: u16, w: u16, h: u16) -> bool {
        self.flat_area(x, y, w, h, |c| {
            matches!(c.overlay, Overlay::None | Overlay::Ore | Overlay::Gem)
                && (self.ground_speed(c.ground, Loco::Track).is_some()
                    || self
                        .land
                        .as_ref()
                        .and_then(|l| l.surface(c.ground))
                        .is_some())
        })
    }

    fn flat_area(&self, x: u16, y: u16, w: u16, h: u16, accepts: impl Fn(&Cell) -> bool) -> bool {
        let (Some(x1), Some(y1), Some(origin)) =
            (x.checked_add(w), y.checked_add(h), self.cell(x, y))
        else {
            return false;
        };
        w > 0
            && h > 0
            && (y..y1).all(|cy| {
                (x..x1).all(|cx| {
                    self.cell(cx, cy).is_some_and(|c| {
                        c.ramp == 0 && c.height == origin.height && !c.building && accepts(c)
                    })
                })
            })
    }

    /// Whether a unit could stand on `(x, y)` once structure occupancy is gone.
    /// Walls and ground class still apply. Used when a building packs into a vehicle.
    pub fn passable_ignoring_buildings(&self, mover: impl Into<Mover>, x: u16, y: u16) -> bool {
        self.route_speed(mover, x, y, || true).is_some()
    }

    /// Can a ground unit step from `(x0, y0)` to adjacent `(x1, y1)`?
    /// Height steps over 1 level need a ramp on either side.
    pub fn can_step(&self, loco: Loco, x0: u16, y0: u16, x1: u16, y1: u16) -> bool {
        self.passable(loco, x1, y1) && self.height_allows_step(loco, x0, y0, x1, y1)
    }

    pub(crate) fn height_allows_step(
        &self,
        loco: Loco,
        x0: u16,
        y0: u16,
        x1: u16,
        y1: u16,
    ) -> bool {
        let (Some(a), Some(b)) = (self.cell(x0, y0), self.cell(x1, y1)) else {
            return false;
        };
        if loco == Loco::Fly || loco == Loco::Ship {
            return true;
        }
        let dh = (i16::from(a.height) - i16::from(b.height)).abs();
        dh <= 1 || a.ramp != 0 || b.ramp != 0
    }

    pub(crate) fn count_overlay(&self, overlay: Overlay) -> usize {
        self.cells.iter().filter(|c| c.overlay == overlay).count()
    }

    /// Count cells per ground class (debug/tests).
    pub fn ground_counts(&self) -> [(Ground, usize); 8] {
        let mut out = [
            (Ground::Clear, 0),
            (Ground::Water, 0),
            (Ground::Beach, 0),
            (Ground::Paved, 0),
            (Ground::Road, 0),
            (Ground::Rough, 0),
            (Ground::Cliff, 0),
            (Ground::Absent, 0),
        ];
        for c in &self.cells {
            for e in &mut out {
                if e.0 == c.ground {
                    e.1 += 1;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> TerrainGrid {
        // 3x3: water west, road middle, cliff east; heights rise east.
        let mut tiles = Vec::new();
        for y in 0..3u16 {
            tiles.push((0, y, 0, 9, 0));
            tiles.push((1, y, 0, 12, 0));
            tiles.push((2, y, 3, 15, 0));
        }
        TerrainGrid::from_tiles(0, 0, 3, 3, tiles.into_iter())
    }

    #[test]
    fn only_a_successful_load_invalidates_the_terrain_hash() {
        let mut g = TerrainGrid::new(0, 0, 2, 1);
        g.set_resource(0, 0, Overlay::Gem, 1);
        let full = g.hash();
        assert_eq!(g.take_bail(1, 0), None);
        assert_eq!(g.cache.fingerprint(), Some(full));
        assert_eq!(g.take_bail(0, 0), Some(Overlay::Gem));
        assert_eq!(g.cache.fingerprint(), None);
        let empty = g.hash();
        assert_ne!(full, empty);
        assert_eq!(g.take_bail(0, 0), None);
        assert_eq!(g.cache.fingerprint(), Some(empty));
    }

    #[test]
    fn sparse_tiles_block_holes_without_changing_synthetic_rectangles() {
        let mut g = TerrainGrid::from_tiles(
            10,
            20,
            3,
            2,
            [(10, 20, 0, 13, 0), (12, 20, 0, 13, 0), (10, 21, 0, 9, 0)].into_iter(),
        );
        let rectangular = TerrainGrid::new(10, 20, 3, 2);
        for loco in [Loco::Foot, Loco::Track, Loco::Ship, Loco::Fly] {
            assert!(!g.passable(loco, 11, 20));
            assert!(!g.can_step(loco, 10, 20, 11, 20));
            assert!(!g.can_step(loco, 11, 20, 10, 20));
        }
        assert!(rectangular.passable(Loco::Track, 11, 20));
        assert!(g.passable(Loco::Ship, 10, 21));
        assert!(g.cell(11, 20).is_none());
        assert!(g.local_index(11, 20).is_none());
        let hash = g.hash();
        assert_ne!(hash, rectangular.hash());
        g.set_resource(11, 20, Overlay::Gem, 20);
        g.set_building(11, 20, 1, 1, true);
        assert!(g.cell_mut(11, 20).is_none());
        assert!(g.nearest_resource((11, 20)).is_none());
        assert_eq!(g.hash(), hash, "edits cannot create ground in a hole");
        assert_eq!(g.ground_counts()[7], (Ground::Absent, 3));
    }

    #[test]
    fn the_nearest_ore_is_found_for_several_cells_at_once() {
        let mut g = TerrainGrid::new(0, 0, 30, 30);
        for (x, y) in [(2, 3), (20, 4), (4, 20), (20, 24)] {
            g.set_resource(x, y, Overlay::Ore, 1);
        }
        let from = [(0, 0), (29, 0), (12, 12), (0, 29), (29, 29)];
        let found: Vec<_> = (g.nearest_resources(&from).into_iter())
            .map(|at| at.map(|(x, y, _)| (x, y)))
            .collect();
        assert_eq!(
            found,
            [(2, 3), (20, 4), (20, 4), (4, 20), (20, 24)].map(Some)
        );
        assert!(g.nearest_resources(&[]).is_empty());
    }

    #[test]
    fn sparse_saves_preserve_holes_and_reject_state_hidden_inside_them() {
        let mut sim = crate::Sim::new(42);
        sim.set_terrain(TerrainGrid::from_tiles(
            0,
            0,
            3,
            3,
            (0..3).flat_map(|y| {
                (0..3).filter_map(move |x| ((x, y) != (1, 1)).then_some((x, y, 0, 13, 0)))
            }),
        ));
        let bytes = sim.save_bytes().unwrap();
        let restored = crate::Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(sim.state_hash(), restored.state_hash());
        assert!(restored.terrain().unwrap().cell(1, 1).is_none());
        for field in ["height", "resource", "building"] {
            let mut state = serde_json::to_value(&sim).unwrap();
            state["terrain"]["cells"][4][field] = if field == "building" {
                true.into()
            } else {
                1.into()
            };
            let mut bad = bytes[..12].to_vec();
            bad.extend(serde_json::to_vec(&state).unwrap());
            assert!(crate::Sim::from_save_bytes(&bad)
                .unwrap_err()
                .to_string()
                .contains("absent terrain"));
        }
        sim.step(&[crate::Command::PlaceBuilding {
            kind: 0,
            x: 0,
            y: 0,
            w: 3,
            h: 3,
            hp: 100,
            armor: 0,
            power: 0,
            owner: crate::OWNER_PLAYER,
            role: crate::Role::Combat,
        }]);
        let mut invalid = bytes[..12].to_vec();
        invalid.extend(serde_json::to_vec(&sim).unwrap());
        assert!(crate::Sim::from_save_bytes(&invalid)
            .unwrap_err()
            .to_string()
            .contains("building outside terrain"));
    }

    #[test]
    fn known_cells_passability() {
        let g = grid();
        assert_eq!(
            g.speed_factor(Loco::Track, 0, 0),
            None,
            "vehicles cannot enter water"
        );
        assert_eq!(g.speed_factor(Loco::Ship, 0, 0), Some(Fix::ONE));
        assert_eq!(
            g.speed_factor(Loco::Foot, 2, 0),
            None,
            "cliff blocks infantry"
        );
        let road = g.speed_factor(Loco::Track, 1, 0).unwrap();
        assert!(road > Fix::ONE, "roads are fast for tracks: {road:?}");
        assert!(g.passable(Loco::Fly, 2, 2), "aircraft ignore terrain");
    }

    #[test]
    fn walls_buildings_and_height_steps_block() {
        let mut g = grid();
        g.set_overlay(1, 1, Overlay::Wall);
        assert!(!g.passable(Loco::Foot, 1, 1));
        g.set_building(1, 0, 1, 1, true);
        assert!(!g.can_step(Loco::Foot, 1, 1, 1, 0));
        // Height step of 3 without ramps is not climbable.
        assert!(!g.can_step(Loco::Foot, 1, 0, 2, 0));
        if let Some(c) = g.cell_mut(2, 0) {
            c.ramp = 1;
        }
        // Manually re-mark: cliff ground still impassable, ramp does not help.
        assert!(
            !g.can_step(Loco::Foot, 1, 0, 2, 0),
            "cliff ground wins over ramp"
        );
    }
}
