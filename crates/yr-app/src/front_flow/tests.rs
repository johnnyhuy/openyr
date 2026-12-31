use super::*;
use crate::menu_flow::retail_directory;
use yr_app::menu::{Button, Layout};
fn click(app: &mut App, button: Button) {
    let i = app
        .menu
        .buttons()
        .iter()
        .position(|b| b.0 == button)
        .unwrap();
    let l = Layout::for_state(&app.menu, WIN_W, WIN_H);
    let (x, y, _, _) = l.button(i, button);
    app.cursor = (
        l.origin.0 + f64::from(x + 12) * l.scale,
        l.origin.1 + f64::from(y + 12) * l.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
}
fn wait(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(180);
    while app.load_job.is_some() {
        app.poll_menu_load();
        assert!(Instant::now() < deadline, "front loader timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn proof(app: &App, name: &str) {
    let Some(dir) = std::env::var_os("OPENYR_FRONT_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
    app.compose(&mut frame, WIN_W, WIN_H);
    std::fs::write(
        dir.join(format!("{name}.png")),
        yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{name}.txt")),
        format!(
            "page={:?}\nfront={}\nsim={:?}\nmovie={:?}\n",
            app.menu.page,
            app.menu.front,
            app.session
                .as_ref()
                .map(|s| (s.sim.tick(), s.sim.state_hash())),
            app.movie
                .as_ref()
                .and_then(|m| m.current.as_ref())
                .map(|f| (f.index, f.sequence))
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{name}.setup.txt")),
        format!(
            "menu_options={:?}\nsession={:?}\n",
            app.menu.setup.options,
            app.session.as_ref().map(|s| (
                s.start_options,
                s.sim.credits(),
                s.sim.credits_of(yr_sim::OWNER_ENEMY),
                s.sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == yr_sim::OWNER_PLAYER)
                    .count(),
                s.sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == yr_sim::OWNER_ENEMY)
                    .count()
            ))
        ),
    )
    .unwrap();
}

#[test]
fn retail_main_menu_cancel_and_immediate_retry_enters_the_requested_match() {
    use yr_app::menu::LoadStage;
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.enter_front();
    app.menu_key_code(KeyCode::Tab, None, false);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::SinglePlayer);
    proof(&app, "retry-00-main-keyboard-focus");
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    click(&mut app, Button::Skirmish);
    assert_eq!(app.menu.loading.stage, LoadStage::Preview);
    proof(&app, "retry-01-preview-loading");
    click(&mut app, Button::Back);
    click(&mut app, Button::Skirmish);
    assert_eq!(app.menu.page, Page::Loading);
    assert_eq!(app.menu.loading.stage, LoadStage::Waiting);
    proof(&app, "retry-02-preview-waiting");
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.session.is_none());
    proof(&app, "retry-03-skirmish");
    click(&mut app, Button::Start);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Skirmish);
    app.menu
        .setup
        .set(yr_app::menu::setup::Field::Credits, 7000);
    click(&mut app, Button::Start);
    assert_eq!(app.menu.loading.stage, LoadStage::Waiting);
    proof(&app, "retry-04-match-waiting");
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut last_stage = None;
    while app.load_job.is_some() {
        app.poll_menu_load();
        if app.menu.page == Page::Loading && last_stage != Some(app.menu.loading.stage) {
            last_stage = Some(app.menu.loading.stage);
            proof(&app, &format!("retry-05-{:?}", app.menu.loading.stage));
            // Loading still accepts keyboard navigation and cancel input.
            app.menu_key_code(KeyCode::Tab, None, false);
            assert!(app.session.is_none());
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.menu.page, Page::Closed);
    assert!(!app.menu.front && app.sprites.is_some());
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.sim.credits(), 7000);
    assert_eq!(session.sim.tick(), 1);
    proof(&app, "retry-06-started-match");
}

#[test]
fn retail_skirmish_restart_replays_previous_mobile_layouts() {
    // Each folder has the original opening and a later save from the same build.
    let Some(folders) = std::env::var_os("OPENYR_PREVIOUS_OPENINGS") else {
        return;
    };
    let root = retail_directory();
    for folder in std::env::split_paths(&folders) {
        for mcv in ["AMCV", "SMCV", "PCV"] {
            let path = folder.join(mcv);
            let mut app = new_app(root.to_string_lossy().into(), "XMP29U2.MAP".into(), 1);
            app.open_menu(Page::Pause);
            app.start_menu_load(Some(path.join("turn-13.oyrsave")));
            wait(&mut app);
            assert_eq!(app.session.as_ref().unwrap().sim.tick(), 14);
            app.open_menu(Page::Abort);
            click(&mut app, Button::Restart);
            wait(&mut app);
            let game = app.session.as_ref().unwrap();
            assert_eq!(game.sim.tick(), 1);
            assert!(
                yr_app::snapshot::encode(game).unwrap()
                    == std::fs::read(path.join("start.oyrsave")).unwrap()
            );
            eprintln!("{mcv} restart restored the original tick 1 save");
        }
    }
}

#[test]
fn retail_skirmish_settings_start_save_restore_and_restart_both_participants() {
    use yr_app::{menu::setup::Field, session::StartOptions};
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let temp = std::env::temp_dir().join(format!("openyr-setup-options-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.join("Settings.oyrsave");
    app.preferences_path = Some(temp.join("interface.json"));
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    app.menu_key_code(KeyCode::Tab, None, false);
    assert_eq!(app.menu.setup.focus, Some(Field::Credits));
    app.menu_key_code(KeyCode::Home, None, false);
    app.menu_key_code(KeyCode::Tab, None, false);
    assert_eq!(app.menu.setup.focus, Some(Field::Units));
    app.menu_key_code(KeyCode::Home, None, false);
    assert_eq!(
        (
            app.menu.setup.value(Field::Credits),
            app.menu.setup.value(Field::Units)
        ),
        (5000, 0)
    );
    proof(&app, "setup-minimum-controls");
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    // A real mouse press selects a value; grabbing its thumb preserves it.
    app.cursor = (
        layout.origin.0 + 450.0 * layout.scale,
        layout.origin.1 + 350.0 * layout.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.setup.value(Field::Units), 6);
    let options = StartOptions {
        credits: Some(5000),
        units: Some(6),
        ..Default::default()
    };
    assert_eq!(app.menu.setup.options, options);
    let thumb = app.menu.setup.thumb_x(Field::Units);
    app.menu.setup.press(Field::Units, thumb + 6);
    app.menu.setup.drag_to(thumb + 6);
    assert_eq!(
        app.menu.setup.value(Field::Units),
        6,
        "grabbing a thumb cannot change its value"
    );
    app.cancel_pointer_action();
    assert!(app.menu.setup.drag.is_none());
    proof(&app, "setup-configured-controls");
    click(&mut app, Button::Start);
    wait(&mut app);
    let assert_setup = |app: &App| {
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.start_options, options);
        assert_eq!(s.sim.credits(), 5000);
        assert_eq!(s.sim.credits_of(yr_sim::OWNER_ENEMY), 5000);
        for owner in [yr_sim::OWNER_PLAYER, yr_sim::OWNER_ENEMY] {
            assert!(s.match_config.mobile_start);
            assert_eq!(s.sim.units().iter().filter(|u| u.owner == owner).count(), 7);
            assert!(s.sim.buildings().iter().all(|b| b.owner != owner));
        }
    };
    assert_setup(&app);
    let initial_hash = app.session.as_ref().unwrap().sim.state_hash();
    let seed = app.session.as_ref().unwrap().seed();
    proof(&app, "setup-configured-match-tick1");
    app.escape_command_or_pause();
    click(&mut app, Button::Save);
    app.menu.name = "Settings".into();
    click(&mut app, Button::Save);
    let path = app.save_path.clone();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 4);
    app.menu_key_code(KeyCode::Escape, None, false);
    click(&mut app, Button::Abort);
    click(&mut app, Button::MainMenu);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Load);
    let index = app.menu.slots.iter().position(|s| s.path == path).unwrap();
    app.menu.select_slot(index);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    wait(&mut app);
    assert_setup(&app);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    proof(&app, "setup-restored-match-tick1");
    let mut bad = bytes;
    let length = usize::from(u16::from_le_bytes(bad[37..39].try_into().unwrap()));
    bad[39 + length] = 4;
    let bad_path = temp.join("Broken.oyrsave");
    std::fs::write(&bad_path, bad).unwrap();
    app.open_menu(Page::Load);
    let index = app
        .menu
        .slots
        .iter()
        .position(|s| s.path == bad_path)
        .unwrap();
    app.menu.select_slot(index);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    wait(&mut app);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_setup(&app);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    proof(&app, "setup-invalid-save-preserves-match");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(index));
    assert_eq!(app.menu.slots[index].path, bad_path);
    click(&mut app, Button::Back);
    click(&mut app, Button::Abort);
    click(&mut app, Button::Restart);
    wait(&mut app);
    assert_setup(&app);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    assert_eq!(app.session.as_ref().unwrap().seed(), seed);
    proof(&app, "setup-restarted-match-tick1");
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    assert_eq!(app.menu.setup.options, options);
    proof(&app, "setup-returned-controls");
    click(&mut app, Button::Start);
    wait(&mut app);
    assert_setup(&app);
    assert_ne!(app.session.as_ref().unwrap().seed(), seed);
    app.enter_front();
    let legacy_options = StartOptions {
        shared_forces: false,
        ..Default::default()
    };
    let old = yr_app::session::load_with_options(
        directory.to_str().unwrap(),
        "EB1.MMX",
        42,
        legacy_options,
    )
    .unwrap();
    let legacy_hash = old.sim.state_hash();
    let mut circular = old.sim.clone();
    circular.enable_exploration(old.sim.exploration_sight().unwrap().to_vec());
    let mut before_turns = circular.clone();
    before_turns.set_vehicle_turn_rates(old.sim.vehicle_turn_rates().map(<[u8]>::to_vec));
    assert_eq!(before_turns.state_hash(), 0xb4b2fe2ce34ce347);
    before_turns.set_vehicle_turn_rates(None);
    assert_eq!(before_turns.state_hash(), 0xad0139528708af48);
    assert_eq!(
        circular.state_hash(),
        0x8b8f2f7caffd94b3,
        "a three-guard match with circular sight retains its historical hash"
    );
    let path = temp.join("Legacy.oyrsave");
    yr_app::snapshot::save(&old, &path).unwrap();
    let legacy = yr_app::snapshot::load_from_menu(directory.to_str().unwrap(), "EB1.MMX", &path)
        .unwrap()
        .0;
    assert_eq!(legacy.sim.state_hash(), legacy_hash);
    assert_eq!(
        yr_app::snapshot::encode(&legacy).unwrap(),
        std::fs::read(&path).unwrap(),
        "the current legacy profile round-trips complete saved bytes"
    );
    assert_eq!(legacy.start_options, legacy_options);
    assert_eq!(
        legacy
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == yr_sim::OWNER_ENEMY)
            .count(),
        3
    );
    if let Some(folder) = std::env::var_os("OPENYR_LEGACY_SETUP_PROOF") {
        for name in ["EB1-v1.oyrsave", "EB1-v2.oyrsave"] {
            let path = PathBuf::from(&folder).join(name);
            let bytes = std::fs::read(&path).unwrap();
            let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
            let payload = match version {
                1 => 37,
                2 => 39 + usize::from(u16::from_le_bytes(bytes[37..39].try_into().unwrap())),
                _ => panic!("expected a historical version-1/2 fixture"),
            };
            let payload = &bytes[payload..];
            let raw = yr_sim::Sim::from_save_bytes(payload).unwrap();
            let original: serde_json::Value = serde_json::from_slice(&payload[12..]).unwrap();
            let rewritten = raw.save_bytes().unwrap();
            let migrated: serde_json::Value = serde_json::from_slice(&rewritten[12..]).unwrap();
            assert!(original["rng"].get("state").is_some());
            assert!(migrated["rng"].get("scenario").is_some());
            for field in ["tick", "units", "buildings", "terrain", "exploration"] {
                assert_eq!(original.get(field), migrated.get(field), "{field}");
            }
            let error =
                yr_app::snapshot::load_from_menu(directory.to_str().unwrap(), "EB1.MMX", &path)
                    .err()
                    .expect("pre-correction EB1 setup must be rejected");
            assert!(error.contains("map, rules or engine setup"), "{error}");
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            println!("Pre-correction {name} rejected; source file and raw snapshot retained.");
        }
    }
    println!("Configured credits=5000 units=6 for both owners; tick1 hash={initial_hash:016x}; fresh legacy-profile EB1 seed42 hash={legacy_hash:016x}; saved state retained.");
    drop(app);
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn retail_front_recovery_messages_wrap_scroll_and_return_through_actual_handlers() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.enter_front();
    assert_eq!(
        app.menu.page,
        Page::Main,
        "retail front menu did not initialize"
    );
    for (name, text) in [
        ("recovery-short", "Unable to load this match.".into()),
        (
            "recovery-multiline",
            "The saved match is incompatible.\n\nReturn to setup and try another saved match in OpenYR.".into(),
        ),
        (
            "recovery-long",
            format!(
                "{}\nThe current match is safe. Return to setup to continue in OpenYR.",
                "This saved match uses a different map or rules setup. OpenYR could not load it. ".repeat(35)
            ),
        ),
        ("recovery-token", format!("Missing asset:\n{}\nReturn to setup.", "W界é".repeat(400))),
    ] {
        app.menu.message(text.clone(), Page::Load);
        proof(&app, name);
        app.menu_key_code(KeyCode::End, None, false);
        let end = app.menu.message_scroll;
        if name == "recovery-long" || name == "recovery-token" {
            assert!(end > 0);
            proof(&app, &format!("{name}-end"));
            app.menu_key_code(KeyCode::ArrowUp, None, false);
            assert_eq!(app.menu.message_scroll, end - 1);
            app.menu_scroll(1);
            assert_eq!(app.menu.message_scroll, end);
            app.menu_key_code(KeyCode::PageUp, None, true);
            assert_eq!(app.menu.message_scroll, end.saturating_sub(10));
            app.menu_key_code(KeyCode::PageDown, None, true);
            assert_eq!(app.menu.message_scroll, end);
        } else {
            assert_eq!(end, 0);
        }
        app.menu_key_code(KeyCode::Home, None, false);
        assert_eq!(app.menu.message_scroll, 0);
        app.menu_key_code(KeyCode::ArrowDown, None, true);
        assert_eq!(app.menu.message_scroll, end.min(1));
        app.menu_key_code(KeyCode::Tab, None, false);
        assert!(app.menu.keyboard_focus);
        assert!(matches!(&app.menu.page, Page::Message { text: actual, .. } if actual == &text));
        assert!(app.session.is_none() && app.pending.is_empty());
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(3600)));
        if name == "recovery-long" {
            app.menu_key_code(KeyCode::Escape, None, false);
        } else if name == "recovery-multiline" {
            app.menu_key_code(KeyCode::Enter, None, false);
        } else {
            click(&mut app, Button::Back);
        }
        assert_eq!(app.menu.page, Page::Load);
        assert_eq!(app.menu.message_scroll, 0);
    }
}

