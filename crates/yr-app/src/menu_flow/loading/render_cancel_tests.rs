use super::*;
use crate::menu_flow::Scratch;
use std::cell::Cell;

pub(super) fn install() -> Scratch {
    let root = Scratch::new();
    let mut tmp = Vec::new();
    for value in [1u32, 1, 8, 4, 20] {
        tmp.extend(value.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 16]);
    let mut shp = Vec::new();
    for value in [0u16, 1, 1, 1, 0, 0, 1, 1] {
        shp.extend(value.to_le_bytes());
    }
    shp.extend(1u32.to_le_bytes());
    shp.extend([0; 8]);
    shp.extend(32u32.to_le_bytes());
    shp.push(1);

    let mut palette = vec![0; 768];
    palette[3..6].copy_from_slice(&[10, 20, 30]);
    let buildings = ["GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"];
    let forces = ["AMCV", "CMIN", "MTNK", "E1"];
    let mut rules = "[MultiplayerDialogSettings]\nUnitCount=0\n[BuildingTypes]\n".to_owned();
    for (i, id) in buildings.iter().enumerate() {
        rules.push_str(&format!("{i}={id}\n"));
    }
    rules.push_str("[VehicleTypes]\n0=AMCV\n1=CMIN\n2=MTNK\n[InfantryTypes]\n0=E1\n");
    for id in buildings.into_iter().chain(forces) {
        rules.push_str(&format!(
            "[{id}]\nOwner=Americans\nStrength=100\nSpeed=4\nTechLevel=1\n"
        ));
        if id == "CMIN" {
            rules.push_str("Harvester=yes\n");
        }
        std::fs::write(root.0.join(format!("{id}.SHP")), &shp).unwrap();
    }
    // Authored 4x4 clear patch at coordinates (9,9) through (12,12).
    let map = b"[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=uAC0AMUJAAkAAAAAAAAAAAoACQAAAAAAAAAACwAJAAAAAAAAAAAMAAkAAAAAAAAAAAkACgAAAAAAAAAACgAKAAAAAAAAAAALAAoAAAAAAAAAAAwACgAAAAAAAAAACQALAAAAAAAAAAAKAAsAAAAAAAAAAAsACwAAAAAAAAAADAALAAAAAAAAAAAJAAwAAAAAAAAAAAoADAAAAAAAAAAACwAMAAAAAAAAAAAMAAwAAAAAAAAAAAAAAAARAAA=\n";
    for (name, bytes) in [
        ("FIXTURE.MAP", map.as_slice()),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n",
        ),
        ("RULESMD.INI", rules.as_bytes()),
        ("ARTMD.INI", b"[General]\n"),
        ("ISOTEM.PAL", &palette),
        ("CLEAR01.TEM", &tmp),
    ] {
        std::fs::write(root.0.join(name), bytes).unwrap();
    }
    root
}

#[test]
fn finished_battle_load_waits_for_the_pending_cancel_click() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::Button;

    enum Release {
        OnButton,
        AfterModifier(KeyCode, ModifiersState),
        AfterUnboundKey(KeyCode, Option<&'static str>),
        AfterNavigation { code: KeyCode, held: bool },
        Outside,
        AfterFocusLoss,
    }

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let capture = |app: &App, image: &str| {
        let Some(out) = std::env::var_os("OPENYR_CANCEL_RELEASE_PROOF") else {
            return;
        };
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        std::fs::write(
            out.join(format!("{image}.png")),
            yr_render::png::encode_rgba(800, 600, &frame),
        )
        .unwrap();
    };
    let snapshot = |app: &App| {
        app.session
            .as_ref()
            .map(|session| yr_app::snapshot::encode(session).unwrap())
    };
    for front in [true, false] {
        for release in [
            Release::OnButton,
            Release::AfterModifier(KeyCode::ControlLeft, ModifiersState::CONTROL),
            Release::AfterModifier(KeyCode::AltRight, ModifiersState::ALT),
            Release::AfterModifier(KeyCode::SuperLeft, ModifiersState::SUPER),
            Release::AfterModifier(KeyCode::ShiftRight, ModifiersState::SHIFT),
            Release::AfterUnboundKey(KeyCode::Space, Some(" ")),
            Release::AfterUnboundKey(KeyCode::KeyM, Some("m")),
            Release::AfterUnboundKey(KeyCode::Home, None),
            Release::AfterNavigation {
                code: KeyCode::ArrowDown,
                held: true,
            },
            Release::AfterNavigation {
                code: KeyCode::ArrowUp,
                held: true,
            },
            Release::AfterNavigation {
                code: KeyCode::Tab,
                held: true,
            },
            Release::AfterNavigation {
                code: KeyCode::Tab,
                held: false,
            },
            Release::Outside,
            Release::AfterFocusLoss,
        ] {
            let mut app = new_app(directory.into(), name.into(), 1);
            app.resize_window((800, 600), 1.0).unwrap();
            app.menu.front = front;
            if !front {
                app.session = Some(yr_app::session::load(directory, name, 41).unwrap());
            }
            let original = snapshot(&app);
            let back = if front { Page::Skirmish } else { Page::Pause };
            let (job, sender, _) = LoadJob::channel(back.clone());
            app.load_job = Some(job);
            app.menu.loading = LoadStatus {
                name: "Fixture Battle".into(),
                battle: true,
                stage: LoadStage::Artwork,
                ..Default::default()
            };
            app.open_menu(Page::Loading);

            if let Release::AfterNavigation { code, held: true } = release {
                app.keyboard_input(
                    PhysicalKey::Code(code),
                    ElementState::Pressed,
                    None,
                    false,
                    false,
                );
                assert!(app.menu.keyboard_focus);
            }
            let layout = Layout::for_state(&app.menu, 800, 600);
            let (x, y, _, _) = layout.button(0, Button::Back);
            app.pointer_moved((f64::from(x + 8), f64::from(y + 8)));
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(Button::Back));
            sender
                .send(Ok(Prepared::Match {
                    session: Box::new(yr_app::session::load(directory, name, 42).unwrap()),
                    map: yr_render::render_map(directory, name, 1).unwrap(),
                    map_name: name.into(),
                    save_path: None,
                    boundary_masks: None,
                    sprites: None,
                    audio: Ok(None),
                }))
                .unwrap();
            let keypress = match release {
                Release::AfterModifier(code, state) => Some((code, None, state)),
                Release::AfterUnboundKey(code, text) => Some((code, text, ModifiersState::empty())),
                _ => None,
            };
            if let Some((code, text, modifiers)) = keypress {
                let key = PhysicalKey::Code(code);
                app.keyboard_input(key, ElementState::Pressed, text, false, false);
                app.modifiers_changed(modifiers);
                app.poll_menu_load();
                if front && code == KeyCode::ControlLeft {
                    capture(&app, "modifier-while-held");
                } else if front && code == KeyCode::Space {
                    capture(&app, "unbound-while-held");
                }
                assert_eq!(app.menu.page, Page::Loading, "{code:?}");
                assert_eq!(app.menu.pressed, Some(Button::Back));
                assert_eq!(snapshot(&app), original);
                app.modifiers_changed(ModifiersState::empty());
                app.keyboard_input(key, ElementState::Released, None, false, false);
            }
            if let Release::AfterNavigation { code, held } = release {
                let key = PhysicalKey::Code(code);
                app.keyboard_input(key, ElementState::Pressed, None, held, false);
                if !held {
                    assert!(app.menu.keyboard_focus);
                    assert!(app.menu.pressed.is_none());
                    app.poll_menu_load();
                    assert_eq!(app.menu.page, Page::Closed);
                    assert_eq!(app.session.as_ref().unwrap().seed(), 42);
                    continue;
                }
                app.poll_menu_load();
                if code == KeyCode::ArrowDown {
                    capture(
                        &app,
                        if front {
                            "front-after-repeat"
                        } else {
                            "pause-after-repeat"
                        },
                    );
                }
                assert_eq!(app.menu.page, Page::Loading, "{code:?}");
                assert!(!app.menu.keyboard_focus);
                app.keyboard_input(key, ElementState::Released, None, false, false);
            }
            app.poll_menu_load();
            if front && matches!(release, Release::OnButton) {
                capture(&app, "while-held");
            }
            assert_eq!(app.menu.page, Page::Loading);
            assert_eq!(app.menu.pressed, Some(Button::Back));
            assert!(app.load_job.is_some());
            assert_eq!(snapshot(&app), original);

            match release {
                Release::Outside => app.pointer_moved((400.0, 300.0)),
                Release::AfterFocusLoss => app.focus_changed(false),
                _ => {}
            }
            app.pointer_button(ElementState::Released, MouseButton::Left);
            app.poll_menu_load();
            assert!(app.load_job.is_none());
            if !matches!(release, Release::Outside | Release::AfterFocusLoss) {
                assert_eq!(app.menu.page, back);
                assert_eq!(snapshot(&app), original);
                if front && matches!(release, Release::OnButton) {
                    capture(&app, "released-on-cancel");
                } else if front
                    && matches!(release, Release::AfterModifier(KeyCode::ControlLeft, _))
                {
                    capture(&app, "modifier-released-on-cancel");
                } else if front && matches!(release, Release::AfterUnboundKey(KeyCode::Space, _)) {
                    capture(&app, "unbound-released-on-cancel");
                } else if !front
                    && matches!(
                        release,
                        Release::AfterNavigation {
                            code: KeyCode::ArrowDown,
                            held: true,
                        }
                    )
                {
                    capture(&app, "pause-after-cancel");
                }
            } else {
                assert_eq!(app.menu.page, Page::Closed);
                assert_eq!(app.session.as_ref().unwrap().seed(), 42);
            }
        }
    }
}

#[test]
fn boundary_masks_survive_the_loading_handoff() {
    let fixture = install();
    let parked = Scratch::new();
    let directory = fixture.0.to_str().unwrap();
    let names = ["SHROUD.SHP", "FOG.SHP"];
    for (name, value) in names.into_iter().zip([48, 80]) {
        let count = 47u32;
        let mut sheet = Vec::new();
        for field in [0u16, 60, 30, count as u16] {
            sheet.extend(field.to_le_bytes());
        }
        for index in 0..count {
            for field in [0u16, 0, 60, 30] {
                sheet.extend(field.to_le_bytes());
            }
            sheet.extend(1u32.to_le_bytes());
            sheet.extend([0; 8]);
            sheet.extend((8 + count * 24 + index * 1800).to_le_bytes());
        }
        sheet.extend(vec![value; count as usize * 1800]);
        std::fs::write(fixture.0.join(name), sheet).unwrap();
    }
    let load = |move_sheets| {
        let mut app = new_app(directory.into(), "FIXTURE.MAP".into(), 1);
        app.menu.front = true;
        app.open_menu(Page::Skirmish);
        app.start_menu_load(None);
        assert_eq!(app.menu.page, Page::Loading);
        let job = app.load_job.as_ref().unwrap();
        loop {
            match job.progress.recv_timeout(Duration::from_secs(10)) {
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(error) => panic!("fixture loader did not complete: {error}"),
            }
        }
        if move_sheets {
            for name in names {
                std::fs::rename(fixture.0.join(name), parked.0.join(name)).unwrap();
            }
        }
        app.poll_menu_load();
        assert_eq!(app.menu.page, Page::Closed);
        let masks = app.boundary_masks.as_ref().map(|masks| {
            (
                masks.shroud.sample(46, 20, 10),
                masks.fog.sample(46, 20, 10),
            )
        });
        let session = app.session.as_ref().unwrap();
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        if let Some(dir) = std::env::var_os("OPENYR_BOUNDARY_LOAD_PROOF").filter(|_| move_sheets) {
            std::fs::write(
                PathBuf::from(dir).join("boundary-handoff.png"),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        println!(
            "tick {} after worker handoff, sources moved={move_sheets}, shroud/fog samples {masks:?}",
            session.sim.tick()
        );
        (masks, frame, yr_app::snapshot::encode(session).unwrap())
    };
    let (control, control_frame, control_save) = load(false);
    assert_eq!(control, Some((Some(48), Some(80))));
    let (moved, moved_frame, moved_save) = load(true);
    assert!(moved_save == control_save);
    assert_eq!(moved, control, "window thread reopened the boundary sheets");
    assert!(moved_frame == control_frame);
}

#[test]
fn explored_fog_uses_merged_rules_and_map_flags_after_save_reload() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let map_path = fixture.0.join(name);
    let rules_path = fixture.0.join("RULESMD.INI");
    let base_map = std::fs::read_to_string(&map_path).unwrap();
    let base_rules = std::fs::read_to_string(&rules_path).unwrap();
    let open = || yr_app::session::load(directory, name, 42).unwrap();
    let baseline = yr_app::snapshot::encode(&open()).unwrap();
    let save = fixture.0.join("explored-fog.oyrsave");
    std::fs::write(&save, &baseline).unwrap();

    for (rules_flag, map_override, expected, blend) in [
        ("invalid", "", true, true),
        ("no", "", false, true),
        (
            "no",
            "[MultiplayerDialogSettings]\nFogOfWar=YES",
            true,
            true,
        ),
        (
            "yes",
            "[MultiplayerDialogSettings]\nFogOfWar=0",
            false,
            true,
        ),
        ("yes", "[SpecialFlags]\nFogOfWar=FaLsE", false, true),
        ("no", "[SpecialFlags]\nFogOfWar=invalid", false, true),
        (
            "invalid",
            "[General]\nFogOfWar=no\nBlendedFog=no",
            false,
            false,
        ),
        ("yes", "[General]\nFogOfWar=no\nBlendedFog=0", true, false),
        ("no", "[General]\nBlendedFog=invalid", false, true),
    ] {
        std::fs::write(
            &rules_path,
            base_rules.replace(
                "UnitCount=0",
                &format!("UnitCount=0\nFogOfWar={rules_flag}"),
            ),
        )
        .unwrap();
        std::fs::write(&map_path, format!("{base_map}\n{map_override}\n")).unwrap();
        let fresh = open();
        let loaded = yr_app::snapshot::load(directory, name, &save).unwrap();
        for session in [fresh, loaded] {
            assert_eq!(
                session.explored_terrain_fog, expected,
                "{rules_flag}, {map_override:?}"
            );
            assert_eq!(session.blended_fog, blend);
            assert_eq!(yr_app::snapshot::encode(&session).unwrap(), baseline);
        }
    }
    println!("Nine merged fog configurations match on fresh and loaded sessions with identical save bytes.");
}

#[test]
fn automatic_starts_ignore_wrapped_waypoints_and_round_trip() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let path = fixture.0.join(name);
    let base = std::fs::read_to_string(&path).unwrap();
    let write_map = |first: &str| {
        std::fs::write(
            &path,
            format!("{base}\n[Waypoints]\n{first}\n1=10010\n2=12012\n"),
        )
        .unwrap();
    };
    let options = yr_app::session::StartOptions {
        shared_forces: true,
        units: Some(0),
        ..Default::default()
    };
    let open = || yr_app::session::load_with_options(directory, name, 42, options).unwrap();
    let encode = |session: &Session| yr_app::snapshot::encode(session).unwrap();
    let old_path = fixture.0.join("wrapped.oyrsave");
    let fixed_path = fixture.0.join("checked.oyrsave");

    // A valid explicit (9,9) models the cell the old decoder took from the
    // malformed value, without duplicating that decoder in the test.
    write_map("0=9009");
    let wrapped_bytes = encode(&open());
    std::fs::write(&old_path, &wrapped_bytes).unwrap();
    write_map("");
    let expected_bytes = encode(&open());
    assert_ne!(expected_bytes, wrapped_bytes);

    write_map("0=65545009");
    let preview = yr_app::frontend::load_preview(directory, name, 1).unwrap();
    let starts = [None, Some((10, 10)), Some((12, 12))];
    assert_eq!(&preview.starts[..3], &starts);
    let checked = open();
    let checked_bytes = encode(&checked);
    assert_eq!(checked_bytes, expected_bytes);
    std::fs::write(&fixed_path, &checked_bytes).unwrap();
    let restored = yr_app::snapshot::load(directory, name, &fixed_path).unwrap();
    assert_eq!(encode(&restored), checked_bytes);

    let error = yr_app::snapshot::load(directory, name, &old_path)
        .err()
        .unwrap();
    assert!(error.starts_with("save does not match this map, rules or engine setup"));
    assert_eq!(std::fs::read(&old_path).unwrap(), wrapped_bytes);
    println!("The preview and automatic starts ignored the wrapped waypoint. The corrected match round-tripped exact save bytes, and the old layout reported a setup mismatch.");
}

