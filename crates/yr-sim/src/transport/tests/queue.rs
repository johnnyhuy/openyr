use super::*;

fn entry_count(s: &Sim) -> usize {
    s.events()
        .iter()
        .filter(|e| matches!(e, Event::Passenger { entered: true, .. }))
        .count()
}

#[test]
fn a_stationary_waiter_follows_the_carrier_cell_across_a_save() {
    let mut s = one_seat();
    let first = spawn(&mut s, 1, (1, 10));
    let next = spawn(&mut s, 1, (10, 9));
    s.step(&[board(first), board(next)]);
    s.step(&[travel(1, (11, 10))]);
    assert_eq!(s.tick(), 5);
    assert_eq!(s.transports.orders[&next].goal, (10, 10));
    s.step(&[]);
    let mut copy = resume(&s);
    for sim in [&mut s, &mut copy] {
        assert_eq!(sim.tick(), 6);
        assert_eq!(cell(&sim.units[0]), (11, 10));
        let waiter = sim.ground_unit(next).unwrap();
        assert_eq!((waiter.x, waiter.y), centre((10, 9)));
        assert!(sim.transports.orders[&next].waiting);
        assert_eq!(entry_count(sim), 0);
        assert_eq!(sim.transports.orders[&next].goal, (11, 10));
        let mut stale = sim.clone();
        stale.transports.orders.get_mut(&next).unwrap().goal = (10, 10);
        assert!(stale.save_bytes().is_err());
        sim.step(&[Command::Stop { id: first }]);
        assert_eq!(sim.passengers(1)[0].id, next);
        assert_eq!(entry_count(sim), 1);
        assert!(sim.transports.orders.is_empty());
    }
    assert_eq!(s.save_bytes().unwrap(), copy.save_bytes().unwrap());
}

#[test]
fn a_reserved_passenger_walks_around_the_waiter_after_reload() {
    for nearer_first in [false, true] {
        let mut s = one_seat();
        let mut starts = [(2, 10), (6, 10)];
        if nearer_first {
            starts.reverse();
        }
        let mut ids = starts.map(|p| spawn(&mut s, 1, p));
        if nearer_first {
            ids.reverse();
        }
        let [first, next] = ids;
        s.step(&[board(first), board(next)]);
        while s.tick() < 20 {
            s.step(&[]);
        }
        assert_eq!(cell(s.ground_unit(next).unwrap()), (9, 10));
        assert_eq!(s.ground_unit(first).unwrap().path.back(), Some(&(9, 10)));
        assert!(s.transports.orders[&next].waiting);
        assert_eq!(entry_count(&s), 0);
        let mut copy = resume(&s);
        while s.tick() < 44 {
            s.step(&[]);
            copy.step(&[board(next), board(first)]);
            assert_eq!(s.state_hash(), copy.state_hash());
            if let Some(u) = s.ground_unit(first) {
                assert_ne!(cell(u), (9, 10));
                assert_eq!(entry_count(&s), 0);
            }
        }
        assert_eq!(
            s.passengers(1).iter().map(|u| u.id).collect::<Vec<_>>(),
            [first]
        );
        assert_eq!(entry_count(&s), 1);
        assert_eq!(s.events(), copy.events());
        assert!(s.transports.orders.is_empty());
        assert!(s.ground_unit(next).unwrap().target.is_none());
        resume(&s);
    }
}

#[test]
fn a_blocked_reservation_survives_until_an_approach_opens() {
    let mut s = one_seat();
    let first = spawn(&mut s, 1, (2, 10));
    let next = spawn(&mut s, 1, (6, 10));
    s.step(&[board(first), board(next)]);
    let gap = spawn(&mut s, 1, (9, 9));
    for p in [(9, 11), (10, 9), (10, 11), (11, 9), (11, 10), (11, 11)] {
        spawn(&mut s, 1, p);
    }
    let searches = path::SEARCHES.get();
    while s.tick() < 45 {
        s.step(&[]);
    }
    assert_eq!(path::SEARCHES.get(), searches, "all approaches occupied");
    assert!(s.passengers(1).is_empty());
    assert_eq!(entry_count(&s), 0);
    assert!(!s.transports.orders[&first].waiting);
    assert!(s.transports.orders[&next].waiting);
    assert_eq!(cell(s.ground_unit(first).unwrap()), (8, 10));
    let mut copy = resume(&s);
    for sim in [&mut s, &mut copy] {
        let searches = path::SEARCHES.get();
        sim.step(&[Command::Remove { id: gap }]);
        for _ in 0..crate::BLOCKED_REPLAN_TICKS + 8 {
            sim.step(&[]);
        }
        assert_eq!(sim.passengers(1).first().map(|u| u.id), Some(first));
        assert_eq!(path::SEARCHES.get(), searches + 1);
        assert_eq!(entry_count(sim), 1);
        assert_eq!(cell(sim.ground_unit(next).unwrap()), (9, 10));
    }
    assert_eq!(s.save_bytes().unwrap(), copy.save_bytes().unwrap());
}

#[test]
fn a_sealed_carrier_skips_route_search_for_previews_and_orders() {
    let mut s = one_seat();
    let first = spawn(&mut s, 1, (2, 10));
    let block = spawn(&mut s, 1, (9, 10));
    // The diagonals are empty, but a wall blocks each corner.
    for (x, y) in [(10, 9), (11, 10), (10, 11)] {
        s.terrain.as_mut().unwrap().set_building(x, y, 1, 1, true);
    }
    let preview = |sim: &Sim| sim.boarding_group(&sim.units[0], sim.ground_unit(first).into_iter());
    let searches = path::SEARCHES.get();
    assert!(preview(&s).is_empty());
    s.step(&[board(first)]);
    assert!(s.transports.orders.is_empty());
    assert_eq!(path::SEARCHES.get(), searches);
    s.step(&[Command::Remove { id: block }]);
    assert_eq!(preview(&s), [first]);
    s.step(&[board(first)]);
    assert_eq!(path::SEARCHES.get(), searches + 2);
    assert_eq!(s.ground_unit(first).unwrap().path.back(), Some(&(9, 10)));
}
