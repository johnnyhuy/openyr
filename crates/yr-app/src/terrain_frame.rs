//! Keep the static background separate from moving objects and UI.
//! Each live map owns one viewport. Headless frames use the same draw path.
use super::{App, CellKnowledge, PreparedBoundary, UpperMask, OWNER_PLAYER};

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
    pixels: Vec<u8>,
    shroud: Option<Vec<u8>>,
    /// Shaded ground at partial sprite edges and shared ground rows.
    faded: Vec<(usize, [u8; 4])>,
}

#[derive(PartialEq)]
struct Viewport {
    size: (u32, u32),
    camera: (f32, f32, f32),
    shades: Option<Vec<CellKnowledge>>,
    edges: Vec<Option<PreparedBoundary>>,
}

/// The old and new screen intervals that sample the same map pixels.
struct Overlap {
    old: std::ops::Range<usize>,
    new: std::ops::Range<usize>,
}

fn sample(origin: f32, pixel: usize, zoom: f32) -> i32 {
    let coord = origin + pixel as f32 / zoom;
    if coord >= 0.0 {
        coord as i32
    } else {
        -1
    }
}

impl Overlap {
    fn axis(before: f32, after: f32, zoom: f32, size: u32) -> Option<Self> {
        let shift = ((after - before) * zoom).round() as i64;
        let len = size.checked_sub(u32::try_from(shift.unsigned_abs()).ok()?)? as usize;
        let old = shift.max(0) as usize;
        let new = (-shift).max(0) as usize;
        let overlap = Self {
            old: old..old + len,
            new: new..new + len,
        };
        // Fractional scroll and zoom can change the rounding within a row.
        (len > 0
            && overlap
                .old
                .clone()
                .zip(overlap.new.clone())
                .all(|(a, b)| sample(before, a, zoom) == sample(after, b, zoom)))
        .then_some(overlap)
    }
}

impl Viewport {
    fn overlap(&self, previous: &Self) -> Option<(Overlap, Overlap)> {
        let (x, y, zoom) = self.camera;
        let (px, py, old_zoom) = previous.camera;
        if self.size != previous.size
            || zoom != old_zoom
            || self.shades != previous.shades
            || self.edges != previous.edges
        {
            return None;
        }
        Some((
            Overlap::axis(px, x, zoom, self.size.0)?,
            Overlap::axis(py, y, zoom, self.size.1)?,
        ))
    }
}

impl TerrainFrame {
    pub(super) fn draw(
        &mut self,
        app: &App,
        map: &yr_render::RenderedMap,
        frame: &mut [u8],
        size: (u32, u32),
    ) -> Option<&[u8]> {
        let fw = size.0;
        let (mw, mh) = (map.width as i32, map.height as i32);
        let explored_terrain_fog = app.session.as_ref().is_some_and(|s| s.explored_terrain_fog);
        let mut shades = app
            .session
            .as_ref()
            .zip(map.terrain_coverage.as_ref())
            .filter(|(s, _)| s.sim.exploration_sight().is_some())
            .map(|(session, coverage)| {
                std::iter::once(CellKnowledge::Unexplored)
                    .chain(coverage.cells().iter().map(|&(x, y)| {
                        let shade = session
                            .sim
                            .cell_knowledge(OWNER_PLAYER, x, y)
                            .unwrap_or(CellKnowledge::Unexplored);
                        if !explored_terrain_fog && shade == CellKnowledge::Explored {
                            CellKnowledge::Visible
                        } else {
                            shade
                        }
                    }))
                    .collect()
            });
        // The resource owns a separate scenery slot. Hiding that slot
        // selects the underlying terrain and invalidates a stationary view.
        if let Some((coverage, grid)) = map
            .terrain_coverage
            .as_ref()
            .zip(app.session.as_ref().and_then(|s| s.sim.terrain()))
        {
            for slot in coverage.depleted_slots(grid) {
                let view = shades.get_or_insert_with(|| {
                    vec![CellKnowledge::Visible; coverage.cells().len() + 1]
                });
                view[slot] = CellKnowledge::Unexplored;
            }
        }
        let key = Viewport {
            size,
            camera: (app.view.cam_x, app.view.cam_y, app.view.zoom),
            shades,
            edges: app.prepared_boundaries(map, explored_terrain_fog),
        };
        if self.key.as_ref() == Some(&key) {
            frame.copy_from_slice(&self.pixels);
            return self.shroud.as_deref();
        }
        let terrain_shading =
            map.terrain_coverage
                .as_ref()
                .zip(key.shades.as_ref())
                .map(|(coverage, shades)| {
                    (
                        coverage.owners(),
                        shades,
                        coverage.scenery(),
                        coverage.ground(),
                    )
                });
        let overlap = self.key.as_ref().and_then(|previous| key.overlap(previous));
        let width = fw as usize;
        if let Some((xs, ys)) = &overlap {
            self.faded.retain_mut(|(at, _)| {
                let (x, y) = (*at % width, *at / width);
                if !xs.old.contains(&x) || !ys.old.contains(&y) {
                    return false;
                }
                *at = (y - ys.old.start + ys.new.start) * width + x - xs.old.start + xs.new.start;
                true
            });
        } else {
            self.faded.clear();
        }
        let boundary_edges = &key.edges;
        // The same edge covers the ground and overhanging sprites. Apply it
        // after drawing the world, before selection feedback and the sidebar.
        let mut shroud = terrain_shading
            .as_ref()
            .map(|_| vec![127u8; frame.len() / 4]);
        let columns: Vec<_> = (0..width)
            .map(|x| sample(app.view.cam_x, x, app.view.zoom))
            .collect();
        let previous = self.pixels.as_chunks::<4>().0;
        let colours = map.rgba.as_chunks::<4>().0;
        for (sy, row) in frame
            .as_chunks_mut::<4>()
            .0
            .chunks_exact_mut(fw.max(1) as usize)
            .enumerate()
        {
            let my = sample(app.view.cam_y, sy, app.view.zoom);
            if !(0..mh).contains(&my) {
                row.fill(BORDER);
                if let Some(mask) = &mut shroud {
                    mask[sy * fw as usize..(sy + 1) * fw as usize].fill(OFF_MAP);
                }
                continue;
            }
            let offset = my as usize * mw as usize;
            let reused =
                if let Some((xs, ys)) = overlap.as_ref().filter(|(_, ys)| ys.new.contains(&sy)) {
                    let old = (sy - ys.new.start + ys.old.start) * width;
                    let src = old + xs.old.start..old + xs.old.end;
                    row[xs.new.clone()].copy_from_slice(&previous[src.clone()]);
                    if let (Some(mask), Some(saved)) = (&mut shroud, &self.shroud) {
                        mask[sy * width + xs.new.start..sy * width + xs.new.end]
                            .copy_from_slice(&saved[src]);
                    }
                    xs.new.clone()
                } else {
                    0..0
                };
            for sx in (0..reused.start).chain(reused.end..width) {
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
                        CellKnowledge::Explored if explored_terrain_fog => {
                            let sample = source[pixel];
                            [sample[0] / 2, sample[1] / 2, sample[2] / 2, 255]
                        }
                        CellKnowledge::Visible | CellKnowledge::Explored => source[pixel],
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