#[test]
fn automatic_starts_match_preview_for_redefined_waypoints() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let path = fixture.0.join(name);
    let base = std::fs::read_to_string(&path).unwrap();
    let write_map = |waypoints: &str| {
        std::fs::write(&path, format!("{base}\n[Waypoints]\n{waypoints}")).unwrap();
    };
    let options = yr_app::session::StartOptions {
        shared_forces: true,
        units: Some(0),
        ..Default::default()
    };
    let open = || yr_app::session::load_with_options(directory, name, 42, options).unwrap();
    let encode = |session: &Session| yr_app::snapshot::encode(session).unwrap();
    let save = fixture.0.join("waypoints.oyrsave");
    let old_save = fixture.0.join("superseded.oyrsave");

    // Equivalent numbered starts for the first two entries the old loader used.
    write_map("0=9009\n1=10010\n");
    let old = encode(&open());
    std::fs::write(&old_save, &old).unwrap();
    write_map("0=10010\n2=12012\n");
    let expected = encode(&open());
    assert!(old != expected);
    write_map("0=9009\n0=10010\n01=11011\n1=11011\n1=invalid\n2=12012\n");
    let preview = yr_app::frontend::load_preview(directory, name, 1).unwrap();
    assert_eq!(
        &preview.starts[..3],
        &[Some((10, 10)), None, Some((12, 12))]
    );
    let actual = encode(&open());
    assert!(
        actual == expected,
        "Auto used a cell absent from the preview"
    );
    std::fs::write(&save, &actual).unwrap();
    assert_eq!(
        encode(&yr_app::snapshot::load(directory, name, &save).unwrap()),
        actual
    );
    let error = yr_app::snapshot::load(directory, name, &old_save)
        .err()
        .unwrap();
    assert!(error.starts_with("save does not match this map, rules or engine setup"));
    assert_eq!(std::fs::read(&old_save).unwrap(), old);
    println!("Preview and Auto both used cells (10,10) and (12,12). The match round-tripped exact save bytes. The superseded setup reported a mismatch and its file was preserved.");
}

#[test]
fn automatic_starts_skip_aliases_of_the_players_cell() {
    let fixture = install();
    std::fs::write(
        fixture.0.join("ARTMD.INI"),
        "[GACNST]\nFoundation=1x1\n[GAPOWR]\nFoundation=1x1\n[GAREFN]\nFoundation=1x1\n[GAWEAP]\nFoundation=1x1\n[GAPILE]\nFoundation=1x1\n",
    )
    .unwrap();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let path = fixture.0.join(name);
    let base = std::fs::read_to_string(&path).unwrap();
    let write_map = |waypoints: &str| {
        std::fs::write(&path, format!("{base}\n[Waypoints]\n{waypoints}")).unwrap();
    };
    let options = yr_app::session::StartOptions {
        shared_forces: true,
        units: Some(0),
        ..Default::default()
    };
    let open = || yr_app::session::load_with_options(directory, name, 42, options).unwrap();
    let encode = |session: &Session| yr_app::snapshot::encode(session).unwrap();
    write_map("0=9009\n2=12012\n");
    let expected = encode(&open());
    write_map("0=9009\n1=9009\n2=12012\n");
    let preview = yr_app::frontend::load_preview(directory, name, 1).unwrap();
    assert_eq!(
        &preview.starts[..3],
        &[Some((9, 9)), Some((9, 9)), Some((12, 12))]
    );
    let actual = encode(&open());
    assert!(actual == expected, "Auto selected the aliased first cell");
    let new_save = fixture.0.join("distinct.oyrsave");
    std::fs::write(&new_save, &actual).unwrap();
    assert_eq!(
        encode(&yr_app::snapshot::load(directory, name, &new_save).unwrap()),
        actual
    );

    if let Some(path) = std::env::var_os("OPENYR_ALIAS_LEGACY_SAVE") {
        let path = PathBuf::from(path);
        let bytes = std::fs::read(&path).unwrap();
        assert_ne!(bytes, actual);
        let restored = yr_app::snapshot::load(directory, name, &path).unwrap();
        assert_eq!(encode(&restored), bytes);
        let mut app = new_app(directory.into(), name.into(), 1);
        app.session = Some(restored);
        app.open_menu(Page::Pause);
        app.start_load(LoadKind::Match(None));
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "restart did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.menu.page, Page::Closed);
        assert_eq!(encode(app.session.as_ref().unwrap()), actual);
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        println!("The pre-fix aliased save restored byte for byte. Restart used the distinct layout and left the original save unchanged.");
    }

    write_map("0=9009\n");
    let single = encode(&open());
    write_map("0=9009\n1=9009\n");
    assert!(encode(&open()) == single);
    println!("Auto assigned the next distinct cell, preserved all preview indices, and round-tripped the new save. Aliases alone kept the single-start setup.");
}

#[test]
fn menu_worker_prepares_match_audio_with_cancel_and_retry() {
    for saved in [false, true] {
        let fixture = install();
        let directory = fixture.0.to_str().unwrap();
        let map_name = "FIXTURE.MAP";
        let map_path = fixture.0.join(map_name);
        let original = std::fs::read_to_string(&map_path).unwrap();
        let options = yr_app::session::StartOptions {
            units: Some(0),
            ..Default::default()
        };
        let expected =
            yr_app::session::load_with_options(directory, map_name, 42, options).unwrap();
        let expected_bytes = yr_app::snapshot::encode(&expected).unwrap();
        let checkpoint = fixture.0.join("audio.oyrsave");
        std::fs::write(&checkpoint, &expected_bytes).unwrap();
        let request = || LoadRequest {
            kind: LoadKind::Match(saved.then(|| checkpoint.clone())),
            directory: directory.into(),
            map: map_name.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: true,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                ..Default::default()
            },
        };

        let (progress, events) = mpsc::channel();
        let cancelled = Cell::new(false);
        let stop_at_audio = || {
            for event in events.try_iter() {
                if matches!(event, LoadProgress::Status(status) if status.stage == LoadStage::Audio)
                {
                    cancelled.set(true);
                }
            }
            cancelled.get()
        };
        assert_eq!(
            request()
                .prepare(&progress, &stop_at_audio)
                .err()
                .as_deref(),
            Some("Loading cancelled")
        );
        assert!(cancelled.get());

        let (progress, events) = mpsc::channel();
        let removed = Cell::new(false);
        let move_map = || {
            for event in events.try_iter() {
                if matches!(event, LoadProgress::Status(status) if status.stage == LoadStage::Terrain)
                    && !removed.replace(true)
                {
                    std::fs::rename(&map_path, map_path.with_extension("moved")).unwrap();
                }
            }
            false
        };
        let Prepared::Match {
            audio: Ok(Some(_)),
            session,
            ..
        } = request().prepare(&progress, &move_map).unwrap()
        else {
            panic!("retry must return a complete match with prepared audio");
        };
        assert!(removed.get() && !map_path.exists());
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected_bytes);
        assert_eq!(std::fs::read(&checkpoint).unwrap(), expected_bytes);
        assert_eq!(
            std::fs::read_to_string(map_path.with_extension("moved")).unwrap(),
            original
        );
        let mode = if saved { "Saved load" } else { "Fresh start" };
        println!("{mode} cancelled during audio preparation, then prepared audio and identical save bytes after the source map moved.");

        std::fs::rename(map_path.with_extension("moved"), &map_path).unwrap();
        let (progress, events) = mpsc::channel();
        let detached = fixture.0.with_extension("audio-unavailable");
        let moved_directory = Cell::new(false);
        let lose_audio_directory = || {
            for event in events.try_iter() {
                if matches!(event, LoadProgress::Status(status) if status.stage == LoadStage::Audio)
                {
                    std::fs::rename(&fixture.0, &detached).unwrap();
                    moved_directory.set(true);
                }
            }
            false
        };
        let result = request().prepare(&progress, &lose_audio_directory);
        if moved_directory.get() {
            std::fs::rename(detached, &fixture.0).unwrap();
        }
        let Prepared::Match {
            audio: Err(error),
            session,
            ..
        } = result.unwrap()
        else {
            panic!("optional audio must fail without discarding the prepared match");
        };
        assert!(moved_directory.get());
        assert!(!error.is_empty());
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected_bytes);
        println!("{mode} completed with identical save bytes when the audio directory became unavailable.");
    }
}

