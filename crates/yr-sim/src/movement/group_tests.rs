use super::*;
use crate::{
    garrison::{cell, centre},
    Command, PlayerSight, OWNER_PLAYER,
};
use std::collections::BTreeSet;

mod arrival;
mod detours;
mod surrounded;
mod unreachable;

type Tile = (u16, u16);

fn unit(s: &mut Sim, loco: Loco, (x, y): (Fix, Fix)) -> u32 {
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 0,
            loco,
            x,
            y,
            speed: Fix::ONE,
            hp: 80,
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

fn party(groups: &[(Tile, usize)]) -> Sim {
    let mut s = Sim::new(72);
    s.set_terrain(TerrainGrid::new(0, 0, 26, 26));
    s.set_field_timing(vec![0]);
    for &(tile, n) in groups {
        for pos in infantry_positions(tile).into_iter().take(n) {
            unit(&mut s, Loco::Foot, pos);
        }
    }
    s
}

fn order(id: u32, tile: Tile) -> Command {
    let (x, y) = centre(tile);
    Command::Move { id, x, y }
}

fn positions(s: &Sim) -> BTreeSet<(Fix, Fix)> {
    s.units
        .iter()
        .filter(|u| u.loco == Loco::Foot && u.owner == OWNER_PLAYER)
        .map(|u| (u.x, u.y))
        .collect()
}

#[test]
fn a_trio_moves_twice_and_keeps_three_distinct_places() {
    let mut s = party(&[((5, 10), 3)]);
    for dest in [(11, 8), (11, 2)] {
        let orders = [1, 2, 3].map(|id| order(id, dest));
        s.step(&orders);
        let mut resume = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
        for n in 0..96 {
            s.step(&[]);
            resume.step(if n == 9 { &orders } else { &[] });
            assert_eq!(s.state_hash(), resume.state_hash(), "tick {n}");
        }
        assert_eq!(s.units.iter().map(cell).collect::<Vec<_>>(), [dest; 3]);
        assert_eq!(positions(&s), infantry_positions(dest).into());
        assert!(s
            .units
            .iter()
            .all(|u| u.target.is_none() && u.path.is_empty()));
    }
}

fn settle(s: &mut Sim, orders: &[Command]) {
    s.step(orders);
    let mut loaded = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    for n in 0..200 {
        s.step(&[]);
        loaded.step(&[]);
        assert_eq!(loaded.state_hash(), s.state_hash());
        if s.units.iter().all(|u| u.target.is_none()) {
            assert_eq!(s.save_bytes().unwrap(), loaded.save_bytes().unwrap());
            return;
        }
        assert!(
            n < 199,
            "group stopped making progress at {:?}",
            s.units
                .iter()
                .map(|u| (u.id, cell(u), u.target))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_trio_and_pair_keep_their_side_on_reverse_and_mixed_orders() {
    let mut s = party(&[((8, 9), 2), ((10, 9), 3)]);
    for dest in [(10, 15), (15, 10)] {
        let orders = [5, 4, 3, 2, 1].map(|id| order(id, dest));
        settle(&mut s, &orders);
        let left = (dest.0 - 1, dest.1);
        assert_eq!(
            s.units.iter().map(cell).collect::<Vec<_>>(),
            [left, left, dest, dest, dest]
        );
        assert_eq!(positions(&s).len(), 5);
    }
    unit(&mut s, Loco::Track, centre((9, 14)));
    for dest in [(9, 10), (15, 12)] {
        let orders = [1, 2, 3, 4, 5, 6].map(|id| order(id, dest));
        settle(&mut s, &orders);
        let right = (dest.0 + 1, dest.1);
        assert_eq!(
            s.units.iter().map(cell).collect::<Vec<_>>(),
            [dest, dest, right, right, right, (dest.0 - 1, dest.1 + 1)]
        );
        assert_eq!(positions(&s).len(), 5);
    }
}

#[test]
fn simultaneous_orders_keep_destinations_separate_and_can_be_interrupted() {
    let mut s = party(&[((4, 4), 3), ((5, 8), 3)]);
    let a = (14, 7);
    let b = (14, 8);
    let single = (15, 10);
    let orders = [
        order(5, b),
        order(2, a),
        order(1, a),
        order(6, single),
        order(4, b),
        order(3, a),
    ];
    let mut reversed = s.clone();
    let mut reverse = orders;
    reverse.reverse();
    settle(&mut s, &orders);
    settle(&mut reversed, &reverse);
    assert_eq!(reversed.state_hash(), s.state_hash());
    assert_eq!(
        s.units.iter().map(cell).collect::<Vec<_>>(),
        [a, a, a, b, b, single]
    );
    assert_eq!((s.units[5].x, s.units[5].y), centre(single));
    s.step(&[1, 2, 3].map(|id| order(id, (7, 6))));
    let start = (s.units[0].x, s.units[0].y);
    settle(&mut s, &[Command::Stop { id: 1 }, order(2, (19, 5))]);
    assert_eq!((s.units[0].x, s.units[0].y), start);
    assert_eq!(cell(&s.units[1]), (19, 5));
    assert_eq!(cell(&s.units[2]), (7, 6));
}

#[test]
fn full_and_partial_destinations_skip_obstacles_and_respect_player_sight() {
    let goal = (15, 14);
    let mut s = party(&[((8, 11), 3), (goal, 2)]);
    let orders = [1, 2, 3].map(|id| order(id, goal));
    let grid = s.terrain.as_mut().unwrap();
    grid.set_building(15, 13, 1, 1, true);
    grid.cell_mut(16, 14).unwrap().ground = crate::terrain::Ground::Water;
    unit(&mut s, Loco::Track, centre((15, 15)));
    let e = unit(&mut s, Loco::Foot, infantry_positions((14, 14))[1]);
    s.step(&[Command::AssignOwner {
        id: e,
        owner: crate::OWNER_ENEMY,
    }]);
    settle(&mut s, &orders);
    assert_eq!(positions(&s).len(), 5);
    assert_eq!(s.units.iter().filter(|u| cell(u) == goal).count(), 3);
    for u in &s.units[..3] {
        assert!(![(15, 13), (16, 14), (15, 15), (14, 14)].contains(&cell(u)));
    }
    let mut visible = party(&[((8, 11), 3)]);
    visible.enable_exploration(vec![1]);
    let mut hidden = visible.clone();
    let e = unit(&mut hidden, Loco::Track, centre(goal));
    hidden.step(&[Command::AssignOwner {
        id: e,
        owner: crate::OWNER_ENEMY,
    }]);
    for s in [&mut visible, &mut hidden] {
        s.step_with_player_sight(&orders, PlayerSight::Current);
    }
    for (a, b) in visible.units.iter().zip(&hidden.units) {
        assert_eq!(a.target, b.target);
    }
    settle(&mut hidden, &[]);
    assert!(hidden.units[..3].iter().all(|u| cell(u) != goal));
}

#[test]
fn converging_walkers_wait_for_each_other_to_finish_the_last_step() {
    let mut s = party(&[((10, 8), 1), ((8, 10), 1), ((12, 10), 1)]);
    let goal = (10, 10);
    let orders = [1, 2, 3].map(|id| {
        let (x, y) = infantry_positions(goal)[id as usize - 1];
        Command::Move { id, x, y }
    });
    settle(&mut s, &orders);
    assert_eq!(positions(&s), infantry_positions(goal).into());
}

#[test]
fn separated_pairs_keep_a_three_tile_span_on_a_second_order() {
    let mut s = party(&[((6, 10), 2), ((10, 10), 2)]);
    for dest in [(12, 14), (8, 17)] {
        settle(&mut s, &[1, 2, 3, 4].map(|id| order(id, dest)));
        let (x, y) = dest;
        let mut cells = s.units.iter().map(cell).collect::<Vec<_>>();
        cells.sort();
        assert_eq!(cells, [(x - 1, y), (x - 1, y), (x, y), (x + 1, y)]);
        assert_eq!(positions(&s).len(), 4);
    }
}

#[test]
fn orders_avoid_a_full_tile_without_displacing_its_occupants() {
    let goal = (12, 13);
    let mut s = party(&[((8, 10), 3), (goal, 3)]);
    let occupants = s.units[3..].to_vec();
    settle(&mut s, &[1, 2, 3].map(|id| order(id, goal)));
    assert_eq!(&s.units[3..], occupants);
    assert_eq!(positions(&s).len(), 6);
    assert!(s.units[..3].iter().all(|u| cell(u) != goal));
    assert_eq!(cell(&s.units[0]), cell(&s.units[1]));
    assert_eq!(cell(&s.units[1]), cell(&s.units[2]));
}

#[test]
fn group_orders_leave_other_owners_and_older_centre_moves_alone() {
    let mut s = party(&[((5, 10), 3)]);
    let dest = (12, 13);
    let orders = [1, 2, 3].map(|id| order(id, dest));
    let mut old = s.clone();
    old.set_vehicle_turn_rates(Some(vec![0]));
    old.step(&orders);
    assert!(old.units.iter().all(|u| u.target == Some(centre(dest))));
    s.step(&[Command::AssignOwner {
        id: 3,
        owner: crate::OWNER_ENEMY,
    }]);
    s.step(&orders);
    assert_eq!(s.units[2].target, Some(centre(dest)));
    assert!(s.units[..2]
        .iter()
        .all(|u| infantry_positions(dest).contains(&u.target.unwrap())));
}

#[test]
fn a_water_click_shares_the_accessible_bank_without_crossing_it() {
    let mut s = party(&[((6, 8), 3)]);
    for y in 0..26 {
        s.terrain.as_mut().unwrap().cell_mut(10, y).unwrap().ground = crate::terrain::Ground::Water;
    }
    let goal = (10, 8);
    let (x, y) = centre(goal);
    assert!(s.can_move_to(1, x, y));
    settle(&mut s, &[1, 2, 3].map(|id| order(id, goal)));
    assert_eq!(positions(&s), infantry_positions((9, 7)).into());
}

#[test]
fn separate_orders_keep_an_incoming_vehicles_stop_clear() {
    let goal = (12, 13);
    let mut s = party(&[((10, 13), 3)]);
    let truck = unit(&mut s, Loco::Track, centre((21, 13)));
    s.step(&[order(truck, goal)]);
    assert_eq!(s.units[3].target, Some(centre(goal)));
    settle(&mut s, &[1, 2, 3].map(|id| order(id, goal)));
    assert_eq!(cell(&s.units[3]), goal);
    assert!(s.units[..3].iter().all(|u| cell(u) != goal));
    assert_eq!(positions(&s).len(), 3);
}

#[test]
fn a_cancelled_or_rival_move_does_not_reserve_the_players_destination() {
    let goal = (12, 13);
    let mut s = party(&[((10, 13), 3)]);
    let truck = unit(&mut s, Loco::Track, centre((21, 13)));
    s.step(&[order(truck, goal)]);
    for cmd in [
        Command::Stop { id: truck },
        order(truck, (18, 15)),
        Command::AssignOwner {
            id: truck,
            owner: crate::OWNER_ENEMY,
        },
    ] {
        let mut trial = s.clone();
        trial.step(&[cmd]);
        trial.step(&[1, 2, 3].map(|id| order(id, goal)));
        for u in &trial.units[..3] {
            assert!(infantry_positions(goal).contains(&u.target.unwrap()));
        }
    }
}

#[test]
fn only_an_incoming_friendly_foot_position_can_share_a_stop() {
    let goal = (12, 13);
    let [first, second, third] = infantry_positions(goal);
    for (loco, pos, expected) in [
        (Loco::Foot, first, Some([true, false, false])),
        (Loco::Track, first, None),
        (Loco::Foot, centre(goal), None),
        (Loco::Fly, centre(goal), Some([false; 3])),
    ] {
        let mut s = party(&[((10, 13), 2)]);
        let id = unit(&mut s, loco, centre((21, 13)));
        s.step(&[Command::Move {
            id,
            x: pos.0,
            y: pos.1,
        }]);
        assert_eq!(s.infantry_places_taken(OWNER_PLAYER, goal), expected);
        assert_eq!(
            s.infantry_places_taken(crate::OWNER_ENEMY, goal),
            Some([false; 3])
        );
        if loco == Loco::Foot && pos == first {
            settle(&mut s, &[1, 2].map(|id| order(id, goal)));
            assert_eq!(positions(&s), [first, second, third].into());
        }
    }
}

#[test]
fn a_blocked_group_shares_one_search_before_and_after_reload() {
    let mut sim = party(&[((4, 7), 3), ((8, 14), 3), ((20, 10), 1)]);
    let flyer = unit(&mut sim, Loco::Fly, centre((6, 10)));
    for y in 0..26 {
        sim.terrain
            .as_mut()
            .unwrap()
            .cell_mut(12, y)
            .unwrap()
            .ground = crate::terrain::Ground::Cliff;
    }
    let (x, y) = centre((18, 10));
    let saved = sim.save_bytes().unwrap();
    for state in [&sim, &Sim::from_save_bytes(&saved).unwrap()] {
        let routes = state.player_routes(PlayerSight::Current);
        let before = crate::path::SEARCHES.get();
        for id in 1..=6 {
            assert!(!routes.can_move_to(id, x, y));
        }
        assert_eq!(
            crate::path::SEARCHES.get() - before,
            1,
            "blocked searches at tick {}",
            state.tick()
        );
        assert!(routes.can_move_to(7, x, y));
        assert!(routes.can_move_to(flyer, x, y));
        let (near_x, near_y) = centre((9, 10));
        assert!(routes.can_move_to(1, near_x, near_y));
        assert_eq!(state.save_bytes().unwrap(), saved);
    }
    sim.terrain
        .as_mut()
        .unwrap()
        .cell_mut(12, 10)
        .unwrap()
        .ground = crate::terrain::Ground::Clear;
    assert!(sim.player_routes(PlayerSight::Current).can_move_to(1, x, y));
}

#[test]
fn a_group_can_share_the_long_detour_through_one_opening() {
    let mut sim = party(&[((4, 7), 3), ((5, 8), 3)]);
    for y in 0..25 {
        sim.terrain
            .as_mut()
            .unwrap()
            .cell_mut(12, y)
            .unwrap()
            .ground = crate::terrain::Ground::Cliff;
    }
    let (x, y) = centre((18, 10));
    let saved = sim.save_bytes().unwrap();
    for state in [&sim, &Sim::from_save_bytes(&saved).unwrap()] {
        let routes = state.player_routes(PlayerSight::Current);
        let before = crate::path::SEARCHES.get();
        for id in 1..=6 {
            assert!(routes.can_move_to(id, x, y));
        }
        assert_eq!(
            crate::path::SEARCHES.get() - before,
            1,
            "detour searches at tick {}",
            state.tick()
        );
        assert_eq!(state.save_bytes().unwrap(), saved);
    }
}

#[test]
fn a_blocked_preview_cannot_hide_an_approach_to_enclosed_ground() {
    let mut sim = party(&[((4, 7), 1), ((5, 7), 1)]);
    sim.step(&[Command::AssignOwner {
        id: 1,
        owner: crate::OWNER_ENEMY,
    }]);
    sim.terrain
        .as_mut()
        .unwrap()
        .set_building(12, 0, 1, 26, true);
    let (x, y) = centre((18, 10));
    let routes = sim.player_routes(PlayerSight::Current);
    assert!(!routes.can_move_to(1, x, y));
    assert!(routes.can_move_to(2, x, y));
}

fn convoy(cliff: bool) -> (Sim, Vec<Command>) {
    use crate::terrain::Ground;
    let mut grid = TerrainGrid::new(0, 0, 128, 128);
    if cliff {
        for y in 0..127 {
            grid.cell_mut(64, y).unwrap().ground = Ground::Cliff;
        }
    }
    ground_order(grid, |_| Loco::Track)
}

fn ground_order(grid: TerrainGrid, movement: impl Fn(u16) -> Loco) -> (Sim, Vec<Command>) {
    let goal = (68, 64);
    let mut sim = Sim::new(42);
    sim.set_field_timing(vec![5]);
    let mut spawn = Vec::new();
    let mut orders = Vec::new();
    for i in 0..32u16 {
        let id = u32::from(i) + 1;
        let start = (54 + i % 8, 62 + i / 8);
        let (x, y) = centre(start);
        spawn.extend([
            Command::Spawn {
                kind: 0,
                x,
                y,
                loco: movement(i),
                speed: Fix::from_raw(179),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing { id, facing: 64 },
        ]);
        orders.push(order(id, goal));
    }
    sim.set_terrain(grid);
    sim.step(&spawn);
    (sim, orders)
}

#[test]
fn a_long_group_detour_keeps_each_vehicles_route_on_the_order_tick() {
    use crate::path::{find_path, INITIALISED_CELLS};

    let (mut sim, orders) = convoy(true);
    let expected: Vec<_> = sim
        .units
        .iter()
        .map(|u| {
            let path = find_path(sim.terrain().unwrap(), Loco::Track, cell(u), (68, 64)).unwrap();
            assert!(path.contains(&(64, 127)));
            path
        })
        .collect();
    let mut loaded = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for run in [&mut sim, &mut loaded] {
        let before = INITIALISED_CELLS.get();
        run.step(&orders);
        let records = INITIALISED_CELLS.get() - before;
        assert_eq!(run.tick(), 2);
        for (unit, path) in run.units().iter().zip(&expected) {
            assert_eq!(&unit.path, path, "vehicle {}", unit.id);
        }
        assert!(
            records < 128 * 128 * 8,
            "tick 2 initialised {records} route records"
        );
    }
    assert_eq!(sim.save_bytes().unwrap(), loaded.save_bytes().unwrap());
}

#[test]
fn failed_group_moves_only_reject_the_disconnected_bank_for_one_tick() {
    use crate::path::SEARCHES;
    let mut grid = TerrainGrid::new(0, 0, 32, 32);
    for y in 0..32 {
        grid.cell_mut(16, y).unwrap().ground = crate::terrain::Ground::Cliff;
    }
    let mut sim = Sim::new(42);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    let goal = (21, 16);
    let mut orders = Vec::new();
    for x in [14, 13, 18, 12, 11, 10] {
        let id = unit(&mut sim, Loco::Track, centre((x, 16)));
        orders.push(order(id, goal));
    }
    let mut loaded = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for run in [&mut sim, &mut loaded] {
        let before = SEARCHES.get();
        run.step(&orders);
        let searches = SEARCHES.get() - before;
        for u in run.units() {
            if u.id == 3 {
                assert_eq!(u.path.back(), Some(&goal));
            } else {
                assert!(u.path.is_empty() && u.target.is_none());
            }
        }
        assert!(searches <= 5, "{searches} searches for six orders");
        run.terrain
            .as_mut()
            .unwrap()
            .cell_mut(16, 22)
            .unwrap()
            .ground = crate::terrain::Ground::Clear;
        run.step(&orders);
        assert!(run.units()[0].path.contains(&(16, 22)));
    }
    assert_eq!(sim.save_bytes().unwrap(), loaded.save_bytes().unwrap());
}
