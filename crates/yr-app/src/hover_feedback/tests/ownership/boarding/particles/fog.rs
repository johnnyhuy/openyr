use super::*;

mod pursuit;

fn missile() -> String {
    SPAWNED
        .replace("Image=DART", "Image=BRIG")
        .replace(
            "ParcelType=Parcel",
            "ParcelType=Parcel\nParcelPitchInitial=0\nParcelPitchFinal=1",
        )
        .replace("TiltFrames=4", "TiltFrames=12")
        .replace("Altitude=256", "Altitude=512")
        .replace("Speed=18", "Speed=9")
}

fn scene(rules: &str, fog: bool, line: bool, elevated: bool) -> App {
    let mut app = if rules.contains("MissileSpawn") {
        pitch::launcher(rules)
    } else {
        rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=100,0,125\n", rules)
    };
    let s = app.session.as_mut().unwrap();
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    if elevated {
        grid.cell_mut(18, 16).unwrap().height = 2;
    }
    s.sim.set_terrain(grid);
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    s.explored_terrain_fog = fog;
    app
}

fn spot(app: &mut App, x: i32, y: i32) {
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|u| u == "MTNK").unwrap() as u16;
    app.pending.push(Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 300,
        armor: 3,
        weapon: None,
    });
}

fn start(app: &mut App, rules: &str) -> u32 {
    let target = fire(app, rules);
    let order = app.pending.pop().unwrap();
    app.pending.push(Command::AssignOwner {
        id: target,
        owner: yr_sim::OWNER_ENEMY,
    });
    spot(app, 16, 17);
    spot(app, 19, 16);
    spot(app, 14, 19);
    for id in target + 1..=target + 3 {
        app.pending.push(Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        });
    }
    app.pending.push(order);
    target
}

fn step(app: &mut App, target: u32, index: usize) {
    if index == 1 {
        app.pending.push(Command::Remove { id: target - 1 });
    }
    if index == 28 {
        app.pending.push(Command::Remove { id: target + 2 });
    }
    app.tick_session();
}

#[test]
fn missile_keeps_its_visible_descent_when_the_spotter_leaves() {
    let rules = missile();
    let mut fog = scene(&rules, true, false, true);
    let mut open = scene(&rules, false, false, true);
    let target = start(&mut fog, &rules);
    assert_eq!(start(&mut open, &rules), target);
    let proof = std::env::var_os("OPENYR_FOG_PROOF");
    let mut errors = 0;
    let mut samples = 0;
    let mut hit = None;
    for index in 0..53 {
        step(&mut fog, target, index);
        step(&mut open, target, index);
        let s = fog.session.as_ref().unwrap();
        let control = open.session.as_ref().unwrap();
        assert_eq!(control.sim.state_hash(), s.sim.state_hash());
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        if u.hp < 400 {
            assert_eq!(u.hp, 320);
            hit.get_or_insert(index);
        }
        if let Some(dir) = &proof {
            let image = appearance::paint(&fog);
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
        }
        if !(2..44).contains(&index) {
            continue;
        }
        let (shots, _) = s.flight_layer();
        let (reference, _) = control.flight_layer();
        assert_eq!(
            s.sight().target_position(target).is_some(),
            index < 28,
            "sight at {index}"
        );
        assert!(control.sight().target_position(target).is_some());
        assert_eq!(shots.len(), 1, "shot at {index}");
        let (a, b) = (&shots[0], &reference[0]);
        let dy = a.offset.1 - b.offset.1;
        let dp = a.pitch - b.pitch;
        if proof.is_some() {
            eprintln!(
                "SAMPLE {index} {} {} {} {} {dy}",
                a.offset.1, b.offset.1, a.pitch, b.pitch
            );
        }
        samples += 1;
        errors += usize::from(dy.abs() > 0.001 || dp != 0 || a.nose_fraction != b.nose_fraction);
    }
    eprintln!("FOG misses={errors}/{samples} hit={hit:?}");
    assert_eq!(hit, Some(44));
    assert_eq!(errors, 0);
}

