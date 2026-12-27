use super::*;

const EDGE: (f64, f64) = (158., 286.);
const VACATED: (f64, f64) = (114., 290.);

fn press(app: &mut App, at: Instant, point: (f64, f64)) {
    app.pan_input_at(at, |app| app.pointer_moved(point));
    app.button_at_display_time(at, ElementState::Pressed, MouseButton::Left, 1.05);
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
