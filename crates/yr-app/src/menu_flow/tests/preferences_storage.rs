use super::*;

#[test]
fn a_held_reserved_hotkey_does_not_navigate_keyboard_controls() {
    use yr_app::menu::options::AttackKey;

    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let preferences = br#"{"muted":false,"zoom":100}"#;
    std::fs::write(&path, preferences).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.read_preferences_file(path.clone());
    app.menu.front = true;
    app.open_menu(Page::Keyboard);
    let send = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };
    let key = |app: &mut App, code| {
        send(app, code, ElementState::Pressed, false);
        send(app, code, ElementState::Released, false);
    };

    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::NewKey);
    key(&mut app, KeyCode::Enter);
    assert!(app.menu.awaiting_key);
    let arrow = KeyCode::ArrowDown;
    send(&mut app, arrow, ElementState::Pressed, false);
    assert!(app.menu.reserved_key && !app.menu.awaiting_key);
    assert!(!app.menu.buttons().contains(&(Button::AssignKey, true)));
    send(&mut app, arrow, ElementState::Pressed, true);
    capture_recovery(&app, "keyboard-reserved-held");
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::NewKey);
    assert_eq!(std::fs::read(&path).unwrap(), preferences);

    send(&mut app, arrow, ElementState::Released, false);
    key(&mut app, arrow);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::ResetKeys);
    capture_recovery(&app, "keyboard-reserved-fresh");
    key(&mut app, KeyCode::ArrowUp);
    key(&mut app, KeyCode::Enter);
    assert!(app.menu.awaiting_key);
    key(&mut app, KeyCode::KeyU);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::AssignKey);
    assert_eq!(std::fs::read(&path).unwrap(), preferences);
    capture_recovery(&app, "keyboard-assign-ready");
    let enter = KeyCode::Enter;
    send(&mut app, enter, ElementState::Pressed, false);
    assert_eq!(app.menu.settings.attack_key, AttackKey::U);
    assert!(!app.menu.buttons().contains(&(Button::AssignKey, true)));
    capture_recovery(&app, "keyboard-assigned");
    assert!(app.menu.keyboard_focus);
    assert_eq!(app.menu.buttons()[app.menu.focus], (Button::NewKey, true));

    let stored = std::fs::read(&path).unwrap();
    send(&mut app, enter, ElementState::Pressed, true);
    assert!(!app.menu.awaiting_key);
    send(&mut app, enter, ElementState::Released, false);
    key(&mut app, enter);
    assert!(
        app.menu.awaiting_key,
        "fresh Enter should edit the next hotkey"
    );
    key(&mut app, KeyCode::Escape);
    assert!(!app.menu.awaiting_key);
    assert_eq!(std::fs::read(&path).unwrap(), stored);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert_eq!(reopened.menu.settings.attack_key, AttackKey::U);
}

#[test]
fn hotkey_capture_survives_pointer_invalidation_while_focused() {
    use yr_app::menu::options::AttackKey;

    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let preferences = br#"{"muted":false,"zoom":100}"#;
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let invalidations: [fn(&mut App); 3] = [
        |app| app.pointer_moved((-1.0, 250.0)),
        App::invalidate_pointer,
        |app| app.resize_window((640, 480), 1.0).unwrap(),
    ];
    for invalidate in invalidations {
        std::fs::write(&path, preferences).unwrap();
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.read_preferences_file(path.clone());
        app.menu.front = true;
        app.open_menu(Page::Keyboard);
        app.pointer_moved((300.0, 300.0));
        key(&mut app, KeyCode::Tab);
        key(&mut app, KeyCode::Enter);
        assert!(app.menu.awaiting_key);

        invalidate(&mut app);
        assert!(app.pointer.focused && !app.pointer.inside);
        if app.frame_size == (800, 600) {
            capture_recovery(&app, "hotkey-waiting-outside");
        }
        assert!(app.menu.awaiting_key);
        assert_eq!(std::fs::read(&path).unwrap(), preferences);

        key(&mut app, KeyCode::KeyU);
        assert_eq!(app.menu.proposed_key, Some(AttackKey::U));
        assert_eq!(std::fs::read(&path).unwrap(), preferences);
        if app.frame_size == (800, 600) {
            capture_recovery(&app, "hotkey-ready-outside");
        }
        key(&mut app, KeyCode::Enter);
        let committed = std::fs::read(&path).unwrap();
        let mut reopened = new_app(String::new(), String::new(), 1);
        reopened.read_preferences_file(path.clone());
        assert_eq!(reopened.menu.settings.attack_key, AttackKey::U);

        key(&mut app, KeyCode::Enter);
        assert!(app.menu.awaiting_key);
        app.focus_changed(false);
        assert!(!app.menu.awaiting_key);
        key(&mut app, KeyCode::KeyG);
        app.focus_changed(true);
        assert_eq!(app.menu.proposed_key, None);
        assert_eq!(std::fs::read(&path).unwrap(), committed);
        key(&mut app, KeyCode::Enter);
        key(&mut app, KeyCode::Escape);
        assert!(!app.menu.awaiting_key);
        assert_eq!(app.menu.settings.attack_key, AttackKey::U);
    }
}

