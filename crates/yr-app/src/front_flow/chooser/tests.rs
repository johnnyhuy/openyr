use super::*;
use crate::menu_flow::Scratch;
use yr_app::frontend::Preview;
use yr_app::menu::{maps::MapChoice, Button};

const MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n        [IsoMapPack5]\n1=EwAPACABAAEAAAAAAAAAAAAAAAARAAA=\n        [Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n";

fn finish_preview(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.chooser_job.is_some() {
        app.poll_map_chooser();
        assert!(Instant::now() < deadline, "chooser worker did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn capture(app: &App, variable: &str, name: &str) {
    let Some(dir) = std::env::var_os(variable) else {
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
}

#[test]
fn obsolete_chooser_worker_releases_slot_without_publishing_after_return() {
    let root = Scratch::new();
    let directory = root.0.to_str().unwrap();
    std::fs::write(root.0.join("FIRST.MAP"), MAP).unwrap();
    let expected = [10, 20, 30, 255].repeat(4);

    for reopen in [false, true] {
        let mut app = new_app(directory.into(), "FIRST.MAP".into(), 1);
        app.menu.front = true;
        app.menu.maps.entries = ["FIRST", "SECOND"]
            .into_iter()
            .map(|title| MapChoice {
                asset: format!("{title}.MAP"),
                title: title.into(),
            })
            .collect();
        app.prepare_map_chooser();
        app.open_menu(Page::ChooseMap);

        let (send, receiver) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        app.chooser_job = Some(Job {
            index: 0,
            epoch: app.chooser_epoch,
            asset: "FIRST.MAP".into(),
            stop: stop.clone(),
            receiver,
        });

        if reopen {
            app.menu_key_code(KeyCode::Escape, None, false);
            assert_eq!(app.menu.page, Page::SinglePlayer);
            app.open_map_chooser();
        } else {
            app.menu_key_code(KeyCode::ArrowDown, None, false);
            assert_eq!(app.menu.maps.selected, 1);
            app.menu_key_code(KeyCode::ArrowUp, None, false);
        }
        assert_eq!(app.menu.page, Page::ChooseMap);
        assert_eq!(app.menu.maps.selected, 0);
        assert!(stop.load(Ordering::Relaxed));
        assert!(Arc::ptr_eq(&app.chooser_job.as_ref().unwrap().stop, &stop));
        assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::ChooseMap);

        let late = if reopen {
            Err("obsolete renderer error".into())
        } else {
            Ok(Preview {
                width: 2,
                height: 2,
                rgba: [255, 20, 10, 255].repeat(4),
                authored: false,
                setup: Default::default(),
                starts: [None; 8],
                free_for_all_starts: [false; 8],
                map_rect: (0, 0, 2, 2),
                local_rect: (0, 0, 2, 2),
                generated_start_pixels: [None; 8],
            })
        };
        send.send(late).ok().unwrap();
        app.poll_map_chooser();
        let replacement = app.chooser_job.as_ref().unwrap();
        assert_ne!(Arc::as_ptr(&replacement.stop), Arc::as_ptr(&stop));
        assert!(!replacement.stop.load(Ordering::Relaxed));
        assert!(app.chooser_preview.is_none() && app.menu.maps.error.is_none());
        assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));

        let deadline = Instant::now() + Duration::from_secs(5);
        while app.chooser_job.is_some() {
            app.poll_map_chooser();
            assert!(
                Instant::now() < deadline,
                "replacement preview did not settle"
            );
            std::thread::yield_now();
        }
        assert!(app.menu.maps.error.is_none());
        assert_eq!(app.menu.maps.ready, Some(0));
        assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, expected);
        assert!(app.menu.buttons().contains(&(Button::UseMap, true)));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.front_preview.as_ref().unwrap().rgba, expected);
        assert_eq!(app.map_name, "FIRST.MAP");
        let case = if reopen {
            "close/reopen and late error"
        } else {
            "A/B/A and late success"
        };
        println!("{case}. Cancelled worker retained its slot until completion. The fresh preview alone enabled Use Map.");
    }
}

