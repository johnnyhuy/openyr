use super::*;

mod press;

pub(super) fn ready(size: (u32, u32), zoom: f32) -> (App, u32, usize) {
    let (mut app, own, _) = scene(size);
    app.view.zoom = zoom;
    let session = app.session.as_mut().unwrap();
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "GAPOWR")
        .unwrap();
    let produce = session.produce(slot).unwrap();
    session.sim.step(&[produce]);
    for _ in 0..10 {
        if session.ready_structure() == Some(slot) {
            break;
        }
        session.sim.step(&[]);
    }
    assert_eq!(session.ready_structure(), Some(slot));
    app.sidebar_view.select(session.buildables[slot].category);
    (app, own, slot)
}

fn pickup(app: &mut App, slot: usize, size: (u32, u32)) {
    let index = sidebar::slots(app.session.as_ref().unwrap(), app.sidebar_view.category)
        .position(|s| s == slot)
        .unwrap();
    let origin = sidebar::slot_origin(size.0, index);
    app.pointer_moved((f64::from(origin.0 + 10), f64::from(origin.1 + 10)));
    assert_eq!(app.sidebar_slot_at(app.cursor, size), Some(slot));
    click(app);
    assert_eq!(app.placing, Some(slot));
}

pub(super) fn valid(app: &App, slot: usize) -> (u16, u16) {
    let session = app.session.as_ref().unwrap();
    let grid = session.sim.terrain().unwrap();
    (0..grid.height())
        .find_map(|y| {
            (0..grid.width())
                .map(|x| grid.cell_at_local(x, y))
                .find(|&cell| session.can_place(slot, cell))
        })
        .unwrap()
}

#[test]
fn sidebar_tooltips_keep_their_border_inside_compact_frames() {
    for (label, physical, scale) in [
        ("compact-cameo", (272, 608), 2.0),
        ("standard-cameo", (640, 480), 1.0),
        ("narrow-power", (48, 278), 1.0),
        ("short-font-cameo", (272, 608), 2.0),
    ] {
        let (mut app, _, slot) = ready(physical, 1.0);
        let map = app.map.as_mut().unwrap();
        map.rgba = [30, 42, 31, 255].repeat((map.width * map.height) as usize);
        app.resize_window(physical, scale).unwrap();
        let (width, height) = app.frame_size;
        let session = app.session.as_mut().unwrap();
        if label == "short-font-cameo" {
            let mut font = b"fonT".to_vec();
            for value in [8u32, 1, 3, 3, 1, 4] {
                font.extend(value.to_le_bytes());
            }
            // Leave all characters unmapped so the tooltip draws fallback glyphs.
            font.resize(28 + 65536 * 2 + 4, 0);
            let assets = yr_assets::AssetFs::from_files(vec![("GAME.FNT".into(), font)]);
            session.sidebar_art = sidebar::SidebarArt::load(&assets);
            session.buildables[slot].name = "Supply Depot".into();
        } else {
            session.buildables[slot].name = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".repeat(4);
        }
        let saved = yr_app::snapshot::encode(session).unwrap();
        let index = sidebar::slots(session, app.sidebar_view.category)
            .position(|s| s == slot)
            .unwrap();
        let (x, y) = sidebar::slot_origin(width, index);
        app.pointer_moved(if label == "narrow-power" {
            (8.0, 248.0)
        } else {
            (f64::from(x + 10), f64::from(y + 40))
        });
        let now = Instant::now();
        let mut before = vec![0; (width * height * 4) as usize];
        let mut frame = before.clone();
        app.menu.settings.tooltips = false;
        app.compose_at(&mut before, width, height, now);
        app.menu.settings.tooltips = true;
        app.compose_at(&mut frame, width, height, now);
        let (left, top, right, bottom) = before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frame.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .fold(
                (width, height, 0, 0),
                |(left, top, right, bottom), (index, _)| {
                    let (x, y) = (index as u32 % width, index as u32 / width);
                    (left.min(x), top.min(y), right.max(x), bottom.max(y))
                },
            );
        assert!(
            left + 12 < right && top + 8 < bottom,
            "{label}: missing tooltip"
        );
        let pixel = |x, y| {
            let at = ((y * width + x) * 4) as usize;
            &frame[at..at + 4]
        };
        let gold = [255, 220, 96, 255];
        for x in left..=right {
            assert_eq!(pixel(x, top), gold, "{label}: top border");
            assert_eq!(pixel(x, bottom), gold, "{label}: bottom border");
        }
        for y in top..=bottom {
            assert_eq!(pixel(left, y), gold, "{label}: left border");
            assert_eq!(pixel(right, y), gold, "{label}: right border");
        }
        assert!((top + 1..bottom).any(|y| (left + 1..right).any(|x| pixel(x, y) == gold)));
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        if let Some(dir) = std::env::var_os("OPENYR_TOOLTIP_PROOF") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("{label}.png")),
                yr_render::png::encode_rgba(width, height, &frame),
            )
            .unwrap();
        }
        if label == "short-font-cameo" {
            assert!(
                bottom - top + 1 >= 2 * 8 + 8,
                "the name and price need two separate eight-pixel rows plus padding, got {} pixels",
                bottom - top + 1
            );
        }
        println!("{label} kept a complete tooltip border in the {width}x{height} frame and preserved save bytes.");
    }
}

