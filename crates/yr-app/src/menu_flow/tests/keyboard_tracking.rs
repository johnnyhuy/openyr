use super::*;

fn key(app: &mut App, code: KeyCode) {
    app.keyboard_input(
        PhysicalKey::Code(code),
        ElementState::Pressed,
        None,
        false,
        false,
    );
    app.keyboard_input(
        PhysicalKey::Code(code),
        ElementState::Released,
        None,
        false,
        false,
    );
}
fn button_position(app: &App, button: Button) -> (f64, f64) {
    let layout = Layout::for_state(&app.menu, app.frame_size.0, app.frame_size.1);
    let index = app
        .menu
        .buttons()
        .iter()
        .position(|b| b.0 == button)
        .unwrap();
    let (x, y, _, _) = layout.button(index, button);
    (
        layout.origin.0 + f64::from(x + 10) * layout.scale,
        layout.origin.1 + f64::from(y + 10) * layout.scale,
    )
}

#[test]
fn menu_keyboard_tracking_interrupt_prevents_stale_confirmation_delete() {
    for front in [false, true] {
        for size in [(640, 480), (800, 600), (1280, 800)] {
            let temp = Scratch::new();
            let path = temp.0.join("keep.oyrsave");
            std::fs::write(&path, b"protected fixture bytes").unwrap();
            let mut app = new_app(String::new(), String::new(), 1);
            app.frame_size = size;
            app.save_path = temp.0.join("active.oyrsave");
            app.menu.front = front;
            app.open_menu(Page::Delete);
            app.menu.select_slot(0);
            app.apply_menu_effect(Effect::RequestDelete);
            key(&mut app, KeyCode::ArrowUp);
            assert_eq!(app.menu.focus, 0);
            app.pointer_moved(button_position(&app, Button::Accept));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(Button::Accept));
            capture(&app, "00-held");
            key(&mut app, KeyCode::Tab);
            assert_eq!(app.menu.focus, 1);
            capture(&app, "01-keyboard-focus");
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(std::fs::read(&path).unwrap(), b"protected fixture bytes");
            assert!(matches!(app.menu.page, Page::Confirm(_)));
            assert!(app.menu.pressed.is_none());
            capture(&app, "02-stale-release");
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert!(!path.exists(), "a fresh deliberate click still deletes");
            assert!(matches!(app.menu.page, Page::Message { .. }));
            assert!(app.pending.is_empty());
        }
    }
}

#[test]
fn held_dialog_navigation_preserves_pointer_clicks() {
    let temp = Scratch::new();
    let path = temp.0.join("keep.oyrsave");
    std::fs::write(&path, b"protected fixture bytes").unwrap();
    let mut failures = Vec::new();
    for front in [false, true] {
        for size in [(640, 480), (800, 600), (1280, 800)] {
            for (button, navigation, destination) in [
                (Button::Back, KeyCode::ArrowDown, Page::Load),
                (Button::Decline, KeyCode::Tab, Page::Delete),
            ] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.save_path = temp.0.join("active.oyrsave");
                app.menu.front = front;
                if button == Button::Back {
                    let diagnostic = (1..=80)
                        .map(|line| format!("Detail {line:02}. The saved match remains available."))
                        .collect::<Vec<_>>()
                        .join("\n");
                    app.menu.message(diagnostic, destination.clone());
                } else {
                    app.open_menu(Page::Delete);
                    app.menu.select_slot(0);
                    app.apply_menu_effect(Effect::RequestDelete);
                    assert_eq!(app.menu.page, Page::Confirm(Intent::Delete(path.clone())));
                }

                let navigation = PhysicalKey::Code(navigation);
                app.keyboard_input(navigation, ElementState::Pressed, None, false, false);
                let (scroll, focus) = (app.menu.message_scroll, app.menu.focus);
                if button == Button::Back {
                    assert_eq!(scroll, 1);
                }
                app.pointer_moved(button_position(&app, button));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                assert_eq!(app.menu.pressed, Some(button));
                app.keyboard_input(navigation, ElementState::Pressed, None, true, false);
                if front && size == (800, 600) {
                    let name = if button == Button::Back {
                        "message-after-stale-repeat"
                    } else {
                        "confirm-after-stale-repeat"
                    };
                    capture_recovery(&app, name);
                }
                let retained = app.menu.pressed == Some(button)
                    && (app.menu.message_scroll, app.menu.focus) == (scroll, focus)
                    && !app.menu.keyboard_focus;
                app.pointer_button(ElementState::Released, MouseButton::Left);
                if !retained || app.menu.page != destination {
                    failures.push((front, size, button));
                }
                assert_eq!(std::fs::read(&path).unwrap(), b"protected fixture bytes");
                assert!(app.pending.is_empty());
            }
        }
    }
    assert!(
        failures.is_empty(),
        "held navigation lost clicks {failures:?}"
    );
}

