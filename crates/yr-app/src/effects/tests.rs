use super::*;
use crate::retail_directory;
use yr_sim::{Command, OWNER_PLAYER};

#[test]
fn retail_damage_smoke_has_global_and_per_emitter_caps_without_duplicate_tick_emission() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "EB1.MMX", 42).unwrap();
    let kind = session.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    session.sim = yr_sim::Sim::new(42);
    let spawn = Command::Spawn {
        kind,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::ZERO,
        hp: 300,
        armor: 5,
        weapon: None,
    };
    session.sim.step(&vec![spawn; 140]);
    let health: Vec<_> = (1..=140)
        .map(|id| Command::SetMapUnitHealth { id, health: 128 })
        .collect();
    session.sim.step(&health);
    session.sim.step(&[]);
    let mut scene = Particles::default();
    let save = crate::snapshot::encode(&session).unwrap();
    scene.update(&session.particle_sources, session.sight(), &[]);
    assert_eq!(scene.smoke.len(), MAX_SMOKE);
    assert_eq!(scene.smoke.first().unwrap().emitter, 13);
    assert_eq!(scene.smoke.last().unwrap().emitter, 140);
    let first_born = scene.smoke[0].born;
    scene.update(&session.particle_sources, session.sight(), &[]);
    assert_eq!(scene.smoke.len(), MAX_SMOKE);
    assert!(scene.smoke.iter().all(|p| p.born == first_born));
    assert_eq!(crate::snapshot::encode(&session).unwrap(), save);
    let remove: Vec<_> = (2..=140).map(|id| Command::Remove { id }).collect();
    session.sim.step(&remove);
    scene.update(&session.particle_sources, session.sight(), &[]);
    assert_eq!(scene.smoke.len(), MAX_SMOKE, "old puffs survive removal");
    for _ in 0..90 {
        session.sim.step(&[]);
        scene.update(&session.particle_sources, session.sight(), &[]);
        assert!(scene.smoke.len() <= MAX_SMOKE);
        assert!(scene.smoke.iter().filter(|p| p.emitter == 1).count() <= 7);
    }
    assert_eq!(scene.smoke.len(), 7);
    assert!(scene.smoke.iter().all(|p| p.emitter == 1));
    session.sim.step(&[Command::Destroy { id: 1 }]);
    // SmallGreySmoke's even-stamp clip ends at age 77. The newest puff
    // can be born on the last damaged tick, so this clears that one too.
    for _ in 0..80 {
        session.sim.step(&[]);
    }
    scene.update(&session.particle_sources, session.sight(), &[]);
    assert!(scene.smoke.is_empty());
}

#[test]
fn retail_building_impacts_and_destruction_retain_their_foundation() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap())),
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "EB1.MMX", 42).unwrap();
    let yard = session.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
    let tank = session.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    session.sim = yr_sim::Sim::new(42);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 12, 12));
    let mut weapon = yr_sim::WeaponSpec::from_rules(&rules, "105mm").unwrap();
    weapon.projectile_speed = Fix::ZERO;
    weapon.rof_ticks = 1;
    session.sim.step(&[
        Command::PlaceBuilding {
            kind: yard,
            x: 2,
            y: 2,
            w: 4,
            h: 4,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_ENEMY,
            role: yr_sim::Role::ConstructionYard,
        },
        Command::Spawn {
            kind: tank,
            x: Fix::ONE,
            y: Fix::from_int(3),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
    ]);
    session.sim.drain_events();
    let mut bank = SpriteBank::open(dir, "EB1.MMX").unwrap();
    let mut scene = EffectScene::default();
    scene.remember(&session);
    session.step(&[Command::Attack { id: 2, target: 1 }]);
    let events = session.sim.drain_events();
    scene.update(&session, &events, &mut bank);
    let foundation = Some(Foundation {
        cell: (2, 2),
        size: (4, 4),
    });
    let impact = scene.active.iter().find(|e| e.name == "S_CLSN22").unwrap();
    assert_eq!(impact.foundation, foundation);
    assert_eq!((impact.x, impact.y), (Fix::from_int(4), Fix::from_int(4)));
    let muzzle = scene.active.iter().find(|e| e.name == "GUNFIRE").unwrap();
    assert_eq!(muzzle.foundation, None);
    let facing = session
        .sim
        .units()
        .iter()
        .find(|u| u.id == 2)
        .unwrap()
        .facing;
    assert_eq!(
        muzzle.offset,
        yr_render::firing_offset(facing, [150, 0, 100])
    );
    session.step(&[Command::Destroy { id: 1 }]);
    let events = session.sim.drain_events();
    scene.update(&session, &events, &mut bank);
    assert!(session.sim.buildings().is_empty());
    let blasts: Vec<_> = scene
        .active
        .iter()
        .filter(|e| e.born >= session.sim.tick())
        .collect();
    assert_eq!(blasts.len(), 16);
    let mut cells = std::collections::BTreeSet::new();
    for effect in &blasts {
        assert_eq!(effect.foundation, foundation);
        let cell = (effect.x.to_int_floor(), effect.y.to_int_floor());
        assert!((2..6).contains(&cell.0) && (2..6).contains(&cell.1));
        assert!(cells.insert(cell));
    }
    let bytes = crate::snapshot::encode(&session).unwrap();
    crate::snapshot::restore(&mut session, &bytes).unwrap();
    let resumed = EffectScene::resume(&session, &mut bank);
    assert_eq!(
        resumed.active.len(),
        scene.active.len(),
        "restore the whole foundation"
    );
    for (a, b) in resumed.active.iter().zip(&scene.active) {
        assert_eq!(
            (&a.name, a.x, a.y, a.born, a.foundation),
            (&b.name, b.x, b.y, b.born, b.foundation)
        );
    }
    // Unknown targets keep the authoritative impact point without inventing
    // the foundation of another building at the same coordinates.
    scene.update(
        &session,
        &[Event::Impact {
            flight_from: None,
            target: 999,
            x: Fix::from_int(4),
            y: Fix::from_int(4),
            origin: Some(yr_sim::ShotOrigin {
                shooter: 2,
                weapon: weapon.source,
                damage: weapon.damage,
            }),
        }],
        &mut bank,
    );
    assert_eq!(scene.active.last().unwrap().foundation, None);
}

