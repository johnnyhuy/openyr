//! Retail duel: two Rhino tanks (HTNK) fight with rules-derived data;
//! the kill must take exactly the rules-predicted number of shots.
//! Uses `OPENYR_GAMEDIR` or the optional standard home install.
use std::path::PathBuf;
use yr_rules::Rules;
use yr_sim::combat::WeaponSpec;
use yr_sim::{Command, Event, Fix, Sim};

/// Retail install from the configured directory, or the local home copy.
/// An explicit path must never turn a missing install into a pass.
fn retail_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let dir =
        PathBuf::from(std::env::var("HOME").ok()?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}

#[test]
fn rhino_duel_matches_rules_prediction() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let htnk = rules.techno("HTNK").expect("HTNK exists");
    let strength = htnk.strength.expect("strength");
    let armor_idx = yr_rules::Armor::ALL
        .iter()
        .position(|a| *a == htnk.armor.unwrap())
        .unwrap() as u8;
    let primary = htnk.primary.as_deref().expect("Rhino primary");
    assert_eq!(primary, "120mm");
    let spec = WeaponSpec::from_rules(&rules, primary).expect("Rhino primary resolves");
    assert_eq!(spec.damage, 90);
    let per_shot = spec.damage_against(armor_idx);
    assert_eq!(per_shot, 90, "120mm hurts heavy armour");
    let expected_shots = (strength + per_shot - 1) / per_shot;

    let spawn = |x: i32, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::ZERO,
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::ZERO,
        hp: strength,
        armor: armor_idx,
        weapon,
    };
    let mut sim = Sim::new(9);
    sim.step(&[
        spawn(0, Some(spec)),
        spawn(4, None),
        Command::Attack { id: 1, target: 2 },
    ]);
    let mut died = false;
    for _ in 0..20_000 {
        sim.step(&[]);
        if sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Died { id: 2 }))
        {
            died = true;
            break;
        }
    }
    assert!(died, "rhino eventually dies");
    assert_eq!(sim.units().len(), 1);
    assert_eq!(
        i64::from(sim.units()[0].shots),
        expected_shots,
        "kill took the predicted shots"
    );
    println!("HTNK duel with {primary}: {per_shot} dmg/shot, {expected_shots} shots as predicted");
}

#[test]
fn retail_rules_distinguish_cannon_flight_from_invisible_infantry_hits() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = |n| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).unwrap()));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    for (id, expected_primary, damage, arrival) in [
        ("MTNK", "105mm", 65, 7),
        ("HTNK", "120mm", 90, 7),
        ("E1", "M60", 15, 1),
    ] {
        let t = rules.techno(id).unwrap();
        let primary = t.primary.as_deref().unwrap();
        assert_eq!(primary, expected_primary);
        let weapon = WeaponSpec::from_rules(&rules, primary).unwrap();
        assert_eq!(weapon.damage, damage);
        assert_eq!(
            weapon.projectile_speed.raw(),
            if id == "E1" { 0 } else { 160 }
        );
        let spawn = |x, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon,
        };
        let mut sim = Sim::new(42);
        sim.step(&[
            spawn(0, Some(weapon)),
            spawn(4, None),
            Command::Attack { id: 1, target: 2 },
        ]);
        for tick in 1..=arrival {
            let events = sim.drain_events();
            assert_eq!(
                events.iter().any(|e| matches!(e, Event::Fired { .. })),
                tick == 1
            );
            assert_eq!(
                events.iter().any(|e| matches!(e, Event::Impact { .. })),
                tick == arrival,
                "{id} at tick {tick}"
            );
            if tick != arrival {
                assert_eq!(sim.units()[1].hp, 1000);
                assert_eq!(sim.projectiles().len(), 1);
                assert_eq!(sim.projectiles()[0].x.raw(), 160 * tick);
                let mut loaded = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
                loaded.step(&[]);
                sim.step(&[]);
                assert_eq!(loaded.state_hash(), sim.state_hash());
                assert_eq!(loaded.save_bytes().unwrap(), sim.save_bytes().unwrap());
            }
        }
        assert_eq!(sim.units()[1].hp, 1000 - weapon.damage_against(0));
        println!(
            "Retail {id}/{primary}: launch 1, arrival {arrival}, raw speed {}, delivered damage {}",
            weapon.projectile_speed.raw(),
            weapon.damage_against(0)
        );
    }
}

#[test]
fn retail_garrison_damage_and_reload_follow_each_occupant() {
    use yr_sim::{
        terrain::Loco, GarrisonType, Role, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
    };
    let Some(dir) = retail_directory() else {
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = |n| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).unwrap()));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    for (kind, damage, interval) in [("E1", 36, 13), ("E2", 24, 17), ("INIT", 75, 13)] {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        sim.configure_garrisons(vec![
            GarrisonType::Building(1),
            GarrisonType::Infantry,
            GarrisonType::Ineligible,
        ]);
        sim.configure_garrison_fire(&["CATEXS07".into(), kind.into(), "Other".into()], &rules);
        let spawn = |kind, x| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(8),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 500,
            armor: 0,
            weapon: None,
        };
        sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 8,
                y: 8,
                w: 3,
                h: 3,
                hp: 100,
                armor: 0,
                power: 0,
                owner: OWNER_NEUTRAL,
                role: Role::Combat,
            },
            spawn(1, 7),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
            spawn(2, 16),
            Command::AssignOwner {
                id: 3,
                owner: OWNER_ENEMY,
            },
            Command::EnterBuilding { id: 2, building: 1 },
        ]);
        let remaining = |sim: &Sim| sim.units().iter().find(|u| u.id == 3).unwrap().hp;
        assert_eq!(remaining(&sim), 500 - damage, "{kind}");
        for _ in 1..interval {
            sim.step(&[]);
        }
        assert_eq!(remaining(&sim), 500 - damage);
        sim.step(&[]);
        assert_eq!(remaining(&sim), 500 - 2 * damage);
        assert_eq!(sim.occupants(1)[0].shots, 2);
    }
}