#[test]
fn held_dialog_clicks_survive_standalone_modifiers() {
    use winit::keyboard::ModifiersState;

    let temp = Scratch::new();
    let path = temp.0.join("keep.oyrsave");
    let saved = b"protected fixture bytes";
    std::fs::write(&path, saved).unwrap();
    let mut failures = Vec::new();
    for front in [false, true] {
        for size in [(640, 480), (800, 600)] {
            for (button, destination, label) in [
                (Button::Back, Page::Load, "return"),
                (Button::Decline, Page::Delete, "no"),
            ] {
                for (code, modifiers) in [
                    (KeyCode::ShiftLeft, ModifiersState::SHIFT),
                    (KeyCode::ControlRight, ModifiersState::CONTROL),
                    (KeyCode::AltRight, ModifiersState::ALT),
                    (KeyCode::SuperLeft, ModifiersState::SUPER),
                ] {
                    let mut app = new_app(String::new(), String::new(), 1);
                    app.resize_window(size, 1.0).unwrap();
                    app.save_path = temp.0.join("active.oyrsave");
                    app.menu.front = front;
                    if button == Button::Back {
                        app.menu
                            .message("The saved match is still available.".into(), Page::Load);
                    } else {
                        app.open_menu(Page::Delete);
                        app.menu.select_slot(0);
                        app.apply_menu_effect(Effect::RequestDelete);
                        assert_eq!(app.menu.page, Page::Confirm(Intent::Delete(path.clone())));
                    }
                    let dialog = app.menu.page.clone();
                    app.pointer_moved(button_position(&app, button));
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    assert_eq!(app.menu.pressed, Some(button));

                    let modifier = PhysicalKey::Code(code);
                    app.keyboard_input(modifier, ElementState::Pressed, None, false, false);
                    app.modifiers_changed(modifiers);
                    let retained = app.menu.pressed == Some(button);
                    assert_eq!(app.menu.page, dialog);
                    let capture = front && size == (800, 600) && code == KeyCode::ShiftLeft;
                    if capture {
                        capture_recovery(&app, &format!("dialog-{label}-modifier"));
                    }
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                    app.modifiers_changed(ModifiersState::empty());
                    app.keyboard_input(modifier, ElementState::Released, None, false, false);
                    assert_eq!(std::fs::read(&path).unwrap(), saved);
                    assert!(app.pending.is_empty() && app.menu.pressed.is_none());
                    if capture {
                        capture_recovery(&app, &format!("dialog-{label}-released"));
                        println!("{button:?} with Shift held. Press retained: {retained}. Release reached {destination:?}: {}.", app.menu.page == destination);
                    }
                    if !retained || app.menu.page != destination {
                        failures.push((front, size, button, code));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "modifier interrupted clicks {failures:?}"
    );
}

#[test]
fn held_dismissal_ignores_unassigned_dialog_keys() {
    let temp = Scratch::new();
    let path = temp.0.join("keep.oyrsave");
    let saved = b"protected fixture bytes";
    std::fs::write(&path, saved).unwrap();
    let mut failures = Vec::new();
    for front in [false, true] {
        for size in [(640, 480), (800, 600), (1280, 800)] {
            for (button, dialog, destination) in [
                (
                    Button::Back,
                    Page::Message {
                        text: "The saved match is still available.".into(),
                        back: Box::new(Page::Load),
                    },
                    Page::Load,
                ),
                (
                    Button::Decline,
                    Page::Confirm(Intent::Delete(path.clone())),
                    Page::Delete,
                ),
            ] {
                for (code, text) in [(KeyCode::Space, " "), (KeyCode::KeyM, "m")] {
                    let mut app = new_app(String::new(), String::new(), 1);
                    app.resize_window(size, 1.0).unwrap();
                    app.menu.front = front;
                    app.save_path = temp.0.join("active.oyrsave");
                    app.open_menu(dialog.clone());
                    let point = button_position(&app, button);
                    app.pointer_moved(point);
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    assert_eq!(app.menu.pressed, Some(button));

                    let physical = PhysicalKey::Code(code);
                    for repeat in [false, true] {
                        app.keyboard_input(
                            physical,
                            ElementState::Pressed,
                            Some(text),
                            repeat,
                            false,
                        );
                    }
                    let retained = app.menu.pressed == Some(button);
                    assert_eq!(app.menu.page, dialog);
                    let capture = front && size == (800, 600) && code == KeyCode::Space;
                    if capture {
                        capture_recovery(&app, &format!("{button:?}-unassigned-space-held"));
                    }
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                    app.keyboard_input(physical, ElementState::Released, None, false, false);
                    let returned = app.menu.page == destination;
                    if capture {
                        println!(
                            "{button:?} after Space. Press retained: {retained}. Reached {destination:?}: {returned}."
                        );
                    }
                    if !retained || !returned {
                        failures.push((front, size, button, code));
                    }
                    assert_eq!(std::fs::read(&path).unwrap(), saved);
                    assert!(app.pending.is_empty() && app.menu.pressed.is_none());

                    app.open_menu(dialog.clone());
                    app.pointer_moved(point);
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    assert_eq!(app.menu.pressed, Some(button));
                    key(&mut app, KeyCode::End);
                    assert!(
                        app.menu.pressed.is_none(),
                        "a scroll shortcut ends the click"
                    );
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                    assert_eq!(app.menu.page, dialog);
                    assert_eq!(std::fs::read(&path).unwrap(), saved);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "unassigned key interrupted dismissal {failures:?}"
    );
}

fn local(app: &App, x: i32, y: i32) -> (f64, f64) {
    let l = Layout::for_state(&app.menu, app.frame_size.0, app.frame_size.1);
    (
        l.origin.0 + f64::from(x) * l.scale,
        l.origin.1 + f64::from(y) * l.scale,
    )
}

#[test]
fn menu_keyboard_tracking_interrupt_stops_slider_and_map_thumb_drags() {
    use yr_app::menu::setup::{Field, Setup};
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for field in [Field::Credits, Field::Units] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.frame_size = size;
            app.menu.front = true;
            app.menu.set(Page::Skirmish);
            let x = app.menu.setup.thumb_x(field) + 3;
            let y = Setup::y(field) + 10;
            app.pointer_moved(local(&app, x, y));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert!(app.menu.setup.drag.is_some());
            let value = app.menu.setup.value(field);
            key(&mut app, KeyCode::Tab);
            assert!(app.menu.setup.drag.is_none());
            app.pointer_moved(local(&app, x - 40, y));
            assert_eq!(app.menu.setup.value(field), value);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            app.pointer_moved(local(&app, x, y));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_moved(local(&app, x - 40, y));
            assert_ne!(app.menu.setup.value(field), value, "fresh drag still works");
            app.pointer_button(ElementState::Released, MouseButton::Left);
        }
        let mut app = new_app(String::new(), String::new(), 1);
        app.frame_size = size;
        app.menu.front = true;
        app.menu.set(Page::ChooseMap);
        app.menu.maps.entries = (0..60)
            .map(|i| yr_app::menu::maps::MapChoice {
                asset: format!("MAP{i}.MAP"),
                title: format!("Map {i}"),
            })
            .collect();
        app.menu.maps.ready = Some(0);
        app.menu.maps.top = 10;
        let y = app.menu.maps.thumb().0 + 10;
        app.pointer_moved(local(&app, 525, y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert!(app.menu.maps.drag.is_some());
        key(&mut app, KeyCode::Tab);
        assert!(app.menu.maps.drag.is_none());
        app.pointer_moved(local(&app, 525, y + 90));
        assert_eq!(app.menu.maps.top, 10);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        app.pointer_moved(local(&app, 525, y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_moved(local(&app, 525, y + 90));
        assert!(app.menu.maps.top > 10, "fresh thumb drag still works");
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.maps.selected, 0);
        assert!(app.pending.is_empty());
    }
}

#[test]
fn battle_scrollbar_drag_survives_standalone_modifiers() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::maps::MapChoice;

    let mut failures = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for (code, modifiers) in [
            (KeyCode::ShiftLeft, ModifiersState::SHIFT),
            (KeyCode::ControlRight, ModifiersState::CONTROL),
            (KeyCode::AltRight, ModifiersState::ALT),
            (KeyCode::SuperLeft, ModifiersState::SUPER),
        ] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.menu.set(Page::ChooseMap);
            app.menu.maps.entries = (0..60)
                .map(|i| MapChoice {
                    asset: format!("MAP{i}.MAP"),
                    title: format!("Map {i}"),
                })
                .collect();
            app.menu.maps.selected = 10;
            app.menu.maps.ready = Some(10);
            app.menu.maps.top = 10;
            let y = app.menu.maps.thumb().0 + 10;
            app.pointer_moved(local(&app, 525, y));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            let grab = app.menu.maps.drag;
            assert!(grab.is_some());
            let capture = size == (800, 600) && code == KeyCode::ShiftLeft;
            if capture {
                capture_recovery(&app, "battle-scrollbar-before-modifier");
            }

            let modifier = PhysicalKey::Code(code);
            app.keyboard_input(modifier, ElementState::Pressed, None, false, false);
            app.modifiers_changed(modifiers);
            let retained = app.menu.maps.drag == grab;
            app.pointer_moved(local(&app, 525, y + 90));
            let top = app.menu.maps.top;
            if capture {
                capture_recovery(&app, "battle-scrollbar-after-modifier-motion");
                println!("Shift held. Grab retained: {retained}. First visible row: 10 -> {top}.");
            }
            if !retained || top != 24 {
                failures.push((size, code, retained, top));
            }

            app.pointer_button(ElementState::Released, MouseButton::Left);
            app.pointer_moved(local(&app, 525, y + 130));
            app.modifiers_changed(ModifiersState::empty());
            app.keyboard_input(modifier, ElementState::Released, None, false, false);
            assert_eq!(app.menu.maps.top, top);
            assert!(app.menu.maps.drag.is_none());
            assert_eq!(app.menu.maps.selected, 10);
            assert_eq!(app.menu.maps.ready, Some(10));
            assert_eq!(app.menu.page, Page::ChooseMap);
            assert!(app.pending.is_empty());
        }
    }
    assert!(
        failures.is_empty(),
        "modifier interrupted thumb drag {failures:?}"
    );
}

#[test]
fn menu_keyboard_tracking_preserves_popup_navigation_and_synthetic_key_guards() {
    use yr_app::menu::setup::Field;
    let mut app = new_app(String::new(), String::new(), 1);
    app.menu.front = true;
    app.menu.set(Page::Skirmish);
    app.menu.setup.press(Field::Country(0), 287);
    let initial = app.menu.setup.value(Field::Country(0));
    key(&mut app, KeyCode::ArrowDown);
    assert!(app.menu.setup.popup.is_some());
    key(&mut app, KeyCode::Enter);
    assert!(app.menu.setup.popup.is_none());
    assert_ne!(app.menu.setup.value(Field::Country(0)), initial);
    app.menu.set(Page::Exit);
    app.pointer_moved(button_position(&app, Button::Accept));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Tab),
        ElementState::Pressed,
        None,
        false,
        true,
    );
    assert_eq!(app.menu.pressed, Some(Button::Accept));
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Tab),
        ElementState::Pressed,
        None,
        true,
        false,
    );
    assert_eq!(app.menu.pressed, Some(Button::Accept));
    key(&mut app, KeyCode::Tab);
    assert!(app.menu.pressed.is_none());
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert!(!app.quit_requested);
}

#[test]
fn skirmish_dropdown_ignores_auxiliary_mouse_buttons() {
    use yr_app::menu::setup::Field;

    let mut failures = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for button in [
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
            MouseButton::Other(9),
        ] {
            for over_popup in [false, true] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.menu.front = true;
                app.open_menu(Page::Skirmish);
                let field = Field::Country(0);
                let (x, y, _, _) = field.rect();
                let selector = local(&app, x + 4, y + 8);
                app.pointer_moved(selector);
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                app.pointer_button(ElementState::Released, MouseButton::Left);
                key(&mut app, KeyCode::ArrowDown);
                let popup = app.menu.setup.popup.unwrap();
                let value = app.menu.setup.value(field);
                assert_ne!(popup.selected as i64, value);
                let (x, y, _, height) = app.menu.setup.popup_rect().unwrap();
                let row_height = height / app.menu.setup.choices(field).len() as i32;
                let row = local(&app, x + 4, y + popup.selected as i32 * row_height + 8);
                let start = button_position(&app, Button::Start);
                app.pointer_moved(if over_popup { row } else { start });
                app.pointer_button(ElementState::Pressed, button);
                app.pointer_button(ElementState::Released, button);
                let retained = app
                    .menu
                    .setup
                    .popup
                    .is_some_and(|open| open.field == field && open.selected == popup.selected);
                if size == (800, 600) && button == MouseButton::Middle && over_popup {
                    capture_recovery(&app, "country-after-middle-click");
                    println!("Middle click over a country choice. Popup and highlight retained: {retained}.");
                }
                if !retained {
                    failures.push((size, button, over_popup));
                }
                assert_eq!(app.menu.setup.value(field), value);
                assert_eq!(app.menu.page, Page::Skirmish);
                assert!(app.pending.is_empty());

                if retained {
                    app.pointer_button(ElementState::Pressed, MouseButton::Right);
                    app.pointer_button(ElementState::Released, MouseButton::Right);
                    assert!(app.menu.setup.popup.is_none());
                    assert_eq!(app.menu.setup.value(field), value);
                    assert_eq!(app.menu.page, Page::Skirmish);

                    app.pointer_moved(selector);
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                    app.pointer_moved(row);
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    app.pointer_button(ElementState::Released, MouseButton::Left);
                    assert!(app.menu.setup.popup.is_none());
                    assert_eq!(app.menu.setup.value(field), popup.selected as i64);
                    assert_eq!(app.menu.page, Page::Skirmish);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "auxiliary click dismissed the popup {failures:?}"
    );
}

#[test]
fn skirmish_popup_repeats_stop_when_pointer_tracking_is_invalidated() {
    use yr_app::menu::setup::Field;

    let field = Field::Country(0);
    let up = PhysicalKey::Code(KeyCode::ArrowUp);
    let mut leaked = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for resize in [false, true] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.menu.set(Page::Skirmish);

            let (x, y, _, _) = field.rect();
            app.pointer_moved(local(&app, x + 10, y + 10));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            let initial = app.menu.setup.config.clone();
            app.keyboard_input(up, ElementState::Pressed, None, false, false);
            app.keyboard_input(up, ElementState::Pressed, None, true, false);
            assert_eq!(app.menu.setup.popup.unwrap().selected, 8);
            assert_eq!(app.menu.setup.config, initial);
            if size == (800, 600) && !resize {
                capture_recovery(&app, "popup-held-arrow");
            }

            if resize {
                app.resize_window((size.0 - 32, size.1 - 16), 1.0).unwrap();
            } else {
                app.pointer_moved((-1.0, 40.0));
            }
            assert!(app.pointer.focused);
            assert!(app.menu.setup.popup.is_none());
            assert_eq!(app.menu.setup.focus, Some(field));
            app.keyboard_input(up, ElementState::Pressed, None, true, false);
            app.pointer_moved(local(&app, x + 10, y + 10));
            app.keyboard_input(up, ElementState::Pressed, None, true, false);
            if size == (800, 600) && !resize {
                capture_recovery(&app, "popup-after-stale-repeat");
            }
            if app.menu.setup.config != initial {
                leaked.push((size, resize, app.menu.setup.value(field)));
            }
            let before_fresh = app.menu.setup.value(field);
            if !resize {
                app.keyboard_input(up, ElementState::Released, None, false, false);
            }
            key(&mut app, KeyCode::ArrowUp);
            assert_eq!(app.menu.setup.value(field), before_fresh + 1);
            assert_eq!(app.menu.page, Page::Skirmish);
            assert!(app.pending.is_empty());
        }
    }
    assert!(
        leaked.is_empty(),
        "an old arrow edited a closed field {leaked:?}"
    );
    println!("Pointer exit and resize close the country popup at three sizes. Stale repeats preserve both participants. Release and fresh presses restore normal adjustment.");
}

