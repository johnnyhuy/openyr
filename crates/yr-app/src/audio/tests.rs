use super::*;
use crate::match_config::{Country, MatchConfig};
use crate::session::StartOptions;
use crate::snapshot;
use std::path::PathBuf;

pub(super) struct CaptureDir(pub(super) PathBuf, bool);
impl CaptureDir {
    pub(super) fn new() -> Self {
        let retained = std::env::var_os("OPENYR_EVA_PROOF").map(PathBuf::from);
        let parent = retained.clone().unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&parent).unwrap();
        for attempt in 0..1000 {
            let path = parent.join(format!("eva-{}-{attempt}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path, retained.is_some()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create audio capture: {e}"),
            }
        }
        panic!("audio capture directory candidates exhausted");
    }
}
impl Drop for CaptureDir {
    fn drop(&mut self) {
        if !self.1 {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn selected_speed_sets_capture_duration_from_saved_match() {
    use crate::match_config::GameSpeed;

    let fixture = CaptureDir::new();
    for (speed, ticks) in [
        (GameSpeed::Slow, 10),
        (GameSpeed::Normal, 15),
        (GameSpeed::Fast, 30),
        (GameSpeed::VeryFast, 60),
    ] {
        let fresh = || crate::session::save_tests::fresh("GI", 200, None);
        let mut original = fresh();
        original.match_config.speed = speed;
        let saved = snapshot::encode(&original).unwrap();
        let mut restored = fresh();
        snapshot::restore(&mut restored, &saved).unwrap();
        assert_eq!(restored.match_config.speed, speed);
        let out = fixture.0.join(speed.label());
        std::fs::create_dir(&out).unwrap();
        let mut capture = AudioScene::capture(
            fixture.0.to_str().unwrap(),
            "",
            &restored,
            out.to_str().unwrap(),
        )
        .unwrap();
        for _ in 0..ticks {
            restored.sim.step(&[]);
            let events = restored.sim.drain_events();
            capture.update(&restored, &events);
        }
        capture.finish().unwrap();
        let wav =
            yr_formats::audio::decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
        assert_eq!((wav.sample_rate, wav.channels), (44_100, 2));
        assert_eq!(wav.samples.len() / 2, 44_100, "{speed:?}");
        println!(
            "{speed:?} captured {} stereo frames for {ticks} ticks after save restore.",
            wav.samples.len() / 2
        );
    }
}

#[test]
fn prepared_match_audio_keeps_map_cues_and_opening_tracks() {
    let fixture = CaptureDir::new();
    let directory = fixture.0.to_str().unwrap();
    let map_path = fixture.0.join("custom.map");
    let map_ini = "[AudioVisual]\nStopSound=MapStop\n";
    let tracks = "[Themes]\n0=First\n1=Second\n[First]\nSound=one\n[Second]\nSound=two\n";
    for (name, body) in [
        ("RULESMD.INI", "[AudioVisual]\nStopSound=BaseStop\n"),
        ("SOUNDMD.INI", "[MapStop]\nSounds=stop\n"),
        ("THEMEMD.INI", tracks),
        ("custom.map", map_ini),
    ] {
        std::fs::write(fixture.0.join(name), body).unwrap();
    }
    for (name, sample) in [("one", 100), ("two", 200), ("stop", 300)] {
        let wav = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![sample; 16],
        })
        .unwrap();
        std::fs::write(fixture.0.join(format!("{name}.WAV")), wav).unwrap();
    }
    let parsed = yr_formats::IniFile::parse(&std::fs::read_to_string(&map_path).unwrap());
    std::fs::remove_file(&map_path).unwrap();

    let old = SoundBank::new(
        AssetFs::open(&fixture.0).unwrap(),
        "custom.map",
        Side::Allied,
    );
    assert_eq!(
        old.rules.value("AudioVisual", "StopSound"),
        Some("BaseStop")
    );
    assert!(PreparedMatchAudio::prepare(directory, &parsed, Side::Allied, &|| true).is_err());
    let mut prepared =
        PreparedMatchAudio::prepare(directory, &parsed, Side::Allied, &|| false).unwrap();
    assert_eq!(
        prepared.bank.rules.value("AudioVisual", "StopSound"),
        Some("MapStop")
    );
    let effect = prepared.bank.cue("MapStop", Bus::Effect).unwrap();
    assert_eq!(effect.playback.pcm.samples, [300; 16]);
    for (theme, (expected, sample)) in [
        (&prepared.first, ("First", 100)),
        (&prepared.upcoming, ("Second", 200)),
    ] {
        let (track, cue) = theme.as_ref().unwrap();
        assert_eq!(track.name, expected);
        assert_eq!(cue.playback.pcm.samples, [sample; 16]);
    }
    println!("Prepared the map-specific stop cue and exact PCM for both opening tracks after removing the map. No device was opened.");
}

// One test for each side, because every tick saves the whole match twice and
// the three together take several minutes.
#[test]
fn retail_eva_uses_the_allied_voice_for_fresh_and_disk_restored_matches() {
    check_retail_eva_side(Country::America, Country::Russia, "Allied");
}

#[test]
fn retail_eva_uses_the_russian_voice_for_fresh_and_disk_restored_matches() {
    check_retail_eva_side(Country::Russia, Country::America, "Russian");
}

#[test]
fn retail_eva_uses_the_yuri_voice_for_fresh_and_disk_restored_matches() {
    check_retail_eva_side(Country::Yuri, Country::America, "Yuri");
}

fn check_retail_eva_side(country: Country, opponent: Country, side: &str) {
    let install = super::retail_directory();
    if !install.is_dir() {
        eprintln!("retail EVA check skipped: game install absent");
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let eva = bank::read_ini(&AssetFs::open(&install).unwrap(), "EVAMD.INI");
    let mut config = MatchConfig::default();
    config.players[0].country = country;
    config.players[1].country = opponent;
    let fresh = crate::session::load_with_config(
        gamedir,
        "EB1.MMX",
        42,
        StartOptions::default(),
        config.clone(),
    )
    .unwrap();
    let save = dir.0.join(format!("{side}.oyrsave"));
    snapshot::save(&fresh, &save).unwrap();
    let bytes = std::fs::read(&save).unwrap();
    let restored = snapshot::load(gamedir, "EB1.MMX", &save).unwrap();
    assert_eq!(snapshot::encode(&restored).unwrap(), bytes);
    for (phase, mut session) in [("fresh", fresh), ("restored", restored)] {
        assert_eq!(session.match_config, config);
        let out = dir.0.join(format!("{side}-{phase}"));
        std::fs::create_dir(&out).unwrap();
        let before = snapshot::encode(&session).unwrap();
        let mut scene =
            AudioScene::capture(gamedir, "EB1.MMX", &session, out.to_str().unwrap()).unwrap();
        assert_eq!(snapshot::encode(&session).unwrap(), before);
        let slot = session
            .buildables
            .iter()
            .position(|b| b.id == country.side().force()[3])
            .unwrap();
        let command = session.produce(slot).unwrap();
        scene.commands(&session, std::slice::from_ref(&command));
        assert_eq!(snapshot::encode(&session).unwrap(), before);
        session.sim.drain_events();
        for tick in 0..12 * config.speed.ticks_per_second() {
            session.step(if tick == 0 {
                std::slice::from_ref(&command)
            } else {
                &[]
            });
            let events = session.sim.drain_events();
            let before = snapshot::encode(&session).unwrap();
            scene.update(&session, &events);
            assert_eq!(snapshot::encode(&session).unwrap(), before);
        }
        scene.finish().unwrap();
        let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        assert!(log.contains("\tEVA_Training\t"), "{side}-{phase}: {log}");
        assert!(log.contains("\tEVA_UnitReady\t"), "{side}-{phase}: {log}");
        for line in log.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            if fields[1] == "Eva" {
                assert_eq!(
                    Some(fields[3]),
                    eva.value(fields[2], side),
                    "{side}-{phase}: {line}"
                );
                println!("{side}-{phase}: {line}");
            }
        }
        let pcm =
            yr_formats::audio::decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
        assert_eq!((pcm.sample_rate, pcm.channels), (CAPTURE_RATE, 2));
        assert_eq!(pcm.samples.len(), CAPTURE_RATE as usize * 12 * 2);
        assert!(pcm.samples.iter().any(|s| *s != 0));
        assert_eq!(std::fs::read(&save).unwrap(), bytes);
        println!(
            "{}: 12-second shared mixer capture, save unchanged",
            out.display()
        );
    }
}

#[test]
fn sound_bank_merges_external_map_rules_after_install_lookup() {
    let dir = CaptureDir::new();
    let map = dir.0.join("scenario.map");
    std::fs::write(&map, b"[E1]\nVoiceSelect=ExternalVoice\n").unwrap();
    let map = map.to_str().unwrap();

    let check = |mounted: bool, map_name: &str, expected| {
        let mut files = vec![(
            "RULESMD.INI".into(),
            b"[E1]\nVoiceSelect=BaseVoice\nVoiceMove=BaseMove\n".to_vec(),
        )];
        if mounted {
            files.push((map.into(), b"[E1]\nVoiceSelect=MountedVoice\n".to_vec()));
        }
        let bank = SoundBank::new(AssetFs::from_files(files), map_name, Side::Allied);
        assert_eq!(bank.rules.value("E1", "VoiceSelect"), Some(expected));
        assert_eq!(bank.rules.value("E1", "VoiceMove"), Some("BaseMove"));
    };

    check(false, map, "ExternalVoice");
    check(true, map, "MountedVoice");
    check(
        false,
        dir.0.join("missing.map").to_str().unwrap(),
        "BaseVoice",
    );
    check(false, "", "BaseVoice");
}

#[test]
fn retail_eva_reports_only_failed_production_payments() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    let mut scene =
        AudioScene::capture(gamedir, "EB1.MMX", &session, dir.0.to_str().unwrap()).unwrap();
    let factory = Factory::Building;
    let (kind, product) = (0..session.buildables.len())
        .find_map(|slot| match session.produce(slot)? {
            Command::Produce {
                factory: f,
                kind,
                product,
                ..
            } if f == factory => Some((kind, product)),
            _ => None,
        })
        .unwrap();
    let order = Command::Produce {
        factory,
        kind,
        product,
        cost: 20,
        ticks: 2,
    };
    let hold = |held| Command::HoldProduce {
        factory,
        kind,
        held,
    };
    session.sim.set_credits(0);
    let start = session.sim.tick();
    for step in 1..=197 {
        let commands = match step {
            1 => vec![order, hold(true)],
            62 => {
                session.sim.set_credits(1);
                vec![hold(false)]
            }
            131 => {
                session.sim.set_credits(20);
                vec![]
            }
            196 => vec![Command::CancelProduce { factory, kind }],
            197 => {
                session.sim.set_credits(1);
                vec![order]
            }
            _ => vec![],
        };
        session.step(&commands);
        let events = session.sim.drain_events();
        scene.update(&session, &events);
        if step == 62 && dir.1 {
            snapshot::save(&session, &dir.0.join("stalled.oyrsave")).unwrap();
        }
        match step {
            1 => assert!(session.sim.production()[0].held),
            62 | 130 => assert_eq!(
                (session.sim.credits(), session.sim.production()[0].paid),
                (1, 0)
            ),
            132 | 195 => {
                assert!(session.sim.production()[0].done());
                assert_eq!(session.sim.credits(), 0);
            }
            _ => {}
        }
    }
    scene.finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let warnings: Vec<u64> = log
        .lines()
        .filter(|line| line.contains("\tEva\tEVA_InsufficientFunds\t"))
        .map(|line| line.split('\t').next().unwrap().parse().unwrap())
        .collect();
    println!(
        "Production payment warnings at ticks {warnings:?}. Capture in {}",
        dir.0.display()
    );
    assert_eq!(warnings, [start + 62, start + 197]);
}

