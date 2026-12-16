use super::*;

fn save_app(dir: &std::path::Path) -> App {
    let mut app = new_app(String::new(), String::new(), 1);
    app.save_path = dir.join("quicksave.oyrsave");
    app.frame_size = (640, 480);
    app.open_menu(Page::Save);
    app
}

fn capture(app: &App, name: &str) {
    let Some(dir) = std::env::var_os("OPENYR_SAVE_IDENTITY_PROOF") else {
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
            "session_present": app.session.is_some(), "retail_art": false,
            "page": format!("{:?}", app.menu.page), "display_name": app.menu.name,
            "selected": app.menu.selected, "selected_path": app.menu.save_slot_path,
            "slots": app.menu.slots.len(), "scroll": app.menu.scroll,
            "pending": format!("{:?}", app.pending),
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn retail_save_lists_read_the_current_directory_on_entry() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = scratch.0.join("quicksave.oyrsave");
    app.session = Some(app.load_session().unwrap());
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    let bytes = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let old = scratch.0.join("Before pause.oyrsave");
    let renamed = scratch.0.join("Renamed while paused.oyrsave");
    let added = scratch.0.join("Added while paused.oyrsave");
    std::fs::write(&old, &bytes).unwrap();
    app.open_menu(Page::Pause);
    std::fs::rename(&old, &renamed).unwrap();
    std::fs::write(&added, &bytes).unwrap();

    click(&mut app, Button::Load);
    assert_eq!(app.menu.page, Page::Load);
    super::proof(&app, "01-pause-load-current-files");
    let paths: Vec<_> = app.menu.slots.iter().map(|slot| &slot.path).collect();
    assert_eq!(paths, [&added, &renamed]);
    assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
    app.menu_key_code(KeyCode::End, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Load(renamed.clone())));
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.selected, Some(1));

    std::fs::remove_file(&renamed).unwrap();
    click(&mut app, Button::Delete);
    assert_eq!(app.menu.page, Page::Delete);
    assert_eq!(app.menu.slots.len(), 1);
    assert_eq!(app.menu.slots[0].path, added);
    assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
    app.menu_key_code(KeyCode::Home, None, false);
    click(&mut app, Button::Delete);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Delete(added.clone())));
    super::proof(&app, "02-delete-confirm-current-file");
    app.menu_key_code(KeyCode::Escape, None, false);
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.slots.len(), 1);
    assert_eq!(app.menu.slots[0].path, added);
    assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Pause);

    let latest = scratch.0.join("Latest save.oyrsave");
    std::fs::rename(&added, &latest).unwrap();
    click(&mut app, Button::Save);
    assert_eq!(app.menu.page, Page::Save);
    assert_eq!(app.menu.slots.len(), 1);
    assert_eq!(app.menu.slots[0].path, latest);
    assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
    super::proof(&app, "03-pause-save-current-file");
    assert_eq!(std::fs::read(latest).unwrap(), bytes);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    assert!(app.load_job.is_none() && app.pending.is_empty());
    println!("EB1 Load, Delete and Save use the files present when opened. Declining confirmation preserves the files and complete match bytes.");
}

