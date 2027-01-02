use super::*;
use crate::combat::{PRIMARY, SECONDARY};
use crate::terrain::Loco;
use crate::{Command, Event, Role, OWNER_ENEMY};
use yr_formats::IniFile;

fn setup(radius: &str, edge: &str) -> Sim {
    scenario(radius, edge, "", Loco::Track)
}

fn scenario(radius: &str, edge: &str, flags: &str, target: Loco) -> Sim {
    let data = format!(
        "[VehicleTypes]\n0=Truck\n[Truck]\nPrimary=Rocket\n[Rocket]\nDamage=80\nROF=120\n\
         Range=10\nSpeed=32\nProjectile=Dart\nWarhead=Shock\n[Dart]\nImage=Tip\n{flags}\n\
         [Shock]\nCellSpread={radius}\nPercentAtMax={edge}\n\
         Verses=100%,50%,0%,100%,100%,100%,100%,100%,100%,100%,100%"
    );
    let rules = Rules::load(&IniFile::parse(&data), &IniFile::default());
    let mut sim = Sim::new(20);
    sim.configure_blasts(&["Truck".into()], &rules);
    let spawn = |x, y, armor, loco, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x) + Fix::from_raw(128),
        y: Fix::from_int(y) + Fix::from_raw(128),
        loco,
        speed: Fix::ZERO,
        hp: 200,
        armor,
        weapon,
    };
    sim.step(&[
        spawn(
            1,
            8,
            0,
            Loco::Track,
            WeaponSpec::from_rules(&rules, "Rocket"),
        ),
        spawn(8, 8, 0, target, None),
        spawn(9, 8, 1, Loco::Foot, None),
        spawn(10, 8, 0, Loco::Track, None),
        spawn(8, 7, 2, Loco::Track, None),
        spawn(8, 9, 0, Loco::Fly, None),
        spawn(10, 9, 0, Loco::Ship, None),
        Command::PlaceBuilding {
            kind: 2,
            x: 6,
            y: 10,
            w: 4,
            h: 3,
            hp: 300,
            armor: 0,
            power: 0,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    sim
}

fn arrival(sim: &mut Sim) -> Vec<Event> {
    for _ in 0..20 {
        sim.step(&[]);
        let events = sim.drain_events();
        if sim.projectiles.is_empty() {
            return events;
        }
    }
    panic!("projectile failed to arrive");
}

#[test]
fn armour_footprints_and_aircraft_are_checked_once_at_arrival() {
    let mut sim = setup("2", "25%");
    assert_eq!(sim.projectiles.len(), 1);
    sim.units[3].role = Role::Harvester;
    let events = arrival(&mut sim);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Impact { .. }))
            .count(),
        1
    );
    let hits: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Hit { target, damage, .. } => Some((*target, *damage)),
            _ => None,
        })
        .collect();
    assert_eq!(hits, [(2, 80), (3, 25), (4, 20), (8, 20)]);
    assert_eq!(sim.buildings[0].hp, 280);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::BuildingDamaged {
            target: 8,
            before: 300,
            after: 280,
            ..
        }
    )));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::HarvesterDamaged { .. })));
    let mut anti_air = setup("2", ".25");
    anti_air.units[1].loco = Loco::Fly;
    let events = arrival(&mut anti_air);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Hit { .. }))
            .count(),
        1
    );
}