#[test]
fn keyboard_right_click_cancels_hotkey_capture_before_leaving() {
    use yr_app::menu::options::AttackKey;

    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let preferences = br#"{"settings":{"attack_key":"U"},"muted":false,"zoom":100}"#;
    std::fs::write(&path, preferences).unwrap();
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let right_click = |app: &mut App| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.menu_mouse(state, MouseButton::Right);
        }
    };
    let mut pages = Vec::new();
    for size in [(800, 600), (640, 480)] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.read_preferences_file(path.clone());
        app.menu.front = true;
        app.open_menu(Page::Keyboard);
        app.pointer_moved((200.0, 200.0));
        key(&mut app, KeyCode::Tab);
        key(&mut app, KeyCode::Enter);
        assert!(app.menu.awaiting_key);

        right_click(&mut app);
        println!(
            "{size:?} first right click: {:?}, capture={}",
            app.menu.page, app.menu.awaiting_key
        );
        if size == (800, 600) {
            capture_recovery(&app, "right-click-after-capture");
        }
        assert!(!app.menu.awaiting_key);
        assert_eq!(app.menu.settings.attack_key, AttackKey::U);
        assert_eq!(std::fs::read(&path).unwrap(), preferences);
        pages.push(app.menu.page.clone());
        if app.menu.page != Page::Keyboard {
            continue;
        }
        assert!(app.menu.keyboard_focus);
        assert_eq!(app.menu.buttons()[app.menu.focus], (Button::NewKey, true));
        assert_eq!(app.menu.proposed_key, None);
        assert!(!app.menu.reserved_key);

        key(&mut app, KeyCode::Enter);
        assert!(app.menu.awaiting_key);
        key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Keyboard);
        assert!(!app.menu.awaiting_key);
        right_click(&mut app);
        assert_eq!(app.menu.page, Page::Options);
        assert_eq!(std::fs::read(&path).unwrap(), preferences);
    }
    assert_eq!(pages, [Page::Keyboard, Page::Keyboard]);
}

#[test]
fn mouse_hotkey_capture_retries_without_resetting_the_binding() {
    use yr_app::menu::options::AttackKey;

    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let preferences = br#"{"settings":{"attack_key":"U"},"muted":false,"zoom":100}"#;
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let mut retries = Vec::new();
    for size in [(800, 600), (640, 480)] {
        for cancel_with_mouse in [false, true] {
            std::fs::write(&path, preferences).unwrap();
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.read_preferences_file(path.clone());
            app.menu.front = true;
            app.open_menu(Page::Keyboard);
            key(&mut app, KeyCode::Tab);
            key(&mut app, KeyCode::ArrowDown);
            assert_eq!(
                app.menu.buttons()[app.menu.focus],
                (Button::ResetKeys, true)
            );

            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, _, _) = layout.button(0, Button::NewKey);
            app.pointer_moved((
                layout.origin.0 + f64::from(x + 10) * layout.scale,
                layout.origin.1 + f64::from(y + 10) * layout.scale,
            ));
            app.menu_mouse(ElementState::Pressed, MouseButton::Left);
            app.menu_mouse(ElementState::Released, MouseButton::Left);
            assert!(app.menu.awaiting_key);
            if cancel_with_mouse {
                app.menu_mouse(ElementState::Pressed, MouseButton::Right);
                app.menu_mouse(ElementState::Released, MouseButton::Right);
            } else {
                key(&mut app, KeyCode::Escape);
            }
            assert_eq!(app.menu.page, Page::Keyboard);
            assert!(!app.menu.awaiting_key);
            assert_eq!(std::fs::read(&path).unwrap(), preferences);

            key(&mut app, KeyCode::Enter);
            let binding = app.menu.settings.attack_key;
            let editing = app.menu.awaiting_key;
            let bytes_preserved = std::fs::read(&path).unwrap() == preferences;
            println!(
                "{size:?} right-click cancel={cancel_with_mouse}: retry capture={editing}, binding={binding:?}, saved bytes preserved={bytes_preserved}"
            );
            if size == (800, 600) && cancel_with_mouse {
                capture_recovery(&app, "retry-hotkey-capture");
            }
            retries.push((editing, binding, bytes_preserved));
            if editing {
                key(&mut app, KeyCode::KeyG);
                assert_eq!(app.menu.proposed_key, Some(AttackKey::G));
                assert_eq!(std::fs::read(&path).unwrap(), preferences);
                key(&mut app, KeyCode::Enter);
                let mut reopened = new_app(String::new(), String::new(), 1);
                reopened.read_preferences_file(path.clone());
                assert_eq!(reopened.menu.settings.attack_key, AttackKey::G);
            }
        }
    }
    assert_eq!(retries, [(true, AttackKey::U, true); 4]);
}

