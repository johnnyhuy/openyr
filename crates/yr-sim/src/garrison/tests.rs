use super::*;
use crate::{Command, Event, TerrainGrid, OWNER_ENEMY};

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
    assert_ne!(sim.units()[0].target, sim.units()[1].target);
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
        let other = spawn(&mut sim, (7, 9), 1, OWNER_NEUTRAL);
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
fn removing_a_host_clears_all_orders() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let other = spawn(&mut sim, (2, 9), 1, OWNER_PLAYER);
    sim.step(&[enter(id)]);
    assert_eq!(sim.occupants(1).len(), 1);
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
fn garrison_ordered_exit_uses_the_opening_or_loses_every_occupant() {
    for (owner, kind) in [
        (OWNER_NEUTRAL, GarrisonType::Building(3)),
        (OWNER_PLAYER, GarrisonType::Bunker(3)),
    ] {
        for count in 1..=3 {
            let mut sim = house(3, owner);
            sim.garrisons.types[0] = kind;
            let ids = (0..count)
                .map(|i| spawn(&mut sim, (7, 7 + i), 1, OWNER_PLAYER))
                .collect::<Vec<_>>();
            sim.step(&ids.iter().copied().map(enter).collect::<Vec<_>>());
            assert_eq!(sim.occupants(1).len(), ids.len());
            let grid = sim.terrain.as_mut().unwrap();
            grid.set_building(7, 7, 4, 4, true);
            grid.set_building(7, 8, 1, 1, false);

            let mut blocked = sim.clone();
            let blocker = spawn(&mut blocked, (7, 8), 2, OWNER_PLAYER);
            blocked.units[0].loco = Loco::Track;
            for state in [&mut sim, &mut blocked] {
                assert!(state.can_evacuate(&state.buildings[0]));
                state.drain_events();
                let mut restored = Sim::from_save_bytes(&state.save_bytes().unwrap()).unwrap();
                state.step(&[LEAVE]);
                restored.step(&[LEAVE, LEAVE]);
                assert!(state.occupants(1).is_empty());
                assert!(!state.can_evacuate(&state.buildings[0]));
                assert_eq!(state.free_garrison_slots(&state.buildings[0]), 3);
                assert_eq!(state.buildings[0].hp, 100);
                assert_eq!(restored.save_bytes().unwrap(), state.save_bytes().unwrap());
                assert_eq!(restored.state_hash(), state.state_hash());
                assert_eq!(restored.drain_events(), state.events);
            }
            assert!(sim.events.is_empty());
            assert_eq!(sim.units.iter().map(|u| u.id).collect::<Vec<_>>(), ids);
            assert!(sim.units.iter().all(|u| cell(u) == (7, 8)));
            for _ in 0..48 {
                sim.step(&[]);
            }
            let mut positions = std::collections::BTreeSet::new();
            for u in &sim.units {
                assert!(u.target.is_none());
                assert!(matches!(cell(u), (6, 7..=9)));
                assert!(positions.insert((u.x, u.y)));
            }
            assert_eq!(blocked.units.len(), 1);
            assert_eq!(blocked.units[0].id, blocker);
            assert_eq!(
                blocked.events,
                ids.into_iter()
                    .map(|id| Event::Died { id })
                    .collect::<Vec<_>>()
            );
            step_across_save(&mut blocked, &[Command::Destroy { id: blocker }]);
            assert!(blocked.units.is_empty());
        }
    }
}

fn next_hit(sim: &mut Sim, damage: i64) {
    let (x, y) = sim.buildings[0].centre();
    sim.projectiles.push(crate::Projectile {
        blast: None,
        launch: None,
        x,
        y,
        damage,
        owner: 99,
        house: None,
        origin: None,
        target: 1,
        ground: None,
        speed: Fix::ONE,
        stops_at_walls: false,
        boost: crate::ShotBoost::None,
        penetrates_bunker: false,
    });
}

fn step_across_save(sim: &mut Sim, commands: &[Command]) {
    sim.drain_events();
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.step(commands);
    restored.step(commands);
    assert_eq!(sim.drain_events(), restored.drain_events());
    assert_eq!(sim.state_hash(), restored.state_hash());
    assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
}

#[test]
fn garrison_damage_releases_reservations_and_evicts_on_the_boundary() {
    for owner in [OWNER_NEUTRAL, OWNER_PLAYER] {
        let mut sim = house(3, owner);
        let inside = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
        let walking = spawn(&mut sim, (1, 2), 1, OWNER_PLAYER);
        next_hit(&mut sim, 74);
        step_across_save(&mut sim, &[enter(inside), enter(walking)]);
        assert_eq!(sim.occupants(1)[0].id, inside);
        assert_eq!(sim.garrisons.orders.get(&walking), Some(&1));
        assert_eq!(sim.free_garrison_slots(&sim.buildings[0]), 1);
        next_hit(&mut sim, 1);
        step_across_save(&mut sim, &[]);
        let b = &sim.buildings[0];
        assert_eq!((b.hp, b.owner), (25, owner));
        assert_eq!(sim.garrison_capacity(b), Some(3));
        assert_eq!(sim.free_garrison_slots(b), 0);
        assert!(sim.occupants(1).is_empty() && sim.garrisons.orders.is_empty());
        assert_eq!((sim.units[0].id, sim.units[1].id), (inside, walking));
        assert_eq!(sim.units[0].hp, 40);
        assert!(sim.units.iter().all(|u| !sim.can_enter(u, b)));
        let dest = sim.units[1].target.unwrap();
        sim.step(&[enter(inside), enter(walking)]);
        for _ in 0..60 {
            sim.step(&[]);
        }
        assert!(sim.occupants(1).is_empty() && sim.garrisons.orders.is_empty());
        assert_eq!((sim.units[1].x, sim.units[1].y), dest);
    }
}

