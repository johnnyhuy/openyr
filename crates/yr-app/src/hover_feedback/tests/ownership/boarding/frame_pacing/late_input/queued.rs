use super::*;

fn drive(app: &mut App, t: Instant, end: u32, edge: bool, frame: &mut [u8]) {
    app.menu.settings.scroll = 3;
    app.menu.edge_scroll = true;
    app.last_tick = t;
    app.next_frame = t;
    for i in 0..=end {
        let at = t + app.display_period * i;
        if i == 65 {
            start(app, at, edge);
        }
        present(app, at);
    }
    app.draw_window_frame(frame, SIZE.0, SIZE.1, app.last_tick);
}

fn order(app: &mut App, at: Instant, edge: bool) {
    if edge {
        app.window_button_at(at, ElementState::Pressed, MouseButton::Left);
    } else {
        app.window_key_at(
            at,
            PhysicalKey::Code(KeyCode::KeyS),
            ElementState::Pressed,
            None,
            false,
            false,
        );
    }
}

#[test]
fn queued_redraw_keeps_held_pan_with_the_processed_vehicle() {
    for edge in [false, true] {
        let (mut regular, id) = timed_route(100);
        let (mut late, _) = timed_route(100);
        let t = regular.last_tick;
        let period = regular.display_period;
        let at = t + period * 71 + Duration::from_micros(100);
        let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut actual = expected.clone();
        for (app, end) in [(&mut regular, 70), (&mut late, 67)] {
            drive(app, t, end, edge, &mut actual);
            order(app, at, edge);
            assert_eq!(app.order_elapsed, period * (70 - end));
        }
        let clock = |app: &App| (app.last_tick, app.next_frame, app.order_elapsed, app.accum);
        for (draw, now) in [at, at, at, at + period].into_iter().enumerate() {
            if draw >= 2 {
                present(&mut regular, now);
                present(&mut late, now);
            }
            let before = clock(&late);
            regular.draw_window_frame(&mut expected, SIZE.0, SIZE.1, now);
            late.draw_window_frame(&mut actual, SIZE.0, SIZE.1, now);
            assert_eq!(clock(&late), before);
            let sample = |app: &App| {
                let session = app.session.as_ref().unwrap();
                let van = session.sim.units().iter().find(|u| u.id == id).unwrap();
                (
                    session.sim.tick(),
                    session.sim.state_hash(),
                    session.animations.pose(van),
                    leftmost_pick(app, id),
                    app.camera.origin(&app.view),
                )
            };
            let control = sample(&regular);
            let observed = sample(&late);
            println!("edge {edge} draw {draw} regular {control:?} late {observed:?}");
            if draw == 0 && !edge {
                capture_at(&late, "queued-pan", now);
            }
            assert_eq!(observed, control);
            assert_eq!(late.pending, regular.pending);
            assert!(actual == expected);
            assert!(late.object_hits.borrow().ids() == regular.object_hits.borrow().ids());
        }
    }
}

#[test]
fn queued_pan_keeps_the_displayed_click_target_until_presentation() {
    let (mut app, id) = timed_route(100);
    let t = app.last_tick;
    let period = app.display_period;
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    drive(&mut app, t, 67, false, &mut frame);
    let original = app.input_projection();
    app.object_hits
        .get_mut()
        .submission(app.session.as_ref().unwrap())
        .presented(1.);
    let at = t + period * 71;
    order(&mut app, at, false);
    app.draw_window_frame(&mut frame, SIZE.0, SIZE.1, at);
    let next = app
        .object_hits
        .get_mut()
        .submission(app.session.as_ref().unwrap());
    let current = app.input_projection();
    assert!(original != current);
    // This pixel on the left edge of the van was empty ground at step 67.
    let i = app
        .object_hits
        .borrow()
        .ids()
        .iter()
        .position(|hit| *hit == id)
        .unwrap();
    let point = ((i % SIZE.0 as usize) as f64, (i / SIZE.0 as usize) as f64);
    app.displayed_input(|app| {
        assert!(app.input_projection() == original);
        assert_eq!(app.object_hits.borrow().at(app, point), None);
    });
    next.presented(1.04);
    app.displayed_input(|app| {
        assert!(app.input_projection() == current);
        assert_eq!(app.object_hits.borrow().at(app, point), Some(id));
    });
}

#[test]
fn queued_pan_respects_the_time_limit_and_ignores_later_pointer_samples() {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (hz, gap) in [(100, 4), (144, 16), (100, 100)] {
        let (mut app, _, _) = held_right(hz);
        let period = app.display_period;
        let at = app.last_tick + period * gap;
        let origin = app.camera.origin(&app.view).0;
        let travelled =
            |app: &App| (app.camera.origin(&app.view).0 - origin) * f64::from(app.view.zoom);
        order(&mut app, at, false);
        let later = at + period * 2;
        app.pan_input_at(later, |app| app.pointer_moved((311., 290.)));
        let allowed = (period * gap).min(Duration::from_millis(100));
        for _ in 0..2 {
            app.draw_window_frame(&mut frame, SIZE.0, SIZE.1, later);
            assert!((travelled(&app) - 600. * (allowed - period).as_secs_f64()).abs() < 0.001);
        }
        present(&mut app, later);
        let total = (period * (gap + 2)).min(Duration::from_millis(100));
        assert!((travelled(&app) - 600. * total.as_secs_f64()).abs() < 0.001);
    }
}

#[test]
fn queued_redraw_does_not_backdate_a_fresh_or_reversed_pan() {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for reverse in [false, true] {
        let (mut app, _) = route(100);
        let t = app.last_tick;
        present(&mut app, t);
        let origin = app.camera.origin(&app.view);
        if reverse {
            start(&mut app, t, true);
        }
        let at = t + app.display_period * 4;
        order(&mut app, at, false);
        app.pan_input_at(at, |app| app.pointer_moved((1., 300.)));
        app.draw_window_frame(&mut frame, SIZE.0, SIZE.1, at);
        assert_eq!(app.camera.origin(&app.view), origin);
        present(&mut app, at);
        let west = (origin.0 - app.camera.origin(&app.view).0) * f64::from(app.view.zoom);
        assert!((west - 6.).abs() < 0.001);
    }
}
