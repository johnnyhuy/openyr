use super::*;

fn near_south() -> (App, u32) {
    let (mut app, id) = route(100);
    app.view.cam_x = 220.;
    // Leave four screen pixels before the first diagonal step hits the limit.
    let height = app.map.as_ref().unwrap().height as f32;
    app.view.cam_y = height - (SIZE.1 as f32 + 4.) / app.view.zoom;
    let t = app.last_tick;
    let period = app.display_period;
    for i in 0..=16 {
        present(&mut app, t + period * i);
    }
    app.pan_input_at(t + period * 16 + period / 2, |app| {
        app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W - 1), f64::from(SIZE.1 - 1)));
    });
    (app, id)
}

#[test]
fn delayed_corner_scroll_keeps_the_displayed_vehicle_and_clickable_body_together() {
    check_corner("corner", |_, _| {});
}

#[test]
fn an_arrow_or_straight_edge_can_continue_a_corner_pan_after_a_gap() {
    check_corner("arrow", |app, at| {
        app.window_key_at(
            at,
            PhysicalKey::Code(KeyCode::ArrowRight),
            ElementState::Pressed,
            None,
            false,
            false,
        );
    });
    check_corner("edge", |app, at| start(app, at, true));
}

fn check_corner(label: &str, handoff: impl Fn(&mut App, Instant)) {
    let (mut steady, id) = near_south();
    let (mut delayed, _) = near_south();
    let origin = steady.camera.origin(&steady.view).0;
    let a = steady.last_tick;
    let b = delayed.last_tick;
    let period = steady.display_period;
    capture_at(&steady, &format!("{label}-start-16"), a);
    for i in 1..8 {
        present(&mut steady, a + period * i);
    }
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    // The 100 Hz wake schedule in #1342 skipped steps 17 to 23.
    for (step, micros) in [(24, 83_790), (25, 94_854)] {
        let elapsed = Duration::from_micros(micros);
        if step == 24 {
            for (app, time) in [(&mut steady, a), (&mut delayed, b)] {
                let clocks = (app.last_tick, app.next_frame);
                handoff(app, time + elapsed);
                assert_eq!((app.last_tick, app.next_frame), clocks);
            }
        }
        present(&mut steady, a + elapsed);
        present(&mut delayed, b + elapsed);
        steady.compose_at(&mut expected, SIZE.0, SIZE.1, a + elapsed);
        delayed.compose_at(&mut actual, SIZE.0, SIZE.1, b + elapsed);
        let inspect = |app: &App, name: &str| {
            capture_at(app, &format!("{label}-{name}-{step}"), app.last_tick);
            let sim = &app.session.as_ref().unwrap().sim;
            let dx = (app.camera.origin(&app.view).0 - origin) * f64::from(app.view.zoom);
            let hits = app.object_hits.borrow();
            let left = hits
                .ids()
                .iter()
                .enumerate()
                .filter_map(|(i, &hit)| (hit == id).then_some(i % SIZE.0 as usize))
                .min()
                .unwrap();
            println!(
                "{label} step {step} {name} tick {} pan {dx:.3} hit {left} hash {:016x}",
                sim.tick(),
                sim.state_hash()
            );
            (dx, left, sim.state_hash())
        };
        let regular = inspect(&steady, "steady");
        let late = inspect(&delayed, "late");
        let distance = 6. / 2f64.sqrt() + f64::from(step - 17) * 6.;
        assert!((regular.0 - distance).abs() < 0.001);
        assert_eq!(late, regular, "{label} step {step}");
        assert_eq!(
            steady.camera.origin(&steady.view),
            delayed.camera.origin(&delayed.view)
        );
        assert!(actual == expected);
        assert!(steady.object_hits.borrow().ids() == delayed.object_hits.borrow().ids());
    }
}

