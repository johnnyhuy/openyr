use super::*;
use std::fs;
use yr_app::audio::AudioScene;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};
use yr_sim::OWNER_ENEMY;

// The map replaces the default effect. Short tones keep both outputs shareable.
pub(super) fn record(s: &Session, dir: &PreferenceDirectory) -> AudioScene {
    let root = &dir.0;
    for (file, text) in [
        (
            "RULESMD.INI",
            "[AudioVisual]\nBuildingGarrisonedSound=Default\n",
        ),
        ("entry.map", "[AudioVisual]\nBuildingGarrisonedSound=Door\n"),
        ("SOUNDMD.INI", "[Door]\nSounds=click\n"),
        (
            "EVAMD.INI",
            "[EVA_StructureGarrisoned]\nAllied=inside\n[EVA_StructureAbandoned]\nAllied=outside\n",
        ),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    for (name, hz) in [("click", 196), ("inside", 784), ("outside", 392)] {
        let samples = (0..4410)
            .map(|i| {
                let phase = std::f32::consts::TAU * hz as f32 * i as f32 / 22050.;
                let envelope = (std::f32::consts::PI * i as f32 / 4410.).sin();
                (phase.sin() * envelope * 11000.) as i16
            })
            .collect();
        let bytes = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples,
        })
        .unwrap();
        fs::write(root.join(format!("{name}.WAV")), bytes).unwrap();
    }
    let path = root.to_str().unwrap();
    AudioScene::capture(path, "entry.map", s, path).unwrap()
}

pub(super) fn verify(dir: &PreferenceDirectory, start: u64, inside: u64, exit: u64) {
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{inside}\tEffect\tDoor\tclick"),
            format!("{inside}\tEva\tEVA_StructureGarrisoned\tinside"),
            format!("{exit}\tEva\tEVA_StructureAbandoned\toutside"),
        ]
    );
    let data = fs::read(dir.0.join("audio.wav")).unwrap();
    let pcm = decode_wav(&data).unwrap();
    assert_eq!((pcm.sample_rate, pcm.channels), (44100, 2));
    // At ten ticks per second each tone covers two ticks.
    let signal = pcm
        .samples
        .as_chunks::<{ 4410 * 2 }>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, chunk)| chunk.iter().any(|&v| v != 0))
        .map(|(i, _)| start + i as u64 + 1)
        .collect::<Vec<_>>();
    assert_eq!(signal, [inside, inside + 1, exit, exit + 1]);
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("seats.wav"), data).unwrap();
        fs::write(out.join("seats.tsv"), log).unwrap();
    }
}

#[test]
fn garrison_sound_follows_sight_and_does_not_repeat_on_reveal() {
    for visible in [false, true] {
        let mut s = fixture("2");
        s.explored_terrain_fog = true;
        s.sim.set_ai(None);
        let rival = spawn(&mut s, "E1", 18, 18, Loco::Foot);
        s.sim.step(&[Command::AssignOwner {
            id: rival,
            owner: OWNER_ENEMY,
        }]);
        s.sim.enable_exploration(vec![3; s.kinds.len()]);
        if visible {
            spawn(&mut s, "E1", 20, 18, Loco::Foot);
        }
        let dir = PreferenceDirectory::new();
        let mut scene = record(&s, &dir);
        s.step(&[Command::EnterBuilding {
            id: rival,
            building: 1,
        }]);
        assert_eq!(s.sim.occupants(1).len(), 1);
        assert_eq!(s.sight().building(&s.sim.buildings()[0]), visible);
        scene.update(&s, &[]);
        if !visible {
            spawn(&mut s, "E1", 20, 18, Loco::Foot);
        }
        assert!(s.sight().building(&s.sim.buildings()[0]));
        scene.update(&s, &[]);
        scene.finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(
            log.matches("\tEffect\tDoor\t").count(),
            usize::from(visible)
        );
        assert!(!log.contains("\tEva\t"), "{log}");
    }
}

#[test]
fn cancelled_entry_and_loading_an_occupied_office_are_quiet() {
    let fresh = || {
        let mut s = fixture("1");
        s.sim.set_ai(None);
        s
    };
    let mut s = fresh();
    let first = spawn(&mut s, "E1", 13, 18, Loco::Foot);
    let next = spawn(&mut s, "E1", 18, 18, Loco::Foot);
    let last = spawn(&mut s, "E1", 19, 19, Loco::Foot);
    let enter = |id| Command::EnterBuilding { id, building: 1 };
    let dir = PreferenceDirectory::new();
    let mut audio = record(&s, &dir);
    s.step(&[enter(first)]);
    assert!(s
        .sim
        .units()
        .iter()
        .any(|u| u.id == first && u.target.is_some()));
    audio.update(&s, &[]);
    for cmd in [Command::Stop { id: first }, enter(next), enter(first)] {
        s.step(&[cmd]);
        audio.update(&s, &[]);
    }
    audio.finish().unwrap();
    assert_eq!(s.sim.occupants(1)[0].id, next);
    let arrival = s.sim.tick() - 1;
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{arrival}\tEffect\tDoor\tclick"),
            format!("{arrival}\tEva\tEVA_StructureGarrisoned\tinside"),
        ]
    );

    let bytes = snapshot::encode(&s).unwrap();
    let mut restored = fresh();
    snapshot::restore(&mut restored, &bytes).unwrap();
    let mut audio = record(&restored, &dir);
    audio.update(&restored, &[]);
    assert_eq!(snapshot::encode(&restored).unwrap(), bytes);
    restored.step(&[Command::Evacuate { building: 1 }]);
    audio.update(&restored, &[]);
    let exit = restored.sim.tick();
    restored.step(&[enter(last)]);
    audio.update(&restored, &[]);
    audio.finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{exit}\tEva\tEVA_StructureAbandoned\toutside"),
            format!("{}\tEffect\tDoor\tclick", exit + 1),
            format!("{}\tEva\tEVA_StructureGarrisoned\tinside", exit + 1),
        ]
    );
}

#[test]
fn local_entry_into_an_empty_neutral_bunker_announces_the_first_arrival() {
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
        "[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=1\nCanBeOccupied=yes\nMaxNumberOccupants=2\n",
    );
    s.sim.set_ai(None);
    let adjacent = [18, 19].map(|y| spawn(&mut s, "E1", 18, y, Loco::Foot));
    let dir = PreferenceDirectory::new();
    let mut scene = record(&s, &dir);
    s.step(&adjacent.map(|id| Command::EnterBuilding { id, building: 1 }));
    assert_eq!(s.sim.occupants(1).len(), 2);
    assert_eq!(
        s.sim.building_controller(&s.sim.buildings()[0]),
        OWNER_NEUTRAL
    );
    scene.update(&s, &[]);
    scene.finish().unwrap();
    let tick = s.sim.tick();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        [
            format!("{tick}\tEffect\tDoor\tclick"),
            format!("{tick}\tEva\tEVA_StructureGarrisoned\tinside"),
        ]
    );
}
