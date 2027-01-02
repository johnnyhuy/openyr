use super::*;
use winit::keyboard::ModifiersState;
use yr_app::menu::Intent;

fn desktop_chords() -> impl Iterator<Item = ModifiersState> {
    [
        ModifiersState::ALT,
        ModifiersState::SUPER,
        ModifiersState::ALT | ModifiersState::SUPER,
    ]
    .into_iter()
    .flat_map(|desktop| {
        [
            ModifiersState::empty(),
            ModifiersState::CONTROL,
            ModifiersState::SHIFT,
            ModifiersState::CONTROL | ModifiersState::SHIFT,
        ]
        .into_iter()
        .map(move |extra| desktop | extra)
    })
}

fn event(app: &mut App, code: KeyCode, state: ElementState, repeat: bool, text: Option<&str>) {
    app.keyboard_input(PhysicalKey::Code(code), state, text, repeat, false);
}

#[test]
fn desktop_menu_adjustment_preserves_values_and_plain_keys_recover() {
    use yr_app::menu::setup::{Field, Setup};
    let keys = [
        (KeyCode::ArrowLeft, -1),
        (KeyCode::ArrowDown, -1),
        (KeyCode::ArrowRight, 1),
        (KeyCode::ArrowUp, 1),
        (KeyCode::Home, i32::MIN),
        (KeyCode::End, i32::MAX),
    ];
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for modifiers in desktop_chords() {
            let (mut app, own, _) = scene(size);
            app.menu.front = true;
            app.menu.set(Page::Skirmish);
            app.pending.push(Command::Stop { id: own });
            let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            for field in Setup::fields()
                .into_iter()
                .filter(|f| !matches!(f, Field::Name(_)))
            {
                for (code, delta) in keys {
                    let mut setup = Setup {
                        starts: std::array::from_fn(|index| Some((index as u16, 0))),
                        focus: Some(field),
                        ..Setup::default()
                    };
                    let (min, max, _) = setup.range(field);
                    setup.set(field, if delta < 0 { max } else { min });
                    app.menu.setup = setup.clone();
                    app.modifiers_changed(modifiers);
                    event(&mut app, code, ElementState::Pressed, false, None);
                    assert_eq!(
                        app.menu.setup.config, setup.config,
                        "{field:?} {code:?} {modifiers:?}"
                    );
                    assert_eq!(app.menu.setup.options, setup.options);
                    assert_eq!(app.menu.setup.touched, setup.touched);
                    assert_eq!(app.menu.setup.focus, Some(field));
                    assert!(app.menu.setup.popup.is_none());
                    assert!(app.suppressed_keys.contains(&code));
                    app.modifiers_changed(ModifiersState::empty());
                    event(&mut app, code, ElementState::Pressed, true, None);
                    assert_eq!(app.menu.setup.config, setup.config);
                    assert_eq!(app.menu.setup.options, setup.options);
                    assert_eq!(app.menu.setup.touched, setup.touched);
                    // Exercise both key-up recovery and recovery without a delivered release.
                    if delta < 0 {
                        event(&mut app, code, ElementState::Released, false, None);
                    }
                    event(&mut app, code, ElementState::Pressed, false, None);
                    setup.adjust(field, delta);
                    assert_eq!(app.menu.setup.config, setup.config);
                    assert_eq!(app.menu.setup.options, setup.options);
                    assert_eq!(app.menu.setup.touched, setup.touched);
                    assert_eq!(app.pending, [Command::Stop { id: own }]);
                    assert_eq!(app.selected, BTreeSet::from([own]));
                    assert_eq!(
                        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                        saved
                    );
                }
            }
        }
    }
}

