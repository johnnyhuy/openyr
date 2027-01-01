use super::*;

#[test]
fn fatal_hit_keeps_the_first_lethal_source_and_ignores_later_arrivals() {
    let mut sim = duel(Fix::ZERO, yr_rules::Decimal::ONE);
    sim.drain_events();
    let first = Some(ShotOrigin {
        shooter: 9,
        weapon: Some(11),
        damage: 500,
    });
    let later = Some(ShotOrigin {
        shooter: 10,
        weapon: Some(12),
        damage: 500,
    });
    sim.apply_impact(2, 0, later, None);
    assert!(!sim
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::FatalHit { .. })));
    sim.apply_impact(2, 500, first, None);
    sim.apply_impact(2, 500, later, None);
    sim.reap_dead();
    let events = sim.drain_events();
    let fatal: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, Event::FatalHit { .. }))
        .collect();
    assert_eq!(
        fatal,
        [&Event::FatalHit {
            target: 2,
            kind: 3,
            owner: OWNER_ENEMY,
            facing: 128,
            x: Fix::from_int(8),
            y: Fix::ONE,
            origin: first
        }]
    );
    assert_eq!(events.last(), Some(&Event::Died { id: 2 }));
    sim.step(&[Command::Destroy { id: 1 }]);
    assert!(!sim
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::FatalHit { .. })));
}

fn duel(speed: Fix, multiplier: yr_rules::Decimal) -> Sim {
    let weapon = WeaponSpec {
        source: Some(7),
        damage: 65,
        rof_ticks: 1000,
        range: Fix::from_int(12),
        projectile_speed: speed,
        verses: [multiplier; combat::ARMOR_COUNT],
    };
    let spawn = |x, weapon| Command::Spawn {
        kind: 3,
        x: Fix::from_int(x),
        y: Fix::ONE,
        loco: terrain::Loco::Track,
        speed: Fix::ONE,
        hp: 200,
        armor: 0,
        weapon,
    };
    let mut sim = Sim::new(42);
    sim.step(&[
        spawn(1, Some(weapon)),
        spawn(8, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    sim
}

#[test]
fn instant_impact_records_delivered_damage_even_when_armour_blocks_the_hit() {
    let mut sim = duel(Fix::ZERO, yr_rules::Decimal::ZERO);
    let events = sim.drain_events();
    assert!(events.contains(&Event::Impact {
        target: 2,
        flight_from: None,
        x: Fix::from_int(8),
        y: Fix::ONE,
        origin: Some(ShotOrigin {
            shooter: 1,
            weapon: Some(7),
            damage: 65
        }),
    }));
    assert!(!events.iter().any(|e| matches!(e, Event::Hit { .. })));
    assert_eq!(sim.units()[1].hp, 200);
    assert!(sim.projectiles.is_empty());
}

#[test]
fn simultaneous_arrivals_keep_their_individual_last_steps_in_order() {
    for order in [[7, 9], [9, 7], [7, 7]] {
        let mut sim = duel(Fix::ONE, yr_rules::Decimal::ONE);
        sim.drain_events();
        let shot = sim.projectiles[0];
        sim.projectiles = order
            .map(|x| Projectile {
                x: Fix::from_int(x),
                ..shot
            })
            .to_vec();
        sim.step(&[Command::Destroy { id: 1 }]);
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        let events = sim.drain_events();
        assert_eq!(events, copy.drain_events());
        assert_eq!(sim.units()[0].hp, 70);
        let impacts: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Impact {
                    target: 2,
                    flight_from,
                    origin,
                    ..
                } => {
                    assert_eq!(*origin, shot.origin);
                    Some(*flight_from)
                }
                _ => None,
            })
            .collect();
        assert_eq!(impacts, order.map(|x| Some((Fix::from_int(x), Fix::ONE))));
    }
}

#[test]
fn old_impact_events_load_without_an_approach() {
    let bytes = br#"{"Impact":{"target":2,"x":2048,"y":256,"origin":null}}"#;
    let event = serde_json::from_slice::<Event>(bytes).unwrap();
    assert!(matches!(
        event,
        Event::Impact {
            flight_from: None,
            ..
        }
    ));
    assert_eq!(serde_json::to_vec(&event).unwrap(), bytes);
}

#[test]
fn in_flight_provenance_survives_shooter_death_target_movement_and_save_load() {
    let mut sim = duel(Fix::from_raw(128), yr_rules::Decimal::parse("10%").unwrap());
    assert_eq!(sim.projectiles.len(), 1);
    assert!(!sim
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::Impact { .. })));
    sim.step(&[
        Command::Destroy { id: 1 },
        Command::Move {
            id: 2,
            x: Fix::from_int(9),
            y: Fix::from_int(2),
        },
    ]);
    sim.drain_events();
    assert!(!sim.units().iter().any(|u| u.id == 1));
    let bytes = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    let mut impacts = Vec::new();
    let mut approach = None;
    for _ in 0..30 {
        if let Some(p) = sim.projectiles.first() {
            approach = Some((p.x, p.y));
        }
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        let events = sim.drain_events();
        assert_eq!(events, restored.drain_events());
        impacts.extend(
            events
                .into_iter()
                .filter(|e| matches!(e, Event::Impact { .. })),
        );
    }
    assert_eq!(
        impacts,
        [Event::Impact {
            target: 2,
            flight_from: approach,
            x: Fix::from_int(9),
            y: Fix::from_int(2),
            origin: Some(ShotOrigin {
                shooter: 1,
                weapon: Some(7),
                damage: 65
            }),
        }]
    );
    assert_eq!(
        sim.units()[0].hp,
        194,
        "art uses 65, health loses floor(65 * 10%)"
    );
}