#[test]
fn skirmish_name_edits_show_the_visible_suffix() {
    use yr_app::menu::setup::Field;
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        for row in 0..2 {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.open_menu(Page::Skirmish);
            let other_name = app.menu.setup.config.players[1 - row].name.clone();
            let field = Field::Name(row);
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, _, _) = field.rect();
            app.pointer_moved((
                layout.origin.0 + f64::from(x + 8) * layout.scale,
                layout.origin.1 + f64::from(y + 8) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.setup.focus, Some(field));
            assert!(app.menu.setup.name_selected, "click selects the whole name");
            let key = |app: &mut App, code, value| {
                app.keyboard_input(
                    PhysicalKey::Code(code),
                    ElementState::Pressed,
                    value,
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
            };
            let frame = |app: &App| {
                let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
                app.compose(&mut pixels, size.0, size.1);
                pixels
            };
            let name = format!("{}-界-tail", "W".repeat(21));
            key(&mut app, KeyCode::KeyW, Some(&name));
            assert_eq!(app.menu.setup.config.players[row].name, name);
            assert!(!app.menu.setup.name_selected);
            let before = frame(&app);
            let capture = size == (WIN_W, WIN_H) && row == 0;
            if capture {
                proof(&app, "skirmish-name-01-before");
            }
            key(&mut app, KeyCode::KeyZ, Some("Z"));
            assert_eq!(app.menu.setup.config.players[row].name, format!("{name}Z"));
            let visible_edit = frame(&app) != before;
            println!("{size:?}, row {row}: appended Z changed the editor pixels: {visible_edit}");
            assert!(
                visible_edit,
                "the last typed character must affect the drawn editor"
            );
            if capture {
                proof(&app, "skirmish-name-02-appended");
            }
            key(&mut app, KeyCode::Backspace, None);
            assert_eq!(app.menu.setup.config.players[row].name, name);
            assert!(
                frame(&app) == before,
                "backspace restores the previous visible suffix"
            );
            assert_eq!(app.menu.setup.config.players[1 - row].name, other_name);
            assert!(app.menu.setup.config.validate().is_ok());
            assert!(app.session.is_none() && app.load_job.is_none());
        }
    }
}

#[test]
fn skirmish_game_speed_shows_keyboard_focus() {
    use yr_app::menu::setup::Field;

    for size in [(640, 480), (643, 481), (800, 600), (WIN_W, WIN_H)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let press = |app: &mut App, code| {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
            }
        };
        let has_cue = |app: &App| {
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            let x = (layout.origin.0 + 470.0 * layout.scale).ceil() as usize;
            // Check the interior bottom of the speed control at the native menu scale.
            (0..size.1).any(|y| {
                let at = (y as usize * size.0 as usize + x) * 4;
                layout
                    .local((x as f64, f64::from(y)))
                    .is_some_and(|(_, y)| (304..306).contains(&y))
                    && frame[at..at + 4] == [248, 252, 0, 255]
            })
        };
        let fields = app.menu.setup.active_fields();
        let speed_index = fields
            .iter()
            .position(|&field| field == Field::Speed)
            .unwrap();
        for _ in 0..speed_index {
            press(&mut app, KeyCode::Tab);
        }
        assert_eq!(app.menu.setup.focus, Some(Field::Superweapons));
        assert!(!has_cue(&app));
        if size == (WIN_W, WIN_H) {
            proof(&app, "speed-focus-01-superweapons");
        }
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.menu.setup.focus, Some(Field::Speed));
        assert!(
            has_cue(&app),
            "Game Speed has no visible focus cue at {size:?}"
        );
        if size == (WIN_W, WIN_H) {
            proof(&app, "speed-focus-02-game-speed");
        }
        let speed = app.menu.setup.config.speed;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.menu.setup.popup.unwrap().field, Field::Speed);
        press(&mut app, KeyCode::Escape);
        assert!(app.menu.setup.popup.is_none());
        assert!(has_cue(&app));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.menu.setup.focus, None);
        assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Start);
        assert!(!has_cue(&app));
        assert_eq!(app.menu.setup.config.speed, speed);
        assert!(app.session.is_none() && app.load_job.is_none());
    }
    println!("Game Speed focus draws at four framebuffer sizes and clears when Tab reaches Start.");
}

#[test]
fn skirmish_credit_slider_reaches_unaligned_map_endpoints() {
    use yr_app::menu::setup::{Field, Profile};
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for (max, increment) in [(9530, 100), (9530, 10_000), (10_000, 100)] {
            let rules = yr_formats::IniFile::parse(&format!(
                "[MultiplayerDialogSettings]\nMinMoney=5000\nMaxMoney={max}\nMoney=5000\nMoneyIncrement={increment}\n"
            ));
            let mut app = new_app(String::new(), String::new(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.open_menu(Page::Skirmish);
            app.menu.setup.update_profile(Profile::from_ini(&rules));
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let move_to = |app: &mut App, x: f64| {
                app.pointer_moved((
                    layout.origin.0 + (x + 0.5) * layout.scale,
                    layout.origin.1 + 324.5 * layout.scale,
                ));
            };
            let button = |app: &mut App, state| app.pointer_button(state, MouseButton::Left);
            let value = |app: &App| app.menu.setup.value(Field::Credits);
            let capture = size == (1280, 800) && max == 9530 && increment == 100;
            if capture {
                proof(&app, "credit-01-minimum");
            }

            move_to(&mut app, 479.0);
            button(&mut app, ElementState::Pressed);
            button(&mut app, ElementState::Released);
            println!(
                "{size:?} increment {increment} right-edge click: {}",
                value(&app)
            );
            assert_eq!(value(&app), max);
            if capture {
                proof(&app, "credit-02-track-maximum");
            }

            move_to(&mut app, 477.0);
            button(&mut app, ElementState::Pressed);
            assert_eq!(value(&app), max, "grabbing the thumb retains the value");
            move_to(&mut app, 411.0);
            assert_eq!(value(&app), 5000, "reverse drag reaches the exact minimum");
            button(&mut app, ElementState::Released);
            if capture {
                proof(&app, "credit-03-drag-minimum");
            }

            button(&mut app, ElementState::Pressed);
            move_to(&mut app, 444.0);
            if increment == 100 {
                let expected = if max == 9530 { 7300 } else { 7500 };
                assert_eq!(value(&app), expected, "interior drag retains rounding");
            }
            move_to(&mut app, 477.0);
            assert_eq!(value(&app), max, "forward drag reaches the exact maximum");
            button(&mut app, ElementState::Released);
            assert_eq!(app.menu.setup.options.credits, Some(max));
            assert!(app.menu.setup.drag.is_none());
            assert!(app.session.is_none() && app.load_job.is_none());
        }
    }
}

#[test]
fn skirmish_disabled_dropdown_rows_keep_the_popup_open() {
    use yr_app::menu::setup::Field;

    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        let mut starts = [None; 8];
        starts[1] = Some((2, 3));
        starts[4] = Some((6, 7));
        app.menu.setup.set_starts(&starts, [false; 8]);
        app.menu.setup.set(Field::Start(1), 5);
        app.menu.setup.set(Field::Color(1), 1);
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let click_local = |app: &mut App, x: i32, y: i32| {
            app.pointer_moved((
                layout.origin.0 + (f64::from(x) + 0.5) * layout.scale,
                layout.origin.1 + (f64::from(y) + 0.5) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        };
        let render = |app: &App| {
            let (w, h) = size;
            let mut frame = vec![0; (w * h * 4) as usize];
            app.compose(&mut frame, w, h);
            frame
        };

        for (field, disabled, enabled) in [
            (Field::Color(0), &[1][..], 2),
            (Field::Start(0), &[1, 5][..], 2),
        ] {
            let before = app.menu.setup.config.clone();
            let (x, y, _, _) = field.rect();
            click_local(&mut app, x + 4, y + 4);
            let original = app.menu.setup.popup.unwrap();
            let open = render(&app);
            let (x, y, _, _) = app.menu.setup.popup_rect().unwrap();
            for &index in disabled {
                assert!(!app.menu.setup.available(field, index));
                click_local(&mut app, x + 8, y + index as i32 * 22 + 8);
                let popup = app
                    .menu
                    .setup
                    .popup
                    .expect("a disabled row must leave the popup open");
                assert_eq!((popup.field, popup.selected), (field, original.selected));
                assert_eq!(app.menu.setup.config, before);
                assert!(render(&app) == open, "{size:?} {field:?} row {index}");
            }
            if size == (WIN_W, WIN_H) && field == Field::Start(0) {
                proof(&app, "disabled-dropdown-open");
            }
            click_local(&mut app, x + 8, y + enabled * 22 + 8);
            assert!(app.menu.setup.popup.is_none());
            assert_eq!(app.menu.setup.value(field), i64::from(enabled));
            assert_eq!(app.menu.setup.config.players[1], before.players[1]);
            assert!(render(&app) != open);
            if size == (WIN_W, WIN_H) && field == Field::Start(0) {
                proof(&app, "enabled-dropdown-chosen");
            }

            let (x, y, _, _) = field.rect();
            click_local(&mut app, x + 4, y + 4);
            assert!(app.menu.setup.popup.is_some());
            click_local(&mut app, 660, 253);
            assert!(app.menu.setup.popup.is_none());
            assert_eq!(app.menu.page, Page::Skirmish);
            assert!(app.load_job.is_none());
        }
    }
    println!("Disabled color and start rows preserve the popup, highlight and match setup at three sizes. Available rows select normally, and dismissal over Start is consumed.");
}

#[test]
fn skirmish_popup_home_and_end_move_highlight_before_commit() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::setup::Field;
    let mut app = new_app(String::new(), String::new(), 1);
    app.menu.front = true;
    app.open_menu(Page::Skirmish);
    let press = |app: &mut App, key| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(key), state, None, false, false);
        }
    };

    let mut starts = [None; 8];
    starts[1] = Some((2, 3));
    starts[4] = Some((6, 7));
    app.menu.setup.set_starts(&starts, [false; 8]);
    app.menu.setup.set(Field::Start(1), 5);
    app.menu.setup.focus = Some(Field::Start(0));
    let original = app.menu.setup.config.clone();
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.setup.popup.unwrap().selected, 0);
    proof(&app, "popup-01-start-auto");

    for modifier in [ModifiersState::ALT, ModifiersState::SUPER] {
        app.modifiers_changed(modifier);
        press(&mut app, KeyCode::End);
        assert_eq!(app.menu.setup.popup.unwrap().selected, 0);
    }
    app.modifiers_changed(ModifiersState::empty());
    press(&mut app, KeyCode::End);
    println!(
        "End highlighted start {} while player start stayed Auto",
        app.menu.setup.popup.unwrap().selected
    );
    assert_eq!(app.menu.setup.popup.unwrap().selected, 2);
    assert_eq!(app.menu.setup.config, original);
    proof(&app, "popup-02-start-last-free");
    press(&mut app, KeyCode::Home);
    assert_eq!(app.menu.setup.popup.unwrap().selected, 0);
    press(&mut app, KeyCode::ArrowUp);
    assert_eq!(
        app.menu.setup.popup.unwrap().selected,
        2,
        "arrows still wrap"
    );

    press(&mut app, KeyCode::Escape);
    assert!(app.menu.setup.popup.is_none());
    assert_eq!(app.menu.setup.config, original);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.setup.config.players[0].start, Some(1));
    assert_eq!(app.menu.setup.config.players[1], original.players[1]);
    assert!(app.menu.setup.popup.is_none());

    app.menu.setup.focus = Some(Field::Color(1));
    app.menu.setup.set(Field::Color(1), 4);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Home);
    assert_eq!(app.menu.setup.popup.unwrap().selected, 1);
    assert_eq!(app.menu.setup.config.players[1].color, 4);
    press(&mut app, KeyCode::Escape);
    app.menu.setup.set(Field::Color(0), 7);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::End);
    assert_eq!(app.menu.setup.popup.unwrap().selected, 6);
    press(&mut app, KeyCode::Enter);
    // Purple is the last free row and keeps its saved ID.
    assert_eq!(app.menu.setup.config.players[1].color, 5);
    assert_eq!(app.menu.setup.config.players[0].color, 7);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.session.is_none() && app.load_job.is_none() && app.pending.is_empty());
    println!("Popup endpoints skip missing starts and occupied colors. Escape cancels and Enter commits the highlighted choice.");
}

