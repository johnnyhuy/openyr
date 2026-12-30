use super::*;
use yr_app::menu::Intent;

#[test]
fn quicksave_refresh_requires_a_new_saved_match_selection() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (mut app, _, _) = scene(size);
        let directory = PreferenceDirectory::new();
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let quicksave = directory.0.join("quicksave.oyrsave");
        app.save_path = quicksave.clone();
        for index in 0..11 {
            std::fs::write(directory.0.join(format!("slot-{index:02}.oyrsave")), &saved).unwrap();
        }

        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Pause);
        press_key(&mut app, KeyCode::Tab);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Load);
        press_key(&mut app, KeyCode::End);
        assert_eq!(app.menu.selected, Some(10));
        assert_eq!(app.menu.scroll, 1);
        assert_eq!(app.menu.slots[10].name, "slot-10");
        press_key(&mut app, KeyCode::Escape);
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Closed);

        press_key(&mut app, KeyCode::F5);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        assert_eq!(std::fs::read(&quicksave).unwrap(), saved);
        press_key(&mut app, KeyCode::Escape);
        press_key(&mut app, KeyCode::Tab);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Load);
        assert_eq!(app.menu.slots.len(), 12);
        assert_eq!(app.menu.slots[0].path, quicksave);
        press_key(&mut app, KeyCode::Enter);
        if size == (640, 480) {
            proof(&app, "quicksave-catalog-after-enter");
        }
        assert_eq!(app.menu.page, Page::Load, "Load requires a fresh selection");
        assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
        press_key(&mut app, KeyCode::Home);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Confirm(Intent::Load(quicksave)));
        if size == (640, 480) {
            proof(&app, "quicksave-catalog-after-selection");
        }
        for index in 0..11 {
            assert_eq!(
                std::fs::read(directory.0.join(format!("slot-{index:02}.oyrsave"))).unwrap(),
                saved
            );
        }
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        assert!(app.pending.is_empty());
    }
    println!("F5 refresh resets the selection and scroll at three sizes. An explicit selection confirms the new quicksave and preserves all save bytes.");
}

