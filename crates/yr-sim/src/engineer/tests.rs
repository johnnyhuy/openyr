use super::*;
use crate::{Command, Fix, TerrainGrid, OWNER_ENEMY};
use yr_formats::IniFile;

fn setup(owner: u8) -> Sim {
    let rules = Rules::load(
        &IniFile::parse(
            "[InfantryTypes]\n0=Worker\n1=Guest\n[Worker]\nEngineer=yes\n[Guest]\nOccupier=yes\n\
        [BuildingTypes]\n0=Station\n[Station]\nCapturable=yes\nProduceCashStartup=500\n\
        ProduceCashAmount=20\nProduceCashDelay=4\n",
        ),
        &IniFile::parse(""),
    );
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    sim.configure_engineers(&["Station".into(), "Worker".into(), "Guest".into()], &rules);
    sim.set_credits(100);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 8,
        w: 2,
        h: 2,
        hp: 256,
        armor: 0,
        power: 256,
        role: Role::Combat,
        owner,
    }]);
    sim.buildings[0].hp = 96;
    sim
}

fn worker(sim: &mut Sim, x: i32, y: i32) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(x) + Fix::from_raw(128),
            y: Fix::from_int(y) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 90,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    id
}

fn capture(id: u32) -> Command {
    Command::Engineer {
        id,
        building: 1,
        action: EngineerAction::Capture,
    }
}

fn step(sim: &mut Sim, commands: &[Command]) {
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    restored.step(commands);
    sim.step(commands);
    assert_eq!(restored.drain_events(), sim.drain_events());
    assert_eq!(restored.state_hash(), sim.state_hash());
    assert_eq!(restored.save_bytes().unwrap(), sim.save_bytes().unwrap());
}

#[test]
fn engineer_transfers_power_preserves_damage_and_only_pays_once() {
    for owner in [OWNER_NEUTRAL, OWNER_ENEMY] {
        let mut s = setup(owner);
        let first = worker(&mut s, 7, 8);
        let second = worker(&mut s, 7, 9);
        let other = worker(&mut s, 2, 8);
        assert_eq!(s.power_of(owner), (96, 0));
        step(&mut s, &[capture(first)]);
        assert_eq!(
            s.units.iter().map(|u| u.id).collect::<Vec<_>>(),
            [second, other]
        );
        assert!(s.units.iter().all(|u| u.target.is_none()));
        assert!(s.engineers.orders.is_empty());
        assert_eq!(s.power(), (96, 0));
        assert_eq!(s.power_of(owner), (0, 0));
        let base = if owner == OWNER_NEUTRAL { 600 } else { 100 };
        assert_eq!(s.credits(), base);
        step(&mut s, &[capture(second)]);
        assert_eq!(s.buildings[0].hp, 96);
        step(
            &mut s,
            &[Command::Engineer {
                id: second,
                building: 1,
                action: EngineerAction::Repair,
            }],
        );
        assert_eq!(s.buildings[0].hp, 256);
        assert_eq!(s.power(), (256, 0));
        assert_eq!(s.units.len(), 1);
        step(&mut s, &[]);
        assert_eq!(s.credits(), base);
        step(&mut s, &[]);
        assert_eq!(s.credits(), base + 20);
        step(&mut s, &[Command::Destroy { id: 1 }]);
        assert!(s.engineers.income.is_empty());
        for _ in 0..5 {
            step(&mut s, &[]);
        }
        assert_eq!(s.credits(), base + 20);
    }
}

#[test]
fn group_capture_resolves_arrivals_instead_of_reserving_jobs_by_id() {
    for owner in [OWNER_NEUTRAL, OWNER_ENEMY] {
        for damaged in [false, true] {
            let mut s = setup(owner);
            if !damaged {
                s.buildings[0].hp = 256;
            }
            let far = worker(&mut s, 1, 8);
            let first = worker(&mut s, 7, 8);
            let second = worker(&mut s, 7, 9);
            s.drain_events();
            s.step(&[capture(second), capture(far), capture(first)]);
            let mut events = vec![Event::BuildingCaptured { id: 1, kind: 0 }];
            if damaged {
                events.push(Event::EngineerRepaired { id: 1 });
            }
            assert_eq!(s.drain_events(), events);
            assert_eq!(s.buildings[0].owner, OWNER_PLAYER);
            assert_eq!(s.power(), (256, 0));
            assert_eq!(s.credits(), if owner == OWNER_NEUTRAL { 600 } else { 100 });
            assert_eq!(s.units.len(), if damaged { 1 } else { 2 });
            assert_eq!(s.units[0].id, far);
            assert!(s.units[0].target.is_some());
            if !damaged {
                assert_eq!(s.units[1].id, second);
            }
            assert!(s.engineers.orders.is_empty());
            step(&mut s, &[]);
        }
    }
}

