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
    assert_eq!(
        s.units.iter().map(|u| u.id).collect::<Vec<_>>(),
        [1, a, b, extra]
    );
    assert_ne!(cell(&s.units[1]), cell(&s.units[2]));
    for guest in &s.units[1..3] {
        assert_eq!((guest.hp, guest.max_hp), (40, 80));
        assert!(beside(s.terrain().unwrap(), cell(guest), (19, 10)));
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
    for (x, y) in [(9, 10), (11, 10), (10, 11)] {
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
