//! Keep the static background separate from moving objects and UI.
//! Each live map owns one viewport. Headless frames use the same draw path.
use super::{camera::Axis, App, CellKnowledge, PreparedBoundary, UpperMask, OWNER_PLAYER};
use std::ops::Range;
use std::rc::Rc;

// The boundary sampler reserves 254 outside its diamond.
pub(super) const OFF_MAP: u8 = 254;
pub(super) const BORDER: [u8; 4] = [16, 16, 20, 255];

/// Cull unseen map structures before decoding sprites or sorting foundations.
/// Round outwards to include scaled pixels at fractional camera positions.
pub(super) fn exposed_canvas(
    mask: &[u8],
    size: (u32, u32),
    anchor: (f32, f32),
    extent: (u32, u32),
    scale: f32,
) -> bool {
    let span = |centre: f32, radius: u32, limit: u32| {
        let reach = radius as f32 * scale;
        let start = (centre - reach).floor() as usize;
        // The blitter rounds the origin and scaled length separately.
        let end = ((centre + reach).ceil() + 1.0) as usize;
        start..end.min(limit as usize)
    };
    let xs = span(anchor.0, extent.0, size.0);
    let mut ys = span(anchor.1, extent.1, size.1);
    !xs.is_empty()
        && ys.any(|y| {
            let i = y * size.0 as usize;
            mask[i + xs.start..i + xs.end]
                .iter()
                .any(|&v| v != 0 && v != OFF_MAP)
        })
}

#[derive(Default)]
pub(super) struct TerrainFrame {
    key: Option<Viewport>,
    sight: Option<Sight>,
    /// Map-space bounds for the shade table in the cached viewport.
    known_ground: Option<[Range<i32>; 2]>,
    #[cfg(test)]
    pub(super) resampled: usize,
    #[cfg(test)]
    pub(super) bounds_scanned: usize,
    #[cfg(test)]
    pub(super) visibility_builds: usize,
    #[cfg(test)]
    pub(super) copied: usize,
    pixels: Vec<u8>,
    shroud: Option<Vec<u8>>,
    /// Shaded ground at partial sprite edges and shared ground rows.
    faded: Vec<(usize, [u8; 4])>,
}

#[derive(PartialEq)]
struct Viewport {
    size: (u32, u32),
    camera: (Axis, Axis),
    visibility: Rc<Visibility>,
}

// One TerrainFrame belongs to one map and session. Sight can change without
// advancing the tick. A neighbour can also lie outside the drawn tile list.
struct Sight {
    knowledge: yr_sim::exploration::Knowledge,
    fog: bool,
    blended: bool,
    depleted: Vec<usize>,
}

#[derive(Default, PartialEq, Eq)]
struct Visibility {
    shades: Option<Vec<CellKnowledge>>,
    edges: Vec<Option<PreparedBoundary>>,
}

/// The old and new screen intervals that sample the same map pixels.
struct Span {
    old: std::ops::Range<usize>,
    new: std::ops::Range<usize>,
}

/// Fractional scrolling can leave holes anywhere in the overlap.
struct Overlap {
    spans: Vec<Span>,
    destination: Vec<std::ops::Range<usize>>,
    missing: Vec<usize>,
}

/// Choose once per viewport. Colour and shroud use the same source columns.
enum RowCopy<'a> {
    Spans(&'a [Span]),
    Indexed { start: usize, columns: Vec<usize> },
    Gapped(Vec<(usize, usize)>),
}

impl RowCopy<'_> {
    // Read each column index once for both layers. Inlining the old loops in
    // draw made the arm64 release build reload row pointers per pixel.
    #[inline(never)]
    fn copy_with_shroud(
        &self,
        source: &[[u8; 4]],
        row: &mut [[u8; 4]],
        saved: &[u8],
        mask: &mut [u8],
    ) {
        match self {
            Self::Indexed { start, columns } => {
                for ((pixel, level), &old) in row[*start..]
                    .iter_mut()
                    .zip(&mut mask[*start..])
                    .zip(columns)
                {
                    *pixel = source[old];
                    *level = saved[old];
                }
            }
            Self::Gapped(pairs) => {
                for &(new, old) in pairs {
                    row[new] = source[old];
                    mask[new] = saved[old];
                }
            }
            Self::Spans(_) => {
                self.copy(source, row);
                self.copy(saved, mask);
            }
        }
    }

    fn copy<T: Copy>(&self, source: &[T], row: &mut [T]) {
        match self {
            Self::Spans(spans) => {
                for span in *spans {
                    row[span.new.clone()].copy_from_slice(&source[span.old.clone()]);
                }
            }
            Self::Gapped(pairs) => {
                for &(new, old) in pairs {
                    row[new] = source[old];
                }
            }
            Self::Indexed { start, columns } => {
                for (pixel, &old) in row[*start..].iter_mut().zip(columns) {
                    *pixel = source[old];
                }
            }
        }
    }
}

