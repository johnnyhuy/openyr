//! Bounded world-segment rasterisation for laser, electric bolt and radiation
//! beams and for the lines of mind control.

use crate::effects::Beam;
use yr_render::{beam_hash, BeamStyle, RenderedMap};

const BOLT_SEGMENTS: usize = 8;
const ARC_SEGMENTS: usize = 24;
/// Native pixels per lepton along the horizontal map axis (`HALF_W * sqrt(2) / 256`).
const LEPTONS_TO_NATIVE_PX: f64 = 30.0 * std::f64::consts::SQRT_2 / 256.0;

pub struct View<'a> {
    pub size: (u32, u32),
    pub viewport_width: u32,
    pub map: &'a RenderedMap,
    pub zoom: f32,
    pub house_color: [u8; 3],
}

/// Draw one active beam into the RGBA frame buffer.
/// Line width, glow, fade cadence and bolt weave remain uncalibrated until
/// compared with the original game.
pub fn draw(
    frame: &mut [u8],
    beam: &Beam,
    tick: u64,
    view: View<'_>,
    project: impl Fn(f32, f32) -> (f64, f64),
    cell_visible: impl Fn(i32, i32) -> bool,
) {
    let Some(age) = tick.checked_sub(beam.born) else {
        return;
    };
    if !beam.style.alive(age) {
        return;
    }
    let View {
        size,
        viewport_width,
        map,
        zoom,
        house_color,
    } = view;
    let (width, height) = size;
    if (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        != Some(frame.len())
    {
        return;
    }
    let scale = f64::from(zoom / map.scale.max(1) as f32);
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let w_from = (
        beam.from.0.raw() as f32 / 256.0,
        beam.from.1.raw() as f32 / 256.0,
    );
    let w_to = (
        beam.to.0.raw() as f32 / 256.0,
        beam.to.1.raw() as f32 / 256.0,
    );
    let anchor = beam
        .window_cell
        .map_or(w_from, |(cx, cy)| (f32::from(cx), f32::from(cy)));
    let (ax, ay) = project(anchor.0, anchor.1);
    let a = (
        ax + f64::from(beam.from_offset.0) * scale,
        ay + f64::from(beam.from_offset.1) * scale,
    );
    let (bx, by) = project(w_to.0, w_to.1);
    let b = (
        bx + f64::from(beam.to_offset.0) * scale,
        by + f64::from(beam.to_offset.1) * scale,
    );
    if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
        return;
    }
    let visible_at = |t: f64| {
        let wx = f64::from(w_from.0) + (f64::from(w_to.0) - f64::from(w_from.0)) * t;
        let wy = f64::from(w_from.1) + (f64::from(w_to.1) - f64::from(w_from.1)) * t;
        cell_visible(wx.floor() as i32, wy.floor() as i32)
    };
    let light = |color: [u8; 3]| apply_light(map, color);
    let clip_w = width.min(viewport_width);
    if clip_w == 0 || height == 0 {
        return;
    }
    match beam.style {
        BeamStyle::Laser { duration, .. } => {
            let Some((inner, outer)) = beam.style.laser_colors(house_color, tick, beam.shooter)
            else {
                return;
            };
            let inner = light(fade_rgb(inner, age, duration));
            let outer = light(fade_rgb(outer, age, duration));
            if inner == [0, 0, 0] && outer == [0, 0, 0] {
                return;
            }
            raster_laser(frame, size, clip_w, a, b, scale, inner, outer, &visible_at);
        }
        BeamStyle::ElectricBolt { primary, core, .. } => {
            let primary = light(primary);
            let core = light(core);
            if primary == [0, 0, 0] && core == [0, 0, 0] {
                return;
            }
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy);
            let perp = if len > 1e-6 {
                (-dy / len, dx / len)
            } else {
                (0.0, 0.0)
            };
            let ts: [f64; BOLT_SEGMENTS + 1] =
                std::array::from_fn(|i| i as f64 / BOLT_SEGMENTS as f64);
            let mut pixels = Vec::new();
            let strands = [
                (0u64, primary, 9.0 * scale, (0.75 * scale).clamp(0.75, 12.0)),
                (1u64, primary, 9.0 * scale, (0.75 * scale).clamp(0.75, 12.0)),
                (2u64, core, 4.5 * scale, (0.65 * scale).clamp(0.65, 10.0)),
            ];
            for (strand, color, max_amp, radius) in strands {
                if color == [0, 0, 0] {
                    continue;
                }
                let amp_limit = max_amp.min(len * 0.25);
                let mut pts = [(0.0, 0.0); BOLT_SEGMENTS + 1];
                pts[0] = a;
                pts[BOLT_SEGMENTS] = b;
                for i in 1..BOLT_SEGMENTS {
                    let t = ts[i];
                    let taper = (std::f64::consts::PI * t).sin();
                    let salt = strand * 32 + i as u64;
                    let unit =
                        (beam_hash(tick, beam.shooter, salt) as f64 / u64::MAX as f64) * 2.0 - 1.0;
                    let shift = unit * amp_limit * taper;
                    pts[i] = (a.0 + dx * t + perp.0 * shift, a.1 + dy * t + perp.1 * shift);
                }
                raster_polyline(
                    &mut pixels,
                    size,
                    clip_w,
                    &pts,
                    &ts,
                    radius,
                    color,
                    &visible_at,
                );
            }
            flush_pixels(frame, &mut pixels);
        }
        BeamStyle::RadBeam {
            color,
            duration,
            amplitude,
        } => {
            let color = light(fade_rgb(color, age, duration));
            if color == [0, 0, 0] {
                return;
            }
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.hypot(dy);
            let perp = if len > 1e-6 {
                (-dy / len, dx / len)
            } else {
                (0.0, 0.0)
            };
            let wave_amp = (f64::from(amplitude) * LEPTONS_TO_NATIVE_PX * scale).min(len * 0.45);
            let cycles = (len / (28.0 * scale)).clamp(2.0, 12.0);
            let segments = ((cycles * 12.0).ceil() as usize).clamp(16, 64);
            let phase = age as f64 * 0.6;
            let mut pts = Vec::with_capacity(segments + 1);
            let mut ts = Vec::with_capacity(segments + 1);
            for i in 0..=segments {
                let t = i as f64 / segments as f64;
                let taper = (std::f64::consts::PI * t).sin();
                let wave = (t * cycles * std::f64::consts::TAU + phase).sin() * wave_amp * taper;
                pts.push((a.0 + dx * t + perp.0 * wave, a.1 + dy * t + perp.1 * wave));
                ts.push(t);
            }
            let radius = (0.85 * scale).clamp(0.85, 12.0);
            let mut pixels = Vec::new();
            raster_polyline(
                &mut pixels,
                size,
                clip_w,
                &pts,
                &ts,
                radius,
                color,
                &visible_at,
            );
            flush_pixels(frame, &mut pixels);
        }
        BeamStyle::MindLink => {
            // The height of the arc and its width are presentation choices.
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let rise = dx.hypot(dy) * 0.25;
            let ts: [f64; ARC_SEGMENTS + 1] =
                std::array::from_fn(|i| i as f64 / ARC_SEGMENTS as f64);
            let pts = ts.map(|t| (a.0 + dx * t, a.1 + dy * t - rise * 4.0 * t * (1.0 - t)));
            let mut pixels = Vec::new();
            raster_polyline(
                &mut pixels,
                size,
                clip_w,
                &pts,
                &ts,
                (0.75 * scale).clamp(0.75, 12.0),
                light(house_color),
                &visible_at,
            );
            flush_pixels(frame, &mut pixels);
        }
    }
}