#[test]
fn modified_options_slider_keys_do_not_leak_after_modifier_release() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::options::Slider;

    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        let dir = Scratch::new();
        let preferences = dir.0.join("interface.json");
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.preferences_path = Some(preferences.clone());
        app.menu.front = true;
        app.open_menu(Page::Options);
        for _ in 0..6 {
            key(&mut app, KeyCode::Tab);
        }
        assert_eq!(
            app.menu.buttons()[app.menu.focus].0,
            Button::Slider(Slider::Sound)
        );
        assert!(app.menu.keyboard_focus);

        let render = |app: &App| {
            let (w, h) = size;
            let mut frame = vec![0; (w * h * 4) as usize];
            app.compose(&mut frame, w, h);
            frame
        };
        for modifier in [
            ModifiersState::ALT,
            ModifiersState::SUPER,
            ModifiersState::CONTROL,
        ] {
            for (code, expected) in [
                (KeyCode::ArrowLeft, 4),
                (KeyCode::ArrowRight, 6),
                (KeyCode::Home, 0),
                (KeyCode::End, 10),
            ] {
                app.menu.settings.volume = [10, 5, 10];
                app.write_preferences();
                let before = std::fs::read(&preferences).unwrap();
                let frame = render(&app);
                let physical = PhysicalKey::Code(code);
                app.modifiers_changed(modifier);
                app.keyboard_input(physical, ElementState::Pressed, None, false, false);
                assert_eq!(app.menu.settings.volume, [10, 5, 10]);
                app.modifiers_changed(ModifiersState::empty());
                app.keyboard_input(physical, ElementState::Pressed, None, true, false);
                assert_eq!(
                    app.menu.settings.volume,
                    [10, 5, 10],
                    "{size:?} {modifier:?} {code:?} repeat"
                );
                assert_eq!(std::fs::read(&preferences).unwrap(), before);
                assert!(
                    render(&app) == frame,
                    "the held repeat changed the slider frame"
                );
                if size == (800, 600) && modifier == ModifiersState::ALT && code == KeyCode::End {
                    capture_recovery(&app, "options-blocked-repeat");
                }

                app.keyboard_input(physical, ElementState::Released, None, false, false);
                key(&mut app, code);
                assert_eq!(app.menu.settings.volume, [10, expected, 10]);
                assert_ne!(std::fs::read(&preferences).unwrap(), before);
                if size == (800, 600) && modifier == ModifiersState::ALT && code == KeyCode::End {
                    capture_recovery(&app, "options-fresh-end");
                }
            }
        }
    }
    println!("Rejected Options keys preserve volume, preference bytes and frames after modifier release. Fresh plain keys still adjust and persist volume.");
}

