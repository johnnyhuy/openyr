use super::*;

mod corners;
mod edge_zoom;
mod queued;
mod zoom;

fn route(hz: u32) -> (App, u32) {
    let (mut app, id) = timed_route(hz);
    app.menu.settings.scroll = 3;
    app.menu.edge_scroll = true;
    app.pointer.inside = false;
    app.selected.clear();
    app.view.zoom = 1. / 1.1;
    (app, id)
}

fn present(app: &mut App, wake: Instant) {
    let sample = app.frame_sample(wake).unwrap();
    app.present_match_frame(sample);
}

fn start(app: &mut App, at: Instant, edge: bool) {
    app.pan_input_at(at, |app| {
        if edge {
            app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W - 1), 300.));
        } else {
            key(app, KeyCode::ArrowRight, ElementState::Pressed);
        }
    });
}

#[test]
fn fresh_pan_after_a_gap_matches_regular_redraws() {
    check_recovery(Pan::Arrow);
    check_recovery(Pan::Edge);
}

#[test]
fn arrow_continuing_an_edge_pan_preserves_elapsed_time() {
    check_recovery(Pan::EdgeToArrow);
}

#[test]
fn held_arrow_keeps_travel_when_a_second_key_taps_within_one_step() {
    check_recovery(Pan::ArrowTap);
}

#[test]
fn held_edge_keeps_travel_when_the_pointer_returns_within_one_step() {
    check_recovery(Pan::EdgeReturn);
}

#[derive(Debug)]
enum Pan {
    Arrow,
    Edge,
    EdgeToArrow,
    ArrowTap,
    EdgeReturn,
}

fn change_pan(app: &mut App, pan: &Pan, at: Instant) {
    let first = at - Duration::from_millis(2);
    match pan {
        Pan::ArrowTap => {
            let key = PhysicalKey::Code(KeyCode::ArrowDown);
            app.window_key_at(first, key, ElementState::Pressed, None, false, false);
            assert_eq!(app.keyboard_pan(), (1., 1.));
            app.window_key_at(at, key, ElementState::Released, None, false, false);
            assert_eq!(app.keyboard_pan(), (1., 0.));
        }
        Pan::EdgeReturn => {
            let x = f64::from(SIZE.0 - SIDEBAR_W - 16);
            app.pan_input_at(first, |app| app.pointer_moved((x, 300.)));
            assert!(app.edge_scroll(SIZE).is_none());
            start(app, at, true);
        }
        Pan::Edge => start(app, at, true),
        Pan::Arrow | Pan::EdgeToArrow => start(app, at, false),
    }
}

fn leftmost_pick(app: &App, id: u32) -> usize {
    app.object_hits
        .borrow()
        .ids()
        .iter()
        .enumerate()
        .filter_map(|(i, &hit)| (hit == id).then_some(i % SIZE.0 as usize))
        .min()
        .unwrap()
}