#[test]
fn optional_provenance_preserves_old_save_hashes_and_unknown_flights_do_not_guess() {
    let mut sim = duel(Fix::from_raw(128), yr_rules::Decimal::ONE);
    sim.drain_events();
    let bytes = sim.save_bytes().unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    json["units"][0]["weapon"]
        .as_object_mut()
        .unwrap()
        .remove("source");
    json["projectiles"][0]
        .as_object_mut()
        .unwrap()
        .remove("origin");
    let mut legacy = bytes[..12].to_vec();
    legacy[8..12].copy_from_slice(&1u32.to_le_bytes());
    legacy.extend(serde_json::to_vec(&json).unwrap());
    let mut restored = Sim::from_save_bytes(&legacy).unwrap();
    let projection = sim.setup_fingerprint_bytes().unwrap();
    assert_eq!(&projection[8..12], &1u32.to_le_bytes());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&projection[12..]).unwrap(),
        json
    );
    assert_eq!(sim.state_hash(), restored.state_hash());
    assert_eq!(restored.units[0].weapon.unwrap().source, None);
    assert_eq!(restored.projectiles[0].origin, None);
    let mut unknown = false;
    for _ in 0..20 {
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        unknown |= restored
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Impact { origin: None, .. }));
        sim.drain_events();
    }
    assert!(unknown);
}

#[test]
fn hostile_saved_provenance_is_rejected() {
    let sim = duel(Fix::from_raw(128), yr_rules::Decimal::ONE);
    for (field, value) in [("damage", i64::MAX), ("shooter", 99)] {
        let mut json = serde_json::to_value(&sim).unwrap();
        json["projectiles"][0]["origin"][field] = value.into();
        let mut bytes = sim.save_bytes().unwrap()[..12].to_vec();
        bytes.extend(serde_json::to_vec(&json).unwrap());
        assert!(Sim::from_save_bytes(&bytes).is_err(), "{field}");
    }
}