fn sample(axis: Axis, pixel: usize) -> i32 {
    // Round ground edges and sprite anchors with the same camera,
    // including the drag offset. Find the last edge before the
    // pixel's right half-step. An exact tie starts the next pixel.
    let end = pixel as f64 + 0.5;
    let edge = axis.map_at(end).round().max(0.);
    edge as i32 - i32::from(axis.project(edge as f32) >= end)
}

// Search the actual samples. At fractional zoom a map pixel can repeat
// or disappear entirely between adjacent screen pixels.
fn screen_span(samples: &[i32], range: &Range<i32>) -> Range<usize> {
    samples.partition_point(|&v| v < range.start)..samples.partition_point(|&v| v < range.end)
}

/// Only known ground can contribute colour, including beneath scenery.
/// Use a conservative rectangle including projecting and overpainted
/// tiles. Gaps between explored areas still use the ordinary sampler.
fn known_ground(
    coverage: &yr_render::TerrainCoverage,
    shades: &[CellKnowledge],
) -> Option<[Range<i32>; 2]> {
    // A map with depleted resources can have a shade table and no shroud.
    if shades.first() != Some(&CellKnowledge::Unexplored) {
        return None;
    }
    let mut known = [0..0, 0..0];
    for (bounds, shade) in coverage.sample_bounds().iter().zip(&shades[1..]) {
        if *shade == CellKnowledge::Unexplored {
            continue;
        }
        for (range, tile) in known.iter_mut().zip(bounds) {
            if tile.is_empty() {
                continue;
            }
            if range.end == 0 || tile.start < range.start {
                range.start = tile.start;
            }
            range.end = range.end.max(tile.end);
        }
    }
    Some(known)
}

// Fill after cache reuse. Losing sight can leave stale colour and mask
// values on either side, and the map border must still cover sprites.
fn cover_margins(
    row: &mut [[u8; 4]],
    mask: &mut [u8],
    active: &Range<usize>,
    on_map: &Range<usize>,
) {
    // A row with no known ground uses 0..0 even at the left map edge.
    // Keep both hidden strips inside the map so the border is written once.
    let inside = |x: usize| x.clamp(on_map.start, on_map.end);
    for side in [
        on_map.start..inside(active.start),
        inside(active.end)..on_map.end,
    ] {
        row[side.clone()].fill([0, 0, 0, 255]);
        mask[side].fill(0);
    }
    for side in [0..on_map.start, on_map.end..row.len()] {
        row[side.clone()].fill(BORDER);
        mask[side].fill(OFF_MAP);
    }
}

impl Overlap {
    fn axis(before: Axis, after: Axis, size: u32, active: Range<usize>) -> Option<Self> {
        // Both sample sequences are ordered. Zoom can project a single
        // map pixel to a different number of screen pixels after a pan.
        let size = size as usize;
        let mut spans: Vec<Span> = Vec::new();
        let mut destination = vec![0..0; size];
        let mut missing = Vec::new();
        let mut old = 0;
        for new in active {
            let map = sample(after, new);
            while old < size && sample(before, old) < map {
                old += 1;
            }
            if old == size || sample(before, old) != map {
                if old == 0 || sample(before, old - 1) != map {
                    missing.push(new);
                    continue;
                }
                old -= 1;
            }
            if destination[old].is_empty() {
                destination[old].start = new;
            }
            destination[old].end = new + 1;
            if let Some(last) = spans
                .last_mut()
                .filter(|s| s.old.end == old && s.new.end == new)
            {
                last.old.end += 1;
                last.new.end += 1;
            } else {
                spans.push(Span {
                    old: old..old + 1,
                    new: new..new + 1,
                });
            }
            old += 1;
        }
        (!spans.is_empty()).then_some(Self {
            spans,
            destination,
            missing,
        })
    }

    fn cached_len(&self) -> usize {
        self.spans.iter().map(|span| span.new.len()).sum()
    }

