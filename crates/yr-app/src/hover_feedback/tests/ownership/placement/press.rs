use super::*;
use crate::object_hits::{pending_drawables::test_drawable, Submission};

const SIZE: (u32, u32) = (640, 480);

// Keep the pointer still while a pan replaces one actionable target with another.
fn two_views(mode: ServiceMode, reverse: bool) -> (App, [Command; 2], Submission) {
    let views = if reverse { [1, 0] } else { [0, 1] };
    let (app, commands, [earlier, later]) = submitted_views(mode, views);
    later.presented(1.04);
    (app, commands, earlier)
}

fn submitted_views(mode: ServiceMode, views: [u16; 2]) -> (App, [Command; 2], [Submission; 2]) {
    let (mut app, _, slot) = ready(SIZE, 1.);
    boarding::prepare_scene(&mut app);
    app.service_mode = mode;
    if mode == ServiceMode::Repair {
        for id in [1, 2] {
            engineer::damage(app.session.as_mut().unwrap(), id);
        }
    }
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let [(first, earlier), (second, later)] = views.map(|index| {
        let command = if mode == ServiceMode::None {
            app.placing = Some(slot);
            let site = (6 + index, 6);
            point_cell(&mut app, (f32::from(site.0) + 0.5, 6.5), SIZE);
            assert_eq!(app.placement_target(), Some((slot, site, true)));
            app.session.as_ref().unwrap().place(slot, site).unwrap()
        } else {
            let id = u32::from(index) + 1;
            point_at(&mut app, id, SIZE);
            let preview = app.world_action(app.cursor).unwrap();
            assert_eq!(preview.building_target, Some(id));
            let [command] = preview.commands.as_slice() else {
                panic!("expected one service order")
            };
            *command
        };
        app.compose(&mut frame, SIZE.0, SIZE.1);
        let report = app
            .object_hits
            .get_mut()
            .submission(app.session.as_ref().unwrap());
        (command, report)
    });
    assert_eq!(first == second, views[0] == views[1]);
    (app, [first, second], [earlier, later])
}

fn press(app: &mut App, time: f64, offset: f64) {
    let pos = (app.cursor.0 + offset, app.cursor.1);
    app.button_at_display_time(
        app.last_tick,
        ElementState::Pressed,
        MouseButton::Left,
        1.05,
        Some((time, pos)),
    );
}

fn assert_applied(app: &App, command: Command) {
    let sim = &app.session.as_ref().unwrap().sim;
    assert!(app.pending.is_empty());
    match command {
        Command::Repair { id, .. } => assert!(sim.repairing(id)),
        Command::Sell { id, .. } => assert!(!sim.buildings().iter().any(|b| b.id == id)),
        Command::PlaceProduced { x, y, .. } => {
            assert!(sim.buildings().iter().any(|b| b.cell == (x, y)))
        }
        _ => unreachable!(),
    }
}

#[test]
fn queued_building_presses_use_the_target_visible_at_button_down() {
    for mode in [ServiceMode::Repair, ServiceMode::Sell, ServiceMode::None] {
        for reverse in [false, true] {
            let (mut app, [expected, _], earlier) = two_views(mode, reverse);
            earlier.presented(1.);
            let tick = app.session.as_ref().unwrap().sim.tick();
            let current = app.window_to_cell(app.cursor).unwrap();
            press(&mut app, 1.02, 0.);
            assert_eq!(app.window_to_cell(app.cursor), Some(current));
            assert_eq!(
                app.pending,
                [expected],
                "{mode:?} at tick {tick}, reverse={reverse}"
            );
            app.window_button_at(app.last_tick, ElementState::Released, MouseButton::Left);
            assert_eq!(app.pending, [expected]);
            assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick);
            app.tick_session();
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), tick + 1);
            assert_applied(&app, expected);
        }
    }
}

#[test]
fn building_presses_check_the_native_time_and_pixel_before_using_history() {
    for (time, offset) in [(1.06, 0.), (1.02, 1.), (0., 0.), (0.90, 0.), (1.04, 0.)] {
        let (mut app, [_, delivered], earlier) = two_views(ServiceMode::Sell, false);
        earlier.presented(1.);
        press(&mut app, time, offset);
        assert_eq!(app.pending, [delivered], "time={time}, offset={offset}");
    }
    let (mut app, [first, _], earlier) = two_views(ServiceMode::Sell, false);
    let drawable = test_drawable(1, earlier);
    drawable.set(Some(1.));
    press(&mut app, 1.02, 0.);
    assert_eq!(app.pending, [first]);
}

