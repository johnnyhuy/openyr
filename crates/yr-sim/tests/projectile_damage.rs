use yr_rules::Rules;
use yr_sim::{terrain::Loco, Command, Fix, Sim, WeaponSpec};

fn flight(damage: &str, verse: &str) -> Sim {
    let verses = [verse; 11].join(",");
    let rules = Rules::load(
        &yr_formats::IniFile::parse(&format!(
            "[VehicleTypes]\n0=TANK\n[TANK]\nPrimary=Gun\n[Gun]\nDamage={damage}\nROF=60\nRange=5.75\nWarhead=WH\nProjectile=Bullet\nSpeed=40\n[Bullet]\nInviso=no\n[WH]\nVerses={verses}\n"
        )),
        &yr_formats::IniFile::default(),
    );
    let weapon = WeaponSpec::from_rules(&rules, "Gun").unwrap();
    let spawn = |x, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::ZERO,
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 1000,
        armor: 5,
        weapon,
    };
    let mut sim = Sim::new(42);
    sim.step(&[
        spawn(0, Some(weapon)),
        spawn(4, None),
        Command::Attack { id: 1, target: 2 },
    ]);
    sim
}

#[test]
fn native_scaled_projectile_remains_saveable_after_launch() {
    let sim = flight("2147483647", "200%");
    assert_eq!(sim.projectiles().len(), 1);
    let projectile = serde_json::to_value(sim.projectiles()[0]).unwrap();
    let damage = projectile["damage"].as_i64().unwrap();
    assert_eq!(damage, 4_294_967_294);
    let result = sim.save_bytes();
    println!(
        "native applied damage {damage}: save result {:?}",
        result.as_ref().map(Vec::len)
    );
    assert!(
        result.is_ok(),
        "native-generated flight is not saveable: {result:?}"
    );
}

#[test]
fn signed_extreme_flights_restore_without_clipping_or_changing_impact() {
    use yr_sim::Event;
    const MAX: i64 = 2_147_483_647_000;
    for (damage, verse, expected) in [
        ("2147483647", "100000%", MAX),
        ("2147483647", "-100000%", -MAX),
        ("-2147483647", "100000%", -MAX),
        ("-2147483647", "-100000%", MAX),
    ] {
        let mut sim = flight(damage, verse);
        let p = serde_json::to_value(sim.projectiles()[0]).unwrap();
        assert_eq!(p["damage"].as_i64(), Some(expected));
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        assert_eq!(sim.drain_events(), restored.drain_events());
        let mut hits = Vec::new();
        for _ in 0..8 {
            sim.step(&[]);
            restored.step(&[]);
            let events = sim.drain_events();
            assert_eq!(events, restored.drain_events());
            hits.extend(events.iter().filter_map(|e| match e {
                Event::Hit {
                    target: 2,
                    damage,
                    building_owner: None,
                } => Some(*damage),
                _ => None,
            }));
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
        }
        assert!(sim.projectiles().is_empty());
        assert_eq!(hits, if expected > 0 { vec![expected] } else { vec![] });
        assert_eq!(
            sim.units().iter().find(|u| u.id == 2).map_or(0, |u| u.hp),
            if expected > 0 { 0 } else { 1000 }
        );
    }
}

#[test]
fn snapshot_damage_bounds_keep_applied_and_raw_fields_distinct() {
    let bytes = flight("65", "90%").save_bytes().unwrap();
    let original: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let encode = |json: &serde_json::Value| {
        let mut out = bytes[..12].to_vec();
        out.extend(serde_json::to_vec(json).unwrap());
        out
    };
    for damage in [-2_147_483_647_000i64, 2_147_483_647_000] {
        let mut json = original.clone();
        json["projectiles"][0]["damage"] = damage.into();
        assert!(Sim::from_save_bytes(&encode(&json)).is_ok());
    }
    for damage in [-2_147_483_647_001i64, 2_147_483_647_001, i64::MIN, i64::MAX] {
        let mut json = original.clone();
        json["projectiles"][0]["damage"] = damage.into();
        assert!(Sim::from_save_bytes(&encode(&json))
            .unwrap_err()
            .to_string()
            .contains("projectile damage out of range"));
    }
    for damage in [-2_147_483_648i64, 2_147_483_648] {
        let mut json = original.clone();
        json["projectiles"][0]["origin"]["damage"] = damage.into();
        assert!(Sim::from_save_bytes(&encode(&json))
            .unwrap_err()
            .to_string()
            .contains("shot source damage out of range"));
        let mut json = original.clone();
        json["units"][0]["weapon"]["damage"] = damage.into();
        assert!(Sim::from_save_bytes(&encode(&json))
            .unwrap_err()
            .to_string()
            .contains("weapon damage out of range"));
    }
    for version in 1u32..=4 {
        let mut legacy = original.clone();
        legacy["projectiles"][0]
            .as_object_mut()
            .unwrap()
            .remove("origin");
        legacy["units"][0]["weapon"]
            .as_object_mut()
            .unwrap()
            .remove("source");
        let mut legacy = encode(&legacy);
        legacy[8..12].copy_from_slice(&version.to_le_bytes());
        assert!(Sim::from_save_bytes(&legacy).is_ok());
    }
}