    fn row_copy(&self) -> RowCopy<'_> {
        // Long runs benefit from bulk copies. For short runs, plan the
        // column lookups once and reuse them for every row of both layers.
        let cached = self.cached_len();
        if self.spans.len() <= cached / 16 {
            return RowCopy::Spans(&self.spans);
        }
        let start = self.spans[0].new.start;
        if self.spans.last().unwrap().new.end - start == cached {
            let columns = self.spans.iter().flat_map(|s| s.old.clone()).collect();
            RowCopy::Indexed { start, columns }
        } else {
            // Zooming out can leave gaps inside a row. Keep the default
            // shroud level in those columns until the ground is sampled.
            let mut pairs = Vec::with_capacity(cached);
            for span in &self.spans {
                pairs.extend(span.new.clone().zip(span.old.clone()));
            }
            RowCopy::Gapped(pairs)
        }
    }

    fn source(&self, new: usize) -> Option<usize> {
        let index = self.spans.partition_point(|span| span.new.end <= new);
        let span = self.spans.get(index)?;
        span.new
            .contains(&new)
            .then(|| span.old.start + (new - span.new.start))
    }
}

struct Reuse {
    xs: Overlap,
    ys: Overlap,
    // At most one interval per screen row. Empty when sight did not change.
    changed: Vec<std::ops::Range<usize>>,
}

impl Viewport {
    fn overlap(
        &self,
        previous: &Self,
        coverage: Option<&yr_render::TerrainCoverage>,
        columns: &[i32],
        known_x: Range<usize>,
    ) -> Option<Reuse> {
        if self.size != previous.size {
            return None;
        }
        let (x, y) = self.camera;
        let (px, py) = previous.camera;
        // The margin fill owns the other columns. Keep those pixels
        // out of both the cached copy and the list of missing samples.
        let xs = Overlap::axis(px, x, self.size.0, known_x)?;
        let ys = Overlap::axis(py, y, self.size.1, 0..self.size.1 as usize)?;
        let changed = if self.visibility == previous.visibility {
            Vec::new()
        } else {
            self.changed_spans(previous, coverage?, columns)?
        };
        Some(Reuse { xs, ys, changed })
    }

    fn changed_spans(
        &self,
        previous: &Self,
        coverage: &yr_render::TerrainCoverage,
        columns: &[i32],
    ) -> Option<Vec<std::ops::Range<usize>>> {
        let bounds = coverage.sample_bounds();
        let before = previous.visibility.shades.as_ref()?;
        let after = self.visibility.shades.as_ref()?;
        if before.len() != after.len() || after.len() != bounds.len() + 1 || before[0] != after[0] {
            return None;
        }
        let rows: Vec<_> = (0..self.size.1 as usize)
            .map(|sy| sample(self.camera.1, sy))
            .collect();
        let mut changed = vec![0..0; rows.len()];
        for (index, [cols, lines]) in bounds.iter().enumerate() {
            // Slot zero represents padding. A neighbour can change the
            // boundary mask even when the tile's visibility is unchanged.
            let slot = index + 1;
            if before[slot] == after[slot]
                && previous.visibility.edges.get(slot) == self.visibility.edges.get(slot)
            {
                continue;
            }
            let span = screen_span(columns, cols);
            if span.is_empty() {
                continue;
            }
            for row in &mut changed[screen_span(&rows, lines)] {
                if row.end == 0 || span.start < row.start {
                    row.start = span.start;
                }
                row.end = row.end.max(span.end);
            }
        }
        Some(changed)
    }
}

impl TerrainFrame {
    #[cfg(test)]
    pub(super) fn shroud_mask(&self) -> Option<&[u8]> {
        self.shroud.as_deref()
    }

