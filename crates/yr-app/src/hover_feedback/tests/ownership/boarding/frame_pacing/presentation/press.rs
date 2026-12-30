use super::*;
use crate::object_hits::pending_drawables::test_drawable;

const EDGE: (f64, f64) = (158., 286.);
const VACATED: (f64, f64) = (114., 290.);

fn press(app: &mut App, at: Instant, point: (f64, f64)) {
    app.pan_input_at(at, |app| app.pointer_moved(point));
    app.button_at_display_time(at, ElementState::Pressed, MouseButton::Left, 1.05, None);
}

fn release(app: &mut App, at: Instant, point: (f64, f64)) {
    let release = at + Duration::from_millis(30);
    app.pan_input_at(release, |app| app.pointer_moved(point));
    app.window_button_at(release, ElementState::Released, MouseButton::Left);
}

#[test]
fn late_presentation_selects_the_edge_visible_at_press() {
    let (mut app, id, at, reports) = queued();
    app.displayed_input(|app| {
        assert_eq!(app.order_point(EDGE).unwrap().unit, None);
        assert!(matches!(
            app.world_action(EDGE).unwrap().commands.as_slice(),
            [Command::Move { .. }]
        ));
    });
    press(&mut app, at, EDGE);
    reports[2].presented(0.);
    reports[3].presented(1.08);
    reports[1].presented(1.04);
    // The same map can be submitted again without recomposition.
    reports[1].presented(1.06);
    app.displayed_input(|app| assert_eq!(app.order_point(EDGE).unwrap().unit, None));
    release(&mut app, at, EDGE);
    assert!(
        app.pending.is_empty(),
        "step 64 edge at {EDGE:?} queued {:?}",
        app.pending
    );
    assert_eq!(app.selected, [id].into());
}

#[test]
fn release_reads_the_drawable_before_its_callback() {
    for point in [EDGE, VACATED] {
        let (mut app, id, at, reports) = queued();
        let displayed = test_drawable(1, reports[1].clone());
        let _dropped = test_drawable(2, reports[2].clone());
        displayed.set(Some(1.04));
        app.displayed_input(|app| {
            assert_eq!(
                app.order_point(point).unwrap().unit,
                (point == VACATED).then_some(id)
            );
        });
        press(&mut app, at, point);
        reports[3].presented(1.08);
        assert!(app.pending.is_empty());

        // Step 64 appeared before the press. Its callback is still pending.
        release(&mut app, at, point);
        if point == EDGE {
            assert!(
                app.pending.is_empty(),
                "step 64 leading edge queued {:?}",
                app.pending
            );
            assert_eq!(app.selected, [id].into());
        } else {
            assert!(
                matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
            );
        }
    }
}