#[test]
fn garrison_damage_uses_one_real_exit_and_cannot_cross_a_sealed_ring() {
    let mut sim = house(3, OWNER_NEUTRAL);
    let ids = [(7, 8), (10, 9), (8, 7)].map(|pos| spawn(&mut sim, pos, 1, OWNER_PLAYER));
    sim.step(&ids.map(enter));
    let grid = sim.terrain.as_mut().unwrap();
    grid.set_building(7, 7, 4, 4, true);
    grid.set_building(7, 8, 1, 1, false);
    let mut blocked = sim.clone();
    let blocker = spawn(&mut blocked, (7, 8), 2, OWNER_PLAYER);
    next_hit(&mut sim, 76);
    step_across_save(&mut sim, &[]);
    assert!(sim.occupants(1).is_empty());
    assert_eq!(sim.units.iter().map(|u| u.id).collect::<Vec<_>>(), ids);
    assert!(sim
        .units
        .iter()
        .all(|u| cell(u) == (7, 8) && u.target.is_some()));
    for _ in 0..30 {
        step_across_save(&mut sim, &[]);
    }
    assert!(sim.units.iter().all(|u| u.target.is_none()));
    let mut stops = sim.units.iter().map(cell).collect::<Vec<_>>();
    stops.sort();
    assert_eq!(stops, [(6, 7), (6, 8), (6, 9)]);
    next_hit(&mut blocked, 76);
    step_across_save(&mut blocked, &[]);
    assert!(blocked.occupants(1).is_empty());
    assert_eq!(blocked.units.len(), 1);
    assert_eq!(blocked.units[0].id, blocker);
    step_across_save(&mut blocked, &[Command::Destroy { id: blocker }]);
    assert!(blocked.units.is_empty());
}

#[test]
fn garrison_red_bunker_keeps_its_occupant_and_rejects_new_orders() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let other = spawn(&mut sim, (10, 9), 1, OWNER_PLAYER);
    sim.step(&[enter(id)]);
    let mut saved = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    let mut rules = sim.garrison_types().to_vec();
    rules[0] = GarrisonType::Bunker(1);
    assert!(!saved.restore_garrison_types(&rules));
    rules[0] = GarrisonType::Bunker(2);
    assert!(saved.restore_garrison_types(&rules));
    assert_ne!(sim.state_hash(), saved.state_hash());
    assert!(!saved.restore_garrison_types(sim.garrison_types()));
    next_hit(&mut saved, 75);
    step_across_save(&mut saved, &[]);
    assert!(saved.red_health(&saved.buildings[0]));
    assert_eq!(saved.free_garrison_slots(&saved.buildings[0]), 0);
    step_across_save(&mut saved, &[enter(other)]);
    assert_eq!(saved.occupants(1).len(), 1);
    assert_eq!(saved.occupants(1)[0].id, id);
}

#[test]
fn garrison_reopens_after_repair_without_resuming_cancelled_orders() {
    let mut sim = house(1, OWNER_PLAYER);
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    sim.set_credits(100);
    sim.buildings[0].hp = 24;
    let repair = Command::Repair {
        id: 1,
        spec: Some(crate::RepairSpec {
            cost: 100,
            percent: Decimal::QUARTER,
            step: 1,
            interval: 1,
        }),
    };
    step_across_save(&mut sim, &[repair, enter(id)]);
    assert_eq!(sim.buildings[0].hp, 25);
    assert!(!sim.can_enter(&sim.units[0], &sim.buildings[0]));
    step_across_save(&mut sim, &[enter(id)]);
    assert_eq!(sim.buildings[0].hp, 26);
    assert!(sim.can_enter(&sim.units[0], &sim.buildings[0]));
    assert!(sim.garrisons.orders.is_empty());
    step_across_save(&mut sim, &[enter(id)]);
    assert_eq!(sim.occupants(1)[0].id, id);
}

#[test]
fn garrison_custom_threshold_survives_saves_and_affects_the_hash() {
    let mut sim = house(1, OWNER_PLAYER);
    sim.buildings[0].max_hp = 257;
    sim.buildings[0].hp = 97;
    let original = sim.state_hash();
    sim.garrisons.condition_red = Decimal::parse("37.5%");
    assert_ne!(sim.state_hash(), original);
    assert!(!sim.red_health(&sim.buildings[0]));
    next_hit(&mut sim, 1);
    step_across_save(&mut sim, &[]);
    assert!(sim.red_health(&sim.buildings[0]));
    for invalid in ["-1%", "101%", "25%"] {
        sim.garrisons.condition_red = Decimal::parse(invalid);
        assert!(sim.save_bytes().is_err());
    }
}

