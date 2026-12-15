use super::*;
use yr_app::snapshot;

const SIZE: (u32, u32) = (800, 600);

// Simple boxes for the courier and shuttle. Give the lower marks a distinct
// colour so the compositor can detect a stray corner anywhere in the frame.
fn sheet(w: u16, h: u16, n: u16) -> Vec<u8> {
    let mut bytes = [0, w, h, n]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let mut data = Vec::new();
    for i in 0..n {
        let (y, width, height) = match (n, i) {
            (4, 2) => (5, 18, 30),
            (4, 3) => (4, 36, 32),
            (20, 16..=19) => (0, 2, 2),
            _ => (0, 1, 1),
        };
        for field in [0u16, y, width, height] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.extend(1u32.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((8 + 24 * u32::from(n) + data.len() as u32).to_le_bytes());
        for row in 0..height {
            for x in 0..width {
                data.push(if width == 2 {
                    if x == 0 {
                        i as u8
                    } else {
                        19
                    }
                } else if row == height - 1 && x == 0 {
                    2
                } else if row < 4 && (row == 0 || row == 3 || x == 0 || x == width - 1) {
                    1
                } else {
                    0
                });
            }
        }
    }
    bytes.extend(data);
    bytes
}

const OBJECTS: &str =
    "[Infantry]\n0=Neutral,E1,108,16,16,0,Guard,0\n[Units]\n0=Neutral,MTNK,156,18,14,0\n";

fn neutral() -> Session {
    let mut pal = vec![0; 768];
    for (index, rgb) in [
        (1, [12, 12, 12]),
        (2, [62, 61, 58]),
        (16, [7, 55, 30]),
        (17, [63, 45, 4]),
        (18, [60, 15, 8]),
        (19, [1, 6, 10]),
        (141, [12, 18, 22]),
    ] {
        pal[index * 3..index * 3 + 3].copy_from_slice(&rgb);
    }
    let mut s = session_with_files(
        OBJECTS,
        "",
        vec![
            ("PALETTE.PAL".into(), pal),
            ("SELECT.SHP".into(), sheet(75, 64, 4)),
            ("PIPS.SHP".into(), sheet(16, 16, 20)),
        ],
    );
    s.sim.set_ai(None);
    s
}

fn fixture() -> Session {
    let mut s = neutral();
    let owners = s
        .sim
        .units()
        .iter()
        .map(|u| Command::AssignOwner {
            id: u.id,
            owner: yr_sim::OWNER_PLAYER,
        })
        .collect::<Vec<_>>();
    s.sim.step(&owners);
    s
}

#[test]
fn mobile_status_follows_the_pointer_click_reload_and_cancel() {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map(OBJECTS)));
    app.session = Some(fixture());
    app.selected.clear();
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();

    for (kind, width, filled) in [("E1", 18, 3), ("MTNK", 36, 10)] {
        let s = app.session.as_ref().unwrap();
        let unit = s
            .sim
            .units()
            .iter()
            .find(|u| s.kinds[u.kind as usize] == kind)
            .unwrap();
        let id = unit.id;
        assert!(s.unit_indicator(unit.kind).is_some());
        for zoom in [0.5, 1., 2.] {
            app.view.zoom = zoom;
            point_at(&mut app, id, SIZE);
            let point = app.cursor;
            let away = (point.0 - 94., point.1 + 71.);
            let paint = |app: &App, stage: &str, selected: bool| {
                let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                app.compose(&mut frame, SIZE.0, SIZE.1);
                let edges = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| **p == [251, 247, 235, 255])
                    .count();
                assert_eq!(
                    edges,
                    if selected { 2 * width + 4 } else { 0 },
                    "{kind} {stage} zoom {zoom}"
                );
                if zoom == 1. {
                    capture(app, &format!("field-{kind}-{stage}"));
                }
                assert_eq!(app.selected.contains(&id), selected);
                assert!(app.pending.is_empty());
                assert_eq!(
                    snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
                frame
            };
            app.pointer_moved(away);
            let off = paint(&app, "clear", false);
            app.pointer_moved(point);
            assert_eq!(app.cursor_kind(SIZE), Kind::Select);
            let hover = paint(&app, "hover", false);
            let changes = |a: &[u8], b: &[u8]| {
                a.as_chunks::<4>()
                    .0
                    .iter()
                    .zip(b.as_chunks::<4>().0)
                    .filter(|(u, v)| u != v)
                    .count()
            };
            assert_eq!(changes(&hover, &off), 4 * filled, "{kind} {zoom}");
            click(&mut app);
            let reference = paint(&app, "click", true);
            app.pointer_moved(away);
            assert!(paint(&app, "selected", true) == reference);
            let mut restored = fixture();
            snapshot::restore(&mut restored, &saved).unwrap();
            app.session = Some(restored);
            assert!(paint(&app, "restored", true) == reference);
            app.pointer_button(ElementState::Pressed, MouseButton::Right);
            app.pointer_button(ElementState::Released, MouseButton::Right);
            assert!(paint(&app, "cancel", false) == off);
        }
    }
}

