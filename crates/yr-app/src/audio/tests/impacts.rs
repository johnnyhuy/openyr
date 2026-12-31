use super::*;
use std::collections::BTreeSet;
use yr_sim::{Fix, ShotOrigin};

#[test]
fn retail_impact_audio_matches_the_selected_animation_across_all_weapon_slots() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let root = dir.to_str().unwrap();
    let map = "EB1.MMX";
    let fs = AssetFs::open(&dir).unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let mut audio = SoundBank::new(fs, map, Side::Allied);
    let rules = yr_rules::Rules::load(&audio.rules, &art);
    let bank = yr_render::sprites::SpriteBank::open(root, map).unwrap();
    let session = crate::session::load(root, map, 42).unwrap();
    let mut launchers = BTreeSet::new();
    let mut reports = BTreeSet::new();
    let mut count = 0;
    let mut audible = 0;
    let mut missile_slots = 0;
    let mut launch_reports = BTreeSet::new();
    assert_eq!(rules.technos().count(), 559);
    for unit in rules.technos() {
        for name in unit.all_weapons() {
            let weapon = rules.weapons.get(name).unwrap();
            let missile = weapon.missile.is_some()
                || yr_render::LineTrail::for_weapon(&rules, &art, weapon).is_some();
            if missile {
                launchers.insert(&unit.id);
            }
            let source = weapon.source_id();
            let damage = weapon
                .missile
                .as_ref()
                .map(|m| m.damage)
                .or(weapon.damage)
                .unwrap_or(0);
            let anim = bank.impact_effect(source, damage);
            let expected = anim.as_deref().and_then(|n| art.value(n, "Report"));
            let actual = session.particle_sources.impact_report(ShotOrigin {
                shooter: 1,
                weapon: Some(source),
                damage,
            });
            assert_eq!(actual, expected, "{} {name} {anim:?}", unit.id);
            count += 1;
            if let Some(report) = actual {
                audible += 1;
                if reports.insert(report) {
                    assert!(audio.cue(report, Bus::Effect).is_some(), "{name} {report}");
                }
            }
            if missile {
                assert!(actual.is_some(), "{} {name}", unit.id);
                missile_slots += 1;
                let launch = audio
                    .rules
                    .value(name, "Report")
                    .or_else(|| session.particle_sources.launch_sound(source))
                    .map(str::to_owned);
                match launch.as_deref() {
                    None => assert!(matches!(name, "V3Cluster" | "ParaDropWeapon"), "{name}"),
                    // The installed collision event has zero volume and no samples.
                    Some("OspreyCollision") => {
                        assert_eq!(name, "ASWCollision");
                        assert!(audio.cue("OspreyCollision", Bus::Effect).is_none());
                    }
                    Some(cue) if launch_reports.insert(cue.to_owned()) => {
                        assert!(audio.cue(cue, Bus::Effect).is_some(), "{name} {cue}");
                    }
                    _ => {}
                }
                println!("RELEASE {} {name} {launch:?}", unit.id);
                println!("MISSILE {} {name} {damage} {anim:?} {actual:?}", unit.id);
            }
            match name {
                "V3Launcher" | "CruiseLauncher" | "DredLauncher" => {
                    assert_eq!(actual, Some("Explosion09"))
                }
                "105mm" | "Maverick" => assert_eq!(actual, Some("Explosion14")),
                "Medusa" | "RedEye2" => assert_eq!(actual, Some("Explosion13")),
                _ => {}
            }
        }
    }
    println!(
        "IMPACT slots={count} audible={audible} launchers={} events={reports:?}",
        launchers.len()
    );
    assert_eq!(
        (launchers.len(), missile_slots, launch_reports.len()),
        (17, 27, 14)
    );
    assert_eq!((count, audible, reports.len()), (261, 71, 9));
    // The elite V3, Dreadnought and Boomer warheads use MININUKE.
    assert!(audio.cue("ExplosionBarrel", Bus::Effect).is_some());
}