    fn visibility(&mut self, app: &App, map: &yr_render::RenderedMap) -> Rc<Visibility> {
        let Some((session, coverage)) = app.session.as_ref().zip(map.terrain_coverage.as_ref())
        else {
            self.sight = None;
            return Rc::default();
        };
        let fog = session.explored_terrain_fog;
        let blended = session.blended_fog && app.boundary_masks.is_some();
        let knowledge = session.sim.player_knowledge(OWNER_PLAYER);
        let depleted = || {
            session
                .sim
                .terrain()
                .into_iter()
                .flat_map(|grid| coverage.depleted_slots(grid))
        };
        if let (Some(key), Some(saved), Some(current)) = (&self.key, &self.sight, knowledge) {
            if saved.fog == fog
                && saved.blended == blended
                && &saved.knowledge == current
                && depleted().eq(saved.depleted.iter().copied())
            {
                return Rc::clone(&key.visibility);
            }
        }

        #[cfg(test)]
        {
            self.visibility_builds += 1;
        }
        let mut shades = knowledge.map(|_| {
            std::iter::once(CellKnowledge::Unexplored)
                .chain(coverage.cells().iter().map(|&(x, y)| {
                    let shade = session
                        .sim
                        .cell_knowledge(OWNER_PLAYER, x, y)
                        .unwrap_or(CellKnowledge::Unexplored);
                    if !fog && shade == CellKnowledge::Explored {
                        CellKnowledge::Visible
                    } else {
                        shade
                    }
                }))
                .collect()
        });
        // A deposit hides independently of the underlying ground's shade.
        let mut exhausted = Vec::new();
        for slot in depleted() {
            let view = shades
                .get_or_insert_with(|| vec![CellKnowledge::Visible; coverage.cells().len() + 1]);
            view[slot] = CellKnowledge::Unexplored;
            exhausted.push(slot);
        }
        self.sight = knowledge.map(|current| Sight {
            knowledge: current.clone(),
            fog,
            blended,
            depleted: exhausted,
        });
        Rc::new(Visibility {
            shades,
            edges: app.prepared_boundaries(map, fog),
        })
    }

