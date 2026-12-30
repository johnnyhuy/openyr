use super::*;
use std::fs;
use yr_app::audio::AudioScene;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};
use yr_sim::OWNER_ENEMY;

// The map replaces the default effect. Short tones keep both outputs shareable.
pub(super) fn record(s: &Session, dir: &PreferenceDirectory) -> AudioScene {
    record_with_rules(s, dir, "")
}

pub(crate) fn record_with_rules(s: &Session, dir: &PreferenceDirectory, rules: &str) -> AudioScene {
    let root = &dir.0;
    let rules = format!("[AudioVisual]\nBuildingGarrisonedSound=Default\n{rules}");
    for (file, text) in [
        ("RULESMD.INI", rules.as_str()),
        ("entry.map", "[AudioVisual]\nBuildingGarrisonedSound=Door\n"),
        (
            "SOUNDMD.INI",
            "[Door]\nSounds=click\n[Ready]\nSounds=inside\n[Walk]\nSounds=outside\n[Motor]\nSounds=engine\n",
        ),
        (
            "EVAMD.INI",
            "[EVA_StructureGarrisoned]\nAllied=inside\n[EVA_StructureAbandoned]\nAllied=outside\n[EVA_Repairing]\nAllied=inside\n[EVA_BuildingCaptured]\nAllied=outside\n",
        ),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    for (name, hz) in [
        ("click", 196),
        ("inside", 784),
        ("outside", 392),
        ("engine", 98),
    ] {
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
fn rival_entry_is_quiet_in_sight_and_on_reveal() {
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
        assert_eq!(log.lines().count(), 1, "{log}");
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

#[test]
fn boarding_and_unloading_follow_the_camera_while_both_replies_stay_centred() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map("")));
    let mut s = session_with_rules("", "[MTNK]\nPassengers=2\nSizeLimit=1\n[E1]\nSize=1\n");
    s.sim.set_ai(None);
    s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
    let host = spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let group = [14, 12].map(|x| spawn(&mut s, "E1", x, 16, Loco::Foot));
    let dir = PreferenceDirectory::new();
    let mut audio = record_with_rules(
        &s,
        &dir,
        concat!(
            "[MTNK]\nEnterTransportSound=Door\nLeaveTransportSound=Door\n",
            "[E1]\nVoiceSelect=Ready\nVoiceEnter=Walk\n"
        ),
    );
    audio.set_volumes([0, 10, 0]);
    app.audio = Some(audio);
    let start = s.sim.tick();
    app.session = Some(s);
    app.selected = group.into();
    point_at(&mut app, host, size);
    app.selection_audio();
    for step in 0..68 {
        if step == 1 {
            click(&mut app);
            assert_eq!(app.pending.len(), 2);
            app.view.cam_x -= 96.;
            app.pointer.inside = false;
            app.order_feedback.clear();
        }
        if step == 32 {
            assert_eq!(app.session.as_ref().unwrap().sim.passengers(host).len(), 2);
            app.selected = [host].into();
        }
        if step == 36 {
            app.view.cam_x += 192.;
            app.pending.push(Command::Unload { id: host });
        }
        capture(&app, &format!("ride-{step:02}"));
        app.tick_session();
    }
    assert!(app
        .session
        .as_ref()
        .unwrap()
        .sim
        .passengers(host)
        .is_empty());
    app.audio.take().unwrap().finish().unwrap();
    let wav = fs::read(dir.0.join("audio.wav")).unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let pcm = decode_wav(&wav).unwrap();
    let frames = pcm.samples.as_chunks::<2>().0;
    let levels = |tick: u64| {
        let i = (tick - start) as usize * 4410;
        let mut totals = [0u64; 2];
        for frame in &frames[i..i + 4410] {
            for (sum, value) in totals.iter_mut().zip(frame) {
                *sum += u64::from(value.unsigned_abs());
            }
        }
        totals
    };
    let [l, r] = levels(start + 1);
    assert!(l > 0 && l == r, "{log}");
    assert!(log.contains(&format!("{start}\tSelection\tReady\tinside")));
    assert!(log.contains(&format!("{}\tResponse\tWalk\toutside", start + 1)));
    let effects: Vec<_> = log
        .lines()
        .filter(|s| s.contains("\tEffect\tDoor\t"))
        .map(|s| s.split('\t').next().unwrap().parse::<u64>().unwrap())
        .collect();
    assert_eq!(effects.len(), 4, "{log}");
    for (i, tick) in effects.into_iter().enumerate() {
        let [l, r] = levels(tick - 1);
        assert!(l != r && (l < r) == (i < 2), "{log} at {tick} {l} {r}");
    }
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("ride.wav"), wav).unwrap();
        fs::write(out.join("ride.tsv"), log).unwrap();
    }
}