#[test]
fn restart_keeps_the_saved_match_simulation_rules() {
    let fixture = install();
    // A buildable tank with two steering profiles that can crush the E1
    // and explodes when it is destroyed.
    let rules_path = fixture.0.join("RULESMD.INI");
    let mut rules_ini = std::fs::read_to_string(&rules_path).unwrap();
    rules_ini = rules_ini.replace("4=GAPILE\n", "4=GAPILE\n5=GATECH\n");
    rules_ini.push_str(
        "[MTNK]\nCost=700\nROT=5\nCrusher=yes\nExplodes=yes\nDeathWeapon=Burst\n[E1]\nCost=200\nVeteranAbilities=FIREPOWER\nPrimary=Rifle\nElitePrimary=RifleE\n\
         [Rifle]\nDamage=8\nROF=20\nRange=4\nWarhead=Boom\n[RifleE]\nDamage=20\nROF=20\nRange=4\nWarhead=Boom\n\
         [Burst]\nDamage=80\nWarhead=Boom\n[Boom]\nCellSpread=1\n\
         [GATECH]\nOwner=Americans\nStrength=100\nTechLevel=1\nCost=2000\nPrerequisite=GACNST\nSuperWeapon=ForceShieldSpecial\n\
         [ForceShieldSpecial]\nType=ForceShield\nRechargeTime=5\nIsPowered=true\n\
         [General]\nForceShieldRadius=4\nForceShieldDuration=500\nForceShieldBlackoutDuration=1000\n\
         VeteranRatio=3.0\nVeteranCap=2\nVeteranCombat=1.1\n",
    );
    std::fs::write(rules_path, rules_ini).unwrap();
    std::fs::copy(fixture.0.join("GAPILE.SHP"), fixture.0.join("GATECH.SHP")).unwrap();
    std::fs::write(
        fixture.0.join("ARTMD.INI"),
        b"[General]\n[GATECH]\nFoundation=2x2\n",
    )
    .unwrap();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let seed = 0x1234_5678_9abc_def0;
    let options = yr_app::session::StartOptions {
        credits: Some(5400),
        units: Some(0),
        ..Default::default()
    };
    let finish = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "match worker did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    // How many of the later rules a save has. They arrived in this order,
    // the steering in #1761, crushing in #1783, refineries in #1789,
    // explosions in #1788, ranks in #1785, the Force Shield in #687, what a
    // rank changes in part two of #1785 and elite weapons in part three.
    for (label, rules, later) in [
        ("SplitMix", MatchRules::SplitMix, 0),
        ("Random2 without turn rates", MatchRules::InstantTurns, 0),
        ("Unscaled turns", MatchRules::UnscaledTurns, 0),
        ("Calibrated turns", MatchRules::CalibratedTurns, 0),
        (
            "Field timing without yard turns",
            MatchRules::InstantDeployment,
            0,
        ),
        ("Field timing with earlier steering", MatchRules::Current, 0),
        ("Field timing without crushing", MatchRules::Current, 1),
        (
            "Field timing with first-built refinery",
            MatchRules::Current,
            2,
        ),
        ("Field timing with silent deaths", MatchRules::Current, 3),
        ("Field timing without ranks", MatchRules::Current, 4),
        ("Field timing without Force Shield", MatchRules::Current, 5),
        (
            "Field timing with ranks as a marker",
            MatchRules::Current,
            6,
        ),
        ("Field timing without elite weapons", MatchRules::Current, 7),
        ("Field timing", MatchRules::Current, 8),
    ] {
        let [measured, crushing, nearest, explosions, ranks, force_shield, bonuses, elites] =
            [1, 2, 3, 4, 5, 6, 7, 8].map(|n| later >= n);
        let legacy = rules == MatchRules::SplitMix;
        let mut initial = yr_app::session::load_with_map_and_rules(
            directory,
            map,
            seed,
            options,
            Default::default(),
            rules,
            &|| false,
        )
        .unwrap()
        .session;
        assert_eq!(
            initial.sim.vehicle_turn_rates().is_some(),
            matches!(
                rules,
                MatchRules::Current
                    | MatchRules::InstantDeployment
                    | MatchRules::CalibratedTurns
                    | MatchRules::UnscaledTurns
            )
        );
        assert_eq!(
            initial.sim.calibrated_vehicle_timing(),
            rules == MatchRules::CalibratedTurns
        );
        assert_eq!(
            initial.sim.uses_field_timing(),
            matches!(rules, MatchRules::Current | MatchRules::InstantDeployment)
        );
        assert_eq!(initial.sim.uses_yard_turns(), rules == MatchRules::Current);
        assert_eq!(
            initial.sim.uses_measured_steering(),
            rules == MatchRules::Current
        );
        assert_eq!(initial.sim.crushes_infantry(), rules == MatchRules::Current);
        assert_eq!(
            initial.sim.uses_nearest_refinery(),
            rules == MatchRules::Current
        );
        assert_eq!(
            initial.sim.explodes_on_death(),
            rules == MatchRules::Current
        );
        assert_eq!(initial.sim.promotes_units(), rules == MatchRules::Current);
        assert_eq!(
            initial.sim.force_shield_enabled(),
            rules == MatchRules::Current
        );
        assert_eq!(
            initial.sim.grants_rank_bonuses(),
            rules == MatchRules::Current
        );
        assert_eq!(initial.sim.arms_elites(), rules == MatchRules::Current);
        if rules == MatchRules::Current && !elites {
            let mut bytes = initial.sim.save_bytes().unwrap();
            let find = |bytes: &[u8], text: &[u8]| {
                bytes.windows(text.len()).position(|w| w == text).unwrap()
            };
            let mut strip = |field: &[u8]| {
                let at = find(&bytes, field);
                bytes.drain(at..at + field.len());
            };
            if !nearest {
                strip(br#","nearest_refinery":true"#);
            }
            if !measured {
                strip(br#","measured_steering":true"#);
                // Such a match is older than guns that turn.
                let at = find(&bytes, br#","free_aim":["#);
                let end = at + bytes[at..].iter().position(|b| *b == b']').unwrap();
                bytes.drain(at..=end);
            }
            for (kept, field) in [
                (crushing, &br#","crushing":{"#[..]),
                (explosions, br#","explosions":{"#),
                (elites, br#","elites":{"#),
                (bonuses, br#","bonuses":{"#),
                (ranks, br#","veterancy":{"#),
                (force_shield, br#","force_shield":{"#),
            ] {
                if kept {
                    continue;
                }
                let at = find(&bytes, field);
                let mut depth = 0;
                let end = at
                    + bytes[at..]
                        .iter()
                        .position(|b| {
                            depth += i32::from(*b == b'{') - i32::from(*b == b'}');
                            *b == b'}' && depth == 0
                        })
                        .unwrap();
                bytes.drain(at..=end);
            }
            initial.sim = yr_sim::Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(initial.sim.uses_measured_steering(), measured);
            assert_eq!(initial.sim.crushes_infantry(), crushing);
            assert_eq!(initial.sim.uses_nearest_refinery(), nearest);
            assert_eq!(initial.sim.explodes_on_death(), explosions);
            assert_eq!(initial.sim.promotes_units(), ranks);
            assert_eq!(initial.sim.force_shield_enabled(), force_shield);
            assert_eq!(initial.sim.grants_rank_bonuses(), bonuses);
            assert_eq!(initial.sim.arms_elites(), elites);
        }
        let start_bytes = yr_app::snapshot::encode(&initial).unwrap();
        initial.sim.next_random();
        initial.sim.step(&[]);
        let checkpoint = fixture.0.join(format!("restart-{legacy}.oyrsave"));
        let saved_bytes = yr_app::snapshot::encode(&initial).unwrap();
        assert_ne!(saved_bytes, start_bytes);
        std::fs::write(&checkpoint, &saved_bytes).unwrap();

        let mut app = new_app(directory.into(), map.into(), 1);
        app.open_menu(Page::Pause);
        app.start_menu_load(Some(checkpoint.clone()));
        finish(&mut app);
        let loaded = app.session.as_ref().unwrap();
        assert_eq!(loaded.sim.uses_legacy_kernels(), legacy);
        assert_eq!(loaded.sim.uses_measured_steering(), measured);
        assert_eq!(loaded.sim.crushes_infantry(), crushing);
        assert_eq!(loaded.sim.uses_nearest_refinery(), nearest);
        assert_eq!(loaded.sim.explodes_on_death(), explosions);
        assert_eq!(loaded.sim.promotes_units(), ranks);
        assert_eq!(loaded.sim.force_shield_enabled(), force_shield);
        assert_eq!(loaded.sim.grants_rank_bonuses(), bonuses);
        assert_eq!(loaded.sim.arms_elites(), elites);
        assert_eq!(yr_app::snapshot::encode(loaded).unwrap(), saved_bytes);
        app.open_menu(Page::Abort);
        let activate = |app: &mut App| {
            assert!(app
                .menu
                .buttons()
                .contains(&(yr_app::menu::Button::Restart, true)));
            let effect = app.menu.activate(yr_app::menu::Button::Restart);
            app.apply_menu_effect(effect);
            assert_eq!(app.menu.page, Page::Loading);
        };
        activate(&mut app);
        app.apply_menu_effect(Effect::CancelLoad);
        finish(&mut app);
        assert_eq!(app.menu.page, Page::Abort);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved_bytes
        );
        activate(&mut app);
        finish(&mut app);
        assert_eq!(app.menu.page, Page::Closed);
        let restarted = app.session.as_ref().unwrap();
        assert_eq!(restarted.seed(), seed);
        assert_eq!(restarted.start_options, options);
        assert_eq!(restarted.sim.uses_legacy_kernels(), legacy);
        assert_eq!(restarted.sim.uses_measured_steering(), measured);
        assert_eq!(restarted.sim.crushes_infantry(), crushing);
        assert_eq!(restarted.sim.uses_nearest_refinery(), nearest);
        assert_eq!(restarted.sim.explodes_on_death(), explosions);
        assert_eq!(restarted.sim.promotes_units(), ranks);
        assert_eq!(restarted.sim.force_shield_enabled(), force_shield);
        assert_eq!(restarted.sim.grants_rank_bonuses(), bonuses);
        assert_eq!(restarted.sim.arms_elites(), elites);
        assert_eq!(yr_app::snapshot::encode(restarted).unwrap(), start_bytes);
        assert_eq!(std::fs::read(&checkpoint).unwrap(), saved_bytes);
        println!("{label} restart rebuilt the exact starting save. Cancellation kept the active match and saved file.");
    }

    let mut app = new_app(directory.into(), map.into(), 1);
    app.menu.front = true;
    app.open_menu(Page::Skirmish);
    app.menu.setup.options = options;
    app.apply_menu_effect(Effect::StartMatch);
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    let fresh = &app.session.as_ref().unwrap().sim;
    assert!(!fresh.uses_legacy_kernels() && fresh.uses_measured_steering());
    assert!(fresh.crushes_infantry() && fresh.uses_nearest_refinery());
    assert!(fresh.explodes_on_death() && fresh.promotes_units());
    assert!(fresh.force_shield_enabled() && fresh.grants_rank_bonuses());
    assert!(fresh.arms_elites());
    println!("A fresh Skirmish used Random2 and measured steering.");
}

#[test]
fn menu_worker_cancels_between_map_pack_chunks_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let path = fixture.0.join(map);
    let original = std::fs::read_to_string(&path).unwrap();
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let baseline_preview = yr_app::frontend::load_preview(directory, map, 2).unwrap();
    let baseline_match = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let baseline_save = yr_app::snapshot::encode(&baseline_match).unwrap();
    let save_path = fixture.0.join("chunks.oyrsave");
    std::fs::write(&save_path, &baseline_save).unwrap();

    // Split the same 16 tile records and trailer into two LZO chunks.
    let chunks = concat!(
        "XABYAGkJAAkAAAAAAAAAAAoACQAAAAAAAAAACwAJAAAAAAAAAAAMAAkAAAAAAAAAAAkACgAAAAAA",
        "AAAACgAKAAAAAAAAAAALAAoAAAAAAAAAAAwACgAAAAAAAAAAEQAAYABcAG0JAAsAAAAAAAAAAA",
        "oACwAAAAAAAAAACwALAAAAAAAAAAAMAAsAAAAAAAAAAAkADAAAAAAAAAAACgAMAAAAAAAAAAAL",
        "AAwAAAAAAAAAAAwADAAAAAAAAAAAAAAAABEAAA=="
    );
    let (header, _) = original.split_once("[IsoMapPack5]\n").unwrap();
    std::fs::write(path, format!("{header}[IsoMapPack5]\n1={chunks}\n")).unwrap();

    for (stage, saved, stop_after) in [
        (LoadStage::Preview, false, 4),
        (LoadStage::Session, false, 2),
        (LoadStage::Session, true, 2),
    ] {
        let battle = stage != LoadStage::Preview;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: map.into(),
            scale: 2,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                match progress {
                    LoadProgress::Status(status) if status.stage == stage => {
                        reports.set(reports.get() + 1);
                    }
                    LoadProgress::Preview(_) => panic!("cancelled worker published a preview"),
                    LoadProgress::Status(_) => {}
                }
            }
            if reports.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            checks.get() >= stop_after
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(
            error, "[IsoMapPack5]: map pack decoding cancelled",
            "{stage:?}, saved={saved}"
        );
        assert_eq!(checks.get(), stop_after);
        assert_eq!(std::fs::read(&save_path).unwrap(), baseline_save);

        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(
                    (preview.width, preview.height),
                    (baseline_preview.width, baseline_preview.height)
                );
                assert_eq!(preview.rgba, baseline_preview.rgba);
            }
            Prepared::Match { session, .. } if battle => {
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), baseline_save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!("{stage:?}, saved={saved}, stopped before decoding the second chunk. Retry reproduced the original output.");
    }
}

#[test]
fn menu_worker_cancels_external_map_reads_before_finishing_the_file() {
    let fixture = install();
    let external = Scratch::new();
    let path = external.0.join("external.map");
    let mut bytes = b"; Authored padding for the external map read\n".repeat(6000);
    bytes.extend(std::fs::read(fixture.0.join("FIXTURE.MAP")).unwrap());
    assert!(bytes.len() > 3 * 64 * 1024);
    std::fs::write(&path, &bytes).unwrap();

    for (stage, stop_after) in [(LoadStage::Preview, 4), (LoadStage::Session, 2)] {
        let battle = stage != LoadStage::Preview;
        let request = LoadRequest {
            kind: if battle {
                LoadKind::Match(None)
            } else {
                LoadKind::Preview
            },
            directory: fixture.0.to_str().unwrap().into(),
            map: path.to_str().unwrap().into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options: yr_app::session::StartOptions {
                units: Some(0),
                ..Default::default()
            },
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let started = Cell::new(false);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                if matches!(progress, LoadProgress::Status(status) if status.stage == stage) {
                    started.set(true);
                }
            }
            if started.get() {
                checks.set(checks.get() + 1);
            }
            checks.get() >= stop_after
        };
        let error = request.prepare(&tx, &stop).err().expect("worker cancelled");
        assert!(
            error.ends_with(": Map reading cancelled"),
            "{stage:?}: {error}"
        );
        assert_eq!(checks.get(), stop_after);
        println!(
            "{stage:?} stopped during the read of an authored {}-byte external map.",
            bytes.len()
        );
    }

    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let directory = fixture.0.to_str().unwrap();
    let map = path.to_str().unwrap();
    // The worker normalizes sprite-bank cancellation to "Loading cancelled".
    // Check its source directly to distinguish an interrupted read from later art checks.
    let checks = Cell::new(0);
    let stop = || {
        checks.set(checks.get() + 1);
        checks.get() >= 4
    };
    let error = yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &stop)
        .err()
        .expect("sprite bank cancelled");
    assert!(error.ends_with(": Map reading cancelled"), "{error}");
    println!("Artwork stopped during the read of the same external map.");
    yr_render::sprites::SpriteBank::open(directory, map).unwrap();

    let preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    let expected = yr_app::frontend::load_preview(directory, "FIXTURE.MAP", 1).unwrap();
    assert_eq!(preview.rgba, expected.rgba);
    let restored = yr_app::session::load(directory, map, 42).unwrap();
    let expected = yr_app::session::load(directory, "FIXTURE.MAP", 42).unwrap();
    assert_eq!(restored.sim.state_hash(), expected.sim.state_hash());
    println!("Retry rendered the same preview pixels and built the same simulation as the installed fixture.");
}

#[test]
fn menu_worker_cancels_a_saved_match_during_the_file_read() {
    let fixture = install();
    let map = "FIXTURE.MAP";
    let directory = fixture.0.to_str().unwrap();
    let checkpoint = fixture.0.join("read.oyrsave");
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut original = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    original
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 256, 256));
    let bytes = yr_app::snapshot::encode(&original).unwrap();
    assert!(bytes.len() > 2 * 64 * 1024);
    std::fs::write(&checkpoint, &bytes).unwrap();

    let request = || LoadRequest {
        kind: LoadKind::Match(Some(checkpoint.clone())),
        directory: directory.into(),
        map: map.into(),
        scale: 1,
        seed: 42,
        setup: MatchRules::Current.into(),
        prepare_audio: false,
        options,
        config: Default::default(),
        back: Page::Load,
        status: LoadStatus {
            battle: true,
            ..Default::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    let reading = Cell::new(false);
    let resolved = Cell::new(false);
    let checks = Cell::new(0);
    let stop = || {
        for progress in rx.try_iter() {
            if let LoadProgress::Status(status) = progress {
                reading.set(true);
                resolved.set(resolved.get() || !status.map_name.is_empty());
            }
        }
        if reading.get() && !resolved.get() {
            checks.set(checks.get() + 1);
        }
        checks.get() >= 4
    };
    let result = request().prepare(&tx, &stop);
    assert!(
        !resolved.get(),
        "the worker published save metadata before observing Cancel"
    );
    assert!(matches!(result, Err(ref error) if error == "Loading cancelled"));
    assert_eq!(checks.get(), 4);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), bytes);

    let (tx, _rx) = mpsc::channel();
    let Prepared::Match { session, .. } = request().prepare(&tx, &|| false).unwrap() else {
        panic!("retry did not restore the match");
    };
    assert_eq!(yr_app::snapshot::encode(&session).unwrap(), bytes);
    println!(
        "Cancelled the {}-byte save read before loading metadata. Retry restored identical bytes.",
        bytes.len()
    );
}

#[test]
fn selected_speed_keeps_the_window_clock_exact_and_bounds_long_stalls() {
    use yr_app::match_config::{GameSpeed, MatchConfig};
    use yr_sim::{Command, OWNER_PLAYER};

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    for (speed, rate) in [
        (GameSpeed::Normal, 15),
        (GameSpeed::Fast, 30),
        (GameSpeed::VeryFast, 60),
        (GameSpeed::Slow, 10),
    ] {
        let open = || {
            yr_app::session::load_with_config(
                directory,
                map,
                42,
                Default::default(),
                MatchConfig {
                    speed,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let mut app = new_app(directory.into(), map.into(), 1);
        app.session = Some(open());
        let mut reference = open();
        let initial = reference.sim.tick();
        let epoch = app.last_tick;
        let mut elapsed = 0;
        for milliseconds in [10, 98, 37, 215, 140, 200, 119, 181]
            .into_iter()
            .cycle()
            .take(60 * 8)
        {
            elapsed += milliseconds;
            app.advance_clock(epoch + Duration::from_millis(elapsed));
            assert_eq!(
                app.session.as_ref().unwrap().sim.tick(),
                initial + elapsed * rate / 1000,
                "{speed:?} after {elapsed} ms"
            );
        }
        assert_eq!(elapsed, 60_000);
        let step_reference = |reference: &mut Session, count, commands: &[Command]| {
            for step in 0..count {
                reference.step(if step == 0 { commands } else { &[] });
                reference.sim.drain_events();
            }
        };
        let assert_synced = |app: &App, reference: &Session| {
            assert!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap()
                    == yr_app::snapshot::encode(reference).unwrap(),
                "{speed:?} differs from direct stepping"
            );
        };
        step_reference(&mut reference, 60 * rate, &[]);
        assert_synced(&app, &reference);
        let stalled = epoch + Duration::from_secs(120);
        assert!(app.advance_clock(stalled));
        step_reference(&mut reference, rate / 4, &[]);
        assert_synced(&app, &reference);
        assert!(!app.advance_clock(stalled));
        app.open_menu(Page::Pause);
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        app.open_menu(Page::Closed);
        assert!(app.advance_clock(app.last_tick + speed.tick()));
        step_reference(&mut reference, 1, &[]);
        assert_synced(&app, &reference);

        let decisive: Vec<_> = reference
            .sim
            .buildings()
            .iter()
            .filter(|building| building.owner == OWNER_PLAYER)
            .map(|building| Command::Destroy { id: building.id })
            .collect();
        assert!(!decisive.is_empty());
        step_reference(&mut reference, 1, &decisive);
        assert_eq!(reference.outcome, Outcome::Lost);
        app.pending = decisive;
        assert!(app.advance_clock(app.last_tick + Duration::from_secs(60)));
        assert_eq!(app.menu.page, Page::Result(false));
        assert_synced(&app, &reference);
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        assert_synced(&app, &reference);
        println!("{speed:?} ran {} ticks in 60 seconds, admitted {} after a stall, and matched direct stepping through pause and the decisive result.", 60 * rate, rate / 4);
    }
}

#[test]
fn headless_frame_timing_matches_saved_speed_and_wav() {
    use yr_app::match_config::{GameSpeed, MatchConfig};
    use yr_app::snapshot;

    let fixture = install();
    let root = &fixture.0;
    let directory = root.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let mut equal_tick_frame = None;
    for (speed, rate) in [
        (GameSpeed::Slow, 10),
        (GameSpeed::Normal, 15),
        (GameSpeed::Fast, 30),
        (GameSpeed::VeryFast, 60),
    ] {
        let mut reference = yr_app::session::load_with_config(
            directory,
            map,
            42,
            Default::default(),
            MatchConfig {
                speed,
                ..Default::default()
            },
        )
        .unwrap();
        for _ in 0..3 {
            reference.step(&[]);
            reference.sim.drain_events();
        }
        assert_eq!(reference.sim.tick(), 4);
        let input = root.join("input.oyrsave");
        let output = root.join("output.oyrsave");
        let saved = snapshot::encode(&reference).unwrap();
        std::fs::write(&input, &saved).unwrap();
        let capture = root.join(speed.label());
        crate::run(
            &[
                directory,
                map,
                "--load",
                input.to_str().unwrap(),
                "--passive",
                "--frames",
                capture.to_str().unwrap(),
                "8",
                "4",
                "5",
                "8",
                "--ticks",
                "10",
                "--save",
                output.to_str().unwrap(),
            ]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        )
        .unwrap();

        let wav = yr_formats::audio::decode_wav(&std::fs::read(capture.join("audio.wav")).unwrap())
            .unwrap();
        assert_eq!((wav.sample_rate, wav.channels), (44_100, 2));
        let samples_per_tick = 44_100 / rate;
        assert_eq!(wav.samples.len() / 2, 6 * samples_per_tick);
        let timing_path = capture.join("frame-timing.json");
        let timing: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&timing_path).unwrap()).unwrap();
        assert_eq!(
            timing,
            serde_json::json!({
                "ticks_per_second": rate,
                "audio_sample_rate": wav.sample_rate,
                "start_tick": 4,
                "end_tick": 10,
                "audio_frame_count": wav.samples.len() / 2,
                "frames": [
                    {"tick": 4, "audio_start_frame": 0, "audio_end_frame": 0},
                    {"tick": 5, "audio_start_frame": 0, "audio_end_frame": samples_per_tick},
                    {"tick": 8, "audio_start_frame": 3 * samples_per_tick, "audio_end_frame": 4 * samples_per_tick}
                ]
            })
        );

        let png_path = capture.join("frame-00008.png");
        let frame = std::fs::read(&png_path).unwrap();
        if let Some(expected) = &equal_tick_frame {
            assert!(expected == &frame, "tick 8 pixels differ at {speed:?}");
        } else {
            equal_tick_frame = Some(frame);
        }
        for _ in 4..10 {
            reference.step(&[]);
            reference.sim.drain_events();
        }
        assert_eq!(std::fs::read(&input).unwrap(), saved);
        assert_eq!(
            std::fs::read(&output).unwrap(),
            snapshot::encode(&reference).unwrap()
        );

        if let Some(dir) = std::env::var_os("OPENYR_FRAME_TIMING_PROOF") {
            let dir = PathBuf::from(dir);
            std::fs::copy(timing_path, dir.join(format!("{}.json", speed.label()))).unwrap();
            if speed == GameSpeed::Normal {
                std::fs::copy(png_path, dir.join("frame-00008.png")).unwrap();
            }
        }
        println!("{speed:?} exported ticks 4, 5 and 8 in order at {rate} Hz, with {} WAV stereo frames and the direct-step save.", wav.samples.len() / 2);
    }
    println!("Equal-tick frames matched at all four speeds.");
}

#[test]
fn oversized_saved_match_is_rejected_before_buffering_and_can_be_retried() {
    let fixture = install();
    let map = "FIXTURE.MAP";
    let directory = fixture.0.to_str().unwrap();
    let checkpoint = fixture.0.join("oversized.oyrsave");
    let oversized = 128 * 1024 * 1024;
    let file = std::fs::File::create(&checkpoint).unwrap();
    file.set_len(oversized).unwrap();
    drop(file);

    let checks = Cell::new(0);
    let resolved = Cell::new(false);
    let result = yr_app::snapshot::load_from_menu_with_cancel(
        directory,
        map,
        &checkpoint,
        |_, _| {
            resolved.set(true);
            Ok(())
        },
        &|| {
            checks.set(checks.get() + 1);
            // The second check would precede the first payload read.
            checks.get() > 1
        },
    );
    assert!(matches!(result, Err(ref error)
        if error == "invalid or truncated OpenYR match save (limit 64 MiB)"));
    assert_eq!(checks.get(), 1);
    assert!(!resolved.get());
    assert_eq!(std::fs::metadata(&checkpoint).unwrap().len(), oversized);

    let original = yr_app::session::load(directory, map, 42).unwrap();
    let bytes = yr_app::snapshot::encode(&original).unwrap();
    std::fs::write(&checkpoint, &bytes).unwrap();
    let (restored, resolved_map) =
        yr_app::snapshot::load_from_menu(directory, map, &checkpoint).unwrap();
    assert_eq!(resolved_map, map);
    assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), bytes);
    println!("The 128 MiB sparse save was rejected before the first read or metadata callback. The replacement restored exact save bytes.");
}

