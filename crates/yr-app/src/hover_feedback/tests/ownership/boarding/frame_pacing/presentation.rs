use super::*;
use crate::object_hits::Submission;

// #1640 had frames three submissions and six display steps apart at
// 100 Hz. Use the same spacing on the authored van's straight drive.
const SHOWN: (f64, f64) = (127., 291.);
const LATEST: (f64, f64) = (186., 267.);
const GROUND: (f64, f64) = (181., 300.);
const BOX: ((f64, f64), (f64, f64)) = ((121., 294.), (134., 306.));

fn click(app: &mut App, at: Instant, point: (f64, f64)) {
    app.pan_input_at(at, |app| app.pointer_moved(point));
    for state in [ElementState::Pressed, ElementState::Released] {
        app.window_button_at(at, state, MouseButton::Left);
    }
}

fn queued() -> (App, u32, Instant, Vec<Submission>) {
    let (mut app, id) = timed_route(100);
    let start = app.last_tick;
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut notices = Vec::new();
    for step in (0..=62).chain([64, 67, 68]) {
        let now = start + app.display_period * step;
        let sample = app.frame_sample(now).unwrap();
        app.present_match_frame(sample);
        if step < 62 {
            continue;
        }
        if step != 62 {
            app.view.cam_x -= 7.5;
            app.view.cam_y += 5.25;
        }
        app.compose_at(&mut frame, SIZE.0, SIZE.1, now);
        let centre = match step {
            62 => SHOWN,
            64 => (146., 283.),
            67 => (170., 275.),
            _ => LATEST,
        };
        // Hover feedback for each new draw still uses its own pixels.
        assert_eq!(app.object_hits.borrow().at(&app, centre), Some(id));
        assert_eq!(app.world_action(centre).unwrap().select, Some(id));
        let session = app.session.as_ref().unwrap();
        notices.push(app.object_hits.get_mut().submission(session));
        if step == 62 {
            assert_eq!(session.sim.tick(), 39);
            assert_eq!(app.object_hits.borrow().at(&app, GROUND), None);
            notices[0].presented(1.);
        }
    }
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 42);
    assert_eq!(app.object_hits.borrow().at(&app, SHOWN), None);
    (app, id, start + Duration::from_micros(689_439), notices)
}

#[test]
fn clicks_follow_the_presented_vehicle_while_newer_frames_are_queued() {
    let (mut app, id, at, notices) = queued();
    let before = app.session.as_ref().unwrap().sim.save_bytes().unwrap();
    notices[1].presented(0.);
    click(&mut app, at, SHOWN);
    assert!(
        app.pending.is_empty(),
        "step 62 body queued {:?}",
        app.pending
    );
    assert_eq!(app.selected, [id].into());

    // The newest body must still be bare ground on the displayed frame.
    app.selected.clear();
    click(&mut app, at, LATEST);
    assert!(app.selected.is_empty());
    notices[3].presented(1.07);
    notices[2].presented(1.06);
    click(&mut app, at, LATEST);
    assert_eq!(app.selected, [id].into());
    assert!(app.pending.is_empty());
    click(&mut app, at, SHOWN);
    assert_eq!(
        app.pending,
        [Command::Move {
            id,
            x: Fix::from_raw(3712),
            y: Fix::from_raw(4992),
        }]
    );
    assert_eq!(
        app.session.as_ref().unwrap().sim.save_bytes().unwrap(),
        before
    );
}

#[test]
fn delayed_ground_orders_and_boxes_use_one_projection_per_event() {
    let (mut app, id, at, notices) = queued();
    click(&mut app, at, GROUND);
    assert_eq!(
        app.pending,
        [Command::Move {
            id,
            x: Fix::from_raw(3968),
            y: Fix::from_raw(4736),
        }]
    );
    app.pending.clear();
    app.selected.clear();
    app.displayed_input(|app| {
        // The anchor was in this cell, outside the painted body.
        let point = (91., 300.);
        assert_eq!(app.order_point(point).unwrap().unit, None);
        notices[3].presented(1.07);
        assert_eq!(app.world_action(point).unwrap().select, Some(id));
        app.select_box(BOX.0, BOX.1, false);
        assert_eq!(app.selected, [id].into());
    });
    app.displayed_input(|app| app.select_box(BOX.0, BOX.1, false));
    assert!(app.selected.is_empty());
}

#[test]
fn delayed_hits_still_require_current_ownership_sight_and_survival() {
    let (mut app, id, _, _notices) = queued();
    app.displayed_input(|app| {
        let s = app.session.as_mut().unwrap();
        s.sim.step(&[Command::AssignOwner {
            id,
            owner: yr_sim::OWNER_ENEMY,
        }]);
        app.select_box(BOX.0, BOX.1, false);
        assert!(app.selected.is_empty());
        let s = app.session.as_mut().unwrap();
        app.selected = [garrison::spawn(s, "E1", 12, 19, Loco::Foot)].into();
        assert!(s.sight().contact(id).is_some());
        assert!(app.world_action(SHOWN).unwrap().commands.is_empty());
        let s = app.session.as_mut().unwrap();
        s.explored_terrain_fog = true;
        s.sim.enable_exploration(vec![0; s.kinds.len()]);
        assert!(s.sight().contact(id).is_none());
        assert!(matches!(
            app.world_action(SHOWN).unwrap().commands.as_slice(),
            [Command::Move { .. }]
        ));
        app.session
            .as_mut()
            .unwrap()
            .sim
            .step(&[Command::Destroy { id }]);
        assert!(matches!(
            app.world_action(SHOWN).unwrap().commands.as_slice(),
            [Command::Move { .. }]
        ));
    });
}

#[test]
fn late_callbacks_cannot_restore_targets_after_resize_or_match_replacement() {
    for resize in [false, true] {
        let (mut app, _, _, notices) = queued();
        if resize {
            app.resize_window((SIZE.0 * 2, SIZE.1 * 2), 2.).unwrap();
        } else {
            let (mut other, _) = timed_route(100);
            app.install_session(other.session.take().unwrap());
        }
        notices[3].presented(2.);
        app.displayed_input(|app| {
            assert_eq!(app.order_point(SHOWN).unwrap().unit, None);
            assert_eq!(app.order_point(LATEST).unwrap().unit, None);
            assert!(app.input_projection() == app.camera.projection(&app.view));
        });
    }
}

#[test]
fn skipped_drawables_keep_the_visible_body_until_a_replacement_appears() {
    let (mut app, id, at, notices) = queued();
    let size = app.camera_size();
    // More submissions than the entire pick buffer pool. None replace
    // the presented van until the final drawable appears.
    let mut last = None;
    for i in 0..16 {
        let axes = app.camera.projection(&app.view);
        let hits = app.object_hits.get_mut();
        hits.begin(size, axes)[267 * size.0 as usize + 186] = id;
        let notice = hits.submission(app.session.as_ref().unwrap());
        if i != 15 {
            notice.presented(0.);
        }
        last = Some(notice);
    }
    click(&mut app, at, SHOWN);
    assert!(app.pending.is_empty());
    last.unwrap().presented(1.25);
    notices[3].presented(1.07);
    app.selected.clear();
    click(&mut app, at, LATEST);
    assert_eq!(app.selected, [id].into());
}

mod press;
