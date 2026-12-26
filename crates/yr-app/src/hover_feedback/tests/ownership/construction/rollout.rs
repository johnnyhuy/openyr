use super::super::map_unit_lifetime::{voxel_part, Fixture};
use super::*;

// The lane and shutter swap places under the fixed roof.
enum Panel {
    Lane,
    Shutter,
    Roof,
}

fn shed(panel: Panel) -> Vec<u8> {
    let mut data = Vec::new();
    let (w, h) = (320u16, 288u16);
    for v in [0, w, h, 2] {
        data.extend(v.to_le_bytes());
    }
    for offset in [56, 56 + u32::from(w) * u32::from(h)] {
        for v in [0, 0, w, h] {
            data.extend(v.to_le_bytes());
        }
        for v in [1, 0, 0, offset] {
            data.extend(v.to_le_bytes());
        }
    }
    for y in -144..144i32 {
        for x in -160..160i32 {
            let a = 2 * y + x;
            let b = 2 * y - x;
            let opening = (43..108).contains(&x) && (171..240).contains(&a);
            let p = if matches!(panel, Panel::Shutter) {
                if opening {
                    if a % 12 < 3 {
                        40
                    } else {
                        53
                    }
                } else {
                    0
                }
            } else if matches!(panel, Panel::Lane) {
                if (0..300).contains(&a) && (0..180).contains(&b) {
                    match b {
                        0..=4 | 175.. | 27..=31 | 148..=152 => 44,
                        32..=147 if a % 24 < 3 => 40,
                        _ => 42,
                    }
                } else if opening {
                    40
                } else {
                    0
                }
            } else if (-92..148).contains(&a) && (-92..88).contains(&b) {
                if !(-84..=139).contains(&a) || !(-84..=79).contains(&b) {
                    40
                } else if a % 30 == 0 {
                    41
                } else {
                    45
                }
            } else if (30..120).contains(&x) && (148..240).contains(&a) {
                if opening {
                    0
                } else if a < 165 {
                    if (x + y).rem_euclid(14) < 7 {
                        44
                    } else {
                        40
                    }
                } else if x % 12 < 4 {
                    41
                } else {
                    40
                }
            } else if (-90..30).contains(&x) && (88..180).contains(&b) {
                if !(96..=167).contains(&b) || x % 20 == 0 {
                    40
                } else if (111..137).contains(&b) && x.rem_euclid(20) > 4 {
                    42
                } else {
                    41
                }
            } else {
                0
            };
            data.push(p);
        }
    }
    data.resize(56 + 2 * usize::from(w) * usize::from(h), 0);
    data
}

pub(super) fn garage() -> Fixture {
    let dir = tower_install();
    // Seven clear columns by three rows leave two cells past the gate.
    let tiles = concat!(
        "7wDrAPwSABQAAAAAAAAAABMAFAAAAAAAAAAAFAAUAAAAAAAAAAAVABQAAAAAAAAAABYAFAAAAA",
        "AAAAAAFwAUAAAAAAAAAAAYABQAAAAAAAAAABIAFQAAAAAAAAAAEwAVAAAAAAAAAAAUABUAAAAA",
        "AAAAABUAFQAAAAAAAAAAFgAVAAAAAAAAAAAXABUAAAAAAAAAABgAFQAAAAAAAAAAEgAWAAAAAA",
        "AAAAATABYAAAAAAAAAABQAFgAAAAAAAAAAFQAWAAAAAAAAAAAWABYAAAAAAAAAABcAFgAAAAAA",
        "AAAAGAAWAAAAAAAAAAAAAAAAEQAA",
    );
    fs::write(dir.0.join(MAP),format!("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1={tiles}\n[Waypoints]\n0=21021\n")).unwrap();
    let rules = dir.0.join("RULESMD.INI");
    let text = fs::read_to_string(&rules)
        .unwrap()
        .replace(
            "[GAWEAP]",
            "[GAWEAP]\nFactory=UnitType\nPrerequisite=GACNST",
        )
        .replace("[MTNK]", "[MTNK]\nROT=5");
    fs::write(rules, text).unwrap();
    let art = dir.0.join("ARTMD.INI");
    let text = fs::read_to_string(&art)
        .unwrap()
        .replace(
            "[GAWEAP]\nFoundation=2x2",
            "[GAWEAP]\nFoundation=5x3\nUnderDoorAnim=LANE\nRoofDeployingAnim=GATE\nDeployingAnim=ARCH",
        )
        .replace("[MTNK]", "[MTNK]\nVoxel=yes");
    fs::write(
        art,
        format!("{text}\n[ARCH]\nLoopEnd=1\n[GATE]\nLoopEnd=1\n[LANE]\nLoopEnd=1\n"),
    )
    .unwrap();
    fs::write(dir.0.join("GAWEAP.SHP"), shed(Panel::Lane)).unwrap();
    fs::write(dir.0.join("LANE.SHP"), shed(Panel::Lane)).unwrap();
    fs::write(dir.0.join("GATE.SHP"), shed(Panel::Shutter)).unwrap();
    fs::write(dir.0.join("ARCH.SHP"), shed(Panel::Roof)).unwrap();
    let path = dir.0.join("UNITTEM.PAL");
    let mut pal = fs::read(&path).unwrap();
    pal[159..162].copy_from_slice(&[33, 44, 55]);
    pal[150..159].copy_from_slice(&[63, 16, 8, 63, 44, 20, 55, 62, 62]);
    fs::write(path, pal).unwrap();
    let cab = voxel_part([30, 18, 18], [-15., -9., 0.], |x, y, z| match (x, y, z) {
        (_, 0..=2 | 15.., 0..=5) => 40,
        (_, _, 0..=2) => 0,
        (28.., _, 6..=8) => 52,
        (_, _, 3..=9) => 50,
        (6..=18, 3..=14, 10..=16) => {
            if z < 15 {
                42
            } else {
                51
            }
        }
        _ => 0,
    });
    fs::write(dir.0.join("MTNK.VXL"), cab).unwrap();
    dir
}