    pub(super) fn draw(
        &mut self,
        app: &App,
        map: &yr_render::RenderedMap,
        frame: &mut [u8],
        size: (u32, u32),
    ) -> Option<&[u8]> {
        #[cfg(test)]
        {
            self.resampled = 0;
            self.bounds_scanned = 0;
            self.copied = 0;
        }
        let fw = size.0;
        let (mw, mh) = (map.width as i32, map.height as i32);
        let (cam_x, cam_y) = app.camera.projection(&app.view);
        let key = Viewport {
            size,
            camera: (cam_x, cam_y),
            visibility: self.visibility(app, map),
        };
        if self.key.as_ref() == Some(&key) {
            frame.copy_from_slice(&self.pixels);
            return self.shroud.as_deref();
        }
        let terrain_shading = map
            .terrain_coverage
            .as_ref()
            .zip(key.visibility.shades.as_ref())
            .map(|(coverage, shades)| {
                (
                    coverage.owners(),
                    shades,
                    coverage.scenery(),
                    coverage.ground(),
                )
            });
        let width = fw as usize;
        let columns: Vec<_> = (0..width).map(|x| sample(cam_x, x)).collect();
        let on_map = screen_span(&columns, &(0..mw));
        let shades_unchanged = self.key.as_ref().is_some_and(|previous| {
            Rc::ptr_eq(&previous.visibility, &key.visibility)
                || previous.visibility.shades == key.visibility.shades
        });
        if !shades_unchanged {
            self.known_ground = map
                .terrain_coverage
                .as_ref()
                .zip(key.visibility.shades.as_deref())
                .and_then(|(coverage, shades)| {
                    let bounds = known_ground(coverage, shades);
                    #[cfg(test)]
                    if bounds.is_some() {
                        self.bounds_scanned = coverage.sample_bounds().len();
                    }
                    bounds
                });
        }
        let (known_x, known_y) = self
            .known_ground
            .as_ref()
            .map_or((0..width, 0..mh), |[x, y]| {
                (screen_span(&columns, x), y.clone())
            });
        let overlap = self.key.as_ref().and_then(|previous| {
            key.overlap(
                previous,
                map.terrain_coverage.as_ref(),
                &columns,
                known_x.clone(),
            )
        });
        if let Some(Reuse { xs, ys, changed }) = &overlap {
            let previous = std::mem::take(&mut self.faded);
            self.faded.reserve(previous.len());
            for (at, colour) in previous {
                for row in ys.destination[at / width].clone() {
                    for column in xs.destination[at % width].clone() {
                        self.faded.push((row * width + column, colour));
                    }
                }
            }
            // Keep the common scrolling loop independent of sight changes.
            if !changed.is_empty() {
                self.faded
                    .retain(|&(at, _)| !changed[at / width].contains(&(at % width)));
            }
        } else {
            self.faded.clear();
        }
        let boundary_edges = &key.visibility.edges;
        // The same edge covers the ground and overhanging sprites. Apply it
        // after drawing the world, before selection feedback and the sidebar.
        let mut shroud = terrain_shading
            .as_ref()
            .map(|_| vec![127u8; frame.len() / 4]);
        let all: Vec<_> = known_x.clone().collect();
        let previous = self.pixels.as_chunks::<4>().0;
        let colours = map.rgba.as_chunks::<4>().0;
        let reuse = overlap.as_ref().map(|plan| (plan.xs.row_copy(), plan));
        #[cfg(test)]
        let copied_columns = overlap.as_ref().map_or(0, |plan| plan.xs.cached_len());
        let mut refresh = Vec::new();
        for (sy, row) in frame
            .as_chunks_mut::<4>()
            .0
            .chunks_exact_mut(fw.max(1) as usize)
            .enumerate()
        {
            let my = sample(cam_y, sy);
            if !(0..mh).contains(&my) {
                row.fill(BORDER);
                if let Some(mask) = &mut shroud {
                    mask[sy * fw as usize..(sy + 1) * fw as usize].fill(OFF_MAP);
                }
                continue;
            }
            let offset = my as usize * mw as usize;
            let active = if known_y.contains(&my) {
                known_x.clone()
            } else {
                0..0
            };
            let cached = reuse
                .as_ref()
                .filter(|_| !active.is_empty())
                .and_then(|(copy, plan)| {
                    plan.ys.source(sy).map(|old_y| (copy, old_y * width, plan))
                });
            let redraw = if let Some((copy, old, plan)) = cached {
                #[cfg(test)]
                {
                    self.copied += copied_columns;
                }
                let source = &previous[old..old + width];
                if let (Some(mask), Some(saved)) = (&mut shroud, &self.shroud) {
                    let saved = &saved[old..old + width];
                    let mask = &mut mask[sy * width..(sy + 1) * width];
                    copy.copy_with_shroud(source, row, saved, mask);
                } else {
                    copy.copy(source, row);
                }
                let missing = &plan.xs.missing;
                if let Some(span) = plan.changed.get(sy).filter(|s| !s.is_empty()) {
                    // Clear the old mask and shade each column only once, even
                    // where a newly exposed column also changed visibility.
                    if let Some(mask) = &mut shroud {
                        mask[sy * width + span.start..sy * width + span.end].fill(127);
                    }
                    refresh.clear();
                    refresh.extend_from_slice(
                        &missing[..missing.partition_point(|&x| x < span.start)],
                    );
                    refresh.extend(span.start.max(active.start)..span.end.min(active.end));
                    refresh
                        .extend_from_slice(&missing[missing.partition_point(|&x| x < span.end)..]);
                    &refresh
                } else {
                    missing
                }
            } else {
                &all
            };
            if let Some(mask) = shroud.as_mut().filter(|_| active.len() < width) {
                cover_margins(
                    row,
                    &mut mask[sy * width..(sy + 1) * width],
                    &active,
                    &on_map,
                );
                if active.is_empty() {
                    continue;
                }
            }
            #[cfg(test)]
            {
                self.resampled += redraw.len();
            }
            for &sx in redraw {
                let out = &mut row[sx];
                let mx = columns[sx];
                let dst = sy * fw as usize + sx;
                if (0..mw).contains(&mx) {
                    let pixel = offset + mx as usize;
                    let mut source = colours;
                    let mut geometric = 0u32;
                    let knowledge =
                        if let Some((owners, shades, scenery, ground)) = terrain_shading.as_ref() {
                            geometric = owners[pixel];
                            let mut knowledge = shades
                                .get(geometric as usize)
                                .copied()
                                .unwrap_or(CellKnowledge::Unexplored);
                            let scene = scenery[pixel];
                            // A known tree may colour scouted terrain, but its
                            // crown cannot open a hole in the shroud.
                            if scene != 0 && knowledge != CellKnowledge::Unexplored {
                                let object_knowledge = shades
                                    .get(scene as usize)
                                    .copied()
                                    .unwrap_or(CellKnowledge::Unexplored);
                                if object_knowledge == CellKnowledge::Unexplored {
                                    source = ground.as_chunks::<4>().0;
                                } else {
                                    knowledge = object_knowledge;
                                }
                            }
                            knowledge
                        } else {
                            CellKnowledge::Visible
                        };
                    *out = match knowledge {
                        CellKnowledge::Explored => {
                            let sample = source[pixel];
                            [sample[0] / 2, sample[1] / 2, sample[2] / 2, 255]
                        }
                        CellKnowledge::Visible => source[pixel],
                        CellKnowledge::Unexplored => [0, 0, 0, 255],
                    };
                    if knowledge == CellKnowledge::Unexplored {
                        if let Some(mask) = &mut shroud {
                            mask[dst] = 0;
                        }
                    } else if let (Some(prepared), Some(masks)) = (
                        boundary_edges
                            .get(geometric as usize)
                            .and_then(|edge| edge.as_ref()),
                        &app.boundary_masks,
                    ) {
                        let sample = yr_render::boundary_sample(
                            (map.origin_x, map.origin_y),
                            map.scale,
                            prepared.cell,
                            prepared.level,
                            (mx, my),
                        );
                        let (lx, ly) = sample.owner;
                        let index = match prepared.edge {
                            Some(edge) => {
                                let Some(value) = masks.sample(edge, lx, ly) else {
                                    continue;
                                };
                                value
                            }
                            None => 127,
                        };
                        if let Some(mask) = &mut shroud {
                            mask[dst] = index;
                        }
                        let ground = map.terrain_coverage.as_ref().filter(|_| {
                            knowledge == CellKnowledge::Visible
                                && prepared.edge.is_none_or(|edge| edge.is_shroud_only())
                        });
                        let mut shade = index;
                        if let (Some((side, x, y)), Some(coverage)) = (sample.upper, ground) {
                            if coverage.is_bare_ground(pixel, *out) {
                                shade = match prepared.upper[side] {
                                    UpperMask::Own => index,
                                    UpperMask::Clear => 127,
                                    UpperMask::Hidden => 0,
                                    UpperMask::Edge(e) => masks.sample(e, x, y).unwrap_or(index),
                                };
                            }
                        }
                        let faded = || {
                            ground
                                .and_then(|c| c.shrouded_ground(pixel, *out, shade))
                                .unwrap_or_else(|| yr_render::shade_toward_black(*out, shade))
                        };
                        if (1..127).contains(&index) || (index == 127 && shade < 127) {
                            self.faded.push((dst, faded()));
                        }
                    }
                } else {
                    *out = BORDER;
                    if let Some(mask) = &mut shroud {
                        mask[dst] = OFF_MAP;
                    }
                }
            }
        }
        self.pixels.clear();
        self.pixels.extend_from_slice(frame);
        self.key = Some(key);
        self.shroud = shroud;
        self.shroud.as_deref()
    }

