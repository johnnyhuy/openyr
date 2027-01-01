use crate::{
    terrain::{Loco, Overlay},
    *,
};

const OPEN: (u16, u16) = (10, 5);
const WALLED: (u16, u16) = (20, 5);

fn spec() -> UnitSpec {
    UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(128),
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Harvester,
    }
}

fn ring(cell: (u16, u16)) -> Vec<(u16, u16)> {
    let mut cells = Vec::new();
    for dy in -1..=1i32 {
        for dx in -1..=1i32 {
            if (dx, dy) != (0, 0) {
                cells.push((
                    (i32::from(cell.0) + dx) as u16,
                    (i32::from(cell.1) + dy) as u16,
                ));
            }
        }
    }
    cells
}

/// A refinery at (2, 4), open ore at (10, 5) and ore at (20, 5) behind a
/// ring. The ring is ground when `building_wall` is false and buildings
/// when it is true.
fn world(owner: u8, building_wall: bool) -> Sim {
    world_impl(owner, building_wall, true)
}

fn world_impl(owner: u8, building_wall: bool, flag: bool) -> Sim {
    let mut grid = TerrainGrid::new(0, 0, 30, 12);
    grid.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 40);
    grid.set_resource(WALLED.0, WALLED.1, Overlay::Ore, 40);
    if !building_wall {
        for (x, y) in ring(WALLED) {
            grid.set_overlay(x, y, Overlay::Wall);
        }
    }
    let mut sim = Sim::new(42);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    if flag {
        sim.enable_reachable_ore();
    }
    let mut cmds = vec![Command::PlaceBuilding {
        kind: 13,
        x: 2,
        y: 4,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner,
        role: Role::Refinery,
    }];
    if building_wall {
        for (x, y) in ring(WALLED) {
            cmds.push(Command::PlaceBuilding {
                kind: 20,
                x,
                y,
                w: 1,
                h: 1,
                hp: 1000,
                armor: 0,
                power: 0,
                owner: OWNER_NEUTRAL,
                role: Role::Combat,
            });
        }
    }
    sim.step(&cmds);
    sim.spawn_owned(0, &spec(), (16, 5), owner);
    sim
}

fn miner(sim: &Sim) -> &Unit {
    sim.units
        .iter()
        .find(|u| u.role == Role::Harvester)
        .unwrap()
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The distance `TerrainGrid::nearest_resource` uses, with its scan
/// order as the tie break.
fn distance_order(from: (u16, u16), cells: &[(u16, u16)]) -> Vec<(u16, u16)> {
    let mut cells = cells.to_vec();
    cells.sort_by_key(|&(x, y)| {
        let (dx, dy) = (
            i64::from(x).abs_diff(i64::from(from.0)) as i64,
            i64::from(y).abs_diff(i64::from(from.1)) as i64,
        );
        (10 * (dx + dy) - 6 * dx.min(dy), y, x)
    });
    cells
}

fn ore_cells(grid: &TerrainGrid) -> Vec<(u16, u16)> {
    let mut cells = Vec::new();
    for ly in 0..grid.height() {
        for lx in 0..grid.width() {
            let cell = grid.cell_at_local(lx, ly);
            if grid
                .cell(cell.0, cell.1)
                .is_some_and(|c| c.resource > 0 && matches!(c.overlay, Overlay::Ore | Overlay::Gem))
            {
                cells.push(cell);
            }
        }
    }
    cells
}

/// A slow oracle asks for a full route to every ore cell and keeps the
/// first one in the old distance order that has one.
fn slow_pick(grid: &TerrainGrid, from: (u16, u16)) -> Option<(u16, u16)> {
    distance_order(from, &ore_cells(grid))
        .into_iter()
        .find(|&cell| crate::path::find_path(grid, Loco::Track, from, cell).is_some())
}

fn assert_pick(sim: &Sim, expected: Option<(u16, u16)>, start: (u16, u16)) {
    let u = miner(sim);
    match expected {
        Some(cell) if cell == start => {
            assert!(
                matches!(u.harvest, Harvest::Loading(_)),
                "miner on its ore does not load: {:?}",
                u.harvest
            );
        }
        Some(cell) => assert_eq!(u.harvest, Harvest::ToOre(cell.0, cell.1)),
        None => assert!(
            matches!(u.harvest, Harvest::Waiting(_)),
            "miner with no reachable ore does not wait: {:?}",
            u.harvest
        ),
    }
}

#[test]
fn pick_matches_distance_order_when_everything_is_reachable() {
    let mut rng = Lcg(0x1830_0001);
    for _ in 0..60 {
        let mut grid = TerrainGrid::new(0, 0, 24, 18);
        for _ in 0..14 {
            let (x, y) = (rng.below(24) as u16, rng.below(18) as u16);
            grid.set_resource(x, y, Overlay::Ore, 5);
        }
        let start = (rng.below(24) as u16, rng.below(18) as u16);
        let expected = distance_order(start, &ore_cells(&grid)).first().copied();
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            let mut sim = Sim::new(42);
            sim.set_terrain(grid.clone());
            sim.set_field_timing(vec![5]);
            sim.enable_reachable_ore();
            sim.spawn_owned(0, &spec(), start, owner);
            sim.step(&[]);
            assert_pick(&sim, expected, start);
        }
    }
}

