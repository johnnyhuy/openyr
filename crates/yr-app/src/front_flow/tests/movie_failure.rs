use super::*;
use crate::menu_flow::{LoadJob, LoadProgress, Prepared};
use yr_app::menu::{Effect, Intent, LoadStage, LoadStatus};

fn broken_movie() -> yr_app::movie::Movie {
    // Bounded synthetic BIKi container with a deliberately invalid video packet.
    let mut bytes = b"BIKi".to_vec();
    for value in [48u32, 1, 4, 1, 8, 8, 15, 1, 0, 0, 53, 56] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([0; 4]);
    yr_app::movie::Movie::new(bytes).unwrap()
}

fn poll_failure(app: &mut App) {
    app.movie = Some(broken_movie());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(app.menu.page, Page::Message { .. }) {
        app.poll_front_presentation();
        assert!(
            Instant::now() < deadline,
            "movie worker did not report failure"
        );
        std::thread::yield_now();
    }
}

fn poll_movie_failure_after_message(app: &mut App, previous: &str) {
    app.movie = Some(broken_movie());
    let deadline = Instant::now() + Duration::from_secs(5);
    while matches!(&app.menu.page, Page::Message { text, .. } if text == previous) {
        app.poll_front_presentation();
        assert!(Instant::now() < deadline, "movie error did not arrive");
        std::thread::yield_now();
    }
}

#[test]
fn startup_diagnostics_keep_a_late_movie_decode_error() {
    let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
    app.resize_window((640, 480), 1.0).unwrap();
    app.menu.front = true;
    let preferences_error = "Invalid saved world zoom";
    app.menu.message(preferences_error.into(), Page::Main);
    poll_movie_failure_after_message(&mut app, preferences_error);
    let Page::Message { text, back } = &app.menu.page else {
        panic!("startup should keep its diagnostic visible");
    };
    assert_eq!(**back, Page::Main);
    let decode_error = text
        .strip_prefix("Invalid saved world zoom\n\n")
        .expect("the decode error replaced the existing diagnostic");
    assert!(!decode_error.is_empty());
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Main);
    assert!(app.session.is_none());
}

#[test]
fn late_movie_failure_preserves_the_diagnostic_reading_position() {
    let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
    app.resize_window((640, 480), 1.0).unwrap();
    app.menu.front = true;
    let diagnostic = (1..=30)
        .map(|line| format!("Checking installed data. Detail {line:02}."))
        .collect::<Vec<_>>()
        .join("\n");
    app.menu.message(diagnostic.clone(), Page::Controls);
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    key(&mut app, KeyCode::End);
    let first = app.menu.message_scroll;
    assert!(first > 0);
    capture(&app, "reading-01-before", "56-byte authored BIKi");

    poll_movie_failure_after_message(&mut app, &diagnostic);
    let Page::Message { text, back } = &app.menu.page else {
        panic!("movie error should leave the diagnostic open");
    };
    assert_eq!(**back, Page::Controls);
    let suffix = text.strip_prefix(&diagnostic).unwrap();
    assert!(suffix
        .strip_prefix("\n\n")
        .is_some_and(|error| !error.is_empty()));
    capture(&app, "reading-02-appended", "56-byte authored BIKi");
    assert_eq!(app.menu.message_scroll, first);

    key(&mut app, KeyCode::End);
    assert!(app.menu.message_scroll > first);
    capture(&app, "reading-03-end", "56-byte authored BIKi");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::Controls);
    assert_eq!(app.menu.message_scroll, 0);

    app.menu.message(diagnostic, Page::Controls);
    key(&mut app, KeyCode::End);
    assert_eq!(app.menu.message_scroll, first);
    app.menu
        .message("Another diagnostic".into(), Page::Controls);
    assert_eq!(app.menu.message_scroll, 0);
}

