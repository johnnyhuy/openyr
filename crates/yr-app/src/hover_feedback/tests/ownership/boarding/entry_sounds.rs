use super::*;
use std::fs;
use yr_app::audio::AudioScene;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};

#[test]
fn type_expansion_replies_once_per_addition_and_obeys_the_sound_limit() {
    for (count, limit) in [(3, 5), (8, 5), (4, 2)] {
        let mut s = fixture("5");
        let group: Vec<_> = (0..count)
            .map(|i| garrison::spawn(&mut s, "E1", 13 + i % 3, 15 + i / 3, Loco::Foot))
            .collect();
        let (mut app, _, _) = scene(SIZE);
        prepare_scene(&mut app);
        let dir = PreferenceDirectory::new();
        fs::write(dir.0.join("RULESMD.INI"), "[E1]\nVoiceSelect=Ready\n").unwrap();
        fs::write(
            dir.0.join("SOUNDMD.INI"),
            format!("[Defaults]\nLimit=5\n[Ready]\nSounds=pick\nLimit={limit}\n"),
        )
        .unwrap();
        let bytes = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![1000; 4410],
        })
        .unwrap();
        fs::write(dir.0.join("pick.wav"), bytes).unwrap();
        let path = dir.0.to_str().unwrap();
        let mut audio = AudioScene::capture(path, "", &s, path).unwrap();
        audio.set_volumes([0, 10, 0]);
        app.audio = Some(audio);
        app.session = Some(s);
        app.selected = [group[0]].into();
        point_at(&mut app, group[0], SIZE);
        for _ in 0..2 {
            key(&mut app, KeyCode::KeyT, ElementState::Pressed);
            key(&mut app, KeyCode::KeyT, ElementState::Released);
            assert_eq!(app.selected.len(), group.len());
            app.tick_session();
        }
        app.audio.take().unwrap().finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let active = (count - 1).min(limit);
        assert_eq!(
            log.matches("\tSelection\tReady\t").count(),
            active as usize,
            "{log}"
        );
        let pcm = decode_wav(&fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
        assert!(
            pcm.samples[0].abs_diff((active * 800) as i16) <= 1,
            "{}",
            pcm.samples[0]
        );
    }
}