#[test]
fn shared_bunker_announces_only_a_local_first_arrival_even_across_reload() {
    let start = || {
        let mut s = session_with_rules(
            "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
            "[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=1\nCanBeOccupied=yes\nMaxNumberOccupants=2\n",
        );
        s.sim.set_ai(None);
        s
    };
    for local_first in [false, true] {
        let mut s = start();
        let local = spawn(&mut s, "E1", 18, 18, Loco::Foot);
        let rival = spawn(&mut s, "E1", 18, 19, Loco::Foot);
        s.step(&[Command::AssignOwner {
            id: rival,
            owner: OWNER_ENEMY,
        }]);
        let [first, second] = if local_first {
            [local, rival]
        } else {
            [rival, local]
        };
        let enter = |id| Command::EnterBuilding { id, building: 1 };
        let dir = PreferenceDirectory::new();
        let mut scene = record(&s, &dir);
        s.step(&[enter(first)]);
        scene.update(&s, &[]);
        let occupied = snapshot::encode(&s).unwrap();
        s.step(&[enter(second)]);
        scene.update(&s, &[]);
        scene.finish().unwrap();
        assert_eq!(s.sim.occupants(1).len(), 2);
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let expected = usize::from(local_first);
        assert_eq!(log.matches("\tEffect\tDoor\t").count(), expected, "{log}");
        assert_eq!(
            log.matches("\tEva\tEVA_StructureGarrisoned\t").count(),
            expected,
            "{log}"
        );
        let mut replay = start();
        snapshot::restore(&mut replay, &occupied).unwrap();
        let mut scene = record(&replay, &dir);
        replay.step(&[enter(second)]);
        scene.update(&replay, &[]);
        scene.finish().unwrap();
        assert_eq!(replay.sim.state_hash(), s.sim.state_hash());
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(log.lines().count(), 1, "{log}");
    }
}

#[test]
fn occupied_reports_follow_the_firing_window_or_fall_back_to_the_host() {
    let make = || {
        let mut s = session_with_rules(
            "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
            concat!("[E1]\nOccupier=yes\nOccupyWeapon=Inside\n",
                "[GAPOWR]\nTechLevel=-1\nSight=6\nCanBeOccupied=yes\nMaxNumberOccupants=3\nCanOccupyFire=yes\n",
                "[CombatDamage]\nOccupyROFMultiplier=1\n[Inside]\nDamage=1\nROF=30\nRange=5\nWarhead=Test\n",
                "[Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n")
        );
        s.sim.set_ai(None);
        s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
        s
    };
    let mut s = make();
    let target = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: s.sim.buildings()[0].kind,
        x: 22,
        y: 18,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    }]);
    let party = [17, 18, 19].map(|y| spawn(&mut s, "E1", 18, y, Loco::Foot));
    s.step(&party.map(|id| Command::EnterBuilding { id, building: 1 }));
    assert_eq!(s.sim.occupants(1).len(), 3);
    s.sim.drain_events();
    let dir = PreferenceDirectory::new();
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.view.zoom = 8.;
    let mut audio = record_with_rules(
        &s,
        &dir,
        "[E1]\nOccupyWeapon=Inside\n[Inside]\nReport=Walk\n",
    );
    audio.set_volumes([0, 10, 0]);
    app.audio = Some(audio);
    let start = s.sim.tick();
    app.session = Some(s);
    app.selected.clear();
    point_at(&mut app, 1, size);
    app.pointer.inside = false;
    for n in 1..=60 {
        if n == 8 {
            app.pending.push(Command::Attack { id: 1, target });
        }
        if n == 15 {
            let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let mut loaded = make();
            snapshot::restore(&mut loaded, &bytes).unwrap();
            app.session = Some(loaded);
        }
        if n == 34 {
            app.view.cam_x += 9.;
        }
        app.tick_session();
        capture(&app, &format!("windows-{n:02}"));
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let shots = [8, 18, 28, 38, 48, 58];
    assert_eq!(
        log.lines().skip(1).collect::<Vec<_>>(),
        shots.map(|n| format!("{}\tEffect\tWalk\toutside", start + n))
    );
    let wav = fs::read(dir.0.join("audio.wav")).unwrap();
    let pcm = decode_wav(&wav).unwrap();
    // The first two slots have opposite offsets. Slot two has no art setting.
    let ratios = shots.map(|n| {
        let offset = (n as usize - 1) * 4410;
        let frames = &pcm.samples.as_chunks::<2>().0[offset..offset + 4410];
        let level = |side: usize| {
            frames
                .iter()
                .map(|f| u64::from(f[side].unsigned_abs()))
                .sum::<u64>()
        };
        level(1) as f64 / level(0) as f64
    });
    let [right, left, centre, r, l, c] = ratios;
    assert!(
        left < centre && centre == 1. && right > centre,
        "{ratios:?}"
    );
    assert!(l < c && c < r && r < 1., "{ratios:?}");
    if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        fs::write(out.join("windows.wav"), wav).unwrap();
        fs::write(out.join("windows.tsv"), log).unwrap();
    }
}