#[test]
fn pick_matches_a_slow_full_route_check_on_random_blocked_maps() {
    let mut rng = Lcg(0x1830_0002);
    for _ in 0..60 {
        let mut grid = TerrainGrid::new(0, 0, 24, 18);
        for _ in 0..70 {
            let (x, y) = (rng.below(24) as u16, rng.below(18) as u16);
            match rng.below(3) {
                0 => grid.set_overlay(x, y, Overlay::Wall),
                1 => {
                    if let Some(cell) = grid.cell_mut(x, y) {
                        cell.ground = crate::terrain::Ground::Water;
                    }
                }
                _ => grid.set_building(x, y, 1, 1, true),
            }
        }
        for _ in 0..12 {
            let (x, y) = (rng.below(24) as u16, rng.below(18) as u16);
            if grid.cell(x, y).is_some_and(|c| c.resource == 0) {
                grid.set_resource(x, y, Overlay::Ore, 5);
            }
        }
        let start = (rng.below(24) as u16, rng.below(18) as u16);
        let expected = slow_pick(&grid, start);
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            let mut sim = Sim::new(42);
            sim.set_terrain(grid.clone());
            sim.set_field_timing(vec![5]);
            sim.enable_reachable_ore();
            sim.spawn_owned(0, &spec(), start, owner);
            sim.step(&[]);
            assert_pick(&sim, expected, start);
        }
    }
}

#[test]
fn a_far_detour_does_not_beat_a_straight_line_pick() {
    // A wall forces a long way round to the eastern patch, while the
    // southern patch is a few steps further in a straight line. The old
    // rule took the eastern patch and so must the new one.
    let mut grid = TerrainGrid::new(0, 0, 30, 24);
    for y in 4..24u16 {
        grid.set_overlay(14, y, Overlay::Wall);
    }
    grid.set_resource(20, 12, Overlay::Gem, 40);
    grid.set_resource(2, 22, Overlay::Ore, 40);
    let mut sim = Sim::new(42);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_reachable_ore();
    sim.spawn_owned(0, &spec(), (8, 12), OWNER_PLAYER);
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(20, 12));
}

#[test]
fn ties_keep_the_old_scan_order() {
    let mut grid = TerrainGrid::new(0, 0, 24, 24);
    // Both cells sit at the same octile distance from (10, 10). The old
    // scan takes the one on the earlier row.
    grid.set_resource(13, 12, Overlay::Ore, 5);
    grid.set_resource(12, 13, Overlay::Ore, 5);
    assert_eq!(
        grid.nearest_resource((10, 10)).map(|(x, y, _)| (x, y)),
        Some((13, 12))
    );
    let mut sim = Sim::new(42);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_reachable_ore();
    sim.spawn_owned(0, &spec(), (10, 10), OWNER_ENEMY);
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(13, 12));
}