#[test]
fn retail_projectile_bursts_include_the_passenger_selected_missile() {
    use yr_sim::{terrain::Loco, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let kind = |name: &str| kinds.iter().position(|s| s == name).unwrap() as u16;
    let mut base = Sim::new(99);
    base.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    base.configure_transports(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_launchers(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    let mut active = Vec::new();
    for t in rules.technos() {
        let k = kind(&t.id);
        for (mode, secondary) in [(None, false), (None, true)]
            .into_iter()
            .chain(t.weapons.keys().map(|&m| (Some(m), false)))
        {
            if base.has_projectile_burst(k, mode, secondary, false) {
                active.push((t.id.as_str(), mode, secondary));
            }
        }
    }
    active.sort();
    assert_eq!(
        active,
        [
            ("APOC", None, false),
            ("APOC", None, true),
            ("BPLN", None, false),
            ("BSUB", None, false),
            ("CAOUTP", None, false),
            ("FV", None, false),
            ("FV", Some(0), false),
            ("FV", Some(16), false),
        ]
    );
    let spawn = |k, x, loco, weapon| Command::Spawn {
        kind: kind(k),
        x: Fix::from_int(x),
        y: Fix::from_int(10),
        loco,
        speed: Fix::ONE,
        hp: 4000,
        armor: 3,
        weapon,
    };
    for (name, crew, slot, weapon) in [
        ("FV", false, None, "HoverMissile"),
        ("FV", true, Some(16), "CRMissileLauncher"),
        ("APOC", false, None, "120mmx"),
        ("BPLN", false, None, "Maverick3"),
    ] {
        let mut sim = base.clone();
        let primary = rules.techno(name).unwrap().primary.as_deref().unwrap();
        sim.step(&[
            spawn(name, 10, Loco::Track, WeaponSpec::trigger(&rules, primary)),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn("MTNK", 14, Loco::Track, None),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
        ]);
        if crew {
            sim.step(&[
                spawn("GGI", 9, Loco::Foot, None),
                Command::AssignOwner {
                    id: 3,
                    owner: OWNER_PLAYER,
                },
                Command::Board { id: 3, carrier: 1 },
            ]);
            assert_eq!(sim.passengers(1).len(), 1);
        }
        let spec = WeaponSpec::from_rules(&rules, weapon).unwrap();
        assert_eq!(sim.unit_weapon(&sim.units()[0]), Some(spec));
        sim.step(&[Command::Attack { id: 1, target: 2 }]);
        assert_eq!(sim.projectiles().len(), 1);
        let mut sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        sim.step(&[]);
        assert!(sim
            .drain_events()
            .iter()
            .any(|e| matches!(e,Event::Fired{shooter:1,follow_up:true,mode,..} if *mode==slot)));
        assert_eq!(sim.projectiles().len(), 2);
        assert!(sim
            .projectiles()
            .iter()
            .all(|p| p.origin.unwrap().weapon == spec.source));
        for _ in 1..spec.rof_ticks {
            sim.step(&[]);
        }
        assert_eq!(sim.units()[0].shots, 2);
        assert_eq!(sim.units()[1].hp, 4000 - 2 * spec.damage_against(3));
        sim.step(&[]);
        assert_eq!(sim.units()[0].shots, 3);
    }
}

#[test]
fn retail_blast_edges_follow_the_fired_payload_after_shooter_loss() {
    use yr_sim::{terrain::Loco, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    // Distances are whole leptons. BPLN has no spread, so probe one lepton away.
    for (id, crew, range, edge, direct, nearby) in [
        ("V3", false, 9, 256, 140, 35),
        ("DRED", false, 9, 384, 240, 60),
        ("VLAD", false, 9, 384, 240, 60),
        ("BSUB", false, 9, 384, 160, 40),
        ("FV", false, 4, 128, 17, 8),
        ("FV", true, 4, 128, 15, 7),
        ("APOC", false, 4, 76, 100, 50),
        ("ORCA", false, 4, 102, 150, 150),
        ("BEAG", false, 4, 102, 200, 200),
        ("BPLN", false, 4, 1, 750, 0),
    ] {
        let kinds = [id.into(), "MTNK".into(), "GGI".into()];
        let mut sim = Sim::new(17);
        sim.set_terrain(TerrainGrid::new(0, 0, 18, 8));
        sim.configure_transports(&kinds, &rules);
        sim.configure_minimum_ranges(&kinds, &rules);
        sim.configure_launchers(&kinds, &rules);
        sim.configure_bursts(&kinds, &rules);
        sim.configure_blasts(&kinds, &rules);
        let spawn = |kind, x, loco, weapon| Command::Spawn {
            kind,
            x,
            y: Fix::from_int(2),
            loco,
            speed: Fix::ONE,
            hp: 1000,
            armor: 4,
            weapon,
        };
        let trigger =
            WeaponSpec::trigger(&rules, rules.techno(id).unwrap().primary.as_ref().unwrap())
                .unwrap();
        let to = Fix::from_int(2 + range);
        sim.step(&[
            spawn(0, Fix::from_int(2), Loco::Track, Some(trigger)),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn(1, to, Loco::Track, None),
            spawn(1, to + Fix::from_raw(edge), Loco::Track, None),
            spawn(1, to + Fix::from_raw(edge + 1), Loco::Track, None),
        ]);
        if crew {
            sim.step(&[
                spawn(2, Fix::ONE, Loco::Foot, None),
                Command::AssignOwner {
                    id: 5,
                    owner: OWNER_PLAYER,
                },
                Command::Board { id: 5, carrier: 1 },
            ]);
            assert_eq!(sim.passengers(1).len(), 1);
        }
        sim.step(&[Command::Attack { id: 1, target: 2 }]);
        assert_eq!(sim.projectiles().len(), 1, "{id}");
        sim.step(&[Command::Destroy { id: 1 }]);
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for _ in 0..200 {
            if copy.projectiles().is_empty() {
                break;
            }
            copy.step(&[]);
            sim.step(&[]);
        }
        assert_eq!(sim.state_hash(), copy.state_hash());
        assert!(copy.projectiles().is_empty());
        let losses = [2, 3, 4].map(|n| 1000 - copy.units().iter().find(|u| u.id == n).unwrap().hp);
        println!("BLAST {id} crew={crew} edge={edge} losses={losses:?}");
        assert_eq!(losses, [direct, nearby, 0], "{id} crew={crew}");
    }
}

#[test]
fn retail_air_selection_uses_only_dedicated_secondary_weapons() {
    use yr_sim::terrain::Loco;
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    assert_eq!(kinds.len(), 559);
    let mut base = Sim::new(1);
    base.configure_target_rules(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_launchers(&kinds, &rules);
    let mut switched = Vec::new();
    let mut tested = 0;
    for (i, id) in kinds.iter().enumerate() {
        let tech = rules.techno(id).unwrap();
        let Some(primary) = tech
            .primary
            .as_deref()
            .and_then(|name| WeaponSpec::trigger(&rules, name))
            .filter(|p| p.damage > 0)
        else {
            continue;
        };
        let mut sim = base.clone();
        let spawn = |x, loco, weapon| Command::Spawn {
            kind: i as u16,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco,
            speed: Fix::ZERO,
            hp: 2000,
            armor: 4,
            weapon,
        };
        sim.step(&[
            spawn(1, Loco::Track, Some(primary)),
            spawn(4, Loco::Fly, None),
            spawn(4, Loco::Track, None),
        ]);
        let shooter = &sim.units()[0];
        let air = sim.can_attack_target(shooter, 2);
        let ground = sim.can_attack_target(shooter, 3);
        tested += 1;
        match id.as_str() {
            "GGI" | "MTNK" | "HTNK" | "V3" | "DRED" | "VLAD" | "BSUB" | "BEAG" | "ORCA"
            | "BPLN" => assert_eq!((air, ground), (false, true), "{id}"),
            "NASAM" | "NAFLAK" | "AEGIS" => assert_eq!((air, ground), (true, false), "{id}"),
            "FV" | "JUMPJET" | "CAOUTP" => assert!(air && ground, "{id}"),
            _ => {}
        }
        sim.step(&[Command::Attack { id: 1, target: 2 }]);
        let secondary = sim.drain_events().iter().any(|e| {
            matches!(
                e,
                Event::Fired {
                    shooter: 1,
                    secondary: true,
                    ..
                }
            )
        });
        if !air {
            assert_eq!(sim.units()[0].attack, None, "{id}");
            assert_eq!(sim.units()[0].shots, 0, "{id}");
        }
        if secondary {
            let name = tech.secondary.as_deref().unwrap();
            let spec = WeaponSpec::from_rules(&rules, name).unwrap();
            assert_eq!(sim.units()[0].cooldown, spec.rof_ticks);
            if spec.projectile_speed > Fix::ZERO {
                assert_eq!(sim.projectiles()[0].origin.unwrap().weapon, spec.source);
            }
            switched.push((id.as_str(), name));
        }
    }
    switched.sort();
    println!(
        "TARGET types={} armed={tested} secondary={switched:?}",
        kinds.len()
    );
    assert_eq!(
        switched,
        [
            ("APOC", "MammothTusk"),
            ("FLAKT", "FlakGuyAAGun"),
            ("HTK", "FlakTrackAAGun"),
            ("HYD", "FlakWeapon"),
            ("YTNK", "AAGattling")
        ]
    );
}

#[test]
fn retail_travelling_defences_fire_from_real_buildings() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let mut base = Sim::new(42);
    base.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    base.configure_target_rules(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_defences(&kinds, &rules);
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let site = |kind, x, power| Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    };
    for (name, weapon, air, land, shots) in [
        ("NASAM", "RedEye2", true, false, 1),
        ("CAOUTP", "HoverMissile", true, true, 2),
        ("GTGCAN", "GrandCannonWeapon", false, true, 1),
    ] {
        let power = rules.techno(name).unwrap().power.unwrap_or(0);
        let w = WeaponSpec::from_rules(&rules, weapon).unwrap();
        for (loco, allowed) in [(Loco::Fly, air), (Loco::Track, land)] {
            let mut sim = base.clone();
            sim.step(&[site(index(name), 8, power), site(index("GAPOWR"), 2, 200)]);
            sim.step(&[
                Command::Spawn {
                    kind: index("MTNK"),
                    x: Fix::from_int(14),
                    y: Fix::from_int(9),
                    loco,
                    speed: Fix::ZERO,
                    hp: 1000,
                    armor: 4,
                    weapon: None,
                },
                Command::AssignOwner {
                    id: 3,
                    owner: OWNER_ENEMY,
                },
            ]);
            let n = sim.projectiles().len();
            assert_eq!(n, usize::from(allowed), "{name} {loco:?}");
            if !allowed {
                continue;
            }
            assert_eq!(sim.projectiles()[0].origin.unwrap().weapon, w.source);
            let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            for s in [&mut sim, &mut copy] {
                s.step(&[]);
            }
            assert_eq!(sim.projectiles().len(), shots);
            assert_eq!(sim.save_bytes().unwrap(), copy.save_bytes().unwrap());
            println!(
                "DEFENCE {name} {weapon} {loco:?} rounds={shots} reload={}",
                w.rof_ticks
            );
        }
    }
}

/// The installed guns turn at their own rates. The Grand Cannon is the
/// slowest and can miss the first pass of the fastest vehicle.
#[test]
fn the_installed_defences_turn_before_they_fire() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(42);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_target_rules(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_defences(&kinds, &rules);
    base.configure_gattlings(&kinds, &rules);
    base.configure_defence_gattlings(&kinds, &rules);
    base.configure_defence_turns(&kinds, &rules);
    // The clock of a new match, which also drives the vehicle.
    let rate = |id: &String| rules.techno(id).and_then(|t| u8::try_from(t.rot?).ok());
    base.set_field_timing(kinds.iter().map(|id| rate(id).unwrap_or(0)).collect());
    // A gun at (31, 31) and one enemy, which drives to `to` at `speed`.
    let begin = |name: &str, loco, from: (i32, i32), to: (i32, i32), speed| {
        let mut sim = base.clone();
        let site = |kind, x, power| Command::PlaceBuilding {
            kind,
            x,
            y: 30,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        let power = rules.techno(name).unwrap().power.unwrap_or(0);
        sim.step(&[site(index(name), 30, power), site(index("GAPOWR"), 4, 200)]);
        let id = sim.next_id_peek();
        let commands = [
            Command::Spawn {
                kind: index("FV"),
                x: Fix::from_int(from.0),
                y: Fix::from_int(from.1),
                loco,
                speed: Fix::from_raw(speed),
                hp: 1_000_000,
                armor: 4,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            },
            Command::Move {
                id,
                x: Fix::from_int(to.0),
                y: Fix::from_int(to.1),
            },
        ];
        (sim, commands)
    };
    let fired = |sim: &mut Sim| {
        (sim.drain_events().iter())
            .filter(|e| matches!(e, yr_sim::Event::Fired { shooter: 1, .. }))
            .count()
    };
    // A quarter turn is 64. The gun may fire from 4 away, so it needs 60.
    // ROT 10 is 8 a tick, ROT 8 is 6 and ROT 1 is 1. The bust CAEAST02 has
    // ROT 3, but OpenYR keeps monuments with beam weapons silent.
    for (name, loco, first) in [
        ("NALASR", Loco::Track, Some(8)),
        ("GAPILL", Loco::Track, Some(8)),
        ("YAGGUN", Loco::Track, Some(8)),
        ("NAFLAK", Loco::Fly, Some(10)),
        ("NASAM", Loco::Fly, Some(10)),
        ("CAEAST02", Loco::Track, None),
        ("GTGCAN", Loco::Track, Some(60)),
        ("CAOUTP", Loco::Track, Some(1)),
        ("YAREFN", Loco::Track, Some(1)),
        ("TESLA", Loco::Track, Some(1)),
        ("ATESLA", Loco::Track, Some(1)),
    ] {
        let at = (35, 31);
        let (mut sim, commands) = begin(name, loco, at, at, 0);
        let mut commands = &commands[..2];
        let shot = (1..=80).find(|_| {
            sim.step(commands);
            commands = &[];
            fired(&mut sim) > 0
        });
        assert_eq!(shot, first, "{name}");
    }
    // Speed 7 is stored as 179 and Speed 10, the FV's own and the fastest, as
    // 256. They cover 29 and 41 leptons a tick on open ground. The vehicle
    // passes `gap` cells south of the cannon from east to west, and
    // then drives back. The cannon has never fired and points north, away
    // from the whole first pass. It then waits where that pass left the range.
    for (speed, gap, shots) in [
        (179, 4, [2, 3]),
        (179, 12, [1, 2]),
        (256, 4, [1, 2]),
        (256, 12, [0, 1]),
    ] {
        let y = 31 + gap;
        let (mut sim, commands) = begin("GTGCAN", Loco::Track, (50, y), (12, y), speed);
        let back = Command::Move {
            id: 3,
            x: Fix::from_int(50),
            y: Fix::from_int(y),
        };
        let mut pass = |orders: &[Command]| {
            sim.step(orders);
            let mut count = fired(&mut sim);
            while sim.units()[0].target.is_some() {
                sim.step(&[]);
                count += fired(&mut sim);
            }
            count
        };
        let counts = [pass(&commands), pass(&[back])];
        println!("GTGCAN speed {speed} gap {gap} shots {counts:?}");
        assert_eq!(counts, shots, "speed {speed} gap {gap}");
    }
}

/// The first shot of installed vehicles at a target a quarter turn away.
#[test]
fn the_installed_vehicles_turn_before_they_fire() {
    use yr_sim::{terrain::Loco, TerrainGrid, WeaponSpec, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(42);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_target_rules(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_charge_turrets(&kinds, &rules);
    base.configure_gattlings(&kinds, &rules);
    let rate = |id: &String| rules.techno(id).and_then(|t| u8::try_from(t.rot?).ok());
    base.set_field_timing(kinds.iter().map(|id| rate(id).unwrap_or(0)).collect());
    base.enable_measured_steering();
    base.enable_yard_turns([]);
    base.configure_turrets(&kinds, &rules);
    // The guns need to turn 60 of the 64. ROT 5 is 5 a tick, ROT 10 is 8 and
    // ROT 40 is 32. The weapons of the last four need no aim.
    for (name, cells, loco, turret, first) in [
        ("HTNK", 4, Loco::Track, true, 12),
        ("MTNK", 4, Loco::Track, true, 12),
        ("APOC", 4, Loco::Track, true, 12),
        ("FV", 5, Loco::Track, true, 12),
        ("SREF", 5, Loco::Track, true, 12),
        ("TTNK", 3, Loco::Track, true, 12),
        ("HTK", 4, Loco::Fly, true, 12),
        ("HARV", 4, Loco::Track, true, 12),
        ("YTNK", 4, Loco::Track, true, 8),
        ("TNKD", 4, Loco::Track, false, 12),
        ("V3", 9, Loco::Track, false, 12),
        ("MGTK", 3, Loco::Track, false, 12),
        ("CAOS", 2, Loco::Track, false, 1),
        ("MIND", 4, Loco::Track, false, 1),
        ("DRED", 12, Loco::Track, false, 1),
        ("AEGIS", 6, Loco::Fly, false, 1),
    ] {
        let id = ["Primary", "Weapon1"]
            .iter()
            .find_map(|slot| ini.value(name, slot));
        let weapon = WeaponSpec::trigger(&rules, id.unwrap());
        for aims in [true, false] {
            let mut sim = base.clone();
            if aims {
                sim.configure_vehicle_aim(&rules);
            }
            let spawn = |x, kind, loco, weapon| Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(30),
                loco,
                speed: Fix::ZERO,
                hp: 100_000,
                armor: 4,
                weapon,
            };
            sim.step(&[
                spawn(30, index(name), Loco::Track, weapon),
                Command::AssignOwner {
                    id: 1,
                    owner: OWNER_PLAYER,
                },
                spawn(30 + cells, index("HTNK"), loco, None),
            ]);
            sim.drain_events();
            let mut orders = &[Command::Attack { id: 1, target: 2 }][..];
            let shot = (1..=80).find(|_| {
                sim.step(orders);
                orders = &[];
                (sim.drain_events().iter())
                    .any(|e| matches!(e, yr_sim::Event::Fired { shooter: 1, .. }))
            });
            let u = &sim.units()[0];
            println!("{name} {aims} {shot:?} {} {}", u.facing, u.weapon_facing());
            assert_eq!(shot, Some(if aims { first } else { 1 }), "{name} {aims}");
            // A turret leaves the hull at 128, where it appeared.
            assert_eq!(u.facing == 128, turret || aims && first == 1, "{name}");
        }
    }
}

#[test]
fn the_installed_elite_launchers_fire_without_turning() {
    use yr_sim::{terrain::Loco, Event, Rank, TerrainGrid, WeaponSpec};
    use yr_sim::{OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(3);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_launchers(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_target_rules(&kinds, &rules);
    base.configure_veterancy(&kinds, &rules);
    base.configure_elite_weapons(&kinds, &rules);
    base.configure_elite_missiles(&kinds, &rules);
    let rate = |id: &String| rules.techno(id).and_then(|t| u8::try_from(t.rot?).ok());
    base.set_field_timing(kinds.iter().map(|id| rate(id).unwrap_or(0)).collect());
    base.enable_measured_steering();
    base.enable_yard_turns([]);
    base.configure_turrets(&kinds, &rules);
    base.configure_vehicle_aim(&rules);
    let spawn = |sim: &mut Sim, id: &str, x, owner, hp| {
        let unit = sim.next_id_peek();
        let primary = rules.techno(id).unwrap().primary.as_deref();
        sim.step(&[
            Command::Spawn {
                kind: index(id),
                x: Fix::from_int(x),
                y: Fix::from_int(30),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp,
                armor: 0,
                weapon: primary.and_then(|w| WeaponSpec::trigger(&rules, w)),
            },
            Command::AssignOwner { id: unit, owner },
        ]);
        unit
    };
    for id in ["DRED", "VLAD", "BSUB"] {
        let mut sim = base.clone();
        let ship = spawn(&mut sim, id, 20, OWNER_PLAYER, 100_000);
        let rank = |sim: &Sim| sim.rank(sim.units().iter().find(|u| u.id == ship).unwrap());
        // An MCV is worth 3000.
        for _ in 0..8 {
            if rank(&sim) == Rank::Elite {
                break;
            }
            let mcv = spawn(&mut sim, "AMCV", 32, OWNER_ENEMY, 1);
            while sim.units().iter().any(|u| u.id == mcv) {
                sim.step(&[]);
                assert!(sim.tick() < 5_000, "{id}");
            }
        }
        assert_eq!(rank(&sim), Rank::Elite, "{id}");
        for _ in 0..400 {
            sim.step(&[]);
        }
        // The hull points north and the target is in the east. At ROT 1
        // it would take 60 ticks to come round.
        sim.step(&[Command::SetMapUnitFacing {
            id: ship,
            facing: 0,
        }]);
        let target = spawn(&mut sim, "HTNK", 32, OWNER_ENEMY, 1_000_000);
        let mut events = sim.drain_events();
        sim.step(&[Command::Attack { id: ship, target }]);
        events.extend(sim.drain_events());
        assert!(
            (events.iter()).any(|e| matches!(
                e,
                Event::Fired { shooter, elite: true, .. } if *shooter == ship
            )),
            "{id}"
        );
        let hull = sim.units().iter().find(|u| u.id == ship).unwrap().facing;
        assert_eq!(hull, 0, "{id}");
    }
}

#[test]
fn retail_instant_defences_distinguish_conventional_fire_from_special_abilities() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let mut base = Sim::new(42);
    base.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    base.configure_target_rules(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_defences(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let site = |kind, x, power| Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    };
    let mut tested = 0;
    for t in rules
        .technos()
        .filter(|t| t.kind == yr_rules::TechnoKind::Building)
    {
        let Some(name) = t.primary.as_deref() else {
            continue;
        };
        let Some(weapon) = rules.weapons.get(name) else {
            continue;
        };
        if !weapon
            .projectile
            .as_ref()
            .and_then(|id| rules.projectiles.get(id))
            .is_some_and(|p| p.inviso == Some(true))
        {
            continue;
        }
        let expected = match t.id.as_str() {
            "GAPILL" | "NALASR" => Some((Loco::Track, 50, 26)),
            "YAREFN" => Some((Loco::Track, 30, 20)),
            "NAFLAK" => Some((Loco::Fly, 40, 20)),
            "TESLA" => Some((Loco::Track, 200, 80)),
            "ATESLA" => Some((Loco::Track, 240, 45)),
            _ => None,
        };
        tested += 1;
        for loco in [Loco::Fly, Loco::Track] {
            let allowed = expected.is_some_and(|(class, _, _)| class == loco);
            let mut sim = base.clone();
            sim.step(&[
                site(index(&t.id), 8, t.power.unwrap_or(0)),
                site(index("GAPOWR"), 2, 200),
            ]);
            let spawn = |x, loco| Command::Spawn {
                kind: index("MTNK"),
                x: Fix::from_raw(x),
                y: Fix::from_int(9),
                loco,
                speed: Fix::ZERO,
                hp: 1000,
                armor: if loco == Loco::Fly { 4 } else { 0 },
                weapon: None,
            };
            sim.step(&[
                spawn(14 * 256, loco),
                Command::AssignOwner {
                    id: 3,
                    owner: OWNER_ENEMY,
                },
                spawn(15 * 256, Loco::Fly),
                spawn(15 * 256 + 1, Loco::Fly),
                spawn(14 * 256, Loco::Track),
            ]);
            let events = sim.drain_events();
            assert_eq!(
                events.iter().any(|e| matches!(
                    e,
                    Event::Fired {
                        shooter: 1,
                        target: 3,
                        ..
                    }
                )),
                allowed,
                "{} {loco:?}",
                t.id
            );
            assert!(sim.projectiles().is_empty());
            assert!(!events
                .iter()
                .any(|e| matches!(e, Event::ProjectileMoved { .. })));
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::Impact { .. }))
                    .count(),
                usize::from(allowed)
            );
            let health = |s: &Sim| s.units().iter().map(|u| u.hp).collect::<Vec<_>>();
            if !allowed {
                assert_eq!(health(&sim), [1000; 4]);
                continue;
            }
            let (_, damage, interval) = expected.unwrap();
            let edge = if loco == Loco::Fly { 4 } else { 0 };
            assert_eq!(health(&sim), [1000 - damage, 1000 - edge, 1000, 1000]);
            let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            for step in 1..=interval {
                sim.step(&[]);
                restored.step(&[]);
                assert_eq!(sim.state_hash(), restored.state_hash());
                let events = sim.drain_events();
                assert_eq!(events, restored.drain_events());
                assert_eq!(
                    events
                        .iter()
                        .any(|e| matches!(e, Event::Fired { shooter: 1, .. })),
                    step == interval
                );
            }
            assert_eq!(
                health(&sim),
                [1000 - 2 * damage, 1000 - 2 * edge, 1000, 1000]
            );
            println!(
                "INSTANT {} {name} {loco:?} damage={damage} reload={interval} edge={edge}",
                t.id
            );
        }
    }
    assert_eq!(tested, 12);
}

#[test]
fn retail_mobile_flak_bursts_only_hit_nearby_aircraft() {
    use yr_sim::{terrain::Loco, Role, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let mut base = Sim::new(1);
    base.configure_target_rules(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    for (kind, name, damage, edge) in [
        ("FLAKT", "FlakGuyAAGun", 16, 3),
        ("HTK", "FlakTrackAAGun", 35, 3),
        ("HYD", "FlakWeapon", 40, 4),
    ] {
        let mut sim = base.clone();
        let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
        let primary = WeaponSpec::trigger(
            &rules,
            rules.techno(kind).unwrap().primary.as_deref().unwrap(),
        );
        let spawn = |x, loco, weapon: Option<WeaponSpec>| Command::Spawn {
            kind: index(if weapon.is_some() { kind } else { "MTNK" }),
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco,
            speed: Fix::ZERO,
            hp: 200,
            armor: 4,
            weapon,
        };
        sim.step(&[
            spawn(1, Loco::Track, primary),
            spawn(4, Loco::Fly, None),
            spawn(5, Loco::Fly, None),
            spawn(4, Loco::Track, None),
            Command::PlaceBuilding {
                kind: index("GAPOWR"),
                x: 4,
                y: 1,
                w: 1,
                h: 1,
                hp: 500,
                armor: 4,
                power: 100,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
        ]);
        sim.step(&[Command::Attack { id: 1, target: 2 }]);
        let events = sim.drain_events();
        let source = rules.weapons.get(name).unwrap().source_id();
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::Impact { target: 2, origin: Some(o), flight_from: None, .. }
                    if o.weapon == Some(source)
            )),
            "{kind} {events:?}"
        );
        assert!(sim.projectiles().is_empty());
        assert_eq!(
            sim.units().iter().map(|u| u.hp).collect::<Vec<_>>(),
            [200, 200 - damage, 200 - edge, 200],
            "{kind}"
        );
        assert_eq!(sim.buildings()[0].hp, 500);
    }
}

#[test]
fn a_shot_at_an_installed_barrel_hurts_everyone_the_rules_say_it_does() {
    use yr_sim::{Role, TerrainGrid, OWNER_NEUTRAL, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let barrel = kinds.iter().position(|id| id == "CAMISC01").unwrap() as u16;
    let gi = kinds.iter().position(|id| id == "E1").unwrap() as u16;
    let mut sim = Sim::new(3);
    sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    sim.configure_explosions(&kinds, &rules);
    assert!(sim.explodes_on_death());
    sim.step(&[yr_sim::Command::PlaceBuilding {
        kind: barrel,
        x: 5,
        y: 5,
        w: 1,
        h: 1,
        hp: 5,
        armor: 7,
        power: 0,
        owner: OWNER_NEUTRAL,
        role: Role::Combat,
    }]);
    let target = sim.buildings()[0].id;
    let gun = yr_sim::WeaponSpec::from_rules(&rules, "M60").unwrap();
    // Both soldiers are on one side so that neither shoots the other.
    let mut soldier = |x: i32, weapon| {
        let id = sim.next_id_peek();
        sim.step(&[
            yr_sim::Command::Spawn {
                kind: gi,
                x: yr_sim::Fix::from_int(x) + yr_sim::Fix::from_raw(128),
                y: yr_sim::Fix::from_int(5) + yr_sim::Fix::from_raw(128),
                loco: yr_sim::terrain::Loco::Foot,
                speed: yr_sim::Fix::ONE,
                hp: 400,
                armor: 0,
                weapon,
            },
            yr_sim::Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
        id
    };
    let near = soldier(6, None);
    let shooter = soldier(2, Some(gun));
    let safe = soldier(10, None);
    sim.step(&[yr_sim::Command::Attack {
        id: shooter,
        target,
    }]);
    for _ in 0..60 {
        if sim.buildings().is_empty() {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.buildings().is_empty(), "the barrel survived");
    let hp = |id| sim.units().iter().find(|u| u.id == id).unwrap().hp;
    // `BarrelExplosion` does 200 at 150 percent against no armour, falling to
    // half at four tiles, so 300 * 7 / 8 at one tile and 300 * 5 / 8 at three.
    assert_eq!(hp(near), 400 - 262);
    assert_eq!(hp(shooter), 400 - 187);
    assert_eq!(hp(safe), 400);
}

#[test]
fn retail_costs_decide_how_many_kills_a_rank_takes() {
    use yr_sim::{terrain::Loco, Rank, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    // A GI costs 200, a Grizzly 700 and a Conscript 100. A rank takes more than
    // three times the unit's own cost, so an exact multiple is one short.
    for (id, loco, veteran, elite) in [("E1", Loco::Foot, 7, 13), ("MTNK", Loco::Track, 22, 43)] {
        let kinds = [id.into(), "E2".into()];
        let mut sim = Sim::new(9);
        sim.configure_veterancy(&kinds, &rules);
        let primary = rules.techno(id).unwrap().primary.as_deref().unwrap();
        let spawn = |sim: &mut Sim, kind, x, owner, loco, hp, weapon| {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind,
                    x: Fix::from_int(x),
                    y: Fix::from_int(5),
                    loco,
                    speed: Fix::ZERO,
                    hp,
                    armor: 0,
                    weapon,
                },
                Command::AssignOwner { id, owner },
            ]);
        };
        let gun = WeaponSpec::from_rules(&rules, primary);
        spawn(&mut sim, 0, 5, OWNER_PLAYER, loco, 100, gun);
        let mut reached = Vec::new();
        for kill in 1..=elite {
            spawn(&mut sim, 1, 8, OWNER_ENEMY, Loco::Foot, 1, None);
            for _ in 0..200 {
                if sim.units().len() == 1 {
                    break;
                }
                sim.step(&[]);
            }
            assert_eq!(sim.units().len(), 1);
            let rank = sim.rank(&sim.units()[0]);
            if reached.last().is_none_or(|&(_, last)| last != rank) {
                reached.push((kill, rank));
            }
        }
        let expected = [
            (1, Rank::Rookie),
            (veteran, Rank::Veteran),
            (elite, Rank::Elite),
        ];
        assert_eq!(reached, expected, "{id}");
    }
}

#[test]
fn a_ranked_grizzly_fights_a_rhino_with_the_installed_bonuses() {
    use yr_sim::{terrain::Loco, Rank, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds = ["MTNK", "HTNK", "AMCV"].map(String::from);
    let mut sim = Sim::new(9);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_rank_bonuses(&kinds, &rules);
    assert!(sim.grants_rank_bonuses());
    let armor = |id: &str| rules.techno(id).unwrap().armor.unwrap().index() as u8;
    let gun = |name| WeaponSpec::from_rules(&rules, name);
    let spawn = |sim: &mut Sim, kind: usize, x, owner, hp, weapon| {
        let id = sim.next_id_peek();
        let speed = rules.techno(&kinds[kind]).unwrap().speed.unwrap();
        sim.step(&[
            Command::Spawn {
                kind: kind as u16,
                x: Fix::from_int(x),
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::from_raw((speed * 256 / 10) as i32),
                hp,
                armor: armor(&kinds[kind]),
                weapon,
            },
            Command::AssignOwner { id, owner },
        ]);
        id
    };
    let grizzly = spawn(&mut sim, 0, 5, OWNER_PLAYER, 100_000, gun("105mm"));
    let unit = |sim: &Sim, id| sim.units().iter().find(|u| u.id == id).cloned();
    let mut rows = Vec::new();
    for rank in [Rank::Rookie, Rank::Veteran, Rank::Elite] {
        assert_eq!(sim.rank(&unit(&sim, grizzly).unwrap()), rank);
        let rhino = spawn(&mut sim, 1, 8, OWNER_ENEMY, 100_000, gun("120mm"));
        sim.drain_events();
        let (mut fired, mut dealt, mut taken) = (Vec::new(), 0, 0);
        while fired.len() < 3 {
            sim.step(&[]);
            assert!(sim.tick() < 5_000);
            for event in sim.drain_events() {
                match event {
                    Event::Fired { shooter, .. } if shooter == grizzly => fired.push(sim.tick()),
                    Event::Hit { target, damage, .. } if target == grizzly => taken = damage,
                    Event::Hit { target, damage, .. } if target == rhino => dealt = damage,
                    _ => {}
                }
            }
        }
        // The first shot can follow one from the previous rank.
        let interval = fired[2] - fired[1];
        sim.step(&[Command::Destroy { id: rhino }]);
        let before = unit(&sim, grizzly).unwrap();
        for _ in 0..150 {
            sim.step(&[]);
        }
        let healed = unit(&sim, grizzly).unwrap().hp - before.hp;
        let go = |x| Command::Move {
            id: grizzly,
            x: Fix::from_int(x),
            y: Fix::from_int(5),
        };
        // One tick of travel, once the hull faces the way it goes.
        sim.step(&[go(25)]);
        for _ in 0..20 {
            sim.step(&[]);
        }
        let from = unit(&sim, grizzly).unwrap().x;
        sim.step(&[]);
        let pace = (unit(&sim, grizzly).unwrap().x - from).raw();
        while unit(&sim, grizzly).unwrap().x != Fix::from_int(5) {
            sim.step(&[go(5)]);
        }
        rows.push((dealt, taken, interval, healed, pace));
        // An MCV is worth 3000, more than three times a Grizzly's 700.
        let mcv = spawn(&mut sim, 2, 8, OWNER_ENEMY, 1, None);
        while unit(&sim, mcv).is_some() {
            sim.step(&[]);
            assert!(sim.tick() < 5_000);
        }
    }
    // `105mm` does 65 and `120mm` 90, both at 100 percent against heavy.
    // 65 * 1.1, 90 / 1.5, 60 * 0.6 and 179 * 1.2, each without its fraction.
    assert_eq!(
        rows,
        [
            (65, 90, 60, 0, 179),
            (71, 60, 60, 0, 214),
            (71, 60, 36, 10, 214)
        ]
    );
}

/// The numbers are read off `rulesmd.ini` by hand. A victim without armour
/// takes 100 percent of every elite weapon here.
#[test]
fn installed_elites_fire_the_weapon_their_type_names() {
    use yr_sim::{terrain::Loco, GarrisonType, Rank, Role, TerrainGrid};
    use yr_sim::{OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(3);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_launchers(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_target_rules(&kinds, &rules);
    base.configure_veterancy(&kinds, &rules);
    // The office on the campaign maps, with room for five.
    let garrison = |t: &yr_rules::TechnoType| match t.id.as_str() {
        "CATEXS07" => GarrisonType::Building(5),
        "E1" | "E2" | "INIT" => GarrisonType::Infantry,
        _ => GarrisonType::Ineligible,
    };
    base.configure_garrisons(rules.technos().map(garrison).collect());
    base.configure_garrison_fire(&kinds, &rules);
    base.configure_transports(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    base.configure_charge_turrets(&kinds, &rules);
    base.configure_elite_weapons(&kinds, &rules);
    let spawn = |sim: &mut Sim, id: &str, x, owner, hp, speed: i32, loco| {
        let t = rules.techno(id).unwrap();
        let unit = sim.next_id_peek();
        let trigger = |w| WeaponSpec::trigger(&rules, w);
        sim.step(&[
            Command::Spawn {
                kind: index(id),
                x: Fix::from_int(x),
                y: Fix::from_int(20),
                loco,
                speed: Fix::from_raw(speed),
                hp,
                armor: 0,
                weapon: t.primary.as_deref().and_then(trigger),
            },
            Command::AssignOwner { id: unit, owner },
        ]);
        unit
    };
    let hp = |sim: &Sim, id| sim.units().iter().find(|u| u.id == id).map(|u| u.hp);
    // An MCV is worth 3000. The dearest of these takes four of them.
    let promote = |sim: &mut Sim, id| {
        for _ in 0..8 {
            let mcv = spawn(sim, "AMCV", 22, OWNER_ENEMY, 1, 0, Loco::Track);
            while hp(sim, mcv).is_some() {
                sim.step(&[]);
                assert!(sim.tick() < 5_000);
            }
            if sim.rank(sim.units().iter().find(|u| u.id == id).unwrap()) == Rank::Elite {
                // Let the gun reload and the last rounds land.
                for _ in 0..200 {
                    sim.step(&[]);
                }
                sim.drain_events();
                return;
            }
        }
        panic!("no elite after eight kills");
    };
    // The damage, shots in a burst and ticks to the next burst of each rank,
    // and the last whole cell an elite reaches.
    for (id, rookie, elite, reach) in [
        ("MTNK", (16, 1, 60), (65, 2, 50), 5),
        ("APOC", (25, 2, 80), (100, 4, 80), 5),
        ("FV", (25, 2, 50), (80, 4, 50), 6),
        ("DESO", (125, 1, 50), (200, 1, 50), 8),
        ("VIRUS", (125, 1, 100), (125, 1, 80), 16),
        ("TANY", (125, 1, 5), (125, 1, 10), 8),
        ("E1", (15, 1, 20), (25, 1, 20), 4),
        // `Electricbounce` lands as a plain hit. The arcs it should throw
        // to neighbours are not modelled.
        ("SHK", (50, 1, 60), (50, 1, 40), 5),
        ("TTNK", (135, 1, 75), (150, 1, 60), 6),
        // A second elite weapon without a second or first one to replace.
        ("MGTK", (100, 1, 70), (100, 1, 70), 7),
        // The Prism Tank uses Weapon1 and EliteWeapon1 through IsChargeTurret.
        ("SREF", (100, 1, 100), (150, 1, 100), 10),
    ] {
        let mut sim = base.clone();
        let loco = Loco::Track;
        let gun = spawn(&mut sim, id, 20, OWNER_PLAYER, 1_000, 0, loco);
        let measure = |sim: &mut Sim, x| {
            let target = spawn(sim, "AMCV", x, OWNER_ENEMY, 100_000, 0, loco);
            let (mut fired, mut damages) = (Vec::new(), Vec::new());
            for _ in 0..400 {
                sim.step(&[]);
                for e in sim.drain_events() {
                    match e {
                        Event::Fired { shooter, elite, .. } if shooter == gun => {
                            fired.push((sim.tick(), elite));
                        }
                        Event::Hit {
                            target: t, damage, ..
                        } if t == target => damages.push(damage),
                        _ => {}
                    }
                }
            }
            sim.step(&[Command::Destroy { id: target }]);
            damages.dedup();
            let gaps: Vec<_> = fired.windows(2).map(|w| w[1].0 - w[0].0).collect();
            let pause = gaps.iter().copied().max()?;
            // The first burst may have begun as the target was put down.
            let start = gaps.iter().position(|&g| g == pause).unwrap() + 1;
            let burst = 1 + gaps[start..].iter().take_while(|&&g| g < pause).count();
            assert_eq!(damages.len(), 1, "{id} {damages:?}");
            Some(((damages[0], burst, pause), fired[0].1))
        };
        assert_eq!(measure(&mut sim, 22), Some((rookie, false)), "{id}");
        promote(&mut sim, gun);
        let named = yr_sim::elite_type(&rules, rules.techno(id).unwrap()).is_some();
        assert_eq!(named, id != "MGTK");
        assert_eq!(measure(&mut sim, 20 + reach), Some((elite, named)), "{id}");
        assert_eq!(measure(&mut sim, 21 + reach), None, "{id}");
    }
    // These have an elite rank or a gun, and no elite weapon.
    for id in ["V3", "DRED", "BFRT", "TERROR", "YURI"] {
        let t = rules.techno(id).unwrap();
        assert!(t.primary.is_some());
        assert!(yr_sim::elite_type(&rules, t).is_none(), "{id}");
    }

    // The flak track reaches ten cells into the air, and eight as an elite.
    for elite in [false, true] {
        let mut sim = base.clone();
        let track = spawn(&mut sim, "HTK", 20, OWNER_PLAYER, 1_000, 20, Loco::Track);
        if elite {
            promote(&mut sim, track);
        }
        let from = sim.target_pos(track).unwrap();
        let flyer = spawn(&mut sim, "ORCA", 29, OWNER_ENEMY, 100_000, 0, Loco::Fly);
        let order = Command::Attack {
            id: track,
            target: flyer,
        };
        sim.step(&[order]);
        while hp(&sim, flyer) == Some(100_000) {
            sim.step(&[]);
            assert!(sim.tick() < 5_000);
        }
        let (x, _) = sim.target_pos(track).unwrap();
        assert_eq!(x != from.0, elite, "only the elite had to close in");
        assert!(elite || x == Fix::from_int(20));
        // 35 and 20 at 150 percent against no armour.
        let dealt = 100_000 - hp(&sim, flyer).unwrap();
        assert_eq!(dealt, if elite { 30 } else { 52 });
    }

    // `OccupyDamageMultiplier` and `OccupyROFMultiplier` are both 1.2.
    for (id, rookie, elite, interval) in
        [("E1", 36, 48, 13), ("E2", 24, 36, 17), ("INIT", 75, 87, 13)]
    {
        for (rank, damage) in [(Rank::Rookie, rookie), (Rank::Elite, elite)] {
            let mut sim = base.clone();
            let soldier = spawn(&mut sim, id, 20, OWNER_PLAYER, 1_000, 100, Loco::Foot);
            if rank == Rank::Elite {
                promote(&mut sim, soldier);
            }
            let building = sim.next_id_peek();
            sim.step(&[Command::PlaceBuilding {
                kind: index("CATEXS07"),
                x: 21,
                y: 20,
                w: 3,
                h: 3,
                hp: 1_000,
                armor: 0,
                power: 0,
                owner: OWNER_NEUTRAL,
                role: Role::Combat,
            }]);
            let enter = Command::EnterBuilding {
                id: soldier,
                building,
            };
            sim.step(&[enter]);
            for _ in 0..100 {
                sim.step(&[]);
            }
            assert_eq!(sim.occupants(building).len(), 1, "{id}");
            let target = spawn(&mut sim, "AMCV", 27, OWNER_ENEMY, 100_000, 0, Loco::Track);
            let (mut shots, mut flags) = (Vec::new(), Vec::new());
            sim.drain_events();
            for _ in 0..100 {
                sim.step(&[]);
                for e in sim.drain_events() {
                    if let Event::GarrisonFired { elite, .. } = e {
                        shots.push(sim.tick());
                        flags.push(elite);
                    }
                }
            }
            assert!(shots.windows(2).all(|w| w[1] - w[0] == interval), "{id}");
            assert!(flags.iter().all(|&e| e == (rank == Rank::Elite)));
            let dealt = 100_000 - hp(&sim, target).unwrap();
            assert_eq!(dealt % damage, 0, "{id} {rank:?} {dealt}");
            assert!((shots.len() as i64..=shots.len() as i64 + 1).contains(&(dealt / damage)));
        }
    }
}

/// The elite damage and area read by hand from `[General]` and
/// `[CombatDamage]`. FIREPOWER 1.1 raises 400 to 440, 600 to 660 and 250 to
/// 275. The edge is one CellSpread away, at 50 percent of the centre.
#[test]
fn installed_elite_missiles_fire_their_elite_values() {
    use yr_sim::{terrain::Loco, Rank, TerrainGrid};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(3);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_launchers(&kinds, &rules);
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_target_rules(&kinds, &rules);
    base.configure_veterancy(&kinds, &rules);
    base.configure_rank_bonuses(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    base.configure_elite_weapons(&kinds, &rules);
    base.configure_elite_missiles(&kinds, &rules);
    assert!(base.arms_elite_missiles());
    let spawn = |sim: &mut Sim, id: &str, (x, y): (Fix, Fix), owner, hp, armor| {
        let unit = sim.next_id_peek();
        let t = rules.techno(id).unwrap();
        sim.step(&[
            Command::Spawn {
                kind: index(id),
                x,
                y,
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp,
                armor,
                weapon: t
                    .primary
                    .as_deref()
                    .and_then(|w| WeaponSpec::trigger(&rules, w)),
            },
            Command::AssignOwner { id: unit, owner },
        ]);
        unit
    };
    let centre = |cell: i32| Fix::from_int(cell) + Fix::from_raw(128);
    let promote = |sim: &mut Sim, id| {
        for _ in 0..8 {
            let mcv = spawn(
                sim,
                "AMCV",
                (Fix::from_int(30), centre(20)),
                yr_sim::OWNER_ENEMY,
                1,
                0,
            );
            while sim.units().iter().any(|u| u.id == mcv) {
                sim.step(&[]);
                assert!(sim.tick() < 5_000);
            }
            if sim
                .units()
                .iter()
                .find(|u| u.id == id)
                .is_some_and(|u| sim.rank(u) == Rank::Elite)
            {
                // V3 waits 400 ticks for SpawnRegenRate.
                for _ in 0..500 {
                    sim.step(&[]);
                }
                sim.drain_events();
                return;
            }
        }
        panic!("no elite");
    };
    for (kind, elite, direct, edge, offset) in [
        ("V3", false, 200, 50, 256),
        ("V3", true, 440, 220, 512),
        ("DRED", false, 300, 75, 384),
        ("DRED", true, 660, 330, 768),
        ("VLAD", true, 660, 330, 768),
        ("BSUB", false, 200, 50, 384),
        ("BSUB", true, 275, 137, 768),
    ] {
        let mut sim = base.clone();
        let shooter = spawn(
            &mut sim,
            kind,
            (centre(20), centre(20)),
            yr_sim::OWNER_PLAYER,
            5_000,
            0,
        );
        if elite {
            promote(&mut sim, shooter);
        }
        // Spawn both targets and order the attack in one tick so auto
        // acquisition cannot spend a paired Dreadnought missile first.
        let target = sim.next_id_peek();
        let ally = target + 1;
        sim.step(&[
            Command::Spawn {
                kind: index("AMCV"),
                x: centre(35),
                y: centre(20),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 1_000_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Spawn {
                kind: index("AMCV"),
                x: Fix::from_raw(centre(35).raw() + offset),
                y: centre(20),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 1_000_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: ally,
                owner: yr_sim::OWNER_PLAYER,
            },
            Command::Attack {
                id: shooter,
                target,
            },
        ]);
        assert_eq!(sim.projectiles().len(), 1, "{kind} {elite}");
        assert_eq!(
            sim.projectiles()[0].origin.unwrap().shooter,
            shooter,
            "{kind} {elite}"
        );
        sim.step(&[Command::Destroy { id: shooter }]);
        for _ in 0..2_000 {
            if sim.projectiles().is_empty() {
                break;
            }
            sim.step(&[]);
        }
        assert!(sim.projectiles().is_empty(), "{kind} {elite}");
        let hp = |sim: &Sim, id| sim.units().iter().find(|u| u.id == id).unwrap().hp;
        assert_eq!(hp(&sim, target), 1_000_000 - direct, "{kind} {elite}");
        assert_eq!(hp(&sim, ally), 1_000_000 - edge, "{kind} {elite}");
    }
}

#[test]
fn installed_prism_tank_uses_weapon_one_without_area_damage() {
    use yr_sim::{terrain::Loco, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut sim = Sim::new(3);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_charge_turrets(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    let spawn = |kind: &str, x: i32, y: i32, hp: i64| Command::Spawn {
        kind: index(kind),
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp,
        armor: 0,
        weapon: None,
    };
    sim.step(&[
        spawn("SREF", 20, 20, 150),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn("AMCV", 30, 20, 100_000),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        spawn("AMCV", 30, 21, 100_000),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_PLAYER,
        },
        spawn("AMCV", 31, 20, 100_000),
        Command::AssignOwner {
            id: 4,
            owner: OWNER_ENEMY,
        },
    ]);
    let events = sim.drain_events();
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Fired {
            shooter: 1,
            target: 2,
            mode: Some(0),
            secondary: false,
            elite: false,
            follow_up: false,
        }
    )));
    assert!(sim.projectiles().is_empty());
    let hp = |id: u32| sim.units().iter().find(|u| u.id == id).unwrap().hp;
    assert_eq!(hp(2), 99_900, "Comet deals 100");
    assert_eq!(hp(3), 100_000, "no friendly fire without CellSpread");
    assert_eq!(hp(4), 100_000, "no area damage without CellSpread");
}

/// The numbers are read off `rulesmd.ini` by hand. Heavy armour takes 10, 25
/// and 40 percent of 25 from the three warheads on the ground. In the air an
/// unarmoured target takes all of 25, 30 and 40.
#[test]
fn the_installed_gattling_tank_steps_through_its_stages() {
    use yr_sim::{terrain::Loco, Rank, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let gattling: Vec<_> = (rules.technos().filter(|t| t.gattling.is_some()))
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(gattling, ["YTNK", "YAGGUN"]);
    let g = rules.techno("YTNK").unwrap().gattling.as_ref().unwrap();
    let ends: Vec<_> = (g.stages.iter())
        .map(|s| (s.end.unwrap(), s.elite_end.unwrap()))
        .collect();
    assert_eq!(ends, [(200, 100), (400, 200), (600, 300)]);
    assert_eq!((g.rate_up, g.rate_down), (1, 50));
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(3);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_target_rules(&kinds, &rules);
    base.configure_veterancy(&kinds, &rules);
    base.configure_gattlings(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    base.configure_elite_weapons(&kinds, &rules);
    let spawn = |sim: &mut Sim, id: &str, x, owner, hp, armor, loco| {
        let unit = sim.next_id_peek();
        let primary = rules.techno(id).unwrap().primary.as_deref();
        sim.step(&[
            Command::Spawn {
                kind: index(id),
                x: Fix::from_int(x),
                y: Fix::from_int(20),
                loco,
                speed: Fix::ZERO,
                hp,
                armor,
                weapon: primary.and_then(|w| WeaponSpec::trigger(&rules, w)),
            },
            Command::AssignOwner { id: unit, owner },
        ]);
        unit
    };
    // The first shot of each stage and the reload after it, for tick 1 as
    // the first shot. Stage 2 is reached at 201 or 101 and stage 3 at 401
    // or 201, and both wait for the reload in progress.
    for (elite, loco, armor, expected) in [
        (
            false,
            Loco::Track,
            5,
            [(1, 16, 2), (209, 16, 6), (401, 16, 10)],
        ),
        (
            false,
            Loco::Fly,
            0,
            [(1, 16, 25), (209, 8, 30), (401, 4, 40)],
        ),
        (
            true,
            Loco::Track,
            5,
            [(1, 16, 2), (113, 16, 6), (209, 16, 10)],
        ),
        (
            true,
            Loco::Fly,
            0,
            [(1, 16, 25), (113, 8, 25), (201, 4, 25)],
        ),
    ] {
        let mut sim = base.clone();
        let tank = spawn(&mut sim, "YTNK", 20, OWNER_PLAYER, 1_000, 0, Loco::Track);
        // An MCV is worth 3000 and an elite takes 3600.
        for _ in 0..if elite { 2 } else { 0 } {
            let mcv = spawn(&mut sim, "AMCV", 22, OWNER_ENEMY, 1, 0, Loco::Track);
            while sim.units().iter().any(|u| u.id == mcv) {
                sim.step(&[]);
                assert!(sim.tick() < 500);
            }
        }
        for _ in 0..40 {
            sim.step(&[]);
        }
        let held = sim.units().iter().find(|u| u.id == tank).unwrap();
        assert_eq!(sim.rank(held) == Rank::Elite, elite);
        let target = spawn(&mut sim, "AMCV", 24, OWNER_NEUTRAL, 100_000, armor, loco);
        sim.drain_events();
        let mut shots = Vec::new();
        for tick in 1..=440 {
            let order = Command::Attack { id: tank, target };
            sim.step(if tick == 1 {
                std::slice::from_ref(&order)
            } else {
                &[]
            });
            let events = sim.drain_events();
            let mode = events.iter().find_map(|e| match *e {
                Event::Fired { mode, elite: e, .. } => {
                    assert_eq!(e, elite);
                    mode
                }
                _ => None,
            });
            let damage = events.iter().find_map(|e| match *e {
                Event::Hit { damage, .. } => Some(damage),
                _ => None,
            });
            assert_eq!(mode.is_some(), damage.is_some());
            if let (Some(mode), Some(damage)) = (mode, damage) {
                assert_eq!(mode % 2 == 1, loco == Loco::Fly);
                shots.push((tick, mode / 2, damage));
            }
        }
        for (stage, (first, reload, damage)) in expected.into_iter().enumerate() {
            let own: Vec<_> = (shots.iter())
                .filter(|s| usize::from(s.1) == stage)
                .collect();
            assert_eq!(own[0].0, first, "{elite} {loco:?} {stage}");
            assert!(own.iter().all(|s| s.2 == damage), "{own:?}");
            assert!(own.windows(2).all(|p| p[1].0 - p[0].0 == reload), "{own:?}");
        }
        if loco != Loco::Fly {
            continue;
        }
        // Fill the timer and stop on a shot. The last stage reloads in four
        // ticks, so the next shot leaves on the tick the order returns and
        // names the stage the tank fell back to at 50 a tick.
        let slot = |sim: &mut Sim, commands: &[Command]| {
            sim.step(commands);
            sim.drain_events().iter().find_map(|e| match *e {
                Event::Fired { mode, .. } => mode,
                _ => None,
            })
        };
        for _ in 440..620 {
            slot(&mut sim, &[]);
        }
        while slot(&mut sim, &[]).is_none() {}
        let falls: &[_] = if elite {
            &[(3, 1), (4, 0)]
        } else {
            &[(3, 2), (4, 1), (7, 1), (8, 0)]
        };
        for &(idle, stage) in falls {
            let mut sim = sim.clone();
            assert_eq!(slot(&mut sim, &[Command::Stop { id: tank }]), None);
            for _ in 1..idle {
                assert_eq!(slot(&mut sim, &[]), None);
            }
            let fired = slot(&mut sim, &[Command::Attack { id: tank, target }]);
            assert_eq!(fired, Some(2 * stage + 1), "{elite} {idle}");
        }
    }
}

#[test]
fn the_installed_gattling_cannon_steps_through_its_stages() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    // Read by hand from rulesmd.ini: the cannon has no primary weapon, its
    // ground weapons deal 25 with the GattWH, SA and SSA warheads and its
    // air weapons deal 30, all with Burst=2 that OpenYR fires one at a time.
    let cannon = rules.techno("YAGGUN").unwrap();
    assert!(cannon.primary.is_none() && cannon.secondary.is_none());
    assert_eq!(cannon.powered, Some(true));
    assert_eq!(cannon.power, Some(-50));
    let g = cannon.gattling.as_ref().unwrap();
    let ends: Vec<_> = (g.stages.iter())
        .map(|s| (s.end.unwrap(), s.elite_end.unwrap()))
        .collect();
    assert_eq!(ends, [(200, 100), (400, 200), (600, 300)]);
    assert_eq!((g.rate_up, g.rate_down), (1, 50));
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut base = Sim::new(3);
    base.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    base.configure_minimum_ranges(&kinds, &rules);
    base.configure_bursts(&kinds, &rules);
    base.configure_target_rules(&kinds, &rules);
    base.configure_veterancy(&kinds, &rules);
    base.configure_gattlings(&kinds, &rules);
    base.configure_blasts(&kinds, &rules);
    base.configure_elite_weapons(&kinds, &rules);
    base.configure_defences(&kinds, &rules);
    base.configure_defence_gattlings(&kinds, &rules);
    assert!(base.spins_defence_gattlings());
    let site = |kind, x, power| Command::PlaceBuilding {
        kind,
        x,
        y: 20,
        w: 1,
        h: 1,
        hp: 1_000,
        armor: 0,
        power,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    };
    // The cannon first destroys two cheap targets. A structure without
    // Trainable collects no rank from kills, so it stays a rookie and its
    // elite weapons and elite stage ends stay unused.
    {
        let mut sim = base.clone();
        sim.step(&[
            site(index("YAGGUN"), 20, -50),
            site(index("GAPOWR"), 24, 200),
        ]);
        for n in 0..2 {
            let target = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind: index("AMCV"),
                    x: Fix::from_int(24),
                    y: Fix::from_int(21),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 10,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id: target,
                    owner: OWNER_ENEMY,
                },
            ]);
            for _ in 0..40 {
                if sim.units().iter().all(|u| u.id != target) {
                    break;
                }
                sim.step(&[]);
            }
            assert!(sim.units().iter().all(|u| u.id != target), "kill {n}");
        }
        let cannon = &sim.buildings()[0];
        assert_eq!(sim.building_rank(cannon), yr_sim::Rank::Rookie);
    }
    // Heavy armour takes 10, 25 and 40 percent of 25 on the ground. In the
    // air an unarmoured target takes all of 30 at every stage, and only the
    // reload changes, from 16 to 8 to 4 ticks.
    for (loco, armor, expected) in [
        (Loco::Track, 5, [(1, 16, 2), (209, 16, 6), (401, 16, 10)]),
        (Loco::Fly, 0, [(1, 16, 30), (209, 8, 30), (401, 4, 30)]),
    ] {
        let mut sim = base.clone();
        sim.step(&[
            site(index("YAGGUN"), 20, -50),
            site(index("GAPOWR"), 24, 200),
        ]);
        let target = sim.next_id_peek();
        sim.step(&[Command::Spawn {
            kind: index("AMCV"),
            x: Fix::from_int(24),
            y: Fix::from_int(21),
            loco,
            speed: Fix::ZERO,
            hp: 100_000,
            armor,
            weapon: None,
        }]);
        sim.drain_events();
        let mut shots = Vec::new();
        for tick in 1..=440 {
            let activate = [Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            }];
            let neutral =
                sim.units().iter().find(|u| u.id == target).unwrap().owner == OWNER_NEUTRAL;
            sim.step(if tick == 1 && neutral { &activate } else { &[] });
            let events = sim.drain_events();
            let mode = events.iter().find_map(|e| match *e {
                Event::Fired { mode, elite, .. } => {
                    assert!(!elite, "a structure never fires an elite weapon");
                    mode
                }
                _ => None,
            });
            let damage = events.iter().find_map(|e| match *e {
                Event::Hit { damage, .. } => Some(damage),
                _ => None,
            });
            assert_eq!(mode.is_some(), damage.is_some(), "{loco:?} {tick}");
            if let (Some(mode), Some(damage)) = (mode, damage) {
                assert_eq!(mode % 2 == 1, loco == Loco::Fly);
                shots.push((tick, mode / 2, damage));
            }
            if tick % 60 == 0 {
                let bytes = sim.save_bytes().unwrap();
                assert_eq!(
                    Sim::from_save_bytes(&bytes).unwrap().state_hash(),
                    sim.state_hash()
                );
            }
        }
        for (stage, (first, reload, damage)) in expected.into_iter().enumerate() {
            let own: Vec<_> = (shots.iter())
                .filter(|s| usize::from(s.1) == stage)
                .collect();
            assert!(!own.is_empty(), "{loco:?} {stage}");
            assert_eq!(own[0].0, first, "{loco:?} {stage}");
            assert!(own.iter().all(|s| s.2 == damage), "{own:?}");
            assert!(own.windows(2).all(|p| p[1].0 - p[0].0 == reload), "{own:?}");
        }
    }
}

#[test]
fn installed_build_limits_cover_all_rules_entries_and_cap_structure_and_yuri_prime() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<String> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let limited: Vec<(&str, yr_rules::TechnoKind, i64)> = rules
        .technos()
        .filter_map(|t| Some((t.id.as_str(), t.kind, t.build_limit?)))
        .collect();
    let building_count = limited
        .iter()
        .filter(|(_, k, _)| *k == yr_rules::TechnoKind::Building)
        .count();
    let infantry_count = limited
        .iter()
        .filter(|(_, k, _)| *k == yr_rules::TechnoKind::Infantry)
        .count();
    assert_eq!((building_count, infantry_count, limited.len()), (9, 3, 12));

    let mut sim = Sim::new(71);
    sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    sim.set_credits(50_000);
    sim.configure_build_limits(&kinds, &rules);
    assert!(sim.enforces_build_limits());
    for &(id, _, expected) in &limited {
        assert_eq!(sim.build_limit(index(id)), Some(expected as i32), "{id}");
    }

    let yard = index("YACNST");
    let barracks = index("YABRCK");
    let yuri = index("YURIPR");
    let (site_id, _, _) = limited
        .iter()
        .find(|(_, k, _)| *k == yr_rules::TechnoKind::Building)
        .copied()
        .expect("at least one limited structure in installed rules");
    let site = index(site_id);
    sim.step(&[
        Command::PlaceBuilding {
            kind: yard,
            x: 2,
            y: 2,
            w: 4,
            h: 4,
            hp: 1000,
            armor: 0,
            power: 1000,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        },
        Command::PlaceBuilding {
            kind: barracks,
            x: 8,
            y: 2,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Barracks,
        },
    ]);

    let order_yuri = Command::Produce {
        factory: yr_sim::Factory::Infantry,
        kind: yuri,
        product: yr_sim::Product::Unit(yr_sim::UnitSpec {
            loco: Loco::Foot,
            speed: Fix::from_raw(64),
            hp: 150,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        }),
        cost: 1500,
        ticks: 2,
    };
    let order_site = Command::Produce {
        factory: yr_sim::Factory::Building,
        kind: site,
        product: yr_sim::Product::Building(yr_sim::BuildingSpec {
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            role: Role::Combat,
            adjacent: 4,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        }),
        cost: 2500,
        ticks: 2,
    };

    // Build both Yuri Prime and the limited structure up to BuildLimit=1.
    sim.step(&[order_yuri, order_yuri, order_site, order_site]);
    assert_eq!(sim.production().len(), 2);
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert!(sim
        .units()
        .iter()
        .any(|u| u.owner == OWNER_PLAYER && u.kind == yuri));
    sim.step(&[Command::PlaceProduced {
        kind: site,
        x: 2,
        y: 8,
    }]);
    assert!(sim
        .buildings()
        .iter()
        .any(|b| b.owner == OWNER_PLAYER && b.kind == site));
    assert!(!sim.within_build_limit(OWNER_PLAYER, yuri));
    assert!(!sim.within_build_limit(OWNER_PLAYER, site));
    sim.step(&[order_yuri, order_site]);
    assert!(sim.production().is_empty());
}

#[test]
fn retail_prism_towers_combine_their_shots() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    assert_eq!(rules.globals.prism_type.as_deref(), Some("ATESLA"));
    assert_eq!(
        rules.globals.prism_support_modifier,
        yr_rules::Decimal::parse("150%")
    );
    assert_eq!(rules.globals.prism_support_max, Some(8));
    assert_eq!(rules.globals.prism_support_delay, Some(45));
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let site = |kind, x, owner| Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 5000,
        armor: 0,
        power: rules
            .techno(&kinds[kind as usize])
            .unwrap()
            .power
            .unwrap_or(0),
        owner,
        role: Role::Combat,
    };
    let alone = WeaponSpec::from_rules(&rules, "PrismShot")
        .unwrap()
        .damage_against(0);
    for helpers in [0usize, 1, 2] {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        sim.configure_prism_support(&kinds, &rules);
        assert!(sim.lends_prism_support());
        let mut cmds = vec![
            site(index("ATESLA"), 20, OWNER_PLAYER),
            site(index("GAPOWR"), 2, OWNER_PLAYER),
            site(index("GAPOWR"), 6, OWNER_PLAYER),
        ];
        for i in 0..helpers {
            cmds.push(site(index("ATESLA"), 12 + 3 * i as u16, OWNER_PLAYER));
        }
        sim.step(&cmds);
        sim.drain_events();
        let target_id = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: index("MTNK"),
                x: Fix::from_int(30),
                y: Fix::from_int(9),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: target_id,
                owner: OWNER_ENEMY,
            },
        ]);
        let hp = sim.units()[0].hp;
        // Each helper adds 150% of the unhelped hit.
        assert_eq!(
            100_000 - hp,
            alone * (2 + 3 * helpers as i64) / 2,
            "{helpers} helpers"
        );
        let beams = sim
            .drain_events()
            .into_iter()
            .filter(|e| {
                matches!(
                    e,
                    yr_sim::Event::Fired {
                        secondary: true,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(beams, helpers, "{helpers} helper beams");
    }
}

#[test]
fn retail_tesla_troopers_charge_a_tesla_coil() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    assert_eq!(rules.techno("TESLA").unwrap().overpowerable, Some(true));
    let assault = rules.techno("SHK").unwrap().secondary.clone().unwrap();
    let warhead = rules
        .weapons
        .get(&assault)
        .unwrap()
        .warhead
        .clone()
        .unwrap();
    assert_eq!(
        rules.warheads.get(&warhead).unwrap().electric_assault,
        Some(true)
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let site = |kind, x, owner| Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 100_000,
        armor: 0,
        power: rules
            .techno(&kinds[kind as usize])
            .unwrap()
            .power
            .unwrap_or(0),
        owner,
        role: Role::Combat,
    };
    let normal = WeaponSpec::from_rules(&rules, "CoilBolt")
        .unwrap()
        .damage_against(0);
    let charged = WeaponSpec::from_rules(&rules, "OPCoilBolt")
        .unwrap()
        .damage_against(0);
    assert!(charged > normal);
    for (trooper, expected) in [(false, normal), (true, charged)] {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        sim.configure_overpower(&kinds, &rules);
        assert!(sim.charges_coils());
        sim.step(&[
            site(index("TESLA"), 20, OWNER_PLAYER),
            site(index("GAPOWR"), 2, OWNER_PLAYER),
        ]);
        sim.drain_events();
        if trooper {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind: index("SHK"),
                    x: Fix::from_int(19),
                    y: Fix::from_int(9),
                    loco: Loco::Foot,
                    speed: Fix::ZERO,
                    hp: 100_000,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
                Command::Attack { id, target: 1 },
            ]);
            sim.drain_events();
            assert!(sim.can_charge_coil(id, 1));
        }
        let target = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: index("MTNK"),
                x: Fix::from_int(29),
                y: Fix::from_int(9),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            },
        ]);
        assert_eq!(
            sim.units().last().unwrap().hp,
            100_000 - expected,
            "trooper={trooper}"
        );
        assert_eq!(
            sim.buildings()[0].hp,
            100_000,
            "charging never hurts the coil"
        );
    }
}

