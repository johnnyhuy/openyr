use super::*;

#[derive(Clone, Copy)]
enum Boundary {
    South,
    SouthWest,
}

fn approach(boundary: Boundary) -> (App, u32) {
    let (mut app, id) = route(100);
    let (start_x, south, cursor_x) = match boundary {
        Boundary::South => (220., 4., SIZE.0 - SIDEBAR_W - 1),
        Boundary::SouthWest => (28. / app.view.zoom, 28., 1),
    };
    app.view.cam_x = start_x;
    let height = app.map.as_ref().unwrap().height as f32;
    app.view.cam_y = height - (SIZE.1 as f32 + south) / app.view.zoom;
    let t = app.last_tick;
    let period = app.display_period;
    for i in 0..=16 {
        present(&mut app, t + period * i);
    }
    app.pan_input_at(t + period * 16 + period / 2, |app| {
        app.pointer_moved((f64::from(cursor_x), f64::from(SIZE.1 - 1)));
    });
    (app, id)
}

#[test]
fn delayed_corner_scroll_keeps_the_displayed_vehicle_and_clickable_body_together() {
    check_corner("corner", Boundary::South, |_, _| {});
}

#[test]
fn an_arrow_or_straight_edge_can_continue_a_corner_pan_after_a_gap() {
    check_corner("arrow", Boundary::South, |app, at| {
        app.window_key_at(
            at,
            PhysicalKey::Code(KeyCode::ArrowRight),
            ElementState::Pressed,
            None,
            false,
            false,
        );
    });
    check_corner("edge", Boundary::South, |app, at| start(app, at, true));
}

#[test]
fn a_continuing_arrow_or_edge_keeps_both_limits_after_a_corner_pan() {
    check_corner("west-arrow", Boundary::SouthWest, |app, at| {
        app.window_key_at(
            at,
            PhysicalKey::Code(KeyCode::ArrowLeft),
            ElementState::Pressed,
            None,
            false,
            false,
        );
    });
    check_corner("west-edge", Boundary::SouthWest, |app, at| {
        app.pan_input_at(at, |app| app.pointer_moved((1., 300.)));
    });
}

fn check_corner(label: &str, boundary: Boundary, handoff: impl Fn(&mut App, Instant)) {
    let (mut steady, id) = approach(boundary);
    let (mut delayed, _) = approach(boundary);
    let origin = steady.camera.origin(&steady.view);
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
            let (x, y) = app.camera.origin(&app.view);
            let dx = (x - origin.0) * f64::from(app.view.zoom);
            let dy = (y - origin.1) * f64::from(app.view.zoom);
            let hits = app.object_hits.borrow();
            let left = hits
                .ids()
                .iter()
                .enumerate()
                .filter_map(|(i, &hit)| (hit == id).then_some(i % SIZE.0 as usize))
                .min()
                .unwrap();
            println!(
                "{label} step {step} {name} tick {} pan {dx:.3},{dy:.3} hit {left} hash {:016x}",
                sim.tick(),
                sim.state_hash()
            );
            (dx, dy, left, sim.state_hash())
        };
        let regular = inspect(&steady, "steady");
        let late = inspect(&delayed, "late");
        let (east, south) = match boundary {
            Boundary::South => (6. / 2f64.sqrt() + f64::from(step - 17) * 6., 4.),
            // Seven skipped diagonal steps cover 7 * 6 / sqrt(2) pixels per axis.
            Boundary::SouthWest => (-28., 28.),
        };
        assert!((regular.0 - east).abs() < 0.001);
        assert!((regular.1 - south).abs() < 0.001);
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
                    for (dx, dy) in [(2., 60.), (60., 2.), (2., 2.), (3., 2.), (2., 3.)] {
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
                        let slide = measure(false, true);
                        assert_eq!(
                            measure(true, true),
                            slide,
                            "{hz} Hz {zoom}x at {cx},{cy} with {dx},{dy} free"
                        );
                        // A blocked cursor shows the requested direction even
                        // when the two paths reach the same corner.
                        let ((position, cursor), reversed) = regular;
                        let ((slid, edge_cursor), slid_back) = slide;
                        assert_eq!((slid, slid_back), (position, reversed));
                        if matches!(cursor, Some((_, false))) {
                            assert_eq!(edge_cursor, cursor);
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
    for (boundary, key_code, extra_room, delay_ms, east, south) in [
        (Boundary::SouthWest, KeyCode::ArrowRight, 0., 0, 6., 0.),
        (Boundary::SouthWest, KeyCode::ArrowUp, 0., 0, 0., -6.),
        (Boundary::South, KeyCode::ArrowLeft, 0., 0, -6., 0.),
        (Boundary::South, KeyCode::ArrowRight, 80., 0, 6., 0.),
        // Another 40 ms before the redraw cannot extend the 100 ms budget.
        (
            Boundary::South,
            KeyCode::ArrowRight,
            0.,
            40,
            diagonal + 9. * 6.,
            4.,
        ),
    ] {
        let (mut app, _) = approach(boundary);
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

fn capped_corner_after_step_16(millihertz: u32) -> App {
    let (mut app, _) = route(100);
    let height = app.map.as_ref().unwrap().height as f32;
    app.view.cam_x = 220.;
    app.view.cam_y = height - (SIZE.1 as f32 + 2.) / app.view.zoom;
    let t = app.last_tick;
    let start_period = app.display_period;
    for i in 0..=16 {
        present(&mut app, t + start_period * i);
    }
    app.pan_input_at(t + start_period * 16 + start_period / 2, |app| {
        app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W - 1), f64::from(SIZE.1 - 1)));
    });
    let period = crate::frame_clock::display_period(Some(millihertz));
    app.display_period = period;
    app.next_frame = app.last_tick + period;
    app
}

