//! Ground radiation glow rasterised over visible terrain diamonds before
//! objects, shadows and shroud edges (#1853).

use std::collections::BTreeMap;
use yr_render::RenderedMap;
use yr_sim::{RadDisplay, RadSiteView, LEPTONS_PER_CELL};

/// Matches `terrain_frame::OFF_MAP`.
const OFF_MAP: u8 = 254;
/// Maximum dense cell-grid area used to merge overlapping radiation sites.
const MAX_DENSE_CELLS: usize = 65_536;
/// How far inside a cell the height of its corners is read, in cells.
const INSET: f32 = 1.0 / 64.0;
/// Most levels the ground can rise, each as tall as half a cell.
const LEVELS: f64 = 15.0;

pub struct View<'a> {
    pub size: (u32, u32),
    pub viewport_width: u32,
    pub cell_half: f32,
    pub map: &'a RenderedMap,
    pub shroud: Option<&'a [u8]>,
}

/// Tint every visible irradiated terrain cell in `display.color`, fading with
/// each site's stepped `light_level` (`RadLightDelay`, `RadLightFactor` and
/// `RadTintFactor`).
pub fn draw(
    frame: &mut [u8],
    display: RadDisplay,
    sites: &[RadSiteView],
    view: View<'_>,
    project: impl Fn(f32, f32) -> (f64, f64),
    cell_visible: impl Fn(i32, i32) -> bool,
) {
    let (width, height) = view.size;
    let clip_w = width.min(view.viewport_width);
    if sites.is_empty()
        || clip_w == 0
        || height == 0
        || display.level_max <= 0
        || (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            != Some(frame.len())
    {
        return;
    }

    let tint_raw = display.tint_factor.units() as f64 / 1_000_000.0;
    let light_raw = display.light_factor.units() as f64 / 1_000_000.0;
    if tint_raw == 0.0 && light_raw == 0.0 {
        return;
    }

    // Negative RadTintFactor inverts RadColor (ModEnc: RadTintFactor).
    let raw_color = if tint_raw < 0.0 {
        display.color.map(|c| 255u8.saturating_sub(c))
    } else {
        display.color
    };
    let rad_color = apply_light(view.map, raw_color);

    // Filter to sites whose cell bounding box intersects the viewport.
    let mut visible_sites = Vec::with_capacity(sites.len());
    let mut union_min_x = i32::MAX;
    let mut union_max_x = i32::MIN;
    let mut union_min_y = i32::MAX;
    let mut union_max_y = i32::MIN;
    let cw = f64::from(clip_w);
    let ch = f64::from(height);
    for site in sites {
        if site.light_level <= 0 || site.spread_leptons < 0 {
            continue;
        }
        let r = (site.spread_leptons + LEPTONS_PER_CELL - 1) / LEPTONS_PER_CELL;
        let x0 = i32::from(site.cell.0) - r;
        let x1 = i32::from(site.cell.0) + r;
        let y0 = i32::from(site.cell.1) - r;
        let y1 = i32::from(site.cell.1) + r;
        let corners = [
            project(x0 as f32, y0 as f32),
            project((x1 + 1) as f32, y0 as f32),
            project((x1 + 1) as f32, (y1 + 1) as f32),
            project(x0 as f32, (y1 + 1) as f32),
        ];
        if !corners.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
            continue;
        }
        let smin_x = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let smax_x = corners
            .iter()
            .map(|p| p.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let smin_y = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let smax_y = corners
            .iter()
            .map(|p| p.1)
            .fold(f64::NEG_INFINITY, f64::max);
        // Ground between the corners can stand higher or lower than they do.
        let rise = f64::from(view.cell_half) * 0.5 * LEVELS;
        if smax_x < 0.0 || smin_x >= cw || smax_y + rise < 0.0 || smin_y - rise >= ch {
            continue;
        }
        visible_sites.push((*site, r));
        union_min_x = union_min_x.min(x0);
        union_max_x = union_max_x.max(x1);
        union_min_y = union_min_y.min(y0);
        union_max_y = union_max_y.max(y1);
    }
    if visible_sites.is_empty() {
        return;
    }

    let span_x = (union_max_x - union_min_x + 1) as usize;
    let span_y = (union_max_y - union_min_y + 1) as usize;
    let hw = f64::from(view.cell_half);
    let hh = hw * 0.5;
    if !hw.is_finite() || hw <= 0.0 {
        return;
    }
    let mut raster = |cx: i32, cy: i32, level: i32| {
        if level <= 0 || !cell_visible(cx, cy) {
            return;
        }
        let capped = level.min(display.level_max);
        let intensity = (f64::from(capped) / f64::from(display.level_max)).clamp(0.0, 1.0);
        let tint = (intensity * tint_raw.abs() * 0.5).clamp(0.0, 0.85);
        let bright = (1.0 + intensity * light_raw).clamp(0.25, 2.0);
        let mul = (bright * (1.0 - tint) * 256.0).round().clamp(0.0, 1024.0) as u32;
        let add =
            rad_color.map(|c| (f64::from(c) * tint * 256.0).round().clamp(0.0, 65535.0) as u32);
        if mul == 256 && add == [0, 0, 0] {
            return;
        }
        // The height of a corner is that of this cell just inside it, since
        // the next cell can lie at the foot of a cliff.
        let corner = |right: bool, down: bool| {
            let side = |far| if far { INSET } else { -INSET };
            let at = |cell: i32, far| cell as f32 + if far { 1.0 - INSET } else { INSET };
            let (x, y) = project(at(cx, right), at(cy, down));
            let (dx, dy) = (f64::from(side(right)), f64::from(side(down)));
            // Cells that touch have to agree on the last digit.
            let snap = |v: f64| (v * 256.0).round() / 256.0;
            (snap(x + (dx - dy) * hw), snap(y + (dx + dy) * hh))
        };
        let quad = [
            corner(false, false),
            corner(true, false),
            corner(true, true),
            corner(false, true),
        ];
        if !quad.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
            return;
        }
        raster_quad(frame, view.size, clip_w, view.shroud, quad, mul, add);
    };

    if span_x.saturating_mul(span_y) <= MAX_DENSE_CELLS {
        let mut cells = vec![0i32; span_x * span_y];
        for &(site, r) in &visible_sites {
            let cx0 = i32::from(site.cell.0) - r;
            let cx1 = i32::from(site.cell.0) + r;
            let cy0 = i32::from(site.cell.1) - r;
            let cy1 = i32::from(site.cell.1) + r;
            for cy in cy0..=cy1 {
                let row = (cy - union_min_y) as usize * span_x;
                for cx in cx0..=cx1 {
                    let level = site.light_level_at((cx, cy));
                    if level > 0 {
                        let idx = row + (cx - union_min_x) as usize;
                        cells[idx] = cells[idx].saturating_add(level);
                    }
                }
            }
        }
        for ly in 0..span_y {
            let cy = union_min_y + ly as i32;
            let row = ly * span_x;
            for lx in 0..span_x {
                let level = cells[row + lx];
                if level > 0 {
                    raster(union_min_x + lx as i32, cy, level);
                }
            }
        }
    } else {
        let mut cells: BTreeMap<(i32, i32), i32> = BTreeMap::new();
        for &(site, r) in &visible_sites {
            let cx0 = i32::from(site.cell.0) - r;
            let cx1 = i32::from(site.cell.0) + r;
            let cy0 = i32::from(site.cell.1) - r;
            let cy1 = i32::from(site.cell.1) + r;
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    let level = site.light_level_at((cx, cy));
                    if level > 0 {
                        let entry = cells.entry((cx, cy)).or_insert(0);
                        *entry = entry.saturating_add(level);
                    }
                }
            }
        }
        for ((cx, cy), level) in cells {
            raster(cx, cy, level);
        }
    }
}

