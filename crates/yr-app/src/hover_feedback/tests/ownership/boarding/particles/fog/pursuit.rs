use super::*;

fn advance(app: &mut App, id: u32, step: usize) {
    move_and_spot(app, id, step, (21, 13));
}

fn move_and_spot(app: &mut App, id: u32, step: usize, goal: (i32, i32)) {
    match step {
        1 => app.pending.push(Command::Remove { id: id - 1 }),
        18 => {
            app.pending.push(Command::Remove { id: id + 2 });
            app.pending.push(Command::Move {
                id,
                x: Fix::from_int(goal.0),
                y: Fix::from_int(goal.1),
            });
        }
        28 | 36 | 58 => {
            let scout = app.session.as_ref().unwrap().sim.next_id_peek();
            let (x, y) = match step {
                28 => (18, 16),
                36 => (19, 15),
                _ => goal,
            };
            spot(app, x, y);
            app.pending.push(Command::AssignOwner {
                id: scout,
                owner: OWNER_PLAYER,
            });
        }
        _ => (),
    }
    app.tick_session();
}

fn chase(rules: &str, line: bool, fog: bool) -> (App, u32) {
    let mut app = scene(rules, fog, line, false);
    app.center_world_at((18., 16.), (456, 600));
    let id = start(&mut app, rules);
    (app, id)
}

#[test]
fn visible_flight_past_a_lost_target_never_points_or_slides_backwards() {
    let mut broken = Vec::new();
    let slow = ROCKET.replace("Speed=18", "Speed=8");
    for (name, rules, line) in [
        ("missile", missile(), false),
        (
            "powered",
            missile().replace(
                "ParcelType=Parcel",
                "ParcelType=Parcel\nParcelAcceleration=1.5",
            ),
            false,
        ),
        ("trail", slow.clone(), true),
        ("shell", slow, false),
    ] {
        let (mut app, id) = chase(&rules, line, true);
        let (mut open, _) = chase(&rules, line, false);
        let proof = std::env::var_os("OPENYR_PURSUIT_PROOF").filter(|_| name == "missile");
        let mut hit = None;
        let mut previous = None;
        let mut last_height: Option<f32> = None;
        let mut count = 0;
        let mut backwards = 0;
        let mut wrong = 0;
        for index in 0..100 {
            advance(&mut app, id, index);
            advance(&mut open, id, index);
            let s = app.session.as_ref().unwrap();
            assert_eq!(
                s.sim.state_hash(),
                open.session.as_ref().unwrap().sim.state_hash()
            );
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            if u.hp < 400 {
                assert_eq!(u.hp, 320);
                hit.get_or_insert(index);
            }
            let hidden = s.sight().target_position(id).is_none();
            let body = s.sim.projectiles().first().copied();
            let visible = body.is_some_and(|p| s.sight().point(p.x, p.y));
            if let Some(p) = body {
                if proof.is_some() {
                    eprintln!(
                        "CHASE {index} {} {} {hidden} {visible} {} {}",
                        u.x.raw(),
                        p.x.raw(),
                        s.flight_layer()
                            .0
                            .first()
                            .and_then(|v| v.motion)
                            .map_or(0, |d| d.0),
                        s.sim.state_hash()
                    );
                }
            }
            let visible_shot = body.filter(|_| visible);
            let observed = visible_shot
                .zip(previous)
                .map(|(p, (x, y))| (p.x - x, p.y - y));
            previous = visible_shot.map(|p| (p.x, p.y));
            if visible {
                if (18..58).contains(&index) {
                    assert!(hidden, "early sight on {index}");
                } else if index >= 58 {
                    assert!(!hidden);
                    if body.unwrap().launch.is_none() || index >= 64 {
                        compare(&app, &open);
                    }
                }
            }
            let mut prior = None;
            for (n, fraction) in [0., 0.25, 0.5, 0.75].into_iter().enumerate() {
                let s = app.session.as_mut().unwrap();
                s.present_motion(fraction);
                // During loss of sight, the known range still sets the
                // altitude. On return, steering follows the visible target
                // immediately while the two height estimates converge.
                if name == "missile" && (43..58).contains(&index) {
                    let f = &s.flight_layer().0[0];
                    let (x, y) = (
                        f.position.0.raw() as f32 / 256.,
                        f.position.1.raw() as f32 / 256.,
                    );
                    let flown = (x - 15.).hypot(y - 19.);
                    let left = (18. - x).hypot(16. - y);
                    let peak = yr_render::firing_offset(0, [0, 0, 512]).1;
                    let expected = peak * (1. - (flown / (flown + left)).powi(2));
                    assert!((f.offset.1 - expected).abs() < 0.001);
                    if let Some(last) = last_height {
                        assert!((f.offset.1 - last).abs() < 3.);
                    }
                    last_height = Some(f.offset.1);
                }
                if index == 58 {
                    open.session.as_mut().unwrap().present_motion(fraction);
                    if n == 0 {
                        if let Some(last) = last_height {
                            eprintln!(
                                "REVEAL correction={}",
                                (s.flight_layer().0[0].offset.1 - last).abs()
                            );
                        }
                    }
                    if body.unwrap().launch.is_some() {
                        let frame = &s.flight_layer().0[0];
                        let other = &open.session.as_ref().unwrap().flight_layer().0[0];
                        assert_eq!(frame.position, other.position);
                        assert_eq!(frame.motion, other.motion);
                    } else {
                        compare(&app, &open);
                    }
                } else if let Some(p) = visible_shot.filter(|p| hidden && p.x >= Fix::from_int(18))
                {
                    let (shots, _) = s.flight_layer();
                    let f = &shots[0];
                    let dx = f.motion.unwrap().0;
                    let (mx, my) = observed.unwrap();
                    assert_eq!(f.motion, Some((mx.raw(), my.raw())), "{name} at {index}");
                    if let Some(tip) = &f.tip {
                        assert!(line);
                        assert_eq!(tip.from, (p.x, p.y));
                        assert_eq!(tip.to, f.position);
                        assert_eq!(tip.offsets[1], f.offset);
                    }
                    count += 1;
                    wrong += usize::from(dx <= 0);
                    backwards += usize::from(
                        f.position.0 < p.x || prior.is_some_and(|old| f.position.0 < old),
                    );
                    prior = Some(f.position.0);
                    if proof.is_some() {
                        eprintln!(
                            "POSE {index} {n} {} {} {} {}",
                            p.x.raw(),
                            f.position.0.raw(),
                            dx,
                            f.pitch
                        );
                    }
                }
                if let Some(dir) = proof
                    .as_ref()
                    .filter(|_| (37..=76).contains(&index) && n % 2 == 0)
                {
                    let frame = appearance::paint(&app);
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                    let seq = 2 * (index - 37) + n / 2;
                    std::fs::write(PathBuf::from(dir).join(format!("{seq:02}.png")), png).unwrap();
                }
            }
        }
        eprintln!(
            "PURSUIT {name} samples={count} reversed={wrong} backwards={backwards} hit={hit:?}"
        );
        if name == "missile" {
            assert_eq!((count, hit), (60, Some(75)));
        } else if name == "powered" {
            assert_eq!((count, hit), (52, Some(76)));
        } else {
            assert_eq!((count, hit), (104, Some(69)));
        }
        if count < 8 || wrong != 0 || backwards != 0 || hit.is_none() {
            broken.push(name);
        }
    }
    assert!(broken.is_empty(), "{broken:?}");
}