#[test]
fn saved_match_lookup_reuses_catalog_during_reconstruction() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let map_path = fixture.0.join(map);
    let moved_map = map_path.with_extension("moved");
    let checkpoint = fixture.0.join("catalog.oyrsave");
    let original = yr_app::session::load(directory, map, 42).unwrap();
    let bytes = yr_app::snapshot::encode(&original).unwrap();
    std::fs::write(&checkpoint, &bytes).unwrap();

    let explicit = yr_app::snapshot::load(directory, map, &checkpoint).unwrap();
    assert_eq!(yr_app::snapshot::encode(&explicit).unwrap(), bytes);
    let (restored, resolved) = yr_app::snapshot::load_from_menu_with_metadata(
        directory,
        "unused-fallback.map",
        &checkpoint,
        |saved_map, config| {
            assert_eq!(saved_map, map);
            assert_eq!(config, &original.match_config);
            std::fs::rename(&map_path, &moved_map).unwrap();
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(resolved, map);
    assert_eq!(restored.sim.state_hash(), original.sim.state_hash());
    assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), bytes);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), bytes);

    let Err(error) =
        yr_app::snapshot::load_from_menu_with_metadata(directory, map, &checkpoint, |_, _| {
            panic!("missing maps must be rejected before reporting metadata")
        })
    else {
        panic!("a new load must report the missing map");
    };
    assert_eq!(
        error,
        "saved map FIXTURE.MAP is missing from the selected game data"
    );
    println!("Saved-map metadata survived a rename. Reconstruction and explicit loading preserved the exact save bytes, and a new lookup reported the missing map.");

    let fallback = moved_map.to_str().unwrap();
    let legacy = yr_app::session::load_with_options(
        directory,
        fallback,
        42,
        yr_app::session::StartOptions {
            shared_forces: false,
            ..Default::default()
        },
    )
    .unwrap();
    let legacy_bytes = yr_app::snapshot::encode(&legacy).unwrap();
    assert_eq!(&legacy_bytes[8..12], &1u32.to_le_bytes());
    let legacy_path = fixture.0.join("legacy.oyrsave");
    std::fs::write(&legacy_path, &legacy_bytes).unwrap();
    let (restored, resolved) =
        yr_app::snapshot::load_from_menu(directory, fallback, &legacy_path).unwrap();
    assert_eq!(resolved, fallback);
    assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), legacy_bytes);
    println!("A version 1 save used the fallback map and retained its exact bytes.");
}

#[test]
fn saved_match_load_passes_cancellation_into_snapshot_decoding() {
    let fixture = install();
    let map = "FIXTURE.MAP";
    let directory = fixture.0.to_str().unwrap();
    let checkpoint = fixture.0.join("decode.oyrsave");
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let terrain_checks = Cell::new(0);
    let mut original = yr_app::session::load_with_config_and_cancel(
        directory,
        map,
        42,
        options,
        Default::default(),
        &|| {
            terrain_checks.set(terrain_checks.get() + 1);
            false
        },
    )
    .unwrap();
    original
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 128, 128));
    let bytes = yr_app::snapshot::encode(&original).unwrap();
    std::fs::write(&checkpoint, &bytes).unwrap();

    let metadata_sent = Cell::new(false);
    let checks = Cell::new(0);
    let Err(error) = yr_app::snapshot::load_from_menu_with_cancel(
        directory,
        map,
        &checkpoint,
        |saved_map, _| {
            assert_eq!(saved_map, map);
            metadata_sent.set(true);
            Ok(())
        },
        &|| {
            if metadata_sent.get() {
                checks.set(checks.get() + 1);
            }
            // Pass reconstruction and then cancel during simulation JSON decoding.
            checks.get() == terrain_checks.get() + 3
        },
    ) else {
        panic!("saved load must stop during decoding");
    };
    assert_eq!(error, "Loading cancelled");
    assert_eq!(std::fs::read(&checkpoint).unwrap(), bytes);

    let (retry, _) = yr_app::snapshot::load_from_menu(directory, map, &checkpoint).unwrap();
    assert_eq!(yr_app::snapshot::encode(&retry).unwrap(), bytes);
    println!("Saved-match decode cancelled after reconstruction. Retry restored the exact original envelope and simulation bytes.");
}