#[test]
fn chooser_draws_both_preview_failure_reasons() {
    let root = Scratch::new();
    let broken = MAP
        .replace("TEMPERATE", "UNKNOWN")
        .replace("EAAMAB0KFB4KFB4KFB4KFB4RAAA=", "invalid!");
    std::fs::write(root.0.join("BROKEN.MAP"), broken).unwrap();
    let mut app = new_app(root.0.to_str().unwrap().into(), "CURRENT.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    app.menu.maps.entries.push(MapChoice {
        asset: "BROKEN.MAP".into(),
        title: "Broken map".into(),
    });
    app.open_map_chooser();
    finish_preview(&mut app);
    let error = app.menu.maps.error.as_deref().unwrap();
    assert!(error.contains("unknown theater UNKNOWN"));
    assert!(error.contains("Invalid map thumbnail"));
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    assert_eq!(app.map_name, "CURRENT.MAP");
    capture(&app, "OPENYR_CHOOSER_ERROR_PROOF", "preview-failure");

    let mut frame = vec![0; 800 * 600 * 4];
    app.compose(&mut frame, 800, 600);
    let has_text_at = |y: usize| {
        let start = (y * 800 + 116) * 4;
        frame[start..start + 419 * 4]
            .as_chunks::<4>()
            .0
            .contains(&[248, 252, 0, 255])
    };
    assert!((492..500).any(has_text_at), "missing terrain diagnostic");
    assert!(
        (516..568).any(has_text_at),
        "the thumbnail diagnostic was clipped after the first line"
    );
    println!("{error}");
}

#[test]
fn chooser_enter_retries_failed_preview_before_committing_the_map() {
    let root = Scratch::new();
    let path = root.0.join("RETRY.MAP");
    let mut app = new_app(root.0.to_str().unwrap().into(), "CURRENT.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    app.menu.maps.entries.push(MapChoice {
        asset: "RETRY.MAP".into(),
        title: "Retry map".into(),
    });
    let key = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };

    app.open_map_chooser();
    finish_preview(&mut app);
    let error = app.menu.maps.error.clone().expect("missing-map diagnostic");
    assert!(error.contains("RETRY.MAP"));
    assert!(app.chooser_preview.is_none() && app.menu.maps.ready.is_none());
    std::fs::write(path, MAP).unwrap();
    for code in [
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
    ] {
        for repeat in [false, true] {
            key(&mut app, code, ElementState::Pressed, repeat);
            assert_eq!(
                app.menu.maps.error.as_deref(),
                Some(error.as_str()),
                "{code:?} should keep the diagnostic when the selection stays put"
            );
            assert!(app.chooser_job.is_none());
        }
        key(&mut app, code, ElementState::Released, false);
    }
    capture(&app, "OPENYR_CHOOSER_RETRY_PROOF", "preview-error");

    let keypad = KeyCode::NumpadEnter;
    key(&mut app, keypad, ElementState::Pressed, false);
    assert!(
        app.chooser_job.is_some(),
        "the selected preview should retry"
    );
    assert!(app.menu.maps.error.is_none());
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert_eq!(app.map_name, "CURRENT.MAP");
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(0));
    assert_eq!(
        app.chooser_preview.as_ref().unwrap().rgba,
        [10, 20, 30, 255].repeat(4)
    );
    key(&mut app, keypad, ElementState::Pressed, true);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert_eq!(app.map_name, "CURRENT.MAP");
    capture(&app, "OPENYR_CHOOSER_RETRY_PROOF", "preview-ready");

    key(&mut app, keypad, ElementState::Released, false);
    key(&mut app, KeyCode::Enter, ElementState::Pressed, false);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "RETRY.MAP");
    assert!(app.front_preview.is_some() && app.session.is_none());
    println!("Keypad Enter retried the repaired preview. A held repeat kept the current map. Fresh Enter accepted the ready preview.");
}

