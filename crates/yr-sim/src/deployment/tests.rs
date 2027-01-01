use crate::{
    terrain::Loco, BuildingSpec, Command, Event, Fix, Role, Sim, TerrainGrid, OWNER_ENEMY,
    OWNER_PLAYER,
};

fn spawn(x: i32) -> Command {
    Command::Spawn {
        kind: 0,
        x: Fix::from_int(x) + Fix::from_raw(128),
        y: Fix::from_int(8) + Fix::from_raw(128),
        loco: Loco::Track,
        speed: Fix::from_raw(64),
        hp: 1000,
        armor: 0,
        weapon: None,
    }
}

fn start(facing: u8, rate: u8) -> (Sim, Command) {
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    sim.set_field_timing(vec![rate, 0]);
    sim.enable_yard_turns([]);
    sim.step(&[
        spawn(8),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id: 1, facing },
    ]);
    let order = Command::Deploy {
        id: 1,
        vehicle_kind: 0,
        building_kind: 1,
        building: BuildingSpec {
            w: 3,
            h: 3,
            hp: 2000,
            armor: 3,
            power: 0,
            role: Role::ConstructionYard,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    };
    (sim, order)
}

#[test]
fn yard_turn_follows_the_shorter_arc_and_places_once() {
    for (from, rate, steps) in [
        (0, 5, 26),
        (64, 5, 13),
        (192, 5, 13),
        (128, 5, 1),
        (0, 0, 1),
        (0, 8, 16),
    ] {
        let (mut sim, order) = start(from, rate);
        for step in 1..=steps {
            // A repeated click must neither restart nor accelerate the turn.
            sim.step(&[order, order]);
            if step < steps {
                let u = &sim.units()[0];
                let signed = if from > 128 { -1 } else { 1 };
                assert_eq!(
                    i32::from(u.facing),
                    i32::from(from) + signed * step * i32::from(rate)
                );
                assert!(u.deploying());
                assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (8, 8));
                assert!(sim.buildings().is_empty() && sim.events().is_empty());
                println!("turn {from} {rate} {} {}", sim.tick(), u.facing);
            }
        }
        assert!(sim.units().is_empty());
        assert_eq!(sim.buildings().len(), 1);
        assert!(matches!(
            sim.events(),
            [Event::Placed {
                deployed_from: Some(0),
                ..
            }]
        ));
        println!("turn {from} {rate} {} placed", sim.tick());
        sim.drain_events();
        sim.step(&[order]);
        assert!(sim.events().is_empty());
    }
}

#[test]
fn yard_turn_checks_the_footprint_at_both_ends_and_transfers_current_health() {
    let (mut sim, order) = start(118, 5);
    sim.step(&[spawn(9), order]);
    assert_eq!(sim.units()[0].facing, 118);
    assert!(!sim.units()[0].deploying());
    sim.step(&[Command::Remove { id: 2 }, order]);
    assert_eq!(sim.units()[0].facing, 123);
    sim.step(&[spawn(9)]);
    assert_eq!(sim.units()[0].facing, 128);
    assert!(!sim.units()[0].deploying());
    sim.step(&[Command::Remove { id: 3 }]);
    assert!(sim.events().is_empty() && sim.buildings().is_empty());
    sim.step(&[Command::SetMapUnitFacing { id: 1, facing: 118 }, order]);
    sim.step(&[Command::SetMapUnitHealth { id: 1, health: 128 }]);
    assert_eq!(sim.buildings()[0].hp, 1000);
}

#[test]
fn yard_turn_yields_to_new_orders_and_vehicle_loss() {
    let travel = Command::Move {
        id: 1,
        x: Fix::from_int(14),
        y: Fix::from_int(11),
    };
    for interrupt in [
        Command::Stop { id: 1 },
        travel,
        Command::Attack { id: 1, target: 42 },
        Command::AttackMove {
            id: 1,
            x: Fix::from_int(3),
            y: Fix::from_int(2),
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        },
        Command::Remove { id: 1 },
        Command::Destroy { id: 1 },
    ] {
        let (mut sim, order) = start(0, 5);
        sim.step(&[travel, order]);
        assert!(sim.units()[0].target.is_none());
        sim.step(&[interrupt]);
        if interrupt == (Command::Stop { id: 1 }) {
            assert_eq!(sim.units()[0].facing, 5);
        }
        assert!(sim.units().iter().all(|u| !u.deploying()));
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(sim.buildings().is_empty());
        assert!(sim
            .events()
            .iter()
            .all(|e| !matches!(e, Event::Placed { .. })));
    }
}

