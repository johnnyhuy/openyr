use super::*;

fn scene(line: bool, mode: &str) -> (App, u32) {
    let rules = particles::ROCKET.replace("ROF=240", "ROF=240\nAnim=PUFF");
    let art = format!("[MTNK]\nPrimaryFireFLH=150,0,80\n[DART]\nUseLineTrail={}\nLineTrailColor=255,160,32\nLineTrailColorDecrement=26\n", if line {"yes"} else {"no"});
    let (mut app, id, kind, weapon) = armed_vehicle(mode, "Rocket", &rules, &art);
    for (offset, x) in [16, 12, 20].into_iter().enumerate() {
        let unit = id + offset as u32;
        app.pending.extend([
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(17),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 400,
                armor: 3,
                weapon: (offset < 2).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: unit,
                facing: if offset == 0 && mode == "yes" { 34 } else { 64 },
            },
        ]);
    }
    app.pending.push(Command::Attack {
        id: id + 1,
        target: id,
    });
    (app, id)
}

// The gun points east. A push east rotates the muzzle down and forward.
fn mount(lean: i8) -> (f32, f32) {
    let (sin, cos) = (f32::from(lean) / 256.).sin_cos();
    let forward = 150. * cos + 80. * sin;
    let height = 80. * cos - 150. * sin;
    let x = forward * 30. / 256.;
    (x, x * 0.5 - height * 30. * 1.5_f32.sqrt() / 256.)
}

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.001 && (a.1 - b.1).abs() < 0.001
}

#[test]
fn rocking_gun_releases_the_flash_line_and_shell_from_the_same_mount() {
    let mut gaps = Vec::new();
    for (line, mode) in [(true, "no"), (false, "no"), (true, "yes"), (false, "yes")] {
        let (mut app, id) = scene(line, mode);
        let mut loaded = None;
        // Six steps of 5 bring the turret from 34 to 64 on tick 18.
        let order = if mode == "yes" { 13 } else { 18 };
        for tick in 2..=34 {
            if tick == order {
                app.pending.push(Command::Attack { id, target: id + 2 });
            }
            app.tick_session();
            let s = app.session.as_mut().unwrap();
            assert_eq!(s.sim.tick(), tick);
            let gun = s.sim.units().iter().find(|u| u.id == id).unwrap();
            assert_eq!((gun.x, gun.y), (Fix::from_int(16), Fix::from_int(17)));
            assert_eq!(gun.hp, if tick < 16 { 400 } else { 320 });
            let target = s.sim.units().iter().find(|u| u.id == id + 2).unwrap();
            assert_eq!(target.hp, if tick < 32 { 400 } else { 320 });
            if tick == 2 {
                let flash = app
                    .effects
                    .active
                    .iter()
                    .find(|e| e.shooter == Some(id + 1))
                    .unwrap();
                assert!(close(flash.offset, mount(0)));
            }
            if tick == 18 {
                let [lean, side] = s.vehicle_tilt(id);
                assert_eq!((lean, side), (44, 0));
                assert_eq!(gun.weapon_facing(), 64);
                assert_eq!(gun.facing, if mode == "no" { 64 } else { 34 });
                let expected = mount(lean);
                let flash = app
                    .effects
                    .active
                    .iter()
                    .find(|e| e.shooter == Some(id))
                    .unwrap()
                    .offset;
                let save = snapshot::encode(s).unwrap();
                let mut other = scene(line, mode).0;
                other.pending.clear();
                let mut copy = other.session.take().unwrap();
                snapshot::restore(&mut copy, &save).unwrap();
                other.install_session(copy);
                let restored = other
                    .effects
                    .active
                    .iter()
                    .find(|e| e.born == tick)
                    .unwrap()
                    .offset;
                assert_eq!(flash, restored);
                s.present_motion(0.);
                let (shots, _) = s.flight_layer();
                let round = &shots[0];
                assert_eq!(round.position, (Fix::from_int(16), Fix::from_int(17)));
                let start = round.offset;
                s.present_motion(0.5);
                let (_, trails) = s.flight_layer();
                let tail = trails
                    .iter()
                    .find(|t| t.shooter == Some(id))
                    .map(|t| t.offsets[0]);
                assert_eq!(tail.is_some(), line);
                println!("release {tick} {mode} line={line} lean={lean} expected={expected:?} flash={flash:?} round={start:?} line={tail:?}");
                if !close(flash, expected)
                    || !close(start, expected)
                    || tail.is_some_and(|p| !close(p, expected))
                {
                    gaps.push((line, mode, flash, start, tail));
                }
                assert!(snapshot::encode(s).unwrap() == save);
                loaded = Some(other);
            }
            if let Some(other) = &mut loaded {
                if tick > 18 {
                    other.tick_session();
                }
                for game in [&mut app, &mut *other] {
                    game.session.as_mut().unwrap().present_motion(1.);
                }
                let live = app.session.as_ref().unwrap();
                assert_eq!(live.sim.projectiles().is_empty(), tick >= 32);
                assert_eq!(live.vehicle_tilt(id + 2) != [0; 2], tick >= 32);
                let copy = other.session.as_ref().unwrap();
                assert_eq!(live.sim.state_hash(), copy.sim.state_hash());
                assert!(snapshot::encode(live).unwrap() == snapshot::encode(copy).unwrap());
                assert!(
                    appearance::paint(&app) == appearance::paint(other),
                    "reload tick {tick} {mode} {line}"
                );
                assert!(app.object_hits.borrow().ids() == other.object_hits.borrow().ids());
            }
            if line && mode == "no" && tick >= 14 {
                capture(&mut app, tick);
            }
        }
    }
    assert!(gaps.is_empty(), "{gaps:?}");
}