#[test]
fn late_options_modifier_stops_held_adjustment() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::options::Slider;

    let dir = Scratch::new();
    let preferences = dir.0.join("interface.json");
    let mut app = new_app(String::new(), String::new(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.preferences_path = Some(preferences.clone());
    app.menu.front = true;
    app.open_menu(Page::Options);
    for _ in 0..6 {
        key(&mut app, KeyCode::Tab);
    }
    assert_eq!(
        app.menu.buttons()[app.menu.focus].0,
        Button::Slider(Slider::Sound)
    );

    for modifier in [
        ModifiersState::ALT,
        ModifiersState::SUPER,
        ModifiersState::CONTROL,
    ] {
        app.menu.settings.volume = [10, 4, 10];
        let right = PhysicalKey::Code(KeyCode::ArrowRight);
        app.keyboard_input(right, ElementState::Pressed, None, false, false);
        assert_eq!(app.menu.settings.volume[1], 5);
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.settings.volume[1], 6);
        let before = std::fs::read(&preferences).unwrap();

        app.modifiers_changed(modifier);
        app.modifiers_changed(ModifiersState::empty());
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(
            app.menu.settings.volume[1], 6,
            "{modifier:?} leaked a repeat"
        );
        assert_eq!(std::fs::read(&preferences).unwrap(), before);
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "options-held-sound");
        }

        app.keyboard_input(right, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowRight);
        assert_eq!(app.menu.settings.volume[1], 7);
        assert_ne!(std::fs::read(&preferences).unwrap(), before);
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "options-fresh-sound");
        }
    }
}

