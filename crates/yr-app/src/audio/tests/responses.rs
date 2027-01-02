use super::*;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};

fn constant(level: i16) -> Vec<u8> {
    encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![level; 4410],
    })
    .unwrap()
}

#[test]
fn entry_replies_overlap_and_follow_the_effects_slider() {
    for order in [
        Command::EnterBuilding { id: 1, building: 3 },
        Command::Board { id: 1, carrier: 3 },
    ] {
        let fs = AssetFs::from_files(vec![
            (
                "RULESMD.INI".into(),
                b"[Scout]\nVoiceSelect=Ready\nVoiceMove=Going".to_vec(),
            ),
            (
                "SOUNDMD.INI".into(),
                b"[Ready]\nSounds=pick\n[Going]\nSounds=move".to_vec(),
            ),
            (
                "EVAMD.INI".into(),
                b"[EVA_StructureGarrisoned]\nAllied=inside".to_vec(),
            ),
            ("pick.wav".into(), constant(1000)),
            ("move.wav".into(), constant(2000)),
            ("inside.wav".into(), constant(4000)),
        ]);
        let mut session = drive_session("Scout");
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.select(&session, [1]);
        for tick in 0..5 {
            if tick == 1 {
                scene.commands(&session, &[order, order]);
            }
            if tick == 2 {
                scene.event(session.sim.tick(), "EVA_StructureGarrisoned", Bus::Eva, 0);
            }
            scene.set_volumes(if tick < 3 { [0, 10, 0] } else { [0, 0, 10] });
            session.sim.step(&[]);
            scene.update(&session, &[]);
        }
        scene.finish().unwrap();
        let wav = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
        let levels: Vec<_> = wav
            .samples
            .as_chunks::<{ 2 * CAPTURE_RATE as usize / 15 }>()
            .0
            .iter()
            .map(|tick| tick[100])
            .collect();
        // The first reply lasts three ticks. The second starts one tick later.
        // At tick four only the announcement should reach the speakers.
        for (&level, expected) in levels.iter().zip([800, 2400, 2400, 3200, 3200]) {
            assert!(
                level.abs_diff(expected) <= 1,
                "{order:?} produced {levels:?}"
            );
        }
        assert_eq!(levels.len(), 5);
    }
}

#[test]
fn one_movement_sound_follows_the_vehicle_after_its_delay() {
    for control in ["predelay", "predelay loop"] {
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), b"[Scout]\nMoveSound=Motor".to_vec()),
            (
                "SOUNDMD.INI".into(),
                format!("[Motor]\nSounds=engine\nControl={control}\nDelay=80 80").into_bytes(),
            ),
            ("engine.wav".into(), constant(2000)),
        ]);
        let mut session = drive_session("Scout");
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.set_volumes([0, 10, 0]);
        let drive = Command::Move {
            id: 1,
            x: yr_sim::Fix::from_int(20),
            y: yr_sim::Fix::ZERO,
        };
        for step in 1..=11 {
            session.sim.step(if step == 1 {
                std::slice::from_ref(&drive)
            } else {
                &[]
            });
            scene.update_with_pan(&session, &[], |id, _| {
                assert_eq!(id, 1);
                match step {
                    9 => -0.5,
                    10 => 0.0,
                    _ => 0.75,
                }
            });
        }
        scene.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(
            log.lines().skip(1).collect::<Vec<_>>(),
            ["9\tEffect\tMotor\tengine"]
        );
        let wav = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
        let ticks = wav
            .samples
            .as_chunks::<{ 2 * CAPTURE_RATE as usize / 15 }>()
            .0;
        // The session begins at tick one. Its eighth step starts the delay.
        let first = 7 * (CAPTURE_RATE as usize / 15) + CAPTURE_RATE as usize * 80 / 1000;
        assert!(wav.samples[..2 * first].iter().all(|&v| v == 0));
        for (pair, expected) in [
            (&wav.samples[2 * first..][..2], [1000, 500]),
            (&ticks[9][..2], [1000, 1000]),
            (&ticks[10][..2], [250, 1000]),
        ] {
            for (&level, target) in pair.iter().zip(expected) {
                assert!(level.abs_diff(target) <= 1, "{control} {pair:?}");
            }
        }
    }
}