#[test]
fn retail_infantry_deaths_use_lethal_weapon_after_saved_flight_and_shooter_loss() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap())),
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "EB1.MMX", 42).unwrap();
    let kind = session.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let mut bank = SpriteBank::open(dir, "EB1.MMX").unwrap();
    for (weapon, expected) in [
        ("M60", Some(1)),
        ("HoverMissile", Some(2)),
        ("ElectricBolt", Some(5)),
        ("PsiWave", Some(6)),
        ("SuperPsiWave", Some(6)),
        ("RadBeamWeapon", Some(7)),
        ("RadEruptionWeapon", Some(7)),
        ("Virusgun", Some(8)),
        ("VirusgunE", Some(8)),
        ("Punch", Some(10)),
        ("PunchE", Some(10)),
        ("105mm", Some(3)),
        ("120mm", Some(3)),
        ("PsychicJab", Some(4)),
        ("MirageGun", Some(4)),
    ] {
        session.sim = yr_sim::Sim::new(42);
        let mut spec = yr_sim::WeaponSpec::from_rules(&rules, weapon).unwrap();
        assert_eq!(
            bank.infantry_death_sequence("E1", spec.source.unwrap()),
            expected
        );
        // Keep the synthetic flight alive through restore, including the
        // short PsiWave/Punch ranges. Their retail projectiles are instant.
        spec.projectile_speed = Fix::from_raw(if matches!(expected, Some(6 | 10)) {
            64
        } else {
            128
        });
        let spawn = |x, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: yr_sim::terrain::Loco::Foot,
            speed: Fix::from_raw(32),
            hp: 1,
            armor: 0,
            weapon,
        };
        session.sim.step(&[
            spawn(
                if matches!(expected, Some(6 | 10)) {
                    2
                } else {
                    1
                },
                Some(spec),
            ),
            spawn(3, None),
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        session.sim.drain_events();
        session.sim.step(&[Command::Destroy { id: 1 }]);
        session.sim.drain_events();
        session.sim.step(&[Command::Move {
            id: 2,
            x: Fix::from_int(4),
            y: Fix::ONE,
        }]);
        session.sim.drain_events();
        assert_eq!(session.sim.projectiles().len(), 1, "{weapon} in flight");
        let save = crate::snapshot::encode(&session).unwrap();
        crate::snapshot::restore(&mut session, &save).unwrap();
        let mut scene = EffectScene::default();
        scene.remember(&session);
        let mut died = false;
        for _ in 0..12 {
            scene.remember(&session);
            session.sim.step(&[]);
            let events = session.sim.drain_events();
            let save = crate::snapshot::encode(&session).unwrap();
            let hash = session.sim.state_hash();
            scene.update(&session, &events, &mut bank);
            assert_eq!(session.sim.state_hash(), hash);
            assert_eq!(crate::snapshot::encode(&session).unwrap(), save);
            if events.contains(&Event::Died { id: 2 }) {
                died = true;
                assert_eq!(scene.deaths.first().map(|d| d.sequence), expected);
                if let Some(death) = scene.deaths.first() {
                    let position = events
                        .iter()
                        .find_map(|e| match *e {
                            Event::FatalHit {
                                target: 2, x, y, ..
                            } => Some((x, y)),
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(
                        (&*death.kind, death.owner, death.x, death.y, death.born),
                        (
                            "E1",
                            yr_sim::OWNER_ENEMY,
                            position.0,
                            position.1,
                            session.sim.tick()
                        )
                    );
                    assert!(
                        death.x > Fix::from_int(3),
                        "death uses the moved fatal-hit position"
                    );
                }
                break;
            }
        }
        assert!(died, "{weapon} must arrive after restore");
        // Sim updates expire the one-shot even if no frame was drawn.
        for _ in 0..80 {
            session.sim.step(&[]);
        }
        scene.update(&session, &[], &mut bank);
        assert!(scene.deaths.is_empty());
        assert!(EffectScene::default().deaths.is_empty());
    }
    // A victim created and reassigned in the fatal tick has no previous pose.
    session.sim = yr_sim::Sim::new(42);
    let spawn = |weapon| Command::Spawn {
        kind,
        x: Fix::ONE,
        y: Fix::ONE,
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ZERO,
        hp: 1,
        armor: 0,
        weapon,
    };
    session.sim.step(&[
        spawn(yr_sim::WeaponSpec::from_rules(&rules, "M60")),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    let mut scene = EffectScene::default();
    scene.remember(&session);
    assert!(!scene.entities.contains_key(&2));
    session.sim.step(&[
        spawn(None),
        Command::AssignOwner {
            id: 2,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    let events = session.sim.drain_events();
    scene.update(&session, &events, &mut bank);
    assert_eq!(scene.deaths.len(), 1);
    assert_eq!(
        (
            &*scene.deaths[0].kind,
            scene.deaths[0].owner,
            scene.deaths[0].facing
        ),
        ("E1", yr_sim::OWNER_ENEMY, 128)
    );
}

#[test]
fn retail_impacts_use_the_fired_weapon_after_shooter_death_and_restore() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let mut ini =
        yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    let map =
        yr_formats::MapFile::parse(&String::from_utf8_lossy(fs.read("EB1.MMX").unwrap())).unwrap();
    ini.merge_from(&map.ini);
    let art = yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap()));
    let rules = yr_rules::Rules::load(&ini, &art);
    let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    let kind = u16::try_from(session.kinds.iter().position(|k| k == "MTNK").unwrap()).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    assert!(bank.impact_effect(u64::MAX, 100).is_none());
    for (weapon, expected) in [("105mm", "S_CLSN22"), ("M60", "PIFFPIFF")] {
        session.sim = yr_sim::Sim::new(42);
        let mut spec = yr_sim::WeaponSpec::from_rules(&rules, weapon).unwrap();
        let delivered = spec.damage;
        assert_eq!(
            bank.impact_effect(spec.source.unwrap(), delivered)
                .as_deref(),
            Some(expected)
        );
        spec.projectile_speed = Fix::from_raw(128);
        let spawn = |x, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 2000,
            armor: 5,
            weapon,
        };
        session.sim.step(&[
            spawn(1, Some(spec)),
            spawn(5, None),
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        assert!(!session
            .sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Impact { .. })));
        session.sim.step(&[Command::Destroy { id: 1 }]);
        session.sim.drain_events();
        let save = crate::snapshot::encode(&session).unwrap();
        crate::snapshot::restore(&mut session, &save).unwrap();
        // Rebuild presentation after loading: there is no remembered shooter.
        let mut scene = EffectScene::default();
        scene.remember(&session);
        assert!(!scene.entities.contains_key(&1));
        let mut impacts = 0;
        for _ in 0..20 {
            session.sim.step(&[]);
            let events = session.sim.drain_events();
            let hash = session.sim.state_hash();
            let bytes = crate::snapshot::encode(&session).unwrap();
            scene.update(&session, &events, &mut bank);
            assert_eq!(session.sim.state_hash(), hash);
            assert!(crate::snapshot::encode(&session).unwrap() == bytes);
            if events.iter().any(|e| matches!(e, Event::Impact { .. })) {
                impacts += 1;
                assert_eq!(scene.active.len(), 1);
                assert_eq!(
                    scene.active[0].name, expected,
                    "same MTNK source/victim types, different fired weapons"
                );
                assert_eq!(
                    (scene.active[0].x, scene.active[0].y),
                    (Fix::from_int(5), Fix::ONE)
                );
            }
        }
        assert_eq!(impacts, 1);
        assert_eq!(session.sim.units()[0].hp, 2000 - spec.damage_against(5));
        scene.active.clear();
        scene.update(
            &session,
            &[Event::Impact {
                flight_from: None,
                target: 2,
                x: Fix::from_int(5),
                y: Fix::ONE,
                origin: None,
            }],
            &mut bank,
        );
        assert!(
            scene.active.is_empty(),
            "old in-flight shots have no guessed art"
        );
    }
}

#[test]
fn retail_muzzle_art_does_not_show_where_a_hidden_boat_lies() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "EB1.MMX", 42).unwrap();
    session.sim.set_ai(None);
    let mut bank = SpriteBank::open(dir, "EB1.MMX").unwrap();
    let own = session
        .sim
        .units()
        .iter()
        .find(|u| {
            u.owner == OWNER_PLAYER
                && bank
                    .muzzle_effect(&session.kinds[usize::from(u.kind)], u.facing)
                    .is_some()
        })
        .unwrap()
        .clone();
    // Rules of this test's own send that tank's kind under.
    let kind = &session.kinds[usize::from(own.kind)];
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&format!(
            "[General]\nCloakDelay=.001\nCloakingStages=1\n[VehicleTypes]\n0={kind}\n\
             [{kind}]\nUnderwater=yes\nCloakable=yes\n"
        )),
        &Default::default(),
    );
    session.sim.configure_diving(&session.kinds, &rules);
    // And put it in water.
    let mut grid = session.sim.terrain().unwrap().clone();
    let (x, y) = (own.x.to_int_floor() as u16, own.y.to_int_floor() as u16);
    grid.cell_mut(x, y).unwrap().ground = yr_sim::terrain::Ground::Water;
    session.sim.set_terrain(grid);
    let enemy = session.sim.next_id_peek();
    session.step(&[
        Command::Spawn {
            kind: own.kind,
            x: own.x,
            y: own.y,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy,
            owner: yr_sim::OWNER_ENEMY,
        },
    ]);
    for _ in 0..5 {
        session.step(&[]);
    }
    for (shooter, flashes) in [(own.id, 1), (enemy, 0)] {
        assert!(session.sim.submerged(shooter));
        let mut scene = EffectScene::default();
        scene.remember(&session);
        let fired = Event::Fired {
            follow_up: false,
            elite: false,
            secondary: false,
            mode: None,
            shooter,
            target: 0,
        };
        scene.update(&session, &[fired], &mut bank);
        assert_eq!(scene.active.len(), flashes);
    }
}

