use super::*;
use yr_formats::vxl::{Voxel, VxlLimb};

fn unit_palette() -> Palette {
    let mut palette = Palette::parse(&[0; 768]).unwrap();
    for (shade, entry) in (0..16).rev().zip(&mut palette.entries[16..32]) {
        *entry = (3 + 4 * shade, 0, 0);
    }
    palette
}

fn block(name: &str, size: [u8; 3], origin: [f32; 3]) -> VxlLimb {
    let mut voxels = Vec::new();
    for z in 0..size[2] {
        for y in 0..size[1] {
            for x in 0..size[0] {
                voxels.push(Voxel {
                    x,
                    y,
                    z,
                    color: if y % 4 < 2 { 16 + (x % 16) } else { 42 },
                    normal: 0,
                });
            }
        }
    }
    VxlLimb {
        name: name.into(),
        scale: 1.,
        transform: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
        min_bounds: origin,
        max_bounds: std::array::from_fn(|i| origin[i] + f32::from(size[i])),
        size,
        normals_mode: 4,
        voxels,
    }
}
fn model() -> VoxelModel {
    VoxelModel {
        parts: vec![Part::new(
            VxlFile {
                palette: [0; 768],
                remap: (16, 31),
                limbs: vec![
                    block("body", [36, 20, 8], [-18., -10., 0.]),
                    block("turret", [12, 12, 8], [-6., -6., 8.]),
                    block("barrel", [20, 2, 2], [0., -1., 12.]),
                ],
            },
            None,
        )],
    }
}
#[test]
fn unit_appearance_projection_has_subpixel_coverage_and_stable_anchors() {
    let model = model();
    let mut pal = unit_palette();
    pal.entries[42] = (42, 44, 46);
    let mut atlas = vec![0; 640 * 288 * 4];
    for p in atlas.as_chunks_mut::<4>().0 {
        p.copy_from_slice(&[35, 42, 35, 255]);
    }
    let mut partial = 0;
    let mut views = Vec::new();
    for (row, house) in [[240, 220, 60], [240, 60, 60], [60, 120, 240]]
        .into_iter()
        .enumerate()
    {
        for facing in 0..8 {
            let s = sprite(&model, facing * 32, &pal, house).unwrap();
            partial += s
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0 && p[3] < 255)
                .count();
            assert!(s
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] != crate::sprites::SHADOW_ALPHA));
            assert!(s.w <= 512 && s.h <= 512);
            let (x, y) = (40 + facing as usize * 80, 60 + row * 96);
            draw_voxel(
                &mut atlas,
                640,
                288,
                x as i32,
                y as i32,
                &model,
                facing * 32,
                VoxelPaint::plain(&pal, Some(house), VoxelStyle::Filtered),
                |_, _, _| {},
            );
            let mut local = vec![0; s.rgba.len()];
            draw_voxel(
                &mut local,
                s.w as usize,
                s.h as usize,
                s.ax,
                s.ay,
                &model,
                facing * 32,
                VoxelPaint::plain(&pal, Some(house), VoxelStyle::Filtered),
                |_, _, _| {},
            );
            assert_eq!(s.rgba, local, "map/live samples must use identical anchors");
            views.push(format!(
                r#"{{"facing":{},"house":{:?},"size":[{},{}],"anchor":[{},{}]}}"#,
                facing * 32,
                house,
                s.w,
                s.h,
                s.ax,
                s.ay
            ));
        }
    }
    if let Some(dir) = std::env::var_os("OPENYR_UNIT_APPEARANCE_PROOF") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("unit-atlas.png"),
            crate::png::encode_rgba(640, 288, &atlas),
        )
        .unwrap();
        std::fs::write(dir.join("unit-atlas.json"),format!(r#"{{"authored_model":true,"retail_data":false,"partial_body_pixels":{},"views":[{}]}}"#,partial,views.join(","))).unwrap();
    }
    assert!(partial > 0, "voxel edges must retain subpixel coverage");
    println!("24 authored model views preserve model anchors and map/live agreement, with {partial} subpixel body pixels and no false shadow markers.");
}