#[test]
fn chooser_thumb_drag_stops_held_navigation() {
    let root = Scratch::new();
    let mut app = new_app(root.0.to_str().unwrap().into(), "MAP0.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    for index in 0..40 {
        let asset = format!("MAP{index}.MAP");
        if index < 3 {
            std::fs::write(root.0.join(&asset), MAP).unwrap();
        }
        app.menu.maps.entries.push(MapChoice {
            asset,
            title: format!("Map {index}"),
        });
    }
    app.open_map_chooser();
    finish_preview(&mut app);

    let down = PhysicalKey::Code(KeyCode::ArrowDown);
    app.keyboard_input(down, ElementState::Pressed, None, false, false);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(1));
    let preview = app.chooser_preview.as_ref().unwrap().rgba.clone();
    let grab_y = f64::from(app.menu.maps.thumb().0) + 10.5;
    app.pointer_moved((525.5, grab_y));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.menu.maps.drag.is_some());

    app.keyboard_input(down, ElementState::Pressed, None, true, false);
    capture(&app, "OPENYR_CHOOSER_DRAG_PROOF", "chooser-held-repeat");
    assert_eq!(app.menu.maps.selected, 1);
    assert!(app.menu.maps.drag.is_some() && app.chooser_job.is_none());
    app.pointer_moved((525.5, grab_y + 75.0));
    assert!(app.menu.maps.top > 0);
    assert_eq!(app.menu.maps.ready, Some(1));
    assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, preview);
    capture(&app, "OPENYR_CHOOSER_DRAG_PROOF", "chooser-thumb-moved");

    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert!(app.menu.maps.drag.is_none());
    app.keyboard_input(down, ElementState::Pressed, None, true, false);
    assert_eq!(app.menu.maps.selected, 1);
    app.keyboard_input(down, ElementState::Released, None, false, false);
    app.keyboard_input(down, ElementState::Pressed, None, false, false);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(2));
    assert_eq!(app.map_name, "MAP0.MAP");
    assert!(app.session.is_none());
}

#[test]
fn list_wheel_stops_held_navigation() {
    let root = Scratch::new();
    let mut maps = Vec::new();
    for index in 0..40 {
        let asset = format!("MAP{index}.MAP");
        if index < 4 {
            std::fs::write(root.0.join(&asset), MAP).unwrap();
        }
        maps.push(MapChoice {
            asset,
            title: format!("Map {index:02}"),
        });
        std::fs::write(root.0.join(format!("Match {index:02}.oyrsave")), [index]).unwrap();
    }
    let down = PhysicalKey::Code(KeyCode::ArrowDown);
    let press = ElementState::Pressed;
    let release = ElementState::Released;
    let half_row = MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, -25.0));
    for (front, page) in [
        (true, Page::ChooseMap),
        (true, Page::Load),
        (true, Page::Delete),
        (false, Page::Load),
        (false, Page::Delete),
    ] {
        let battle = page == Page::ChooseMap;
        let position = |app: &App| {
            if battle {
                (app.menu.maps.top, Some(app.menu.maps.selected))
            } else {
                (app.menu.scroll, app.menu.selected)
            }
        };
        for (wheel, top, remainder) in [
            (MouseScrollDelta::LineDelta(0.0, -12.0), 12, 0.0),
            (half_row, 0, 0.5),
        ] {
            let mut app = new_app(root.0.to_str().unwrap().into(), "MAP0.MAP".into(), 1);
            app.resize_window((800, 600), 1.0).unwrap();
            app.save_path = root.0.join("quicksave.oyrsave");
            app.menu.front = front;
            if battle {
                app.menu.maps.entries = maps.clone();
                app.open_map_chooser();
            } else {
                app.open_menu(page.clone());
                app.menu.select_slot(0);
            }
            app.pointer_moved((400.5, 300.5));
            app.keyboard_input(down, press, None, false, false);
            assert_eq!(position(&app), (0, Some(1)));

            app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, 1.0));
            app.keyboard_input(down, press, None, true, false);
            assert_eq!(position(&app), (0, Some(2)), "outward wheel at top");
            finish_preview(&mut app);
            app.pointer_wheel(wheel);
            assert_eq!(position(&app), (top, Some(2)));
            app.keyboard_input(down, press, None, true, false);
            if battle && top == 12 {
                capture(&app, "OPENYR_WHEEL_NAVIGATION_PROOF", "wheel-held-repeat");
            }
            assert_eq!(position(&app), (top, Some(2)));
            assert_eq!(app.menu.wheel_remainder, remainder);
            if battle {
                assert_eq!(app.menu.maps.ready, Some(2));
                assert!(app.chooser_job.is_none());
            }
            if remainder != 0.0 {
                app.pointer_wheel(half_row);
                assert_eq!(position(&app), (1, Some(2)));
                assert_eq!(app.menu.wheel_remainder, 0.0);
            }

            app.keyboard_input(down, release, None, false, false);
            app.keyboard_input(down, press, None, false, false);
            finish_preview(&mut app);
            assert_eq!(position(&app).1, Some(3));
            if battle && top == 12 {
                assert_eq!(app.menu.maps.ready, Some(3));
                capture(
                    &app,
                    "OPENYR_WHEEL_NAVIGATION_PROOF",
                    "wheel-fresh-navigation",
                );
            }
            assert!(app.session.is_none() && app.pending.is_empty());
        }
    }
}

