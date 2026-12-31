//! Retail audio resolution and event routing. No device is opened by tests.

use std::path::PathBuf;
use yr_app::audio::mixer::{Bus, EffectPriority, Mixer};
use yr_app::audio::{AudioScene, SoundBank};
use yr_assets::AssetFs;
use yr_sim::{Command, Event, OWNER_PLAYER};

/// Retail install from the configured directory, or the local home copy.
/// An explicit path must never turn a missing install into a pass.
fn retail() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let dir = PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}

#[test]
fn retail_theme_eva_voices_and_weapon_reports_decode() {
    let Some(dir) = retail() else { return };
    let mut bank = SoundBank::new(
        AssetFs::open(&dir).unwrap(),
        "EB1.MMX",
        yr_app::match_config::Side::Allied,
    );
    let button = bank
        .rules
        .value("AudioVisual", "GUIMainButtonSound")
        .unwrap()
        .to_owned();
    assert_eq!(button, "MenuClick");
    for vehicle in ["AMCV", "SMCV", "PCV"] {
        assert_eq!(
            bank.rules.value(vehicle, "DeploySound"),
            Some("PlaceBuilding")
        );
    }
    assert_eq!(
        bank.rules.value("SMIN", "DeploySound"),
        Some("SlaveMinerDeploy")
    );
    let miner_deploy = bank.cue("SlaveMinerDeploy", Bus::Effect).unwrap();
    assert_eq!(miner_deploy.sample, "vsladepa");
    assert_eq!(miner_deploy.playback.pcm.sample_rate, 22050);
    assert!(miner_deploy.playback.pcm.samples.iter().any(|&s| s != 0));
    assert_eq!(
        bank.rules.value("YAREFN", "DeploySound"),
        Some("SlaveMinerUndeploy")
    );
    let miner_pack = bank.cue("SlaveMinerUndeploy", Bus::Effect).unwrap();
    assert_eq!(miner_pack.sample, "vslade2a");
    assert_eq!(miner_pack.playback.pcm.sample_rate, 22050);
    assert!(miner_pack.playback.pcm.samples.iter().any(|&s| s != 0));
    let click = bank.cue(&button, Bus::Effect).unwrap();
    assert_eq!(click.sample, "umenucl1");
    assert_eq!(click.playback.gain, 0.6);
    let theme = bank.theme().expect("normal theme");
    assert_eq!(theme.sample, "BrainFre");
    assert_eq!(theme.playback.pcm.channels, 2);
    for (event, bus) in [
        ("GISelect", Bus::Response),
        ("GIMove", Bus::Response),
        ("GIAttackCommand", Bus::Response),
        ("GrizzlyTankAttack", Bus::Effect),
        ("RhinoTankAttack", Bus::Effect),
        ("EVA_UnitReady", Bus::Eva),
        ("EVA_Training", Bus::Eva),
        ("EVA_LowPower", Bus::Eva),
        ("EVA_Repairing", Bus::Eva),
        ("EVA_StructureSold", Bus::Eva),
        ("EVA_UnitLost", Bus::Eva),
        ("EVA_YouAreVictorious", Bus::Eva),
        ("EVA_YouHaveLost", Bus::Eva),
    ] {
        let cue = bank
            .cue(event, bus)
            .unwrap_or_else(|| panic!("missing {event}"));
        assert_eq!(cue.playback.pcm.sample_rate, 22050);
        assert!(cue.playback.pcm.samples.iter().any(|&s| s != 0), "{event}");
        println!(
            "{event} -> {} ({} samples)",
            cue.sample,
            cue.playback.pcm.samples.len()
        );
    }
    for (event, expected) in [("GrizzlyTankAttack", 5), ("RhinoTankAttack", 3)] {
        let cue = bank.cue(event, Bus::Effect).unwrap();
        assert_eq!(cue.playback.effect_limit.unwrap().max_voices, expected);
    }
    assert!(bank.sample("openyr_missing_sample").is_none());
}

