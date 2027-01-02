use yr_sim::terrain::{Cell, Ground};

/// One level across a straight ramp. Join the same planes at a corner
/// so adjacent cells meet at both ends of the edge (docs/formats/tmp.md).
fn slope(cell: &Cell, [east, south, west, north]: [f32; 4]) -> f32 {
    if cell.ground == Ground::Cliff {
        return 0.;
    }
    match cell.ramp {
        1 => east,
        2 => south,
        3 => west,
        4 => north,
        5 => east.min(south),
        6 => west.min(south),
        7 => west.min(north),
        8 => east.min(north),
        9 => east.max(south),
        10 => west.max(south),
        11 => west.max(north),
        12 => east.max(north),
        _ => 0.,
    }
}

/// Project a world ground point with the terrain lift used by live art.
/// Missing cells and callers without terrain retain the flat projection.
pub fn ground_point(
    map: &yr_render::RenderedMap,
    grid: Option<&yr_sim::TerrainGrid>,
    cell: (f32, f32),
) -> (f32, f32) {
    let (x, y) = map.cell_to_px(cell.0, cell.1);
    let height = ground_height(grid, cell);
    (
        x,
        y - height * yr_render::LEVEL_H as f32 / map.scale.max(1) as f32,
    )
}

/// Vertical lift in map pixels for an airborne altitude in leptons.
pub fn altitude_lift(map: &yr_render::RenderedMap, altitude_leptons: i32) -> f32 {
    yr_render::lift(altitude_leptons.max(0)) / map.scale.max(1) as f32
}

/// Project an airborne world point (terrain lift plus flight altitude).
pub fn air_point(
    map: &yr_render::RenderedMap,
    grid: Option<&yr_sim::TerrainGrid>,
    cell: (f32, f32),
    altitude_leptons: i32,
) -> (f32, f32) {
    let (x, y) = ground_point(map, grid, cell);
    (x, y - altitude_lift(map, altitude_leptons))
}

/// Terrain levels at a subcell position, including the fractional ramp.
pub(crate) fn ground_height(grid: Option<&yr_sim::TerrainGrid>, cell: (f32, f32)) -> f32 {
    u16::try_from(cell.0.floor() as i32)
        .ok()
        .zip(u16::try_from(cell.1.floor() as i32).ok())
        .and_then(|(x, y)| grid.and_then(|g| g.cell(x, y)))
        .map_or(0., |c| {
            let (u, v) = (cell.0.fract(), cell.1.fract());
            surface_height(c, u, v)
        })
}

fn surface_height(cell: &Cell, u: f32, v: f32) -> f32 {
    f32::from(cell.height) + slope(cell, [u, v, 1. - u, 1. - v])
}

fn usable_ground(cell: &Cell) -> bool {
    !matches!(cell.ground, Ground::Absent | Ground::Cliff)
}

fn surfaces_meet(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-3
}

/// Quantisation steps per full ramp face so sloped sprites reuse the cache
/// while keeping flat (0), corner centres (0.5) and full faces (1.0) exact.
const SLOPE_QUANTISE: f64 = 4.0;