#[test]
fn first_arrival_wins_the_last_place_and_local_orders_cannot_evict_a_rival() {
    for reverse in [false, true] {
        let mut sim = house(1, OWNER_NEUTRAL);
        let local = spawn(&mut sim, (1, 9), 1, OWNER_PLAYER);
        let rival = spawn(&mut sim, (10, 8), 1, OWNER_ENEMY);
        let mut orders = [enter(local), enter(rival)];
        if reverse {
            orders.reverse();
        }
        step_across_save(&mut sim, &orders);
        assert_eq!(sim.occupants(1).first().map(|u| u.id), Some(rival));
        assert_eq!(sim.buildings[0].owner, OWNER_NEUTRAL);
        assert!(!sim.can_evacuate(&sim.buildings[0]));
        assert!(sim.garrisons.orders.is_empty());
        assert!(sim.units[0].target.is_none());
        step_across_save(&mut sim, &[LEAVE, enter(local)]);
        assert_eq!(sim.occupants(1)[0].id, rival);
        next_hit(&mut sim, 75);
        step_across_save(&mut sim, &[]);
        assert!(sim.occupants(1).is_empty());
        sim.buildings[0].hp = 100;
        step_across_save(&mut sim, &[enter(local)]);
        for _ in 0..60 {
            sim.step(&[]);
        }
        assert_eq!(sim.occupants(1)[0].id, local);
    }
}

#[test]
fn race_for_a_neutral_site_is_independent_of_order_and_survives_cancellation() {
    let mut sim = house(1, OWNER_NEUTRAL);
    let first = spawn(&mut sim, (3, 8), 1, OWNER_ENEMY);
    let second = spawn(&mut sim, (3, 9), 1, OWNER_PLAYER);
    sim.step(&[enter(first)]);
    assert_eq!(sim.free_garrison_slots(&sim.buildings[0]), 1);
    step_across_save(&mut sim, &[enter(second)]);
    assert_eq!(sim.garrisons.orders.len(), 2);
    let mut cancelled = sim.clone();
    step_across_save(&mut cancelled, &[Command::Stop { id: first }]);
    for _ in 0..60 {
        step_across_save(&mut sim, &[]);
        step_across_save(&mut cancelled, &[]);
    }
    assert_eq!(sim.occupants(1)[0].id, first);
    assert_eq!(cancelled.occupants(1)[0].id, second);
    step_across_save(&mut cancelled, &[LEAVE, enter(first)]);
    for _ in 0..60 {
        cancelled.step(&[]);
    }
    assert_eq!(cancelled.occupants(1)[0].id, first);
}

#[test]
fn simultaneous_arrivals_resolve_by_id_and_bunkers_keep_their_owner() {
    for (owner, first_wins) in [
        (OWNER_NEUTRAL, true),
        (OWNER_PLAYER, false),
        (OWNER_ENEMY, true),
    ] {
        let mut sim = house(1, owner);
        if owner != OWNER_NEUTRAL {
            sim.garrisons.types[0] = GarrisonType::Bunker(1);
        }
        let rival = spawn(&mut sim, (7, 9), 1, OWNER_ENEMY);
        let local = spawn(&mut sim, (10, 9), 1, OWNER_PLAYER);
        let mut reversed = sim.clone();
        step_across_save(&mut sim, &[enter(local), enter(rival)]);
        step_across_save(&mut reversed, &[enter(rival), enter(local)]);
        assert_eq!(sim.state_hash(), reversed.state_hash());
        let winner = if first_wins { rival } else { local };
        assert_eq!(sim.occupants(1)[0].id, winner);
        assert_eq!(sim.garrison_capacity(&sim.buildings[0]), Some(1));
        assert_eq!(sim.can_evacuate(&sim.buildings[0]), !first_wins);
        assert_eq!(sim.buildings[0].owner, owner);
    }
}

#[test]
fn neutral_bunker_shares_places_and_foundation_sight_without_changing_hands() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::BuildingOrigin};
    let mut sim = house(2, OWNER_NEUTRAL);
    sim.garrisons.types[0] = GarrisonType::Bunker(2);
    sim.enable_exploration_with_geometry(vec![8, 1, 0], BuildingOrigin);
    let rival = spawn(&mut sim, (7, 8), 1, OWNER_ENEMY);
    let local = spawn(&mut sim, (10, 9), 1, OWNER_PLAYER);
    step_across_save(&mut sim, &[enter(rival)]);
    assert_eq!(sim.free_garrison_slots(&sim.buildings[0]), 1);
    step_across_save(&mut sim, &[enter(local)]);
    step_across_save(&mut sim, &[LEAVE]);
    let b = &sim.buildings[0];
    assert_eq!(sim.building_controller(b), OWNER_NEUTRAL);
    assert!(!sim.can_evacuate(b));
    assert_eq!(sim.free_garrison_slots(b), 0);
    assert_eq!(
        sim.occupants(1).iter().map(|u| u.id).collect::<Vec<_>>(),
        [rival, local]
    );
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        assert_eq!(sim.cell_knowledge(owner, 8, 9), Some(Visible));
        assert_ne!(sim.cell_knowledge(owner, 13, 9), Some(Visible));
    }
    let mut invalid = sim.clone();
    invalid.garrisons.types[0] = GarrisonType::Bunker(1);
    assert!(invalid.save_bytes().is_err());
    invalid.garrisons.types[0] = GarrisonType::Building(2);
    assert!(invalid.save_bytes().is_err());
    sim.buildings[0].owner = OWNER_ENEMY;
    assert!(sim.save_bytes().is_err());
}