#[test]
fn retail_entry_and_exit_sound_inventory_decodes_every_variant() {
    let install = super::super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let fs = AssetFs::open(&install).unwrap();
    let sounds = bank::read_ini(&fs, "SOUNDMD.INI");
    let eva = bank::read_ini(&fs, "EVAMD.INI");
    let mut bank = SoundBank::new(fs, "", Side::Allied);
    let rules = &bank.rules;
    let mut events = std::collections::BTreeSet::new();
    for (_, kind) in &rules.section("InfantryTypes").unwrap().entries {
        events.extend(rules.value(kind, "VoiceSelect"));
        events.extend(rules.value(kind, "VoiceCapture"));
        events.extend(
            rules
                .value(kind, "VoiceEnter")
                .or_else(|| rules.value(kind, "VoiceMove")),
        );
    }
    let mut carriers = 0;
    for (_, kind) in &rules.section("VehicleTypes").unwrap().entries {
        if let Some(enter) = rules.value(kind, "EnterTransportSound") {
            carriers += 1;
            events.insert(enter);
            events.extend(rules.value(kind, "MoveSound"));
            events.insert(rules.value(kind, "LeaveTransportSound").unwrap());
        }
    }
    assert_eq!(carriers, 9);
    let mut announcements = std::collections::BTreeSet::from([
        "EVA_StructureGarrisoned",
        "EVA_StructureAbandoned",
        "EVA_Repairing",
        "EVA_BuildingCaptured",
    ]);
    let mut overrides = std::collections::BTreeMap::new();
    for (_, kind) in &rules.section("BuildingTypes").unwrap().entries {
        announcements.extend(rules.value(kind, "CaptureEvaEvent"));
        if let Some(event) = rules.value(kind, "DamageSound") {
            *overrides.entry(event).or_insert(0) += 1;
            events.insert(event);
        }
    }
    assert_eq!(
        overrides,
        std::collections::BTreeMap::from([("BuildingMetalDamaged", 30), ("Dummy", 4)])
    );
    for key in [
        "GenericClick",
        "BuildingRepairedSound",
        "BuildingDamageSound",
        "BuildingGarrisonedSound",
        "BunkerWallsUpSound",
        "BunkerWallsDownSound",
        "EnterGrinderSound",
        "LeaveGrinderSound",
        "EnterBioReactorSound",
        "LeaveBioReactorSound",
        "UpgradeVeteranSound",
        "UpgradeEliteSound",
    ] {
        events.insert(rules.value("AudioVisual", key).unwrap());
    }
    events.remove("");
    // The silent placeholder has a volume setting and no sample list.
    assert_eq!(sounds.value("Dummy", "Volume"), Some("0"));
    events.remove("Dummy");
    let mut samples = std::collections::BTreeSet::new();
    for event in &events {
        let clips = sounds
            .value(event, "Sounds")
            .unwrap_or_else(|| panic!("missing {event}"));
        samples.extend(
            clips
                .split_ascii_whitespace()
                .map(|name| name.trim_start_matches('$')),
        );
    }
    for key in &announcements {
        for side in ["Allied", "Russian", "Yuri"] {
            samples.insert(eva.value(key, side).unwrap());
        }
    }
    eprintln!(
        "{} events, {} announcements, {} unique samples",
        events.len(),
        announcements.len() * 3,
        samples.len()
    );
    let missing: Vec<_> = samples
        .into_iter()
        .filter(|name| bank.sample(name).is_none())
        .collect();
    assert!(missing.is_empty(), "{missing:?}");

    for (event, expected) in [
        ("EnterTransport", &[21609, 21829, 22050, 22270, 22491][..]),
        ("ExitTransport", &[21829, 22050, 22270][..]),
        ("IFVTransform", &[22050][..]),
    ] {
        let rates: std::collections::BTreeSet<_> = (0..64)
            .map(|_| bank.cue(event, Bus::Effect).unwrap().playback.playback_rate)
            .collect();
        assert_eq!(rates.into_iter().collect::<Vec<_>>(), expected, "{event}");
    }
}

