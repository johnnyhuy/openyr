use super::*;
use yr_sim::Event;

/// From 200 to a target due east takes 24 steps of 5.
const TURN: u64 = 24;

/// Every launch happens on tick `TURN + 2`. A gun that starts on target gets
/// its order then, the others have to turn first.
fn launch(mode: &str, facing: u8) -> (App, u32) {
    let (mut app, id) = battery(mode, true);
    app.pending.push(Command::SetMapUnitFacing { id, facing });
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.sim.drain_events();
    let order = if facing == 64 { TURN } else { 1 };
    for step in 1..=TURN {
        assert_eq!(s.sim.drain_events(), [], "step {step}");
        let attack = Command::Attack { id, target: id + 1 };
        s.step(if step == order {
            std::slice::from_ref(&attack)
        } else {
            &[]
        });
    }
    let events = s.sim.drain_events();
    let [Event::Fired {
        shooter, target, ..
    }, Event::ProjectileMoved { .. }] = events.as_slice()
    else {
        panic!("expected release and first step, got {events:?}")
    };
    assert_eq!((*shooter, *target), (id, id + 1));
    (app, id)
}

#[test]
fn fixed_gun_faces_the_shot_from_the_first_display_sample() {
    let (mut app, id) = launch("no", 200);
    let (mut aligned, _) = launch("no", 64);
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut errors = Vec::new();
    assert!(snapshot::encode(aligned.session.as_ref().unwrap()).unwrap() == saved);
    for step in 0..=4 {
        let phase = step as f32 / 4.;
        aligned.session.as_mut().unwrap().present_motion(phase);
        let s = app.session.as_mut().unwrap();
        s.present_motion(phase);
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let tick = s.sim.tick();
        let facing = s.animations.pose(u).1;
        let (shots, trails) = s.flight_layer();
        let [shot] = shots.as_slice() else {
            panic!("one travelling round")
        };
        let muzzle = yr_render::firing_offset(64, [150, 0, 80]);
        assert_eq!((u.facing, u.weapon_facing(), u.shots), (64, 64, 1));
        assert_eq!(s.animations.turret_pose(u), None);
        if step == 0 {
            assert_eq!(shot.position, (u.x, u.y));
            assert_eq!(shot.offset, muzzle);
        } else {
            let mut end = ((u.x, u.y), muzzle);
            for line in trails.iter().chain(&shot.tip) {
                assert_eq!((line.from, line.offsets[0]), end);
                end = (line.to, line.offsets[1]);
            }
            assert_eq!(end, (shot.position, shot.offset));
            assert!(shot.position.0 > u.x);
        }
        let frame = appearance::paint(&app);
        let expected = appearance::paint(&aligned);
        let hits = app.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        let picks = hits
            .ids()
            .iter()
            .zip(aligned.object_hits.borrow().ids())
            .filter(|(a, b)| a != b)
            .count();
        let pixels = frame
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        println!("tick {tick} phase {phase} body {facing} weapon 64 differing pixels {pixels} picks {picks}");
        capture(&frame, step);
        assert!(snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
        if facing != 64 || pixels != 0 || picks != 0 {
            errors.push((tick, phase, facing, pixels, picks));
        }
    }
    assert!(
        errors.is_empty(),
        "tick, phase, body, pixels, picks {errors:?}"
    );
}

fn capture(frame: &[u8], step: u64) {
    if let Some(out) = std::env::var_os("OPENYR_RELEASE_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join(format!("release-{step:02}.png")),
            yr_render::png::encode_rgba(SIZE.0, SIZE.1, frame),
        )
        .unwrap();
    }
}

#[test]
fn release_keeps_the_turret_independent_and_damage_on_the_contact_tick() {
    for mode in ["no", "yes"] {
        check_flight(mode);
    }
}

fn check_flight(mode: &str) {
    let (mut app, id) = launch(mode, 200);
    let (mut restored, _) = battery(mode, true);
    restored.pending.clear();
    let s = app.session.as_mut().unwrap();
    let save = snapshot::encode(s).unwrap();
    snapshot::restore(restored.session.as_mut().unwrap(), &save).unwrap();
    if mode == "yes" {
        for phase in [0., 0.25, 0.5, 0.75, 1.] {
            s.present_motion(phase);
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            assert_eq!(s.animations.pose(u).1, 200);
            assert_eq!(s.animations.turret_pose(u), Some(64));
        }
    }
    // Five cells at 18 * 4 leptons per tick take 18 steps including release.
    let launched = s.sim.tick();
    assert_eq!(launched, TURN + 2);
    for tick in 4..=21 {
        let s = app.session.as_mut().unwrap();
        let copy = restored.session.as_mut().unwrap();
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.sim.tick(), launched + tick - 3);
        let events = s.sim.drain_events();
        assert_eq!(events, copy.sim.drain_events());
        assert!(snapshot::encode(s).unwrap() == snapshot::encode(copy).unwrap());
        let target = s.sim.units().iter().find(|u| u.id == id + 1).unwrap();
        assert_eq!(target.hp, if tick < 20 { 400 } else { 320 });
        if tick == 20 {
            let [Event::ProjectileMoved { .. }, Event::Impact { target: impact, .. }, Event::Hit {
                target: hit,
                damage,
                ..
            }] = events.as_slice()
            else {
                panic!("expected final step, contact and hit, got {events:?}")
            };
            assert_eq!((*impact, *hit, *damage), (id + 1, id + 1, 80));
        }
        assert_eq!(s.sim.projectiles().is_empty(), tick >= 20);
        if tick < 20 {
            assert_eq!(s.vehicle_tilt(id + 1), [0; 2]);
        }
        if tick == 21 {
            assert_ne!(s.vehicle_tilt(id + 1), [0; 2]);
        }
        if mode == "no" && std::env::var_os("OPENYR_RELEASE_PROOF").is_some() {
            s.present_motion(0.);
            capture(&appearance::paint(&app), tick + 1);
        }
    }
}