/// Every kind in the installed rules, and a new match that arms its guns.
fn retail_defence_match() -> Option<(Rules, Vec<String>, Sim)> {
    use yr_sim::TerrainGrid;
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return None;
    };
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 64, 64));
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_defences(&kinds, &rules);
    sim.configure_prism_support(&kinds, &rules);
    sim.configure_overpower(&kinds, &rules);
    Some((rules, kinds, sim))
}

/// A building of the player's that no shot here can destroy.
fn retail_own_site(rules: &Rules, kinds: &[String], id: &str, x: u16, y: u16) -> Command {
    let t = rules.techno(id).unwrap();
    Command::PlaceBuilding {
        kind: kinds.iter().position(|s| s == id).unwrap() as u16,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100_000,
        armor: 0,
        power: t.power.unwrap_or(0),
        owner: yr_sim::OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }
}

fn retail_unit(
    sim: &Sim,
    kinds: &[String],
    id: &str,
    x: i32,
    speed: Fix,
    weapon: Option<WeaponSpec>,
    owner: u8,
) -> [Command; 2] {
    [
        Command::Spawn {
            kind: kinds.iter().position(|s| s == id).unwrap() as u16,
            x: Fix::from_int(x),
            y: Fix::from_int(9),
            loco: if weapon.is_some() {
                yr_sim::terrain::Loco::Foot
            } else {
                yr_sim::terrain::Loco::Track
            },
            speed,
            hp: 100_000,
            armor: 0,
            weapon,
        },
        Command::AssignOwner {
            id: sim.next_id_peek(),
            owner,
        },
    ]
}

