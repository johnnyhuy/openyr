use super::*;

#[test]
fn first_step_runs_from_the_firing_point_to_a_close_target() {
    let rules = ROCKET.replace("Speed=18", "Speed=150");
    let scene = |line| rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
    let mut app = scene(true);
    let mut plain = scene(false);
    let target = fire(&mut app, &rules);
    assert_eq!(fire(&mut plain, &rules), target);
    let proof = std::env::var_os("OPENYR_FIRST_STEP_PROOF");
    let record = |game: &App, sample: usize| {
        if let Some(dir) = &proof {
            let frame = appearance::paint(game);
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{sample:02}.png")), png).unwrap();
        }
    };
    app.tick_session();
    plain.tick_session();
    let s = app.session.as_ref().unwrap();
    let p = s.sim.projectiles()[0];
    let (shots, lines) = s.flight_layer();
    assert_eq!(shots[0].position, (p.x, p.y));
    let from = lines[0].from;
    let nozzle = lines[0].offsets[0];
    let end = s.sim.target_pos(target).unwrap();
    assert!(nozzle.0 > 0. && nozzle.1 < 0.);
    let save = snapshot::encode(s).unwrap();
    let mut loaded = scene(true);
    let mut copy = loaded.session.take().unwrap();
    snapshot::restore(&mut copy, &save).unwrap();
    loaded.install_session(copy);
    let mut samples = Vec::new();
    for i in 0..=16 {
        let phase = i as f32 / 16.;
        for game in [&mut app, &mut plain, &mut loaded] {
            game.session.as_mut().unwrap().present_motion(phase);
        }
        let s = app.session.as_ref().unwrap();
        let (shots, lines) = s.flight_layer();
        let (shells, _) = plain.session.as_ref().unwrap().flight_layer();
        let f = &shots[0];
        assert_eq!(shells[0].position, f.position);
        assert_eq!(shells[0].offset, f.offset);
        assert!(appearance::paint(&app) == appearance::paint(&loaded));
        assert!(save == snapshot::encode(s).unwrap());
        let last = f.tip.as_ref().or_else(|| lines.last());
        if let Some(line) = last {
            assert_eq!((line.to, line.offsets[1]), (f.position, f.offset));
        }
        if i == 16 {
            let tip = f.tip.as_ref().unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(
                (lines[0].to, lines[0].offsets[1]),
                (tip.from, tip.offsets[0])
            );
            assert_eq!(tip.from, (p.x, p.y));
        }
        let (x, y) = f.position;
        let dx = (x - from.0).raw() as f32;
        let dy = (y - from.1).raw() as f32;
        let px = (dx - dy) * 30. / 256. + f.offset.0 - nozzle.0;
        let py = (dx + dy) * 15. / 256. + f.offset.1 - nozzle.1;
        eprintln!("RELEASE {i} {px} {py} {:016x}", s.sim.state_hash());
        samples.push((f.position, f.offset, px, py, last.is_some()));
        record(&app, i);
    }
    app.tick_session();
    record(&app, 17);
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == target).unwrap().hp,
        320
    );
    assert!(s.sim.projectiles().is_empty());
    assert_eq!(samples[0], (from, nozzle, 0., 0., false));
    assert_eq!(samples[16].0, end);
    assert_eq!(samples[16].1, (0., 0.));
    for (i, &(_, _, x, y, _)) in samples.iter().enumerate() {
        let f = i as f32 / 16.;
        assert!(
            (x - samples[16].2 * f).abs() < 0.3 && (y - samples[16].3 * f).abs() < 0.3,
            "{i}: {x},{y}"
        );
    }
}

#[test]
fn second_release_keeps_the_first_round_at_the_predicted_boundary() {
    let rules = ROCKET.replace("ROF=240", "ROF=240\nBurst=2");
    for line in [false, true] {
        let mut app = height::scene_at(line, true, &rules, [2, 4, 0]);
        let target = fire(&mut app, &rules);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        let start = s.sim.target_pos(target - 1).unwrap();
        s.present_motion(0.);
        let (shots, trails) = s.flight_layer();
        assert_eq!(shots[0].position, start);
        assert!(trails.is_empty());
        s.present_motion(1.);
        let previous = s.flight_layer().0.remove(0);
        assert_ne!(previous.position, start);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        s.present_motion(0.);
        let (shots, trails) = s.flight_layer();
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].position, previous.position);
        assert_eq!(shots[0].offset, previous.offset);
        assert_eq!(shots[1].position, start);
        assert_eq!(trails.len(), if line { 2 } else { 0 });
    }
}

