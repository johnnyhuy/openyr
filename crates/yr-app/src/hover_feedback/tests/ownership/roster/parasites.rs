//! Build the attack dogs and the Terror Drone that roster 7 adds, and let
//! each one leap (#1852).
use super::super::*;
use super::{beside, build, own, resume, slot, start, unit, MAP};
use yr_app::{
    audio::AudioScene,
    match_config::{Country, MatchConfig, ROSTER_PARASITES},
    session, snapshot,
};
use yr_render::sprites::SpriteBank;
use yr_sim::{terrain::Loco, Command, Event, Fix, OWNER_ENEMY, OWNER_PLAYER};

/// A match between two countries, so that the player can be given a
/// building of the other one, as if captured.
fn against(root: &str, own: Country, enemy: Country) -> Session {
    let mut config = MatchConfig::default();
    for (index, player) in config.players.iter_mut().enumerate() {
        player.start = Some(1 - index as u8);
        player.country = if index == 0 { own } else { enemy };
    }
    let units = session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut s = session::load_with_config(root, MAP, 42, units, config).unwrap();
    s.sim.set_ai(None);
    s
}

/// Save, load into a fresh session, and compare the two for twenty ticks.
fn resume_as(root: &str, own: Country, enemy: Country, s: &mut Session) {
    let saved = snapshot::encode(s).unwrap();
    let mut copy = against(root, own, enemy);
    snapshot::restore(&mut copy, &saved).unwrap();
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
    for _ in 0..20 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
    }
}

/// Order the dog from the barracks and wait until it walks clear.
fn train(s: &mut Session, id: &str) -> u32 {
    let slot = slot(s, id);
    let ticks = u64::from(s.buildables[slot].ticks);
    let known: Vec<u32> = s.sim.units().iter().map(|u| u.id).collect();
    let order = s.produce(slot).unwrap();
    s.step(&[order]);
    for _ in 0..ticks * 2 + 200 {
        s.step(&[]);
        let born =
            (s.sim.units().iter()).find(|u| usize::from(u.kind) == slot && !known.contains(&u.id));
        if let Some(u) = born.filter(|u| !u.leaving_barracks() && u.target.is_none()) {
            return u.id;
        }
    }
    panic!("{id} never came out");
}

fn enemy(s: &mut Session, kind: &str, at: (Fix, Fix), loco: Loco, armor: u8) -> u32 {
    let id = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == kind).unwrap() as u16;
    s.step(&[
        Command::Spawn {
            kind,
            x: at.0,
            y: at.1,
            loco,
            speed: Fix::ZERO,
            hp: 1000,
            armor,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        },
    ]);
    id
}

fn on_map(s: &Session, id: u32) -> bool {
    s.sim.units().iter().any(|u| u.id == id)
}

/// Order the hunter at its prey and step until it leaves the map. The shot
/// that it turned into has art of its own, and its attack is heard once.
fn leap(root: &str, s: &mut Session, hunter: u32, prey: u32, report: &str) {
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, s, out).unwrap();
    s.sim.drain_events();
    s.step(&[Command::Attack {
        id: hunter,
        target: prey,
    }]);
    for _ in 0..200 {
        let events = s.sim.drain_events();
        audio.update(s, &events);
        if !on_map(s, hunter) {
            break;
        }
        s.step(&[]);
    }
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    let heard = cues
        .lines()
        .filter(|l| l.split('\t').nth(2) == Some(report));
    assert_eq!(heard.count(), 1, "{cues}");
    assert!(!on_map(s, hunter), "it never leapt");
    let shot = (s.sim.projectiles().iter())
        .filter_map(|p| p.origin)
        .find(|o| o.shooter == hunter);
    if let Some(source) = shot.and_then(|o| o.weapon) {
        let art = bank.get_projectile_directed(source, Some((1, 0)));
        assert!(art.is_some(), "the leap has no art");
    }
}