#[test]
fn chooser_scrollbar_click_stops_held_navigation() {
    let root = Scratch::new();
    let mut app = new_app(root.0.to_str().unwrap().into(), "MAP21.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    for index in 0..60 {
        let asset = format!("MAP{index}.MAP");
        if (21..=23).contains(&index) {
            std::fs::write(root.0.join(&asset), MAP).unwrap();
        }
        app.menu.maps.entries.push(MapChoice {
            asset,
            title: format!("Map {index:02}"),
        });
    }
    let down = PhysicalKey::Code(KeyCode::ArrowDown);
    let press = ElementState::Pressed;
    let release = ElementState::Released;
    for (y, top) in [(430.5, 39), (460.5, 22), (135.5, 20), (155.5, 3)] {
        app.open_map_chooser();
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(21));
        app.keyboard_input(down, press, None, false, false);
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(22));
        assert_eq!(app.menu.maps.top, 21);
        let preview = app.chooser_preview.as_ref().unwrap().rgba.clone();

        app.pointer_moved((525.5, y));
        app.pointer_button(press, MouseButton::Left);
        assert_eq!(app.menu.maps.top, top);
        assert!(app.menu.maps.drag.is_none());
        app.keyboard_input(down, press, None, true, false);
        if top == 39 {
            capture(
                &app,
                "OPENYR_SCROLLBAR_CLICK_PROOF",
                "scrollbar-held-repeat",
            );
        }
        assert_eq!((app.menu.maps.top, app.menu.maps.selected), (top, 22));
        assert_eq!(app.menu.maps.ready, Some(22));
        assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, preview);
        assert!(app.chooser_job.is_none());
        app.pointer_button(release, MouseButton::Left);
        app.keyboard_input(down, press, None, true, false);
        assert_eq!((app.menu.maps.top, app.menu.maps.selected), (top, 22));

        app.keyboard_input(down, release, None, false, false);
        app.keyboard_input(down, press, None, false, false);
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(23));
        app.keyboard_input(down, release, None, false, false);
        if top == 39 {
            capture(
                &app,
                "OPENYR_SCROLLBAR_CLICK_PROOF",
                "scrollbar-fresh-navigation",
            );
        }
    }
    assert_eq!(app.map_name, "MAP21.MAP");
    assert!(app.session.is_none());
}

#[test]
fn chooser_row_click_stops_held_navigation() {
    let root = Scratch::new();
    let mut app = new_app(root.0.to_str().unwrap().into(), "MAP0.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    for (index, title) in ["Birch", "Cedar", "Oak", "Pine"].into_iter().enumerate() {
        let asset = format!("MAP{index}.MAP");
        std::fs::write(root.0.join(&asset), MAP).unwrap();
        app.menu.maps.entries.push(MapChoice {
            asset,
            title: title.into(),
        });
    }

    let down = PhysicalKey::Code(KeyCode::ArrowDown);
    let press = ElementState::Pressed;
    let release = ElementState::Released;
    for (clicked, y) in [(1, 155.5), (2, 174.5)] {
        app.open_map_chooser();
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(0));
        app.keyboard_input(down, press, None, false, false);
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(1));
        app.pointer_moved((360.5, y));
        app.pointer_button(press, MouseButton::Left);
        assert_eq!(app.menu.maps.selected, clicked);
        app.keyboard_input(down, press, None, true, false);
        if clicked == 1 {
            capture(&app, "OPENYR_CHOOSER_ROW_PROOF", "clicked-map-held-repeat");
        }
        assert_eq!(app.menu.maps.selected, clicked);
        if clicked == 1 {
            assert_eq!(app.menu.maps.ready, Some(clicked));
            assert!(app.chooser_job.is_none());
        }
        app.pointer_button(release, MouseButton::Left);
        app.keyboard_input(down, press, None, true, false);
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(clicked));
        assert_eq!(app.map_name, "MAP0.MAP");

        app.keyboard_input(down, release, None, false, false);
        app.keyboard_input(down, press, None, false, false);
        finish_preview(&mut app);
        assert_eq!(app.menu.maps.ready, Some(clicked + 1));
        app.keyboard_input(down, release, None, false, false);
        if clicked == 1 {
            capture(
                &app,
                "OPENYR_CHOOSER_ROW_PROOF",
                "clicked-map-fresh-navigation",
            );
        }
    }
    app.keyboard_input(PhysicalKey::Code(KeyCode::Enter), press, None, false, false);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "MAP3.MAP");
    assert!(app.session.is_none());
}

