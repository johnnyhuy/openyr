use super::*;

#[test]
fn raised_line_follows_the_missile_through_turns_fade_and_reload() {
    let rules = SPAWNED.replace("Speed=18", "Speed=8");
    let scene = |line| height::scene_at(line, true, &rules, [1, 4, 2]);
    let mut app = scene(true);
    let mut plain = scene(false);
    let mut loaded = scene(true);
    let target = fire(&mut app, &rules);
    assert_eq!(fire(&mut plain, &rules), target);
    let mut previous = None;
    let mut contact = None;
    let mut samples = 0;
    for index in 0..70 {
        for a in [&mut app, &mut plain] {
            if index == 1 {
                a.pending.push(Command::Destroy { id: target - 1 });
            }
            if index == 16 {
                a.pending.push(Command::Move {
                    id: target,
                    x: Fix::from_int(19),
                    y: Fix::from_int(16),
                });
            }
            a.tick_session();
        }
        let s = app.session.as_mut().unwrap();
        let tick = s.sim.tick();
        let reference = plain.session.as_ref().unwrap();
        assert_eq!(s.sim.state_hash(), reference.sim.state_hash());
        let (shots, lines) = s.flight_layer();
        assert!(reference.flight_layer().1.is_empty());
        let bodies = |s: &yr_app::session::Session| {
            s.flight_layer()
                .0
                .into_iter()
                .map(|p| (p.position, p.offset, p.pitch))
                .collect::<Vec<_>>()
        };
        assert_eq!(bodies(s), bodies(reference));
        for pair in lines.windows(2) {
            assert_eq!(pair[0].to, pair[1].from);
            assert_eq!(pair[0].offsets[1], pair[1].offsets[0], "join at {tick}");
        }
        if let Some(leg) = lines.last().filter(|leg| leg.born == tick) {
            assert_eq!(
                Some((leg.from, leg.offsets[0])),
                previous,
                "start at {tick}"
            );
            if let Some(p) = shots.first() {
                assert_eq!(
                    (leg.to, leg.offsets[1]),
                    (p.position, p.offset),
                    "end at {tick}"
                );
            } else {
                assert_eq!(leg.offsets[1], (0., 0.));
                contact = Some(tick);
            }
        }
        previous = shots.first().map(|p| (p.position, p.offset));
        if index == 26 {
            assert!(lines.first().unwrap().born > 8);
            let mut copy = loaded.session.take().unwrap();
            snapshot::restore(&mut copy, &snapshot::encode(s).unwrap()).unwrap();
            loaded.install_session(copy);
        } else if index > 26 {
            loaded.tick_session();
        }
        if index >= 26 {
            let other = loaded.session.as_ref().unwrap();
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                appearance::paint(&app) == appearance::paint(&loaded),
                "reload at {tick}"
            );
        }
        let s = app.session.as_mut().unwrap();
        for fraction in [0.25, 0.5, 0.9] {
            s.present_motion(fraction);
            let (sample, _) = s.flight_layer();
            if let Some(shot) = sample.first() {
                if let Some(tip) = shot.tip {
                    assert_eq!(
                        Some((tip.from, tip.offsets[0])),
                        previous,
                        "tip start at {tick}"
                    );
                    assert_eq!((tip.to, tip.offsets[1]), (shot.position, shot.offset));
                    samples += 1;
                }
            }
        }
    }
    assert!(contact.is_some() && samples > 75);
    assert!(app.session.as_ref().unwrap().particles.trails.is_empty());
}

#[test]
fn a_pair_with_no_lift_delay_starts_at_each_firing_point() {
    let rules = SPAWNED
        .replace("PauseFrames=2", "PauseFrames=0")
        .replace("TiltFrames=4", "TiltFrames=0")
        .replace(
            "Spawns=Parcel",
            "Spawns=Parcel\nSpawnsNumber=2\nSpawnRegenRate=90\nSpawnReloadRate=3",
        )
        .replace("ROF=240", "ROF=240\nBurst=2");
    let mut app = rocket_with_art(true, "[MTNK]\nPrimaryFireFLH=80,60,95\n", &rules);
    fire(&mut app, &rules);
    let mut starts = Vec::new();
    for step in 0..26 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let (shots, lines) = s.flight_layer();
        let legs = lines
            .iter()
            .filter(|l| l.born == s.sim.tick())
            .collect::<Vec<_>>();
        // The first has come down before the second leaves.
        let flying = !(16..20).contains(&step);
        assert_eq!(legs.len(), usize::from(flying), "{step}");
        for (shot, leg) in shots.iter().zip(legs) {
            assert_eq!((leg.to, leg.offsets[1]), (shot.position, shot.offset));
            if leg.from == (Fix::from_int(15), Fix::from_int(19)) {
                assert!(leg.offsets[0].1 < -30.);
                starts.push(leg.offsets[0].0);
            }
        }
    }
    assert_eq!(starts.len(), 2);
    assert_ne!(starts[0], starts[1]);
}

#[test]
fn a_missile_line_never_bridges_a_hidden_step() {
    let mut app = rocket_with_art(true, "", SPAWNED);
    fire(&mut app, SPAWNED);
    for _ in 0..11 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    assert!(!s.flight_layer().1.is_empty());
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.explored_terrain_fog = true;
    s.present_motion(0.75);
    assert!(s.flight_layer().0[0].tip.is_none());
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.flight_layer().0.is_empty());
    assert!(s.flight_layer().1.iter().all(|l| l.born < s.sim.tick()));
}
