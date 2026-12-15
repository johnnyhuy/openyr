use super::*;
use crate::{Command, TerrainGrid, OWNER_ENEMY};

fn scene() -> Sim {
    let mut s = Sim::new(42);
    s.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    s.set_field_timing(vec![0; 4]);
    s.transports.rules = Some(TransportRules {
        carriers: [(
            0,
            Seats {
                capacity: 3,
                limit: 2,
            },
        )]
        .into(),
        sizes: [(1, 1), (2, 2), (3, 3)].into(),
    });
    spawn(&mut s, 0, (10, 10));
    s
}

fn spawn(s: &mut Sim, kind: u16, p: Cell) -> u32 {
    let id = s.next_id_peek();
    let (x, y) = centre(p);
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: if kind == 0 { Loco::Track } else { Loco::Foot },
            speed: Fix::ONE,
            hp: 80,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitHealth { id, health: 128 },
    ]);
    id
}
fn board(id: u32) -> Command {
    Command::Board { id, carrier: 1 }
}
fn travel(id: u32, dest: Cell) -> Command {
    let (x, y) = centre(dest);
    Command::Move { id, x, y }
}
const UNLOAD: Command = Command::Unload { id: 1 };
fn resume(s: &Sim) -> Sim {
    let bytes = s.save_bytes().unwrap();
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), s.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy
}

#[test]
fn follow_moving_carrier_and_resume_with_health_and_ordered_ids() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (2, 9));
    let b = spawn(&mut s, 2, (2, 11));
    let extra = spawn(&mut s, 1, (1, 14));
    s.step(&[
        board(a),
        board(a),
        board(b),
        board(extra),
        travel(1, (14, 10)),
    ]);
    assert_eq!(s.free_seats(&s.units[0]), 0);
    assert!(s.ground_unit(extra).unwrap().target.is_none());
    assert_eq!(s.transports.orders.len(), 2);
    let mut copy = resume(&s);
    for _ in 0..100 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.state_hash(), s.state_hash());
    }
    assert_eq!(cell(&s.units[0]), (14, 10));
    assert_eq!(s.passengers(1).len(), 2);
    assert!(s.target_pos(a).is_none() && s.target_pos(b).is_none());
    s.step(&[travel(1, (19, 10))]);
    let mut copy = resume(&s);
    for _ in 0..32 {
        s.step(&[]);
        copy.step(&[]);
    }
    s.step(&[UNLOAD]);
    copy.step(&[UNLOAD, UNLOAD]);
    assert_eq!(s.state_hash(), copy.state_hash());
    assert_eq!(s.passengers(1).len(), 1);
    assert!(s.transports.unloading.contains(&1));
    let mut copy = resume(&s);
    for _ in 0..16 {
        s.step(&[]);
        copy.step(&[UNLOAD]);
        assert_eq!(s.state_hash(), copy.state_hash());
    }
    assert_eq!(
        s.units.iter().map(|u| u.id).collect::<Vec<_>>(),
        [1, a, b, extra]
    );
    assert_ne!(cell(&s.units[1]), cell(&s.units[2]));
    for guest in &s.units[1..3] {
        assert_eq!((guest.hp, guest.max_hp), (40, 80));
        let (x, y) = cell(guest);
        assert_eq!(x.abs_diff(19).max(y.abs_diff(10)), 2);
        assert_eq!((guest.x, guest.y), centre((x, y)));
        assert!(guest.target.is_none());
    }
    assert!(s.passengers(1).is_empty());
    resume(&s);
}

#[test]
fn invalid_orders_preserve_routes_and_interruptions_release_space() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (2, 9));
    let large = spawn(&mut s, 3, (2, 10));
    let rival = spawn(&mut s, 0, (12, 3));
    s.step(&[
        Command::AssignOwner {
            id: rival,
            owner: OWNER_ENEMY,
        },
        board(a),
        travel(large, (3, 15)),
        board(large),
    ]);
    assert_eq!(s.ground_unit(large).unwrap().target, Some(centre((3, 15))));
    s.step(&[Command::Board {
        id: a,
        carrier: rival,
    }]);
    assert!(s.transports.reserved(a, 1));
    s.step(&[Command::Stop { id: a }]);
    assert_eq!(s.free_seats(&s.units[0]), 3);
    s.step(&[board(a), travel(a, (1, 6))]);
    assert!(s.transports.orders.is_empty());
    s.step(&[board(a), Command::Remove { id: 1 }]);
    assert!(s.transports.orders.is_empty());
    assert!(s.ground_unit(a).unwrap().target.is_none());
    resume(&s);
}

