use super::*;
use map_unit_lifetime::voxel_part;

mod motor;
mod release;
mod rocking;
mod steering;
mod sweep;

fn battery(turret: &str, rocket: bool) -> (App, u32) {
    let (mut app, id, kind, weapon) = battery_scene(turret, rocket);
    for (n, (x, y)) in [(17, 17), (22, 17), (17, 22), (12, 17), (17, 12)]
        .into_iter()
        .enumerate()
    {
        let unit = id + n as u32;
        app.pending.extend([
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::from_raw(48),
                hp: 400,
                armor: 3,
                weapon: (n == 0 || rocket && n == 3).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: unit,
                facing: 32,
            },
        ]);
    }
    (app, id)
}

/// The battery in a match from before vehicles turned their guns. The set up
/// is the one such a match had.
fn older_battery(turret: &str) -> (App, u32) {
    let (mut app, id) = battery(turret, false);
    let s = app.session.as_mut().unwrap();
    let rates = s.sim.vehicle_turn_rates().unwrap().to_vec();
    s.sim.set_field_timing(rates);
    s.sim.enable_measured_steering();
    s.sim.enable_nearest_refinery();
    s.sim.enable_yard_turns([]);
    let rules = format!("[VehicleTypes]\n0=MTNK\n[MTNK]\nTurret={turret}\n");
    let rules = yr_rules::Rules::load(&IniFile::parse(&rules), &IniFile::default());
    s.sim.configure_turrets(&s.kinds, &rules);
    assert!(!s.sim.aims_vehicles());
    (app, id)
}

fn battery_scene(turret: &str, rocket: bool) -> (App, u32, u16, yr_sim::WeaponSpec) {
    let (weapon_id, config) = if rocket {
        ("Rocket", particles::ROCKET)
    } else {
        ("Beacon", "[MTNK]\nPrimary=Beacon\n[Beacon]\nDamage=5\nRange=9\nROF=8\nSpeed=80\nProjectile=Bolt\nWarhead=Tag\n\
         [Bolt]\nImage=none\n[Tag]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n")
    };
    let art = "[MTNK]\nPrimaryFireFLH=150,0,80\n[DART]\nUseLineTrail=yes\n\
                LineTrailColor=255,160,32\nLineTrailColorDecrement=26\n";
    armed_vehicle(turret, weapon_id, config, art)
}