#[test]
fn failed_quicksave_refreshes_the_save_editor_catalog() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for unavailable in [false, true] {
            let (mut app, own, _) = scene(size);
            let directory = PreferenceDirectory::new();
            let folder = directory.0.join("saves");
            std::fs::create_dir(&folder).unwrap();
            let quicksave = folder.join("quicksave.oyrsave");
            let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            app.save_path = quicksave.clone();
            for index in 0..11 {
                std::fs::write(folder.join(format!("slot-{index:02}.oyrsave")), &saved).unwrap();
            }
            press_key(&mut app, KeyCode::Escape);
            press_key(&mut app, KeyCode::Tab);
            press_key(&mut app, KeyCode::Enter);
            assert_eq!(app.menu.page, Page::Load);
            press_key(&mut app, KeyCode::End);
            let stale = folder.join("slot-10.oyrsave");
            assert_eq!((app.menu.selected, app.menu.scroll), (Some(10), 1));
            assert_eq!(app.menu.slots[10].path, stale);
            press_key(&mut app, KeyCode::Escape);
            press_key(&mut app, KeyCode::Escape);
            assert_eq!(app.menu.page, Page::Closed);

            let preserved = folder.join("former-slot.backup");
            std::fs::rename(&stale, &preserved).unwrap();
            let fresh = folder.join("A fresh.oyrsave");
            std::fs::write(&fresh, &saved).unwrap();
            std::fs::create_dir(&quicksave).unwrap();
            std::fs::write(quicksave.join("keep"), b"protected destination").unwrap();
            let backup = directory.0.join("original-saves");
            if unavailable {
                std::fs::rename(&folder, &backup).unwrap();
                std::fs::write(&folder, b"protected folder marker").unwrap();
            }

            let queued = Command::Stop { id: own };
            app.pending.push(queued);
            let expected =
                yr_app::snapshot::save(app.session.as_ref().unwrap(), &quicksave).unwrap_err();
            press_key(&mut app, KeyCode::F5);
            assert!(matches!(&app.menu.page, Page::Message { text, back }
                if text == &expected && **back == Page::Save));
            assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
            if size == (640, 480) && !unavailable {
                proof(&app, "01-quicksave-error");
            }
            press_key(&mut app, KeyCode::Escape);
            assert_eq!(app.menu.page, Page::Save);
            if size == (640, 480) && !unavailable {
                proof(&app, "02-save-editor-recovery");
            }
            println!("Save recovery at {size:?}, unavailable={unavailable}: rows={}, selected={:?}, scroll={}",
                app.menu.slots.len(), app.menu.selected, app.menu.scroll);
            assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
            if unavailable {
                assert!(app.menu.slots.is_empty());
                assert_eq!(std::fs::read(&folder).unwrap(), b"protected folder marker");
                std::fs::remove_file(&folder).unwrap();
                std::fs::rename(&backup, &folder).unwrap();
            } else {
                assert_eq!(app.menu.slots.len(), 11);
                assert_eq!(app.menu.slots[0].path, fresh);
                assert!(!app.menu.slots.iter().any(|slot| slot.path == stale));
                let layout = yr_app::menu::Layout::for_state(&app.menu, size.0, size.1);
                app.pointer_moved((
                    layout.origin.0 + 60.0 * layout.scale,
                    layout.origin.1 + 160.0 * layout.scale,
                ));
                click(&mut app);
                press_key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, Page::Confirm(Intent::Save(fresh.clone())));
                if size == (640, 480) {
                    proof(&app, "03-fresh-overwrite-target");
                }
                press_key(&mut app, KeyCode::Escape);
            }
            assert_eq!(app.save_path, quicksave);
            assert_eq!(app.pending, [queued]);
            assert_eq!(app.selected, [own].into());
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            assert_eq!(std::fs::read(&preserved).unwrap(), saved);
            assert_eq!(std::fs::read(&fresh).unwrap(), saved);
            assert_eq!(
                std::fs::read(quicksave.join("keep")).unwrap(),
                b"protected destination"
            );
        }
    }
}

#[test]
fn save_catalog_keeps_a_new_named_save_reachable_after_sixty_four_slots() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (mut app, _, _) = scene(size);
        let directory = PreferenceDirectory::new();
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        for index in 0..64 {
            std::fs::write(directory.0.join(format!("Slot {index:03}.oyrsave")), &saved).unwrap();
        }
        app.save_path = directory.0.join("quicksave.oyrsave");
        app.open_menu(Page::Save);
        app.menu.name.clear();
        app.keyboard_input(
            PhysicalKey::Code(KeyCode::KeyZ),
            ElementState::Pressed,
            Some("Z latest"),
            false,
            false,
        );
        key(&mut app, KeyCode::KeyZ, ElementState::Released);
        press_key(&mut app, KeyCode::Enter);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        let latest = directory.0.join("Z latest.oyrsave");
        assert_eq!(std::fs::read(&latest).unwrap(), saved);
        assert_eq!(app.save_path, latest);
        if size == (640, 480) {
            proof(&app, "00-save-success");
        }
        for front in [false, true] {
            app.menu.front = front;
            for page in [Page::Load, Page::Delete] {
                app.open_menu(page.clone());
                assert_eq!(app.menu.slots.len(), 65);
                press_key(&mut app, KeyCode::End);
                assert_eq!(app.menu.selected, Some(64));
                assert_eq!(app.menu.scroll, 55);
                assert_eq!(app.menu.slots[64].path, latest);
                if size == (640, 480) && !front && page == Page::Load {
                    proof(&app, "01-last-slot-visible");
                }
                press_key(&mut app, KeyCode::PageUp);
                assert_eq!(app.menu.selected, Some(54));
                press_key(&mut app, KeyCode::PageDown);
                assert_eq!(app.menu.selected, Some(64));
                press_key(&mut app, KeyCode::Enter);
                assert_eq!(
                    app.menu.page,
                    Page::Confirm(if page == Page::Load {
                        Intent::Load(latest.clone())
                    } else {
                        Intent::Delete(latest.clone())
                    })
                );
                assert_eq!(app.menu.focus, usize::from(page == Page::Delete));
                if size == (640, 480) && !front {
                    proof(
                        &app,
                        if page == Page::Load {
                            "02-load-confirmation"
                        } else {
                            "03-delete-default-no"
                        },
                    );
                }
                press_key(&mut app, KeyCode::Escape);
                assert_eq!(app.menu.page, page);
            }
        }
        app.menu.front = false;
        app.open_menu(Page::Save);
        assert_eq!(app.menu.slots.len(), 65);
        let layout = yr_app::menu::Layout::for_state(&app.menu, size.0, size.1);
        app.pointer_moved((
            layout.origin.0 + 60.0 * layout.scale,
            layout.origin.1 + 160.0 * layout.scale,
        ));
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -100.0));
        assert_eq!(app.menu.scroll, 55);
        let point = (
            layout.origin.0 + 60.0 * layout.scale,
            layout.origin.1 + (150.0 + 9.0 * 24.0 + 10.0) * layout.scale,
        );
        app.pointer_moved(point);
        assert_eq!(layout.slot(&app.menu, point), Some(64));
        click(&mut app);
        assert_eq!(app.menu.save_slot_path, Some(latest.clone()));
        assert_eq!(app.menu.selected, Some(64));
        assert_eq!(std::fs::read(&latest).unwrap(), saved);
        for index in 0..64 {
            assert_eq!(
                std::fs::read(directory.0.join(format!("Slot {index:03}.oyrsave"))).unwrap(),
                saved
            );
        }
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        assert!(app.pending.is_empty());
        assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 65);
    }
    println!("Real Save creates the 65th named file; Load/Delete endpoint/page keys and confirmations plus Save pointer selection retain its exact path at three layouts, preserving every file and encoded Session.");
}

