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
        gunners: None,
        release_ticks: Some(DEFAULT_RELEASE_TICKS),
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
    assert!(s.ground_unit(extra).unwrap().target.is_some());
    assert!(s.transports.orders[&extra].waiting);
    assert_eq!(s.transports.orders.len(), 3);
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
    for _ in 0..36 {
        s.step(&[]);
        copy.step(&[UNLOAD]);
        assert_eq!(s.state_hash(), copy.state_hash());
    }
    assert_eq!(
        s.units.iter().map(|u| u.id).collect::<Vec<_>>(),
        [1, a, b, extra]
    );
    assert_eq!(cell(&s.units[1]), cell(&s.units[2]));
    assert_ne!(s.units[1].x, s.units[2].x);
    for guest in &s.units[1..3] {
        assert_eq!((guest.hp, guest.max_hp), (40, 80));
        let (x, y) = cell(guest);
        assert_eq!(x.abs_diff(19).max(y.abs_diff(10)), 2);
        assert!(crate::movement::infantry_positions((x, y)).contains(&(guest.x, guest.y)));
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
    assert!(s.transports.approaching(a, 1));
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
    s.step(&[board(b)]);
    s.step(&[board(a)]);
    assert_eq!(
        s.passengers(1).iter().map(|u| u.id).collect::<Vec<_>>(),
        [b, a]
    );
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
    assert_eq!(s.ground_unit(a).map(cell), Some((10, 9)));
    assert_eq!(s.passengers(1)[0].id, b);
    for _ in 0..DEFAULT_RELEASE_TICKS {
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
fn carrier_loss_returns_riders_and_cancels_incoming_walks() {
    let mut s = scene();
    let a = spawn(&mut s, 1, (10, 9));
    let b = spawn(&mut s, 1, (1, 1));
    s.step(&[board(a), board(b)]);
    for cmd in [
        Command::Remove { id: 1 },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        },
        Command::AssignRole {
            id: 1,
            role: Role::Harvester,
        },
    ] {
        let mut removed = resume(&s);
        removed.step(&[cmd]);
        assert!(removed.events().contains(&Event::Died { id: a }));
        assert!(removed.ground_unit(a).is_none());
        assert!(removed.ground_unit(b).unwrap().target.is_none());
    }
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(!s.events().contains(&Event::Died { id: a }));
    assert_eq!(s.units.len(), 2);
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
    assert!(s.transports.approaching(id, 1));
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
    let aboard = spawn(&mut s, 1, (10, 9));
    let released = spawn(&mut s, 1, (9, 10));
    s.step(&[board(aboard), board(released)]);
    s.drain_events();
    s.step(&[UNLOAD]);
    assert_eq!(s.passengers(1).len(), 1);
    assert_eq!(s.passengers(1)[0].id, aboard);
    let u = s.ground_unit(released).unwrap();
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
    (s, released, aboard)
}

#[test]
fn interruption_stops_the_queue_but_keeps_the_open_step() {
    for cmd in [travel(1, (16, 10)), Command::Destroy { id: 1 }] {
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
        if matches!(cmd, Command::Destroy { .. }) {
            assert!(s.passengers(1).is_empty());
            assert_ne!(cell(s.ground_unit(last).unwrap()), (10, 9));
            assert!(!s.events().contains(&Event::Died { id: last }));
            assert!(!s.events().contains(&Event::Died { id: first }));
        } else {
            assert!(s.ground_unit(last).is_none());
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
    assert!(s.transports.approaching(walker, 1));
    s.step(&[UNLOAD, board(walker)]);
    assert!(!s.transports.approaching(walker, 1));
    assert!(s.ground_unit(walker).unwrap().target.is_none());
    assert_eq!(s.passengers(1).len(), 1);
    s.step(&[Command::Destroy { id: b }]);
    assert!(s.ground_unit(a).is_none());
    for _ in 1..DEFAULT_RELEASE_TICKS {
        s.step(&[]);
    }
    assert!(s.ground_unit(a).unwrap().disembarking());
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
        let stop = crate::movement::infantry_positions(behind(2))[1];
        assert_eq!(walker.target, Some(stop));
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
        assert_eq!((walker.x, walker.y), stop);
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
        assert_eq!(
            s.ground_unit(guest).unwrap().target,
            Some(crate::movement::infantry_positions((10, 8))[1])
        );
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
    assert_eq!(
        s.exit(&s.units[0], s.units[0].facing).unwrap().first,
        (10, 9)
    );
    s.terrain.as_mut().unwrap().set_building(9, 10, 1, 1, false);
    block(&mut s, 8, 9);
    s.step(&[UNLOAD]);
    let walker = s.ground_unit(guest).unwrap();
    // The rear second step is blocked. The next clockwise route is clear.
    assert_eq!(walker.landing, Some((10, 9)));
    assert_eq!(
        walker.target,
        Some(crate::movement::infantry_positions((10, 8))[1])
    );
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
            let mut uninterrupted = s.clone();
            stopped.step(&[Command::Stop { id: 1 }]);
            uninterrupted.step(&[]);
            assert_eq!(stopped.state_hash(), uninterrupted.state_hash());
            resume(&stopped);
            let mut lost = s.clone();
            lost.step(&[Command::Destroy { id: 1 }]);
            assert!(lost.transports.exit_turns.is_empty());
            assert_eq!(lost.ground_unit(guest).unwrap().disembarking(), n >= 4);
            resume(&lost);
        }
    }
    let mut bad = s.clone();
    bad.transports.exit_turns.insert(1);
    assert!(bad.save_bytes().is_err());
    bad.transports.exit_turns = [guest].into();
    assert!(bad.save_bytes().is_err());
}

fn five_passengers(facing: u8) -> Sim {
    let mut s = scene();
    s.transports
        .rules
        .as_mut()
        .unwrap()
        .carriers
        .get_mut(&0)
        .unwrap()
        .capacity = 5;
    let orders =
        [(10, 9), (11, 10), (9, 10), (10, 11), (11, 11)].map(|p| board(spawn(&mut s, 1, p)));
    s.step(&orders);
    assert_eq!(s.passengers(1).len(), 5);
    s.units[0].facing = facing;
    s
}

#[test]
fn five_walkers_make_a_trio_and_a_pair_even_beside_a_parked_vehicle() {
    // Stopped facing screen right. Block either step behind the vehicle.
    for blocked in [None, Some((9, 11)), Some((8, 12))] {
        let mut s = five_passengers(32);
        if let Some(p) = blocked {
            spawn(&mut s, 0, p);
        }
        s.step(&[UNLOAD]);
        let mut arrivals = vec![s.tick()];
        let mut saved = resume(&s);
        for n in 1..=100 {
            let before = s.passengers(1).len();
            s.step(&[]);
            saved.step(&[UNLOAD]);
            assert_eq!(s.state_hash(), saved.state_hash());
            if s.passengers(1).len() != before {
                arrivals.push(s.tick());
            }
            if n % 7 == 0 {
                saved = resume(&s);
            }
        }
        let (trio, pair) = if blocked.is_none() {
            ((8, 12), (8, 10))
        } else {
            ((8, 10), (8, 8))
        };
        let mut places = BTreeSet::new();
        for (u, expected) in s.units[1..6]
            .iter()
            .rev()
            .zip([trio, trio, trio, pair, pair])
        {
            assert_eq!(cell(u), expected, "blocked {blocked:?}, unit {}", u.id);
            assert!(u.target.is_none() && !u.walking_out());
            assert!(places.insert((u.x.raw(), u.y.raw())));
        }
        assert_eq!(arrivals.len(), 5);
        assert_eq!(
            arrivals.iter().map(|t| t - arrivals[0]).collect::<Vec<_>>(),
            [0, 15, 30, 45, 60]
        );
        assert!(s.passengers(1).is_empty());
        assert!(!s.free_exit(trio));
        assert!(!s.free_exit(pair));
    }
}

fn unload_rules(patch: &str) -> TransportRules {
    use yr_formats::IniFile;
    let mut ini = IniFile::parse(
        "[VehicleTypes]\n0=Van\n[InfantryTypes]\n0=Courier\n\
         [Van]\nPassengers=5\nSizeLimit=1\n[Courier]\nSize=1\n[Unload]\nRate=.016",
    );
    ini.merge_from(&IniFile::parse(patch));
    let mut s = Sim::new(42);
    s.configure_transports(
        &["Van".into(), "Courier".into()],
        &Rules::load(&ini, &IniFile::default()),
    );
    s.transports.rules.unwrap()
}

#[test]
fn map_rate_schedules_each_exit_and_must_match_on_reload() {
    let normal = unload_rules("");
    let slower = unload_rules("[Unload]\nRate=.050");
    assert_eq!(normal.release_ticks, Some(15));
    assert_eq!(slower.release_ticks, Some(45));
    let mut s = five_passengers(32);
    s.transports.rules = Some(normal.clone());
    let before = s.state_hash();
    s.transports.rules = Some(slower.clone());
    assert_ne!(s.state_hash(), before);

    s.step(&[UNLOAD]);
    let mut loaded = resume(&s);
    assert!(!loaded.restore_transports(Some(&normal)));
    assert!(loaded.restore_transports(Some(&slower)));
    for n in 1..=180 {
        s.step(&[]);
        loaded.step(&[]);
        assert_eq!(s.state_hash(), loaded.state_hash());
        assert_eq!(loaded.passengers(1).len(), 4 - n / 45, "tick {n}");
    }
}

#[test]
fn unload_rate_rounds_up_and_rejects_invalid_intervals() {
    for (text, expected) in [
        (".000001", 1),
        (".020001", 19),
        ("1", 900),
        ("0", 15),
        ("-1", 15),
        ("invalid", 15),
        ("5000000", 15),
        ("9000000000000", 15),
    ] {
        let rules = unload_rules(&format!("[Unload]\nRate={text}"));
        assert_eq!(rules.release_ticks, Some(expected), "{text}");
    }
    let mut s = five_passengers(32);
    s.transports.rules = Some(unload_rules("[Unload]\nRate=1"));
    s.step(&[UNLOAD]);
    let mut loaded = resume(&s);
    assert_eq!(loaded.transports.release_wait[&1], 900);
    loaded.transports.release_wait.insert(1, 901);
    assert!(loaded.save_bytes().is_err());
    s.transports.rules.as_mut().unwrap().release_ticks = Some(0);
    s.transports.release_wait.insert(1, 1);
    assert!(s.save_bytes().is_err());
}

#[test]
fn earlier_wait_finishes_before_new_spacing_takes_effect() {
    let mut s = five_passengers(32);
    s.step(&[UNLOAD]);
    let current = s.transport_rules().cloned();
    s.transports.rules.as_mut().unwrap().release_ticks = None;
    s.transports.release_wait.insert(1, 19);
    let mut loaded = resume(&s);
    let old_hash = loaded.state_hash();
    assert!(loaded.restore_transports(current.as_ref()));
    assert_ne!(loaded.state_hash(), old_hash);
    let mut loaded = resume(&loaded);
    for elapsed in 1..=34 {
        loaded.step(&[]);
        let remaining = match elapsed {
            1..=18 => 4,
            19..=33 => 3,
            _ => 2,
        };
        assert_eq!(loaded.passengers(1).len(), remaining, "tick {elapsed}");
    }
}

#[test]
fn an_occupied_doorway_outlasts_the_release_timer() {
    let (mut s, first, last) = unloading_pair();
    s.units.iter_mut().find(|u| u.id == first).unwrap().speed = Fix::from_raw(32);
    for _ in 0..15 {
        s.step(&[]);
    }
    assert!(s.transports.release_wait.is_empty());
    assert!(s.ground_unit(first).unwrap().disembarking());
    assert!(s.ground_unit(last).is_none());
    let mut loaded = resume(&s);
    for _ in 0..40 {
        loaded.step(&[]);
        if loaded.ground_unit(last).is_some() {
            assert!(!loaded.ground_unit(first).unwrap().disembarking());
            return;
        }
    }
    panic!("the waiting passenger never left");
}

#[test]
fn wait_belongs_to_an_active_carrier_and_survives_the_end_of_a_turn() {
    let mut s = five_passengers(0);
    s.set_field_timing(vec![5, 0, 0, 0]);
    s.step(&[UNLOAD]);
    for _ in 1..9 {
        s.step(&[]);
    }
    assert_eq!(s.units[0].facing, EXIT_TURN);
    assert!(s.transports.exit_turns.is_empty());
    assert_eq!(s.transports.release_wait[&1], 10);
    let mut copy = resume(&s);
    for (id, n) in [(1, 0), (1, 20), (2, 1)] {
        let mut bad = s.clone();
        bad.transports.release_wait.insert(id, n);
        assert_ne!(bad.state_hash(), s.state_hash());
        assert!(bad.save_bytes().is_err());
    }
    for cmd in [travel(1, (14, 10)), Command::Destroy { id: 1 }] {
        let mut changed = resume(&s);
        changed.step(&[cmd]);
        assert!(changed.transports.release_wait.is_empty());
        assert!(changed.transports.exit_turns.is_empty());
        resume(&changed);
    }
    for tick in 0..96 {
        s.step(&[]);
        if tick == 0 {
            copy.step(&[Command::Stop { id: 1 }]);
            assert_eq!(copy.transports.release_wait.get(&1), Some(&9));
            copy = resume(&copy);
        } else {
            copy.step(&[]);
        }
        assert_eq!(copy.state_hash(), s.state_hash());
    }
    assert!(s.transports.exit_turns.is_empty());
    assert!(s.transports.release_wait.is_empty());
    assert_eq!(
        s.units[1..].iter().map(cell).collect::<Vec<_>>(),
        [(8, 10), (8, 12), (8, 12), (8, 12), (10, 12)]
    );
    resume(&s);
}

#[test]
fn a_completed_turn_in_an_older_save_uses_the_new_rear_on_the_next_release() {
    for blocked in [false, true] {
        let mut s = five_passengers(0);
        if blocked {
            spawn(&mut s, 0, (9, 11));
        }
        let first = s.passengers(1)[4].id;
        let second = s.passengers(1)[3].id;
        s.step(&[UNLOAD]);
        assert_eq!(s.units[0].facing, EXIT_TURN);
        assert_eq!(s.ground_unit(first).unwrap().landing, Some((10, 11)));
        for _ in 1..DEFAULT_RELEASE_TICKS {
            s.step(&[]);
        }
        assert_eq!(s.transports.release_wait[&1], 1);
        let mut earlier = s.clone();
        earlier.transports.exit_turns.insert(1);
        let mut restored = resume(&earlier);
        restored.step(&[]);
        s.step(&[]);
        assert_eq!(restored.state_hash(), s.state_hash());
        let expected = if blocked { (9, 10) } else { (9, 11) };
        assert_eq!(
            restored.ground_unit(second).unwrap().landing,
            Some(expected)
        );
        assert_eq!(cell(restored.ground_unit(first).unwrap()), (10, 12));
        resume(&restored);
    }
}

#[test]
fn final_positions_only_share_with_friendly_infantry_at_separate_stops() {
    let mut s = scene();
    let dest = (10, 8);
    let [front, left, right] = crate::movement::infantry_positions(dest);
    let a = spawn(&mut s, 1, dest);
    let b = spawn(&mut s, 1, (10, 9));
    (s.units[1].x, s.units[1].y) = left;
    let trial = |owner, loco, target| {
        let mut copy = s.clone();
        copy.units[1].owner = owner;
        copy.units[2].loco = loco;
        let (x, y) = target;
        copy.step(&[Command::Move { id: b, x, y }]);
        for _ in 0..9 {
            copy.step(&[]);
        }
        let u = copy.ground_unit(b).unwrap();
        assert!(u.target.is_none());
        assert_eq!(cell(copy.ground_unit(a).unwrap()), dest);
        cell(u)
    };
    for spot in [right, front] {
        assert_eq!(trial(OWNER_PLAYER, Loco::Foot, spot), dest);
        assert_eq!(trial(OWNER_ENEMY, Loco::Foot, spot), (10, 9));
        assert_eq!(trial(OWNER_PLAYER, Loco::Track, spot), (10, 9));
    }
    for spot in [left, centre(dest)] {
        assert_eq!(trial(OWNER_PLAYER, Loco::Foot, spot), (10, 9));
    }
    s.units[2].target = Some(right);
    assert_eq!(s.passenger_destination(OWNER_PLAYER, dest), Some(front));
    s.units[1].owner = OWNER_ENEMY;
    assert_eq!(s.passenger_destination(OWNER_PLAYER, dest), None);
}

#[test]
fn diagonal_approach_to_an_offset_never_claims_a_side_cell() {
    for (facing, first, dest) in [
        (32, (9, 11), (8, 12)),
        (96, (9, 9), (8, 8)),
        (160, (11, 9), (12, 8)),
        (224, (11, 11), (12, 12)),
    ] {
        for rough in [false, true] {
            let mut s = scene();
            let id = spawn(&mut s, 1, (10, 9));
            s.step(&[board(id)]);
            spawn(&mut s, 0, (dest.0, first.1));
            spawn(&mut s, 0, (first.0, dest.1));
            if rough {
                s.terrain
                    .as_mut()
                    .unwrap()
                    .cell_mut(first.0, first.1)
                    .unwrap()
                    .ground = crate::terrain::Ground::Rough;
            }
            s.units[0].facing = facing;
            s.step(&[UNLOAD]);
            let mut crossed = false;
            for _ in 0..24 {
                let held = cell(s.ground_unit(id).unwrap());
                assert!(held == first || held == dest, "occupied {held:?}");
                if held == dest && !crossed {
                    s = resume(&s);
                    crossed = true;
                }
                s.step(&[]);
            }
            assert!(crossed);
            let u = s.ground_unit(id).unwrap();
            assert_eq!((u.x, u.y), crate::movement::infantry_positions(dest)[1]);
            assert!(u.target.is_none());
        }
    }
}

#[test]
fn passengers_leave_room_for_an_incoming_vehicle() {
    let mut s = five_passengers(32);
    let id = spawn(&mut s, 0, (8, 21));
    let goal = (8, 12);
    s.step(&[travel(id, goal)]);
    s.step(&[UNLOAD]);
    let mut copy = resume(&s);
    for _ in 0..120 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(s.state_hash(), copy.state_hash());
    }
    assert_eq!(cell(s.ground_unit(id).unwrap()), goal);
    assert!(s.passengers(1).is_empty());
    assert!(s.units[1..6]
        .iter()
        .all(|u| cell(u) != goal && u.target.is_none()));
}