fn armed_vehicle(
    turret: &str,
    weapon_id: &str,
    config: &str,
    art: &str,
) -> (App, u32, u16, yr_sim::WeaponSpec) {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    let rules = format!("{config}[MTNK]\nTurret={turret}\nROT=5\n");
    let mut files = if weapon_id == "Rocket" {
        particles::rocket_files()
    } else {
        Vec::new()
    };
    let mut assets = files.clone();
    let art = format!("[MTNK]\nVoxel=yes\n{art}");
    assets.push(("ARTMD.INI".into(), art.into_bytes()));
    let mut s = session_with_files(&rules, &rules, assets);
    s.sim.set_ai(None);
    let hull = voxel_part([34, 20, 9], [-17., -10., 0.], |x, y, z| {
        let edge = y.min(19 - y);
        match z {
            0..=5 if edge < 4 && x.min(33 - x) + z.min(5 - z) >= 2 => {
                if z == 5 && x % 3 == 0 {
                    8
                } else {
                    1
                }
            }
            3..=6 if edge > 2 => 11,
            7 if x > 30 && (3..7).contains(&edge) => 14,
            7..=8 if edge > 2 && x > 26 => 6,
            7..=8 if edge > 2 && (3..27).contains(&x) => 10,
            _ => 0,
        }
    });
    let head = voxel_part([15, 13, 7], [-7., -6., 9.], |x, y, z| {
        if x.abs_diff(7) + y.abs_diff(6) > 10 {
            0
        } else if z == 6 && x < 6 {
            14
        } else if z > 1 {
            6
        } else {
            9
        }
    });
    let barrel = voxel_part([18, 3, 3], [7., -1., 11.], |x, _, z| {
        if x > 14 {
            3
        } else if z == 2 {
            14
        } else {
            9
        }
    });
    files.extend([
        ("BRIG.VXL".into(), hull),
        ("BRIGTUR.VXL".into(), head),
        ("BRIGBARL.VXL".into(), barrel),
    ]);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with(
        &format!("{rules}[MTNK]\nImage=BRIG\n"),
        files,
    )));
    let id = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let weapon = yr_sim::WeaponSpec::trigger(
        &yr_rules::Rules::load(
            &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{rules}")),
            &IniFile::default(),
        ),
        weapon_id,
    )
    .unwrap();
    app.install_session(s);
    app.selected.clear();
    app.view.zoom = 2.;
    app.center_world_at((17., 17.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    (app, id, kind, weapon)
}

mod arrival;
mod crossing;
mod diagonal;

#[test]
fn stationary_turret_keeps_drive_heading() {
    for mode in ["yes", "no"] {
        let (mut app, id) = older_battery(mode);
        let mut restored = older_battery(mode).0;
        restored.pending.clear();
        let aimed = mode == "yes";
        let mut first_motion = None;
        let mut frames = Vec::new();
        for tick in 0..48 {
            if matches!(tick, 4 | 12 | 20 | 28) {
                app.pending.push(Command::Attack {
                    id,
                    target: id + 1 + tick / 8,
                });
            }
            if tick == 36 {
                app.pending.push(Command::Move {
                    id,
                    x: Fix::from_int(20),
                    y: Fix::from_int(14),
                });
            }
            if tick > 13 {
                restored.pending.clone_from(&app.pending);
                restored.tick_session();
            }
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            if tick < 36 {
                let bearing = if tick < 4 {
                    32
                } else {
                    [64, 128, 192, 0][(tick as usize - 4) / 8]
                };
                assert_eq!(u.shots, (tick + 4) / 8);
                assert_eq!(u.facing, if aimed { 32 } else { bearing });
                assert_eq!(u.weapon_facing(), bearing);
                assert_eq!((u.x, u.y), (Fix::from_int(17), Fix::from_int(17)));
                if tick % 8 == 4 {
                    frames.push(appearance::paint(&app));
                }
            } else {
                assert_eq!(u.weapon_facing(), u.facing);
                if u.x != Fix::from_int(17) || u.y != Fix::from_int(17) {
                    first_motion.get_or_insert(tick);
                }
            }
            if tick == 13 {
                snapshot::restore(
                    restored.session.as_mut().unwrap(),
                    &snapshot::encode(s).unwrap(),
                )
                .unwrap();
            }
            if tick >= 13 {
                let copy = restored.session.as_ref().unwrap();
                assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
                assert!(snapshot::encode(s).unwrap() == snapshot::encode(copy).unwrap());
                assert!(
                    appearance::paint(&app) == appearance::paint(&restored),
                    "tick {tick}"
                );
            }
            if let Some(dir) = std::env::var_os("OPENYR_TURRET_PROOF").filter(|_| aimed) {
                eprintln!(
                    "AIM {tick} {} {} {} {} {}",
                    u.facing,
                    u.weapon_facing(),
                    u.shots,
                    u.x.raw(),
                    u.y.raw()
                );
                std::fs::write(
                    PathBuf::from(dir).join(format!("{tick:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(&app)),
                )
                .unwrap();
            }
        }
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
        eprintln!("First movement with Turret={mode} at {first_motion:?}");
        assert_eq!(first_motion, Some(if aimed { 39 } else { 45 }));
    }
}

#[test]
fn stationary_turret_tracks_between_releases_and_on_the_display_clock() {
    let (mut app, id) = older_battery("yes");
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.step(&[Command::Attack { id, target: id + 3 }]);
    s.present_motion(0.25);
    let shooter = |s: &Session| {
        s.sim
            .units()
            .iter()
            .find(|u| u.id == id)
            .unwrap()
            .weapon_facing()
    };
    assert_eq!(shooter(s), 192);
    let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
    assert_eq!(s.animations.turret_pose(unit), Some(192));
    s.step(&[Command::Attack { id, target: id + 4 }]);
    let before = snapshot::encode(s).unwrap();
    for (phase, expected) in [(0., 192), (0.25, 208), (0.5, 224), (0.75, 240), (1., 0)] {
        assert!(s.present_motion(phase));
        let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(s.animations.turret_pose(unit), Some(expected));
        assert_eq!((s.animations.pose(unit).1, unit.shots), (32, 1));
        assert!(snapshot::encode(s).unwrap() == before);
    }
    s.step(&[Command::Move {
        id: id + 4,
        x: Fix::from_int(20),
        y: Fix::from_int(12),
    }]);
    for _ in 0..16 {
        s.step(&[]);
    }
    assert!(shooter(s) > 0 && shooter(s) < 32);
}

#[test]
fn stationary_turret_keeps_its_bearing_through_a_rocket_hit() {
    let (mut app, id) = battery("yes", true);
    app.pending.extend([
        Command::SetMapUnitFacing {
            id: id + 3,
            facing: 64,
        },
        Command::Attack { id, target: id + 1 },
    ]);
    // The turret comes round from 32 before the other vehicle shoots.
    for _ in 0..7 {
        app.tick_session();
    }
    app.pending.push(Command::Attack {
        id: id + 3,
        target: id,
    });
    let mut tilted = 0;
    let mut hit = None;
    for tick in 0..64 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((u.facing, u.weapon_facing()), (32, 64));
        assert_eq!((u.x, u.y), (Fix::from_int(17), Fix::from_int(17)));
        if u.hp == 320 {
            hit.get_or_insert(tick);
        }
        let lean = s.vehicle_tilt(id);
        if lean != [0; 2] {
            assert!(hit.is_some());
            tilted += 1;
        }
        if let Some(dir) = std::env::var_os("OPENYR_TURRET_PROOF") {
            eprintln!("HIT {tick} {} {} {}", u.hp, lean[0], lean[1]);
            std::fs::write(
                PathBuf::from(dir).join(format!("hit-{tick:02}.png")),
                yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(&app)),
            )
            .unwrap();
        }
    }
    assert!(tilted > 0);
    assert_eq!(app.session.as_ref().unwrap().vehicle_tilt(id), [0; 2]);
}

#[test]
fn opposite_targets_turn_clockwise_between_releases() {
    let turn = |mode, target| {
        let (mut app, id) = older_battery(mode);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        s.step(&[Command::Attack { id, target: id + 3 }]);
        s.step(&[Command::Attack {
            id,
            target: id + target,
        }]);
        (app, id)
    };
    let mut comparisons = Vec::new();
    for (mode, part) in [("no", "hull"), ("yes", "turret")] {
        // The fourth target lies due north, halfway clockwise from west to east.
        let (reference, _) = turn(mode, 4);
        let expected_frame = appearance::paint(&reference);
        let (mut app, id) = turn(mode, 1);
        let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut headings = [0; 9];
        let mut midpoint = None;
        for (step, heading) in headings.iter_mut().enumerate() {
            let s = app.session.as_mut().unwrap();
            let phase = step as f32 / 8.;
            assert!(s.present_motion(phase));
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            let hull = s.animations.pose(u).1;
            let aim = s.animations.turret_pose(u).unwrap_or(hull);
            *heading = aim;
            let tick = s.sim.tick();
            assert_eq!((u.shots, u.weapon_facing()), (1, 64));
            assert_eq!(hull, if mode == "yes" { 32 } else { aim });
            assert!(!s.present_motion(phase));
            let frame = appearance::paint(&app);
            let hits = app.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            if let Some(out) = std::env::var_os("OPENYR_HALF_TURN_PROOF") {
                let out = PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join(format!("{part}-{step}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
            }
            if step == 4 {
                let changed = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected_frame.as_chunks::<4>().0)
                    .filter(|(a, b)| a != b)
                    .count();
                let picks = hits
                    .ids()
                    .iter()
                    .zip(reference.object_hits.borrow().ids())
                    .filter(|(a, b)| a != b)
                    .count();
                println!("{part} tick {tick} phase {phase} aim {aim} expected 0 differing pixels {changed} picks {picks}");
                midpoint = Some((changed, picks));
            }
            assert!(snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
        }
        comparisons.push((part, headings, midpoint));
    }
    for (part, headings, midpoint) in comparisons {
        assert_eq!(
            headings,
            [192, 208, 224, 240, 0, 16, 32, 48, 64],
            "{part} at tick 4"
        );
        assert_eq!(
            midpoint,
            Some((0, 0)),
            "{part} colour and picking at tick 4"
        );
    }
}
