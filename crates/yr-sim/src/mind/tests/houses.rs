//! Controlled units at the Grinder, in the Bio Reactor and under the Iron
//! Curtain.

use super::*;
use crate::Power;

const HOUSES: &str = "\
[BuildingTypes]\n7=Mill\n8=Well\n\
[Mill]\nGrinding=yes\n\
[Well]\nInfantryAbsorb=yes\nPassengers=2\nExtraPower=50\nImmuneToPsionics=no\n\
[Tank]\nSoylent=90\n[Man]\nSoylent=70\n[Mind]\nSoylent=40\n";

fn world() -> World {
    let mut w = World::with_rules(true, HOUSES);
    w.sim.configure_support(&kinds(), &w.rules);
    w.keep_sides();
    w
}

fn enter(w: &mut World, id: u32, building: u32) -> Vec<Event> {
    let mut seen = w.step(&[Command::EnterBuilding { id, building }]);
    for _ in 0..80 {
        if w.sim.ground_unit(id).is_none() {
            return seen;
        }
        seen.extend(w.run(1));
    }
    panic!("unit {id} never got in");
}

fn released(events: &[Event]) -> Vec<u32> {
    (events.iter())
        .filter_map(|e| match e {
            Event::MindReleased { id } => Some(*id),
            _ => None,
        })
        .collect()
}

fn credits(w: &World) -> i64 {
    w.sim.economies.get(&P).map_or(0, |e| e.credits)
}

#[test]
fn a_held_tank_pays_its_holder_in_the_grinder_and_frees_the_place() {
    let mut w = world();
    let mill = w.building(MILL, P, 20, 10, 0);
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 16, 10);
    w.attack(yuri, tank);
    w.run(40);
    assert_eq!(w.links(), [(yuri, tank)]);
    let before = credits(&w);
    let seen = enter(&mut w, tank, mill);
    assert_eq!(credits(&w) - before, 90);
    assert!(w.links().is_empty());
    assert!(released(&seen).is_empty(), "nobody is left to go home");
    let next = w.unit(TANK, E, 13, 10);
    w.run(2);
    assert_eq!(w.links(), [(yuri, next)]);
}

#[test]
fn a_controller_that_is_ground_frees_its_mind_on_that_tick() {
    let mut w = world();
    let mill = w.building(MILL, P, 20, 10, 0);
    let yuri = w.unit(MIND, P, 17, 10);
    let tank = w.unit(TANK, E, 14, 10);
    w.run(1);
    assert_eq!(w.links(), [(yuri, tank)]);
    let before = credits(&w);
    let seen = enter(&mut w, yuri, mill);
    assert_eq!(credits(&w) - before, 40);
    assert_eq!(released(&seen), [tank]);
    assert_eq!(w.owner(tank), E);
}

#[test]
fn a_held_soldier_in_a_reactor_frees_the_controller_and_comes_out_on_the_old_side() {
    for way in ["evacuated", "sold", "destroyed"] {
        let mut w = world();
        let well = w.building(WELL, P, 20, 10, 100);
        let yuri = w.unit(MIND, P, 10, 10);
        let man = w.unit(MAN, E, 16, 10);
        let own = w.unit(MAN, P, 19, 12);
        w.attack(yuri, man);
        w.run(40);
        assert_eq!(w.links(), [(yuri, man)], "{way}");
        enter(&mut w, man, well);
        assert!(w.links().is_empty(), "{way}");
        enter(&mut w, own, well);
        assert_eq!(w.sim.power_of(P).0, 200, "{way}");
        // The controller has its place back while the soldier sits inside.
        let next = w.unit(MAN, E, 13, 10);
        w.run(2);
        assert_eq!(w.links(), [(yuri, next)], "{way}");
        let seen = w.step(&[match way {
            "evacuated" => Command::Evacuate { building: well },
            "sold" => Command::Sell {
                id: well,
                cost: 600,
                percent: yr_rules::Decimal::HALF,
            },
            _ => kill(well),
        }]);
        assert_eq!((w.owner(man), w.owner(own)), (E, P), "{way}");
        assert_eq!(released(&seen), [man], "{way}");
        assert_eq!(w.links(), [(yuri, next)], "{way}");
    }
}

