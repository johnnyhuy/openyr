use super::*;

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn vehicle(y: i32, facing: u8) -> (App, u32) {
    let (mut app, id, kind, weapon) = battery_scene("no", false);
    let s = app.session.as_mut().unwrap();
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    s.step(&[
        Command::Spawn {
            kind,
            x: centre(17),
            y: centre(y),
            loco: Loco::Track,
            speed: Fix::from_raw(102),
            hp: 400,
            armor: 3,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing },
    ]);
    (app, id)
}

fn redirect(id: u32, tick: u64, attack_move: bool) -> Option<Command> {
    match tick {
        3 => Some(Command::Move {
            id,
            x: centre(22),
            y: centre(17),
        }),
        4 if attack_move => Some(Command::AttackMove {
            id,
            x: centre(17),
            y: centre(18),
        }),
        4 => Some(Command::Move {
            id,
            x: centre(17),
            y: centre(18),
        }),
        _ => None,
    }
}

#[test]
fn redirected_vehicle_settles_on_the_parked_pose_and_pick_mask() {
    check_arrival(false);
}

#[test]
fn clear_attack_move_matches_the_moving_hull_and_click_target() {
    check_arrival(true);
}

fn check_arrival(attack_move: bool) {
    let (mut moving, id) = vehicle(17, 64);
    let (mut control, key) = if attack_move {
        (vehicle(17, 64).0, "OPENYR_ADVANCE_PROOF")
    } else {
        (vehicle(18, 131).0, "OPENYR_STRIDE_PROOF")
    };
    let proof = std::env::var_os(key).map(PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
    }
    let mut gaps = Vec::new();
    for tick in 3..=45 {
        let s = moving.session.as_mut().unwrap();
        s.step(redirect(id, tick, attack_move).as_slice());
        let reference = control.session.as_mut().unwrap();
        if attack_move {
            reference.step(redirect(id, tick, false).as_slice());
        } else {
            reference.step(&[]);
        }
        assert_eq!(s.sim.tick(), tick);
        if tick < 30 {
            continue;
        }
        for phase in [0.5, 1.] {
            let (image, reference, pixels, picks) =
                appearance::compare_views(&mut moving, &mut control, id, phase);
            let sim = &moving.session.as_ref().unwrap().sim;
            let u = sim.units().iter().find(|u| u.id == id).unwrap();
            let (x, y) = ((u.x - centre(17)).raw(), (u.y - centre(18)).raw());
            println!(
                "tick {tick} phase {phase} heading {} offset {x} {y} pixels {pixels} picks {picks}",
                u.facing
            );
            if let Some(dir) = &proof {
                if attack_move {
                    std::fs::write(
                        dir.join(format!("move-{tick}-{phase}.png")),
                        yr_render::png::encode_rgba(SIZE.0, SIZE.1, &reference),
                    )
                    .unwrap();
                }
                std::fs::write(
                    dir.join(format!("step-{tick}-{phase}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
            if !attack_move && tick < 36 {
                assert!(pixels > 0 && picks > 0);
            }
            let mismatch = (attack_move || tick >= 37) && (pixels != 0 || picks != 0);
            if mismatch || tick >= 37 && (x, y, u.facing) != (0, 0, 131) {
                gaps.push((tick, phase, x, y, u.facing, pixels, picks));
            }
        }
    }
    assert!(gaps.is_empty(), "{gaps:?}");
}

fn pursuit_vehicle() -> (App, u32) {
    let (mut app, id, kind, mut weapon) = battery_scene("no", false);
    weapon.range = Fix::from_int(2);
    weapon.rof_ticks = 240;
    weapon.projectile_speed = Fix::ZERO;
    let s = app.session.as_mut().unwrap();
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    for (unit, y) in [(id, 17), (id + 1, 21)] {
        app.pending.extend([
            Command::Spawn {
                kind,
                x: centre(17),
                y: centre(y),
                loco: Loco::Track,
                speed: Fix::from_raw(102),
                hp: 400,
                armor: 3,
                weapon: (unit == id).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: unit,
                facing: 64,
            },
        ]);
    }
    app.tick_session();
    (app, id)
}

#[test]
fn pursuit_stays_on_the_moving_hull_until_the_first_shot() {
    let (mut pursuit, id) = pursuit_vehicle();
    let (mut control, _) = pursuit_vehicle();
    let mut first_gap = None;
    let mut fired = None;
    let proof = std::env::var_os("OPENYR_PURSUIT_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
    }
    for tick in 3..=68 {
        if tick == 3 {
            for app in [&mut pursuit, &mut control] {
                app.pending.push(Command::Move {
                    id,
                    x: centre(22),
                    y: centre(17),
                });
            }
        } else if tick == 4 {
            pursuit.pending.push(Command::Attack { id, target: id + 1 });
            control.pending.push(Command::Move {
                id,
                x: centre(17),
                y: centre(19),
            });
        }
        pursuit.tick_session();
        control.tick_session();
        let s = pursuit.session.as_ref().unwrap();
        assert_eq!(s.sim.tick(), tick);
        let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let (heading, dx, dy) = (
            unit.facing,
            (unit.x - centre(17)).raw(),
            (unit.y - centre(17)).raw(),
        );
        let hp = s.sim.units().iter().find(|u| u.id == id + 1).unwrap().hp;
        if unit.shots > 0 {
            fired.get_or_insert(tick);
        }
        assert_eq!(hp, if fired.is_none() { 400 } else { 395 });
        if tick < 33 {
            continue;
        }
        for phase in [0.5, 1.] {
            let (image, reference, pixels, picks) =
                appearance::compare_views(&mut pursuit, &mut control, id, phase);
            if pixels != 0 || picks != 0 {
                first_gap.get_or_insert((tick, phase, pixels, picks));
            }
            if let Some(dir) = &proof {
                println!("tick {tick} phase {phase} heading {heading} offset {dx} {dy} hp {hp} pixels {pixels} picks {picks}");
                for (label, rgba) in [("chase", &image), ("move", &reference)] {
                    std::fs::write(
                        dir.join(format!("{label}-{tick}-{phase}.png")),
                        yr_render::png::encode_rgba(SIZE.0, SIZE.1, rgba),
                    )
                    .unwrap();
                }
            }
        }
    }
    assert_eq!((first_gap, fired), (None, Some(53)));
}

// Reissuing the same attack-move just as a detour becomes available
// must not send the vehicle back to the occupied cell.
#[test]
fn repeated_attack_move_matches_a_single_order_around_a_friendly_vehicle() {
    let scene = || {
        let (mut app, id) = vehicle(17, 64);
        let s = app.session.as_mut().unwrap();
        let kind = s.sim.units().iter().find(|u| u.id == id).unwrap().kind;
        let blocker = s.sim.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind,
                x: centre(18),
                y: centre(17),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 400,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: blocker,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: blocker,
                facing: 128,
            },
        ]);
        app.selected = [id].into();
        app.center_world_at((19.5, 17.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
        (app, id)
    };
    let (mut moving, id) = scene();
    let (mut control, other) = scene();
    assert_eq!(id, other);
    let proof = std::env::var_os("OPENYR_DETOUR_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
    }
    let order = [Command::AttackMove {
        id,
        x: centre(21),
        y: centre(17),
    }];
    let mut gap = None;
    let mut arrival = None;
    for tick in 4..=122 {
        let s = moving.session.as_mut().unwrap();
        s.step(if tick % 10 == 4 { &order } else { &[] });
        control
            .session
            .as_mut()
            .unwrap()
            .step(if tick == 4 { &order } else { &[] });
        assert_eq!(s.sim.tick(), tick);
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let (heading, x, y) = (u.facing, (u.x - centre(17)).raw(), (u.y - centre(17)).raw());
        if (x, y) == (1024, 0) {
            arrival.get_or_insert(tick);
        }
        if tick < 12 {
            continue;
        }
        for phase in [0.5, 1.] {
            let (image, reference, pixels, picks) =
                appearance::compare_views(&mut moving, &mut control, id, phase);
            if pixels != 0 || picks != 0 {
                gap.get_or_insert((tick, phase, pixels, picks));
            }
            if let Some(dir) = &proof {
                println!("tick {tick} phase {phase} heading {heading} offset {x} {y} pixels {pixels} picks {picks}");
                if tick % 2 == 0 && phase == 1. {
                    for (key, frame) in [("repeat", image), ("single", reference)] {
                        std::fs::write(
                            dir.join(format!("{key}-{tick}.png")),
                            yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    assert_eq!((gap, arrival), (None, Some(122)));
}