#[test]
fn many_ore_cells_cost_no_search() {
    let mut sim = world(OWNER_PLAYER, true);
    // A player who has seen nothing costs no more than a computer.
    sim.enable_exploration(vec![0u8; 21]);
    let mut grid = sim.terrain().unwrap().clone();
    for x in 22..29u16 {
        for y in 2..9u16 {
            grid.set_resource(x, y, Overlay::Ore, 5);
        }
    }
    sim.set_terrain(grid);
    let mut grid = sim.terrain.take().unwrap();
    let before = crate::path::SEARCHES.get();
    let pick = sim.ore_for(&mut grid, 0, (16, 5), (u16::MAX, u16::MAX));
    sim.terrain = Some(grid);
    assert!(pick.is_some());
    assert_eq!(
        crate::path::SEARCHES.get() - before,
        0,
        "labels answer without a search"
    );
}

fn run_until(sim: &mut Sim, ticks: u32, done: impl Fn(&Sim) -> bool) -> bool {
    for _ in 0..ticks {
        if done(sim) {
            return true;
        }
        sim.step(&[]);
    }
    done(sim)
}

#[test]
fn fresh_miners_of_both_owners_pick_open_ore_behind_a_ground_wall() {
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        let mut sim = world(owner, false);
        sim.step(&[]);
        assert_eq!(
            miner(&sim).harvest,
            Harvest::ToOre(OPEN.0, OPEN.1),
            "owner {owner}"
        );
        assert!(
            run_until(&mut sim, 3_000, |s| s.credits_of(owner) > 0),
            "owner {owner} never delivered"
        );
    }
}

#[test]
fn a_fresh_miner_picks_open_ore_behind_a_building_wall() {
    let mut sim = world(OWNER_PLAYER, true);
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(OPEN.0, OPEN.1));
    assert!(run_until(&mut sim, 3_000, |s| s.credits() > 0));
}

#[test]
fn a_miner_returning_from_the_refinery_picks_open_ore() {
    let mut sim = world(OWNER_PLAYER, false);
    let id = miner(&sim).id;
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.x = Fix::from_int(4) + Fix::from_raw(128);
    u.y = Fix::from_int(5) + Fix::from_raw(128);
    u.bails = 2;
    u.cargo = 2 * BAIL_ORE;
    u.harvest = Harvest::Unloading(0);
    assert!(
        run_until(&mut sim, 300, |s| miner(s).harvest
            == Harvest::ToOre(OPEN.0, OPEN.1)),
        "miner did not set off for open ore: {:?}",
        miner(&sim).harvest
    );
    assert_eq!(sim.credits(), 2 * BAIL_ORE);
}

#[test]
fn a_miner_whose_patch_ran_out_takes_its_load_home_and_never_heads_for_walled_ore() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 1);
    sim.set_terrain(grid);
    let id = miner(&sim).id;
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.x = Fix::from_int(i32::from(OPEN.0)) + Fix::from_raw(128);
    u.y = Fix::from_int(i32::from(OPEN.1)) + Fix::from_raw(128);
    u.harvest = Harvest::Loading(0);
    for _ in 0..3_000 {
        sim.step(&[]);
        assert_ne!(miner(&sim).harvest, Harvest::ToOre(WALLED.0, WALLED.1));
        if matches!(miner(&sim).harvest, Harvest::Waiting(_)) {
            break;
        }
    }
    assert_eq!(sim.credits(), BAIL_ORE, "the last bail was delivered");
    assert!(
        matches!(miner(&sim).harvest, Harvest::Waiting(_)),
        "miner does not wait: {:?}",
        miner(&sim).harvest
    );
}

#[test]
fn a_miner_whose_patch_ran_out_picks_the_next_open_patch() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 1);
    grid.set_resource(26, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    let id = miner(&sim).id;
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.x = Fix::from_int(i32::from(OPEN.0)) + Fix::from_raw(128);
    u.y = Fix::from_int(i32::from(OPEN.1)) + Fix::from_raw(128);
    u.harvest = Harvest::Loading(0);
    assert!(
        run_until(&mut sim, 600, |s| miner(s).harvest == Harvest::ToOre(26, 5)),
        "miner did not move to the next open patch: {:?}",
        miner(&sim).harvest
    );
}