#[test]
fn passengers_wait_for_distinct_legal_exits() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (10, 9));
    let b = spawn(&mut s, 1, (10, 11));
    s.step(&[board(b), board(a)]);
    assert_eq!(s.passengers(1).len(), 2);
    let block = spawn(&mut s, 1, (10, 9));
    // The narrow opening ends at a wall. The first passenger must stay
    // on that one free cell until a different exit opens.
    for (x, y) in [(9, 10), (11, 10), (10, 11), (10, 8)] {
        s.terrain.as_mut().unwrap().set_building(x, y, 1, 1, true);
    }
    assert!(!s.can_unload(&s.units[0]));
    s.step(&[UNLOAD]);
    assert_eq!(s.passengers(1).len(), 2);
    assert!(!s
        .events()
        .iter()
        .any(|e| matches!(e, Event::Passenger { entered: false, .. })));
    s.step(&[Command::Remove { id: block }, UNLOAD]);
    assert_eq!(cell(s.ground_unit(a).unwrap()), (10, 9));
    assert_eq!(s.passengers(1)[0].id, b);
    for _ in 0..16 {
        s.step(&[]);
    }
    assert!(!s.transports.unloading.contains(&1));
    assert_eq!(s.passengers(1)[0].id, b);
    s.terrain
        .as_mut()
        .unwrap()
        .set_building(10, 11, 1, 1, false);
    s.step(&[UNLOAD]);
    assert_eq!(cell(s.ground_unit(b).unwrap()), (10, 11));
}

#[test]
fn carrier_loss_removes_only_passengers_and_cancels_incoming_walks() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (10, 9));
    let b = spawn(&mut s, 1, (1, 1));
    s.step(&[board(a), board(b)]);
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(s.events().contains(&Event::Died { id: a }));
    assert_eq!(s.units.len(), 1);
    assert!(s.ground_unit(b).unwrap().target.is_none());
    assert!(s.transports.inside.is_empty() && s.transports.orders.is_empty());
    resume(&s);
}

#[test]
fn saves_reject_duplicate_oversized_or_unattached_passengers_and_stale_orders() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (10, 9));
    let b = spawn(&mut s, 2, (2, 9));
    s.step(&[board(a), board(b)]);
    resume(&s);
    let reject = |bad: &Sim| {
        assert!(bad
            .save_bytes()
            .and_then(|bytes| Sim::from_save_bytes(&bytes))
            .is_err());
        assert_ne!(bad.state_hash(), s.state_hash());
    };
    let mut bad = s.clone();
    bad.transports.inside.get_mut(&1).unwrap()[0].id = b;
    reject(&bad);
    for k in [2, 3] {
        let mut bad = s.clone();
        bad.transports.inside.get_mut(&1).unwrap()[0].kind = k;
        reject(&bad);
    }
    let mut bad = s.clone();
    bad.transports.orders.get_mut(&b).unwrap().goal = (5, 5);
    reject(&bad);
    let mut bad = s.clone();
    bad.units.remove(0);
    reject(&bad);
    let mut bad = s.clone();
    bad.transports.rules = None;
    reject(&bad);
}

#[test]
fn a_new_building_or_transport_order_replaces_the_previous_reservation() {
    use crate::GarrisonType;
    let mut s = scene();
    s.configure_garrisons(vec![
        GarrisonType::Building(1),
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
    ]);
    let building = s.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 5,
        y: 16,
        w: 2,
        h: 2,
        hp: 80,
        armor: 0,
        power: 0,
        owner: crate::OWNER_NEUTRAL,
        role: Role::Combat,
    }]);
    let id = spawn(&mut s, 1, (2, 7));
    s.step(&[board(id), Command::EnterBuilding { id, building }]);
    assert_eq!(s.free_seats(&s.units[0]), 3);
    assert_eq!(s.garrisons.orders.get(&id), Some(&building));
    s.step(&[board(id)]);
    assert!(s.transports.reserved(id, 1));
    assert!(s.garrisons.orders.is_empty());
    resume(&s);
}