#[test]
fn line_without_mount_metadata_starts_at_its_observed_origin() {
    let mut app = rocket_scene(true);
    fire(&mut app, ROCKET);
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.particles.trails[0].launch = None;
    let (shots, lines) = s.flight_layer();
    let from = lines[0].from;
    assert_ne!(shots[0].position, from);
    s.present_motion(0.);
    let (shots, lines) = s.flight_layer();
    assert_eq!(shots[0].position, from);
    assert_eq!(shots[0].offset, (0., 0.));
    assert!(lines.is_empty());
    s.present_motion(0.25);
    let (shots, lines) = s.flight_layer();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].from, from);
    assert_eq!(lines[0].to, shots[0].position);
    assert!(shots[0].tip.is_none());
}

#[test]
fn release_does_not_predict_towards_an_unseen_target() {
    for line in [false, true] {
        let mut app = height::scene_at(line, true, ROCKET, [0; 3]);
        let s = app.session.as_mut().unwrap();
        s.sim.enable_exploration(vec![1; s.kinds.len()]);
        s.explored_terrain_fog = true;
        let target = fire(&mut app, ROCKET);
        let order = app.pending.pop().unwrap();
        app.pending.push(Command::AssignOwner {
            id: target,
            owner: yr_sim::OWNER_ENEMY,
        });
        app.pending.push(order);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert!(s.sight().target_position(target).is_none());
        let p = s.sim.projectiles()[0];
        for phase in [0., 0.5, 1.] {
            s.present_motion(phase);
            let (shots, trails) = s.flight_layer();
            assert_eq!(shots[0].position, (p.x, p.y));
            assert!(shots[0].tip.is_none());
            if line {
                assert_eq!(trails[0].to, shots[0].position);
            }
        }
    }
}

#[test]
fn steady_rounds_share_the_launch_step_across_the_visible_flight() {
    let proof = std::env::var_os("OPENYR_PACE_PROOF");
    let mut worst = 0f32;
    for (speed, ticks) in [(120, 2), (72, 3), (40, 6)] {
        let rules = ROCKET.replace("Speed=18", &format!("Speed={speed}"));
        let scene = |line| rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
        let mut app = scene(true);
        let mut plain = scene(false);
        let target = fire(&mut app, &rules);
        assert_eq!(fire(&mut plain, &rules), target);
        let mut restored = scene(true);
        let mut samples: Vec<(f32, f32)> = Vec::new();
        for step in 0..=ticks {
            app.tick_session();
            plain.tick_session();
            let s = app.session.as_ref().unwrap();
            let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            let save = snapshot::encode(s).unwrap();
            let mut loaded = restored.session.take().unwrap();
            snapshot::restore(&mut loaded, &save).unwrap();
            restored.install_session(loaded);
            assert_eq!(hp, if step == ticks { 320 } else { 400 });
            let record = |app: &App, frame: i32| {
                if let Some(dir) = proof.as_ref().filter(|_| speed == 120) {
                    let pixels = appearance::paint(app);
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &pixels);
                    std::fs::write(PathBuf::from(dir).join(format!("{frame:02}.png")), png)
                        .unwrap();
                }
            };
            if step == ticks {
                assert!(s.sim.projectiles().is_empty());
                record(&app, step * 8 + 1);
                break;
            }
            for part in 0..=8 {
                for game in [&mut app, &mut plain, &mut restored] {
                    game.session
                        .as_mut()
                        .unwrap()
                        .present_motion(part as f32 / 8.);
                }
                let s = app.session.as_ref().unwrap();
                let (shots, lines) = s.flight_layer();
                let (shells, _) = plain.session.as_ref().unwrap().flight_layer();
                let f = &shots[0];
                assert_eq!(f.position, shells[0].position);
                assert_eq!(f.offset, shells[0].offset);
                assert!(save == snapshot::encode(s).unwrap());
                assert!(appearance::paint(&app) == appearance::paint(&restored));
                if let Some(end) = f.tip.as_ref().or_else(|| lines.last()) {
                    assert_eq!((end.to, end.offsets[1]), (f.position, f.offset));
                }
                let (x, y) = f.position;
                let anchor = (
                    (x - y).raw() as f32 * 30. / 256. + f.offset.0,
                    (x + y).raw() as f32 * 15. / 256. + f.offset.1,
                );
                if part == 0 && step > 0 {
                    let last = *samples.last().unwrap();
                    assert!((last.0 - anchor.0).hypot(last.1 - anchor.1) < 0.001);
                    continue;
                }
                let frame = step * 8 + part;
                record(&app, frame);
                eprintln!(
                    "PACE {speed} {frame} {} {} {:016x}",
                    anchor.0,
                    anchor.1,
                    s.sim.state_hash()
                );
                samples.push(anchor);
            }
        }
        let (start, end) = (samples[0], samples[samples.len() - 1]);
        for (i, &(x, y)) in samples.iter().enumerate() {
            let t = i as f32 / (samples.len() - 1) as f32;
            let error =
                (x - start.0 - (end.0 - start.0) * t).hypot(y - start.1 - (end.1 - start.1) * t);
            worst = worst.max(error);
        }
    }
    assert!(
        worst < 0.3,
        "worst distance from a steady path was {worst} pixels"
    );
}