#[test]
fn retail_eva_announces_applied_production_controls() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    for (country, hold_sample, cancel_sample) in [
        (Country::America, "ceva056", "ceva051"),
        (Country::Russia, "csof056", "csof051"),
        (Country::Yuri, "cyur056", "cyur051"),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let mut session = crate::session::load_with_config(
            gamedir,
            "EB1.MMX",
            42,
            StartOptions::default(),
            config,
        )
        .unwrap();
        let out = dir.0.join(hold_sample);
        std::fs::create_dir(&out).unwrap();
        let mut scene =
            AudioScene::capture(gamedir, "EB1.MMX", &session, out.to_str().unwrap()).unwrap();
        let slot = (0..session.buildables.len())
            .find(|&slot| {
                session.buildables[slot].factory == Factory::Vehicle
                    && session.prerequisites_met(slot)
            })
            .unwrap();
        let start = session.sim.tick();
        for step in 1..=90 {
            let clicks: &[bool] = match step {
                1 | 25 => &[false],
                2 | 28 => &[true],
                27 => &[true, true],
                _ => &[],
            };
            let mut commands = Vec::new();
            for &right in clicks {
                commands.push(session.production_click(slot, right, &commands).unwrap());
            }
            session.step(&commands);
            let events = session.sim.drain_events();
            scene.update(&session, &events);
            if step == 2 && dir.1 {
                snapshot::save(&session, &out.join("held.oyrsave")).unwrap();
            }
        }
        scene.finish().unwrap();
        let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        let lines: Vec<_> = log
            .lines()
            .filter(|line| line.contains("\tEva\t"))
            .collect();
        println!("{country:?} queue announcements: {lines:?}");
        assert_eq!(
            lines,
            [
                format!("{}\tEva\tEVA_OnHold\t{hold_sample}", start + 2),
                format!("{}\tEva\tEVA_OnHold\t{hold_sample}", start + 27),
                format!("{}\tEva\tEVA_Canceled\t{cancel_sample}", start + 27),
            ]
        );
    }
}

#[test]
fn retail_base_and_miner_attacks_rearm_independently_after_a_gap_in_hits() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    for (country, base_sample, miner_sample) in [
        (Country::America, "ceva054", "ceva037"),
        (Country::Russia, "csof054", "csof037"),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let mut session = crate::session::load_with_config(
            gamedir,
            "EB1.MMX",
            42,
            StartOptions::default(),
            config,
        )
        .unwrap();
        let out = dir.0.join(base_sample);
        std::fs::create_dir(&out).unwrap();
        let mut audio =
            AudioScene::capture(gamedir, "EB1.MMX", &session, out.to_str().unwrap()).unwrap();
        let start = session.sim.tick();
        let hit = |building_owner| Event::Hit {
            target: 17,
            damage: 1,
            building_owner,
        };
        let miner_hit = |owner| Event::HarvesterDamaged { owner };
        for step in 0..=165 {
            let hits = match step {
                0 => vec![
                    hit(None),
                    hit(Some(yr_sim::OWNER_ENEMY)),
                    hit(Some(yr_sim::OWNER_NEUTRAL)),
                    miner_hit(yr_sim::OWNER_ENEMY),
                    miner_hit(yr_sim::OWNER_NEUTRAL),
                ],
                2 | 40 | 80 => vec![miner_hit(OWNER_PLAYER); 2],
                139 => vec![miner_hit(yr_sim::OWNER_ENEMY)],
                140 => vec![miner_hit(OWNER_PLAYER)],
                1 | 60 | 61 | 121 => vec![hit(Some(OWNER_PLAYER)); 2],
                _ => vec![],
            };
            audio.update(&session, &hits);
            session.step(&[]);
        }
        audio.finish().unwrap();
        let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        let warnings: Vec<_> = log.lines().filter(|l| l.contains("UnderAttack")).collect();
        let base = |step: u64| {
            format!(
                "{}\tEva\tEVA_OurBaseIsUnderAttack\t{base_sample}",
                start + step
            )
        };
        let siren = |step: u64| format!("{}\tEffect\tBaseUnderAttackSiren\tubase", start + step);
        let miner = |step: u64| {
            format!(
                "{}\tEva\tEVA_OreMinerUnderAttack\t{miner_sample}",
                start + step
            )
        };
        assert_eq!(
            warnings,
            [
                siren(1),
                base(1),
                miner(2),
                siren(121),
                base(121),
                miner(140)
            ]
        );
        println!("{country:?} attack warnings: {warnings:?}");
    }
}

#[test]
fn retail_miners_acknowledge_harvest_and_move_orders() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    for (country, opponent, kind, harvest_voice, move_voice) in [
        (
            Country::America,
            Country::Russia,
            "CMIN",
            "ChronoMinerHarvest",
            "ChronoMinerMove",
        ),
        (
            Country::Russia,
            Country::America,
            "HARV",
            "WarMinerHarvest",
            "WarMinerMove",
        ),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        config.players[1].country = opponent;
        let mut session = crate::session::load_with_config(
            gamedir,
            "EB1.MMX",
            42,
            StartOptions::default(),
            config,
        )
        .unwrap();
        let miner = session
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER && session.kinds[usize::from(u.kind)] == kind)
            .unwrap();
        let harvest = Command::Harvest { id: miner.id };
        let (x, y, _) = session
            .sim
            .terrain()
            .unwrap()
            .nearest_resource((miner.x.to_int_floor() as u16, miner.y.to_int_floor() as u16))
            .unwrap();
        let clicked = Command::HarvestAt {
            id: miner.id,
            cell: (x, y),
        };
        let movement = Command::Move {
            id: miner.id,
            x: miner.x,
            y: miner.y,
        };
        let out = dir.0.join(kind);
        std::fs::create_dir(&out).unwrap();
        let mut scene =
            AudioScene::capture(gamedir, "EB1.MMX", &session, out.to_str().unwrap()).unwrap();

        // The last order exercises a ruleset with only a movement response.
        for (index, command) in [harvest, movement, clicked, movement, clicked]
            .into_iter()
            .enumerate()
        {
            if index == 4 {
                scene.bank.rules =
                    yr_formats::IniFile::parse(&format!("[{kind}]\nVoiceMove={move_voice}"));
            }
            scene.commands(&session, &[command]);
            for tick in 0..30 {
                session.step(if tick == 0 {
                    std::slice::from_ref(&command)
                } else {
                    &[]
                });
                let events = session.sim.drain_events();
                scene.update(&session, &events);
            }
        }
        scene.finish().unwrap();
        let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        let responses: Vec<_> = log
            .lines()
            .filter_map(|line| {
                let (_, response) = line.split_once("\tResponse\t")?;
                println!("{kind} {line}");
                Some(response.split_once('\t').unwrap().0)
            })
            .collect();
        assert_eq!(
            responses,
            [
                harvest_voice,
                move_voice,
                harvest_voice,
                move_voice,
                move_voice
            ]
        );
    }
}

#[test]
fn retail_sales_play_one_effect_per_sold_building() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    let mut audio =
        AudioScene::capture(gamedir, "EB1.MMX", &session, dir.0.to_str().unwrap()).unwrap();
    let sales: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter_map(|b| session.sell(b.id))
        .take(2)
        .collect();
    assert_eq!(sales.len(), 2);

    let sale_tick = session.sim.tick() + 1;
    for step in 0..45 {
        // Retry both stale commands after the speech cooldown expires.
        session.step(if step == 0 || step == 20 { &sales } else { &[] });
        let events = session.sim.drain_events();
        let sold = events
            .iter()
            .filter(|e| matches!(e, Event::Sold { .. }))
            .count();
        assert_eq!(sold, if step == 0 { 2 } else { 0 });
        audio.update(&session, &events);
    }
    audio.finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let cues: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tSellBuilding\t") || line.contains("\tEVA_StructureSold\t"))
        .collect();
    println!("{}", cues.join("\n"));
    let effect = format!("{sale_tick}\tEffect\tSellBuilding\tuselbuil");
    let speech = format!("{sale_tick}\tEva\tEVA_StructureSold\tceva058");
    assert_eq!(cues, [&effect, &speech, &effect]);
}

#[test]
fn only_buildings_inherit_the_configured_death_sound() {
    let rules = yr_formats::IniFile::parse(
        "[AudioVisual]\nBuildingDieSound=Crumble\n[Generator]\nDieSound=Zap\n[Silent]\nDieSound=\n",
    );
    let sound = |kind: &str, is_building| {
        Entity {
            kind: kind.into(),
            kind_index: 0,
            owner: OWNER_PLAYER,
            is_building,
            first_occupant_owner: None,
            shield_ticks: 0,
            in_sight: true,
            motion: None,
        }
        .death_sound(&rules)
    };

    assert_eq!(sound("Yard", true), Some("Crumble"));
    assert_eq!(sound("Infantry", false), None);
    assert_eq!(sound("Generator", true), Some("Zap"));
    assert_eq!(sound("Silent", true), Some(""));
}

