use super::*;

fn release(line: bool, moving: bool, ramp: u8, speed: i32) -> (App, u32) {
    let rules = ROCKET
        .replace("Range=10", "Range=3.75\nAnim=PUFF")
        .replace("Speed=18", &format!("Speed={speed}"));
    let mut app = rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=190,0,88\n", &rules);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    grid.cell_mut(15, 17).unwrap().ramp = ramp;
    app.session.as_mut().unwrap().sim.set_terrain(grid);
    let id = fire_between(&mut app, &rules, (15, 17), (19, 17)) - 1;
    let attack = app.pending.pop().unwrap();
    for order in &mut app.pending {
        if let Command::Spawn { x, y, weapon, .. } = order {
            // The parked control starts at the firing position. Its
            // projectile and the moving gun's must make the same step.
            *x += Fix::from_raw(if !moving && weapon.is_some() {
                192
            } else {
                128
            });
            *y += Fix::from_raw(128);
        }
    }
    app.pending
        .push(Command::SetMapUnitFacing { id, facing: 64 });
    app.tick_session();
    app.pending.push(Command::AssignOwner {
        id,
        owner: yr_sim::OWNER_ENEMY,
    });
    app.pending.push(attack);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let gun = s.sim.units().iter().find(|u| u.id == id).unwrap();
    assert_eq!(
        (s.sim.tick(), gun.x.raw(), gun.y.raw(), gun.shots),
        (3, 4032, 4480, 1)
    );
    (app, id)
}

fn ground(app: &App, pos: (f32, f32)) -> (f32, f32) {
    yr_app::interaction::ground_point(
        app.map.as_ref().unwrap(),
        app.session.as_ref().unwrap().sim.terrain(),
        pos,
    )
}

fn projected(app: &App, site: (Fix, Fix), offset: (f32, f32)) -> (f32, f32) {
    let (x, y) = ground(
        app,
        (site.0.raw() as f32 / 256., site.1.raw() as f32 / 256.),
    );
    (x + offset.0, y + offset.1)
}

fn record(app: &App, index: u64) {
    if let Some(dir) = std::env::var_os("OPENYR_MOVING_GUN_PROOF") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let frame = appearance::paint(app);
        let hits = app.object_hits.borrow();
        let mut picks = Vec::new();
        for (pixel, &id) in hits.ids().iter().enumerate() {
            if id != 0 {
                picks.extend((pixel as u32).to_le_bytes());
                picks.extend(id.to_le_bytes());
            }
        }
        std::fs::write(dir.join(format!("gun-{index:02}.ids")), picks).unwrap();
        std::fs::write(
            dir.join(format!("gun-{index:02}.png")),
            yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
        )
        .unwrap();
    }
}

