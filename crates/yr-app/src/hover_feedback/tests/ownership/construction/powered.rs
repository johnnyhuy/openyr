use super::*;

pub(super) fn clock_install() -> super::super::map_unit_lifetime::Fixture {
    let dir = tower_install();
    let rules = dir.0.join("RULESMD.INI");
    let text = fs::read_to_string(&rules)
        .unwrap()
        .replace("[GAPOWR]", "[GAPOWR]\nPrerequisite=GACNST");
    fs::write(rules, text).unwrap();
    let path = dir.0.join("ARTMD.INI");
    let art = fs::read_to_string(&path).unwrap().replace(
        "Buildup=RISING",
        "ActiveAnim=DIAL\nActiveAnimPowered=yes\nIdleAnim=LAMP",
    );
    fs::write(
        path,
        format!("{art}\n[DIAL]\nLoopEnd=8\nRate=450\n[LAMP]\nLoopEnd=2\nRate=225\n"),
    )
    .unwrap();
    let path = dir.0.join("UNITTEM.PAL");
    let mut palette = fs::read(&path).unwrap();
    palette[150..162].copy_from_slice(&[63, 38, 6, 63, 61, 47, 12, 58, 58, 3, 18, 24]);
    fs::write(path, palette).unwrap();
    // Eight dial positions and an independent two-frame status light.
    for (file, n) in [("DIAL.SHP", 8), ("LAMP.SHP", 2)] {
        let mut sheet = tower(&vec![1; n]);
        let frames = &mut sheet[8 + 24 * 2 * n..];
        frames.fill(0);
        for (i, frame) in frames
            .as_chunks_mut::<{ 112 * 104 }>()
            .0
            .iter_mut()
            .take(n)
            .enumerate()
        {
            let (dx, dy) = [
                (0, -12),
                (8, -8),
                (12, 0),
                (8, 8),
                (0, 12),
                (-8, 8),
                (-12, 0),
                (-8, -8),
            ][i];
            for y in -16i32..=16 {
                for x in -16i32..=16 {
                    let r = x * x + y * y;
                    if n == 8 && r <= 225 {
                        let hand =
                            (x * dy - y * dx).abs() <= 13 && x * dx + y * dy >= 0 && r <= 144;
                        frame[((y + 29) * 112 + x + 56) as usize] = if hand || r <= 4 {
                            51
                        } else if r >= 175 {
                            50
                        } else {
                            40
                        };
                    } else if n == 2 && r <= 16 {
                        frame[((y + 50) * 112 + x + 56) as usize] = 52 + i as u8;
                    }
                }
            }
        }
        fs::write(dir.0.join(file), sheet).unwrap();
    }
    dir
}

fn placement(kind: u16, owner: u8, power: i64, x: u16) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y: 21,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}

