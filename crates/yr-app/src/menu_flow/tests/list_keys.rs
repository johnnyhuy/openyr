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

#[test]
fn saved_list_keys_page_and_reveal_exact_confirmation_targets() {
    for front in [false, true] {
        for size in [(640, 480), (800, 600), (1280, 800)] {
            for page in [Page::Load, Page::Delete] {
                let temp = Scratch::new();
                for i in 0..25 {
                    std::fs::write(temp.0.join(format!("Match {i:02}.oyrsave")), [i]).unwrap();
                }
                let mut app = new_app(String::new(), String::new(), 1);
                app.save_path = temp.0.join("active.oyrsave");
                app.frame_size = size;
                app.menu.front = front;
                app.open_menu(page.clone());
                key(&mut app, KeyCode::End);
                assert_eq!(app.menu.selected, Some(24));
                assert_eq!(app.menu.scroll, 15);
                capture(&app, "00-end");
                key(&mut app, KeyCode::PageUp);
                assert_eq!(app.menu.selected, Some(14));
                assert!(app.menu.scroll <= 14 && 14 < app.menu.scroll + 10);
                capture(&app, "01-page-up");
                key(&mut app, KeyCode::Home);
                assert_eq!(app.menu.selected, Some(0));
                assert_eq!(app.menu.scroll, 0);
                capture(&app, "02-home");
                key(&mut app, KeyCode::PageDown);
                assert_eq!(app.menu.selected, Some(10));
                assert_eq!(app.menu.scroll, 1);
                capture(&app, "03-page-down");
                let expected = temp.0.join("Match 10.oyrsave");
                key(&mut app, KeyCode::Enter);
                assert_eq!(
                    app.menu.page,
                    Page::Confirm(if page == Page::Load {
                        Intent::Load(expected)
                    } else {
                        Intent::Delete(expected)
                    })
                );
                assert_eq!(app.menu.focus, usize::from(page == Page::Delete));
                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
                for i in 0..25 {
                    assert_eq!(
                        std::fs::read(temp.0.join(format!("Match {i:02}.oyrsave"))).unwrap(),
                        [i]
                    );
                }
                assert!(app.pending.is_empty());
            }
        }
    }
}

#[test]
fn saved_list_keyboard_selection_starts_on_the_visible_page() {
    let temp = Scratch::new();
    let path = |index| temp.0.join(format!("Match {index:02}.oyrsave"));
    for index in 0..25 {
        std::fs::write(path(index), [index]).unwrap();
    }
    for front in [true, false] {
        for size in [(640, 480), (1280, 800)] {
            for page in [Page::Load, Page::Delete] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.save_path = temp.0.join("active.oyrsave");
                app.frame_size = size;
                app.menu.front = front;
                for code in [
                    KeyCode::ArrowDown,
                    KeyCode::ArrowUp,
                    KeyCode::PageDown,
                    KeyCode::PageUp,
                ] {
                    app.open_menu(page.clone());
                    app.pointer_moved((f64::from(size.0) / 2.0, f64::from(size.1) / 2.0));
                    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -12.0));
                    assert_eq!(app.menu.scroll, 12);
                    assert!(app.menu.selected.is_none());
                    let capture_case = code == KeyCode::ArrowDown;
                    if capture_case {
                        capture(&app, "wheel-page");
                    }

                    key(&mut app, code);
                    let selected = app.menu.selected;
                    let scroll = app.menu.scroll;
                    if capture_case {
                        capture(&app, "keyboard-selection");
                    }
                    key(&mut app, KeyCode::Enter);
                    println!("{size:?} front={front} {page:?} {code:?}: scroll {scroll}, selected {selected:?}, confirmation {:?}", app.menu.page);
                    assert_eq!((selected, scroll), (Some(12), 12));
                    let expected = if page == Page::Load {
                        Intent::Load(path(12))
                    } else {
                        Intent::Delete(path(12))
                    };
                    assert_eq!(app.menu.page, Page::Confirm(expected));
                    key(&mut app, KeyCode::Escape);
                    assert_eq!(app.menu.page, page);
                    assert!(app.load_job.is_none() && app.pending.is_empty());
                }
            }
        }
    }
    for index in 0..25 {
        assert_eq!(std::fs::read(path(index)).unwrap(), [index]);
    }
}