/// Map-axis lean in 1/256 radians from the terrain surface under `cell`.
/// Samples half a cell before and behind along each map axis, clamping at any
/// cliff, vertical step or map edge where adjacent surfaces do not meet.
pub fn ground_slope_tilt(grid: Option<&yr_sim::TerrainGrid>, cell: (f32, f32)) -> [i8; 2] {
    let Some(grid) = grid else {
        return [0; 2];
    };
    if !cell.0.is_finite() || !cell.1.is_finite() {
        return [0; 2];
    }
    let (Ok(cx), Ok(cy)) = (
        u16::try_from(cell.0.floor() as i32),
        u16::try_from(cell.1.floor() as i32),
    ) else {
        return [0; 2];
    };
    let Some(here) = grid.cell(cx, cy).filter(|c| usable_ground(c)) else {
        return [0; 2];
    };
    // One lepton from the edge there is still some ground on both sides.
    let inside = |p: f32| p.clamp(1. / 256., 255. / 256.);
    let u = inside(cell.0 - f32::from(cx));
    let v = inside(cell.1 - f32::from(cy));
    let gx = axis_gradient(u, |d| {
        if d < 0.0 {
            cx.checked_sub(1)
                .and_then(|nx| grid.cell(nx, cy))
                .filter(|n| {
                    usable_ground(n)
                        && surfaces_meet(surface_height(here, 0., v), surface_height(n, 1., v))
                })
                .map(|n| surface_height(n, d + 1.0, v))
        } else if d > 1.0 {
            cx.checked_add(1)
                .and_then(|nx| grid.cell(nx, cy))
                .filter(|n| {
                    usable_ground(n)
                        && surfaces_meet(surface_height(here, 1., v), surface_height(n, 0., v))
                })
                .map(|n| surface_height(n, d - 1.0, v))
        } else {
            Some(surface_height(here, d, v))
        }
    });
    let gy = axis_gradient(v, |d| {
        if d < 0.0 {
            cy.checked_sub(1)
                .and_then(|ny| grid.cell(cx, ny))
                .filter(|n| {
                    usable_ground(n)
                        && surfaces_meet(surface_height(here, u, 0.), surface_height(n, u, 1.))
                })
                .map(|n| surface_height(n, u, d + 1.0))
        } else if d > 1.0 {
            cy.checked_add(1)
                .and_then(|ny| grid.cell(cx, ny))
                .filter(|n| {
                    usable_ground(n)
                        && surfaces_meet(surface_height(here, u, 1.), surface_height(n, u, 0.))
                })
                .map(|n| surface_height(n, u, d - 1.0))
        } else {
            Some(surface_height(here, u, d))
        }
    });
    let qx = (gx * SLOPE_QUANTISE).round() / SLOPE_QUANTISE;
    let qy = (gy * SLOPE_QUANTISE).round() / SLOPE_QUANTISE;
    let g = qx.hypot(qy);
    if g == 0.0 {
        return [0; 2];
    }
    let angle = (g * yr_render::slope_rise_per_cell()).atan() * 256.0;
    let clamped = angle.min(crate::effects::particles::MAX_POSE_TILT);
    // Positive tilt pitches +axis down, so rising +axis needs negative tilt.
    [
        (-qx / g * clamped).round() as i8,
        (-qy / g * clamped).round() as i8,
    ]
}

fn axis_gradient(pos: f32, sample: impl Fn(f32) -> Option<f32>) -> f64 {
    // Look half a cell to both sides. Where the ground ends on one side, look
    // no further on the other, or a corner ramp would count too much of a face.
    let mut reach = 0.5_f32;
    if sample(pos - reach).is_none() {
        reach = reach.min(pos);
    }
    if sample(pos + reach).is_none() {
        reach = reach.min(1.0 - pos);
    }
    match (sample(pos - reach), sample(pos + reach)) {
        (Some(low), Some(high)) => f64::from(high - low) / f64::from(2. * reach),
        _ => 0.,
    }
}

