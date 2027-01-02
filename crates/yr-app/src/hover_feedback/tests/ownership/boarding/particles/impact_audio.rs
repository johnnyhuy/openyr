use super::*;
use std::fs;
use yr_app::audio::AudioScene;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};

const ART: &str = "[Small]\nReport=WrongBand\n[PUFF]\nReport=Contact\n";

fn fixture(path: &std::path::Path, rules: &str) {
    fs::write(path.join("RULESMD.INI"), rules).unwrap();
    fs::write(
        path.join("SOUNDMD.INI"),
        "[Departure]\nSounds=leaving\n[Contact]\nSounds=landing\n[WrongBand]\nSounds=wrong\n",
    )
    .unwrap();
    for (name, hz) in [("leaving", 680.), ("landing", 110.), ("wrong", 440.)] {
        let samples = (0..8820)
            .map(|n| {
                let t = f64::from(n) / 44100.;
                let phase = std::f64::consts::TAU * hz * t * (1. - 1.9 * t);
                (phase.sin() * (1. - 5. * t).powi(3) * 18000.) as i16
            })
            .collect();
        let wav = encode_wav(&Pcm {
            sample_rate: 44100,
            channels: 1,
            samples,
        })
        .unwrap();
        fs::write(path.join(format!("{name}.wav")), wav).unwrap();
    }
}