fn check_recovery(pan: Pan) {
    // The 100 Hz trace in #1342 skipped display steps 17 through 23.
    let (mut regular, id) = route(100);
    let (mut late, _) = route(100);
    let a = regular.last_tick;
    let b = late.last_tick;
    let period = late.display_period;
    let held = !matches!(pan, Pan::Arrow | Pan::Edge);
    if held {
        // Keep the moving vehicle on screen through eleven steps of panning.
        for app in [&mut regular, &mut late] {
            app.view.cam_x -= 90. / app.view.zoom;
        }
    }
    let origin = late.view.cam_x;
    for i in 0..=16 {
        if held && i == 14 {
            let edge = !matches!(pan, Pan::ArrowTap);
            start(&mut regular, a + period * i, edge);
            start(&mut late, b + period * i, edge);
        }
        present(&mut regular, a + period * i);
        present(&mut late, b + period * i);
    }
    for i in 17..24 {
        present(&mut regular, a + period * i);
    }
    let input = Duration::from_micros(243_790);
    change_pan(&mut regular, &pan, a + input);
    let clocks = (late.last_tick, late.next_frame);
    change_pan(&mut late, &pan, b + input);
    assert_eq!(clocks, (late.last_tick, late.next_frame));
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    for (step, wake) in [(24, input), (25, Duration::from_micros(254_854))] {
        present(&mut regular, a + wake);
        present(&mut late, b + wake);
        regular.compose_at(&mut expected, SIZE.0, SIZE.1, a + wake);
        late.compose_at(&mut actual, SIZE.0, SIZE.1, b + wake);
        capture_at(&regular, &format!("pan-{pan:?}-steady-{step}"), a + wake);
        capture_at(&late, &format!("pan-{pan:?}-{step}"), b + wake);
        let pose = |app: &App| {
            let session = app.session.as_ref().unwrap();
            let unit = session.sim.units().iter().find(|u| u.id == id).unwrap();
            (session.sim.state_hash(), session.animations.pose(unit))
        };
        assert_eq!(pose(&regular), pose(&late));
        let distance = (late.view.cam_x - origin) * late.view.zoom;
        let tick = late.session.as_ref().unwrap().sim.tick();
        println!(
            "step {step} tick {tick} {pan:?} pan {distance:.3} px, left pick {} regular {}",
            leftmost_pick(&late, id),
            leftmost_pick(&regular, id)
        );
        let first_step = if held { 14 } else { 24 };
        assert!((distance - (step + 1 - first_step) as f32 * 6.).abs() < 0.01);
        assert_eq!(regular.view.cam_x, late.view.cam_x);
        assert_eq!(regular.view.cam_y, late.view.cam_y);
        assert_eq!(regular.accum, late.accum);
        assert_eq!(regular.pending, late.pending);
        assert!(actual == expected);
        let hits = late.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        assert!(hits.ids() == regular.object_hits.borrow().ids());
    }
}

#[test]
fn brief_pan_changes_respect_step_boundaries_and_the_zoom_budget() {
    for hz in [60, 100, 120, 144, 240] {
        for pan in [Pan::ArrowTap, Pan::EdgeReturn] {
            for same_step in [true, false] {
                let (mut app, _) = route(hz);
                let t = app.last_tick;
                let period = app.display_period;
                present(&mut app, t);
                let origin = app.camera.origin(&app.view);
                let old_zoom = f64::from(app.view.zoom);
                let edge = matches!(pan, Pan::EdgeReturn);
                start(&mut app, t + period / 2, edge);
                // Two events 2 ms apart, either both after the boundary or
                // straddling it. The gap exceeds the 100 ms limit at every rate.
                let boundary = t + period * (hz / 8);
                let at = boundary + Duration::from_millis(if same_step { 3 } else { 1 });
                change_pan(&mut app, &pan, at);
                app.zoom_camera_at(at, 1.);
                present(&mut app, at);
                let (x, y) = app.camera.origin(&app.view);
                let step = period.as_secs_f64();
                let missed = if same_step {
                    (0.1 - step) / old_zoom
                } else {
                    0.
                };
                let current = if edge { 0. } else { step };
                let expected = 600. * (missed + current);
                assert!(
                    (x - origin.0 - expected).abs() < 0.001,
                    "{hz} Hz {pan:?} same_step={same_step} expected {expected} got {}",
                    x - origin.0
                );
                assert_eq!(y, origin.1);
            }
        }
    }
}

