use crate::exploration::SightGeometry;
use crate::terrain::{Ground, Loco};
use crate::CellKnowledge::{Explored, Unexplored, Visible};
use crate::*;

fn yard(seed: u64) -> Sim {
    yard_at(seed, (10, 8))
}

fn yard_at(seed: u64, (x, y): (u16, u16)) -> Sim {
    let mut sim = Sim::new(seed);
    let mut grid = TerrainGrid::new(0, 0, 24, 24);
    for x in 0..24 {
        grid.cell_mut(x, 11).unwrap().ground = Ground::Rough;
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![0; 3]);
    sim.configure_infantry_movement(yr_rules::Decimal::ONE);
    sim.set_credits(500);
    sim.configure_garrisons(vec![
        GarrisonType::Ineligible,
        GarrisonType::Infantry,
        GarrisonType::Building(2),
    ]);
    sim.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x,
            y,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Barracks,
        },
        Command::PlaceBuilding {
            kind: 2,
            x: 12,
            y: 14,
            w: 3,
            h: 3,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Combat,
        },
    ]);
    sim.enable_exploration_with_geometry(vec![5, 5, 6], SightGeometry::BuildingOrigin);
    sim
}

fn train() -> Command {
    Command::Produce {
        factory: Factory::Infantry,
        kind: 1,
        product: Product::Unit(UnitSpec {
            loco: Loco::Foot,
            speed: Fix::from_raw(102),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        }),
        cost: 30,
        ticks: 1,
    }
}

fn step_into_office(sim: &mut Sim) -> u64 {
    sim.step(&[train()]);
    let id = sim.units()[0].id;
    assert_eq!(garrison::cell(&sim.units()[0]), (10, 10));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Explored));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 5, 11), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_ENEMY, 15, 12), Some(Unexplored));
    let start = sim.tick();
    sim.step(&[Command::EnterBuilding { id, building: 2 }]);
    let mut trace = vec![(10, 10)];
    let mut edge = None;
    for _ in 0..80 {
        assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 5, 12), Some(Unexplored));
        let Some(u) = sim.units().first() else { break };
        let cell = garrison::cell(u);
        if Some(&cell) != trace.last() {
            trace.push(cell);
            if cell == (12, 13) {
                edge = Some(sim.tick());
                assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 12, 20), Some(Unexplored));
                *sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            }
        }
        sim.step(&[]);
    }
    assert_eq!(trace, [(10, 10), (11, 11), (11, 12), (12, 13)]);
    assert_eq!(sim.occupants(2)[0].id, id);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 12, 20), Some(Visible));
    assert!(sim.tick() > edge.unwrap());
    sim.tick() - start
}

#[test]
fn recruited_infantry_cross_rough_and_clear_ground_in_the_same_time() {
    let mut rough = yard(4);
    let mut clear = rough.clone();
    for x in 0..24 {
        clear
            .terrain
            .as_mut()
            .unwrap()
            .cell_mut(x, 11)
            .unwrap()
            .ground = Ground::Clear;
    }
    assert_eq!(step_into_office(&mut rough), step_into_office(&mut clear));
}

#[test]
fn recruited_infantry_choose_only_free_exits_and_repeat_after_load() {
    let mut exits = std::collections::BTreeSet::new();
    for seed in 0..32 {
        let mut sim = yard(seed);
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        sim.step(&[train()]);
        copy.step(&[train()]);
        assert_eq!(copy.state_hash(), sim.state_hash());
        let cell = garrison::cell(&sim.units()[0]);
        exits.insert(cell);
        sim.step(&[train()]);
        assert_ne!(garrison::cell(&sim.units()[1]), cell);
    }
    assert_eq!(exits, [(10, 10), (11, 10), (12, 10)].into());
}

#[test]
fn recruited_infantry_wait_without_scouting_or_drawing_a_blocked_exit() {
    let mut sim = yard(4);
    let rng = sim.rng.clone();
    let grid = sim.terrain.as_mut().unwrap();
    for x in 0..24 {
        for y in 0..24 {
            grid.cell_mut(x, y).unwrap().overlay = terrain::Overlay::Wall;
        }
    }
    sim.step(&[train()]);
    sim.step(&[]);
    assert!(sim.units().is_empty());
    assert!(sim.production()[0].done());
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Unexplored));
    sim.terrain
        .as_mut()
        .unwrap()
        .cell_mut(10, 10)
        .unwrap()
        .overlay = terrain::Overlay::None;
    sim.step(&[]);
    assert_eq!(garrison::cell(&sim.units()[0]), (10, 10));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Explored));
    assert_eq!(rng, sim.rng);
}