fn moving_target(range: i32, speed: i32, rate: i32) -> (App, u32) {
    let rules = ROCKET
        .replace("Speed=18", &format!("Speed={speed}"))
        .replace("[Dart]", "[Dart]\nAA=yes\nAG=no");
    let mut app = rocket_with_art(true, "", &rules);
    let sim = &mut app.session.as_mut().unwrap().sim;
    sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    // Use the supplied speed directly, without field timing.
    sim.set_vehicle_turn_rates(None);
    let target = fire_between(&mut app, &rules, (10, 10), (10 + range, 10));
    for order in &mut app.pending {
        if let Command::Spawn {
            speed,
            loco,
            weapon: None,
            ..
        } = order
        {
            *loco = Loco::Fly;
            *speed = Fix::from_raw(rate);
        }
    }
    (app, target)
}

#[test]
fn extending_the_flight_does_not_rewind_a_crossing_shot() {
    // At 12 leptons a tick the target adds a step to the 12-step forecast.
    let (mut app, target) = moving_target(4, 20, 12);
    let mut last = None;
    for step in 0..=13 {
        if step == 1 {
            app.pending.push(Command::Move {
                id: target,
                x: Fix::from_int(14),
                y: Fix::from_int(24),
            });
        }
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        if step == 13 {
            assert!(s.sim.projectiles().is_empty());
            assert_eq!(
                s.sim.units().iter().find(|u| u.id == target).unwrap().hp,
                320
            );
            break;
        }
        for part in 0..=8 {
            s.present_motion(part as f32 / 8.);
            let (shots, lines) = s.flight_layer();
            assert_eq!(
                shots.len(),
                1,
                "step {step} part {part} target {:?}",
                s.sim.target_pos(target)
            );
            let shot = &shots[0];
            let (x, y) = shot.position;
            if let Some((a, b)) = last {
                assert!(
                    x >= a && y >= b,
                    "backwards at {step}.{part}: {a:?},{b:?} to {x:?},{y:?}"
                );
            }
            last = Some((x, y));
            if let Some(tip) = shot.tip.as_ref().or_else(|| lines.last()) {
                assert_eq!((tip.to, tip.offsets[1]), (shot.position, shot.offset));
            }
        }
    }
}

