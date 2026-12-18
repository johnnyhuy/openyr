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
