use super::*;
use yr_app::snapshot;
use yr_sim::{terrain::Loco, OWNER_ENEMY};

const SIZE: (u32, u32) = (800, 600);

fn courtyard(zoom: f32) -> (App, u32, u32) {
    let (mut app, other, _) = scene(SIZE);
    let s = app.session.as_mut().unwrap();
    s.sim.set_ai(None);
    let courier = garrison::spawn(s, "E1", 14, 16, Loco::Foot);
    app.view.zoom = zoom;
    app.map.as_mut().unwrap().rgba = [35, 52, 60, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(idle_reload::bank()));
    app.pointer.focused = true;
    point_at(&mut app, courier, SIZE);
    (app, courier, other)
}

fn paint(app: &App) -> Vec<u8> {
    let (w, h) = app.frame_size;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    frame
}

#[test]
fn unit_pixels_select_the_visible_courier_above_the_ground_tile() {
    for zoom in [1.0, 1.5, 2.0] {
        let (mut app, id, other) = courtyard(zoom);
        let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let (x, y) = app.cursor;
        let head = (x, y - 3. * f64::from(zoom));
        app.pointer_moved(head);
        let frame = paint(&app);
        let at = (head.1 as usize * SIZE.0 as usize + head.0 as usize) * 4;
        assert_ne!(&frame[at..at + 3], &[35, 52, 60]);
        if zoom == 1. {
            // Every painted body pixel takes the ID. The separate shadow and
            // transparent pixels of the authored 9 by 9 sheet leave it clear.
            let sheet = idle_reload::courier_sheet();
            for (i, &index) in sheet[8 + 24 * 8..].iter().take(81).enumerate() {
                let pos = (x + (i % 9) as f64 - 4., y + (i / 9) as f64 - 4.);
                assert_eq!(
                    app.object_hits.borrow().at(&app, pos),
                    (index != 0).then_some(id)
                );
            }
        }
        let point = app.window_to_cell(head).unwrap();
        assert_ne!((point.0.floor() as i32, point.1.floor() as i32), (14, 16));
        let cursor = app.cursor_kind(SIZE);
        eprintln!("Head zoom {zoom} at {head:?} over {point:?} gave {cursor:?} for {id}");
        capture(&app, &format!("head-{zoom}"));
        click(&mut app);
        capture(&app, &format!("clicked-{zoom}"));
        assert_eq!(cursor, Kind::Select);
        assert_eq!(app.selected, [id].into());
        assert!(app.pending.is_empty());
        app.shift = true;
        app.selected = [other].into();
        assert_eq!(app.hover_target(SIZE).unwrap().id, id);
        click(&mut app);
        assert_eq!(app.selected, [id, other].into());
        click(&mut app);
        assert_eq!(app.selected, [other].into());
        assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    }
}

#[test]
fn unit_hits_expire_when_only_the_fractional_camera_origin_moves() {
    let (mut app, id, _) = courtyard(1.0);
    let session = app.session.as_ref().unwrap();
    let unit = session.sim.units().iter().find(|u| u.id == id).unwrap();
    let (mx, my) = yr_app::interaction::ground_point(
        app.map.as_ref().unwrap(),
        session.sim.terrain(),
        session.animations.pose(unit).0,
    );
    let saved = snapshot::encode(session).unwrap();
    let tick = session.sim.tick();
    app.invalidate_pointer();
    app.view.cam_x = mx - 100.5;
    app.view.cam_y = my - 160.0;
    let now = Instant::now();
    app.update_camera(now, SIZE);
    let old_frame = paint(&app);
    let rounded_x = app.view.cam_x;
    let old_x = app.camera.origin(&app.view).0;
    let point = |x: u32| (f64::from(x), 157.0);
    let hit = |app: &App, x| app.order_point(point(x)).unwrap().unit;
    let right_edge = (96..=106)
        .rev()
        .find(|&x| hit(&app, x) == Some(id))
        .unwrap();

    let arrow = PhysicalKey::Code(KeyCode::ArrowRight);
    app.keyboard_input(arrow, ElementState::Pressed, None, false, false);
    // Cross a sprite rounding boundary without changing the rounded camera.
    app.update_camera(now + Duration::from_nanos(1), SIZE);
    app.keyboard_input(arrow, ElementState::Released, None, false, false);
    assert_eq!(app.view.cam_x, rounded_x);
    let new_x = app.camera.origin(&app.view).0;
    assert!(new_x > old_x);
    let stale = hit(&app, right_edge);

    let new_frame = paint(&app);
    let offset = ((157 * SIZE.0 + right_edge) * 4) as usize;
    assert_ne!(
        &old_frame[offset..offset + 4],
        &new_frame[offset..offset + 4]
    );
    assert_eq!(hit(&app, right_edge), None);
    let moved = hit(&app, right_edge - 1);
    assert_eq!(moved, Some(id));
    assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    println!(
        "tick {tick}: camera x={old_x:.9} to {new_x:.9}; pixel ({right_edge}, 157) was {id}, before redraw {stale:?}, shifted hit {moved:?}"
    );
    assert_eq!(stale, None, "previous frame's body ID survived the pan");
}