fn tag(s: &Session, id: &str) -> u16 {
    s.kinds.iter().position(|k| k == id).unwrap() as u16
}

fn factory(s: &Session, id: &str, x: u16, y: u16) -> Command {
    Command::PlaceBuilding {
        kind: tag(s, id),
        x,
        y,
        w: 5,
        h: 3,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::WarFactory,
    }
}

fn order(s: &Session, id: &str) -> Command {
    let mut cmd = s.produce(usize::from(tag(s, id))).unwrap();
    let Command::Produce { ref mut ticks, .. } = cmd else {
        unreachable!()
    };
    *ticks = 1;
    cmd
}

pub(super) fn start(root: &str) -> Session {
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
}
fn prepare(root: &str) -> (Session, u32, u32) {
    let mut s = start(root);
    let host = s.sim.next_id_peek();
    s.step(&[
        Command::Destroy {
            id: s.sim.units()[0].id,
        },
        factory(&s, "GAWEAP", 18, 20),
    ]);
    let vehicle = s.sim.next_id_peek();
    s.step(&[order(&s, "MTNK")]);
    assert_eq!(s.sim.units()[0].rolling_out_of(), Some(host));
    (s, host, vehicle)
}

#[test]
fn factory_rollout_draws_and_picks_the_same_exposed_pixels_after_reload() {
    let dir = garage();
    let root = dir.0.to_str().unwrap();
    let (s, host, vehicle) = prepare(root);
    let mut app = new_app(root.into(), MAP.into(), 1);
    let size = (800, 600);
    app.frame_size = size;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.install_session(s);
    point_at(&mut app, host, size);
    app.invalidate_pointer();
    let draw = |app: &App| {
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut pixels, size.0, size.1);
        pixels
    };
    let proof = std::env::var_os("OPENYR_ROLLOUT_PROOF").map(PathBuf::from);
    if let Some(out) = &proof {
        let fixture = out.join("fixture");
        fs::create_dir_all(&fixture).unwrap();
        for entry in fs::read_dir(&dir.0).unwrap() {
            let file = entry.unwrap();
            fs::copy(file.path(), fixture.join(file.file_name())).unwrap();
        }
    }
    let mut counts = Vec::new();
    let mut covered = Vec::new();
    for _ in 0..100 {
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let done = s.sim.units()[0].rolling_out_of().is_none();
        let saved = snapshot::encode(s).unwrap();
        let pixels = draw(&app);
        let mut exposed = 0;
        let mut roof = Vec::new();
        let mut shutter = 0;
        {
            let hits = app.object_hits.borrow();
            for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let pos = ((i % 800) as f64, (i / 800) as f64);
                if p[..3] == [93, 227, 203] {
                    assert_eq!(hits.at(&app, pos), Some(host));
                    roof.push(i);
                }
                if p[..3] == [134, 178, 223] {
                    assert_eq!(hits.at(&app, pos), Some(host));
                    shutter += 1;
                }
                if hits.at(&app, pos) == Some(vehicle) {
                    exposed += 1;
                }
            }
        }
        if counts.is_empty() {
            assert!(roof.len() > 8000);
            covered = roof.clone();
        }
        assert!(roof == covered, "vehicle painted over roof on tick {tick}");
        assert_eq!(shutter > 0, done, "shutter at tick {tick}");
        counts.push(exposed);
        if let Some(out) = &proof {
            println!("tick {tick} arch {}, vehicle {exposed}", roof.len());
            fs::write(
                out.join(format!("tick-{tick}.png")),
                yr_render::png::encode_rgba(size.0, size.1, &pixels),
            )
            .unwrap();
            fs::write(out.join(format!("tick-{tick}.oyrsave")), &saved).unwrap();
        }
        let mut loaded = start(root);
        snapshot::restore(&mut loaded, &saved).unwrap();
        app.install_session(loaded);
        assert!(pixels == draw(&app), "reload at tick {tick}");
        if done {
            break;
        }
        app.session.as_mut().unwrap().step(&[]);
    }
    assert_eq!(
        app.session.as_ref().unwrap().sim.units()[0].rolling_out_of(),
        None
    );
    let full = *counts.last().unwrap();
    assert_eq!(counts[0], 0);
    assert!(full > 100 && counts.iter().any(|&n| n > 0 && n < full));
}