#[test]
fn no_reachable_ore_takes_a_part_load_home_then_waits_with_bounded_searches() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    let id = miner(&sim).id;
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.bails = 3;
    u.cargo = 3 * BAIL_ORE;
    u.harvest = Harvest::ToOre(u16::MAX, u16::MAX);
    assert!(
        run_until(&mut sim, 3_000, |s| matches!(
            miner(s).harvest,
            Harvest::Waiting(_)
        )),
        "miner does not wait: {:?}",
        miner(&sim).harvest
    );
    assert_eq!(sim.credits(), 3 * BAIL_ORE, "part load not delivered");
    let before = crate::path::SEARCHES.get();
    let mut looks = 0;
    for _ in 0..3_000 {
        sim.step(&[]);
        match miner(&sim).harvest {
            Harvest::Waiting(_) => {}
            // One tick in each cycle asks for a fresh pick.
            Harvest::ToOre(u16::MAX, u16::MAX) => looks += 1,
            other => panic!("miner stopped waiting: {other:?}"),
        }
    }
    let searches = crate::path::SEARCHES.get() - before;
    assert!(
        (15..=25).contains(&looks),
        "{looks} looks in 3000 waiting ticks"
    );
    assert!(searches <= 25, "{searches} searches in 3000 waiting ticks");
}

#[test]
fn a_waiting_miner_sets_off_when_a_way_opens_and_stays_when_it_closes_again() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
    let home = (miner(&sim).x, miner(&sim).y);
    // Open and close the way again before the next look.
    let mut opened = sim.terrain().unwrap().clone();
    for (x, y) in ring(WALLED) {
        opened.set_overlay(x, y, Overlay::None);
    }
    sim.set_terrain(opened);
    sim.step(&[]);
    sim.set_terrain({
        let mut closed = sim.terrain().unwrap().clone();
        for (x, y) in ring(WALLED) {
            closed.set_overlay(x, y, Overlay::Wall);
        }
        closed
    });
    for _ in 0..400 {
        sim.step(&[]);
    }
    assert!(
        matches!(miner(&sim).harvest, Harvest::Waiting(_)),
        "miner left for closed ore"
    );
    assert_eq!((miner(&sim).x, miner(&sim).y), home);
    // Open it for good and the miner works the ore.
    sim.set_terrain({
        let mut opened = sim.terrain().unwrap().clone();
        for (x, y) in ring(WALLED) {
            opened.set_overlay(x, y, Overlay::None);
        }
        opened
    });
    assert!(
        run_until(&mut sim, 3_000, |s| miner(s).bails > 0),
        "miner never worked opened ore"
    );
}

#[test]
fn a_waiting_miner_sets_off_when_ore_grows() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    grid.set_resource(WALLED.0, WALLED.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
    let mut grown = sim.terrain().unwrap().clone();
    grown.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 5);
    sim.set_terrain(grown);
    assert!(
        run_until(&mut sim, 3_000, |s| miner(s).bails > 0),
        "miner never worked grown ore"
    );
}

#[test]
fn a_miner_goes_out_to_ore_its_player_has_not_seen() {
    for sight in [PlayerSight::Current, PlayerSight::Explored] {
        let mut sim = world(OWNER_PLAYER, false);
        sim.enable_exploration(vec![0u8; 14]);
        for _ in 0..1_500 {
            sim.step_with_player_sight(&[], sight);
        }
        assert!(sim.credits() > 0, "{sight:?}: {:?}", miner(&sim).harvest);
    }
}

#[test]
fn a_building_its_player_has_not_seen_does_not_stop_a_miner() {
    // The nearest ore is ringed by buildings nobody has looked at.
    let mut sim = world(OWNER_PLAYER, true);
    sim.enable_exploration(vec![0u8; 21]);
    sim.step_with_player_sight(&[], PlayerSight::Explored);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(OPEN.0, OPEN.1));
}

#[test]
fn a_miner_turns_to_other_ore_when_its_way_closes() {
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        for named in [false, true] {
            let mut sim = world(owner, false);
            let walled = sim.terrain().unwrap().clone();
            let mut open = walled.clone();
            for (x, y) in ring(WALLED) {
                open.set_overlay(x, y, Overlay::None);
            }
            sim.set_terrain(open);
            if named {
                let id = miner(&sim).id;
                sim.order_harvest(id, Some(WALLED), PlayerSight::Current);
            }
            sim.step(&[]);
            assert_eq!(miner(&sim).harvest, Harvest::ToOre(WALLED.0, WALLED.1));
            assert_eq!(miner(&sim).path.back(), Some(&WALLED));
            sim.set_terrain(walled);
            sim.step(&[]);
            assert_eq!(miner(&sim).harvest, Harvest::ToOre(OPEN.0, OPEN.1));
            // The old route goes with the old ore.
            assert_eq!(miner(&sim).path.back(), Some(&OPEN));
        }
    }
}