#[test]
fn radar_recenter_drops_the_previous_fractional_pan_origin() {
    let (mut app, id, _) = courtyard(1.0);
    let size = (801, 600);
    let destination = (20.0, 15.0);
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let tick = app.session.as_ref().unwrap().sim.tick();
    app.frame_size = size;
    app.selected.clear();
    app.invalidate_pointer();
    app.radar_pan(destination);
    let now = Instant::now();
    app.update_camera(now, size);
    let expected = paint(&app);
    let origin = app.camera.origin(&app.view);
    let hit = |app: &App, x| app.order_point((f64::from(x), 222.0)).unwrap().unit;
    let edge = (103..=113)
        .rev()
        .find(|&x| hit(&app, x) == Some(id))
        .unwrap();

    let arrow = PhysicalKey::Code(KeyCode::ArrowRight);
    app.keyboard_input(arrow, ElementState::Pressed, None, false, false);
    app.update_camera(now + Duration::from_nanos(1), size);
    app.keyboard_input(arrow, ElementState::Released, None, false, false);
    let panned = app.camera.origin(&app.view);
    assert!(panned.0 > origin.0);
    assert_eq!(f64::from(app.view.cam_x), origin.0);
    assert!(paint(&app) != expected);
    assert_eq!(hit(&app, edge), None);
    assert_eq!(hit(&app, edge - 1), Some(id));

    app.radar_pan(destination);
    assert_eq!(f64::from(app.view.cam_x), origin.0);
    let returned = app.camera.origin(&app.view);
    let frame = paint(&app);
    let pixel_hit = hit(&app, edge);
    let differing_pixels = frame
        .as_chunks::<4>()
        .0
        .iter()
        .zip(expected.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    if let Some(out) = std::env::var_os("OPENYR_RADAR_RECENTER_PROOF") {
        std::fs::write(
            std::path::PathBuf::from(out).join("radar-recenter.png"),
            yr_render::png::encode_rgba(size.0, size.1, &frame),
        )
        .unwrap();
    }
    assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    println!(
        "tick {tick}: camera x={:.9}, pan x={:.9}, recenter x={:.9}; {differing_pixels} differing pixels, hit at ({edge}, 222) = {pixel_hit:?}",
        origin.0, panned.0, returned.0
    );
    assert_eq!(
        returned, origin,
        "radar recenter retained the old pan fraction"
    );
    assert_eq!(differing_pixels, 0);
    assert_eq!(pixel_hit, Some(id));
}

#[test]
fn blocked_camera_pan_preserves_the_frame_and_body_hit() {
    let (mut app, id, _) = courtyard(1.5);
    let size = (801, 600);
    app.frame_size = size;
    app.map.as_mut().unwrap().origin_x -= 705;
    app.view.cam_x = 1178.0;
    app.view.cam_y = 502.0;
    app.selected.clear();
    app.invalidate_pointer();
    let now = Instant::now();
    app.update_camera(now, size);
    let at_edge = paint(&app);
    let origin = app.camera.origin(&app.view);
    let hit = |app: &App, x| app.order_point((f64::from(x), 222.0)).unwrap().unit;
    let right_edge = (95..=115)
        .rev()
        .find(|&x| hit(&app, x) == Some(id))
        .unwrap();
    let session = app.session.as_ref().unwrap();
    let saved = snapshot::encode(session).unwrap();
    let tick = session.sim.tick();

    let right = PhysicalKey::Code(KeyCode::ArrowRight);
    let left = PhysicalKey::Code(KeyCode::ArrowLeft);
    app.keyboard_input(right, ElementState::Pressed, None, false, false);
    app.update_camera(now + Duration::from_nanos(1), size);
    app.keyboard_input(right, ElementState::Released, None, false, false);
    let panned = app.camera.origin(&app.view);
    assert_eq!(f64::from(app.view.cam_x), origin.0);
    let frame = paint(&app);
    let pixel_hit = hit(&app, right_edge);
    let changed = frame
        .as_chunks::<4>()
        .0
        .iter()
        .zip(at_edge.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    if let Some(dir) = std::env::var_os("OPENYR_CAMERA_BOUND_PROOF") {
        std::fs::write(
            PathBuf::from(dir).join("camera-bound.png"),
            yr_render::png::encode_rgba(size.0, size.1, &frame),
        )
        .unwrap();
    }
    app.keyboard_input(left, ElementState::Pressed, None, false, false);
    app.update_camera(now + Duration::from_nanos(2), size);
    app.keyboard_input(left, ElementState::Released, None, false, false);
    let reversed = app.camera.origin(&app.view);
    assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    println!(
        "tick {tick}: bound x={:.9}, blocked pan x={:.9}, reversed x={:.9}; {changed} changed pixels and body hit at ({right_edge}, 222) is {pixel_hit:?}",
        origin.0, panned.0, reversed.0
    );
    assert_eq!(
        panned, origin,
        "blocked pan crossed the precise camera bound"
    );
    assert!(reversed.0 < origin.0);
    assert_eq!(changed, 0);
    assert_eq!(pixel_hit, Some(id));
}

#[test]
fn unit_pixels_let_the_top_unit_win_and_drop_lost_contacts() {
    let (mut app, back, other) = courtyard(1.);
    let s = app.session.as_mut().unwrap();
    let front = garrison::spawn(s, "E1", 14, 16, Loco::Foot);
    let (x, y) = app.cursor;
    let head = (x, y - 3.);
    app.pointer_moved(head);
    paint(&app);
    assert_eq!(app.world_action(head).unwrap().select, Some(front));
    assert_eq!(
        app.world_action((x - 4., y - 4.)).unwrap().cursor,
        Kind::Move
    );
    app.service_mode = ServiceMode::Sell;
    assert_eq!(app.world_action(head).unwrap().cursor, Kind::NoSell);
    app.service_mode = ServiceMode::None;
    app.attack_move = true;
    assert_eq!(
        app.world_action(head).unwrap().commands,
        [Command::AttackMove {
            id: other,
            x: Fix::from_raw(13 * 256 + 128),
            y: Fix::from_raw(15 * 256 + 128)
        }]
    );
    app.attack_move = false;
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::AssignOwner {
            id: front,
            owner: OWNER_ENEMY,
        }]);
    paint(&app);
    let action = app.world_action(head).unwrap();
    assert_eq!(app.hover_target(SIZE).unwrap().id, front);
    assert_eq!(
        action.commands,
        [Command::Attack {
            id: other,
            target: front
        }]
    );
    click(&mut app);
    assert_eq!(app.pending, action.commands);
    app.pending.clear();
    let s = app.session.as_mut().unwrap();
    // The unit behind the contact also provides sight until it leaves.
    s.sim.step(&[Command::Destroy { id: back }]);
    s.explored_terrain_fog = true;
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    assert_ne!(app.world_action(head).unwrap().cursor, Kind::Attack);
    paint(&app);
    assert_eq!(app.order_point(head).unwrap().unit, None);
    assert_ne!(app.world_action(head).unwrap().cursor, Kind::Attack);
}

