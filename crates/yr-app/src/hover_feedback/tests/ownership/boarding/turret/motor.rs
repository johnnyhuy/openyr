use super::*;
use std::fs;
use yr_app::match_config::GameSpeed;
use yr_formats::audio::decode_wav;

const ORDER: u64 = 6;
const END: u64 = 44;

fn centre(n: i32) -> Fix {
    Fix::from_int(n) + Fix::from_raw(128)
}

fn vehicle(range: i32) -> (App, u32) {
    let (mut app, id, kind, weapon) = battery_scene("no", false);
    app.session.as_mut().unwrap().match_config.speed = GameSpeed::Normal;
    for (unit, x) in [(id, 17), (id + 1, 17 + range)] {
        app.pending.extend([
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(17),
                loco: Loco::Track,
                speed: Fix::from_raw(179),
                hp: 400,
                armor: 3,
                weapon: (id == unit).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing {
                id: unit,
                facing: 192,
            },
        ]);
    }
    app.tick_session();
    (app, id)
}

#[test]
fn engine_starts_with_the_first_hull_turn_on_move_attack_move_and_pursuit() {
    let mut results = Vec::new();
    for case in ["move", "advance", "pursuit", "stop", "aim"] {
        let (mut app, id) = vehicle(if case == "aim" { 4 } else { 10 });
        let cmd = match case {
            "move" => Command::Move {
                id,
                x: centre(25),
                y: centre(17),
            },
            "advance" | "stop" => Command::AttackMove {
                id,
                x: centre(25),
                y: centre(17),
            },
            _ => Command::Attack { id, target: id + 1 },
        };
        let dir = PreferenceDirectory::new();
        let mut audio = garrison::record_with_rules(
            app.session.as_ref().unwrap(),
            &dir,
            "[MTNK]\nMoveSound=Motor\n",
        );
        audio.set_volumes([0, 10, 0]);
        app.audio = Some(audio);
        let mut travel = None;
        let output = std::env::var_os("OPENYR_MOTOR_PROOF").map(PathBuf::from);
        if let Some(path) = &output {
            fs::create_dir_all(path).unwrap();
        }
        for tick in 3..=END {
            if tick == ORDER {
                app.pending.push(cmd);
            }
            if case == "stop" && tick == ORDER + 6 {
                app.pending.push(Command::Stop { id });
            }
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.sim.tick(), tick);
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            if tick == ORDER {
                assert_eq!(u.facing, 197);
            }
            // Half a turn less 3 is 25 steps of 5. The first is the order's.
            if case == "aim" {
                assert_eq!(u.shots > 0, tick >= ORDER + 24, "tick {tick}");
            }
            if (u.x, u.y) != (centre(17), centre(17)) {
                travel.get_or_insert(tick);
            }
            if let Some(path) = output.as_ref().filter(|_| case == "advance") {
                let frame = appearance::paint(&app);
                assert!(app.object_hits.borrow().ids().contains(&id));
                println!(
                    "tick {tick} facing {} x {} hash {:016x}",
                    u.facing,
                    u.x.raw(),
                    s.sim.state_hash()
                );
                fs::write(
                    path.join(format!("frame-{tick:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
            }
        }
        app.audio.take().unwrap().finish().unwrap();
        let log = fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        let wav = fs::read(dir.0.join("audio.wav")).unwrap();
        if let Some(path) = &output {
            fs::write(path.join(format!("{case}.tsv")), &log).unwrap();
            fs::write(path.join(format!("{case}.wav")), &wav).unwrap();
        }
        let cues: Vec<_> = log
            .lines()
            .filter(|line| line.ends_with("\tEffect\tMotor\tengine"))
            .map(|line| line.split_once('\t').unwrap().0.parse::<u64>().unwrap())
            .collect();
        let pcm = decode_wav(&wav).unwrap();
        assert_eq!((pcm.sample_rate, pcm.channels), (44100, 2));
        let frames = pcm.samples.as_chunks::<2>().0;
        let per_tick = pcm.sample_rate as usize / 15;
        assert_eq!(frames.len(), per_tick * (END - 2) as usize);
        let audible: Vec<_> = frames
            .chunks_exact(per_tick)
            .enumerate()
            .filter_map(|(i, samples)| samples.iter().any(|v| *v != [0, 0]).then_some(i as u64 + 3))
            .collect();
        println!("motor {case} travel {travel:?} cues {cues:?} audible {audible:?}");
        results.push((case, travel, cues, audible));
    }
    for (case, travel, cues, audible) in results {
        assert_eq!(
            travel,
            (!matches!(case, "aim" | "stop")).then_some(ORDER + 25),
            "{case}"
        );
        if case == "aim" {
            assert!(cues.is_empty() && audible.is_empty());
        } else {
            assert_eq!(cues, [ORDER], "{case}");
            assert_eq!(audible, [ORDER, ORDER + 1, ORDER + 2], "{case}");
        }
    }
}