#[test]
fn retail_effects_follow_shots_deaths_and_leave_sim_and_saves_unchanged() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "EB1.MMX", 42).unwrap();
    session.sim.set_ai(None);
    let mut bank = SpriteBank::open(dir, "EB1.MMX").unwrap();
    let mut scene = EffectScene::default();
    let tank = session
        .sim
        .units()
        .iter()
        .find(|u| {
            u.owner == OWNER_PLAYER
                && u.weapon.is_some()
                && bank
                    .muzzle_effect(&session.kinds[usize::from(u.kind)], u.facing)
                    .as_deref()
                    == Some("GUNFIRE")
                && bank
                    .destruction_effect(&session.kinds[usize::from(u.kind)])
                    .is_some()
        })
        .unwrap()
        .clone();
    let kind = &session.kinds[usize::from(tank.kind)];
    assert_eq!(
        bank.muzzle_effect(kind, tank.facing).as_deref(),
        Some("GUNFIRE")
    );
    for facing in [0, 32, 64, 96, 128, 160, 192, 224] {
        let name = bank.muzzle_effect("E1", facing).unwrap();
        assert!(name.starts_with("MGUN-"));
        assert!(bank.get_effect(&name, 0).is_some());
    }
    scene.remember(&session);
    session.step(&[Command::Destroy { id: tank.id }]);
    let hash = session.sim.state_hash();
    let save = crate::snapshot::encode(&session).unwrap();
    scene.update(
        &session,
        &[
            Event::Fired {
                follow_up: false,
                elite: false,
                secondary: false,
                mode: None,
                shooter: tank.id,
                target: 0,
            },
            Event::Died { id: tank.id },
        ],
        &mut bank,
    );
    assert_eq!(
        scene.active.len(),
        2,
        "a shooter which dies in the same tick retains both effects"
    );
    assert_eq!((scene.active[0].x, scene.active[0].y), (tank.x, tank.y));
    assert_eq!(scene.active[0].name, "GUNFIRE");
    assert_eq!(scene.active[1].name, "TWLT070");
    for _ in 0..10 {
        assert!(bank.get_effect(&scene.active[0].name, 0).is_some());
    }
    assert_eq!(session.sim.state_hash(), hash);
    assert_eq!(crate::snapshot::encode(&session).unwrap(), save);
    scene.remember(&session);
    let survivor = session
        .sim
        .units()
        .iter()
        .find(|u| {
            u.owner == OWNER_PLAYER
                && bank
                    .muzzle_effect(&session.kinds[usize::from(u.kind)], u.facing)
                    .is_some()
        })
        .unwrap()
        .id;
    let events = vec![
        Event::Fired {
            follow_up: false,
            elite: false,
            secondary: false,
            mode: None,
            shooter: survivor,
            target: 0
        };
        300
    ];
    scene.update(&session, &events, &mut bank);
    assert_eq!(scene.active.len(), MAX_EFFECTS);
    for _ in 0..300 {
        session.step(&[]);
    }
    scene.update(&session, &[], &mut bank);
    assert!(
        scene.active.is_empty(),
        "one-shot art expires without any redraws"
    );
    let restored = EffectScene::default();
    assert!(
        restored.active.is_empty(),
        "transient effects are not replayed on load"
    );
}

#[test]
fn retail_line_trail_history_is_bounded_and_expires_without_draws() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap())),
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    session.sim = yr_sim::Sim::new(1);
    session.sim.step(&[]);
    let mut scene = Particles::default();
    let event = Event::ProjectileMoved {
        from: (Fix::ZERO, Fix::ZERO),
        to: (Fix::ONE, Fix::ONE),
        origin: Some(yr_sim::ShotOrigin {
            shooter: 999,
            weapon: Some(rules.weapons.get("HoverMissile").unwrap().source_id()),
            damage: 25,
        }),
    };
    let hash = session.sim.state_hash();
    let save = crate::snapshot::encode(&session).unwrap();
    scene.update(
        &session.particle_sources,
        session.sight(),
        &vec![event; 600],
    );
    assert_eq!(scene.trails.len(), MAX_TRAILS);
    let old_count = scene.trails.len();
    assert_eq!(session.sim.state_hash(), hash);
    assert_eq!(crate::snapshot::encode(&session).unwrap(), save);
    session.sim.step(&[]);
    scene.update(
        &session.particle_sources,
        session.sight(),
        &[
            Event::ProjectileMoved {
                from: (Fix::ONE, Fix::ONE),
                to: (Fix::ONE, Fix::ONE),
                origin: None,
            },
            Event::ProjectileMoved {
                from: (Fix::ZERO, Fix::ZERO),
                to: (Fix::ONE, Fix::ONE),
                origin: None,
            },
        ],
    );
    assert_eq!(scene.trails.len(), old_count);
    session.sim = yr_sim::Sim::new(1);
    scene.update(&session.particle_sources, session.sight(), &[]);
    assert!(
        scene.trails.is_empty(),
        "future trails are discarded after clock replacement"
    );
    session.sim.step(&[]);
    scene.update(&session.particle_sources, session.sight(), &[event]);
    assert_eq!(scene.trails.len(), 1);
    let mut later = session;
    for _ in 0..16 {
        later.sim.step(&[]);
    }
    scene.update(&later.particle_sources, later.sight(), &[]);
    assert!(scene.trails.is_empty());
}

#[test]
fn retail_projectile_trailer_history_is_bounded_and_ignores_missing_provenance() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap())),
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    session.sim = yr_sim::Sim::new(42);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let mut scene = EffectScene::default();
    let event = |weapon| Event::ProjectileMoved {
        from: (Fix::ZERO, Fix::ZERO),
        to: (Fix::ONE, Fix::ONE),
        origin: Some(yr_sim::ShotOrigin {
            shooter: 999,
            weapon,
            damage: 100,
        }),
    };
    let source = Some(rules.weapons.get("SubTorpedo").unwrap().source_id());
    let hash = session.sim.state_hash();
    let save = crate::snapshot::encode(&session).unwrap();
    scene.update(&session, &vec![event(source); 600], &mut bank);
    assert_eq!(scene.active.len(), MAX_EFFECTS);
    assert!(scene
        .active
        .iter()
        .all(|e| e.name == "BBBLELRG" && e.foundation.is_none()));
    let count = scene.active.len();
    scene.update(
        &session,
        &[
            event(None),
            event(Some(u64::MAX)),
            Event::ProjectileMoved {
                from: (Fix::ONE, Fix::ONE),
                to: (Fix::ONE, Fix::ONE),
                origin: Some(yr_sim::ShotOrigin {
                    shooter: 999,
                    weapon: source,
                    damage: 100,
                }),
            },
        ],
        &mut bank,
    );
    assert_eq!(scene.active.len(), count);
    assert_eq!(session.sim.state_hash(), hash);
    assert_eq!(crate::snapshot::encode(&session).unwrap(), save);
    scene.active.clear();
    session.sim.step(&[]); // Tick one is outside the three-tick bubble emission phase.
    scene.update(&session, &[event(source)], &mut bank);
    assert!(scene.active.is_empty());
    session.sim.step(&[]);
    session.sim.step(&[]);
    scene.update(&session, &[event(source)], &mut bank);
    assert_eq!(scene.active.len(), 1);
    for _ in 0..300 {
        session.sim.step(&[]);
    }
    scene.update(&session, &[], &mut bank);
    assert!(scene.active.is_empty(), "clips expire without redraws");
}

