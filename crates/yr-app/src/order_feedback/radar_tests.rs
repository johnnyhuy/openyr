use super::*;
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

#[test]
fn radar_click_without_a_match_does_not_accept_stale_selection() {
    let mut app = new_app(String::new(), String::new(), 1);
    app.selected.extend([7, 9]);
    for (armed, modifiers, _) in order_modes() {
        app.modifiers_changed(modifiers);
        app.attack_move = armed;
        app.radar_click((12.75, 20.25));
        assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
        assert_eq!(app.selected, [7, 9].into());
        assert_eq!(app.attack_move, armed);
    }
}

#[test]
fn retail_radar_input_acknowledges_orders_with_unchanged_commands_and_save_bytes() {
    let directory = crate::menu_flow::retail_directory();
    if !directory.is_dir() {
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    let mut session = app.load_session().unwrap();
    session.sim.set_ai(None);
    let own = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER && u.weapon.is_some())
        .unwrap()
        .id;
    let slot = place_radar(&mut session);
    assert!(!session.radar.ready());
    app.session = Some(session);
    app.selected = [own].into();
    app.pointer_moved((1200.0, 100.0));
    assert_eq!(app.cursor_kind(app.camera_size()), Kind::Pointer);
    click(&mut app, MouseButton::Left);
    assert!(
        app.pending.is_empty() && app.order_feedback.0.is_none(),
        "opening radar ignores orders"
    );
    while !app.session.as_ref().unwrap().radar.ready() {
        app.session.as_mut().unwrap().step(&[]);
        assert!(app.session.as_ref().unwrap().sim.tick() < 3000);
    }
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut receipts = Vec::new();
    for size in [(640, 480), (1000, 700), (1280, 800)] {
        app.resize_window(size, 1.0).unwrap();
        let (pos, cell) = destination(&app, size, own);
        check_camera_pan_ownership(&mut app, size, pos, cell, own);
        for zoom in [0.5, 1.0, 2.0] {
            app.view.zoom = zoom;
            app.center_world_at(cell, (size.0 - SIDEBAR_W, size.1));
            for (armed, modifiers, attack_move) in order_modes() {
                app.selected = [own].into();
                app.modifiers_changed(modifiers);
                app.attack_move = armed;
                let camera = (app.view.cam_x, app.view.cam_y);
                let selection = app.selected.clone();
                let (x, y) = App::cell_leptons(cell);
                let expected = if attack_move {
                    Command::AttackMove { id: own, x, y }
                } else {
                    Command::Move { id: own, x, y }
                };
                app.pointer_moved(pos);
                assert_eq!(
                    app.cursor_kind(size),
                    if attack_move {
                        Kind::AttackMove
                    } else {
                        Kind::Move
                    },
                    "{size:?} {zoom}x, A armed {armed}, {modifiers:?}"
                );
                assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
                click(&mut app, MouseButton::Left);
                assert_eq!(
                    app.pending,
                    [expected],
                    "{size:?} {zoom}x, A armed {armed}, {modifiers:?}"
                );
                assert!(!app.attack_move);
                assert_eq!(app.control, modifiers.control_key());
                assert_eq!(app.shift, modifiers.shift_key());
                assert_eq!(app.selected, selection);
                assert_eq!((app.view.cam_x, app.view.cam_y), camera);
                assert_eq!(app.view.zoom, zoom);
                let at = app.order_feedback.0.as_ref().unwrap().at;
                assert_eq!(
                    app.order_feedback.message(at),
                    Some(if attack_move {
                        "Attack-move order sent (1 unit)"
                    } else {
                        "Move order sent (1 unit)"
                    })
                );
                if zoom == 1.0 {
                    let name = if armed {
                        "attack-move"
                    } else if attack_move {
                        "ctrl-shift-attack-move"
                    } else {
                        "move"
                    };
                    if attack_move || modifiers.is_empty() {
                        proof(&app, size, name, at);
                    }
                }
                app.modifiers_changed(ModifiersState::empty());
                app.pending.clear();
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
                click(&mut app, MouseButton::Right);
                assert!(app.order_feedback.0.is_none() && app.selected.is_empty());
                assert_eq!(app.cursor_kind(size), Kind::Pointer);
                // Empty selection navigates without displaying an order acknowledgement.
                click(&mut app, MouseButton::Left);
                assert!(app.order_feedback.0.is_none() && app.pending.is_empty());
                app.radar_drag = false;
            }
        }
        println!("Passed {size:?} powered radar at three zooms with plain, Control, Shift, Ctrl+Shift and A orders.");
        receipts.push(serde_json::json!({"size":size,"position":pos,"cell":cell}));
    }
    app.selected = [own].into();
    let size = app.camera_size();
    let (pos, _) = destination(&app, size, own);
    app.pointer_moved((f64::from(size.0 - 1), pos.1));
    assert_eq!(
        app.cursor_kind(size),
        Kind::Pointer,
        "outside the radar target"
    );
    app.pointer_moved((200.0, 180.0));
    for button in [MouseButton::Left, MouseButton::Right] {
        app.pointer_button(ElementState::Pressed, button);
        app.pointer_moved(pos);
        assert_eq!(app.cursor_kind(size), Kind::Pointer, "held {button:?}");
        app.pointer_button(ElementState::Released, button);
        app.selected = [own].into();
        app.pointer_moved((200.0, 180.0));
    }
    app.focus_changed(false);
    app.pointer_moved(pos);
    assert!(app.custom_cursor_art(size).is_none());
    click(&mut app, MouseButton::Left);
    assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
    app.focus_changed(true);
    app.pointer_moved(pos);
    app.open_menu(yr_app::menu::Page::Pause);
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    click(&mut app, MouseButton::Left);
    assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
    app.menu.set(yr_app::menu::Page::Closed);
    app.resize_window((640, 480), 1.0).unwrap();
    click(&mut app, MouseButton::Left);
    assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
    if let Some(out) = std::env::var_os("OPENYR_RADAR_ORDER_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        yr_app::snapshot::save(app.session.as_ref().unwrap(), &out.join("active.oyrsave")).unwrap();
        let sim = &app.session.as_ref().unwrap().sim;
        let unit = sim.units().iter().find(|u| u.id == own).unwrap();
        let ground = yr_app::interaction::ground_point(
            app.map.as_ref().unwrap(),
            sim.terrain(),
            (unit.x.raw() as f32 / 256.0, unit.y.raw() as f32 / 256.0),
        );
        std::fs::write(out.join("receipt.json"),serde_json::to_vec_pretty(&serde_json::json!({"layouts":receipts,"tick":sim.tick(),"hash":format!("{:016x}",sim.state_hash()),"unit_id":own,"unit_ground":ground,"map_size":[app.map.as_ref().unwrap().width,app.map.as_ref().unwrap().height]})).unwrap()).unwrap();
    }
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    // Submit the same order with and without UI feedback, then compare full state.
    let size = app.camera_size();
    let (pos, cell) = destination(&app, size, own);
    app.selected = [own].into();
    app.pointer_moved(pos);
    click(&mut app, MouseButton::Left);
    let commands = app.pending.clone();
    let (x, y) = App::cell_leptons(cell);
    assert_eq!(commands, [Command::Move { id: own, x, y }]);
    let mut reference = app.load_session().unwrap();
    yr_app::snapshot::restore(&mut reference, &saved).unwrap();
    app.tick_session();
    reference.step(&commands);
    // The live tick consumes presentation events after stepping the session.
    reference.sim.drain_events();
    assert!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap()
            == yr_app::snapshot::encode(&reference).unwrap(),
        "feedback must preserve the full snapshot after equivalent event consumption"
    );
    let provider = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == yr_sim::OWNER_PLAYER && usize::from(b.kind) == slot)
        .unwrap()
        .id;
    app.session
        .as_mut()
        .unwrap()
        .step(&[Command::Destroy { id: provider }]);
    assert!(!app.session.as_ref().unwrap().radar.ready());
    app.order_feedback.clear();
    app.pointer_moved(pos);
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    click(&mut app, MouseButton::Left);
    assert!(
        app.pending.is_empty() && app.order_feedback.0.is_none(),
        "unpowered radar ignores orders"
    );
}