#[test]
fn hotkey_capture_survives_modifier_keys_and_rejected_repeats() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::options::AttackKey;

    let send = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };
    let key = |app: &mut App, code| {
        send(app, code, ElementState::Pressed, false);
        send(app, code, ElementState::Released, false);
    };
    for size in [(800, 600), (640, 480)] {
        for (modifier_key, modifiers) in [
            (KeyCode::ControlLeft, ModifiersState::CONTROL),
            (KeyCode::AltRight, ModifiersState::ALT),
            (KeyCode::SuperLeft, ModifiersState::SUPER),
            (KeyCode::ShiftRight, ModifiersState::SHIFT),
        ] {
            let scratch = Scratch::new();
            let path = scratch.0.join("interface.json");
            let preferences = br#"{"muted":false,"zoom":100}"#;
            std::fs::write(&path, preferences).unwrap();
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.read_preferences_file(path.clone());
            app.menu.front = true;
            app.open_menu(Page::Keyboard);
            key(&mut app, KeyCode::Tab);
            key(&mut app, KeyCode::Enter);
            assert!(app.menu.awaiting_key);

            send(&mut app, modifier_key, ElementState::Pressed, false);
            app.modifiers_changed(modifiers);
            let proof = size == (800, 600) && modifier_key == KeyCode::ControlLeft;
            if proof {
                capture_recovery(&app, "hotkey-after-modifier");
            }
            assert!(app.menu.awaiting_key, "{size:?} {modifier_key:?}");
            assert!(!app.menu.reserved_key && app.menu.proposed_key.is_none());

            let arrow = KeyCode::ArrowDown;
            send(&mut app, arrow, ElementState::Pressed, false);
            assert!(app.menu.awaiting_key);
            app.modifiers_changed(ModifiersState::empty());
            send(&mut app, modifier_key, ElementState::Released, false);
            key(&mut app, KeyCode::KeyU);
            assert_eq!(app.menu.proposed_key, Some(AttackKey::U));
            send(&mut app, arrow, ElementState::Pressed, true);
            assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::AssignKey);
            assert_eq!(app.menu.settings.attack_key, AttackKey::A);
            assert_eq!(std::fs::read(&path).unwrap(), preferences);
            if proof {
                capture_recovery(&app, "hotkey-ready-after-rejected-repeat");
            }

            send(&mut app, arrow, ElementState::Released, false);
            key(&mut app, KeyCode::Enter);
            let mut reopened = new_app(String::new(), String::new(), 1);
            reopened.read_preferences_file(path);
            assert_eq!(reopened.menu.settings.attack_key, AttackKey::U);
        }
    }
}