#[test]
fn late_movie_failure_preserves_diagnostic_return_input() {
    let size = (640, 480);
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let diagnostic = "Could not read the selected game data";
    for (keyboard, release_outside) in [(true, false), (false, false), (false, true)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.menu.message(diagnostic.into(), Page::Controls);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let (x, y, _, _) = layout.button(0, Button::Back);
        let inside = (
            layout.origin.0 + f64::from(x + 12) * layout.scale,
            layout.origin.1 + f64::from(y + 12) * layout.scale,
        );
        if keyboard {
            key(&mut app, KeyCode::Tab);
            capture(&app, "return-focus-before", "56-byte authored BIKi");
        } else {
            app.pointer_moved(inside);
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
        }
        let pressed = (!keyboard).then_some(Button::Back);
        assert_eq!(app.menu.pressed, pressed);
        assert_eq!(app.menu.keyboard_focus, keyboard);

        poll_movie_failure_after_message(&mut app, diagnostic);
        let Page::Message { text, back } = &app.menu.page else {
            panic!("the combined diagnostic should stay open");
        };
        assert_eq!(**back, Page::Controls);
        assert!(text.starts_with(&format!("{diagnostic}\n\n")));
        if keyboard {
            capture(&app, "return-focus-appended", "56-byte authored BIKi");
        }
        assert_eq!(app.menu.keyboard_focus, keyboard);
        assert_eq!(app.menu.pressed, pressed);
        if keyboard {
            key(&mut app, KeyCode::Enter);
        } else {
            if release_outside {
                app.pointer_moved((20.0, 20.0));
            }
            app.pointer_button(ElementState::Released, MouseButton::Left);
            if release_outside {
                assert!(matches!(app.menu.page, Page::Message { .. }));
                assert!(app.menu.pressed.is_none());
                app.pointer_moved(inside);
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                app.pointer_button(ElementState::Released, MouseButton::Left);
            }
        }
        assert_eq!(app.menu.page, Page::Controls);
        assert!(!app.menu.keyboard_focus && app.menu.pressed.is_none());
        assert!(app.session.is_none() && app.pending.is_empty());
    }
}

#[test]
fn late_movie_failure_preserves_saved_match_diagnostic_and_return() {
    let scratch = crate::menu_flow::Scratch::new();
    let invalid_save = b"invalid save";
    for index in 0..12 {
        std::fs::write(
            scratch.0.join(format!("Slot {index:02}.oyrsave")),
            invalid_save,
        )
        .unwrap();
    }
    let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
    app.resize_window((640, 480), 1.0).unwrap();
    app.menu.front = true;
    app.save_path = scratch.0.join("quicksave.oyrsave");
    let key = |app: &mut App, code| {
        let physical = PhysicalKey::Code(code);
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(physical, state, None, false, false);
        }
    };
    let last = scratch.0.join("Slot 11.oyrsave");
    app.open_menu(Page::Load);
    key(&mut app, KeyCode::End);
    assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Load(last.clone())));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::Loading);
    wait(&mut app);
    let Page::Message { text, back } = &app.menu.page else {
        panic!("the invalid save should show a diagnostic");
    };
    assert_eq!(**back, Page::Load);
    let load_error = text.clone();

    poll_movie_failure_after_message(&mut app, &load_error);
    let Page::Message { text, back } = &app.menu.page else {
        panic!("movie failure should keep the diagnostic visible");
    };
    assert_eq!(**back, Page::Load);
    let (original, movie_error) = text.split_once("\n\n").expect("both diagnostics");
    assert_eq!(original, load_error);
    assert!(!movie_error.is_empty());
    capture(
        &app,
        "saved-match-and-movie-errors",
        "56-byte authored BIKi",
    );
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
    assert_eq!(app.menu.slots[11].path, last);
    assert_eq!(std::fs::read(last).unwrap(), invalid_save);
    assert!(app.session.is_none() && app.load_job.is_none());
    capture(&app, "saved-match-return", "56-byte authored BIKi");
}

fn preview() -> yr_app::frontend::Preview {
    yr_app::frontend::Preview {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
        authored: true,
        setup: Default::default(),
        starts: [None; 8],
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 1, 1),
        local_rect: (0, 0, 1, 1),
        generated_start_pixels: [None; 8],
    }
}