#[test]
fn steering_starts_the_engine_before_travel_and_keeps_its_delay_after_stop() {
    let id = 1;
    let x = yr_sim::Fix::from_int(20);
    let y = yr_sim::Fix::ZERO;
    check_delayed_engine(Command::Move { id, x, y }, 5);
    // Restore the second trip during steering, before Stop.
    check_delayed_engine(Command::AttackMove { id, x, y }, 2);
}

fn check_delayed_engine(order: Command, restore_at: u32) {
    let assets = || {
        AssetFs::from_files(vec![
            (
                "RULESMD.INI".into(),
                b"[Scout]\nMoveSound=Motor\nVoiceMove=Drive\nVoiceAttack=Drive".to_vec(),
            ),
            (
                "SOUNDMD.INI".into(),
                b"[Drive]\nSounds=voice\n[Motor]\nSounds=engine\nControl=predelay\nDelay=350 350"
                    .to_vec(),
            ),
            ("engine.wav".into(), constant(2000)),
            ("voice.wav".into(), constant(1000)),
        ])
    };
    let mut session = drive_session("Scout");
    session.sim.set_field_timing(vec![5]);
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        SoundBank::new(assets(), "", Side::Allied),
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    scene.set_volumes([0, 10, 0]);
    let mut restored = None;
    let reload = CaptureDir::new();
    for n in 1..=36 {
        let command = match n {
            1 => Some(order),
            4 => Some(Command::Stop { id: 1 }),
            _ => None,
        };
        scene.commands(&session, command.as_slice());
        session.sim.step(command.as_slice());
        assert_eq!(session.sim.units()[0].x, yr_sim::Fix::ZERO);
        scene.update(&session, &[]);
        if n == restore_at {
            restored = Some(AudioScene::for_match(
                SoundBank::new(assets(), "", Side::Allied),
                &session,
                Output::Capture(Recorder::new(&reload.0).unwrap()),
            ));
        } else if let Some(restored) = &mut restored {
            restored.update(&session, &[]);
        }
    }
    scene.finish().unwrap();
    restored.unwrap().finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        ["1\tResponse\tDrive\tvoice", "2\tEffect\tMotor\tengine"]
    );
    let after = std::fs::read_to_string(reload.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(after.lines().count(), 1, "{after}");
    let wav = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
    let frame = |ms: usize| wav.samples[2 * (CAPTURE_RATE as usize * ms / 1000)];
    assert!(frame(1) > 0);
    assert_eq!(frame(349), 0);
    assert!(frame(350) > 0);
    assert_eq!(frame(551), 0);
}

#[test]
fn steering_through_a_redirect_keeps_one_trip_until_stop() {
    use yr_sim::Fix;
    let mut session = drive_session("Scout");
    session.sim.set_field_timing(vec![5]);
    let mut motion = Motion {
        position: (Fix::ZERO, Fix::ZERO),
        facing: 192,
        travelling: false,
        resuming: false,
        sound: None,
        pan: Default::default(),
    };
    let drive = |x| Command::Move {
        id: 1,
        x: Fix::from_int(x),
        y: Fix::ZERO,
    };
    for step in 1..=69 {
        let command = match step {
            // A facing change without a route does not start a trip.
            1 => Some(Command::SetMapUnitFacing { id: 1, facing: 64 }),
            2 => Some(drive(-20)),
            8 | 68 => Some(drive(20)),
            67 => Some(Command::Stop { id: 1 }),
            _ => None,
        };
        session.sim.step(command.as_slice());
        let u = &session.sim.units()[0];
        let cue = motion.observe(u, true, true, false);
        assert_eq!(
            cue,
            matches!(step, 2 | 68).then_some(MovementCue::Depart),
            "step {step}"
        );
        if step == 65 {
            assert_eq!(u.facing, 64);
            assert!(u.x > Fix::ZERO);
        }
    }
}