fn capture(app: &mut App, tick: u64) {
    if let Some(dir) = std::env::var_os("OPENYR_TILT_PROOF") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for part in 0..4 {
            let s = app.session.as_mut().unwrap();
            s.present_motion(part as f32 / 4.);
            let image = appearance::paint(app);
            let key = format!("gun-{tick:02}-{part}");
            std::fs::write(
                dir.join(format!("{key}.png")),
                yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
            )
            .unwrap();
            let hits = app.object_hits.borrow();
            let picks: Vec<_> = hits
                .ids()
                .iter()
                .enumerate()
                .filter(|(_, unit)| **unit != 0)
                .map(|(i, &unit)| (i, unit))
                .collect();
            std::fs::write(dir.join(format!("{key}.ids")), format!("{picks:?}")).unwrap();
        }
    }
}

#[test]
fn losing_the_gun_preserves_a_visible_shot_but_a_sight_gap_breaks_the_path() {
    for line in [true, false] {
        let (mut app, id) = scene(line, "yes");
        let target = id + 2;
        for tick in 2..=18 {
            if tick == 13 {
                app.pending.push(Command::Attack { id, target });
            }
            app.tick_session();
        }
        let release = app
            .effects
            .active
            .iter()
            .find(|e| e.shooter == Some(id))
            .unwrap()
            .offset;
        assert!(close(release, mount(44)));
        app.pending.extend([
            Command::Remove { id },
            Command::Move {
                id: target,
                x: Fix::from_int(22),
                y: Fix::from_int(17),
            },
        ]);
        for _ in 19..=23 {
            app.tick_session();
        }
        let s = app.session.as_mut().unwrap();
        assert!(s.sim.target_pos(id).is_none());
        assert!(s.sim.target_pos(target).unwrap().0 > Fix::from_int(20));
        let (shots, trails) = s.flight_layer();
        let (dx, dy) = shots[0].offset;
        assert!(dx > 0. && dx < release.0);
        assert!((dy / dx - release.1 / release.0).abs() < 0.001);
        if line {
            let first = trails.iter().find(|t| t.shooter == Some(id)).unwrap();
            assert_eq!(first.offsets[0], release);
        }
        s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
        s.sim.enable_exploration(vec![1; s.kinds.len()]);
        s.explored_terrain_fog = true;
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert!(s.flight_layer().0.is_empty());
        s.sim.enable_exploration(vec![8; s.kinds.len()]);
        assert_eq!(s.flight_layer().0[0].offset, (0., 0.));
    }
}