#[test]
fn release_before_the_display_time_is_known_keeps_the_next_tick() {
    for point in [EDGE, VACATED] {
        let (mut app, id, at, reports) = queued();
        let displayed = test_drawable(1, reports[1].clone());
        press(&mut app, at, point);
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        assert_eq!(app.object_hits.borrow().released_point(), Some(point));
        assert!(app.pending.is_empty());
        // Metal still returned zero on release. The report arrives before
        // the next redraw consumes any commands.
        displayed.set(Some(1.04));
        let sample = app.frame_sample(app.next_frame).unwrap();
        app.present_match_frame(sample);
        assert_eq!(app.object_hits.borrow().released_point(), None);
        assert_eq!(app.session.as_ref().unwrap().sim.tick(), 43);
        assert!(app.pending.is_empty());
        let (mut control, _, now, known) = queued();
        known[1].presented(1.04);
        press(&mut control, now, point);
        control.window_button_at(now, ElementState::Released, MouseButton::Left);
        if point == EDGE {
            assert!(control.pending.is_empty());
        } else {
            assert!(
                matches!(control.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
            );
        }
        let step = control.frame_sample(control.next_frame).unwrap();
        control.present_match_frame(step);
        let hash = |app: &App| app.session.as_ref().unwrap().sim.state_hash();
        assert_eq!(hash(&app), hash(&control), "step 69 at {point:?}");
        assert_eq!(app.selected, control.selected);
    }
}

#[test]
fn a_redraw_between_release_and_the_next_tick_keeps_the_press_frame() {
    for point in [EDGE, VACATED] {
        let run = |late: bool| {
            let (mut app, id, at, reports) = queued();
            // Step 68 is 0.8 ticks into tick 42. At 10 ticks/s the next
            // redraw interpolates the van without consuming a command.
            app.session.as_mut().unwrap().match_config.speed = GameSpeed::Slow;
            let time = test_drawable(1, reports[1].clone());
            if !late {
                time.set(Some(1.04));
            }
            press(&mut app, at, point);
            app.window_button_at(at, ElementState::Released, MouseButton::Left);
            let sample = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(sample);
            assert_eq!(app.session.as_ref().unwrap().sim.tick(), 42);
            app.check_click_before_event(&WindowEvent::RedrawRequested);
            let mut pixels = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
            app.compose_at(&mut pixels, SIZE.0, SIZE.1, sample);
            app.object_hits
                .get_mut()
                .submission(app.session.as_ref().unwrap());
            assert_eq!(
                app.object_hits.borrow().released_point(),
                late.then_some(point)
            );
            // The report arrives during the redraw. Recheck before the
            // next tick so pending orders and selection are observable.
            reports[1].presented(1.04);
            app.check_pending_click(ClickCheck::IfReady);
            assert_eq!(app.object_hits.borrow().released_point(), None);
            if point == EDGE {
                assert!(app.pending.is_empty());
                assert_eq!(app.selected, [id].into());
            } else {
                assert!(
                    matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
                );
            }
            let sample = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(sample);
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 43);
            assert!(app.pending.is_empty());
            assert_eq!(app.object_hits.borrow().released_point(), None);
            (sim.state_hash(), app.selected.clone())
        };
        assert_eq!(run(true), run(false), "step 70 tick 43 at {point:?}");
    }
}

#[test]
fn an_unreported_edge_falls_back_before_the_first_tick_of_a_catch_up() {
    let (mut app, _, at, reports) = queued();
    let _missing = test_drawable(1, reports[1].clone());
    press(&mut app, at, EDGE);
    app.window_button_at(at, ElementState::Released, MouseButton::Left);
    assert_eq!(app.object_hits.borrow().released_point(), Some(EDGE));
    let (mut control, _, now, _) = queued();
    click(&mut control, now, EDGE);
    assert!(matches!(control.pending.as_slice(), [Command::Move { .. }]));
    for game in [&mut app, &mut control] {
        let sample = game
            .frame_sample(game.next_frame + 5 * game.display_period)
            .unwrap();
        game.present_match_frame(sample);
        assert_eq!(game.session.as_ref().unwrap().sim.tick(), 46);
        assert!(game.pending.is_empty());
        assert_eq!(game.object_hits.borrow().released_point(), None);
    }
    // Even a late callback cannot retract or duplicate the old order.
    reports[1].presented(1.04);
    app.check_pending_click(ClickCheck::IfReady);
    assert!(app.pending.is_empty());
    let hash = |app: &App| app.session.as_ref().unwrap().sim.state_hash();
    assert_eq!(hash(&app), hash(&control));
}

#[test]
fn a_missing_display_time_falls_back_once_before_the_next_input() {
    let (mut app, id, at, reports) = queued();
    let late = test_drawable(1, reports[1].clone());
    press(&mut app, at, EDGE);
    app.window_button_at(at, ElementState::Released, MouseButton::Left);
    assert!(app.pending.is_empty());
    app.check_click_before_event(&WindowEvent::ModifiersChanged(Default::default()));
    assert!(matches!(
        app.pending.as_slice(),
        [Command::Move { id: moved, .. }] if *moved == id
    ));
    late.set(Some(1.04));
    app.selected.clear();
    app.check_click_before_event(&WindowEvent::ModifiersChanged(Default::default()));
    assert_eq!(app.pending.len(), 1);
    assert!(app.selected.is_empty());
}

