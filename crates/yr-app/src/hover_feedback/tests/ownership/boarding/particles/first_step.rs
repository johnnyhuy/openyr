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