#[test]
fn unit_appearance_house_ramp_follows_the_palette_from_bright_to_dark() {
    let pal = unit_palette();
    for base in [
        [255, 255, 0],
        [240, 60, 60],
        [60, 120, 240],
        [0, 0, 0],
        [9, 17, 31],
    ] {
        let mut previous = base;
        for index in 16..=31 {
            let c = crate::remap_rgba(&pal, index, Some(base));
            for i in 0..3 {
                assert!(c[i] <= previous[i]);
                previous[i] = c[i];
            }
            assert_eq!(c[3], 255);
        }
        assert_eq!(crate::remap_rgba(&pal, 16, Some(base))[..3], base);
    }
    for index in [0, 1, 15, 32, 42, 255] {
        assert_eq!(
            crate::remap_rgba(&pal, index, Some([255, 0, 0])),
            pal.rgba(index)
        );
    }
}

#[test]
fn unit_appearance_border_coverage_is_partial_and_preserves_the_ground_origin() {
    let model = VoxelModel {
        parts: vec![Part::new(
            VxlFile {
                palette: [0; 768],
                remap: (16, 31),
                limbs: vec![block("point", [1; 3], [-0.5; 3])],
            },
            None,
        )],
    };
    let pal = unit_palette();
    for facing in (0..256).step_by(32) {
        let s = sprite(&model, facing, &pal, [240, 60, 60]).unwrap();
        assert_eq!((s.w, s.h, s.ax, s.ay), (4, 4, 1, 1));
        assert!(
            s.rgba[3] > 0 && s.rgba[3] < 255,
            "fractional corner coverage is retained"
        );
        for y in 0..s.h {
            for x in 0..s.w {
                let alpha = s.rgba[((y * s.w + x) * 4 + 3) as usize];
                if x == 0 || y == 0 || x + 1 == s.w || y + 1 == s.h {
                    assert!(alpha < 255);
                }
            }
        }
        let mut at_origin = vec![0; 8 * 8 * 4];
        draw_voxel(
            &mut at_origin,
            8,
            8,
            4,
            4,
            &model,
            facing,
            VoxelPaint::plain(&pal, Some([240, 60, 60]), VoxelStyle::Filtered),
            |_, _, _| {},
        );
        for y in 0..s.h {
            for x in 0..s.w {
                let src = ((y * s.w + x) * 4) as usize;
                let dst = (((y + 3) * 8 + x + 3) * 4) as usize;
                assert_eq!(&s.rgba[src..src + 4], &at_origin[dst..dst + 4]);
            }
        }
    }
}

#[test]
fn vehicle_edge_keeps_one_front_surface_and_clips_after_sampling() {
    let mut palette = unit_palette();
    palette.entries[42] = (30, 40, 50);
    palette.entries[43] = (5, 7, 9);
    let ground = [77, 122, 95, 255];
    let mut pixels = [ground; 6];
    let mut emitted = Vec::new();
    raster(
        pixels.as_flattened_mut(),
        3,
        2,
        0,
        0,
        Projected::fixed(vec![
            ([0.625, 0.625, 2.], 42, 255),
            ([1., 1., 0.], 43, 255),
            ([0.624, -0.375, 0.], 43, 255),
            ([-0.376, 1., 0.], 43, 255),
            ([2.625, 1., 0.], 43, 255),
            ([2., 1.625, 0.], 43, 255),
        ]),
        VoxelPaint::plain(&palette, None, VoxelStyle::Vehicle { shadow: None }),
        |x, y, rgba| emitted.push((x, y, rgba)),
    );
    let (edge, front) = (palette.rgba(43), palette.rgba(42));
    assert_eq!(emitted, [(0, 0, edge), (1, 1, front)]);
    assert_eq!(pixels, [edge, ground, ground, ground, front, ground]);
}