#[test]
fn late_skirmish_modifier_stops_held_adjustment() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::setup::Field;

    let mut app = new_app(String::new(), String::new(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    app.open_menu(Page::Skirmish);
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.setup.focus, Some(Field::Credits));
    let (min, max, step) = app.menu.setup.range(Field::Credits);
    assert!(max - min >= 3 * step);
    for modifier in [ModifiersState::ALT, ModifiersState::SUPER] {
        key(&mut app, KeyCode::Home);
        let right = PhysicalKey::Code(KeyCode::ArrowRight);
        app.keyboard_input(right, ElementState::Pressed, None, false, false);
        assert_eq!(app.menu.setup.value(Field::Credits), min + step);
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        let adjusted = min + 2 * step;
        assert_eq!(app.menu.setup.value(Field::Credits), adjusted);

        app.modifiers_changed(modifier);
        app.modifiers_changed(ModifiersState::empty());
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(
            app.menu.setup.value(Field::Credits),
            adjusted,
            "{modifier:?} leaked a repeat"
        );
        assert!(app.load_job.is_none());
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "skirmish-held-credits");
        }

        app.keyboard_input(right, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowRight);
        assert_eq!(app.menu.setup.value(Field::Credits), adjusted + step);
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "skirmish-fresh-credits");
        }
    }
}

#[test]
fn options_same_slider_drag_stops_held_adjustment() {
    use yr_app::menu::options::Slider;

    let dir = Scratch::new();
    let preferences = dir.0.join("interface.json");
    let mut app = new_app(String::new(), String::new(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.preferences_path = Some(preferences.clone());
    app.menu.front = true;
    app.open_menu(Page::Options);
    for _ in 0..6 {
        key(&mut app, KeyCode::Tab);
    }
    let slider = Slider::Sound;
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Slider(slider));
    app.menu.settings.volume[1] = 4;
    let right = PhysicalKey::Code(KeyCode::ArrowRight);
    app.keyboard_input(right, ElementState::Pressed, None, false, false);
    assert_eq!(app.menu.settings.volume[1], 5);
    let before = std::fs::read(&preferences).unwrap();

    let point = |value| (f64::from(slider.thumb(value) + 5), 480.0);
    app.pointer_moved(point(5));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Slider(slider));
    assert!(app.menu.slider_drag.is_some());
    app.keyboard_input(right, ElementState::Pressed, None, true, false);
    capture_recovery(&app, "options-same-slider-held");
    assert_eq!(app.menu.settings.volume[1], 5);
    assert!(app.menu.slider_drag.is_some());
    assert_eq!(std::fs::read(&preferences).unwrap(), before);

    app.pointer_moved(point(8));
    assert_eq!(app.menu.settings.volume[1], 8);
    capture_recovery(&app, "options-same-slider-dragged");
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert!(app.menu.slider_drag.is_none());
    app.keyboard_input(right, ElementState::Pressed, None, true, false);
    assert_eq!(app.menu.settings.volume[1], 8);
    app.keyboard_input(right, ElementState::Released, None, false, false);
    key(&mut app, KeyCode::ArrowRight);
    assert_eq!(app.menu.settings.volume[1], 9);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(preferences);
    assert_eq!(reopened.menu.settings.volume[1], 9);
}

#[test]
fn options_slider_drag_survives_rejected_modifier_chords() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::options::Slider;

    let slider = Slider::Sound;
    let point = |value| (f64::from(slider.thumb(value) + 5), 480.0);
    let right = PhysicalKey::Code(KeyCode::ArrowRight);
    for modifier in [
        ModifiersState::ALT,
        ModifiersState::SUPER,
        ModifiersState::CONTROL,
    ] {
        let dir = Scratch::new();
        let preferences = dir.0.join("interface.json");
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.preferences_path = Some(preferences.clone());
        app.menu.front = true;
        app.open_menu(Page::Options);
        app.menu.settings.volume[1] = 5;
        app.write_preferences();
        let before = std::fs::read(&preferences).unwrap();

        app.pointer_moved(point(5));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        let drag = app.menu.slider_drag;
        assert_eq!(drag.map(|(field, _)| field), Some(slider));
        app.modifiers_changed(modifier);
        app.keyboard_input(right, ElementState::Pressed, None, false, false);
        app.modifiers_changed(ModifiersState::empty());
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.settings.volume[1], 5);
        assert_eq!(std::fs::read(&preferences).unwrap(), before);
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "options-modifier-held");
        }
        app.pointer_moved(point(8));
        if modifier == ModifiersState::ALT {
            capture_recovery(&app, "options-modifier-after-motion");
        }
        assert_eq!(app.menu.slider_drag, drag);
        assert_eq!(app.menu.settings.volume[1], 8);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.menu.slider_drag.is_none());
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.settings.volume[1], 8);
        app.keyboard_input(right, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowRight);
        let mut reopened = new_app(String::new(), String::new(), 1);
        reopened.read_preferences_file(preferences);
        assert_eq!(reopened.menu.settings.volume[1], 9);
    }
}