#[test]
fn unit_pixels_follow_the_walk_and_release_the_hit_on_entry() {
    let (mut app, _, _) = courtyard(1.);
    let mut s = garrison::fixture("2");
    s.sim.set_ai(None);
    let id = garrison::spawn(&mut s, "E1", 16, 17, Loco::Foot);
    s.step(&[]);
    app.session = Some(s);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_with_courier()));
    app.menu.settings.tooltips = false;
    app.selected.clear();
    point_at(&mut app, id, SIZE);
    let (x, y) = app.cursor;
    let head = (x, y - 3.);
    app.pointer_moved(head);
    paint(&app);
    capture(&app, "walk-head");
    click(&mut app);
    assert_eq!(app.selected, [id].into());
    // The house centre is 3.5 tiles east and 1.5 south of the courier.
    // The painted trim sits 17 pixels above that centre.
    let roof = (x + 60., y + 58.);
    app.pointer_moved(roof);
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    capture(&app, "walk-roof");
    click(&mut app);
    assert_eq!(app.pending, [Command::EnterBuilding { id, building: 1 }]);
    let mut last = head;
    let mut samples = 0;
    for _ in 0..16 {
        app.tick_session();
        if !app.session.as_ref().unwrap().sim.occupants(1).is_empty() {
            assert_ne!(app.world_action(last).unwrap().select, Some(id));
            break;
        }
        for fraction in [0., 0.25, 0.5, 0.75, 1.] {
            let s = app.session.as_mut().unwrap();
            s.animations.present(fraction);
            let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
            let ((a, b), _) = s.animations.pose(unit);
            let at = (
                (x + 30. * f64::from(a - b + 1.)).round(),
                (y + 15. * f64::from(a + b - 33.)).round() - 3.,
            );
            paint(&app);
            assert_eq!(app.order_point(at).unwrap().unit, Some(id));
            assert_eq!(app.world_action(at).unwrap().select, Some(id));
            capture(&app, &format!("walk-{samples:02}"));
            last = at;
            samples += 1;
        }
    }
    assert!(samples >= 5);
    let occupants = app.session.as_ref().unwrap().sim.occupants(1);
    assert_eq!(occupants.len(), 1);
    assert_eq!(occupants[0].id, id);
    paint(&app);
    assert_ne!(app.order_point(last).unwrap().unit, Some(id));
    capture(&app, "walk-inside");
    click(&mut app);
    assert_eq!(app.selected, [1].into());
    assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
    capture(&app, "walk-selected");
    click(&mut app);
    assert_eq!(app.pending, [Command::Evacuate { building: 1 }]);
    app.tick_session();
    let sim = &app.session.as_ref().unwrap().sim;
    assert!(sim.occupants(1).is_empty());
    assert!(sim.units().iter().any(|u| u.id == id));
    capture(&app, "walk-outside");
    eprintln!("Walk checked {samples} positions through entry");
}