#[test]
fn menu_worker_cancels_initial_session_placement_and_retries() {
    use std::fmt::Write;

    let fixture = install();
    std::fs::write(
        fixture.0.join("ARTMD.INI"),
        "[GACNST]\nFoundation=1x1\n[GAPOWR]\nFoundation=1x1\n[GAREFN]\nFoundation=1x1\n[GAWEAP]\nFoundation=1x1\n[GAPILE]\nFoundation=1x1\n",
    )
    .unwrap();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let path = fixture.0.join(map);
    let mut source = std::fs::read_to_string(&path).unwrap();
    source.push_str("\n[Waypoints]\n0=9009\n1=12012\n[Structures]\n");
    for index in 0..130 {
        writeln!(source, "{index}=Neutral,UNKNOWN,256,30,30,0").unwrap();
    }
    source.push_str("[Units]\n");
    for index in 0..130 {
        writeln!(source, "{index}=Neutral,UNKNOWN,256,30,30,0").unwrap();
    }
    std::fs::write(path, source).unwrap();
    let request = || LoadRequest {
        kind: LoadKind::Match(None),
        directory: directory.into(),
        map: map.into(),
        scale: 1,
        seed: 42,
        setup: MatchRules::Current.into(),
        prepare_audio: false,
        options: yr_app::session::StartOptions {
            shared_forces: true,
            units: Some(1),
            ..Default::default()
        },
        config: Default::default(),
        back: Page::Skirmish,
        status: LoadStatus {
            battle: true,
            reuse_front_preview: true,
            ..Default::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    let checks = Cell::new(0);
    let terrain_started = Cell::new(false);
    let Prepared::Match { session, .. } = request()
        .prepare(&tx, &|| {
            for progress in rx.try_iter() {
                if matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Terrain) {
                    terrain_started.set(true);
                }
            }
            if !terrain_started.get() {
                checks.set(checks.get() + 1);
            }
            false
        })
        .unwrap()
    else {
        panic!("expected a match");
    };
    for owner in [yr_sim::OWNER_PLAYER, yr_sim::OWNER_ENEMY] {
        assert_eq!(
            session
                .sim
                .units()
                .iter()
                .filter(|unit| unit.owner == owner)
                .count(),
            1
        );
    }
    let expected = yr_app::snapshot::encode(&session).unwrap();
    let mut placement_stops = 0;
    for cancel_at in 1..=checks.get() {
        let (tx, rx) = mpsc::channel();
        let step = Cell::new(0);
        let result = request().prepare(&tx, &|| {
            step.set(step.get() + 1);
            step.get() >= cancel_at
        });
        let Err(error) = result else {
            panic!("expected cancellation before terrain rendering");
        };
        if error == "Initial match placement cancelled" {
            placement_stops += 1;
            assert!(rx.try_iter().all(|progress| matches!(
                progress,
                LoadProgress::Status(status) if status.stage == LoadStage::Session
            )));
        }
    }
    // Three batches per record list, two bases, two units and the commit check.
    assert_eq!(placement_stops, 11);
    let (tx, _rx) = mpsc::channel();
    let Prepared::Match { session, .. } = request().prepare(&tx, &|| false).unwrap() else {
        panic!("retry did not prepare a match");
    };
    assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected);
    println!("Eleven initial placement checkpoints stop before Terrain progress. The retry preserves both starting forces and all save bytes.");
}

#[test]
fn menu_worker_cancels_simulation_terrain_before_rendering() {
    let fixture = install();
    let map = "FIXTURE.MAP";
    let directory = fixture.0.to_str().unwrap();
    let checkpoint = fixture.0.join("terrain.oyrsave");
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let expected = yr_app::snapshot::encode(&expected).unwrap();
    std::fs::write(&checkpoint, &expected).unwrap();

    for saved in [false, true] {
        let request = || LoadRequest {
            kind: LoadKind::Match(saved.then(|| checkpoint.clone())),
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                reuse_front_preview: !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let sessions = Cell::new(0);
        let checks = Cell::new(0);
        let advanced = Cell::new(false);
        let stop = || {
            for progress in rx.try_iter() {
                if matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Session)
                {
                    sessions.set(sessions.get() + 1);
                    checks.set(0);
                } else {
                    advanced.set(true);
                }
            }
            if sessions.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            // The installed fixture has one packed terrain chunk before grid setup.
            checks.get() >= 3
        };
        let error = request().prepare(&tx, &stop).err().unwrap();
        let label = if saved {
            "saved restore"
        } else {
            "fresh start"
        };
        assert!(!advanced.get(), "{label} entered background preparation");
        assert_eq!(error, "Map rendering cancelled");
        assert_eq!(checks.get(), 3);
        assert_eq!(std::fs::read(&checkpoint).unwrap(), expected);

        let (tx, _rx) = mpsc::channel();
        let Prepared::Match { session, .. } = request().prepare(&tx, &|| false).unwrap() else {
            panic!("retry did not return a match");
        };
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected);
        println!("{label} cancelled during simulation terrain construction. Retry produced identical match bytes.");
    }
}

#[test]
fn menu_worker_cancels_artwork_during_sprite_bank_preparation() {
    let fixture = install();
    let path = fixture.0.join("FIXTURE.MAP");
    let map = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        path,
        format!(
            "{map}\n[Structures]\n0=Neutral,GACNST,256,9,9,0,None,0,0,1,0,0,0,0,0\n\
                 1=Neutral,GAPOWR,256,10,9,0,None,0,0,1,0,0,0,0,0\n"
        ),
    )
    .unwrap();
    let request = || LoadRequest {
        kind: LoadKind::Match(None),
        directory: fixture.0.to_str().unwrap().into(),
        map: "FIXTURE.MAP".into(),
        scale: 1,
        seed: 42,
        setup: MatchRules::Current.into(),
        prepare_audio: false,
        options: yr_app::session::StartOptions {
            units: Some(0),
            ..Default::default()
        },
        config: Default::default(),
        back: Page::Skirmish,
        status: LoadStatus {
            battle: true,
            reuse_front_preview: true,
            ..Default::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    let artwork = Cell::new(false);
    let checks = Cell::new(0);
    let stop = || {
        for progress in rx.try_iter() {
            if matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Artwork)
            {
                artwork.set(true);
            }
        }
        if artwork.get() {
            checks.set(checks.get() + 1);
        }
        checks.get() >= 6
    };
    let result = request().prepare(&tx, &stop);
    assert!(
        matches!(result, Err(ref error) if error == "Loading cancelled"),
        "the worker completed Artwork after {} cancellation checks",
        checks.get()
    );
    assert!(artwork.get());

    let (tx, _rx) = mpsc::channel();
    let Prepared::Match {
        session, sprites, ..
    } = request().prepare(&tx, &|| false).unwrap()
    else {
        panic!("retry did not prepare the match");
    };
    assert!(sprites.is_some());
    let expected = yr_app::session::load_with_options(
        fixture.0.to_str().unwrap(),
        "FIXTURE.MAP",
        42,
        request().options,
    )
    .unwrap();
    assert_eq!(
        yr_app::snapshot::encode(&session).unwrap(),
        yr_app::snapshot::encode(&expected).unwrap()
    );
    println!("Artwork cancelled during sprite-bank preparation. Retry returned a complete bank and identical match bytes.");
}

#[test]
fn fresh_match_reuses_the_session_map_after_its_external_file_disappears() {
    let fixture = install();
    std::fs::write(fixture.0.join("ARTMD.INI"), "[GACNST]\nFoundation=1x1\n").unwrap();
    // A 1x1 body and its shadow, with a 24-byte header per frame.
    let mut yard = Vec::new();
    for value in [0u16, 1, 1, 2] {
        yard.extend(value.to_le_bytes());
    }
    for offset in [56u32, 57] {
        for value in [0u16, 0, 1, 1] {
            yard.extend(value.to_le_bytes());
        }
        yard.extend(1u32.to_le_bytes());
        yard.extend([0; 8]);
        yard.extend(offset.to_le_bytes());
    }
    yard.extend([1, 0]);
    std::fs::write(fixture.0.join("GACNST.SHP"), yard).unwrap();
    let external = Scratch::new();
    let path = external.0.join("external.map");
    let terrain = std::fs::read_to_string(fixture.0.join("FIXTURE.MAP")).unwrap();
    std::fs::write(
        &path,
        format!("{terrain}\n[Colors]\nFixtureBlue=160,255,200\n[FixtureHouse]\nColor=FixtureBlue\n[Structures]\n0=FixtureHouse,GACNST,256,9,9,0\n"),
    )
    .unwrap();
    let request = || LoadRequest {
        kind: LoadKind::Match(None),
        directory: fixture.0.to_str().unwrap().into(),
        map: path.to_str().unwrap().into(),
        scale: 2,
        seed: 42,
        setup: MatchRules::Current.into(),
        prepare_audio: false,
        options: yr_app::session::StartOptions {
            units: Some(0),
            ..Default::default()
        },
        config: Default::default(),
        back: Page::Skirmish,
        status: LoadStatus {
            battle: true,
            reuse_front_preview: true,
            ..Default::default()
        },
    };
    let summarize = |prepared| {
        let Prepared::Match {
            map,
            session,
            sprites: Some(sprites),
            ..
        } = prepared
        else {
            panic!("expected a complete match and sprite bank");
        };
        let color = sprites
            .borrow()
            .map_structure_color("GACNST", (9, 9))
            .expect("map construction yard uses live artwork");
        (
            map.width,
            map.height,
            map.rgba,
            color,
            yr_app::snapshot::encode(&session).unwrap(),
        )
    };
    let (tx, _rx) = mpsc::channel();
    let baseline = summarize(request().prepare(&tx, &|| false).unwrap());
    let (tx, rx) = mpsc::channel();
    let remove_after_session = || {
        for progress in rx.try_iter() {
            if matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Terrain)
            {
                std::fs::rename(&path, path.with_extension("moved")).unwrap();
            }
        }
        false
    };
    let result = summarize(request().prepare(&tx, &remove_after_session).unwrap());
    assert!(!path.exists());
    assert_eq!(result, baseline);
    println!("Removing the external map at Terrain kept the background pixels, live yard colour and save bytes identical.");
}

#[test]
fn battle_preview_and_terrain_reuse_the_session_map() {
    for saved in [false, true] {
        let fixture = install();
        let directory = fixture.0.to_str().unwrap();
        let map_name = "FIXTURE.MAP";
        let map_path = fixture.0.join(map_name);
        if saved {
            let map = std::fs::read_to_string(&map_path).unwrap();
            std::fs::write(
                &map_path,
                format!("{map}\n[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n"),
            )
            .unwrap();
        }
        let options = yr_app::session::StartOptions {
            units: Some(0),
            ..Default::default()
        };
        let expected =
            yr_app::session::load_with_options(directory, map_name, 42, options).unwrap();
        let bytes = yr_app::snapshot::encode(&expected).unwrap();
        let checkpoint = fixture.0.join("battle.oyrsave");
        std::fs::write(&checkpoint, &bytes).unwrap();
        let expected_preview = yr_app::frontend::load_preview(directory, map_name, 2).unwrap();
        let expected_map = yr_render::render_map_background(directory, map_name, 2).unwrap();

        let (progress, events) = mpsc::channel();
        let sent_preview = Cell::new(None);
        let moved = Cell::new(false);
        let move_after_session = || {
            for event in events.try_iter() {
                match event {
                    LoadProgress::Status(status)
                        if status.stage == LoadStage::Terrain && !moved.replace(true) =>
                    {
                        assert_eq!(status.map_name, map_name);
                        std::fs::rename(&map_path, map_path.with_extension("moved")).unwrap();
                    }
                    LoadProgress::Preview(preview) => {
                        assert!(moved.get());
                        assert!(sent_preview.replace(Some(preview)).is_none());
                    }
                    LoadProgress::Status(_) => {}
                }
            }
            false
        };
        let request = LoadRequest {
            kind: LoadKind::Match(saved.then_some(checkpoint)),
            directory: directory.into(),
            map: if saved { "unused.map" } else { map_name }.into(),
            scale: 2,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                ..Default::default()
            },
        };
        let Prepared::Match {
            map,
            session,
            sprites,
            ..
        } = request.prepare(&progress, &move_after_session).unwrap()
        else {
            panic!("expected the loaded battle");
        };
        assert!(!map_path.exists());
        assert!(sprites.is_some());
        let preview = sent_preview.take().expect("worker published the preview");
        assert_eq!(preview.authored, saved);
        assert_eq!(
            (preview.width, preview.height),
            (expected_preview.width, expected_preview.height)
        );
        assert_eq!(preview.rgba, expected_preview.rgba);
        assert_eq!(
            (map.width, map.height),
            (expected_map.width, expected_map.height)
        );
        assert_eq!(map.rgba, expected_map.rgba);
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), bytes);
        if let Some(dir) = std::env::var_os("OPENYR_SHARED_MAP_PROOF") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let name = if saved { "saved" } else { "restart" };
            for (layer, width, height, rgba) in [
                ("preview", preview.width, preview.height, &preview.rgba),
                ("terrain", map.width, map.height, &map.rgba),
            ] {
                std::fs::write(
                    dir.join(format!("{name}-{layer}.png")),
                    yr_render::png::encode_rgba(width, height, rgba),
                )
                .unwrap();
            }
        }
        println!(
            "{} retained its {} preview, battlefield pixels and save bytes after the map was renamed.",
            if saved { "Saved match" } else { "Restart" },
            if saved { "authored" } else { "generated" },
        );
    }
}