#[test]
fn ai_build_profiles_preserve_the_legacy_serialized_setup_shape() {
    let make = |source| {
        let unit = UnitSpec {
            loco: terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            role: Role::Combat,
            weapon: Some(WeaponSpec {
                source,
                damage: 10,
                rof_ticks: 10,
                range: Fix::ONE,
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; combat::ARMOR_COUNT],
            }),
        };
        let building = BuildingSpec {
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            role: Role::Refinery,
            adjacent: 1,
            base_normal: true,
            free_unit: Some((3, unit)),
            slaves: None,
            water_bound: false,
        };
        let mut sim = Sim::new(42);
        sim.set_ai(Some(ai::SkirmishAi::new(
            OWNER_ENEMY,
            OWNER_PLAYER,
            [Product::Unit(unit), Product::Building(building)]
                .into_iter()
                .map(|product| ai::AiBuild {
                    factory: match product {
                        Product::Unit(_) => Factory::Vehicle,
                        Product::Building(_) => Factory::Building,
                    },
                    kind: 3,
                    product,
                    cost: 100,
                    ticks: 10,
                    prerequisites: vec![],
                    unit_prerequisites: Default::default(),
                })
                .collect(),
        )));
        sim
    };
    let legacy = make(None);
    let current = make(Some(7));
    let mut legacy_bytes = legacy.save_bytes().unwrap();
    legacy_bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(current.setup_fingerprint_bytes().unwrap(), legacy_bytes);
    assert_eq!(current.state_hash(), legacy.state_hash());
    assert_ne!(
        current.save_bytes().unwrap(),
        legacy.save_bytes().unwrap(),
        "normal saves retain full AI provenance"
    );
}

#[test]
fn lethal_structure_hits_retain_the_owner_after_removal() {
    let mut sim = Sim::new(42);
    for owner in [OWNER_PLAYER, OWNER_ENEMY, OWNER_NEUTRAL] {
        let target = sim.next_id_peek();
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 1,
            y: 1,
            w: 1,
            h: 1,
            hp: 10,
            armor: 0,
            power: 0,
            owner,
            role: Role::Refinery,
        }]);
        sim.apply_impact(target, 0, None, None);
        sim.apply_impact(target, 4, None, None);
        sim.apply_impact(target, 6, None, None);
        sim.apply_impact(target, 1, None, None);
        sim.reap_dead();
        assert!(sim.target_pos(target).is_none());
        let hits: Vec<_> = sim
            .drain_events()
            .into_iter()
            .filter_map(|event| match event {
                Event::Hit {
                    target: id,
                    damage,
                    building_owner,
                } => Some((id, damage, building_owner)),
                _ => None,
            })
            .collect();
        assert_eq!(hits, [(target, 4, Some(owner)), (target, 6, Some(owner))]);
    }
}

#[test]
fn building_damage_records_each_surviving_hit_before_the_next_impact() {
    for max_hp in [10, 11] {
        let mut sim = Sim::new(42);
        let id = sim.next_id_peek();
        sim.step(&[Command::PlaceBuilding {
            kind: 7,
            x: 1,
            y: 1,
            w: 1,
            h: 1,
            hp: max_hp,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Refinery,
        }]);
        for damage in [max_hp - 6, 0, -1, 1, 1, 2, 1, 1, 1] {
            sim.apply_impact(id, damage, None, None);
        }
        let hits: Vec<_> = sim
            .drain_events()
            .into_iter()
            .filter_map(|event| match event {
                Event::BuildingDamaged {
                    target,
                    before,
                    after,
                    max_hp: total,
                } => {
                    assert_eq!((target, total), (id, max_hp));
                    Some((before, after))
                }
                _ => None,
            })
            .collect();
        assert_eq!(hits, [(max_hp, 6), (6, 5), (5, 4), (4, 2), (2, 1)]);
    }
}

#[test]
fn harvester_damage_records_the_owner_at_impact_even_for_lethal_hits() {
    let mut sim = duel(Fix::ZERO, yr_rules::Decimal::ZERO);
    let id = 2;
    sim.drain_events();
    for (role, owner, damage, expected) in [
        (Role::Combat, OWNER_PLAYER, 1, None),
        (Role::Harvester, OWNER_ENEMY, 0, None),
        (Role::Harvester, OWNER_ENEMY, 1, Some(OWNER_ENEMY)),
        (Role::Harvester, OWNER_NEUTRAL, 1, Some(OWNER_NEUTRAL)),
        (Role::Harvester, OWNER_PLAYER, 500, Some(OWNER_PLAYER)),
    ] {
        sim.step(&[
            Command::AssignRole { id, role },
            Command::AssignOwner { id, owner },
        ]);
        sim.apply_impact(id, damage, None, None);
        sim.reap_dead();
        let owners: Vec<_> = sim
            .drain_events()
            .into_iter()
            .filter_map(|event| match event {
                Event::HarvesterDamaged { owner } => Some(owner),
                _ => None,
            })
            .collect();
        assert_eq!(owners, expected.into_iter().collect::<Vec<_>>());
    }
    assert!(sim.target_pos(id).is_none());
}