#[test]
fn inspect_a_neutral_body_without_commands_and_drop_it_on_lost_sight() {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 1.;
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map(OBJECTS)));
    let mut s = neutral();
    let ids = s.sim.units().iter().map(|u| u.id).collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    s.explored_terrain_fog = true;
    s.sim.enable_exploration(vec![5; s.kinds.len()]);
    let scout = garrison::spawn(&mut s, "E1", 16, 18, yr_sim::terrain::Loco::Foot);
    app.session = Some(s);
    app.selected.clear();
    let paint = |app: &App| {
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        app.compose(&mut frame, SIZE.0, SIZE.1);
        frame
    };
    for id in ids {
        point_at(&mut app, id, SIZE);
        paint(&app);
        let point = app.cursor;
        assert_eq!(app.order_point(point).unwrap().unit, Some(id));
        let before = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        assert_eq!(app.cursor_kind(SIZE), Kind::Select);
        assert_eq!(app.hover_target(SIZE).unwrap().id, id);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
        click(&mut app);
        assert_eq!(app.selected, [id].into());
        app.pointer_moved((point.0 + 60., point.1 + 85.));
        assert_eq!(app.cursor_kind(SIZE), Kind::Pointer);
        let action = app.world_action(app.cursor).unwrap();
        assert!(action.commands.is_empty());
        for code in [KeyCode::KeyD, KeyCode::KeyS] {
            key(&mut app, code, ElementState::Pressed);
            key(&mut app, code, ElementState::Released);
        }
        assert!(app.pending.is_empty());
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            before
        );
        app.pointer_moved(point);
    }
    // The previous paint still contains the neutral ID at this pixel.
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::Remove { id: scout }]);
    assert!(app.hover_target(SIZE).is_none());
    app.tick_session();
    assert!(app.selected.is_empty());
    paint(&app);
    assert_eq!(app.order_point(app.cursor).unwrap().unit, None);
}

#[test]
fn team_numbers_follow_selected_and_hovered_units_without_becoming_hits() {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map(OBJECTS)));
    app.session = Some(fixture());
    let before = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let number_pixels = |app: &App| {
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        app.compose(&mut frame, SIZE.0, SIZE.1);
        frame
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                matches!(*p, [255, 222, 83, 255] | [24, 22, 15, 255]).then_some((i, *p))
            })
            .collect::<Vec<_>>()
    };
    for name in ["E1", "MTNK"] {
        let s = app.session.as_ref().unwrap();
        let id = s
            .sim
            .units()
            .iter()
            .find(|u| s.kinds[u.kind as usize] == name)
            .unwrap()
            .id;
        for zoom in [0.5, 1., 2.] {
            app.view.zoom = zoom;
            point_at(&mut app, id, SIZE);
            let point = app.cursor;
            app.selected = [id].into();
            app.control = true;
            press_key(&mut app, KeyCode::Digit3);
            let three = number_pixels(&app);
            assert_eq!(three.len(), 100);
            press_key(&mut app, KeyCode::Digit7);
            app.control = false;
            let seven = number_pixels(&app);
            assert_ne!(three, seven);
            assert_eq!(seven.len(), 100);
            assert!(seven.iter().all(|(i, _)| {
                let (x, y) = (i % SIZE.0 as usize, i / SIZE.0 as usize);
                app.object_hits
                    .borrow()
                    .at(&app, (x as f64, y as f64))
                    .is_none()
            }));
            if zoom == 1. {
                capture(&app, &format!("number-{name}-selected"));
            }
            app.selected.clear();
            assert_eq!(number_pixels(&app), seven);
            if zoom == 1. {
                capture(&app, &format!("number-{name}-hover"));
            }
            app.pointer_moved((point.0 - 110., point.1 + 82.));
            assert!(number_pixels(&app).is_empty());
            app.control = true;
            press_key(&mut app, KeyCode::Digit7);
            app.control = false;
            app.pointer_moved(point);
            assert!(number_pixels(&app).is_empty());
        }
    }
    assert!(app.pending.is_empty());
    assert!(before == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
}