#[test]
fn neutral_bunker_keeps_only_the_walkers_who_still_fit_after_an_arrival() {
    let mut sim = house(2, OWNER_NEUTRAL);
    sim.garrisons.types[0] = GarrisonType::Bunker(2);
    let first = spawn(&mut sim, (2, 8), 1, OWNER_PLAYER);
    let second = spawn(&mut sim, (2, 10), 1, OWNER_PLAYER);
    let rival = spawn(&mut sim, (10, 9), 1, OWNER_ENEMY);
    step_across_save(&mut sim, &[enter(first), enter(second), enter(rival)]);
    assert_eq!(sim.garrisons.orders, [(first, 1)].into());
    assert!(sim
        .units
        .iter()
        .find(|u| u.id == second)
        .unwrap()
        .target
        .is_none());
    assert_eq!(sim.free_garrison_slots(&sim.buildings[0]), 0);
    for _ in 0..20 {
        step_across_save(&mut sim, &[]);
    }
    assert_eq!(sim.occupants(1).len(), 2);
    assert_eq!(sim.occupants(1)[1].id, first);
}

#[test]
fn invalid_saves_cannot_mix_owners_or_plant_a_hostile_reservation() {
    let mut sim = house(3, OWNER_NEUTRAL);
    let a = spawn(&mut sim, (7, 8), 1, OWNER_ENEMY);
    let b = spawn(&mut sim, (7, 9), 1, OWNER_ENEMY);
    let c = spawn(&mut sim, (2, 6), 1, OWNER_ENEMY);
    sim.step(&[enter(a), enter(b), enter(c)]);
    assert_eq!(sim.occupants(1).len(), 2);
    assert!(sim.garrisons.orders.contains_key(&c));
    sim.validate_garrisons().unwrap();
    let mut bad = sim.clone();
    bad.garrisons.inside.get_mut(&1).unwrap()[1].owner = OWNER_PLAYER;
    assert!(bad.validate_garrisons().is_err());
    let mut bad = sim.clone();
    bad.units[0].owner = OWNER_PLAYER;
    assert!(bad.validate_garrisons().is_err());
    sim.buildings[0].owner = OWNER_PLAYER;
    assert!(sim.validate_garrisons().is_err());
}

#[test]
fn computers_enter_only_nearby_visible_sites_and_keep_existing_orders() {
    use crate::ai::SkirmishAi;
    for owner in [OWNER_ENEMY, 3] {
        let mut sim = house(1, OWNER_NEUTRAL);
        let entrant = spawn(&mut sim, (5, 8), 1, owner);
        let moving = spawn(&mut sim, (7, 8), 1, owner);
        spawn(&mut sim, (1, 1), 2, OWNER_PLAYER);
        sim.step(&[Command::PlaceBuilding {
            kind: 2,
            x: 1,
            y: 12,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner,
            role: Role::ConstructionYard,
        }]);
        // A nearer office has no reachable doorway.
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 5,
            y: 5,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        }]);
        sim.terrain.as_mut().unwrap().set_building(4, 4, 3, 3, true);
        let ai = |side| SkirmishAi::new(side, OWNER_PLAYER, Vec::new());
        sim.set_free_for_all_ai([ai(3), ai(OWNER_ENEMY)]).unwrap();
        sim.enable_exploration(vec![0, 1, 0]);
        sim.tick = 30;
        let (x, y) = centre((1, 7));
        step_across_save(&mut sim, &[Command::Move { id: moving, x, y }]);
        assert!(sim.garrisons.orders.is_empty() && sim.occupants(1).is_empty());
        sim.enable_exploration(vec![0, 6, 0]);
        sim.tick = 60;
        step_across_save(&mut sim, &[]);
        assert_eq!(sim.garrisons.orders, [(entrant, 1)].into());
        for _ in 0..60 {
            step_across_save(&mut sim, &[]);
        }
        assert_eq!(sim.occupants(1)[0].owner, owner);
        assert_eq!(
            sim.cell_knowledge(owner, 12, 9),
            Some(crate::CellKnowledge::Visible)
        );
        assert_eq!(
            sim.cell_knowledge(OWNER_PLAYER, 12, 9),
            Some(crate::CellKnowledge::Unexplored)
        );
    }
}

#[test]
fn guards_respond_to_a_visible_rival_and_release_an_emptied_site() {
    let mut sim = house(2, OWNER_NEUTRAL);
    let local = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let guard = spawn(&mut sim, (13, 8), 2, OWNER_ENEMY);
    sim.units[1].weapon = Some(crate::WeaponSpec {
        source: None,
        damage: 1,
        range: Fix::from_int(6),
        rof_ticks: 1,
        projectile_speed: Fix::ZERO,
        verses: [Decimal::ONE; 11],
    });
    sim.enable_exploration(vec![0, 1, 1]);
    step_across_save(&mut sim, &[enter(local)]);
    step_across_save(&mut sim, &[]);
    assert_eq!(sim.units[0].id, guard);
    assert_eq!(sim.units[0].attack, None);
    sim.enable_exploration(vec![0, 1, 6]);
    step_across_save(&mut sim, &[]);
    assert_eq!(sim.units[0].attack, Some(1));
    assert_eq!(sim.buildings[0].hp, 99);
    step_across_save(&mut sim, &[LEAVE]);
    assert_eq!(sim.buildings[0].hp, 99);
    assert_ne!(
        sim.units.iter().find(|u| u.id == guard).unwrap().attack,
        Some(1)
    );
}