#[test]
fn a_queued_sale_cannot_replace_a_missing_target_with_the_next_building() {
    for late in [false, true] {
        let (mut app, [first, second], earlier) = two_views(ServiceMode::Sell, false);
        let time = test_drawable(1, earlier);
        if !late {
            time.set(Some(1.));
        }
        app.session.as_mut().unwrap().step(&[first]);
        assert_eq!(app.world_action(app.cursor).unwrap().commands, [second]);
        press(&mut app, 1.02, 0.);
        assert!(app.pending.is_empty());
        time.set(Some(1.));
        release(&mut app);
        assert!(app.pending.is_empty());
    }
}

fn release(app: &mut App) {
    app.check_click_before_event(&WindowEvent::MouseInput {
        device_id: winit::event::DeviceId::dummy(),
        state: ElementState::Released,
        button: MouseButton::Left,
    });
    app.window_button_at(app.last_tick, ElementState::Released, MouseButton::Left);
}

#[test]
fn late_building_reports_preserve_the_pressed_pixel_and_order_tick() {
    for mode in [ServiceMode::Repair, ServiceMode::Sell, ServiceMode::None] {
        for reverse in [false, true] {
            let run = |late: bool| {
                let (mut app, [expected, _], earlier) = two_views(mode, reverse);
                let time = test_drawable(1, earlier.clone());
                if !late {
                    earlier.presented(1.);
                }
                press(&mut app, 1.02, 0.);
                if late {
                    app.check_click_before_event(&WindowEvent::Occluded(false));
                    assert!(
                        app.pending.is_empty(),
                        "{mode:?} at tick 4 queued {:?}",
                        app.pending
                    );
                    let hover = (110., 210.);
                    app.pointer_moved(hover);
                    if reverse {
                        earlier.presented(1.);
                    } else {
                        time.set(Some(1.));
                    }
                    app.check_click_before_event(&WindowEvent::Occluded(false));
                    assert_eq!(app.cursor, hover);
                }
                assert_eq!(app.pending, [expected], "{mode:?}, reverse={reverse}");
                release(&mut app);
                assert_eq!(app.pending, [expected]);
                assert_eq!(app.session.as_ref().unwrap().sim.tick(), 4);
                app.tick_session();
                let sim = &app.session.as_ref().unwrap().sim;
                assert_eq!(sim.tick(), 5);
                assert!(app.pending.is_empty());
                sim.state_hash()
            };
            assert_eq!(run(false), run(true));
        }
    }
}

#[test]
fn disputed_building_orders_commit_once_by_release_or_the_first_tick() {
    for mode in [ServiceMode::Repair, ServiceMode::Sell, ServiceMode::None] {
        for before_tick in [false, true] {
            let (mut app, [_, fallback], earlier) = two_views(mode, false);
            let time = test_drawable(1, earlier);
            press(&mut app, 1.02, 0.);
            assert!(app.pending.is_empty());
            if before_tick {
                release(&mut app);
                assert_eq!(app.pending, [fallback]);
            }
            app.tick_session();
            let sim = &app.session.as_ref().unwrap().sim;
            assert_eq!(sim.tick(), 5);
            assert_applied(&app, fallback);
            time.set(Some(1.));
            app.check_click_before_event(&WindowEvent::Occluded(false));
            if !before_tick {
                release(&mut app);
            }
            assert!(app.pending.is_empty());
        }
    }
}

#[test]
fn unchanged_building_targets_still_commit_on_button_down() {
    for mode in [ServiceMode::Repair, ServiceMode::Sell, ServiceMode::None] {
        let (mut app, [expected, _], [earlier, later]) = submitted_views(mode, [0, 0]);
        later.presented(1.04);
        let _time = test_drawable(1, earlier);
        press(&mut app, 1.02, 0.);
        assert_eq!(app.pending, [expected]);
    }
}

#[test]
fn missing_building_times_cannot_redirect_a_sale_to_a_later_redraw() {
    let (mut app, [first, delivery], [earlier, _]) = submitted_views(ServiceMode::Sell, [0, 1]);
    let _time = test_drawable(1, earlier);
    press(&mut app, 1.02, 0.);
    assert!(app.pending.is_empty());

    // Neither time is available. A new frame arrives after event delivery.
    point_at(&mut app, 1, SIZE);
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    app.object_hits
        .get_mut()
        .submission(app.session.as_ref().unwrap())
        .presented(1.06);
    assert_eq!(app.world_action(app.cursor).unwrap().commands, [first]);
    release(&mut app);
    assert_eq!(app.pending, [delivery]);
}