#[test]
fn retail_unit_pixels_select_infantry_and_vehicles_from_the_opening_formation() {
    use yr_app::match_config::Country;
    use yr_sim::OWNER_PLAYER;
    let Some(dir) = retail_directory() else {
        return;
    };
    let map = "XMP29U2.MAP";
    let root = dir.to_str().unwrap();
    let mut app = new_app(root.into(), map.into(), 1);
    let size = (1280, 800);
    app.frame_size = size;
    app.pointer.focused = true;
    app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
    app.sprites = load_sprites(root, map);
    let s = mobile_opening::match_on_map(root, map, Country::America, 10);
    let saved = snapshot::encode(&s).unwrap();
    if let Some(path) = std::env::var_os("OPENYR_PICK_PRIVATE") {
        let path = PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        snapshot::save(&s, &path.join("formation.oyrsave")).unwrap();
    }
    let formation = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER)
        .map(|u| (u.id, u.loco == Loco::Foot))
        .collect::<Vec<_>>();
    assert_eq!(formation.len(), 11);
    app.session = Some(s);
    for zoom in [0.5, 1., 2.] {
        let mut missed = [0; 2];
        let mut covered = [0; 2];
        app.view.zoom = zoom;
        app.selected.clear();
        point_at(&mut app, formation[0].0, size);
        paint(&app);
        let mut seen = std::collections::BTreeSet::new();
        let mut clicks = [None; 2];
        let s = app.session.as_ref().unwrap();
        for y in 0..size.1 {
            for x in 0..size.0 - SIDEBAR_W {
                let pos = (f64::from(x), f64::from(y));
                let Some(id) = app.object_hits.borrow().at(&app, pos) else {
                    continue;
                };
                let Some(&(_, foot)) = formation.iter().find(|&&(u, _)| u == id) else {
                    continue;
                };
                let group = usize::from(foot);
                let point = app.window_to_cell(pos).unwrap();
                let ground = yr_app::interaction::at_frame(
                    s,
                    &s.animations,
                    &app.selected,
                    point,
                    false,
                    false,
                    ServiceMode::None,
                );
                if ground.select != Some(id) {
                    missed[group] += 1;
                    clicks[group] = Some((pos, id));
                }
                assert_eq!(app.world_action(pos).unwrap().select, Some(id));
                covered[group] += 1;
                seen.insert(id);
            }
        }
        assert_eq!(seen.len(), formation.len());
        for sample in clicks {
            let (pos, id) = sample.expect("a visible pixel outside the ground target");
            app.selected.clear();
            app.pointer_moved(pos);
            assert_eq!(app.hover_target(size).unwrap().id, id);
            click(&mut app);
            assert_eq!(app.selected, [id].into());
            assert!(app.pending.is_empty());
        }
        eprintln!(
            "At {zoom}x visible {covered:?}, missed by ground {missed:?} (vehicles, infantry)"
        );
    }
    assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
}

