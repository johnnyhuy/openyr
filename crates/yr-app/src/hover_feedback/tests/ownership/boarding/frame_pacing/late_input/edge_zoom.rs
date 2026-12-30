use super::*;

#[derive(Clone, Copy, Debug)]
enum Edge {
    Right,
    SouthEast,
}

impl Edge {
    fn enter(self, app: &mut App, at: Instant) {
        let y = match self {
            Edge::Right => 300,
            Edge::SouthEast => SIZE.1 - 1,
        };
        app.pan_input_at(at, |app| {
            app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W - 1), f64::from(y)));
        });
        assert!(app.edge_scroll(SIZE).is_some());
    }
}

/// Draw steps 0 to 16, then put the pointer on the edge before step 17.
fn approach(edge: Edge, hz: u32, south: f32) -> (App, u32, Instant) {
    let (mut app, id) = route(hz);
    app.view.cam_x = 220.;
    let height = app.map.as_ref().unwrap().height as f32;
    app.view.cam_y = height - (SIZE.1 as f32 + south) / app.view.zoom;
    let t = app.last_tick;
    let period = app.display_period;
    for step in 0..=16 {
        present(&mut app, t + period * step);
    }
    edge.enter(&mut app, t + period * 16 + period / 2);
    (app, id, t)
}

fn wheel(app: &mut App, at: Instant, rows: f32) {
    let clocks = (app.last_tick, app.next_frame);
    let state = app.session.as_ref().unwrap().sim.state_hash();
    let zoom = app.view.zoom;
    assert!(app.keys.is_empty());
    app.match_wheel_at(at, MouseScrollDelta::LineDelta(0., rows), SIZE);
    assert_ne!(app.view.zoom, zoom);
    assert!(!app.camera.edge_armed);
    assert_eq!((app.last_tick, app.next_frame), clocks);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), state);
}

#[test]
fn wheel_zoom_keeps_straight_edge_travel_from_missed_redraws() {
    check_wheel(Edge::Right, 1.);
    check_wheel(Edge::Right, -1.);
}

#[test]
fn wheel_zoom_keeps_corner_travel_from_missed_redraws() {
    check_wheel(Edge::SouthEast, 1.);
    check_wheel(Edge::SouthEast, -1.);
}

fn check_wheel(edge: Edge, rows: f32) {
    let (mut steady, id, a) = approach(edge, 100, 4.);
    let (mut late, _, b) = approach(edge, 100, 4.);
    let period = steady.display_period;
    let old_zoom = f64::from(late.view.zoom);
    let origin = late.camera.origin(&late.view);
    let label = format!(
        "edge-zoom-{edge:?}-{}",
        if rows > 0. { "in" } else { "out" }
    );
    capture_at(&late, &format!("{label}-start-16"), b + period * 16);
    for step in 17..24 {
        present(&mut steady, a + period * step);
    }
    // The 100 Hz wake schedule in #1342 skipped steps 17 to 23.
    let input = Duration::from_micros(243_790);
    wheel(&mut steady, a + input, rows);
    wheel(&mut late, b + input, rows);

    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    for (step, elapsed) in [(24, input), (25, Duration::from_micros(254_854))] {
        present(&mut steady, a + elapsed);
        present(&mut late, b + elapsed);
        steady.compose_at(&mut expected, SIZE.0, SIZE.1, a + elapsed);
        late.compose_at(&mut actual, SIZE.0, SIZE.1, b + elapsed);
        let inspect = |app: &App, name: &str, at: Instant| {
            capture_at(app, &format!("{label}-{name}-{step}"), at);
            let s = app.session.as_ref().unwrap();
            let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
            let (x, y) = app.camera.origin(&app.view);
            let (dx, dy) = (x - origin.0, y - origin.1);
            let hits = app.object_hits.borrow();
            let left = hits
                .ids()
                .iter()
                .enumerate()
                .filter_map(|(i, &hit)| (hit == id).then_some(i % SIZE.0 as usize))
                .min()
                .unwrap();
            println!(
                "{label} step {step} {name} tick {} map {dx:.5},{dy:.5} hit {left} hash {:016x}",
                s.sim.tick(),
                s.sim.state_hash()
            );
            let state = (
                left,
                s.sim.tick(),
                s.sim.state_hash(),
                s.animations.pose(unit),
                app.accum,
                (app.view.cam_x, app.view.cam_y),
            );
            ((dx, dy), state)
        };
        // One long step and seven short ones can differ in the last f64 bits.
        // The f32 position used for drawing has to match exactly.
        let (travel, regular) = inspect(&steady, "steady", a + elapsed);
        let (_, delayed) = inspect(&late, "late", b + elapsed);
        if rows > 0. {
            // Seven steps at the old scale. The corner loses its south axis
            // after one step. The wheel then stops the pan.
            let (east, south) = match edge {
                Edge::Right => (42., 0.),
                Edge::SouthEast => (6. / 2f64.sqrt() + 36., 4.),
            };
            let (dx, dy) = travel;
            assert!((dx * old_zoom - east).abs() < 0.001, "{label} {step}");
            assert!((dy * old_zoom - south).abs() < 0.001, "{label} {step}");
        }
        assert_eq!(delayed, regular, "{label} step {step}");
        assert!(actual == expected, "{label} step {step} RGBA");
        assert!(late.object_hits.borrow().ids() == steady.object_hits.borrow().ids());
        assert!(late.edge_scroll(SIZE).is_none());
    }
}

