use super::*;
use yr_app::{match_config::Country, snapshot};
use yr_sim::{terrain::Loco, OWNER_PLAYER};

pub(super) mod appearance;
mod crushing;
mod entry_sounds;
mod explosions;
mod frame_pacing;
mod group_walk;
mod gunner;
mod loss;
mod mining;
pub(super) mod particles;
mod ranks;
mod steering;
mod turn_crop;
mod turret;

const SIZE: (u32, u32) = (800, 600);

fn fixture(capacity: &str) -> Session {
    let mut s = session_with_rules(
        "",
        &format!("[MTNK]\nPassengers={capacity}\nSizeLimit=1\n[E1]\nSize=1\n"),
    );
    s.sim.set_ai(None);
    s
}

// A little two-window shuttle. The test sheet and palette are entirely local.
fn shuttle_bank() -> yr_render::sprites::SpriteBank {
    shuttle_map("")
}

pub(super) fn shuttle_map(objects: &str) -> yr_render::sprites::SpriteBank {
    let mut palette = vec![0u8; 768];
    for (i, rgb) in [
        [4, 8, 12],
        [59, 44, 24],
        [18, 45, 49],
        [55, 20, 8],
        [52, 62, 61],
        [63, 52, 21],
        [35, 24, 9],
        [17, 30, 36],
    ]
    .into_iter()
    .enumerate()
    {
        palette[(i + 1) * 3..(i + 2) * 3].copy_from_slice(&rgb);
    }
    let bus = [
        b"000001111111111100000",
        b"000116666666666611000",
        b"001655555555555566100",
        b"016611111611111666610",
        b"016153331615331666610",
        b"016133881613881661610",
        b"016611111611111661610",
        b"016666666666666661610",
        b"015777777777777777410",
        b"011111111111111111110",
        b"000118110000011811000",
        b"000011100000001110000",
        b"000000000000000000000",
    ];
    let mut sheet = Vec::new();
    for n in [0u16, 21, 13, 2] {
        sheet.extend(n.to_le_bytes());
    }
    for i in 0..2 {
        for n in [0u16, 0, 21, 13] {
            sheet.extend(n.to_le_bytes());
        }
        sheet.extend(1u32.to_le_bytes());
        sheet.extend([0; 8]);
        sheet.extend((56u32 + i * 21 * 13).to_le_bytes());
    }
    sheet.extend(bus.into_iter().flatten().map(|p| p - b'0'));
    sheet.extend([0; 21 * 13]);
    let fs=AssetFs::from_files(vec![
        ("UNITTEM.PAL".into(),palette.clone()),("ISOTEM.PAL".into(),palette),
        ("E1.SHP".into(),idle_reload::courier_sheet()),("MTNK.SHP".into(),sheet),
        ("RULESMD.INI".into(),b"[InfantryTypes]\n0=E1\n1=MTNK\n[E1]\nStrength=100\n[MTNK]\nStrength=100\n".to_vec()),
        ("ARTMD.INI".into(),b"[E1]\nSequence=Courier\n[Courier]\nReady=0,1,0\nWalk=1,1,0\n[MTNK]\nSequence=Shuttle\n[Shuttle]\nReady=0,1,0\nWalk=0,1,0\n".to_vec())
    ]);
    let map=MapFile::parse(&format!("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n{objects}")).unwrap();
    yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
}

pub(super) fn prepare_scene(app: &mut App) {
    let map = app.map.as_mut().unwrap();
    map.rgba = [39, 64, 63, 255].repeat(1600 * 1200);
    for x in 5..28 {
        for y in 5..28 {
            let (cx, cy) = map.cell_to_px(x as f32, y as f32);
            let colour = if x == 18 {
                [84, 99, 99, 255]
            } else if (x + y) % 2 == 0 {
                [42, 73, 67, 255]
            } else {
                [47, 78, 71, 255]
            };
            blend_diamond(&mut map.rgba, 1600, 1200, cx, cy, 29., colour);
        }
    }
    app.view.zoom = 1.5;
    app.pointer.focused = true;
}