fn one_seat() -> Sim {
    let mut s = scene();
    s.transports
        .rules
        .as_mut()
        .unwrap()
        .carriers
        .get_mut(&0)
        .unwrap()
        .capacity = 1;
    s
}

#[test]
fn two_people_can_approach_one_place_and_keep_their_pending_order_on_reload() {
    let mut s = one_seat();
    let first = spawn(&mut s, 1, (1, 10));
    let next = spawn(&mut s, 1, (12, 10));
    assert_eq!(
        s.boarding_group(&s.units[0], s.units[1..].iter()),
        [first, next]
    );
    s.step(&[board(first)]);
    assert_eq!(s.free_seats(&s.units[0]), 0);
    assert_eq!(s.boarding_group(&s.units[0], s.units[2..].iter()), [next]);
    s.step(&[board(next)]);
    assert_eq!(s.transports.orders.len(), 2);
    assert!(s.passengers(1).is_empty());
    let mut copy = resume(&s);
    for _ in 0..35 {
        s.step(&[]);
        copy.step(&[board(first), board(next)]);
        assert_eq!(s.state_hash(), copy.state_hash());
    }
    assert_eq!(s.passengers(1).len(), 1);
    assert_eq!(s.passengers(1)[0].id, first);
    assert!(s.transports.orders.is_empty());
    assert!(s.ground_unit(next).unwrap().target.is_none());
    resume(&s);
}