#[test]
fn desktop_menu_adjustment_popup_compositor_regression() {
    use yr_app::menu::setup::Field;
    let mut moved = 0;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for modifiers in desktop_chords() {
            for (code, direction) in [
                (KeyCode::ArrowLeft, -1),
                (KeyCode::ArrowUp, -1),
                (KeyCode::ArrowRight, 1),
                (KeyCode::ArrowDown, 1),
            ] {
                let (mut app, own, _) = scene(size);
                app.menu.front = true;
                app.menu.set(Page::Skirmish);
                app.menu.setup.press(Field::Country(0), 287);
                app.menu.setup.popup_move(3);
                app.pending.push(Command::Stop { id: own });
                let selected = app.menu.setup.popup.unwrap().selected;
                let config = app.menu.setup.config.clone();
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                let proof = modifiers == ModifiersState::SUPER && code == KeyCode::ArrowDown;
                let prefix = format!("command-arrow-{}x{}", size.0, size.1);
                if proof {
                    capture(&app, &format!("{prefix}-00-before"));
                }
                app.modifiers_changed(modifiers);
                event(&mut app, code, ElementState::Pressed, false, None);
                if proof {
                    capture(&app, &format!("{prefix}-01-chord"));
                }
                let preserved = app.menu.setup.popup.unwrap().selected == selected;
                moved += usize::from(!preserved);
                if proof {
                    println!("{size:?}: Command+Down preserves country choice = {preserved}");
                }
                app.modifiers_changed(ModifiersState::empty());
                event(&mut app, code, ElementState::Pressed, true, None);
                if preserved {
                    assert_eq!(app.menu.setup.popup.unwrap().selected, selected);
                    if proof {
                        capture(&app, &format!("{prefix}-02-repeat"));
                    }
                    event(&mut app, code, ElementState::Released, false, None);
                    event(&mut app, code, ElementState::Pressed, false, None);
                    assert_eq!(
                        app.menu.setup.popup.unwrap().selected,
                        (selected as i32 + direction) as usize
                    );
                    if proof {
                        capture(&app, &format!("{prefix}-03-plain"));
                    }
                }
                assert_eq!(app.menu.setup.config, config);
                assert_eq!(app.pending, [Command::Stop { id: own }]);
                assert_eq!(app.selected, BTreeSet::from([own]));
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
    assert_eq!(moved, 0, "desktop arrows must not move setup choices");
}

#[test]
fn desktop_menu_adjustment_keeps_control_shift_and_plain_navigation() {
    use yr_app::menu::setup::Field;
    for modifiers in [
        ModifiersState::empty(),
        ModifiersState::CONTROL,
        ModifiersState::SHIFT,
        ModifiersState::CONTROL | ModifiersState::SHIFT,
    ] {
        let (mut app, _, _) = scene((800, 600));
        app.menu.front = true;
        app.menu.set(Page::Skirmish);
        app.menu.setup.focus = Some(Field::Credits);
        app.modifiers_changed(modifiers);
        for (code, expected) in [
            (KeyCode::ArrowLeft, 9900),
            (KeyCode::Home, 5000),
            (KeyCode::ArrowRight, 5100),
            (KeyCode::End, 10000),
        ] {
            event(&mut app, code, ElementState::Pressed, false, None);
            assert_eq!(app.menu.setup.value(Field::Credits), expected);
        }
        app.menu.setup.press(Field::Country(0), 287);
        event(
            &mut app,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            None,
        );
        assert_eq!(app.menu.setup.popup.unwrap().selected, 1);
        event(
            &mut app,
            KeyCode::ArrowUp,
            ElementState::Pressed,
            false,
            None,
        );
        assert_eq!(app.menu.setup.popup.unwrap().selected, 0);
    }
}

#[test]
fn desktop_menu_enter_preserves_confirmed_save_files_and_plain_enter_still_commits() {
    let dir = PreferenceDirectory::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for front in [false, true] {
            for operation in 0..3 {
                if front && operation == 0 {
                    continue;
                }
                for code in [KeyCode::Enter, KeyCode::NumpadEnter] {
                    for modifiers in desktop_chords() {
                        let (mut app, own, _) = scene(size);
                        let before =
                            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                        let path = dir.0.join("protected.oyrsave");
                        let original = b"existing save contents must survive a desktop chord";
                        std::fs::write(&path, original).unwrap();
                        app.save_path = dir.0.join("active.oyrsave");
                        app.menu.slots = yr_app::menu::slots(&dir.0).unwrap();
                        let intent = match operation {
                            0 => Intent::Save(path.clone()),
                            1 => Intent::Delete(path.clone()),
                            _ => Intent::Load(path.clone()),
                        };
                        let page = Page::Confirm(intent);
                        app.menu.front = front;
                        app.menu.set(page.clone());
                        app.menu.focus = 0;
                        app.pending.push(Command::Stop { id: own });
                        app.modifiers_changed(modifiers);
                        event(&mut app, code, ElementState::Pressed, false, Some("\r"));
                        assert_eq!(app.menu.page, page);
                        assert_eq!(app.menu.focus, 0);
                        assert!(app.load_job.is_none());
                        assert_eq!(std::fs::read(&path).unwrap(), original);
                        assert_eq!(app.selected, BTreeSet::from([own]));
                        assert_eq!(app.pending, [Command::Stop { id: own }]);
                        assert_eq!(
                            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                            before
                        );
                        assert!(app.suppressed_keys.contains(&code));
                        app.modifiers_changed(ModifiersState::empty());
                        event(&mut app, code, ElementState::Pressed, true, Some("\r"));
                        assert_eq!(app.menu.page, page);
                        assert_eq!(std::fs::read(&path).unwrap(), original);
                        event(&mut app, code, ElementState::Released, false, None);
                        if operation < 2 {
                            event(&mut app, code, ElementState::Pressed, false, Some("\r"));
                            assert!(matches!(app.menu.page, Page::Message { .. }));
                            if operation == 0 {
                                assert_eq!(std::fs::read(&path).unwrap(), before);
                            } else {
                                assert!(!path.exists());
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn desktop_menu_enter_keeps_navigation_inert_and_option_text_usable() {
    for modifiers in desktop_chords() {
        for page in [
            Page::Main,
            Page::SinglePlayer,
            Page::Skirmish,
            Page::ChooseMap,
            Page::Pause,
            Page::Controls,
            Page::Save,
            Page::Load,
            Page::Delete,
        ] {
            let (mut app, _, _) = scene((800, 600));
            app.menu.front = matches!(
                page,
                Page::Main | Page::SinglePlayer | Page::Skirmish | Page::ChooseMap
            );
            app.menu.set(page.clone());
            let focus = app.menu.focus;
            app.modifiers_changed(modifiers);
            event(
                &mut app,
                KeyCode::Enter,
                ElementState::Pressed,
                false,
                Some("\r"),
            );
            assert_eq!(app.menu.page, page);
            assert_eq!(app.menu.focus, focus);
            assert!(app.load_job.is_none());
        }
    }
    let (mut app, _, _) = scene((800, 600));
    app.open_menu(Page::Save);
    app.menu.name.clear();
    app.modifiers_changed(ModifiersState::ALT);
    event(
        &mut app,
        KeyCode::KeyA,
        ElementState::Pressed,
        false,
        Some("\u{00e6}"),
    );
    event(
        &mut app,
        KeyCode::Space,
        ElementState::Pressed,
        false,
        Some(" "),
    );
    assert_eq!(app.menu.name, "\u{00e6} ");
}

#[test]
fn desktop_modifier_held_across_abort_and_resume_still_blocks_actions() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for modifiers in [ModifiersState::ALT, ModifiersState::SUPER] {
            for enter in [KeyCode::Enter, KeyCode::NumpadEnter] {
                let (mut app, own, _) = scene(size);
                app.pending.push(Command::Stop { id: own });
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();

                app.modifiers_changed(modifiers);
                // CloseRequested opens Abort without a modifier-state change.
                app.open_menu(Page::Abort);
                event(&mut app, enter, ElementState::Pressed, false, Some("\r"));
                assert!(!app.quit_requested, "{size:?} {modifiers:?} {enter:?}");
                assert_eq!(app.menu.page, Page::Abort);
                event(&mut app, enter, ElementState::Released, false, None);

                press_key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, Page::Closed);
                event(&mut app, KeyCode::KeyA, ElementState::Pressed, false, None);
                assert!(
                    !app.attack_move,
                    "the held desktop modifier still guards world input"
                );
                app.modifiers_changed(ModifiersState::empty());
                event(&mut app, KeyCode::KeyA, ElementState::Pressed, true, None);
                assert!(
                    !app.attack_move,
                    "release of the modifier cannot activate a repeat"
                );
                event(&mut app, KeyCode::KeyA, ElementState::Released, false, None);
                press_key(&mut app, KeyCode::KeyA);
                assert!(app.attack_move, "a fresh plain key recovers");

                app.open_menu(Page::Abort);
                press_key(&mut app, enter);
                assert!(app.quit_requested, "a fresh plain Enter still quits");
                assert_eq!(app.pending, [Command::Stop { id: own }]);
                assert_eq!(app.selected, BTreeSet::from([own]));
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
    println!("Alt and Command survive Abort and Resume at three sizes. Modified Enter and world shortcuts remain blocked. Plain input recovers, with exact save bytes preserved.");
}

#[test]
fn desktop_menu_enter_command_delete_compositor_regression() {
    let dir = PreferenceDirectory::new();
    let mut deleted = 0;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (mut app, own, _) = scene(size);
        app.map.as_mut().unwrap().rgba = [30, 40, 30, 255]
            .into_iter()
            .cycle()
            .take(1600 * 1200 * 4)
            .collect();
        let path = dir.0.join("protected.oyrsave");
        let original = b"protected saved match";
        std::fs::write(&path, original).unwrap();
        app.save_path = dir.0.join("active.oyrsave");
        app.menu.slots = yr_app::menu::slots(&dir.0).unwrap();
        app.menu.set(Page::Confirm(Intent::Delete(path.clone())));
        app.menu.focus = 0;
        app.pending.push(Command::Stop { id: own });
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let prefix = format!("command-enter-{}x{}", size.0, size.1);
        capture(&app, &format!("{prefix}-00-before"));
        app.modifiers_changed(ModifiersState::SUPER);
        event(
            &mut app,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            Some("\r"),
        );
        capture(&app, &format!("{prefix}-01-chord"));
        let preserved = std::fs::read(&path).is_ok_and(|bytes| bytes == original);
        deleted += usize::from(!preserved);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        assert_eq!(app.selected, BTreeSet::from([own]));
        assert_eq!(app.pending, [Command::Stop { id: own }]);
        println!("{size:?}: Command+Enter preserves protected file = {preserved}; full Session and queued orders unchanged");
        if preserved {
            app.modifiers_changed(ModifiersState::empty());
            event(
                &mut app,
                KeyCode::Enter,
                ElementState::Released,
                false,
                None,
            );
            event(
                &mut app,
                KeyCode::Enter,
                ElementState::Pressed,
                false,
                Some("\r"),
            );
            assert!(!path.exists());
            capture(&app, &format!("{prefix}-02-plain"));
        }
    }
    assert_eq!(
        deleted, 0,
        "Command+Enter must not commit permanent deletion"
    );
}

#[test]
fn desktop_menu_enter_keeps_command_name_editing_and_plain_setup_acceptance() {
    use yr_app::menu::setup::Field;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for setup in [false, true] {
            let (mut app, _, _) = scene(size);
            app.menu.front = setup;
            app.menu
                .set(if setup { Page::Skirmish } else { Page::Save });
            if setup {
                app.menu.setup.focus = Some(Field::Name(0));
            } else {
                app.menu.name = "Replace me".into();
            }
            app.modifiers_changed(ModifiersState::SUPER);
            event(
                &mut app,
                KeyCode::KeyA,
                ElementState::Pressed,
                false,
                Some("a"),
            );
            assert!(if setup {
                app.menu.setup.name_selected
            } else {
                app.menu.name_selected
            });
            app.modifiers_changed(ModifiersState::empty());
            event(
                &mut app,
                KeyCode::KeyZ,
                ElementState::Pressed,
                false,
                Some("Zed"),
            );
            if setup {
                assert_eq!(app.menu.setup.config.players[0].name, "Zed");
                app.menu.setup.focus = Some(Field::Country(0));
                app.menu.setup.press(Field::Country(0), 287);
                assert!(app.menu.setup.popup.is_some());
                for modifiers in desktop_chords() {
                    app.modifiers_changed(modifiers);
                    event(
                        &mut app,
                        KeyCode::NumpadEnter,
                        ElementState::Pressed,
                        false,
                        None,
                    );
                    assert!(app.menu.setup.popup.is_some());
                    event(
                        &mut app,
                        KeyCode::NumpadEnter,
                        ElementState::Released,
                        false,
                        None,
                    );
                }
                app.modifiers_changed(ModifiersState::empty());
                event(
                    &mut app,
                    KeyCode::NumpadEnter,
                    ElementState::Pressed,
                    false,
                    None,
                );
                assert!(app.menu.setup.popup.is_none());
            } else {
                assert_eq!(app.menu.name, "Zed");
            }
        }
    }
}

#[test]
fn desktop_menu_space_keeps_setup_choices_unchanged_until_plain_activation() {
    use yr_app::menu::setup::{Field, Setup};
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for field in Setup::fields()
            .into_iter()
            .filter(|f| !f.slider() && !matches!(f, Field::Name(_)))
        {
            for modifiers in desktop_chords() {
                let (mut app, own, _) = scene(size);
                app.menu.front = true;
                app.menu.set(Page::Skirmish);
                app.menu.setup.focus = Some(field);
                app.pending.push(Command::Stop { id: own });
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                let config = app.menu.setup.config.clone();
                app.modifiers_changed(modifiers);
                event(
                    &mut app,
                    KeyCode::Space,
                    ElementState::Pressed,
                    false,
                    Some(" "),
                );
                assert_eq!(app.menu.setup.config, config, "{field:?} {modifiers:?}");
                assert!(app.menu.setup.popup.is_none(), "{field:?} {modifiers:?}");
                assert_eq!(app.menu.setup.focus, Some(field));
                assert!(app.suppressed_keys.contains(&KeyCode::Space));
                app.modifiers_changed(ModifiersState::empty());
                event(
                    &mut app,
                    KeyCode::Space,
                    ElementState::Pressed,
                    true,
                    Some(" "),
                );
                assert_eq!(app.menu.setup.config, config);
                assert!(app.menu.setup.popup.is_none());
                event(
                    &mut app,
                    KeyCode::Space,
                    ElementState::Released,
                    false,
                    None,
                );
                event(
                    &mut app,
                    KeyCode::Space,
                    ElementState::Pressed,
                    false,
                    Some(" "),
                );
                if field == Field::ShortGame {
                    assert_ne!(app.menu.setup.config.short_game, config.short_game);
                } else if field == Field::McvRepacks {
                    assert_ne!(app.menu.setup.config.mcv_repacks, config.mcv_repacks);
                } else if field == Field::Crates {
                    assert_ne!(app.menu.setup.config.crates, config.crates);
                } else if field == Field::Superweapons {
                    assert_ne!(app.menu.setup.config.superweapons, config.superweapons);
                } else {
                    assert_eq!(app.menu.setup.popup.unwrap().field, field);
                }
                assert_eq!(app.pending, [Command::Stop { id: own }]);
                assert_eq!(app.selected, BTreeSet::from([own]));
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
}

#[test]
fn desktop_menu_space_popup_compositor_regression() {
    use yr_app::menu::setup::Field;
    let mut accepted = 0;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for modifiers in desktop_chords() {
            let (mut app, own, _) = scene(size);
            app.menu.front = true;
            app.menu.set(Page::Skirmish);
            app.menu.setup.press(Field::Country(0), 287);
            app.menu.setup.popup_move(1);
            let selected = app.menu.setup.popup.unwrap().selected;
            let config = app.menu.setup.config.clone();
            let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            app.pending.push(Command::Stop { id: own });
            let proof = modifiers == ModifiersState::SUPER;
            let prefix = format!("command-space-{}x{}", size.0, size.1);
            if proof {
                capture(&app, &format!("{prefix}-00-before"));
            }
            app.modifiers_changed(modifiers);
            event(
                &mut app,
                KeyCode::Space,
                ElementState::Pressed,
                false,
                Some(" "),
            );
            if proof {
                capture(&app, &format!("{prefix}-01-chord"));
            }
            let preserved = app.menu.setup.popup.is_some_and(|p| p.selected == selected)
                && app.menu.setup.config == config;
            accepted += usize::from(!preserved);
            println!("{size:?} {modifiers:?}: desktop Space preserves open choice = {preserved}");
            app.modifiers_changed(ModifiersState::empty());
            event(
                &mut app,
                KeyCode::Space,
                ElementState::Pressed,
                true,
                Some(" "),
            );
            if preserved {
                assert_eq!(app.menu.setup.popup.unwrap().selected, selected);
                assert_eq!(app.menu.setup.config, config);
                if proof {
                    capture(&app, &format!("{prefix}-02-repeat"));
                }
                // A fresh deliberate press also recovers without relying on key-up delivery.
                event(
                    &mut app,
                    KeyCode::Space,
                    ElementState::Pressed,
                    false,
                    Some(" "),
                );
                assert!(app.menu.setup.popup.is_none());
                assert_eq!(app.menu.setup.value(Field::Country(0)), selected as i64);
                assert_ne!(app.menu.setup.config, config);
                if proof {
                    capture(&app, &format!("{prefix}-03-plain"));
                }
            }
            assert_eq!(app.pending, [Command::Stop { id: own }]);
            assert_eq!(app.selected, BTreeSet::from([own]));
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
        }
    }
    assert_eq!(accepted, 0, "desktop Space must not accept setup choices");
}

#[test]
fn desktop_menu_space_preserves_option_text_and_command_name_shortcuts() {
    use yr_app::menu::setup::Field;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for setup in [false, true] {
            let (mut app, _, _) = scene(size);
            app.menu.front = setup;
            app.menu
                .set(if setup { Page::Skirmish } else { Page::Save });
            if setup {
                app.menu.setup.focus = Some(Field::Name(0));
                app.menu.setup.config.players[0].name = "Commander".into();
            } else {
                app.menu.name = "Commander".into();
            }
            app.modifiers_changed(ModifiersState::ALT);
            event(
                &mut app,
                KeyCode::Space,
                ElementState::Pressed,
                false,
                Some("\u{00a0}"),
            );
            let name = |app: &App| {
                if setup {
                    app.menu.setup.config.players[0].name.clone()
                } else {
                    app.menu.name.clone()
                }
            };
            assert_eq!(name(&app), "Commander\u{00a0}");
            app.modifiers_changed(ModifiersState::SUPER);
            event(
                &mut app,
                KeyCode::Space,
                ElementState::Pressed,
                false,
                Some(" "),
            );
            assert_eq!(name(&app), "Commander\u{00a0}");
            event(
                &mut app,
                KeyCode::KeyA,
                ElementState::Pressed,
                false,
                Some("a"),
            );
            app.modifiers_changed(ModifiersState::empty());
            event(
                &mut app,
                KeyCode::KeyZ,
                ElementState::Pressed,
                false,
                Some("Zed"),
            );
            event(
                &mut app,
                KeyCode::Space,
                ElementState::Pressed,
                false,
                Some(" "),
            );
            assert_eq!(name(&app), "Zed ");
        }
    }
}