#[test]
fn held_menu_sliders_survive_standalone_modifier_keys() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::{
        options::Slider,
        setup::{Field, Setup},
    };

    for size in [(800, 600), (640, 480)] {
        for page in [Page::Options, Page::Skirmish] {
            for (left, right, modifier) in [
                (KeyCode::AltLeft, KeyCode::AltRight, ModifiersState::ALT),
                (
                    KeyCode::SuperLeft,
                    KeyCode::SuperRight,
                    ModifiersState::SUPER,
                ),
                (
                    KeyCode::ControlLeft,
                    KeyCode::ControlRight,
                    ModifiersState::CONTROL,
                ),
                (
                    KeyCode::ShiftLeft,
                    KeyCode::ShiftRight,
                    ModifiersState::SHIFT,
                ),
            ] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.menu.front = true;
                app.open_menu(page.clone());
                let slider = Slider::Sound;
                let (x, y, destination, expected) = if page == Page::Options {
                    app.menu.settings.volume[1] = 5;
                    (slider.thumb(5) + 5, 480, slider.thumb(8) + 5, 8)
                } else {
                    let x = app.menu.setup.thumb_x(Field::Credits) + 3;
                    (x, Setup::y(Field::Credits) + 10, x - 33, 7500)
                };
                let value = |app: &App| {
                    if page == Page::Options {
                        i64::from(app.menu.settings.volume[1])
                    } else {
                        app.menu.setup.value(Field::Credits)
                    }
                };
                let held =
                    |app: &App| app.menu.slider_drag.is_some() || app.menu.setup.drag.is_some();
                let original = value(&app);
                app.pointer_moved(local(&app, x, y));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                assert!(held(&app));
                let adjustment = PhysicalKey::Code(KeyCode::ArrowLeft);
                for modifier_key in [left, right].map(PhysicalKey::Code) {
                    app.keyboard_input(modifier_key, ElementState::Pressed, None, false, false);
                    app.modifiers_changed(modifier);
                    if modifier != ModifiersState::SHIFT {
                        app.keyboard_input(adjustment, ElementState::Pressed, None, false, false);
                    }
                    app.modifiers_changed(ModifiersState::empty());
                    app.keyboard_input(modifier_key, ElementState::Released, None, false, false);
                    if modifier != ModifiersState::SHIFT {
                        app.keyboard_input(adjustment, ElementState::Pressed, None, true, false);
                        app.keyboard_input(adjustment, ElementState::Released, None, false, false);
                    }
                    assert_eq!(value(&app), original);
                }
                app.pointer_moved(local(&app, destination, y));
                let result = value(&app);
                if size == (800, 600) && page == Page::Options && modifier == ModifiersState::ALT {
                    capture_recovery(&app, "options-physical-modifier-after-motion");
                }
                println!("{size:?} {page:?} {modifier:?}: {original} to {result}");
                assert!(held(&app), "{page:?} drag lost after {modifier:?}");
                assert_eq!(result, expected);
                app.pointer_button(ElementState::Released, MouseButton::Left);
                assert!(!held(&app));
                key(&mut app, KeyCode::ArrowLeft);
                let step = if page == Page::Options { 1 } else { 100 };
                assert_eq!(value(&app), expected - step);
            }
        }
    }
}

#[test]
fn options_slider_drag_survives_activation_keys() {
    use yr_app::menu::options::Slider;

    let slider = Slider::Sound;
    let point = |value| (f64::from(slider.thumb(value) + 5), 480.0);
    for code in [KeyCode::Enter, KeyCode::NumpadEnter] {
        let dir = Scratch::new();
        let preferences = dir.0.join("interface.json");
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.preferences_path = Some(preferences.clone());
        app.menu.front = true;
        app.open_menu(Page::Options);
        app.menu.settings.volume[1] = 5;
        app.write_preferences();
        let before = std::fs::read(&preferences).unwrap();

        app.pointer_moved(point(5));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert_eq!(app.menu.slider_drag.map(|(field, _)| field), Some(slider));
        let focus = app.menu.focus;
        let physical = PhysicalKey::Code(code);
        app.keyboard_input(physical, ElementState::Pressed, None, false, false);
        app.keyboard_input(physical, ElementState::Pressed, None, true, false);
        app.keyboard_input(physical, ElementState::Released, None, false, false);
        assert_eq!(app.menu.focus, focus);
        assert_eq!(app.menu.settings.volume[1], 5);
        assert_eq!(std::fs::read(&preferences).unwrap(), before);
        if code == KeyCode::Enter {
            capture_recovery(&app, "options-activation-held");
        }

        app.pointer_moved(point(8));
        if code == KeyCode::Enter {
            capture_recovery(&app, "options-activation-after-motion");
        }
        assert_eq!(app.menu.settings.volume[1], 8);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        app.pointer_moved(point(3));
        assert_eq!(app.menu.settings.volume[1], 8);
        let mut reopened = new_app(String::new(), String::new(), 1);
        reopened.read_preferences_file(preferences);
        assert_eq!(reopened.menu.settings.volume[1], 8);
        key(&mut app, KeyCode::ArrowRight);
        assert_eq!(app.menu.settings.volume[1], 9);
    }
}

#[test]
fn options_slider_drag_survives_space() {
    use yr_app::menu::options::Slider;

    let slider = Slider::Sound;
    let mut results = Vec::new();
    for size in [(800, 600), (640, 480)] {
        let dir = Scratch::new();
        let preferences = dir.0.join("interface.json");
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.preferences_path = Some(preferences.clone());
        app.menu.front = true;
        app.open_menu(Page::Options);
        app.menu.settings.volume[1] = 5;
        app.write_preferences();
        let before = std::fs::read(&preferences).unwrap();

        app.pointer_moved(local(&app, slider.thumb(5) + 5, 480));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        let drag = app.menu.slider_drag;
        assert_eq!(drag.map(|(field, _)| field), Some(slider));
        let focus = app.menu.focus;
        let physical = PhysicalKey::Code(KeyCode::Space);
        app.keyboard_input(physical, ElementState::Pressed, None, false, false);
        app.keyboard_input(physical, ElementState::Pressed, None, true, false);
        app.keyboard_input(physical, ElementState::Released, None, false, false);
        assert_eq!(app.menu.page, Page::Options);
        assert_eq!(app.menu.focus, focus);
        assert_eq!(app.menu.settings.volume[1], 5);
        assert_eq!(std::fs::read(&preferences).unwrap(), before);
        let held = app.menu.slider_drag == drag;

        app.pointer_moved(local(&app, slider.thumb(8) + 5, 480));
        let moved = app.menu.settings.volume[1];
        if size == (800, 600) {
            capture_recovery(&app, "options-space-after-motion");
        }
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.menu.slider_drag.is_none());
        app.pointer_moved(local(&app, slider.thumb(3) + 5, 480));
        assert_eq!(app.menu.settings.volume[1], moved);
        let mut reopened = new_app(String::new(), String::new(), 1);
        reopened.read_preferences_file(preferences);
        let saved = reopened.menu.settings.volume[1];
        println!("{size:?} Space: drag retained={held}, after motion={moved}, saved={saved}");
        results.push((held, moved, saved));
    }
    assert_eq!(results, [(true, 8, 8); 2]);
}