#[test]
fn retail_missile_audio_follows_the_fired_slot_and_each_release() {
    use yr_sim::{
        terrain::{Ground, Loco},
        Fix, Sim, TerrainGrid, WeaponSpec,
    };
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let root = dir.to_str().unwrap();
    let map = "EB1.MMX";
    let fs = AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let mut s = crate::session::load(root, map, 42).unwrap();
    let mut cases = Vec::new();
    for t in rules.technos() {
        for name in t.all_weapons() {
            if rules.weapons.get(name).unwrap().missile.is_some() {
                cases.push((t.id.as_str(), false));
            }
        }
    }
    cases.sort();
    assert_eq!(
        cases,
        [
            ("BSUB", false),
            ("DRED", false),
            ("V3", false),
            ("VLAD", false)
        ]
    );
    cases.push(("BSUB", true));
    for (id, water) in cases {
        let (report, count) = match (id, water) {
            ("V3", _) => ("V3Attack", 1),
            ("BSUB", true) => ("BoomerAttack2", 2),
            ("BSUB", false) => ("BoomerAttack1", 2),
            _ => ("DreadnoughtAttack", 2),
        };
        let mut sim = Sim::new(17);
        let mut grid = TerrainGrid::new(0, 0, 20, 8);
        let x = if water { 6 } else { 11 };
        if id != "V3" {
            grid.cell_mut(2, 2).unwrap().ground = Ground::Water;
        }
        if water {
            grid.cell_mut(x, 2).unwrap().ground = Ground::Water;
        }
        sim.set_terrain(grid);
        s.kinds = vec![id.into(), "MTNK".into()];
        sim.configure_launchers(&s.kinds, &rules);
        sim.configure_minimum_ranges(&s.kinds, &rules);
        sim.configure_bursts(&s.kinds, &rules);
        sim.configure_target_rules(&s.kinds, &rules);
        s.sim = sim;
        let spawn = |kind, x, loco, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(2),
            loco,
            speed: Fix::ZERO,
            hp: 4000,
            armor: 4,
            weapon,
        };
        let primary = rules.techno(id).unwrap().primary.as_deref().unwrap();
        let ground = Loco::Track;
        let start = [
            spawn(
                0,
                2,
                if id == "V3" { ground } else { Loco::Ship },
                WeaponSpec::trigger(&rules, primary),
            ),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn(
                1,
                i32::from(x),
                if water { Loco::Ship } else { ground },
                None,
            ),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
        ];
        s.sim.step(&start);
        s.sim.drain_events();
        let capture = CaptureDir::new();
        let mut audio = AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        let orders = [Command::Attack { id: 1, target: 2 }];
        let advance = Command::AttackMove {
            id: 1,
            x: Fix::from_int(11),
            y: Fix::from_int(2),
        };
        audio.commands(&s, &[orders[0], advance]);
        if id == "BSUB" && !water {
            for fallback in [false, true] {
                let dir = CaptureDir::new();
                let mut other =
                    AudioScene::capture(root, map, &s, dir.0.to_str().unwrap()).unwrap();
                if fallback {
                    other.bank.rules =
                        yr_formats::IniFile::parse("[BSUB]\nVoiceAttack=BoomerAttackWaterCommand");
                    other.commands(&s, &orders);
                } else {
                    other.commands(&s, &[advance]);
                }
                other.finish().unwrap();
                let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
                assert!(
                    log.contains("\tResponse\tBoomerAttackWaterCommand\t"),
                    "{log}"
                );
            }
        }
        let mut releases = Vec::new();
        let mut impacts = Vec::new();
        for step in 0..200 {
            let remove = [Command::Destroy { id: 1 }];
            s.sim.step(match step {
                0 => &orders,
                4 => &remove,
                _ => &[],
            });
            let events = s.sim.drain_events();
            for e in &events {
                match e {
                    Event::Fired { shooter: 1, .. } => releases.push(s.sim.tick()),
                    Event::Impact { target: 2, .. } => impacts.push(s.sim.tick()),
                    _ => {}
                }
            }
            audio.update(&s, &events);
            if step >= 4 && s.sim.projectiles().is_empty() {
                break;
            }
        }
        audio.finish().unwrap();
        assert_eq!(releases.len(), count, "{id} {water}");
        assert_eq!(impacts.len(), count, "{id} {water}");
        let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
        let ticks = |bus: &str, name: &str| {
            log.lines()
                .filter_map(|line| {
                    let mut v = line.split('\t');
                    let tick = v.next()?.parse::<u64>().ok()?;
                    (v.next()? == bus && v.next()? == name).then_some(tick)
                })
                .collect::<Vec<_>>()
        };
        println!("LAUNCH {id} {report} {releases:?} hits={impacts:?}");
        assert_eq!(ticks("Effect", report), releases, "{id} {log}");
        if id == "BSUB" {
            let (expected, reject) = if water {
                ("BoomerAttackWaterCommand", "BoomerAttackLandCommand")
            } else {
                ("BoomerAttackLandCommand", "BoomerAttackWaterCommand")
            };
            assert_eq!(log.matches("\tResponse\t").count(), 1);
            assert_eq!(ticks("Response", expected), [1], "{id} {log}");
            assert!(ticks("Response", reject).is_empty());
        }
        if !water {
            assert_eq!(ticks("Effect", "Explosion09"), impacts, "{id} {log}");
        }
    }
}

#[test]
fn split_impacts_play_the_split_weapons_report_at_the_split_target() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).unwrap()));
    let rules = yr_rules::Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let session = crate::session::load(root, "EB1.MMX", 42).unwrap();
    let origin = |name: &str| {
        let w = yr_sim::WeaponSpec::from_rules(&rules, name).unwrap();
        ShotOrigin {
            shooter: 1,
            weapon: w.source,
            damage: w.damage,
        }
    };
    // Read from the installed rules by hand: TeslaFragment reports
    // TeslaCoilAttack, the comet fragments report nothing of their own.
    assert_eq!(
        session
            .particle_sources
            .weapon_report(origin("TeslaFragment")),
        Some("TeslaCoilAttack")
    );
    assert_eq!(
        session
            .particle_sources
            .weapon_report(origin("CometFragment")),
        None
    );
    let tesla = origin("TeslaFragment");
    let Some(unit) = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER)
    else {
        eprintln!("skip: no player unit in the opening");
        return;
    };
    let (target, x, y) = (unit.id, unit.x, unit.y);
    // A split where the player has no sight stays silent.
    let hidden = CaptureDir::new();
    let mut audio =
        AudioScene::capture(root, "EB1.MMX", &session, hidden.0.to_str().unwrap()).unwrap();
    audio.update(
        &session,
        &[Event::SplitImpact {
            target,
            x: Fix::from_int(200),
            y: Fix::from_int(200),
            from: (Fix::from_int(199), Fix::from_int(200)),
            origin: Some(tesla),
        }],
    );
    audio.finish().unwrap();
    let log = std::fs::read_to_string(hidden.0.join("audio-cues.tsv")).unwrap();
    assert!(!log.contains("TeslaCoilAttack"), "hidden split: {log}");
    let capture = CaptureDir::new();
    let mut audio =
        AudioScene::capture(root, "EB1.MMX", &session, capture.0.to_str().unwrap()).unwrap();
    audio.update(
        &session,
        &[Event::SplitImpact {
            target,
            x,
            y,
            from: (x, y),
            origin: Some(tesla),
        }],
    );
    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(log.contains("TeslaCoilAttack"), "{log}");
}