#[test]
fn skirmish_home_and_end_skip_unavailable_values() {
    use yr_app::menu::setup::Field;
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        let press = |app: &mut App, key| {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(key), state, None, false, false);
            }
        };

        // The other player owns the highest authored start. Indices stay sparse.
        let mut starts = [None; 8];
        starts[1] = Some((2, 3));
        starts[4] = Some((6, 7));
        app.menu.setup.set_starts(&starts, [false; 8]);
        app.menu.setup.set(Field::Start(1), 5);
        app.menu.setup.focus = Some(Field::Start(0));
        let opponent = app.menu.setup.config.players[1].clone();
        if size == (1280, 800) {
            proof(&app, "endpoints-01-start-auto");
        }
        press(&mut app, KeyCode::End);
        println!(
            "{size:?} End with a sparse start list: {}",
            app.menu.setup.value(Field::Start(0))
        );
        assert_eq!(app.menu.setup.config.players[0].start, Some(1));
        assert_eq!(app.menu.setup.config.players[1], opponent);
        if size == (1280, 800) {
            proof(&app, "endpoints-02-start-last-free");
        }
        press(&mut app, KeyCode::Home);
        assert_eq!(app.menu.setup.config.players[0].start, None);

        app.menu.setup.focus = Some(Field::Color(1));
        app.menu.setup.set(Field::Color(1), 4);
        press(&mut app, KeyCode::Home);
        assert_eq!(app.menu.setup.value(Field::Color(1)), 1);
        assert_eq!(app.menu.setup.value(Field::Color(0)), 0);

        app.menu.setup.set(Field::Color(0), 7);
        press(&mut app, KeyCode::End);
        assert_eq!(app.menu.setup.value(Field::Color(1)), 6);
        assert_eq!(app.menu.setup.value(Field::Color(0)), 7);
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(
            app.menu.setup.value(Field::Color(1)),
            6,
            "arrows do not wrap"
        );
        app.menu.setup.set(Field::Color(0), 5);
        press(&mut app, KeyCode::ArrowLeft);
        assert_eq!(
            app.menu.setup.value(Field::Color(1)),
            4,
            "arrows skip reserved values"
        );
        assert_eq!(app.menu.setup.value(Field::Color(0)), 5);

        app.menu.setup.focus = Some(Field::Team(0));
        app.menu.setup.set(Field::Team(1), 4);
        press(&mut app, KeyCode::End);
        assert_eq!(app.menu.setup.value(Field::Team(0)), 3);
        assert_eq!(app.menu.setup.value(Field::Team(1)), 4);
        press(&mut app, KeyCode::Home);
        assert_eq!(app.menu.setup.value(Field::Team(0)), 0);

        assert!(app.menu.setup.config.validate().is_ok());
        assert!(app.menu.setup.popup.is_none());
        assert_eq!(app.menu.page, Page::Skirmish);
        assert!(app.session.is_none() && app.load_job.is_none() && app.pending.is_empty());
    }
    println!("Home and End reach available starts, colors and teams at three viewport sizes. Arrow stepping and the other participant remain intact.");
}

#[test]
fn skirmish_closed_country_keys_reach_yuri_in_both_rows() {
    use winit::keyboard::ModifiersState;
    use yr_app::{match_config::Country, menu::setup::Field};

    let key = |app: &mut App, code, state, repeat| {
        app.keyboard_input(PhysicalKey::Code(code), state, None, repeat, false);
    };
    let cases = [
        (Country::America, KeyCode::End, Country::Yuri),
        (Country::Russia, KeyCode::ArrowRight, Country::Yuri),
        (Country::Yuri, KeyCode::ArrowLeft, Country::Russia),
        (Country::Yuri, KeyCode::ArrowRight, Country::Yuri),
        (Country::Yuri, KeyCode::Home, Country::America),
    ];
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        for row in 0..2 {
            app.menu.setup.focus = Some(Field::Country(row));
            for (initial, code, expected) in cases {
                app.menu.setup.config.players[row].country = initial;
                let before = app.menu.setup.config.clone();
                for modifiers in [ModifiersState::ALT, ModifiersState::SUPER] {
                    app.modifiers_changed(modifiers);
                    key(&mut app, code, ElementState::Pressed, false);
                    assert_eq!(app.menu.setup.config, before);
                    app.modifiers_changed(ModifiersState::empty());
                    key(&mut app, code, ElementState::Pressed, true);
                    assert_eq!(app.menu.setup.config, before);
                    key(&mut app, code, ElementState::Released, false);
                }
                key(&mut app, code, ElementState::Pressed, false);
                key(&mut app, code, ElementState::Released, false);
                let mut after = before;
                after.players[row].country = expected;
                assert_eq!(
                    app.menu.setup.config.players[row].country, expected,
                    "{size:?} row {row}, {code:?} from {initial:?}"
                );
                assert_eq!(app.menu.setup.config, after);
                assert_eq!(app.menu.setup.focus, Some(Field::Country(row)));
                assert!(app.menu.setup.popup.is_none());
            }
        }
        assert_eq!(app.menu.page, Page::Skirmish);
        assert!(app.session.is_none() && app.load_job.is_none() && app.pending.is_empty());
    }
    println!("Both closed country fields reach Yuri at three sizes. Alt/Super and stale repeats preserve the selected values.");
}