fn window_rules(sim: &mut Sim, enabled: &str, extra: &str) {
    use yr_formats::IniFile;
    let mut data = IniFile::parse(&format!(
        "[InfantryTypes]\n0=Foot\n[BuildingTypes]\n0=Office\n\
        [Foot]\nOccupier=yes\nPrimary=Outside\nOccupyWeapon=Inside\n\
        [Office]\nCanBeOccupied=yes\nCanOccupyFire={enabled}\n\
        [CombatDamage]\nOccupyDamageMultiplier=1.2\nOccupyROFMultiplier=1.2\nOccupyWeaponRange=3\n\
        [Outside]\nDamage=1\nROF=60\nRange=2\nWarhead=Test\n\
        [Inside]\nDamage=10\nROF=5\nRange=1\nWarhead=Test\n\
        [Test]\nVerses=100%,50%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n"
    ));
    data.merge_from(&IniFile::parse(extra));
    let kinds = ["Office".into(), "Foot".into(), "Other".into()];
    let rules = yr_rules::Rules::load(&data, &IniFile::default());
    sim.configure_garrison_fire(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
}

#[test]
fn garrison_blast_uses_the_scaled_inside_weapon_across_a_save() {
    let mut sim = house(2, OWNER_NEUTRAL);
    window_rules(
        &mut sim,
        "yes",
        "[Inside]\nProjectile=Tip\nSpeed=64\n[Tip]\nImage=Shot\n[Test]\nCellSpread=1\nPercentAtMax=50%\n",
    );
    let id = spawn(&mut sim, (7, 9), 1, OWNER_ENEMY);
    spawn(&mut sim, (12, 8), 2, OWNER_PLAYER);
    spawn(&mut sim, (13, 8), 2, OWNER_PLAYER);
    sim.enable_exploration(vec![0, 6, 0]);
    step_across_save(&mut sim, &[enter(id)]);
    for _ in 0..6 {
        if sim.units[0].hp < 40 {
            break;
        }
        step_across_save(&mut sim, &[]);
    }
    assert_eq!(sim.units[0].hp, 28);
    assert_eq!(sim.units[1].hp, 34);
    assert_eq!(sim.occupants(1)[0].shots, 1);
}

#[test]
fn response_needs_permission_a_resolved_weapon_and_an_enemy_in_view() {
    for (enabled, extra, expected) in [
        ("yes", "", 12),
        ("no", "", 0),
        ("broken", "", 0),
        ("yes", "[Foot]\nOccupyWeapon=Missing\n", 0),
        ("yes", "[CombatDamage]\nOccupyROFMultiplier=0\n", 0),
        ("yes", "[CombatDamage]\nOccupyROFMultiplier=-1\n", 0),
        ("yes", "[Inside]\nROF=0\n", 0),
        (
            "yes",
            "[Inside]\nROF=5000\n[CombatDamage]\nOccupyROFMultiplier=0.000001\n",
            0,
        ),
        ("yes", "[CombatDamage]\nOccupyWeaponRange=-1\n", 0),
        (
            "yes",
            "[CombatDamage]\nOccupyDamageMultiplier=900000000\n",
            0,
        ),
        ("yes", "[Foot]\nOccupyWeapon=none\n", 1),
        ("yes", "[Foot]\nEliteOccupyWeapon=Outside\n", 12),
        (
            "yes",
            "[Foot]\nOccupyWeapon=none\nEliteOccupyWeapon=Inside\n",
            1,
        ),
    ] {
        let mut sim = house(2, OWNER_NEUTRAL);
        window_rules(&mut sim, enabled, extra);
        let id = spawn(&mut sim, (7, 9), 1, OWNER_ENEMY);
        spawn(&mut sim, (10, 8), 2, OWNER_NEUTRAL);
        spawn(&mut sim, (8, 7), 2, OWNER_ENEMY);
        spawn(&mut sim, (12, 8), 2, OWNER_PLAYER);
        spawn(&mut sim, (13, 8), 2, OWNER_PLAYER);
        sim.enable_exploration(vec![0, 1, 0]);
        step_across_save(&mut sim, &[enter(id)]);
        assert!(sim.units.iter().all(|u| u.hp == 40));
        sim.enable_exploration(vec![0, 6, 0]);
        step_across_save(&mut sim, &[]);
        assert_eq!(
            sim.units.iter().map(|u| u.hp).collect::<Vec<_>>(),
            [40, 40, 40 - expected, 40],
            "{enabled} {extra}"
        );
        assert_eq!(sim.occupants(1)[0].shots, u32::from(expected != 0));
    }
}

#[test]
fn sustained_fire_uses_the_occupant_rate_and_armed_count() {
    for (rof, rate, count, gap) in [
        (15, "1.2", 1, 13),
        (15, "1.2", 2, 7),
        (15, "1.2", 3, 5),
        (31, "1.2", 1, 26),
        (31, "1.2", 2, 13),
        (31, "1.2", 3, 9),
        (31, "1.2", 4, 7),
        (31, "2", 1, 16),
        (24, "1.2", 1, 20),
        (24, "1.2", 2, 10),
        (5, "0.5", 1, 10),
        (1, "2", 2, 1),
    ] {
        let mut sim = house(4, OWNER_NEUTRAL);
        window_rules(
            &mut sim,
            "yes",
            &format!("[CombatDamage]\nOccupyROFMultiplier={rate}\n[Inside]\nDamage=1\nROF={rof}\n"),
        );
        let orders: Vec<_> = [(7, 8), (7, 9), (8, 7), (9, 7)]
            .into_iter()
            .take(count)
            .map(|pos| enter(spawn(&mut sim, pos, 1, OWNER_PLAYER)))
            .collect();
        spawn(&mut sim, (11, 8), 2, OWNER_ENEMY);
        sim.step(&orders);
        assert_eq!(sim.occupants(1).len(), count);
        let mut ticks = Vec::new();
        for tick in 0..=gap * 3 {
            for event in sim.drain_events() {
                if let Event::GarrisonFired { .. } = event {
                    ticks.push(tick);
                }
            }
            sim.step(&[]);
        }
        assert_eq!(ticks, [0, gap, gap * 2, gap * 3], "{rof} {rate} {count}");
    }
}

#[test]
fn legacy_reload_finishes_once_and_only_upgrades_a_matching_table() {
    let mut sim = house(1, OWNER_NEUTRAL);
    window_rules(&mut sim, "yes", "[Inside]\nROF=15\nDamage=1\n");
    let expected = sim.garrison_fire_rules().unwrap().clone();
    let mut table = serde_json::to_value(&expected).unwrap();
    let initial = sim.state_hash();
    for rate in [0, -1] {
        table["rof_multiplier"] = rate.into();
        sim.garrisons.fire = Some(serde_json::from_value(table.clone()).unwrap());
        assert!(sim.save_bytes().is_err());
        assert_ne!(sim.state_hash(), initial);
    }

    table.as_object_mut().unwrap().remove("rof_multiplier");
    for delay in [17, 19] {
        table["weapons"]["1"]["rof_ticks"] = delay.into();
        sim.garrisons.fire = Some(serde_json::from_value(table.clone()).unwrap());
        assert!(!sim.restore_garrison_fire(Some(&expected)));
    }
    table["weapons"]["1"]["rof_ticks"] = 18.into();
    sim.garrisons.fire = Some(serde_json::from_value(table).unwrap());
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    spawn(&mut sim, (11, 8), 2, OWNER_ENEMY);
    sim.step(&[enter(id)]);
    for _ in 0..4 {
        sim.step(&[]);
    }
    let mut loaded = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    assert_eq!(loaded.state_hash(), sim.state_hash());
    assert!(loaded.restore_garrison_fire(Some(&expected)));
    assert_ne!(loaded.state_hash(), sim.state_hash());
    assert_eq!(loaded.garrison_fire_rules(), Some(&expected));
    for tick in 5..=31 {
        step_across_save(&mut loaded, &[]);
        let shots = 1 + u32::from(tick >= 18) + u32::from(tick >= 31);
        assert_eq!(loaded.occupants(1)[0].shots, shots, "tick {tick}");
    }
}

#[test]
fn rotating_windows_replay_the_same_events_and_lose_the_order_on_exit() {
    let mut sim = house(2, OWNER_NEUTRAL);
    window_rules(&mut sim, "yes", "");
    let a = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let b = spawn(&mut sim, (7, 9), 1, OWNER_PLAYER);
    let target = spawn(&mut sim, (11, 8), 2, OWNER_ENEMY);
    sim.units[2].armor = 1;
    sim.drain_events();
    sim.step(&[enter(b), enter(a)]);
    let shots = |sim: &mut Sim| {
        sim.drain_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::GarrisonFired {
                    building: 1,
                    shooter,
                    slot,
                    target,
                    ..
                } => Some((shooter, slot, target)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(shots(&mut sim), [(a, 0, target)]);
    assert_eq!(sim.units[0].hp, 34);
    let mut resumed = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for tick in 1..=6 {
        let expected = match tick {
            3 => vec![(b, 1, target)],
            6 => vec![(a, 0, target)],
            _ => vec![],
        };
        for s in [&mut sim, &mut resumed] {
            s.step(&[]);
            assert_eq!(shots(s), expected);
        }
        assert_eq!(sim.state_hash(), resumed.state_hash());
    }
    let mut bad = sim.clone();
    bad.garrisons.volleys.get_mut(&1).unwrap().next = 2;
    assert!(bad.save_bytes().is_err());
    assert_ne!(bad.state_hash(), sim.state_hash());
    step_across_save(&mut sim, &[LEAVE]);
    assert!(sim.garrisons.volleys.is_empty());
    assert_eq!(sim.units[0].shots, 2);
    assert_eq!(sim.units[1].shots, 1);
    for _ in 0..12 {
        sim.step(&[]);
    }
    assert_eq!(sim.units[2].hp, 22);
}

#[test]
fn a_structure_requires_an_explicit_order_from_the_controlling_player() {
    let mut sim = house(2, OWNER_PLAYER);
    sim.garrisons.types[0] = GarrisonType::Bunker(2);
    window_rules(&mut sim, "yes", "[Inside]\nROF=15\n");
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let target = sim.next_id_peek();
    sim.step(&[
        Command::PlaceBuilding {
            kind: 2,
            x: 11,
            y: 8,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        enter(id),
    ]);
    for _ in 0..12 {
        sim.step(&[]);
    }
    assert_eq!(sim.buildings[1].hp, 100);
    assert!(!sim.can_order_garrison_attack(1, 1));
    assert!(sim.can_order_garrison_attack(1, target));
    step_across_save(&mut sim, &[Command::Attack { id: 1, target }]);
    assert_eq!(sim.buildings[1].hp, 88);
    for _ in 1..13 {
        step_across_save(&mut sim, &[]);
        assert_eq!(sim.buildings[1].hp, 88);
    }
    step_across_save(&mut sim, &[]);
    assert_eq!(sim.buildings[1].hp, 76);
    step_across_save(&mut sim, &[Command::Stop { id: 1 }]);
    for _ in 0..18 {
        sim.step(&[]);
    }
    assert_eq!(sim.buildings[1].hp, 76);
}

#[test]
fn occupied_site_launches_a_saved_flight_that_outlives_the_host() {
    let mut sim = house(2, OWNER_NEUTRAL);
    window_rules(
        &mut sim,
        "yes",
        "[Inside]\nProjectile=Slow\nSpeed=20\n[Slow]\nInviso=no\n",
    );
    let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
    let target = spawn(&mut sim, (12, 8), 2, OWNER_ENEMY);
    sim.step(&[enter(id)]);
    assert_eq!(sim.projectiles.len(), 1);
    let origin = sim.projectiles[0].origin.unwrap();
    assert_eq!((origin.shooter, origin.damage), (id, 12));
    assert!(origin.weapon.is_some());
    step_across_save(&mut sim, &[Command::Destroy { id: 1 }]);
    assert!(sim.garrisons.volleys.is_empty());
    for _ in 0..14 {
        step_across_save(&mut sim, &[]);
    }
    assert!(sim.projectiles.is_empty());
    assert_eq!(sim.units.iter().find(|u| u.id == target).unwrap().hp, 28);
}

#[test]
fn occupied_sight_moves_from_the_walker_to_the_office_and_back() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::*};
    let mut sim = house(2, OWNER_NEUTRAL);
    let id = spawn(&mut sim, (8, 4), 1, OWNER_PLAYER);
    sim.enable_exploration_with_geometry(vec![6, 2, 0], BuildingOrigin);
    step_across_save(&mut sim, &[enter(id)]);
    assert!(sim.occupants(1).is_empty());
    assert_eq!(sim.free_garrison_slots(&sim.buildings()[0]), 1);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 9), Some(Unexplored));
    for _ in 0..20 {
        step_across_save(&mut sim, &[]);
        if !sim.occupants(1).is_empty() {
            break;
        }
    }
    assert_eq!(sim.occupants(1)[0].id, id);
    assert_eq!(sim.buildings()[0].owner, OWNER_NEUTRAL);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 9), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 10), Some(Unexplored));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 9), Some(Unexplored));
    assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 14, 9), Some(Unexplored));
    step_across_save(&mut sim, &[LEAVE]);
    assert_eq!(sim.units()[0].id, id);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 9), Some(Explored));
}