#[test]
fn failed_save_catalog_refresh_invalidates_old_load_rows_and_selection() {
    for front in [false, true] {
        let scratch = Scratch::new();
        let folder = scratch.0.join("saves");
        let backup = scratch.0.join("previous");
        std::fs::create_dir(&folder).unwrap();
        for index in 0..14 {
            std::fs::write(
                folder.join(format!("Checkpoint {index:02}.oyrsave")),
                b"old save",
            )
            .unwrap();
        }
        let mut app = new_app(String::new(), String::new(), 1);
        app.save_path = folder.join("quicksave.oyrsave");
        app.menu.front = front;
        app.open_menu(Page::Load);
        app.menu_scroll(i32::MAX);
        app.menu.select_slot(13);
        assert_eq!(app.menu.selected, Some(13));
        assert_eq!(app.menu.scroll, 4);

        // Replacing the save directory with a regular file makes read_dir fail.
        std::fs::rename(&folder, &backup).unwrap();
        std::fs::write(&folder, b"directory replacement").unwrap();
        let home = if front { Page::Main } else { Page::Pause };
        app.open_menu(home.clone());
        let skin = if front { "front" } else { "pause" };
        capture(&app, &format!("{skin}-with-unreadable-catalog"));
        println!(
            "Opening {home:?} with an unreadable save folder showed {:?}",
            app.menu.page
        );
        assert_eq!(app.menu.page, home);
        click(&mut app, Button::Controls);
        assert_eq!(
            app.menu.page,
            if front { Page::Options } else { Page::Controls }
        );
        click(&mut app, Button::Back);
        assert_eq!(app.menu.page, home);
        if !front {
            for button in [Button::Save, Button::Delete] {
                click(&mut app, button);
                assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == home));
                assert!(app.menu.slots.is_empty() && app.menu.selected.is_none());
                click(&mut app, Button::Back);
                assert_eq!(app.menu.page, home);
            }
        }
        if front {
            click(&mut app, Button::SinglePlayer);
        }
        click(&mut app, Button::Load);
        assert!(
            matches!(&app.menu.page, Page::Message { .. }),
            "{skin} Load must report a failed catalog read"
        );
        capture(&app, &format!("{skin}-load-entry-error"));
        assert!(app.menu.slots.is_empty() && app.menu.selected.is_none());
        assert_eq!(app.menu.scroll, 0);
        assert!(app.load_job.is_none());

        std::fs::rename(&folder, scratch.0.join("blocked")).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let fresh = folder.join("New checkpoint.oyrsave");
        std::fs::write(&fresh, b"new save").unwrap();
        click(&mut app, Button::Back);
        let load_parent = if front {
            Page::SinglePlayer
        } else {
            Page::Pause
        };
        capture(&app, &format!("{skin}-after-catalog-error"));
        println!(
            "{skin} Back after a Load catalog error returned to {:?}",
            app.menu.page
        );
        assert_eq!(app.menu.page, load_parent);
        if front {
            app.menu_key_code(KeyCode::Enter, None, false);
        } else {
            click(&mut app, Button::Load);
        }
        assert_eq!(app.menu.page, Page::Load);
        assert_eq!(app.menu.slots.len(), 1);
        assert!(app.menu.selected.is_none());
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::Load);
        app.menu.select_slot(0);
        click(&mut app, Button::Load);
        assert!(matches!(&app.menu.page, Page::Confirm(Intent::Load(path)) if path == &fresh));
        capture(&app, &format!("{skin}-fresh-confirmation"));
        assert_eq!(std::fs::read(&fresh).unwrap(), b"new save");
        assert_eq!(
            std::fs::read(backup.join("Checkpoint 13.oyrsave")).unwrap(),
            b"old save"
        );
        println!("{skin}: a failed Load entry clears old rows, selection and scroll. Retrying from the menu reads the repaired directory and confirms the exact new path.");
    }
}

#[test]
fn selecting_a_save_keeps_the_actual_path_through_confirmation_and_decline() {
    for basename in [
        format!("{}-chosen.oyrsave", "W".repeat(80)),
        " spaced .oyrsave".into(),
        ".hidden.oyrsave".into(),
    ] {
        let temp = Scratch::new();
        let chosen = temp.0.join(&basename);
        let sibling_name = if basename.starts_with(' ') {
            "spaced.oyrsave".to_string()
        } else {
            format!("{}.oyrsave", "W".repeat(48))
        };
        let sibling = temp.0.join(sibling_name);
        std::fs::write(&chosen, b"chosen bytes").unwrap();
        std::fs::write(&sibling, b"protected sibling bytes").unwrap();
        let mut app = save_app(&temp.0);
        let index = app
            .menu
            .slots
            .iter()
            .position(|slot| slot.path == chosen)
            .unwrap();
        app.menu.select_slot(index);
        assert!(app
            .menu
            .buttons()
            .iter()
            .any(|&(button, enabled)| button == Button::Save && enabled));
        if basename.starts_with('W') {
            capture(&app, "01-selected");
        }
        for attempt in 0..2 {
            app.apply_menu_effect(Effect::RequestSave);
            if attempt == 0 && basename.starts_with('W') {
                capture(&app, "02-confirm-selected");
            }
            assert_eq!(app.menu.page, Page::Confirm(Intent::Save(chosen.clone())));
            assert_eq!(
                app.menu.activate(Button::Accept),
                Effect::Commit(Intent::Save(chosen.clone()))
            );
            app.menu_key_code(KeyCode::Escape, None, false);
            assert_eq!(app.menu.page, Page::Save);
            if attempt == 0 && basename.starts_with('W') {
                capture(&app, "03-declined");
            }
            assert_eq!(std::fs::read(&chosen).unwrap(), b"chosen bytes");
            assert_eq!(std::fs::read(&sibling).unwrap(), b"protected sibling bytes");
        }
        assert!(app.pending.is_empty() && app.load_job.is_none());
    }
    println!("Selected long/spaced basenames retain their exact confirmation and Commit target; decline preserves sibling bytes.");
}