#[test]
fn a_waiting_walker_boards_when_the_reserved_walker_stops() {
    let mut s = one_seat();
    let closer = spawn(&mut s, 1, (12, 10));
    let first = spawn(&mut s, 1, (1, 10));
    s.step(&[board(first), board(closer)]);
    for _ in 0..3 {
        s.step(&[]);
    }
    assert!(s.transports.orders[&closer].waiting);
    assert!(s.passengers(1).is_empty());
    assert_eq!(cell(s.ground_unit(closer).unwrap()), (11, 10));
    let mut copy = resume(&s);
    let mut invalid = s.clone();
    invalid.transports.orders.get_mut(&closer).unwrap().waiting = false;
    assert_ne!(invalid.state_hash(), s.state_hash());
    assert!(invalid.validate_transports().is_err());
    for sim in [&mut s, &mut copy] {
        sim.drain_events();
        sim.step(&[Command::Stop { id: first }]);
        assert_eq!(sim.passengers(1)[0].id, closer);
        assert_eq!(sim.passengers(1).len(), 1);
        assert!(sim.transports.orders.is_empty());
        assert!(sim.ground_unit(first).unwrap().target.is_none());
        assert_eq!(
            sim.events()
                .iter()
                .filter(|e| matches!(e, Event::Passenger { entered: true, .. }))
                .count(),
            1
        );
    }
    assert_eq!(copy.save_bytes().unwrap(), s.save_bytes().unwrap());
}

