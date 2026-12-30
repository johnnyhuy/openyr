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
fn gathering_updates_the_same_grid_across_a_mid_route_reload() {
    let mut sim = miner();
    sim.step(&[AUTO]);
    let mut resumed = reload(&sim);
    let ore = |s: &Sim| std::ptr::from_ref(s.terrain().unwrap().cell(7, 5).unwrap());
    let cells = [ore(&sim), ore(&resumed)];
    let before = sim.terrain().unwrap().hash();
    for _ in 0..100 {
        sim.step(&[]);
        resumed.step(&[]);
        assert_eq!(
            sim.state_hash(),
            resumed.state_hash(),
            "tick {}",
            sim.tick()
        );
        assert!(
            [ore(&sim), ore(&resumed)] == cells,
            "terrain replaced on tick {}",
            sim.tick()
        );
        if sim.units[0].bails != 0 {
            break;
        }
    }
    let grid = sim.terrain().unwrap();
    assert_eq!(sim.units[0].cargo, BAIL_ORE);
    assert_eq!(grid.cell(7, 5).unwrap().resource, 5);
    assert_ne!(grid.hash(), before);
    reload(&sim);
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

// One eastbound step leaves a short diagonal approach to the next centre.
fn turn_south(loaded: bool) -> Sim {
    let mut s = miner();
    let mut grid = TerrainGrid::new(0, 0, 14, 12);
    grid.set_resource(3, 7, Overlay::Ore, 4);
    s.set_terrain(grid);
    let (x, y) = centre((8, 5));
    let step = Command::Move { id: 1, x, y };
    if loaded {
        let dock = Command::PlaceBuilding {
            kind: 0,
            x: 3,
            y: 8,
            w: 1,
            h: 1,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Refinery,
        };
        s.units[0].bails = HARVESTER_CAPACITY;
        s.units[0].cargo = i64::from(HARVESTER_CAPACITY) * BAIL_ORE;
        s.step(&[step, dock]);
    } else {
        s.step(&[step]);
    }
    assert_eq!(s.units[0].x.raw(), 912);
    s
}

fn travel(s: &Sim) -> (u8, i32, i32) {
    let u = &s.units[0];
    let (x, y) = centre((3, 5));
    (u.facing, (u.x - x).raw(), (u.y - y).raw())
}

#[test]
fn automatic_collection_holds_course_until_the_loading_cell() {
    check_trip(false);
}

#[test]
fn loaded_return_holds_course_until_the_refinery_perimeter() {
    check_trip(true);
}

fn check_trip(loaded: bool) {
    let mut s = turn_south(loaded);
    let mut control = s.clone();
    let mut resumed: Option<Sim> = None;
    let mut gap = None;
    let mut work = None;
    let mut completed = None;
    let (x, y) = centre((3, 7));
    for tick in 3..=90 {
        let orders = (tick == 3).then_some(AUTO);
        s.step(orders.as_slice());
        if let Some(copy) = &mut resumed {
            copy.step(&[]);
            assert_eq!(copy.state_hash(), s.state_hash(), "tick {tick}");
        }
        if tick == 35 {
            resumed = Some(reload(&s));
        }
        let command = match tick {
            3 => Some(Command::Move { id: 1, x, y }),
            // Gathering begins on entry, half a cell before the centre.
            45 => Some(STOP),
            _ => None,
        };
        control.step(command.as_slice());
        if travel(&s) != travel(&control) {
            gap.get_or_insert((tick, travel(&s), travel(&control)));
        }
        let u = &s.units[0];
        if matches!(u.harvest, Harvest::Loading(_) | Harvest::Unloading(_)) {
            work.get_or_insert(tick);
            assert_eq!((u.drive_leg, u.target), (None, None));
        }
        if matches!(tick, 35..=37 | 44..=45 | 66 | 76) {
            println!(
                "loaded {loaded} tick {tick} miner {:?} move {:?} state {:?} cargo {} credits {}",
                travel(&s),
                travel(&control),
                u.harvest,
                u.cargo,
                s.credits()
            );
        }
        if (loaded && s.credits() > 0) || (!loaded && u.bails > 0) {
            completed = Some(tick);
            break;
        }
    }
    assert_eq!(
        (gap, work, completed),
        (None, Some(45), Some(if loaded { 76 } else { 66 }))
    );
    assert_eq!(s.units[0].cargo, if loaded { 0 } else { BAIL_ORE });
    assert_eq!(s.credits(), if loaded { 500 } else { 0 });
    assert_eq!(
        s.save_bytes().unwrap(),
        resumed.unwrap().save_bytes().unwrap()
    );
}

fn near_waypoint(loaded: bool) -> Sim {
    let mut s = turn_south(loaded);
    s.step(&[AUTO]);
    while s.tick() < 35 {
        s.step(&[]);
    }
    assert_eq!(travel(&s), (131, 1, 255));
    s
}

#[test]
fn changes_to_the_deposit_or_refinery_release_the_miner_course() {
    let mut gathering = near_waypoint(false);
    let mut repeated = gathering.clone();
    repeated.step(&[Command::HarvestAt {
        id: 1,
        cell: (3, 7),
    }]);
    assert_eq!(travel(&repeated), (131, 0, 256));
    let mut land = gathering.terrain().unwrap().clone();
    land.set_resource(3, 7, Overlay::None, 0);
    land.set_resource(5, 6, Overlay::Ore, 4);
    gathering.set_terrain(land);
    gathering.step(&[]);
    assert_eq!(travel(&gathering), (127, 1, 255));
    assert_eq!(gathering.units[0].target, Some(centre((5, 6))));
    gathering.step(&[STOP]);
    assert_eq!(travel(&gathering), (127, 1, 255));
    assert_eq!(gathering.units[0].drive_leg, None);

    let mut delivering = near_waypoint(true);
    delivering.step(&[Command::Destroy { id: 2 }]);
    let u = &delivering.units[0];
    assert_eq!((u.target, u.drive_leg, u.cargo), (None, None, 500));
    assert_eq!(travel(&delivering), (131, 1, 255));
    let mut copy = reload(&delivering);
    copy.step(&[]);
    assert_eq!(copy.credits(), 0);
    assert_eq!(copy.units[0].cargo, 500);
}

#[test]
fn a_saved_miner_course_requires_an_active_trip_and_matching_route() {
    let mut s = near_waypoint(false);
    assert_eq!(s.units[0].drive_leg, Some(centre((3, 6))));
    for state in [
        Harvest::Loading(1),
        Harvest::Unloading(1),
        Harvest::ToOre(4, 7),
        Harvest::ToRefinery(3, 8),
    ] {
        s.units[0].harvest = state;
        assert!(s.save_bytes().is_err(), "{state:?}");
    }
    let mut loaded = near_waypoint(true);
    loaded.units[0].path.pop_back();
    assert!(loaded.save_bytes().is_err());
}

#[test]
fn stop_interrupts_a_miner_turn_and_a_blocked_cell_interrupts_travel() {
    let mut s = turn_south(false);
    s.step(&[AUTO]);
    assert_eq!(travel(&s), (68, 16, 0));
    s.step(&[STOP]);
    assert_eq!(travel(&s), (68, 16, 0));
    let mut s = near_waypoint(false);
    let (x, y) = centre((3, 6));
    s.step(&[Command::Spawn {
        kind: 0,
        x,
        y,
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    assert_eq!(travel(&s), (131, 1, 255));
    assert!(s.units[0].drive_leg.is_none());
}