#[test]
fn placement_mode_pickup_and_completion_do_not_resurrect_attack_move() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        for zoom in [0.5, 1.0, 2.0] {
            for finish in 0..3 {
                let (mut app, own, slot) = ready(size, zoom);
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                let hash = app.session.as_ref().unwrap().sim.state_hash();
                let queued = Command::Stop { id: own };
                app.pending.push(queued);
                key(&mut app, KeyCode::KeyA, ElementState::Pressed);
                assert!(app.attack_move);
                pickup(&mut app, slot, size);
                assert!(!app.attack_move);
                assert_eq!(app.pending, [queued]);
                let mut expected = vec![queued];
                match finish {
                    0 => {
                        let origin = valid(&app, slot);
                        let command = app.session.as_ref().unwrap().place(slot, origin).unwrap();
                        point_cell(
                            &mut app,
                            (f32::from(origin.0) + 0.5, f32::from(origin.1) + 0.5),
                            size,
                        );
                        assert_eq!(app.placement_target(), Some((slot, origin, true)));
                        click(&mut app);
                        expected.push(command);
                    }
                    1 => {
                        point_cell(&mut app, (12.0, 12.0), size);
                        app.pointer_button(ElementState::Pressed, MouseButton::Right);
                        app.pointer_button(ElementState::Released, MouseButton::Right);
                    }
                    _ => {
                        let occupied = app.session.as_ref().unwrap().sim.buildings()[0].cell;
                        point_cell(
                            &mut app,
                            (f32::from(occupied.0) + 0.5, f32::from(occupied.1) + 0.5),
                            size,
                        );
                        assert_eq!(app.placement_target(), Some((slot, occupied, false)));
                        click(&mut app);
                        assert_eq!(app.placing, Some(slot));
                        assert_eq!(app.pending, expected);
                        key(&mut app, KeyCode::Escape, ElementState::Pressed);
                    }
                }
                assert!(app.placing.is_none() && !app.attack_move);
                point_cell(&mut app, (12.0, 12.0), size);
                assert_eq!(app.cursor_kind(size), Kind::Move);
                click(&mut app);
                let (x, y) = App::cell_leptons((12.0, 12.0));
                expected.push(Command::Move { id: own, x, y });
                assert_eq!(app.pending, expected);
                assert_eq!(app.selected, [own].into());
                assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
    println!("Ready-cameo pickup, success/cancel/invalid recovery and ordinary Move pass at 27 layout/zoom/outcome combinations; saves, selection and prior intents unchanged.");
}

#[test]
fn placement_mode_new_attack_move_replaces_placement_but_production_does_not() {
    let size = (640, 480);
    let (mut app, own, slot) = ready(size, 1.0);
    pickup(&mut app, slot, size);
    assert!(!app.attack_move);
    key(&mut app, KeyCode::KeyA, ElementState::Pressed);
    key(&mut app, KeyCode::KeyA, ElementState::Released);
    assert!(app.attack_move && app.placing.is_none());
    point_cell(&mut app, (12.0, 12.0), size);
    click(&mut app);
    let (x, y) = App::cell_leptons((12.0, 12.0));
    assert_eq!(app.pending, [Command::AttackMove { id: own, x, y }]);
    assert!(!app.attack_move);
    key(&mut app, KeyCode::KeyA, ElementState::Pressed);
    let unit_slot = app
        .session
        .as_ref()
        .unwrap()
        .buildables
        .iter()
        .position(|b| b.id == "MTNK")
        .unwrap();
    app.sidebar_view
        .select(app.session.as_ref().unwrap().buildables[unit_slot].category);
    let index = sidebar::slots(app.session.as_ref().unwrap(), app.sidebar_view.category)
        .position(|s| s == unit_slot)
        .unwrap();
    let (x, y) = sidebar::slot_origin(size.0, index);
    app.pointer_moved((f64::from(x + 10), f64::from(y + 10)));
    assert_eq!(app.sidebar_slot_at(app.cursor, size), Some(unit_slot));
    click(&mut app);
    assert!(app.attack_move && app.placing.is_none());
    assert!(matches!(app.pending.last(), Some(Command::Produce { .. })));
    println!("A fresh deliberate A replaces placement and queues one AttackMove; an ordinary unit-production click keeps the armed mode.");
}

#[test]
fn placement_mode_native_compositor_proof() {
    let size = (640, 480);
    let (mut app, own, slot) = ready(size, 1.0);
    app.map.as_mut().unwrap().rgba = [30, 40, 30, 255]
        .into_iter()
        .cycle()
        .take(1600 * 1200 * 4)
        .collect();
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    point_cell(&mut app, (12.0, 12.0), size);
    key(&mut app, KeyCode::KeyA, ElementState::Pressed);
    assert_eq!(app.cursor_kind(size), Kind::AttackMove);
    capture(&app, "00-attack-move-armed");
    pickup(&mut app, slot, size);
    let origin = valid(&app, slot);
    let command = app.session.as_ref().unwrap().place(slot, origin).unwrap();
    point_cell(
        &mut app,
        (f32::from(origin.0) + 0.5, f32::from(origin.1) + 0.5),
        size,
    );
    assert!(!app.attack_move);
    assert_eq!(app.placement_target(), Some((slot, origin, true)));
    capture(&app, "01-ready-placement");
    click(&mut app);
    assert_eq!(app.pending, [command]);
    assert!(app.placing.is_none() && !app.attack_move);
    capture(&app, "02-placement-intent");
    point_cell(&mut app, (12.0, 12.0), size);
    assert_eq!(app.cursor_kind(size), Kind::Move);
    click(&mut app);
    let (x, y) = App::cell_leptons((12.0, 12.0));
    assert_eq!(app.pending, [command, Command::Move { id: own, x, y }]);
    capture(&app, "03-ordinary-move-intent");
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
}

fn capture(app: &App, name: &str) {
    let Some(dir) = std::env::var_os("OPENYR_PLACEMENT_MODE_PROOF") else {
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
    let session = app.session.as_ref().unwrap();
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&serde_json::json!({
            "cursor_kind":format!("{:?}", app.cursor_kind((640,480))),"attack_move":app.attack_move,
            "placing":app.placing,"pending":format!("{:?}",app.pending),"selected":app.selected,
            "tick":session.sim.tick(),"sim_hash":format!("{:016x}",session.sim.state_hash()),
            "snapshot_bytes":yr_app::snapshot::encode(session).unwrap().len(),"retail_art":false,
        }))
        .unwrap(),
    )
    .unwrap();
}