#[test]
fn menu_worker_cancels_generated_preview_and_match_rasters_during_rendering() {
    let fixture = install();
    let checkpoint = fixture.0.join("match.oyrsave");
    for (battle, saved) in [(false, false), (true, false), (true, true)] {
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| checkpoint.clone()))
            } else {
                LoadKind::Preview
            },
            directory: fixture.0.to_str().unwrap().into(),
            map: "FIXTURE.MAP".into(),
            scale: 2,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options: yr_app::session::StartOptions {
                units: Some(0),
                ..Default::default()
            },
            config: Default::default(),
            back: if battle {
                Page::Skirmish
            } else {
                Page::SinglePlayer
            },
            status: LoadStatus {
                battle,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let previews = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                match progress {
                    LoadProgress::Status(status) => {
                        assert_ne!(status.stage, LoadStage::Artwork, "cancel before artwork");
                        if status.stage
                            == if battle {
                                LoadStage::Terrain
                            } else {
                                LoadStage::Preview
                            }
                        {
                            reports.set(reports.get() + 1);
                        }
                    }
                    LoadProgress::Preview(_) => previews.set(previews.get() + 1),
                }
            }
            // Battle loads report Terrain again after the preview. Wait for
            // that report so this cancellation checks the match raster.
            if reports.get() == if battle { 2 } else { 1 } {
                checks.set(checks.get() + 1);
            }
            // These checks run after the small fixture's tile pass begins
            // initializing raster rows. No waiter or host deadline is needed.
            checks.get() == 128
        };
        let failure = request().prepare(&tx, &stop).err().unwrap();
        assert_eq!(failure, "Map rendering cancelled");
        assert_eq!(checks.get(), 128);
        assert_eq!(previews.get(), usize::from(battle));

        let (retry_tx, _retry_rx) = mpsc::channel();
        let retry = request().prepare(&retry_tx, &|| false).unwrap();
        let (description, width, height) = match retry {
            Prepared::Preview(preview) if !battle => {
                assert!(!preview.authored);
                ("generated preview", preview.width, preview.height)
            }
            Prepared::Match { map, session, .. } if battle => {
                assert!(map.terrain_coverage.is_some());
                assert_eq!(session.sim.tick(), 1);
                let description = if saved {
                    assert_eq!(
                        yr_app::snapshot::encode(&session).unwrap(),
                        std::fs::read(&checkpoint).unwrap()
                    );
                    "saved match background"
                } else {
                    yr_app::snapshot::save(&session, &checkpoint).unwrap();
                    "fresh match background"
                };
                (description, map.width, map.height)
            }
            _ => panic!("unexpected retry result"),
        };
        println!(
            "{description} stopped after {} render checks. Retry returned {width}x{height}.",
            checks.get()
        );
    }
}

#[test]
fn fresh_skirmish_start_reuses_the_accepted_preview() {
    fn finish(app: &mut App) -> usize {
        let mut previews = 0;
        let job = app.load_job.as_ref().unwrap();
        loop {
            match job.progress.recv_timeout(Duration::from_secs(10)) {
                Ok(LoadProgress::Preview(_)) => previews += 1,
                Ok(LoadProgress::Status(status)) => {
                    assert_eq!(
                        status.reuse_front_preview,
                        app.menu.loading.reuse_front_preview
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(error) => panic!("fixture loader did not complete: {error}"),
            }
        }
        app.poll_menu_load();
        assert!(app.load_job.is_none());
        previews
    }

    let fixture = install();
    let map = "FIXTURE.MAP";
    let mut app = new_app(fixture.0.to_str().unwrap().into(), map.into(), 2);
    app.menu.front = true;
    app.open_menu(Page::SinglePlayer);
    app.start_front_preview();
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    let accepted = app.front_preview.as_ref().unwrap();
    assert!(
        !accepted.authored,
        "the fixture must use a generated raster"
    );
    let dimensions = (accepted.width, accepted.height);
    let accepted_pixels = accepted.rgba.clone();

    app.start_menu_load(None);
    assert_eq!(app.menu.page, Page::Loading);
    assert_eq!(app.menu.loading.map_name, map);
    assert!(app.menu.loading.reuse_front_preview);
    assert_eq!(app.front_preview.as_ref().unwrap().rgba, accepted_pixels);
    assert_eq!(
        finish(&mut app),
        0,
        "Start rebuilt the accepted map preview"
    );
    assert_eq!(app.menu.page, Page::Closed);
    assert_eq!(app.map_name, map);
    let original = app.session.as_ref().unwrap();
    let save = fixture.0.join("match.oyrsave");
    yr_app::snapshot::save(original, &save).unwrap();
    let expected = yr_app::snapshot::encode(original).unwrap();

    app.open_menu(Page::Pause);
    app.start_menu_load(None);
    assert!(!app.menu.loading.reuse_front_preview);
    assert_eq!(finish(&mut app), 1, "restart needs a map preview");
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        expected
    );

    app.open_menu(Page::Pause);
    app.start_menu_load(Some(save));
    assert!(!app.menu.loading.reuse_front_preview);
    assert_eq!(finish(&mut app), 1, "saved load needs a map preview");
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        expected
    );
    println!(
        "Fresh Start reused the accepted {}x{} preview. Restart and saved load each published one preview. The restored session bytes match.",
        dimensions.0, dimensions.1
    );
}

#[test]
fn long_save_names_stay_distinct_in_the_committed_load_notice() {
    let fixture = install();
    let mut app = new_app(fixture.0.to_str().unwrap().into(), "FIXTURE.MAP".into(), 1);
    let finish = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "the authored match did not load");
            std::thread::yield_now();
        }
        assert_eq!(app.menu.page, Page::Closed);
    };
    app.menu.front = true;
    app.open_menu(Page::Skirmish);
    app.start_menu_load(None);
    finish(&mut app);
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let saves = ["07A", "07B"].map(|suffix| {
        let path = fixture
            .0
            .join(format!("{}{suffix}.oyrsave", "checkpoint-".repeat(4)));
        std::fs::write(&path, &saved).unwrap();
        path
    });
    let proof = std::env::var_os("OPENYR_LOAD_NOTICE_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
        for entry in std::fs::read_dir(&fixture.0).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
        }
    }

    let mut changed = Vec::new();
    for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
        app.resize_window((width, height), 1.0).unwrap();
        let frames = [("07A", &saves[0]), ("07B", &saves[1])].map(|(suffix, path)| {
            app.open_menu(Page::Pause);
            app.start_menu_load(Some(path.clone()));
            assert!(app.order_feedback.message(Instant::now()).is_none());
            finish(&mut app);
            assert_eq!(&app.save_path, path);
            let label = app.order_feedback.message(app.last_tick).unwrap();
            assert!(label.starts_with("Match loaded (tick 1): ") && label.ends_with(suffix));
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            let mut frame = vec![0; (width * height * 4) as usize];
            app.compose_at(&mut frame, width, height, app.last_tick);
            frame
        });
        if let Some(dir) = proof.as_ref().filter(|_| width == 640) {
            for (frame, label) in frames.iter().zip(["07A", "07B"]) {
                std::fs::write(
                    dir.join(format!("notice-{label}.png")),
                    yr_render::png::encode_rgba(width, height, frame),
                )
                .unwrap();
            }
        }
        let pixels = frames[0]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frames[1].as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| (i as u32 % width, i as u32 / width))
            .collect::<Vec<_>>();
        assert!(pixels.iter().all(|&(x, y)| x < width - SIDEBAR_W && y < 64));
        changed.push(pixels.len());
        println!(
            "{width}x{height}: {} notice pixels distinguish 07A and 07B",
            pixels.len()
        );
    }
    assert!(changed.iter().all(|&count| count > 0), "{changed:?}");
}

#[test]
fn skirmish_defaults_still_follow_the_map_after_start_and_restart() {
    use yr_app::{
        menu::{setup::Field, Button, Effect},
        session::StartOptions,
    };

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = std::fs::read_to_string(fixture.0.join("FIXTURE.MAP")).unwrap();
    std::fs::write(
        fixture.0.join("NEXT.MAP"),
        format!("{map}\n[MultiplayerDialogSettings]\nMoney=8000\nUnitCount=3\n"),
    )
    .unwrap();
    std::fs::write(
        fixture.0.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=FIXTURE\n1=NEXT\n[FIXTURE]\nGameMode=standard\nDescription=First map\n[NEXT]\nGameMode=standard\nDescription=Next map\n",
    )
    .unwrap();
    let finish = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "loader did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let capture = |app: &App, name: &str| {
        let Some(dir) = std::env::var_os("OPENYR_SKIRMISH_DEFAULTS_PROOF") else {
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
    };

    let mut app = new_app(directory.into(), "FIXTURE.MAP".into(), 1);
    app.enter_front();
    // The authored install has no movie. Return from its diagnostic first.
    app.menu_key_code(KeyCode::Enter, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    app.start_front_preview();
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    app.menu.setup.set(Field::Credits, 9000);
    assert_eq!(app.menu.setup.value(Field::Units), 0);
    capture(&app, "before-start");

    app.apply_menu_effect(Effect::StartMatch);
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    let session = app.session.as_ref().unwrap();
    assert_eq!(
        session.start_options,
        StartOptions {
            credits: Some(9000),
            units: Some(0),
            ..StartOptions::default()
        }
    );
    let bytes = yr_app::snapshot::encode(session).unwrap();
    app.open_menu(Page::Abort);
    app.apply_menu_effect(Effect::Restart);
    finish(&mut app);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );

    app.open_menu(Page::Abort);
    app.apply_menu_effect(Effect::MainMenu);
    app.menu_key_code(KeyCode::Enter, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    app.start_front_preview();
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    app.apply_menu_effect(Effect::OpenMapChooser);
    app.menu_key_code(KeyCode::End, None, false);
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.menu.maps.ready != Some(app.menu.maps.selected) {
        app.poll_map_chooser();
        assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
        assert!(Instant::now() < deadline, "chooser did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
    app.apply_menu_effect(Effect::UseMap);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.map_name, "NEXT.MAP");
    assert!(app.menu.buttons().contains(&(Button::Start, true)));
    assert_eq!(app.menu.setup.value(Field::Credits), 9000);
    assert_eq!(app.menu.setup.value(Field::Units), 3);
    assert_eq!(app.menu.setup.options.units, None);
    capture(&app, "next-map");
    println!("Restart preserved the complete starting snapshot. The next map kept custom Credits at 9000 and supplied its default Unit Count of 3.");
}

#[test]
fn skirmish_map_limits_preserve_the_prior_slider_choices() {
    use yr_app::{
        menu::{setup::Field, Effect},
        session::StartOptions,
    };

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = std::fs::read_to_string(fixture.0.join("FIXTURE.MAP")).unwrap();
    std::fs::write(
        fixture.0.join("LIMITED.MAP"),
        format!("{map}\n[MultiplayerDialogSettings]\nMinMoney=6000\nMaxMoney=7000\nMoney=6500\nMaxUnitCount=0\n"),
    )
    .unwrap();
    std::fs::write(
        fixture.0.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=FIXTURE\n1=LIMITED\n[FIXTURE]\nGameMode=standard\nDescription=Open limits\n[LIMITED]\nGameMode=standard\nDescription=Limited resources\n",
    )
    .unwrap();
    let finish = |app: &mut App| {
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "loader did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let choose = |app: &mut App, key, expected| {
        app.apply_menu_effect(Effect::OpenMapChooser);
        assert_eq!(app.menu.page, Page::ChooseMap);
        app.menu_key_code(key, None, false);
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.menu.maps.ready != Some(app.menu.maps.selected) {
            app.poll_map_chooser();
            assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
            assert!(Instant::now() < deadline, "chooser did not settle");
            std::thread::sleep(Duration::from_millis(5));
        }
        app.apply_menu_effect(Effect::UseMap);
        assert_eq!(app.menu.page, Page::Skirmish);
        assert_eq!(app.map_name, expected);
    };
    let capture = |app: &App, name: &str| {
        let Some(out) = std::env::var_os("OPENYR_SKIRMISH_LIMITS_PROOF") else {
            return;
        };
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let (w, h) = app.frame_size;
        let mut frame = vec![0; (w * h * 4) as usize];
        app.compose(&mut frame, w, h);
        std::fs::write(
            out.join(format!("{name}.png")),
            yr_render::png::encode_rgba(w, h, &frame),
        )
        .unwrap();
    };
    let values = |app: &App| {
        (
            app.menu.setup.value(Field::Credits),
            app.menu.setup.value(Field::Units),
        )
    };
    let mut app = new_app(directory.into(), "FIXTURE.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.enter_front();
    app.menu_key_code(KeyCode::Enter, None, false);
    app.start_front_preview();
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    app.menu.setup.set(Field::Credits, 9000);
    app.menu.setup.set(Field::Units, 5);
    assert_eq!(values(&app), (9000, 5));
    capture(&app, "open");
    choose(&mut app, KeyCode::End, "LIMITED.MAP");
    assert_eq!(values(&app), (7000, 0));
    for field in [Field::Credits, Field::Units] {
        app.menu.setup.focus = Some(field);
        app.menu_key_code(KeyCode::End, None, false);
        assert_eq!(values(&app), (7000, 0));
    }
    capture(&app, "limited");
    app.apply_menu_effect(Effect::StartMatch);
    finish(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    let session = app.session.as_ref().unwrap();
    assert_eq!(
        session.start_options,
        StartOptions {
            credits: Some(7000),
            units: Some(0),
            ..StartOptions::default()
        },
    );
    let saved = yr_app::snapshot::encode(session).unwrap();
    app.open_menu(Page::Abort);
    app.apply_menu_effect(Effect::Restart);
    finish(&mut app);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );

    app.open_menu(Page::Abort);
    app.apply_menu_effect(Effect::MainMenu);
    app.menu_key_code(KeyCode::Enter, None, false);
    app.start_front_preview();
    finish(&mut app);
    assert_eq!(values(&app), (7000, 0));
    choose(&mut app, KeyCode::Home, "FIXTURE.MAP");
    capture(&app, "restored");
    assert_eq!(values(&app), (9000, 5));
    choose(&mut app, KeyCode::End, "LIMITED.MAP");
    app.menu.setup.focus = Some(Field::Credits);
    app.menu_key_code(KeyCode::ArrowLeft, None, false);
    assert_eq!(values(&app), (6900, 0));
    choose(&mut app, KeyCode::Home, "FIXTURE.MAP");
    assert_eq!(values(&app), (6900, 5));
    println!("The narrow map started and restarted at 7000 credits and 0 units. Returning to the wider map restored 9000 and 5. A deliberate Credits edit carried back independently.");
}

#[test]
fn menu_worker_cancels_map_text_decoding_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let path = fixture.0.join(map);
    let original = std::fs::read_to_string(&path).unwrap();
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let ini_text = format!("{}{original}", "; pad\n".repeat(64));
    let (header, encoded) = original.split_once("[IsoMapPack5]\n1=").unwrap();
    let (prefix, rest) = encoded.split_at(4);
    let base64_text = format!(
        "{header}[IsoMapPack5]\n1={prefix}{}{rest}",
        " ".repeat(4096)
    );
    let payload = "EAAMAB0KFB4KFB4KFB4KFB4RAAA=";
    let (thumb_prefix, thumb_rest) = payload.split_at(4);
    let thumbnail = format!(
        "{original}[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1={thumb_prefix}{}{thumb_rest}\n",
        " ".repeat(4096)
    );

    let run = |text: &str, stage: LoadStage, saved: bool, stop_after: usize, expected: &str| {
        std::fs::write(&path, text).unwrap();
        let baseline_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
        let baseline_match =
            yr_app::session::load_with_options(directory, map, 42, options).unwrap();
        let baseline_save = yr_app::snapshot::encode(&baseline_match).unwrap();
        let save_path = fixture.0.join("text.oyrsave");
        std::fs::write(&save_path, &baseline_save).unwrap();

        let battle = stage != LoadStage::Preview;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                match progress {
                    LoadProgress::Status(status) if status.stage == stage => {
                        reports.set(reports.get() + 1);
                    }
                    LoadProgress::Preview(_) => panic!("cancelled worker published a preview"),
                    LoadProgress::Status(_) => {}
                }
            }
            if reports.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            checks.get() >= stop_after
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(error, expected, "{stage:?}, saved={saved}");
        assert_eq!(checks.get(), stop_after, "{stage:?}, saved={saved}");
        assert_eq!(std::fs::read(&save_path).unwrap(), baseline_save);

        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(preview.rgba, baseline_preview.rgba);
            }
            Prepared::Match { session, .. } if battle => {
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), baseline_save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!("{stage:?}, saved={saved}, stopped with {expected}. Retry matched the uninterrupted result.");
    };

    for (stage, saved, stop_after) in [
        (LoadStage::Preview, false, 3),
        (LoadStage::Session, false, 1),
        (LoadStage::Session, true, 1),
    ] {
        run(&ini_text, stage, saved, stop_after, "map parsing cancelled");
    }
    for (stage, saved, stop_after) in [
        (LoadStage::Preview, false, 3),
        (LoadStage::Session, false, 1),
        (LoadStage::Session, true, 1),
    ] {
        run(
            &base64_text,
            stage,
            saved,
            stop_after,
            "[IsoMapPack5]: map pack decoding cancelled",
        );
    }
    run(
        &thumbnail,
        LoadStage::Preview,
        false,
        5,
        "[PreviewPack]: map pack decoding cancelled",
    );

    std::fs::write(&path, &ini_text).unwrap();
    for (label, stop_at) in [("battlefield", 3usize), ("sprites", 3)] {
        let checks = Cell::new(0);
        let stop = || {
            checks.set(checks.get() + 1);
            checks.get() >= stop_at
        };
        let error = if label == "battlefield" {
            yr_render::render_map_with_cancel(
                directory,
                map,
                1,
                yr_render::MapLayers::MatchBackground,
                &stop,
            )
            .err()
        } else {
            yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &stop).err()
        }
        .expect(label);
        assert_eq!(error, "map parsing cancelled", "{label}");
        assert_eq!(checks.get(), stop_at, "{label}");
        println!("{label} stopped while reading the map text.");
    }
    yr_render::render_map_with_cancel(
        directory,
        map,
        1,
        yr_render::MapLayers::MatchBackground,
        &|| false,
    )
    .unwrap();
    yr_render::sprites::SpriteBank::open(directory, map).unwrap();
    println!("Battlefield and sprite preparation retried the same padded map.");
}