#[test]
fn accepted_name_edits_clear_selected_identity_but_ignored_input_does_not() {
    let temp = Scratch::new();
    let chosen = temp.0.join(format!("{}-chosen.oyrsave", "W".repeat(80)));
    let sibling = temp.0.join("Replacement.oyrsave");
    let prefix = temp.0.join(format!("{}.oyrsave", "W".repeat(48)));
    std::fs::write(&chosen, b"chosen bytes").unwrap();
    std::fs::write(&sibling, b"protected sibling bytes").unwrap();
    std::fs::write(&prefix, b"protected prefix bytes").unwrap();
    let mut app = save_app(&temp.0);
    let index = app
        .menu
        .slots
        .iter()
        .position(|slot| slot.path == chosen)
        .unwrap();
    app.menu.select_slot(index);
    app.menu_key_code(KeyCode::KeyN, Some("\n\t/\\:"), false);
    app.menu_key_code(KeyCode::KeyZ, Some("Z"), false); // Full 48-character label: no accepted edit.
    assert_eq!(app.menu.selected_save_path(), Some(chosen.as_path()));
    app.control = true;
    app.menu_key_code(KeyCode::KeyA, Some("a"), false);
    app.menu_key_code(KeyCode::KeyC, Some("c"), false);
    app.control = false;
    assert_eq!(app.menu.selected_save_path(), Some(chosen.as_path()));
    app.menu_key_code(KeyCode::KeyR, Some("Replacement"), false);
    assert!(app.menu.save_slot_path.is_none() && app.menu.selected.is_none());
    app.apply_menu_effect(Effect::RequestSave);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Save(sibling.clone())));
    capture(&app, "04-edited-confirm");
    assert_eq!(
        app.menu.activate(Button::Accept),
        Effect::Commit(Intent::Save(sibling.clone()))
    );
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.name, "Replacement");
    assert_eq!(std::fs::read(&chosen).unwrap(), b"chosen bytes");
    assert_eq!(std::fs::read(&sibling).unwrap(), b"protected sibling bytes");
    app.menu.select_slot(index);
    app.control = true;
    app.menu_key_code(KeyCode::KeyA, Some("a"), false);
    app.control = false;
    // Re-entering an identical display label is still an explicit new-name edit.
    app.menu_key_code(KeyCode::KeyW, Some(&"W".repeat(48)), false);
    app.apply_menu_effect(Effect::RequestSave);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Save(prefix.clone())));
    assert_eq!(
        app.menu.activate(Button::Accept),
        Effect::Commit(Intent::Save(prefix.clone()))
    );
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(std::fs::read(&chosen).unwrap(), b"chosen bytes");
    assert_eq!(std::fs::read(&prefix).unwrap(), b"protected prefix bytes");
    app.menu.select_slot(index);
    app.menu_key_code(KeyCode::Backspace, None, false);
    assert!(app.menu.save_slot_path.is_none() && app.menu.selected.is_none());
    app.menu.select_slot(index);
    app.menu.set(Page::Pause);
    app.menu.set(Page::Save);
    assert!(
        app.menu.save_slot_path.is_none()
            && app.menu.selected.is_none()
            && app.menu.name.is_empty()
    );
    app.menu.select_slot(index);
    app.apply_menu_effect(Effect::RequestSave);
    app.open_menu(Page::Save); // A real list refresh must not retain old selection identity.
    assert!(app.menu.save_slot_path.is_none() && app.menu.selected.is_none());
    assert_eq!(app.menu.name, "Match 0");
    println!("Only accepted edits create a fresh save name (even an identical label); ignored input keeps identity and unrelated pages/list refreshes discard it.");
}