#[test]
fn a_pending_drawable_only_defers_a_disputed_pixel() {
    for point in [GROUND, EDGE] {
        let (mut app, _, at, reports) = queued();
        let _late = test_drawable(1, reports[1].clone());
        press(&mut app, at, point);
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        if point == GROUND {
            assert!(matches!(app.pending.as_slice(), [Command::Move { .. }]));
        } else {
            assert_eq!(app.object_hits.borrow().released_point(), Some(point));
            app.cancel_pointer_action();
            reports[1].presented(1.04);
            app.selected.clear();
            app.check_click_before_event(&WindowEvent::ModifiersChanged(Default::default()));
            assert!(app.selected.is_empty());
            assert!(app.pending.is_empty());
        }
        assert_eq!(app.object_hits.borrow().released_point(), None);
    }
}

// At step 64 the trailing edge has left this point. Panning back to
// the old location before release must leave that ground clickable.
#[test]
fn a_reversal_keeps_vacated_ground_and_the_press_projection() {
    let (mut app, id, at, reports) = queued();
    app.displayed_input(|app| assert_eq!(app.order_point(VACATED).unwrap().unit, Some(id)));
    press(&mut app, at, VACATED);
    reports[1].presented(1.05);
    let mut expected = Vec::new();
    app.displayed_input(|app| {
        assert_eq!(app.order_point(VACATED).unwrap().unit, None);
        expected = app.world_action(VACATED).unwrap().commands;
    });
    assert!(matches!(expected.as_slice(), [Command::Move { .. }]));
    reports[2].presented(0.);
    reports[3].presented(1.07);
    app.view.cam_x += 50.;
    app.view.cam_y -= 18.;
    let mut buf = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose_at(&mut buf, SIZE.0, SIZE.1, at);
    let back = app
        .object_hits
        .get_mut()
        .submission(app.session.as_ref().unwrap());
    back.presented(1.075);
    app.displayed_input(|app| {
        assert_eq!(app.order_point(VACATED).unwrap().unit, Some(id));
        assert_eq!(app.world_action(VACATED).unwrap().select, Some(id));
    });
    release(&mut app, at, VACATED);
    assert_eq!(app.pending, expected);
}

#[test]
fn a_click_survives_map_reuse_but_a_box_uses_the_release_frame() {
    for drag in [false, true] {
        let (mut app, id, at, reports) = queued();
        let point = if drag {
            BOX.0
        } else {
            (EDGE.0 - 6., EDGE.1 - 6.)
        };
        press(&mut app, at, point);
        reports[1].presented(1.04);
        let axes = app.camera.projection(&app.view);
        for step in 0..18 {
            let hits = app.object_hits.get_mut();
            hits.begin(SIZE, axes);
            hits.submission(app.session.as_ref().unwrap())
                .presented(1.06 + f64::from(step) * 0.01);
        }
        app.selected.clear();
        let now = at + Duration::from_millis(220);
        release(&mut app, now, if drag { BOX.1 } else { EDGE });
        assert!(app.pending.is_empty());
        if drag {
            assert!(app.selected.is_empty());
        } else {
            assert_eq!(app.selected, [id].into());
        }
    }
}

#[test]
fn a_press_cannot_restore_a_hidden_target_or_survive_cancellation() {
    for cancel in [false, true] {
        let (mut app, id, at, reports) = queued();
        press(&mut app, at, EDGE);
        reports[1].presented(1.04);
        let s = app.session.as_mut().unwrap();
        app.selected = [garrison::spawn(s, "E1", 12, 19, Loco::Foot)].into();
        if cancel {
            app.cancel_pointer_action();
        } else {
            s.sim.step(&[Command::AssignOwner {
                id,
                owner: yr_sim::OWNER_ENEMY,
            }]);
            s.explored_terrain_fog = true;
            s.sim.enable_exploration(vec![0; s.kinds.len()]);
            assert!(s.sight().contact(id).is_none());
        }
        release(&mut app, at, EDGE);
        assert!(!app.selected.contains(&id));
        if cancel {
            assert!(app.pending.is_empty());
        } else {
            assert!(matches!(app.pending.as_slice(), [Command::Move { .. }]));
        }
    }
}