#[test]
fn edge_travel_before_zoom_stops_at_the_old_map_limits() {
    for hz in [60, 100, 120, 144, 240] {
        for edge in [Edge::Right, Edge::SouthEast] {
            let (mut app, _, t) = approach(edge, hz, 4.);
            let map = app.map.as_ref().unwrap();
            let limit_x = map.width as f32 - (SIZE.0 - SIDEBAR_W) as f32 / app.view.zoom;
            let limit_y = map.height as f32 - SIZE.1 as f32 / app.view.zoom;
            app.view.cam_x = limit_x - 1.;
            app.view.cam_y = limit_y - 1.;
            let wake = t + app.display_period * 20;
            wheel(&mut app, wake, 1.);
            present(&mut app, wake);
            let y = match edge {
                Edge::Right => limit_y - 1.,
                Edge::SouthEast => limit_y,
            };
            // Zooming in moves the limits outward, leaving the old ones visible.
            let (end_x, end_y) = app.camera.origin(&app.view);
            assert!((end_x - f64::from(limit_x)).abs() < 0.001, "{hz} {edge:?}");
            assert!((end_y - f64::from(y)).abs() < 0.001, "{hz} {edge:?}");
        }
    }
}

#[test]
fn edge_travel_across_zoom_events_shares_the_pan_limit() {
    for (edge, axis, south) in [(Edge::Right, 1., 0.), (Edge::SouthEast, 0.5f64.sqrt(), 1.)] {
        // Leave room for every step so that both axes stay free.
        let (mut app, _, t) = approach(edge, 100, 120.);
        let period = app.display_period;
        let origin = app.camera.origin(&app.view);
        let first = f64::from(app.view.zoom);
        wheel(&mut app, t + period * 20, 1.);
        edge.enter(&mut app, t + period * 20);
        let second = f64::from(app.view.zoom);
        let wake = t + period * 120;
        wheel(&mut app, wake, -1.);
        edge.enter(&mut app, wake);
        wheel(&mut app, wake, 1.);
        edge.enter(&mut app, wake);
        let last = f64::from(app.view.zoom);
        present(&mut app, wake);
        // Steps 17 to 19, six more before the second zoom, then the current
        // step after the pointer moves on the edge again.
        let travel = axis * (18. / first + 36. / second + 6. / last);
        let (x, y) = app.camera.origin(&app.view);
        assert!((x - origin.0 - travel).abs() < 0.001, "{edge:?}");
        assert!((y - origin.1 - travel * south).abs() < 0.001, "{edge:?}");
    }
}