#[test]
fn skirmish_uses_terrain_when_an_authored_preview_is_invalid() {
    use crate::menu_flow::Scratch;
    use yr_app::menu::setup::Field;

    let scratch = Scratch::new();
    let terrain = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n\
        [IsoMapPack5]\n1=EwAPACABAAEAAAAAAAAAAAAAAAARAAA=\n\
        [MultiplayerDialogSettings]\nMoney=6100\n[Waypoints]\n0=1001\n7=2002\n";
    let invalid_thumbnail = "[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=invalid!\n";
    for (name, map) in [
        ("CORRUPT.MAP", format!("{terrain}{invalid_thumbnail}")),
        ("PLAIN.MAP", terrain.to_owned()),
        (
            "AUTHORED.MAP",
            format!(
                "{terrain}[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n"
            ),
        ),
        (
            "BROKEN.MAP",
            format!(
                "{}{invalid_thumbnail}",
                terrain.replace("TEMPERATE", "UNKNOWN")
            ),
        ),
    ] {
        std::fs::write(scratch.0.join(name), map).unwrap();
    }
    let mut palette = vec![0; 768];
    palette[3..6].copy_from_slice(&[10, 42, 20]);
    let mut tile = Vec::new();
    for value in [1u32, 1, 60, 30, 20] {
        tile.extend(value.to_le_bytes());
    }
    tile.extend([0; 52]);
    tile[61] = 13;
    tile.extend([1; 900]);
    for (name, bytes) in [
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".as_slice(),
        ),
        ("RULESMD.INI", b"[General]\n"),
        ("ARTMD.INI", b"[General]\n"),
        ("ISOTEM.PAL", &palette),
        ("CLEAR01.TEM", &tile),
    ] {
        std::fs::write(scratch.0.join(name), bytes).unwrap();
    }
    let directory = scratch.0.to_str().unwrap();
    let plain = yr_app::frontend::load_preview(directory, "PLAIN.MAP", 1).unwrap();
    assert!(!plain.authored);
    assert_eq!(plain.generated_start_pixels[0], Some((120, 215)));
    assert_eq!(plain.generated_start_pixels[7], None);
    for scale in [2, 4] {
        let scaled = yr_app::frontend::load_preview(directory, "PLAIN.MAP", scale).unwrap();
        assert_eq!(
            scaled.generated_start_pixels[0],
            Some((120 / scale, 215 / scale))
        );
        assert_eq!(scaled.generated_start_pixels[7], None);
    }
    assert_eq!(
        plain
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[1] != 0)
            .count(),
        900
    );
    let external = Scratch::new();
    let path = external.0.join("EXTERNAL.MAP");
    std::fs::write(&path, terrain).unwrap();
    let mut assets = yr_assets::AssetFs::open(&scratch.0).unwrap();
    let map = {
        let raw = assets.read_map(path.to_str().unwrap()).unwrap();
        yr_formats::MapFile::parse(std::str::from_utf8(&raw).unwrap()).unwrap()
    };
    assets.set_theater(yr_assets::Theater::Temperate);
    std::fs::remove_file(&path).unwrap();
    let reused = yr_render::render_parsed_map_with_cancel(
        &mut assets,
        &map,
        path.to_str().unwrap(),
        1,
        yr_render::MapLayers::Full,
        &|| false,
    )
    .unwrap();
    assert_eq!((reused.width, reused.height), (plain.width, plain.height));
    assert_eq!(reused.rgba, plain.rgba);
    println!("The parsed external map and mounted theater rendered identical pixels after the source file was removed.");

    let protected = scratch.0.join("protected.oyrsave");
    std::fs::write(&protected, b"protected save").unwrap();
    let mut app = new_app(directory.into(), "CORRUPT.MAP".into(), 1);
    app.save_path = protected.clone();
    app.menu.front = true;
    app.menu.maps.entries = ["CORRUPT", "AUTHORED", "BROKEN"]
        .into_iter()
        .map(|title| yr_app::menu::maps::MapChoice {
            asset: format!("{title}.MAP"),
            title: title.into(),
        })
        .collect();
    app.open_menu(Page::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    println!(
        "Initial map with damaged thumbnail reached {:?}",
        app.menu.page
    );
    assert_eq!(app.menu.page, Page::Skirmish);
    let generated = app.front_preview.as_ref().unwrap();
    assert!(!generated.authored);
    assert_eq!(
        (generated.width, generated.height),
        (plain.width, plain.height)
    );
    assert_eq!(generated.rgba, plain.rgba);
    assert_eq!(app.menu.setup.value(Field::Credits), 6100);
    assert_eq!(app.menu.setup.starts[0], Some((1, 1)));
    let check_marker = |app: &App, (x, y): (usize, usize)| {
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        let at = (y * 800 + x) * 4;
        assert_eq!(
            &frame[at..at + 4],
            &[88, 100, 112, 255],
            "{:?} start marker border at ({x}, {y})",
            app.menu.page,
        );
    };
    check_marker(&app, (708, 121));
    proof(&app, "thumbnail-01-generated-skirmish");

    let settle = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.chooser_job.is_some() {
            app.poll_front_presentation();
            assert!(Instant::now() < deadline, "map preview did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    click(&mut app, Button::ChooseMap);
    settle(&mut app);
    assert_eq!(app.menu.maps.ready, Some(0));
    assert_eq!(app.chooser_preview.as_ref().unwrap().rgba, plain.rgba);
    check_marker(&app, (708, 122));
    println!("Both generated preview surfaces drew start 1. The missing start 8 tile stayed unmarked at scales 1, 2 and 4.");
    proof(&app, "thumbnail-02-generated-chooser");
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    settle(&mut app);
    let authored = app.chooser_preview.as_ref().unwrap();
    assert!(authored.authored);
    assert_eq!(authored.rgba, [10, 20, 30, 255].repeat(4));

    app.menu_key_code(KeyCode::ArrowDown, None, false);
    settle(&mut app);
    let error = app.menu.maps.error.as_ref().unwrap();
    println!("Thumbnail and terrain error: {error}");
    assert!(error.starts_with("Could not render terrain: unknown theater UNKNOWN"));
    assert!(error.contains("Invalid map thumbnail"));
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    proof(&app, "thumbnail-03-unavailable-terrain");
    app.menu_key_code(KeyCode::Home, None, false);
    settle(&mut app);
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "CORRUPT.MAP");
    assert_eq!(app.save_path, protected);
    assert_eq!(std::fs::read(&protected).unwrap(), b"protected save");
    assert!(app.session.is_none() && app.load_job.is_none());
}

const BATTLE_PREVIEW_MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n\
[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n\
[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n";

#[test]
fn short_game_checkbox_shows_mouse_toggles_without_art() {
    use yr_app::menu::setup::Field;

    let mut pcx = vec![0; 128];
    pcx[..4].copy_from_slice(&[0x0a, 5, 1, 8]);
    pcx[8..10].copy_from_slice(&17u16.to_le_bytes());
    pcx[10..12].copy_from_slice(&17u16.to_le_bytes());
    pcx[65] = 1;
    pcx[66..68].copy_from_slice(&18u16.to_le_bytes());
    for _ in 0..18 {
        pcx.extend([0xd2, 1]);
    }
    pcx.push(0x0c);
    let palette = pcx.len();
    pcx.resize(palette + 768, 0);
    pcx[palette + 3..palette + 6].copy_from_slice(&[64, 144, 216]);
    let mut archive = 1u16.to_le_bytes().to_vec();
    let size = (pcx.len() as u32).to_le_bytes();
    archive.extend(size);
    archive.extend(0x429d62c3u32.to_le_bytes());
    archive.extend(0u32.to_le_bytes());
    archive.extend(size);
    archive.extend(pcx);
    let authored = yr_app::frontend::Art::load(&yr_assets::AssetFs::from_files(vec![(
        "LOCALMD.MIX".into(),
        archive,
    )]));

    let render = |app: &App, name: &str| {
        proof(app, name);
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        frame
    };
    let mut observations = Vec::new();
    for (case, art) in [("fallback", Default::default()), ("authored", authored)] {
        let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
        app.front_art = art;
        app.menu.front = true;
        app.open_menu(Page::Skirmish);

        let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
        let (x, y, _, _) = Field::ShortGame.rect();
        let (x, y) = (
            x as usize + layout.origin.0 as usize,
            y as usize + layout.origin.1 as usize,
        );
        app.pointer_moved(((x + 8) as f64, (y + 9) as f64));
        let click_checkbox = |app: &mut App| {
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
        };
        let off = render(&app, &format!("{case}-off"));
        assert!(!app.menu.setup.config.short_game);
        click_checkbox(&mut app);
        assert!(app.menu.setup.config.short_game);
        let on = render(&app, &format!("{case}-on"));
        let at = (y * WIN_W as usize + x) * 4;
        let edge: [u8; 4] = off[at..at + 4].try_into().unwrap();
        let count = off
            .as_chunks::<4>()
            .0
            .iter()
            .zip(on.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .inspect(|(i, (_, b))| {
                let px = i % WIN_W as usize;
                let py = i / WIN_W as usize;
                assert!((x..x + 18).contains(&px) && (y..y + 18).contains(&py));
                assert_eq!(**b, [248, 252, 0, 255]);
            })
            .count();
        click_checkbox(&mut app);
        assert!(!app.menu.setup.config.short_game);
        assert!(render(&app, &format!("{case}-off-again")) == off);
        println!("{case} checkbox edge {edge:?}, checked mark changes {count} pixels");
        observations.push((edge, count));

        let (x, y, _, _) = Field::McvRepacks.rect();
        let x = x + layout.origin.0 as i32;
        let y = y + layout.origin.1 as i32;
        app.pointer_moved((f64::from(x + 8), f64::from(y + 9)));
        assert!(app.menu.setup.config.mcv_repacks);
        let checked = render(&app, &format!("{case}-repacks"));
        click_checkbox(&mut app);
        assert!(!app.menu.setup.config.mcv_repacks);
        assert!(!app.menu.setup.config.short_game);
        let unchecked = render(&app, &format!("{case}-no-repacks"));
        let changed = checked
            .as_chunks::<4>()
            .0
            .iter()
            .zip(unchecked.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .inspect(|(i, _)| {
                assert!((x..x + 18).contains(&(*i as i32 % WIN_W as i32)));
                assert!((y..y + 18).contains(&(*i as i32 / WIN_W as i32)));
            })
            .count();
        assert_eq!(changed, count);
    }
    assert_eq!(observations[0].0, [160, 188, 192, 255]);
    assert_eq!(observations[1].0, [64, 144, 216, 255]);
    assert!(observations[0].1 > 0);
    assert_eq!(observations[0].1, observations[1].1);
}

#[test]
fn skirmish_keeps_custom_slider_values_when_a_map_default_matches() {
    use crate::menu_flow::Scratch;
    use yr_app::menu::setup::Field;

    let scratch = Scratch::new();
    let directory = scratch.0.to_str().unwrap();
    std::fs::write(scratch.0.join("HIGH.MAP"), BATTLE_PREVIEW_MAP).unwrap();
    let low = format!(
        "{BATTLE_PREVIEW_MAP}\n[MultiplayerDialogSettings]\nMoney=7000\nMaxMoney=7000\nUnitCount=4\nMaxUnitCount=4\n"
    );
    std::fs::write(scratch.0.join("LOW.MAP"), low).unwrap();
    std::fs::write(
        scratch.0.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=HIGH\n1=LOW\n[HIGH]\nGameMode=standard\nDescription=High defaults\n[LOW]\nGameMode=standard\nDescription=Low defaults\n",
    )
    .unwrap();
    let mut app = new_app(directory.into(), "HIGH.MAP".into(), 1);
    app.enter_front();
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);

    let values = |app: &App| {
        (
            app.menu.setup.value(Field::Credits),
            app.menu.setup.value(Field::Units),
        )
    };
    let choose = |app: &mut App, key, map| {
        click(app, Button::ChooseMap);
        assert_eq!(app.menu.page, Page::ChooseMap);
        app.menu_key_code(key, None, false);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.menu.maps.ready != Some(app.menu.maps.selected) {
            app.poll_front_presentation();
            assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
            assert!(Instant::now() < deadline, "map preview did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
        click(app, Button::UseMap);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.map_name, map);
    };
    assert_eq!(values(&app), (10000, 10));
    choose(&mut app, KeyCode::End, "LOW.MAP");
    assert_eq!(
        values(&app),
        (7000, 4),
        "untouched sliders adopt the map defaults"
    );
    choose(&mut app, KeyCode::Home, "HIGH.MAP");
    assert_eq!(values(&app), (10000, 10));

    app.menu.setup.focus = Some(Field::Credits);
    app.menu_key_code(KeyCode::Home, None, false);
    for _ in 0..20 {
        app.menu_key_code(KeyCode::ArrowRight, None, false);
    }
    app.menu.setup.focus = Some(Field::Units);
    for _ in 0..6 {
        app.menu_key_code(KeyCode::ArrowLeft, None, false);
    }
    assert_eq!(values(&app), (7000, 4));
    proof(&app, "slider-01-custom");

    choose(&mut app, KeyCode::End, "LOW.MAP");
    assert_eq!(values(&app), (7000, 4));
    proof(&app, "slider-02-matching-defaults");

    let press_key = |app: &mut App, key| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(key), state, None, false, false);
        }
    };
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(app.menu.setup.focus, Some(Field::Credits));
    press_key(&mut app, KeyCode::ArrowRight);

    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    let thumb_x = app.menu.setup.thumb_x(Field::Units);
    let (_, thumb_y, _, _) = Field::Units.rect();
    let point = (
        layout.origin.0 + f64::from(thumb_x + 5) * layout.scale,
        layout.origin.1 + f64::from(thumb_y + 8) * layout.scale,
    );
    app.pointer_moved(point);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.menu.setup.drag.is_some());
    app.pointer_moved((point.0, point.1 + layout.scale));
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(values(&app), (7000, 4));
    assert_eq!(
        (app.menu.setup.options.credits, app.menu.setup.options.units),
        (Some(7000), Some(4)),
        "an endpoint key and a thumb motion within the same value preserve overrides",
    );
    proof(&app, "slider-03-no-value-change");

    choose(&mut app, KeyCode::Home, "HIGH.MAP");
    proof(&app, "slider-04-back-to-high");
    println!(
        "After unchanged endpoint and thumb input on the matching map, the original map still shows {:?}.",
        values(&app)
    );
    assert_eq!(values(&app), (7000, 4));
    assert_eq!(app.menu.setup.touched, [true, true]);
}

#[test]
fn skirmish_and_loading_name_the_map_without_changing_lookup() {
    use crate::menu_flow::Scratch;

    let scratch = Scratch::new();
    let maps = scratch
        .0
        .join("Long custom map directory")
        .join("Nested maps");
    std::fs::create_dir_all(&maps).unwrap();
    let external = maps.join("Mesa.MAP");
    std::fs::write(&external, BATTLE_PREVIEW_MAP).unwrap();
    let install = scratch.0.join("install");
    std::fs::create_dir(&install).unwrap();
    std::fs::write(install.join("INSTALLED.MAP"), BATTLE_PREVIEW_MAP).unwrap();
    std::fs::write(
        install.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=INSTALLED\n[INSTALLED]\nGameMode=standard\nDescription=Catalog Battle\n",
    )
    .unwrap();

    let render = |app: &App| {
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        frame
    };
    for (case, reference, title) in [
        ("external", external.to_str().unwrap(), "Mesa.MAP"),
        ("installed", "installed.map", "Catalog Battle"),
    ] {
        let mut app = new_app(install.to_str().unwrap().into(), reference.into(), 1);
        app.enter_front();
        click(&mut app, Button::Back);
        click(&mut app, Button::SinglePlayer);
        click(&mut app, Button::Skirmish);
        assert_eq!(app.menu.page, Page::Loading);
        assert_eq!(app.menu.loading.map_name, reference);
        let preview_name = app.menu.loading.name.clone();
        proof(&app, &format!("{case}-01-preview-loading"));
        wait(&mut app);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert!(app.front_preview.as_ref().unwrap().authored);
        proof(&app, &format!("{case}-02-skirmish"));

        let actual = render(&app);
        app.menu.map_name = title.into();
        let expected = render(&app);
        app.menu.map_name = reference.into();
        click(&mut app, Button::Start);
        assert_eq!(app.menu.page, Page::Loading);
        assert!(app.menu.loading.battle);
        assert_eq!(app.menu.loading.map_name, reference);
        let battle_name = app.menu.loading.name.clone();
        proof(&app, &format!("{case}-03-battle-loading"));
        click(&mut app, Button::Back);
        wait(&mut app);

        println!("{case}: preview label {preview_name:?}, battle label {battle_name:?}");
        assert_eq!(preview_name, title);
        assert_eq!(battle_name, title);
        assert!(actual == expected, "Skirmish should render {title:?}");
        assert_eq!(app.map_name, reference);
        assert_eq!(app.menu.map_name, reference);
    }
}

#[test]
fn preview_loading_keeps_distinguishing_map_title_suffixes() {
    let scratch = crate::menu_flow::Scratch::new();
    let prefix = "Community Skirmish ".repeat(5);
    let north = format!("{prefix}North Pass");
    let south = format!("{prefix}South Pass");
    let catalog = format!(
        "[MultiMaps]\n0=NORTH\n1=SOUTH\n[NORTH]\nGameMode=standard\nDescription={north}\n[SOUTH]\nGameMode=standard\nDescription={south}\n"
    );
    std::fs::write(scratch.0.join("MISSIONSMD.PKT"), catalog).unwrap();
    for asset in ["NORTH.MAP", "SOUTH.MAP"] {
        std::fs::write(scratch.0.join(asset), BATTLE_PREVIEW_MAP).unwrap();
    }
    let output = std::env::var_os("OPENYR_PREVIEW_NAME_PROOF").map(PathBuf::from);
    let sizes = [(800, 600), (640, 480)];
    let mut captions = Vec::new();
    let mut matches_expected = true;
    let mut setup_matches = Vec::new();
    for (asset, title) in [("NORTH.MAP", north), ("SOUTH.MAP", south)] {
        let mut app = new_app(scratch.0.to_string_lossy().into(), asset.into(), 1);
        app.enter_front();
        click(&mut app, Button::Back);
        click(&mut app, Button::SinglePlayer);
        click(&mut app, Button::Skirmish);
        assert_eq!(app.menu.page, Page::Loading);
        assert!(!app.menu.loading.battle);
        assert_eq!(app.menu.loading.name, title);
        assert_eq!(app.menu.loading.map_name, asset);
        let mut frames = Vec::new();
        for (width, height) in sizes {
            let mut frame = vec![0; (width * height * 4) as usize];
            app.compose(&mut frame, width, height);
            if let Some(out) = output.as_ref() {
                std::fs::create_dir_all(out).unwrap();
                std::fs::write(
                    out.join(format!("{width}x{height}-{asset}.png")),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
            // The 568-pixel field fits 71 fallback glyphs, including two dots.
            app.menu.loading.name = format!("..{}", &title[title.len() - 69..]);
            let mut expected = vec![0; frame.len()];
            app.compose(&mut expected, width, height);
            app.menu.loading.name.clone_from(&title);
            matches_expected &= frame == expected;
            frames.push(frame);
        }
        captions.push(frames);
        wait(&mut app);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert!(app.front_preview.as_ref().unwrap().authored);
        assert_eq!(app.map_name, asset);
        let index = app
            .menu
            .maps
            .entries
            .iter()
            .position(|entry| entry.asset == asset)
            .unwrap();
        for (width, height) in sizes {
            let mut frame = vec![0; (width * height * 4) as usize];
            app.compose(&mut frame, width, height);
            if let Some(out) = output.as_ref() {
                std::fs::write(
                    out.join(format!("{width}x{height}-setup-{asset}.png")),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
            // The 136-pixel well fits 17 fallback glyphs, including two dots.
            app.menu.maps.entries[index].title = format!("..{}", &title[title.len() - 15..]);
            let mut expected = vec![0; frame.len()];
            app.compose(&mut expected, width, height);
            app.menu.maps.entries[index].title.clone_from(&title);
            setup_matches.push((asset, width, height, frame == expected));
        }
    }
    for (index, (width, height)) in sizes.into_iter().enumerate() {
        assert!(
            captions[0][index] != captions[1][index],
            "preview captions must distinguish the two maps at {width}x{height}"
        );
    }
    assert!(
        matches_expected,
        "preview captions must show the measured suffix"
    );
    assert!(
        setup_matches.iter().all(|&(_, _, _, matches)| matches),
        "Skirmish captions must show the measured suffix: {setup_matches:?}"
    );
}

#[test]
fn battle_chooser_keeps_distinguishing_map_title_suffixes() {
    let scratch = crate::menu_flow::Scratch::new();
    let prefix = "Tournament ".repeat(8);
    let long_prefix = "Tournament ".repeat(16);
    let maps = [
        ("NORTH", format!("{prefix}North Pass")),
        ("SOUTH", format!("{prefix}South Pass")),
        ("EAST", format!("{long_prefix}East Pass")),
        ("WEST", format!("{long_prefix}West Pass")),
        ("SHORT", "Short Route".into()),
    ];
    let mut packet = String::from("[MultiMaps]\n0=NORTH\n1=SOUTH\n2=EAST\n3=WEST\n4=SHORT\n");
    for (asset, title) in &maps {
        packet.push_str(&format!(
            "[{asset}]\nGameMode=standard\nDescription={title}\n"
        ));
        std::fs::write(scratch.0.join(format!("{asset}.MAP")), BATTLE_PREVIEW_MAP).unwrap();
    }
    std::fs::write(scratch.0.join("MISSIONSMD.PKT"), packet).unwrap();
    let mut app = new_app(scratch.0.to_string_lossy().into(), "NORTH.MAP".into(), 1);
    app.enter_front();
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    click(&mut app, Button::ChooseMap);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert_eq!(app.menu.maps.entries.len(), maps.len());

    let entries = app.menu.maps.entries.clone();
    let output = std::env::var_os("OPENYR_CHOOSER_TITLE_PROOF").map(PathBuf::from);
    let mut matching_frames = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let mut visible = vec![0; (width * height * 4) as usize];
        app.compose(&mut visible, width, height);
        if let Some(out) = output.as_ref() {
            std::fs::create_dir_all(out).unwrap();
            std::fs::write(
                out.join(format!("{width}x{height}-chooser.png")),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        // The 171-pixel row fits 21 fallback glyphs, including two dots.
        for (entry, (_, title)) in app.menu.maps.entries.iter_mut().zip(&maps) {
            entry.title = if title.len() > 21 {
                format!("..{}", &title[title.len() - 19..])
            } else {
                title.clone()
            };
        }
        let mut expected = vec![0; visible.len()];
        app.compose(&mut expected, width, height);
        matching_frames.push(visible == expected);
        app.menu.maps.entries.clone_from(&entries);
    }
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    app.pointer_moved((
        layout.origin.0 + 350.0 * layout.scale,
        layout.origin.1 + 193.0 * layout.scale,
    ));
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.maps.selected, 3);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.menu.maps.ready != Some(3) {
        app.poll_front_presentation();
        assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
        assert!(Instant::now() < deadline, "map preview did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "WEST.MAP");
    assert!(app.front_preview.as_ref().unwrap().authored);

    assert_eq!(
        matching_frames,
        [true, true],
        "each row should show its measured suffix"
    );
    assert_eq!(entries[0].title, maps[0].1);
    assert_eq!(entries[4].title, maps[4].1);
    for (entry, (_, title)) in entries[2..4].iter().zip(&maps[2..4]) {
        assert_eq!(entry.title, format!("..{}", &title[title.len() - 126..]));
    }
}

#[test]
fn skirmish_previews_the_external_map_after_returning_to_main() {
    use crate::menu_flow::Scratch;
    use yr_app::menu::setup::Field;

    let scratch = Scratch::new();
    let install = scratch.0.join("install");
    std::fs::create_dir(&install).unwrap();
    let map_path = scratch.0.join("Custom Battle.MAP");
    let map = format!(
        "{BATTLE_PREVIEW_MAP}\n[Waypoints]\n2=1001\n[MultiplayerDialogSettings]\nMoney=6100\n"
    );
    std::fs::write(&map_path, map).unwrap();
    let map_name = map_path.to_str().unwrap();
    let mut app = new_app(install.to_str().unwrap().into(), map_name.into(), 1);
    let request_preview = |app: &mut App| {
        assert!(
            matches!(&app.menu.page, Page::Message { text, .. } if text.contains("RA2TS_L.BIK"))
        );
        click(app, Button::Back);
        click(app, Button::SinglePlayer);
        click(app, Button::Skirmish);
        wait(app);
    };

    app.open_menu(Page::Abort);
    click(&mut app, Button::MainMenu);
    request_preview(&mut app);
    println!("External map preview reached {:?}", app.menu.page);
    proof(&app, "external-01-preview");
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, map_name);
    assert!(app.menu.maps.entries.is_empty());
    let preview = app.front_preview.as_ref().unwrap();
    assert!(preview.authored);
    assert_eq!((preview.width, preview.height), (2, 2));
    assert_eq!(preview.rgba, [10, 20, 30, 255].repeat(4));
    assert_eq!(app.menu.setup.value(Field::Credits), 6100);
    assert_eq!(
        app.menu.setup.starts,
        [None, None, Some((1, 1)), None, None, None, None, None]
    );

    std::fs::remove_file(&map_path).unwrap();
    app.enter_front();
    request_preview(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains("Custom Battle.MAP") && **back == Page::SinglePlayer));
    assert!(app.front_preview.is_none());
    proof(&app, "external-02-missing");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    println!("Removing the external map clears its preview and returns to Single Player.");
}

#[test]
fn skirmish_recovers_after_rejecting_oversized_map_sources() {
    use crate::menu_flow::Scratch;

    let scratch = Scratch::new();
    let install = scratch.0.join("install");
    std::fs::create_dir(&install).unwrap();
    let installed = install.join("Large.MAP");
    let external = scratch.0.join("External.MAP");
    for (kind, path, reference) in [
        ("installed", &installed, "Large.MAP"),
        ("external", &external, external.to_str().unwrap()),
    ] {
        std::fs::File::create(path)
            .unwrap()
            .set_len(64 * 1024 * 1024 + 1)
            .unwrap();
        let mut app = new_app(install.to_str().unwrap().into(), reference.into(), 1);
        app.enter_front();
        click(&mut app, Button::Back);
        click(&mut app, Button::SinglePlayer);
        click(&mut app, Button::Skirmish);
        wait(&mut app);
        assert!(matches!(&app.menu.page, Page::Message { text, back }
            if text == &format!("{reference}: map source exceeds 64 MiB")
                && **back == Page::SinglePlayer));
        assert!(app.front_preview.is_none() && app.session.is_none());
        proof(&app, &format!("oversized-{kind}-map-error"));
        click(&mut app, Button::Back);

        let replacement = scratch.0.join("replacement");
        std::fs::write(&replacement, BATTLE_PREVIEW_MAP).unwrap();
        std::fs::rename(replacement, path).unwrap();
        click(&mut app, Button::Skirmish);
        wait(&mut app);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.map_name, reference);
        let preview = app.front_preview.as_ref().unwrap();
        assert!(preview.authored);
        assert_eq!(preview.rgba, [10, 20, 30, 255].repeat(4));
        println!("The {kind} map exceeded 64 MiB. Skirmish reported the limit and accepted the replacement's exact preview.");
    }
}

#[test]
fn skirmish_rejects_a_nonregular_external_map_and_accepts_its_replacement() {
    use crate::menu_flow::Scratch;

    let scratch = Scratch::new();
    let install = scratch.0.join("install");
    std::fs::create_dir(&install).unwrap();
    let map = scratch.0.join("Mesa.MAP");
    std::fs::create_dir(&map).unwrap();
    let reference = map.to_str().unwrap();
    let mut app = new_app(install.to_str().unwrap().into(), reference.into(), 1);
    app.enter_front();
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    proof(&app, "nonregular-map-01-diagnostic");
    println!("Directory at the external map path: {:?}", app.menu.page);
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains(reference) && text.contains("map must be a regular file")
            && **back == Page::SinglePlayer));
    assert!(app.front_preview.is_none());

    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    std::fs::remove_dir(&map).unwrap();
    #[cfg(unix)]
    {
        let original = scratch.0.join("Original.MAP");
        std::fs::write(&original, BATTLE_PREVIEW_MAP).unwrap();
        std::os::unix::fs::symlink(original, &map).unwrap();
    }
    #[cfg(not(unix))]
    std::fs::write(&map, BATTLE_PREVIEW_MAP).unwrap();

    click(&mut app, Button::Skirmish);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, reference);
    let preview = app.front_preview.as_ref().unwrap();
    assert!(preview.authored);
    assert_eq!(preview.rgba, [10, 20, 30, 255].repeat(4));
    proof(&app, "nonregular-map-02-recovered");
    println!("The replacement reaches Skirmish with its authored preview.");
}

#[test]
fn front_art_and_intro_use_the_same_mounted_catalog() {
    use yr_app::match_config::Side;
    use yr_formats::audio::{encode_wav, Pcm};

    let scratch = crate::menu_flow::Scratch::new();
    let install = scratch.0.join("install");
    let moved = scratch.0.join("moved");
    let mut app = new_app(install.to_str().unwrap().into(), "FIRST.MAP".into(), 1);
    for (map, track, sample) in [("FIRST", "one", 120), ("SECOND", "two", 240)] {
        std::fs::create_dir(&install).unwrap();
        let packet =
            format!("[MultiMaps]\n0={map}\n[{map}]\nGameMode=standard\nDescription={map} Battle\n");
        let theme = format!("[Intro]\nNormal=no\nSound={track}\n");
        let pcm = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![sample; 16],
        })
        .unwrap();
        for (name, data) in [
            ("MISSIONSMD.PKT", packet.as_bytes()),
            ("THEMEMD.INI", theme.as_bytes()),
        ] {
            std::fs::write(install.join(name), data).unwrap();
        }
        std::fs::write(install.join(format!("{map}.MAP")), b"[Map]\n").unwrap();
        std::fs::write(install.join(format!("{track}.WAV")), pcm).unwrap();
        let assets = yr_assets::AssetFs::open(&install).unwrap();
        std::fs::rename(&install, &moved).unwrap();
        assert_eq!(
            yr_assets::AssetFs::open(&install).err().unwrap().kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            app.load_front_art(&assets),
            Err("Menu movie RA2TS_L.BIK is missing".into())
        );
        assert_eq!(app.menu.maps.entries.len(), 1);
        assert_eq!(app.menu.maps.entries[0].asset, format!("{map}.MAP"));

        let mut bank = yr_app::audio::SoundBank::new(assets, "", Side::Allied);
        let intro = bank.menu_theme().unwrap();
        assert_eq!(intro.sample, track);
        assert_eq!(intro.playback.pcm.samples, [sample; 16]);
        assert!(bank.theme().is_none());
        println!("{map}.MAP and the {track} intro matched after the install moved. The missing movie still reported its diagnostic.");
        drop(bank);
        std::fs::remove_dir_all(&moved).unwrap();
    }
}