#[test]
fn saved_list_click_stops_held_navigation() {
    let temp = Scratch::new();
    let path = |index| temp.0.join(format!("Match {index:02}.oyrsave"));
    for index in 0..4 {
        std::fs::write(path(index), [index]).unwrap();
    }
    let size = (640, 480);
    let down = |app: &mut App, state, repeat| {
        app.keyboard_input(
            PhysicalKey::Code(KeyCode::ArrowDown),
            state,
            None,
            repeat,
            false,
        );
    };
    for front in [true, false] {
        for page in [Page::Load, Page::Delete] {
            for clicked in [1, 2] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window(size, 1.0).unwrap();
                app.save_path = temp.0.join("active.oyrsave");
                app.menu.front = front;
                app.open_menu(page.clone());
                down(&mut app, ElementState::Pressed, false);
                assert_eq!(app.menu.selected, Some(0));
                down(&mut app, ElementState::Pressed, true);
                assert_eq!(app.menu.selected, Some(1));

                let layout = Layout::for_state(&app.menu, size.0, size.1);
                app.pointer_moved((
                    layout.origin.0 + 80.0 * layout.scale,
                    layout.origin.1 + (162.0 + 24.0 * f64::from(clicked)) * layout.scale,
                ));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                assert_eq!(app.menu.selected, Some(usize::from(clicked)));
                down(&mut app, ElementState::Pressed, true);
                if clicked == 1 {
                    capture(&app, "mouse-selected-checkpoint");
                }
                assert_eq!(app.menu.selected, Some(usize::from(clicked)));
                app.pointer_button(ElementState::Released, MouseButton::Left);
                down(&mut app, ElementState::Pressed, true);
                assert_eq!(app.menu.selected, Some(usize::from(clicked)));

                key(&mut app, KeyCode::Enter);
                let expected = if page == Page::Load {
                    Intent::Load(path(clicked))
                } else {
                    Intent::Delete(path(clicked))
                };
                assert_eq!(app.menu.page, Page::Confirm(expected));
                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
                down(&mut app, ElementState::Released, false);
                key(&mut app, KeyCode::ArrowDown);
                assert_eq!(app.menu.selected, Some(usize::from(clicked) + 1));
                if clicked == 1 {
                    capture(&app, "fresh-checkpoint-navigation");
                }
                assert!(app.load_job.is_none() && app.pending.is_empty());
            }
        }
    }
    for index in 0..4 {
        assert_eq!(std::fs::read(path(index)).unwrap(), [index]);
    }
}