#[test]
fn late_movie_failure_returns_to_prepared_skirmish() {
    use yr_app::menu::setup::Field;

    let mut failures = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for keyboard in [false, true] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.front_preview = Some(preview());
            app.start_front_preview();
            assert_eq!(app.menu.page, Page::Skirmish);
            let credits = app.menu.setup.value(Field::Credits);
            let country = app.menu.setup.value(Field::Country(0));
            app.menu.setup.adjust(Field::Credits, -1);
            app.menu.setup.adjust(Field::Country(0), 1);
            assert_ne!(app.menu.setup.value(Field::Credits), credits);
            assert_ne!(app.menu.setup.value(Field::Country(0)), country);
            let options = app.menu.setup.options;
            let config = app.menu.setup.config.clone();
            let pixels = app.front_preview.as_ref().unwrap().rgba.clone();
            let record = size == (640, 480) && keyboard;
            if record {
                capture(
                    &app,
                    "skirmish-before-decode-error",
                    "56-byte authored BIKi",
                );
            }

            poll_failure(&mut app);
            let Page::Message { text, back } = &app.menu.page else {
                panic!("movie failure should show a diagnostic");
            };
            assert!(!text.is_empty());
            let destination = back.as_ref().clone();
            if record {
                capture(&app, "skirmish-decode-error", "56-byte authored BIKi");
            }
            if keyboard {
                app.keyboard_input(
                    PhysicalKey::Code(KeyCode::Enter),
                    ElementState::Pressed,
                    None,
                    false,
                    false,
                );
            } else {
                let layout = Layout::for_state(&app.menu, size.0, size.1);
                let (x, y, _, _) = layout.button(0, Button::Back);
                app.pointer_moved((
                    layout.origin.0 + f64::from(x + 12) * layout.scale,
                    layout.origin.1 + f64::from(y + 12) * layout.scale,
                ));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                assert_eq!(app.menu.pressed, Some(Button::Back));
                app.pointer_button(ElementState::Released, MouseButton::Left);
            }
            if record {
                capture(&app, "skirmish-after-return", "56-byte authored BIKi");
                println!(
                    "Movie recovery destination: {destination:?}. Return reached {:?}.",
                    app.menu.page
                );
            }
            if destination != Page::Skirmish || app.menu.page != Page::Skirmish {
                failures.push((size, keyboard, destination, app.menu.page.clone()));
            }
            assert_eq!(app.menu.setup.options, options);
            assert_eq!(app.menu.setup.config, config);
            assert_eq!(app.front_preview.as_ref().unwrap().rgba, pixels);
            assert!(app.load_job.is_none() && app.session.is_none());
        }
    }
    assert!(
        failures.is_empty(),
        "Skirmish recovery lost its route {failures:?}"
    );
}

#[test]
fn late_movie_failure_returns_to_selected_battle_map() {
    use yr_app::menu::maps::MapChoice;

    let install = crate::menu_flow::Scratch::new();
    std::fs::write(install.0.join("MAP20.MAP"), BATTLE_PREVIEW_MAP).unwrap();
    let mut failed = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let mut app = new_app(install.0.to_str().unwrap().into(), "CURRENT.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.front_preview = Some(preview());
        app.menu.maps.entries = (0..24)
            .map(|index| MapChoice {
                asset: format!("MAP{index:02}.MAP"),
                title: format!("Authored map {index:02}"),
            })
            .collect();
        app.prepare_map_chooser();
        app.open_menu(Page::ChooseMap);
        assert!(app.menu.maps.select(20));
        app.poll_map_chooser();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.chooser_job.is_some() {
            app.poll_map_chooser();
            assert!(Instant::now() < deadline, "chooser preview did not finish");
            std::thread::yield_now();
        }
        assert_eq!(app.menu.maps.ready, Some(20));
        assert_eq!(app.menu.maps.top, 3);
        let pixels = app.chooser_preview.as_ref().unwrap().rgba.clone();
        let record = size == (640, 480);
        if record {
            capture(&app, "battle-before-decode-error", "56-byte authored BIKi");
        }

        poll_failure(&mut app);
        let Page::Message { back, .. } = &app.menu.page else {
            panic!("movie failure should show a diagnostic");
        };
        let destination = back.as_ref().clone();
        if record {
            capture(&app, "battle-decode-error", "56-byte authored BIKi");
        }
        let enter = PhysicalKey::Code(KeyCode::Enter);
        app.keyboard_input(enter, ElementState::Pressed, None, false, false);
        if record {
            capture(&app, "battle-after-return", "56-byte authored BIKi");
            println!(
                "Movie recovery destination: {destination:?}. Return reached {:?}.",
                app.menu.page
            );
        }
        assert_eq!(app.menu.maps.selected, 20);
        assert_eq!(app.menu.maps.top, 3);
        assert_eq!(app.menu.maps.ready, Some(20));
        assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, pixels);
        assert_eq!(app.map_name, "CURRENT.MAP");
        assert!(app.load_job.is_none() && app.session.is_none());
        if destination != Page::ChooseMap || app.menu.page != Page::ChooseMap {
            failed.push((size, destination, app.menu.page.clone()));
            continue;
        }

        app.keyboard_input(enter, ElementState::Pressed, None, true, false);
        assert_eq!(app.menu.page, Page::ChooseMap);
        assert_eq!(app.map_name, "CURRENT.MAP");
        app.keyboard_input(enter, ElementState::Released, None, false, false);
        app.keyboard_input(enter, ElementState::Pressed, None, false, false);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.map_name, "MAP20.MAP");
        assert_eq!(app.front_preview.as_ref().unwrap().rgba, pixels);
        assert!(app.load_job.is_none() && app.session.is_none());
    }
    assert!(
        failed.is_empty(),
        "Battle recovery lost its route {failed:?}"
    );
}

