use super::*;

fn present(app: &mut App, wake: Instant) {
    let sample = app.frame_sample(wake).unwrap();
    app.present_match_frame(sample);
}

#[test]
fn a_delayed_direct_launch_keeps_the_first_vehicle_pose_and_picks() {
    let (mut control, id) = timed_route(100);
    let (mut delayed, _) = timed_route(100);
    let start = control.last_tick;
    let first = delayed.last_tick + Duration::from_millis(1_317);
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    let pose = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        (s.sim.tick(), s.sim.state_hash(), s.animations.pose(u))
    };
    let initial_tick = pose(&control).0;
    delayed.direct_start_pending = true;
    delayed.start_clock_for_event(&WindowEvent::RedrawRequested, first);
    // The first draw still costs time. Only the earlier startup delay is excluded.
    for ms in [32, 42, 52, 102, 252, 452] {
        let elapsed = Duration::from_millis(ms);
        present(&mut control, start + elapsed);
        present(&mut delayed, first + elapsed);
        let observed = pose(&delayed);
        assert_eq!(observed.0, initial_tick + ms / 10 * 60 / 100, "at {ms} ms");
        assert_eq!(observed, pose(&control));
        if matches!(ms, 32 | 252) {
            capture_at(&delayed, &format!("direct-{ms}"), first + elapsed);
        }
        control.compose_at(&mut expected, SIZE.0, SIZE.1, start + elapsed);
        delayed.compose_at(&mut actual, SIZE.0, SIZE.1, first + elapsed);
        assert!(actual == expected, "colours at {ms} ms");
        let hits = delayed.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        assert!(
            hits.ids() == control.object_hits.borrow().ids(),
            "picks at {ms} ms"
        );
    }
}

#[test]
fn a_direct_launch_can_start_covered_and_still_catch_up() {
    let (mut app, _) = timed_route(100);
    app.direct_start_pending = true;
    app.set_occluded(true);
    let tick = app.session.as_ref().unwrap().sim.tick();
    let first = app.last_tick + Duration::from_millis(630);
    present(&mut app, first);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick);
    present(&mut app, first + Duration::from_millis(350));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick + 15);
    app.set_occluded(false);
    app.start_clock_for_event(
        &WindowEvent::RedrawRequested,
        first + Duration::from_millis(365),
    );
    present(&mut app, first + Duration::from_millis(370));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick + 16);
}

#[test]
fn a_click_before_the_first_draw_starts_the_direct_launch_clock() {
    let (mut app, id) = timed_route(100);
    app.pending.clear();
    app.selected = [id].into();
    app.direct_start_pending = true;
    let tick = app.session.as_ref().unwrap().sim.tick();
    let at = app.last_tick + Duration::from_millis(400);
    app.start_clock_for_event(&WindowEvent::Focused(true), at);
    app.start_clock_for_event(
        &WindowEvent::Resized(winit::dpi::PhysicalSize::new(SIZE.0, SIZE.1)),
        at,
    );
    assert!(app.direct_start_pending);
    app.pointer_moved((435., 300.));
    let press = at + Duration::from_millis(200);
    for state in [ElementState::Pressed, ElementState::Released] {
        let button = MouseButton::Left;
        app.start_clock_for_event(
            &WindowEvent::MouseInput {
                device_id: winit::event::DeviceId::dummy(),
                state,
                button,
            },
            press,
        );
        app.window_button_at(press, state, button);
    }
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick);
    assert!(matches!(app.pending.as_slice(), [Command::Move { .. }]));
    let draw = press + Duration::from_millis(20);
    app.start_clock_for_event(&WindowEvent::RedrawRequested, draw);
    present(&mut app, draw);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick + 1);
    assert!(app.pending.is_empty());
}
