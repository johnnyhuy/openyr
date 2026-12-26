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

// Start a turn near the east edge of the tile. A parked vehicle holds
// the tile immediately east, beside the new diagonal destination.
#[test]
fn a_diagonal_redirect_keeps_the_parked_vehicle_selectable() {
    let (mut app, id, kind, _) = battery_scene("no", false);
    let s = app.session.as_mut().unwrap();
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    let centre = |n| Fix::from_int(n) + Fix::from_raw(128);
    let parked = id + 1;
    for (unit, x, speed, heading) in [(id, 17, 102, 64), (parked, 18, 0, 128)] {
        s.step(&[
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(17),
                loco: Loco::Track,
                speed: Fix::from_raw(speed),
                hp: 400,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: unit,
                facing: heading,
            },
        ]);
    }
    app.selected = [id].into();
    app.center_world_at((18., 18.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    let proof = std::env::var_os("OPENYR_CORNER_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut overlap = None;
    let mut arrival = None;
    for tick in 4..=48 {
        let order = match tick {
            4 => Some(Command::Move {
                id,
                x: centre(17) + Fix::from_raw(127),
                y: centre(17),
            }),
            11 => Some(Command::Move {
                id,
                x: centre(18),
                y: centre(18),
            }),
            _ => None,
        };
        let s = app.session.as_mut().unwrap();
        s.step(order.as_slice());
        assert_eq!(s.sim.tick(), tick);
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let (x, y) = ((u.x - centre(17)).raw(), (u.y - centre(17)).raw());
        if tick == 10 {
            assert_eq!((x, y), (112, 0));
        }
        if (u.x.to_int_floor(), u.y.to_int_floor()) == (18, 17) {
            overlap.get_or_insert(tick);
        }
        if (x, y) == (256, 256) {
            arrival.get_or_insert(tick);
        }
        let heading = u.facing;
        for phase in [0.5, 1.] {
            app.session.as_mut().unwrap().present_motion(phase);
            let frame = appearance::paint(&app);
            let hits = app.object_hits.borrow();
            for unit in [id, parked] {
                assert!(
                    hits.ids().contains(&unit),
                    "tick {tick} phase {phase} unit {unit}"
                );
            }
            if let Some(dir) = &proof {
                let picked = |unit| hits.ids().iter().filter(|&&v| v == unit).count();
                println!(
                    "tick {tick} phase {phase} heading {heading} offset {x} {y} picks {} {}",
                    picked(id),
                    picked(parked)
                );
                std::fs::write(
                    dir.join(format!("{tick}-{phase}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
            }
        }
    }
    assert_eq!(overlap, None);
    assert!(arrival.is_some());
}