fn delivered_press(
    app: &mut App,
    at: Instant,
    point: (f64, f64),
    event: Option<(f64, (f64, f64))>,
) {
    app.pan_input_at(at, |app| app.pointer_moved(point));
    app.button_at_display_time(at, ElementState::Pressed, MouseButton::Left, 1.07, event);
}

#[test]
fn queued_press_keeps_the_vehicle_and_ground_from_before_delivery() {
    for point in [EDGE, LATEST] {
        let (mut app, id, at, reports) = queued();
        reports[1].presented(1.04);
        if point == EDGE {
            app.selected.clear();
        }
        let mut expected = Vec::new();
        app.displayed_input(|app| {
            let action = app.world_action(point).unwrap();
            assert_eq!(action.select, (point == EDGE).then_some(id));
            expected = action.commands;
        });
        if point == LATEST {
            assert!(matches!(expected.as_slice(), [Command::Move { .. }]));
        }
        reports[2].presented(0.);
        reports[3].presented(1.06);
        app.displayed_input(|app| {
            assert_eq!(
                app.world_action(point).unwrap().select,
                (point == LATEST).then_some(id)
            );
        });
        delivered_press(&mut app, at, point, Some((1.05, point)));
        assert!(app.pending.is_empty());
        release(&mut app, at, point);
        assert_eq!(app.pending, expected, "click at {point:?}");
        if point == EDGE {
            assert_eq!(app.selected, [id].into());
        }
    }
}

#[test]
fn queued_press_survives_eight_newer_draws_before_dispatch() {
    for (newer, keeps_target) in [(7, true), (8, true), (9, false)] {
        let (mut app, id, at, reports) = queued();
        reports[1].presented(1.04);
        let centre = (146., 283.);
        app.selected.clear();
        app.displayed_input(|app| assert_eq!(app.world_action(centre).unwrap().select, Some(id)));
        reports[2].presented(1.06);
        app.displayed_input(|app| assert_eq!(app.world_action(centre).unwrap().select, None));
        reports[3].presented(1.062);
        draw_newer_maps(&mut app, newer);
        delivered_press(&mut app, at, centre, Some((1.05, centre)));
        assert!(app.pending.is_empty());
        release(&mut app, at, centre);
        assert_eq!(
            app.selected.contains(&id),
            keeps_target,
            "press after {newer} newer draws"
        );
        assert!(app.pending.is_empty());
    }
}

fn draw_newer_maps(app: &mut App, newer: usize) {
    let ids = app.object_hits.borrow().ids().to_vec();
    let axes = app.camera.projection(&app.view);
    // Two newer maps already exist. The longest reported presses in
    // #1645 arrived after eight newer draws.
    for i in 0..newer - 2 {
        let hits = app.object_hits.get_mut();
        hits.begin(SIZE, axes).copy_from_slice(&ids);
        let next = hits.submission(app.session.as_ref().unwrap());
        if i == 0 {
            next.presented(1.065);
        }
    }
}

#[test]
fn a_late_first_display_survives_eight_newer_draws() {
    // Step 64 is still retained after eight more draws, but step 62 is
    // gone. Step 67 appeared after the press and before event delivery.
    // The third click lands on bare ground in different cells.
    for point in [EDGE, LATEST, GROUND] {
        let run = |late: bool, newer| {
            let (mut app, _, at, reports) = queued();
            let time = test_drawable(1, reports[1].clone());
            if !late {
                reports[1].presented(1.04);
            }
            reports[2].presented(1.06);
            reports[3].presented(1.062);
            draw_newer_maps(&mut app, newer);
            delivered_press(&mut app, at, point, Some((1.05, point)));
            app.window_button_at(at, ElementState::Released, MouseButton::Left);
            time.set(Some(1.04));
            app.check_pending_click(ClickCheck::IfReady);
            assert_eq!(app.object_hits.borrow().released_point(), None);
            let orders = app.pending.clone();
            let sample = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(sample);
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 43);
            assert!(app.pending.is_empty());
            (orders, app.selected.clone(), sim.state_hash())
        };
        let timely = run(false, 7);
        let expired = run(false, 9);
        assert_ne!(timely.0, expired.0, "fixture at {point:?}");
        for newer in [7, 8, 9] {
            let expected = if newer == 9 { &expired } else { &timely };
            let actual = run(true, newer);
            assert_eq!(&actual, expected, "{point:?} after {newer} newer draws");
        }
    }
}