#[test]
fn unavailable_game_directory_discards_the_old_battle_catalog() {
    use crate::menu_flow::Scratch;

    let scratch = Scratch::new();
    let install = scratch.0.join("install");
    let offline = scratch.0.join("offline");
    std::fs::create_dir(&install).unwrap();
    let catalog = |map| {
        format!("[MultiMaps]\n0={map}\n[{map}]\nGameMode=standard\nDescription={map} Battle\n")
    };
    std::fs::write(install.join("MISSIONSMD.PKT"), catalog("FIRST")).unwrap();
    std::fs::write(install.join("FIRST.MAP"), BATTLE_PREVIEW_MAP).unwrap();
    std::fs::write(
        install.join("RULESMD.INI"),
        "[Colors]\nAlliedLoad=0,255,255\nSovietLoad=0,255,255\n",
    )
    .unwrap();

    let has_authored_loading_color = |app: &App| {
        let mut menu = yr_app::menu::State::default();
        menu.set(Page::Loading);
        menu.loading.battle = true;
        menu.loading.map_name = "FIRST.MAP".into();
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        yr_app::loading::draw(
            &mut frame,
            WIN_W,
            WIN_H,
            &app.loading_art,
            &menu,
            None,
            (-1.0, -1.0),
        );
        frame.as_chunks::<4>().0.contains(&[248, 0, 0, 255])
    };

    let mut app = new_app(install.to_string_lossy().into(), "MISSING.MAP".into(), 1);
    app.enter_front();
    assert!(matches!(&app.menu.page, Page::Message { text, .. } if text.contains("RA2TS_L.BIK")));
    assert_eq!(app.menu.maps.entries[0].asset, "FIRST.MAP");
    assert!(has_authored_loading_color(&app));

    std::fs::rename(&install, &offline).unwrap();
    app.enter_front();
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::Main));
    proof(&app, "offline-01-directory-error");
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    let retained_old_color = has_authored_loading_color(&app);
    proof(&app, "offline-02-preview-loading");
    wait(&mut app);
    proof(&app, "offline-03-preview-error");
    println!("Skirmish error while data is offline: {:?}", app.menu.page);
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::SinglePlayer));
    assert!(!retained_old_color, "old install loading color survived");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    assert!(app.menu.maps.entries.is_empty() && app.chooser_job.is_none());

    std::fs::write(offline.join("MISSIONSMD.PKT"), catalog("SECOND")).unwrap();
    std::fs::rename(offline.join("FIRST.MAP"), offline.join("SECOND.MAP")).unwrap();
    std::fs::rename(&offline, &install).unwrap();
    app.enter_front();
    assert!(matches!(&app.menu.page, Page::Message { text, .. } if text.contains("RA2TS_L.BIK")));
    assert_eq!(app.menu.maps.entries.len(), 1);
    assert_eq!(app.menu.maps.entries[0].asset, "SECOND.MAP");
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    assert!(has_authored_loading_color(&app));
    wait(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::ChooseMap));
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::ChooseMap);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.menu.maps.ready != Some(0) {
        app.poll_front_presentation();
        assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
        assert!(Instant::now() < deadline, "map preview did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
    proof(&app, "offline-04-recovered-catalog");
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "SECOND.MAP");
    println!("Restored game directory lists only SECOND.MAP and accepts its preview");
}