#[test]
fn retail_prism_towers_combine_every_volley() {
    let Some((rules, kinds, mut sim)) = retail_defence_match() else {
        return;
    };
    let site = |id, x, y| retail_own_site(&rules, &kinds, id, x, y);
    sim.step(&[
        site("ATESLA", 20, 9),
        site("ATESLA", 20, 7),
        site("ATESLA", 20, 11),
        site("GAPOWR", 2, 2),
        site("GAPOWR", 4, 2),
    ]);
    let alone = WeaponSpec::from_rules(&rules, "PrismShot")
        .unwrap()
        .damage_against(0);
    let enemy = retail_unit(
        &sim,
        &kinds,
        "MTNK",
        26,
        Fix::ZERO,
        None,
        yr_sim::OWNER_ENEMY,
    );
    let mut volleys = Vec::new();
    let mut hp = 100_000;
    for tick in 0..=180 {
        sim.step(if tick == 0 { &enemy } else { &[] });
        let now = sim.units()[0].hp;
        if now != hp {
            volleys.push((tick, hp - now));
        }
        hp = now;
    }
    // One shot and two helpers at 150% each make four times the damage.
    assert_eq!(
        volleys,
        [0, 45, 90, 135, 180].map(|tick| (tick, alone * 4)),
        "one tower alone deals {alone}"
    );
}

