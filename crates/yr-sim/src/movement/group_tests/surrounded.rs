use super::*;
use crate::{BLOCKED_REPLAN_TICKS, OWNER_ENEMY};

#[test]
fn the_last_walker_finishes_a_detour_beside_a_surrounded_place() {
    let (mut s, orders) = detours::formation(false);
    s.step(&orders);
    while s.tick() < 1080 {
        s.step(&[]);
    }
    let walker = &s.units[12];
    assert_eq!(cell(walker), (68, 67));
    assert_eq!(walker.target, Some(infantry_positions((68, 64))[0]));
    assert_eq!(walker.blocked, BLOCKED_REPLAN_TICKS - 1);
    assert_eq!(walker.path.len(), 3);

    let mut loaded = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    let places = infantry_positions((68, 66));
    for tick in 1081..=1200 {
        s.step(&[]);
        loaded.step(&[]);
        assert_eq!(s.state_hash(), loaded.state_hash(), "tick {tick}");
        let walker = &s.units[12];
        if tick == 1081 {
            assert_eq!(walker.target, Some(places[1]), "unit 13 at tick {tick}");
            assert_eq!(walker.path, [(68, 66)]);
        }
        if tick == 1087 {
            assert_eq!((walker.x, walker.y), places[1]);
            assert!(walker.target.is_none());
        }
    }
    assert_eq!(positions(&s).len(), 32);
    assert!(s.units.iter().all(|u| {
        u.target.is_none()
            && u.path.is_empty()
            && u.blocked == 0
            && infantry_positions(cell(u)).contains(&(u.x, u.y))
    }));
    assert_eq!(s.save_bytes().unwrap(), loaded.save_bytes().unwrap());
}

const GOAL: Tile = (12, 12);
const SOUTH: Tile = (12, 13);

fn ring(south: Loco) -> (Sim, u32) {
    let mut s = party(&[]);
    for (dx, dy) in crate::path::DIRS {
        let p = ((12 + dx) as u16, (12 + dy) as u16);
        if p == SOUTH && south == Loco::Track {
            unit(&mut s, south, centre(p));
        } else {
            unit(&mut s, Loco::Foot, infantry_positions(p)[0]);
        }
    }
    let id = unit(&mut s, Loco::Foot, centre((12, 14)));
    (s, id)
}

fn place(id: u32, p: Tile, index: usize) -> Command {
    let (x, y) = infantry_positions(p)[index];
    Command::Move { id, x, y }
}

fn replan(s: &mut Sim, orders: &[Command]) {
    s.step(orders);
    for _ in 1..BLOCKED_REPLAN_TICKS {
        s.step(&[]);
    }
}

#[test]
fn a_walker_leaves_the_incoming_walkers_place_free() {
    let (mut s, id) = ring(Loco::Foot);
    let other = unit(&mut s, Loco::Foot, centre((14, 19)));
    let mut reversed = s.clone();
    let mut orders = [place(id, GOAL, 0), place(other, SOUTH, 1)];
    replan(&mut s, &orders);
    orders.reverse();
    replan(&mut reversed, &orders);
    let places = infantry_positions(SOUTH);
    assert_eq!(s.units[8].target, Some(places[2]));
    assert_eq!(s.units[9].target, Some(places[1]));
    for _ in 0..80 {
        s.step(&[]);
        reversed.step(&[]);
        assert_eq!(s.state_hash(), reversed.state_hash());
    }
    let arrived: BTreeSet<_> = s
        .units
        .iter()
        .filter(|u| cell(u) == SOUTH)
        .map(|u| (u.x, u.y))
        .collect();
    assert_eq!(arrived, places.into());
    assert!(s.units.iter().all(|u| u.target.is_none()));
}

#[test]
fn an_infantry_queue_can_wait_for_the_last_approach_to_clear() {
    let (mut s, id) = ring(Loco::Foot);
    s.units[0].speed = Fix::from_raw(16);
    replan(&mut s, &[order(1, (12, 9)), place(id, GOAL, 0)]);
    let goal = infantry_positions(GOAL)[0];
    assert_eq!(cell(&s.units[0]), (12, 11));
    assert_eq!(s.units[8].target, Some(goal));
    for _ in 0..200 {
        s.step(&[]);
    }
    let u = &s.units[8];
    assert_eq!((u.x, u.y), goal);
    assert!(u.target.is_none());
}

#[test]
fn only_friendly_formation_stops_can_redirect_an_ordinary_walk() {
    let (mut s, id) = ring(Loco::Foot);
    let mut rivals = s.clone();
    rivals.step(&[Command::AssignOwner {
        id: 1,
        owner: OWNER_ENEMY,
    }]);
    replan(&mut rivals, &[place(id, GOAL, 0)]);
    let (x, y) = infantry_positions(GOAL)[0];
    assert_eq!(rivals.units[8].target, Some((x, y)));
    let mut guard = s.clone();
    replan(&mut guard, &[Command::AttackMove { id, x, y }]);
    assert_eq!(guard.units[8].target, Some((x, y)));
    assert_eq!(guard.units[8].guard, Some((x, y)));
    replan(&mut s, &[order(id, GOAL)]);
    assert_eq!(s.units[8].target, Some(centre(GOAL)));
}

#[test]
fn a_walker_can_finish_beside_a_parked_vehicle_without_sharing_its_cell() {
    let (mut s, id) = ring(Loco::Track);
    replan(&mut s, &[place(id, GOAL, 0)]);
    for _ in 0..30 {
        s.step(&[]);
        assert_eq!(s.units.iter().filter(|u| cell(u) == SOUTH).count(), 1);
    }
    let u = &s.units[8];
    assert!(u.target.is_none());
    assert_ne!(cell(u), GOAL);
    assert_eq!(s.units.iter().filter(|v| cell(v) == cell(u)).count(), 2);
    assert_eq!(positions(&s).len(), 8);
}