#[test]
fn fractional_radius_rejects_even_one_lepton_outside_the_circle() {
    let mut sim = setup("1.5", ".5");
    let p = &sim.blasts.0[&0][&PRIMARY];
    let at = |x, y| {
        p.damage_at(
            (Fix::ZERO, Fix::ZERO),
            (Fix::from_raw(x), Fix::from_raw(y)),
            0,
        )
    };
    assert_eq!(at(0, 0), 80);
    assert_eq!(at(192, 0), 60);
    assert_eq!(at(384, 0), 40);
    assert_eq!(at(385, 0), 0);
    assert_eq!(at(384, 1), 0);
    assert_eq!(at(i32::MIN, i32::MAX), 0);
    let mut same = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.step(&[Command::Destroy { id: 1 }]);
    same.step(&[Command::Destroy { id: 1 }]);
    // A unit enters the radius after release. Its previous position must not matter.
    for s in [&mut sim, &mut same] {
        s.units.last_mut().unwrap().x = s.units[0].x;
    }
    assert_eq!(arrival(&mut sim), arrival(&mut same));
    assert_eq!(sim.state_hash(), same.state_hash());
    assert_eq!(sim.units.last().unwrap().hp, 147);
}

#[test]
fn lethal_secondary_hit_uses_one_origin_even_with_simultaneous_impacts() {
    let mut sim = setup("2", "25%");
    let shot = sim.projectiles[0];
    sim.projectiles.push(shot);
    sim.units[2].hp = 25;
    let events = arrival(&mut sim);
    let fatal: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::FatalHit {
                target: 3, origin, ..
            } => Some(*origin),
            _ => None,
        })
        .collect();
    assert_eq!(fatal, [shot.origin]);
    assert_eq!(sim.units[1].hp, 40);
    assert!(!sim.units.iter().any(|u| u.id == 3));
    assert_eq!(sim.buildings[0].hp, 260);
}

#[test]
fn blast_parameters_and_armed_rounds_are_hashed_and_bounded_on_restore() {
    let sim = setup("2", "25%");
    let mut previous = setup("0", "25%");
    assert_eq!(
        sim.setup_fingerprint_bytes().unwrap(),
        previous.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(sim.state_hash(), setup("2", ".33").state_hash());
    assert_ne!(sim.state_hash(), setup("1", ".25").state_hash());
    let mut unarmed = sim.clone();
    unarmed.projectiles[0].blast = None;
    assert_ne!(sim.state_hash(), unarmed.state_hash());
    let bytes = previous.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("\"blast"));
    previous = Sim::from_save_bytes(&bytes).unwrap();
    arrival(&mut previous);
    assert_eq!(previous.units[2].hp, 200);
    for radius in ["-1", "257", "99999999", "bad"] {
        assert!(setup(radius, ".25").blasts.empty());
    }
    for i in 0..7 {
        let mut bad = sim.clone();
        let p = bad.blasts.0.get_mut(&0).unwrap().get_mut(&PRIMARY).unwrap();
        match i {
            0 => p.radius = 0,
            1 => p.radius = MAX_RADIUS + 1,
            2 => p.edge = SCALE + 1,
            3 => p.damage[1] = i64::MAX,
            4 => bad.projectiles[0].blast = Some(Key(0, SECONDARY.into())),
            5 => p.airburst = true,
            _ => bad.projectiles[0].damage += 1,
        }
        assert_ne!(sim.state_hash(), bad.state_hash());
        assert!(bad.save_bytes().is_err());
    }
}

#[test]
fn only_configured_anti_air_flak_can_splash_an_instant_hit() {
    for (flags, neighbour_hp) in [
        ("Inviso=yes\nAA=yes\nAG=no\nFlakScatter=yes", 150),
        ("Inviso=yes\nAA=yes\nAG=yes\nFlakScatter=yes", 200),
        ("Inviso=yes\nAA=yes\nAG=no", 200),
    ] {
        let mut sim = scenario("2", ".25", flags, Loco::Fly);
        assert!(sim.projectiles.is_empty());
        assert_eq!(sim.units[1].hp, 120);
        assert_eq!(sim.units[5].hp, neighbour_hp);
        assert_eq!(sim.units[2].hp, 200);
        assert_eq!(sim.buildings[0].hp, 300);
        assert_eq!(
            sim.drain_events()
                .iter()
                .filter(|e| matches!(e, Event::Impact { .. }))
                .count(),
            1
        );
        let restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        assert_eq!(sim.state_hash(), restored.state_hash());
    }
}
