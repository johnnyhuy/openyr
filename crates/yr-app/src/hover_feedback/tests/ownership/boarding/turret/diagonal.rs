use super::*;

fn point(distance: i32) -> (Fix, Fix) {
    let d = Fix::from_raw(distance);
    (
        Fix::from_int(16) + Fix::from_raw(128) + d,
        Fix::from_int(18) + Fix::from_raw(128) - d,
    )
}

fn vehicle_on_diagonal(speed: i32) -> (App, u32) {
    let (mut app, id, kind, _) = battery_scene("no", false);
    let s = app.session.as_mut().unwrap();
    let (x, y) = point(0);
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::from_raw(speed),
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing: 32 },
    ]);
    (app, id)
}

#[test]
fn diagonal_crossing_matches_equal_axis_steps_on_screen() {
    check_steps(153, 16, 3, 14..=24, "OPENYR_DIAGONAL_PROOF");
}

#[test]
fn five_tile_drive_matches_equal_steps_in_the_frame_and_click_map() {
    check_steps(179, 20, 5, 37..=65, "OPENYR_PACE_PROOF");
}

fn check_steps(
    speed: i32,
    stride: i32,
    tiles: i32,
    sample: std::ops::RangeInclusive<i32>,
    key: &str,
) {
    let (mut route, id) = vehicle_on_diagonal(speed);
    let (mut control, _) = vehicle_on_diagonal(speed);
    let order = |distance| {
        let (x, y) = point(distance);
        Command::Move { id, x, y }
    };
    let mut gaps = Vec::new();
    let distance = tiles * 256;
    // Keep the sampled section of the route clear of the sidebar.
    let mid = (*sample.start() + *sample.end()) as f32 * stride as f32 / 512.;
    for app in [&mut route, &mut control] {
        app.center_world_at((16.5 + mid, 18.5 - mid), (SIZE.0 - SIDEBAR_W, SIZE.1));
    }
    for step in 1..=*sample.end() {
        let s = route.session.as_mut().unwrap();
        if step == 1 {
            s.step(&[order(distance)]);
        } else {
            s.step(&[]);
        }
        // The control travels between the same points, but each order
        // ends within one tick so it cannot carry a leftover distance.
        let expected = control.session.as_mut().unwrap();
        let travel = (stride * step).min(distance);
        expected.step(&[order(travel)]);
        let reference = expected.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((reference.x, reference.y), point(travel));
        assert_eq!(reference.facing, 32);
        if !sample.contains(&step) {
            continue;
        }
        for phase in [0.5, 1.] {
            let (image, other, pixels, picks) =
                appearance::compare_views(&mut route, &mut control, id, phase);
            let hits = route.object_hits.borrow();
            assert!(hits
                .ids()
                .as_chunks::<{ SIZE.0 as usize }>()
                .0
                .iter()
                .any(|row| row[..(SIZE.0 - SIDEBAR_W) as usize].contains(&id)));
            let sim = &route.session.as_ref().unwrap().sim;
            let u = sim.units().iter().find(|u| u.id == id).unwrap();
            let (gx, gy) = point(travel);
            let (x, y) = ((u.x - gx).raw(), (u.y - gy).raw());
            println!(
                "tick {} phase {phase} heading {} offset {x} {y} pixels {pixels} picks {picks}",
                sim.tick(),
                u.facing
            );
            if let Some(dir) = std::env::var_os(key) {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                if tiles == 5 {
                    std::fs::write(
                        dir.join(format!("control-{step}-{phase}.png")),
                        yr_render::png::encode_rgba(SIZE.0, SIZE.1, &other),
                    )
                    .unwrap();
                }
                std::fs::write(
                    dir.join(format!("step-{step}-{phase}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
            if (x, y, u.facing, pixels, picks) != (0, 0, 32, 0, 0) {
                gaps.push((step, phase, x, y, u.facing, pixels, picks));
            }
        }
    }
    assert!(gaps.is_empty(), "{gaps:?}");
}