#[test]
fn retail_power_plant_blasts_are_staggered_and_follow_the_foundation() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let dir = dir.to_str().unwrap();
    let mut session = crate::session::load(dir, "XMP29U2.MAP", 42).unwrap();
    let kind = session.kinds.iter().position(|id| id == "GAPOWR").unwrap() as u16;
    session.sim = yr_sim::Sim::new(42);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 12, 12));
    session.sim.step(&[Command::PlaceBuilding {
        kind,
        x: 4,
        y: 5,
        w: 2,
        h: 2,
        hp: 100,
        armor: 0,
        power: 100,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }]);
    session.sim.drain_events();
    let mut scene = EffectScene::default();
    let mut bank = SpriteBank::open(dir, "XMP29U2.MAP").unwrap();
    scene.remember(&session);
    session.sim.step(&[Command::Destroy { id: 1 }]);
    let events = session.sim.drain_events();
    let saved = session.sim.save_bytes().unwrap();
    let tick = session.sim.tick();
    scene.update(&session, &events, &mut bank);
    assert_eq!(scene.active.len(), 4);
    let mut cells = std::collections::BTreeSet::new();
    let mut delays = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for e in &scene.active {
        assert_eq!(
            e.foundation,
            Some(Foundation {
                cell: (4, 5),
                size: (2, 2)
            })
        );
        assert!(e.born >= tick && e.born - tick <= 3);
        delays.insert(e.born - tick);
        cells.insert((e.x.to_int_floor(), e.y.to_int_floor()));
        names.insert(e.name.to_ascii_uppercase());
    }
    assert_eq!(cells, [(4, 5), (5, 5), (4, 6), (5, 6)].into());
    assert!(delays.len() > 1 && names.len() > 1);
    assert!(names.iter().all(|name| [
        "TWLT070", "S_BANG48", "S_BRNL58", "S_CLSN58", "S_TUMU60", "GTPOWEXP"
    ]
    .contains(&name.as_str())));
    println!(
        "Power plant at tick {tick}: {} cells, delays {delays:?}, {} distinct clips",
        cells.len(),
        names.len()
    );
    assert_eq!(session.sim.save_bytes().unwrap(), saved);
    for i in 1..=180 {
        session.sim.step(&[]);
        scene.update(&session, &[], &mut bank);
        if i <= 3 {
            assert_eq!(scene.active.len(), 4);
        }
    }
    assert!(scene.active.is_empty());
}

// Keep the same live shot, target and clock. Only the terrain underneath
// the missile changes, so neither motor timing nor launch art can mask a jump.
fn check_missile_height(
    display: &mut Session,
    flight: &yr_sim::Sim,
    shot: &yr_sim::Projectile,
) -> bool {
    let x = shot.x.to_int_floor();
    if !(5..8).contains(&x) {
        return false;
    }
    display.sim = flight.clone();
    let flat = display.projectile_frame(shot).unwrap();
    let mut grid = display.sim.terrain().unwrap().clone();
    for cell in 5..8 {
        grid.cell_mut(cell, 2).unwrap().height = 2;
    }
    display.sim.set_terrain(grid);
    let raised = display.projectile_frame(shot).unwrap();
    assert_eq!(raised.position, flat.position);
    assert_eq!(raised.pitch, flat.pitch);
    assert_eq!(raised.nose_fraction, flat.nose_fraction);
    assert_eq!(raised.offset.0, flat.offset.0);
    assert!((raised.offset.1 - 30. - flat.offset.1).abs() < 0.001);

    // The four installed launchers all cross this strip after lift.
    // Alter only the endpoints and keep the shot itself in the same cell.
    let mut grid = display.sim.terrain().unwrap().clone();
    grid.cell_mut(11, 2).unwrap().height = 4;
    display.sim.set_terrain(grid.clone());
    let uphill = display.projectile_frame(shot).unwrap();
    grid.cell_mut(11, 2).unwrap().height = 0;
    grid.cell_mut(2, 2).unwrap().height = 4;
    display.sim.set_terrain(grid);
    let downhill = display.projectile_frame(shot).unwrap();
    assert!(downhill.pitch < flat.pitch && flat.pitch < uphill.pitch);
    for frame in [uphill, downhill] {
        assert_eq!(frame.position, flat.position);
        assert_eq!(frame.motion, flat.motion);
        assert_eq!(frame.nose_fraction, flat.nose_fraction);
    }
    true
}