#[test]
fn capture_preserves_the_followers_walk_until_repair_or_interruption() {
    for case in [
        "arrive",
        "stop",
        "destroy",
        "change",
        "intact",
        "unrepairable",
    ] {
        let mut s = setup(OWNER_ENEMY);
        if case == "intact" {
            s.buildings[0].hp = 256;
        } else if case == "unrepairable" {
            s.engineers
                .rules
                .as_mut()
                .unwrap()
                .sites
                .get_mut(&0)
                .unwrap()
                .repair = false;
        }
        let follower = worker(&mut s, 2, 8);
        let leader = worker(&mut s, 7, 9);
        step(&mut s, &[capture(follower), capture(leader)]);
        assert_eq!(s.buildings[0].owner, OWNER_PLAYER);
        if matches!(case, "intact" | "unrepairable") {
            assert!(s.engineers.orders.is_empty());
        } else {
            assert_eq!(s.buildings[0].hp, 96);
            let order = &s.engineers.orders[&follower];
            assert_eq!(
                (order.owner, order.action),
                (OWNER_PLAYER, EngineerAction::Repair)
            );
        }
        match case {
            "stop" => step(&mut s, &[Command::Stop { id: follower }]),
            "destroy" => step(&mut s, &[Command::Destroy { id: 1 }]),
            "change" => {
                s.buildings[0].owner = OWNER_ENEMY;
                s.step(&[]);
            }
            _ => {}
        }
        for _ in 0..25 {
            step(&mut s, &[]);
        }
        assert!(s.engineers.orders.is_empty());
        assert_eq!(s.units.is_empty(), case == "arrive", "{case}");
        if let Some(b) = s.buildings.first() {
            assert_eq!(
                b.hp,
                if matches!(case, "arrive" | "intact") {
                    256
                } else {
                    96
                }
            );
        }
    }
}

#[test]
fn a_change_of_owner_outside_the_group_does_not_authorise_a_repair() {
    let mut s = setup(OWNER_ENEMY);
    let ids = [8, 9].map(|y| worker(&mut s, 2, y));
    step(&mut s, &ids.map(capture));
    assert_eq!(s.engineers.orders.len(), 2);
    s.buildings[0].owner = OWNER_PLAYER;
    s.step(&[]);
    assert!(s.engineers.orders.is_empty());
    assert_eq!(s.units.len(), 2);
    assert!(s.units.iter().all(|u| u.target.is_none()));
    assert_eq!(s.buildings[0].hp, 96);
}

#[test]
fn engineer_walk_can_stop_retarget_or_lose_the_site_before_arrival() {
    for case in [
        "arrive", "stop", "move", "destroy", "death", "change", "fog",
    ] {
        let mut s = setup(OWNER_ENEMY);
        let id = worker(&mut s, 2, 8);
        step(&mut s, &[capture(id)]);
        assert_eq!(s.engineers.orders.len(), 1);
        assert_eq!(s.buildings[0].owner, OWNER_ENEMY);
        let mut invalid = s.clone();
        invalid.engineers.orders.get_mut(&id).unwrap().action = EngineerAction::Repair;
        assert!(invalid.save_bytes().is_err());
        match case {
            "stop" => step(&mut s, &[Command::Stop { id }]),
            "move" => step(
                &mut s,
                &[Command::Move {
                    id,
                    x: Fix::ONE,
                    y: Fix::ONE,
                }],
            ),
            "destroy" => step(&mut s, &[Command::Destroy { id: 1 }]),
            "death" => step(&mut s, &[Command::Destroy { id }]),
            "change" => {
                s.buildings[0].owner = OWNER_NEUTRAL;
                s.step(&[]);
            }
            "fog" => {
                s.enable_exploration(vec![0, 1, 0]);
                s.step(&[]);
            }
            _ => {}
        }
        for _ in 0..25 {
            step(&mut s, &[]);
        }
        assert!(s.engineers.orders.is_empty(), "{case}");
        assert_eq!(
            s.units.is_empty(),
            matches!(case, "arrive" | "death"),
            "{case}"
        );
        assert_eq!(
            s.buildings.first().is_some_and(|b| b.owner == OWNER_PLAYER),
            case == "arrive",
            "{case}"
        );
    }
}

