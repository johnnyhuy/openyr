//! Older matches, the hash and damaged saves. Every other test already loads
//! a save before each of its ticks.
use super::*;

#[test]
fn a_match_without_parasites_keeps_the_old_shot() {
    let mut w = World::with(false);
    assert!(!w.sim.has_parasites());
    w.keep_sides();
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit_hp(MAN, E, 11, 10, 500);
    w.attack(dog, man);
    w.run(40);
    // The teeth are an ordinary gun and the dog never leaves the map.
    assert!(w.there(dog) && w.get(man).hp < 500 && w.get(man).hp % 10 == 0);
    let bytes = w.sim.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes[12..]).contains("\"parasites\""));
    let key = |on| World::with(on).sim.setup_fingerprint_bytes().unwrap();
    assert_eq!(key(true), key(false));
    let hash = |on| World::with(on).sim.state_hash();
    assert_ne!(hash(true), hash(false));
}

#[test]
fn the_hash_follows_who_rides_and_how_long_to_the_next_bite() {
    let mut w = World::new();
    w.keep_sides();
    w.infested_tank();
    let mut other = w.sim.clone();
    let host = *other.parasites.riders.keys().next().unwrap();
    assert_eq!(other.state_hash(), w.sim.state_hash());
    other.parasites.riders.get_mut(&host).unwrap().bite_in -= 1;
    assert_ne!(other.state_hash(), w.sim.state_hash());
    let mut other = w.sim.clone();
    other.parasites.riders.get_mut(&host).unwrap().shaken += 1;
    assert_ne!(other.state_hash(), w.sim.state_hash());
}

#[test]
fn damaged_parasite_saves_are_refused() {
    let mut w = World::new();
    w.keep_sides();
    let (tank, drone) = w.infested_tank();
    let dog = w.unit(PUP, P, 10, 10);
    w.unit(MAN, E, 11, 10);
    assert!(w.hidden(dog));
    assert!(w.sim.save_bytes().is_ok());
    let refused = |damage: &dyn Fn(&mut Sim)| {
        let mut bad = w.sim.clone();
        damage(&mut bad);
        assert!(bad.save_bytes().is_err());
    };
    refused(&|s| s.parasites.riders.get_mut(&tank).unwrap().bite_in = 0);
    refused(&|s| s.parasites.riders.get_mut(&tank).unwrap().bite_in = 99);
    refused(&|s| s.parasites.riders.get_mut(&tank).unwrap().unit.hp = 0);
    // No blow holds a rider for that long.
    refused(&|s| s.parasites.riders.get_mut(&tank).unwrap().shaken = u64::MAX);
    refused(&|s| {
        // A host that is not there.
        let rider = s.parasites.riders.remove(&tank).unwrap();
        s.parasites.riders.insert(900, rider);
    });
    refused(&|s| {
        // One unit cannot be in two places.
        let twin = s.units.iter().find(|u| u.id == tank).unwrap().clone();
        s.parasites.riders.get_mut(&tank).unwrap().unit.id = twin.id;
    });
    refused(&|s| s.parasites.riders.get_mut(&tank).unwrap().unit.kind = TANK);
    refused(&|s| s.projectiles.clear());
    refused(&|s| {
        let id = s.parasites.leaping[&dog].id;
        s.parasites.leaping.get_mut(&id).unwrap().id = id + 100;
    });
    refused(&|s| s.parasites.hunters.clear());
    let _ = drone;
}