#[test]
fn a_large_waiter_cannot_take_the_last_small_place() {
    let mut s = scene();
    let first = spawn(&mut s, 2, (8, 10));
    let extra = spawn(&mut s, 2, (1, 10));
    let small = spawn(&mut s, 1, (20, 10));
    s.step(&[board(first), board(extra), board(small)]);
    assert!(s.transports.orders[&extra].waiting);
    assert!(!s.transports.orders[&small].waiting);
    resume(&s);
    for _ in 0..3 {
        s.step(&[]);
    }
    assert_eq!(s.passengers(1)[0].id, first);
    assert!(s.ground_unit(extra).unwrap().target.is_none());
    assert!(!s.transports.orders.contains_key(&extra));
    assert!(s
        .boarding_group(&s.units[0], std::iter::once(s.ground_unit(extra).unwrap()))
        .is_empty());
    resume(&s);
    for _ in 0..40 {
        s.step(&[]);
    }
    assert_eq!(
        s.passengers(1).iter().map(|u| u.id).collect::<Vec<_>>(),
        [first, small]
    );
    assert!(s.transports.orders.is_empty());
}

#[test]
fn a_lost_carrier_stops_waiting_and_reserved_walkers() {
    let mut s = one_seat();
    let a = spawn(&mut s, 1, (1, 10));
    let b = spawn(&mut s, 1, (20, 10));
    s.step(&[board(a), board(b)]);
    assert!(s.transports.orders[&b].waiting);
    s.step(&[Command::Remove { id: 1 }]);
    assert!(s.transports.orders.is_empty());
    assert!(s.units().iter().all(|u| u.target.is_none()));
    resume(&s);
}