#[test]
fn retail_credit_ticks_follow_only_the_local_balance() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    session.sim.set_credits(1234);
    let mut scene =
        AudioScene::capture(gamedir, "EB1.MMX", &session, dir.0.to_str().unwrap()).unwrap();
    let start = session.sim.tick();
    for (offset, local) in [1234, 1233, 1250, 1250, 1200, 1300].into_iter().enumerate() {
        session.step(&[]);
        session
            .sim
            .set_credits_of(yr_sim::OWNER_ENEMY, offset as i64);
        session.sim.set_credits(local);
        if offset == 4 {
            scene.bank.rules.merge_from(&yr_formats::IniFile::parse(
                "[AudioVisual]\nCreditTicks=CreditDown,\n",
            ));
        }
        let events = session.sim.drain_events();
        scene.update(&session, &events);
    }
    scene.finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let cues: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tEffect\tCredit"))
        .collect();
    assert_eq!(
        cues,
        [
            format!("{}\tEffect\tCreditDown\tucreddn", start + 2),
            format!("{}\tEffect\tCreditUp\tucredup", start + 3),
            format!("{}\tEffect\tCreditDown\tucreddn", start + 6),
        ]
    );
}

#[test]
fn retail_radar_sounds_follow_local_power_and_skip_restored_state() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    session.sim.set_ai(None);
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "AMRADR")
        .unwrap();
    session.step(&[session.produce(slot).unwrap()]);
    while session.ready_structure().is_none() {
        session.step(&[]);
        assert!(session.sim.tick() < 2000);
    }
    assert_eq!(session.ready_structure(), Some(slot));
    if dir.1 {
        snapshot::save(&session, &dir.0.join("ready.oyrsave")).unwrap();
    }
    let grid = session.sim.terrain().unwrap();
    let spot = (0..grid.height())
        .find_map(|y| {
            (0..grid.width())
                .map(|x| grid.cell_at_local(x, y))
                .find(|&cell| session.can_place(slot, cell))
        })
        .unwrap();
    let capture = |session: &Session| {
        AudioScene::capture(gamedir, "EB1.MMX", session, dir.0.to_str().unwrap()).unwrap()
    };
    let radar_cues = || {
        std::fs::read_to_string(dir.0.join("audio-cues.tsv"))
            .unwrap()
            .lines()
            .filter(|line| {
                ["RadarOn", "RadarOff", "MenuClick"].contains(&line.split('\t').nth(2).unwrap())
            })
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let step = |session: &mut Session, audio: &mut AudioScene, commands: &[Command]| {
        session.step(commands);
        let events = session.sim.drain_events();
        audio.update(session, &events);
    };

    let mut audio = capture(&session);
    let placement = session.place(slot, spot).unwrap();
    step(&mut session, &mut audio, &[placement]);
    let tick = session.sim.tick();
    step(&mut session, &mut audio, &[]);
    audio.finish().unwrap();
    assert_eq!(radar_cues(), [format!("{tick}\tEffect\tRadarOn\turadaron")]);

    let path = dir.0.join("powered.oyrsave");
    snapshot::save(&session, &path).unwrap();
    let mut session = snapshot::load(gamedir, "EB1.MMX", &path).unwrap();
    let mut audio = capture(&session);
    let start = session.sim.tick();
    step(&mut session, &mut audio, &[]);
    let plant = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .unwrap()
        .clone();
    let restore_plant = |x, owner| Command::PlaceBuilding {
        kind: plant.kind,
        x,
        y: plant.cell.1,
        w: plant.size.0,
        h: plant.size.1,
        hp: plant.max_hp,
        armor: plant.armor,
        power: plant.power,
        owner,
        role: plant.role,
    };
    step(
        &mut session,
        &mut audio,
        &[Command::Destroy { id: plant.id }],
    );
    step(
        &mut session,
        &mut audio,
        &[restore_plant(spot.0 + 8, yr_sim::OWNER_ENEMY)],
    );
    audio.bank.rules.merge_from(&yr_formats::IniFile::parse(
        "[AudioVisual]\nRadarOn=MenuClick\n",
    ));
    step(
        &mut session,
        &mut audio,
        &[restore_plant(plant.cell.0, OWNER_PLAYER)],
    );
    step(&mut session, &mut audio, &[]);
    audio.finish().unwrap();
    assert_eq!(
        radar_cues(),
        [
            format!("{}\tEffect\tRadarOff\turadarof", start + 2),
            format!("{}\tEffect\tMenuClick\tumenucl1", start + 4)
        ]
    );
}

#[test]
fn retail_low_power_warning_only_plays_when_the_outage_begins() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    let plant = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .unwrap()
        .id;
    let capture_tick = |session: &mut Session, commands: &[Command]| {
        let mut audio =
            AudioScene::capture(gamedir, "EB1.MMX", session, dir.0.to_str().unwrap()).unwrap();
        session.step(commands);
        let events = session.sim.drain_events();
        audio.update(session, &events);
        audio.finish().unwrap();
        std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap()
    };

    assert!(!session.sim.low_power());
    let log = capture_tick(&mut session, &[Command::Destroy { id: plant }]);
    assert!(session.sim.low_power());
    assert!(
        log.lines()
            .any(|line| line == format!("{}\tEva\tEVA_LowPower\tceva053", session.sim.tick())),
        "{log}"
    );

    let save = dir.0.join("outage.oyrsave");
    snapshot::save(&session, &save).unwrap();
    let mut restored = snapshot::load(gamedir, "EB1.MMX", &save).unwrap();
    assert!(restored.sim.low_power());
    let log = capture_tick(&mut restored, &[]);
    assert!(!log.contains("\tEVA_LowPower\t"), "{log}");
}

#[test]
fn retail_building_damage_uses_the_type_sound_or_the_general_effect() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
    let mut audio =
        AudioScene::capture(gamedir, "EB1.MMX", &session, dir.0.to_str().unwrap()).unwrap();
    let start = session.sim.tick();
    for name in ["GAPOWR", "CAMISC01", "CAARMY01"] {
        let kind = session.kinds.len().try_into().unwrap();
        session.kinds.push(name.to_owned());
        let target = session.sim.next_id_peek();
        session.sim.step(&[Command::PlaceBuilding {
            kind,
            x: 1,
            y: 1,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: yr_sim::Role::Refinery,
        }]);
        // Two crossings and two ordinary hits, including one in the red.
        for (before, after) in [(51, 50), (50, 49), (49, 25), (25, 24)] {
            session.sim.step(&[]);
            audio.update(
                &session,
                &[Event::BuildingDamaged {
                    target,
                    before,
                    after,
                    max_hp: 100,
                }],
            );
        }
    }
    audio.finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let effects: Vec<_> = log
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|fields| fields.get(1) == Some(&"Effect"))
        .collect();
    let ticks: Vec<_> = effects
        .iter()
        .map(|fields| fields[0].parse::<u64>().unwrap() - start)
        .collect();
    assert_eq!(ticks, [2, 4, 8, 8, 10, 10], "{log}");
    for effect in &effects[..2] {
        assert_eq!(effect[2], "BuildingDamaged");
        assert!(effect[3].starts_with("gdamag1"));
    }
    for effect in &effects[2..] {
        assert_eq!(effect[2], "BuildingMetalDamaged");
        assert!(effect[3].starts_with("bmetdam"));
    }
}

#[test]
fn factory_creation_sound_uses_the_registered_unit_class() {
    let rules = yr_formats::IniFile::parse(concat!(
        "[AudioVisual]\nCreateInfantrySound=Foot\nCreateUnitSound=Tracks\nCreateAircraftSound=Air\n",
        "[Quiet]\nCreateSound=\n[Named]\nCreateSound=Custom\n",
    ));
    for (class, expected) in [
        (Some(TechnoKind::Infantry), Some("Foot")),
        (Some(TechnoKind::Vehicle), Some("Tracks")),
        (Some(TechnoKind::Aircraft), Some("Air")),
        (Some(TechnoKind::Building), None),
        (None, None),
    ] {
        assert_eq!(creation_sound(&rules, "Ordinary", class), expected);
        assert_eq!(creation_sound(&rules, "Quiet", class), None);
        assert_eq!(creation_sound(&rules, "Named", class), Some("Custom"));
    }
}

#[test]
fn retail_factory_rollout_plays_the_configured_creation_sound() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let gamedir = install.to_str().unwrap();
    let map = dir.0.join("rollout.map");
    let mut map_bytes = AssetFs::open(&install)
        .unwrap()
        .read_map("EB1.MMX")
        .unwrap()
        .into_owned();
    map_bytes.extend_from_slice(
        concat!(
            "\n[GGI]\nCost=20\nCreateSound=SealCreated\n",
            "[AudioVisual]\nCreateInfantrySound=KirovCreated\nCreateUnitSound=DemoTruckCreated\n",
            "[E1]\nCost=20\n",
            "[MTNK]\nCost=20\nCreateSound=\n",
            "[SREF]\nCost=20\nCreateSound=\nPrerequisite=GAWEAP\n",
        )
        .as_bytes(),
    );
    std::fs::write(&map, map_bytes).unwrap();
    let map = map.to_str().unwrap();
    let options = StartOptions {
        units: Some(2),
        ..Default::default()
    };
    let mut session = crate::session::load_with_options(gamedir, map, 42, options).unwrap();
    let mut audio = AudioScene::capture(gamedir, map, &session, dir.0.to_str().unwrap()).unwrap();
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "GGI")
        .unwrap();
    let order = session.produce(slot).unwrap();
    session.step(&[order]);
    let events = session.sim.drain_events();
    audio.update(&session, &events);
    if dir.1 {
        snapshot::save(&session, &dir.0.join("queued.oyrsave")).unwrap();
    }

    // Stop after the player infantry and both enemy factories roll out.
    // Allied Bombard spends the war factory on SREF, which is silent here.
    let mut rollouts = BTreeMap::new();
    while rollouts.len() < 3 {
        session.step(&[]);
        let events = session.sim.drain_events();
        audio.update(&session, &events);
        for event in events {
            if let Event::Produced { id, kind } = event {
                let owner = session
                    .sim
                    .units()
                    .iter()
                    .find(|u| u.id == id)
                    .unwrap()
                    .owner;
                rollouts.insert(
                    (owner, session.kinds[usize::from(kind)].clone()),
                    session.sim.tick(),
                );
            }
        }
        assert!(session.sim.tick() < 120, "{rollouts:?}");
    }
    audio.finish().unwrap();
    let local = rollouts[&(OWNER_PLAYER, "GGI".into())];
    let enemy = rollouts[&(yr_sim::OWNER_ENEMY, "E1".into())];
    assert!(rollouts.contains_key(&(yr_sim::OWNER_ENEMY, "SREF".into())));
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let creation: Vec<_> = log
        .lines()
        .filter(|line| line.contains("Created\t"))
        .collect();
    assert_eq!(
        creation,
        [
            format!("{local}\tEffect\tSealCreated\tiseasea"),
            format!("{enemy}\tEffect\tKirovCreated\tvkirsea"),
        ]
    );
    let ready: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tEVA_UnitReady\t"))
        .collect();
    assert_eq!(ready, [format!("{local}\tEva\tEVA_UnitReady\tceva062")]);
    println!("Factory rollouts {rollouts:?}, creation cues {creation:?}, local EVA {ready:?}");
}