#[test]
fn saved_list_labels_show_the_distinct_ends_of_long_names() {
    let scratch = Scratch::new();
    let prefix = "Long checkpoint name ".repeat(5);
    let north = scratch.0.join(format!("{prefix}- North.oyrsave"));
    let south = scratch.0.join(format!("{prefix}- South.oyrsave"));
    std::fs::write(&north, b"north").unwrap();
    std::fs::write(&south, b"south").unwrap();
    std::fs::write(scratch.0.join("Quick save.oyrsave"), b"quick").unwrap();

    let mut indistinguishable = Vec::new();
    for front in [false, true] {
        for size in [(640, 480), (800, 600), (1280, 800)] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.save_path = scratch.0.join("active.oyrsave");
            app.menu.front = front;
            let mut pages = vec![
                (Page::Load, Intent::Load as fn(PathBuf) -> Intent),
                (Page::Delete, Intent::Delete),
            ];
            if !front {
                pages.push((Page::Save, Intent::Save));
            }
            for (page, intent) in pages {
                app.open_menu(page.clone());
                assert_eq!(app.menu.slots[0].path, north);
                assert_eq!(app.menu.slots[1].path, south);
                assert_eq!(app.menu.slots[0].name, app.menu.slots[1].name);

                let render = |app: &App| {
                    let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
                    app.compose(&mut pixels, size.0, size.1);
                    pixels
                };
                let first = render(&app);
                if size == (800, 600) && page == Page::Load {
                    if let Some(out) = std::env::var_os("OPENYR_SAVED_LABEL_PROOF") {
                        let out = PathBuf::from(out);
                        let skin = if front { "front" } else { "pause" };
                        std::fs::create_dir_all(&out).unwrap();
                        std::fs::write(
                            out.join(format!("{skin}.png")),
                            yr_render::png::encode_rgba(size.0, size.1, &first),
                        )
                        .unwrap();
                    }
                }
                app.menu.slots.swap(0, 1);
                if first == render(&app) {
                    indistinguishable.push(format!("{page:?} front={front} {size:?}"));
                }
                app.menu.slots.swap(0, 1);

                let layout = Layout::for_state(&app.menu, size.0, size.1);
                app.pointer_moved((
                    layout.origin.0 + 80.0 * layout.scale,
                    layout.origin.1 + 184.0 * layout.scale,
                ));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                app.pointer_button(ElementState::Released, MouseButton::Left);
                assert_eq!(app.menu.selected, Some(1));
                if page == Page::Save {
                    assert_eq!(app.menu.name.chars().count(), 48);
                    assert_eq!(app.menu.selected_save_path(), Some(south.as_path()));
                }
                key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, Page::Confirm(intent(south.clone())));
                key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
                assert!(app.load_job.is_none() && app.pending.is_empty());
            }
        }
    }
    assert_eq!(std::fs::read(&north).unwrap(), b"north");
    assert_eq!(std::fs::read(&south).unwrap(), b"south");
    assert!(
        indistinguishable.is_empty(),
        "identical visible names in {indistinguishable:?}"
    );
    println!("Both list skins distinguish long external saves at three sizes. The Save editor retains its 48-character name. Each confirmation uses the exact selected path.");
}

#[test]
fn saved_list_button_press_stops_held_navigation() {
    let temp = Scratch::new();
    let path = |index| temp.0.join(format!("Match {index:02}.oyrsave"));
    for index in 0..3 {
        std::fs::write(path(index), [index]).unwrap();
    }
    for front in [true, false] {
        for (page, button, intent) in [
            (Page::Load, Button::Load, Intent::Load(path(0))),
            (Page::Delete, Button::Delete, Intent::Delete(path(0))),
        ] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window((800, 600), 1.0).unwrap();
            app.save_path = temp.0.join("active.oyrsave");
            app.menu.front = front;
            app.open_menu(page.clone());

            let down = PhysicalKey::Code(KeyCode::ArrowDown);
            app.keyboard_input(down, ElementState::Pressed, None, false, false);
            assert_eq!(app.menu.selected, Some(0));
            let layout = Layout::for_state(&app.menu, 800, 600);
            let (x, y, _, _) = layout.button(0, button);
            app.pointer_moved((
                layout.origin.0 + f64::from(x + 8) * layout.scale,
                layout.origin.1 + f64::from(y + 8) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(button));
            app.keyboard_input(down, ElementState::Pressed, None, true, false);
            if front && page == Page::Delete {
                capture_recovery(&app, "held-delete-button");
            }
            assert_eq!(app.menu.selected, Some(0));
            assert_eq!(app.menu.pressed, Some(button));
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.page, Page::Confirm(intent));
            if front && page == Page::Delete {
                capture_recovery(&app, "held-delete-target");
            }
            key(&mut app, KeyCode::Escape);
            assert_eq!(app.menu.page, page);
            app.keyboard_input(down, ElementState::Released, None, false, false);

            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            key(&mut app, KeyCode::ArrowDown);
            assert_eq!(app.menu.selected, Some(1));
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.page, page);
            assert!(app.load_job.is_none() && app.pending.is_empty());
        }
    }
    for index in 0..3 {
        assert_eq!(std::fs::read(path(index)).unwrap(), [index]);
    }
}

