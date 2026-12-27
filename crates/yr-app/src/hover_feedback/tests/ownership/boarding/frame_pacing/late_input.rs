use super::*;

mod corners;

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

#[derive(Debug)]
enum Pan {
    Arrow,
    Edge,
    EdgeToArrow,
}

fn check_recovery(pan: Pan) {
    // The 100 Hz trace in #1342 skipped display steps 17 through 23.
    let (mut regular, id) = route(100);
    let (mut late, _) = route(100);
    let a = regular.last_tick;
    let b = late.last_tick;
    let period = late.display_period;
    let takeover = matches!(pan, Pan::EdgeToArrow);
    if takeover {
        // Keep the moving vehicle on screen through eleven steps of panning.
        for app in [&mut regular, &mut late] {
            app.view.cam_x -= 90. / app.view.zoom;
        }
    }
    let origin = late.view.cam_x;
    for i in 0..=16 {
        if takeover && i == 14 {
            start(&mut regular, a + period * i, true);
            start(&mut late, b + period * i, true);
        }
        present(&mut regular, a + period * i);
        present(&mut late, b + period * i);
    }
    for i in 17..24 {
        present(&mut regular, a + period * i);
    }
    let input = Duration::from_micros(243_790);
    let edge = matches!(pan, Pan::Edge);
    start(&mut regular, a + input, edge);
    start(&mut late, b + input, edge);
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    for (step, wake) in [(24, input), (25, Duration::from_micros(254_854))] {
        present(&mut regular, a + wake);
        present(&mut late, b + wake);
        regular.compose_at(&mut expected, SIZE.0, SIZE.1, a + wake);
        late.compose_at(&mut actual, SIZE.0, SIZE.1, b + wake);
        capture(&late, &format!("pan-{pan:?}-{step}"));
        let pose = |app: &App| {
            let session = app.session.as_ref().unwrap();
            let unit = session.sim.units().iter().find(|u| u.id == id).unwrap();
            (session.sim.state_hash(), session.animations.pose(unit))
        };
        assert_eq!(pose(&regular), pose(&late));
        let distance = (late.view.cam_x - origin) * late.view.zoom;
        println!("step {step} {pan:?} pan {distance:.3} px");
        let first_step = if takeover { 14 } else { 24 };
        assert!((distance - (step + 1 - first_step) as f32 * 6.).abs() < 0.01);
        assert_eq!(regular.view.cam_x, late.view.cam_x);
        assert!(actual == expected);
        let hits = late.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        assert!(hits.ids() == regular.object_hits.borrow().ids());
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