#[test]
fn a_match_without_turning_vehicles_drops_the_route_to_ore_that_is_gone() {
    let mut grid = TerrainGrid::new(0, 0, 30, 12);
    grid.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 40);
    grid.set_resource(WALLED.0, WALLED.1, Overlay::Ore, 40);
    let mut sim = Sim::new(42);
    sim.set_terrain(grid.clone());
    sim.spawn_owned(0, &spec(), (14, 9), OWNER_PLAYER);
    sim.step(&[]);
    assert_eq!(miner(&sim).path.back(), Some(&OPEN));
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(WALLED.0, WALLED.1));
    assert_eq!(miner(&sim).path.back(), Some(&WALLED));
}

#[test]
fn gems_are_picked_like_ore() {
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        let mut sim = world(owner, false);
        let mut grid = sim.terrain().unwrap().clone();
        grid.set_resource(13, 8, Overlay::Gem, 5);
        sim.set_terrain(grid);
        sim.step(&[]);
        assert_eq!(miner(&sim).harvest, Harvest::ToOre(13, 8));
    }
}

/// A miner with nothing to work, one tick into its wait.
fn waiting() -> Sim {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::Waiting(150));
    sim
}

#[test]
fn a_waiting_miner_looks_again_after_its_wait_or_when_told_to() {
    let mut sim = waiting();
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::Ore, 5);
    sim.set_terrain(grid);
    let mut told = sim.clone();
    for _ in 0..150 {
        assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
        sim.step(&[]);
    }
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(OPEN.0, OPEN.1));
    told.step(&[Command::Harvest {
        id: miner(&told).id,
    }]);
    assert_eq!(miner(&told).harvest, Harvest::ToOre(OPEN.0, OPEN.1));
}

#[test]
fn a_part_load_waits_for_a_refinery_as_well_as_for_ore() {
    let mut sim = waiting();
    sim.buildings.retain(|b| b.role != Role::Refinery);
    let u = (sim.units.iter_mut())
        .find(|u| u.role == Role::Harvester)
        .unwrap();
    (u.bails, u.cargo) = (3, 3 * BAIL_ORE);
    for _ in 0..200 {
        sim.step(&[]);
    }
    assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
    sim.step(&[Command::PlaceBuilding {
        kind: 13,
        x: 10,
        y: 8,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Refinery,
    }]);
    assert!(run_until(&mut sim, 1_000, |s| s.credits() == 3 * BAIL_ORE));
}

#[test]
fn the_hash_counts_a_wait_down_and_a_target_does_not_stop_a_save() {
    let mut sim = waiting();
    let hash = sim.state_hash();
    let u = (sim.units.iter_mut())
        .find(|u| u.role == Role::Harvester)
        .unwrap();
    u.harvest = Harvest::Waiting(149);
    // The team of a computer can recruit a waiting miner.
    u.target = Some(garrison::centre((9, 9)));
    assert!(sim.save_bytes().is_ok());
    let u = (sim.units.iter_mut())
        .find(|u| u.role == Role::Harvester)
        .unwrap();
    u.target = None;
    assert_ne!(sim.state_hash(), hash);
}

#[test]
fn without_the_flag_a_miner_still_picks_by_distance_alone() {
    let mut sim = world_impl(OWNER_PLAYER, false, false);
    assert!(!sim.uses_reachable_ore());
    sim.step(&[]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(WALLED.0, WALLED.1));
    assert!(!String::from_utf8_lossy(&sim.save_bytes().unwrap()).contains("reachable_ore"));
}

