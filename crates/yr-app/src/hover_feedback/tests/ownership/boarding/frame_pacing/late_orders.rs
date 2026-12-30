use super::*;

fn present(app: &mut App, wake: Instant) {
    let sample = app.frame_sample(wake).unwrap();
    app.present_match_frame(sample);
}

fn stop(app: &mut App, at: Instant) {
    app.window_key_at(
        at,
        PhysicalKey::Code(KeyCode::KeyS),
        ElementState::Pressed,
        None,
        false,
        false,
    );
}

fn move_order(app: &mut App, at: Instant) {
    app.pan_input_at(at, |app| app.pointer_moved((435., 300.)));
    for state in [ElementState::Pressed, ElementState::Released] {
        app.window_button_at(at, state, MouseButton::Left);
    }
    assert!(matches!(app.pending.as_slice(), [Command::Move { .. }]));
}

#[test]
fn missed_redraws_do_not_backdate_a_mouse_move() {
    compare_order("move", 0, move_order);
}

#[test]
fn missed_redraws_do_not_backdate_a_keyboard_stop() {
    // Shift the gap by 700 ms for a stop during travel. This keeps both
    // the display and the simulation at the same phase.
    compare_order("stop", 70, |app, at| {
        stop(app, at);
        assert!(matches!(app.pending.as_slice(), [Command::Stop { .. }]));
    });
}

fn compare_order(name: &str, offset: u32, order: impl Fn(&mut App, Instant)) {
    // The 100 Hz trace in #1342 misses steps 17 through 23.
    let (mut regular, id) = timed_route(100);
    let (mut late, _) = timed_route(100);
    let input = Duration::from_micros(243_790);
    let period = regular.display_period;
    let initial_tick = regular.session.as_ref().unwrap().sim.tick();
    let a = regular.last_tick + period * offset;
    let b = late.last_tick + period * offset;
    for (app, last) in [(&mut regular, 23), (&mut late, 16)] {
        app.selected = [id].into();
        if offset == 0 {
            app.pending.clear();
        }
        let t = app.last_tick;
        for i in 0..=offset + last {
            present(app, t + period * i);
        }
        let deadline = app.next_frame;
        order(app, t + period * offset + input);
        assert_eq!(app.next_frame, deadline);
    }
    // Both acknowledgements now exist on the wall clock. Compare them at
    // one shared instant while drawing motion from the scheduled samples.
    let received = Instant::now();
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    for (step, wake) in [(24, input), (25, Duration::from_micros(254_854))] {
        present(&mut regular, a + wake);
        present(&mut late, b + wake);
        let now = received + (wake - input);
        regular.compose_at(&mut expected, SIZE.0, SIZE.1, now);
        late.compose_at(&mut actual, SIZE.0, SIZE.1, now);
        let sample = |app: &App, variant: &str| {
            let session = app.session.as_ref().unwrap();
            let u = session.sim.units().iter().find(|u| u.id == id).unwrap();
            let pose = session.animations.pose(u);
            let tick = session.sim.tick();
            let hash = session.sim.state_hash();
            println!(
                "{name} {variant} step {} tick {tick} pose {pose:?} hash {hash:016x}",
                offset + step
            );
            capture_at(app, &format!("{name}-{variant}-{step}"), now);
            (tick, pose, hash)
        };
        let control = sample(&regular, "regular");
        let observed = sample(&late, "late");
        assert_eq!(observed, control, "{name} step {step}");
        assert_eq!(
            control.0,
            initial_tick + u64::from((offset + step) * 60 / 100)
        );
        assert!(actual == expected, "{name} step {step} frame");
        let hits = late.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        assert!(hits.ids() == regular.object_hits.borrow().ids());
    }
}

#[test]
fn stop_feedback_uses_the_key_time_after_missed_redraws() {
    let (mut app, id) = timed_route(100);
    // Keep the event timeline independent of the host clock during catch-up.
    let start = app.last_tick + Duration::from_secs(3);
    app.last_tick = start;
    app.next_frame = start;
    present(&mut app, start);
    let at = start + Duration::from_millis(31);
    stop(&mut app, at);
    present(&mut app, at);
    assert_eq!(app.pending, [Command::Stop { id }]);
    let end = at + Duration::from_secs(2);
    let notice = Some("Stop order sent (1 unit)");
    capture_at(&app, "stop-received", at);
    assert_eq!(app.order_feedback.message(at), notice);
    assert_eq!(
        app.order_feedback.message(end - Duration::from_nanos(1)),
        notice
    );
    assert_eq!(app.order_feedback.message(end), None);
}