fn reload(app: &App, rules: &str, line: bool, elevated: bool) -> App {
    let mut copy = scene(rules, true, line, elevated);
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut s = copy.session.take().unwrap();
    snapshot::restore(&mut s, &saved).unwrap();
    assert!(saved == snapshot::encode(&s).unwrap());
    copy.install_session(s);
    copy
}

fn compare(a: &App, b: &App) {
    let first = a.session.as_ref().unwrap();
    let second = b.session.as_ref().unwrap();
    let (shots, lines) = first.flight_layer();
    let (others, rest) = second.flight_layer();
    assert_eq!(shots.len(), 1);
    assert_eq!(others.len(), 1);
    let (x, y) = (&shots[0], &others[0]);
    assert_eq!(x.position, y.position);
    assert_eq!(x.motion, y.motion);
    assert_eq!(x.pitch, y.pitch);
    assert_eq!(x.nose_fraction, y.nose_fraction);
    assert_eq!(x.offset, y.offset);
    assert_eq!(
        x.tip.as_ref().map(|v| v.offsets),
        y.tip.as_ref().map(|v| v.offsets)
    );
    assert_eq!(lines.len(), rest.len());
    for (l, r) in lines.iter().zip(rest) {
        assert_eq!((l.from, l.to, l.offsets), (r.from, r.to, r.offsets));
    }
}

#[test]
fn saved_aim_keeps_shells_missiles_and_lines_on_the_visible_path() {
    let slow = ROCKET.replace("Speed=18", "Speed=8");
    for (rules, line) in [(missile(), false), (slow.clone(), true), (slow, false)] {
        let mut fog = scene(&rules, true, line, true);
        let mut open = scene(&rules, false, line, true);
        let target = start(&mut fog, &rules);
        start(&mut open, &rules);
        for i in 0..=28 {
            step(&mut fog, target, i);
            step(&mut open, target, i);
        }
        let mut loaded = reload(&fog, &rules, line, true);
        let mut samples = 0;
        for _ in 0..20 {
            if fog.session.as_ref().unwrap().sim.projectiles().is_empty() {
                break;
            }
            for fraction in [0., 0.25, 0.5, 0.75] {
                for app in [&mut fog, &mut open, &mut loaded] {
                    app.session.as_mut().unwrap().present_motion(fraction);
                }
                // No fractional prediction across the sight boundary. The
                // stationary target's final cell is outside the scout radius.
                let s = fog.session.as_ref().unwrap();
                let p = &s.sim.projectiles()[0];
                let (dx, dy) = s.sim.projectile_motion(p).unwrap();
                if fraction == 0. || s.sight().point(p.x + dx, p.y + dy) {
                    compare(&fog, &open);
                } else {
                    assert_eq!((p.x + dx, p.y + dy), s.sim.target_pos(target).unwrap());
                    assert_eq!(s.flight_layer().0[0].position, (p.x, p.y));
                }
                compare(&fog, &loaded);
                assert!(appearance::paint(&fog) == appearance::paint(&loaded));
                samples += 1;
            }
            for app in [&mut fog, &mut open, &mut loaded] {
                app.tick_session();
            }
            let bytes = |app: &App| snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            assert!(bytes(&fog) == bytes(&loaded));
        }
        assert!(samples > 16);
        let s = fog.session.as_ref().unwrap();
        assert!(s.sim.projectiles().is_empty());
        assert!(!snapshot::encode(s)
            .unwrap()
            .windows(6)
            .any(|s| s == b"\"aims\""));
        eprintln!("CONTINUITY line={line} samples={samples}");
    }
}