#[test]
fn late_movie_failure_returns_to_selected_save_list() {
    let scratch = crate::menu_flow::Scratch::new();
    let saves = (0..12)
        .map(|index| {
            let path = scratch.0.join(format!("Slot {index:02}.oyrsave"));
            let bytes = format!("Authored slot {index:02}");
            std::fs::write(&path, bytes.as_bytes()).unwrap();
            (path, bytes)
        })
        .collect::<Vec<_>>();
    let selected = &saves[11].0;
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let mut failures = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for page in [Page::Load, Page::Delete] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.save_path = scratch.0.join("quicksave.oyrsave");
            app.open_menu(Page::Load);
            if page == Page::Delete {
                let effect = app.menu.activate(Button::Delete);
                app.apply_menu_effect(effect);
            }
            assert_eq!(app.menu.page, page);
            key(&mut app, KeyCode::End);
            assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
            assert_eq!(&app.menu.slots[11].path, selected);
            let record = size == (640, 480) && page == Page::Delete;
            if record {
                capture(
                    &app,
                    "save-list-before-decode-error",
                    "56-byte authored BIKi",
                );
            }

            poll_failure(&mut app);
            let Page::Message { back, .. } = &app.menu.page else {
                panic!("movie failure should show a diagnostic");
            };
            let destination = back.as_ref().clone();
            if record {
                capture(&app, "save-list-decode-error", "56-byte authored BIKi");
            }
            key(&mut app, KeyCode::Enter);
            if record {
                capture(&app, "save-list-after-return", "56-byte authored BIKi");
                println!(
                    "Movie error in {page:?}. Return reached {:?}.",
                    app.menu.page
                );
            }
            assert!(app.load_job.is_none() && app.session.is_none());

            if destination == page && app.menu.page == page {
                assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
                assert_eq!(&app.menu.slots[11].path, selected);
                key(&mut app, KeyCode::Enter);
                let intent = if page == Page::Load {
                    Intent::Load(selected.clone())
                } else {
                    Intent::Delete(selected.clone())
                };
                assert_eq!(app.menu.page, Page::Confirm(intent));
                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
                if page == Page::Delete {
                    key(&mut app, KeyCode::Escape);
                    assert_eq!(app.menu.page, Page::Load);
                    assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
                }
            } else {
                failures.push((size, page, destination, app.menu.page.clone()));
            }
            for (path, bytes) in &saves {
                assert_eq!(std::fs::read(path).unwrap(), bytes.as_bytes());
            }
            assert!(app.load_job.is_none() && app.session.is_none());
        }
    }
    assert!(
        failures.is_empty(),
        "saved-match recovery lost its route {failures:?}"
    );
}