    /// Shade after compositing so sprites crossing the boundary fade once.
    /// Keep the unshaded background for shadows and transparent effects.
    pub(super) fn apply_shroud(&self, frame: &mut [u8], ids: &mut [u32]) {
        let Some(mask) = &self.shroud else { return };
        let background = self.pixels.as_chunks::<4>().0;
        let pixels = frame.as_chunks_mut::<4>().0;
        // Most blocks are either clear or wholly covered. Partial edge
        // colours are sparse and carry their own translated screen offset.
        for ((levels, block), hits) in mask
            .chunks(32)
            .zip(pixels.chunks_mut(32))
            .zip(ids.chunks_mut(32))
        {
            if levels == [127; 32] {
                continue;
            }
            if levels == [0; 32] {
                hits.fill(0);
                for pixel in block {
                    *pixel = [0, 0, 0, pixel[3]];
                }
                continue;
            }
            if levels == [OFF_MAP; 32] {
                hits.fill(0);
                block.fill(BORDER);
                continue;
            }
            for ((&level, pixel), id) in levels.iter().zip(block).zip(hits) {
                match level {
                    OFF_MAP => {
                        *id = 0;
                        *pixel = BORDER;
                    }
                    0 => {
                        *id = 0;
                        pixel[..3].fill(0);
                    }
                    _ => {}
                }
            }
        }
        for &(at, ground) in &self.faded {
            if ids[at] == 0 && pixels[at] == background[at] {
                pixels[at] = ground;
            } else if mask[at] < 127 {
                pixels[at] = yr_render::shade_toward_black(pixels[at], mask[at]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(origin: f64, pixel: usize, zoom: f32) -> i32 {
        super::sample(Axis::new(origin, zoom), pixel)
    }

    #[test]
    fn directly_positioned_zoom_out_keeps_the_original_half_pixel_edge() {
        // Three map pixels project to 2.5 screen pixels at this zoom.
        let zoom = 1. / 1.2;
        assert_eq!(Axis::new(8192., zoom).project(8195.).round(), 3.);
        assert_eq!(sample(8192., 2, zoom), 8194);
        assert_eq!(sample(8192., 3, zoom), 8196);
    }

    #[test]
    fn terrain_edges_start_at_the_rounded_ground_anchor() {
        for zoom in [0.25, 1. / 1.2, 1., 1.1, 1.2, 1.5, 2., 4.] {
            for origin in [
                -1.5,
                -0.5,
                -0.25,
                0.,
                0.5,
                2.34375,
                2444.25,
                8192. + 10. / 3.,
            ] {
                for pixel in 0..320 {
                    let map = sample(origin, pixel, zoom);
                    let edge = |m: i32| Axis::new(origin, zoom).project(m as f32).round();
                    assert!(map == -1 || edge(map) <= pixel as f64);
                    assert!(edge(map + 1) > pixel as f64);
                }
            }
        }
    }

    #[test]
    fn fractional_pan_and_zoom_reuse_every_available_map_sample() {
        let mut repeated = false;
        let mut holes = false;
        let size = 83;
        let view = |origin, zoom| Viewport {
            size: (size as u32, size as u32),
            camera: (Axis::new(origin, zoom), Axis::new(origin, zoom)),
            visibility: Rc::default(),
        };
        let zooms = [0.25, 1. / 1.2, 1., 1.1, 1.2, 1.5, 2., 4.];
        for old_zoom in zooms {
            for zoom in zooms {
                for (before, after) in [(10., 12.34375), (6.7, 3.5), (-2., 0.5), (0.25, -3.5)] {
                    let available = |new| {
                        (0..size)
                            .any(|old| sample(before, old, old_zoom) == sample(after, new, zoom))
                    };
                    let Some(Reuse { xs: axis, .. }) =
                        view(after, zoom).overlap(&view(before, old_zoom), None, &[], 0..size)
                    else {
                        // When zoomed out the new samples can fall entirely
                        // between the old ones even after a short pan.
                        assert!((0..size).all(|new| !available(new)));
                        continue;
                    };
                    let mut written = vec![0; size];
                    for (old, range) in axis.destination.iter().enumerate() {
                        repeated |= range.len() > 1;
                        for new in range.clone() {
                            assert_eq!(axis.source(new), Some(old));
                            assert_eq!(sample(before, old, old_zoom), sample(after, new, zoom));
                            written[new] += 1;
                        }
                    }
                    for &new in &axis.missing {
                        holes |= new > 0
                            && new + 1 < size
                            && axis.source(new - 1).is_some()
                            && axis.source(new + 1).is_some();
                        assert!(!available(new));
                        assert_eq!(axis.source(new), None);
                        written[new] += 1;
                    }
                    assert_eq!(written, vec![1; size]);
                }
            }
        }
        assert!(repeated && holes);
        assert!(view(0., 1.)
            .overlap(&view(100., 1.), None, &[], 0..size)
            .is_none());
    }

    #[test]
    fn row_copy_keeps_repeated_samples_and_leaves_missing_columns_untouched() {
        let size = 1280;
        let source: Vec<_> = (1..=size).map(u32::to_le_bytes).collect();
        let levels: Vec<_> = (0..size).map(|i| (i % 127) as u8).collect();
        for (before, after, zoom, indexed) in [
            (10., 15., 1., false),
            (10., 13.21, 1.1, true),
            (13.21, 10., 1.1, true),
            (10., 13.21, 1. / 1.2, false),
            (10., 13.375, 1. / 1.2 / 1.2, false),
        ] {
            let axis = Overlap::axis(
                Axis::new(before, zoom),
                Axis::new(after, zoom),
                size,
                0..size as usize,
            )
            .unwrap();
            let copy = axis.row_copy();
            assert_eq!(
                matches!(copy, RowCopy::Indexed { .. }),
                indexed,
                "{before} {after} {zoom}"
            );
            let mut row = vec![[0; 4]; size as usize];
            copy.copy(&source, &mut row);
            let mut shaded = vec![[0; 4]; row.len()];
            let mut mask = vec![127; row.len()];
            copy.copy_with_shroud(&source, &mut shaded, &levels, &mut mask);
            assert_eq!(row, shaded);
            for (x, &value) in row.iter().enumerate() {
                let old = axis.source(x);
                assert_eq!(value, old.map_or([0; 4], |i| source[i]));
                assert_eq!(mask[x], old.map_or(127, |i| levels[i]));
            }
        }
    }

    #[test]
    fn zoomed_out_pan_skips_short_copies_and_preserves_shroud_gaps() {
        let zoom = 1. / 1.2 / 1.2;
        let step = 2.34375 / f64::from(zoom);
        let size = 1280;
        let mask: Vec<_> = (0..size).map(|i| (i % 127) as u8).collect();
        for (before, after) in [(10., 10. + step), (10. + step, 10.)] {
            let axis = Overlap::axis(
                Axis::new(before, zoom),
                Axis::new(after, zoom),
                size,
                0..size as usize,
            )
            .unwrap();
            let copy = axis.row_copy();
            assert!(
                !matches!(copy, RowCopy::Spans(_)),
                "{} short copies, {} missing columns",
                axis.spans.len(),
                axis.missing.len()
            );
            let mut row = vec![127; mask.len()];
            copy.copy(&mask, &mut row);
            for (x, &shade) in row.iter().enumerate() {
                assert_eq!(shade, axis.source(x).map_or(127, |old| mask[old]));
            }
        }
    }

    #[test]
    fn scrolling_borders_cover_sprites_and_clear_hits_across_block_edges() {
        const WIDTH: usize = 137;
        let sprite = [24, 36, 48, 73];
        for left in (0..=64).chain((0..64).rev()) {
            let on_map = left..left + 73;
            for active in [0..0, left + 11..left + 49] {
                let mut row = [[1, 2, 3, 255]; WIDTH];
                let mut mask = vec![127; WIDTH];
                cover_margins(&mut row, &mut mask, &active, &on_map);
                let terrain = TerrainFrame {
                    pixels: row.concat(),
                    shroud: Some(mask),
                    ..Default::default()
                };
                let mut frame = sprite.repeat(WIDTH);
                let mut hits = [12; WIDTH];
                terrain.apply_shroud(&mut frame, &mut hits);
                for (x, &pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
                    let expected = if !on_map.contains(&x) {
                        (BORDER, 0)
                    } else if active.contains(&x) {
                        (sprite, 12)
                    } else {
                        ([0, 0, 0, sprite[3]], 0)
                    };
                    assert_eq!((pixel, hits[x]), expected, "left {left}, x {x}");
                }
            }
        }
    }

    #[test]
    fn partial_shroud_respects_foreground_pixels_and_clears_covered_hits() {
        let ground = [60, 81, 101, 255];
        let sprite = [64, 96, 16, 255];
        let partial = [24, 36, 48, 255];
        let terrain = TerrainFrame {
            pixels: ground.repeat(6),
            shroud: Some(vec![68, 0, 68, OFF_MAP, 127, 68]),
            faded: vec![(0, partial), (2, partial), (5, partial)],
            ..Default::default()
        };
        for _ in 0..2 {
            let mut frame = [sprite, sprite, ground, sprite, sprite, ground].concat();
            let mut ids = [0, 9, 4, 7, 2, 0];
            terrain.apply_shroud(&mut frame, &mut ids);
            assert_eq!(ids, [0, 0, 4, 0, 2, 0]);
            assert_eq!(
                frame.as_chunks::<4>().0,
                &[
                    yr_render::shade_toward_black(sprite, 68),
                    [0, 0, 0, 255],
                    yr_render::shade_toward_black(ground, 68),
                    BORDER,
                    sprite,
                    partial
                ]
            );
        }
    }

    #[test]
    fn neutral_roof_culling_requires_terrain_inside_the_scaled_canvas() {
        let mut mask = [0; 80];
        mask[1] = OFF_MAP;
        mask[39] = 127;
        let overlaps =
            |mask: &[u8], anchor, scale| exposed_canvas(mask, (10, 8), anchor, (3, 3), scale);
        assert!(!overlaps(&mask, (1., 1.), 1.));
        assert!(!overlaps(&mask, (5., 4.), 0.5));
        assert!(overlaps(&mask, (5., 4.), 1.5));
        assert!(!overlaps(&mask, (-10., -10.), 1.));
        assert!(!overlaps(&mask, (30., 30.), 1.));
        mask[0] = 1;
        assert!(overlaps(&mask, (-0.5, 1.), 0.5));
    }
}