#[test]
fn rally_beyond_a_sealed_perimeter_waits_for_an_opening_across_reload() {
    let mut sim = walking_yard(4, (10, 8));
    let rng = sim.rng.clone();
    let grid = sim.terrain.as_mut().unwrap();
    for (x, y) in footprint_perimeter((10, 8), (3, 2)) {
        grid.set_overlay(x, y, terrain::Overlay::Wall);
    }
    sim.step(&[train()]);
    sim.step(&[Command::SetRally {
        id: 1,
        cell: (2, 21),
    }]);
    assert!(sim.units().is_empty() && sim.production()[0].done());
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Unexplored));
    let mut sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.terrain
        .as_mut()
        .unwrap()
        .set_overlay(10, 10, terrain::Overlay::None);
    sim.step(&[]);
    assert_eq!(sim.units[0].landing, Some((10, 10)));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Visible));
    assert_eq!(rng, sim.rng);
    assert_eq!(sim.units[0].target, Some(garrison::centre((2, 21))));
}

#[test]
fn recruited_infantry_respect_the_saved_profile_and_terrain_cost() {
    let mut sim = yard(4);
    let key = sim.setup_fingerprint_bytes().unwrap();
    let current = sim.state_hash();
    sim.configure_infantry_movement(yr_rules::Decimal::HALF);
    assert_ne!(current, sim.state_hash());
    let mut custom = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    let grid = custom.terrain().unwrap();
    assert_eq!(
        grid.speed_factor(Loco::Foot, 10, 11),
        Some(Fix::from_raw(128))
    );
    assert_eq!(
        path::find_path(grid, Loco::Foot, (10, 10), (12, 13)).unwrap()[0],
        (10, 11)
    );
    custom.configure_infantry_movement(yr_rules::Decimal::ZERO);
    assert!(!custom
        .terrain()
        .unwrap()
        .passable_ignoring_buildings(Loco::Foot, 10, 11));
    assert!(path::find_path(custom.terrain().unwrap(), Loco::Foot, (10, 10), (12, 13)).is_none());

    sim.terrain.as_mut().unwrap().reset_movement();
    assert_eq!(sim.setup_fingerprint_bytes().unwrap(), key);
    let old = sim.save_bytes().unwrap();
    let mut legacy = Sim::from_save_bytes(&old).unwrap();
    assert_eq!(old, legacy.save_bytes().unwrap());
    assert_eq!(
        legacy.terrain().unwrap().speed_factor(Loco::Foot, 10, 11),
        Some(Fix::from_raw(204))
    );
    let rng = legacy.rng.clone();
    legacy.step(&[train()]);
    assert_eq!(garrison::cell(&legacy.units()[0]), (11, 10));
    assert_eq!(rng, legacy.rng);
}