#[test]
fn options_focus_change_stops_held_adjustment() {
    use yr_app::menu::options::Slider;

    for pointer in [false, true] {
        let dir = Scratch::new();
        let preferences = dir.0.join("interface.json");
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.preferences_path = Some(preferences.clone());
        app.menu.front = true;
        app.open_menu(Page::Options);
        for _ in 0..6 {
            key(&mut app, KeyCode::Tab);
        }
        assert_eq!(
            app.menu.buttons()[app.menu.focus].0,
            Button::Slider(Slider::Sound)
        );
        app.menu.settings.volume = [10, 4, 4];
        let right = PhysicalKey::Code(KeyCode::ArrowRight);
        app.keyboard_input(right, ElementState::Pressed, None, false, false);
        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.settings.volume, [10, 6, 4]);

        if pointer {
            // Take the Voice thumb at its current value.
            let layout = Layout::for_state(&app.menu, 800, 600);
            let x = Slider::Voice.thumb(4) + 5;
            let y = Slider::Voice.rect().1 + 10;
            app.pointer_moved((
                layout.origin.0 + f64::from(x) * layout.scale,
                layout.origin.1 + f64::from(y) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        } else {
            let tab = PhysicalKey::Code(KeyCode::Tab);
            app.keyboard_input(tab, ElementState::Pressed, None, false, false);
            assert_eq!(
                app.menu.buttons()[app.menu.focus].0,
                Button::Slider(Slider::Voice)
            );
            app.keyboard_input(tab, ElementState::Pressed, None, true, false);
            assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
            app.keyboard_input(tab, ElementState::Released, None, false, false);
            key(&mut app, KeyCode::ArrowUp);
        }
        assert_eq!(
            app.menu.buttons()[app.menu.focus].0,
            Button::Slider(Slider::Voice)
        );
        assert_eq!(app.menu.settings.volume, [10, 6, 4]);
        let before = std::fs::read(&preferences).unwrap();

        app.keyboard_input(right, ElementState::Pressed, None, true, false);
        assert_eq!(
            app.menu.settings.volume,
            [10, 6, 4],
            "focus moved by pointer: {pointer}"
        );
        assert_eq!(std::fs::read(&preferences).unwrap(), before);
        if !pointer {
            capture_recovery(&app, "options-after-focus-change");
        }

        app.keyboard_input(right, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowRight);
        assert_eq!(app.menu.settings.volume, [10, 6, 5]);
        assert_ne!(std::fs::read(&preferences).unwrap(), before);
        if !pointer {
            capture_recovery(&app, "options-after-fresh-press");
        }
    }
}

#[test]
fn skirmish_same_slider_drag_stops_held_adjustment() {
    use yr_app::menu::setup::{Field, Setup};

    for field in [Field::Credits, Field::Units] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        key(&mut app, KeyCode::Tab);
        if field == Field::Units {
            key(&mut app, KeyCode::Tab);
        }
        assert_eq!(app.menu.setup.focus, Some(field));
        let down = PhysicalKey::Code(KeyCode::ArrowDown);
        app.keyboard_input(down, ElementState::Pressed, None, false, false);
        let adjusted = app.menu.setup.value(field);
        let (min, _, step) = app.menu.setup.range(field);
        let x = app.menu.setup.thumb_x(field) + 3;
        let y = Setup::y(field) + 10;
        app.pointer_moved(local(&app, x, y));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert_eq!(app.menu.setup.focus, Some(field));
        assert!(app.menu.setup.drag.is_some());

        app.keyboard_input(down, ElementState::Pressed, None, true, false);
        if field == Field::Credits {
            capture_recovery(&app, "skirmish-same-slider-held");
        }
        assert_eq!(app.menu.setup.value(field), adjusted);
        assert!(app.menu.setup.drag.is_some());
        app.pointer_moved(local(&app, x - 33, y));
        let dragged = app.menu.setup.value(field);
        assert!(dragged > min && dragged < adjusted);
        if field == Field::Credits {
            capture_recovery(&app, "skirmish-same-slider-dragged");
        }

        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.menu.setup.drag.is_none());
        app.keyboard_input(down, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.setup.value(field), dragged);
        app.keyboard_input(down, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.menu.setup.value(field), dragged - step);
        assert!(app.load_job.is_none() && app.pending.is_empty());
    }
}