#[test]
fn authored_flight_repeats_ordered_events_across_reload() {
    use yr_sim::Event;
    let mut reference = flight("1000", "100%");
    let mut replay = flight("1000", "100%");
    let mut order = Vec::new();
    for tick in 1..=10 {
        if tick == 2 {
            assert!(!replay.projectiles().is_empty());
            replay = Sim::from_save_bytes(&replay.save_bytes().unwrap()).unwrap();
        }
        let events = reference.drain_events();
        assert_eq!(events, replay.drain_events(), "tick {tick} ordered events");
        for event in events {
            match event {
                Event::Fired { .. } => order.push("launch"),
                Event::Hit {
                    target: 2,
                    damage: 1000,
                    ..
                } => order.push("hit"),
                Event::FatalHit { target: 2, .. } => order.push("fatal"),
                Event::Died { id: 2 } => order.push("removed"),
                _ => continue,
            }
            assert_eq!(
                order.last(),
                ["launch", "hit", "fatal", "removed"].get(order.len() - 1),
                "tick {tick} event order"
            );
        }
        let hp = |sim: &Sim| sim.units().iter().find(|u| u.id == 2).map(|u| u.hp);
        assert_eq!(hp(&reference), hp(&replay), "tick {tick} target hp");
        assert_eq!(
            reference.state_hash(),
            replay.state_hash(),
            "tick {tick} simulation"
        );
        reference.step(&[]);
        replay.step(&[]);
    }
    assert_eq!(order.len(), 4, "tick 10 incomplete event sequence");
}

fn crossing_pair(sim: &mut Sim, (dx, dy): (i32, i32)) {
    let spawn = |dx, dy, speed, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(2) + Fix::from_raw(dx),
        y: Fix::from_int(5) + Fix::from_raw(dy),
        loco: Loco::Track,
        speed: Fix::from_raw(speed),
        hp: 100,
        armor: 0,
        weapon,
    };
    let gun = WeaponSpec {
        source: None,
        damage: 20,
        rof_ticks: 30,
        range: Fix::ONE,
        projectile_speed: Fix::from_raw(64),
        verses: [yr_rules::Decimal::ONE; 11],
    };
    sim.step(&[
        spawn(0, 0, 32, Some(gun)),
        spawn(dx, dy, 39, None),
        Command::AssignOwner {
            id: 1,
            owner: yr_sim::OWNER_PLAYER,
        },
    ]);
}

#[test]
fn fixed_weapons_use_both_positions_after_movement_across_save_and_reload() {
    use yr_sim::Event;
    let attack = Command::Attack { id: 1, target: 2 };
    let guard = Command::AttackMove {
        id: 1,
        x: Fix::from_int(9),
        y: Fix::from_int(5),
    };
    for (order, pursue) in [
        (None, false),
        (Some(guard), false),
        (Some(attack), false),
        (Some(attack), true),
    ] {
        let mut sim = Sim::new(42);
        crossing_pair(&mut sim, if pursue { (256, -44) } else { (225, -39) });
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        let mut orders = vec![Command::AssignOwner {
            id: 2,
            owner: yr_sim::OWNER_ENEMY,
        }];
        orders.extend(order);
        // On pursuit the shooter advances (31, -5). The target moves
        // south 39 leptons. Both cases end with the same eastward shot.
        let y = Fix::from_int(5) - Fix::from_raw(if pursue { 5 } else { 0 });
        orders.push(Command::Move {
            id: 2,
            x: sim.units()[1].x,
            y,
        });
        for tick in 2..=5 {
            sim.step(&orders);
            restored.step(&orders);
            orders.clear();
            let events = sim.drain_events();
            assert_eq!(events, restored.drain_events());
            assert_eq!(sim.state_hash(), restored.state_hash());
            let saved = sim.save_bytes().unwrap();
            assert!(saved == restored.save_bytes().unwrap());
            let gun = &sim.units()[0];
            let target = &sim.units()[1];
            assert_eq!(gun.y, y);
            assert_eq!(
                (target.x - gun.x, target.y - gun.y),
                (Fix::from_raw(225), Fix::ZERO)
            );
            assert_eq!(
                (gun.shots, gun.weapon_facing()),
                (1, 64),
                "tick {tick}, order {order:?}, pursuit {pursue}"
            );
            assert_eq!(target.hp, if tick == 5 { 80 } else { 100 });
            match tick {
                2 => {
                    assert!(matches!(
                        events.as_slice(),
                        [Event::Fired { .. }, Event::ProjectileMoved { .. }]
                    ));
                    restored = Sim::from_save_bytes(&saved).unwrap();
                }
                5 => assert!(matches!(
                    events.as_slice(),
                    [
                        Event::ProjectileMoved { .. },
                        Event::Impact { target: 2, .. },
                        Event::Hit {
                            target: 2,
                            damage: 20,
                            ..
                        }
                    ]
                )),
                _ => assert!(matches!(events.as_slice(), [Event::ProjectileMoved { .. }])),
            }
        }
    }
}

#[test]
fn stationary_and_legacy_shots_keep_their_original_bearing() {
    for (mut sim, moving, expected) in [
        (Sim::new(42), false, 54),
        (Sim::new_with_legacy_kernels(42), true, 32),
    ] {
        crossing_pair(&mut sim, (225, -39));
        let mut orders = vec![Command::Attack { id: 1, target: 2 }];
        if moving {
            orders.push(Command::Move {
                id: 2,
                x: sim.units()[1].x,
                y: sim.units()[0].y,
            });
        }
        sim.step(&orders);
        let gun = &sim.units()[0];
        assert_eq!((gun.shots, gun.facing), (1, expected));
    }
}

#[test]
fn a_target_reaching_the_shooter_has_no_new_bearing() {
    let mut sim = Sim::new(42);
    crossing_pair(&mut sim, (-39, 0));
    let gun = &sim.units()[0];
    sim.step(&[
        Command::Attack { id: 1, target: 2 },
        Command::Move {
            id: 2,
            x: gun.x,
            y: gun.y,
        },
    ]);
    let [gun, target] = sim.units() else {
        panic!("expected both units")
    };
    assert_eq!((target.x, target.y), (gun.x, gun.y));
    assert_eq!((gun.shots, gun.facing, target.hp), (1, 192, 80));
}