#[test]
fn boarding_pointer_group_limits_and_both_unload_gestures() {
    let (mut app, _, _) = scene(SIZE);
    let mut s = fixture("2");
    let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let a = garrison::spawn(&mut s, "E1", 14, 16, Loco::Foot);
    let b = garrison::spawn(&mut s, "E1", 14, 17, Loco::Foot);
    let c = garrison::spawn(&mut s, "E1", 14, 18, Loco::Foot);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(shuttle_bank()));
    app.session = Some(s);
    app.selected = [c, b, a].into();
    point_at(&mut app, host, SIZE);
    app.shift = true;
    assert_eq!(app.cursor_kind(SIZE), Kind::Select);
    app.shift = false;
    app.attack_move = true;
    assert_ne!(app.cursor_kind(SIZE), Kind::Enter);
    app.attack_move = false;
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    assert_eq!(app.hover_target(SIZE).unwrap().id, host);
    capture(&app, "shuttle-enter");
    click(&mut app);
    assert_eq!(
        app.pending,
        [a, b, c].map(|id| Command::Board { id, carrier: host })
    );
    app.tick_session();
    app.selected = [c].into();
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Board {
            id: c,
            carrier: host
        }]
    );
    for i in 0..40 {
        capture(&app, &format!("shuttle-walk-{i:02}"));
        if app.session.as_ref().unwrap().sim.passengers(host).len() == 2 {
            break;
        }
        app.tick_session();
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.passengers(host).len(), 2);
    assert!(s.sight().contact(a).is_none() && s.sight().contact(b).is_none());
    assert!(s.sight().contact(c).is_some());
    let mut pips = vec![0; 800 * 600 * 4];
    s.draw_passengers(&mut pips, SIZE, host, (300., 300.));
    assert_eq!(
        pips.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 0 && p[3] == 255)
            .count(),
        8
    );
    let bytes = snapshot::encode(s).unwrap();
    let mut changed = fixture("3");
    assert!(snapshot::restore(&mut changed, &bytes).is_err());
    let mut loaded = fixture("2");
    snapshot::restore(&mut loaded, &bytes).unwrap();
    assert_eq!(s.sim.state_hash(), loaded.sim.state_hash());
    assert_eq!(app.cursor_kind(SIZE), Kind::NoEnter);
    click(&mut app);
    assert!(app.pending.is_empty());
    assert_eq!(app.selected, [c].into());
    capture(&app, "shuttle-full");
    app.selected.clear();
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
    capture(&app, "shuttle-unload");
    click(&mut app);
    assert_eq!(app.pending, [Command::Unload { id: host }]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.passengers(host).len(), 1);
    let first_hash = s.sim.state_hash();
    let bytes = snapshot::encode(s).unwrap();
    let mut mid = fixture("2");
    snapshot::restore(&mut mid, &bytes).unwrap();
    for i in 0..44 {
        capture(&app, &format!("shuttle-exit-{i:02}"));
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.state_hash(), mid.sim.state_hash());
        if s.sim.passengers(host).is_empty() && !s.sim.units().iter().any(|u| u.disembarking()) {
            break;
        }
        app.tick_session();
        mid.step(&[]);
    }
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.passengers(host).is_empty());
    assert!(!s.sim.units().iter().any(|u| u.disembarking()));
    assert!(s.sight().contact(a).is_some() && s.sight().contact(b).is_some());
    capture(&app, "shuttle-out");
    app.session = Some(loaded);
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Unload { id: host }]);
    app.tick_session();
    assert_eq!(first_hash, app.session.as_ref().unwrap().sim.state_hash());
}

