use super::*;
use yr_sim::{Event, WeaponSpec};

fn workshop() -> Session {
    let mut s = session_with_rules(
        "",
        "[InfantryTypes]\n1=RUNNER\n[RUNNER]\nEngineer=yes\nSize=1\nIFVMode=3\n\
        Owner=Americans\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\n\
        [MTNK]\nSize=3\nPassengers=1\nSizeLimit=1\nGunner=yes\nWeaponCount=4\nWeapon4=Tool\n\
        [Tool]\nDamage=-20\nRange=1.5\nROF=5\nWarhead=Fix\n\
        [Fix]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
    );
    s.sim.set_ai(None);
    s
}

#[test]
fn gunner_hover_click_approach_and_repair_continue_after_reload() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank()));
    let mut s = workshop();
    let host = garrison::spawn(&mut s, "MTNK", 18, 13, Loco::Track);
    let target = garrison::spawn(&mut s, "MTNK", 18, 18, Loco::Track);
    let id = garrison::spawn(&mut s, "RUNNER", 15, 14, Loco::Foot);
    s.step(&[Command::SetMapUnitHealth {
        id: target,
        health: 64,
    }]);
    app.session = Some(s);
    app.selected = [id].into();
    point_at(&mut app, host, SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    capture(&app, "tool-board");
    click(&mut app);
    for _ in 0..40 {
        app.tick_session();
        if app.session.as_ref().unwrap().sim.is_repair_carrier(host) {
            break;
        }
    }
    app.selected = [host].into();
    assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
    point_at(&mut app, target, SIZE);
    app.shift = true;
    assert_eq!(app.cursor_kind(SIZE), Kind::Select);
    app.shift = false;
    assert_eq!(app.cursor_kind(SIZE), Kind::EngineerRepair);
    assert_eq!(app.hover_target(SIZE).unwrap().id, target);
    capture(&app, "tool-ready");
    click(&mut app);
    assert_eq!(app.pending, [Command::RepairVehicle { id: host, target }]);
    let mut levels = Vec::new();
    for i in 0..50 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
        let first_repair = levels.len() == 1 && hp > 25;
        if levels.last() != Some(&hp) {
            levels.push(hp);
            println!(
                "tick {} target HP {hp} cursor {:?}",
                s.sim.tick(),
                app.cursor_kind(SIZE)
            );
        }
        capture(&app, &format!("tool-{i:02}"));
        if first_repair {
            let mut fresh = workshop();
            snapshot::restore(&mut fresh, &snapshot::encode(s).unwrap()).unwrap();
            app.session = Some(fresh);
        }
        if hp == 100 {
            break;
        }
    }
    assert_eq!(levels, [25, 45, 65, 85, 100]);
    assert_eq!(app.cursor_kind(SIZE), Kind::NoVehicleRepair);
    assert_eq!(app.cursor_kind(SIZE).frame(0), 99);
    click(&mut app);
    assert!(app.pending.is_empty());
    assert_eq!(app.selected, [host].into());
}