#[test]
fn occupied_sight_does_not_stack_infantry_ranges_or_change_older_saves() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::*};
    for geometry in [Circular, Octagonal, BuildingOrigin] {
        let mut sim = house(2, OWNER_NEUTRAL);
        let a = spawn(&mut sim, (8, 7), 1, OWNER_ENEMY);
        let b = spawn(&mut sim, (9, 7), 1, OWNER_ENEMY);
        sim.enable_exploration_with_geometry(vec![2, 6, 0], geometry);
        step_across_save(&mut sim, &[enter(a), enter(b)]);
        assert_eq!(sim.occupants(1).len(), 2);
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 8, 10), Some(Visible));
        let edge = if geometry == BuildingOrigin {
            Explored
        } else {
            Visible
        };
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 8, 12), Some(edge));
        assert_eq!(
            sim.cell_knowledge(OWNER_ENEMY, 8, 15),
            Some(if geometry == BuildingOrigin {
                Unexplored
            } else {
                Visible
            })
        );
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 8, 10), Some(Unexplored));
    }
}

#[test]
fn occupied_sight_checks_bunker_discovery_after_the_last_approach_step() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::BuildingOrigin};
    for (soldier_sight, scouted, discovers) in
        [(1, false, true), (1, true, false), (2, false, false)]
    {
        let mut sim = house(2, OWNER_NEUTRAL);
        sim.garrisons.types[0] = GarrisonType::Bunker(2);
        let id = spawn(&mut sim, (8, 6), 1, OWNER_PLAYER);
        sim.enable_exploration_with_geometry(vec![9, soldier_sight, 0], BuildingOrigin);
        if scouted {
            let scout = spawn(&mut sim, (10, 9), 1, OWNER_PLAYER);
            sim.step(&[Command::Remove { id: scout }]);
        }
        assert_eq!(
            sim.cell_knowledge(OWNER_PLAYER, 9, 9),
            Some(if scouted { Explored } else { Unexplored })
        );
        step_across_save(&mut sim, &[enter(id)]);
        for _ in 0..12 {
            if !sim.occupants(1).is_empty() {
                break;
            }
            step_across_save(&mut sim, &[]);
        }
        assert!(!sim.can_evacuate(&sim.buildings()[0]));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 9, 9), Some(Visible));
        let fringe = Some(if discovers { Explored } else { Unexplored });
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 12, 10), fringe);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 12, 11), Some(Unexplored));
        assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 9, 9), Some(Unexplored));
        if soldier_sight == 2 {
            assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 7, 9), Some(Explored));
        }
        step_across_save(&mut sim, &[LEAVE]);
        assert_eq!(sim.occupants(1)[0].id, id);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 12, 10), fringe);
    }
}