#[test]
fn stop_key_keeps_a_started_passenger_unload_running() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank()));
    let mut session = fixture("3");
    session.sim.set_field_timing(vec![5; session.kinds.len()]);
    let host = garrison::spawn(&mut session, "MTNK", 18, 16, Loco::Track);
    let passengers = [(17, 16), (19, 16), (18, 17)]
        .map(|(x, y)| garrison::spawn(&mut session, "E1", x, y, Loco::Foot));
    let orders = passengers.map(|id| Command::Board { id, carrier: host });
    session.step(&orders);
    assert_eq!(session.sim.passengers(host).len(), 3);
    session.step(&[Command::SetMapUnitFacing {
        id: host,
        facing: 32,
    }]);
    app.session = Some(session);
    app.center_world_at((18., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.selected = [host].into();
    point_at(&mut app, host, SIZE);
    capture(&app, "transport-stop-01-aboard");
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Unload { id: host }]);
    app.tick_session();
    let session = app.session.as_ref().unwrap();
    assert_eq!(session.sim.passengers(host).len(), 2);
    assert!(session.sim.units().iter().any(|unit| unit.disembarking()));

    // Re-select the carrier before pressing Stop, as in the second observation.
    app.selected.clear();
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    press_key(&mut app, KeyCode::KeyS);
    assert_eq!(app.pending, [Command::Stop { id: host }]);
    app.tick_session();
    capture(&app, "transport-stop-02-after-stop");
    let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut restored = fixture("3");
    restored.sim.set_field_timing(vec![5; restored.kinds.len()]);
    snapshot::restore(&mut restored, &bytes).unwrap();
    for _ in 0..80 {
        if restored.sim.passengers(host).is_empty()
            && restored.sim.units().iter().all(|unit| !unit.disembarking())
        {
            break;
        }
        app.tick_session();
        restored.step(&[]);
        restored.sim.drain_events();
        assert_eq!(
            app.session.as_ref().unwrap().sim.state_hash(),
            restored.sim.state_hash()
        );
    }
    let session = app.session.as_ref().unwrap();
    assert!(session.sim.passengers(host).is_empty());
    assert!(
        snapshot::encode(session).unwrap() == snapshot::encode(&restored).unwrap(),
        "the resumed unload must produce the same final save"
    );
    for id in passengers {
        let unit = session
            .sim
            .units()
            .iter()
            .find(|unit| unit.id == id)
            .unwrap();
        assert!(!unit.disembarking());
    }
    assert_eq!(app.selected, [host].into());
    capture(&app, "transport-stop-03-empty");
    println!(
        "Stop during the wait: all three passengers left by tick {}, including after reload.",
        session.sim.tick()
    );
}

#[test]
fn boarding_rejects_missing_limits_and_non_ground_profiles() {
    for extra in [
        "",
        "SizeLimit=0",
        "SizeLimit=1\nNaval=yes",
        "SizeLimit=1\nMovementZone=Fly",
        "SizeLimit=1\nConsideredAircraft=yes",
        "SizeLimit=1\nPassengers=256",
    ] {
        let mut s = session_with_rules(
            "",
            &format!("[MTNK]\nPassengers=2\n{extra}\n[E1]\nSize=1\n"),
        );
        let id = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        let host = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(s.sim.transport_capacity(host), None, "{extra}");
    }
}

// The observed transport strip begins one pixel left and 35 pixels
// below the upper left of the vehicle's health bar at native scale.
fn check_seats(s: &Session, carrier: u32, vehicle: &str, capacity: usize) {
    let host = s.sim.units().iter().find(|u| u.id == carrier).unwrap();
    let n = s.sim.passengers(carrier).len();
    let mut frame = vec![0; 320 * 128 * 4];
    let pos = (64., 64.);
    s.unit_indicator(host.kind)
        .unwrap()
        .draw(&mut frame, (320, 128), pos, 1., 1., true);
    let origin = frame
        .as_chunks::<4>()
        .0
        .iter()
        .position(|p| p[3] > 0)
        .unwrap();
    let left = origin % 320 - 1;
    let top = origin / 320 + 35;
    frame.fill(0);
    s.draw_passengers(&mut frame, (320, 128), carrier, pos);
    let pixels = frame.as_chunks::<4>().0;
    assert_eq!(
        pixels.iter().filter(|p| p[3] != 0).count(),
        12 * capacity + 4 * n
    );
    for y in 0..4 {
        for x in 0..capacity * 4 {
            let p = pixels[(top + y) * 320 + left + x];
            if y == 0 || y == 3 || x % 4 == 0 || x % 4 == 3 {
                assert_eq!(p, [0, 0, 0, 255]);
            } else if x / 4 < n {
                assert!(p[0] > p[1] && p[0] > p[2] && p[3] == 255);
            } else {
                assert_eq!(p, [0; 4]);
            }
        }
    }
    if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE") {
        std::fs::write(
            PathBuf::from(path).join(format!("{vehicle}-seats-{n}.png")),
            yr_render::png::encode_rgba(320, 128, &frame),
        )
        .unwrap();
    }
}