#[test]
fn pursuit_reloads_without_reading_hidden_orders_and_clears_on_sight_change() {
    let slow = ROCKET.replace("Speed=18", "Speed=8");
    for (rules, line) in [(missile(), false), (slow.clone(), true), (slow, false)] {
        let (mut app, id) = chase(&rules, line, true);
        for index in 0..=50 {
            advance(&mut app, id, index);
        }
        let has_leg = |app: &App| {
            snapshot::encode(app.session.as_ref().unwrap())
                .unwrap()
                .windows(6)
                .any(|w| w == b"\"legs\"")
        };
        assert!(has_leg(&app));
        let mut restored = reload(&app, &rules, line, false);
        restored.center_world_at((18., 16.), (456, 600));
        let mut diverted = reload(&app, &rules, line, false);
        diverted.center_world_at((18., 16.), (456, 600));
        let s = diverted.session.as_mut().unwrap();
        let mut data = serde_json::to_value(&s.sim).unwrap();
        let target = data["units"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|u| u["id"] == id)
            .unwrap();
        target["y"] = serde_json::to_value(Fix::from_int(20)).unwrap();
        s.sim = serde_json::from_value(data).unwrap();
        assert!(s.sight().target_position(id).is_none());
        let motion = |app: &App| {
            let sim = &app.session.as_ref().unwrap().sim;
            sim.projectile_motion(&sim.projectiles()[0])
        };
        assert_ne!(motion(&app), motion(&diverted));
        for step in 50..=58 {
            for phase in [0., 0.25, 0.5, 0.75, 1.] {
                for game in [&mut app, &mut restored, &mut diverted] {
                    game.session.as_mut().unwrap().present_motion(phase);
                }
                compare(&app, &restored);
                assert!(appearance::paint(&app) == appearance::paint(&restored));
                if step == 50 {
                    compare(&app, &diverted);
                    assert!(appearance::paint(&app) == appearance::paint(&diverted));
                }
            }
            if step < 58 {
                advance(&mut app, id, step + 1);
                advance(&mut restored, id, step + 1);
            }
        }
        assert!(!has_leg(&app));
        assert!(!has_leg(&restored));
        for scout in [id + 1, id + 3, id + 4, id + 5] {
            diverted.pending.push(Command::Remove { id: scout });
        }
        diverted.tick_session();
        assert!(!has_leg(&diverted));
    }
}

mod recovery;
