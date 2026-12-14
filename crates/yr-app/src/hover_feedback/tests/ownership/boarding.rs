use super::*;
use yr_app::{match_config::Country, snapshot};
use yr_sim::{terrain::Loco, OWNER_PLAYER};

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
    let map=MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
}

#[test]
fn boarding_pointer_group_limits_and_both_unload_gestures() {
    let (mut app, _, _) = scene(SIZE);
    let mut s = fixture("2");
    let host = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let a = garrison::spawn(&mut s, "E1", 14, 16, Loco::Foot);
    let b = garrison::spawn(&mut s, "E1", 14, 17, Loco::Foot);
    let c = garrison::spawn(&mut s, "E1", 14, 18, Loco::Foot);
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
        [
            Command::Board {
                id: a,
                carrier: host
            },
            Command::Board {
                id: b,
                carrier: host
            }
        ]
    );
    app.tick_session();
    app.selected = [c].into();
    assert_eq!(app.cursor_kind(SIZE), Kind::NoEnter);
    click(&mut app);
    assert!(app.pending.is_empty());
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
    s.draw_passengers(&mut pips, SIZE, host, (300., 300.), 1.);
    assert_eq!(
        pips.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == [96, 236, 100, 255])
            .count(),
        36
    );
    let bytes = snapshot::encode(s).unwrap();
    let mut changed = fixture("3");
    assert!(snapshot::restore(&mut changed, &bytes).is_err());
    let mut loaded = fixture("2");
    snapshot::restore(&mut loaded, &bytes).unwrap();
    assert_eq!(s.sim.state_hash(), loaded.sim.state_hash());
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
    assert!(s.sim.passengers(host).is_empty());
    assert!(s.sight().contact(a).is_some() && s.sight().contact(b).is_some());
    capture(&app, "shuttle-out");
    let hash = s.sim.state_hash();
    app.session = Some(loaded);
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Unload { id: host }]);
    app.tick_session();
    assert_eq!(hash, app.session.as_ref().unwrap().sim.state_hash());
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
        let (x, y) = (5..160)
            .flat_map(|x| (5..160).map(move |y| (x, y)))
            .filter(|&(x, y)| (-4..=3).all(|dx| (-3..=3).all(|dy| clear(x + dx, y + dy))))
            .min_by_key(|&(x, y)| {
                x.abs_diff(start.x.to_int_floor()) + y.abs_diff(start.y.to_int_floor())
            })
            .unwrap();
        let carrier = garrison::spawn(&mut s, vehicle, x, y, Loco::Track);
        let walkers: Vec<_> = (0..places)
            .map(|i| garrison::spawn(&mut s, person, x - 4, y + i as i32 - 2, Loco::Foot))
            .collect();
        let host = s.sim.units().iter().find(|u| u.id == carrier).unwrap();
        assert_eq!(s.sim.transport_capacity(host), Some(places));
        let commands: Vec<_> = walkers
            .iter()
            .map(|&id| Command::Board { id, carrier })
            .collect();
        let capture = crate::menu_flow::Scratch::new();
        let mut audio =
            yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        s.sim.drain_events();
        audio.commands(&s, &commands);
        s.step(&commands);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        let bytes = snapshot::encode(&s).unwrap();
        let mut copy = create();
        snapshot::restore(&mut copy, &bytes).unwrap();
        if let Some(path) = std::env::var_os("OPENYR_BOARD_PRIVATE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            snapshot::save(&s, &path.join(format!("{vehicle}.oyrsave"))).unwrap();
        }
        for _ in 0..96 {
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            copy.step(&[]);
            if s.sim.passengers(carrier).len() == places {
                break;
            }
        }
        assert_eq!(s.sim.passengers(carrier).len(), places, "{vehicle}");
        assert!(walkers.iter().all(|&id| s.sight().contact(id).is_none()));
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        eprintln!(
            "Boarded {vehicle} at tick {}, occupied places {places}, hash {:016x}",
            s.sim.tick(),
            s.sim.state_hash()
        );
        s.step(&[Command::Unload { id: carrier }]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        audio.finish().unwrap();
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
        assert_eq!(
            emitted("Effect", enter),
            places + usize::from(enter == leave),
            "{cues}"
        );
        assert!(
            cues.lines()
                .any(|line| line.starts_with(&format!("{}\tEffect\t{leave}\t", s.sim.tick()))),
            "{cues}"
        );
        assert!(s.sim.passengers(carrier).is_empty());
        assert!(walkers.iter().all(|&id| s.sight().contact(id).is_some()));
    }
}