#[test]
fn retail_tesla_trooper_walks_to_a_coil_and_charges_it() {
    let Some((rules, kinds, mut sim)) = retail_defence_match() else {
        return;
    };
    let site = |id, x, y| retail_own_site(&rules, &kinds, id, x, y);
    sim.step(&[site("TESLA", 20, 9), site("GAPOWR", 2, 2)]);
    let bolt = WeaponSpec::from_rules(&rules, "ElectricBolt").unwrap();
    let trooper = sim.next_id_peek();
    let mut orders = retail_unit(
        &sim,
        &kinds,
        "SHK",
        10,
        Fix::from_raw(20),
        Some(bolt),
        yr_sim::OWNER_PLAYER,
    )
    .to_vec();
    orders.push(Command::Attack {
        id: trooper,
        target: 1,
    });
    sim.step(&orders);
    for _ in 0..300 {
        sim.step(&[]);
    }
    let beams = sim
        .drain_events()
        .into_iter()
        .filter(|e| {
            matches!(e, yr_sim::Event::Fired { shooter, target: 1, secondary: true, .. } if *shooter == trooper)
        })
        .count();
    let u = &sim.units()[0];
    assert!(beams >= 3, "{beams} beams from {:?}", (u.x, u.y));
    let charged = WeaponSpec::from_rules(&rules, "OPCoilBolt")
        .unwrap()
        .damage_against(0);
    let enemy = retail_unit(
        &sim,
        &kinds,
        "MTNK",
        26,
        Fix::ZERO,
        None,
        yr_sim::OWNER_ENEMY,
    );
    sim.step(&enemy);
    assert_eq!(sim.units()[1].hp, 100_000 - charged);
    assert_eq!(sim.buildings()[0].hp, 100_000, "charging never hurts");
}

