use super::*;

fn zoom(app: &mut App, at: Instant, wheel: bool, inward: bool) {
    let clocks = (app.last_tick, app.next_frame);
    let state = app.session.as_ref().unwrap().sim.state_hash();
    if wheel {
        app.pointer_moved((300., 300.));
        let rows = if inward { 1. } else { -1. };
        app.match_wheel_at(at, MouseScrollDelta::LineDelta(0., rows), SIZE);
    } else {
        let key = if inward {
            KeyCode::Equal
        } else {
            KeyCode::Minus
        };
        app.window_key_at(
            at,
            PhysicalKey::Code(key),
            ElementState::Pressed,
            None,
            false,
            false,
        );
    }
    assert_eq!((app.last_tick, app.next_frame), clocks);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), state);
}

#[test]
fn zoom_during_a_held_pan_uses_the_previous_scale_for_missed_steps() {
    for wheel in [false, true] {
        let (mut steady, id, a) = held_right(100);
        let (mut late, _, b) = held_right(100);
        let period = steady.display_period;
        let origin = late.camera.origin(&late.view).0;
        let old_zoom = late.view.zoom;
        let name = if wheel { "wheel" } else { "key" };
        capture_at(&late, &format!("zoom-{name}-16"), b + period * 16);
        for step in 17..24 {
            present(&mut steady, a + period * step);
        }
        let wake = Duration::from_micros(243_790);
        zoom(&mut steady, a + wake, wheel, true);
        zoom(&mut late, b + wake, wheel, true);
        assert!(late.view.zoom > old_zoom);

        let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut actual = expected.clone();
        for (step, elapsed) in [(24, wake), (25, Duration::from_micros(254_854))] {
            present(&mut steady, a + elapsed);
            present(&mut late, b + elapsed);
            steady.compose_at(&mut expected, SIZE.0, SIZE.1, a + elapsed);
            late.compose_at(&mut actual, SIZE.0, SIZE.1, b + elapsed);
            capture_at(&steady, &format!("zoom-{name}-steady-{step}"), a + elapsed);
            capture_at(&late, &format!("zoom-{name}-late-{step}"), b + elapsed);
            let pose = |app: &App| {
                let s = app.session.as_ref().unwrap();
                let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
                (s.sim.state_hash(), s.animations.pose(u))
            };
            assert_eq!(pose(&steady), pose(&late));
            // Seven prior steps at the old zoom, then one or two at the new zoom.
            let x = origin
                + 42. / f64::from(old_zoom)
                + 6. * f64::from(step - 23) / f64::from(late.view.zoom);
            assert_eq!(steady.view.cam_x, x as f32);
            assert_eq!(late.view.cam_x, steady.view.cam_x, "{name} step {step}");
            assert!(actual == expected);
            let hits = late.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            assert!(hits.ids() == steady.object_hits.borrow().ids());
        }
    }
}

#[test]
fn zoom_respects_the_old_map_edge_and_the_shared_pan_limit() {
    for hz in [60, 100, 120, 144, 240] {
        let (mut app, _, t) = held_right(hz);
        let period = app.display_period;
        let limit = f64::from(
            app.map.as_ref().unwrap().width as f32 - (SIZE.0 - SIDEBAR_W) as f32 / app.view.zoom,
        );
        app.view.cam_x = limit as f32 - 1.;
        let wake = t + period * 20;
        zoom(&mut app, wake, false, true);
        present(&mut app, wake);
        let expected = limit + 600. * period.as_secs_f64() / f64::from(app.view.zoom);
        assert!(
            (app.camera.origin(&app.view).0 - expected).abs() < 0.001,
            "{hz} Hz"
        );
    }

    let (mut app, _, t) = held_right(100);
    let period = app.display_period;
    let origin = app.camera.origin(&app.view).0;
    let first = f64::from(app.view.zoom);
    zoom(&mut app, t + period * 20, true, true);
    let second = f64::from(app.view.zoom);
    zoom(&mut app, t + period * 120, false, false);
    zoom(&mut app, t + period * 120, true, true);
    let last = f64::from(app.view.zoom);
    present(&mut app, t + period * 120);
    // Steps 17 to 19, six more before the second zoom, then the current step.
    let x = origin + 18. / first + 36. / second + 6. / last;
    assert!((app.camera.origin(&app.view).0 - x).abs() < 0.001);
    present(&mut app, t + period * 121);
    assert!((app.camera.origin(&app.view).0 - x - 6. / last).abs() < 0.001);
}