#[test]
fn stale_save_selection_refreshes_the_editor_before_confirmation() {
    for blocked_catalog in [false, true] {
        let scratch = Scratch::new();
        let folder = scratch.0.join("saves");
        let backup = scratch.0.join("previous");
        std::fs::create_dir(&folder).unwrap();
        let old = folder.join("Old match.oyrsave");
        let fresh = folder.join("Renamed match.oyrsave");
        let quicksave = folder.join("quicksave.oyrsave");
        std::fs::write(&old, b"named slot").unwrap();
        std::fs::write(&quicksave, b"quicksave").unwrap();
        let mut app = save_app(&folder);
        let pick_first = |app: &mut App| {
            app.pointer_moved((60.0, 160.0));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        };
        let press = |app: &mut App, code| {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
            }
        };
        pick_first(&mut app);
        assert_eq!(app.menu.selected_save_path(), Some(old.as_path()));
        if blocked_catalog {
            std::fs::rename(&folder, &backup).unwrap();
            std::fs::write(&folder, b"folder unavailable").unwrap();
        } else {
            std::fs::rename(&old, &fresh).unwrap();
        }

        press(&mut app, KeyCode::Enter);
        assert!(matches!(&app.menu.page, Page::Message { text, back }
            if text.contains("no longer a regular file")
                && text.contains("Could not refresh saves") == blocked_catalog
                && **back == Page::Save));
        if !blocked_catalog {
            capture(&app, "save-refresh-01-stale-selection");
        }
        press(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Save);
        assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
        assert!(app.menu.selected_save_path().is_none() && app.menu.name.is_empty());
        assert_eq!(app.save_path, quicksave);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.menu.page,
            Page::Save,
            "retry needs a fresh slot selection"
        );
        if blocked_catalog {
            assert!(app.menu.slots.is_empty());
            assert_eq!(std::fs::read(&folder).unwrap(), b"folder unavailable");
            assert_eq!(
                std::fs::read(backup.join("Old match.oyrsave")).unwrap(),
                b"named slot"
            );
            assert_eq!(
                std::fs::read(backup.join("quicksave.oyrsave")).unwrap(),
                b"quicksave"
            );
        } else {
            let slots: Vec<_> = app.menu.slots.iter().map(|slot| &slot.path).collect();
            assert_eq!(slots, [&fresh, &quicksave]);
            capture(&app, "save-refresh-02-current-editor");
            pick_first(&mut app);
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.menu.page, Page::Confirm(Intent::Save(fresh.clone())));
            capture(&app, "save-refresh-03-new-confirmation");
            press(&mut app, KeyCode::Escape);
            assert_eq!(std::fs::read(&fresh).unwrap(), b"named slot");
            assert_eq!(std::fs::read(&quicksave).unwrap(), b"quicksave");
        }
        assert!(app.pending.is_empty() && app.load_job.is_none());
    }
    println!("Stale selection refreshes the Save list. Renamed targets can be confirmed again, and an unreadable folder leaves no stale rows.");
}