#[test]
fn powered_building_keeps_its_phase_through_outage_load_and_recovery() {
    let dir = clock_install();
    let root = dir.0.to_str().unwrap();
    let make = || {
        session::load_with_config(
            root,
            MAP,
            42,
            Default::default(),
            MatchConfig {
                mobile_start: true,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut s = make();
    let tag = |id| s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let (kind, load) = (tag("GACNST"), tag("GAPOWR"));
    let id = s.sim.next_id_peek();
    s.step(&[placement(kind, OWNER_PLAYER, 0, 21)]);
    let drain = s.sim.next_id_peek();
    let mut app = new_app(root.into(), MAP.into(), 1);
    let size = (800, 600);
    app.frame_size = size;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.install_session(s);
    point_at(&mut app, id, size);
    app.invalidate_pointer();
    let proof = std::env::var_os("OPENYR_POWERED_PROOF").map(PathBuf::from);
    if let Some(out) = &proof {
        let fixture = out.join("fixture");
        fs::create_dir_all(&fixture).unwrap();
        for entry in fs::read_dir(&dir.0).unwrap() {
            let file = entry.unwrap();
            fs::copy(file.path(), fixture.join(file.file_name())).unwrap();
        }
    }
    let draw = |app: &App| {
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        frame
    };
    let mut hands = Vec::new();
    let mut lamps = Vec::new();
    for tick in 2..=36 {
        if tick == 9 {
            app.pending.push(placement(load, OWNER_PLAYER, -100, 23));
        }
        if tick == 20 {
            app.pending.push(Command::Destroy { id: drain });
        }
        if tick > 2 {
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.tick(), tick);
        assert_eq!(s.sim.low_power(), (9..20).contains(&tick));
        let pixels = draw(&app);
        let positions = |color: [u8; 3]| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .filter_map(|(pos, p)| (p[..3] == color).then_some(pos))
                .collect::<Vec<_>>()
        };
        hands.push(positions([255, 247, 190]));
        lamps.push(positions([48, 235, 235]));
        capture(&app, &format!("power-{tick:02}"));
        if [8, 9, 15, 19, 20, 23, 30].contains(&tick) {
            let bytes = snapshot::encode(s).unwrap();
            if let Some(out) = &proof {
                fs::write(out.join(format!("tick-{tick}.oyrsave")), &bytes).unwrap();
            }
            let mut loaded = make();
            snapshot::restore(&mut loaded, &bytes).unwrap();
            assert_eq!(snapshot::encode(&loaded).unwrap(), bytes);
            app.install_session(loaded);
            assert!(pixels == draw(&app), "reload changed tick {tick}");
        }
    }
    let hand = |tick: usize| &hands[tick - 2];
    assert!(hand(8).len() > 10, "dial missing");
    assert_ne!(hand(6), hand(8));
    assert_ne!(lamps[6], lamps[10], "independent lamp stopped");
    for tick in 9..=20 {
        assert!(hand(tick) == hand(8), "dial jumped at tick {tick}");
    }
    assert_ne!(hand(21), hand(8));
    assert_eq!(hand(35), hand(8));
}

#[test]
fn powered_building_histories_are_sparse_independent_and_validated_before_restore() {
    let dir = clock_install();
    let make = || {
        session::load_with_config(
            dir.0.to_str().unwrap(),
            MAP,
            42,
            Default::default(),
            MatchConfig {
                mobile_start: true,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let mut s = make();
    let tag = |id| s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let (kind, load) = (tag("GACNST"), tag("GAPOWR"));
    let id = s.sim.next_id_peek();
    let enemy = yr_sim::OWNER_ENEMY;
    s.step(&[
        placement(kind, OWNER_PLAYER, 0, 20),
        placement(kind, enemy, 0, 22),
    ]);
    let original = snapshot::encode(&s).unwrap();
    assert_ne!(&original[8..12], &10u32.to_le_bytes());
    s.step(&[placement(load, OWNER_PLAYER, -10, 23)]);
    s.step(&[]);
    let samples = yr_app::animation::BuildingAnimations::for_session(&s);
    let [first, second, _] = s.sim.buildings() else {
        panic!("expected three buildings")
    };
    assert_eq!(samples.get(first).powered_elapsed, Some(2));
    assert_eq!(samples.get(second).powered_elapsed, Some(4));
    let saved = snapshot::encode(&s).unwrap();
    assert_eq!(&saved[8..12], &10u32.to_le_bytes());
    let row =
        |id: u32, tick: u64| [id.to_le_bytes().as_slice(), tick.to_le_bytes().as_slice()].concat();
    let timing = row(id, 2);
    let start = saved
        .windows(timing.len())
        .position(|b| b == timing)
        .unwrap();
    assert_eq!(&saved[start - 4..start], &12u32.to_le_bytes());
    let replace = |bytes: &[u8]| {
        let mut bad = saved[..start - 4].to_vec();
        bad.extend((bytes.len() as u32).to_le_bytes());
        bad.extend(bytes);
        bad.extend(&saved[start + 12..]);
        bad
    };
    let mut huge = saved.clone();
    huge[start - 4..start].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut restored = make();
    snapshot::restore(&mut restored, &original).unwrap();
    for bad in [
        huge,
        saved[..start - 1].to_vec(),
        saved[..start + 11].to_vec(),
        replace(&[]),
        replace(&timing[..11]),
        replace(&row(id, 0)),
        replace(&row(id, 4)),
        replace(&row(id, 5)),
        replace(&row(id + 2, 2)),
        replace(&row(0, 2)),
        replace(&row(u32::MAX, 2)),
        replace(&timing.repeat(2)),
        replace(&timing.repeat(4)),
        replace(&[row(id + 1, 1), timing].concat()),
    ] {
        assert!(snapshot::restore(&mut restored, &bad).is_err());
        assert_eq!(snapshot::encode(&restored).unwrap(), original);
    }
    snapshot::restore(&mut restored, &saved).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), saved);
    restored.step(&[Command::Destroy { id }]);
    assert_ne!(
        &snapshot::encode(&restored).unwrap()[8..12],
        &10u32.to_le_bytes()
    );
    snapshot::restore(&mut restored, &original).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), original);
}

#[test]
fn retail_powered_building_clips_stop_at_the_last_pose_and_resume_at_the_next_tick() {
    let Some(path) = retail_directory() else {
        return;
    };
    let root = path.to_str().unwrap();
    let mut fs = AssetFs::open(&path).unwrap();
    fs.set_theater(yr_assets::Theater::Temperate);
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&fs.read_ini("RULESMD.INI").unwrap(), &art);
    let mut map=MapFile::parse(&map("[Waypoints]\n0=21021\n[Structures]\n0=Neutral,NAPSYA,256,20,20,0\n1=Neutral,YAPSYT,256,22,22,0\n")).unwrap();
    map.tiles = (0..64)
        .flat_map(|y| {
            (0..64).map(move |x| yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            })
        })
        .collect();
    let mut s = session::setup(&mut fs, &map, &rules, &[], 42).unwrap();
    let mut bank = yr_render::sprites::SpriteBank::open(root, "EB1.MMX").unwrap();
    let owner = yr_sim::OWNER_NEUTRAL;
    let id = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let mut counts = [0; 2];
    for tick in 2..=72 {
        match tick {
            2 | 20 => s.step(&[placement(kind, owner, 500, 24)]),
            9 => s.step(&[Command::Destroy { id }]),
            _ => s.step(&[]),
        }
        assert_eq!(s.sim.tick(), tick);
        let sampled = yr_app::animation::BuildingAnimations::for_session(&s);
        for (i, b) in s.sim.buildings()[..2].iter().enumerate() {
            let name = &s.kinds[usize::from(b.kind)];
            let state = sampled.get(b);
            assert_eq!(state.powered, !(9..20).contains(&tick));
            let expected = tick - 1 - (tick.saturating_sub(8)).min(11);
            let mut pose = |a| {
                bank.get_building(name, [42, 160, 238], a).unwrap().layers[1]
                    .rgba
                    .clone()
            };
            let actual = pose(state);
            let reference = |elapsed| yr_render::sprites::BuildingAnimation {
                powered: true,
                powered_elapsed: None,
                elapsed,
                ..state
            };
            assert!(actual == pose(reference(expected)), "{name} at {tick}");
            if actual != pose(reference(tick)) {
                counts[i] += 1;
            }
        }
    }
    assert!(counts.iter().all(|&count| count > 10));
    println!("Checked two powered loops at 71 ticks each, including eleven ticks without supply.");
}