#[test]
fn a_soldier_whose_side_is_gone_leaves_the_reactor_for_nobody() {
    let mut w = World::with_rules(true, HOUSES);
    w.sim.configure_support(&kinds(), &w.rules);
    let well = w.building(WELL, P, 20, 10, 100);
    let yuri = w.unit(MIND, P, 13, 10);
    let man = w.unit(MAN, E, 16, 10);
    w.run(2);
    assert_eq!(w.links(), [(yuri, man)]);
    enter(&mut w, man, well);
    w.step(&[Command::Evacuate { building: well }]);
    assert_eq!(w.owner(man), N);
}

#[test]
fn a_controller_inside_a_reactor_holds_nobody() {
    let mut w = world();
    let well = w.building(WELL, P, 20, 10, 100);
    let yuri = w.unit(MIND, P, 17, 10);
    let tank = w.unit(TANK, E, 14, 10);
    w.run(1);
    assert_eq!(w.links(), [(yuri, tank)]);
    let seen = enter(&mut w, yuri, well);
    assert_eq!(released(&seen), [tank]);
    assert_eq!(w.owner(tank), E);
    w.step(&[Command::Evacuate { building: well }]);
    assert_eq!(w.owner(yuri), P);
}

#[test]
fn changing_sides_on_the_way_to_a_building_drops_the_order() {
    let mut w = world();
    let well = w.building(WELL, P, 30, 10, 100);
    let yuri = w.unit(MIND, P, 10, 10);
    let man = w.unit(MAN, E, 13, 10);
    w.run(1);
    w.step(&[Command::EnterBuilding {
        id: man,
        building: well,
    }]);
    assert_eq!(w.sim.support.orders.len(), 1);
    w.step(&[kill(yuri)]);
    assert_eq!(w.owner(man), E);
    assert!(w.sim.support.orders.is_empty());
    assert!(w.get(man).target.is_none());
}

#[test]
fn a_controlled_reactor_lets_its_soldiers_out_and_turns_others_away() {
    let mut w = world();
    let well = w.building(WELL, P, 20, 10, 100);
    let inside = w.unit(MAN, P, 19, 12);
    enter(&mut w, inside, well);
    let walking = w.unit(MAN, P, 30, 20);
    w.step(&[Command::EnterBuilding {
        id: walking,
        building: well,
    }]);
    let prime = w.unit(PRIME, E, 20, 14);
    w.attack(prime, well);
    w.run(3);
    assert_eq!(w.owner(well), E);
    assert_eq!(w.owner(inside), P);
    assert!(w.sim.support_occupants(well).is_empty());
    assert!(w.sim.support.orders.is_empty());
}

#[test]
fn a_save_refuses_a_home_that_cannot_be() {
    let mut w = world();
    let well = w.building(WELL, P, 20, 10, 100);
    w.unit(MIND, P, 13, 10);
    let man = w.unit(MAN, E, 16, 10);
    w.run(2);
    enter(&mut w, man, well);
    assert_eq!(w.sim.support.homes, [(man, E)].into());
    let hash = w.sim.state_hash();
    for (name, edit) in [
        ("already home", (man, P)),
        ("nobody inside", (man + 500, E)),
    ] {
        let mut bad = w.sim.clone();
        bad.support.homes = [edit].into();
        assert_ne!(bad.state_hash(), hash, "{name}");
        assert!(bad.save_bytes().is_err(), "{name}");
    }
}