#[test]
fn recruited_infantry_keep_detours_around_units_and_walls() {
    let mut sim = yard(4);
    sim.step(&[train()]);
    let route = |s: &Sim| s.entry_path(&s.units()[0], &s.buildings()[1]).unwrap();
    assert_eq!(route(&sim), [(11, 11), (11, 12), (12, 13)]);
    let cell = (11, 12);
    let mut crowded = sim.clone();
    crowded.step(&[Command::Spawn {
        kind: 1,
        x: Fix::from_int(11),
        y: Fix::from_int(12),
        loco: Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    assert!(!route(&crowded).contains(&cell));
    sim.terrain
        .as_mut()
        .unwrap()
        .cell_mut(cell.0, cell.1)
        .unwrap()
        .overlay = terrain::Overlay::Wall;
    let around = route(&sim);
    assert!(!around.contains(&cell));
    // The wall also rules out a diagonal across the blocked corner.
    assert!(!around.starts_with(&[(11, 11), (12, 12)]));
}

fn walking_yard(seed: u64, origin: (u16, u16)) -> Sim {
    let mut sim = yard_at(seed, origin);
    sim.terrain
        .as_mut()
        .unwrap()
        .configure_land(&yr_rules::LandRules::default());
    sim
}

#[test]
fn recruits_walk_from_the_door_at_both_sites_and_resume_in_stride() {
    for (x, y) in [(10, 8), (3, 4)] {
        for (seed, lane, ticks) in [(4, 0, 15), (3, 1, 10), (42, 2, 15)] {
            let mut sim = walking_yard(seed, (x, y));
            sim.step(&[train()]);
            let door = garrison::centre((x + 1, y + 1));
            let landing = (x + lane, y + 2);
            let dest = garrison::centre(landing);
            let u = &sim.units[0];
            assert_eq!((u.x, u.y), door);
            assert_eq!(u.landing, Some(landing));
            assert_eq!(
                u.facing,
                native::facing((dest.0 - door.0).raw(), (dest.1 - door.1).raw())
            );
            for _ in 0..5 {
                sim.step(&[]);
            }
            assert!(sim.units[0].y > door.1 && sim.units[0].y < dest.1);
            let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            for _ in 5..ticks {
                assert!(sim.units[0].leaving_barracks());
                sim.step(&[]);
                copy.step(&[]);
                assert_eq!(sim.state_hash(), copy.state_hash());
            }
            let u = &sim.units[0];
            assert!(!u.leaving_barracks());
            assert_eq!((u.x, u.y), dest);
            assert_eq!(sim.save_bytes().unwrap(), copy.save_bytes().unwrap());
        }
    }
}

#[test]
fn stopping_or_redirecting_an_exit_never_strands_the_recruit() {
    let mut sim = walking_yard(4, (10, 8));
    sim.step(&[train()]);
    let id = sim.units[0].id;
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Visible));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 5, 11), Some(Unexplored));
    sim.step(&[Command::EnterBuilding { id, building: 2 }]);
    assert_eq!(sim.garrisons.orders.get(&id), Some(&2));
    assert_eq!(sim.free_garrison_slots(&sim.buildings[1]), 2);
    let mut enter = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    let mut redirected = sim.clone();
    let (x, y) = garrison::centre((8, 10));
    redirected.step(&[Command::Move { id, x, y }]);
    sim.step(&[Command::Stop { id }]);
    for s in [&mut sim, &mut redirected] {
        assert!(!s.garrisons.orders.contains_key(&id));
        assert_eq!(s.free_garrison_slots(&s.buildings[1]), 2);
    }
    for _ in 0..80 {
        sim.step(&[]);
        redirected.step(&[]);
        enter.step(&[]);
    }
    assert_eq!((sim.units[0].x, sim.units[0].y), garrison::centre((10, 10)));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Explored));
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 5, 11), Some(Visible));
    assert_eq!((redirected.units[0].x, redirected.units[0].y), (x, y));
    assert_eq!(enter.occupants(2)[0].id, id);
}