#[test]
fn oversized_battle_packet_keeps_skirmish_usable_and_reloads() {
    let scratch = crate::menu_flow::Scratch::new();
    let install = &scratch.0;
    let filename = "FIXTURE.MAP";
    std::fs::write(install.join(filename), BATTLE_PREVIEW_MAP).unwrap();
    let packet = install.join("MISSIONSMD.PKT");
    std::fs::write(
        &packet,
        b"[MultiMaps]\n0=FIXTURE\n[FIXTURE]\nGameMode=standard\nDescription=Authored Battle\n;",
    )
    .unwrap();
    let resize_packet = |bytes| {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&packet)
            .unwrap();
        file.set_len(bytes).unwrap();
    };
    resize_packet(4 * 1024 * 1024 + 1);
    let mut app = new_app(install.to_str().unwrap().into(), filename.into(), 1);
    app.enter_front();
    assert!(
        app.menu.maps.entries.is_empty(),
        "the oversized packet populated the Battle list"
    );
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains("MISSIONSMD.PKT exceeds 4 MiB") && **back == Page::Main));
    proof(&app, "oversized-battle-packet-01-diagnostic");
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.front_preview.is_some());

    resize_packet(4 * 1024 * 1024);
    app.enter_front();
    assert!(matches!(&app.menu.page, Page::Message { text, .. }
        if text == "Menu movie RA2TS_L.BIK is missing"));
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    click(&mut app, Button::ChooseMap);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert_eq!(app.menu.maps.entries.len(), 1);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.menu.maps.ready != Some(0) {
        app.poll_map_chooser();
        assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
        assert!(
            Instant::now() < deadline,
            "replacement chooser preview stalled"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    proof(&app, "oversized-battle-packet-02-recovered");
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, filename);
    println!("The oversized Battle packet produced a diagnostic and left Skirmish usable. A packet at the exact 4 MiB limit restored the chooser and accepted its authored preview.");
}

#[test]
fn skirmish_preview_failure_recovers_through_the_battle_map_chooser() {
    use crate::menu_flow::Scratch;
    let scratch = Scratch::new();
    std::fs::write(scratch.0.join("ALTERNATE.MAP"), BATTLE_PREVIEW_MAP).unwrap();
    std::fs::write(
        scratch.0.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=ALTERNATE\n[ALTERNATE]\nGameMode=standard\nDescription=Alternate Battle\n",
    )
    .unwrap();
    let protected = scratch.0.join("protected.oyrsave");
    std::fs::write(&protected, b"protected save").unwrap();
    let mut app = new_app(scratch.0.to_string_lossy().into(), "MISSING.MAP".into(), 1);
    app.save_path = protected.clone();
    app.menu.front = true;
    app.open_menu(Page::SinglePlayer);

    click(&mut app, Button::Skirmish);
    wait(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::SinglePlayer));
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    app.menu.maps.entries =
        yr_app::menu::maps::catalog(&yr_assets::AssetFs::open(&scratch.0).unwrap()).unwrap();
    assert_eq!(app.menu.maps.entries.len(), 1);

    click(&mut app, Button::Skirmish);
    assert_eq!(app.menu.page, Page::Loading);
    click(&mut app, Button::Back);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::SinglePlayer, "deliberate cancellation");

    click(&mut app, Button::Skirmish);
    wait(&mut app);
    println!("Missing map preview error: {:?}", app.menu.page);
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains("MISSING.MAP") && **back == Page::ChooseMap));
    proof(&app, "recovery-01-preview-error");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    app.poll_front_presentation();
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    assert_eq!(app.map_name, "MISSING.MAP");
    assert!(app.front_preview.is_none());

    click(&mut app, Button::Skirmish);
    wait(&mut app);
    click(&mut app, Button::Back);
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.menu.maps.ready != Some(0) {
        app.poll_front_presentation();
        assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
        assert!(
            Instant::now() < deadline,
            "alternate preview did not settle"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.map_name, "MISSING.MAP");
    assert!(app.front_preview.is_none());
    proof(&app, "recovery-02-alternate-ready");
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "ALTERNATE.MAP");
    assert_eq!(app.menu.map_name, app.map_name);
    let preview = app.front_preview.as_ref().unwrap();
    assert!(preview.authored);
    assert_eq!((preview.width, preview.height), (2, 2));
    assert_eq!(preview.rgba, [10, 20, 30, 255].repeat(4));
    assert!(app.session.is_none());
    assert_eq!(app.save_path, protected);
    assert_eq!(std::fs::read(&protected).unwrap(), b"protected save");
    proof(&app, "recovery-03-alternate-accepted");

    click(&mut app, Button::ChooseMap);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Skirmish, "accepted preview is kept");
    println!("The missing preview can reach, cancel and reopen the chooser. Accepting the authored alternative enters Skirmish and preserves the save target.");
}

#[test]
fn abandoned_battle_button_presses_keep_list_keyboard_focus() {
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        let chooser = || {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.menu.maps.entries.push(yr_app::menu::maps::MapChoice {
                asset: "ALTERNATE.MAP".into(),
                title: "Alternate Battle".into(),
            });
            app.prepare_map_chooser();
            app.open_menu(Page::ChooseMap);
            app.menu.maps.ready = Some(0);
            app.chooser_preview = Some(yr_app::frontend::Preview {
                width: 1,
                height: 1,
                rgba: vec![0, 160, 0, 255],
                authored: true,
                setup: Default::default(),
                starts: [None; 8],
                free_for_all_starts: [false; 8],
                map_rect: (0, 0, 1, 1),
                local_rect: (0, 0, 1, 1),
                generated_start_pixels: [None; 8],
            });
            app
        };
        let key = |app: &mut App, code| {
            for state in [ElementState::Pressed, ElementState::Released] {
                app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
            }
        };
        let press_button = |app: &mut App, button| {
            let index = app
                .menu
                .buttons()
                .iter()
                .position(|row| row.0 == button)
                .unwrap();
            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, w, h) = layout.button(index, button);
            app.pointer_moved((
                layout.origin.0 + f64::from(x + w / 2) * layout.scale,
                layout.origin.1 + f64::from(y + h / 2) * layout.scale,
            ));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(button));
        };
        for (button, abandoned_release) in [(Button::UseMap, true), (Button::Back, false)] {
            let mut app = chooser();
            for _ in 0..3 {
                key(&mut app, KeyCode::Tab);
            }
            assert!(app.menu.maps.list_focus);
            assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
            press_button(&mut app, button);
            if abandoned_release {
                let layout = Layout::for_state(&app.menu, size.0, size.1);
                app.pointer_moved((
                    layout.origin.0 + 300.0 * layout.scale,
                    layout.origin.1 + 500.0 * layout.scale,
                ));
                app.pointer_button(ElementState::Released, MouseButton::Left);
                assert!(app.menu.pressed.is_none());
            }
            assert_eq!(app.menu.page, Page::ChooseMap);
            let capture = size == (WIN_W, WIN_H) && abandoned_release;
            if capture {
                proof(&app, "chooser-keyboard-01-after-abandoned-click");
            }
            key(&mut app, KeyCode::Enter);
            if !abandoned_release {
                app.pointer_button(ElementState::Released, MouseButton::Left);
            }
            println!(
                "{size:?}, {button:?}, abandoned release {abandoned_release}: Enter reached {:?}",
                app.menu.page
            );
            assert_eq!(app.menu.page, Page::Skirmish);
            assert_eq!(app.map_name, "ALTERNATE.MAP");
            assert!(app.menu.pressed.is_none() && app.session.is_none());
            if capture {
                proof(&app, "chooser-keyboard-02-enter-accepts-map");
            }
        }
        for (button, page) in [
            (Button::UseMap, Page::Skirmish),
            (Button::Back, Page::SinglePlayer),
        ] {
            let mut app = chooser();
            press_button(&mut app, button);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.page, page);
        }
    }
}

#[test]
fn battle_chooser_button_cue_follows_keyboard_focus() {
    use winit::keyboard::ModifiersState;
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        for ready in [false, true] {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = true;
            app.menu.maps.entries.push(yr_app::menu::maps::MapChoice {
                asset: "TEST.MAP".into(),
                title: "Test Battle map".into(),
            });
            app.prepare_map_chooser();
            app.open_menu(Page::ChooseMap);
            if ready {
                app.menu.maps.ready = Some(0);
                app.chooser_preview = Some(yr_app::frontend::Preview {
                    width: 1,
                    height: 1,
                    rgba: vec![0, 160, 0, 255],
                    authored: true,
                    setup: Default::default(),
                    starts: [None; 8],
                    free_for_all_starts: [false; 8],
                    map_rect: (0, 0, 1, 1),
                    local_rect: (0, 0, 1, 1),
                    generated_start_pixels: [None; 8],
                });
            }
            let key = |app: &mut App, code| {
                for state in [ElementState::Pressed, ElementState::Released] {
                    app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
                }
            };
            let frame = |app: &App| {
                let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
                app.compose(&mut pixels, size.0, size.1);
                pixels
            };
            let list = frame(&app);
            let capture = size == (WIN_W, WIN_H) && ready;
            if ready {
                key(&mut app, KeyCode::Tab);
                assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::UseMap);
                assert!(frame(&app) != list, "focused Use Map has an underline");
                app.modifiers_changed(ModifiersState::SHIFT);
                key(&mut app, KeyCode::Tab);
                app.modifiers_changed(ModifiersState::empty());
                assert!(app.menu.maps.list_focus);
                assert!(frame(&app) == list, "reverse Tab clears the Use Map cue");
                key(&mut app, KeyCode::Tab);
            }
            key(&mut app, KeyCode::Tab);
            assert!(!app.menu.maps.list_focus);
            assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
            assert!(frame(&app) != list, "focused Cancel has an underline");
            if capture {
                proof(&app, "battle-focus-01-cancel");
            }
            key(&mut app, KeyCode::Tab);
            assert!(app.menu.maps.list_focus);
            let cue_cleared = frame(&app) == list;
            println!("{size:?}, ready={ready}, list focus clears Cancel cue: {cue_cleared}");
            assert!(cue_cleared, "list focus leaves no button underlined");
            if capture {
                proof(&app, "battle-focus-02-list");
            }

            app.modifiers_changed(ModifiersState::SHIFT);
            key(&mut app, KeyCode::Tab);
            app.modifiers_changed(ModifiersState::empty());
            assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Back);
            assert!(!app.menu.maps.list_focus);
            assert!(frame(&app) != list, "reverse Tab focuses Cancel");
            key(&mut app, KeyCode::Tab);
            key(&mut app, KeyCode::Enter);
            assert_eq!(app.menu.maps.selected, 0);
            if ready {
                assert_eq!(app.menu.page, Page::Skirmish);
                assert_eq!(app.map_name, "TEST.MAP");
            } else {
                assert_eq!(app.menu.page, Page::ChooseMap);
                assert_eq!(app.map_name, "EB1.MMX");
                key(&mut app, KeyCode::Tab);
                key(&mut app, KeyCode::Enter);
                assert_eq!(app.menu.page, Page::SinglePlayer);
            }
            assert!(app.load_job.is_none() && app.session.is_none());
        }
    }
}