#[test]
fn vehicle_turn_matches_stable_depth_order_for_pixels_and_picks() {
    let model = VoxelModel {
        parts: vec![Part::new(
            VxlFile {
                palette: [0; 768],
                remap: (16, 31),
                limbs: vec![block("body", [11, 5, 4], [-4., -2., 0.])],
            },
            None,
        )],
    };
    let mut palette = unit_palette();
    palette.entries[42] = (5, 40, 50);
    let style = VoxelStyle::Vehicle { shadow: None };
    let paint = || VoxelPaint::plain(&palette, None, style);
    let ground = [77, 122, 95, 255];
    // Keep the anchor near the left edge so the turning body crosses the clip.
    let (w, h, cx, cy) = (16, 16, 3, 9);
    for heading in 0..=255 {
        let mut pose = projected_points(
            &model,
            unit_rotation(heading),
            &[],
            None,
            style,
            [0; 2],
            None,
        );
        // Separate columns outside the body exercise exact ties, signed zero
        // and adjacent negative depths in the same draw.
        pose.points.extend([
            ([8., 0., -1.], 16, 255),
            ([8., 0., -1.], 42, 255),
            ([9., 0., 0.], 16, 255),
            ([9., 0., -0.], 42, 255),
            ([10., 0., -1.], 16, 255),
            ([10., 0., (-1_f32).next_down()], 42, 255),
        ]);

        // Independent painter's algorithm. Draw every sample from back to front.
        let mut ordered = pose.points.clone();
        ordered.sort_by(|a, b| a.0[2].total_cmp(&b.0[2]));
        let mut expected = vec![ground; w * h];
        let ink = paint();
        for ([x, y, _], colour, brightness) in ordered {
            let x = (f64::from(x) + pose.phase[0]).floor() as i32 + cx;
            let y = (f64::from(y) + pose.phase[1]).floor() as i32 + cy;
            if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                expected[y as usize * w + x as usize] = ink.colour(colour, brightness);
            }
        }
        let mut actual = vec![ground; w * h];
        let mut emitted = Vec::new();
        raster(
            actual.as_flattened_mut(),
            w,
            h,
            cx,
            cy,
            pose,
            paint(),
            |x, y, p| emitted.push((x, y, p)),
        );
        let mut picks = emitted.into_iter();
        for (i, pixel) in expected.into_iter().enumerate() {
            let (x, y) = (i % w, i / w);
            assert_eq!(actual[i], pixel, "heading {heading}, pixel ({x}, {y})");
            if pixel != ground {
                assert_eq!(picks.next(), Some((x, y, pixel)), "heading {heading}");
            }
        }
        assert_eq!(picks.next(), None, "extra pick at heading {heading}");
    }
}

#[test]
fn vehicle_shadow_tracks_one_animated_limb_and_keeps_screen_light_direction() {
    let mut model = model();
    let mut point = block("lift", [1; 3], [-0.5, -0.5, 11.5]);
    let rest = point.transform;
    let mut shifted = rest;
    shifted[0][3] = 8.;
    let body = &mut model.parts[0];
    body.hva = Some(yr_formats::HvaFile {
        name: String::new(),
        limbs: vec![point.name.clone()],
        frames: vec![vec![rest], vec![shifted]],
    });
    body.vxl.limbs.push(point.clone());
    let trace = |m: &VoxelModel, facing, frame| {
        m.shadow_pixels(facing, &[frame], Some(3), [0; 2])
            .collect::<Vec<_>>()
    };
    for facing in [0, 64, 128, 192] {
        assert_eq!(trace(&model, facing, 0), [[4, 0]]);
    }
    assert_eq!(trace(&model, unit_rotation(32), 1), [[12, 0]]);
    assert_eq!(trace(&model, unit_rotation(160), 1), [[-4, 0]]);
    point.voxels[0].color = 0;
    model.parts[0].vxl.limbs[3] = point;
    assert!(trace(&model, 0, 0).is_empty());
}