#[test]
fn a_controller_that_falls_out_of_a_reactor_at_once_holds_nobody() {
    let mut w = world();
    let well = w.building(WELL, P, 20, 10, 100);
    let prime = w.unit(PRIME, E, 19, 12);
    let tank = w.unit(TANK, P, 16, 12);
    w.attack(prime, tank);
    w.run(2);
    assert_eq!(w.links(), [(prime, tank)]);
    let yuri = w.unit(MIND, P, 19, 16);
    w.attack(yuri, prime);
    w.run(2);
    let other = w.unit(TANK, E, 16, 13);
    w.attack(prime, other);
    w.run(35);
    assert_eq!(w.links(), [(yuri, prime), (prime, other)]);
    // The reactor takes the soldier and is gone before the tick is over.
    w.sim.support.orders.insert(prime, well);
    w.sim.admit_support();
    assert_eq!(w.sim.support_occupants(well).len(), 1);
    w.sim.evacuate_support(well);
    w.sim.mind_release_phase();
    assert_eq!((w.owner(prime), w.owner(other)), (E, E));
    assert!(w.links().is_empty());
    assert!(w.sim.save_bytes().is_ok());
}

const SHIELDS: &str = "\
[General]\nForceShieldRadius=2\nForceShieldDuration=30\nForceShieldBlackoutDuration=40\n\
[SuperWeaponTypes]\n0=Ward\n1=Screen\n\
[Ward]\nType=IronCurtain\nRechargeTime=.003\nRange=1.4\nIsPowered=false\n\
[Screen]\nType=ForceShield\nRechargeTime=.003\nIsPowered=false\n\
[Vault]\nSuperWeapon=Ward\n[Plant]\nSuperWeapon=Screen\n\
[CombatDamage]\nIronCurtainDuration=30\n";

fn shielded() -> World {
    let mut w = World::with_rules(true, SHIELDS);
    w.sim.configure_force_shield(&kinds(), &w.rules);
    w.sim.configure_powers(&kinds(), &w.rules, true);
    w.keep_sides();
    w
}

fn curtain(w: &mut World, owner: u8, x: u16, y: u16) {
    let power = Power::Curtain;
    w.step(&[Command::FirePower { owner, power, x, y }]);
}

#[test]
fn nobody_takes_a_building_under_a_force_shield() {
    let mut w = shielded();
    w.building(PLANT, E, 30, 30, 0);
    let hut = w.building(HUT, E, 20, 20, 0);
    let prime = w.unit(PRIME, P, 20, 24);
    w.run(4);
    assert!(w.sim.can_control(prime, hut, true));
    w.step(&[Command::FireForceShield {
        owner: E,
        x: 20,
        y: 20,
    }]);
    assert!(!w.sim.can_control(prime, hut, true));
    w.run(40);
    assert!(w.sim.can_control(prime, hut, true));
}

#[test]
fn an_overload_does_no_harm_under_the_iron_curtain() {
    let mut w = shielded();
    let brain = w.unit(BRAIN, P, 20, 20);
    for n in 0..3 {
        w.unit(DIGGER, E, 17 + 2 * n, 23);
    }
    w.run(20);
    assert_eq!(w.links().len(), 3);
    assert!(w.get(brain).hp < 200);
    curtain(&mut w, P, 20, 20);
    let hp = w.get(brain).hp;
    w.run(28);
    assert_eq!(w.get(brain).hp, hp);
    w.run(20);
    assert!(w.get(brain).hp < hp);
}

#[test]
fn nobody_takes_a_mind_under_the_iron_curtain() {
    let mut w = shielded();
    let tank = w.unit(TANK, E, 13, 10);
    w.run(3);
    curtain(&mut w, E, 13, 10);
    let yuri = w.unit(MIND, P, 10, 10);
    assert!(!w.sim.can_control(yuri, tank, true));
    w.attack(yuri, tank);
    w.run(20);
    assert_eq!(w.owner(tank), E);
    w.run(15);
    assert!(w.sim.can_control(yuri, tank, true) || w.owner(tank) == P);
    w.attack(yuri, tank);
    w.run(2);
    assert_eq!(w.links(), [(yuri, tank)]);
}