#[test]
fn keyboard_reset_retains_focus_on_reset_all() {
    use yr_app::menu::options::AttackKey;

    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let preferences = br#"{"settings":{"attack_key":"U"},"muted":false,"zoom":100}"#;
    std::fs::write(&path, preferences).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.read_preferences_file(path.clone());
    app.menu.front = true;
    app.open_menu(Page::Keyboard);
    let send = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };
    let key = |app: &mut App, code| {
        send(app, code, ElementState::Pressed, false);
        send(app, code, ElementState::Released, false);
    };

    key(&mut app, KeyCode::Tab);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::KeyG);
    assert_eq!(app.menu.proposed_key, Some(AttackKey::G));
    assert_eq!(app.menu.settings.attack_key, AttackKey::U);
    key(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        app.menu.buttons()[app.menu.focus],
        (Button::ResetKeys, true)
    );
    capture_recovery(&app, "keyboard-reset-focused");

    send(&mut app, KeyCode::Enter, ElementState::Pressed, false);
    assert_eq!(app.menu.settings.attack_key, AttackKey::A);
    assert_eq!(app.menu.proposed_key, None);
    capture_recovery(&app, "keyboard-reset-committed");
    assert!(app.menu.keyboard_focus);
    assert_eq!(
        app.menu.buttons()[app.menu.focus],
        (Button::ResetKeys, true)
    );
    let saved = std::fs::read(&path).unwrap();
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path.clone());
    assert_eq!(reopened.menu.settings.attack_key, AttackKey::A);

    send(&mut app, KeyCode::Enter, ElementState::Pressed, true);
    send(&mut app, KeyCode::Enter, ElementState::Released, false);
    key(&mut app, KeyCode::NumpadEnter);
    assert!(!app.menu.awaiting_key);
    assert!(app.menu.keyboard_focus);
    assert_eq!(
        app.menu.buttons()[app.menu.focus],
        (Button::ResetKeys, true)
    );
    assert_eq!(std::fs::read(&path).unwrap(), saved);

    key(&mut app, KeyCode::ArrowUp);
    assert_eq!(app.menu.buttons()[app.menu.focus], (Button::NewKey, true));
    key(&mut app, KeyCode::Enter);
    assert!(app.menu.awaiting_key);
    key(&mut app, KeyCode::Escape);
    assert!(!app.menu.awaiting_key);
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}

#[test]
fn keyboard_zoom_limits_keep_an_enabled_control_focused() {
    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    for front in [true, false] {
        for (start, limit, forward, reverse, steps) in [
            (375, 400, Button::ZoomIn, Button::ZoomOut, 2),
            (50, 25, Button::ZoomOut, Button::ZoomIn, 1),
        ] {
            std::fs::write(&path, format!(r#"{{"muted":false,"zoom":{start}}}"#)).unwrap();
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window((800, 600), 1.0).unwrap();
            app.read_preferences_file(path.clone());
            app.menu.front = front;
            app.open_menu(Page::Controls);
            for _ in 0..steps {
                key(&mut app, KeyCode::Tab);
            }
            assert_eq!(app.menu.buttons()[app.menu.focus], (forward, true));
            let enter = PhysicalKey::Code(KeyCode::Enter);
            app.keyboard_input(enter, ElementState::Pressed, None, false, false);
            assert_eq!(app.menu.zoom, limit);
            assert!(!app.menu.buttons().contains(&(forward, true)));
            if forward == Button::ZoomIn {
                let image = if front { "front" } else { "pause" };
                capture_recovery(&app, &format!("zoom-limit-{image}"));
            }
            assert!(app.menu.keyboard_focus);
            assert_eq!(app.menu.buttons()[app.menu.focus], (reverse, true));
            let saved = std::fs::read(&path).unwrap();
            let mut reopened = new_app(String::new(), String::new(), 1);
            reopened.read_preferences_file(path.clone());
            assert_eq!(reopened.menu.zoom, limit);

            app.keyboard_input(enter, ElementState::Pressed, None, true, false);
            assert_eq!(app.menu.zoom, limit);
            assert_eq!(std::fs::read(&path).unwrap(), saved);
            app.keyboard_input(enter, ElementState::Released, None, false, false);
            key(&mut app, KeyCode::NumpadEnter);
            assert_eq!(app.menu.zoom, start);
            assert_eq!(app.menu.buttons()[app.menu.focus], (reverse, true));
            reopened.read_preferences_file(path.clone());
            assert_eq!(reopened.menu.zoom, start);
        }
    }
}

#[test]
fn held_enter_keeps_a_controls_back_click() {
    let scratch = Scratch::new();
    let path = scratch.0.join("interface.json");
    for (front, enter, back) in [
        (true, KeyCode::Enter, Page::Options),
        (false, KeyCode::NumpadEnter, Page::Pause),
    ] {
        std::fs::write(&path, br#"{"muted":false,"zoom":100}"#).unwrap();
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.read_preferences_file(path.clone());
        app.menu.front = front;
        app.open_menu(Page::Controls);
        for _ in 0..2 {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(KeyCode::Tab), state, None, false, false);
            }
        }
        assert_eq!(app.menu.buttons()[app.menu.focus], (Button::ZoomIn, true));
        let enter = PhysicalKey::Code(enter);
        app.keyboard_input(enter, ElementState::Pressed, None, false, false);
        assert_eq!(app.menu.zoom, 125);
        let stored = std::fs::read(&path).unwrap();

        let layout = Layout::for_state(&app.menu, 800, 600);
        let index = app.menu.buttons().len() - 1;
        let (x, y, _, _) = layout.button(index, Button::Back);
        app.pointer_moved((
            layout.origin.0 + f64::from(x + 8) * layout.scale,
            layout.origin.1 + f64::from(y + 8) * layout.scale,
        ));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert_eq!(app.menu.pressed, Some(Button::Back));

        app.keyboard_input(enter, ElementState::Pressed, None, true, false);
        let skin = if front { "front" } else { "pause" };
        capture_recovery(&app, &format!("held-enter-back-{skin}"));
        assert_eq!(app.menu.page, Page::Controls);
        assert_eq!(app.menu.pressed, Some(Button::Back));
        assert_eq!(app.menu.zoom, 125);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, back);
        capture_recovery(&app, &format!("held-enter-return-{skin}"));
        app.keyboard_input(enter, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.page, back);
        assert_eq!(std::fs::read(&path).unwrap(), stored);
        app.keyboard_input(enter, ElementState::Released, None, false, false);
    }
}

