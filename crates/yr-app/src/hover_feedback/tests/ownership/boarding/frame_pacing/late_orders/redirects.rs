use super::*;

const GROUND: (f64, f64) = (181., 300.);
const DELIVERY: Duration = Duration::from_micros(703_790);

fn route_at(step: u32, pos: (f64, f64)) -> (App, u32, Instant) {
    let (mut app, id) = timed_route(100);
    let start = app.last_tick;
    let period = app.display_period;
    for i in 0..=step {
        present(&mut app, start + period * i);
    }
    let shown = start + period * step;
    app.pan_input_at(shown, |app| app.pointer_moved(pos));
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose_at(&mut frame, SIZE.0, SIZE.1, shown);
    assert_eq!(app.object_hits.borrow().at(&app, pos), None);
    (app, id, start)
}

#[test]
fn redirects_keep_the_displayed_destination_across_cell_boundaries() {
    // Sample the next clear cell during the turn, straight run and crossings.
    let mut lost = Vec::new();
    for step in [
        16, 26, 54, 62, 64, 70, 74, 79, 80, 81, 82, 83, 84, 85, 86, 88, 90, 94, 96, 98, 100, 102,
        104, 106, 108, 110, 115, 121,
    ] {
        let pos = match step {
            ..=62 => GROUND,
            64 => (226., 323.),
            65..=85 => (271., 300.),
            86..=106 => (361., 300.),
            _ => (451., 300.),
        };
        let (mut app, _, start) = route_at(step, pos);
        let offered = app.world_action(pos).unwrap();
        assert!(matches!(
            offered.commands.as_slice(),
            [Command::Move { .. }]
        ));
        let wake = start + app.display_period * (step + 8) + Duration::from_micros(3790);
        for state in [ElementState::Pressed, ElementState::Released] {
            app.window_button_at(wake, state, MouseButton::Left);
        }
        if app.pending != offered.commands {
            lost.push(step);
        }
    }
    assert!(lost.is_empty(), "lost redirects at steps {lost:?}");
}

#[test]
fn late_redirect_keeps_the_move_offered_on_bare_ground() {
    let (mut app, id, start) = route_at(62, GROUND);
    let (mut control, _, regular) = route_at(62, GROUND);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 39);
    let offered = app.world_action(GROUND).unwrap();
    assert_eq!(
        offered.commands,
        [Command::Move {
            id,
            x: Fix::from_raw(3968),
            y: Fix::from_raw(4736),
        }]
    );
    capture_at(&app, "redirect-shown", app.last_tick);
    // A steady clock with the explicit command supplies the expected state.
    for step in 63..=69 {
        let at = regular + control.display_period * step;
        present(&mut control, at);
    }
    let wake = start + DELIVERY;
    app.window_button_at(wake, ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 43);
    app.window_button_at(wake, ElementState::Released, MouseButton::Left);
    let queued = app.pending.clone();
    println!(
        "redirect tick 43 offered {:?}, queued {queued:?}",
        offered.commands
    );
    let now = Instant::now();
    control.acknowledge_order(&offered, GROUND, now);
    control.pending.extend(offered.commands.clone());

    let mut actual = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut expected = actual.clone();
    for (step, elapsed) in [(70, DELIVERY), (71, Duration::from_micros(714_854))] {
        present(&mut app, start + elapsed);
        present(&mut control, regular + elapsed);
        let at = now + (elapsed - DELIVERY);
        app.compose_at(&mut actual, SIZE.0, SIZE.1, at);
        control.compose_at(&mut expected, SIZE.0, SIZE.1, at);
        capture_at(&app, &format!("redirect-late-{step}"), at);
        capture_at(&control, &format!("redirect-regular-{step}"), at);
        assert_eq!(queued, offered.commands);
        let sim = |app: &App| app.session.as_ref().unwrap().sim.state_hash();
        assert_eq!(sim(&app), sim(&control));
        assert!(actual == expected, "frame {step}");
        let hits = app.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        assert!(hits.ids() == control.object_hits.borrow().ids());
    }
}