#[test]
fn crush_cues_use_the_soldier_or_the_vehicle_crusher_at_contact() {
    use yr_sim::Fix;
    let rules = "[InfantryTypes]\n0=Rifle\n1=Plain\n2=Quiet\n\
        [VehicleTypes]\n0=Tank\n1=Truck\n[Tank]\nCrusher=yes\nOmniCrusher=yes\nCrushSound=TankCrush\n\
        [Rifle]\nCrushSound=Squish\nDieSound=Groan\n\
        [Plain]\nDieSound=Groan\n\
        [Quiet]\nCrushSound=\nDieSound=Groan\n[Truck]\nDieSound=Groan\n";
    let kinds = ["Tank", "Rifle", "Plain", "Quiet", "Truck"].map(String::from);
    let table = yr_rules::Rules::load(&yr_formats::IniFile::parse(rules), &Default::default());
    // Only the contact cue has a position on the stage.
    for (kind, seen, cue, pan) in [
        (1, true, Some("Squish\tsquish"), -0.5),
        (2, true, Some("Groan\tgroan"), 0.0),
        (3, true, None, 0.0),
        (1, false, None, 0.0),
        (4, true, Some("TankCrush\tcrunch"), -0.5),
        (4, false, None, 0.0),
    ] {
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), rules.as_bytes().to_vec()),
            (
                "SOUNDMD.INI".into(),
                b"[Squish]\nSounds=squish\n[Groan]\nSounds=groan\n[TankCrush]\nSounds=crunch"
                    .to_vec(),
            ),
            ("squish.wav".into(), constant(8000)),
            ("groan.wav".into(), constant(8000)),
            ("crunch.wav".into(), constant(8000)),
        ]);
        let mut session = drive_session("Tank");
        session.kinds = kinds.to_vec();
        session.sim.set_field_timing(vec![5, 0, 0, 0, 0]);
        session.sim.configure_crushing(&session.kinds, &table);
        session.sim.configure_omni_crushing(&session.kinds, &table);
        session
            .sim
            .set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 4));
        session.sim.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(2),
                y: Fix::ZERO,
                loco: if kind == 4 {
                    yr_sim::terrain::Loco::Track
                } else {
                    yr_sim::terrain::Loco::Foot
                },
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_ENEMY,
            },
        ]);
        session.sim.drain_events();
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        let mut contact = None;
        for step in 0..120 {
            let drive = [Command::Move {
                id: 1,
                x: Fix::from_int(6),
                y: Fix::ZERO,
            }];
            session.sim.step(if step == 0 { &drive } else { &[] });
            let events = session.sim.drain_events();
            if events.iter().any(|e| matches!(e, Event::Crushed { .. })) {
                contact = Some(session.sim.tick());
                scene.entities.get_mut(&2).unwrap().in_sight = seen;
            }
            scene.update_spatial(
                &session,
                &events,
                |_, _| 0.0,
                |id, x, y| {
                    // The victim is gone, so only the event places the cue.
                    assert_eq!((id, x, y), (2, Fix::from_int(2), Fix::ZERO));
                    -0.5
                },
            );
        }
        let contact = contact.unwrap();
        scene.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let effects: Vec<_> = log.lines().filter(|l| l.contains("\tEffect\t")).collect();
        let expected: Vec<_> = cue
            .map(|cue| format!("{contact}\tEffect\t{cue}"))
            .into_iter()
            .collect();
        assert_eq!(effects, expected, "kind {kind}, seen {seen}");
        if kind == 4 && seen {
            println!(
                "vehicle contact at tick {contact}: one spatial TankCrush cue from the crusher"
            );
        }
        let wav = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
        let peak = |side: usize| {
            wav.samples[side..]
                .iter()
                .step_by(2)
                .max()
                .copied()
                .unwrap()
        };
        assert_eq!(peak(0) > peak(1), pan < 0.0, "kind {kind}");
        assert_eq!(peak(0) > 0, cue.is_some(), "kind {kind}");
    }
}

