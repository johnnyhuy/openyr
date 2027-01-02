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
    (x, y - height * 15.0 / map.scale.max(1) as f32)
}

/// Vertical lift in map pixels for an airborne altitude in leptons.
/// Uses the same 15 px per 256-lepton level scale as terrain elevation.
pub fn altitude_lift(map: &yr_render::RenderedMap, altitude_leptons: i32) -> f32 {
    if altitude_leptons <= 0 {
        return 0.0;
    }
    altitude_leptons as f32 * 15.0 / 256.0 / map.scale.max(1) as f32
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
            f32::from(c.height) + slope(c, [u, v, 1. - u, 1. - v])
        })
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
}