#[test]
fn late_box_uses_the_drawn_anchor_until_the_next_frame() {
    let (mut app, id, start) = route_at(62, GROUND);
    app.selected.clear();
    let wake = start + DELIVERY;
    // The displayed ground anchor is at x 127.56. By tick 43 it is at 161.31.
    let (a, b) = ((121., 294.), (134., 306.));
    app.pan_input_at(wake, |app| app.pointer_moved(a));
    app.window_button_at(wake, ElementState::Pressed, MouseButton::Left);
    app.pan_input_at(wake, |app| app.pointer_moved(b));
    // Further missed ticks between press and release must keep the first anchor.
    let release = wake + app.display_period * 3;
    app.window_button_at(release, ElementState::Released, MouseButton::Left);
    assert_eq!(app.selected, [id].into());
    present(&mut app, release);
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose_at(&mut frame, SIZE.0, SIZE.1, release);
    app.select_box(a, b, false);
    assert!(app.selected.is_empty());
}

#[test]
fn late_body_click_still_selects_the_painted_vehicle() {
    let (mut app, id, start) = route_at(62, GROUND);
    let pixel = app
        .object_hits
        .borrow()
        .ids()
        .iter()
        .position(|&p| p == id)
        .unwrap() as u32;
    let pos = (f64::from(pixel % SIZE.0), f64::from(pixel / SIZE.0));
    app.selected.clear();
    let wake = start + DELIVERY;
    app.pan_input_at(wake, |app| app.pointer_moved(pos));
    for state in [ElementState::Pressed, ElementState::Released] {
        app.window_button_at(wake, state, MouseButton::Left);
    }
    assert_eq!(app.selected, [id].into());
    assert!(app.pending.is_empty());
}

#[test]
fn missed_ticks_do_not_preserve_targets_across_view_or_match_changes() {
    let (mut app, id, start) = route_at(62, GROUND);
    assert!(app.catch_up_before_order(start + DELIVERY));
    let (a, b) = ((121., 294.), (134., 306.));
    app.select_box(a, b, false);
    assert!(app.selected.contains(&id));
    app.view.cam_x += 1.;
    app.select_box(a, b, false);
    assert!(app.selected.is_empty());

    // The replacement match can reuse the same IDs and camera.
    app.view.cam_x -= 1.;
    let (mut other, _) = timed_route(100);
    app.install_session(other.session.take().unwrap());
    app.select_box(a, b, false);
    assert!(app.selected.is_empty());
    assert!(app.object_hits.borrow().ids().is_empty());
}

#[test]
fn missed_ticks_recheck_ownership_sight_and_survival() {
    let (mut app, id, start) = route_at(62, GROUND);
    assert!(app.catch_up_before_order(start + DELIVERY));
    let old_cell = (91., 300.);
    assert_eq!(app.object_hits.borrow().at(&app, old_cell), None);
    assert_eq!(app.world_action(old_cell).unwrap().select, Some(id));
    let s = app.session.as_mut().unwrap();
    s.sim.step(&[Command::AssignOwner {
        id,
        owner: yr_sim::OWNER_ENEMY,
    }]);
    app.select_box((121., 294.), (134., 306.), false);
    assert!(app.selected.is_empty());
    let s = app.session.as_mut().unwrap();
    // The selected unit cannot attack. The visible enemy blocks a move,
    // but losing sight must release that same cell for a ground order.
    app.selected = [garrison::spawn(s, "E1", 12, 19, Loco::Foot)].into();
    assert!(s.sight().contact(id).is_some());
    assert!(app.world_action(old_cell).unwrap().commands.is_empty());
    let s = app.session.as_mut().unwrap();
    s.explored_terrain_fog = true;
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    assert!(s.sight().contact(id).is_none());
    assert!(matches!(
        app.world_action(old_cell).unwrap().commands.as_slice(),
        [Command::Move { .. }]
    ));
    let s = app.session.as_mut().unwrap();
    s.sim.step(&[Command::Destroy { id }]);
    assert!(!s.sim.units().iter().any(|u| u.id == id));
    assert!(matches!(
        app.world_action(old_cell).unwrap().commands.as_slice(),
        [Command::Move { .. }]
    ));
}
