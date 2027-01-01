//! What ends a rider: the guns around its host, a depot, a repair vehicle,
//! an Iron Curtain and a grinder.
use super::*;
use crate::Power;

/// Order one shot at the host and call the gun off again.
fn one_shot(w: &mut World, gun: u32, host: u32) {
    let hp = w.get(host).hp;
    w.attack(gun, host);
    for _ in 0..40 {
        if w.get(host).hp < hp {
            w.step(&[Command::Stop { id: gun }]);
            return;
        }
        w.step(&[]);
    }
    panic!("the gun never fired");
}

/// Run until the host is gone and say whether its rider came out of it.
fn survives(w: &mut World, drone: u32, host: u32, mut events: Vec<Event>) -> bool {
    for _ in 0..300 {
        if !w.there(host) {
            assert_eq!(died(&events, drone), !w.there(drone));
            return w.there(drone);
        }
        events = w.step(&[]);
    }
    panic!("the host never died");
}

#[test]
fn a_host_that_another_gun_destroys_takes_its_rider_with_it() {
    let mut w = World::new();
    w.keep_sides();
    let tank = w.unit_hp(TANK, P, 20, 20, 100);
    let drone = w.unit(BOT, E, 21, 20);
    w.infest(drone, tank);
    // The guns are the drone's own side.
    let gun = w.unit(TANK, E, 20, 23);
    let events = w.attack(gun, tank);
    assert!(!survives(&mut w, drone, tank, events));
    assert!(!w.hidden(drone));
}

#[test]
fn a_last_blow_no_greater_than_the_suppression_threshold_lets_the_rider_out() {
    let mut w = World::new();
    w.keep_sides();
    let tank = w.unit_hp(TANK, P, 20, 20, 23);
    let drone = w.unit(BOT, E, 21, 20);
    w.infest(drone, tank);
    // 23 - 20 for the way in leaves 3, and the pip gun prints 4.
    let pip = w.unit(PEBBLE, E, 20, 23);
    let events = w.attack(pip, tank);
    assert!(survives(&mut w, drone, tank, events));
}

#[test]
fn armour_does_not_weaken_what_shakes_the_rider() {
    // A tenth of 30 gets through to the tank, and 3 is less than the
    // threshold of 5.
    for (shot, blast) in [(true, false), (false, true)] {
        let tenth = "Verses=100%,100%,100%,100%,100%,10%,100%,100%,100%,100%,100%";
        let mut w = World::with_rules(true, &format!("[Lead]\n{tenth}\n[Boom]\n{tenth}\n"));
        w.keep_sides();
        let (tank, drone) = w.infested_tank();
        let shaken = |w: &World| w.sim.parasites.riders[&tank].shaken;
        assert_eq!(shaken(&w), 0);
        let before = w.get(tank).hp;
        if shot {
            let gun = w.unit(TANK, N, 20, 23);
            w.attack(gun, tank);
        }
        if blast {
            // Somebody who blows up next to it, for 80.
            let bang = w.unit(BANG, N, 20, 21);
            w.step(&[Command::Destroy { id: bang }]);
        }
        let strength = if shot { 30 } else { 80 };
        let lost = before - w.get(tank).hp;
        assert!((1..strength).contains(&lost), "{lost}");
        let held = shaken(&w) - (w.sim.tick() - 1);
        assert_eq!(held, 2 * strength as u64 - 5);
        assert!(w.hidden(drone));
    }
}

#[test]
fn a_blow_holds_the_rider_for_twice_its_damage_less_the_threshold() {
    // 30 damage against a threshold of 5 holds it for 55 ticks. The host
    // has 30 health left for it to finish afterwards, or not.
    for (health, comes_out) in [(20 + 30 + 20, false), (20 + 30 + 20 * 8, true)] {
        let mut w = World::new();
        w.keep_sides();
        let tank = w.unit_hp(TANK, P, 20, 20, health);
        let drone = w.unit(BOT, E, 21, 20);
        w.infest(drone, tank);
        // Neutral, so it fires only when told to.
        let gun = w.unit(TANK, N, 20, 23);
        one_shot(&mut w, gun, tank);
        assert_eq!(
            survives(&mut w, drone, tank, Vec::new()),
            comes_out,
            "{health}"
        );
    }
}