fn place_radar(session: &mut Session) -> usize {
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "AMRADR")
        .unwrap();
    session.step(&[session.produce(slot).unwrap()]);
    while session.ready_structure().is_none() {
        session.step(&[]);
        assert!(session.sim.tick() < 2000);
    }
    let grid = session.sim.terrain().unwrap();
    let spot = (0..grid.height())
        .find_map(|y| {
            (0..grid.width())
                .map(|x| grid.cell_at_local(x, y))
                .find(|&cell| session.can_place(slot, cell))
        })
        .unwrap();
    session.step(&[session.place(slot, spot).unwrap()]);
    slot
}

#[test]
fn retail_radar_rejects_unreachable_destinations_and_counts_reachable_units() {
    let directory = crate::menu_flow::retail_directory();
    if !directory.is_dir() {
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "XMP26S6.MAP".into(), 1);
    let mut session = app.load_session().unwrap();
    session.sim.set_ai(None);
    place_radar(&mut session);
    while !session.radar.ready() {
        session.step(&[]);
        assert!(session.sim.tick() < 3000);
    }
    let owned: Vec<_> = session
        .sim
        .units()
        .iter()
        .filter(|unit| unit.owner == yr_sim::OWNER_PLAYER)
        .map(|unit| unit.id)
        .collect();
    assert!(!owned.is_empty());
    let size = app.camera_size();
    let (blocked_pos, blocked_cell) = (50..154)
        .find_map(|y| {
            ((size.0 - SIDEBAR_W + 14)..(size.0 - 14)).find_map(|x| {
                let pos = (f64::from(x), f64::from(y));
                let cell = session.radar.target(size.0, pos)?;
                let (x, y) = App::cell_leptons(cell);
                owned
                    .iter()
                    .all(|id| !session.sim.can_move_to(*id, x, y))
                    .then_some((pos, cell))
            })
        })
        .expect("powered Bering Strait radar must show a cell unreachable by the starting force");
    app.session = Some(session);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.center_world_at(blocked_cell, (size.0 - SIDEBAR_W, size.1));
    app.selected.extend(owned.iter().copied());
    let all_owned = app.selected.clone();
    app.pointer_moved(blocked_pos);
    radar_cursor_proof(&app, size, "blocked");
    println!(
        "Bering Strait radar hover at {blocked_pos:?}: {:?}",
        app.cursor_kind(size)
    );
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
    for (armed, modifiers, _) in order_modes() {
        app.attack_move = armed;
        app.modifiers_changed(modifiers);
        app.pointer_moved(blocked_pos);
        assert_eq!(app.cursor_kind(size), Kind::Blocked);
        click(&mut app, MouseButton::Left);
        let notice = app.order_feedback.0.as_ref().unwrap();
        assert!(app.pending.is_empty());
        assert_eq!(notice.text, "No selected unit can act here");
        assert!(matches!(
            notice.marker,
            Some((Target::Ground(x, y), color)) if (x, y) == blocked_cell && color == ENEMY_COL
        ));
        assert_eq!(app.selected, all_owned);
        proof(&app, size, "blocked-radar", notice.at);
    }
    println!(
        "Bering Strait radar {blocked_pos:?} targets {blocked_cell:?}. {} selected units queued no move or attack-move.",
        owned.len()
    );

    let own = owned[0];
    let (pos, cell) = destination(&app, size, own);
    let (x, y) = App::cell_leptons(cell);
    let enemy = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|unit| unit.owner == yr_sim::OWNER_ENEMY)
        .unwrap()
        .id;
    app.order_feedback.clear();
    app.modifiers_changed(ModifiersState::empty());
    app.selected = [enemy, u32::MAX].into();
    app.pointer_moved(pos);
    assert_eq!(
        app.cursor_kind(size),
        Kind::Blocked,
        "no eligible owned unit"
    );
    app.selected.insert(own);
    assert_eq!(app.cursor_kind(size), Kind::Move);
    radar_cursor_proof(&app, size, "move");
    app.modifiers_changed(ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert_eq!(app.cursor_kind(size), Kind::AttackMove);
    radar_cursor_proof(&app, size, "attack-move");
    assert!(app.pending.is_empty() && app.order_feedback.0.is_none());
    app.modifiers_changed(ModifiersState::empty());
    click(&mut app, MouseButton::Left);
    assert_eq!(app.pending, [Command::Move { id: own, x, y }]);
    assert_eq!(
        app.order_feedback.0.as_ref().unwrap().text,
        "Move order sent (1 unit)"
    );
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
    println!(
        "Mixed selection queued only the reachable owned unit. Exact match bytes were preserved."
    );

    if let Some(out) = std::env::var_os("OPENYR_RADAR_CURSOR_PROOF")
        .or_else(|| std::env::var_os("OPENYR_RADAR_ORDER_PROOF"))
    {
        let out = PathBuf::from(out);
        let session = app.session.as_ref().unwrap();
        yr_app::snapshot::save(session, &out.join("bering-active.oyrsave")).unwrap();
        let receipt = serde_json::json!({
            "position": blocked_pos, "cell": blocked_cell, "owned": owned,
            "reachable_position": pos, "reachable_cell": cell,
            "tick": session.sim.tick(), "hash": format!("{:016x}", session.sim.state_hash())
        });
        std::fs::write(
            out.join("bering-receipt.json"),
            serde_json::to_vec_pretty(&receipt).unwrap(),
        )
        .unwrap();
    }
}