#[test]
fn retail_battle_map_chooser_previews_cancels_and_commits_the_selected_map() {
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    let accepted = app.front_preview.as_ref().unwrap().rgba.clone();
    assert_eq!(app.menu.maps.entries.len(), 91);
    for (index, asset) in [
        (0, "XMP29U2.MAP"),
        (12, "XMP08T2.MAP"),
        (26, "XKiller.MAP"),
        (32, "XEB1.MAP"),
        (72, "XMP26S6.MAP"),
        (83, "XMP32S8.MAP"),
    ] {
        assert_eq!(app.menu.maps.entries[index].asset, asset);
    }
    let settle = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(180);
        while app.chooser_job.is_some() || app.menu.maps.ready != Some(app.menu.maps.selected) {
            app.poll_map_chooser();
            assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
            assert!(Instant::now() < deadline, "chooser preview did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    click(&mut app, Button::ChooseMap);
    assert_eq!(app.menu.page, Page::ChooseMap);
    assert!(
        !app.menu
            .buttons()
            .iter()
            .find(|b| b.0 == Button::UseMap)
            .unwrap()
            .1
    );
    // Navigate while the initial preview is still pending.
    app.menu_key_code(KeyCode::End, None, false);
    app.menu_key_code(KeyCode::Home, None, false);
    app.menu_key_code(KeyCode::PageDown, None, false);
    for _ in 0..6 {
        app.menu_key_code(KeyCode::ArrowUp, None, false);
    }
    settle(&mut app);
    assert_eq!(app.menu.maps.selected, 12);
    assert_eq!(
        (
            app.chooser_preview.as_ref().unwrap().width,
            app.chooser_preview.as_ref().unwrap().height
        ),
        (70, 67)
    );
    assert_eq!(app.map_name, "EB1.MMX");
    proof(&app, "chooser-lake");
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.front_preview.as_ref().unwrap().rgba, accepted);
    assert_eq!(app.map_name, "EB1.MMX");
    click(&mut app, Button::ChooseMap);
    app.menu_key_code(KeyCode::End, None, false);
    app.menu_key_code(KeyCode::PageUp, None, false);
    settle(&mut app);
    assert_eq!(app.menu.maps.selected, 72);
    proof(&app, "chooser-bering");
    click(&mut app, Button::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "XMP26S6.MAP");
    assert_eq!(app.menu.map_name, app.map_name);
    assert_eq!(
        (
            app.front_preview.as_ref().unwrap().width,
            app.front_preview.as_ref().unwrap().height
        ),
        (236, 86)
    );
    assert!(app.session.is_none());
    proof(&app, "skirmish-selected-bering");
    click(&mut app, Button::Start);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert_eq!(app.map_name, "XMP26S6.MAP");
    assert!(app.session.is_some() && app.map.is_some() && app.sprites.is_some());
    proof(&app, "chooser-bering-match-tick1");
    app.enter_front();
    assert_eq!(app.map_name, "XMP26S6.MAP");
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    click(&mut app, Button::ChooseMap);
    settle(&mut app);
    assert_eq!(app.menu.maps.selected, 72);

    // Cancel a pending different preview and drain its obsolete result.
    app.menu_key_code(KeyCode::Home, None, false);
    assert!(app.chooser_job.is_some());
    app.menu_key_code(KeyCode::Escape, None, false);
    let deadline = Instant::now() + Duration::from_secs(180);
    while app.chooser_job.is_some() {
        app.poll_map_chooser();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "XMP26S6.MAP");
    assert!(app.chooser_preview.is_none());

    // A failed map keeps the accepted map, disables Use Map and permits retry.
    click(&mut app, Button::ChooseMap);
    app.menu.maps.entries[0].asset = "OPENYR_MISSING_CHOOSER.MAP".into();
    app.menu.maps.top = 0;
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    app.cursor = (
        layout.origin.0 + 345.0 * layout.scale,
        layout.origin.1 + 132.0 * layout.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.maps.selected, 0);
    while app.menu.maps.error.is_none() {
        app.poll_map_chooser();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.menu.buttons().contains(&(Button::UseMap, true)));
    assert_eq!(app.map_name, "XMP26S6.MAP");
    proof(&app, "chooser-preview-error");
    app.menu_key_code(KeyCode::PageDown, None, false);
    settle(&mut app);
    assert_eq!(app.menu.maps.selected, 18);
    app.menu.maps.drag = Some((200, 0));
    app.cancel_pointer_action();
    assert!(app.menu.maps.drag.is_none());
    app.menu_key_code(KeyCode::Tab, None, false);
    assert!(!app.menu.maps.list_focus && app.menu.keyboard_focus);
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "XMP26S6.MAP");
}

#[test]
fn retail_front_menu_restores_the_saved_map_instead_of_the_default() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let temp = std::env::temp_dir().join(format!("openyr-saved-map-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let path = temp.join("Alamo.oyrsave");
    let mut saved = yr_app::session::load(dir.to_str().unwrap(), "XMP29U2.MAP", 91).unwrap();
    for _ in 0..3 {
        saved.step(&[]);
    }
    let expected = saved.sim.state_hash();
    let expected_tick = saved.sim.tick();
    yr_app::snapshot::save(&saved, &path).unwrap();
    assert!(yr_app::snapshot::load(dir.to_str().unwrap(), "EB1.MMX", &path).is_err());
    // Reconstruct an actual envelope-1/2 profile rather than stripping the
    // new shared-force metadata from a different initial setup.
    let mut old = yr_app::session::load_with_options(
        dir.to_str().unwrap(),
        "XMP29U2.MAP",
        42,
        yr_app::session::StartOptions {
            shared_forces: false,
            ..Default::default()
        },
    )
    .unwrap();
    for _ in 0..3 {
        old.step(&[]);
    }
    let old_hash = old.sim.state_hash();
    let named = yr_app::snapshot::encode(&old).unwrap();
    assert_eq!(u32::from_le_bytes(named[8..12].try_into().unwrap()), 2);
    let name_len = usize::from(u16::from_le_bytes(named[37..39].try_into().unwrap()));
    let mut legacy = named[..37].to_vec();
    legacy[8..12].copy_from_slice(&1u32.to_le_bytes());
    legacy.extend_from_slice(&named[39 + name_len..]);
    let legacy_path = temp.join("Legacy.oyrsave");
    std::fs::write(&legacy_path, legacy).unwrap();
    let (legacy, legacy_map) =
        yr_app::snapshot::load_from_menu(dir.to_str().unwrap(), "XMP29U2.MAP", &legacy_path)
            .unwrap();
    assert_eq!(legacy_map, "XMP29U2.MAP");
    assert_eq!(legacy.sim.state_hash(), old_hash);
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = path.clone();
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Load);
    let index = app.menu.slots.iter().position(|s| s.path == path).unwrap();
    app.menu.select_slot(index);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    wait(&mut app);
    proof(&app, "saved-map-restored");
    assert_eq!(app.menu.page, Page::Closed, "saved map should load");
    assert_eq!(app.map_name, "XMP29U2.MAP");
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), expected);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), expected_tick);
    assert!(app.map.is_some() && app.sprites.is_some() && app.movie.is_none());

    let second_path = temp.join("City.oyrsave");
    let second = yr_app::session::load(dir.to_str().unwrap(), "EB1.MMX", 92).unwrap();
    let second_hash = second.sim.state_hash();
    yr_app::snapshot::save(&second, &second_path).unwrap();
    let bad_path = temp.join("Broken.oyrsave");
    std::fs::write(&bad_path, b"truncated").unwrap();
    let changed_reference = |name: &str| {
        let mut bytes = named[..37].to_vec();
        bytes.extend((name.len() as u16).to_le_bytes());
        bytes.extend(name.bytes());
        bytes.extend_from_slice(&named[39 + name_len..]);
        bytes
    };
    let missing_path = temp.join("Missing-map.oyrsave");
    std::fs::write(&missing_path, changed_reference("OPENYR_MISSING_MAP.MAP")).unwrap();
    let wrong_path = temp.join("Wrong-map.oyrsave");
    std::fs::write(&wrong_path, changed_reference("EB1.MMX")).unwrap();
    let request = |app: &mut App, path: &std::path::Path| {
        app.open_menu(Page::Pause);
        click(app, Button::Load);
        let index = app.menu.slots.iter().position(|s| s.path == path).unwrap();
        app.menu.select_slot(index);
        click(app, Button::Load);
        click(app, Button::Accept);
    };
    let before = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    request(&mut app, &second_path);
    assert_eq!(app.map_name, "XMP29U2.MAP");
    click(&mut app, Button::Back);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.slots[app.menu.selected.unwrap()].path, second_path);
    assert_eq!(app.map_name, "XMP29U2.MAP");
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        before
    );
    for path in [&bad_path, &missing_path, &wrong_path] {
        request(&mut app, path);
        wait(&mut app);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        assert_eq!(app.map_name, "XMP29U2.MAP");
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            before
        );
    }
    request(&mut app, &second_path);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert_eq!(app.map_name, "EB1.MMX");
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), second_hash);
    proof(&app, "pause-saved-map-restored");
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn retail_front_art_reload_replaces_cached_pause_menu_art() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.menu.front = false;
    app.menu.set(Page::Pause);
    let render = |art: &yr_app::menu::Art| {
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        yr_app::menu::draw(&mut frame, WIN_W, WIN_H, art, &app.menu, app.cursor);
        frame
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let expected = render(&yr_app::menu::Art::load(&fs));
    assert_ne!(render(&app.menu_art), expected);
    app.reload_front_presentation().unwrap();
    let mut actual = vec![0; (WIN_W * WIN_H * 4) as usize];
    yr_app::menu::draw(
        &mut actual,
        WIN_W,
        WIN_H,
        &app.menu_art,
        &app.menu,
        app.cursor,
    );
    assert_eq!(actual, expected);
}
#[test]
fn retail_front_menu_preview_start_save_return_load_cancel_options_and_exit() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let temp = std::env::temp_dir().join(format!("openyr-front-flow-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.join("named.oyrsave");
    app.preferences_path = Some(temp.join("interface.json"));
    app.enter_front();
    assert!(app.menu.front && app.session.is_none());
    assert_eq!(app.menu.page, Page::Main);
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.movie.as_ref().unwrap().current.is_none() {
        app.movie.as_mut().unwrap().poll();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    proof(&app, "01-main-movie-frame0");
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(3600)));
    for button in [Button::Internet, Button::Network, Button::Movies] {
        click(&mut app, button);
        assert_eq!(app.menu.page, Page::Main);
    }
    click(&mut app, Button::SinglePlayer);
    proof(&app, "02-single-player");
    click(&mut app, Button::Campaign);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    click(&mut app, Button::Skirmish);
    proof(&app, "03-preview-loading");
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.session.is_none());
    assert_eq!(
        (
            app.front_preview.as_ref().unwrap().width,
            app.front_preview.as_ref().unwrap().height
        ),
        (118, 61)
    );
    assert!(app.front_preview.as_ref().unwrap().authored);
    proof(&app, "04-skirmish-real-preview");
    click(&mut app, Button::Start);
    proof(&app, "05-match-loading");
    app.keys.insert(KeyCode::ArrowRight);
    app.shift = true;
    app.control = true;
    wait(&mut app);
    assert!(app.keys.is_empty() && !app.shift && !app.control);
    assert!(!app.menu.front && !app.menu.visible() && app.movie.is_none());
    let hash = app.session.as_ref().unwrap().sim.state_hash();
    let seed = app.session.as_ref().unwrap().seed();
    proof(&app, "06-match-tick1");
    app.save_menu_path(app.save_path.clone());
    let e = app.menu.escape();
    app.apply_menu_effect(e);
    click(&mut app, Button::Abort);
    proof(&app, "07-abort-return-choice");
    click(&mut app, Button::MainMenu);
    assert!(app.session.is_none() && app.map.is_none() && app.pending.is_empty());
    assert_eq!(app.menu.page, Page::Main);
    proof(&app, "08-returned-main");
    click(&mut app, Button::Controls);
    proof(&app, "09-options");
    click(&mut app, Button::Controls);
    click(&mut app, Button::Mute);
    click(&mut app, Button::ZoomIn);
    assert!(app.menu.muted && app.menu.zoom == 125);
    proof(&app, "09-front-options");
    assert!(app
        .menu
        .buttons()
        .contains(&(Button::Folder, cfg!(target_os = "macos"))));
    click(&mut app, Button::Back);
    click(&mut app, Button::Back);
    click(&mut app, Button::SinglePlayer);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.page, Page::Load);
    proof(&app, "10-front-saved-match");
    app.menu.select_slot(0);
    click(&mut app, Button::Load);
    proof(&app, "11-front-load-confirmation");
    click(&mut app, Button::Accept);
    wait(&mut app);
    assert!(!app.menu.front && app.session.as_ref().unwrap().sim.state_hash() == hash);
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.seed(), seed);
    let mcv = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER && session.kinds[usize::from(u.kind)] == "AMCV")
        .expect("the saved opening starts with the construction vehicle");
    assert!(session.deploy(mcv.id).is_some());
    let (x, y) = (mcv.x, mcv.y);
    let point = yr_app::interaction::ground_point(
        app.map.as_ref().unwrap(),
        session.sim.terrain(),
        (x.raw() as f32 / 256.0, y.raw() as f32 / 256.0),
    );
    assert!(
        (0.0..(WIN_W - SIDEBAR_W) as f32).contains(&((point.0 - app.view.cam_x) * app.view.zoom))
    );
    assert!((0.0..WIN_H as f32).contains(&((point.1 - app.view.cam_y) * app.view.zoom)));
    app.open_menu(Page::Result(true));
    proof(&app, "12-result-return-choice");
    click(&mut app, Button::MainMenu);
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    click(&mut app, Button::Back);
    wait(&mut app);
    assert_eq!(
        app.menu.page,
        Page::SinglePlayer,
        "cancelled preview cannot open setup later"
    );
    proof(&app, "13-preview-cancelled");
    app.save_path = temp.join("bad.oyrsave");
    std::fs::write(&app.save_path, b"bad").unwrap();
    app.open_menu(Page::Load);
    let index = app
        .menu
        .slots
        .iter()
        .position(|s| s.path == app.save_path)
        .unwrap();
    app.menu.select_slot(index);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    wait(&mut app);
    assert!(
        app.session.is_none() && app.menu.front && matches!(app.menu.page, Page::Message { .. })
    );
    proof(&app, "14-front-load-error");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Load);
    click(&mut app, Button::Back);
    click(&mut app, Button::MainMenu);
    let mut bad = b"BIKi".to_vec();
    for value in [48u32, 1, 4, 1, 8, 8, 15, 1, 0, 0, 53, 56] {
        bad.extend(value.to_le_bytes());
    }
    bad.extend([0; 4]);
    app.movie = Some(yr_app::movie::Movie::new(bad).unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(app.menu.page, Page::Message { .. }) {
        app.poll_front_presentation();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    proof(&app, "16-movie-error-recovery");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Main);
    click(&mut app, Button::Quit);
    proof(&app, "15-exit-confirmation");
    click(&mut app, Button::Decline);
    assert!(!app.quit_requested);
    click(&mut app, Button::Quit);
    click(&mut app, Button::Accept);
    assert!(app.quit_requested);
    drop(app);
    std::fs::remove_dir_all(temp).unwrap();
    println!("Front flow verified: no session before Start, source movie, real preview, hash {hash:016x} restored, return/cancel/errors retained correct front page.");
}