#[test]
fn impact_audio_follows_the_round_after_launcher_loss_and_reload() {
    let proof = std::env::var_os("OPENYR_IMPACT_AUDIO_PROOF").map(PathBuf::from);
    for (name, weapon) in [("rocket", ROCKET), ("missile", SPAWNED)] {
        let rules = if name == "missile" {
            weapon.replace("[Parcel]", "[Parcel]\nAuxSound1=Departure")
        } else {
            weapon.replace("[Rocket]", "[Rocket]\nReport=Departure")
        }
        .replace("AnimList=PUFF", "AnimList=Small,PUFF")
        .replace("[Trigger]", "[Trigger]\nAnimList=Small");
        let inputs = PreferenceDirectory::new();
        fixture(&inputs.0, &rules);
        let scene = || {
            let mut a = rocket_with_art(true, ART, &rules);
            a.session.as_mut().unwrap().match_config.speed =
                yr_app::match_config::GameSpeed::Normal;
            a.center_world_at((17., 17.), (SIZE.0 - SIDEBAR_W, SIZE.1));
            a
        };
        let mut app = scene();
        let target = fire(&mut app, &rules);
        spot(&mut app, 19, 16);
        app.pending.push(Command::AssignOwner {
            id: target + 1,
            owner: OWNER_PLAYER,
        });
        let local = PreferenceDirectory::new();
        let out = proof.as_ref().unwrap_or(&local.0).join(name);
        fs::create_dir_all(&out).unwrap();
        let record = |a: &mut App, dir: &std::path::Path| {
            let mut audio = AudioScene::capture(
                inputs.0.to_str().unwrap(),
                "",
                a.session.as_ref().unwrap(),
                dir.to_str().unwrap(),
            )
            .unwrap();
            audio.set_volumes([0, 10, 0]);
            a.audio = Some(audio);
        };
        record(&mut app, &out);
        let mut restored = scene();
        let resume = PreferenceDirectory::new();
        let mut hit = None;
        let mut saved_at = None;
        for step in 0..45 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            if step == 0 {
                app.pending.push(Command::Destroy { id: target - 1 });
            }
            if step == 3 {
                saved_at = Some(s.sim.tick());
                let mut save = restored.session.take().unwrap();
                snapshot::restore(&mut save, &snapshot::encode(s).unwrap()).unwrap();
                restored.install_session(save);
                record(&mut restored, &resume.0);
            } else if step > 3 {
                restored.tick_session();
                assert_eq!(
                    s.sim.state_hash(),
                    restored.session.as_ref().unwrap().sim.state_hash()
                );
            }
            let hp = |id| s.sim.units().iter().find(|u| u.id == id).unwrap().hp;
            if hp(target) < 400 && hit.is_none() {
                assert!(hp(target + 1) < 300);
                hit = Some(s.sim.tick());
            }
            if let Some(root) = &proof {
                let frame = appearance::paint(&app);
                fs::write(
                    root.join(name).join(format!("{step:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
            }
        }
        let hit = hit.unwrap();
        for (a, dir) in [(&mut app, &out), (&mut restored, &resume.0)] {
            a.audio.take().unwrap().finish().unwrap();
            let log = fs::read_to_string(dir.join("audio-cues.tsv")).unwrap();
            println!("{name} hit={hit}\n{log}");
            assert!(!log.contains("WrongBand"));
            assert_eq!(log.matches("\tEffect\tContact\t").count(), 1, "{log}");
            assert!(log.contains(&format!("{hit}\tEffect\tContact\tlanding")));
            assert_eq!(
                log.matches("\tEffect\tDeparture\t").count(),
                usize::from(dir == &out)
            );
        }
        let pcm = |dir: &std::path::Path| {
            decode_wav(&fs::read(dir.join("audio.wav")).unwrap())
                .unwrap()
                .samples
        };
        let (whole, tail) = (pcm(&out), pcm(&resume.0));
        if name == "missile" {
            assert!(whole[2] > whole[3] && whole[3] > 0);
        }
        assert!(whole.ends_with(&tail));
        // The first four steps precede the save. The landing sample starts
        // at zero, then both channels become audible on the next frame.
        let from = (hit - saved_at.unwrap() - 1) as usize * (44_100 / 15) * 2;
        assert!(tail[..from].iter().all(|&v| v == 0));
        assert!(tail[from + 3] > tail[from + 2] && tail[from + 2] > 0);
    }
}

#[test]
fn impact_audio_keeps_simultaneous_hits_and_skips_hidden_or_unknown_sources() {
    use yr_sim::{Event, ShotOrigin};
    let rules = ROCKET.replace("AnimList=PUFF", "AnimList=Small,Silent,PUFF");
    let art = format!("{ART}[Silent]\nReport=\n");
    let mut app = rocket_with_art(true, &art, &rules);
    let session = app.session.as_mut().unwrap();
    let dir = PreferenceDirectory::new();
    fixture(&dir.0, &rules);
    let root = dir.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, "", session, root).unwrap();
    let ini = IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{rules}"));
    let parsed = yr_rules::Rules::load(&ini, &IniFile::default());
    let source = parsed.weapons.get("Rocket").unwrap().source_id();
    let impact = |weapon, damage| Event::Impact {
        target: 202,
        x: Fix::from_int(30),
        y: Fix::from_int(30),
        origin: Some(ShotOrigin {
            shooter: 201,
            weapon,
            damage,
        }),
        flight_from: None,
    };
    let events = [
        impact(Some(source), 24),
        impact(Some(source), 25),
        impact(None, 50),
        impact(Some(source.wrapping_add(1)), 50),
        impact(Some(source), 0),
        impact(Some(source), 50),
        impact(Some(source), 80),
    ];
    let visible_tick = session.sim.tick();
    assert!(session.sight().point(Fix::from_int(30), Fix::from_int(30)));
    audio.update(session, &events);
    session.sim.enable_exploration(vec![0; session.kinds.len()]);
    session.step(&[]);
    assert!(!session.sight().point(Fix::from_int(30), Fix::from_int(30)));
    audio.update(session, &events);
    audio.finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    let heard: Vec<_> = log
        .lines()
        .skip(1)
        .filter(|s| s.contains("\tEffect\t"))
        .collect();
    assert_eq!(
        heard,
        [
            format!("{visible_tick}\tEffect\tWrongBand\twrong"),
            format!("{visible_tick}\tEffect\tContact\tlanding"),
            format!("{visible_tick}\tEffect\tContact\tlanding"),
        ]
    );
}

#[test]
fn instant_impact_audio_survives_a_fatal_hit_on_the_left_of_the_field() {
    let rules = ROCKET
        .replace("Damage=80", "Damage=500")
        .replace("Image=DART", "Inviso=yes");
    let mut app = rocket_with_art(false, ART, &rules);
    let dir = PreferenceDirectory::new();
    fixture(&dir.0, &rules);
    let root = dir.0.to_str().unwrap();
    app.audio = Some(AudioScene::capture(root, "", app.session.as_ref().unwrap(), root).unwrap());
    let target = fire_between(&mut app, &rules, (18, 16), (15, 19));
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.target_pos(target).is_none());
    assert!(s.sim.projectiles().is_empty());
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert!(
        log.contains(&format!("{}\tEffect\tContact\tlanding", s.sim.tick())),
        "{log}"
    );
    let pcm = decode_wav(&fs::read(dir.0.join("audio.wav")).unwrap()).unwrap();
    assert!(pcm.samples[2] > pcm.samples[3] && pcm.samples[3] > 0);

    // Loading the impact art after contact must not replay the sound.
    let saved = snapshot::encode(s).unwrap();
    let mut copy = rocket_with_art(false, ART, &rules);
    let mut loaded = copy.session.take().unwrap();
    snapshot::restore(&mut loaded, &saved).unwrap();
    copy.install_session(loaded);
    let replay = PreferenceDirectory::new();
    copy.audio = Some(
        AudioScene::capture(
            root,
            "",
            copy.session.as_ref().unwrap(),
            replay.0.to_str().unwrap(),
        )
        .unwrap(),
    );
    copy.tick_session();
    copy.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(replay.0.join("audio-cues.tsv")).unwrap();
    assert!(!log.contains("\tEffect\tContact\t"), "{log}");
}