#[test]
fn saved_list_keys_handle_short_empty_and_unselected_lists() {
    for count in [0usize, 1, 7, 10, 11] {
        for page in [Page::Load, Page::Delete] {
            let mut app = new_app(String::new(), String::new(), 1);
            app.menu.set(page.clone());
            app.menu.slots = (0..count)
                .map(|i| yr_app::menu::Slot {
                    name: format!("Slot {i}"),
                    path: format!("Slot {i}.oyrsave").into(),
                })
                .collect();
            key(&mut app, KeyCode::PageDown);
            assert_eq!(app.menu.selected, if count == 0 { None } else { Some(0) });
            key(&mut app, KeyCode::End);
            assert_eq!(app.menu.selected, count.checked_sub(1));
            assert_eq!(app.menu.scroll, count.saturating_sub(10));
            key(&mut app, KeyCode::PageDown);
            assert_eq!(app.menu.selected, count.checked_sub(1));
            key(&mut app, KeyCode::Home);
            assert_eq!(app.menu.selected, if count == 0 { None } else { Some(0) });
            key(&mut app, KeyCode::PageUp);
            assert_eq!(app.menu.scroll, 0);
            assert_eq!(app.menu.page, page);
        }
    }
}

#[test]
fn saved_list_keys_obey_focus_guards_and_leave_save_editor_alone() {
    let mut app = new_app(String::new(), String::new(), 1);
    app.menu.set(Page::Load);
    app.menu.slots = (0..25)
        .map(|i| yr_app::menu::Slot {
            name: format!("Slot {i}"),
            path: format!("Slot {i}.oyrsave").into(),
        })
        .collect();
    app.menu.select_slot(2);
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::End),
        ElementState::Pressed,
        None,
        false,
        true,
    );
    assert_eq!(app.menu.selected, Some(2));
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::End),
        ElementState::Pressed,
        None,
        true,
        false,
    );
    assert_eq!(app.menu.selected, Some(2));
    app.focus_changed(false);
    key(&mut app, KeyCode::End);
    assert_eq!(app.menu.selected, Some(2));
    app.focus_changed(true);
    key(&mut app, KeyCode::End);
    assert_eq!(app.menu.selected, Some(24));
    key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.selected, Some(24));
    app.menu.set(Page::Save);
    app.menu.name = "checkpoint".into();
    app.menu.select_slot(2);
    let name = app.menu.name.clone();
    let path = app.menu.save_slot_path.clone();
    for code in [
        KeyCode::Home,
        KeyCode::End,
        KeyCode::PageUp,
        KeyCode::PageDown,
    ] {
        key(&mut app, code);
        assert_eq!(app.menu.name, name);
        assert_eq!(app.menu.selected, Some(2));
        assert_eq!(app.menu.save_slot_path, path);
    }
}

fn capture(app: &App, name: &str) {
    if !app.menu.front || app.frame_size != (640, 480) || app.menu.page != Page::Load {
        return;
    }
    let Some(dir) = std::env::var_os("OPENYR_LIST_KEYS_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (width, height) = app.frame_size;
    let mut frame = vec![0; (width * height * 4) as usize];
    app.compose(&mut frame, width, height);
    std::fs::write(
        dir.join(format!("{name}.png")),
        yr_render::png::encode_rgba(width, height, &frame),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&serde_json::json!({
            "selected":app.menu.selected, "scroll":app.menu.scroll,
            "path": app.menu.selected.map(|i| &app.menu.slots[i].path),
            "session_present":app.session.is_some(), "retail_art":false,
        }))
        .unwrap(),
    )
    .unwrap();
}