#[test]
fn late_movie_failure_cancels_saved_match_confirmation() {
    let scratch = crate::menu_flow::Scratch::new();
    let saves = (0..12)
        .map(|index| {
            let path = scratch.0.join(format!("Slot {index:02}.oyrsave"));
            std::fs::write(&path, [index]).unwrap();
            (path, index)
        })
        .collect::<Vec<_>>();
    let selected = &saves[11].0;
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let mut lost_routes = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for (page, intent) in [
            (Page::Load, Intent::Load(selected.clone())),
            (Page::Delete, Intent::Delete(selected.clone())),
        ] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.save_path = scratch.0.join("quicksave.oyrsave");
            app.open_menu(Page::Load);
            if page == Page::Delete {
                let effect = app.menu.activate(Button::Delete);
                app.apply_menu_effect(effect);
            }
            key(&mut app, KeyCode::End);
            key(&mut app, KeyCode::Enter);
            let confirmation = Page::Confirm(intent);
            assert_eq!(app.menu.page, confirmation);
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, _, _) = layout.button(0, Button::Accept);
            app.pointer_moved((
                layout.origin.0 + f64::from(x + 12) * layout.scale,
                layout.origin.1 + f64::from(y + 12) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(Button::Accept));

            let record = size == (640, 480) && page == Page::Delete;
            if record {
                capture(&app, "save-confirmation-held", "56-byte authored BIKi");
            }
            poll_failure(&mut app);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert!(matches!(app.menu.page, Page::Message { .. }));
            assert!(app.menu.pressed.is_none());
            assert!(app.load_job.is_none() && app.session.is_none());
            if record {
                capture(
                    &app,
                    "save-confirmation-decode-error",
                    "56-byte authored BIKi",
                );
            }

            key(&mut app, KeyCode::Enter);
            if record {
                capture(
                    &app,
                    "save-confirmation-after-return",
                    "56-byte authored BIKi",
                );
                println!(
                    "Movie error interrupted {page:?} confirmation. Return reached {:?}.",
                    app.menu.page
                );
            }
            assert!(app.load_job.is_none() && app.session.is_none());
            if app.menu.page == page {
                assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
                assert_eq!(&app.menu.slots[11].path, selected);
                key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, confirmation);
                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
            } else {
                lost_routes.push((size, page, app.menu.page.clone()));
            }
            for (path, byte) in &saves {
                assert_eq!(std::fs::read(path).unwrap(), [*byte]);
            }
            assert!(app.load_job.is_none() && app.session.is_none());
        }
    }
    assert!(
        lost_routes.is_empty(),
        "interrupted confirmation lost its save list {lost_routes:?}"
    );
}

#[test]
fn late_movie_failure_returns_to_interrupted_front_settings() {
    use yr_app::menu::options::{AttackKey, Slider};

    let scratch = crate::menu_flow::Scratch::new();
    let prefs = scratch.0.join("interface.json");
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    let mut lost_routes = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for page in [Page::Options, Page::Keyboard, Page::Controls] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.preferences_path = Some(prefs.clone());
            app.menu.settings.attack_key = AttackKey::U;
            app.menu.settings.volume = [9, 8, 7];
            app.menu.edge_scroll = true;
            app.open_menu(page.clone());
            app.apply_menu_effect(Effect::SaveSettings);

            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let position = |x, y| {
                (
                    layout.origin.0 + f64::from(x) * layout.scale,
                    layout.origin.1 + f64::from(y) * layout.scale,
                )
            };
            let record = size == (640, 480) && page == Page::Keyboard;
            match page {
                Page::Options => {
                    app.pointer_moved(position(295, 480));
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    assert_eq!(
                        app.menu.slider_drag.map(|(slider, _)| slider),
                        Some(Slider::Sound)
                    );
                    assert_ne!(app.menu.settings.volume[1], 8);
                }
                Page::Keyboard => {
                    key(&mut app, KeyCode::Enter);
                    assert!(app.menu.awaiting_key);
                }
                Page::Controls => {
                    let (x, y, _, _) = layout.button(0, Button::Mute);
                    app.pointer_moved(position(x + 12, y + 12));
                    app.pointer_button(ElementState::Pressed, MouseButton::Left);
                    assert_eq!(app.menu.pressed, Some(Button::Mute));
                }
                _ => unreachable!(),
            }
            let settings = std::fs::read(&prefs).unwrap();
            let volume = app.menu.settings.volume;
            if record {
                capture(
                    &app,
                    "settings-hotkey-before-error",
                    "56-byte authored BIKi",
                );
            }

            poll_failure(&mut app);
            if page != Page::Keyboard {
                app.pointer_moved(position(340, 480));
                app.pointer_button(ElementState::Released, MouseButton::Left);
            }
            assert!(matches!(app.menu.page, Page::Message { .. }));
            assert!(app.menu.slider_drag.is_none() && app.menu.pressed.is_none());
            assert!(!app.menu.awaiting_key && app.menu.proposed_key.is_none());
            if record {
                capture(&app, "settings-decode-error", "56-byte authored BIKi");
            }
            key(&mut app, KeyCode::Enter);
            if record {
                capture(&app, "settings-after-return", "56-byte authored BIKi");
                println!(
                    "Movie error interrupted Keyboard capture. Return reached {:?}.",
                    app.menu.page
                );
            }
            assert_eq!(app.menu.settings.attack_key, AttackKey::U);
            assert_eq!(app.menu.settings.volume, volume);
            assert!(!app.menu.muted && app.menu.edge_scroll);
            assert_eq!(std::fs::read(&prefs).unwrap(), settings);
            assert!(app.session.is_none() && app.pending.is_empty());

            if app.menu.page != page {
                lost_routes.push((size, page, app.menu.page.clone()));
                continue;
            }
            if page == Page::Keyboard {
                key(&mut app, KeyCode::KeyG);
                assert!(app.menu.proposed_key.is_none());
                key(&mut app, KeyCode::Enter);
                assert!(app.menu.awaiting_key);
                key(&mut app, KeyCode::KeyG);
                assert_eq!(app.menu.proposed_key, Some(AttackKey::G));
                assert_eq!(app.menu.settings.attack_key, AttackKey::U);
                assert_eq!(std::fs::read(&prefs).unwrap(), settings);
            } else {
                key(&mut app, KeyCode::Escape);
                let parent = if page == Page::Options {
                    Page::Main
                } else {
                    Page::Options
                };
                assert_eq!(app.menu.page, parent);
            }
        }
    }
    assert!(
        lost_routes.is_empty(),
        "settings recovery lost its route {lost_routes:?}"
    );
}

