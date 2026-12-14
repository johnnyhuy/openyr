use crate::exploration::SightGeometry;
use crate::terrain::{Ground, Loco};
use crate::CellKnowledge::{Explored, Unexplored, Visible};
use crate::*;

fn yard(seed: u64) -> Sim {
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
            x: 10,
            y: 8,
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

    sim.terrain.as_mut().unwrap().set_infantry_movement(None);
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