#[test]
fn startup_diagnostics_keep_the_preferences_and_missing_movie_errors() {
    let dir = Scratch::new();
    let path = dir.0.join("interface.json");
    let invalid_preferences = br#"{"muted":true,"zoom":0,"edge_scroll":true}"#;
    std::fs::write(&path, invalid_preferences).unwrap();
    let mut app = new_app(dir.0.to_str().unwrap().into(), "TEST.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.save_path = dir.0.join("quicksave.oyrsave");
    app.read_preferences_file(path.clone());
    assert!(
        matches!(&app.menu.page, Page::Message { text, .. } if text == "Invalid saved world zoom")
    );
    let original_settings = serde_json::to_vec(&app.menu.settings).unwrap();
    let original_zoom = app.view.zoom;

    app.enter_front_at_startup();
    let Page::Message { text, back } = &app.menu.page else {
        panic!("startup should show both errors");
    };
    assert_eq!(**back, Page::Main);
    assert_eq!(
        text,
        "Invalid saved world zoom\n\nMenu movie RA2TS_L.BIK is missing"
    );
    assert_eq!(
        serde_json::to_vec(&app.menu.settings).unwrap(),
        original_settings
    );
    assert!(!app.menu.muted && !app.menu.edge_scroll);
    assert_eq!(app.view.zoom, original_zoom);
    assert_eq!(std::fs::read(&path).unwrap(), invalid_preferences);
    capture_recovery(&app, "startup-combined-errors");

    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Enter),
        ElementState::Pressed,
        None,
        false,
        false,
    );
    assert_eq!(app.menu.page, Page::Main);
    assert!(app.menu.front && app.session.is_none() && app.load_job.is_none());
    assert!(app.menu.buttons().contains(&(Button::SinglePlayer, true)));
    capture_recovery(&app, "startup-return-to-main");
}

#[cfg(unix)]
#[test]
fn preferences_storage_preserves_a_preexisting_temporary_symlink_and_its_target() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new();
    let path = dir.0.join("interface.json");
    let old_temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let unrelated = dir.0.join("unrelated.txt");
    let original = b"unrelated user data must survive a preference write";
    std::fs::write(&unrelated, original).unwrap();
    symlink(&unrelated, &old_temporary).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.preferences_path = Some(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Controls);
    app.apply_menu_effect(Effect::EdgeScroll);
    assert_eq!(
        std::fs::read(&unrelated).unwrap(),
        original,
        "preexisting temporary symlink cannot redirect/truncate the write"
    );
    assert!(std::fs::symlink_metadata(&old_temporary)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(std::fs::symlink_metadata(&path).unwrap().is_file());
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(reopened.menu.edge_scroll);
    assert_eq!(app.menu.page, Page::Controls);
    println!("Actual EdgeScroll preference route preserves unrelated symlink-target bytes and publishes a regular interface.json.");
}

