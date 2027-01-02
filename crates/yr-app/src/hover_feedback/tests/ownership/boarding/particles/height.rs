use super::*;

type Position = (Fix, Fix);

pub(super) fn scene_at(line: bool, muzzle: bool, rules: &str, heights: [u8; 3]) -> App {
    let art = if muzzle {
        "[MTNK]\nPrimaryFireFLH=150,0,100\n"
    } else {
        ""
    };
    let mut app = rocket_with_art(line, art, rules);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    for x in 0..32 {
        for y in 0..32 {
            grid.cell_mut(x, y).unwrap().height = heights[if x < 16 {
                0
            } else if x < 18 {
                1
            } else {
                2
            }];
        }
    }
    app.session.as_mut().unwrap().sim.set_terrain(grid);
    app
}

fn projected_y(app: &App, pos: Position, offset: (f32, f32)) -> f32 {
    let map = app.map.as_ref().unwrap();
    let terrain = app.session.as_ref().unwrap().sim.terrain();
    yr_app::interaction::ground_point(
        map,
        terrain,
        (pos.0.raw() as f32 / 256., pos.1.raw() as f32 / 256.),
    )
    .1 + offset.1
}

#[test]
fn airborne_shots_ignore_the_strip_between_level_endpoints() {
    let slow = ROCKET.replace("Speed=18", "Speed=8");
    let mut failures = Vec::new();
    for (name, line, muzzle, rules) in [
        ("line", true, true, slow.as_str()),
        ("shell", false, true, &slow),
        ("plain", true, false, &slow),
        ("round", false, false, &slow),
        ("payload", false, true, SPAWNED),
    ] {
        let mut flat = scene_at(line, muzzle, rules, [0; 3]);
        let mut raised = scene_at(line, muzzle, rules, [0, 2, 0]);
        let target = fire(&mut flat, rules);
        assert_eq!(fire(&mut raised, rules), target);
        let mut frames = 0;
        let mut samples = 0;
        let mut errors = 0;
        let mut worst = 0_f32;
        let mut hit = None;
        let proof = std::env::var_os("OPENYR_HEIGHT_PROOF").filter(|_| name == "line");
        for index in 0..51 {
            for app in [&mut raised, &mut flat] {
                if index == 1 {
                    app.pending.push(Command::Destroy { id: target - 1 });
                }
                app.tick_session();
            }
            let hp = |app: &App| {
                app.session
                    .as_ref()
                    .unwrap()
                    .sim
                    .units()
                    .iter()
                    .find(|u| u.id == target)
                    .unwrap()
                    .hp
            };
            assert_eq!(hp(&flat), hp(&raised));
            if hp(&flat) < 400 {
                hit.get_or_insert(index);
            }
            if let Some(dir) = &proof {
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(&raised));
                std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            }
            if appearance::paint(&flat) != appearance::paint(&raised) {
                frames += 1;
            }
            for phase in [0., 0.25, 0.5, 0.75, 1.] {
                let sample = |app: &mut App| {
                    let s = app.session.as_mut().unwrap();
                    s.present_motion(phase);
                    s.flight_layer()
                };
                let (a, lines) = sample(&mut flat);
                let (b, other) = sample(&mut raised);
                assert_eq!((a.len(), lines.len()), (b.len(), other.len()));
                for (first, second) in lines.iter().zip(other.iter()) {
                    for (i, p) in [first.from, first.to].into_iter().enumerate() {
                        let delta = projected_y(&flat, p, first.offsets[i])
                            - projected_y(&raised, p, second.offsets[i]);
                        worst = worst.max(delta.abs());
                    }
                }
                for (first, second) in a.iter().zip(b.iter()) {
                    assert_eq!(first.position, second.position);
                    let y = projected_y(&flat, first.position, first.offset);
                    let other = projected_y(&raised, second.position, second.offset);
                    worst = worst.max((y - other).abs());
                    samples += 1;
                    errors += usize::from((y - other).abs() > 0.001);
                    if proof.is_some() && phase == 0. {
                        eprintln!("FLIGHT {index} {} {y} {other}", first.position.0.raw());
                    }
                }
            }
        }
        eprintln!("HEIGHT {name} {errors}/{samples} max={worst} frames={frames} hit={hit:?}");
        assert!(samples > 30 && hit.is_some());
        if frames != 0 || worst > 0.001 {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

// Both ends are above the valley. The launcher sits halfway up a ramp
// and is gone before the oldest visible segment expires. Its locomotor keeps
// it level there, so only the ground makes a difference.
#[test]
fn ramp_launch_reaches_the_lower_bank_after_fading_and_reload() {
    let slow = ROCKET.replace("Speed=18", "Speed=8");
    for (line, rules) in [(true, slow.as_str()), (false, &slow), (false, SPAWNED)] {
        let rules = &rules.replace("{4A582741", "{4A582747");
        let scene = |above: bool| {
            let mut app = scene_at(line, true, rules, if above { [2, 0, 1] } else { [0; 3] });
            if above {
                let sim = &mut app.session.as_mut().unwrap().sim;
                let mut grid = sim.terrain().unwrap().clone();
                grid.cell_mut(15, 18).unwrap().ramp = 1;
                sim.set_terrain(grid);
            }
            app
        };
        let mut flat = scene(false);
        let mut valley = scene(true);
        let mut resumed = scene(true);
        for app in [&mut flat, &mut valley] {
            fire(app, rules);
            let Command::Spawn { x, y, .. } = &mut app.pending[0] else {
                panic!("missing launcher")
            };
            *x = Fix::from_int(15) + Fix::from_raw(128);
            *y = Fix::from_int(18) + Fix::from_raw(128);
        }
        let mut seen = 0;
        for index in 0..44 {
            for app in [&mut flat, &mut valley] {
                if index == 1 {
                    let id = app
                        .session
                        .as_ref()
                        .unwrap()
                        .sim
                        .units()
                        .iter()
                        .find(|u| u.shots == 1)
                        .unwrap()
                        .id;
                    app.pending.push(Command::Destroy { id });
                }
                app.tick_session();
            }
            let s = valley.session.as_ref().unwrap();
            if index == 15 {
                let mut other = resumed.session.take().unwrap();
                snapshot::restore(&mut other, &snapshot::encode(s).unwrap()).unwrap();
                resumed.install_session(other);
            } else if index > 15 {
                resumed.tick_session();
            }
            if index >= 15 {
                let copy = resumed.session.as_ref().unwrap();
                assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
                assert!(
                    snapshot::encode(copy).unwrap() == snapshot::encode(s).unwrap(),
                    "save {index}"
                );
                assert!(
                    appearance::paint(&valley) == appearance::paint(&resumed),
                    "frame {index}"
                );
            }
            let (control, old_lines) = flat.session.as_ref().unwrap().flight_layer();
            let (flight, lines) = s.flight_layer();
            let check = |p: Position, a, b| {
                let fraction = (p.0.raw() as f32 / 256. - 15.5) / 2.5;
                let expected = 15. * (2.5 - 1.5 * fraction);
                let lift = projected_y(&flat, p, a) - projected_y(&valley, p, b);
                assert!(
                    (lift - expected).abs() < 0.001,
                    "step {index} at {p:?}, lift {lift} expected {expected}"
                );
            };
            assert_eq!(
                (flight.len(), lines.len()),
                (control.len(), old_lines.len())
            );
            for (first, shot) in control.iter().zip(flight.iter()) {
                check(shot.position, first.offset, shot.offset);
                seen += 1;
            }
            for (first, leg) in old_lines.iter().zip(lines.iter()) {
                check(leg.from, first.offsets[0], leg.offsets[0]);
                check(leg.to, first.offsets[1], leg.offsets[1]);
            }
            if line && index == 15 {
                assert!(lines.first().unwrap().from.0 > Fix::from_int(15) + Fix::from_raw(128));
            }
        }
        assert!(seen > 10);
    }
}

#[test]
fn a_sight_gap_breaks_the_launch_grade() {
    for line in [true, false] {
        let mut app = scene_at(line, true, ROCKET, [1, 2, 1]);
        launch_rocket(&mut app);
        for _ in 0..5 {
            app.tick_session();
        }
        let s = app.session.as_mut().unwrap();
        assert_ne!(s.flight_layer().0[0].offset, (0., 0.));
        s.sim.enable_exploration(vec![1; s.kinds.len()]);
        s.explored_terrain_fog = true;
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert!(s.flight_layer().0.is_empty());
        s.sim.enable_exploration(vec![8; s.kinds.len()]);
        let (shots, _) = s.flight_layer();
        assert_eq!(shots[0].offset, (0., 0.));
    }
}