#[test]
fn older_matches_acquire_seats_without_changing_the_setup_fingerprint() {
    let s = scene();
    let mut old = s.clone();
    old.transports = Transports::default();
    assert_eq!(
        s.setup_fingerprint_bytes().unwrap(),
        old.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(s.state_hash(), old.state_hash());
    let mut copy = resume(&old);
    assert!(copy.restore_transports(s.transport_rules()));
    assert_eq!(copy.state_hash(), s.state_hash());
    assert!(!copy.restore_transports(None));
}

fn unloading_pair() -> (Sim, u32, u32) {
    let mut s = scene();
    let first = spawn(&mut s, 1, (10, 9));
    let last = spawn(&mut s, 1, (9, 10));
    s.step(&[board(first), board(last)]);
    s.drain_events();
    s.step(&[UNLOAD]);
    assert_eq!(s.passengers(1).len(), 1);
    assert_eq!(s.passengers(1)[0].id, last);
    let u = s.ground_unit(first).unwrap();
    assert!(u.disembarking() && !u.leaving_barracks());
    assert_eq!((u.x, u.y), centre((10, 10)));
    assert_eq!(cell(u), (10, 9));
    assert_eq!(
        s.events()
            .iter()
            .filter(|e| matches!(e, Event::Passenger { entered: false, .. }))
            .count(),
        1
    );
    (s, first, last)
}

#[test]
fn interruption_stops_the_queue_but_keeps_the_open_step() {
    for cmd in [
        Command::Stop { id: 1 },
        travel(1, (16, 10)),
        Command::Destroy { id: 1 },
    ] {
        let (mut s, first, last) = unloading_pair();
        s.step(&[cmd, Command::Stop { id: first }]);
        assert!(!s.transports.unloading.contains(&1));
        let u = s.ground_unit(first).unwrap();
        let (start, end) = (centre((10, 10)).1, centre((10, 9)).1);
        assert!(end < u.y && u.y < start);
        let mut copy = resume(&s);
        for _ in 0..16 {
            s.step(&[]);
            copy.step(&[]);
        }
        assert_eq!(s.state_hash(), copy.state_hash());
        assert_eq!(s.ground_unit(first).unwrap().y, end);
        assert!(!s.ground_unit(first).unwrap().disembarking());
        assert!(s.ground_unit(last).is_none());
        if matches!(cmd, Command::Destroy { .. }) {
            assert!(s.passengers(1).is_empty());
            assert!(s.events().contains(&Event::Died { id: last }));
            assert!(!s.events().contains(&Event::Died { id: first }));
        } else {
            assert_eq!(s.passengers(1)[0].id, last);
        }
    }
}

#[test]
fn valid_unload_releases_reservations_and_rejects_conflicting_orders() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (10, 9));
    let b = spawn(&mut s, 1, (9, 10));
    let walker = spawn(&mut s, 1, (1, 1));
    s.step(&[board(a), board(b), board(walker)]);
    assert!(s.transports.reserved(walker, 1));
    s.step(&[UNLOAD, board(walker)]);
    assert!(!s.transports.reserved(walker, 1));
    assert!(s.ground_unit(walker).unwrap().target.is_none());
    assert_eq!(s.passengers(1).len(), 1);
    s.step(&[Command::Destroy { id: a }]);
    assert!(s.ground_unit(b).unwrap().disembarking());
    assert!(s.passengers(1).is_empty());
    resume(&s);
}

#[test]
fn invalid_exit_and_queue_state_is_rejected() {
    let (s, first, _) = unloading_pair();
    let mut changed = s.clone();
    changed.transports.unloading.clear();
    assert_ne!(s.state_hash(), changed.state_hash());
    changed.transports.unloading.insert(first);
    assert!(changed.save_bytes().is_err());
    let mut bad = s.clone();
    bad.units[1].exit_from = Some(first);
    assert!(bad.save_bytes().is_err());
    bad.units[1].exit_from = Some(1);
    bad.units[1].landing = None;
    assert!(bad.save_bytes().is_err());
    let mut bad = s.clone();
    bad.units[0].target = Some(centre((12, 12)));
    assert!(bad.save_bytes().is_err());
}

#[test]
fn exits_start_at_the_carrier_position_between_cell_centres() {
    let mut s = scene();
    let id = spawn(&mut s, 1, (10, 9));
    s.step(&[board(id), travel(1, (10, 15))]);
    let pos = (s.units[0].x, s.units[0].y);
    assert_ne!(pos, centre(cell(&s.units[0])));
    s.step(&[UNLOAD]);
    let guest = s.ground_unit(id).unwrap();
    assert_eq!((guest.x, guest.y), pos);
    assert!(guest.disembarking());
    let mut restored = resume(&s);
    for _ in 0..8 {
        s.step(&[]);
        restored.step(&[]);
        assert_eq!(s.state_hash(), restored.state_hash());
    }
    assert!(!s.ground_unit(id).unwrap().disembarking());
}