fn drive_session(kind: &str) -> Session {
    use yr_sim::{terrain::Loco, Fix};
    let mut session = crate::session::save_tests::fresh("Driver", 100, None);
    session.kinds[0] = kind.into();
    session.match_config.speed = crate::match_config::GameSpeed::Normal;
    session.sim.set_calibrated_vehicle_timing(vec![5]);
    session.sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::ZERO,
            y: Fix::ZERO,
            loco: Loco::Track,
            speed: Fix::from_raw(179),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id: 1, facing: 192 },
    ]);
    session
}

fn record_drive(bank: SoundBank, kind: &str, dir: &Path, replies: bool) -> String {
    use yr_sim::Fix;
    let mut session = drive_session(kind);
    let mut scene =
        AudioScene::for_match(bank, &session, Output::Capture(Recorder::new(dir).unwrap()));
    // Run the same drive with and without the command response.
    scene.set_volumes([0, 10, 0]);
    let drive = Command::Move {
        id: 1,
        x: Fix::from_int(20),
        y: Fix::ZERO,
    };
    for step in 1..=25 {
        let cmds = match step {
            1 | 10 | 17 => std::slice::from_ref(&drive),
            15 => &[Command::Stop { id: 1 }],
            _ => &[][..],
        };
        if replies {
            scene.commands(&session, cmds);
        }
        session.sim.step(cmds);
        scene.update(&session, &[]);
    }
    scene.finish().unwrap();
    let cues = std::fs::read_to_string(dir.join("audio-cues.tsv")).unwrap();
    println!("{cues}");
    let starts: Vec<_> = cues
        .lines()
        .filter(|l| l.contains("\tEffect\t"))
        .map(|l| l.split_once('\t').unwrap().0)
        .collect();
    assert_eq!(starts, ["9", "18"]);
    let wav = std::fs::read(dir.join("audio.wav")).unwrap();
    let samples = &wav[44..];
    let split = 7 * (CAPTURE_RATE as usize / 15) * 4;
    assert_eq!(samples[..split].iter().any(|&b| b != 0), replies);
    assert!(samples[split..].iter().any(|&b| b != 0));
    cues
}

#[test]
fn movement_audio_separates_the_order_from_two_actual_departures() {
    use yr_formats::audio::{encode_wav, Pcm};
    let wav = encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1200; 128],
    })
    .unwrap();
    let fs = AssetFs::from_files(vec![
        (
            "RULESMD.INI".into(),
            b"[Truck]\nVoiceMove=Reply\nMoveSound=Start".to_vec(),
        ),
        (
            "SOUNDMD.INI".into(),
            b"[Reply]\nSounds=voice\n[Start]\nSounds=engine".to_vec(),
        ),
        ("voice.wav".into(), wav.clone()),
        ("engine.wav".into(), wav),
    ]);
    let dir = CaptureDir::new();
    let cues = record_drive(SoundBank::new(fs, "", Side::Allied), "Truck", &dir.0, true);
    assert!(cues.contains("1\tResponse\tReply\tvoice\n"));
    assert_eq!(cues.matches("Effect\tStart\tengine").count(), 2);
}

#[test]
fn retail_movement_audio_mixes_the_configured_engine_with_and_without_replies() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let dir = CaptureDir::new();
    let bank = || {
        SoundBank::new(
            AssetFs::open(&install).unwrap(),
            "XMP29U2.MAP",
            Side::Allied,
        )
    };
    let motor = record_drive(bank(), "MTNK", &dir.0, false);
    assert!(!motor.contains("\tResponse\t"));
    let cues = record_drive(bank(), "MTNK", &dir.0, true);
    assert!(cues.contains("1\tResponse\tGenAllVehicleMove\t"));
    assert_eq!(cues.matches("Effect\tGrizzlyTankMoveStart\t").count(), 2);
}

#[test]
fn movement_audio_holds_only_the_sustain_clip_until_contact_is_lost() {
    use yr_formats::audio::{encode_wav, Pcm};
    let tone = |value| {
        encode_wav(&Pcm {
            sample_rate: 1000,
            channels: 1,
            samples: vec![value; 2],
        })
        .unwrap()
    };
    let fs = AssetFs::from_files(vec![
        ("RULESMD.INI".into(), b"[Rotor]\nMoveSound=Flight".to_vec()),
        (
            "SOUNDMD.INI".into(),
            b"[Flight]\nControl=loop random attack decay predelay\nDelay=3 3\nSounds=begin hum end"
                .to_vec(),
        ),
        ("begin.wav".into(), tone(-1000)),
        ("hum.wav".into(), tone(1000)),
        ("end.wav".into(), tone(-1000)),
    ]);
    let mut bank = SoundBank::new(fs, "", Side::Allied);
    let mut motion = Motion {
        position: (yr_sim::Fix::ZERO, yr_sim::Fix::ZERO),
        facing: 192,
        travelling: false,
        resuming: false,
        sound: None,
        pan: Default::default(),
    };
    let mut u = drive_session("Rotor").sim.units()[0].clone();
    u.target = Some((yr_sim::Fix::ONE, yr_sim::Fix::ZERO));
    assert_eq!(motion.observe(&u, true, true, false), None);
    u.x = yr_sim::Fix::from_raw(32);
    assert_eq!(motion.observe(&u, false, true, false), None);
    u.x = yr_sim::Fix::from_raw(64);
    let resume = motion.observe(&u, true, false, false).unwrap();
    assert_eq!(resume, MovementCue::Resume);
    let mut mixer = Mixer::new(1000);
    let cue = bank.movement("Rotor", &mut motion.sound, resume).unwrap();
    assert_eq!(cue.sample, "hum");
    mixer.play(cue.playback);
    for _ in 0..3 {
        assert_eq!(mixer.next_frame(), [0.0; 2]);
    }
    for _ in 0..12 {
        assert!(mixer.next_frame()[0] > 0.0);
    }
    u.x = yr_sim::Fix::from_raw(96);
    assert_eq!(motion.observe(&u, false, true, false), None);
    assert_eq!(mixer.next_frame(), [0.0; 2]);
}

#[test]
fn movement_audio_does_not_restart_after_loading_an_active_route() {
    let mut session = drive_session("Car");
    session.sim.step(&[Command::Move {
        id: 1,
        x: yr_sim::Fix::from_int(6),
        y: yr_sim::Fix::ZERO,
    }]);
    for _ in 0..9 {
        session.sim.step(&[]);
    }
    let bank = SoundBank::new(
        AssetFs::from_files(vec![
            ("RULESMD.INI".into(), b"[Car]\nMoveSound=Start".to_vec()),
            ("SOUNDMD.INI".into(), b"[Start]\nSounds=start".to_vec()),
            (
                "start.wav".into(),
                yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
                    sample_rate: 22050,
                    channels: 1,
                    samples: vec![400; 100],
                })
                .unwrap(),
            ),
        ]),
        "",
        Side::Allied,
    );
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        bank,
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    let before = session.sim.units()[0].x;
    session.sim.step(&[]);
    assert_ne!(session.sim.units()[0].x, before);
    scene.update(&session, &[]);
    scene.finish().unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.0.join("audio-cues.tsv"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}

mod gunfire;
mod history;
mod impacts;
mod phases;
mod responses;
mod sinking;

#[test]
fn group_entry_replies_prefer_capture_only_at_buildings() {
    use yr_formats::audio::{encode_wav, Pcm};
    let wav = encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1200; 128],
    })
    .unwrap();
    let building = Command::EnterBuilding { id: 1, building: 3 };
    let vehicle = Command::Board { id: 1, carrier: 3 };
    let both = "VoiceCapture=Taking\nVoiceEnter=Entering";
    for (order, extra, expected) in [
        (building, both, "Taking"),
        (vehicle, both, "Entering"),
        (building, "VoiceEnter=Entering", "Entering"),
        (vehicle, "VoiceCapture=Taking", "Moving"),
        (building, "", "Moving"),
        (vehicle, "", "Moving"),
    ] {
        let fs = AssetFs::from_files(vec![
            (
                "RULESMD.INI".into(),
                format!("[Scout]\nVoiceMove=Moving\n{extra}").into_bytes(),
            ),
            (
                "SOUNDMD.INI".into(),
                b"[Moving]\nSounds=reply\n[Entering]\nSounds=reply\n[Taking]\nSounds=reply"
                    .to_vec(),
            ),
            ("reply.wav".into(), wav.clone()),
        ]);
        let dir = CaptureDir::new();
        let session = drive_session("Scout");
        let bank = SoundBank::new(fs, "", Side::Allied);
        let mut scene = AudioScene::for_match(
            bank,
            &session,
            Output::Capture(Recorder::new(&dir.0).unwrap()),
        );
        scene.commands(&session, &[order, order]);
        scene.finish().unwrap();
        let cues = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(cues.matches("\tResponse\t").count(), 1);
        assert!(
            cues.contains(&format!("\tResponse\t{expected}\treply\n")),
            "{cues}"
        );
    }
}

#[test]
fn retail_sidebar_credit_cues_resume_with_the_visible_counter() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let root = install.to_str().unwrap();
    let mut s = crate::session::load(root, "EB1.MMX", 42).unwrap();
    s.sim.set_ai(None);
    s.sim.set_credits(10_000);
    s.credit_counter = crate::sidebar::credits::Counter::from_value(9997, 10_000);
    let bytes = crate::snapshot::encode(&s).unwrap();
    let mut restored = crate::session::load(root, "EB1.MMX", 42).unwrap();
    crate::snapshot::restore(&mut restored, &bytes).unwrap();
    let start = restored.sim.tick();
    let dir = CaptureDir::new();
    let mut scene =
        AudioScene::capture(root, "EB1.MMX", &restored, dir.0.to_str().unwrap()).unwrap();
    scene.update(&restored, &[]);
    for value in [9998, 9999, 10_000, 10_000] {
        restored.step(&[]);
        assert_eq!(restored.sim.credits(), 10_000);
        assert_eq!(restored.displayed_credits(), value);
        let events = restored.sim.drain_events();
        scene.update(&restored, &events);
    }
    scene.finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let cues: Vec<_> = log
        .lines()
        .filter(|line| line.contains("\tEffect\tCredit"))
        .collect();
    assert_eq!(
        cues,
        [1, 2, 3].map(|t| format!("{}\tEffect\tCreditUp\tucredup", start + t))
    );
}