#[test]
fn occupied_sight_of_a_built_bunker_stays_with_its_owner() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::BuildingOrigin};
    let mut sim = house(2, OWNER_PLAYER);
    sim.garrisons.types[0] = GarrisonType::Bunker(2);
    let guest = spawn(&mut sim, (8, 7), 1, OWNER_PLAYER);
    sim.enable_exploration_with_geometry(vec![6, 2, 0], BuildingOrigin);
    for commands in [vec![], vec![enter(guest)], vec![LEAVE]] {
        step_across_save(&mut sim, &commands);
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 14, 9), Some(Visible));
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 9), Some(Unexplored));
    }
}

fn single_entrance(follower_owner: u8) -> (Sim, u32, u32) {
    let mut sim = house(2, OWNER_NEUTRAL);
    let grid = sim.terrain.as_mut().unwrap();
    grid.configure_land(&yr_rules::LandRules::default());
    grid.set_building(7, 7, 4, 4, true);
    grid.set_building(7, 8, 1, 1, false);
    let first = spawn(&mut sim, (6, 8), 1, OWNER_PLAYER);
    let second = spawn(&mut sim, (5, 8), 1, follower_owner);
    sim.units[0].speed = Fix::from_raw(64);
    sim.step(&[enter(first), enter(second)]);
    assert_eq!(sim.garrisons.orders.len(), 2);
    (sim, first, second)
}