#[test]
fn ordinary_ground_fire_moves_to_range_and_keeps_the_point_through_reload() {
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[VehicleTypes]\n0=GUN\n[GUN]\nPrimary=Shell\n[Shell]\nDamage=40\nROF=12\n\
             Range=3\nMinimumRange=2\nProjectile=Arc\nWarhead=Blast\nSpeed=20\n\
             [Arc]\nAG=yes\n[Blast]\nCellSpread=1\nPercentAtMax=1\nAffectsAllies=yes\n\
             Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
        ),
        &Default::default(),
    );
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 8));
    let kinds = ["GUN".into()];
    sim.configure_blasts(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    let at = garrison::centre((10, 3));
    let gun = UnitSpec {
        loco: terrain::Loco::Track,
        speed: Fix::from_raw(128),
        hp: 200,
        armor: 0,
        weapon: WeaponSpec::trigger(&rules, "Shell"),
        role: Role::Combat,
    };
    let id = sim.spawn_owned(0, &gun, (2, 3), OWNER_PLAYER);
    let witness = sim.spawn_owned(
        0,
        &UnitSpec {
            weapon: None,
            ..gun
        },
        (10, 4),
        OWNER_PLAYER,
    );
    let order = Command::AttackGround {
        id,
        x: at.0,
        y: at.1,
    };
    let old = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&old).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), old);
    restored.step(&[order]);
    assert!(restored.units()[0].attack_ground.is_none());
    let setup = sim.setup_fingerprint_bytes().unwrap();
    sim.enable_ground_fire();
    assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
    sim.step(&[order]);
    assert_eq!(
        sim.units()[0].attack_ground,
        Some(at),
        "ground order was discarded"
    );
    assert!(!sim.can_attack_ground(&sim.units()[0], garrison::centre((3, 3))));

    let mut shots = 0;
    let mut impacts = 0;
    let mut checked_flight = false;
    for _ in 0..90 {
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        restored.step(&[]);
        sim.step(&[]);
        assert_eq!(restored.state_hash(), sim.state_hash());
        let events = sim.drain_events();
        assert_eq!(restored.drain_events(), events);
        for event in events {
            match event {
                Event::Fired {
                    shooter, target: 0, ..
                } if shooter == id => {
                    shots += 1;
                    eprintln!("tick {}: gun {id} fired on the fixed cell", sim.tick());
                }
                Event::Impact {
                    target: 0,
                    x,
                    y,
                    flight_from: Some(_),
                    ..
                } => {
                    assert_eq!((x, y), at);
                    impacts += 1;
                    eprintln!("tick {}: shell hit cell (10, 3)", sim.tick());
                }
                _ => {}
            }
        }
        if !checked_flight && !sim.projectiles().is_empty() {
            checked_flight = true;
            let mut changed = sim.clone();
            changed.projectiles[0].ground = Some(garrison::centre((9, 3)));
            assert_ne!(changed.state_hash(), sim.state_hash());
            changed.projectiles[0].ground = Some(garrison::centre((20, 3)));
            assert!(changed.save_bytes().is_err());
        }
        if impacts == 2 {
            break;
        }
    }
    assert!(checked_flight);
    assert_eq!(
        (shots, impacts, sim.units()[1].id, sim.units()[1].hp),
        (2, 2, witness, 120)
    );
    assert!(sim.units()[0].x > garrison::centre((2, 3)).0);
    sim.step(&[Command::Stop { id }]);
    assert!(sim.units()[0].attack_ground.is_none());
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(sim.units()[0].shots, 2);
    eprintln!("two 40-damage blasts, every tick survived reload, and Stop ended fire");
}