#[test]
fn retail_yard_turn_plays_the_visible_engine_then_placement_once() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let root = install.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let mut s = crate::session::load_with_config(
        root,
        map,
        42,
        StartOptions {
            units: Some(0),
            ..Default::default()
        },
        MatchConfig {
            mobile_start: true,
            ..Default::default()
        },
    )
    .unwrap();
    let order = s.sim.units().iter().find_map(|u| s.deploy(u.id)).unwrap();
    let dir = CaptureDir::new();
    let mut scene = AudioScene::capture(root, map, &s, dir.0.to_str().unwrap()).unwrap();
    let mut placements = vec![];
    let reload = CaptureDir::new();
    let mut resumed = None;
    for step in 1..=36 {
        s.step(if step == 8 {
            std::slice::from_ref(&order)
        } else {
            &[]
        });
        let events = s.sim.drain_events();
        for event in &events {
            if let Event::Placed {
                id,
                deployed_from: Some(_),
                ..
            } = event
            {
                let yard = s.sim.buildings().iter().find(|b| b.id == *id).unwrap();
                placements.push((s.sim.tick(), s.sight().building(yard)));
            }
        }
        scene.update(&s, &events);
        if step == 14 {
            assert!(s.sim.units().iter().any(|u| u.deploying()));
            let bytes = snapshot::encode(&s).unwrap();
            snapshot::restore(&mut s, &bytes).unwrap();
            resumed = Some(AudioScene::capture(root, map, &s, reload.0.to_str().unwrap()).unwrap());
        } else if let Some(resumed) = &mut resumed {
            resumed.update(&s, &events);
        }
    }
    assert_eq!(placements, [(27, false), (34, true)]);
    scene.finish().unwrap();
    resumed.unwrap().finish().unwrap();
    let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let after = std::fs::read_to_string(reload.0.join("audio-cues.tsv")).unwrap();
    let starts: Vec<_> = log
        .lines()
        .filter_map(|l| {
            l.split_once("\tEffect\tMCVMoveStart\t")
                .map(|(tick, _)| tick)
        })
        .collect();
    assert_eq!(starts, ["9"], "{log}");
    assert!(!after.contains("MCVMoveStart"), "{after}");
    assert!(after.contains("34\tEffect\tPlaceBuilding\t"), "{after}");
    let cues: Vec<_> = log
        .lines()
        .filter(|l| l.contains("\tEffect\tPlaceBuilding\t"))
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(cues, ["34"]);
}

#[test]
fn retail_tank_crushes_a_soldier_and_plays_infantry_squish() {
    let install = super::retail_directory();
    if !install.is_dir() {
        return;
    }
    use yr_sim::{terrain::Loco, Fix};
    let gamedir = install.to_str().unwrap();
    // The same soldier on the tank's own side still holds the tile.
    for (owner, expected) in [(yr_sim::OWNER_ENEMY, true), (OWNER_PLAYER, false)] {
        let mut session = crate::session::load(gamedir, "EB1.MMX", 42).unwrap();
        session.sim.set_ai(None);
        let victim = session.kinds.iter().position(|k| k == "E1").unwrap() as u16;
        let tank = session.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
        let centre = |c: u16| Fix::from_int(i32::from(c)) + Fix::from_raw(128);
        // Five open tiles in a row, away from everything already placed.
        let grid = session.sim.terrain().unwrap();
        let open = |x: u16, y: u16| {
            grid.passable(Loco::Track, x, y)
                && session.sim.units().iter().all(|u| {
                    u.x.to_int_floor().abs_diff(i32::from(x)) > 8
                        || u.y.to_int_floor().abs_diff(i32::from(y)) > 8
                })
        };
        let (x, y) = (10..120)
            .flat_map(|y| (10..120).map(move |x| (x, y)))
            .find(|&(x, y)| {
                (0..5).all(|d| open(x + d, y))
                    && yr_sim::path::find_path(grid, Loco::Track, (x, y), (x + 4, y))
                        .is_some_and(|p| p == [1, 2, 3, 4].map(|d| (x + d, y)))
            })
            .expect("an open lane");
        let id = session.sim.next_id_peek();
        let mut place = Vec::new();
        for (i, (kind, dx, loco, owner)) in [
            (tank, 0, Loco::Track, OWNER_PLAYER),
            (victim, 2, Loco::Foot, owner),
        ]
        .into_iter()
        .enumerate()
        {
            let id = id + i as u32;
            place.extend([
                Command::Spawn {
                    kind,
                    x: centre(x + dx),
                    y: centre(y),
                    loco,
                    speed: Fix::from_raw(179),
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner { id, owner },
                Command::SetMapUnitFacing { id, facing: 64 },
            ]);
        }
        session.step(&place);
        session.sim.drain_events();
        let dir = CaptureDir::new();
        let mut scene =
            AudioScene::capture(gamedir, "EB1.MMX", &session, dir.0.to_str().unwrap()).unwrap();
        let mut contact = None;
        for step in 0..60 {
            let drive = [Command::Move {
                id,
                x: centre(x + 4),
                y: centre(y),
            }];
            session.step(if step == 0 { &drive } else { &[] });
            let events = session.sim.drain_events();
            if events
                .iter()
                .any(|e| matches!(e, Event::Crushed { by, .. } if *by == id))
            {
                contact = Some(session.sim.tick());
            }
            scene.update(&session, &events);
        }
        scene.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let squish: Vec<_> = log.lines().filter(|l| l.contains("Squish")).collect();
        println!("Lane ({x}, {y}) contact {contact:?}: {squish:?}");
        assert_eq!(contact.is_some(), expected);
        assert_eq!(
            squish,
            contact
                .map(|t| format!("{t}\tEffect\tInfantrySquish\tigensqua"))
                .into_iter()
                .collect::<Vec<_>>()
        );
        let dies = |l: &&str| l.contains("Die");
        assert_eq!(log.lines().filter(dies).count(), 0);
    }
}

#[test]
fn force_shield_cues_play_once_at_exact_ticks_respect_sight_reload_owner_and_missing_files() {
    use yr_formats::audio::{encode_wav, Pcm};
    use yr_sim::OWNER_ENEMY;

    let dir = CaptureDir::new();
    let root = dir.0.to_str().unwrap();
    let rules_text = "\
[BuildingTypes]\n0=GATECH\n1=GAPOWR\n2=GAREFN\n\
[GATECH]\nSuperWeapon=MyShield\n\
[MyShield]\nType=ForceShield\nRechargeTime=.01\nIsPowered=true\n\
StartSound=ShieldOn\nSpecialSound=ShieldOff\n\
[General]\nForceShieldRadius=4\nForceShieldDuration=90\n\
ForceShieldBlackoutDuration=120\nForceShieldPlayFadeSoundTime=75\n";
    let sound_text = "[ShieldOn]\nSounds=son\nVolume=90\n[ShieldOff]\nSounds=soff\nVolume=90\n";
    let eva_text = "\
[EVA_ForceShieldReady]\nAllied=ra\nRussian=rs\nYuri=ry\n\
[EVA_ForceShieldActivated]\nAllied=aa\nRussian=as\nYuri=ay\n";
    std::fs::write(dir.0.join("RULESMD.INI"), rules_text).unwrap();
    std::fs::write(dir.0.join("SOUNDMD.INI"), sound_text).unwrap();
    std::fs::write(dir.0.join("EVAMD.INI"), eva_text).unwrap();
    for (i, stem) in ["son", "soff", "ra", "rs", "ry", "aa", "as", "ay"]
        .into_iter()
        .enumerate()
    {
        let wav = encode_wav(&Pcm {
            sample_rate: 22_050,
            channels: 1,
            samples: vec![(i as i16 + 1) * 500; 16],
        })
        .unwrap();
        std::fs::write(dir.0.join(format!("{stem}.WAV")), wav).unwrap();
    }
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(rules_text),
        &yr_formats::IniFile::default(),
    );
    let make_session = |country: Country, owner: u8| {
        let mut s = crate::session::save_tests::fresh("GI", 200, None);
        s.match_config.players[0].country = country;
        s.kinds = vec!["GATECH".into(), "GAPOWR".into(), "GAREFN".into()];
        s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
        s.sim.configure_force_shield(&s.kinds, &rules);
        s.sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 10,
                y: 10,
                w: 1,
                h: 1,
                hp: 400,
                armor: 0,
                power: -50,
                owner,
                role: yr_sim::Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 1,
                x: 12,
                y: 10,
                w: 1,
                h: 1,
                hp: 400,
                armor: 0,
                power: 200,
                owner,
                role: yr_sim::Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 13,
                y: 10,
                w: 1,
                h: 1,
                hp: 400,
                armor: 0,
                power: 0,
                owner,
                role: yr_sim::Role::Combat,
            },
        ]);
        s.sim.drain_events();
        s
    };

    // Player full lifecycle: ready once, no replay on reload, start + activated
    // on fire tick, fade once at 75 frames left (even with 3 covered buildings).
    let mut s = make_session(Country::America, OWNER_PLAYER);
    let out = dir.0.join("player");
    std::fs::create_dir(&out).unwrap();
    let mut scene = AudioScene::capture(root, "", &s, out.to_str().unwrap()).unwrap();
    let mut ready_tick = None;
    for _ in 0..20 {
        s.step(&[]);
        let events = s.sim.drain_events();
        scene.update(&s, &events);
        if s.sim.force_shield_ready(OWNER_PLAYER) && ready_tick.is_none() {
            ready_tick = Some(s.sim.tick());
        }
    }
    let ready_tick = ready_tick.expect("shield charged");

    // Reloading while already ready must not replay EVA_ForceShieldReady.
    let reload_ready = dir.0.join("reload-ready");
    std::fs::create_dir(&reload_ready).unwrap();
    let mut reloaded_scene =
        AudioScene::capture(root, "", &s, reload_ready.to_str().unwrap()).unwrap();
    let mut s_ready = make_session(Country::America, OWNER_PLAYER);
    let saved_ready = snapshot::encode(&s).unwrap();
    snapshot::restore(&mut s_ready, &saved_ready).unwrap();
    for _ in 0..5 {
        s_ready.step(&[]);
        let ev = s_ready.sim.drain_events();
        reloaded_scene.update(&s_ready, &ev);
    }
    reloaded_scene.finish().unwrap();
    let reload_log = std::fs::read_to_string(reload_ready.join("audio-cues.tsv")).unwrap();
    assert!(
        !reload_log.contains("EVA_ForceShieldReady"),
        "loaded ready match replayed ready line: {reload_log}"
    );

    // Fire and advance past the 75-frame fade point (duration 90 -> fire + 15).
    s.step(&[Command::FireForceShield {
        owner: OWNER_PLAYER,
        x: 12,
        y: 10,
    }]);
    let fire_tick = s.sim.tick();
    let events = s.sim.drain_events();
    scene.update(&s, &events);
    let mut saved_before_fade = None;
    let mut saved_at_fade = None;
    for step in 1..=25 {
        s.step(&[]);
        let events = s.sim.drain_events();
        scene.update(&s, &events);
        if step == 10 {
            saved_before_fade = Some(snapshot::encode(&s).unwrap());
        }
        if step == 15 {
            saved_at_fade = Some(snapshot::encode(&s).unwrap());
        }
    }
    scene.finish().unwrap();
    let lines: Vec<String> = std::fs::read_to_string(out.join("audio-cues.tsv"))
        .unwrap()
        .lines()
        .skip(1)
        .filter(|l| l.contains("Shield") || l.contains("ForceShield"))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        lines,
        [
            format!("{ready_tick}\tEva\tEVA_ForceShieldReady\tra"),
            format!("{fire_tick}\tEffect\tShieldOn\tson"),
            format!("{fire_tick}\tEva\tEVA_ForceShieldActivated\taa"),
            format!("{}\tEffect\tShieldOff\tsoff", fire_tick + 15),
        ],
        "expected each player cue once at its exact tick"
    );

    // Reloading before the fade tick plays fade once at 75 left; reloading at 75 does not.
    for (name, bytes, expect_fade) in [
        ("before-fade", saved_before_fade.unwrap(), true),
        ("at-fade", saved_at_fade.unwrap(), false),
    ] {
        let mut copy = make_session(Country::America, OWNER_PLAYER);
        snapshot::restore(&mut copy, &bytes).unwrap();
        let sub = dir.0.join(name);
        std::fs::create_dir(&sub).unwrap();
        let mut sub_scene = AudioScene::capture(root, "", &copy, sub.to_str().unwrap()).unwrap();
        for _ in 0..10 {
            copy.step(&[]);
            let ev = copy.sim.drain_events();
            sub_scene.update(&copy, &ev);
        }
        sub_scene.finish().unwrap();
        let log = std::fs::read_to_string(sub.join("audio-cues.tsv")).unwrap();
        let count = log.lines().filter(|l| l.contains("ShieldOff")).count();
        assert_eq!(count, usize::from(expect_fade), "{name}: {log}");
    }

    // Another owner's shield is completely silent and never speaks.
    let mut enemy = make_session(Country::America, OWNER_ENEMY);
    let enemy_out = dir.0.join("enemy");
    std::fs::create_dir(&enemy_out).unwrap();
    let mut enemy_scene =
        AudioScene::capture(root, "", &enemy, enemy_out.to_str().unwrap()).unwrap();
    for _ in 0..20 {
        enemy.step(&[]);
        let ev = enemy.sim.drain_events();
        enemy_scene.update(&enemy, &ev);
    }
    assert!(enemy.sim.force_shield_ready(OWNER_ENEMY));
    enemy.step(&[Command::FireForceShield {
        owner: OWNER_ENEMY,
        x: 12,
        y: 10,
    }]);
    let ev = enemy.sim.drain_events();
    enemy_scene.update(&enemy, &ev);
    for _ in 0..25 {
        enemy.step(&[]);
        let ev = enemy.sim.drain_events();
        enemy_scene.update(&enemy, &ev);
    }
    enemy_scene.finish().unwrap();
    let enemy_log = std::fs::read_to_string(enemy_out.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        enemy_log.lines().count(),
        1,
        "another owner's shield must be silent: {enemy_log}"
    );

    // Sight: an enemy shield hidden under shroud stays silent too.
    let mut dark = make_session(Country::America, OWNER_ENEMY);
    dark.sim.enable_exploration(vec![0; dark.kinds.len()]);
    let dark_out = dir.0.join("dark");
    std::fs::create_dir(&dark_out).unwrap();
    let mut dark_scene = AudioScene::capture(root, "", &dark, dark_out.to_str().unwrap()).unwrap();
    for _ in 0..15 {
        dark.step(&[]);
        let ev = dark.sim.drain_events();
        dark_scene.update(&dark, &ev);
    }
    dark.step(&[Command::FireForceShield {
        owner: OWNER_ENEMY,
        x: 12,
        y: 10,
    }]);
    let ev = dark.sim.drain_events();
    dark_scene.update(&dark, &ev);
    for _ in 0..25 {
        dark.step(&[]);
        let ev = dark.sim.drain_events();
        dark_scene.update(&dark, &ev);
    }
    dark_scene.finish().unwrap();
    let dark_log = std::fs::read_to_string(dark_out.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        dark_log.lines().count(),
        1,
        "unseen enemy shield must stay silent: {dark_log}"
    );

    // Positioned start and fade sounds follow the spatial pan callback.
    let mut panned = make_session(Country::America, OWNER_PLAYER);
    let pan_out = dir.0.join("panned");
    std::fs::create_dir(&pan_out).unwrap();
    let mut pan_scene = AudioScene::capture(root, "", &panned, pan_out.to_str().unwrap()).unwrap();
    for _ in 0..15 {
        panned.step(&[]);
        let ev = panned.sim.drain_events();
        pan_scene.update_spatial(&panned, &ev, |_, _| 0.75, |_, _, _| 0.75);
    }
    panned.step(&[Command::FireForceShield {
        owner: OWNER_PLAYER,
        x: 12,
        y: 10,
    }]);
    let ev = panned.sim.drain_events();
    pan_scene.update_spatial(&panned, &ev, |_, _| 0.75, |_, _, _| 0.75);
    for _ in 0..20 {
        panned.step(&[]);
        let ev = panned.sim.drain_events();
        pan_scene.update_spatial(&panned, &ev, |_, _| 0.75, |_, _, _| 0.75);
    }
    pan_scene.finish().unwrap();
    let wav =
        yr_formats::audio::decode_wav(&std::fs::read(pan_out.join("audio.wav")).unwrap()).unwrap();
    let (left_energy, right_energy) = wav
        .samples
        .as_chunks::<2>()
        .0
        .iter()
        .fold((0i64, 0i64), |(l, r), f| {
            (l + i64::from(f[0]).abs(), r + i64::from(f[1]).abs())
        });
    assert!(
        right_energy > left_energy,
        "positive pan shifts Force Shield start and fade energy to the right channel"
    );

    // All three sides resolve their own EVA samples, and missing files stay silent.
    for (side, ready_s, act_s) in [
        (Side::Allied, "ra", "aa"),
        (Side::Soviet, "rs", "as"),
        (Side::Yuri, "ry", "ay"),
    ] {
        let mut bank = SoundBank::new(AssetFs::open(&dir.0).unwrap(), "", side);
        assert_eq!(
            bank.cue("EVA_ForceShieldReady", Bus::Eva).unwrap().sample,
            ready_s
        );
        assert_eq!(
            bank.cue("EVA_ForceShieldActivated", Bus::Eva)
                .unwrap()
                .sample,
            act_s
        );
    }
    let missing = CaptureDir::new();
    std::fs::write(missing.0.join("RULESMD.INI"), rules_text).unwrap();
    let mut missing_s = make_session(Country::America, OWNER_PLAYER);
    let mut missing_scene = AudioScene::capture(
        missing.0.to_str().unwrap(),
        "",
        &missing_s,
        missing.0.to_str().unwrap(),
    )
    .unwrap();
    for _ in 0..15 {
        missing_s.step(&[]);
        let ev = missing_s.sim.drain_events();
        missing_scene.update(&missing_s, &ev);
    }
    missing_s.step(&[Command::FireForceShield {
        owner: OWNER_PLAYER,
        x: 12,
        y: 10,
    }]);
    let ev = missing_s.sim.drain_events();
    missing_scene.update(&missing_s, &ev);
    for _ in 0..25 {
        missing_s.step(&[]);
        let ev = missing_s.sim.drain_events();
        missing_scene.update(&missing_s, &ev);
    }
    missing_scene.finish().unwrap();
    let missing_log = std::fs::read_to_string(missing.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(missing_log.lines().count(), 1);
}