#[test]
fn chooser_button_press_stops_held_navigation() {
    let root = Scratch::new();
    let mut app = new_app(root.0.to_str().unwrap().into(), "MAP0.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    for index in 0..3 {
        let asset = format!("MAP{index}.MAP");
        std::fs::write(root.0.join(&asset), MAP).unwrap();
        app.menu.maps.entries.push(MapChoice {
            asset,
            title: format!("Map {index}"),
        });
    }
    app.open_map_chooser();
    finish_preview(&mut app);

    let down = PhysicalKey::Code(KeyCode::ArrowDown);
    let press = ElementState::Pressed;
    let release = ElementState::Released;
    app.keyboard_input(down, press, None, false, false);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(1));
    let preview = app.chooser_preview.as_ref().unwrap().rgba.clone();
    let layout = yr_app::menu::Layout::for_state(&app.menu, 800, 600);
    let (x, y, _, _) = layout.button(0, Button::UseMap);
    app.pointer_moved((f64::from(x + 8), f64::from(y + 8)));
    app.pointer_button(press, MouseButton::Left);
    assert_eq!(app.menu.pressed, Some(Button::UseMap));

    app.keyboard_input(down, press, None, true, false);
    capture(&app, "OPENYR_CHOOSER_BUTTON_PROOF", "held-use-map-button");
    assert_eq!(app.menu.maps.selected, 1);
    assert_eq!(app.menu.maps.ready, Some(1));
    assert!(app.chooser_job.is_none());
    assert_eq!(app.menu.pressed, Some(Button::UseMap));
    app.pointer_button(release, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "MAP1.MAP");
    assert_eq!(app.front_preview.as_ref().unwrap().rgba, preview);
    capture(&app, "OPENYR_CHOOSER_BUTTON_PROOF", "held-use-map-result");

    app.keyboard_input(down, release, None, false, false);
    app.open_map_chooser();
    finish_preview(&mut app);
    app.keyboard_input(down, press, None, false, false);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(2));
    assert!(app.session.is_none());
}

#[test]
fn chooser_focus_change_stops_held_navigation() {
    let root = Scratch::new();
    let mut app = new_app(root.0.to_str().unwrap().into(), "CURRENT.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    for title in ["Birch", "Cedar", "Oak", "Pine"] {
        let asset = format!("{title}.MAP").to_ascii_uppercase();
        std::fs::write(root.0.join(&asset), MAP).unwrap();
        app.menu.maps.entries.push(MapChoice {
            asset,
            title: title.into(),
        });
    }
    let key = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };
    let tab = KeyCode::Tab;
    let down = KeyCode::ArrowDown;
    let press = ElementState::Pressed;
    let release = ElementState::Released;
    app.open_map_chooser();
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(0));
    key(&mut app, down, press, false);
    key(&mut app, down, press, true);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(2));

    key(&mut app, tab, press, false);
    key(&mut app, tab, release, false);
    assert!(!app.menu.maps.list_focus);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::UseMap);
    key(&mut app, down, press, true);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::UseMap);
    assert_eq!(app.menu.maps.ready, Some(2));
    capture(&app, "OPENYR_CHOOSER_FOCUS_PROOF", "chooser-use-map-focus");

    key(&mut app, down, release, false);
    key(&mut app, down, press, false);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
    key(&mut app, down, release, false);
    key(&mut app, down, press, false);
    assert!(app.menu.maps.list_focus);
    key(&mut app, down, press, true);
    assert_eq!(app.menu.maps.selected, 2);
    assert_eq!(app.menu.maps.ready, Some(2));
    assert!(app.chooser_job.is_none());
    assert_eq!(app.map_name, "CURRENT.MAP");

    key(&mut app, down, release, false);
    key(&mut app, down, press, false);
    key(&mut app, down, release, false);
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(3));
    capture(
        &app,
        "OPENYR_CHOOSER_FOCUS_PROOF",
        "chooser-fresh-selection",
    );
    key(&mut app, KeyCode::Enter, press, false);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "PINE.MAP");
    assert!(app.session.is_none());
}