#[test]
fn a_hidden_turn_cannot_change_the_predicted_frame_until_it_is_seen() {
    let rules = missile();
    let mut first = scene(&rules, true, false, true);
    let target = start(&mut first, &rules);
    for i in 0..=30 {
        step(&mut first, target, i);
    }
    let mut second = reload(&first, &rules, false, true);
    let s = second.session.as_mut().unwrap();
    let mut state = serde_json::to_value(&s.sim).unwrap();
    let enemy = state["units"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|v| v["id"] == target)
        .unwrap();
    enemy["x"] = serde_json::to_value(Fix::from_int(22)).unwrap();
    enemy["y"] = serde_json::to_value(Fix::from_int(20)).unwrap();
    s.sim = serde_json::from_value(state).unwrap();
    assert!(s.sight().target_position(target).is_none());
    let actual = |app: &App| {
        let sim = &app.session.as_ref().unwrap().sim;
        sim.projectile_motion(&sim.projectiles()[0]).unwrap()
    };
    assert_ne!(actual(&first), actual(&second));
    for phase in [0., 0.2, 0.4, 0.6, 0.8, 1.] {
        for app in [&mut first, &mut second] {
            app.session.as_mut().unwrap().present_motion(phase);
        }
        compare(&first, &second);
        assert!(appearance::paint(&first) == appearance::paint(&second));
    }
    let s = second.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![12; s.kinds.len()]);
    assert!(s.sight().target_position(target).is_some());
    let a = &first.session.as_ref().unwrap().flight_layer().0[0];
    let b = &s.flight_layer().0[0];
    assert_ne!(a.motion, b.motion);
    assert_ne!(a.offset, b.offset);
}

#[test]
fn losing_the_shot_discards_the_old_aim() {
    let rules = missile();
    let mut fog = scene(&rules, true, false, false);
    let target = start(&mut fog, &rules);
    for i in 0..=30 {
        step(&mut fog, target, i);
    }
    let has_aim = |app: &App| {
        snapshot::encode(app.session.as_ref().unwrap())
            .unwrap()
            .windows(6)
            .any(|s| s == b"\"aims\"")
    };
    assert!(has_aim(&fog));
    fog.pending.push(Command::Remove { id: target + 1 });
    fog.tick_session();
    assert!(fog.session.as_ref().unwrap().flight_layer().0.is_empty());
    assert!(!has_aim(&fog));
    let id = fog.session.as_ref().unwrap().sim.next_id_peek();
    spot(&mut fog, 16, 17);
    fog.pending.push(Command::AssignOwner {
        id,
        owner: OWNER_PLAYER,
    });
    fog.tick_session();
    let s = fog.session.as_ref().unwrap();
    assert!(s.sight().target_position(target).is_none());
    let shot = &s.flight_layer().0[0];
    assert_eq!(shot.nose_fraction, 0.);
    assert!(!has_aim(&fog));
}

#[test]
fn unseen_destination_keeps_a_visible_heading_without_steering() {
    for line in [true, false] {
        let mut app = scene(ROCKET, true, line, false);
        let target = fire(&mut app, ROCKET);
        app.pending.push(Command::AssignOwner {
            id: target,
            owner: yr_sim::OWNER_ENEMY,
        });
        app.tick_session();
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        s.present_motion(0.75);
        let p = &s.sim.projectiles()[0];
        assert!(s.sight().target_position(target).is_none());
        let (shots, legs) = s.flight_layer();
        let shot = &shots[0];
        assert_eq!(shot.position, (p.x, p.y));
        assert_ne!(shot.motion.unwrap(), (0, 0));
        if line {
            let leg = legs.last().unwrap();
            assert_eq!(leg.to, shot.position);
            assert_eq!(
                shot.motion,
                Some(((p.x - leg.from.0).raw(), (p.y - leg.from.1).raw()))
            );
        }
        let mut loaded = reload(&app, ROCKET, line, false);
        loaded.session.as_mut().unwrap().present_motion(0.75);
        compare(&app, &loaded);
    }
}