#[test]
fn earlier_movement_profiles_accept_only_promised_places() {
    let mut s = one_seat();
    s.set_vehicle_turn_rates(None);
    let a = spawn(&mut s, 1, (1, 10));
    let b = spawn(&mut s, 1, (20, 10));
    assert_eq!(s.boarding_group(&s.units[0], s.units[1..].iter()), [a]);
    s.step(&[board(a), board(b)]);
    assert_eq!(s.transports.orders.len(), 1);
    assert!(!s.transports.orders[&a].waiting);
    assert!(s.ground_unit(b).unwrap().target.is_none());
    resume(&s);
    s.transports.orders.get_mut(&a).unwrap().waiting = true;
    assert!(s.validate_transports().is_err());
}

mod gunner;

#[test]
fn carrier_loss_preserves_health_and_identity_across_a_reload() {
    for heading in (0..=224).step_by(32) {
        let mut sim = five_passengers(heading);
        let passengers = sim.passengers(1).to_vec();
        sim.drain_events();
        let mut copy = resume(&sim);
        for game in [&mut sim, &mut copy] {
            game.step(&[Command::Destroy { id: 1 }]);
            assert_eq!(game.drain_events(), [Event::Died { id: 1 }]);
            assert_eq!(game.units.len(), 5);
            let mut cells = BTreeSet::new();
            for p in &passengers {
                let u = game.ground_unit(p.id).unwrap();
                assert_eq!(
                    (u.hp, u.max_hp, u.kind, u.owner),
                    (p.hp, p.max_hp, p.kind, p.owner)
                );
                assert!(u.hp < u.max_hp && u.target.is_none() && !u.walking_out());
                let c = cell(u);
                assert_eq!(c.0.abs_diff(10).max(c.1.abs_diff(10)), 1);
                assert!(cells.insert(c));
            }
        }
        assert_eq!(sim.state_hash(), copy.state_hash());
        resume(&sim);
    }
}