#[test]
fn preferences_storage_publication_error_returns_to_controls_and_allows_retry() {
    let dir = Scratch::new();
    let path = dir.0.join("interface.json");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("keep"), b"protected destination").unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.preferences_path = Some(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Controls);
    app.apply_menu_effect(Effect::EdgeScroll);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(
        std::fs::read(path.join("keep")).unwrap(),
        b"protected destination"
    );
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    let effect = app.menu.escape();
    app.apply_menu_effect(effect);
    assert_eq!(app.menu.page, Page::Controls);
    // Remove only the fixture's owned obstruction, then use the same UI route.
    std::fs::remove_file(path.join("keep")).unwrap();
    std::fs::remove_dir(&path).unwrap();
    app.apply_menu_effect(Effect::EdgeScroll);
    assert_eq!(app.menu.page, Page::Controls);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(!reopened.menu.edge_scroll);
    println!("Actual failed EdgeScroll write preserves the destination, recovers to Controls, and retries successfully after the owned obstruction is removed.");
}

#[test]
fn original_options_controls_persist_and_route_the_attack_shortcut() {
    use yr_app::menu::{
        options::{AttackKey, Slider},
        Button,
    };
    let temp = Scratch::new();
    let path = temp.0.join("interface.json");
    std::fs::write(&path, br#"{"muted":false,"zoom":100}"#).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.read_preferences_file(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Main);
    click(&mut app, Button::Controls);
    assert_eq!(app.menu.page, Page::Options);
    click(&mut app, Button::Tooltips);
    let layout = Layout::for_state(&app.menu, app.camera_size().0, app.camera_size().1);
    let point = |x: i32, y: i32| {
        (
            layout.origin.0 + f64::from(x) * layout.scale,
            layout.origin.1 + f64::from(y) * layout.scale,
        )
    };
    app.cursor = point(125, 478);
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.menu.settings.volume, [0, 10, 10]);
    app.pointer_moved(point(175, 478));
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert!(app.menu.settings.volume[0] > 0 && app.menu.settings.volume[0] < 10);
    app.menu.focus = app
        .menu
        .buttons()
        .iter()
        .position(|&(b, _)| b == Button::Slider(Slider::Sound))
        .unwrap();
    app.menu.keyboard_focus = true;
    app.menu_key_code(KeyCode::ArrowLeft, None, false);
    assert_eq!(app.menu.settings.volume[1], 9);
    click(&mut app, Button::Keyboard);
    click(&mut app, Button::NewKey);
    app.menu_key_code(KeyCode::F5, None, false);
    assert!(app.menu.reserved_key && !app.menu.buttons().contains(&(Button::AssignKey, true)));
    click(&mut app, Button::NewKey);
    app.menu_key_code(KeyCode::KeyU, Some("u"), false);
    click(&mut app, Button::AssignKey);
    assert_eq!(app.menu.settings.attack_key, AttackKey::U);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(!reopened.menu.settings.tooltips);
    assert_eq!(reopened.menu.settings.volume, app.menu.settings.volume);
    assert_eq!(reopened.menu.settings.attack_key, AttackKey::U);
    reopened.menu.set(Page::Save);
    let key = |app: &mut App, code, repeat| {
        app.keyboard_input(
            PhysicalKey::Code(code),
            ElementState::Pressed,
            Some("u"),
            repeat,
            false,
        )
    };
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(reopened.menu.name.ends_with('u') && !reopened.attack_move);
    reopened.suppress_held_keys();
    reopened.menu.set(Page::Closed);
    key(&mut reopened, KeyCode::KeyU, true);
    assert!(!reopened.attack_move);
    key(&mut reopened, KeyCode::KeyA, false);
    assert!(!reopened.attack_move);
    reopened.super_key = true;
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(!reopened.attack_move);
    reopened.super_key = false;
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(reopened.attack_move);
    click(&mut app, Button::ResetKeys);
    assert_eq!(app.menu.settings.attack_key, AttackKey::A);
    click(&mut app, Button::Back);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Main);
}