#[test]
fn retail_missile_launchers_resolve_spawned_bodies_and_payloads() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &art);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let mut checked = 0;
    let mut display = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 3).unwrap();
    for unit in rules.technos() {
        let Some(spawn) = ini.value(&unit.id, "Spawns") else {
            continue;
        };
        if ini.section(spawn).and_then(|s| s.get_bool("MissileSpawn")) != Some(true) {
            continue;
        }
        let mut weapons = [&unit.primary, &unit.secondary]
            .into_iter()
            .flatten()
            .filter(|w| ini.section(w).and_then(|s| s.get_bool("Spawner")) == Some(true));
        let id = weapons.next().unwrap();
        assert!(weapons.next().is_none());
        let weapon = rules.weapons.get(id).unwrap();
        let missile = weapon.missile.as_ref().unwrap();
        assert_eq!(missile.aircraft, spawn);
        let spec = yr_sim::WeaponSpec::from_rules(&rules, id).unwrap();
        let source = spec.source.unwrap();
        let raw = yr_sim::WeaponSpec::trigger(&rules, id).unwrap();
        assert_eq!(raw.projectile_speed, Fix::ZERO);
        assert!(spec.projectile_speed > Fix::ZERO);
        let (damage, wh, rocker, first, hit) = match spawn {
            "V3ROCKET" => (200, "V3WH", true, [1, 3, 5, 7], 117),
            "DMISL" => (300, "DMISLWH", false, [3, 6, 10, 13], 123),
            "CMISL" => (200, "CMISLWH", false, [4, 8, 12, 16], 159),
            _ => panic!("unexpected missile {spawn}"),
        };
        assert_eq!(spec.damage, damage);
        assert_eq!(weapon.impact_warhead(), Some(wh));
        assert_eq!(ini.section(wh).unwrap().get_bool("Rocker"), Some(rocker));
        let kinds = [unit.id.clone(), "MTNK".to_owned()];
        let sources = particles::Sources::load(&fs, &rules, &ini, &art, &kinds, &|| false).unwrap();
        let mut particles = Particles::default();
        let mut sim = yr_sim::Sim::new(3);
        sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 8));
        sim.configure_launchers(&kinds, &rules);
        sim.configure_minimum_ranges(&kinds, &rules);
        let spawn_unit = |kind, x, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(2),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 4,
            weapon,
        };
        let launch_at = |x| {
            [
                spawn_unit(
                    0,
                    2,
                    yr_sim::WeaponSpec::trigger(&rules, unit.primary.as_ref().unwrap()),
                ),
                Command::AssignOwner {
                    id: 1,
                    owner: OWNER_PLAYER,
                },
                spawn_unit(1, x, None),
                Command::AssignOwner {
                    id: 2,
                    owner: OWNER_PLAYER,
                },
                Command::Attack { id: 1, target: 2 },
            ]
        };
        let minimum = if spawn == "V3ROCKET" { 5 } else { 8 };
        assert_eq!(
            weapon.minimum_range.unwrap().to_leptons(),
            i64::from(minimum) * 256
        );
        for distance in [minimum - 1, minimum, minimum + 1] {
            let mut probe = sim.clone();
            probe.step(&launch_at(2 + distance));
            let shooter = &probe.units()[0];
            let eligible = distance >= minimum;
            assert_eq!(probe.can_attack_target(shooter, 2), eligible);
            assert_eq!(shooter.shots, u32::from(eligible));
            assert_eq!(probe.projectiles().len(), usize::from(eligible));
            assert_eq!(probe.units()[1].hp, 1000);
            println!(
                "BOUNDARY {} {distance} {eligible} {}",
                unit.id, shooter.shots
            );
        }
        sim.step(&launch_at(11));
        assert_eq!(sim.units()[1].hp, 1000);
        assert_eq!(sim.projectiles()[0].origin.unwrap().weapon, Some(source));
        assert_eq!(
            sim.projectiles()[0].launch.unwrap().remaining + 1,
            missile.pause + missile.rise
        );
        sim.drain_events();
        // Fire a second copy three ticks later, then remove both launchers.
        // Only warheads with rocking enabled may carry a lean through contact.
        display.particle_sources = sources;
        let mut double = sim.clone();
        let mut saw_distinct_poses = false;
        let mut body = Particles::default();
        double.step(&[Command::Destroy { id: 1 }]);
        double.step(&[]);
        double.step(&[
            spawn_unit(
                0,
                2,
                yr_sim::WeaponSpec::trigger(&rules, unit.primary.as_ref().unwrap()),
            ),
            Command::AssignOwner {
                id: 3,
                owner: OWNER_PLAYER,
            },
            Command::Attack { id: 3, target: 2 },
        ]);
        double.step(&[Command::Destroy { id: 3 }]);
        assert_eq!(double.projectiles().len(), 2);
        while double.tick() < hit + 3 {
            double.step(&[]);
            let events = double.drain_events();
            if !saw_distinct_poses && double.projectiles().len() == 2 {
                display.sim = double.clone();
                let mut shots = double
                    .projectiles()
                    .iter()
                    .filter_map(|p| display.projectile_frame(p));
                if let (Some(a), Some(b)) = (shots.next(), shots.next()) {
                    saw_distinct_poses = a.pitch != b.pitch;
                }
            }
            body.update(
                &display.particle_sources,
                crate::visibility::Sight::new(&double, true),
                &events,
            );
        }
        assert!(double.projectiles().is_empty());
        assert!(saw_distinct_poses);
        assert_eq!(double.units()[0].hp, 1000 - 2 * spec.damage_against(4));
        let contact = body.vehicle_tilt(2, hit + 3, 0.);
        let next = body.vehicle_tilt(2, hit + 4, 0.);
        println!(
            "DOUBLE {} {hit} {} {contact:?} {next:?} {}",
            unit.id,
            hit + 3,
            double.units()[0].hp
        );
        assert_eq!(contact != [0; 2], rocker);
        assert_eq!(next != [0; 2], rocker);
        assert_eq!(body.vehicle_tilt(2, hit + 21, 0.), [0; 2]);

        // Leave the launcher active to measure the gap between consecutive
        // shots and between volleys. Stop before a third order can fire.
        let mut active = sim.clone();
        let mut fired = vec![active.tick()];
        let mut arrivals = Vec::new();
        let single = spawn == "V3ROCKET";
        // Stop after one volley so the first ready slot is visible
        // instead of immediately firing again.
        let mut reload = sim.clone();
        assert_eq!(reload.missile_rack_empty(&reload.units()[0]), single);
        if !single {
            reload.step(&[]);
        }
        reload.step(&[Command::Stop { id: 1 }]);
        let ready = if single { 401 } else { 81 };
        while reload.tick() < ready {
            assert!(reload.missile_rack_empty(&reload.units()[0]));
            reload.step(&[]);
        }
        assert!(!reload.missile_rack_empty(&reload.units()[0]));
        let stop = if single { 402 } else { 83 };
        for tick in 2..=stop + hit {
            active.step(if tick == stop {
                &[Command::Stop { id: 1 }]
            } else {
                &[]
            });
            for e in active.drain_events() {
                match e {
                    Event::Fired { shooter: 1, .. } => fired.push(tick),
                    Event::Impact { target: 2, .. } => arrivals.push(tick),
                    _ => {}
                }
            }
        }
        println!("REPEAT {} fired {fired:?} arrivals {arrivals:?}", unit.id);
        let expected = if single {
            vec![1, 401]
        } else {
            vec![1, 2, 81, 82]
        };
        assert_eq!(fired, expected);
        assert_eq!(
            arrivals,
            fired.iter().map(|t| t + hit - 1).collect::<Vec<_>>()
        );
        assert_eq!(
            active.units()[1].hp,
            1000 - spec.damage_against(4) * fired.len() as i64
        );
        sim.step(&[Command::Destroy { id: 1 }]);
        let mut crossings = 0;
        let mut steps = Vec::new();
        let mut pitches = Vec::new();
        let expected = match spawn {
            "V3ROCKET" => [210_000, 500_000],
            "DMISL" => [0, 500_000],
            "CMISL" => [1_000_000, 1_000_000],
            _ => unreachable!(),
        };
        assert_eq!(
            missile.pitch.unwrap().map(yr_rules::Decimal::units),
            expected
        );
        let raised = if spawn == "CMISL" { 90 } else { 45 };
        for _ in 0..250 {
            let p = &sim.projectiles()[0];
            display.sim = sim.clone();
            let launch = p.launch.unwrap();
            let frame = display.projectile_frame(p);
            if launch.remaining > missile.rise {
                assert!(frame.is_none());
            } else {
                let frame = frame.unwrap();
                if launch.remaining > 0 {
                    assert!((0..=raised).contains(&frame.pitch));
                    assert_eq!(frame.nose_fraction, 0.);
                }
                let (sprite, nose) = bank
                    .get_projectile_posed_at(source, frame.motion, frame.pitch, sim.tick())
                    .unwrap();
                assert!(sprite.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
                assert!(nose.iter().all(|v| v.is_finite()));
                pitches.push(frame.pitch);
            }
            if check_missile_height(&mut display, &sim, p) {
                crossings += 1;
            }
            if p.launch.unwrap().remaining == 0 {
                let (dx, dy) = sim.projectile_motion(p).unwrap();
                assert_eq!(dy, Fix::ZERO);
                steps.push(dx.raw());
            }
            sim.step(&[]);
            let events = sim.drain_events();
            particles.update(
                &display.particle_sources,
                crate::visibility::Sight::new(&sim, true),
                &events,
            );
            if sim.projectiles().is_empty() {
                break;
            }
        }
        assert!(sim.projectiles().is_empty());
        assert!(crossings > 0, "{}", unit.id);
        println!("GRADE {} {crossings}", unit.id);
        assert_eq!(pitches.iter().max(), Some(&raised));
        assert!(pitches.last().unwrap() < &-25);
        println!(
            "PITCH {} {} samples, first {} raised {raised} last {}",
            unit.id,
            pitches.len(),
            pitches[0],
            pitches.last().unwrap()
        );
        assert_eq!(steps[..4], first);
        assert_eq!(steps.iter().max(), Some(&spec.projectile_speed.raw()));
        assert_eq!(steps.iter().sum::<i32>(), 9 * Fix::ONE.raw());
        assert_eq!(sim.tick(), hit);
        assert!(spec.damage_against(4) > 0);
        assert_eq!(sim.units()[0].hp, 1000 - spec.damage_against(4));
        let tilt = particles.vehicle_tilt(2, sim.tick() + 2, 0.);
        assert_eq!(tilt != [0; 2], rocker);
        println!(
            "IMPACT {} tick {} HP {} tilt {tilt:?} first {first:?}",
            unit.id,
            sim.tick(),
            sim.units()[0].hp
        );
        let mut sizes = Vec::new();
        for direction in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let sprite = bank
                .get_projectile_directed(source, Some(direction))
                .unwrap();
            let count = sprite
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .count();
            assert!(count > 0);
            sizes.push(count);
        }
        println!(
            "FLIGHT {} {id} {spawn} {wh} {damage} {} {} {sizes:?}",
            unit.id,
            missile.pause + missile.rise,
            spec.projectile_speed.raw()
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
    for id in [
        "BoomerTorpedo",
        "HornetLauncher",
        "ASWLauncher",
        "HoverMissile",
    ] {
        assert!(rules.weapons.get(id).unwrap().missile.is_none());
        assert_eq!(
            yr_sim::WeaponSpec::from_rules(&rules, id),
            yr_sim::WeaponSpec::trigger(&rules, id)
        );
    }
}