fn check_rejected_placement_audio(
    install: &std::path::Path,
    out: &std::path::Path,
    country: yr_app::match_config::Country,
    sample: &str,
) {
    let size = (800, 600);
    let (mut app, _, slot) = ready(size, 1.0);
    let session = app.session.as_mut().unwrap();
    session.match_config.players[0].country = country;
    session.sim.drain_events();
    let occupied = session.sim.buildings()[0].cell;
    let occupied = (f32::from(occupied.0) + 0.5, f32::from(occupied.1) + 0.5);
    app.audio = Some(
        yr_app::audio::AudioScene::capture(
            install.to_str().unwrap(),
            "",
            session,
            out.to_str().unwrap(),
        )
        .unwrap(),
    );

    pickup(&mut app, slot, size);
    point_cell(&mut app, occupied, size);
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert!(app.placing.is_none());
    pickup(&mut app, slot, size);
    point_cell(&mut app, occupied, size);
    app.menu.muted = true;
    click(&mut app);
    app.tick_session();

    app.menu.muted = false;
    let session = app.session.as_ref().unwrap();
    let tick = session.sim.tick();
    let saved = yr_app::snapshot::encode(session).unwrap();
    click(&mut app);
    click(&mut app);
    assert_eq!(app.placing, Some(slot));
    assert!(app.pending.is_empty());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );

    for _ in 0..30 {
        app.tick_session();
    }
    let origin = valid(&app, slot);
    point_cell(
        &mut app,
        (f32::from(origin.0) + 0.5, f32::from(origin.1) + 0.5),
        size,
    );
    click(&mut app);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::PlaceProduced { .. }]
    ));
    app.tick_session();
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let warnings: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tEVA_CannotDeployHere\t"))
        .collect();
    assert_eq!(
        warnings,
        [format!("{tick}\tEva\tEVA_CannotDeployHere\t{sample}")],
        "{log}"
    );
    println!("{country:?} rejected placement: {}", warnings[0]);
}

#[test]
fn rejected_placement_plays_one_warning_and_keeps_the_structure_ready() {
    let install = PreferenceDirectory::new();
    let out = PreferenceDirectory::new();
    std::fs::write(
        install.0.join("EVAMD.INI"),
        "[EVA_CannotDeployHere]\nAllied=warning\n",
    )
    .unwrap();
    let wav = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![8000; 100],
    })
    .unwrap();
    std::fs::write(install.0.join("warning.wav"), wav).unwrap();
    check_rejected_placement_audio(
        &install.0,
        &out.0,
        yr_app::match_config::Country::America,
        "warning",
    );
    let wav = std::fs::read(out.0.join("audio.wav")).unwrap();
    assert!(yr_formats::audio::decode_wav(&wav)
        .unwrap()
        .samples
        .iter()
        .any(|&s| s != 0));
}

#[test]
fn retail_rejected_placement_uses_the_local_faction_voice() {
    use yr_app::match_config::Country;
    let Some(install) = retail_directory() else {
        return;
    };
    let scratch = PreferenceDirectory::new();
    let parent = std::env::var_os("OPENYR_ORDER_PROOF")
        .map(PathBuf::from)
        .unwrap_or_else(|| scratch.0.clone());
    for (country, sample) in [(Country::America, "ceva063"), (Country::Russia, "csof063")] {
        let out = parent.join(sample);
        std::fs::create_dir_all(&out).unwrap();
        check_rejected_placement_audio(&install, &out, country, sample);
    }
}