#[test]
fn vehicle_shadow_expands_the_canvas_without_shifting_or_recolouring_the_body() {
    let mut model = model();
    for limb in &mut model.parts[0].vxl.limbs {
        limb.transform[2][3] = 4.;
    }
    let mut pal = unit_palette();
    pal.entries[42] = (42, 44, 46);
    let proof = std::env::var_os("OPENYR_VEHICLE_SHADOW_PROOF").map(std::path::PathBuf::from);
    let mut expanded = false;
    for heading in (0..=255).step_by(32) {
        let facing = unit_rotation(heading);
        let mut body = Vec::new();
        let mut bounds = (0, 0);
        for limb in [None, Some(0)] {
            let s = animated_sprite(
                &model,
                facing,
                &[],
                VoxelPaint::plain(
                    &pal,
                    Some([30, 185, 240]),
                    VoxelStyle::Vehicle { shadow: limb },
                ),
            )
            .unwrap();
            let mut canvas = vec![[0; 4]; 64 * 64];
            for (i, &pixel) in s.rgba.as_chunks::<4>().0.iter().enumerate() {
                let x = 32 - s.ax + (i as u32 % s.w) as i32;
                let y = 38 - s.ay + (i as u32 / s.w) as i32;
                canvas[(y * 64 + x) as usize] = pixel;
            }
            let label = if limb.is_some() { "shadow" } else { "body" };
            if let Some(dir) = &proof {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join(format!("{heading}-{label}.png")),
                    crate::png::encode_rgba(64, 64, canvas.as_flattened()),
                )
                .unwrap();
            }
            if limb.is_none() {
                body = canvas;
                bounds = (s.w, s.h);
                continue;
            }
            expanded |= s.w > bounds.0 || s.h > bounds.1;
            let mut count = 0;
            for (i, p) in canvas.into_iter().enumerate() {
                if p[3] == crate::sprites::SHADOW_ALPHA {
                    assert_eq!(body[i], [0; 4]);
                    assert_eq!(&p[..3], &[0; 3]);
                    count += 1;
                } else {
                    assert_eq!(p, body[i], "heading {heading} at {i}");
                }
            }
            assert!(count > 0);
        }
    }
    assert!(expanded);
}

#[test]
fn vehicle_surface_grid_stays_bounded_through_turns_and_invalid_poses() {
    let body = block("body", [7, 5, 3], [-2., -2., 0.]);
    let mut pose = body.transform;
    let phase = |facing, m: &Transform| Projection::new(facing).vehicle_phase(facing, &body, m);
    let mut last = phase(255, &pose).unwrap();
    for facing in 0..256 {
        let next = phase(facing, &pose).unwrap();
        assert_eq!(Some(next), phase(facing + 256, &pose));
        for (a, b) in last.into_iter().zip(next) {
            assert!((0.0..=0.75).contains(&b));
            assert!((a - b).abs() <= 0.5 / 32. + 1e-10);
        }
        last = next;
    }
    assert_eq!(phase(0, &pose), phase(256, &pose));
    assert_eq!(sample_correction(0.5), 0.);
    assert_eq!(sample_correction(-0.5), 0.);
    pose[0][3] = f32::INFINITY;
    assert!(phase(0, &pose).is_none());
    let mut bad = body;
    bad.max_bounds[0] = bad.min_bounds[0];
    assert!(Projection::new(0)
        .vehicle_phase(0, &bad, &bad.transform)
        .is_none());
}