#[test]
fn late_movie_failure_returns_to_the_exit_confirmation() {
    let mut destinations = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Main);
        let key = |app: &mut App, code, state, repeat| {
            app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
        };
        let move_to_button = |app: &mut App, index: usize| {
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (button, enabled) = app.menu.buttons()[index];
            assert!(enabled);
            let (x, y, w, h) = layout.button(index, button);
            app.pointer_moved((
                layout.origin.0 + f64::from(x + w / 2) * layout.scale,
                layout.origin.1 + f64::from(y + h / 2) * layout.scale,
            ));
        };
        key(&mut app, KeyCode::Escape, ElementState::Pressed, false);
        key(&mut app, KeyCode::Escape, ElementState::Released, false);
        assert_eq!(app.menu.page, Page::Exit);
        move_to_button(&mut app, 0);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        assert_eq!(app.menu.pressed, Some(Button::Accept));
        if size == (640, 480) {
            capture(&app, "exit-before-error", "56-byte authored BIKi");
        }

        poll_failure(&mut app);
        move_to_button(&mut app, 0);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        assert!(!app.quit_requested && app.menu.pressed.is_none());
        if size == (640, 480) {
            capture(&app, "exit-decode-error", "56-byte authored BIKi");
        }

        key(&mut app, KeyCode::Enter, ElementState::Pressed, false);
        key(&mut app, KeyCode::Enter, ElementState::Pressed, true);
        assert!(!app.quit_requested);
        key(&mut app, KeyCode::Enter, ElementState::Released, false);
        println!("{}x{}: Return reached {:?}", size.0, size.1, app.menu.page);
        if size == (640, 480) {
            capture(&app, "exit-after-return", "56-byte authored BIKi");
        }
        destinations.push(app.menu.page.clone());
        if app.menu.page != Page::Exit {
            continue;
        }
        move_to_button(&mut app, 0);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(!app.quit_requested);

        key(&mut app, KeyCode::Escape, ElementState::Pressed, false);
        key(&mut app, KeyCode::Escape, ElementState::Released, false);
        assert_eq!(app.menu.page, Page::Main);
        assert!(!app.quit_requested);
        key(&mut app, KeyCode::Escape, ElementState::Pressed, false);
        key(&mut app, KeyCode::Escape, ElementState::Released, false);
        move_to_button(&mut app, 0);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert!(app.quit_requested);
        assert!(app.session.is_none() && app.load_job.is_none());
    }
    assert_eq!(destinations, [Page::Exit, Page::Exit, Page::Exit]);
}