#[test]
fn retail_prism_tower_and_tesla_coil_wind_up_before_firing() {
    let Some((rules, kinds, base)) = retail_defence_match() else {
        return;
    };
    let site = |id, x, y| retail_own_site(&rules, &kinds, id, x, y);
    for (building, weapon, period) in [
        ("ATESLA", "PrismShot", 45 + 28),
        ("TESLA", "CoilBolt", 80 + 28),
    ] {
        let mut sim = base.clone();
        sim.configure_defence_wind_ups(&kinds, &rules);
        assert!(sim.winds_up_defences());
        sim.step(&[site(building, 20, 9), site("GAPOWR", 2, 2)]);
        sim.drain_events();
        let expected_damage = WeaponSpec::from_rules(&rules, weapon)
            .unwrap()
            .damage_against(0);
        let enemy = retail_unit(
            &sim,
            &kinds,
            "MTNK",
            26,
            Fix::ZERO,
            None,
            yr_sim::OWNER_ENEMY,
        );
        let mut wind_ups = Vec::new();
        let mut shots = Vec::new();
        let mut hp = 100_000;
        for tick in 0..=period + 28 {
            sim.step(if tick == 0 { &enemy } else { &[] });
            for e in sim.drain_events() {
                match e {
                    yr_sim::Event::DefenceWindUp { shooter: 1, .. } => wind_ups.push(tick),
                    yr_sim::Event::Fired { shooter: 1, .. } => shots.push(tick),
                    _ => {}
                }
            }
            let now = sim.units()[0].hp;
            if tick == 28 {
                assert_eq!(hp - now, expected_damage, "{building}");
            }
            hp = now;
        }
        assert_eq!(wind_ups, [0, period], "{building}");
        assert_eq!(shots, [28, 28 + period], "{building}");
    }

    // Three installed Prism Towers with wind-up combine every volley for five volleys.
    let mut sim = base.clone();
    sim.configure_defence_wind_ups(&kinds, &rules);
    sim.step(&[
        site("ATESLA", 20, 9),
        site("ATESLA", 20, 7),
        site("ATESLA", 20, 11),
        site("GAPOWR", 2, 2),
        site("GAPOWR", 4, 2),
    ]);
    let alone = WeaponSpec::from_rules(&rules, "PrismShot")
        .unwrap()
        .damage_against(0);
    let enemy = retail_unit(
        &sim,
        &kinds,
        "MTNK",
        26,
        Fix::ZERO,
        None,
        yr_sim::OWNER_ENEMY,
    );
    let mut volleys = Vec::new();
    let mut hp = 100_000;
    for tick in 0..=320 {
        sim.step(if tick == 0 { &enemy } else { &[] });
        let now = sim.units()[0].hp;
        if now != hp {
            volleys.push((tick, hp - now));
        }
        hp = now;
    }
    assert_eq!(
        volleys,
        [28, 101, 174, 247, 320].map(|tick| (tick, alone * 4))
    );
}