#[test]
fn a_crushed_host_takes_its_rider_with_it() {
    let mut w = World::new();
    w.keep_sides();
    let tank = w.unit(TANK, P, 20, 20);
    let drone = w.unit(BOT, E, 21, 20);
    w.infest(drone, tank);
    let hog = w.unit(HOG, E, 19, 20);
    let mut events = w.step(&[Command::Move {
        id: hog,
        x: centre(20),
        y: centre(20),
    }]);
    for _ in 0..40 {
        if events
            .iter()
            .any(|e| matches!(e, Event::Crushed { id, .. } if *id == tank))
        {
            break;
        }
        events = w.step(&[]);
    }
    assert!(!w.there(tank), "the hog never drove over it");
    assert!(died(&events, drone));
    assert!(!w.there(drone) && !w.hidden(drone));
}

#[test]
fn an_iron_curtain_over_the_host_destroys_the_rider() {
    let mut w = World::new();
    w.keep_sides();
    w.building(TOWER, P, 2, 2);
    let (tank, drone) = w.infested_tank();
    w.run(6);
    assert!(w.sim.power_ready(P, Power::Curtain));
    let events = w.step(&[Command::FirePower {
        owner: P,
        power: Power::Curtain,
        x: 20,
        y: 20,
    }]);
    assert!(w.sim.curtain_ticks(tank) > 0);
    assert!(died(&events, drone));
    assert!(!w.there(drone) && !w.hidden(drone));
    assert_eq!(w.sim.parasite_in(tank), None);
    // Nothing gets in while the curtain is up.
    let late = w.unit(BOT, E, 21, 20);
    assert!(!w.sim.can_attack_target(w.get(late), tank));
}

#[test]
fn a_repair_vehicle_clears_the_rider_out_at_its_first_touch() {
    let mut w = World::new();
    w.keep_sides();
    let (tank, drone) = w.infested_tank();
    let ifv = w.unit(IFV, P, 20, 22);
    let fitter = w.unit(FITTER, P, 20, 23);
    w.step(&[Command::Board {
        id: fitter,
        carrier: ifv,
    }]);
    for _ in 0..60 {
        if !w.sim.passengers(ifv).is_empty() {
            break;
        }
        w.step(&[]);
    }
    assert!(w.sim.can_repair_vehicle(ifv, tank));
    let mut events = w.step(&[Command::RepairVehicle {
        id: ifv,
        target: tank,
    }]);
    events.extend(w.run(3));
    assert!(died(&events, drone));
    assert_eq!(w.sim.parasite_in(tank), None);
    assert!(!w.hidden(drone) && w.there(tank));
}

#[test]
fn a_depot_takes_the_rider_off_a_vehicle_that_drives_to_it() {
    let mut w = World::new();
    w.keep_sides();
    let depot = w.building(DEPOT, P, 30, 20);
    let theirs = w.building(DEPOT, E, 30, 40);
    let (tank, drone) = w.infested_tank();
    let well = w.unit(TANK, P, 20, 26);
    let enters = |w: &World, id, depot| {
        let building = w.sim.buildings().iter().find(|b| b.id == depot).unwrap();
        w.sim.can_enter_support(w.get(id), building)
    };
    assert!(enters(&w, tank, depot));
    assert!(!enters(&w, tank, theirs), "not the enemy's depot");
    assert!(!enters(&w, well, depot), "nothing to take off");
    w.step(&[Command::EnterBuilding {
        id: tank,
        building: depot,
    }]);
    let mut events = Vec::new();
    for _ in 0..200 {
        if w.sim.parasite_in(tank).is_none() {
            break;
        }
        events = w.step(&[]);
    }
    assert!(died(&events, drone));
    assert!(w.there(tank) && !w.hidden(drone));
    let u = w.get(tank);
    assert!(u.x > centre(28), "it drove there: {:?}", u.x);
    let hp = u.hp;
    w.run(60);
    assert_eq!(w.get(tank).hp, hp, "the biting stopped");
}

#[test]
fn a_depot_order_goes_when_the_rider_or_the_vehicle_does() {
    let mut w = World::new();
    w.keep_sides();
    let depot = w.building(DEPOT, P, 30, 20);
    let tank = w.unit_hp(TANK, P, 20, 20, 60);
    let drone = w.unit(BOT, E, 21, 20);
    w.infest(drone, tank);
    w.step(&[Command::EnterBuilding {
        id: tank,
        building: depot,
    }]);
    // It dies on the way, and the save on the next tick must load.
    w.run(60);
    assert!(!w.there(tank) && w.there(drone));
}