#[test]
fn overdue_pan_keeps_held_time_but_starts_a_reversal_on_its_own_step() {
    for hz in [60, 100, 120, 144, 240] {
        for edge in [false, true] {
            let (mut app, _) = route(hz);
            let t = app.last_tick;
            let period = app.display_period;
            let px = |app: &App| app.camera.origin(&app.view).0 * f64::from(app.view.zoom);
            present(&mut app, t);
            let origin = px(&app);
            start(&mut app, t + period / 2, edge);
            app.pan_input_at(t + period * 4, |app| {
                if edge {
                    app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W - 1), 320.));
                } else {
                    app.keyboard_input(
                        PhysicalKey::Code(KeyCode::ArrowRight),
                        ElementState::Pressed,
                        None,
                        true,
                        false,
                    );
                }
            });
            present(&mut app, t + period * 5);
            let held = px(&app);
            let stride = 600. * period.as_secs_f64();
            assert!(
                (held - origin - 5. * stride).abs() < 0.001,
                "{hz} Hz edge={edge}"
            );

            // Steps 6 to 8 were missed before the direction changed.
            let turn = t + period * 9 + period / 2;
            if edge {
                app.pan_input_at(turn, |app| app.pointer_moved((1., 320.)));
            } else {
                app.pan_input_at(turn, |app| {
                    key(app, KeyCode::ArrowLeft, ElementState::Pressed)
                });
                app.pan_input_at(turn, |app| {
                    key(app, KeyCode::ArrowRight, ElementState::Released)
                });
            }
            present(&mut app, t + period * 10);
            assert!(
                (held - px(&app) - 2. * stride).abs() < 0.001,
                "{hz} Hz edge={edge}"
            );
        }
    }
}

fn held_right(hz: u32) -> (App, u32, Instant) {
    let (mut app, id) = route(hz);
    // Keep the vehicle on screen even if the right edge continues the pan.
    app.view.cam_x -= 90. / app.view.zoom;
    let t = app.last_tick;
    let period = app.display_period;
    for step in 0..=16 {
        let at = t + period * step;
        if step == 14 {
            start(&mut app, at, false);
        }
        present(&mut app, at);
    }
    (app, id, t)
}

#[test]
fn a_long_drawable_wait_caps_the_pan_but_keeps_all_vehicle_ticks() {
    // At 100 Hz the wakes in #1342 were on steps 333, 346 and 347.
    // Subtract 315 steps to keep the 60 Hz tick phase on the short route.
    let (mut steady, id, a) = held_right(100);
    let (mut late, _, b) = held_right(100);
    let period = late.display_period;
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    let origin = late.camera.origin(&late.view).0;
    let pose = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        (s.sim.tick(), s.sim.state_hash(), s.animations.pose(u))
    };
    let tick_at_16 = pose(&late).0;
    present(&mut steady, a + period * 17);
    present(&mut late, b + period * 17);
    for (step, phase, advanced, pixels) in
        [(18, 6617, 1, 12.), (31, 5020, 9, 72.), (32, 7407, 10, 78.)]
    {
        if step == 31 {
            // The camera is limited to 100 ms. The control skips three
            // arrow steps but still runs the simulation on every redraw.
            key(&mut steady, KeyCode::ArrowRight, ElementState::Released);
            for i in 19..31 {
                if i == 22 {
                    start(&mut steady, a + period * i, false);
                }
                present(&mut steady, a + period * i);
            }
        }
        let wake = period * step + Duration::from_micros(phase);
        present(&mut steady, a + wake);
        present(&mut late, b + wake);
        let dx = (late.camera.origin(&late.view).0 - origin) * f64::from(late.view.zoom);
        assert!((dx - pixels).abs() < 0.001, "step {step} pan {dx} px");
        let observed = pose(&late);
        assert_eq!(observed.0 - tick_at_16, advanced, "step {step}");
        assert_eq!(observed, pose(&steady), "step {step}");
        assert_eq!(late.accum, steady.accum);
        steady.compose_at(&mut expected, SIZE.0, SIZE.1, a + wake);
        late.compose_at(&mut actual, SIZE.0, SIZE.1, b + wake);
        assert!(actual == expected, "step {step} RGBA");
        {
            let hits = late.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            assert!(
                hits.ids() == steady.object_hits.borrow().ids(),
                "step {step} picks"
            );
        }
        capture_at(&steady, &format!("steady-{step}"), a + wake);
        capture_at(&late, &format!("late-{step}"), b + wake);
        println!("step {step} tick {} pan {dx:.3} px", observed.0);
    }
}