#[test]
fn retail_force_shield_presentation_matches_every_installed_table_entry() {
    let install = super::retail_directory();
    if !install.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = AssetFs::open(&install).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let art_ini = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);

    // Invoke animation and its artwork.
    assert_eq!(
        rules.globals.force_shield_invoke_anim.as_deref(),
        Some("FORCSHLD")
    );
    let anim_sec = art_ini
        .section("FORCSHLD")
        .expect("[FORCSHLD] in ARTMD.INI");
    assert_eq!(anim_sec.get("Rate"), Some("450"));
    assert_eq!(anim_sec.get_bool("Translucent"), Some(true));
    assert_eq!(anim_sec.get("Translucency"), Some("25"));
    let mut sprites =
        yr_render::sprites::SpriteBank::open(install.to_str().unwrap(), "EB1.MMX").unwrap();
    assert_eq!(sprites.force_shield_invoke_anim(), Some("FORCSHLD"));
    assert!(sprites.effect_alive("FORCSHLD", 0));
    assert!(sprites.effect_alive("FORCSHLD", 43));
    assert!(!sprites.effect_alive("FORCSHLD", 44));
    let frame0 = sprites.get_effect("FORCSHLD", 0).unwrap();
    assert_eq!((frame0.w, frame0.h), (140, 136));
    assert!(frame0.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 191));

    // Building tint: ForceShieldColor=6 into [ColorAdd].
    assert_eq!(rules.globals.force_shield_color, Some(6));
    assert_eq!(rules.force_shield_color_add(), Some([0, 0, 24]));
    assert_eq!(yr_render::color_add_rgb([0, 0, 24]), [0, 0, 197]);

    // Start and fade sounds and fade lead time.
    let audio_rules = yr_rules::force_shield_audio(&rules_ini, &["GATECH".into()]);
    assert_eq!(
        audio_rules.start_sound.as_deref(),
        Some("ForceShieldStarting")
    );
    assert_eq!(audio_rules.fade_sound.as_deref(), Some("ForceShieldFading"));
    assert_eq!(audio_rules.fade_time, Some(75));
    let mut bank = SoundBank::new(AssetFs::open(&install).unwrap(), "", Side::Allied);
    let start = bank.cue("ForceShieldStarting", Bus::Effect).unwrap();
    assert_eq!(start.sample, "sforceon");
    assert!(!start.playback.pcm.samples.is_empty());
    let fade = bank.cue("ForceShieldFading", Bus::Effect).unwrap();
    assert_eq!(fade.sample, "sforceof");
    assert!(!fade.playback.pcm.samples.is_empty());

    // Announcer lines across all three sides.
    for (side, ready_sample, act_sample) in [
        (Side::Allied, "ceva132", "ceva133"),
        (Side::Soviet, "csof132", "csof133"),
        (Side::Yuri, "cyur132", "cyur133"),
    ] {
        let mut side_bank = SoundBank::new(AssetFs::open(&install).unwrap(), "", side);
        let ready = side_bank.cue("EVA_ForceShieldReady", Bus::Eva).unwrap();
        assert_eq!(ready.sample, ready_sample);
        assert!(!ready.playback.pcm.samples.is_empty());
        let activated = side_bank.cue("EVA_ForceShieldActivated", Bus::Eva).unwrap();
        assert_eq!(activated.sample, act_sample);
        assert!(!activated.playback.pcm.samples.is_empty());
    }

    // Aiming and refused cursors in MOUSE.SHA.
    let cursors = crate::cursor::Art::load(&fs);
    for (kind, first) in [
        (crate::cursor::Kind::ForceShield, 450),
        (crate::cursor::Kind::NoForceShield, 460),
    ] {
        assert_eq!(kind.frames(), (first, 10));
        assert_eq!(kind.hotspot(), (27, 21));
        for tick in 0..10 {
            assert!(cursors.has_visible_frame(
                (140, 110),
                (70.0, 55.0),
                kind,
                tick,
                GameSpeed::Normal
            ));
        }
    }
}