#[test]
fn retail_gunner_uses_the_loaded_weapon_and_report() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let fs = AssetFs::open(&dir).unwrap();
    let ini = IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    let rules = yr_rules::Rules::load(&ini, &IniFile::default());
    let vehicle = rules.techno("FV").unwrap();
    let speed = Fix::from_raw((vehicle.speed.unwrap() * 256 / 10) as i32);
    let primary = WeaponSpec::from_rules(&rules, "HoverMissile").unwrap();
    for (passenger, mode, name, report) in [
        ("E1", 2, "CRM60", "IFVAttackGround"),
        ("ENGINEER", 1, "RepairBullet", "IFVRepair"),
        ("GGI", 16, "CRMissileLauncher", "GuardianGIDeployedAttack"),
    ] {
        let mut s = mobile_opening::match_on_map(root, map, Country::America, 10);
        s.sim.set_ai(None);
        let (x, y) = clear_boarding_area(&s);
        let kind = s.kinds.iter().position(|k| k == "FV").unwrap() as u16;
        let host = s.sim.next_id_peek();
        let target = host + 1;
        let range = if passenger == "GGI" { 8 } else { 5 };
        for (id, px) in [(host, x - 2), (target, x - 2 + range)] {
            s.step(&[
                Command::Spawn {
                    kind,
                    x: Fix::from_int(px),
                    y: Fix::from_int(y),
                    loco: Loco::Track,
                    speed,
                    hp: 200,
                    armor: 3,
                    weapon: (id == host).then_some(primary),
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
                Command::SetMapUnitFacing { id, facing: 64 },
            ]);
        }
        let id = garrison::spawn(&mut s, passenger, x - 3, y, Loco::Foot);
        let target_hp = |s: &Session| s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
        let active = |s: &Session| {
            s.sim
                .unit_weapon(s.sim.units().iter().find(|u| u.id == host).unwrap())
                .unwrap()
        };
        assert_eq!(active(&s), primary);
        s.step(&[Command::Board { id, carrier: host }]);
        assert_eq!(
            active(&s),
            WeaponSpec::from_rules(&rules, name).unwrap(),
            "{passenger}"
        );
        let repair = mode == 1;
        let command = if repair {
            s.step(&[Command::SetMapUnitHealth {
                id: target,
                health: 64,
            }]);
            Command::RepairVehicle { id: host, target }
        } else {
            s.step(&[Command::AssignOwner {
                id: target,
                owner: yr_sim::OWNER_NEUTRAL,
            }]);
            Command::Attack { id: host, target }
        };
        let capture = crate::menu_flow::Scratch::new();
        let mut audio =
            yr_app::audio::AudioScene::capture(root, map, &s, capture.0.to_str().unwrap()).unwrap();
        s.sim.drain_events();
        let mut fired = vec![];
        let mut follow_ups = vec![];
        let paired = passenger == "GGI";
        for step in 0..260 {
            s.step(if step == 0 {
                std::slice::from_ref(&command)
            } else {
                &[]
            });
            if paired && step == 16 {
                let (shots, lines) = s.flight_layer();
                assert_eq!(lines.len(), 32);
                assert_eq!(shots.len(), 2);
                assert_ne!(shots[0].position, shots[1].position);
                for shot in &shots {
                    let mut tips = lines.iter().filter(|line| {
                        line.born == s.sim.tick()
                            && line.shooter == Some(host)
                            && line.source == shot.source
                            && line.to == shot.position
                    });
                    assert_eq!(shot.offset, tips.next().unwrap().offsets[1]);
                    assert!(tips.next().is_none());
                    assert_ne!(shot.offset, (0., 0.));
                }
            }
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            if paired && step < 2 {
                let mut loaded = mobile_opening::match_on_map(root, map, Country::America, 10);
                snapshot::restore(&mut loaded, &snapshot::encode(&s).unwrap()).unwrap();
                assert_eq!(loaded.sim.state_hash(), s.sim.state_hash());
            }
            if step == 0 {
                if let Some(path) = std::env::var_os("OPENYR_GUNNER_PRIVATE") {
                    let path = PathBuf::from(path);
                    std::fs::create_dir_all(&path).unwrap();
                    snapshot::save(&s, &path.join(format!("{passenger}.oyrsave"))).unwrap();
                }
            }
            let shot = |follow_up| Event::Fired {
                follow_up,
                elite: false,
                secondary: false,
                shooter: host,
                target,
                mode: Some(mode),
            };
            if events.contains(&shot(true)) {
                follow_ups.push(s.sim.tick());
            }
            if events.contains(&shot(false)) {
                fired.push(s.sim.tick());
                if fired.len() == if repair { 3 } else { 2 } {
                    break;
                }
            }
        }
        audio.finish().unwrap();
        let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
        let reports = cues.lines().filter(|line| line.contains(report)).count();
        assert_eq!(
            reports,
            fired.len() + follow_ups.len(),
            "{passenger} {cues}"
        );
        assert!(!cues.contains("SeawolfAttack"), "{passenger} {cues}");
        println!(
            "{passenger} {name} {report} ticks {fired:?} follow-ups {follow_ups:?} cues {reports} HP {}",
            target_hp(&s)
        );
        assert_eq!(fired.len(), if repair { 3 } else { 2 });
        if paired {
            assert_eq!(follow_ups, [fired[0] + 1]);
        } else {
            assert!(follow_ups.is_empty());
        }
        assert!(fired
            .windows(2)
            .all(|p| p[1] - p[0] == u64::from(active(&s).rof_ticks) + u64::from(paired)));
        if repair {
            assert_eq!(target_hp(&s), 200);
        } else {
            assert!(target_hp(&s) < 200);
        }
        s.step(&[Command::Unload { id: host }]);
        for _ in 0..45 {
            s.step(&[]);
        }
        assert!(s.sim.passengers(host).is_empty());
        assert_eq!(active(&s), primary);
    }
}
