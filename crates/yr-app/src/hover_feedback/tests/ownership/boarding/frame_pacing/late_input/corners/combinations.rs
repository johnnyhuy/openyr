use super::*;
use ElementState::{Pressed, Released};
use KeyCode::{ArrowDown, ArrowLeft, ArrowRight};

fn arrow(app: &mut App, at: Instant, code: KeyCode, state: ElementState) {
    app.window_key_at(at, PhysicalKey::Code(code), state, None, false, false);
}

fn reverse(app: &mut App, at: Instant, edge: bool, first: Option<Instant>) {
    if edge {
        if let Some(t) = first {
            start(app, t, true);
        }
        app.pan_input_at(at, |app| app.pointer_moved((1., 300.)));
    } else {
        if let Some(t) = first {
            arrow(app, t, ArrowRight, Pressed);
            arrow(app, at - Duration::from_millis(1), ArrowRight, Released);
        }
        arrow(app, at, ArrowLeft, Pressed);
    }
}

#[test]
fn same_step_corner_reversals_match_a_single_left_input() {
    for edge in [true, false] {
        let (mut direct, id) = approach(Boundary::South);
        let (mut burst, _) = approach(Boundary::South);
        let label = if edge { "edge-reverse" } else { "key-reverse" };
        let a = direct.last_tick;
        let b = burst.last_tick;
        let origin = direct.camera.origin(&direct.view);
        let wake = Duration::from_micros(83_790);
        reverse(&mut direct, a + wake, edge, None);
        let clocks = (burst.last_tick, burst.next_frame);
        reverse(
            &mut burst,
            b + wake,
            edge,
            Some(b + wake - Duration::from_millis(2)),
        );
        assert_eq!(clocks, (burst.last_tick, burst.next_frame));
        let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut actual = expected.clone();
        for (step, elapsed, west) in [(24, wake, 6.), (25, Duration::from_micros(94_854), 12.)] {
            present(&mut direct, a + elapsed);
            present(&mut burst, b + elapsed);
            direct.compose_at(&mut expected, SIZE.0, SIZE.1, a + elapsed);
            burst.compose_at(&mut actual, SIZE.0, SIZE.1, b + elapsed);
            let control = measure_corner(&direct, id, origin, &format!("{label}-direct-{step}"));
            let observed = measure_corner(&burst, id, origin, &format!("{label}-burst-{step}"));
            assert!((control.0 + west).abs() < 0.001 && control.1 == 0.);
            assert_eq!(observed, control);
            assert!(expected == actual);
            assert!(direct.object_hits.borrow().ids() == burst.object_hits.borrow().ids());
        }
    }
}

#[test]
fn both_arrow_orders_start_the_same_diagonal_after_a_corner_hits_an_edge() {
    for (first, second) in [(ArrowRight, ArrowDown), (ArrowDown, ArrowRight)] {
        let (mut app, _) = approach(Boundary::South);
        let (x, y) = app.camera.origin(&app.view);
        let at = app.last_tick + Duration::from_micros(83_790);
        arrow(&mut app, at, first, Pressed);
        arrow(&mut app, at, second, Pressed);
        present(&mut app, at);
        let (u, v) = app.camera.origin(&app.view);
        let zoom = f64::from(app.view.zoom);
        // The earlier edge pan would now be east. The keyboard diagonal is new.
        let east = (u - x) * zoom;
        assert!(
            (east - 6. / 2f64.sqrt()).abs() < 0.001,
            "{first:?} first moved {east:.3}"
        );
        assert!(((v - y) * zoom - 4.).abs() < 0.001);
    }
}

#[test]
fn a_later_step_or_zoom_keeps_the_earlier_corner_handoff() {
    for edge in [false, true] {
        let (mut app, _) = approach(Boundary::South);
        let (x, y) = app.camera.origin(&app.view);
        let first = app.last_tick + Duration::from_micros(83_790);
        let at = first + app.display_period;
        reverse(&mut app, at, edge, Some(first));
        present(&mut app, at);
        let (u, v) = app.camera.origin(&app.view);
        let zoom = f64::from(app.view.zoom);
        // Seven earlier steps before the handoff, then one step west.
        assert!(((u - x) * zoom - (6. / 2f64.sqrt() + 30.)).abs() < 0.001);
        assert!(((v - y) * zoom - 4.).abs() < 0.001);
    }
    let (mut app, _) = approach(Boundary::South);
    let (x, y) = app.camera.origin(&app.view);
    let old = f64::from(app.view.zoom);
    let at = app.last_tick + Duration::from_secs(1);
    arrow(&mut app, at, ArrowRight, Pressed);
    app.zoom_camera_at(at, app.view.zoom * 1.2);
    app.update_camera(at, SIZE);
    let (u, v) = app.camera.origin(&app.view);
    let expected = (6. / 2f64.sqrt() + 8. * 6.) / old + 6. / f64::from(app.view.zoom);
    assert!((u - x - expected).abs() < 0.001);
    assert!(((v - y) * old - 4.).abs() < 0.001);
}

#[test]
fn recentring_during_corner_input_does_not_move_the_new_view_for_earlier_steps() {
    let (mut app, _) = approach(Boundary::South);
    let at = app.last_tick + Duration::from_micros(83_790);
    arrow(&mut app, at, ArrowRight, Pressed);
    app.view.cam_x = 320.;
    app.view.cam_y = 120.;
    app.camera.reset_pan_position(&app.view);
    present(&mut app, at);
    let (x, y) = app.camera.origin(&app.view);
    let east = (x - 320.) * f64::from(app.view.zoom);
    assert!((east - 6.).abs() < 0.001, "moved {east:.3}");
    assert_eq!(y, 120.);
}