#[test]
fn retail_tank_reports_randomise_samples_and_vary_pitch_within_the_declared_range() {
    let Some(dir) = retail() else { return };
    let mut bank = SoundBank::new(
        AssetFs::open(&dir).unwrap(),
        "EB1.MMX",
        yr_app::match_config::Side::Allied,
    );
    for name in ["GrizzlyTankAttack", "RhinoTankAttack"] {
        let mut rates = std::collections::BTreeSet::new();
        let mut samples = Vec::new();
        for _ in 0..32 {
            let cue = bank.cue(name, Bus::Effect).unwrap();
            samples.push(cue.sample);
            let sound = cue.playback;
            assert_eq!(sound.pcm.sample_rate, 22050);
            assert!((19845..=24255).contains(&sound.playback_rate));
            rates.insert(sound.playback_rate);
        }
        assert!(rates.len() > 1);
        assert!(samples.windows(2).any(|pair| pair[0] == pair[1]));
        let expected = if name == "GrizzlyTankAttack" { 3 } else { 4 };
        assert_eq!(
            samples
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            expected
        );
        println!("{name} playback rates in Hz: {rates:?}");
    }
    for (name, bus) in [("GIAttack", Bus::Effect), ("EVA_Training", Bus::Eva)] {
        let sound = bank.cue(name, bus).unwrap().playback;
        assert_eq!(sound.playback_rate, sound.pcm.sample_rate);
    }
    let theme = bank.theme().unwrap().playback;
    assert_eq!(theme.playback_rate, theme.pcm.sample_rate);
}

#[test]
fn saturated_retail_mix_keeps_the_power_plant_and_sniper_effects() {
    let Some(dir) = retail() else { return };
    let mut bank = SoundBank::new(
        AssetFs::open(&dir).unwrap(),
        "EB1.MMX",
        yr_app::match_config::Side::Allied,
    );
    let mut mix = Mixer::new(44100);
    let mut expected = Mixer::new(44100);
    let mut play = |name, priority, keep| {
        let sound = bank.cue(name, Bus::Effect).unwrap().playback;
        assert_eq!(sound.effect_priority, priority, "{name}");
        if keep {
            expected.play(sound.clone());
        }
        mix.play(sound);
    };
    play("PowerPlantDie", EffectPriority::High, true);
    play("GIDie", EffectPriority::Low, false);
    for event in [
        "GIAttack",
        "GrizzlyTankAttack",
        "TeslaTroopAttack",
        "PlaceBuilding",
        "PillboxAttack",
        "TeslaCoilAttack",
    ] {
        for _ in 0..5 {
            play(event, EffectPriority::Normal, true);
        }
    }
    play("SniperAttack", EffectPriority::Critical, true);
    play("GIDie", EffectPriority::Low, false);

    let mut has_signal = false;
    for _ in 0..44100 {
        let frame = mix.next_frame();
        assert_eq!(frame, expected.next_frame());
        has_signal |= frame != [0.0; 2];
    }
    assert!(has_signal);
}

#[test]
fn retail_default_volume_applies_to_events_without_their_own() {
    let Some(dir) = retail() else { return };
    let mut bank = SoundBank::new(
        AssetFs::open(&dir).unwrap(),
        "EB1.MMX",
        yr_app::match_config::Side::Allied,
    );
    // The retail file documents `Volume=` as a percentage in 0..100 and
    // sets `[Defaults] Volume=80` for every event without its own value.
    assert_eq!(
        bank.cue("GrizzlyTankAttack", Bus::Effect)
            .unwrap()
            .playback
            .gain,
        0.8
    );
    assert_eq!(
        bank.cue("RhinoTankAttack", Bus::Effect)
            .unwrap()
            .playback
            .gain,
        0.75
    );
    assert_eq!(
        bank.cue("GISelect", Bus::Response).unwrap().playback.gain,
        0.85
    );
    assert_eq!(
        bank.cue("GIAttack", Bus::Effect).unwrap().playback.gain,
        0.65
    );
    println!("retail volumes: GrizzlyTankAttack 0.8, RhinoTankAttack 0.75, GISelect 0.85");
}