#[test]
fn a_save_on_every_tick_of_a_change_of_mind_keeps_the_same_match() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
    let mut opened = sim.terrain().unwrap().clone();
    for (x, y) in ring(WALLED) {
        opened.set_overlay(x, y, Overlay::None);
    }
    sim.set_terrain(opened);
    for tick in 0..500 {
        let bytes = sim.save_bytes().unwrap();
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), bytes, "tick {tick}");
        sim.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
    }
    assert!(miner(&sim).bails > 0 || sim.credits() > 0);
}

#[test]
fn hostile_waiting_saves_are_refused() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(OPEN.0, OPEN.1, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert!(matches!(miner(&sim).harvest, Harvest::Waiting(_)));
    let valid = sim.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&valid).is_ok());
    let framed = |value: &serde_json::Value| {
        let mut bytes = valid[..12].to_vec();
        bytes.extend(serde_json::to_vec(value).unwrap());
        bytes
    };
    let value: serde_json::Value = serde_json::from_slice(&valid[12..]).unwrap();
    let wait = value["units"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|u| u["harvest"]["Waiting"].as_u64())
        .unwrap();
    assert!((1..=150).contains(&wait));
    for bad in [0, 151, 9999] {
        let mut hostile = value.clone();
        for u in hostile["units"].as_array_mut().unwrap() {
            if u["harvest"]["Waiting"].is_number() {
                u["harvest"] = serde_json::json!({ "Waiting": bad });
            }
        }
        assert!(
            Sim::from_save_bytes(&framed(&hostile)).is_err(),
            "wait {bad} accepted"
        );
    }
    // A waiting miner in a match without the rule is refused too.
    let mut off_value = value.clone();
    off_value.as_object_mut().unwrap().remove("reachable_ore");
    assert!(
        Sim::from_save_bytes(&framed(&off_value)).is_err(),
        "waiting state without the flag accepted"
    );
    // Only a harvester at work can have ore to go back to.
    let mut noted = value.clone();
    for u in noted["units"].as_array_mut().unwrap() {
        if u["harvest"]["Waiting"].is_number() {
            u["resume_ore"] = serde_json::json!([10, 5]);
        }
    }
    assert!(Sim::from_save_bytes(&framed(&noted)).is_err());
    // A waiting state on a unit that cannot gather is refused.
    let mut wrong_role = value.clone();
    for u in wrong_role["units"].as_array_mut().unwrap() {
        if u["harvest"]["Waiting"].is_number() {
            u["role"] = serde_json::json!("Combat");
        }
    }
    assert!(Sim::from_save_bytes(&framed(&wrong_role)).is_err());
}

#[test]
fn slaves_of_a_slave_miner_work_open_ore() {
    let mut grid = TerrainGrid::new(0, 0, 20, 14);
    grid.set_resource(8, 6, Overlay::Ore, 40);
    grid.set_resource(5, 11, Overlay::Ore, 40);
    for (x, y) in ring((8, 6)) {
        grid.set_overlay(x, y, Overlay::Wall);
    }
    let mut sim = Sim::new(3);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_reachable_ore();
    sim.step(&[Command::PlaceBuilding {
        kind: 2,
        x: 4,
        y: 4,
        w: 2,
        h: 2,
        hp: 2000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Refinery,
    }]);
    let miner_id = sim.buildings()[0].id;
    sim.step(&[Command::ArmSlaves {
        id: miner_id,
        slaves: SlaveSpec {
            kind: 7,
            unit: UnitSpec {
                loco: Loco::Foot,
                speed: Fix::from_int(4),
                hp: 125,
                armor: 0,
                weapon: None,
                role: Role::Harvester,
            },
            count: 1,
            reload: 5,
            regen: 8,
            capacity: 1,
            gather_ticks: 1,
        },
    }]);
    for _ in 0..3_000 {
        sim.step(&[]);
        for u in sim.units() {
            assert_ne!(
                u.harvest,
                Harvest::ToOre(8, 6),
                "slave headed for walled ore"
            );
        }
        if sim.credits() > 0 {
            break;
        }
    }
    assert!(
        sim.credits() > 0,
        "slave never delivered from the open patch"
    );
    assert_eq!(sim.terrain().unwrap().cell(8, 6).unwrap().resource, 40);
}

