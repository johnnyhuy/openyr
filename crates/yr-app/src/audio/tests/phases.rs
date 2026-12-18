use super::*;
use yr_formats::audio::{encode_wav, Pcm};

fn fixture() -> SoundBank {
    fn clip(sample: i16, rate: u32) -> Vec<u8> {
        encode_wav(&Pcm {
            channels: 1,
            sample_rate: rate,
            samples: vec![sample; (rate / 500) as usize],
        })
        .unwrap()
    }
    let events = br#"[Radio]
Sounds=in missing $word out
Control=random attack decay
Attack=2
Decay=1
[Motor]
Sounds=in motor out
Control=loop random all attack decay
"#;
    let fs = AssetFs::from_files(vec![
        (
            "RULESMD.INI".into(),
            b"[Scout]\nMoveSound=Motor\nVoiceMove=Radio".to_vec(),
        ),
        ("SOUNDMD.INI".into(), events.to_vec()),
        ("in.wav".into(), clip(1000, 2000)),
        ("word.wav".into(), clip(2000, 1000)),
        ("motor.wav".into(), clip(3000, 1000)),
        ("out.wav".into(), clip(-1000, 4000)),
    ]);
    SoundBank::new(fs, "", Side::Allied)
}

fn frames(mixer: &mut Mixer, count: usize, gain: f32) -> Vec<i32> {
    (0..count)
        .map(|_| {
            let [left, right] = mixer.next_frame();
            assert_eq!(left, right);
            (left * 32768.0 / gain).round() as i32
        })
        .collect()
}

#[test]
fn grouped_order_plays_one_response_between_radio_clips() {
    let mut bank = fixture();
    let mut mixer = Mixer::new(1000);
    for draw in 0..5 {
        let cue = bank.cue("Radio", Bus::Response).unwrap();
        assert_eq!(cue.sample, "word");
        mixer.play(cue.playback);
        let actual = frames(&mut mixer, 7, 0.8);
        assert_eq!(actual, [1000, 1000, 2000, 2000, -1000, -1000, 0]);
        if draw == 0 {
            println!("Radio at 1 kHz {actual:?}");
        }
    }
}

#[test]
fn movement_loop_has_one_opening_and_one_visible_stop() {
    let mut bank = fixture();
    let mut motion = Motion {
        position: (yr_sim::Fix::ZERO, yr_sim::Fix::ZERO),
        facing: 192,
        travelling: false,
        resuming: false,
        sound: None,
        pan: Default::default(),
    };
    let mut u = drive_session("Scout").sim.units()[0].clone();
    let mut mixer = Mixer::new(1000);
    u.x = yr_sim::Fix::ONE;
    let action = motion.observe(&u, true, true, false).unwrap();
    let cue = bank.movement("Scout", &mut motion.sound, action).unwrap();
    mixer.play(cue.playback);
    let mut actual = frames(&mut mixer, 8, 0.5);
    assert_eq!(motion.observe(&u, true, true, false), None);
    actual.extend(frames(&mut mixer, 4, 0.5));
    println!("Motor at 1 kHz {actual:?}");
    assert_eq!(
        actual,
        [1000, 1000, 3000, 3000, 3000, 3000, 3000, 3000, -1000, -1000, 0, 0]
    );
}

#[test]
fn retail_aircraft_orders_always_include_the_spoken_middle_group() {
    let install = super::super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let mut bank = SoundBank::new(
        AssetFs::open(&install).unwrap(),
        "XMP29U2.MAP",
        Side::Allied,
    );
    let event = bank.rules.value("ORCA", "VoiceMove").unwrap().to_owned();
    for _ in 0..32 {
        let cue = bank.cue(&event, Bus::Response).unwrap();
        assert!(cue.sample.starts_with("vintmo"), "got {}", cue.sample);
        assert!(cue.playback.sequence.attack.is_some());
        assert!(cue.playback.sequence.decay.is_some());
    }
    println!("32 of 32 move responses included a voice with opening and closing clips");
}