#[test]
fn missed_corner_steps_follow_each_free_axis_until_reversal() {
    let (mut app, _) = route(100);
    for hz in [60, 100, 120, 144, 240] {
        let period = crate::frame_clock::display_period(Some(hz * 1000));
        app.display_period = period;
        for (zoom, scroll) in [(1. / 1.1, 3), (1.5, 1)] {
            app.view.zoom = zoom;
            app.menu.settings.scroll = scroll;
            let map = app.map.as_ref().unwrap();
            let max_x = map.width as f32 - (SIZE.0 - SIDEBAR_W) as f32 / zoom;
            let max_y = map.height as f32 - SIZE.1 as f32 / zoom;
            for (x, cx) in [(0., 1.), (max_x, f64::from(SIZE.0 - SIDEBAR_W - 1))] {
                for (y, cy) in [(0., 1.), (max_y, f64::from(SIZE.1 - 1))] {
                    for (dx, dy) in [(2., 60.), (60., 2.), (2., 2.)] {
                        let mut measure = |skip: bool, handoff: bool| {
                            app.camera = Default::default();
                            app.view.cam_x = (x - dx / zoom).abs();
                            app.view.cam_y = (y - dy / zoom).abs();
                            app.pointer_moved((cx, cy));
                            let t = app.last_tick;
                            app.next_frame = t + period;
                            app.update_camera(t, SIZE);
                            if !skip {
                                for i in 1..5 {
                                    app.update_camera(t + period * i, SIZE);
                                }
                            }
                            let wake = t + period * 5;
                            if handoff {
                                let edge = if dx < dy { (300., cy) } else { (cx, 300.) };
                                app.pan_input_at(wake, |app| app.pointer_moved(edge));
                            }
                            app.update_camera(wake, SIZE);
                            let at_limit = (app.camera.origin(&app.view), app.edge_scroll(SIZE));
                            app.pointer_moved((
                                f64::from(SIZE.0 - SIDEBAR_W) - cx,
                                f64::from(SIZE.1) - cy,
                            ));
                            app.update_camera(t + period * 6, SIZE);
                            (at_limit, app.camera.origin(&app.view))
                        };
                        let regular = measure(false, false);
                        let late = measure(true, false);
                        assert_eq!(
                            regular, late,
                            "{hz} Hz {zoom}x at {cx},{cy} with {dx},{dy} free"
                        );
                        if dx != dy {
                            // Only one axis remains free. Sliding onto that
                            // edge must match keeping the pointer in the corner.
                            assert_eq!(measure(false, true), regular);
                            assert_eq!(measure(true, true), regular);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn corner_handoff_respects_reversals_new_directions_and_the_shared_pan_limit() {
    let diagonal = 6. / 2f64.sqrt();
    for (key_code, extra_room, delay_ms, east, south) in [
        (KeyCode::ArrowLeft, 0., 0, -6., 0.),
        (KeyCode::ArrowRight, 80., 0, 6., 0.),
        // Another 40 ms before the redraw cannot extend the 100 ms budget.
        (KeyCode::ArrowRight, 0., 40, diagonal + 9. * 6., 4.),
    ] {
        let (mut app, _) = near_south();
        app.view.cam_y -= extra_room / app.view.zoom;
        let (x, y) = app.camera.origin(&app.view);
        let wake = app.last_tick + Duration::from_secs(1);
        app.pan_input_at(wake, |app| key(app, key_code, ElementState::Pressed));
        app.update_camera(wake + Duration::from_millis(delay_ms), SIZE);
        let (end_x, end_y) = app.camera.origin(&app.view);
        let zoom = f64::from(app.view.zoom);
        assert!(((end_x - x) * zoom - east).abs() < 0.001);
        assert!(((end_y - y) * zoom - south).abs() < 0.001);
    }
}

#[test]
fn corner_catch_up_keeps_the_time_limit_and_keyboard_direction() {
    for keyboard in [false, true] {
        let (mut app, _) = near_south();
        let t = app.last_tick;
        if keyboard {
            for code in [KeyCode::ArrowRight, KeyCode::ArrowDown] {
                key(&mut app, code, ElementState::Pressed);
            }
        }
        let x = |app: &App| app.camera.origin(&app.view).0 * f64::from(app.view.zoom);
        let origin = x(&app);
        app.update_camera(t + Duration::from_secs(1), SIZE);
        // The 100 ms camera limit allows ten steps. Only the pointer changes
        // to a horizontal pan when the first step reaches the south boundary.
        let diagonal = 6. / 2f64.sqrt();
        let expected = if keyboard {
            10. * diagonal
        } else {
            diagonal + 9. * 6.
        };
        assert!((x(&app) - origin - expected).abs() < 0.001);
    }
}