#[test]
fn retail_factory_rollout_keeps_each_vehicle_on_its_ramp() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for country in [Country::America, Country::Russia, Country::Yuri] {
        let start = || super::super::mobile_opening::match_on(root, country, 0);
        let mut s = start();
        let [_, _, refinery, plant, _] = country.side().buildings();
        let vehicle = country.side().force()[2];
        let mcv = s
            .sim
            .units()
            .iter()
            .find(|u| s.deploy(u.id).is_some())
            .unwrap();
        let (cx, cy) = (mcv.x.to_int_floor() as u16, mcv.y.to_int_floor() as u16);
        let grid = s.sim.terrain().unwrap();
        // Keep the MCV off the ramp and the headless pointer off the hull.
        let (x, y) = (cy - 6..=cy + 6)
            .flat_map(|y| (cx - 6..=cx + 6).map(move |x| (x, y)))
            .find(|&(x, y)| {
                !(x..x + 6).contains(&cx)
                    && grid.supports_foundation(x, y, 6, 3)
                    && grid.supports_foundation(x + 1, y + 5, 4, 3)
            })
            .unwrap();
        let host = s.sim.next_id_peek();
        s.step(&[
            factory(&s, plant, x, y),
            Command::PlaceBuilding {
                kind: tag(&s, refinery),
                x: x + 1,
                y: y + 5,
                w: 4,
                h: 3,
                hp: 1000,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Refinery,
            },
        ]);
        let id = s.sim.next_id_peek();
        s.step(&[order(&s, vehicle)]);
        let output =
            std::env::var_os("OPENYR_ROLLOUT_PRIVATE").map(|d| PathBuf::from(d).join(plant));
        if let Some(path) = &output {
            fs::create_dir_all(path).unwrap();
            snapshot::save(&s, &path.join("start.oyrsave")).unwrap();
        }
        // Deployment can remove an earlier unit during this drive.
        fn find(s: &Session, id: u32) -> &yr_sim::Unit {
            s.sim.units().iter().find(|u| u.id == id).unwrap()
        }
        let u = find(&s, id);
        assert_eq!(u.rolling_out_of(), Some(host));
        assert_eq!(u.facing, 64);
        for age in 1..=100 {
            s.step(&[]);
            if age == 5 {
                let saved = snapshot::encode(&s).unwrap();
                let mut loaded = start();
                snapshot::restore(&mut loaded, &saved).unwrap();
                assert!(snapshot::encode(&loaded).unwrap() == saved);
                s = loaded;
            }
            if find(&s, id).rolling_out_of().is_none() {
                break;
            }
        }
        let u = find(&s, id);
        let dx = u.x.to_int_floor() - i32::from(x);
        let dy = u.y.to_int_floor() - i32::from(y);
        assert_eq!(dx, 5);
        assert!((0..=2).contains(&dy));
        assert_eq!(u.rolling_out_of(), None);
        println!(
            "{plant} released {vehicle} to ({dx},{dy}) at tick {}",
            s.sim.tick()
        );
    }
}

#[test]
fn factory_rollout_plays_one_start_across_the_ramp_turn_and_reload() {
    use yr_formats::audio::{encode_wav, Pcm};
    let dir = garage();
    let root = dir.0.to_str().unwrap();
    let rules = dir.0.join("RULESMD.INI");
    let text = fs::read_to_string(&rules)
        .unwrap()
        .replace("[MTNK]", "[MTNK]\nMoveSound=Drive");
    fs::write(rules, text).unwrap();
    fs::write(dir.0.join("SOUNDMD.INI"), "[Drive]\nSounds=motor").unwrap();
    fs::write(
        dir.0.join("motor.wav"),
        encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![800; 128],
        })
        .unwrap(),
    )
    .unwrap();
    let (mut s, _, _) = prepare(root);
    // Load before the first step, during travel and halfway through the turn.
    for (end, expected) in [(7, 1), (22, 0), (40, 0)] {
        let bytes = snapshot::encode(&s).unwrap();
        s = start(root);
        snapshot::restore(&mut s, &bytes).unwrap();
        let mut scene = yr_app::audio::AudioScene::capture(root, MAP, &s, root).unwrap();
        while s.sim.tick() < end {
            s.step(&[]);
            scene.update(&s, &[]);
        }
        scene.finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(
            log.matches("\tEffect\tDrive\tmotor").count(),
            expected,
            "{log}"
        );
    }
    assert_ne!(s.sim.units()[0].facing, 64);
}