#[test]
fn vehicle_surface_depth_and_ties_use_one_grid_for_a_rotated_attachment() {
    let part = |mut limb: VxlLimb, colour| {
        for v in &mut limb.voxels {
            v.color = colour;
        }
        Part::new(
            VxlFile {
                palette: [0; 768],
                remap: (16, 31),
                limbs: vec![limb],
            },
            None,
        )
    };
    let base = part(block("base", [9, 1, 5], [-4.5, -0.5, -2.5]), 42);
    let mut top = part(block("panel", [1, 5, 3], [-0.5, -2.5, -1.5]), 43);
    // At this facing a quarter turn aligns the panel with the base.
    // Move only along the camera ray. The centre pixel is shared.
    let rotate = |d: f32| {
        [
            [0., -1., 0., 0.],
            [1., 0., 0., 3_f32.sqrt() * d],
            [0., 0., 1., d],
        ]
    };
    top.hva = Some(yr_formats::HvaFile {
        name: String::new(),
        limbs: vec!["panel".into()],
        frames: [-0.125, 0., 0.125].map(|d| vec![rotate(d)]).to_vec(),
    });
    let model = VoxelModel {
        parts: vec![base, top],
    };
    let mut pal = unit_palette();
    pal.entries[42] = (22, 38, 54);
    pal.entries[43] = (60, 39, 8);
    let mut bytes = vec![0; 784 + 32 * 256];
    bytes[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    for row in bytes[784..].as_chunks_mut::<256>().0 {
        row[42] = 42;
        row[43] = 43;
    }
    let table = VoxelLightTable::parse(&bytes).unwrap();
    let style = VoxelStyle::Vehicle { shadow: None };
    let paint = || {
        VoxelPaint::plain(&pal, None, style).with_lighting(Some(table), None, &Default::default())
    };
    let mut mask = None;
    for frame in 0..3 {
        let frames = [0, frame];
        let geometry = projected_points(&model, 192, &frames, Some(table), style, [0; 2], None);
        assert_eq!(geometry.phase, [0.4375, 0.25]);
        let mut canvas = [[0u8; 4]; 13 * 9];
        raster(
            canvas.as_flattened_mut(),
            13,
            9,
            6,
            4,
            geometry,
            paint(),
            |_, _, _| {},
        );
        let centre = canvas[4 * 13 + 6];
        assert_eq!(centre, pal.rgba(if frame == 0 { 42 } else { 43 }));
        let coverage = canvas.map(|p| p[3]);
        assert_eq!(mask.get_or_insert(coverage), &coverage);
        let sprite = animated_sprite(&model, 192, &frames, paint()).unwrap();
        let mut rendered = [[0u8; 4]; 13 * 9];
        for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
            if p[3] != 0 {
                let x = 6 - sprite.ax + (i % sprite.w as usize) as i32;
                let y = 4 - sprite.ay + (i / sprite.w as usize) as i32;
                rendered[(13 * y + x) as usize] = *p;
            }
        }
        assert_eq!(canvas, rendered);
        if let Some(dir) = std::env::var_os("OPENYR_SURFACE_PROOF").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("depth-{frame}.png")),
                crate::png::encode_rgba(13, 9, canvas.as_flattened()),
            )
            .unwrap();
        }
    }
}

#[test]
fn aimed_top_and_barrel_share_the_impact_axis_and_keep_the_chassis_anchor() {
    let model = VoxelModel {
        parts: model()
            .parts
            .remove(0)
            .vxl
            .limbs
            .into_iter()
            .map(|limb| {
                Part::new(
                    VxlFile {
                        palette: [0; 768],
                        remap: (16, 31),
                        limbs: vec![limb],
                    },
                    None,
                )
            })
            .collect(),
    };
    let count = model.parts[0].vxl.limbs[0].voxels.len();
    let project = |facing, turret, tilt| {
        projected_points(
            &model,
            facing,
            &[],
            None,
            VoxelStyle::Vehicle { shadow: Some(0) },
            tilt,
            turret,
        )
    };
    for tilt in [[0, 0], [27, -12], [-31, 8]] {
        let forward = project(0, None, tilt);
        for aim in [32, 64, 112, 128, 192, 255] {
            let turned = project(aim, None, tilt);
            let aimed = project(0, Some(aim), tilt);
            assert_eq!(aimed.phase, forward.phase);
            assert_eq!(aimed.points[..count], forward.points[..count]);
            assert_eq!(aimed.points[count..], turned.points[count..]);
            assert_ne!(aimed.points[count..], forward.points[count..]);
        }
    }
}