fn fade_rgb(color: [u8; 3], age: u64, duration: u64) -> [u8; 3] {
    let remaining = duration.saturating_sub(age);
    color.map(|c| {
        if c == 0 || remaining == 0 {
            0
        } else {
            ((u64::from(c) * remaining) / duration).max(1) as u8
        }
    })
}

fn apply_light(map: &RenderedMap, color: [u8; 3]) -> [u8; 3] {
    let mut rgba = [color[0], color[1], color[2], 255];
    if let Some(light) = map.lighting.as_deref() {
        light.apply(&mut rgba);
    }
    [rgba[0], rgba[1], rgba[2]]
}

/// The columns of one pixel row that can lie within `radius` of a line. `row`
/// is how far the row's centre is below `a`, and `d` is the line's direction.
/// Without this a long diagonal beam tests every pixel of its bounding box.
/// A spare column on each side absorbs rounding.
fn row_span(
    columns: std::ops::Range<u32>,
    a: (f64, f64),
    d: (f64, f64),
    row: f64,
    radius: f64,
) -> std::ops::Range<u32> {
    if d.1.abs() < 1e-6 {
        return columns;
    }
    let middle = a.0 + row * d.0 / d.1;
    let reach = radius * d.0.hypot(d.1) / d.1.abs() + 1.5;
    let start = (middle - reach).floor().max(f64::from(columns.start)) as u32;
    let end = (middle + reach).ceil().max(0.0) as u32;
    start..end.min(columns.end)
}