#[test]
fn the_oldest_pending_map_only_holds_a_disputed_click_until_the_first_tick() {
    // The ground cell at (124, 248) stays the same from step 64 to 68.
    for point in [EDGE, (124., 248.)] {
        let (mut app, _, at, reports) = queued();
        let first = test_drawable(1, reports[1].clone());
        reports[2].presented(1.06);
        reports[3].presented(1.062);
        draw_newer_maps(&mut app, 8);
        delivered_press(&mut app, at, point, Some((1.05, point)));
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        assert_eq!(
            app.object_hits.borrow().released_point(),
            (point == EDGE).then_some(point)
        );
        let sample = app.frame_sample(app.next_frame).unwrap();
        app.present_match_frame(sample);
        first.set(Some(1.04));
        app.check_pending_click(ClickCheck::IfReady);
        assert_eq!(app.object_hits.borrow().released_point(), None);
        assert!(app.pending.is_empty());

        let (mut control, _, now, known) = queued();
        known[3].presented(1.062);
        click(&mut control, now, point);
        assert!(matches!(control.pending.as_slice(), [Command::Move { .. }]));
        let sample = control.frame_sample(control.next_frame).unwrap();
        control.present_match_frame(sample);
        let sim = &app.session.as_ref().unwrap().sim;
        assert_eq!(sim.tick(), 43);
        assert_eq!(
            sim.state_hash(),
            control.session.as_ref().unwrap().sim.state_hash()
        );
    }
}

#[test]
fn a_single_display_callback_settles_the_click_before_the_next_tick() {
    let (mut app, id, at, reports) = queued();
    let _drawable = test_drawable(1, reports[1].clone());
    press(&mut app, at, EDGE);
    app.window_button_at(at, ElementState::Released, MouseButton::Left);
    assert_eq!(app.object_hits.borrow().released_point(), Some(EDGE));

    // Metal's callback has arrived, but a direct read still returns zero.
    // There was only one draw, so no earlier time can change this order.
    reports[1].presented(1.06);
    app.check_pending_click(ClickCheck::IfReady);
    assert_eq!(app.object_hits.borrow().released_point(), None);
    assert!(matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 42);
}

#[test]
fn a_repeat_display_cannot_hide_the_first_presentation_of_a_pick_map() {
    for point in [EDGE, VACATED] {
        let (mut app, id, at, reports) = queued();
        let first = test_drawable(1, reports[1].clone());
        let repeat = test_drawable(2, reports[1].clone());
        // A redraw submitted the same pick map twice. Only the later
        // drawable has a readable timestamp when the click is released.
        repeat.set(Some(1.06));
        press(&mut app, at, point);
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        first.set(Some(1.04));
        app.check_pending_click(ClickCheck::IfReady);
        assert_eq!(app.object_hits.borrow().released_point(), None);
        if point == EDGE {
            assert!(
                app.pending.is_empty(),
                "leading edge queued {:?}",
                app.pending
            );
        } else {
            assert!(
                matches!(app.pending.as_slice(), [Command::Move {id: moved, ..}] if *moved == id)
            );
        }
        assert_eq!(app.selected, [id].into());
    }
}

#[test]
fn unrelated_or_unusable_native_presses_keep_the_delivery_frame() {
    for event in [
        None,
        Some((0., EDGE)),
        Some((f64::NAN, EDGE)),
        Some((1.08, EDGE)),
        Some((1.01, SHOWN)),
        Some((0.5, EDGE)),
    ] {
        let (mut app, id, at, reports) = queued();
        reports[1].presented(1.04);
        app.selected.clear();
        delivered_press(&mut app, at, EDGE, event);
        reports[3].presented(1.08);
        release(&mut app, at, EDGE);
        assert_eq!(app.selected, [id].into(), "{event:?}");
    }
}