#[test]
fn engineer_rejects_ordinary_hostile_hidden_or_blocked_orders() {
    for case in ["ordinary", "hostile", "hidden", "blocked"] {
        let mut s = setup(OWNER_NEUTRAL);
        let id = worker(&mut s, 2, 8);
        match case {
            "ordinary" => s.units[0].kind = 2,
            "hostile" => s.units[0].owner = OWNER_ENEMY,
            "hidden" => s.enable_exploration(vec![0, 1, 0]),
            "blocked" => s.terrain.as_mut().unwrap().set_building(7, 7, 4, 4, true),
            _ => unreachable!(),
        }
        s.step(&[capture(id)]);
        assert!(s.engineers.orders.is_empty(), "{case}");
        assert_eq!(s.units.len(), 1);
        assert_eq!(s.buildings[0].owner, OWNER_NEUTRAL);
    }
}

#[test]
fn engineer_uses_the_visible_edge_and_rechecks_sight_during_the_walk() {
    use crate::CellKnowledge::{Explored, Unexplored, Visible};
    for sight in [PlayerSight::Current, PlayerSight::Explored] {
        let mut s = setup(OWNER_ENEMY);
        let id = worker(&mut s, 2, 8);
        s.enable_exploration(vec![0, 1, 0]);
        s.step_with_player_sight(&[capture(id)], sight);
        assert!(s.engineers.orders.is_empty());

        let scout = worker(&mut s, 7, 8);
        assert_eq!(s.cell_knowledge(OWNER_PLAYER, 8, 8), Some(Visible));
        assert_eq!(s.cell_knowledge(OWNER_PLAYER, 9, 9), Some(Unexplored));
        s.step_with_player_sight(&[capture(id)], sight);
        assert!(s.engineers.orders.contains_key(&id));
        s.step_with_player_sight(&[Command::Remove { id: scout }], sight);
        assert_eq!(s.cell_knowledge(OWNER_PLAYER, 8, 8), Some(Explored));
        for _ in 0..20 {
            s.step_with_player_sight(&[], sight);
        }
        assert_eq!(
            s.buildings[0].owner == OWNER_PLAYER,
            sight == PlayerSight::Explored
        );
        assert_eq!(s.units.is_empty(), sight == PlayerSight::Explored);
    }
}

#[test]
fn capture_does_not_transfer_the_previous_owners_primary_choice() {
    let mut s = setup(OWNER_ENEMY);
    s.buildings[0].role = Role::ConstructionYard;
    let id = worker(&mut s, 7, 8);
    s.economies
        .entry(OWNER_ENEMY)
        .or_default()
        .primary
        .insert(crate::Factory::Building, Some(1));
    step(&mut s, &[capture(id)]);
    assert_eq!(s.buildings[0].owner, OWNER_PLAYER);
    assert!(s.economies[&OWNER_ENEMY].primary.is_empty());
    assert!(s.is_primary_factory(&s.buildings[0]));
}

#[test]
fn capturing_an_older_yard_preserves_the_players_primary() {
    let mut s = setup(OWNER_ENEMY);
    s.buildings[0].role = Role::ConstructionYard;
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 2,
        y: 2,
        w: 2,
        h: 2,
        hp: 256,
        armor: 0,
        power: 0,
        role: Role::ConstructionYard,
        owner: OWNER_PLAYER,
    }]);
    let id = worker(&mut s, 7, 8);
    step(&mut s, &[capture(id)]);
    assert_eq!(s.buildings[0].owner, OWNER_PLAYER);
    assert!(!s.is_primary_factory(&s.buildings[0]));
    assert!(s.is_primary_factory(&s.buildings[1]));
}

mod recovery;