/// A classic MIX with 256 independent one-byte entries.
fn authored_mount_archive() -> Vec<u8> {
    let mut ids: Vec<_> = (0..256)
        .map(|i| yr_formats::mix_id(&format!("AUTHORED{i:03}.TXT")))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 256);
    let mut archive = Vec::new();
    archive.extend(256u16.to_le_bytes());
    archive.extend(256u32.to_le_bytes());
    for (offset, id) in ids.into_iter().enumerate() {
        archive.extend(id.to_le_bytes());
        archive.extend((offset as u32).to_le_bytes());
        archive.extend(1u32.to_le_bytes());
    }
    archive.extend([42; 256]);
    archive
}

#[test]
fn menu_loads_cancel_base_archive_mounts_and_retry() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    let expected = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let expected_save = yr_app::snapshot::encode(&expected).unwrap();

    let archive = authored_mount_archive();
    std::fs::write(fixture.0.join("LANGMD.MIX"), &archive).unwrap();
    std::fs::write(fixture.0.join("RA2MD.MIX"), &archive).unwrap();

    // After the preview entry check, the three checkpoints are the first
    // archive, its first full index batch, and the next archive.
    for (stop_at, checkpoint) in [
        (2, "first archive"),
        (3, "index batch"),
        (4, "next archive"),
    ] {
        let checks = Cell::new(0);
        let stop = || {
            checks.set(checks.get() + 1);
            checks.get() >= stop_at
        };
        let error = yr_app::frontend::load_preview_with_cancel(directory, map, 1, &stop)
            .err()
            .expect("preview cancelled");
        assert_eq!(error, "Base archive mounting cancelled", "{checkpoint}");
        assert_eq!(checks.get(), stop_at);
        println!("Preview stopped at the {checkpoint} checkpoint.");
    }

    let fs = yr_assets::AssetFs::open(&fixture.0).unwrap();
    assert_eq!(fs.mounts().collect::<Vec<_>>(), ["LANGMD.MIX", "RA2MD.MIX"]);
    assert_eq!(fs.locate("AUTHORED200.TXT").unwrap().source, "LANGMD.MIX");
    assert_eq!(fs.read("AUTHORED200.TXT"), Some([42].as_slice()));
    let preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert_eq!(preview.rgba, expected_preview.rgba);
    let session = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected_save);
    println!("Retry preserved base archive precedence, preview pixels and match bytes.");
}

#[test]
fn menu_loads_cancel_theater_archive_mounts_and_retry() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let path = fixture.0.join(map);
    let map_text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("{map_text}\n[Waypoints]\n0=10010\n1=12012\n2=11011\n"),
    )
    .unwrap();
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let baseline_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert!(baseline_preview.free_for_all_starts[..3]
        .iter()
        .all(|&start| start));
    let baseline = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let save = yr_app::snapshot::encode(&baseline).unwrap();
    let save_path = fixture.0.join("theater-mount.oyrsave");
    std::fs::write(&save_path, &save).unwrap();
    let baseline_background = yr_render::render_map_with_cancel(
        directory,
        map,
        1,
        yr_render::MapLayers::MatchBackground,
        &|| false,
    )
    .unwrap();

    let archive = authored_mount_archive();
    std::fs::write(fixture.0.join("ISOTEMMD.MIX"), &archive).unwrap();
    std::fs::write(fixture.0.join("ISOTEMP.MIX"), &archive).unwrap();
    let cancelled = yr_assets::THEATER_MOUNT_CANCELLED;
    let checks = Cell::new(0);
    let stop_at = |count| {
        checks.set(checks.get() + 1);
        checks.get() >= count
    };
    // Entry, directory and terrain chunk checks precede the two mount checks.
    assert_eq!(
        yr_app::frontend::load_preview_with_cancel(directory, map, 1, &|| stop_at(5))
            .err()
            .as_deref(),
        Some(cancelled)
    );
    let preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert_eq!(preview.rgba, baseline_preview.rgba);
    assert_eq!(
        preview.free_for_all_starts,
        baseline_preview.free_for_all_starts
    );
    println!(
        "The preview stopped while indexing its theater and the retry kept its starts and pixels."
    );

    for saved in [false, true] {
        let request = || LoadRequest {
            kind: LoadKind::Match(saved.then(|| save_path.clone())),
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                reuse_front_preview: !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        checks.set(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(
                    matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Session)
                );
                reports.set(reports.get() + 1);
            }
            // After the final Session report, the map chunk and archive
            // entry checks precede the index batch checkpoint.
            reports.get() == 1 + usize::from(saved) && stop_at(3)
        };
        assert_eq!(
            request().prepare(&tx, &stop).err().as_deref(),
            Some(cancelled)
        );
        assert_eq!(std::fs::read(&save_path).unwrap(), save);
        let (tx, _rx) = mpsc::channel();
        let Prepared::Match {
            session,
            map,
            sprites,
            ..
        } = request().prepare(&tx, &|| false).unwrap()
        else {
            panic!("retry did not prepare a match");
        };
        assert!(sprites.is_some());
        assert_eq!(map.rgba, baseline_background.rgba);
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), save);
        println!("The session stopped while indexing its theater. Retry kept the raster and saved state (saved={saved}).");
    }

    // Renderer and sprite setup poll four times before the mount.
    checks.set(0);
    assert_eq!(
        yr_render::render_map_with_cancel(
            directory,
            map,
            1,
            yr_render::MapLayers::MatchBackground,
            &|| stop_at(6),
        )
        .err()
        .as_deref(),
        Some(cancelled)
    );
    checks.set(0);
    assert_eq!(
        yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &|| stop_at(6))
            .err()
            .as_deref(),
        Some(cancelled)
    );
    let mut fs = yr_assets::AssetFs::open(&fixture.0).unwrap();
    fs.set_theater(yr_assets::Theater::Temperate);
    assert_eq!(
        fs.mounts().collect::<Vec<_>>(),
        ["ISOTEMMD.MIX", "ISOTEMP.MIX"]
    );
    assert_eq!(fs.locate("AUTHORED200.TXT").unwrap().source, "ISOTEMMD.MIX");
    println!("Battlefield and sprite preparation stopped at the batch checkpoint. Archive order was unchanged on retry.");
}

#[test]
fn menu_worker_cancels_placed_map_record_parsing_and_retries() {
    use std::fmt::Write as _;

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let path = fixture.0.join(map);
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    let session = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let save = yr_app::snapshot::encode(&session).unwrap();
    let save_path = fixture.0.join("placed-records.oyrsave");
    std::fs::write(&save_path, &save).unwrap();
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("\n[Structures]\n");
    for record in 0..128 {
        writeln!(&mut text, "{record}=invalid").unwrap();
    }
    let text_checks = text.lines().count() / 64;
    std::fs::write(&path, text).unwrap();

    for (stage, saved, extra_checks) in [
        (LoadStage::Preview, false, 4),
        (LoadStage::Session, false, 2),
        (LoadStage::Session, true, 2),
    ] {
        let battle = stage == LoadStage::Session;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(matches!(progress, LoadProgress::Status(status) if status.stage == stage));
                reports.set(reports.get() + 1);
            }
            if reports.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            // Preview has two initial checks. The map checks its INI text
            // first, then once for its single terrain chunk.
            checks.get() >= text_checks + extra_checks
        };
        assert_eq!(
            request().prepare(&tx, &stop).err().as_deref(),
            Some("map parsing cancelled"),
            "{stage:?}, saved={saved}"
        );
        assert_eq!(std::fs::read(&save_path).unwrap(), save);
        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(preview.rgba, expected_preview.rgba)
            }
            Prepared::Match { session, .. } if battle => {
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!(
            "{stage:?}, saved={saved}: cancelled placed records and retried with identical output."
        );
    }
}

#[test]
fn menu_worker_cancels_an_addon_patch_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let pack = fixture.0.join("addons/authored");
    std::fs::create_dir_all(&pack).unwrap();
    let patch = format!("[General]\nProbe=authored\n{}", "; padding\n".repeat(128));
    std::fs::write(pack.join("rulesmd.ini"), patch).unwrap();

    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    let expected_match = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let save = yr_app::snapshot::encode(&expected_match).unwrap();
    let save_path = fixture.0.join("addon-patch.oyrsave");
    std::fs::write(&save_path, &save).unwrap();

    let saved_read_checks = 3 + save.len() / (64 * 1024);
    for (stage, saved, stop_at) in [
        (LoadStage::Preview, false, 3),
        (LoadStage::Session, false, 2),
        (LoadStage::Session, true, saved_read_checks + 2),
    ] {
        let battle = stage == LoadStage::Session;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let started = Cell::new(false);
        let calls = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(matches!(progress, LoadProgress::Status(status) if status.stage == stage));
                assert!(!started.replace(true), "cancel before map metadata");
            }
            if started.get() {
                calls.set(calls.get() + 1);
            }
            // Preview checks its entry first, and saved loads read the
            // checkpoint before checking the add-on patch during map lookup.
            calls.get() >= stop_at
        };
        assert_eq!(
            request().prepare(&tx, &stop).err().as_deref(),
            Some(yr_assets::ADDON_LOAD_CANCELLED),
            "{stage:?}, saved={saved}"
        );
        assert_eq!(std::fs::read(&save_path).unwrap(), save);

        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(preview.rgba, expected_preview.rgba);
            }
            Prepared::Match {
                session, sprites, ..
            } if battle => {
                assert!(sprites.is_some());
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!("{stage:?}, saved={saved}: cancelled an add-on patch and retried with identical output.");
    }
}

#[test]
fn menu_worker_cancels_a_loose_asset_scan_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    let expected = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let expected_save = yr_app::snapshot::encode(&expected).unwrap();
    let checkpoint = fixture.0.join("loose-scan.oyrsave");
    std::fs::write(&checkpoint, &expected_save).unwrap();
    for i in 0..128 {
        std::fs::write(fixture.0.join(format!("UNUSED{i:03}.TXT")), b"authored").unwrap();
    }

    let saved_read_checks = 3 + expected_save.len() / (64 * 1024);
    for (stage, saved, stop_after) in [
        (LoadStage::Preview, false, 2),
        (LoadStage::Session, false, 1),
        (LoadStage::Session, true, saved_read_checks + 1),
    ] {
        let battle = stage != LoadStage::Preview;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| checkpoint.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: (if saved { "missing-fallback.map" } else { map }).into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let started = Cell::new(false);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(!started.get(), "cancel before the next progress event");
                assert!(matches!(progress, LoadProgress::Status(status) if status.stage == stage));
                started.set(true);
            }
            if started.get() {
                checks.set(checks.get() + 1);
            }
            checks.get() >= stop_after
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(
            error, "Loose asset scan cancelled",
            "{stage:?}, saved={saved}"
        );
        assert_eq!(std::fs::read(&checkpoint).unwrap(), expected_save);

        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(preview.rgba, expected_preview.rgba)
            }
            Prepared::Match {
                session, map_name, ..
            } if battle => {
                assert_eq!(map_name, map);
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected_save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!("{stage:?}, saved={saved}, stopped during the loose scan. Retry reproduced the original output.");
    }

    let checks = Cell::new(0);
    let stop = || {
        checks.set(checks.get() + 1);
        // Both rendering paths poll once before opening the asset directory.
        checks.get() >= 2
    };
    let error = yr_render::render_map_with_cancel(
        directory,
        map,
        1,
        yr_render::MapLayers::MatchBackground,
        &stop,
    )
    .err()
    .expect("background cancelled");
    assert_eq!(error, "Loose asset scan cancelled");
    checks.set(0);
    let error = yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &stop)
        .err()
        .expect("sprite bank cancelled");
    assert_eq!(error, "Loose asset scan cancelled");
    yr_render::sprites::SpriteBank::open(directory, map).unwrap();
    println!("Battlefield rendering and sprite preparation stopped inside the same loose scan.");
}