#[test]
fn late_ground_click_uses_the_displayed_cell_and_its_nearest_unit() {
    // Neither frame paints the van at these points. It enters (15, 19)
    // and leaves (14, 19) while the camera moves under the last click.
    for (point, destination) in [
        ((134., 302.), None),
        ((92., 278.), Some((14, 19))),
        ((124., 248.), Some((13, 18))),
    ] {
        let run = |late: bool| {
            let (mut app, id, at, reports) = queued();
            let drawable = test_drawable(1, reports[1].clone());
            app.displayed_input(|app| assert_eq!(app.order_point(point).unwrap().unit, None));
            if !late {
                reports[1].presented(1.04);
                app.displayed_input(|app| assert_eq!(app.order_point(point).unwrap().unit, None));
            }
            press(&mut app, at, point);
            app.window_button_at(at, ElementState::Released, MouseButton::Left);
            if late {
                drawable.set(Some(1.04));
            }
            app.check_pending_click(ClickCheck::IfReady);
            assert_eq!(app.object_hits.borrow().released_point(), None);
            let expected: Vec<_> = destination
                .into_iter()
                .map(|(x, y)| Command::Move {
                    id,
                    x: Fix::from_int(x) + Fix::from_raw(128),
                    y: Fix::from_int(y) + Fix::from_raw(128),
                })
                .collect();
            assert_eq!(
                app.pending, expected,
                "before tick 43 at {point:?}, late={late}"
            );
            assert_eq!(app.selected, [id].into());
            let step = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(step);
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 43);
            assert!(app.pending.is_empty());
            sim.state_hash()
        };
        let on_time = run(false);
        assert_eq!(run(true), on_time, "tick 43 at {point:?}");
    }
}

#[test]
fn a_later_display_report_cannot_hide_a_pending_frame_before_the_press() {
    for point in [EDGE, VACATED] {
        let (mut app, id, at, reports) = queued();
        let _drawable = test_drawable(1, reports[1].clone());
        // Step 67 appears after the press. Its report beats step 64.
        press(&mut app, at, point);
        reports[2].presented(1.06);
        let _after = test_drawable(2, reports[3].clone());
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        assert_eq!(app.object_hits.borrow().released_point(), Some(point));
        reports[1].presented(1.04);
        app.check_pending_click(ClickCheck::IfReady);
        assert_eq!(app.object_hits.borrow().released_point(), None);
        if point == EDGE {
            assert!(app.pending.is_empty());
            assert_eq!(app.selected, [id].into());
        } else {
            assert!(
                matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
            );
        }
    }
}

#[test]
fn the_same_nearby_unit_in_two_different_cells_does_not_delay_selection() {
    let (mut app, id, at, reports) = queued();
    let _drawable = test_drawable(1, reports[1].clone());
    let point = (128., 302.);
    app.selected.clear();
    press(&mut app, at, point);
    app.window_button_at(at, ElementState::Released, MouseButton::Left);
    assert_eq!(app.object_hits.borrow().released_point(), None);
    assert_eq!(app.selected, [id].into());
    reports[1].presented(1.04);
    app.displayed_input(|app| {
        assert_eq!(app.order_point(point).unwrap().unit, None);
        assert_eq!(app.world_action(point).unwrap().select, Some(id));
    });
}

fn move_cursor(app: &mut App, at: Instant, point: (f64, f64)) {
    app.check_click_before_event(&WindowEvent::CursorMoved {
        device_id: winit::event::DeviceId::dummy(),
        position: point.into(),
    });
    app.pan_input_at(at, |app| app.pointer_moved(point));
}