#[test]
fn retail_boarding_both_ground_carriers_resume_and_release_infantry() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    for (country, vehicle, person, places) in [
        (Country::America, "FV", "E1", 1),
        (Country::Russia, "HTK", "E2", 5),
    ] {
        let create = || mobile_opening::match_on_map(root, map, country, 10);
        let mut s = create();
        let (x, y) = clear_boarding_area(&s);
        let carrier = garrison::spawn(&mut s, vehicle, x, y, Loco::Track);
        let walkers: Vec<_> = (0..places)
            .map(|i| garrison::spawn(&mut s, person, x - 4, y + i as i32 - 2, Loco::Foot))
            .collect();
        // One closer walker arrives while every seat is promised.
        let extra = garrison::spawn(&mut s, person, x + 2, y + 1, Loco::Foot);
        let host = s.sim.units().iter().find(|u| u.id == carrier).unwrap();
        assert_eq!(s.sim.transport_capacity(host), Some(places));
        let commands: Vec<_> = walkers
            .iter()
            .copied()
            .chain([extra])
            .map(|id| Command::Board { id, carrier })
            .collect();
        let capture = crate::menu_flow::Scratch::new();
        let mut audio =
            yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        audio.set_volumes([0, 10, 0]);
        s.sim.drain_events();
        audio.commands(&s, &commands);
        s.step(&commands);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        let waiting = |s: &Session| {
            s.sim
                .units()
                .iter()
                .find(|u| u.id == extra)
                .unwrap()
                .target
                .is_some()
        };
        assert!(waiting(&s));
        assert!(s.sim.passengers(carrier).is_empty());
        let bytes = snapshot::encode(&s).unwrap();
        let mut copy = create();
        snapshot::restore(&mut copy, &bytes).unwrap();
        if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            snapshot::save(&s, &path.join(format!("{vehicle}.oyrsave"))).unwrap();
        }
        check_seats(&s, carrier, vehicle, places);
        for _ in 0..96 {
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            copy.step(&[]);
            if s.sim.passengers(carrier).len() == places {
                break;
            }
        }
        let aboard = |s: &Session| {
            s.sim
                .passengers(carrier)
                .iter()
                .map(|u| u.id)
                .collect::<Vec<_>>()
        };
        let arrivals = aboard(&s);
        assert_eq!(arrivals.len(), places, "{vehicle}");
        eprintln!("{vehicle} boarding order {arrivals:?}");
        assert!(!waiting(&s));
        assert!(s.sight().contact(extra).is_some());
        eprintln!("{vehicle} walker {extra} outside at tick {}", s.sim.tick());
        check_seats(&s, carrier, vehicle, places);
        assert!(walkers.iter().all(|&id| s.sight().contact(id).is_none()));
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        eprintln!(
            "Boarded {vehicle} at tick {}, occupied places {places}, hash {:016x}",
            s.sim.tick(),
            s.sim.state_hash()
        );
        let before = snapshot::encode(&s).unwrap();
        let mut turning = create();
        snapshot::restore(&mut turning, &before).unwrap();
        turning.step(&[Command::SetMapUnitFacing {
            id: carrier,
            facing: 0,
        }]);
        let turn_dir = crate::menu_flow::Scratch::new();
        let mut motor =
            yr_app::audio::AudioScene::capture(root, map, &turning, turn_dir.0.to_str().unwrap())
                .unwrap();
        motor.set_volumes([0, 10, 0]);
        turning.step(&[Command::Unload { id: carrier }]);
        let events = turning.sim.drain_events();
        motor.update(&turning, &events);
        let started = turning.sim.tick();
        let heading = |session: &Session| {
            session
                .sim
                .units()
                .iter()
                .find(|u| u.id == carrier)
                .unwrap()
                .facing
        };
        assert!((1..32).contains(&heading(&turning)));
        if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE") {
            snapshot::save(
                &turning,
                &PathBuf::from(path).join(format!("{vehicle}-turn.oyrsave")),
            )
            .unwrap();
        }
        snapshot::restore(&mut copy, &snapshot::encode(&turning).unwrap()).unwrap();
        let reload_dir = crate::menu_flow::Scratch::new();
        let mut restored =
            yr_app::audio::AudioScene::capture(root, map, &copy, reload_dir.0.to_str().unwrap())
                .unwrap();
        let mut first = None;
        for _ in 0..96 {
            turning.step(&[]);
            copy.step(&[]);
            let events = turning.sim.drain_events();
            motor.update(&turning, &events);
            let events = copy.sim.drain_events();
            restored.update(&copy, &events);
            assert_eq!(turning.sim.state_hash(), copy.sim.state_hash());
            if turning.sim.passengers(carrier).len() < places {
                first.get_or_insert(heading(&turning));
            }
        }
        motor.finish().unwrap();
        restored.finish().unwrap();
        let engine = if vehicle == "FV" {
            "IFVMoveStart"
        } else {
            "FlakTrackMoveStart"
        };
        let starts = |dir: &std::path::Path| {
            std::fs::read_to_string(dir.join("audio-cues.tsv"))
                .unwrap()
                .lines()
                .filter(|line| line.contains(&format!("\tEffect\t{engine}\t")))
                .map(|line| line.split_once('\t').unwrap().0.parse::<u64>().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(starts(&turn_dir.0), [started]);
        assert!(starts(&reload_dir.0).is_empty());
        assert_eq!(heading(&turning), 32);
        assert!((16..=32).contains(&first.unwrap()));
        assert!(turning.sim.passengers(carrier).is_empty());
        let mut offsets = Vec::new();
        for &id in arrivals.iter().rev() {
            let u = turning.sim.units().iter().find(|u| u.id == id).unwrap();
            offsets.push((u.x.to_int_floor() - x, u.y.to_int_floor() - y));
        }
        eprintln!("{vehicle} after turn, in exit order {offsets:?}");
        assert_eq!(offsets[0], (0, 2));
        if places == 5 {
            assert_eq!(offsets[1..], [(-2, 2), (-2, 2), (-2, 2), (-2, 0)]);
        }
        assert_eq!(
            snapshot::encode(&turning).unwrap(),
            snapshot::encode(&copy).unwrap()
        );
        eprintln!(
            "{vehicle} first release at heading {first:?}, turn and restart matched for 96 ticks"
        );

        s.step(&[Command::Unload { id: carrier }]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        assert_eq!(aboard(&s), arrivals[..places - 1]);
        assert_eq!(s.sim.units().iter().filter(|u| u.disembarking()).count(), 1);
        let bytes = snapshot::encode(&s).unwrap();
        snapshot::restore(&mut copy, &bytes).unwrap();
        if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE") {
            snapshot::save(
                &s,
                &PathBuf::from(path).join(format!("{vehicle}-exit.oyrsave")),
            )
            .unwrap();
        }
        check_seats(&s, carrier, vehicle, places);
        let mut releases = vec![s.sim.tick()];
        for _ in 0..96 {
            let count = s.sim.passengers(carrier).len();
            if count == 0
                && !s
                    .sim
                    .units()
                    .iter()
                    .any(|u| walkers.contains(&u.id) && (u.disembarking() || u.target.is_some()))
            {
                break;
            }
            s.step(&[]);
            copy.step(&[]);
            let events = s.sim.drain_events();
            assert_eq!(events, copy.sim.drain_events());
            audio.update(&s, &events);
            assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
            if s.sim.passengers(carrier).len() != count {
                assert_eq!(aboard(&s), arrivals[..count - 1]);
                check_seats(&s, carrier, vehicle, places);
                releases.push(s.sim.tick());
            }
        }
        assert_eq!(releases.len(), places);
        let mut stops = std::collections::BTreeMap::new();
        let mut positions = std::collections::BTreeSet::new();
        for u in s.sim.units().iter().filter(|u| walkers.contains(&u.id)) {
            assert!(!u.disembarking() && u.target.is_none());
            let dx = u.x.to_int_floor() - x;
            let dy = u.y.to_int_floor() - y;
            assert!(positions.insert((u.x, u.y)));
            *stops.entry((dx, dy)).or_insert(0) += 1;
        }
        eprintln!("{vehicle} exit offsets {stops:?}");
        assert_eq!(positions.len(), places);
        assert_eq!(stops.get(&(0, -2)), Some(&places.min(3)));
        if places == 5 {
            assert_eq!(stops.get(&(2, -2)), Some(&2));
            assert!(releases.windows(2).all(|t| t[1] - t[0] == 15));
        }
        assert_eq!(
            snapshot::encode(&copy).unwrap(),
            snapshot::encode(&s).unwrap()
        );
        eprintln!(
            "{vehicle} exit ticks {releases:?}, last step finished at {}",
            s.sim.tick()
        );
        audio.finish().unwrap();
        if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE").map(PathBuf::from) {
            for (dir, action) in [(&capture.0, "board"), (&turn_dir.0, "turn")] {
                for file in ["audio.wav", "audio-cues.tsv"] {
                    std::fs::copy(
                        dir.join(file),
                        path.join(format!("{vehicle}-{action}-{file}")),
                    )
                    .unwrap();
                }
            }
        }
        let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
        let (voice, enter, leave) = if vehicle == "FV" {
            ("GIMove", "IFVTransform", "IFVTransform")
        } else {
            ("ConscriptMove", "EnterTransport", "ExitTransport")
        };
        let emitted = |bus: &str, name: &str| {
            cues.lines()
                .filter(|line| line.contains(&format!("\t{bus}\t{name}\t")))
                .count()
        };
        assert_eq!(emitted("Response", voice), 1, "{cues}");
        assert!(starts(&capture.0).is_empty(), "already aligned\n{cues}");
        assert_eq!(
            emitted("Effect", enter),
            places + usize::from(enter == leave),
            "{cues}"
        );
        for tick in releases {
            assert!(
                cues.lines()
                    .any(|line| line.starts_with(&format!("{tick}\tEffect\t{leave}\t"))),
                "{cues}"
            );
        }
        assert_eq!(
            emitted("Effect", leave),
            places + usize::from(enter == leave),
            "{cues}"
        );
        assert!(s.sim.passengers(carrier).is_empty());
        assert!(walkers.iter().all(|&id| s.sight().contact(id).is_some()));
    }
}

fn clear_boarding_area(s: &Session) -> (i32, i32) {
    let grid = s.sim.terrain().unwrap();
    let occupied = |x, y| {
        s.sim
            .units()
            .iter()
            .any(|u| u.x.to_int_floor() == x && u.y.to_int_floor() == y)
    };
    let clear = |x: i32, y: i32| {
        grid.passable(Loco::Foot, x as u16, y as u16)
            && grid.passable(Loco::Track, x as u16, y as u16)
            && !occupied(x, y)
    };
    let start = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap();
    (5..160)
        .flat_map(|x| (5..160).map(move |y| (x, y)))
        .filter(|&(x, y)| (-4..=3).all(|dx| (-3..=3).all(|dy| clear(x + dx, y + dy))))
        .min_by_key(|&(x, y)| {
            x.abs_diff(start.x.to_int_floor()) + y.abs_diff(start.y.to_int_floor())
        })
        .unwrap()
}