#[test]
fn replacement_order_interrupts_the_whole_previous_response() {
    let mut bank = fixture();
    let mut mixer = Mixer::new(1000);
    let cue = bank.cue("Radio", Bus::Response).unwrap();
    mixer.play(cue.playback.clone());
    assert_eq!(frames(&mut mixer, 3, 0.8), [1000, 1000, 2000]);
    mixer.play(cue.playback);
    assert_eq!(
        frames(&mut mixer, 7, 0.8),
        [1000, 1000, 2000, 2000, -1000, -1000, 0]
    );
}

#[test]
fn movement_cancelled_before_its_first_frame_has_no_release() {
    let mut bank = fixture();
    for delay_ms in [0, 5] {
        let mut handle = None;
        let mut cue = bank
            .movement("Scout", &mut handle, MovementCue::Depart)
            .unwrap();
        cue.playback.delay_ms = delay_ms;
        let mut mixer = Mixer::new(1000);
        mixer.play(cue.playback);
        handle.take().unwrap().stop();
        assert_eq!(frames(&mut mixer, 12, 0.5), [0; 12]);
    }
}

#[test]
fn missing_edges_do_not_replace_the_voice_and_invalid_counts_stay_silent() {
    let mut bank = SoundBank::new(
        AssetFs::from_files(vec![
            (
                "SOUNDMD.INI".into(),
                br#"[NoEdges]
Sounds=absent word missing
Control=attack decay
[NoBody]
Sounds=word missing word
Control=attack decay
[AllEdges]
Sounds=word word
Control=attack decay
[Negative]
Sounds=word word word
Control=attack decay
Attack=-1
[Huge]
Sounds=word word word
Control=attack decay
Decay=9223372036854775807
"#
                .to_vec(),
            ),
            (
                "word.wav".into(),
                encode_wav(&Pcm {
                    channels: 1,
                    sample_rate: 1000,
                    samples: vec![2000, 2000],
                })
                .unwrap(),
            ),
        ]),
        "",
        Side::Allied,
    );
    let mut mixer = Mixer::new(1000);
    mixer.play(bank.cue("NoEdges", Bus::Response).unwrap().playback);
    assert_eq!(frames(&mut mixer, 3, 0.8), [2000, 2000, 0]);
    for name in ["NoBody", "AllEdges", "Negative", "Huge"] {
        assert!(bank.cue(name, Bus::Response).is_none(), "{name}");
    }
}

#[test]
fn retail_move_order_mixes_voice_travel_and_a_visible_stop() {
    let install = super::super::retail_directory();
    if !install.is_dir() {
        return;
    }
    let mut session = drive_session("ORCA");
    let bank = SoundBank::new(
        AssetFs::open(&install).unwrap(),
        "XMP29U2.MAP",
        Side::Allied,
    );
    let dir = CaptureDir::new();
    let mut scene = AudioScene::for_match(
        bank,
        &session,
        Output::Capture(Recorder::new(&dir.0).unwrap()),
    );
    let drive = Command::Move {
        id: 1,
        x: yr_sim::Fix::from_int(80),
        y: yr_sim::Fix::ZERO,
    };
    for step in 1..=150 {
        let orders = match step {
            1 => std::slice::from_ref(&drive),
            60 => &[Command::Stop { id: 1 }][..],
            _ => &[],
        };
        if step == 60 {
            scene.set_volumes([0, 10, 0]);
        }
        scene.commands(&session, orders);
        session.sim.step(orders);
        scene.update(&session, &[]);
    }
    scene.finish().unwrap();
    let cues = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(cues.lines().count(), 3);
    assert!(cues.contains("1\tResponse\tIntruderMove\tvintmo"), "{cues}");
    assert!(
        cues.contains("9\tEffect\tIntruderMoveLoop\tvintlo2"),
        "{cues}"
    );
    let wav = std::fs::read(dir.0.join("audio.wav")).unwrap();
    let audio = &wav[44..];
    let tick = CAPTURE_RATE as usize / 15 * 4;
    let active = |from: usize, to: usize| {
        audio[from * tick..to * tick]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pair| pair.iter().any(|&v| v != 0))
            .count()
    };
    let counts = [
        active(0, 8),
        active(45, 59),
        active(59, 135),
        active(135, 150),
    ];
    println!("Active stereo frames before travel, cruising, after stop and at rest {counts:?}");
    assert!(counts[..3].iter().all(|&n| n > 0));
    assert_eq!(counts[3], 0);
}