#[test]
fn moving_the_pointer_after_release_keeps_the_displayed_click_target() {
    for point in [EDGE, VACATED, (124., 248.)] {
        let run = |late: bool| {
            let (mut app, _, at, reports) = queued();
            let time = test_drawable(1, reports[1].clone());
            if !late {
                time.set(Some(1.04));
            }
            press(&mut app, at, point);
            app.window_button_at(at, ElementState::Released, MouseButton::Left);
            for hover in [SHOWN, LATEST] {
                move_cursor(&mut app, at, hover);
                assert_eq!(app.cursor, hover);
                assert_eq!(
                    app.object_hits.borrow().released_point(),
                    late.then_some(point)
                );
            }
            time.set(Some(1.04));
            let sample = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(sample);
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 43);
            assert!(app.pending.is_empty());
            assert_eq!(app.object_hits.borrow().released_point(), None);
            (sim.state_hash(), app.selected.clone())
        };
        assert_eq!(run(true), run(false), "tick 43 click at {point:?}");
    }
}

#[test]
fn a_drag_or_pointer_exit_after_release_commits_the_click_once() {
    for drag in [false, true] {
        let (mut app, id, at, reports) = queued();
        let time = test_drawable(1, reports[1].clone());
        press(&mut app, at, EDGE);
        app.window_button_at(at, ElementState::Released, MouseButton::Left);
        move_cursor(&mut app, at, LATEST);
        assert_eq!(app.object_hits.borrow().released_point(), Some(EDGE));
        if drag {
            app.check_click_before_event(&WindowEvent::MouseInput {
                device_id: winit::event::DeviceId::dummy(),
                state: ElementState::Pressed,
                button: MouseButton::Right,
            });
            app.window_button_at(at, ElementState::Pressed, MouseButton::Right);
            move_cursor(&mut app, at, SHOWN);
        } else {
            move_cursor(&mut app, at, (-1., 240.));
        }
        assert_eq!(app.right_panning, drag);
        assert_eq!(app.pointer.inside, drag);
        assert_eq!(app.object_hits.borrow().released_point(), None);
        assert!(
            matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
        );
        time.set(Some(1.04));
        app.check_pending_click(ClickCheck::IfReady);
        assert_eq!(app.pending.len(), 1);
    }
}

#[test]
fn window_notifications_keep_the_click_on_the_frame_visible_at_press() {
    for point in [EDGE, VACATED] {
        let run = |event: Option<&WindowEvent>| {
            let (mut app, id, at, reports) = queued();
            let time = test_drawable(1, reports[1].clone());
            if event.is_none() {
                time.set(Some(1.04));
            }
            press(&mut app, at, point);
            app.window_button_at(at, ElementState::Released, MouseButton::Left);
            if let Some(event) = event {
                // A queued redraw may arrive after the window was covered.
                if matches!(event, WindowEvent::RedrawRequested) {
                    app.set_occluded(true);
                }
                app.check_click_before_event(event);
                assert_eq!(
                    app.object_hits.borrow().released_point(),
                    Some(point),
                    "{event:?} at {point:?} queued {:?}",
                    app.pending
                );
                time.set(Some(1.04));
                app.check_click_before_event(event);
                assert_eq!(app.object_hits.borrow().released_point(), None);
                // Repeating the notification must not queue a second order.
                app.check_click_before_event(event);
            }
            assert_eq!(app.selected, [id].into());
            if point == EDGE {
                assert!(app.pending.is_empty());
            } else {
                assert!(
                    matches!(app.pending.as_slice(), [Command::Move { id: moved, .. }] if *moved == id)
                );
            }
            let orders = app.pending.clone();
            let sample = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(sample);
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 43);
            assert!(app.pending.is_empty());
            (orders, sim.state_hash(), app.selected.clone())
        };
        let timely = run(None);
        for event in [
            WindowEvent::TouchpadPressure {
                device_id: winit::event::DeviceId::dummy(),
                pressure: 0.,
                stage: 0,
            },
            WindowEvent::Occluded(false),
            WindowEvent::RedrawRequested,
            WindowEvent::ThemeChanged(winit::window::Theme::Dark),
        ] {
            assert_eq!(
                run(Some(&event)),
                timely,
                "tick 43 at {point:?} after {event:?}"
            );
        }
    }
}
