//! What armour, firepower and speed from a crate change.
use super::*;

fn hits(events: &[Event]) -> i64 {
    (events.iter())
        .filter_map(|e| match e {
            Event::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .sum()
}

#[test]
fn the_bonus_reaches_friend_and_foe_on_the_ground_within_the_radius() {
    for (entry, bit) in [
        ("Armor=1,A,yes,5.0\n", ARMOR),
        ("Firepower=1,F,yes,3.0\n", FIREPOWER),
        ("Speed=1,S,yes,1.5\n", SPEED),
    ] {
        let mut w = World::new(entry, "");
        let id = w.unit(FORT, P, 10, 10);
        let friend = w.unit(RIFLE, P, 13, 10);
        let foe = w.unit(DUMMY, E, 10, 7);
        let nobody = w.unit(DUMMY, OWNER_NEUTRAL, 8, 12);
        let outside = w.unit(DUMMY, P, 14, 10);
        let corner = w.unit(DUMMY, P, 13, 13);
        let plane = w.unit(PLANE, P, 11, 10);
        let rider = w.unit(RIFLE, P, 9, 10);
        w.get_mut(friend).weapon = None;
        w.step(&[Command::Board {
            id: rider,
            carrier: id,
        }]);
        w.run(30);
        assert_eq!(w.sim.transports.inside[&id].len(), 1);
        w.open(id);
        for id in [id, friend, foe, nobody] {
            assert_eq!(w.get(id).boosts, bit, "{id}");
        }
        for id in [outside, corner, plane, rider] {
            assert_eq!(w.get(id).boosts, 0, "{id}");
        }
    }
    let mut w = World::new("Armor=1,A,yes,5.0\n", "[CrateRules]\nCrateRadius=0\n");
    let id = w.unit(TANK, P, 10, 10);
    let friend = w.unit(DUMMY, P, 11, 10);
    w.open(id);
    assert_eq!((w.get(id).boosts, w.get(friend).boosts), (ARMOR, 0));
}

/// Damage of one shot, or of everything one shot sets off.
fn volley(kind: u16, boosts: u8, rank: i64) -> i64 {
    let mut w = World::new(ALL, "");
    let (gunner, stand) = match kind {
        OFFICE | FORT => (RIFLE, (9, 10)),
        SHELTER => (TANK, (9, 10)),
        BOMB | PUP => (kind, (13, 10)),
        _ => (kind, (10, 10)),
    };
    let id = w.unit(gunner, P, stand.0, stand.1);
    match kind {
        OFFICE | SHELTER => {
            let building = w.building(kind, P, 10, 10);
            w.step(&[Command::EnterBuilding { id, building }]);
            w.quiet(60);
            let inside = w.sim.bunker_occupant(building).is_some();
            assert!(inside || !w.sim.occupants(building).is_empty());
        }
        FORT => {
            let carrier = w.unit(FORT, P, 10, 10);
            w.step(&[Command::Board { id, carrier }]);
            w.quiet(30);
            assert_eq!(w.sim.transports.inside[&carrier].len(), 1);
        }
        _ => {}
    }
    w.get_mut(id).boosts = boosts;
    w.get_mut(id).experience = rank;
    let target = w.unit(DUMMY, E, 14, 10);
    w.unit(DUMMY, E, 14, 11);
    let order = match kind {
        OFFICE | FORT => Vec::new(),
        ASHES | MAGE | ONCE => {
            w.get_mut(id).x = Fix::from_int(14);
            let stance = w.sim.area_stance(kind);
            assert!(stance.is_some(), "{}", KINDS[usize::from(kind)]);
            vec![Command::SetStance { id, stance }]
        }
        _ => vec![Command::Attack { id, target }],
    };
    let mut events = w.step(&order);
    events.extend(w.run(40));
    hits(&events)
}

#[test]
fn every_weapon_a_unit_fires_gains_the_firepower() {
    for kind in [
        TANK, MORTAR, ROCKET, OFFICE, FORT, SHELTER, SINGER, PRISM, BOMB, PUP, ASHES, MAGE, ONCE,
    ] {
        let name = KINDS[usize::from(kind)];
        let plain = volley(kind, 0, 0);
        assert!(plain > 0, "{name} fires");
        assert_eq!(volley(kind, FIREPOWER, 0), plain * 3, "{name}");
        assert_eq!(volley(kind, SPEED, 0), plain, "{name}");
    }
    // The tank is the one whose rank doubles its damage too.
    assert_eq!(volley(TANK, 0, 201), 20);
    assert_eq!(volley(TANK, FIREPOWER, 201), 60);
    assert_eq!(volley(SHELTER, FIREPOWER, 201), 120);
}

#[test]
fn repairs_do_not_gain_from_firepower() {
    let w = World::new(ALL, "");
    let mut u = w.sim.clone();
    let id = u.spawn_owned(TANK, &spec(&w.rules, TANK), (5, 5), P);
    u.units[0].boosts = FIREPOWER;
    let mut weapon = u.units[0].weapon.unwrap();
    weapon.damage = -10;
    assert_eq!(id, u.units[0].id);
    assert_eq!(u.crates.armed(&u.units[0], weapon), (weapon, false));
}

#[test]
fn armour_divides_what_a_hit_takes_together_with_the_rank() {
    let taken = |kind: u16, boosts: u8, rank: i64| {
        let mut w = World::new(ALL, "");
        let id = w.unit(kind, P, 5, 5);
        w.get_mut(id).boosts = boosts;
        w.get_mut(id).experience = rank;
        w.sim.hit(id, crate::Blow::new(100, None));
        1000 - w.get(id).hp
    };
    assert_eq!(taken(DUMMY, 0, 0), 100);
    assert_eq!(taken(DUMMY, FIREPOWER | SPEED, 0), 100);
    assert_eq!(taken(DUMMY, ARMOR, 0), 20);
    assert_eq!(taken(TANK, 0, 201), 50);
    assert_eq!(taken(TANK, ARMOR, 201), 10);
}

#[test]
fn speed_multiplies_together_with_the_rank() {
    let driven = |kind: u16, boosts: u8, rank: i64| {
        let mut w = World::new(ALL, "");
        let y = if kind == BOAT { 25 } else { 5 };
        let id = w.unit(kind, P, 3, y);
        w.get_mut(id).speed = Fix::from_raw(100);
        w.get_mut(id).boosts = boosts;
        w.get_mut(id).experience = rank;
        let x = w.get(id).x;
        w.step(&[Command::Move {
            id,
            x: Fix::from_int(30),
            y: Fix::from_int(y.into()) + Fix::from_raw(128),
        }]);
        w.run(19);
        (w.get(id).x - x).raw()
    };
    for kind in [RIFLE, BOAT, SKIFF, PLANE, TANK] {
        let plain = driven(kind, 0, 0);
        assert!(plain > 0);
        assert_eq!(driven(kind, ARMOR | FIREPOWER, 0), plain);
        let fast = driven(kind, SPEED, 0);
        let expected = plain * 3 / 2;
        assert!((fast - expected).abs() <= 40, "{kind}: {plain} {fast}");
    }
    let (ranked, both) = (driven(TANK, 0, 201), driven(TANK, SPEED, 201));
    assert!((both - ranked * 3 / 2).abs() <= 40, "{ranked} {both}");
}

#[test]
fn a_construction_vehicle_keeps_its_bonus_while_it_is_a_yard() {
    let mut w = World::new("Armor=1,A,yes,5.0\n", "");
    let id = w.unit(HOME, P, 10, 10);
    w.open(id);
    let vehicle = spec(&w.rules, HOME);
    w.step(&[Command::Deploy {
        id,
        vehicle_kind: HOME,
        building_kind: YARD,
        building: YARD_SPEC,
    }]);
    w.run(40);
    let [b] = w.sim.buildings() else {
        panic!("the yard stands")
    };
    let (yard_id, boosts) = (b.id, b.boosts);
    assert_eq!(boosts, ARMOR);
    // The structure itself takes the whole hit.
    w.sim.apply_impact(yard_id, 100, None, None);
    assert_eq!(w.sim.buildings()[0].hp, 900);
    w.step(&[Command::Undeploy {
        id: yard_id,
        building_kind: YARD,
        vehicle_kind: HOME,
        vehicle,
        packing_ticks: 0,
        destination: None,
    }]);
    w.run(60);
    assert_eq!(w.sim.units().len(), 1);
    assert_eq!(w.sim.units()[0].boosts, ARMOR);
}