#[test]
fn a_moving_target_keeps_the_rocket_joined_across_the_forecast_limit() {
    let proof = std::env::var_os("OPENYR_TURN_PROOF");
    for (range, speed, rate, goal, hit) in [
        (7, 30, 28, (29, 10), 19),
        (3, 20, 12, (29, 10), 11),
        (4, 20, 48, (14, 25), 20),
        (4, 20, 12, (2, 10), 11),
    ] {
        let (mut app, target) = moving_target(range, speed, rate);
        app.center_world_at((14.5, 10.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
        let mut last = None;
        let mut longest = 0.;
        for step in 0..=hit {
            if step == 1 {
                app.pending.push(Command::Move {
                    id: target,
                    x: Fix::from_int(goal.0),
                    y: Fix::from_int(goal.1),
                });
            }
            app.tick_session();
            if step == hit {
                let sim = &app.session.as_ref().unwrap().sim;
                assert!(sim.projectiles().is_empty());
                assert_eq!(sim.units().iter().find(|u| u.id == target).unwrap().hp, 320);
                break;
            }
            let mut start = None;
            for part in 0..=8 {
                let s = app.session.as_mut().unwrap();
                s.present_motion(part as f32 / 8.);
                let (shots, lines) = s.flight_layer();
                let shot = &shots[0];
                let at = shot.position;
                let dist =
                    |a: (Fix, Fix)| ((a.0 - at.0).raw() as f32).hypot((a.1 - at.1).raw() as f32);
                if part == 0 {
                    start = Some(at);
                    if let Some(prev) = last {
                        assert_eq!(prev, at, "jump at step {step} with target speed {rate}");
                    }
                }
                if part == 8 {
                    longest = f32::max(longest, dist(start.unwrap()));
                    if step + 1 == hit {
                        assert_eq!(Some(at), s.sim.target_pos(target));
                    }
                }
                last = Some(at);
                if part + step > 0 {
                    let end = shot.tip.as_ref().or_else(|| lines.last()).unwrap();
                    assert_eq!((end.to, end.offsets[1]), (at, shot.offset));
                }
                if let Some(dir) = proof
                    .as_ref()
                    .filter(|_| range == 7 && (7..=9).contains(&step))
                {
                    let frame = (step - 7) * 9 + part;
                    eprintln!(
                        "TURN {frame} {step} {part} {} {} {:016x}",
                        at.0.raw(),
                        at.1.raw(),
                        s.sim.state_hash()
                    );
                    let rgba = appearance::paint(&app);
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
                    std::fs::write(PathBuf::from(dir).join(format!("{frame:02}.png")), png)
                        .unwrap();
                }
            }
        }
        // A full step is four leptons per speed unit. None of these
        // trajectories should need a step and a half to catch up.
        assert!(longest < speed as f32 * 6., "surge of {longest} leptons");
    }
}

#[test]
fn rockets_hold_contact_until_the_last_visible_step() {
    let proof = std::env::var_os("OPENYR_CONTACT_PROOF");
    for (range, speed, rate, goal, hit) in [
        (3, 70, 48, (29, 10), 3),
        (7, 30, 28, (29, 10), 19),
        (3, 30, 28, (13, 25), 7),
        // A short step into a cell centre, once before and once at contact.
        (6, 40, 48, (16, 25), 11),
        (7, 20, 48, (17, 25), 33),
    ] {
        let (mut app, target) = moving_target(range, speed, rate);
        app.center_world_at((11.5, 10.25), (SIZE.0 - SIDEBAR_W, SIZE.1));
        let mut contacts = Vec::new();
        let mut last = None;
        for step in 0..=hit {
            if step == 1 {
                app.pending.push(Command::Move {
                    id: target,
                    x: Fix::from_int(goal.0),
                    y: Fix::from_int(goal.1),
                });
            }
            app.tick_session();
            let sim = &app.session.as_ref().unwrap().sim;
            let hash = sim.state_hash();
            let hp = sim.units().iter().find(|u| u.id == target).unwrap().hp;
            assert_eq!(hp, if step == hit { 320 } else { 400 });
            if step == hit {
                assert!(sim.projectiles().is_empty());
                break;
            }
            for part in 0..=8 {
                let s = app.session.as_mut().unwrap();
                s.present_motion(part as f32 / 8.);
                let (shots, lines) = s.flight_layer();
                let shot = &shots[0];
                let at = shot.position;
                let aim = s.sim.target_pos(target).unwrap();
                if part == 0 && step > 0 {
                    assert_eq!(last, Some(at));
                }
                if part == 8 && at == aim {
                    contacts.push(step);
                }
                if speed == 70 && step == 1 && part == 8 {
                    // The last interval used to cover only the target's stride.
                    assert!(aim.0 - at.0 > Fix::from_raw(rate));
                }
                if part + step > 0 {
                    let end = shot.tip.as_ref().or_else(|| lines.last()).unwrap();
                    assert_eq!((end.to, end.offsets[1]), (at, shot.offset));
                }
                assert_eq!(hash, s.sim.state_hash());
                last = Some(at);
                if let Some(dir) = proof.as_ref().filter(|_| speed == 70) {
                    let frame = step * 9 + part;
                    eprintln!(
                        "CONTACT {frame} {step} {part} {} {} {} {} {hash:016x}",
                        at.0.raw(),
                        at.1.raw(),
                        aim.0.raw(),
                        aim.1.raw()
                    );
                    let rgba = appearance::paint(&app);
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
                    std::fs::write(PathBuf::from(dir).join(format!("{frame:02}.png")), png)
                        .unwrap();
                }
            }
        }
        assert_eq!(contacts, [hit - 1], "range {range}, speed {speed}");
    }
}

#[test]
fn stopping_on_the_incoming_tick_still_hits_the_displayed_target() {
    let (mut app, target) = moving_target(3, 70, 48);
    app.tick_session();
    app.pending.push(Command::Move {
        id: target,
        x: Fix::from_int(29),
        y: Fix::from_int(10),
    });
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.present_motion(1.);
    let before = s.sim.target_pos(target).unwrap();
    let last = s.flight_layer().0[0].position;
    assert_ne!(last, before);
    app.pending.push(Command::Stop { id: target });
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    let unit = s.sim.units().iter().find(|u| u.id == target).unwrap();
    assert_eq!(unit.hp, 320);
    assert_eq!((unit.x, unit.y), before);
    let effect = app
        .effects
        .active
        .iter()
        .find(|e| e.impact_target == Some(target))
        .unwrap();
    let saved = snapshot::encode(s).unwrap();
    for phase in [0., 0.5, 1.] {
        s.present_motion(phase);
        let (shots, trails) = s.flight_layer();
        assert!(shots.is_empty());
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        let position = s.animations.pose(u).0;
        assert_eq!(effect.display_position(Some(s)), position);
        let line = trails.last().unwrap();
        assert_eq!(line.display_end(Some(s)), position);
        // The final segment crosses the last body position to within
        // half a lepton of rounding on each axis.
        for (a, b, at) in [
            (line.from.0, line.to.0, last.0),
            (line.from.1, line.to.1, last.1),
        ] {
            assert!((a.raw() + b.raw()).abs_diff(2 * at.raw()) <= 1);
        }
        if phase == 0.5 {
            s.animations.restart_interval();
            assert!(!s.present_motion(0.));
            assert_eq!(effect.display_position(Some(s)), position);
            assert_eq!(
                s.flight_layer().1.last().unwrap().display_end(Some(s)),
                position
            );
        }
    }
    assert!(saved == snapshot::encode(s).unwrap());
}

fn rocket_intervals(
    range: i32,
    speed: i32,
    goal: (i32, i32),
    hit: usize,
    first: usize,
    proof: Option<(&str, std::ffi::OsString)>,
) -> [f32; 3] {
    let (mut app, target) = moving_target(range, speed, 48);
    app.center_world_at((17.75, 10.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    let mut distances = [0.; 3];
    let mut last = None;
    for step in 0..=hit {
        if step == 1 {
            app.pending.push(Command::Move {
                id: target,
                x: Fix::from_int(goal.0),
                y: Fix::from_int(goal.1),
            });
        }
        app.tick_session();
        let sim = &app.session.as_ref().unwrap().sim;
        if step == hit {
            assert!(sim.projectiles().is_empty());
            assert_eq!(sim.units().iter().find(|u| u.id == target).unwrap().hp, 320);
            break;
        }
        if !(first..first + 3).contains(&step) {
            continue;
        }
        let aim = sim.target_pos(target).unwrap();
        let hash = sim.state_hash();
        let mut start = None;
        for part in 0..=8 {
            let s = app.session.as_mut().unwrap();
            s.present_motion(part as f32 / 8.);
            let (shots, lines) = s.flight_layer();
            let f = &shots[0];
            let (x, y) = f.position;
            let end = f.tip.as_ref().or_else(|| lines.last()).unwrap();
            assert_eq!((end.to, end.offsets[1]), (f.position, f.offset));
            if part == 0 {
                if let Some(prev) = last {
                    assert_eq!(prev, f.position);
                }
                start = Some((x, y));
            }
            if part == 8 {
                let (a, b) = start.unwrap();
                assert_eq!(f.position == aim, step + 1 == hit);
                distances[step - first] = ((x - a).raw() as f32).hypot((y - b).raw() as f32);
            }
            last = Some(f.position);
            assert_eq!(s.sim.state_hash(), hash);
            if let Some((tag, dir)) = &proof {
                let frame = (step - first) * 9 + part;
                eprintln!(
                    "{tag} {frame} {step} {part} {} {} {} {} {hash:016x}",
                    x.raw(),
                    y.raw(),
                    aim.0.raw(),
                    aim.1.raw()
                );
                let rgba = appearance::paint(&app);
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
                std::fs::write(PathBuf::from(dir).join(format!("{frame:02}.png")), png).unwrap();
            }
        }
    }
    distances
}

#[test]
fn pursuing_rockets_keep_cruising_through_a_short_waypoint_step() {
    let proof = std::env::var_os("OPENYR_WAYPOINT_PROOF");
    for (range, speed, hit) in [(8, 40, 17), (3, 20, 20)] {
        let capture = proof
            .clone()
            .filter(|_| range == 8)
            .map(|dir| ("WAYPOINT", dir));
        let distances = rocket_intervals(range, speed, (29, 10), hit, 8, capture);
        // The target's stride shortens to (24, 8) to finish a grid leg.
        // The rocket is already cruising, within lepton rounding.
        let stride = (speed * 4) as f32;
        assert!(
            distances.iter().all(|d| (d - stride).abs() <= 2.),
            "{distances:?}"
        );
    }
}

#[test]
fn long_pursuits_share_the_last_two_intervals() {
    let proof = std::env::var_os("OPENYR_APPROACH_PROOF");
    for (range, speed, goal, hit) in [
        (3, 20, (29, 10), 20),
        (4, 20, (29, 10), 27),
        (6, 20, (29, 10), 41),
        (8, 20, (29, 10), 55),
        (7, 20, (17, 25), 33),
        // The firing cue expires between the last two samples.
        (8, 40, (29, 10), 17),
    ] {
        let capture = proof
            .clone()
            .filter(|_| range == 3)
            .map(|dir| ("APPROACH", dir));
        let [cruise, approach, last] = rocket_intervals(range, speed, goal, hit, hit - 3, capture);
        assert!((cruise - (speed * 4) as f32).abs() < 2.);
        // Avoid a short middle step followed by a burst of speed.
        assert!(
            approach >= 0.5 * cruise.min(last) && (last - approach).abs() <= 20.,
            "range {range}: {cruise}, {approach}, {last}"
        );
    }
}

#[test]
fn repeated_approaches_include_the_distance_still_to_draw() {
    for (range, goal, hit) in [
        (4, (14, 25), 20),
        (5, (15, 25), 24),
        (7, (29, 10), 48),
        (8, (18, 25), 38),
    ] {
        let [first, second, last] = rocket_intervals(range, 20, goal, hit, hit - 3, None);
        // All three steps share the approach. The final pair should
        // agree to within the rounding of two position samples.
        assert!(
            (first - second).abs() < 10. && (second - last).abs() <= 2.,
            "range {range}: {first}, {second}, {last}"
        );
    }
}