#[test]
fn missile_launch_audio_respects_reports_and_cancelled_releases() {
    let missile = SPAWNED.replace("[Parcel]", "[Parcel]\nAuxSound1=Departure");
    let pair = missile
        .replace(
            "Spawns=Parcel",
            "Spawns=Parcel\nSpawnsNumber=2\nSpawnRegenRate=90\nSpawnReloadRate=3",
        )
        .replace("ROF=240", "ROF=240\nBurst=2");
    let hear = |rules: &str, cancel| {
        let mut app = rocket_with_art(false, ART, rules);
        let target = fire(&mut app, rules);
        let dir = PreferenceDirectory::new();
        fixture(&dir.0, rules);
        let root = dir.0.to_str().unwrap();
        app.audio =
            Some(AudioScene::capture(root, "", app.session.as_ref().unwrap(), root).unwrap());
        app.tick_session();
        if cancel {
            app.pending.push(Command::Destroy { id: target });
        }
        for _ in 0..20 {
            app.tick_session();
        }
        app.audio.take().unwrap().finish().unwrap();
        fs::read_to_string(dir.0.join("audio-cues.tsv"))
            .unwrap()
            .lines()
            .filter(|line| line.contains("\tEffect\t"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let first = "2\tEffect\tDeparture\tleaving";
    assert_eq!(
        hear(&pair, false),
        [first, "22\tEffect\tDeparture\tleaving"]
    );
    assert_eq!(hear(&pair, true), [first]);
    let override_report = |name: &str| {
        hear(
            &missile.replace("[Rocket]", &format!("[Rocket]\nReport={name}")),
            false,
        )
    };
    assert_eq!(
        override_report("WrongBand"),
        ["2\tEffect\tWrongBand\twrong"]
    );
    assert!(override_report("").is_empty());
    assert!(hear(
        &missile.replace("MissileSpawn=yes", "MissileSpawn=no"),
        false
    )
    .is_empty());
}

#[test]
fn hidden_launcher_keeps_its_release_silent() {
    let rules = SPAWNED.replace("[Parcel]", "[Parcel]\nAuxSound1=Departure");
    let mut app = rocket_with_art(false, ART, &rules);
    let shooter = fire(&mut app, &rules) - 1;
    for command in &mut app.pending {
        if let Command::AssignOwner { id, owner } = command {
            if *id == shooter {
                *owner = yr_sim::OWNER_ENEMY;
            }
        }
    }
    let s = app.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    let dir = PreferenceDirectory::new();
    fixture(&dir.0, &rules);
    let root = dir.0.to_str().unwrap();
    app.audio = Some(AudioScene::capture(root, "", s, root).unwrap());
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.projectiles().len(), 1);
    assert!(!s
        .sight()
        .unit(s.sim.units().iter().find(|u| u.id == shooter).unwrap()));
    app.audio.take().unwrap().finish().unwrap();
    let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
    assert!(!log.contains("Departure"), "{log}");
}