#[test]
fn refused_build_limit_order_does_not_play_accepted_sound() {
    use yr_formats::audio::{encode_wav, Pcm};
    let wav = encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1200; 128],
    })
    .unwrap();
    let make_fs = || {
        AssetFs::from_files(vec![
            (
                "EVAMD.INI".into(),
                b"[DialogList]\n0=EVA_Training\n[EVA_Training]\nAllied=train\n".to_vec(),
            ),
            ("train.wav".into(), wav.clone()),
        ])
    };
    let mut session = crate::session::save_tests::fresh("Hero", 200, None);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
    session.sim.set_credits(10_000);
    session.sim.step(&[yr_sim::Command::PlaceBuilding {
        kind: 99,
        x: 4,
        y: 4,
        w: 3,
        h: 2,
        hp: 500,
        armor: 0,
        power: 500,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Barracks,
    }]);
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\nBuildLimit=1\n"),
        &Default::default(),
    );
    session.sim.configure_build_limits(&session.kinds, &rules);
    let order = session.produce(0).expect("first order allowed");

    // Accepted first order plays EVA_Training; duplicate in same tick only plays once.
    let dir1 = CaptureDir::new();
    let bank1 = SoundBank::new(make_fs(), "", Side::Allied);
    let mut scene1 = AudioScene::for_match(
        bank1,
        &session,
        Output::Capture(Recorder::new(&dir1.0).unwrap()),
    );
    scene1.commands(&session, &[order, order]);
    scene1.finish().unwrap();
    let cues1 = std::fs::read_to_string(dir1.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        cues1.matches("\tEva\tEVA_Training\t").count(),
        1,
        "only the accepted order plays EVA_Training: {cues1}"
    );

    // Step until the hero stands; a new Produce command plays nothing.
    session.step(&[order]);
    for _ in 0..12 {
        session.step(&[]);
    }
    assert!(session.produce(0).is_none());
    let dir2 = CaptureDir::new();
    let bank2 = SoundBank::new(make_fs(), "", Side::Allied);
    let mut scene2 = AudioScene::for_match(
        bank2,
        &session,
        Output::Capture(Recorder::new(&dir2.0).unwrap()),
    );
    scene2.commands(&session, &[order]);
    scene2.finish().unwrap();
    let cues2 = std::fs::read_to_string(dir2.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        cues2.matches("\tEva\tEVA_Training\t").count(),
        0,
        "refused order at build limit must not play EVA_Training: {cues2}"
    );
}

#[test]
fn an_order_after_a_sale_in_the_same_tick_is_accepted_and_spoken() {
    use yr_formats::audio::{encode_wav, Pcm};
    use yr_sim::{Command, Role};
    let wav = encode_wav(&Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![1200; 128],
    })
    .unwrap();
    let mut session = crate::session::save_tests::fresh("Hero", 200, None);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
    session.sim.set_credits(10_000);
    let site = |kind, x, role| Command::PlaceBuilding {
        kind,
        x,
        y: 4,
        w: 3,
        h: 2,
        hp: 500,
        armor: 0,
        power: 500,
        owner: OWNER_PLAYER,
        role,
    };
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\nBuildLimit=1\n"),
        &Default::default(),
    );
    session.sim.configure_build_limits(&session.kinds, &rules);
    session.sim.step(&[site(99, 4, Role::Barracks)]);
    let order = session.produce(0).expect("nothing is owned yet");
    // The count goes by kind, so a structure can stand in for the unit.
    session.sim.step(&[site(0, 8, Role::Combat)]);
    let standing = session.sim.buildings().last().unwrap().id;
    let sale = Command::Sell {
        id: standing,
        cost: 100,
        percent: yr_rules::Decimal::HALF,
    };
    assert_eq!(session.production_click(0, false, &[]), None);
    assert_eq!(session.production_click(0, false, &[sale]), Some(order));
    assert_eq!(session.production_click(0, false, &[sale, order]), None);

    for (commands, spoken) in [
        (vec![order], 0),
        (vec![order, sale], 0),
        (vec![sale, order], 1),
    ] {
        let directory = CaptureDir::new();
        let files = AssetFs::from_files(vec![
            (
                "EVAMD.INI".into(),
                b"[DialogList]\n0=EVA_Training\n[EVA_Training]\nAllied=train\n".to_vec(),
            ),
            ("train.wav".into(), wav.clone()),
        ]);
        let mut scene = AudioScene::for_match(
            SoundBank::new(files, "", Side::Allied),
            &session,
            Output::Capture(Recorder::new(&directory.0).unwrap()),
        );
        scene.commands(&session, &commands);
        scene.finish().unwrap();
        let cues = std::fs::read_to_string(directory.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(cues.matches("EVA_Training").count(), spoken, "{commands:?}");
        let mut sim = session.sim.clone();
        sim.step(&commands);
        assert_eq!(sim.production().len(), spoken, "{commands:?}");
    }
}

#[test]
fn psychic_reveal_and_iron_curtain_play_the_authored_reports_once() {
    use yr_formats::{
        audio::{encode_wav, Pcm},
        IniFile,
    };
    use yr_sim::{Power, Role};
    let dir = CaptureDir::new();
    let ini = "[BuildingTypes]\n0=Scout\n1=Tower\n\
         [Scout]\nSuperWeapon=Survey\n\
         [Tower]\nSuperWeapon=Cover\n\
         [Survey]\nType=PsychicReveal\nRechargeTime=.003\n\
         [Cover]\nType=IronCurtain\nRechargeTime=.003\nRange=1.4\nShowTimer=yes\n\
         [CombatDamage]\nIronCurtainDuration=3\nPsychicRevealRadius=2\n\
         [AudioVisual]\nPsychicRevealActivateSound=Look\n\
         [General]\nIronCurtainInvokeAnim=Dome\nWeaponNullifyAnim=Spark";
    let art = IniFile::parse("[Dome]\nReport=Strike\n[Spark]\nReport=Bounce");
    let rules = yr_rules::Rules::load(&IniFile::parse(ini), &art);
    std::fs::write(dir.0.join("RULESMD.INI"), ini).unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[Look]\nSounds=survey\n[Strike]\nSounds=cover\n[Bounce]\nSounds=deflect",
    )
    .unwrap();
    std::fs::write(
        dir.0.join("EVAMD.INI"),
        "[EVA_IronCurtainDetected]\nAllied=alert",
    )
    .unwrap();
    for stem in ["survey", "cover", "deflect", "alert"] {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![500; 16],
        })
        .unwrap();
        std::fs::write(dir.0.join(format!("{stem}.WAV")), wav).unwrap();
    }
    let mut s = crate::session::save_tests::fresh("GI", 200, None);
    s.match_config.players[0].country = Country::America;
    s.kinds = vec!["Scout".into(), "Tower".into()];
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 20, 20));
    s.sim.enable_exploration(vec![0; 2]);
    s.sim.configure_powers(&s.kinds, &rules, true);
    s.particle_sources = crate::effects::particles::Sources::load(
        &AssetFs::from_files(vec![]),
        &rules,
        &IniFile::parse(ini),
        &art,
        &s.kinds,
        &|| false,
    )
    .unwrap();
    let out = dir.0.join("powers");
    std::fs::create_dir(&out).unwrap();
    let mut scene =
        AudioScene::capture(dir.0.to_str().unwrap(), "", &s, out.to_str().unwrap()).unwrap();
    let place = |kind, x| Command::PlaceBuilding {
        kind,
        x,
        y: 3,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    };
    let id = s.sim.next_id_peek();
    s.step(&[place(0, 3), place(1, 5)]);
    scene.update(&s, &[]);
    scene.update(&s, &[]);
    s.step(&[]);
    scene.update(&s, &[]);
    let fire = |power| Command::FirePower {
        owner: OWNER_PLAYER,
        power,
        x: 3,
        y: 3,
    };
    s.step(&[fire(Power::Reveal), fire(Power::Curtain)]);
    scene.update(&s, &[]);
    scene.update(&s, &[]);
    let point = yr_sim::Fix::from_int(3);
    scene.update(
        &s,
        &[Event::Impact {
            target: id,
            x: point,
            y: point,
            origin: None,
            flight_from: None,
        }],
    );
    scene.finish().unwrap();
    let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    for name in ["Look", "Strike", "Bounce", "EVA_IronCurtainDetected"] {
        assert_eq!(cues.matches(name).count(), 1, "{cues}");
    }
}