#[test]
fn retail_shells_keep_their_firing_point_without_a_line() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &art);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    let guns = [
        ("MTNK", [150, 0, 100]),
        ("HTNK", [150, 0, 100]),
        ("APOC", [190, 25, 120]),
        ("TNKD", [200, 0, 55]),
        ("LTNK", [225, 0, 100]),
        ("ROBO", [150, 0, 100]),
        ("HTK", [65, 0, 220]),
        ("HYD", [65, 0, 180]),
        ("DEST", [280, 0, 120]),
        ("CDEST", [285, 0, 130]),
        ("HOWI", [200, 0, 55]),
    ];
    // Map selection normally limits the loaded roster to the chosen sides.
    session.kinds = guns.iter().map(|(id, _)| id.to_string()).collect();
    session.particle_sources =
        particles::Sources::load(&fs, &rules, &ini, &art, &session.kinds, &|| false).unwrap();
    for (kind, (name, flh)) in guns.into_iter().enumerate() {
        let kind = kind as u16;
        let weapon = rules.techno(name).unwrap().primary.as_ref().unwrap();
        let spec = yr_sim::WeaponSpec::from_rules(&rules, weapon).unwrap();
        let source = spec.source.unwrap();
        assert!(bank.get_projectile(source).is_some(), "{name}");
        assert!(bank.projectile_line_trail(source).is_none());
        let spawn = |x, y, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 4,
            weapon,
        };
        for (dx, dy) in [
            (4, 0),
            (3, 3),
            (0, 4),
            (-3, 3),
            (-4, 0),
            (-3, -3),
            (0, -4),
            (3, -3),
        ] {
            session.sim = yr_sim::Sim::new(42);
            session.sim.set_field_timing(vec![5; session.kinds.len()]);
            session.sim.configure_turrets(&session.kinds, &rules);
            session.effect_history = Default::default();
            session.step(&[
                spawn(8, 8, Some(spec)),
                Command::SetMapUnitFacing { id: 1, facing: 16 },
                Command::AssignOwner {
                    id: 1,
                    owner: OWNER_PLAYER,
                },
                spawn(8 + dx, 8 + dy, None),
                Command::AssignOwner {
                    id: 2,
                    owner: OWNER_PLAYER,
                },
                Command::Attack { id: 1, target: 2 },
            ]);
            let gun = &session.sim.units()[0];
            let facing = gun.weapon_facing();
            let fixed = matches!(name, "TNKD" | "HYD" | "DEST" | "CDEST" | "HOWI");
            assert_eq!(gun.facing, if fixed { facing } else { 16 }, "{name}");
            let offset = yr_render::firing_offset(facing, flh);
            let (shots, trails) = session.flight_layer();
            assert!(trails.is_empty());
            assert_eq!(shots.len(), 1, "{name}");
            let shot = &shots[0];
            assert_eq!(shot.source, source);
            let (x, y) = shot.position;
            let start = Fix::from_int(8);
            let end = (Fix::from_int(8 + dx), Fix::from_int(8 + dy));
            let gone = muzzle::distance((start, start), (x, y));
            let left = muzzle::distance((x, y), end);
            let fraction = 1. - gone / (gone + left);
            assert_eq!(
                shot.offset,
                (offset.0 * fraction, offset.1 * fraction),
                "{name}"
            );
            if (dx, dy) == (4, 0) {
                println!(
                    "SHELL_SOURCE {name} {weapon} {facing} {:?} {:?}",
                    offset, shot.offset
                );
            }
        }
    }
}

#[test]
fn retail_turrets_aim_a_control_missile_without_steering_the_hull() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let kinds: Vec<_> = rules
        .technos()
        .filter(|t| t.kind == yr_rules::TechnoKind::Vehicle)
        .map(|t| t.id.clone())
        .collect();
    // The same order and weapon isolate the mounting from target filters,
    // weapon selection and differences in range across the vehicle roster.
    let spec = yr_sim::WeaponSpec::from_rules(&rules, "HoverMissile").unwrap();
    let mut base = yr_sim::Sim::new(42);
    base.set_field_timing(vec![5; kinds.len()]);
    base.configure_turrets(&kinds, &rules);
    let mut mounts = Vec::new();
    let mut shots = 0;
    for (kind, name) in kinds.iter().enumerate() {
        let turret = ini.section(name).is_some_and(|s| {
            s.get_bool("Turret") == Some(true) && s.get_bool("TurretSpins") != Some(true)
        });
        if turret {
            mounts.push(name);
        }
        let spawn = |x, y, weapon| Command::Spawn {
            kind: kind as u16,
            x,
            y,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::from_raw(200),
            hp: 1000,
            armor: 4,
            weapon,
        };
        for (x, y, bearing) in [
            (8, 5, 0),
            (10, 6, 32),
            (11, 8, 64),
            (10, 10, 96),
            (8, 11, 128),
            (6, 10, 160),
            (5, 8, 192),
            (6, 6, 224),
        ] {
            let centre = Fix::from_int(8);
            let (x, y) = (Fix::from_int(x), Fix::from_int(y));
            // End at the same compass point from a different bearing.
            // At this speed one field step covers 32 leptons.
            let step = Fix::from_raw(32);
            let (sx, sy, facing) = if x == centre {
                (x - step, y, 64)
            } else {
                (x, y - step, 128)
            };
            for moving in [false, true] {
                let mut sim = base.clone();
                let mut orders = vec![
                    spawn(centre, centre, Some(spec)),
                    Command::SetMapUnitFacing { id: 1, facing: 16 },
                    if moving {
                        spawn(sx, sy, None)
                    } else {
                        spawn(x, y, None)
                    },
                    Command::Attack { id: 1, target: 2 },
                ];
                if moving {
                    orders.push(Command::SetMapUnitFacing { id: 2, facing });
                    orders.push(Command::Move { id: 2, x, y });
                }
                sim.step(&orders);
                let [u, target] = sim.units() else {
                    panic!("{name} missing unit")
                };
                assert_eq!((target.x, target.y), (x, y), "{name}");
                assert_eq!(
                    (u.shots, u.weapon_facing()),
                    (1, bearing),
                    "{name}, moving {moving}"
                );
                assert_eq!(u.facing, if turret { 16 } else { bearing }, "{name}");
                shots += 1;
            }
        }
    }
    println!(
        "{} vehicles, {shots} shots, {} aimed mounts {mounts:?}",
        kinds.len(),
        mounts.len()
    );
    assert!(kinds.len() >= 80 && mounts.len() >= 17);
}