#[test]
fn a_grinder_swallows_the_rider_with_the_vehicle() {
    let mut w = World::new();
    w.keep_sides();
    let mill = w.building(MILL, P, 24, 20);
    let (tank, drone) = w.infested_tank();
    w.step(&[Command::EnterBuilding {
        id: tank,
        building: mill,
    }]);
    let mut events = Vec::new();
    for _ in 0..200 {
        if !w.there(tank) {
            break;
        }
        events = w.step(&[]);
    }
    assert!(!w.there(tank) && !w.there(drone) && !w.hidden(drone));
    assert!(died(&events, drone));
}

#[test]
fn a_host_that_changes_sides_keeps_its_rider() {
    let mut w = World::new();
    w.keep_sides();
    let (tank, drone) = w.infested_tank();
    w.step(&[Command::AssignOwner { id: tank, owner: E }]);
    let hp = w.get(tank).hp;
    w.run(20);
    assert_eq!(w.sim.parasite_in(tank), Some(drone));
    assert!(w.get(tank).hp < hp);
}

/// ModEnc: a parasite that cannot go on water is gone when its host dies
/// there, even with ground alongside.
#[test]
fn a_rider_over_water_is_lost_with_its_host() {
    let mut w = World::new();
    w.keep_sides();
    let mut grid = TerrainGrid::new(0, 0, 60, 60);
    grid.cell_mut(20, 20).unwrap().ground = crate::terrain::Ground::Water;
    w.sim.set_terrain(grid);
    let (tank, drone) = w.infested_tank();
    let events = w.step(&[Command::Destroy { id: tank }]);
    assert!(died(&events, drone));
    assert!(!w.there(drone) && !w.hidden(drone));
}

/// One of the drone's own side sticks a bomb on it, and then it goes into a
/// tank. Returns the tank, the drone and a friend next to the tank.
fn bombed_rider(hp: i64) -> (World, u32, u32, u32) {
    let all = ["100%"; 11].join(",");
    let mut w = World::with_rules(
        true,
        &format!(
            "[Man]\nPrimary=Stick\nIvan=yes\n[Stick]\nDamage=1\nROF=10\nRange=1.5\n\
             Projectile=Ray\nWarhead=Glue\n[Glue]\nIvanBomb=yes\nVerses={all}\n\
             [CombatDamage]\nIvanTimedDelay=100\nIvanDamage=90\nIvanWarhead=Boom\n"
        ),
    );
    w.sim.configure_demolitions(&kinds(), &w.rules);
    w.keep_sides();
    let drone = w.unit(BOT, E, 22, 20);
    let man = w.unit(MAN, E, 23, 20);
    w.attack(man, drone);
    for _ in 0..20 {
        w.step(&[]);
    }
    assert!(w.sim.bomb_on(drone).is_some());
    w.step(&[Command::Remove { id: man }]);
    let tank = w.unit_hp(TANK, P, 20, 20, hp);
    w.infest(drone, tank);
    let near = w.unit_hp(HOG, P, 20, 21, 1000);
    (w, tank, drone, near)
}

#[test]
fn a_bomb_on_a_rider_waits_inside_and_goes_off_when_the_rider_dies_there() {
    // The fuse ends after 100 ticks. Nothing happens while it is inside.
    let (mut w, tank, drone, near) = bombed_rider(2000);
    w.run(120);
    assert_eq!(w.sim.parasite_in(tank), Some(drone));
    assert!(w.sim.bomb_on(drone).is_some());
    assert_eq!(w.get(near).hp, 1000);
    // A repair vehicle, a depot or the Iron Curtain destroys the drone.
    w.sim.cure(tank);
    assert!(died(&w.step(&[]), drone));
    assert!(w.sim.bomb_on(drone).is_none());
    assert_eq!(w.get(near).hp, 910);

    // A gun that finishes the tank takes the drone along. It is neutral, so it
    // leaves the friend alone.
    let (mut w, tank, drone, near) = bombed_rider(100);
    let gun = w.unit(TANK, N, 20, 23);
    let events = w.attack(gun, tank);
    assert!(!survives(&mut w, drone, tank, events));
    w.step(&[]);
    assert!(w.sim.bomb_on(drone).is_none());
    assert_eq!(w.get(near).hp, 910);
}