#[allow(clippy::too_many_arguments)]
fn raster_laser(
    frame: &mut [u8],
    size: (u32, u32),
    clip_w: u32,
    a: (f64, f64),
    b: (f64, f64),
    scale: f64,
    inner: [u8; 3],
    outer: [u8; 3],
    visible_at: &impl Fn(f64) -> bool,
) {
    let inner_r = (0.75 * scale).clamp(0.75, 12.0);
    let outer_r = (1.75 * scale).clamp(1.75, 24.0);
    let inner_r2 = inner_r * inner_r;
    let outer_r2 = outer_r * outer_r;
    let left = (a.0.min(b.0) - outer_r).floor().max(0.0) as u32;
    let right = ((a.0.max(b.0) + outer_r).ceil().max(0.0) as u32).min(clip_w);
    let top = (a.1.min(b.1) - outer_r).floor().max(0.0) as u32;
    let bottom = ((a.1.max(b.1) + outer_r).ceil().max(0.0) as u32).min(size.1);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    for y in top..bottom {
        let py = f64::from(y) + 0.5 - a.1;
        for x in row_span(left..right, a, (dx, dy), py, outer_r) {
            let px = f64::from(x) + 0.5 - a.0;
            let t = if length2 > 0.0 {
                ((px * dx + py * dy) / length2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d2 = (px - t * dx).powi(2) + (py - t * dy).powi(2);
            if d2 > outer_r2 || !visible_at(t) {
                continue;
            }
            let color = if d2 <= inner_r2 { inner } else { outer };
            if color == [0, 0, 0] {
                continue;
            }
            let at = (y as usize * size.0 as usize + x as usize) * 4;
            for (channel, value) in color.into_iter().enumerate() {
                frame[at + channel] = frame[at + channel].saturating_add(value);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn raster_polyline(
    out: &mut Vec<(usize, [u8; 3])>,
    size: (u32, u32),
    clip_w: u32,
    pts: &[(f64, f64)],
    ts: &[f64],
    radius: f64,
    color: [u8; 3],
    visible_at: &impl Fn(f64) -> bool,
) {
    let r2 = radius * radius;
    for i in 0..pts.len().saturating_sub(1) {
        let (a, b) = (pts[i], pts[i + 1]);
        let (t0, t1) = (ts[i], ts[i + 1]);
        let left = (a.0.min(b.0) - radius).floor().max(0.0) as u32;
        let right = ((a.0.max(b.0) + radius).ceil().max(0.0) as u32).min(clip_w);
        let top = (a.1.min(b.1) - radius).floor().max(0.0) as u32;
        let bottom = ((a.1.max(b.1) + radius).ceil().max(0.0) as u32).min(size.1);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length2 = dx * dx + dy * dy;
        for y in top..bottom {
            let py = f64::from(y) + 0.5 - a.1;
            for x in row_span(left..right, a, (dx, dy), py, radius) {
                let px = f64::from(x) + 0.5 - a.0;
                let u = if length2 > 0.0 {
                    ((px * dx + py * dy) / length2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if (px - u * dx).powi(2) + (py - u * dy).powi(2) > r2 {
                    continue;
                }
                let t = t0 + u * (t1 - t0);
                if !visible_at(t) {
                    continue;
                }
                let at = (y as usize * size.0 as usize + x as usize) * 4;
                out.push((at, color));
            }
        }
    }
}

/// Merge overlapping sub-segments and strands inside one beam by channel max,
/// then add the beam once onto the frame buffer so joints do not double-brighten.
fn flush_pixels(frame: &mut [u8], pixels: &mut [(usize, [u8; 3])]) {
    if pixels.is_empty() {
        return;
    }
    pixels.sort_unstable_by_key(|&(at, _)| at);
    let mut current_at = pixels[0].0;
    let mut current = pixels[0].1;
    for &(at, color) in &pixels[1..] {
        if at == current_at {
            for c in 0..3 {
                current[c] = current[c].max(color[c]);
            }
        } else {
            for (c, value) in current.into_iter().enumerate() {
                frame[current_at + c] = frame[current_at + c].saturating_add(value);
            }
            current_at = at;
            current = color;
        }
    }
    for (c, value) in current.into_iter().enumerate() {
        frame[current_at + c] = frame[current_at + c].saturating_add(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_render::LaserColor;
    use yr_sim::Fix;

    fn blank_map() -> RenderedMap {
        RenderedMap {
            width: 128,
            height: 64,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: 0,
            origin_y: 0,
            scale: 1,
        }
    }

    fn test_beam(style: BeamStyle) -> Beam {
        Beam {
            shooter: 7,
            owner: 0,
            from: (Fix::from_int(1), Fix::from_int(2)),
            window_cell: None,
            from_offset: (0.0, 0.0),
            to: (Fix::from_int(9), Fix::from_int(2)),
            to_offset: (0.0, 0.0),
            from_foundation: None,
            to_foundation: None,
            born: 10,
            style,
        }
    }

    fn project(x: f32, y: f32) -> (f64, f64) {
        (f64::from(x) * 10.0 + 0.5, f64::from(y) * 10.0 + 0.5)
    }

    fn lit_pixels(frame: &[u8]) -> usize {
        frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 0 || px[1] > 0 || px[2] > 0)
            .count()
    }

    #[test]
    fn row_spans_keep_every_pixel_near_the_line_and_skip_the_rest() {
        let a = (40.3, 30.7);
        let (mut kept, mut near) = (0, 0);
        for step in 0..360 {
            let angle = f64::from(step).to_radians();
            for (length, radius) in [(0.0, 1.75), (0.4, 0.75), (37.0, 1.75), (90.0, 6.0)] {
                let d = (length * angle.cos(), length * angle.sin());
                for y in 0..60u32 {
                    let row = f64::from(y) + 0.5 - a.1;
                    let span = row_span(0..80, a, d, row, radius);
                    kept += span.len();
                    for x in 0..80u32 {
                        let px = f64::from(x) + 0.5 - a.0;
                        let t = if length > 0.0 {
                            ((px * d.0 + row * d.1) / (length * length)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        if (px - t * d.0).hypot(row - t * d.1) <= radius {
                            near += 1;
                            assert!(span.contains(&x), "angle {step} length {length} {x},{y}");
                        }
                    }
                }
            }
        }
        assert!(near > 0 && kept < 360 * 4 * 60 * 80 / 2, "{near} {kept}");
    }

    #[test]
    fn laser_draws_endpoints_colour_lifetime_and_respects_sight_and_sidebar() {
        let map = blank_map();
        let beam = test_beam(BeamStyle::Laser {
            duration: 10,
            color: LaserColor::House,
            outer_spread: [0, 0, 0],
        });
        let view = View {
            size: (120, 40),
            viewport_width: 100,
            map: &map,
            zoom: 1.0,
            house_color: [40, 120, 240],
        };
        let mut first = vec![0u8; 120 * 40 * 4];
        draw(&mut first, &beam, 10, view, project, |_, _| true);
        let at = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
            let i = (y * 120 + x) * 4;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        // Both endpoints are lit in the house colour and alpha stays untouched.
        assert_eq!(at(&first, 10, 20), [40, 120, 240, 0]);
        assert_eq!(at(&first, 50, 20), [40, 120, 240, 0]);
        assert_eq!(at(&first, 90, 20), [40, 120, 240, 0]);
        // Outer halo flanks the core in half house colour.
        assert_eq!(at(&first, 50, 19), [20, 60, 120, 0]);
        // Sidebar strip remains untouched.
        assert!((100..120).all(|x| at(&first, x, 20) == [0; 4]));

        // Last frame (age 9) is still visible; age 10 is gone.
        let mut last = vec![0u8; 120 * 40 * 4];
        draw(
            &mut last,
            &beam,
            19,
            View {
                size: (120, 40),
                viewport_width: 100,
                map: &map,
                zoom: 1.0,
                house_color: [40, 120, 240],
            },
            project,
            |_, _| true,
        );
        assert!(lit_pixels(&last) > 0);
        assert!(at(&last, 50, 20)[2] < at(&first, 50, 20)[2]);

        let mut expired = vec![0u8; 120 * 40 * 4];
        draw(
            &mut expired,
            &beam,
            20,
            View {
                size: (120, 40),
                viewport_width: 100,
                map: &map,
                zoom: 1.0,
                house_color: [40, 120, 240],
            },
            project,
            |_, _| true,
        );
        assert_eq!(lit_pixels(&expired), 0);

        // Sight hides the shooter side (x < 5) while showing the target side (x >= 5).
        let mut partial = vec![0u8; 120 * 40 * 4];
        draw(
            &mut partial,
            &beam,
            10,
            View {
                size: (120, 40),
                viewport_width: 100,
                map: &map,
                zoom: 1.0,
                house_color: [40, 120, 240],
            },
            project,
            |cx, _| cx >= 5,
        );
        assert_eq!(at(&partial, 10, 20), [0; 4]);
        assert_eq!(at(&partial, 35, 20), [0; 4]);
        assert_eq!(at(&partial, 60, 20), [40, 120, 240, 0]);
        assert_eq!(at(&partial, 90, 20), [40, 120, 240, 0]);
    }

    #[test]
    fn electric_bolt_uses_palette_colours_and_changes_shape_between_frames() {
        let map = blank_map();
        let beam = test_beam(BeamStyle::ElectricBolt {
            primary: [81, 81, 255],
            core: [255, 255, 255],
            duration: 15,
        });
        let render = |tick| {
            let mut buf = vec![0u8; 120 * 40 * 4];
            draw(
                &mut buf,
                &beam,
                tick,
                View {
                    size: (120, 40),
                    viewport_width: 120,
                    map: &map,
                    zoom: 1.0,
                    house_color: [0; 3],
                },
                project,
                |_, _| true,
            );
            buf
        };
        let f0 = render(10);
        let f0_again = render(10);
        let f1 = render(11);
        let f_last = render(24);
        let f_dead = render(25);
        assert_eq!(f0, f0_again, "same tick must draw the exact same bolt");
        assert_ne!(f0, f1, "bolt shape must change between consecutive frames");
        assert!(lit_pixels(&f_last) > 0);
        assert_eq!(lit_pixels(&f_dead), 0);
        let has_primary = f0
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [81, 81, 255]);
        let has_core = f0
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [255, 255, 255]);
        assert!(
            has_primary && has_core,
            "bolt must draw both palette entries"
        );
    }

    #[test]
    fn rad_beam_draws_a_sine_wave_for_fifteen_frames() {
        let map = blank_map();
        let beam = test_beam(BeamStyle::RadBeam {
            color: [0, 255, 0],
            duration: 15,
            amplitude: 40,
        });
        let render = |tick| {
            let mut buf = vec![0u8; 120 * 40 * 4];
            draw(
                &mut buf,
                &beam,
                tick,
                View {
                    size: (120, 40),
                    viewport_width: 120,
                    map: &map,
                    zoom: 1.0,
                    house_color: [0; 3],
                },
                project,
                |_, _| true,
            );
            buf
        };
        let f0 = render(10);
        let f_last = render(24);
        let f_dead = render(25);
        assert!(lit_pixels(&f0) > 0);
        assert!(lit_pixels(&f_last) > 0);
        assert_eq!(lit_pixels(&f_dead), 0);
        // A sine wave must step off the straight centreline y = 20 in both directions.
        let mut above = false;
        let mut below = false;
        for y in 0..40 {
            for x in 15..85 {
                let i = (y * 120 + x) * 4;
                if f0[i + 1] > 0 && f0[i] == 0 && f0[i + 2] == 0 {
                    if y <= 17 {
                        above = true;
                    }
                    if y >= 23 {
                        below = true;
                    }
                }
            }
        }
        assert!(
            above && below,
            "rad beam must wave above and below the centreline"
        );
    }

    #[test]
    fn ignores_non_finite_projection_and_zero_zoom() {
        let map = blank_map();
        let beam = test_beam(BeamStyle::Laser {
            duration: 10,
            color: LaserColor::Fixed {
                inner: [255, 0, 0],
                outer: [0, 0, 0],
            },
            outer_spread: [0, 0, 0],
        });
        let mut frame = vec![7u8; 40 * 40 * 4];
        let before = frame.clone();
        draw(
            &mut frame,
            &beam,
            10,
            View {
                size: (40, 40),
                viewport_width: 40,
                map: &map,
                zoom: 0.0,
                house_color: [0; 3],
            },
            project,
            |_, _| true,
        );
        draw(
            &mut frame,
            &beam,
            10,
            View {
                size: (40, 40),
                viewport_width: 40,
                map: &map,
                zoom: 1.0,
                house_color: [0; 3],
            },
            |_, _| (f64::NAN, 0.0),
            |_, _| true,
        );
        assert_eq!(frame, before);
    }
}