#[test]
fn stale_selected_targets_do_not_fall_back_to_a_sibling_or_outside_path() {
    for replacement in 0..5 {
        let temp = Scratch::new();
        let chosen = temp.0.join(format!("{}-chosen.oyrsave", "W".repeat(80)));
        let sibling = temp.0.join(format!("{}.oyrsave", "W".repeat(48)));
        let protected = temp.0.join("protected.oyrsave");
        std::fs::write(&chosen, b"chosen bytes").unwrap();
        std::fs::write(&sibling, b"sibling bytes").unwrap();
        std::fs::write(&protected, b"outside target bytes").unwrap();
        let mut app = save_app(&temp.0);
        let index = app
            .menu
            .slots
            .iter()
            .position(|slot| slot.path == chosen)
            .unwrap();
        app.menu.select_slot(index);
        std::fs::remove_file(&chosen).unwrap();
        match replacement {
            0 => {}
            1 => std::fs::create_dir(&chosen).unwrap(),
            #[cfg(unix)]
            2 => std::os::unix::fs::symlink(&protected, &chosen).unwrap(),
            #[cfg(not(unix))]
            2 => {}
            3 => {
                app.menu.slots[index].path = protected.clone();
                app.menu.save_slot_path = Some(protected.clone());
                app.save_path = temp.0.join("different-folder").join("quicksave.oyrsave");
            }
            _ => app.menu.slots.clear(),
        }
        app.apply_menu_effect(Effect::RequestSave);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        app.menu_key_code(KeyCode::Escape, None, false);
        assert_eq!(app.menu.page, Page::Save);
        assert!(
            app.menu.save_slot_path.is_none()
                && app.menu.selected.is_none()
                && app.menu.name.is_empty()
        );
        assert_eq!(std::fs::read(&sibling).unwrap(), b"sibling bytes");
        assert_eq!(std::fs::read(&protected).unwrap(), b"outside target bytes");
        assert!(app.pending.is_empty() && app.load_job.is_none());
    }
    println!("Missing/directory/symlink/outside selected targets recover without reconstructing a sibling path or changing protected bytes.");
}

#[cfg(target_os = "linux")]
#[test]
fn a_non_utf8_selected_name_remains_a_path_not_a_lossy_label() {
    use std::os::unix::ffi::OsStringExt;
    let temp = Scratch::new();
    let mut name = vec![0xff; 24];
    name.extend_from_slice(b".oyrsave");
    let chosen = temp.0.join(std::ffi::OsString::from_vec(name));
    std::fs::write(&chosen, b"raw-name bytes").unwrap();
    let mut app = save_app(&temp.0);
    app.menu.select_slot(0);
    assert!(app
        .menu
        .buttons()
        .iter()
        .any(|&(button, enabled)| button == Button::Save && enabled));
    app.apply_menu_effect(Effect::RequestSave);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Save(chosen.clone())));
    assert_eq!(
        app.menu.activate(Button::Accept),
        Effect::Commit(Intent::Save(chosen.clone()))
    );
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(std::fs::read(chosen).unwrap(), b"raw-name bytes");
    println!("Linux non-UTF-8 basenames retain the exact selected Path/OsStr through confirmation and Commit intent.");
}

#[test]
fn mismatched_in_memory_selection_cannot_derive_or_retain_an_overwrite_target() {
    for mutation in 0..3 {
        let temp = Scratch::new();
        let chosen = temp.0.join(format!("{}-chosen.oyrsave", "W".repeat(80)));
        let sibling = temp.0.join("Replacement.oyrsave");
        std::fs::write(&chosen, b"chosen bytes").unwrap();
        std::fs::write(&sibling, b"protected sibling bytes").unwrap();
        let mut app = save_app(&temp.0);
        let index = app
            .menu
            .slots
            .iter()
            .position(|slot| slot.path == chosen)
            .unwrap();
        app.menu.select_slot(index);
        match mutation {
            0 => app.menu.name = "Replacement".into(),
            1 => app.menu.slots[index].path = sibling.clone(),
            _ => {
                app.menu.set(Page::Confirm(Intent::Save(sibling.clone())));
                assert!(
                    app.menu.save_slot_path.is_none()
                        && app.menu.selected.is_none()
                        && app.menu.name.is_empty()
                );
                app.menu_key_code(KeyCode::Escape, None, false);
                assert_eq!(app.menu.page, Page::Save);
            }
        }
        assert!(!app
            .menu
            .buttons()
            .iter()
            .any(|&(button, enabled)| button == Button::Save && enabled));
        if mutation < 2 {
            app.apply_menu_effect(Effect::RequestSave);
            assert!(matches!(app.menu.page, Page::Message { .. }));
            app.menu_key_code(KeyCode::Escape, None, false);
        }
        assert!(
            app.menu.save_slot_path.is_none()
                && app.menu.selected.is_none()
                && app.menu.name.is_empty()
        );
        assert_eq!(std::fs::read(chosen).unwrap(), b"chosen bytes");
        assert_eq!(std::fs::read(sibling).unwrap(), b"protected sibling bytes");
    }
    println!("Direct editor/slot mismatch and unrelated Save confirmations cannot reuse the old selected identity or derive a sibling target.");
}