fn apply_light(map: &RenderedMap, color: [u8; 3]) -> [u8; 3] {
    let mut rgba = [color[0], color[1], color[2], 255];
    if let Some(light) = map.lighting.as_deref() {
        light.apply(&mut rgba);
    }
    [rgba[0], rgba[1], rgba[2]]
}

/// Scanline-rasterise a convex screen-space quad using half-open top-left fill
/// bounds so adjacent isometric tiles touch without gaps or double-blended seams.
fn raster_quad(
    frame: &mut [u8],
    size: (u32, u32),
    clip_w: u32,
    shroud: Option<&[u8]>,
    quad: [(f64, f64); 4],
    mul: u32,
    add: [u32; 3],
) {
    let min_x = quad.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let max_x = quad.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let min_y = quad.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_y = quad.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    if max_x <= 0.0 || min_x >= f64::from(clip_w) || max_y <= 0.0 || min_y >= f64::from(size.1) {
        return;
    }
    let y0 = (min_y - 0.5).ceil().max(0.0) as u32;
    let y1 = ((max_y - 0.5).ceil().max(0.0) as u32).min(size.1);
    let width = size.0 as usize;
    let clip_w_f = f64::from(clip_w);
    let edges = [
        (quad[0], quad[1]),
        (quad[1], quad[2]),
        (quad[2], quad[3]),
        (quad[3], quad[0]),
    ];
    for y in y0..y1 {
        let py = f64::from(y) + 0.5;
        let mut xl = f64::INFINITY;
        let mut xr = f64::NEG_INFINITY;
        for &(a, b) in &edges {
            let (lo, hi) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            if py >= lo.1 && py < hi.1 {
                let t = (py - lo.1) / (hi.1 - lo.1);
                let x = lo.0 + (hi.0 - lo.0) * t;
                xl = xl.min(x);
                xr = xr.max(x);
            }
        }
        if !xl.is_finite() || !xr.is_finite() || xr <= 0.0 || xl >= clip_w_f {
            continue;
        }
        let x0 = (xl - 0.5).ceil().max(0.0) as u32;
        let x1 = ((xr - 0.5).ceil().max(0.0) as u32).min(clip_w);
        if x0 >= x1 {
            continue;
        }
        let row_px = y as usize * width;
        if let Some(mask) = shroud {
            for x in x0..x1 {
                let idx = row_px + x as usize;
                let m = mask[idx];
                if m == 0 || m == OFF_MAP {
                    continue;
                }
                let at = idx * 4;
                frame[at] = ((u32::from(frame[at]) * mul + add[0]) >> 8).min(255) as u8;
                frame[at + 1] = ((u32::from(frame[at + 1]) * mul + add[1]) >> 8).min(255) as u8;
                frame[at + 2] = ((u32::from(frame[at + 2]) * mul + add[2]) >> 8).min(255) as u8;
            }
        } else {
            for x in x0..x1 {
                let at = (row_px + x as usize) * 4;
                frame[at] = ((u32::from(frame[at]) * mul + add[0]) >> 8).min(255) as u8;
                frame[at + 1] = ((u32::from(frame[at + 1]) * mul + add[1]) >> 8).min(255) as u8;
                frame[at + 2] = ((u32::from(frame[at + 2]) * mul + add[2]) >> 8).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_rules::Decimal;

    fn blank_map() -> RenderedMap {
        RenderedMap {
            width: 800,
            height: 600,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: 0,
            origin_y: 0,
            scale: 1,
        }
    }

    fn iso_project(cx: f32, cy: f32) -> (f64, f64) {
        let x = 400.0 + f64::from(cx - cy) * 30.0;
        let y = 100.0 + f64::from(cx + cy) * 15.0;
        (x, y)
    }

    fn display(color: [u8; 3]) -> RadDisplay {
        RadDisplay {
            color,
            level_max: 500,
            light_factor: Decimal::parse("0.1").unwrap(),
            tint_factor: Decimal::parse("1.0").unwrap(),
        }
    }

    #[test]
    fn ground_glows_in_rad_color_fades_and_respects_sight_shroud_and_sidebar() {
        let map = blank_map();
        let site_full = RadSiteView {
            cell: (5, 5),
            spread_leptons: 2 * LEPTONS_PER_CELL,
            level: 500,
            light_level: 500,
            remaining: 500,
        };
        let site_faded = RadSiteView {
            light_level: 200,
            ..site_full
        };
        let mut base = vec![0u8; 800 * 600 * 4];
        for px in base.as_chunks_mut::<4>().0 {
            *px = [80, 80, 80, 255];
        }

        let mut full = base.clone();
        draw(
            &mut full,
            display([0, 255, 0]),
            &[site_full],
            View {
                size: (800, 600),
                viewport_width: 632,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            iso_project,
            |_, _| true,
        );
        let mut faded = base.clone();
        draw(
            &mut faded,
            display([0, 255, 0]),
            &[site_faded],
            View {
                size: (800, 600),
                viewport_width: 632,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            iso_project,
            |_, _| true,
        );
        let (cx, cy) = iso_project(5.5, 5.5);
        let at = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
            let i = (y * 800 + x) * 4;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        let p_full = at(&full, cx as usize, cy as usize);
        let p_faded = at(&faded, cx as usize, cy as usize);
        // Full glow tints strongly green; faded glow is weaker than full but stronger than base.
        assert!(
            p_full[1] > p_faded[1] && p_faded[1] > 80,
            "{p_full:?} vs {p_faded:?}"
        );
        assert!(p_full[0] < 80 && p_full[2] < 80);

        // Negative RadTintFactor inverts RadColor (green -> magenta).
        let mut inverted = base.clone();
        draw(
            &mut inverted,
            RadDisplay {
                tint_factor: Decimal::parse("-1.0").unwrap(),
                ..display([0, 255, 0])
            },
            &[site_full],
            View {
                size: (800, 600),
                viewport_width: 632,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            iso_project,
            |_, _| true,
        );
        let p_inv = at(&inverted, cx as usize, cy as usize);
        assert!(p_inv[0] > 80 && p_inv[2] > 80 && p_inv[1] < 80, "{p_inv:?}");

        // Shroud mask blocks unexplored (0) and off-map (254) pixels.
        let mut shroud = vec![127u8; 800 * 600];
        shroud[cy as usize * 800 + cx as usize] = 0;
        let mut hidden = base.clone();
        draw(
            &mut hidden,
            display([0, 255, 0]),
            &[site_full],
            View {
                size: (800, 600),
                viewport_width: 632,
                cell_half: 30.0,
                map: &map,
                shroud: Some(&shroud),
            },
            iso_project,
            |_, _| true,
        );
        assert_eq!(at(&hidden, cx as usize, cy as usize), [80, 80, 80, 255]);

        // Sidebar region (x >= 632) is never touched even by a wide site.
        let near_sidebar = RadSiteView {
            cell: (12, 4),
            spread_leptons: 6 * LEPTONS_PER_CELL,
            level: 500,
            light_level: 500,
            remaining: 500,
        };
        let mut clipped = base.clone();
        draw(
            &mut clipped,
            display([0, 255, 0]),
            &[near_sidebar],
            View {
                size: (800, 600),
                viewport_width: 632,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            iso_project,
            |_, _| true,
        );
        for y in 0..600 {
            for x in 632..800 {
                assert_eq!(at(&clipped, x, y), [80, 80, 80, 255]);
            }
        }
    }

    #[test]
    fn adjacent_cells_tile_without_gaps_or_double_blended_seams() {
        let map = blank_map();
        let site_a = RadSiteView {
            cell: (5, 5),
            spread_leptons: 0,
            level: 500,
            light_level: 500,
            remaining: 500,
        };
        let site_b = RadSiteView {
            cell: (6, 5),
            spread_leptons: 0,
            level: 500,
            light_level: 500,
            remaining: 500,
        };
        let mut frame = vec![0u8; 800 * 600 * 4];
        for px in frame.as_chunks_mut::<4>().0 {
            *px = [80, 80, 80, 255];
        }
        draw(
            &mut frame,
            display([0, 255, 0]),
            &[site_a, site_b],
            View {
                size: (800, 600),
                viewport_width: 800,
                cell_half: 30.0,
                map: &map,
                shroud: None,
            },
            iso_project,
            |_, _| true,
        );
        // Every tinted pixel must have the exact single-tint colour (no double blend!),
        // and the shared edge midpoint between (5, 5) and (6, 5) must be tinted (no gap!).
        let (cx, cy) = iso_project(5.5, 5.5);
        let at = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 800 + x) * 4;
            [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
        };
        let expected = at(cx as usize, cy as usize);
        assert!(expected[1] > 120);
        // Walk from centre of (5, 5) to centre of (6, 5): every pixel along the segment
        // must match `expected` exactly.
        for step in 0..=30 {
            let t = f64::from(step) / 30.0;
            let (px, py) = iso_project(5.5 + t as f32, 5.5);
            assert_eq!(
                at(px as usize, py as usize),
                expected,
                "gap or seam at step {step}"
            );
        }
    }

    /// A ramp beside level ground, and a cliff on its other side. The glow of
    /// the ramp ends at its own four corners.
    #[test]
    fn the_glow_lies_on_the_slope_of_its_cell() {
        let map = RenderedMap {
            origin_x: -400,
            ..blank_map()
        };
        let ramp = (8, 9);
        let height = |c| match c {
            (9, 9) => 0,
            _ => 3,
        };
        let cells = (0..20u16).flat_map(|y| (0..20u16).map(move |x| (x, y)));
        let grid = yr_sim::TerrainGrid::from_tiles(
            0,
            0,
            20,
            20,
            cells.map(|c| (c.0, c.1, height(c), 13, u8::from(c == ramp))),
        );
        let project = |x: f32, y: f32| {
            let (x, y) = crate::interaction::ground_point(&map, Some(&grid), (x, y));
            (f64::from(x), f64::from(y))
        };
        let mut frame = vec![80u8; 800 * 600 * 4];
        let site = RadSiteView {
            cell: ramp,
            spread_leptons: 0,
            level: 500,
            light_level: 500,
            remaining: 500,
        };
        let view = View {
            size: (800, 600),
            viewport_width: 800,
            cell_half: 30.0,
            map: &map,
            shroud: None,
        };
        draw(
            &mut frame,
            display([0, 255, 0]),
            &[site],
            view,
            project,
            |_, _| true,
        );
        let painted = |x: f64, y: f64| {
            let at = (y.round() as usize * 800 + x.round() as usize) * 4;
            frame[at + 1] != 80
        };
        // Just inside each corner, and as far outside of it.
        let (x, y) = (f32::from(ramp.0), f32::from(ramp.1));
        let middle = project(x + 0.5, y + 0.5);
        assert!(painted(middle.0, middle.1));
        let corners = [(0.02, 0.02), (0.98, 0.02), (0.98, 0.98), (0.02, 0.98)]
            .map(|(dx, dy)| project(x + dx, y + dy));
        let lowest = corners.iter().fold(0.0, |n: f64, c| n.max(c.1));
        let highest = corners.iter().fold(600.0, |n: f64, c| n.min(c.1));
        assert!(
            (lowest - highest - 30.0).abs() > 5.0,
            "a ramp, not a level cell"
        );
        for c in corners {
            let near = |f: f64| {
                (
                    middle.0 + (c.0 - middle.0) * f,
                    middle.1 + (c.1 - middle.1) * f,
                )
            };
            let (inside, outside) = (near(0.8), near(1.25));
            assert!(painted(inside.0, inside.1), "{c:?}");
            assert!(!painted(outside.0, outside.1), "{c:?}");
        }
    }
}