#[test]
fn routing_records_selection_orders_combat_production_and_result_without_changing_sim() {
    let Some(dir) = retail() else { return };
    let gamedir = dir.to_str().unwrap();
    let out = std::env::temp_dir().join(format!("openyr-audio-test-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let options = yr_app::session::StartOptions {
        units: Some(8),
        ..Default::default()
    };
    let mut session = yr_app::session::load_with_options(gamedir, "EB1.MMX", 42, options).unwrap();
    let mut audio =
        AudioScene::capture(gamedir, "EB1.MMX", &session, out.to_str().unwrap()).unwrap();
    let mut infantry = session
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && session.kinds[usize::from(u.kind)] == "E1")
        .map(|u| u.id);
    let gi = infantry.next().unwrap();
    let other_gi = infantry.next().unwrap();
    let before = session.sim.state_hash();
    audio.select(&session, [gi]);
    audio.commands(
        &session,
        &[Command::Move {
            id: gi,
            x: yr_sim::Fix::ZERO,
            y: yr_sim::Fix::ZERO,
        }],
    );
    let mut buildings = session
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER);
    let first = buildings.next().unwrap();
    let second = buildings.next().unwrap();
    let shot_tick = session.sim.tick();
    audio.update(
        &session,
        &[
            Event::Fired {
                follow_up: false,
                elite: false,
                secondary: false,
                mode: None,
                shooter: gi,
                target: gi,
            },
            Event::Fired {
                follow_up: false,
                elite: false,
                secondary: false,
                mode: None,
                shooter: other_gi,
                target: gi,
            },
            Event::Placed {
                id: first.id,
                kind: first.kind,
                deployed_from: None,
                yard_id: None,
                vehicle_id: None,
            },
            Event::Placed {
                id: second.id,
                kind: second.kind,
                deployed_from: None,
                yard_id: None,
                vehicle_id: None,
            },
            Event::RepairStarted { id: first.id },
            Event::RepairCancelled { id: first.id },
            Event::RepairStarted { id: second.id },
            Event::RepairCompleted { id: second.id },
            Event::EngineerRepaired { id: first.id },
            Event::Produced { id: gi, kind: 0 },
            Event::Produced {
                id: other_gi,
                kind: 0,
            },
        ],
    );
    assert_eq!(session.sim.state_hash(), before);
    // A lost power plant and an enemy casualty must leave the local unit warning available.
    let plant = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .unwrap()
        .id;
    let enemy = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_ENEMY)
        .unwrap()
        .id;
    session.step(&[
        Command::Destroy { id: plant },
        Command::Destroy { id: enemy },
    ]);
    let plant_tick = session.sim.tick();
    let events = session.sim.drain_events();
    audio.update(&session, &events);

    // Both death sounds resolve from the last known types after removal.
    session.step(&[
        Command::Destroy { id: gi },
        Command::Destroy { id: other_gi },
    ]);
    let death_tick = session.sim.tick();
    let events = session.sim.drain_events();
    audio.update(&session, &events);
    let kills: Vec<_> = session
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == yr_sim::OWNER_ENEMY)
        .map(|u| Command::Destroy { id: u.id })
        .chain(
            session
                .sim
                .buildings()
                .iter()
                .filter(|b| b.owner == yr_sim::OWNER_ENEMY)
                .map(|b| Command::Destroy { id: b.id }),
        )
        .collect();
    session.step(&kills);
    let events = session.sim.drain_events();
    audio.update(&session, &events);
    audio.finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    for (tick, bus, event, expected) in [
        (shot_tick, "Effect", "GIAttack", 2),
        (shot_tick, "Effect", "PlaceBuilding", 2),
        (shot_tick, "Effect", "MenuClick", 3),
        (shot_tick, "Eva", "EVA_Repairing", 1),
        (shot_tick, "Effect", "BuildingRepaired", 1),
        (plant_tick, "Effect", "PowerPlantDie", 1),
        (plant_tick, "Eva", "EVA_UnitLost", 0),
        (death_tick, "Effect", "GIDie", 2),
        (shot_tick, "Eva", "EVA_UnitReady", 1),
        (death_tick, "Eva", "EVA_UnitLost", 1),
    ] {
        let prefix = format!("{tick}\t{bus}\t{event}\t");
        let count = log.lines().filter(|line| line.starts_with(&prefix)).count();
        assert_eq!(count, expected, "{event}: {log}");
    }
    for event in ["Theme", "GISelect", "GIMove", "EVA_YouAreVictorious"] {
        assert!(log.contains(event), "missing {event}: {log}");
    }
    let bytes = std::fs::read(out.join("audio.wav")).unwrap();
    let pcm = yr_formats::audio::decode_wav(&bytes).unwrap();
    assert_eq!(
        pcm.samples.len(),
        44100 / session.match_config.speed.ticks_per_second() as usize * 2 * 4
    );
    assert!(pcm.samples.iter().any(|&s| s != 0));
    std::fs::remove_dir_all(out).unwrap();
}