#[test]
fn chooser_footer_follows_cancel_focus_and_enter_dispatch() {
    let root = Scratch::new();
    std::fs::write(root.0.join("READY.MAP"), MAP).unwrap();
    let mut app = new_app(root.0.to_str().unwrap().into(), "CURRENT.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    app.menu.maps.entries = vec![MapChoice {
        asset: "READY.MAP".into(),
        title: "Ready map".into(),
    }];
    app.menu
        .maps
        .entries
        .extend((1..=20).map(|index| MapChoice {
            asset: format!("SPARE{index}.MAP"),
            title: format!("Spare map {index}"),
        }));
    let scroll_arrow = |app: &mut App| {
        app.pointer_moved((525.5, 460.5));
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.maps.top, 1);
        assert_eq!(app.menu.maps.selected, 0);
        assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
        assert!(!app.menu.keyboard_focus && !app.menu.maps.list_focus);
    };
    let key = |app: &mut App, code| {
        let physical = PhysicalKey::Code(code);
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(physical, state, None, false, false);
        }
    };
    let footer = |app: &App| {
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        frame
            .as_chunks::<{ 800 * 4 }>()
            .0
            .iter()
            .skip(578)
            .take(8)
            .flat_map(|row| row[..618 * 4].iter().copied())
            .collect::<Vec<_>>()
    };

    app.open_map_chooser();
    assert!(app.chooser_job.is_some() && app.menu.maps.list_focus);
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    let pending = footer(&app);
    capture(&app, "OPENYR_CHOOSER_FOOTER_PROOF", "chooser-pending-hint");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert_eq!(app.map_name, "CURRENT.MAP");
    finish_preview(&mut app);
    assert_eq!(app.menu.maps.ready, Some(0));
    let ready = footer(&app);
    assert!(pending != ready, "the pending preview needs its own footer");
    capture(&app, "OPENYR_CHOOSER_FOOTER_PROOF", "chooser-ready-hint");
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::UseMap);
    assert!(footer(&app) == ready, "Use Map keeps the ready hint");
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
    let cancel = footer(&app);
    assert!(cancel != ready, "Cancel needs its own footer");
    capture(&app, "OPENYR_CHOOSER_FOOTER_PROOF", "chooser-cancel-hint");
    scroll_arrow(&mut app);
    capture(
        &app,
        "OPENYR_CHOOSER_FOOTER_PROOF",
        "chooser-cancel-after-scroll",
    );
    assert!(
        footer(&app) == cancel,
        "Cancel still owns Enter after the scrollbar hides the underline"
    );
    assert_eq!(app.menu.maps.ready, Some(0));
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    assert_eq!(app.map_name, "CURRENT.MAP");

    app.menu.maps.entries[0] = MapChoice {
        asset: "MISSING.MAP".into(),
        title: "Missing map".into(),
    };
    app.open_map_chooser();
    finish_preview(&mut app);
    assert!(app.menu.maps.error.is_some() && app.menu.maps.list_focus);
    let retry = footer(&app);
    assert!(retry != ready && retry != cancel);
    capture(&app, "OPENYR_CHOOSER_FOOTER_PROOF", "chooser-retry-hint");
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
    assert!(
        footer(&app) == cancel,
        "Cancel also owns Enter after a preview error"
    );
    scroll_arrow(&mut app);
    assert!(footer(&app) == cancel && app.menu.maps.error.is_some());
    key(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    assert_eq!(app.map_name, "CURRENT.MAP");
    assert!(app.session.is_none());
    println!("Scrolling hid the keyboard underline and preserved the Cancel footer, preview state and both return shortcuts.");
}