#[test]
fn retail_ore_purifier_pays_the_rules_bonus_on_a_delivery() {
    use yr_sim::{
        terrain::{Loco, Overlay},
        Role, TerrainGrid, OWNER_PLAYER,
    };
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let purifier = rules.techno("GAOREP").expect("GAOREP exists");
    assert_eq!(purifier.ore_purifier, Some(true));
    let bonus = rules.globals.purifier_bonus.expect("PurifierBonus exists");
    let kinds: Vec<String> = ["GAREFN", "GAOREP", "GAPOWR", "CMIN"]
        .map(String::from)
        .to_vec();
    let power = |id: &str| rules.techno(id).and_then(|t| t.power).unwrap_or(0);
    let strength = |id: &str| rules.techno(id).and_then(|t| t.strength).unwrap_or(500);
    let run = |with_purifier: bool| -> i64 {
        let mut sim = Sim::new(9);
        let mut grid = TerrainGrid::new(0, 0, 24, 24);
        grid.set_resource(12, 12, Overlay::Ore, 40);
        sim.set_terrain(grid);
        sim.configure_support(&kinds, &rules);
        assert!(sim.has_support());
        let site = |kind: u16, x: u16, y: u16, id: &str, role: Role| Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 2,
            h: 2,
            hp: strength(id),
            armor: 0,
            power: power(id),
            owner: OWNER_PLAYER,
            role,
        };
        let mut cmds = vec![
            site(0, 2, 2, "GAREFN", Role::Refinery),
            site(2, 10, 2, "GAPOWR", Role::Combat),
            site(2, 14, 2, "GAPOWR", Role::Combat),
            Command::Spawn {
                kind: 3,
                x: Fix::from_int(12),
                y: Fix::from_int(12),
                loco: Loco::Track,
                speed: Fix::from_raw(128),
                hp: strength("CMIN"),
                armor: 0,
                weapon: None,
            },
        ];
        if with_purifier {
            cmds.insert(1, site(1, 6, 2, "GAOREP", Role::Combat));
        }
        sim.step(&cmds);
        let miner = sim.units()[0].id;
        sim.step(&[
            Command::AssignOwner {
                id: miner,
                owner: OWNER_PLAYER,
            },
            Command::AssignRole {
                id: miner,
                role: Role::Harvester,
            },
            Command::Harvest { id: miner },
        ]);
        for _ in 0..30_000 {
            sim.step(&[]);
            if let Some(Event::Unloaded { value, .. }) = sim
                .drain_events()
                .into_iter()
                .find(|e| matches!(e, Event::Unloaded { .. }))
            {
                assert_eq!(sim.credits(), value);
                return value;
            }
        }
        panic!("chrono miner delivered ore");
    };
    let plain = run(false);
    let boosted = run(true);
    assert!(plain > 0, "plain delivery {plain}");
    assert_eq!(boosted, plain + bonus.mul_int(plain));
    println!("GAOREP delivery paid {boosted} against {plain} with PurifierBonus {bonus}");
}