#[test]
fn carrier_loss_respects_walls_and_shared_places() {
    for spaces in 0..=3 {
        let mut s = five_passengers(0);
        for (dx, dy) in path::DIRS {
            if (dx, dy) != (1, 0) {
                s.terrain.as_mut().unwrap().set_building(
                    (10 + dx) as u16,
                    (10 + dy) as u16,
                    1,
                    1,
                    true,
                );
            }
        }
        for &(x, y) in crate::movement::infantry_positions((11, 10))
            .iter()
            .take(3 - spaces)
        {
            let id = spawn(&mut s, 1, (11, 10));
            let u = s.units.iter_mut().find(|u| u.id == id).unwrap();
            (u.x, u.y) = (x, y);
        }
        s.drain_events();
        s.step(&[Command::Destroy { id: 1 }]);
        let mut spots = BTreeSet::new();
        for u in &s.units {
            assert_eq!(cell(u), (11, 10));
            assert!(spots.insert((u.x.raw(), u.y.raw())));
        }
        assert_eq!(spots.len(), 3);
        assert_eq!(
            s.events()
                .iter()
                .filter(|e| matches!(e, Event::Died { id } if *id != 1))
                .count(),
            5 - spaces
        );
        resume(&s);
    }
}

#[test]
fn two_carriers_lost_together_do_not_put_survivors_on_top_of_each_other() {
    let mut s = five_passengers(0);
    let other = spawn(&mut s, 0, (12, 10));
    let orders = [(12, 9), (13, 10), (12, 11), (13, 11), (13, 9)].map(|p| Command::Board {
        id: spawn(&mut s, 1, p),
        carrier: other,
    });
    s.step(&orders);
    assert_eq!(s.passengers(other).len(), 5);
    for u in &mut s.units {
        u.hp = 0;
    }
    s.drain_events();
    s.reap_dead();
    assert_eq!(
        s.drain_events(),
        [Event::Died { id: 1 }, Event::Died { id: other }]
    );
    let positions: BTreeSet<_> = s.units.iter().map(|u| (u.x.raw(), u.y.raw())).collect();
    assert_eq!(positions.len(), 10);
    assert!(s.units.windows(2).all(|pair| pair[0].id < pair[1].id));
    resume(&s);
}

mod queue;