/// Invert the same height lift used for live objects. Overlapping ground
/// diamonds pick the frontmost matching cell, as in the draw order.
pub fn cell_at(
    map: &yr_render::RenderedMap,
    grid: Option<&yr_sim::TerrainGrid>,
    pos: (f32, f32),
) -> (f32, f32) {
    let flat = map.px_to_cell(pos.0, pos.1);
    let Some(grid) = grid else {
        return flat;
    };
    for level in (0..=u8::MAX).rev() {
        let base = f32::from(level) * 0.5;
        let (x, y) = (flat.0 + base, flat.1 + base);
        // One level of lift moves both coordinates by half a cell. Test
        // the cells touched by that interval, from front to back.
        let cells = |v: f32| {
            (v.floor() as i32..=(v + 0.5).floor() as i32)
                .rev()
                .filter_map(|v| u16::try_from(v).ok())
        };
        for i in cells(x) {
            for j in cells(y) {
                let Some(c) = grid.cell(i, j).filter(|c| c.height == level) else {
                    continue;
                };
                let (u, v) = (x - f32::from(i), y - f32::from(j));
                // Solve 2d = u+d on a rising face or 2d = 1-u-d
                // on a falling face. The same min/max joins the solutions.
                let d = slope(c, [u, v, (1. - u) / 3., (1. - v) / 3.]);
                if (0.0..1.0).contains(&(u + d)) && (0.0..1.0).contains(&(v + d)) {
                    return (x + d, y + d);
                }
            }
        }
    }
    flat
}
#[cfg(test)]
mod projection_tests {
    use super::*;
    fn canvas(scale: u32) -> yr_render::RenderedMap {
        yr_render::RenderedMap {
            width: 100,
            height: 100,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: -200,
            origin_y: -100,
            scale,
        }
    }
    #[test]
    fn lifted_ground_centres_hit_their_drawn_cell_at_every_supported_scale() {
        for scale in [1, 2, 4] {
            let map = canvas(scale);
            let grid = yr_sim::TerrainGrid::from_tiles(
                0,
                0,
                20,
                20,
                (0..20).flat_map(|y| {
                    (0..20).map(move |x| (x, y, if (x, y) == (8, 9) { 4 } else { 0 }, 13, 0))
                }),
            );
            let (x, mut y) = map.cell_to_px(8.5, 9.5);
            y -= 4.0 * 15.0 / scale as f32;
            assert_eq!(ground_point(&map, Some(&grid), (8.5, 9.5)), (x, y));
            assert_eq!(
                map.px_to_cell(x, y),
                (6.5, 7.5),
                "old flat inverse hits the wrong cell"
            );
            assert_eq!(cell_at(&map, Some(&grid), (x, y)), (8.5, 9.5));
        }
    }
    #[test]
    fn slope_projection_and_picking_agree_including_both_corner_faces() {
        for scale in [1, 2, 4] {
            let map = canvas(scale);
            for ramp in 1..=12 {
                let grid = yr_sim::TerrainGrid::from_tiles(
                    0,
                    0,
                    20,
                    20,
                    [(8, 9, 3, 13, ramp)].into_iter(),
                );
                for i in 0..8 {
                    for j in 0..8 {
                        let at = (8. + i as f32 / 8., 9. + j as f32 / 8.);
                        let pixel = ground_point(&map, Some(&grid), at);
                        assert_eq!(
                            cell_at(&map, Some(&grid), pixel),
                            at,
                            "ramp {ramp} scale {scale}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn crossing_a_ramp_has_no_vertical_step_at_either_end() {
        let map = canvas(1);
        let grid = yr_sim::TerrainGrid::from_tiles(
            0,
            0,
            20,
            20,
            [
                (7, 9, 3, 13, 0),
                (8, 9, 3, 13, 1),
                (9, 9, 4, 13, 0),
                (10, 9, 4, 15, 1),
                (11, 9, 4, 13, 17),
            ]
            .into_iter(),
        );
        for i in 0..=32 {
            let at = (7.5 + i as f32 / 16., 9.5);
            let pixel = ground_point(&map, Some(&grid), at);
            let expected = (3. + (at.0 - 8.).clamp(0., 1.)) * 15.;
            assert_eq!(map.cell_to_px(at.0, at.1).1 - pixel.1, expected);
            assert_eq!(cell_at(&map, Some(&grid), pixel), at);
        }
        for x in [10.5, 11.5] {
            assert_eq!(
                ground_point(&map, Some(&grid), (x, 9.5)).1,
                map.cell_to_px(x, 9.5).1 - 60.
            );
        }
    }

    #[test]
    fn retail_slope_edges_meet_on_traversable_ground() {
        use yr_sim::terrain::Loco;
        let dir = crate::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let mut stats = [(0u32, 0u32); 12];
        let corners = |c: &Cell| {
            [(0., 0.), (1., 0.), (0., 1.), (1., 1.)]
                .map(|(x, y)| f32::from(c.height) + slope(c, [x, y, 1. - x, 1. - y]))
        };
        for name in ["EB1.MMX", "EB2.MMX"] {
            let session = crate::session::load(dir.to_str().unwrap(), name, 42).unwrap();
            let g = session.sim.terrain().unwrap();
            let (a, b) = g.origin();
            for x in a as u16 + 1..a as u16 + g.width() as u16 - 1 {
                for y in b as u16 + 1..b as u16 + g.height() as u16 - 1 {
                    let Some(c) = g.cell(x, y) else { continue };
                    if !(1..=12).contains(&c.ramp) || !g.passable(Loco::Track, x, y) {
                        continue;
                    }
                    let p = corners(c);
                    for (i, j, edge, other) in [
                        (x + 1, y, [1, 3], [0, 2]),
                        (x, y + 1, [2, 3], [0, 1]),
                        (x - 1, y, [0, 2], [1, 3]),
                        (x, y - 1, [0, 1], [2, 3]),
                    ] {
                        let Some(d) = g.cell(i, j) else { continue };
                        if d.ramp > 12 || !g.passable(Loco::Track, i, j) {
                            continue;
                        }
                        let q = corners(d);
                        let (same, total) = &mut stats[usize::from(c.ramp - 1)];
                        *total += 1;
                        *same += u32::from(edge.map(|k| p[k]) == other.map(|k| q[k]));
                    }
                }
            }
        }
        println!("SLOPES matched/checked by type {stats:?}");
        for (same, total) in stats {
            assert!(total > 0 && same * 100 >= 95 * total);
        }
    }

    #[test]
    fn slope_tilt_matches_true_angle_smooth_transitions_corners_and_cliffs() {
        let full = (yr_render::slope_rise_per_cell().atan() * 256.0).round() as i8;
        let corner = ((std::f64::consts::FRAC_1_SQRT_2 * yr_render::slope_rise_per_cell()).atan()
            * 256.0
            * std::f64::consts::FRAC_1_SQRT_2)
            .round() as i8;
        assert_eq!(full, 99);
        assert_eq!(corner, 51);

        // Flat ground and absent grid stay level.
        assert_eq!(ground_slope_tilt(None, (8.5, 9.5)), [0, 0]);
        let flat = yr_sim::TerrainGrid::new(0, 0, 16, 16);
        assert_eq!(ground_slope_tilt(Some(&flat), (8.5, 9.5)), [0, 0]);

        // Straight faces 1..=4 give exact opposite-sign full angles.
        for (ramp, expected) in [
            (1, [-full, 0]),
            (2, [0, -full]),
            (3, [full, 0]),
            (4, [0, full]),
        ] {
            let grid =
                yr_sim::TerrainGrid::from_tiles(0, 0, 16, 16, [(8, 8, 2, 13, ramp)].into_iter());
            assert_eq!(
                ground_slope_tilt(Some(&grid), (8.5, 8.5)),
                expected,
                "ramp {ramp}"
            );
        }

        // Eight corner ramps 5..=12 give their diagonal leans.
        for (ramp, expected) in [
            (5, [-corner, -corner]),
            (6, [corner, -corner]),
            (7, [corner, corner]),
            (8, [-corner, corner]),
            (9, [-corner, -corner]),
            (10, [corner, -corner]),
            (11, [corner, corner]),
            (12, [-corner, corner]),
        ] {
            let grid =
                yr_sim::TerrainGrid::from_tiles(0, 0, 16, 16, [(8, 8, 2, 13, ramp)].into_iter());
            assert_eq!(
                ground_slope_tilt(Some(&grid), (8.5, 8.5)),
                expected,
                "corner ramp {ramp}"
            );
        }

        // Smooth transition across foot and top of a straight ramp.
        let ramp_run = yr_sim::TerrainGrid::from_tiles(
            0,
            0,
            16,
            16,
            [
                (6, 8, 2, 13, 0),
                (7, 8, 2, 13, 0),
                (8, 8, 2, 13, 1),
                (9, 8, 3, 13, 0),
                (10, 8, 3, 13, 0),
            ]
            .into_iter(),
        );
        let foot: Vec<i8> = [7.25, 7.5, 7.75, 8.0, 8.25, 8.5]
            .into_iter()
            .map(|x| ground_slope_tilt(Some(&ramp_run), (x, 8.5))[0])
            .collect();
        assert_eq!(foot[0], 0);
        assert_eq!(foot[1], 0);
        assert_eq!(*foot.last().unwrap(), -full);
        for pair in foot.windows(2) {
            assert!(pair[1] <= pair[0], "foot must rise monotonically: {foot:?}");
        }
        assert!(foot[2] < 0 && foot[2] > foot[3] && foot[3] > foot[4] && foot[4] > foot[5]);

        let top: Vec<i8> = [8.5, 8.75, 9.0, 9.25, 9.5, 9.75]
            .into_iter()
            .map(|x| ground_slope_tilt(Some(&ramp_run), (x, 8.5))[0])
            .collect();
        assert_eq!(top[0], -full);
        assert_eq!(top[4], 0);
        assert_eq!(top[5], 0);
        for pair in top.windows(2) {
            assert!(pair[1] >= pair[0], "top must level monotonically: {top:?}");
        }
        assert_eq!(top[1], foot[4]);
        assert_eq!(top[2], foot[3]);
        assert_eq!(top[3], foot[2]);

        // Cliffs, vertical steps and map edges never tip a unit on flat ground,
        // and a ramp beside a drop-off keeps its own slope without false roll.
        let cliff_grid = yr_sim::TerrainGrid::from_tiles(
            0,
            0,
            8,
            8,
            [
                (0, 0, 2, 13, 0),
                (1, 0, 2, 15, 0), // cliff next to flat cell
                (3, 3, 2, 13, 0),
                (4, 3, 5, 13, 0), // 3-level vertical step next to flat cell
                (3, 5, 2, 13, 1), // ramp 1 with flat drop-off at (3, 6) and step at (4, 5)
                (3, 6, 2, 13, 0),
                (4, 5, 0, 13, 0),
                (5, 1, 2, 13, 0),
                (6, 1, 4, 13, 1), // ramp two levels above the flat cell beside it
                (7, 7, 2, 13, 0), // map corner
            ]
            .into_iter(),
        );
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (0.9, 0.5)), [0, 0]);
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (0.1, 0.1)), [0, 0]);
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (3.9, 3.5)), [0, 0]);
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (5.99, 1.5)), [0, 0]);
        assert_eq!(
            ground_slope_tilt(Some(&cliff_grid), (6.01, 1.5)),
            [-full, 0]
        );
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (7.9, 7.9)), [0, 0]);
        assert_eq!(ground_slope_tilt(Some(&cliff_grid), (3.8, 5.8)), [-full, 0]);
    }

    #[test]
    fn corner_ramp_lean_keeps_the_corner_angle_away_from_the_cell_centre() {
        // A corner ramp rises from one corner of its cell to the opposite one.
        // Its two faces meet on that line, and share the lean along all of it.
        for (ramp, [x, y]) in [
            (5, [-51, -51]),
            (6, [51, -51]),
            (7, [51, 51]),
            (8, [-51, 51]),
            (9, [-51, -51]),
            (10, [51, -51]),
            (11, [51, 51]),
            (12, [-51, 51]),
        ] {
            let alone =
                yr_sim::TerrainGrid::from_tiles(0, 0, 16, 16, [(8, 8, 0, 13, ramp)].into_iter());
            for along in [0., 0.001, 0.003, 0.1, 0.25, 0.5, 0.75, 0.9, 0.99, 0.999] {
                let up = |tilt: i8| 8. + if tilt < 0 { along } else { 0.9999 - along };
                assert_eq!(
                    ground_slope_tilt(Some(&alone), (up(x), up(y))),
                    [x, y],
                    "ramp {ramp} at {along}"
                );
            }
        }
    }
}