#[test]
fn initial_camera_center_excludes_the_sidebar_and_accounts_for_zoom() {
    let map = yr_render::RenderedMap {
        width: 3780,
        height: 2115,
        rgba: Vec::new(),
        terrain_coverage: None,
        lighting: None,
        summary: String::new(),
        origin_x: 0,
        origin_y: 0,
        scale: 1,
    };
    for zoom in [0.25, 1.0, 1.25, 4.0] {
        let mut view = View {
            cam_x: 0.0,
            cam_y: 0.0,
            zoom,
            dirty: false,
        };
        view.center_map(&map, (WIN_W - SIDEBAR_W, WIN_H));
        assert!((view.cam_x + (WIN_W - SIDEBAR_W) as f32 / (2.0 * zoom) - 1890.0).abs() < 0.01);
        assert!((view.cam_y + WIN_H as f32 / (2.0 * zoom) - 1057.5).abs() < 0.01);
    }
}

#[test]
fn retail_skirmish_heading_tracks_dialog_refreshes() {
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "XMP29U2.MAP".into(), 1);
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    let mut mismatches = Vec::new();
    let mut check = |app: &App, name: &str, expected: u64| {
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        let hash = (0..37)
            .flat_map(|y| {
                frame[(y * 800 + 632) * 4..(y * 800 + 800) * 4]
                    .iter()
                    .copied()
            })
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        if hash != expected {
            mismatches.push((name.to_owned(), hash, expected));
        }
        if let Some(path) = std::env::var_os("OPENYR_FRONT_PROOF") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
            std::fs::write(
                path.join(format!("{name}.txt")),
                format!(
                    "page={:?}\nfront={}\nphase={}\n",
                    app.menu.page, app.menu.front, app.front_phase
                ),
            )
            .unwrap();
        }
    };
    let settle = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(180);
        while app.chooser_job.is_some() || app.menu.maps.ready != Some(app.menu.maps.selected) {
            app.poll_map_chooser();
            assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
            assert!(Instant::now() < deadline, "chooser preview did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    const INITIAL: u64 = 0xaf5382b7a6dc6151;
    const REFRESHED: u64 = 0x86ad3335e6790da9;
    check(&app, "heading-initial", INITIAL);
    // Exercise the actual window focus handler without changing the map.
    app.focus_changed(false);
    app.focus_changed(true);
    check(&app, "heading-after-focus", REFRESHED);
    click(&mut app, Button::Back);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    check(&app, "heading-reentry", INITIAL);
    click(&mut app, Button::ChooseMap);
    settle(&mut app);
    check(&app, "heading-chooser-entry", 0x03bbbbb008bd0f95);
    click(&mut app, Button::Back);
    check(&app, "heading-after-cancel", REFRESHED);
    assert_eq!(app.map_name, "XMP29U2.MAP");
    click(&mut app, Button::ChooseMap);
    settle(&mut app);
    click(&mut app, Button::UseMap);
    check(&app, "heading-after-same-map", REFRESHED);
    assert_eq!(app.map_name, "XMP29U2.MAP");
    click(&mut app, Button::ChooseMap);
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    app.cursor = (
        layout.origin.0 + 350.0 * layout.scale,
        layout.origin.1 + 361.0 * layout.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    settle(&mut app);
    assert_eq!(app.menu.maps.selected, 12);
    check(&app, "heading-chooser-lake", 0x970ff46dc361ae9d);
    click(&mut app, Button::UseMap);
    check(&app, "heading-after-map-change", REFRESHED);
    assert_eq!(app.map_name, "XMP08T2.MAP");
    click(&mut app, Button::ChooseMap);
    app.menu_key_code(KeyCode::Home, None, false);
    settle(&mut app);
    check(&app, "heading-chooser-reset", 0x970ff46dc361ae9d);
    click(&mut app, Button::UseMap);
    check(&app, "heading-after-map-restore", REFRESHED);
    assert_eq!(app.map_name, "XMP29U2.MAP");
    click(&mut app, Button::Back);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    check(&app, "heading-reentry-after-map", INITIAL);
    app.focus_changed(false);
    app.focus_changed(true);
    check(&app, "heading-focus-verified", REFRESHED);
    assert!(
        mismatches.is_empty(),
        "original heading lifecycle: {mismatches:?}"
    );
}

#[test]
fn retail_participant_controls_reach_loading_match_and_restart() {
    use yr_app::{
        match_config::{Country, GameSpeed},
        menu::setup::Field,
    };
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.enter_front();
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Skirmish);
    wait(&mut app);
    let field_click = |app: &mut App, field: Field| {
        let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
        let (x, y, _, _) = field.rect();
        app.cursor = (
            layout.origin.0 + f64::from(x + 8) * layout.scale,
            layout.origin.1 + f64::from(y + 8) * layout.scale,
        );
        app.menu_mouse(ElementState::Pressed, MouseButton::Left);
        app.menu_mouse(ElementState::Released, MouseButton::Left);
    };
    field_click(&mut app, Field::Name(0));
    app.menu_key_code(KeyCode::KeyJ, Some("Johnny"), false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(
        app.menu.page,
        Page::Skirmish,
        "editing a name must not start the match"
    );
    field_click(&mut app, Field::Country(0));
    proof(&app, "participants-01-country-popup");
    // The retail Countries list puts Russia at index 8.
    for _ in 0..8 {
        app.menu_key_code(KeyCode::ArrowDown, None, false);
    }
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.config.players[0].country, Country::Russia);
    field_click(&mut app, Field::Color(0));
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.config.players[0].color, 2);
    field_click(&mut app, Field::Team(0));
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    field_click(&mut app, Field::ShortGame);
    assert_eq!(app.menu.setup.config.speed, GameSpeed::VeryFast);
    field_click(&mut app, Field::Speed);
    app.menu_key_code(KeyCode::ArrowUp, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.config.speed, GameSpeed::Fast);
    field_click(&mut app, Field::Country(1));
    // Closing a popup over Start must consume the click.
    click(&mut app, Button::Start);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.load_job.is_none());
    assert!(app.menu.setup.popup.is_none());
    let config = app.menu.setup.config.clone();
    proof(&app, "participants-02-configured-setup");
    click(&mut app, Button::Start);
    assert_eq!(app.menu.loading.config, config);
    proof(&app, "participants-03-country-loading");
    wait(&mut app);
    assert_eq!(app.session.as_ref().unwrap().match_config, config);
    assert!(app
        .session
        .as_ref()
        .unwrap()
        .buildables
        .iter()
        .any(|b| b.id == "HTNK"));
    proof(&app, "participants-04-soviet-match");
    app.reset_menu_clock();
    let tick = app.session.as_ref().unwrap().sim.tick();
    let now = app.last_tick + Duration::from_millis(100);
    assert!(app.advance_clock(now));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), tick + 3);
    app.escape_command_or_pause();
    click(&mut app, Button::Abort);
    click(&mut app, Button::Restart);
    wait(&mut app);
    assert_eq!(app.session.as_ref().unwrap().match_config, config);
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 1);
    proof(&app, "participants-05-restarted-match");
}

mod movie_failure;

#[test]
fn retail_options_navigation_animates_drawers_and_accepts_input_during_motion() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.enter_front();
    app.menu.settings.volume = [0, 7, 7];
    click(&mut app, Button::Controls);
    assert_eq!(app.menu.page, Page::Options);
    let transition = app.menu.transition.as_ref().unwrap();
    // Row zero swaps Single Player for Keyboard. Row three closes Movies.
    for (tick, outgoing, incoming) in [(0, 5, 5), (5, 10, 10), (6, 16, 10), (11, 11, 5)] {
        assert_eq!(transition.frame(3, tick), Some(outgoing));
        assert_eq!(transition.frame(0, tick), Some(incoming));
    }
    assert_eq!(transition.frame(0, 12), None);
    let proof_dir = std::env::var_os("OPENYR_OPTIONS_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof_dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let capture = |app: &mut App, name: &str| {
        if let Some(dir) = &proof_dir {
            let mut frame = vec![0; 800 * 600 * 4];
            app.compose(&mut frame, 800, 600);
            std::fs::write(
                dir.join(name),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
    };
    for phase in 0..=17 {
        app.front_phase = phase;
        capture(&mut app, &format!("options-{phase:02}.png"));
    }
    app.front_phase = 18;
    click(&mut app, Button::Keyboard);
    for phase in 18..=35 {
        app.front_phase = phase;
        capture(&mut app, &format!("keyboard-{phase:02}.png"));
    }
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Options);
    click(&mut app, Button::Keyboard);
    assert_eq!(app.menu.page, Page::Keyboard);
    app.menu_key_code(KeyCode::Escape, None, false);
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Main);
}