#[test]
fn entry_group_hears_one_destination_reply_then_the_host_on_arrival() {
    for vehicle in [false, true] {
        let size = (800, 600);
        let (mut app, _, _) = scene(size);
        boarding::prepare_scene(&mut app);
        app.view.zoom = 1.0;
        let (mut s, bank, name) = if vehicle {
            (
                session_with_rules("", "[MTNK]\nPassengers=2\nSizeLimit=1\n[E1]\nSize=1\n"),
                boarding::shuttle_map(""),
                "carrier",
            )
        } else {
            (fixture("2"), house_with_courier(), "office")
        };
        app.sprites = Some(std::cell::RefCell::new(bank));
        s.sim.set_ai(None);
        s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
        let host = if vehicle {
            let id = spawn(&mut s, "MTNK", 19, 18, Loco::Track);
            s.sim.step(&[Command::SetMapUnitFacing { id, facing: 0 }]);
            id
        } else {
            1
        };
        let group = [14, 12].map(|x| spawn(&mut s, "E1", x, 18, Loco::Foot));
        let dir = PreferenceDirectory::new();
        let mut audio = record_with_rules(
            &s,
            &dir,
            concat!(
                "[MTNK]\nEnterTransportSound=Door\nLeaveTransportSound=Door\nMoveSound=Motor\n",
                "[E1]\nVoiceCapture=Ready\nVoiceEnter=Walk\n"
            ),
        );
        audio.set_volumes([0, 10, 0]);
        app.audio = Some(audio);
        let start = s.sim.tick();
        app.session = Some(s);
        app.selected = group.into();
        point_at(&mut app, host, size);
        for step in 0..if vehicle { 64 } else { 36 } {
            if step == 5 {
                click(&mut app);
                assert_eq!(app.pending.len(), 2);
                app.view.cam_x -= 96.;
                app.pointer.inside = false;
                app.order_feedback.clear();
            }
            if step == 35 {
                let sim = &app.session.as_ref().unwrap().sim;
                if vehicle {
                    assert_eq!(sim.passengers(host).len(), 2);
                    app.selected = [host].into();
                    app.pending.push(Command::Unload { id: host });
                } else {
                    assert_eq!(sim.occupants(host).len(), 2);
                }
            }
            capture(&app, &format!("{name}-{step:02}"));
            app.tick_session();
        }
        app.audio.take().unwrap().finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let wav = fs::read(dir.0.join("audio.wav")).unwrap();
        if let Some(out) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
            fs::write(out.join(format!("{name}.wav")), &wav).unwrap();
            fs::write(out.join(format!("{name}.tsv")), &log).unwrap();
        }
        let reply = if vehicle {
            "Walk\toutside"
        } else {
            "Ready\tinside"
        };
        assert_eq!(log.matches("\tResponse\t").count(), 1, "{log}");
        assert_eq!(
            log.lines().nth(1).unwrap(),
            format!("{}\tResponse\t{reply}", start + 5)
        );
        assert_eq!(
            log.matches("\tEffect\tDoor\t").count(),
            if vehicle { 4 } else { 1 },
            "{log}"
        );
        if vehicle {
            assert_eq!(log.matches("\tEffect\tMotor\t").count(), 1, "{log}");
            assert!(
                log.contains(&format!("{}\tEffect\tMotor\t", start + 36)),
                "{log}"
            );
        } else {
            assert_eq!(log.matches("\tEva\tEVA_StructureGarrisoned\t").count(), 1);
        }
    }
}