#[test]
fn confirmed_overwrite_rechecks_the_target_and_refreshes_save() {
    let size = (640, 480);
    for replacement in [
        "missing",
        "directory",
        #[cfg(unix)]
        "symlink",
    ] {
        let (mut app, own, _) = scene(size);
        let directory = PreferenceDirectory::new();
        let target = directory.0.join("Old match.oyrsave");
        let protected = directory.0.join("quicksave.oyrsave");
        std::fs::write(&target, b"old slot").unwrap();
        std::fs::write(&protected, b"protected quicksave").unwrap();
        app.save_path = protected.clone();
        let queued = Command::Stop { id: own };
        app.pending.push(queued);
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();

        app.open_menu(Page::Save);
        let layout = yr_app::menu::Layout::for_state(&app.menu, size.0, size.1);
        app.pointer_moved((layout.origin.0 + 60.0, layout.origin.1 + 160.0));
        click(&mut app);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Confirm(Intent::Save(target.clone())));

        std::fs::remove_file(&target).unwrap();
        match replacement {
            "directory" => {
                std::fs::create_dir(&target).unwrap();
                std::fs::write(target.join("keep"), b"directory contents").unwrap();
            }
            #[cfg(unix)]
            "symlink" => std::os::unix::fs::symlink(&protected, &target).unwrap(),
            _ => {}
        }
        press_key(&mut app, KeyCode::Enter);
        println!(
            "Overwrite after {replacement} replacement: {:?}",
            app.menu.page
        );
        assert!(matches!(&app.menu.page, Page::Message { text, back }
            if text.contains("no longer a regular file") && **back == Page::Save));
        assert_eq!(app.save_path, protected);
        assert_eq!(std::fs::read(&protected).unwrap(), b"protected quicksave");
        match replacement {
            "directory" => {
                assert_eq!(
                    std::fs::read(target.join("keep")).unwrap(),
                    b"directory contents"
                );
                std::fs::remove_dir_all(&target).unwrap();
            }
            #[cfg(unix)]
            "symlink" => {
                assert_eq!(std::fs::read_link(&target).unwrap(), protected);
                std::fs::remove_file(&target).unwrap();
            }
            _ => assert!(std::fs::symlink_metadata(&target).is_err()),
        }
        if replacement == "missing" {
            proof(&app, "01-overwrite-target-error");
        }
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Save);
        assert_eq!((app.menu.selected, app.menu.scroll), (None, 0));
        assert!(app.menu.save_slot_path.is_none() && app.menu.name.is_empty());
        assert_eq!(app.menu.slots.len(), 1);
        assert_eq!(app.menu.slots[0].path, protected);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Save);
        if replacement == "missing" {
            proof(&app, "02-overwrite-catalog-recovery");
        }

        // Reopening Save reads the restored regular target and requires a fresh confirmation.
        std::fs::write(&target, b"restored slot").unwrap();
        app.open_menu(Page::Save);
        app.pointer_moved((layout.origin.0 + 60.0, layout.origin.1 + 160.0));
        click(&mut app);
        press_key(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.page, Page::Confirm(Intent::Save(target.clone())));
        assert_eq!(std::fs::read(&target).unwrap(), b"restored slot");
        press_key(&mut app, KeyCode::Enter);
        assert!(matches!(&app.menu.page, Page::Message { text, back }
            if text == "Match saved" && **back == Page::Pause));
        assert_eq!(app.save_path, target);
        assert_eq!(std::fs::read(&target).unwrap(), saved);
        assert_eq!(std::fs::read(&protected).unwrap(), b"protected quicksave");
        assert_eq!(app.pending, [queued]);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        if replacement == "missing" {
            proof(&app, "03-overwrite-retry-succeeded");
        }
    }
}

