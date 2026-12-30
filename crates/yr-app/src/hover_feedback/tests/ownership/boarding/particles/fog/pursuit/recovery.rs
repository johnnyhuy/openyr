use super::*;

#[test]
fn the_arc_stays_continuous_when_the_target_returns() {
    let rules = missile();
    let proof = std::env::var_os("OPENYR_RETURN_PROOF");
    for (name, goal, rise, hit) in [
        ("pursuit", (21, 13), 0, 75),
        ("far", (22, 12), 0, 86),
        ("left", (21, 12), 0, 81),
        ("right", (22, 14), 0, 76),
        ("hill", (21, 13), 1, 75),
    ] {
        let (mut fog, id) = chase(&rules, false, true);
        let (mut control, _) = chase(&rules, false, true);
        for app in [&mut fog, &mut control] {
            let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
            grid.cell_mut(goal.0 as u16, goal.1 as u16).unwrap().height = rise;
            app.session.as_mut().unwrap().sim.set_terrain(grid);
        }
        let mut last = None;
        let mut prior: Option<f32> = None;
        let mut peak = 0.0f32;
        let mut correction = 0.0f32;
        for step in 0..=hit {
            // A fresh view at the moment of return gives the uncorrected
            // visible arc without changing sight or any simulation state.
            if step == 58 {
                let sim = control.session.take().unwrap().sim;
                control = scene(&rules, true, false, false);
                control.session.as_mut().unwrap().sim = sim;
            }
            for app in [&mut fog, &mut control] {
                move_and_spot(app, id, step, goal);
            }
            let s = fog.session.as_ref().unwrap();
            let hash = s.sim.state_hash();
            assert_eq!(hash, control.session.as_ref().unwrap().sim.state_hash());
            let enemy = s.sim.units().iter().find(|u| u.id == id).unwrap();
            assert_eq!(enemy.hp, if step == hit { 320 } else { 400 });
            if step == hit {
                assert!(s.sim.projectiles().is_empty());
                break;
            }
            if step < 54 {
                continue;
            }
            let seen = s.sight().target_position(id).is_some();
            assert_eq!(seen, step >= 58);
            // On the long route the missile crosses a gap between scouts.
            if name == "far" && (66..75).contains(&step) {
                assert!(s.flight_layer().0.is_empty());
                assert!(control
                    .session
                    .as_ref()
                    .unwrap()
                    .flight_layer()
                    .0
                    .is_empty());
                continue;
            }
            for n in 0..=4 {
                for app in [&mut fog, &mut control] {
                    app.session
                        .as_mut()
                        .unwrap()
                        .present_motion(n as f32 * 0.25);
                }
                let f = &fog.session.as_ref().unwrap().flight_layer().0[0];
                let reference = &control.session.as_ref().unwrap().flight_layer().0[0];
                assert_eq!(f.position, reference.position);
                assert_eq!(f.motion, reference.motion);
                if !(58..64).contains(&step) {
                    compare(&fog, &control);
                }
                let height = f.offset.1;
                if let Some(dir) = &proof {
                    let (x, y) = f.position;
                    eprintln!(
                        "RETURN {name} {step} {n} {seen} {height} {} {} {} {} {} {hash}",
                        reference.offset.1,
                        x.raw(),
                        y.raw(),
                        f.pitch,
                        f.nose_fraction
                    );
                    if name == "pursuit" && n < 4 {
                        let frame = appearance::paint(&fog);
                        let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                        let seq = (step - 54) * 4 + n;
                        std::fs::write(PathBuf::from(dir).join(format!("{seq:02}.png")), png)
                            .unwrap();
                    }
                }
                let pose = (f.position, f.offset, f.pitch, f.nose_fraction);
                if step == 58 && n == 0 {
                    assert_eq!(last, Some(pose), "{name}");
                    assert!((height - reference.offset.1).abs() > 3.);
                    correction = (height - prior.unwrap()).abs();
                }
                if (58..=64).contains(&step) {
                    peak = peak.max((height - prior.unwrap()).abs());
                }
                if step + 1 == hit && n == 4 {
                    assert_eq!(f.position, (Fix::from_int(goal.0), Fix::from_int(goal.1)));
                    assert_eq!(f.nose_fraction, 1.);
                    assert_eq!(f.offset, (0., 0.));
                }
                last = Some(pose);
                if n < 4 {
                    prior = Some(height);
                }
            }
        }
        eprintln!("ARC {name} quarter={correction} max={peak} hit={hit}");
        assert!(correction < 0.3 && peak < 1., "{name}");
    }
}