#[test]
fn each_crate_plays_the_sound_of_its_prize_where_the_player_sees_it() {
    use yr_formats::{
        audio::{encode_wav, Pcm},
        IniFile,
    };
    use yr_rules::Powerup;
    let dir = CaptureDir::new();
    let prizes = [
        (Powerup::Armor, "AudioVisual", "CrateArmourSound"),
        (Powerup::Firepower, "AudioVisual", "CrateFireSound"),
        (Powerup::HealBase, "CrateRules", "HealCrateSound"),
        (Powerup::Money, "AudioVisual", "CrateMoneySound"),
        (Powerup::Reveal, "AudioVisual", "CrateRevealSound"),
        (Powerup::Speed, "AudioVisual", "CrateSpeedSound"),
        (Powerup::Veteran, "AudioVisual", "CratePromoteSound"),
        (Powerup::Unit, "AudioVisual", "CrateUnitSound"),
    ];
    let mut ini = String::from("[VehicleTypes]\n0=Tank\n[Powerups]\nCloak=1,V,yes\n");
    let mut sounds = String::new();
    for (powerup, section, key) in prizes {
        let name = powerup.name();
        ini += &format!("{name}=1,<none>,yes\n");
        sounds += &format!("[Get{name}]\nSounds={name}\n");
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![500; 16],
        });
        std::fs::write(dir.0.join(format!("{name}.WAV")), wav.unwrap()).unwrap();
        ini += &format!("[{section}]\n{key}=Get{name}\n[Powerups]\n");
    }
    let rules = yr_rules::Rules::load(&IniFile::parse(&ini), &IniFile::default());
    std::fs::write(dir.0.join("RULESMD.INI"), &ini).unwrap();
    std::fs::write(dir.0.join("SOUNDMD.INI"), sounds).unwrap();
    let mut s = crate::session::save_tests::fresh("GI", 200, None);
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 30, 30));
    s.sim.enable_exploration(vec![3]);
    s.particle_sources.crates = rules.crates;
    let id = s.sim.next_id_peek();
    let at = |v| yr_sim::Fix::from_int(v);
    s.step(&[
        Command::Spawn {
            kind: 0,
            x: at(5),
            y: at(5),
            loco: yr_sim::terrain::Loco::Track,
            speed: yr_sim::Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    let opened = |powerup, x| Event::CrateOpened {
        powerup,
        owner: yr_sim::OWNER_ENEMY,
        x: at(x),
        y: at(5),
    };
    let out = dir.0.join("crates");
    std::fs::create_dir(&out).unwrap();
    let mut scene =
        AudioScene::capture(dir.0.to_str().unwrap(), "", &s, out.to_str().unwrap()).unwrap();
    for (powerup, ..) in prizes {
        s.step(&[]);
        // Far off nobody of the player hears it.
        scene.update(&s, &[opened(powerup, 6), opened(powerup, 25)]);
    }
    s.step(&[]);
    scene.update(&s, &[opened(Powerup::Cloak, 6)]);
    scene.finish().unwrap();
    let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    for (powerup, ..) in prizes {
        let cue = format!("\tGet{}\t", powerup.name());
        assert_eq!(cues.matches(&cue).count(), 1, "{cue} in {cues}");
    }
}

#[test]
fn satellite_activation_and_deactivation_sounds_follow_owner_uplink() {
    use yr_formats::{
        audio::{encode_wav, Pcm},
        IniFile,
    };
    use yr_sim::Role;
    let dir = CaptureDir::new();
    let ini = "[BuildingTypes]\n0=Plant\n1=Uplink\n\
         [Plant]\nSight=2\n\
         [Uplink]\nSpySat=yes\nPowered=true\nSight=2\n\
         [AudioVisual]\nSpySatActivationSound=SatOn\nSpySatDeactivationSound=SatOff";
    let rules = yr_rules::Rules::load(&IniFile::parse(ini), &IniFile::default());
    std::fs::write(dir.0.join("RULESMD.INI"), ini).unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[SatOn]\nSounds=uplinkon\n[SatOff]\nSounds=uplinkoff",
    )
    .unwrap();
    for stem in ["uplinkon", "uplinkoff"] {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![500; 16],
        })
        .unwrap();
        std::fs::write(dir.0.join(format!("{stem}.WAV")), wav).unwrap();
    }
    let mut s = crate::session::save_tests::fresh("GI", 200, None);
    s.kinds = vec!["Plant".into(), "Uplink".into()];
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
    s.sim.enable_exploration(vec![2, 2]);
    s.sim.configure_vision(&s.kinds, &rules);
    let out = dir.0.join("sat");
    std::fs::create_dir(&out).unwrap();
    let mut scene =
        AudioScene::capture(dir.0.to_str().unwrap(), "", &s, out.to_str().unwrap()).unwrap();
    let place = |kind, x, power, owner| Command::PlaceBuilding {
        kind,
        x,
        y: 3,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    };
    // Enemy satellite makes no sound for the player.
    s.step(&[place(1, 12, 0, yr_sim::OWNER_ENEMY)]);
    scene.update(&s, &[]);
    s.step(&[Command::Destroy { id: 1 }]);
    scene.update(&s, &[]);
    // First player satellite plays activation cue; second and low power play nothing.
    s.step(&[
        place(0, 1, 10, OWNER_PLAYER),
        place(1, 3, -10, OWNER_PLAYER),
    ]);
    scene.update(&s, &[]);
    s.step(&[place(1, 5, -10, OWNER_PLAYER)]);
    scene.update(&s, &[]);
    s.step(&[Command::Destroy { id: 2 }]);
    scene.update(&s, &[]);
    // Reloading while satellite is already online does not replay activation cue.
    let reload_out = dir.0.join("sat-reload");
    std::fs::create_dir(&reload_out).unwrap();
    let mut reloaded = AudioScene::capture(
        dir.0.to_str().unwrap(),
        "",
        &s,
        reload_out.to_str().unwrap(),
    )
    .unwrap();
    s.step(&[]);
    reloaded.update(&s, &[]);
    reloaded.finish().unwrap();
    let reload_cues = std::fs::read_to_string(reload_out.join("audio-cues.tsv")).unwrap();
    assert!(!reload_cues.contains("SatOn"), "{reload_cues}");
    assert!(!reload_cues.contains("SatOff"), "{reload_cues}");
    // Losing one of two satellites stays silent; losing the last plays deactivation.
    s.step(&[Command::Destroy { id: 3 }]);
    scene.update(&s, &[]);
    s.step(&[Command::Destroy { id: 4 }]);
    scene.update(&s, &[]);
    scene.finish().unwrap();
    let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(cues.matches("\tSatOn\t").count(), 1, "{cues}");
    assert_eq!(cues.matches("\tSatOff\t").count(), 1, "{cues}");
}

#[test]
fn robot_tank_power_audio_cues_and_deactivated_select_voice_respect_sight() {
    use yr_formats::{
        audio::{encode_wav, Pcm},
        IniFile,
    };
    use yr_sim::{terrain::Loco, Fix, Role};

    let dir = CaptureDir::new();
    let ini = "[BuildingTypes]\n0=Plant\n1=Ctrl\n\
         [VehicleTypes]\n0=ROBO\n\
         [Plant]\nPower=200\nSight=4\n\
         [Ctrl]\nPowered=true\nTogglePower=yes\nPowersUnit=ROBO\nPower=-100\nSight=4\n\
         [ROBO]\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
         PoweredUnit=yes\nSight=4\n\
         ActivateSound=RoboOn\nDeactivateSound=RoboOff\n\
         VoiceSelect=RoboSel\nVoiceSelectDeactivated=RoboSelOff\nVoiceMove=RoboMove";
    let rules = yr_rules::Rules::load(&IniFile::parse(ini), &IniFile::default());
    std::fs::write(dir.0.join("RULESMD.INI"), ini).unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[RoboOn]\nSounds=ron\n[RoboOff]\nSounds=roff\n\
         [RoboSel]\nSounds=rsel\n[RoboSelOff]\nSounds=rseloff\n[RoboMove]\nSounds=rmove",
    )
    .unwrap();
    for stem in ["ron", "roff", "rsel", "rseloff", "rmove"] {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![500; 16],
        })
        .unwrap();
        std::fs::write(dir.0.join(format!("{stem}.WAV")), wav).unwrap();
    }
    let mut s = crate::session::save_tests::fresh("ROBO", 600, None);
    s.kinds = vec!["Plant".into(), "Ctrl".into(), "ROBO".into()];
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 24, 24));
    s.sim.enable_exploration(vec![4, 4, 4]);
    s.sim.configure_powered(&s.kinds, &rules);
    s.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 1,
            y: 1,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: 200,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 4,
            y: 1,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: -100,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(3) + Fix::from_raw(128),
            y: Fix::from_int(5) + Fix::from_raw(128),
            loco: Loco::Hover,
            speed: Fix::from_raw(256),
            hp: 180,
            armor: 4,
            weapon: None,
        },
        // Hidden enemy ROBO in shroud must stay silent when power changes.
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(20) + Fix::from_raw(128),
            y: Fix::from_int(20) + Fix::from_raw(128),
            loco: Loco::Hover,
            speed: Fix::from_raw(256),
            hp: 180,
            armor: 4,
            weapon: None,
        },
    ]);
    let enemy_robo = s.sim.units()[1].id;
    let player_robo = s.sim.units()[0].id;
    s.step(&[
        Command::AssignOwner {
            id: player_robo,
            owner: OWNER_PLAYER,
        },
        Command::AssignOwner {
            id: enemy_robo,
            owner: yr_sim::OWNER_ENEMY,
        },
    ]);
    let _ = s.sim.drain_events();

    let out = dir.0.join("robo-audio");
    std::fs::create_dir(&out).unwrap();
    let mut scene =
        AudioScene::capture(dir.0.to_str().unwrap(), "", &s, out.to_str().unwrap()).unwrap();

    // Selecting online ROBO plays VoiceSelect.
    scene.select(&s, [player_robo]);
    // A building that needs more power than there is stops the centre.
    let drain = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 1,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: -9000,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    let evs = s.sim.drain_events();
    scene.update(&s, &evs);
    assert!(s.sim.is_deactivated(player_robo));
    // Selecting deactivated ROBO plays VoiceSelectDeactivated; move order is silent.
    scene.select(&s, [player_robo]);
    scene.commands(
        &s,
        &[Command::Move {
            id: player_robo,
            x: Fix::from_int(6),
            y: Fix::from_int(6),
        }],
    );
    // Without it the centre works again.
    s.step(&[Command::Destroy { id: drain }]);
    let evs = s.sim.drain_events();
    scene.update(&s, &evs);
    assert!(!s.sim.is_deactivated(player_robo));
    // One that the player cannot see starts without a sound.
    let site = |kind, x, power| Command::PlaceBuilding {
        kind,
        x,
        y: 16,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner: yr_sim::OWNER_ENEMY,
        role: Role::Combat,
    };
    assert!(s.sim.is_deactivated(enemy_robo));
    s.step(&[site(0, 16, 200), site(1, 20, -100)]);
    let evs = s.sim.drain_events();
    assert!(evs.iter().any(
        |e| matches!(e, yr_sim::Event::UnitPowerChanged { id, active: true, .. } if *id == enemy_robo)
    ));
    scene.update(&s, &evs);
    scene.finish().unwrap();

    let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(cues.matches("\tRoboSel\t").count(), 1, "{cues}");
    assert_eq!(cues.matches("\tRoboSelOff\t").count(), 1, "{cues}");
    assert_eq!(cues.matches("\tRoboOff\t").count(), 1, "{cues}");
    assert_eq!(cues.matches("\tRoboOn\t").count(), 1, "{cues}");
    assert_eq!(cues.matches("\tRoboMove\t").count(), 0, "{cues}");
}