#[test]
fn save_catalog_retains_the_directory_scan_bound_and_no_follow_filtering() {
    let directory = PreferenceDirectory::new();
    // More valid files than the directory-entry scan budget: returned metadata
    // remains bounded even after lifting the smaller display-catalogue limit.
    for index in 0..4097 {
        std::fs::write(directory.0.join(format!("Slot {index:04}.oyrsave")), []).unwrap();
    }
    let slots = yr_app::menu::slots(&directory.0).unwrap();
    assert_eq!(slots.len(), 4096);
    assert!(slots.windows(2).all(|pair| pair[0].path < pair[1].path));
    let filtered = PreferenceDirectory::new();
    for index in 0..65 {
        std::fs::write(filtered.0.join(format!("File {index:03}.oyrsave")), []).unwrap();
    }
    std::fs::create_dir(filtered.0.join("directory.oyrsave")).unwrap();
    std::fs::write(filtered.0.join("unrelated.txt"), b"keep").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        filtered.0.join("File 000.oyrsave"),
        filtered.0.join("linked.oyrsave"),
    )
    .unwrap();
    assert_eq!(yr_app::menu::slots(&filtered.0).unwrap().len(), 65);
    assert_eq!(
        std::fs::read(filtered.0.join("unrelated.txt")).unwrap(),
        b"keep"
    );
    println!("Metadata catalogue keeps the existing 4096-entry directory scan bound, exact-path sorting and regular-file/no-follow filtering.");
}

fn proof(app: &App, name: &str) {
    let Some(path) = std::env::var_os("OPENYR_SAVE_CATALOG_PROOF") else {
        return;
    };
    let path = PathBuf::from(path);
    std::fs::create_dir_all(&path).unwrap();
    let mut frame = vec![0; 640 * 480 * 4];
    app.compose(&mut frame, 640, 480);
    std::fs::write(
        path.join(format!("{name}.png")),
        yr_render::png::encode_rgba(640, 480, &frame),
    )
    .unwrap();
    std::fs::write(path.join(format!("{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({
        "page":format!("{:?}",app.menu.page),"slot_count":app.menu.slots.len(),
        "selected":app.menu.selected,"scroll":app.menu.scroll,"focus":app.menu.focus,
        "last_slot":app.menu.slots.last().map(|slot|slot.path.file_name().unwrap().to_string_lossy()),
        "snapshot_bytes":yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap().len(),
        "tick":app.session.as_ref().unwrap().sim.tick(),
        "sim_hash":format!("{:016x}",app.session.as_ref().unwrap().sim.state_hash()),"retail_art":false
    })).unwrap()).unwrap();
}