#[test]
fn sloped_asymmetric_hull_lifts_front_uphill_and_tracks_lie_along_slope_for_all_twelve_ramps() {
    // Asymmetric hull: front at +16 (color 10), rear at -16 (color 20),
    // port/starboard tracks at y = -8 / +8 (colors 30 / 40), plus a bottom
    // track rail along z = 0 (color 50).
    let mut hull = block("body", [1; 3], [15.5, -0.5, 0.]);
    hull.min_bounds = [-16.5, -8.5, 0.];
    hull.max_bounds = [16.5, 8.5, 1.];
    hull.size = [33, 17, 1];
    hull.voxels = vec![
        Voxel {
            x: 32,
            y: 8,
            z: 0,
            color: 10,
            normal: 0,
        },
        Voxel {
            x: 0,
            y: 8,
            z: 0,
            color: 20,
            normal: 0,
        },
        Voxel {
            x: 16,
            y: 0,
            z: 0,
            color: 30,
            normal: 0,
        },
        Voxel {
            x: 16,
            y: 16,
            z: 0,
            color: 40,
            normal: 0,
        },
    ];
    for x in 1..32 {
        hull.voxels.push(Voxel {
            x,
            y: 8,
            z: 0,
            color: 50,
            normal: 0,
        });
    }
    let barrel = block("barrel", [1; 3], [13.5, -0.5, 11.5]);
    let model = VoxelModel {
        parts: vec![
            Part::new(
                VxlFile {
                    palette: [0; 768],
                    remap: (16, 31),
                    limbs: vec![hull],
                },
                None,
            ),
            Part::new(
                VxlFile {
                    palette: [0; 768],
                    remap: (16, 31),
                    limbs: vec![barrel],
                },
                None,
            ),
        ],
    };

    let rise = slope_rise_per_cell();
    let tilt_for = |gx: f64, gy: f64| -> [i8; 2] {
        let g = gx.hypot(gy);
        let angle = (g * rise).atan() * 256.;
        [
            (-gx / g * angle).round() as i8,
            (-gy / g * angle).round() as i8,
        ]
    };
    let point_of = |facing: u8, tilt: [i8; 2], color: u8| -> [f32; 3] {
        let pts = projected_points(
            &model,
            unit_rotation(facing),
            &[],
            None,
            VoxelStyle::Vehicle { shadow: Some(0) },
            tilt,
            None,
        );
        pts.points
            .into_iter()
            .find(|(_, c, _)| *c == color)
            .unwrap()
            .0
    };
    // Exact screen Y of the ground plane at map offset (dx_cells, dy_cells)
    // relative to the cell center: flat screen y is (dx+dy)*15, lifted by -(gx*dx+gy*dy)*15.
    let ground_screen_y = |sx: f32, sy_flat: f32, gx: f64, gy: f64| -> f32 {
        let a = f64::from(sx) / f64::from(crate::HALF_W);
        let b = f64::from(sy_flat) / f64::from(crate::HALF_H);
        let (dx, dy) = ((a + b) * 0.5, (b - a) * 0.5);
        (f64::from(sy_flat) - (gx * dx + gy * dy) * f64::from(crate::LEVEL_H)) as f32
    };

    // Ramps 1..=4 (four faces) and 5..=12 (eight corners):
    // (ramp, gx, gy, heading_up)
    let ramps: [(u8, f64, f64, u8); 12] = [
        (1, 1., 0., 64),
        (2, 0., 1., 128),
        (3, -1., 0., 192),
        (4, 0., -1., 0),
        (5, 0.5, 0.5, 96),
        (6, -0.5, 0.5, 160),
        (7, -0.5, -0.5, 224),
        (8, 0.5, -0.5, 32),
        (9, 0.5, 0.5, 96),
        (10, -0.5, 0.5, 160),
        (11, -0.5, -0.5, 224),
        (12, 0.5, -0.5, 32),
    ];
    for (ramp, gx, gy, up) in ramps {
        let tilt = tilt_for(gx, gy);
        let down = up.wrapping_add(128);
        let across_cw = up.wrapping_add(64);
        let across_ccw = up.wrapping_sub(64);

        // Driving up lifts the front (smaller screen Y) and drops the back.
        let front_up = point_of(up, tilt, 10);
        let front_flat = point_of(up, [0; 2], 10);
        let back_up = point_of(up, tilt, 20);
        let back_flat = point_of(up, [0; 2], 20);
        assert!(
            front_up[1] < front_flat[1] - 2.0,
            "ramp {ramp} heading {up}: front must lift uphill ({front_up:?} vs {front_flat:?})"
        );
        assert!(
            back_up[1] > back_flat[1] + 2.0,
            "ramp {ramp} heading {up}: back must drop downhill ({back_up:?} vs {back_flat:?})"
        );

        // Driving down drops the front and lifts the back.
        let front_down = point_of(down, tilt, 10);
        let front_down_flat = point_of(down, [0; 2], 10);
        let back_down = point_of(down, tilt, 20);
        let back_down_flat = point_of(down, [0; 2], 20);
        assert!(
            front_down[1] > front_down_flat[1] + 2.0,
            "ramp {ramp} heading {down}: front must drop downhill"
        );
        assert!(
            back_down[1] < back_down_flat[1] - 2.0,
            "ramp {ramp} heading {down}: back must lift uphill"
        );

        // Driving across keeps nose/tail lift symmetric (near zero pitch) while rolling sideways.
        for across in [across_cw, across_ccw] {
            let f = point_of(across, tilt, 10);
            let ff = point_of(across, [0; 2], 10);
            let b = point_of(across, tilt, 20);
            let bf = point_of(across, [0; 2], 20);
            assert!(
                (f[1] - ff[1]).abs() < 0.5 && (b[1] - bf[1]).abs() < 0.5,
                "ramp {ramp} across {across}: nose/tail should stay level"
            );
            let port = point_of(across, tilt, 30);
            let port_flat = point_of(across, [0; 2], 30);
            let stbd = point_of(across, tilt, 40);
            let stbd_flat = point_of(across, [0; 2], 40);
            // Going clockwise from up puts uphill on the left (port, model -Y);
            // going counter-clockwise puts uphill on the right (starboard, model +Y).
            if across == across_cw {
                assert!(
                    port[1] < port_flat[1] - 1.0 && stbd[1] > stbd_flat[1] + 1.0,
                    "ramp {ramp} across cw: port uphill, stbd downhill"
                );
            } else {
                assert!(
                    stbd[1] < stbd_flat[1] - 1.0 && port[1] > port_flat[1] + 1.0,
                    "ramp {ramp} across ccw: stbd uphill, port downhill"
                );
            }
        }

        // Track line lies along the slope within one pixel at every tested heading.
        for heading in [up, down, across_cw, across_ccw] {
            let proj = Projection::new(unit_rotation(heading));
            let rot = lean(tilt, proj);
            for x in -16..=16 {
                let p = rot([x as f32, 0., 0.]);
                let [sx, sy, _] = proj.apply(p);
                // The horizontal footprint of p on flat ground has z = 0:
                let [sx_flat, sy_flat, _] = proj.apply([p[0], p[1], 0.]);
                assert!((sx - sx_flat).abs() < 1e-4);
                let expected_y = ground_screen_y(sx_flat, sy_flat, gx, gy);
                assert!(
                    (sy - expected_y).abs() < 1.0,
                    "ramp {ramp} heading {heading} x={x}: track y {sy} vs slope {expected_y}"
                );
            }
        }

        // Ground shadow lies along the slope within one pixel (including for a level hover body).
        let shadow_pts: Vec<_> = model
            .shadow_pixels(unit_rotation(up), &[], Some(0), tilt)
            .collect();
        let flat_shadow_pts: Vec<_> = model
            .shadow_pixels(unit_rotation(up), &[], Some(0), [0; 2])
            .collect();
        assert_ne!(
            shadow_pts, flat_shadow_pts,
            "ramp {ramp}: shadow must follow the slope"
        );
        // Check that front shadow pixel lifts relative to flat shadow pixel.
        let front_shadow_y = shadow_pts[0][1];
        let front_flat_shadow_y = flat_shadow_pts[0][1];
        assert!(
            front_shadow_y < front_flat_shadow_y - 2,
            "ramp {ramp}: front shadow must lift uphill ({front_shadow_y} vs {front_flat_shadow_y})"
        );
    }

    // Turret turns about the leaning axis (the barrel tip stays at constant height
    // along the leaned normal as turret bearing rotates through 360 degrees).
    let tilt = tilt_for(1., 0.);
    let proj0 = Projection::new(unit_rotation(64));
    let leaned_normal = lean(tilt, proj0)([0., 0., 1.]);
    let mut barrel_heights = Vec::new();
    for aim in (0..=224).step_by(32) {
        let proj = Projection::new(unit_rotation(aim));
        let p = lean(tilt, proj)([14., 0., 12.]);
        // Express p in map coordinates (rx, ry, z) and dot with leaned_normal (which is in map coords at H=64).
        let rx = p[0] * proj.cos - p[1] * proj.sin;
        let ry = p[0] * proj.sin + p[1] * proj.cos;
        let along_normal = rx * leaned_normal[0] + ry * leaned_normal[1] + p[2] * leaned_normal[2];
        barrel_heights.push(along_normal);
    }
    for &h in &barrel_heights {
        assert!(
            (h - 12.0).abs() < 0.05,
            "turret must spin around leaning axis (height {h} != 12.0)"
        );
    }
}