#[test]
fn menu_worker_cancels_tileset_index_expansion_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert!(!expected_preview.authored);
    let expected = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let expected_save = yr_app::snapshot::encode(&expected).unwrap();
    let checkpoint = fixture.0.join("tileset-index.oyrsave");
    std::fs::write(&checkpoint, &expected_save).unwrap();

    // Keep the used clear template at index 0 and add an unused large set.
    let tileset = fixture.0.join("TEMPERATMD.INI");
    let original = std::fs::read_to_string(&tileset).unwrap();
    std::fs::write(
        tileset,
        format!("{original}\n[TileSet0001]\nFileName=Extra\nTilesInSet=1024\n"),
    )
    .unwrap();

    for saved in [false, true] {
        let request = || LoadRequest {
            kind: LoadKind::Match(saved.then(|| checkpoint.clone())),
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                reuse_front_preview: !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let sessions = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(
                    matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Session)
                );
                sessions.set(sessions.get() + 1);
            }
            if sessions.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            // Skip map chunk decoding and the terrain entry check.
            checks.get() >= 3
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(
            error, "TEMPERATMD.INI: theater tile index expansion cancelled",
            "saved={saved}"
        );
        assert_eq!(std::fs::read(&checkpoint).unwrap(), expected_save);

        let (tx, _rx) = mpsc::channel();
        let Prepared::Match { session, .. } = request().prepare(&tx, &|| false).unwrap() else {
            panic!("retry did not prepare a match");
        };
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), expected_save);
        println!("Saved={saved} stopped while expanding the index. Retry reproduced identical match bytes.");
    }

    let checks = Cell::new(0);
    let stop = || {
        checks.set(checks.get() + 1);
        // Skip the renderer entry, asset open, map chunk and map parse checks.
        checks.get() >= 5
    };
    for layers in [
        yr_render::MapLayers::Full,
        yr_render::MapLayers::MatchBackground,
    ] {
        let error = yr_render::render_map_with_cancel(directory, map, 1, layers, &stop)
            .err()
            .expect("renderer cancelled");
        assert_eq!(
            error,
            "TEMPERATMD.INI: theater tile index expansion cancelled"
        );
        checks.set(0);
    }
    let preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert_eq!(preview.rgba, expected_preview.rgba);
    println!("Both raster modes stopped in index expansion. The generated preview retry reproduced identical pixels.");
}

#[test]
fn menu_worker_cancels_ini_override_merges_and_retries() {
    use std::fmt::Write as _;
    use yr_app::match_config::{MatchConfig, COLOR_NAMES};

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let name = "FIXTURE.MAP";
    let path = fixture.0.join(name);
    let config = MatchConfig::default();
    let color = COLOR_NAMES[usize::from(config.players[0].color)];
    let mut text = std::fs::read_to_string(&path).unwrap();
    writeln!(&mut text, "\n[Colors]\n{color}=0,0,42\n[UnusedRules]").unwrap();
    for i in 0..128 {
        writeln!(&mut text, "Key{i}={i}").unwrap();
    }
    let ini_checks = text.lines().count() / 64;
    std::fs::write(path, text).unwrap();
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let expected = yr_app::frontend::load_preview(directory, name, 1).unwrap();
    let session = yr_app::session::load_with_options(directory, name, 42, options).unwrap();
    assert_eq!(session.owner_colors[0], [42; 3]);
    let save = yr_app::snapshot::encode(&session).unwrap();
    let save_path = fixture.0.join("ini-overrides.oyrsave");
    std::fs::write(&save_path, &save).unwrap();

    for (stage, saved, extra_checks) in [
        (LoadStage::Preview, false, 4),
        (LoadStage::Session, false, 2),
        (LoadStage::Session, true, 2),
    ] {
        let battle = stage == LoadStage::Session;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: name.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: config.clone(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(matches!(progress, LoadProgress::Status(status) if status.stage == stage));
                reports.set(reports.get() + 1);
            }
            if reports.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            // Preview has two entry checks. After the INI scan and its
            // single terrain chunk, stop at the first merge batch.
            checks.get() >= ini_checks + extra_checks
        };
        assert_eq!(
            request().prepare(&tx, &stop).err().as_deref(),
            Some(yr_formats::ini::MERGE_CANCELLED),
            "{stage:?}, saved={saved}"
        );
        assert_eq!(std::fs::read(&save_path).unwrap(), save);
        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => assert_eq!(preview.rgba, expected.rgba),
            Prepared::Match { session, .. } if battle => {
                assert_eq!(session.owner_colors[0], [42; 3]);
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        println!("{stage:?}, saved={saved}: cancelled the INI merge. Retry kept pixels, colors and save bytes.");
    }
}

#[test]
fn menu_worker_cancels_typed_rules_conversion_and_retries() {
    use std::fmt::Write as _;

    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let rules_path = fixture.0.join("RULESMD.INI");
    let mut rules = std::fs::read_to_string(&rules_path).unwrap();
    rules.push_str("\n[VehicleTypes]\n");
    for i in 0..64 {
        writeln!(rules, "{}=EXTRA{i}", i + 3).unwrap();
    }
    let ini_checks = rules.lines().count() / 64;
    std::fs::write(rules_path, &rules).unwrap();

    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let baseline_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert!(!baseline_preview.authored);
    let baseline = yr_app::session::load_with_options(directory, map, 42, options).unwrap();
    let baseline_save = yr_app::snapshot::encode(&baseline).unwrap();
    let checkpoint = fixture.0.join("typed-rules.oyrsave");
    std::fs::write(&checkpoint, &baseline_save).unwrap();

    for saved in [false, true] {
        let request = || LoadRequest {
            kind: LoadKind::Match(saved.then(|| checkpoint.clone())),
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle: true,
                reuse_front_preview: !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let sessions = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                assert!(
                    matches!(progress, LoadProgress::Status(status) if status.stage == LoadStage::Session)
                );
                sessions.set(sessions.get() + 1);
            }
            if sessions.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            // The map has one compressed chunk. Rules conversion starts
            // after the subsequent INI line checks.
            checks.get() >= 2 + ini_checks
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(error, "Rules loading cancelled", "saved={saved}");
        assert_eq!(std::fs::read(&checkpoint).unwrap(), baseline_save);

        let (tx, _rx) = mpsc::channel();
        let Prepared::Match { session, .. } = request().prepare(&tx, &|| false).unwrap() else {
            panic!("retry did not prepare a match");
        };
        assert_eq!(yr_app::snapshot::encode(&session).unwrap(), baseline_save);
        println!("Typed vehicle conversion stopped for saved={saved}. Retry produced identical match bytes.");
    }

    let checks = Cell::new(0);
    let stop = || {
        checks.set(checks.get() + 1);
        // The render entry points check three times around the map parse,
        // which also checks once before its only compressed chunk.
        checks.get() >= 5 + ini_checks
    };
    for layers in [
        yr_render::MapLayers::Full,
        yr_render::MapLayers::MatchBackground,
    ] {
        let error = yr_render::render_map_with_cancel(directory, map, 1, layers, &stop)
            .err()
            .expect("render cancelled");
        assert_eq!(error, "Rules loading cancelled");
        checks.set(0);
    }
    let error = yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &stop)
        .err()
        .expect("sprite bank cancelled");
    assert_eq!(error, "Rules loading cancelled");

    let preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
    assert_eq!(preview.rgba, baseline_preview.rgba);
    yr_render::sprites::SpriteBank::open(directory, map).unwrap();
    println!("Both raster modes and the sprite bank stopped within typed conversion. The preview retry produced identical pixels.");
}

#[test]
fn menu_worker_cancels_rules_art_and_tileset_parsing_and_retries() {
    let fixture = install();
    let directory = fixture.0.to_str().unwrap();
    let map = "FIXTURE.MAP";
    let options = yr_app::session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let pad = |name: &str| {
        let path = fixture.0.join(name);
        let original = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{}{original}", "; pad\n".repeat(64))).unwrap();
        original
    };
    let restore = |name: &str, original: &str| {
        std::fs::write(fixture.0.join(name), original).unwrap();
    };

    let run = |file: &str, stage: LoadStage, saved: bool, stop_after: usize| {
        let original = pad(file);
        let baseline_preview = yr_app::frontend::load_preview(directory, map, 1).unwrap();
        let baseline_match =
            yr_app::session::load_with_options(directory, map, 42, options).unwrap();
        let baseline_save = yr_app::snapshot::encode(&baseline_match).unwrap();
        let save_path = fixture.0.join(format!(
            "{}.oyrsave",
            file.trim_end_matches(".INI").to_ascii_lowercase()
        ));
        std::fs::write(&save_path, &baseline_save).unwrap();
        let battle = stage != LoadStage::Preview;
        let request = || LoadRequest {
            kind: if battle {
                LoadKind::Match(saved.then(|| save_path.clone()))
            } else {
                LoadKind::Preview
            },
            directory: directory.into(),
            map: map.into(),
            scale: 1,
            seed: 42,
            setup: MatchRules::Current.into(),
            prepare_audio: false,
            options,
            config: Default::default(),
            back: Page::Skirmish,
            status: LoadStatus {
                battle,
                reuse_front_preview: battle && !saved,
                ..Default::default()
            },
        };
        let (tx, rx) = mpsc::channel();
        let reports = Cell::new(0);
        let checks = Cell::new(0);
        let stop = || {
            for progress in rx.try_iter() {
                match progress {
                    LoadProgress::Status(status) if status.stage == stage => {
                        reports.set(reports.get() + 1);
                    }
                    LoadProgress::Preview(_) => panic!("cancelled worker published a preview"),
                    LoadProgress::Status(_) => {}
                }
            }
            if reports.get() == 1 + usize::from(saved) {
                checks.set(checks.get() + 1);
            }
            checks.get() >= stop_after
        };
        let error = request()
            .prepare(&tx, &stop)
            .err()
            .expect("worker cancelled");
        assert_eq!(
            error, "INI parsing cancelled",
            "{file} {stage:?} saved={saved}"
        );
        assert_eq!(checks.get(), stop_after, "{file} {stage:?} saved={saved}");
        assert_eq!(std::fs::read(&save_path).unwrap(), baseline_save);

        let (tx, _rx) = mpsc::channel();
        match request().prepare(&tx, &|| false).unwrap() {
            Prepared::Preview(preview) if !battle => {
                assert_eq!(preview.rgba, baseline_preview.rgba);
            }
            Prepared::Match { session, .. } if battle => {
                assert_eq!(yr_app::snapshot::encode(&session).unwrap(), baseline_save);
            }
            _ => panic!("retry prepared the wrong result"),
        }
        restore(file, &original);
        println!(
            "{file} {stage:?} saved={saved} stopped after {stop_after} setup checks. Retry matched."
        );
    };

    run("RULESMD.INI", LoadStage::Preview, false, 4);
    run("RULESMD.INI", LoadStage::Session, false, 2);
    run("RULESMD.INI", LoadStage::Session, true, 2);
    run("ARTMD.INI", LoadStage::Session, false, 2);
    run("ARTMD.INI", LoadStage::Session, true, 2);

    let direct = |file: &str, stop_at: usize, terrain: bool| {
        let original = pad(file);
        let checks = Cell::new(0);
        let stop = || {
            checks.set(checks.get() + 1);
            checks.get() >= stop_at
        };
        let error = if terrain {
            let mut fs = yr_assets::AssetFs::open(std::path::Path::new(directory)).unwrap();
            let parsed =
                yr_formats::MapFile::parse(&std::fs::read_to_string(fixture.0.join(map)).unwrap())
                    .unwrap();
            let theater = yr_assets::Theater::from_map_name(&parsed.theater).unwrap();
            fs.set_theater(theater);
            yr_render::build_terrain_with_cancel(&mut fs, &parsed, &[], theater, &stop).err()
        } else if file == "TEMPERATMD.INI" {
            yr_render::render_map_with_cancel(
                directory,
                map,
                1,
                yr_render::MapLayers::MatchBackground,
                &stop,
            )
            .err()
        } else {
            yr_render::sprites::SpriteBank::open_with_cancel(directory, map, &stop).err()
        }
        .expect(file);
        assert_eq!(error, "INI parsing cancelled", "{file}");
        assert_eq!(checks.get(), stop_at, "{file}");
        if terrain {
            let mut fs = yr_assets::AssetFs::open(std::path::Path::new(directory)).unwrap();
            let parsed =
                yr_formats::MapFile::parse(&std::fs::read_to_string(fixture.0.join(map)).unwrap())
                    .unwrap();
            let theater = yr_assets::Theater::from_map_name(&parsed.theater).unwrap();
            fs.set_theater(theater);
            yr_render::build_terrain_with_cancel(&mut fs, &parsed, &[], theater, &|| false)
                .unwrap();
        } else if file == "TEMPERATMD.INI" {
            yr_render::render_map_with_cancel(
                directory,
                map,
                1,
                yr_render::MapLayers::MatchBackground,
                &|| false,
            )
            .unwrap();
        } else {
            yr_render::sprites::SpriteBank::open(directory, map).unwrap();
        }
        restore(file, &original);
        println!("{file} stopped while parsing setup INI. Retry completed.");
    };

    direct("RULESMD.INI", 5, false);
    direct("ARTMD.INI", 5, false);
    direct("TEMPERATMD.INI", 5, false);
    direct("TEMPERATMD.INI", 2, true);
}