#[test]
fn promotion_cues_play_once_for_each_rank_gain_and_stay_quiet_on_reload() {
    use yr_sim::{terrain::Loco, Fix, Rank, TerrainGrid, OWNER_ENEMY};
    let rule_text = "[General]\nVeteranRatio=1\nVeteranCap=2\n\
        [AudioVisual]\nUpgradeVeteranSound=RankOne\nUpgradeEliteSound=RankTwo\n\
        [VehicleTypes]\n0=Scout\n[Scout]\nCrusher=yes\nCost=100\n\
        [InfantryTypes]\n0=Rifle\n1=Prize\n[Rifle]\nCost=150\n[Prize]\nCost=300\n";
    let rules = yr_rules::Rules::load(&yr_formats::IniFile::parse(rule_text), &Default::default());
    let bank = || {
        SoundBank::new(
            AssetFs::from_files(vec![
                ("RULESMD.INI".into(), rule_text.as_bytes().to_vec()),
                (
                    "SOUNDMD.INI".into(),
                    b"[RankOne]\nSounds=marker-one\n[RankTwo]\nSounds=marker-two".to_vec(),
                ),
                ("marker-one.wav".into(), constant(1200)),
                ("marker-two.wav".into(), constant(2400)),
            ]),
            "",
            Side::Allied,
        )
    };
    let open = |session: &Session, dir: &CaptureDir| {
        AudioScene::for_match(
            bank(),
            session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        )
    };
    let make_session = || {
        let mut s = drive_session("Scout");
        s.kinds = ["Scout", "Rifle", "Prize"].map(String::from).to_vec();
        s.sim.set_field_timing(vec![5, 0, 0]);
        s.sim.set_terrain(TerrainGrid::new(0, 0, 8, 4));
        s.sim.configure_crushing(&s.kinds, &rules);
        s.sim.configure_veterancy(&s.kinds, &rules);
        s
    };
    for (owner, targets) in [
        (OWNER_PLAYER, &[1u16, 1][..]),
        (OWNER_PLAYER, &[2u16][..]),
        (OWNER_ENEMY, &[1u16, 1][..]),
    ] {
        let other = if owner == OWNER_PLAYER {
            OWNER_ENEMY
        } else {
            OWNER_PLAYER
        };
        let mut session = make_session();
        let mut placements = vec![Command::AssignOwner { id: 1, owner }];
        for (i, &kind) in targets.iter().enumerate() {
            let id = i as u32 + 2;
            placements.extend([
                Command::Spawn {
                    kind,
                    x: Fix::from_int(2 * (i as i32 + 1)),
                    y: Fix::ZERO,
                    loco: Loco::Foot,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner { id, owner: other },
            ]);
        }
        session.sim.step(&placements);
        session.sim.drain_events();
        let dir = CaptureDir::new();
        let mut scene = open(&session, &dir);
        let mut rank = Rank::Rookie;
        let mut want = Vec::new();
        let mut reload = None;
        for tick in 0..100 {
            let order = [Command::Move {
                id: 1,
                x: Fix::from_int(6),
                y: Fix::ZERO,
            }];
            session.step(if tick == 0 { &order } else { &[] });
            let next = session.sim.rank(&session.sim.units()[0]);
            let events = session.sim.drain_events();
            let hash = session.sim.state_hash();
            if next > rank && owner == OWNER_PLAYER {
                let cue = match next {
                    Rank::Veteran => "RankOne\tmarker-one",
                    Rank::Elite => "RankTwo\tmarker-two",
                    Rank::Rookie => unreachable!(),
                };
                want.push(format!("{}\tEffect\t{cue}", session.sim.tick()));
                reload = Some(crate::snapshot::encode(&session).unwrap());
            }
            rank = next;
            scene.update(&session, &events);
            assert_eq!(session.sim.state_hash(), hash);
        }
        assert_eq!(rank, Rank::Elite, "the fixture must promote both owners");
        scene.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let cues: Vec<_> = log
            .lines()
            .filter(|line| line.contains("\tEffect\t"))
            .collect();
        println!("owner {owner}, targets {targets:?}: {cues:?}");
        assert_eq!(cues, want);
        let mixed = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
        assert_eq!(
            mixed.samples.iter().any(|&sample| sample != 0),
            !want.is_empty()
        );

        if let Some(bytes) = reload {
            let mut session = make_session();
            crate::snapshot::restore(&mut session, &bytes).unwrap();
            let dir = CaptureDir::new();
            let mut scene = open(&session, &dir);
            for _ in 0..4 {
                session.step(&[]);
                let events = session.sim.drain_events();
                scene.update(&session, &events);
            }
            scene.finish().unwrap();
            let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
            assert!(!log.contains("\tEffect\tRank"), "reload {log}");
            let mixed = decode_wav(&std::fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
            assert!(mixed.samples.iter().all(|&sample| sample == 0));
            println!("reload at elite rank: no promotion cue and silent captured PCM");
        }
    }
}

#[test]
fn a_flattened_fence_plays_its_own_sound_where_it_stood() {
    use yr_sim::Fix;
    let rules = "[BuildingTypes]\n0=Fence\n1=Hedge\n[VehicleTypes]\n0=Tank\n[Tank]\nCrusher=yes\n\
        [Fence]\nWall=yes\nCrushable=yes\nStrength=100\nCrushSound=Crunch\nDieSound=Bang\n\
        [Hedge]\nWall=yes\nCrushable=yes\nStrength=100\nDieSound=Bang\n";
    let table = yr_rules::Rules::load(&yr_formats::IniFile::parse(rules), &Default::default());
    for (kind, seen, cue) in [(1, true, 1), (1, false, 0), (2, true, 0)] {
        let fs = AssetFs::from_files(vec![
            ("RULESMD.INI".into(), rules.as_bytes().to_vec()),
            (
                "SOUNDMD.INI".into(),
                b"[Crunch]\nSounds=crunch\n[Bang]\nSounds=bang".to_vec(),
            ),
            ("crunch.wav".into(), constant(8000)),
            ("bang.wav".into(), constant(8000)),
        ]);
        let mut session = drive_session("Tank");
        session.kinds = ["Tank", "Fence", "Hedge"].map(String::from).to_vec();
        session.sim.set_field_timing(vec![5, 0, 0]);
        session
            .sim
            .set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 4));
        session.sim.configure_walls(&session.kinds, &table);
        session.sim.place_map_wall(2, 0, kind, 0);
        if !seen {
            session.sim.enable_exploration(vec![0; 3]);
            session.sim.step(&[Command::AssignOwner {
                id: 1,
                owner: yr_sim::OWNER_ENEMY,
            }]);
        }
        session.sim.drain_events();
        let dir = CaptureDir::new();
        let mut scene = AudioScene::for_match(
            SoundBank::new(fs, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        let mut flat = 0;
        for step in 0..120 {
            let drive = [Command::Move {
                id: 1,
                x: Fix::from_int(6),
                y: Fix::ZERO,
            }];
            session.sim.step(if step == 0 { &drive } else { &[] });
            let events = session.sim.drain_events();
            flat += (events.iter())
                .filter(|e| matches!(e, Event::WallFlattened { .. }))
                .count();
            scene.update_spatial(
                &session,
                &events,
                |_, _| 0.0,
                |by, x, y| {
                    let half = Fix::from_raw(128);
                    assert_eq!((by, x, y), (1, Fix::from_int(2) + half, half));
                    -0.5
                },
            );
        }
        scene.finish().unwrap();
        assert_eq!(flat, 1);
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(log.matches("Crunch\tcrunch").count(), cue, "{log}");
        assert!(!log.contains("Bang"), "{log}");
    }
}
