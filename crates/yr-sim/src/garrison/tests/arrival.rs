use super::*;
use std::collections::BTreeSet;

fn site(capacity: u8) -> Sim {
    let mut s = house(capacity, OWNER_NEUTRAL);
    s.configure_infantry_movement(Decimal::ONE);
    s
}

#[test]
fn a_later_order_can_reach_the_last_place_first() {
    let mut s = site(1);
    let far = spawn(&mut s, (1, 8), 1, OWNER_PLAYER);
    let near = spawn(&mut s, (8, 6), 1, OWNER_PLAYER);
    step_across_save(&mut s, &[enter(far)]);
    assert!(s.can_enter(&s.units[1], &s.buildings[0]));
    step_across_save(&mut s, &[enter(near)]);
    assert_eq!(s.garrisons.orders.len(), 2);
    let mut cancelled = s.clone();
    let mut redirected = s.clone();
    let (x, y) = centre((9, 3));
    step_across_save(&mut redirected, &[Command::Move { id: near, x, y }]);
    step_across_save(&mut cancelled, &[Command::Stop { id: near }]);
    for _ in 0..48 {
        step_across_save(&mut s, &[]);
        step_across_save(&mut cancelled, &[]);
        step_across_save(&mut redirected, &[]);
    }
    assert_eq!(s.occupants(1)[0].id, near);
    assert_eq!(cancelled.occupants(1)[0].id, far);
    assert_eq!(redirected.occupants(1)[0].id, far);
    assert_eq!((redirected.units[0].x, redirected.units[0].y), (x, y));
    assert!(s.garrisons.orders.is_empty());
    assert_eq!(s.units[0].id, far);
    assert_eq!(cell(&s.units[0]), (7, 8));
    assert!(s.units[0].target.is_none());
}

#[test]
fn a_full_office_keeps_the_remaining_walkers_outside() {
    for narrow in [false, true] {
        let mut s = site(2);
        if narrow {
            let g = s.terrain.as_mut().unwrap();
            g.set_building(7, 7, 4, 4, true);
            g.set_building(7, 8, 1, 1, false);
        }
        let ids = [
            (5, 8),
            (5, 9),
            (4, 7),
            (4, 10),
            (2, 8),
            (2, 9),
            (1, 7),
            (1, 10),
        ]
        .map(|p| spawn(&mut s, p, 1, OWNER_PLAYER));
        step_across_save(&mut s, &ids.map(enter));
        assert_eq!(s.garrisons.orders.len(), 8);
        let mut repeat = s.clone();
        step_across_save(&mut repeat, &ids.map(enter));
        step_across_save(&mut s, &[]);
        assert_eq!(repeat.state_hash(), s.state_hash());
        for _ in 0..90 {
            step_across_save(&mut s, &[]);
            assert!(s.occupants(1).len() <= 2);
        }
        assert_eq!(s.occupants(1).len(), 2);
        assert!(s.garrisons.orders.is_empty());
        let mut positions = BTreeSet::new();
        for u in s.units() {
            assert!(
                u.target.is_none() && u.path.is_empty(),
                "walk in progress {:?}",
                (u.id, cell(u), u.target, &u.path)
            );
            assert!(cell(u).0 >= 6, "stopped short {:?}", (u.id, cell(u)));
            assert!(s
                .terrain()
                .unwrap()
                .passable(Loco::Foot, cell(u).0, cell(u).1));
            assert!(positions.insert((u.x, u.y)));
        }
        assert_eq!(positions.len(), 6);
    }
}

#[test]
fn approaching_a_full_site_cannot_create_a_waiting_list_in_a_save() {
    let mut s = site(1);
    let next = spawn(&mut s, (1, 8), 1, OWNER_PLAYER);
    let first = spawn(&mut s, (7, 8), 1, OWNER_PLAYER);
    step_across_save(&mut s, &[enter(next), enter(first)]);
    assert_eq!(s.occupants(1)[0].id, first);
    assert!(s.garrisons.orders.is_empty());
    assert!(s.units[0].target.is_some());
    let mut forged = s.clone();
    forged.garrisons.orders.insert(next, 1);
    assert!(forged.save_bytes().is_err());
    // A free place later on needs a fresh order.
    step_across_save(&mut s, &[LEAVE]);
    for _ in 0..40 {
        s.step(&[]);
    }
    assert!(s.occupants(1).is_empty());
    step_across_save(&mut s, &[enter(next)]);
    assert_eq!(s.occupants(1)[0].id, next);
}

#[test]
fn bunkers_and_older_orders_still_reserve_the_last_place() {
    for bunker in [true, false] {
        let mut s = site(1);
        if bunker {
            s.garrisons.types[0] = GarrisonType::Bunker(1);
        } else {
            s.vehicle_turn_rates = None;
        }
        let first = spawn(&mut s, (1, 8), 1, OWNER_PLAYER);
        let spare = spawn(&mut s, (5, 6), 1, OWNER_PLAYER);
        step_across_save(&mut s, &[enter(first), enter(spare)]);
        assert_eq!(s.garrisons.orders, [(first, 1)].into());
        assert_eq!(s.free_garrison_slots(&s.buildings[0]), 0);
        assert!(!s.can_enter(&s.units[1], &s.buildings[0]));
        s.units[1].target = Some(centre((8, 7)));
        s.garrisons.orders.insert(spare, 1);
        assert!(s.save_bytes().is_err());
    }
}

#[test]
fn an_accompanying_vehicle_leaves_a_single_entrance_clear() {
    let mut s = site(2);
    let grid = s.terrain.as_mut().unwrap();
    grid.set_building(7, 7, 4, 4, true);
    grid.set_building(7, 8, 1, 1, false);
    let a = spawn(&mut s, (2, 8), 1, OWNER_PLAYER);
    let b = spawn(&mut s, (2, 9), 1, OWNER_PLAYER);
    let car = spawn(&mut s, (2, 5), 2, OWNER_PLAYER);
    s.units[2].loco = Loco::Track;
    let orders = s
        .routes()
        .garrison_group(&s.buildings[0], &[a, b, car].into())
        .unwrap();
    assert!(
        matches!(orders.as_slice(),[Command::EnterBuilding{..},Command::EnterBuilding{..},Command::Move{id,..}] if *id == car)
    );
    step_across_save(&mut s, &orders);
    for _ in 0..64 {
        step_across_save(&mut s, &[]);
    }
    assert_eq!(s.occupants(1).len(), 2);
    assert_eq!(s.units[0].id, car);
    assert!(s.units[0].target.is_none());
    assert_eq!(cell(&s.units[0]).0, 6);
    assert_ne!(cell(&s.units[0]), (6, 8));
}
