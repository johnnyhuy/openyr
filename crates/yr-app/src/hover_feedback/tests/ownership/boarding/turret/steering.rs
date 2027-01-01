use super::*;
use yr_sim::Event;

enum Order {
    Drive,
    Fire,
    Parked(i32),
}

fn approach(mode: &str, heading: u8, from: u8, order: Order, rocket: bool) -> (App, u32) {
    let (mut app, id, kind, mut weapon) = battery_scene(mode, rocket);
    let s = app.session.as_mut().unwrap();
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    let centre = Fix::from_raw(17 * 256 + 128);
    let point = |distance| {
        let d = Fix::from_raw(distance);
        match heading {
            0 => (centre, centre - d),
            64 => (centre + d, centre),
            _ => unreachable!(),
        }
    };
    // The last steering step also advances 32 leptons into range.
    // Pose the parked control at each intermediate position and let
    // it fire without moving, so no interpolation supplies its heading.
    let start = match order {
        Order::Parked(distance) => distance,
        _ => 0,
    };
    if !matches!(order, Order::Parked(_)) {
        weapon.range = Fix::from_int(4);
    }
    let goal = point(4 * 256 + 32);
    for (unit, (x, y), facing) in [(id, point(start), from), (id + 1, goal, 32)] {
        app.pending.extend([
            Command::Spawn {
                kind,
                x,
                y,
                loco: Loco::Track,
                speed: Fix::from_raw(200),
                hp: 400,
                armor: 3,
                weapon: (unit == id).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing { id: unit, facing },
        ]);
    }
    app.tick_session();
    let command = match order {
        Order::Drive => Command::Move {
            id,
            x: goal.0,
            y: goal.1,
        },
        _ => Command::Attack { id, target: id + 1 },
    };
    let s = app.session.as_mut().unwrap();
    s.step(&[command]);
    let events = s.sim.drain_events();
    if rocket {
        let [Event::Fired {
            shooter, target, ..
        }, Event::ProjectileMoved { from, to, .. }] = events.as_slice()
        else {
            panic!("expected release and first step, got {events:?}")
        };
        assert_eq!(
            (*shooter, *target, *from, *to),
            (id, id + 1, point(32), point(104))
        );
    }
    let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
    assert_eq!((s.sim.tick(), u.weapon_facing()), (3, heading));
    assert_eq!(u.shots, u32::from(!matches!(order, Order::Drive)));
    if !matches!(order, Order::Parked(_)) {
        assert_eq!((u.facing, (u.x, u.y)), (heading, point(32)));
    }
    (app, id)
}

fn sample(app: &mut App, id: u32, phase: f32) -> ((f32, f32), u8, u8) {
    let s = app.session.as_mut().unwrap();
    s.present_motion(phase);
    let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
    let (position, hull) = s.animations.pose(u);
    (position, hull, s.animations.turret_pose(u).unwrap_or(hull))
}

#[test]
fn straight_shot_keeps_the_last_steering_step_under_the_turret() {
    let mut gaps = Vec::new();
    // Use an invisible round so the frame comparison isolates the two
    // vehicle poses. The travelling rocket is exercised separately.
    for (from, heading, sign) in [(60u8, 64, 1i8), (68, 64, -1), (252, 0, 1), (4, 0, -1)] {
        let (mut live, id) = approach("yes", heading, from, Order::Fire, false);
        let (mut drive, _) = approach("yes", heading, from, Order::Drive, false);
        let (mut fixed, _) = approach("no", heading, from, Order::Fire, false);
        let save = snapshot::encode(live.session.as_ref().unwrap()).unwrap();
        for step in 0..=4 {
            let phase = step as f32 / 4.;
            let (pos, hull, turret) = sample(&mut live, id, phase);
            let (expected, steering, _) = sample(&mut drive, id, phase);
            assert_eq!(steering, from.wrapping_add_signed(sign * step));
            assert_eq!(sample(&mut fixed, id, phase), (expected, heading, heading));
            assert_eq!((pos, turret), (expected, heading));
            // A hull that turns under a gun is drawn at one of 64 headings.
            let drawn = steering.wrapping_add(2) & !3;
            let (parked, _) = approach(
                "yes",
                heading,
                drawn,
                Order::Parked(i32::from(step) * 8),
                false,
            );
            let frame = appearance::paint(&live);
            let reference = appearance::paint(&parked);
            let hits = live.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            let picks = hits
                .ids()
                .iter()
                .zip(parked.object_hits.borrow().ids())
                .filter(|(a, b)| a != b)
                .count();
            let pixels = frame
                .as_chunks::<4>()
                .0
                .iter()
                .zip(reference.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            println!("tick 3 from {from} phase {phase} hull {hull} expected {steering} turret {turret} pixels {pixels} picks {picks}");
            if let Some(out) = std::env::var_os("OPENYR_STEERING_PROOF") {
                let out = PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join(format!("heading-{from}-{step}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
            }
            assert!(snapshot::encode(live.session.as_ref().unwrap()).unwrap() == save);
            if (hull, pixels, picks) != (steering, 0, 0) {
                gaps.push((from, step, hull, steering, pixels, picks));
            }
        }
    }
    assert!(
        gaps.is_empty(),
        "{} gaps, first {:?}",
        gaps.len(),
        gaps.first()
    );
}

#[test]
fn steering_under_a_straight_shot_preserves_the_flight_through_reload() {
    let (mut live, id) = approach("yes", 64, 60, Order::Fire, true);
    let (mut loaded, _) = approach("yes", 64, 64, Order::Fire, true);
    let saved = snapshot::encode(live.session.as_ref().unwrap()).unwrap();
    let mut session = loaded.session.take().unwrap();
    snapshot::restore(&mut session, &saved).unwrap();
    loaded.install_session(session);
    assert!(appearance::paint(&live) == appearance::paint(&loaded));
    let mut bearings = Vec::new();
    for part in [0, 1, 4, 7, 8] {
        let (_, hull, aim) = sample(&mut live, id, part as f32 / 8.);
        let s = live.session.as_ref().unwrap();
        let shots = s.flight_layer().0;
        let shot = &shots[0];
        assert_eq!(shot.motion, Some((72, 0)));
        bearings.push((hull, aim));
        assert!(snapshot::encode(s).unwrap() == saved);
    }
    loaded.session.as_mut().unwrap().present_motion(1.);
    // Four cells at 72 leptons per tick need 15 steps including release.
    for tick in 3..=18 {
        if tick > 3 {
            live.tick_session();
            loaded.tick_session();
        }
        let s = live.session.as_ref().unwrap();
        let target = s.sim.units().iter().find(|u| u.id == id + 1).unwrap();
        assert_eq!(s.sim.tick(), tick);
        assert_eq!(target.hp, if tick < 17 { 400 } else { 320 });
        assert_eq!(s.sim.projectiles().is_empty(), tick >= 17);
        assert_eq!(s.vehicle_tilt(id + 1) != [0, 0], tick == 18);
        if tick == 17 {
            assert!(live
                .effects
                .active
                .iter()
                .any(|e| e.impact_target == Some(id + 1) && e.born == tick));
        }
        assert!(
            snapshot::encode(s).unwrap()
                == snapshot::encode(loaded.session.as_ref().unwrap()).unwrap()
        );
        assert!(
            appearance::paint(&live) == appearance::paint(&loaded),
            "tick {tick}"
        );
        assert!(live.object_hits.borrow().ids() == loaded.object_hits.borrow().ids());
    }
    assert_eq!(bearings, [(60, 64), (61, 64), (62, 64), (64, 64), (64, 64)]);
}