fn move_to_edge(app: &mut App, at: Instant, left: bool) {
    let x = if left {
        1.
    } else {
        f64::from(SIZE.0 - SIDEBAR_W - 1)
    };
    app.pan_input_at(at, |app| app.pointer_moved((x, 300.)));
    assert_eq!(app.keyboard_pan(), (1., 0.));
    assert!(app.edge_scroll(SIZE).is_none());
}

#[test]
fn late_modifier_reversal_matches_releasing_the_arrow() {
    use winit::keyboard::ModifiersState;

    let (mut actual, id, a) = held_right(100);
    let (mut control, _, b) = held_right(100);
    let origin = actual.camera.origin(&actual.view).0;
    let input = Duration::from_micros(243_790);
    capture_at(&actual, "modifier-held-16", actual.last_tick);
    move_to_edge(&mut actual, a + input, true);
    move_to_edge(&mut control, b + input, true);
    control.pan_input_at(b + input, |app| {
        key(app, KeyCode::ArrowRight, ElementState::Released)
    });
    actual.modifiers_changed_at(a + input, ModifiersState::SUPER);
    assert!(actual.suppressed_keys.contains(&KeyCode::ArrowRight));

    let mut drawn = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut expected = drawn.clone();
    for (step, elapsed, distance) in [(24, input, -6.), (25, Duration::from_micros(254_854), -12.)]
    {
        present(&mut actual, a + elapsed);
        present(&mut control, b + elapsed);
        actual.compose_at(&mut drawn, SIZE.0, SIZE.1, a + elapsed);
        control.compose_at(&mut expected, SIZE.0, SIZE.1, b + elapsed);
        let inspect = |app: &App, name: &str| {
            capture_at(app, &format!("modifier-{name}-{step}"), app.last_tick);
            let sim = &app.session.as_ref().unwrap().sim;
            let dx = (app.camera.origin(&app.view).0 - origin) * f64::from(app.view.zoom);
            let left = leftmost_pick(app, id);
            println!(
                "step {step} {name} tick {} pan {dx:.3} hit {left} hash {:016x}",
                sim.tick(),
                sim.state_hash()
            );
            (dx, left, sim.state_hash())
        };
        let release = inspect(&control, "release");
        let observed = inspect(&actual, "command");
        assert!((release.0 - distance).abs() < 0.001);
        assert_eq!(observed, release);
        assert!(drawn == expected);
        assert!(actual.object_hits.borrow().ids() == control.object_hits.borrow().ids());
        assert_eq!(actual.pending, control.pending);
        assert_eq!(actual.accum, control.accum);
    }
}

#[test]
fn late_modifiers_keep_continuous_pan_time_across_display_rates() {
    use winit::keyboard::ModifiersState;

    for hz in [60, 100, 120, 144, 240] {
        for modifier in [
            ModifiersState::SUPER,
            ModifiersState::ALT,
            ModifiersState::CONTROL,
            ModifiersState::SHIFT,
        ] {
            for left in [true, false] {
                let (mut app, _, t) = held_right(hz);
                let period = app.display_period;
                let at = t + period * 21 + period / 2;
                let origin = app.camera.origin(&app.view).0;
                move_to_edge(&mut app, at, left);
                let deadline = app.next_frame;
                let tick = app.session.as_ref().unwrap().sim.tick();
                app.modifiers_changed_at(at, modifier);
                assert_eq!(app.next_frame, deadline);
                assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick);
                let desktop = modifier.super_key() || modifier.alt_key();
                assert_eq!(app.edge_scroll(SIZE).is_some(), desktop);
                assert_eq!(app.suppressed_keys.contains(&KeyCode::ArrowRight), desktop);
                present(&mut app, at);
                let dx = (app.camera.origin(&app.view).0 - origin) * f64::from(app.view.zoom);
                let steps = if left && desktop { -1. } else { 5. };
                let expected = 600. * steps * period.as_secs_f64();
                assert!(
                    (dx - expected).abs() < 0.001,
                    "{hz} Hz {modifier:?} left={left} expected {expected} got {dx}"
                );
            }
        }
    }
}