#[test]
fn a_direct_harvest_order_keeps_its_target() {
    let mut sim = world(OWNER_PLAYER, false);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(26, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    // The open patch at (10, 5) is nearer and reachable, so an automatic
    // pick would go there. A direct order names (26, 5) instead.
    sim.step(&[Command::HarvestAt {
        id: miner(&sim).id,
        cell: (26, 5),
    }]);
    assert_eq!(miner(&sim).harvest, Harvest::ToOre(26, 5));
    assert!(run_until(&mut sim, 3_000, |s| s.credits() > 0));
    assert_eq!(sim.terrain().unwrap().cell(26, 5).unwrap().resource, 20);
}

#[test]
fn random_orders_on_waiting_harvesters_save_on_every_tick() {
    let weapon = WeaponSpec {
        source: None,
        damage: 10,
        rof_ticks: 15,
        range: Fix::from_int(6),
        projectile_speed: Fix::from_int(10),
        verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
    };
    for seed in [7u64, 19, 42] {
        let mut rng = Lcg(0x1830_0100 + seed);
        let mut grid = TerrainGrid::new(0, 0, 28, 16);
        grid.set_resource(22, 3, Overlay::None, 0);
        grid.set_resource(8, 12, Overlay::Ore, 60);
        grid.set_resource(20, 12, Overlay::Gem, 60);
        for cell in [(8, 12), (20, 12)] {
            for (x, y) in ring(cell) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
        let mut sim = Sim::new(seed);
        sim.set_terrain(grid);
        sim.set_field_timing(vec![5, 5, 5, 5, 5, 5]);
        sim.enable_reachable_ore();
        sim.step(&[
            Command::PlaceBuilding {
                kind: 13,
                x: 2,
                y: 2,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Refinery,
            },
            Command::PlaceBuilding {
                kind: 13,
                x: 24,
                y: 12,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power: 0,
                owner: OWNER_ENEMY,
                role: Role::Refinery,
            },
            Command::PlaceBuilding {
                kind: 14,
                x: 12,
                y: 4,
                w: 2,
                h: 2,
                hp: 2000,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Refinery,
            },
        ]);
        let miner_id = sim.buildings()[2].id;
        sim.step(&[Command::ArmSlaves {
            id: miner_id,
            slaves: SlaveSpec {
                kind: 7,
                unit: UnitSpec {
                    loco: Loco::Foot,
                    speed: Fix::from_int(3),
                    hp: 125,
                    armor: 0,
                    weapon: None,
                    role: Role::Harvester,
                },
                count: 2,
                reload: 5,
                regen: 40,
                capacity: 1,
                gather_ticks: 1,
            },
        }]);
        let armed = sim.spawn_owned(
            0,
            &UnitSpec {
                weapon: Some(weapon),
                ..spec()
            },
            (16, 5),
            OWNER_PLAYER,
        );
        sim.spawn_owned(0, &spec(), (18, 8), OWNER_ENEMY);
        let carrier = sim.spawn_owned(
            5,
            &UnitSpec {
                loco: Loco::Track,
                speed: Fix::from_raw(128),
                hp: 500,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            },
            (14, 6),
            OWNER_PLAYER,
        );
        let shooter = sim.spawn_owned(
            6,
            &UnitSpec {
                loco: Loco::Foot,
                speed: Fix::from_raw(64),
                hp: 500,
                armor: 0,
                weapon: Some(weapon),
                role: Role::Combat,
            },
            (20, 6),
            OWNER_ENEMY,
        );
        let centre = |x: u64, y: u64| {
            (
                Fix::from_int(x as i32) + Fix::from_raw(128),
                Fix::from_int(y as i32) + Fix::from_raw(128),
            )
        };
        let mut waiting_ticks = 0u32;
        for tick in 0..600u64 {
            let mut cmds: Vec<Command> = Vec::new();
            if tick % 37 == 0 {
                cmds.push(Command::Attack {
                    id: shooter,
                    target: armed,
                });
            }
            for _ in 0..rng.below(3) {
                let gatherers: Vec<u32> = sim
                    .units()
                    .iter()
                    .filter(|u| u.hp > 0 && u.role == Role::Harvester)
                    .map(|u| u.id)
                    .collect();
                if gatherers.is_empty() {
                    break;
                }
                let id = gatherers[rng.below(gatherers.len() as u64) as usize];
                let (x, y) = centre(rng.below(28), rng.below(16));
                cmds.push(match rng.below(14) {
                    0 => Command::Move { id, x, y },
                    1 => Command::AttackMove { id, x, y },
                    2 => Command::Attack {
                        id,
                        target: shooter,
                    },
                    3 => Command::Stop { id },
                    4 => Command::Harvest { id },
                    5 => Command::HarvestAt { id, cell: (8, 12) },
                    6 => Command::HarvestAt { id, cell: (22, 3) },
                    7 => Command::Board { id, carrier },
                    8 => Command::Unload { id: carrier },
                    9 => Command::RepairVehicle { id, target: armed },
                    10 => Command::AssignOwner {
                        id,
                        owner: if rng.below(2) == 0 {
                            OWNER_PLAYER
                        } else {
                            OWNER_ENEMY
                        },
                    },
                    11 => Command::EnterBuilding {
                        id,
                        building: miner_id,
                    },
                    12 => Command::Deploy {
                        id,
                        vehicle_kind: 0,
                        building_kind: 30,
                        building: BuildingSpec {
                            w: 2,
                            h: 2,
                            hp: 1000,
                            armor: 0,
                            power: 0,
                            role: Role::Refinery,
                            adjacent: 0,
                            base_normal: true,
                            free_unit: None,
                            slaves: None,
                            water_bound: false,
                        },
                    },
                    _ => Command::SetMapUnitFacing {
                        id,
                        facing: rng.below(256) as u8,
                    },
                });
            }
            if tick % 211 == 105 {
                // Lose a refinery or the slave miner, then replace one.
                let buildings: Vec<u32> = sim.buildings().iter().map(|b| b.id).collect();
                if !buildings.is_empty() {
                    let id = buildings[rng.below(buildings.len() as u64) as usize];
                    if rng.below(2) == 0 {
                        cmds.push(Command::Destroy { id });
                    } else {
                        cmds.push(Command::Sell {
                            id,
                            cost: 100,
                            percent: yr_rules::Decimal::HALF,
                        });
                    }
                }
                cmds.push(Command::PlaceBuilding {
                    kind: 13,
                    x: 5 + rng.below(6) as u16,
                    y: 13,
                    w: 2,
                    h: 2,
                    hp: 1000,
                    armor: 0,
                    power: 0,
                    owner: OWNER_PLAYER,
                    role: Role::Refinery,
                });
            }
            if tick == 400 {
                // Ore grows within reach partway through, so waiting
                // harvesters set off again among the random orders.
                let mut grown = sim.terrain().unwrap().clone();
                grown.set_resource(22, 3, Overlay::Ore, 60);
                sim.set_terrain(grown);
            }
            sim.step(&cmds);
            sim.drain_events();
            if sim
                .units
                .iter()
                .any(|u| matches!(u.harvest, Harvest::Waiting(_)))
            {
                waiting_ticks += 1;
            }
            let bytes = sim.save_bytes().unwrap_or_else(|error| {
                panic!("seed {seed} tick {tick} commands {cmds:?}: {error}")
            });
            let copy = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(
                copy.state_hash(),
                sim.state_hash(),
                "seed {seed} tick {tick}"
            );
            assert_eq!(copy.save_bytes().unwrap(), bytes, "seed {seed} tick {tick}");
        }
        assert!(
            waiting_ticks > 100,
            "seed {seed} only had {waiting_ticks} ticks with a waiting harvester"
        );
    }
}

#[test]
fn the_flag_has_its_own_hash_tag_and_save_field() {
    let mut sim = world_impl(OWNER_PLAYER, false, false);
    let off_hash = sim.state_hash();
    let key = sim.setup_fingerprint_bytes().unwrap();
    sim.enable_reachable_ore();
    assert_ne!(sim.state_hash(), off_hash);
    assert_eq!(sim.setup_fingerprint_bytes().unwrap(), key);
    assert!(String::from_utf8_lossy(&sim.save_bytes().unwrap()).contains("\"reachable_ore\":true"));
    let copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    assert!(copy.uses_reachable_ore());
    assert_eq!(copy.state_hash(), sim.state_hash());
}