#[test]
fn yard_turn_hash_restore_and_legacy_field_profile() {
    let (mut sim, order) = start(0, 5);
    let mut legacy = sim.clone();
    legacy.set_field_timing(vec![5, 0]);
    assert_ne!(sim.state_hash(), legacy.state_hash());
    let bytes = legacy.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("yard_turns"));
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), bytes);
    restored.step(&[order]);
    assert_eq!(restored.buildings().len(), 1);

    sim.step(&[order]);
    let bytes = sim.save_bytes().unwrap();
    let mut resumed = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(resumed.save_bytes().unwrap(), bytes);
    let mut bad = sim.clone();
    bad.units[0].pending_yard.as_mut().unwrap().building.w = 0;
    assert!(bad.save_bytes().is_err());
    bad.units[0].pending_yard = None;
    assert_ne!(sim.state_hash(), bad.state_hash());
    for _ in 1..26 {
        sim.step(&[]);
        resumed.step(&[]);
        assert_eq!(resumed.state_hash(), sim.state_hash());
    }
    assert_eq!(resumed.buildings().len(), 1);
}

#[test]
fn yard_anchor_keeps_the_vehicle_in_the_back_middle_cell() {
    let (mut sim, mut order) = start(128, 5);
    let Command::Deploy {
        ref mut building, ..
    } = order
    else {
        unreachable!()
    };
    building.w = 4;
    building.h = 4;
    // x=6 is outside. x=10 is the final column of the 4x4 yard at 7,7.
    sim.step(&[spawn(6), order]);
    let b = &sim.buildings()[0];
    assert_eq!((b.cell, b.size), ((7, 7), (4, 4)));
    let id = b.id;
    let vehicle = crate::UnitSpec {
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    };
    sim.step(&[Command::Undeploy {
        id,
        building_kind: 1,
        vehicle_kind: 0,
        vehicle,
        packing_ticks: 0,
        destination: None,
    }]);
    let u = sim.units().last().unwrap();
    assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (8, 8));
    for late in [false, true] {
        let (mut sim, _) = start(118, 5);
        if late {
            sim.step(&[order]);
            assert!(sim.units()[0].deploying());
            sim.step(&[spawn(10)]);
        } else {
            sim.step(&[spawn(10), order]);
        }
        assert!(sim.buildings().is_empty());
        assert!(!sim.units()[0].deploying());
        assert_eq!(sim.units().len(), 2);
    }
}

#[test]
fn yard_move_rechecks_obstructions_and_reservations_before_packing() {
    use crate::terrain::Overlay;
    let vehicle = crate::UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(64),
        hp: 1000,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    };
    for obstruction in ["wall", "cut", "occupant", "move", "foundation"] {
        let (mut sim, deploy) = start(128, 5);
        sim.step(&[deploy]);
        sim.drain_events();
        let id = sim.buildings()[0].id;
        let goal = (15, 8);
        let order = Command::Undeploy {
            id,
            building_kind: 1,
            vehicle_kind: 0,
            vehicle,
            packing_ticks: 0,
            destination: Some(goal),
        };
        assert!(sim.can_relocate_yard(id, 1, &vehicle, goal));
        let other = sim.next_id_peek();
        match obstruction {
            "wall" => sim
                .terrain
                .as_mut()
                .unwrap()
                .set_overlay(15, 8, Overlay::Wall),
            "cut" => {
                for y in 0..20 {
                    sim.terrain
                        .as_mut()
                        .unwrap()
                        .set_overlay(12, y, Overlay::Wall);
                }
            }
            "occupant" => sim.step(&[spawn(15)]),
            "move" | "foundation" => {
                let Command::Deploy { building, .. } = deploy else {
                    unreachable!()
                };
                let command = if obstruction == "move" {
                    Command::Move {
                        id: other,
                        x: Fix::from_int(15),
                        y: Fix::from_int(8),
                    }
                } else {
                    Command::Deploy {
                        id: other,
                        vehicle_kind: 0,
                        building_kind: 1,
                        building,
                    }
                };
                sim.step(&[
                    spawn(14),
                    Command::AssignOwner {
                        id: other,
                        owner: OWNER_PLAYER,
                    },
                    Command::SetMapUnitFacing {
                        id: other,
                        facing: 0,
                    },
                    command,
                ]);
                assert_eq!(sim.units()[0].deploying(), obstruction == "foundation");
            }
            _ => unreachable!(),
        }
        assert!(
            !sim.can_relocate_yard(id, 1, &vehicle, goal),
            "{obstruction}"
        );
        sim.step(&[order]);
        let yard = &sim.buildings()[0];
        assert_eq!((yard.id, yard.hp), (id, 2000));
        assert!(sim.is_primary_factory(yard));
        assert!(!sim.terrain().unwrap().passable(Loco::Track, 8, 8));
        assert!(sim.events().is_empty(), "{obstruction} {:?}", sim.events());
    }
}