/// The van has a gun for a passenger in its third slot and the soldier can
/// stand at a window. Each gun names its own clips.
const ELITES: &str = "[General]\nVeteranRatio=3.0\nVeteranCap=2\n\
    [VehicleTypes]\n0=VAN\n[InfantryTypes]\n0=GI\n[BuildingTypes]\n0=FLAT\n\
    [VAN]\nCost=500\nPrimary=Gun\nElitePrimary=GunE\nSecondary=Side\nWeaponCount=3\nWeapon1=Gun\n\
    EliteWeapon1=GunE\nWeapon3=Tool\nEliteWeapon3=ToolE\n\
    [GI]\nCost=200\nOccupier=yes\nPrimary=Side\nOccupyWeapon=Gun\nEliteOccupyWeapon=ToolE\n\
    [Gun]\nDamage=10\nROF=20\nRange=5\nWarhead=AP\nAnim=GUNFIRE\nOccupantAnim=IN\n\
    [GunE]\nDamage=20\nROF=20\nRange=5\nWarhead=AP\nAnim=GUNFIREE\nOccupantAnim=INE\n\
    [Side]\nDamage=5\nROF=20\nRange=5\nWarhead=AP\nAnim=SIDE\n\
    [Tool]\nDamage=5\nROF=20\nRange=5\nWarhead=AP\nAnim=TOOL\n\
    [ToolE]\nDamage=9\nROF=20\nRange=5\nWarhead=AP\nAnim=TOOLE\nOccupantAnim=INTOOLE\n[AP]\n";

#[test]
fn an_elite_shot_shows_the_flash_and_trail_of_the_elite_weapon() {
    let ini = yr_formats::IniFile::parse(ELITES);
    let art = "[FLAT]\nMuzzleFlash0=2,0\n";
    let rules = yr_rules::Rules::load(&ini, &yr_formats::IniFile::parse(art));
    let fs = yr_assets::AssetFs::from_files(vec![
        ("ISOTEM.PAL".into(), vec![0; 768]),
        ("RULESMD.INI".into(), ELITES.into()),
        ("ARTMD.INI".into(), art.into()),
    ]);
    let map = yr_formats::MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
         [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    )
    .unwrap();
    let bank = SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap();
    let mut session = crate::session::save_tests::fresh("Van", 500, None);
    session.kinds = vec!["VAN".into(), "GI".into()];
    for (kind, id) in (0..).zip(&session.kinds) {
        let muzzles = &mut session.particle_sources.muzzles;
        muzzles.register(kind, rules.techno(id).unwrap(), &rules, &Default::default());
    }
    for (mode, secondary, elite, weapon) in [
        (None, false, false, "Gun"),
        (None, false, true, "GunE"),
        // No elite name, so the usual weapon stays.
        (None, true, true, "Side"),
        (Some(0), false, true, "GunE"),
        (Some(2), false, false, "Tool"),
        (Some(2), false, true, "ToolE"),
    ] {
        let gun = Gun {
            mode,
            secondary,
            elite,
        };
        let clip = ini.value(weapon, "Anim").unwrap();
        assert_eq!(
            muzzle_flash(&session, &bank, 0, 0, gun).as_deref(),
            Some(clip)
        );
        assert_eq!(
            session.particle_sources.muzzles.source(0, gun),
            Some(rules.weapons.get(weapon).unwrap().source_id()),
            "{gun:?}"
        );
    }
    for (elite, clip) in [(false, "IN"), (true, "INTOOLE")] {
        let (name, offset) = window_flash(&session, &bank, "FLAT", (1, elite), 0).unwrap();
        assert_eq!((name.as_str(), offset), (clip, (2, 0)));
    }
}

#[test]
fn retail_elite_missiles_use_their_own_explosion_and_report() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &art);
    let bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let sources = particles::Sources::load(&fs, &rules, &ini, &art, &kinds, &|| false).unwrap();
    for (weapon, ordinary_damage, elite_damage, launch) in [
        ("V3Launcher", 200, 440, "V3Attack"),
        ("DredLauncher", 300, 660, "DreadnoughtAttack"),
        ("CruiseLauncher", 200, 275, "BoomerAttack1"),
    ] {
        let w = rules.weapons.get(weapon).unwrap();
        let (ordinary, elite) = (w.source_id_for(false), w.source_id_for(true));
        assert_ne!(ordinary, elite, "{weapon}");
        assert_eq!(
            bank.impact_effect(ordinary, ordinary_damage).as_deref(),
            Some("TWLT070"),
            "{weapon}"
        );
        assert_eq!(
            bank.impact_effect(elite, elite_damage).as_deref(),
            Some("MININUKE"),
            "{weapon}"
        );
        let report = |source, damage| {
            sources.impact_report(yr_sim::ShotOrigin {
                shooter: 1,
                weapon: Some(source),
                damage,
            })
        };
        assert_eq!(
            report(ordinary, ordinary_damage),
            Some("Explosion09"),
            "{weapon}"
        );
        assert_eq!(
            report(elite, elite_damage),
            Some("ExplosionBarrel"),
            "{weapon}"
        );
        assert_eq!(sources.launch_sound(ordinary), Some(launch), "{weapon}");
        assert_eq!(sources.launch_sound(elite), Some(launch), "{weapon}");
    }
}

#[test]
fn retail_prism_tank_shot_uses_comet_warhead_impact_art() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let comet = rules.weapons.get("Comet").unwrap();
    let elite = rules.weapons.get("SuperComet").unwrap();
    assert_eq!(
        bank.impact_effect(comet.source_id(), 100).as_deref(),
        Some("XGRYMED2")
    );
    assert_eq!(
        bank.impact_effect(elite.source_id(), 150).as_deref(),
        Some("EXPLOLRG")
    );
    let kinds: Vec<_> = rules.technos().map(|t| t.id.clone()).collect();
    let index = |id: &str| kinds.iter().position(|s| s == id).unwrap() as u16;
    let mut session = crate::session::save_tests::fresh("SREF", 1200, None);
    session.kinds = kinds.clone();
    let mut sim = yr_sim::Sim::new(42);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_charge_turrets(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    sim.step(&[
        Command::Spawn {
            kind: index("SREF"),
            x: Fix::from_int(20),
            y: Fix::from_int(20),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 150,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.drain_events();
    session.sim = sim;
    let mut scene = EffectScene::default();
    scene.remember(&session);
    session.sim.step(&[
        Command::Spawn {
            kind: index("AMCV"),
            x: Fix::from_int(30),
            y: Fix::from_int(20),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: yr_sim::OWNER_ENEMY,
        },
    ]);
    let events = session.sim.drain_events();
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Fired {
            shooter: 1,
            target: 2,
            mode: Some(0),
            elite: false,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Impact {
            target: 2,
            origin: Some(origin),
            ..
        } if origin.weapon == Some(comet.source_id()) && origin.damage == 100
    )));
    scene.update(&session, &events, &mut bank);
    assert_eq!(
        scene
            .active
            .iter()
            .filter(|effect| effect.name == "XGRYMED2")
            .count(),
        1,
        "{:?}",
        scene.active.iter().map(|e| &e.name).collect::<Vec<_>>()
    );
}

#[test]
fn split_targets_explode_with_the_split_weapons_art() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let tesla = yr_sim::WeaponSpec::from_rules(&rules, "TeslaFragment").unwrap();
    // Read from the installed art by hand: Electric gives TSTIMPCT.
    assert_eq!(
        bank.impact_effect(tesla.source.unwrap(), 30).as_deref(),
        Some("TSTIMPCT")
    );
    let session = crate::session::save_tests::fresh("SREF", 1200, None);
    let mut scene = EffectScene::default();
    scene.remember(&session);
    let origin = yr_sim::ShotOrigin {
        shooter: 1,
        weapon: tesla.source,
        damage: 30,
    };
    scene.update(
        &session,
        &[Event::SplitImpact {
            target: 2,
            x: Fix::from_int(15),
            y: Fix::from_int(15),
            from: (Fix::from_int(12), Fix::from_int(15)),
            origin: Some(origin),
        }],
        &mut bank,
    );
    let hits: Vec<_> = scene
        .active
        .iter()
        .filter(|e| e.name == "TSTIMPCT")
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "{:?}",
        scene.active.iter().map(|e| &e.name).collect::<Vec<_>>()
    );
    assert_eq!(
        (hits[0].x, hits[0].y),
        (Fix::from_int(15), Fix::from_int(15)),
        "the explosion sits on the split target, not the parent impact"
    );
}