fn measure_corner_zoom(millihertz: u32, gap: u32, zoom: bool) -> (f64, f64, f64, f64) {
    let mut app = capped_corner_after_step_16(millihertz);
    let origin = app.camera.origin(&app.view);
    let old_zoom = f64::from(app.view.zoom);
    let period = app.display_period;
    let wake = app.last_tick + period * gap + Duration::from_micros(3790);
    app.window_key_at(
        wake,
        PhysicalKey::Code(KeyCode::ArrowRight),
        ElementState::Pressed,
        None,
        false,
        false,
    );
    let after_handoff = app.camera.origin(&app.view);
    if zoom {
        app.zoom_camera_at(wake, app.view.zoom * 1.2);
    }
    let before_draw = app.camera.origin(&app.view);
    present(&mut app, wake);
    let after_draw = app.camera.origin(&app.view);
    let old = (after_handoff.0 - origin.0) * old_zoom;
    let south = (after_draw.1 - origin.1) * old_zoom;
    let new_zoom = f64::from(app.view.zoom);
    let new = (after_draw.0 - before_draw.0) * new_zoom;
    let total = (after_draw.0 - origin.0) * old_zoom;
    (old, new, total, south)
}

#[test]
fn capped_corner_zoom_reserves_a_full_display_step() {
    // Uncapped gaps keep a whole current period. The 100 ms budget at 15
    // periods of 144 Hz and 11 periods of 100.001 Hz used to leave only the
    // leftover fraction for the zoomed redraw.
    for (millihertz, gap, old, new) in [
        (144_000, 14, 52.946282, 4.166667),
        (144_000, 15, 54.612944, 4.166667),
        (100_001, 10, 52.242123, 5.999941),
        (100_001, 11, 52.242717, 5.999941),
    ] {
        let (got_old, got_new, _, south) = measure_corner_zoom(millihertz, gap, true);
        let stride = 600. * crate::frame_clock::display_period(Some(millihertz)).as_secs_f64();
        println!(
            "{:.3} Hz gap {gap} old {got_old:.6} new {got_new:.6} south {south:.6}",
            f64::from(millihertz) / 1000.0
        );
        if millihertz == 144_000 && gap == 15 {
            let mut app = capped_corner_after_step_16(millihertz);
            let period = app.display_period;
            let wake = app.last_tick + period * gap + Duration::from_micros(3790);
            capture_at(&app, "capped-corner-zoom-before", app.last_tick);
            app.window_key_at(
                wake,
                PhysicalKey::Code(KeyCode::ArrowRight),
                ElementState::Pressed,
                None,
                false,
                false,
            );
            app.zoom_camera_at(wake, app.view.zoom * 1.2);
            present(&mut app, wake);
            capture_at(&app, "capped-corner-zoom-after", wake);
        }
        assert!((got_old - old).abs() < 0.001, "{millihertz} gap {gap} old");
        assert!((got_new - new).abs() < 0.001, "{millihertz} gap {gap} new");
        assert!(
            (got_new - stride).abs() < 0.001,
            "{millihertz} gap {gap} stride"
        );
        assert!((south - 2.).abs() < 0.001, "{millihertz} gap {gap} south");
    }
}

#[test]
fn capped_corner_pan_keeps_travel_without_zoom_and_the_time_limit() {
    for (millihertz, gap, east) in [
        (144_000, 14, 57.112949),
        (144_000, 15, 58.779611),
        (144_000, 20, 58.779611),
        (100_001, 10, 58.242064),
        (100_001, 11, 58.242658),
        (100_001, 16, 58.242658),
    ] {
        let (_, new, total, south) = measure_corner_zoom(millihertz, gap, false);
        let stride = 600. * crate::frame_clock::display_period(Some(millihertz)).as_secs_f64();
        println!(
            "{:.3} Hz gap {gap} no-zoom east {total:.6} step {new:.6} south {south:.6}",
            f64::from(millihertz) / 1000.0
        );
        assert!((total - east).abs() < 0.001, "{millihertz} gap {gap} east");
        assert!((new - stride).abs() < 0.001, "{millihertz} gap {gap} step");
        assert!((south - 2.).abs() < 0.001, "{millihertz} gap {gap} south");
        assert!(
            total <= 60. + 0.001,
            "{millihertz} gap {gap} exceeded 100 ms"
        );
    }
}

#[test]
fn corner_catch_up_keeps_the_time_limit_and_keyboard_direction() {
    for keyboard in [false, true] {
        let (mut app, _) = approach(Boundary::South);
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