#[test]
fn skirmish_slider_drag_survives_control_adjustments() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::setup::{Field, Setup};

    for size in [(800, 600), (640, 480)] {
        for field in [Field::Credits, Field::Units] {
            for code in [KeyCode::ArrowLeft, KeyCode::Home] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.menu.front = true;
                app.open_menu(Page::Skirmish);
                let original = app.menu.setup.value(field);
                let x = app.menu.setup.thumb_x(field) + 3;
                let y = Setup::y(field) + 10;
                app.pointer_moved(local(&app, x, y));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                assert_eq!(app.menu.setup.focus, Some(field));
                assert!(app.menu.setup.drag.is_some());

                let physical = PhysicalKey::Code(code);
                let control = PhysicalKey::Code(match field {
                    Field::Credits => KeyCode::ControlLeft,
                    _ => KeyCode::ControlRight,
                });
                app.keyboard_input(control, ElementState::Pressed, None, false, false);
                app.modifiers_changed(ModifiersState::CONTROL);
                app.keyboard_input(physical, ElementState::Pressed, None, false, false);
                app.modifiers_changed(ModifiersState::empty());
                app.keyboard_input(control, ElementState::Released, None, false, false);
                app.keyboard_input(physical, ElementState::Pressed, None, true, false);
                let chord_value = app.menu.setup.value(field);
                let held = app.menu.setup.drag.is_some();
                app.pointer_moved(local(&app, x - 33, y));
                let dragged = app.menu.setup.value(field);
                if size == (800, 600) && field == Field::Credits && code == KeyCode::ArrowLeft {
                    capture_recovery(&app, "skirmish-control-after-motion");
                }
                println!("{size:?} {field:?} {code:?}: {original}, {chord_value}, {dragged}");
                assert_eq!(chord_value, original, "{field:?} after Ctrl+{code:?}");
                assert!(held);
                assert!(dragged < original);
                app.pointer_button(ElementState::Released, MouseButton::Left);
                assert!(app.menu.setup.drag.is_none());
                app.keyboard_input(physical, ElementState::Pressed, None, true, false);
                assert_eq!(app.menu.setup.value(field), dragged);
                app.keyboard_input(physical, ElementState::Released, None, false, false);
                let (_, _, step) = app.menu.setup.range(field);
                key(&mut app, KeyCode::ArrowRight);
                assert_eq!(app.menu.setup.value(field), dragged + step);
                assert!(app.load_job.is_none() && app.pending.is_empty());
            }
        }
    }
}

#[test]
fn skirmish_slider_drag_survives_activation_keys() {
    use yr_app::menu::setup::{Field, Setup};

    for field in [Field::Credits, Field::Units] {
        for code in [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window((800, 600), 1.0).unwrap();
            app.menu.front = true;
            app.open_menu(Page::Skirmish);
            let original = app.menu.setup.value(field);
            let x = app.menu.setup.thumb_x(field) + 3;
            let y = Setup::y(field) + 10;
            app.pointer_moved(local(&app, x, y));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.setup.focus, Some(field));
            assert!(app.menu.setup.drag.is_some());

            let physical = PhysicalKey::Code(code);
            app.keyboard_input(physical, ElementState::Pressed, None, false, false);
            app.keyboard_input(physical, ElementState::Pressed, None, true, false);
            app.keyboard_input(physical, ElementState::Released, None, false, false);
            assert_eq!(app.menu.page, Page::Skirmish);
            assert_eq!(app.menu.setup.focus, Some(field));
            assert_eq!(app.menu.setup.value(field), original);
            if field == Field::Credits && code == KeyCode::Enter {
                capture_recovery(&app, "skirmish-activation-held");
            }

            app.pointer_moved(local(&app, x - 33, y));
            if field == Field::Credits && code == KeyCode::Enter {
                capture_recovery(&app, "skirmish-activation-after-motion");
            }
            let dragged = app.menu.setup.value(field);
            assert!(dragged < original, "{field:?} after {code:?}");
            app.pointer_button(ElementState::Released, MouseButton::Left);
            app.pointer_moved(local(&app, x, y));
            assert_eq!(app.menu.setup.value(field), dragged);
            let (_, _, step) = app.menu.setup.range(field);
            key(&mut app, KeyCode::ArrowRight);
            assert_eq!(app.menu.setup.value(field), dragged + step);
            assert!(app.load_job.is_none() && app.pending.is_empty());
        }
    }
}

#[test]
fn skirmish_focus_change_stops_held_adjustment() {
    use yr_app::menu::setup::{Field, Setup};

    for pointer in [false, true] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window((800, 600), 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        key(&mut app, KeyCode::Tab);
        assert_eq!(app.menu.setup.focus, Some(Field::Credits));
        let credits = app.menu.setup.value(Field::Credits);
        let (_, _, step) = app.menu.setup.range(Field::Credits);
        let units = app.menu.setup.value(Field::Units);
        let down = PhysicalKey::Code(KeyCode::ArrowDown);
        app.keyboard_input(down, ElementState::Pressed, None, false, false);
        app.keyboard_input(down, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.setup.value(Field::Credits), credits - 2 * step);

        if pointer {
            let x = app.menu.setup.thumb_x(Field::Units) + 3;
            let y = Setup::y(Field::Units) + 10;
            app.pointer_moved(local(&app, x, y));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        } else {
            key(&mut app, KeyCode::Tab);
        }
        assert_eq!(app.menu.setup.focus, Some(Field::Units));
        assert_eq!(app.menu.setup.value(Field::Units), units);
        assert_eq!(app.menu.setup.options.units, None);

        app.keyboard_input(down, ElementState::Pressed, None, true, false);
        assert_eq!(
            app.menu.setup.value(Field::Units),
            units,
            "focus moved by pointer: {pointer}"
        );
        assert_eq!(app.menu.setup.options.units, None);
        if !pointer {
            capture_recovery(&app, "skirmish-after-focus-change");
        }

        app.keyboard_input(down, ElementState::Released, None, false, false);
        key(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.menu.setup.value(Field::Units), units - 1);
        assert_eq!(app.menu.setup.options.units, Some((units - 1) as u16));
        assert_eq!(app.menu.setup.value(Field::Credits), credits - 2 * step);
        assert!(app.load_job.is_none() && app.pending.is_empty());
        if !pointer {
            capture_recovery(&app, "skirmish-after-fresh-press");
        }

        let tab = PhysicalKey::Code(KeyCode::Tab);
        app.keyboard_input(tab, ElementState::Pressed, None, false, false);
        assert_eq!(app.menu.setup.focus, Some(Field::Name(0)));
        app.keyboard_input(tab, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.setup.focus, Some(Field::Country(0)));
    }
}

fn capture(app: &App, name: &str) {
    if !app.menu.front || app.frame_size != (640, 480) {
        return;
    }
    let Some(dir) = std::env::var_os("OPENYR_KEYBOARD_TRACKING_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = app.frame_size;
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    std::fs::write(
        dir.join(format!("{name}.png")),
        yr_render::png::encode_rgba(w, h, &frame),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&serde_json::json!({
            "pressed": format!("{:?}",app.menu.pressed), "focus":app.menu.focus,
            "page": format!("{:?}",app.menu.page), "session_present":app.session.is_some(),
            "retail_art":false,"file_preserved":app.menu.slots[0].path.is_file(),
        }))
        .unwrap(),
    )
    .unwrap();
}