#[test]
fn yard_preview_keeps_a_partly_seen_foundation_blocked() {
    use crate::{CellKnowledge, PlayerSight};
    let (mut sim, deploy) = start(128, 5);
    sim.step(&[deploy]);
    let yard = sim.buildings()[0].id;
    let vehicle = crate::UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(64),
        hp: 1000,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    };
    // A long foundation crosses the map. Seeing its far end reveals the
    // whole obstacle even when the cell in the direct route stays dark.
    let scout = sim.next_id_peek();
    sim.step(&[
        spawn(16),
        Command::AssignOwner {
            id: scout,
            owner: OWNER_PLAYER,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 12,
            y: 0,
            w: 1,
            h: 20,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
    ]);
    sim.enable_exploration(vec![2, 1]);
    let goal = (15, 8);
    let preview = |s: &Sim| {
        s.player_routes(PlayerSight::Current)
            .can_relocate_yard(yard, 1, &vehicle, goal)
    };
    assert_eq!(
        sim.cell_knowledge(OWNER_PLAYER, 15, 8),
        Some(CellKnowledge::Visible)
    );
    assert!(preview(&sim));
    assert!(!sim.can_relocate_yard(yard, 1, &vehicle, goal));
    sim.step(&[Command::Undeploy {
        id: yard,
        building_kind: 1,
        vehicle_kind: 0,
        vehicle,
        packing_ticks: 0,
        destination: Some(goal),
    }]);
    assert_eq!(sim.buildings()[0].id, yard);
    let observer = sim.next_id_peek();
    let mut unit = spawn(13);
    if let Command::Spawn { ref mut y, .. } = unit {
        *y = Fix::from_int(1);
    }
    sim.step(&[
        unit,
        Command::AssignOwner {
            id: observer,
            owner: OWNER_PLAYER,
        },
    ]);
    assert_eq!(
        sim.cell_knowledge(OWNER_PLAYER, 12, 8),
        Some(CellKnowledge::Unexplored)
    );
    assert_eq!(
        sim.cell_knowledge(OWNER_PLAYER, 12, 1),
        Some(CellKnowledge::Visible)
    );
    assert!(!preview(&sim));
}

#[test]
fn packing_rechecks_the_exit_and_retains_the_original_deadline_on_retarget() {
    let (mut sim, deploy) = start(128, 5);
    sim.step(&[deploy]);
    sim.drain_events();
    let id = sim.buildings()[0].id;
    let order = |x| Command::Undeploy {
        id,
        building_kind: 1,
        vehicle_kind: 0,
        vehicle: crate::UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(64),
            hp: 1000,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        packing_ticks: 3,
        destination: Some((x, 8)),
    };
    sim.step(&[order(15), order(15)]);
    assert!(matches!(
        sim.drain_events().as_slice(),
        [Event::YardMoveOrdered { vehicle_kind: 0 }]
    ));
    let mut continued = sim.clone();
    continued.step(&[]);
    sim.step(&[order(3)]);
    assert_ne!(sim.state_hash(), continued.state_hash());
    let pack = sim.buildings()[0].packing.as_ref().unwrap();
    assert_eq!((pack.last_tick, pack.destination), (5, Some((3, 8))));
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.step(&[]);
    restored.step(&[]);
    assert!(sim.units().is_empty());
    assert_eq!(restored.state_hash(), sim.state_hash());
    for fault in ["clock", "destination", "health", "role"] {
        let mut bad = sim.clone();
        let b = &mut bad.buildings[0];
        let order = b.packing.as_mut().unwrap();
        match fault {
            "clock" => order.last_tick = 4,
            "destination" => order.destination = Some((22, 8)),
            "health" => order.vehicle.hp = 0,
            _ => b.role = Role::Refinery,
        }
        assert_ne!(sim.state_hash(), bad.state_hash());
        assert!(bad.save_bytes().is_err(), "{fault}");
    }
    for cmd in [
        spawn(8),
        spawn(3),
        Command::Stop { id },
        Command::Destroy { id },
    ] {
        let mut interrupted = restored.clone();
        interrupted.drain_events();
        interrupted.step(&[cmd]);
        assert!(!interrupted
            .events()
            .iter()
            .any(|e| matches!(e, Event::Undeployed { .. })));
        if matches!(cmd, Command::Destroy { .. }) {
            assert!(interrupted.buildings().is_empty());
        } else {
            assert!(interrupted.buildings()[0].packing.is_none());
            assert!(!interrupted.terrain().unwrap().passable(Loco::Track, 8, 8));
            assert!(interrupted.is_primary_factory(&interrupted.buildings()[0]));
        }
    }
    sim.step(&[]);
    restored.step(&[]);
    assert_eq!(restored.state_hash(), sim.state_hash());
    assert!(sim.buildings().is_empty());
    assert!(sim.terrain().unwrap().passable(Loco::Track, 8, 8));
    assert_eq!(sim.units()[0].target.unwrap().0.to_int_floor(), 3);
}
