use super::*;
use crate::{Command, TerrainGrid, OWNER_ENEMY};

fn house(n: u8, owner: u8) -> Sim {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    sim.set_field_timing(vec![0; 3]);
    sim.configure_garrisons(vec![
        GarrisonType::Building(n),
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
    ]);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 8,
        w: 2,
        h: 2,
        hp: 100,
        armor: 0,
        power: 0,
        owner,
        role: Role::Combat,
    }]);
    sim
}

fn spawn(sim: &mut Sim, pos: (u16, u16), kind: u16, owner: u8) -> u32 {
    let id = sim.next_id_peek();
    let (x, y) = centre(pos);
    sim.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 80,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
        Command::SetMapUnitHealth { id, health: 128 },
    ]);
    id
}

fn enter(id: u32) -> Command {
    Command::EnterBuilding { id, building: 1 }
}
const LEAVE: Command = Command::Evacuate { building: 1 };

#[test]
fn mid_route_and_indoor_saves_preserve_people_sight_and_identity() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let first = spawn(&mut sim, (2, 7), 1, OWNER_PLAYER);
    let second = spawn(&mut sim, (2, 10), 1, OWNER_PLAYER);
    let extra = spawn(&mut sim, (3, 11), 1, OWNER_PLAYER);
    sim.enable_exploration(vec![0, 3, 1]);
    sim.step(&[enter(first), enter(second), enter(extra)]);
    assert_eq!(sim.units().len(), 3);
    assert_eq!(sim.free_garrison_slots(&sim.buildings()[0]), 0);
    assert!(sim.units()[2].target.is_none());
    let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for _ in 0..60 {
        sim.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.state_hash(), sim.state_hash());
    }
    assert_eq!(sim.units().len(), 1);
    assert_eq!(sim.occupants(1).len(), 2);
    assert_eq!(sim.buildings()[0].owner, OWNER_NEUTRAL);
    assert_eq!(
        sim.cell_knowledge(OWNER_PLAYER, 10, 9),
        Some(crate::CellKnowledge::Visible)
    );
    assert!(sim.target_pos(first).is_none());
    let bytes = sim.save_bytes().unwrap();
    let mut resumed = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(resumed.save_bytes().unwrap(), bytes);
    resumed.step(&[LEAVE, LEAVE]);
    sim.step(&[LEAVE]);
    assert_eq!(resumed.state_hash(), sim.state_hash());
    assert!(sim.occupants(1).is_empty());
    assert_eq!(
        sim.units().iter().map(|u| u.id).collect::<Vec<_>>(),
        [first, second, extra]
    );
    assert_ne!(cell(&sim.units()[0]), cell(&sim.units()[1]));
    for u in &sim.units()[..2] {
        assert_eq!((u.hp, u.max_hp, u.owner), (40, 80, OWNER_PLAYER));
        assert!(beside_footprint((8, 8), (2, 2), cell(u)));
    }
}

#[test]
fn reject_ineligible_unreachable_and_overridden_orders() {
    for owner in [OWNER_NEUTRAL, OWNER_PLAYER, OWNER_ENEMY] {
        let mut sim = house(2, owner);
        let id = spawn(&mut sim, (2, 8), 1, OWNER_PLAYER);
        let wrong = spawn(&mut sim, (7, 8), 2, OWNER_PLAYER);
        let other = spawn(&mut sim, (7, 9), 1, OWNER_ENEMY);
        sim.step(&[enter(id), enter(wrong), enter(other)]);
        assert_eq!(sim.units()[0].target.is_some(), owner != OWNER_ENEMY);
        assert!(sim.occupants(1).is_empty());
        sim.step(&[Command::Stop { id }]);
        assert!(sim.garrisons.orders.is_empty());
        let (x, y) = centre((5, 3));
        sim.step(&[enter(id), Command::Move { id, x, y }]);
        for _ in 0..40 {
            sim.step(&[])
        }
        assert_eq!(cell(&sim.units()[0]), (5, 3));
        assert!(sim.occupants(1).is_empty());
        sim.terrain
            .as_mut()
            .unwrap()
            .set_building(6, 0, 1, 16, true);
        sim.step(&[enter(id)]);
        assert!(sim.garrisons.orders.is_empty());
    }
}

#[test]
fn blocked_evacuation_waits_and_removing_a_host_clears_all_orders() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let other = spawn(&mut sim, (2, 9), 1, OWNER_PLAYER);
    sim.step(&[enter(id)]);
    assert_eq!(sim.occupants(1).len(), 1);
    sim.terrain.as_mut().unwrap().set_building(7, 7, 4, 4, true);
    sim.step(&[LEAVE]);
    assert_eq!(sim.occupants(1).len(), 1);
    sim.terrain
        .as_mut()
        .unwrap()
        .set_building(7, 8, 1, 1, false);
    sim.step(&[enter(other)]);
    assert_eq!(sim.garrisons.orders.len(), 1);
    sim.step(&[Command::Destroy { id: 1 }]);
    assert!(sim.garrisons.orders.is_empty());
    assert!(sim.occupants(1).is_empty());
    assert_eq!(sim.units().len(), 2);
    assert_eq!(sim.units()[0].id, id);
    assert!(sim.units()[1].target.is_none());
    assert!(sim.save_bytes().is_ok());
}

#[test]
fn malicious_snapshots_cannot_duplicate_or_hide_units() {
    let mut sim = house(1, OWNER_PLAYER);
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    sim.step(&[enter(id)]);
    let mut forged = sim.clone();
    forged.units.push(sim.occupants(1)[0].clone());
    assert!(forged.save_bytes().is_err());
    let mut forged = sim.clone();
    forged.garrisons.inside.get_mut(&1).unwrap()[0].kind = 2;
    assert!(forged.save_bytes().is_err());
    let mut forged = sim.clone();
    forged.garrisons.types[0] = GarrisonType::Building(0);
    assert!(forged.save_bytes().is_err());
    sim.garrisons.orders.insert(id, 1);
    assert!(sim.save_bytes().is_err());
}

#[test]
fn immobile_infantry_cannot_reserve_a_place() {
    let mut sim = house(1, OWNER_NEUTRAL);
    let id = spawn(&mut sim, (3, 3), 1, OWNER_PLAYER);
    sim.units[0].speed = Fix::ZERO;
    sim.step(&[enter(id)]);
    assert_eq!(sim.free_garrison_slots(&sim.buildings()[0]), 1);
    assert!(sim.units()[0].target.is_none());
}

#[test]
fn a_single_exit_allows_partial_evacuation_and_a_later_retry() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let first = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let second = spawn(&mut sim, (10, 9), 1, OWNER_PLAYER);
    sim.step(&[enter(first), enter(second)]);
    let grid = sim.terrain.as_mut().unwrap();
    grid.set_building(7, 7, 4, 4, true);
    grid.set_building(7, 8, 1, 1, false);
    sim.step(&[LEAVE]);
    assert_eq!(sim.units()[0].id, first);
    assert_eq!(sim.occupants(1)[0].id, second);
    assert!(!sim.can_evacuate(&sim.buildings()[0]));
    sim.terrain
        .as_mut()
        .unwrap()
        .set_building(10, 9, 1, 1, false);
    sim.step(&[LEAVE]);
    assert_eq!(sim.units()[1].id, second);
    assert!(sim.occupants(1).is_empty());
}