#[test]
fn clear_exits_follow_the_carrier_for_two_cells() {
    for (heading, (dx, dy)) in path::DIRS.into_iter().enumerate() {
        let mut s = scene();
        let guest = spawn(&mut s, 1, (10, 9));
        s.step(&[board(guest)]);
        s.units[0].facing = (heading * 32) as u8;
        s.drain_events();
        let behind = |n| ((10 - n * dx) as u16, (10 - n * dy) as u16);
        s.step(&[UNLOAD]);
        let walker = s.ground_unit(guest).unwrap();
        assert_eq!(walker.landing, Some(behind(1)), "heading {heading}");
        assert_eq!(walker.target, Some(centre(behind(2))));
        assert_eq!(
            s.events()
                .iter()
                .filter(|e| matches!(e, Event::Passenger { entered: false, .. }))
                .count(),
            1
        );
        let mut copy = resume(&s);
        for _ in 0..20 {
            s.step(&[]);
            copy.step(&[]);
            assert_eq!(s.state_hash(), copy.state_hash());
        }
        let walker = s.ground_unit(guest).unwrap();
        assert_eq!((walker.x, walker.y), centre(behind(2)));
        assert!(walker.target.is_none() && !walker.disembarking());
    }
}

#[test]
fn the_follow_on_walk_yields_to_orders_and_occupied_ground() {
    for blocked in [true, false] {
        let mut s = scene();
        let guest = spawn(&mut s, 1, (11, 10));
        s.step(&[board(guest)]);
        s.step(&[UNLOAD]);
        assert_eq!(s.ground_unit(guest).unwrap().target, Some(centre((10, 8))));
        if blocked {
            spawn(&mut s, 1, (10, 8));
        } else {
            s.step(&[travel(guest, (14, 9))]);
        }
        let mut loaded = resume(&s);
        for _ in 0..32 {
            s.step(&[]);
            loaded.step(&[]);
            assert_eq!(s.state_hash(), loaded.state_hash());
        }
        let u = s.ground_unit(guest).unwrap();
        assert_eq!(cell(u), if blocked { (10, 9) } else { (14, 9) });
        assert!(u.target.is_none());
    }
}

#[test]
fn rear_search_checks_diagonal_corners_on_both_steps() {
    let mut s = scene();
    let guest = spawn(&mut s, 1, (11, 10));
    s.step(&[board(guest)]);
    s.units[0].facing = 96;
    let block = |s: &mut Sim, x, y| s.terrain.as_mut().unwrap().set_building(x, y, 1, 1, true);
    // A north-west step through a closed corner is illegal even if its
    // own destination is clear. North is the nearest opening.
    block(&mut s, 9, 10);
    assert_eq!(s.exit(&s.units[0], s.units[0].facing).unwrap().0, (10, 9));
    s.terrain.as_mut().unwrap().set_building(9, 10, 1, 1, false);
    block(&mut s, 8, 9);
    s.step(&[UNLOAD]);
    let walker = s.ground_unit(guest).unwrap();
    assert_eq!(walker.landing, Some((9, 9)));
    assert!(walker.target.is_none());
}

#[test]
fn the_exit_turn_continues_after_release_and_round_trips_on_both_sides() {
    let mut s = scene();
    s.set_field_timing(vec![5, 0, 0, 0]);
    let guest = spawn(&mut s, 1, (11, 10));
    s.step(&[board(guest), Command::SetMapUnitFacing { id: 1, facing: 0 }]);
    s.drain_events();
    for n in 1..=8 {
        let mut copy = resume(&s);
        s.step(&[UNLOAD, UNLOAD]);
        copy.step(if n == 1 { &[UNLOAD] } else { &[] });
        assert_eq!(copy.state_hash(), s.state_hash());
        assert_eq!(s.units[0].facing, n * 4);
        assert_eq!(s.passengers(1).len(), usize::from(n < 4));
        assert_eq!(s.transports.exit_turns.contains(&1), n < 8);
        let releases = s
            .drain_events()
            .into_iter()
            .filter(|e| matches!(e, Event::Passenger { entered: false, .. }))
            .count();
        assert_eq!(releases, usize::from(n == 4));
        if n == 4 {
            assert_eq!(s.ground_unit(guest).unwrap().landing, Some((10, 11)));
        }
        if n == 2 || n == 5 {
            let mut stopped = resume(&s);
            stopped.step(&[Command::Stop { id: 1 }]);
            assert!(stopped.transports.exit_turns.is_empty());
            assert!(stopped.transports.unloading.is_empty());
            assert_eq!(stopped.units[0].facing, n * 4);
            assert_eq!(stopped.passengers(1).len(), usize::from(n < 4));
            resume(&stopped);
            let mut lost = s.clone();
            lost.step(&[Command::Destroy { id: 1 }]);
            assert!(lost.transports.exit_turns.is_empty());
            assert_eq!(lost.ground_unit(guest).is_some(), n >= 4);
            resume(&lost);
        }
    }
    let mut bad = s.clone();
    bad.transports.exit_turns.insert(1);
    assert!(bad.save_bytes().is_err());
    bad.transports.exit_turns = [guest].into();
    assert!(bad.save_bytes().is_err());
}