#[test]
fn late_movie_failure_returns_to_single_player() {
    let scratch = crate::menu_flow::Scratch::new();
    let save = scratch.0.join("Authored match.oyrsave");
    std::fs::write(&save, b"unused save").unwrap();
    let mut lost_routes = Vec::new();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let point = |app: &App, button| {
            let index = app
                .menu
                .buttons()
                .iter()
                .position(|&(item, enabled)| item == button && enabled)
                .unwrap();
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, _, _) = layout.button(index, button);
            (
                layout.origin.0 + f64::from(x + 12) * layout.scale,
                layout.origin.1 + f64::from(y + 12) * layout.scale,
            )
        };
        let click = |app: &mut App, button| {
            app.pointer_moved(point(app, button));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        };
        for keyboard_return in [true, false] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.save_path = scratch.0.join("quicksave.oyrsave");
            app.open_menu(Page::Main);
            click(&mut app, Button::SinglePlayer);
            assert_eq!(app.menu.page, Page::SinglePlayer);
            app.pointer_moved(point(&app, Button::Skirmish));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(Button::Skirmish));

            let record = size == (640, 480) && keyboard_return;
            if record {
                capture(&app, "solo-before-movie-error", "56-byte authored BIKi");
            }
            poll_failure(&mut app);
            app.pointer_moved(point(&app, Button::Back));
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert!(matches!(app.menu.page, Page::Message { .. }));
            assert!(app.menu.pressed.is_none() && app.load_job.is_none());
            if record {
                capture(&app, "solo-movie-error", "56-byte authored BIKi");
            }
            if keyboard_return {
                for state in [ElementState::Pressed, ElementState::Released] {
                    app.keyboard_input(
                        PhysicalKey::Code(KeyCode::Enter),
                        state,
                        None,
                        false,
                        false,
                    );
                }
            } else {
                click(&mut app, Button::Back);
            }
            if record {
                capture(&app, "solo-after-return", "56-byte authored BIKi");
                println!(
                    "Movie error interrupted Single Player. Return reached {:?}.",
                    app.menu.page
                );
            }
            assert!(app.load_job.is_none() && app.session.is_none());
            if app.menu.page != Page::SinglePlayer {
                lost_routes.push((size, keyboard_return, app.menu.page.clone()));
                continue;
            }
            click(&mut app, Button::Load);
            assert_eq!(app.menu.page, Page::Load);
            assert_eq!(app.menu.slots.len(), 1);
            assert_eq!(app.menu.slots[0].path, save);
            assert_eq!(std::fs::read(&save).unwrap(), b"unused save");
            assert!(app.load_job.is_none() && app.session.is_none());
        }
    }
    assert!(
        lost_routes.is_empty(),
        "Single Player lost its return route {lost_routes:?}"
    );
}

#[test]
fn oversized_menu_movie_recovers_before_playback() {
    let install = crate::menu_flow::Scratch::new();
    let file = std::fs::File::create(install.0.join("RA2TS_L.BIK")).unwrap();
    file.set_len(16 * 1024 * 1024 + 1).unwrap();
    drop(file);

    let mut app = new_app(install.0.to_str().unwrap().into(), "FIXTURE.MAP".into(), 1);
    app.frame_size = (640, 480);
    app.enter_front();
    assert_eq!(
        app.menu.page,
        Page::Message {
            text: "Menu movie exceeds 16 MiB".into(),
            back: Box::new(Page::Main),
        }
    );
    assert!(app.movie.is_none() && app.session.is_none());
    capture(
        &app,
        "oversized-movie-recovery",
        "authored 16 MiB plus one byte",
    );
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.page, Page::Main);
    println!("The front menu rejected 16 MiB plus one byte, kept playback stopped, and returned to Main on Enter.");
}