#[test]
fn moving_gun_keeps_flash_and_first_round_on_the_displayed_mount() {
    let mut gaps = Vec::new();
    for (line, ramp) in [(true, 0), (false, 0), (true, 1), (false, 1)] {
        let (mut app, id) = release(line, true, ramp, 18);
        let (mut control, _) = release(line, false, ramp, 18);
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.projectiles()[0].x.raw(), 4104);
        let save = snapshot::encode(s).unwrap();
        for part in 0..=8 {
            let phase = part as f32 / 8.;
            for game in [&mut app, &mut control] {
                game.session.as_mut().unwrap().present_motion(phase);
            }
            let s = app.session.as_ref().unwrap();
            let gun = s.sim.units().iter().find(|u| u.id == id).unwrap();
            let pose = s.animations.pose(gun).0;
            let (x, y) = ground(&app, pose);
            let (px, py) = ground(&control, (15.75, 17.5));
            let flash = app
                .effects
                .active
                .iter()
                .find(|e| e.born == 3)
                .expect("flash");
            let (fx, fy) = ground(&app, flash.display_position(Some(s)));
            let (shots, trails) = s.flight_layer();
            let (ref_shots, _) = control.session.as_ref().unwrap().flight_layer();
            let shot = &shots[0];
            let (sx, sy) = projected(&app, shot.position, shot.offset);
            let (rx, ry) = projected(&control, ref_shots[0].position, ref_shots[0].offset);
            let lean = yr_app::interaction::ground_slope_tilt(s.sim.terrain(), (15.75, 17.5));
            assert_eq!(lean != [0; 2], ramp != 0);
            let muzzle = yr_render::tilted_firing_offset(64, [190, 0, 88], lean);
            assert_eq!(flash.offset, muzzle);
            let err = [fx - x, fy - y, (sx - x) - (rx - px), (sy - y) - (ry - py)];
            if line && ramp == 0 {
                if std::env::var_os("OPENYR_MOVING_GUN_PROOF").is_some() {
                    println!("tick 3 phase {phase} flash and shot errors {err:?}");
                }
                record(&app, part);
            }
            if err.iter().any(|n| n.abs() > 0.001) {
                gaps.push((line, ramp, part, err));
            }
            if line && part > 0 {
                let start = &trails[0];
                let at = projected(&app, start.from, start.offsets[0]);
                assert_eq!(at, (fx + muzzle.0, fy + muzzle.1));
                let last = shot.tip.as_ref().unwrap_or_else(|| trails.last().unwrap());
                assert_eq!((last.to, last.offsets[1]), (shot.position, shot.offset));
            }
            assert!(snapshot::encode(s).unwrap() == save);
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
fn moving_gun_release_rejoins_saved_flight_before_damage_and_reaction() {
    for line in [true, false] {
        let (mut live, id) = release(line, true, 0, 18);
        let target = id + 1;
        let original = appearance::paint(&live);
        let s = live.session.as_mut().unwrap();
        let saved = snapshot::encode(s).unwrap();
        s.present_motion(0.25);
        assert!(appearance::paint(&live) != original);
        let (mut loaded, _) = release(line, false, 0, 18);
        let mut copy = loaded.session.take().unwrap();
        snapshot::restore(&mut copy, &saved).unwrap();
        loaded.install_session(copy);
        assert!(appearance::paint(&loaded) == original);
        for tick in 3..=17 {
            if tick > 3 {
                live.tick_session();
                loaded.tick_session();
            }
            let phase = if tick == 3 { 1. } else { 0. };
            for game in [&mut live, &mut loaded] {
                game.session.as_mut().unwrap().present_motion(phase);
            }
            let s = live.session.as_ref().unwrap();
            let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
            assert_eq!(s.sim.tick(), tick);
            assert_eq!(u.hp, if tick < 16 { 400 } else { 320 });
            assert_eq!(s.sim.projectiles().is_empty(), tick >= 16);
            assert_eq!(s.vehicle_tilt(target) != [0, 0], tick == 17);
            assert!(
                appearance::paint(&live) == appearance::paint(&loaded),
                "tick {tick}"
            );
            if line && tick > 3 {
                record(&live, tick + 5);
            }
            let hits = live.object_hits.borrow();
            assert!(hits.ids().contains(&id) && hits.ids().contains(&target));
            assert!(hits.ids() == loaded.object_hits.borrow().ids());
            assert_eq!(
                s.sim.state_hash(),
                loaded.session.as_ref().unwrap().sim.state_hash()
            );
        }
    }
}

#[test]
fn moving_gun_keeps_immediate_contact_at_the_target() {
    let (mut app, id) = release(true, true, 0, 240);
    let s = app.session.as_mut().unwrap();
    assert!(s.sim.projectiles().is_empty());
    let victim = s.sim.target_pos(id + 1).unwrap();
    let muzzle = yr_render::firing_offset(64, [190, 0, 88]);
    for part in 0..=4 {
        s.present_motion(part as f32 / 4.);
        let line = s.flight_layer().1[0];
        assert_eq!((line.to, line.offsets[1]), (victim, (0., 0.)));
        let left = 1. - part as f32 / 4.;
        assert_eq!(
            line.offsets[0],
            (muzzle.0 - 7.5 * left, muzzle.1 - 3.75 * left)
        );
    }
}

#[test]
fn moving_gun_respects_visibility_and_a_line_without_mount_metadata() {
    let (mut app, _) = release(true, true, 0, 18);
    let flash = &app.effects.active[0];
    let s = app.session.as_mut().unwrap();
    s.particles.trails[0].launch = None;
    s.present_motion(0.5);
    let (shots, trails) = s.flight_layer();
    assert_eq!(shots[0].offset, (-3.75, -1.875));
    assert_eq!(trails[0].offsets, [shots[0].offset; 2]);
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    s.explored_terrain_fog = true;
    assert!(!s.sight().point(flash.x, flash.y));
    assert_eq!(flash.display_position(Some(s)), (15.75, 17.5));
    assert!(s.flight_layer().0.is_empty());
}