#[test]
fn unit_pixels_keep_hover_and_order_feedback_on_the_moving_body() {
    let (mut app, id, _) = courtyard(1.);
    let s = app.session.as_mut().unwrap();
    s.step(&[Command::AssignOwner {
        id,
        owner: OWNER_ENEMY,
    }]);
    s.step(&[Command::Move {
        id,
        x: Fix::from_int(18),
        y: Fix::from_int(16),
    }]);
    let now = Instant::now();
    let (cx, cy) = app.cursor;
    let mut matched = 0;
    let mut centres = Vec::new();
    for phase in [0., 0.25, 0.5, 0.75, 1.] {
        let s = app.session.as_mut().unwrap();
        assert!(s.animations.present(phase));
        let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let ((x, y), _) = s.animations.pose(unit);
        let c = (
            cx as f32 + 30. * (x - y + 2.),
            cy as f32 + 15. * (x + y - 30.),
        );
        centres.push(c);
        let pos = (f64::from(c.0.round()), f64::from(c.1.round()) - 3.);
        app.pointer_moved(pos);
        paint(&app);
        let action = app.world_action(pos).unwrap();
        assert_eq!(action.cursor, Kind::Attack);
        app.order_feedback.clear();
        capture(&app, &format!("hover-{}", (phase * 4.) as usize));
        app.acknowledge_order(&action, pos, now);
        let mut actual = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut expected = actual.clone();
        app.draw_hover_target(&mut actual, SIZE);
        draw_brackets(&mut expected, SIZE, c, 20., ENEMY_COL);
        crate::unit_status::draw_health(&mut expected, SIZE, (c.0, c.1 - 16.), 28., 1.);
        let brackets = actual == expected;
        actual.fill(0);
        expected.fill(0);
        app.draw_order_marker(&mut actual, SIZE, now);
        draw_diamond(&mut expected, SIZE, c, 14., [0, 0, 0, 255], None);
        for half in [12., 8.] {
            draw_diamond_outline(&mut expected, SIZE.0, SIZE.1, c.0, c.1, half, ENEMY_COL);
        }
        let marker = actual == expected;
        eprintln!("Feedback phase {phase} at {c:?} hover {brackets} marker {marker}");
        matched += usize::from(brackets && marker);
        capture(&app, &format!("feedback-{}", (phase * 4.) as usize));
    }
    assert_ne!(centres.first(), centres.last());
    assert_eq!(matched, 5);
}
