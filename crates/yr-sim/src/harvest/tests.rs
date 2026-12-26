use crate::{
    garrison::centre,
    terrain::{Loco, Overlay},
    *,
};

const AUTO: Command = Command::Harvest { id: 1 };
const STOP: Command = Command::Stop { id: 1 };

fn miner() -> Sim {
    let mut sim = Sim::new(42);
    let mut grid = TerrainGrid::new(0, 0, 14, 12);
    grid.set_resource(7, 5, Overlay::Ore, 6);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    let (x, y) = centre((3, 5));
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::from_raw(102),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::AssignRole {
            id: 1,
            role: Role::Harvester,
        },
        Command::SetMapUnitFacing { id: 1, facing: 64 },
    ]);
    sim
}

#[test]
fn stop_interrupts_the_trip_before_the_next_step() {
    let mut sim = miner();
    sim.step(&[AUTO]);
    let pos = sim.units[0].x;
    assert_eq!(pos.raw(), 912);
    sim.step(&[STOP]);
    let u = &sim.units[0];
    assert_eq!(
        (u.x, u.target, u.harvest),
        (pos, None, Harvest::Idle),
        "tick 3"
    );
    assert!(u.path.is_empty());
    for _ in 0..80 {
        sim.step(&[]);
    }
    assert_eq!(sim.units[0].x, pos);
    assert_eq!(sim.units[0].cargo, 0);
}

#[test]
fn a_new_move_replaces_the_trip_and_keeps_partial_cargo() {
    let mut sim = miner();
    sim.step(&[AUTO]);
    for _ in 0..100 {
        if sim.units[0].bails > 0 {
            break;
        }
        sim.step(&[]);
    }
    assert_eq!(sim.units[0].cargo, BAIL_ORE);
    let (x, y) = centre((5, 5));
    sim.step(&[Command::Move { id: 1, x, y }]);
    for _ in 0..96 {
        sim.step(&[]);
    }
    let u = &sim.units[0];
    assert_eq!((u.x, u.y, u.cargo, u.bails), (x, y, BAIL_ORE, 1));
    assert_eq!(sim.terrain().unwrap().cell(7, 5).unwrap().resource, 5);
    sim.step(&[AUTO]);
    assert_eq!(sim.units[0].target, Some(centre((7, 5))));
}

fn pick(x: u16) -> Command {
    Command::HarvestAt {
        id: 1,
        cell: (x, 5),
    }
}

fn add_gems(sim: &mut Sim) {
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(9, 5, Overlay::Gem, 4);
    sim.set_terrain(grid);
}

fn reload(sim: &Sim) -> Sim {
    let bytes = sim.save_bytes().unwrap();
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy
}

#[test]
fn a_click_replaces_an_automatic_trip_and_repeated_clicks_keep_loading() {
    let mut sim = miner();
    add_gems(&mut sim);
    sim.step(&[AUTO]);
    assert_eq!(sim.units[0].target, Some(centre((7, 5))));
    sim.step(&[pick(9)]);
    assert_eq!(sim.units[0].target, Some(centre((9, 5))));
    let mut copy = reload(&sim);
    for _ in 0..112 {
        sim.step(&[pick(9)]);
        copy.step(&[]);
        assert_eq!(sim.state_hash(), copy.state_hash(), "tick {}", sim.tick());
    }
    assert_eq!(sim.units[0].cargo, BAIL_GEM);
    assert_eq!(sim.terrain().unwrap().cell(7, 5).unwrap().resource, 6);
    sim.step(&[STOP]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert_eq!(sim.units[0].cargo, BAIL_GEM);
    assert_eq!(sim.units[0].harvest, Harvest::Idle);
}

#[test]
fn stale_hidden_and_impassable_deposits_cannot_replace_a_live_route() {
    let mut sim = miner();
    add_gems(&mut sim);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(6, 5, Overlay::Ore, 1);
    grid.set_building(6, 5, 1, 1, true);
    sim.set_terrain(grid);
    sim.enable_exploration(vec![4]);
    let (x, y) = centre((3, 8));
    let mut control = sim.clone();
    let order = Command::Move { id: 1, x, y };
    control.step(&[order]);
    sim.step(&[order, pick(5), pick(6), pick(9), pick(u16::MAX)]);
    assert_eq!(sim.state_hash(), control.state_hash());
    assert_eq!(sim.units[0].target, Some((x, y)));
}

#[test]
fn depleting_the_last_patch_stops_the_outbound_trip() {
    let mut sim = miner();
    sim.step(&[pick(7)]);
    let before = sim.units[0].x;
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(7, 5, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    let u = &sim.units[0];
    assert_eq!((u.harvest, u.x, u.target), (Harvest::Idle, before, None));
    assert!(u.path.is_empty());
}

fn full_load() -> Sim {
    let mut sim = miner();
    add_gems(&mut sim);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 2,
        y: 5,
        w: 1,
        h: 1,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Refinery,
    }]);
    sim.units[0].bails = HARVESTER_CAPACITY;
    sim.units[0].cargo = i64::from(HARVESTER_CAPACITY) * BAIL_ORE;
    sim
}

#[test]
fn a_deposit_chosen_during_delivery_survives_a_save_without_resetting_the_timer() {
    let mut sim = full_load();
    sim.step(&[pick(7)]);
    assert_eq!(sim.refinery_unloading(2), Some(0));
    sim.step(&[pick(9)]);
    assert_eq!(sim.refinery_unloading(2), Some(1));
    let mut copy = reload(&sim);
    let mut changed = copy.clone();
    changed.units[0].resume_ore = Some((7, 5));
    assert_ne!(sim.state_hash(), changed.state_hash());
    changed.units[0].resume_ore = Some((99, 5));
    assert!(changed.save_bytes().is_err());
    changed.units[0].resume_ore = Some((7, 5));
    changed.units[0].harvest = Harvest::Idle;
    assert!(changed.save_bytes().is_err());
    for _ in 0..=UNLOAD_TICKS {
        sim.step(&[]);
        copy.step(&[]);
        assert_eq!(sim.state_hash(), copy.state_hash());
    }
    assert_eq!(sim.credits(), 500);
    assert_eq!(sim.units[0].target, Some(centre((9, 5))));
    assert_eq!(sim.units[0].resume_ore, None);
    assert_eq!(sim.units[0].bails, 0);
    assert_eq!(sim.save_bytes().unwrap(), copy.save_bytes().unwrap());
}

#[test]
fn stop_cancels_a_queued_patch_and_auto_delivers_a_full_load_before_mining() {
    let mut sim = full_load();
    sim.step(&[pick(9)]);
    sim.step(&[STOP]);
    assert_eq!(sim.refinery_unloading(2), None);
    assert_eq!(sim.units[0].resume_ore, None);
    let mut sim = reload(&sim);
    for _ in 0..=UNLOAD_TICKS {
        sim.step(&[]);
    }
    assert_eq!((sim.credits(), sim.units[0].cargo), (0, 500));
    sim.step(&[AUTO]);
    for _ in 0..UNLOAD_TICKS + 2 {
        sim.step(&[]);
    }
    assert_eq!((sim.credits(), sim.units[0].bails), (500, 0));
    assert_eq!(sim.units[0].target, Some(centre((7, 5))));
}