#[test]
fn landing_cells_stay_reserved_until_the_recruit_leaves_or_is_removed() {
    let mut sim = walking_yard(4, (10, 8));
    let site = BuildingSpec {
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        role: Role::Combat,
        adjacent: 1,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    assert!(sim.can_place(OWNER_PLAYER, &site, 10, 10));
    sim.step(&[train()]);
    let first = sim.units[0].id;
    assert!(!sim.can_place(OWNER_PLAYER, &site, 10, 10));
    assert_eq!(sim.standable_exit(Loco::Foot, 10, 10), None);
    sim.step(&[train()]);
    assert_ne!(sim.units[1].landing, sim.units[0].landing);
    assert_eq!(sim.occupied_cells_except(1), [(10, 10)]);
    sim.step(&[Command::Remove { id: first }]);
    assert!(sim.can_place(OWNER_PLAYER, &site, 10, 10));
}

#[test]
fn cancelling_training_never_reserves_or_scouts_an_exit() {
    let mut sim = walking_yard(4, (10, 8));
    let rng = sim.rng.clone();
    let mut order = train();
    if let Command::Produce { ticks, .. } = &mut order {
        *ticks = 3;
    }
    sim.step(&[order]);
    sim.step(&[Command::CancelProduce {
        factory: Factory::Infantry,
        kind: 1,
    }]);
    assert!(sim.production().is_empty() && sim.units().is_empty());
    assert_eq!(sim.credits(), 500);
    assert_eq!(rng, sim.rng);
    assert_eq!(sim.cell_knowledge(OWNER_PLAYER, 15, 12), Some(Unexplored));
}

#[test]
fn old_land_profiles_keep_the_instant_exit_and_invalid_landings_fail_closed() {
    let mut sim = walking_yard(4, (10, 8));
    let mut old = sim.clone();
    let mut value = serde_json::to_value(old.terrain().unwrap()).unwrap();
    value["land"].as_object_mut().unwrap().remove("walk_out");
    old.terrain = Some(serde_json::from_value(value).unwrap());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        sim.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(old.state_hash(), sim.state_hash());
    let bytes = old.save_bytes().unwrap();
    old = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(bytes, old.save_bytes().unwrap());
    old.step(&[train()]);
    assert_eq!((old.units[0].x, old.units[0].y), garrison::centre((10, 10)));
    assert!(!old.units[0].leaving_barracks());
    sim.step(&[train()]);
    let hash = sim.state_hash();
    sim.units[0].landing = None;
    assert_ne!(sim.state_hash(), hash);
    for invalid in [(11, 9), (11, 11), (20, 10), (u16::MAX, 0)] {
        sim.units[0].landing = Some(invalid);
        assert!(sim.save_bytes().is_err());
    }
}

#[test]
fn entering_slow_ground_uses_its_rate_and_keeps_the_cell_clear_of_other_walkers() {
    let mut sim = walking_yard(3, (10, 8));
    let grid = sim.terrain.as_mut().unwrap();
    grid.cell_mut(11, 10).unwrap().ground = Ground::Rough;
    sim.configure_infantry_movement(yr_rules::Decimal::HALF);
    let (x, y) = garrison::centre((11, 11));
    let id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: 1,
            x,
            y,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        train(),
    ]);
    let (x, y) = garrison::centre((11, 10));
    assert_eq!(sim.units[1].landing, Some((11, 10)));
    sim.step(&[Command::Move { id, x, y }]);
    for _ in 1..20 {
        assert!(sim.units[1].leaving_barracks());
        assert_eq!(garrison::cell(&sim.units[0]), (11, 11));
        sim.step(&[]);
    }
    assert_eq!((sim.units[1].x, sim.units[1].y), (x, y));
    assert!(!sim.units[1].leaving_barracks());
    assert_eq!(garrison::cell(&sim.units[0]), (11, 11));
}

#[test]
fn a_blocked_front_keeps_the_perimeter_fallback_outside_the_foundation() {
    let mut sim = walking_yard(3, (10, 8));
    let grid = sim.terrain.as_mut().unwrap();
    for x in 10..13 {
        grid.cell_mut(x, 10).unwrap().overlay = terrain::Overlay::Wall;
    }
    sim.step(&[train()]);
    let u = &sim.units[0];
    assert!(!u.leaving_barracks());
    let (x, y) = garrison::cell(u);
    assert!(sim.terrain().unwrap().passable(u.loco, x, y));
    // As in the wider search, the top row of the nearest ring wins.
    assert_eq!((x, y), (9, 8));
}

#[test]
fn rally_starts_after_the_reserved_step_and_direct_orders_win() {
    let mut sim = walking_yard(4, (10, 8));
    let cell = (7, 13);
    sim.step(&[Command::SetRally { id: 1, cell }, train()]);
    let u = &sim.units[0];
    let id = u.id;
    let landing = u.landing.unwrap();
    assert_eq!((u.x, u.y), garrison::centre((11, 9)));
    assert_eq!(u.target, Some(garrison::centre(cell)));
    let mut redirected = sim.clone();
    sim.step(&[Command::SetRally {
        id: 1,
        cell: (8, 8),
    }]);
    redirected.step(&[Command::EnterBuilding { id, building: 2 }]);
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for _ in 0..150 {
        if sim.units[0].leaving_barracks() {
            assert_eq!(redirected.units[0].landing, Some(landing));
            assert_eq!(
                (sim.units[0].x, sim.units[0].y),
                (redirected.units[0].x, redirected.units[0].y)
            );
        }
        sim.step(&[]);
        restored.step(&[]);
        redirected.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
    }
    assert_eq!((sim.units[0].x, sim.units[0].y), garrison::centre(cell));
    assert_eq!(redirected.occupants(2)[0].id, id);
    assert_eq!(restored.buildings[0].rally, Some((8, 8)));
}