fn has_arc(app: &App) -> bool {
    snapshot::encode(app.session.as_ref().unwrap())
        .unwrap()
        .windows(6)
        .any(|s| s == b"\"arcs\"")
}

#[test]
fn a_saved_transition_survives_redraw_and_ends_on_schedule() {
    let rules = missile();
    let (mut app, id) = chase(&rules, false, true);
    for i in 0..=60 {
        advance(&mut app, id, i);
    }
    let s = app.session.as_mut().unwrap();
    let save = snapshot::encode(s).unwrap();
    let prefix = br#"{"cues":"#;
    let start = save
        .windows(prefix.len())
        .position(|w| w == prefix)
        .unwrap();
    let length = u16::from_le_bytes(save[start - 2..start].try_into().unwrap()) as usize;
    let mut data: serde_json::Value = serde_json::from_slice(&save[start..start + length]).unwrap();
    let good = data["arcs"][0].clone();
    assert_eq!(good[2], 2);
    for bad in [
        serde_json::json!([good, good]),
        serde_json::json!([[1, [256, 256], 0]]),
        serde_json::json!([[0, [-1, 256], 0]]),
        serde_json::json!([[0, [256, 256], 6]]),
        serde_json::json!(vec![good; 33]),
    ] {
        data["arcs"] = bad;
        let payload = serde_json::to_vec(&data).unwrap();
        let mut corrupt = save[..start - 2].to_vec();
        corrupt.extend(u16::try_from(payload.len()).unwrap().to_le_bytes());
        corrupt.extend(payload);
        corrupt.extend(&save[start + length..]);
        assert!(snapshot::restore(s, &corrupt).is_err());
        assert!(snapshot::encode(s).unwrap() == save);
    }
    let mut loaded = reload(&app, &rules, false, false);
    loaded.center_world_at((18., 16.), (456, 600));
    for i in 60..=65 {
        assert_eq!(has_arc(&app), i < 64);
        for phase in [0., 0.25, 0.5, 0.75, 1.] {
            for game in [&mut app, &mut loaded] {
                game.session.as_mut().unwrap().present_motion(phase);
            }
            compare(&app, &loaded);
            assert!(appearance::paint(&app) == appearance::paint(&loaded));
        }
        for game in [&mut app, &mut loaded] {
            game.tick_session();
        }
    }
}

#[test]
fn a_stationary_contact_needs_no_transition() {
    let rules = missile();
    let (mut app, id) = chase(&rules, false, true);
    for i in 0..=44 {
        if i == 36 {
            let scout = app.session.as_ref().unwrap().sim.next_id_peek();
            spot(&mut app, 19, 16);
            app.pending.push(Command::AssignOwner {
                id: scout,
                owner: OWNER_PLAYER,
            });
        }
        step(&mut app, id, i);
        let s = app.session.as_ref().unwrap();
        if i >= 28 {
            assert_eq!(s.sight().target_position(id).is_some(), i >= 36);
        }
        assert!(!has_arc(&app));
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(u.hp, if i == 44 { 320 } else { 400 });
    }
}

#[test]
fn return_on_the_last_step_still_lands_on_the_target() {
    let rules = missile();
    let (mut app, id) = chase(&rules, false, true);
    for i in 0..=74 {
        // Keep the approach in view and delay the last scout until just
        // before impact. The extra scout cannot see the target's cell.
        if i == 57 {
            let scout = app.session.as_ref().unwrap().sim.next_id_peek();
            spot(&mut app, 18, 13);
            app.pending.push(Command::AssignOwner {
                id: scout,
                owner: OWNER_PLAYER,
            });
        }
        let command = match i {
            58 => 0,
            74 => 58,
            _ => i,
        };
        advance(&mut app, id, command);
        if i >= 57 {
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.sight().target_position(id).is_some(), i == 74, "step {i}");
            assert_eq!(s.flight_layer().0.len(), 1, "step {i}");
        }
    }
    assert!(has_arc(&app));
    let s = app.session.as_mut().unwrap();
    s.present_motion(1.);
    let f = &s.flight_layer().0[0];
    assert_eq!(Some(f.position), s.sight().target_position(id));
    assert_eq!(f.offset, (0., 0.));
    assert_eq!(f.nose_fraction, 1.);
    app.tick_session();
    assert!(!has_arc(&app));
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.projectiles().is_empty());
    assert_eq!(s.sim.units().iter().find(|u| u.id == id).unwrap().hp, 320);
}