#[test]
fn hover_wake_spawns_only_when_moving_over_water_and_honours_wake_key() {
    use yr_sim::terrain::{Ground, Loco, TerrainGrid};

    let dir = std::env::temp_dir().join(format!("openyr-wake-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rules_text = "[General]\nWake=WAKE1\nHoverHeight=120\nHoverBoost=150%\n\
        [Clear]\nHover=50%\n[Water]\nHover=100%\n[Beach]\nHover=75%\n\
        [VehicleTypes]\n0=ROBO\n[ROBO]\nSpeedType=Hover\n\
        Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\nSpeed=10\n";
    let art_text = "[WAKE1]\nRate=120\nFlat=yes\nLayer=ground\n";
    std::fs::write(dir.join("RULESMD.INI"), rules_text).unwrap();
    std::fs::write(dir.join("ARTMD.INI"), art_text).unwrap();
    let pal: Vec<u8> = (0..768).map(|i| (i % 64) as u8).collect();
    std::fs::write(dir.join("ANIM.PAL"), &pal).unwrap();
    std::fs::write(dir.join("UNITTEM.PAL"), &pal).unwrap();
    std::fs::write(dir.join("ISOTEM.PAL"), &pal).unwrap();
    // Minimal 4-frame SHP for WAKE1.
    let mut shp = Vec::new();
    for n in [0u16, 2, 2, 4] {
        shp.extend(n.to_le_bytes());
    }
    for i in 0..4u32 {
        for n in [0u16, 0, 2, 2] {
            shp.extend(n.to_le_bytes());
        }
        for n in [1u32, 0, 0, 8 + 4 * 24 + i * 4] {
            shp.extend(n.to_le_bytes());
        }
    }
    for _ in 0..4 {
        shp.extend([1u8, 2, 3, 4]);
    }
    std::fs::write(dir.join("WAKE1.SHP"), &shp).unwrap();
    std::fs::write(
        dir.join("M.MAP"),
        "[Basic]\nName=WakeTest\n[Map]\nTheater=TEMPERATE\nSize=0,0,20,10\nLocalSize=0,0,20,10\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    )
    .unwrap();

    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "M.MAP").unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(rules_text),
        &yr_formats::IniFile::parse(art_text),
    );
    let mut grid = TerrainGrid::new(0, 0, 20, 10);
    for y in 0..10u16 {
        for x in 10..20u16 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    let mut s = crate::session::save_tests::fresh("ROBO", 600, None);
    s.kinds = vec!["ROBO".into(), "SHIP".into(), "BOAT".into()];
    s.hover_visuals.wake = Some("WAKE1".into());
    s.sim.set_terrain(grid);
    s.sim.configure_hover(&s.kinds, &rules);
    s.sim.step(&[Command::Spawn {
        kind: 0,
        x: Fix::from_int(2) + Fix::from_raw(128),
        y: Fix::from_int(5) + Fix::from_raw(128),
        loco: Loco::Hover,
        speed: Fix::from_raw(256),
        hp: 180,
        armor: 4,
        weapon: None,
    }]);
    let robo = s.sim.units()[0].id;
    s.step(&[Command::AssignOwner {
        id: robo,
        owner: OWNER_PLAYER,
    }]);
    let mut scene = EffectScene::default();
    scene.remember(&s);

    // Moving on land produces no wake.
    s.step(&[Command::Move {
        id: robo,
        x: Fix::from_int(8) + Fix::from_raw(128),
        y: Fix::from_int(5) + Fix::from_raw(128),
    }]);
    for _ in 0..15 {
        let evs = s.sim.drain_events();
        scene.update(&s, &evs, &mut bank);
        assert!(
            scene.active.iter().all(|e| e.name != "WAKE1"),
            "no wake on dry land"
        );
        s.step(&[]);
    }

    // Moving across water spawns WAKE1.
    s.step(&[Command::Move {
        id: robo,
        x: Fix::from_int(17) + Fix::from_raw(128),
        y: Fix::from_int(5) + Fix::from_raw(128),
    }]);
    let mut saw_wake = false;
    for _ in 0..40 {
        let evs = s.sim.drain_events();
        scene.update(&s, &evs, &mut bank);
        if scene.active.iter().any(|e| e.name == "WAKE1") {
            saw_wake = true;
        }
        s.step(&[]);
    }
    assert!(saw_wake, "moving hover unit over water must spawn WAKE1");

    // Without Wake= in rules, no wake spawns.
    s.hover_visuals.wake = None;
    scene.active.clear();
    s.step(&[Command::Move {
        id: robo,
        x: Fix::from_int(12) + Fix::from_raw(128),
        y: Fix::from_int(5) + Fix::from_raw(128),
    }]);
    for _ in 0..15 {
        let evs = s.sim.drain_events();
        scene.update(&s, &evs, &mut bank);
        assert!(scene.active.is_empty(), "absent Wake= emits nothing");
        s.step(&[]);
    }

    // A ship leaves one, unless it dives or the player cannot see it.
    s.hover_visuals.wake = Some("WAKE1".into());
    s.hover_visuals.underwater.insert(2);
    s.sim.step(&[Command::Destroy { id: robo }]);
    for (kind, owner, leaves) in [
        (1, OWNER_PLAYER, true),
        (2, OWNER_PLAYER, false),
        (1, yr_sim::OWNER_ENEMY, false),
    ] {
        if owner != OWNER_PLAYER {
            s.sim.enable_exploration(vec![0; 3]);
        }
        let ship = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(12) + Fix::from_raw(128),
                y: Fix::from_int(3) + Fix::from_raw(128),
                loco: Loco::Ship,
                speed: Fix::from_raw(64),
                hp: 180,
                armor: 4,
                weapon: None,
            },
            Command::AssignOwner { id: ship, owner },
        ]);
        scene.active.clear();
        scene.remember(&s);
        s.step(&[Command::Move {
            id: ship,
            x: Fix::from_int(17) + Fix::from_raw(128),
            y: Fix::from_int(3) + Fix::from_raw(128),
        }]);
        let mut saw = false;
        for _ in 0..15 {
            let evs = s.sim.drain_events();
            scene.update(&s, &evs, &mut bank);
            saw |= scene.active.iter().any(|e| e.name == "WAKE1");
            s.step(&[]);
        }
        assert!(s.sim.units()[0].x > Fix::from_int(13));
        assert_eq!(saw, leaves, "{kind} of {owner}");
        s.sim.step(&[Command::Destroy { id: ship }]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