#[test]
fn pending_move_precedes_stop_when_the_recovery_frame_has_no_tick() {
    let (mut app, id) = timed_route(100);
    app.selected = [id].into();
    let t = app.last_tick;
    let tick = app.session.as_ref().unwrap().sim.tick();
    present(&mut app, t);
    // Only step 2 has a tick. The waiting move owns it, then the stop
    // received on step 3 must wait until step 4.
    let at = t + Duration::from_millis(31);
    stop(&mut app, at);
    present(&mut app, at);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick + 1);
    assert_eq!(app.pending, [Command::Stop { id }]);
    let vehicle = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        (u.facing, u.target.is_some())
    };
    assert_eq!(vehicle(&app), (164, true));
    present(&mut app, t + Duration::from_millis(40));
    assert!(app.pending.is_empty());
    assert_eq!(vehicle(&app), (168, false));
}

#[test]
fn input_and_redraw_share_the_catch_up_limit() {
    for hz in [60, 100, 144, 240] {
        let (mut app, id) = timed_route(hz);
        let t = app.last_tick;
        let tick = app.session.as_ref().unwrap().sim.tick();
        app.selected = [id].into();
        present(&mut app, t);
        let wake = t + Duration::from_secs(1);
        app.pan_input_at(wake, |app| app.pointer_moved((435., 300.)));
        app.window_button_at(wake, ElementState::Pressed, MouseButton::Left);
        let release = wake + app.display_period * 3;
        app.window_button_at(release, ElementState::Released, MouseButton::Left);
        present(&mut app, release);
        assert_eq!(
            app.session.as_ref().unwrap().sim.tick(),
            tick + 15,
            "{hz} Hz"
        );
        assert_eq!(app.accum, Duration::ZERO);
        assert!(app.pending.is_empty());
    }
}

#[test]
fn late_input_respects_pause_and_result_screens() {
    use yr_app::menu::Page;
    let (mut app, id) = timed_route(100);
    app.selected = [id].into();
    app.pending.clear();
    let t = app.last_tick;
    present(&mut app, t);
    let tick = app.session.as_ref().unwrap().sim.tick();
    app.open_menu(Page::Pause);
    stop(&mut app, t + Duration::from_secs(1));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick);
    assert!(app.pending.is_empty());

    let (mut app, _) = timed_route(100);
    let t = app.last_tick;
    present(&mut app, t);
    app.session.as_mut().unwrap().outcome = Outcome::Won;
    stop(&mut app, t + Duration::from_millis(80));
    assert_eq!(app.menu.page, Page::Result(true));
    assert!(!app.held_keys.contains(&KeyCode::KeyS));
}

#[test]
fn delivered_orders_keep_their_tick_across_speeds_and_display_rates() {
    for hz in [60, 100, 120, 144, 240] {
        for speed in GameSpeed::ALL {
            let (mut regular, id) = timed_route(hz);
            let (mut late, _) = timed_route(hz);
            let period = regular.display_period;
            let start = regular.last_tick;
            let delayed = late.last_tick;
            let order_step = hz / 5;
            for (app, last) in [(&mut regular, order_step - 1), (&mut late, 2)] {
                app.session.as_mut().unwrap().match_config.speed = speed;
                app.pending.clear();
                app.selected = [id].into();
                let t = app.last_tick;
                for step in 0..=last {
                    present(app, t + period * step);
                }
                let at = t + period * order_step + period / 3;
                move_order(app, at);
            }
            // Only the delayed run misses two further draws after delivery.
            for step in order_step..order_step + 2 {
                present(&mut regular, start + period * step);
            }
            for step in [order_step + 2, order_step + 3] {
                present(&mut regular, start + period * step);
                present(&mut late, delayed + period * step);
                assert_eq!(regular.accum, late.accum);
                assert_eq!(regular.pending, late.pending);
                let sim = |app: &App| app.session.as_ref().unwrap().sim.state_hash();
                assert_eq!(
                    sim(&regular),
                    sim(&late),
                    "{speed:?} at {hz} Hz step {step}"
                );
            }
        }
    }
}

mod redirects;