fn check_camera_pan_ownership(
    app: &mut App,
    size: (u32, u32),
    pos: (f64, f64),
    cell: (f32, f32),
    own: u32,
) {
    let key = |app: &mut App, code, state| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
    };
    app.view.zoom = 1.0;
    let viewport = (size.0 - SIDEBAR_W, size.1);
    app.center_world_at(cell, viewport);
    let destination = (app.view.cam_x, app.view.cam_y);
    let right_bound = app.map.as_ref().unwrap().width.saturating_sub(viewport.0) as f32;
    let origin_x = if destination.0 > 0.0 {
        0.0
    } else {
        right_bound
    };
    assert_ne!(destination.0, origin_x);
    app.view.cam_x = origin_x;
    app.selected.clear();
    key(app, KeyCode::ArrowRight, ElementState::Pressed);
    app.service_mode = ServiceMode::Repair;
    app.pointer_moved(pos);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert_eq!(
        (app.view.cam_x, app.view.cam_y),
        (origin_x, destination.1),
        "{size:?} radar press during keyboard pan"
    );
    assert!(!app.radar_drag && app.pending.is_empty());
    assert_eq!(app.service_mode, ServiceMode::Repair);
    app.pointer_button(ElementState::Released, MouseButton::Left);

    app.selected.insert(own);
    assert_eq!(
        app.cursor_kind(size),
        Kind::Move,
        "radar orders during keyboard pan"
    );
    click(app, MouseButton::Left);
    let (x, y) = App::cell_leptons(cell);
    assert_eq!(app.pending, [Command::Move { id: own, x, y }]);
    assert_eq!((app.view.cam_x, app.view.cam_y), (origin_x, destination.1));
    app.pending.clear();
    app.selected.clear();

    key(app, KeyCode::ArrowLeft, ElementState::Pressed);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.radar_drag && app.order_feedback.0.is_none());
    assert_eq!((app.view.cam_x, app.view.cam_y), destination);
    key(app, KeyCode::ArrowLeft, ElementState::Released);
    assert!(!app.radar_drag, "{size:?} pan resumes before redraw");
    app.pointer_button(ElementState::Released, MouseButton::Left);
    key(app, KeyCode::ArrowRight, ElementState::Released);
    app.view.cam_x = origin_x;
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.radar_drag);
    assert_eq!((app.view.cam_x, app.view.cam_y), destination);
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert!(!app.radar_drag && app.pending.is_empty());
    println!("Passed {size:?} radar camera ownership during active pan, opposing arrows and key-up recovery, with selected-unit orders retained.");
}

