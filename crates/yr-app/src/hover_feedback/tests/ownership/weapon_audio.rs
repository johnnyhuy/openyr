use super::*;
use crate::menu_flow::Scratch;
use yr_app::audio::AudioScene;
use yr_app::snapshot;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};
use yr_sim::{terrain::Loco, Event, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};

#[test]
fn weapon_reports_follow_sight_and_keep_visible_shots_from_reaped_units() {
    let root = Scratch::new();
    let mut session = session();
    let report_kind = &session.kinds[0];
    std::fs::write(
        root.0.join("RULESMD.INI"),
        format!("[{report_kind}]\nPrimary=FixtureWeapon\n[FixtureWeapon]\nReport=FixtureShot\n"),
    )
    .unwrap();
    std::fs::write(root.0.join("SOUNDMD.INI"), "[FixtureShot]\nSounds=shot\n").unwrap();
    let sample = encode_wav(&Pcm {
        sample_rate: 44_100,
        channels: 1,
        samples: vec![12_000; 80],
    })
    .unwrap();
    std::fs::write(root.0.join("SHOT.WAV"), sample).unwrap();

    let weapon = WeaponSpec {
        source: None,
        damage: 5,
        rof_ticks: 1,
        range: Fix::ONE,
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; 11],
    };
    let spawn = |id, kind, owner, (x, y), weapon| {
        [
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon,
            },
            Command::AssignOwner { id, owner },
        ]
    };
    let shooter = session.sim.next_id_peek();
    let target = shooter + 1;
    let mut setup = spawn(shooter, 0, OWNER_ENEMY, (3, 3), Some(weapon)).to_vec();
    setup.extend(spawn(target, 1, OWNER_NEUTRAL, (4, 3), None));
    session.sim.step(&setup);
    session.sim.drain_events();
    let initial = snapshot::encode(&session).unwrap();

    for (mode, tracked, fog) in [
        ("legacy", false, true),
        ("sight", true, true),
        ("scouted", true, false),
    ] {
        session.explored_terrain_fog = fog;
        snapshot::restore(&mut session, &initial).unwrap();
        if tracked {
            session.sim.enable_exploration(vec![2; session.kinds.len()]);
        }
        let capture = root.0.join(mode);
        std::fs::create_dir(&capture).unwrap();
        let mut audio = AudioScene::capture(
            root.0.to_str().unwrap(),
            "",
            &session,
            capture.to_str().unwrap(),
        )
        .unwrap();
        let scout = session.sim.next_id_peek();
        let mut armed_ticks = Vec::new();
        for phase in [
            "unexplored",
            "scouted",
            "lost-sight",
            "scouted-again",
            "reaped",
        ] {
            let commands = match phase {
                "unexplored" => vec![Command::Attack {
                    id: shooter,
                    target,
                }],
                "scouted" => spawn(scout, 1, OWNER_PLAYER, (2, 3), None).to_vec(),
                "lost-sight" => vec![Command::Remove { id: scout }],
                "scouted-again" => spawn(scout + 1, 1, OWNER_PLAYER, (2, 3), None).to_vec(),
                "reaped" => {
                    let finisher = session.sim.next_id_peek();
                    let mut commands =
                        spawn(finisher, 1, OWNER_PLAYER, (3, 4), Some(weapon)).to_vec();
                    commands.extend([
                        Command::SetMapUnitHealth {
                            id: shooter,
                            health: 0,
                        },
                        Command::Attack {
                            id: finisher,
                            target: shooter,
                        },
                    ]);
                    commands
                }
                _ => unreachable!(),
            };
            session.sim.step(&commands);
            let events = session.sim.drain_events();
            assert!(
                events.contains(&Event::Fired {
                    follow_up: false,
                    elite: false,
                    secondary: false,
                    mode: None,
                    shooter,
                    target
                }),
                "{phase}: {events:?}"
            );
            if phase == "reaped" {
                assert!(events.contains(&Event::Died { id: shooter }));
                assert!(session.sim.target_pos(shooter).is_none());
            }
            let before = snapshot::encode(&session).unwrap();
            let tick = session.sim.tick();
            audio.update(&session, &events);
            assert_eq!(snapshot::encode(&session).unwrap(), before);
            let audible = !tracked
                || (!fog && phase == "lost-sight")
                || matches!(phase, "scouted" | "scouted-again" | "reaped");
            if audible {
                armed_ticks.push(tick);
            }
        }
        let owned = session.sim.next_id_peek();
        let mut commands = spawn(owned, 0, OWNER_PLAYER, (4, 2), Some(weapon)).to_vec();
        commands.push(Command::Attack { id: owned, target });
        session.sim.step(&commands);
        let events = session.sim.drain_events();
        assert!(events.contains(&Event::Fired {
            follow_up: false,
            elite: false,
            secondary: false,
            mode: None,
            shooter: owned,
            target
        }));
        let saved = snapshot::encode(&session).unwrap();
        audio.update(&session, &events);
        assert_eq!(snapshot::encode(&session).unwrap(), saved);
        armed_ticks.push(session.sim.tick());
        audio.finish().unwrap();
        let cues = std::fs::read_to_string(capture.join("audio-cues.tsv")).unwrap();
        let reports: Vec<_> = cues.lines().skip(1).collect();
        let expected: Vec<_> = armed_ticks
            .iter()
            .map(|tick| format!("{tick}\tEffect\tFixtureShot\tshot"))
            .collect();
        assert_eq!(reports, expected, "tracked={tracked}");
        let wav = std::fs::read(capture.join("audio.wav")).unwrap();
        let pcm = decode_wav(&wav).unwrap();
        let tick_samples = 2 * (44_100 / session.match_config.speed.ticks_per_second() as usize);
        assert_eq!(pcm.samples.len(), 6 * tick_samples);
        let actual: Vec<_> = pcm
            .samples
            .chunks_exact(tick_samples)
            .map(|tick| tick.iter().any(|&sample| sample != 0))
            .collect();
        let expected = if tracked {
            [false, true, !fog, true, true, true]
        } else {
            [true; 6]
        };
        assert_eq!(actual, expected, "tracked={tracked}");
        println!("Tracked sight {tracked}. All six ticks fired. Signal by tick {actual:?}. Snapshot bytes stayed identical across audio updates.");
        if let Some(out) = std::env::var_os("OPENYR_WEAPON_SIGHT_PROOF") {
            let out = PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(format!("{mode}.wav")), wav).unwrap();
            std::fs::write(out.join(format!("{mode}-cues.tsv")), cues).unwrap();
        }
    }
}