#[test]
fn retail_industrial_plant_discounts_vehicle_cost_by_the_rules_bonus() {
    use yr_sim::{Factory, Role, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let plant = rules.techno("NAINDP").expect("NAINDP exists");
    assert_eq!(plant.factory_plant, Some(true));
    let bonus = plant.units_cost_bonus.expect("UnitsCostBonus exists");
    let kinds: Vec<String> = ["NAWEAP", "NAINDP", "NAPOWR"].map(String::from).to_vec();
    let mut sim = Sim::new(9);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    sim.configure_support(&kinds, &rules);
    let site = |kind: u16, x: u16, id: &str, role: Role| Command::PlaceBuilding {
        kind,
        x,
        y: 2,
        w: 2,
        h: 2,
        hp: rules.techno(id).and_then(|t| t.strength).unwrap_or(500),
        armor: 0,
        power: rules.techno(id).and_then(|t| t.power).unwrap_or(0),
        owner: OWNER_PLAYER,
        role,
    };
    sim.step(&[
        site(0, 2, "NAWEAP", Role::WarFactory),
        site(1, 6, "NAINDP", Role::Combat),
        site(2, 10, "NAPOWR", Role::Combat),
        site(2, 14, "NAPOWR", Role::Combat),
    ]);
    assert_eq!(
        sim.support_cost(OWNER_PLAYER, Factory::Vehicle, 1000),
        bonus.mul_int(1000)
    );
    assert_eq!(
        sim.support_cost(OWNER_PLAYER, Factory::Infantry, 1000),
        plant
            .infantry_cost_bonus
            .expect("InfantryCostBonus")
            .mul_int(1000)
    );
    println!(
        "NAINDP vehicle cost 1000 becomes {} with UnitsCostBonus {bonus}",
        bonus.mul_int(1000)
    );
}

#[test]
fn retail_cloning_vats_copy_trained_infantry_for_free() {
    use yr_sim::{terrain::Loco, Factory, Product, Role, TerrainGrid, UnitSpec, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let vats = rules.techno("NACLON").expect("NACLON exists");
    assert_eq!(vats.cloning, Some(true));
    assert_eq!(vats.create_unit_sound.as_deref(), Some("CloningVatsCreate"));
    let kinds: Vec<String> = ["YABARR", "NACLON", "E1"].map(String::from).to_vec();
    let mut sim = Sim::new(9);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.configure_support(&kinds, &rules);
    let site = |kind: u16, x: u16, id: &str, role: Role| Command::PlaceBuilding {
        kind,
        x,
        y: 2,
        w: 2,
        h: 2,
        hp: rules.techno(id).and_then(|t| t.strength).unwrap_or(500),
        armor: 0,
        power: rules.techno(id).and_then(|t| t.power).unwrap_or(0),
        owner: OWNER_PLAYER,
        role,
    };
    sim.step(&[
        site(0, 2, "YABARR", Role::Barracks),
        site(1, 8, "NACLON", Role::Combat),
    ]);
    sim.set_credits(10_000);
    let product = Product::Unit(UnitSpec {
        loco: Loco::Foot,
        speed: Fix::from_raw(128),
        hp: rules.techno("E1").and_then(|t| t.strength).unwrap_or(100),
        armor: 0,
        weapon: None,
        role: Role::Combat,
    });
    sim.step(&[Command::Produce {
        factory: Factory::Infantry,
        kind: 2,
        product,
        cost: 100,
        ticks: 2,
    }]);
    let mut cloned = false;
    for _ in 0..60 {
        sim.step(&[]);
        cloned |= sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Cloned { .. }));
        if sim.units().len() == 2 {
            break;
        }
    }
    assert!(cloned, "the vats announced a clone");
    assert_eq!(sim.units().len(), 2);
    assert!(sim.units().iter().all(|u| u.kind == 2));
    assert_eq!(
        sim.credits(),
        10_000 - 100,
        "only the trained soldier was paid for"
    );
    println!("NACLON cloned E1 for free; credits {}", sim.credits());
}

#[test]
fn retail_grinder_pays_the_soylent_of_a_ground_tank() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let grinder = rules.techno("YAGRND").expect("YAGRND exists");
    assert_eq!(grinder.grinding, Some(true));
    let tank = rules.techno("HTNK").expect("HTNK exists");
    let soylent = tank.soylent.expect("HTNK Soylent exists");
    let kinds: Vec<String> = ["YAGRND", "HTNK"].map(String::from).to_vec();
    let mut sim = Sim::new(9);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.configure_support(&kinds, &rules);
    sim.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 4,
            y: 4,
            w: 2,
            h: 2,
            hp: grinder.strength.unwrap_or(500),
            armor: 0,
            power: grinder.power.unwrap_or(0),
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(3),
            y: Fix::from_int(4),
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: tank.strength.unwrap_or(100),
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[Command::EnterBuilding { id: 2, building: 1 }]);
    let mut paid = None;
    for _ in 0..60 {
        sim.step(&[]);
        paid = sim
            .drain_events()
            .into_iter()
            .find_map(|e| match e {
                Event::Ground { value, .. } => Some(value),
                _ => None,
            })
            .or(paid);
        if sim.units().is_empty() {
            break;
        }
    }
    assert!(sim.units().is_empty(), "the tank was ground");
    assert_eq!(paid, Some(soylent));
    assert_eq!(sim.credits(), soylent);
    println!("YAGRND paid {soylent} for an HTNK");
}

#[test]
fn retail_bio_reactor_adds_extra_power_for_each_soldier_inside() {
    use yr_sim::{terrain::Loco, Role, TerrainGrid, OWNER_PLAYER};
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    let rules = Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI"));
    let reactor = rules.techno("YAPOWR").expect("YAPOWR exists");
    assert_eq!(reactor.infantry_absorb, Some(true));
    let extra = reactor.extra_power.expect("ExtraPower exists");
    let capacity = reactor.passengers.expect("Passengers exists");
    let base = reactor.power.expect("Power exists");
    let kinds: Vec<String> = ["YAPOWR", "E1"].map(String::from).to_vec();
    let mut sim = Sim::new(9);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.configure_support(&kinds, &rules);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 4,
        y: 4,
        w: 2,
        h: 2,
        hp: reactor.strength.unwrap_or(500),
        armor: 0,
        power: base,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    assert_eq!(sim.power_of(OWNER_PLAYER).0, base);
    let spawn = |x: i32| Command::Spawn {
        kind: 1,
        x: Fix::from_int(x),
        y: Fix::from_int(4),
        loco: Loco::Foot,
        speed: Fix::from_raw(128),
        hp: rules.techno("E1").and_then(|t| t.strength).unwrap_or(100),
        armor: 0,
        weapon: None,
    };
    sim.step(&[spawn(3), spawn(7)]);
    let ids: Vec<u32> = sim.units().iter().map(|u| u.id).collect();
    for id in ids {
        sim.step(&[Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        }]);
        sim.step(&[Command::EnterBuilding { id, building: 1 }]);
        for _ in 0..60 {
            sim.step(&[]);
            if sim.units().iter().all(|u| u.id != id) {
                break;
            }
        }
    }
    assert_eq!(sim.support_occupants(1).len(), 2);
    assert!(2 <= capacity, "retail reactor holds at least two");
    assert_eq!(sim.power_of(OWNER_PLAYER).0, base + 2 * extra);
    println!(
        "YAPOWR with two inside produces {} (base {base} plus 2 x {extra})",
        base + 2 * extra
    );
}