fn check_dog(root: &str, mut s: Session, id: &str) {
    let dog = train(&mut s, id);
    let country = s.match_config.players[0].country;
    let foe = s.match_config.players[1].country;
    resume_as(root, country, foe, &mut s);
    let prey = beside(&s, dog, 3);
    let man = enemy(&mut s, foe.side().force()[3], prey, Loco::Foot, 0);
    leap(root, &mut s, dog, man, "DogAttack");
    // A save with the dog in the air goes on the same.
    resume_as(root, country, foe, &mut s);
    // The soldier has far more health than the teeth print.
    for _ in 0..60 {
        if on_map(&s, dog) {
            break;
        }
        s.step(&[]);
    }
    assert!(on_map(&s, dog) && !on_map(&s, man), "{id}");
    assert_eq!(
        (unit(&s, dog).x, unit(&s, dog).y),
        prey,
        "{id} lands where the soldier stood"
    );
    let tank = beside(&s, dog, 3);
    let tank = enemy(&mut s, foe.side().force()[2], tank, Loco::Track, 5);
    assert!(!s.sim.can_attack_target(unit(&s, dog), tank), "{id}");
}

fn check_own_dog(country: Country, id: &str) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    check_dog(root, against(root, country, country), id);
}

fn check_captured_dog(enemy: Country, id: &str, needs: &str) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = against(root, Country::Yuri, enemy);
    let slot = slot(&s, id);
    assert!(s.produce(slot).is_none(), "{id} must wait for {needs}");
    own(&mut s, needs);
    check_dog(root, s, id);
}

#[test]
fn retail_allied_attack_dog_kills_a_soldier_with_one_leap() {
    check_own_dog(Country::America, "ADOG");
}

#[test]
fn retail_soviet_attack_dog_kills_a_soldier_with_one_leap() {
    check_own_dog(Country::Russia, "DOG");
}

#[test]
fn retail_yuri_trains_the_allied_dog_in_a_captured_barracks() {
    check_captured_dog(Country::America, "YADOG", "GAPILE");
}

#[test]
fn retail_yuri_trains_the_soviet_dog_in_a_captured_barracks() {
    check_captured_dog(Country::Russia, "YDOG", "NAHAND");
}

#[test]
fn retail_terror_drone_takes_a_tank_apart_from_inside() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let (mut s, drone) = build(root, Country::Russia, "DRON", None);
    let prey = beside(&s, drone, 3);
    let tank = enemy(&mut s, "HTNK", prey, Loco::Track, 5);
    leap(root, &mut s, drone, tank, "TerrorDroneAttack");
    for _ in 0..60 {
        if s.sim.parasite_in(tank).is_some() {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(s.sim.parasite_in(tank), Some(drone));
    assert_eq!(unit(&s, tank).hp, 950);
    let mut tilted = false;
    for _ in 0..8 {
        s.step(&[]);
        tilted |= s.vehicle_tilt(tank) != [0; 2];
    }
    assert!(tilted, "the tank rocks when bitten");
    resume(root, Country::Russia, &mut s);
    s.sim.drain_events();
    let mut bites = Vec::new();
    for _ in 0..1500 {
        for e in s.sim.drain_events() {
            if matches!(e, Event::Hit { target, damage: 50, .. } if target == tank) {
                bites.push(s.sim.tick());
            }
        }
        if !on_map(&s, tank) {
            break;
        }
        s.step(&[]);
    }
    assert!(!on_map(&s, tank), "the tank held out");
    assert!(bites.windows(2).all(|w| w[1] - w[0] == 60), "{bites:?}");
    assert!(on_map(&s, drone), "the drone comes out");
    assert_eq!(unit(&s, drone).owner, OWNER_PLAYER);
}

#[test]
fn retail_sidebar_offers_each_side_its_own_dog_and_drone() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, want) in [
        (Country::America, vec!["ADOG"]),
        (Country::Russia, vec!["DOG", "DRON"]),
        (Country::Yuri, vec!["YADOG", "YDOG"]),
    ] {
        let s = start(root, country);
        let offered: Vec<&str> = (s.buildables.iter())
            .filter(|b| ROSTER_PARASITES.contains(&b.id.as_str()))
            .map(|b| b.id.as_str())
            .collect();
        assert_eq!(offered, want, "{country:?}");
        // The earlier list keeps its slots and gets none of them.
        let earlier = MatchConfig {
            roster: 6,
            ..Default::default()
        };
        let before =
            session::load_with_config(root, MAP, 42, session::StartOptions::default(), earlier)
                .unwrap();
        assert!(before
            .buildables
            .iter()
            .all(|b| !ROSTER_PARASITES.contains(&b.id.as_str())));
    }
    let s = start(root, Country::Russia);
    assert!(s.sim.has_parasites());
    assert!(slot(&s, "DOG") > slot(&s, "IVAN"));
}