#[test]
fn retail_group_entry_mixes_the_host_on_its_side_of_the_field() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let private = std::env::var_os("OPENYR_ENTRY_PRIVATE").map(PathBuf::from);
    let mut app = new_app(root.into(), map.into(), 1);
    app.frame_size = SIZE;
    app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
    if private.is_some() {
        app.sprites = load_sprites(root, map);
        app.boundary_masks = yr_render::load_boundary_masks(root);
    }
    for (country, person, vehicle, count, prefix) in [
        (Country::America, "E1", None, 3, "GI"),
        (Country::Russia, "E2", None, 3, "Conscript"),
        (Country::Yuri, "INIT", None, 3, "Initiate"),
        (Country::America, "E1", Some("FV"), 1, "GI"),
        (Country::Russia, "E2", Some("HTK"), 5, "Conscript"),
    ] {
        let mut s = mobile_opening::match_on_map(root, map, country, 0);
        // Let the opening credit counter finish before listening for entry.
        for _ in 0..180 {
            if s.displayed_credits() == s.sim.credits() {
                break;
            }
            s.step(&[]);
        }
        let (host, x, y) = if let Some(vehicle) = vehicle {
            let (x, y) = clear_boarding_area(&s);
            (
                garrison::spawn(&mut s, vehicle, x, y, Loco::Track),
                x - 4,
                y - 2,
            )
        } else {
            let b = s
                .sim
                .buildings()
                .iter()
                .find(|b| b.cell == (70, 37))
                .unwrap();
            (b.id, 70, 32)
        };
        let people: Vec<_> = (0..count)
            .map(|i| garrison::spawn(&mut s, person, x, y + i as i32, Loco::Foot))
            .collect();
        s.sim.drain_events();
        let name = vehicle.unwrap_or(person);
        let scratch = PreferenceDirectory::new();
        let folder = private.as_ref().unwrap_or(&scratch.0).join(name);
        fs::create_dir_all(&folder).unwrap();
        let mut audio = AudioScene::capture(root, map, &s, folder.to_str().unwrap()).unwrap();
        audio.set_volumes([0, 10, 10]);
        let second = s.match_config.speed.ticks_per_second();
        let start = s.sim.tick();
        app.session = Some(s);
        app.audio = Some(audio);
        app.selected = people.iter().copied().collect();
        point_at(&mut app, host, SIZE);
        let right = vehicle.is_some();
        let offset = if right { 100.0 } else { -100.0 };
        app.view.cam_x -= offset;
        app.pointer_moved((app.cursor.0 + f64::from(offset), app.cursor.1));
        let advance = |app: &mut App| {
            let tick = app.session.as_ref().unwrap().sim.tick() - start;
            if private.is_some() && tick.is_multiple_of(4) {
                let (w, h) = SIZE;
                let mut frame = vec![0; (w * h * 4) as usize];
                app.compose(&mut frame, w, h);
                fs::write(
                    folder.join(format!("frame-{:04}.png", tick / 4)),
                    yr_render::png::encode_rgba(w, h, &frame),
                )
                .unwrap();
            }
            app.tick_session();
        };
        app.selection_audio();
        for _ in 0..second * 2 / 5 {
            advance(&mut app);
        }
        click(&mut app);
        assert_eq!(app.pending.len(), count, "{name} {:?}", app.pending);
        let seats = |app: &App| {
            let sim = &app.session.as_ref().unwrap().sim;
            if right {
                sim.passengers(host).len()
            } else {
                sim.occupants(host).len()
            }
        };
        for step in 0..150 {
            advance(&mut app);
            if step == 0 && private.is_some() {
                let s = app.session.as_ref().unwrap();
                snapshot::save_with_audio(
                    s,
                    &folder.join("walking.oyrsave"),
                    snapshot::Publish::Replace,
                    Some(app.audio.as_ref().unwrap().sound_history()),
                )
                .unwrap();
            }
            if seats(&app) == count {
                break;
            }
        }
        assert_eq!(seats(&app), count, "{name}");
        if private.is_some() {
            snapshot::save(app.session.as_ref().unwrap(), &folder.join("full.oyrsave")).unwrap();
        }
        app.selected = [host].into();
        for _ in 0..second * 3 {
            advance(&mut app);
        }
        app.pending.push(if right {
            Command::Unload { id: host }
        } else {
            Command::Evacuate { building: host }
        });
        for _ in 0..second * 5 {
            advance(&mut app);
        }
        assert_eq!(seats(&app), 0, "{name}");
        app.audio.take().unwrap().finish().unwrap();
        let log = fs::read_to_string(folder.join("audio-cues.tsv")).unwrap();
        eprintln!("{name} from tick {start} at {second} ticks/s\n{log}");
        let occurrences = |event: &str| log.matches(&format!("\t{event}\t")).count();
        assert_eq!(occurrences(&format!("{prefix}Select")), 1);
        assert_eq!(occurrences(&format!("{prefix}Move")), 1);
        match vehicle {
            Some("FV") => assert_eq!(occurrences("IFVTransform"), 2),
            Some(_) => {
                assert_eq!(occurrences("EnterTransport"), count);
                assert_eq!(occurrences("ExitTransport"), count);
            }
            None => assert_eq!(occurrences("BuildingGarrisoned"), 1),
        }
        for event in ["EVA_StructureGarrisoned", "EVA_StructureAbandoned"] {
            assert_eq!(occurrences(event), usize::from(vehicle.is_none()));
        }
        let pcm = decode_wav(&fs::read(folder.join("audio.wav")).unwrap()).unwrap();
        let mut imbalance = 0i64;
        for &[left, right] in pcm.samples.as_chunks::<2>().0 {
            imbalance += i64::from(right.unsigned_abs()) - i64::from(left.unsigned_abs());
        }
        assert_eq!(
            imbalance.signum(),
            if right { 1 } else { -1 },
            "{name}: {imbalance}"
        );
    }
}

#[test]
fn a_shared_approach_plays_one_entry_cue_when_the_reserved_walker_boards() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(shuttle_bank()));
    let mut s = fixture("1");
    let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let first = garrison::spawn(&mut s, "E1", 12, 16, Loco::Foot);
    let next = garrison::spawn(&mut s, "E1", 15, 16, Loco::Foot);

    let dir = PreferenceDirectory::new();
    fs::write(
        dir.0.join("RULESMD.INI"),
        "[MTNK]\nEnterTransportSound=Latch\n",
    )
    .unwrap();
    fs::write(dir.0.join("SOUNDMD.INI"), "[Latch]\nSounds=click\n").unwrap();
    let bytes = encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1000; 2205],
    })
    .unwrap();
    fs::write(dir.0.join("click.wav"), bytes).unwrap();
    let path = dir.0.to_str().unwrap();
    let mut audio = AudioScene::capture(path, "", &s, path).unwrap();
    audio.set_volumes([0, 10, 0]);
    app.audio = Some(audio);
    app.session = Some(s);
    app.selected = [first, next].into();
    point_at(&mut app, host, SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    click(&mut app);
    assert_eq!(
        app.pending,
        [first, next].map(|id| Command::Board { id, carrier: host })
    );
    // Advance the simulation without letting capture speed decide when
    // the order notice and target marker disappear.
    let frame_time = Instant::now();
    let mut boarded = None;
    for step in 0..40 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        if !s.sim.passengers(host).is_empty() {
            assert_eq!(s.sim.passengers(host)[0].id, first);
            boarded.get_or_insert(s.sim.tick());
        }
        capture_at(&app, &format!("boarding-queue-{step:02}"), frame_time);
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let tick = boarded.expect("the reserved walker should reach the shuttle");
    let cues: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tLatch\t"))
        .collect();
    assert_eq!(cues, [format!("{tick}\tEffect\tLatch\tclick")]);
    let s = app.session.as_ref().unwrap();
    assert!(s.sight().contact(first).is_none());
    assert!(s.sight().contact(next).is_some());
    assert_eq!(app.selected, [next].into());
    assert_eq!(app.cursor_kind(SIZE), Kind::NoEnter);
}