#[test]
fn group_entry_waits_for_the_first_walker_to_clear_the_door() {
    let (mut sim, first, second) = single_entrance(OWNER_PLAYER);
    for step in 2..=20 {
        step_across_save(&mut sim, &[]);
        assert_eq!(
            sim.free_garrison_slots(&sim.buildings[0]),
            2 - sim.occupants(1).len()
        );
        if step < 16 {
            assert!(sim.occupants(1).is_empty());
            assert_ne!(cell(&sim.units[0]), cell(&sim.units[1]));
        } else if step < 20 {
            assert_eq!(sim.occupants(1)[0].id, first);
            assert_eq!(sim.garrisons.orders.get(&second), Some(&1));
        }
    }
    assert_eq!(
        sim.occupants(1).iter().map(|u| u.id).collect::<Vec<_>>(),
        [first, second]
    );
}

#[test]
fn group_entry_stops_at_a_rival_or_a_cancelled_reservation() {
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        let (mut sim, first, second) = single_entrance(owner);
        for _ in 1..11 {
            sim.step(&[]);
        }
        let mut cancelled = sim.clone();
        step_across_save(&mut cancelled, &[Command::Stop { id: first }]);
        assert!(cancelled.garrisons.orders.is_empty());
        assert!(cancelled.units.iter().all(|u| u.target.is_none()));

        step_across_save(&mut sim, &[]);
        assert_eq!(
            sim.garrisons.orders.contains_key(&second),
            owner == OWNER_PLAYER
        );
        step_across_save(&mut sim, &[Command::Stop { id: second }]);
        for _ in 0..12 {
            sim.step(&[]);
        }
        assert_eq!(sim.occupants(1).len(), 1);
        assert_eq!(sim.occupants(1)[0].id, first);
        assert!(sim.units[0].target.is_none());
        assert_eq!(sim.free_garrison_slots(&sim.buildings[0]), 1);
    }
}

#[test]
fn group_entry_repeat_click_does_not_restart_a_final_step() {
    let mut sim = house(2, OWNER_NEUTRAL);
    sim.configure_infantry_movement(Decimal::ONE);
    let first = spawn(&mut sim, (6, 8), 1, OWNER_PLAYER);
    sim.step(&[enter(first)]);
    sim.step(&[]);
    assert_eq!(cell(&sim.units[0]), (7, 8));
    assert!(!sim.can_enter(&sim.units[0], &sim.buildings[0]));
    let mut uninterrupted = sim.clone();
    step_across_save(&mut sim, &[enter(first)]);
    uninterrupted.step(&[]);
    assert!(sim.occupants(1).is_empty());
    assert_eq!(sim.state_hash(), uninterrupted.state_hash());
    sim.step(&[]);
    assert_eq!(sim.occupants(1)[0].id, first);
}

mod exits;

mod arrival;
mod bursts;

#[test]
fn occupant_minimum_is_measured_from_the_nearest_wall() {
    let mut sim = house(2, OWNER_NEUTRAL);
    window_rules(&mut sim, "yes", "[Inside]\nMinimumRange=1");
    let id = spawn(&mut sim, (7, 9), 1, OWNER_PLAYER);
    let near = spawn(&mut sim, (10, 8), 2, OWNER_ENEMY);
    let far = spawn(&mut sim, (12, 8), 2, OWNER_ENEMY);
    step_across_save(&mut sim, &[enter(id)]);
    assert!(!sim.can_order_garrison_attack(1, near));
    assert!(sim.can_order_garrison_attack(1, far));
    assert_eq!(sim.ground_unit(near).unwrap().hp, 40);
    assert_eq!(sim.ground_unit(far).unwrap().hp, 28);
}

#[test]
fn occupant_uses_the_inside_projectile_to_skip_a_closer_ground_unit() {
    let mut sim = house(2, OWNER_NEUTRAL);
    window_rules(
        &mut sim,
        "yes",
        "[Inside]\nProjectile=AirOnly\n[AirOnly]\nAA=yes\nAG=no\nInviso=yes",
    );
    let id = spawn(&mut sim, (7, 9), 1, OWNER_PLAYER);
    let ground = spawn(&mut sim, (10, 8), 2, OWNER_ENEMY);
    let plane = spawn(&mut sim, (12, 8), 2, OWNER_ENEMY);
    sim.units.iter_mut().find(|u| u.id == plane).unwrap().loco = Loco::Fly;
    sim.enable_exploration(vec![0, 6, 0]);
    step_across_save(&mut sim, &[enter(id)]);
    assert!(!sim.can_order_garrison_attack(1, ground));
    assert!(sim.can_order_garrison_attack(1, plane));
    step_across_save(&mut sim, &[]);
    assert_eq!(sim.ground_unit(plane).unwrap().hp, 28);
    assert_eq!(sim.ground_unit(ground).unwrap().hp, 40);
}