#[test]
fn movie_failure_recovery_ignores_late_load_results_and_progress() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for success in [true, false] {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.frame_size = size;
            app.menu.front = true;
            let (job, sender, progress) = LoadJob::channel(Page::SinglePlayer);
            app.load_job = Some(job);
            app.open_menu(Page::Loading);
            app.menu.loading.name = "Synthetic map".into();
            if size == (640, 480) && success {
                capture(&app, "00-loading", "56-byte synthetic malformed BIKi");
            }
            poll_failure(&mut app);
            let message = app.menu.page.clone();
            assert!(matches!(message, Page::Message { ref back, .. } if **back == Page::Main));
            if size == (640, 480) && success {
                capture(&app, "01-movie-error", "56-byte synthetic malformed BIKi");
            }
            progress
                .send(LoadProgress::Status(LoadStatus {
                    name: "obsolete worker".into(),
                    stage: LoadStage::Artwork,
                    ..Default::default()
                }))
                .unwrap();
            progress
                .send(LoadProgress::Preview(Box::new(preview())))
                .unwrap();
            sender
                .send(if success {
                    Ok(Prepared::Preview(preview()))
                } else {
                    Err("obsolete load error".into())
                })
                .unwrap();
            app.poll_menu_load();
            assert_eq!(
                app.menu.page, message,
                "late load result must not replace movie recovery"
            );
            assert!(
                app.load_job.is_none()
                    && app.loading_preview.is_none()
                    && app.front_preview.is_none()
            );
            assert_eq!(app.menu.loading.name, "Synthetic map");
            assert!(app.session.is_none());
            if size == (640, 480) && success {
                capture(
                    &app,
                    "02-late-result-ignored",
                    "56-byte synthetic malformed BIKi",
                );
            }
            app.menu_key_code(KeyCode::Enter, None, false);
            assert_eq!(app.menu.page, Page::Main);
            if size == (640, 480) && success {
                capture(&app, "03-main-recovery", "56-byte synthetic malformed BIKi");
            }
        }
    }
}

#[test]
fn movie_failure_recovery_drops_queued_retry_and_clears_input() {
    let mut app = new_app("missing-install".into(), "EB1.MMX".into(), 1);
    app.menu.front = true;
    let (job, sender, _) = LoadJob::channel(Page::SinglePlayer);
    app.load_job = Some(job);
    app.open_menu(Page::Loading);
    app.apply_menu_effect(Effect::CancelLoad);
    app.start_front_preview();
    assert_eq!(app.menu.loading.stage, LoadStage::Waiting);
    app.left_down = Some((10.0, 20.0));
    app.right_down = Some((10.0, 20.0));
    app.right_panning = true;
    app.radar_drag = true;
    app.keys.insert(KeyCode::ArrowRight);
    app.shift = true;
    app.control = true;
    app.super_key = true;
    poll_failure(&mut app);
    let message = app.menu.page.clone();
    sender.send(Err("old worker stopped".into())).unwrap();
    app.poll_menu_load();
    assert!(
        app.load_job.is_none(),
        "queued retry cannot restart behind recovery dialog"
    );
    assert_eq!(app.menu.page, message);
    assert!(app.left_down.is_none() && app.right_down.is_none());
    assert!(!app.right_panning && !app.radar_drag);
    assert!(app.keys.is_empty() && !app.shift && !app.control);
    assert!(
        app.super_key,
        "menu recovery retains the held desktop modifier"
    );
    app.pointer_moved((100.0, 120.0));
    app.pointer_button(ElementState::Released, MouseButton::Left);
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert_eq!(app.menu.page, message);
}

fn capture(app: &App, name: &str, movie_input: &str) {
    let Some(dir) = std::env::var_os("OPENYR_MOVIE_RECOVERY_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut frame = vec![0; 640 * 480 * 4];
    app.compose(&mut frame, 640, 480);
    std::fs::write(
        dir.join(format!("{name}.png")),
        yr_render::png::encode_rgba(640, 480, &frame),
    )
    .unwrap();
    std::fs::write(dir.join(format!("{name}.json")), serde_json::to_vec_pretty(&serde_json::json!({
        "page": format!("{:?}", app.menu.page), "load_job_present": app.load_job.is_some(),
        "load_cancelled": app.load_job.as_ref().map(|j| j.cancelled),
        "load_name": app.menu.loading.name, "front_preview_present": app.front_preview.is_some(),
        "loading_preview_present": app.loading_preview.is_some(), "session_present": app.session.is_some(),
        "retail_art": false, "movie_input": movie_input,
    })).unwrap()).unwrap();
}