fn order_modes() -> [(bool, ModifiersState, bool); 5] {
    // A shortcut, physical modifiers, expected command kind.
    [
        (false, ModifiersState::empty(), false),
        (false, ModifiersState::CONTROL, false),
        (false, ModifiersState::SHIFT, false),
        (true, ModifiersState::empty(), true),
        (false, ModifiersState::CONTROL | ModifiersState::SHIFT, true),
    ]
}

fn click(app: &mut App, button: MouseButton) {
    app.pointer_button(ElementState::Pressed, button);
    app.pointer_button(ElementState::Released, button);
}
fn destination(app: &App, size: (u32, u32), id: u32) -> ((f64, f64), (f32, f32)) {
    let session = app.session.as_ref().unwrap();
    let unit = session.sim.units().iter().find(|u| u.id == id).unwrap();
    (50..154)
        .find_map(|y| {
            ((size.0 - SIDEBAR_W + 14)..(size.0 - 14)).find_map(|x| {
                let pos = (f64::from(x), f64::from(y));
                let cell = session.radar.target(size.0, pos)?;
                let distance = (cell.0 - unit.x.raw() as f32 / 256.0).abs()
                    + (cell.1 - unit.y.raw() as f32 / 256.0).abs();
                let (lx, ly) = App::cell_leptons(cell);
                ((4.0..8.0).contains(&distance) && session.sim.can_move_to(id, lx, ly))
                    .then_some((pos, cell))
            })
        })
        .unwrap()
}
fn proof(app: &App, size: (u32, u32), name: &str, now: Instant) {
    if let Some(out) = std::env::var_os("OPENYR_RADAR_ORDER_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        for (phase, time) in [("visible", now), ("expired", now + LIFETIME)] {
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose_at(&mut frame, size.0, size.1, time);
            std::fs::write(
                out.join(format!("{}x{}-{name}-{phase}.png", size.0, size.1)),
                yr_render::png::encode_rgba(size.0, size.1, &frame),
            )
            .unwrap();
        }
    }
}

fn radar_cursor_proof(app: &App, size: (u32, u32), name: &str) {
    let Some(dir) = std::env::var_os("OPENYR_RADAR_CURSOR_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (width, height) = size;
    let mut frame = vec![0; (width * height * 4) as usize];
    app.compose(&mut frame, width, height);
    std::fs::write(
        dir.join(format!("{width}x{height}-{name}.png")),
        yr_render::png::encode_rgba(width, height, &frame),
    )
    .unwrap();
}
