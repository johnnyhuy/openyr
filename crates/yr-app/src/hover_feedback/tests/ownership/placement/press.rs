use super::*;
use crate::object_hits::{pending_drawables::test_drawable, Submission};

const SIZE: (u32, u32) = (640, 480);

// Keep the pointer still while a pan replaces one actionable target with another.
fn two_views(mode: ServiceMode, reverse: bool) -> (App, [Command; 2], Submission) {
    let (mut app, _, slot) = ready(SIZE, 1.);
    boarding::prepare_scene(&mut app);
    app.service_mode = mode;
    if mode == ServiceMode::Repair {
        for id in [1, 2] {
            engineer::damage(app.session.as_mut().unwrap(), id);
        }
    }
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let views = if reverse { [1, 0] } else { [0, 1] };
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
    assert_ne!(first, second);
    later.presented(1.04);
    (app, [first, second], earlier)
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
            assert!(app.pending.is_empty());
            match expected {
                Command::Repair { id, .. } => assert!(sim.repairing(id)),
                Command::Sell { id, .. } => assert!(!sim.buildings().iter().any(|b| b.id == id)),
                Command::PlaceProduced { x, y, .. } => {
                    assert!(sim.buildings().iter().any(|b| b.cell == (x, y)))
                }
                _ => unreachable!(),
            }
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
    let (mut app, [first, second], earlier) = two_views(ServiceMode::Sell, false);
    earlier.presented(1.);
    app.session.as_mut().unwrap().step(&[first]);
    assert_eq!(app.world_action(app.cursor).unwrap().commands, [second]);
    press(&mut app, 1.02, 0.);
    assert!(app.pending.is_empty());
}
