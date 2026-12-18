use super::*;
use std::fs;
use yr_formats::audio::{encode_wav, Pcm};

fn fresh() -> Session {
    crate::session::save_tests::fresh("GI", 200, None)
}

fn sounds(dir: &Path) {
    fs::write(
        dir.join("SOUNDMD.INI"),
        "[Volley]\nControl=random\nSounds=low middle high\nFShift=-15 15\n\
         [Order]\nSounds=low missing high\n",
    )
    .unwrap();
    for (name, hz) in [("low", 330.), ("middle", 440.), ("high", 660.)] {
        let samples = (0..1800)
            .map(|i| {
                let phase = std::f32::consts::TAU * hz * i as f32 / 22050.;
                let envelope = (i as f32 / 80.).min(1.) * (1. - i as f32 / 1800.);
                (10000. * phase.sin() * envelope) as i16
            })
            .collect();
        let wav = encode_wav(&Pcm {
            channels: 1,
            sample_rate: 22050,
            samples,
        })
        .unwrap();
        fs::write(dir.join(format!("{name}.WAV")), wav).unwrap();
    }
}

#[test]
fn sound_history_resumes_the_live_queue_and_capture_between_cues() {
    let temp = CaptureDir::new();
    sounds(&temp.0);
    let root = temp.0.to_str().unwrap();
    let session = fresh();
    let original = snapshot::encode(&session).unwrap();
    let live = |session| {
        let bank = PreparedMatchAudio::prepare(
            root,
            &yr_formats::IniFile::parse(""),
            Side::Allied,
            &|| false,
        )
        .unwrap()
        .bank;
        let (output, rx) = LiveOutput::channel();
        let scene = AudioScene::for_match(bank, session, Output::Live(output));
        assert!(rx.try_recv().is_err());
        (scene, rx)
    };
    let (mut playing, queue) = live(&session);
    for _ in 0..3 {
        playing.effect(0, "Volley");
        playing.effect(0, "Order");
    }
    assert_eq!(queue.try_iter().count(), 6);
    let file = temp.0.join("sound.oyrsave");
    snapshot::save_with_audio(
        &session,
        &file,
        snapshot::Publish::Create,
        Some(playing.sound_history()),
    )
    .unwrap();
    let saved = fs::read(&file).unwrap();
    assert_eq!(&saved[8..12], &11u32.to_le_bytes());
    assert_eq!(snapshot::encode(&session).unwrap(), original);
    let mut loaded = fresh();
    snapshot::restore(&mut loaded, &saved).unwrap();
    assert_eq!(loaded.sim.state_hash(), session.sim.state_hash());
    assert_eq!(snapshot::encode(&loaded).unwrap(), saved);
    let (mut resumed, restored_queue) = live(&loaded);
    let mut recording = AudioScene::capture(root, "", &loaded, root).unwrap();
    let mut rates = std::collections::BTreeSet::new();
    let mut ordered = Vec::new();
    for tick in 1..=16 {
        for event in ["Volley", "Order"] {
            playing.effect(tick, event);
            resumed.effect(tick, event);
            recording.effect(tick, event);
            let expected = queue.try_recv().unwrap();
            let actual = restored_queue.try_recv().unwrap();
            assert_eq!(expected.pcm.samples, actual.pcm.samples);
            assert_eq!(expected.playback_rate, actual.playback_rate);
            if event == "Order" {
                ordered.push(actual.pcm.samples[64]);
            } else {
                rates.insert(actual.playback_rate);
            }
            assert_eq!(playing.sound_history(), recording.sound_history());
        }
        recording
            .record_tick(tick, session.match_config.speed)
            .unwrap();
    }
    assert!(rates.len() > 1);
    assert_ne!(ordered[0], ordered[1]);
    assert!(ordered.windows(3).all(|pair| pair[0] == pair[2]));
    assert_eq!(playing.sound_history(), resumed.sound_history());
    recording.finish().unwrap();
    let log = fs::read_to_string(temp.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(log.lines().count(), 33);
    assert!(!log.contains("missing"));
    assert_eq!(snapshot::encode(&loaded).unwrap(), saved);
    snapshot::restore(&mut loaded, &original).unwrap();
    assert_eq!(snapshot::encode(&loaded).unwrap(), original);
}

#[test]
fn sound_history_rejects_bad_lengths_and_records_before_replacing_a_match() {
    let mut session = fresh();
    session.sound_history.ordered.insert("A".into(), 1);
    session.sound_history.ordered.insert("B".into(), 2);
    let saved = snapshot::encode(&session).unwrap();
    let block = session.sound_history.encode().unwrap();
    let start = saved.windows(block.len()).position(|w| w == block).unwrap();
    for n in [0, 1, 15, 17, 22, 29, u16::MAX] {
        let mut bad = saved.clone();
        bad[start - 2..start].copy_from_slice(&n.to_le_bytes());
        assert!(snapshot::restore(&mut session, &bad).is_err());
    }
    for (offset, value) in [
        (16, 255),
        (18, 0),
        (22, 255),
        (22, b'a'),
        (22, b'B'),
        (22, b'Z'),
    ] {
        let mut bad = saved.clone();
        bad[start + offset] = value;
        assert!(snapshot::restore(&mut session, &bad).is_err());
    }
    assert_eq!(snapshot::encode(&session).unwrap(), saved);
    let mut too_large = SoundHistory::default();
    too_large.ordered.insert("X".repeat(65535), 1);
    assert!(too_large.encode().is_err());
}

#[test]
fn sound_history_resuming_a_running_engine_keeps_the_next_random_draw() {
    use yr_sim::Fix;
    let temp = CaptureDir::new();
    sounds(&temp.0);
    let root = temp.0.to_str().unwrap();
    fs::write(temp.0.join("RULESMD.INI"), "[Car]\nMoveSound=Motor\n").unwrap();
    fs::write(
        temp.0.join("SOUNDMD.INI"),
        "[Motor]\nControl=loop random\nSounds=low middle high\nFShift=-15 15\n",
    )
    .unwrap();
    let mut session = drive_session("Car");
    session.sim.step(&[Command::Move {
        id: 1,
        x: Fix::from_int(6),
        y: Fix::ZERO,
    }]);
    for _ in 0..9 {
        session.sim.step(&[]);
    }
    let mut scene = AudioScene::capture(root, "", &session, root).unwrap();
    let history = scene.sound_history().clone();
    session.sim.step(&[]);
    scene.update(&session, &[]);
    let next = scene.sound_history().clone();
    scene.finish().unwrap();
    let cues = fs::read_to_string(temp.0.join("audio-cues.tsv")).unwrap();
    assert!(cues.contains("\tMotor\t"), "{cues}");
    assert_eq!(history, next);
}

#[test]
fn sound_history_reproduces_the_next_twelve_reports_as_pcm() {
    let temp = CaptureDir::new();
    sounds(&temp.0);
    let root = temp.0.to_str().unwrap();
    let capture = |name: &str, session: &Session| {
        let out = temp.0.join(name);
        fs::create_dir(&out).unwrap();
        AudioScene::capture(root, "", session, out.to_str().unwrap()).unwrap()
    };
    let session = fresh();
    let mut continuous = capture("continuous", &session);
    // Draw three earlier choices before recording the comparison.
    for _ in 0..3 {
        continuous.bank.cue("Volley", Bus::Effect).unwrap();
    }
    let file = temp.0.join("before.oyrsave");
    snapshot::save_with_audio(
        &session,
        &file,
        snapshot::Publish::Create,
        Some(continuous.sound_history()),
    )
    .unwrap();
    let mut restored = fresh();
    snapshot::restore(&mut restored, &fs::read(file).unwrap()).unwrap();
    for mut scene in [
        continuous,
        capture("resumed", &restored),
        capture("reset", &session),
    ] {
        for tick in 0..24 {
            if tick % 2 == 0 {
                scene.effect(tick, "Volley");
            }
            scene.record_tick(tick, GameSpeed::Slow).unwrap();
        }
        scene.finish().unwrap();
    }
    for file in ["audio-cues.tsv", "audio.wav"] {
        let read = |name: &str| fs::read(temp.0.join(name).join(file)).unwrap();
        assert!(read("resumed") == read("continuous"), "{file}");
        assert!(read("reset") != read("continuous"), "{file}");
    }
}
