use super::*;
use crate::{terrain::Loco, Command, Event, TerrainGrid, OWNER_PLAYER};
use yr_formats::IniFile;

const DUAL: &str = "[VehicleTypes]
0=Skiff
[AircraftTypes]
0=Package
[Skiff]
Primary=Water
Secondary=Launch
Spawns=Package
[Water]
Damage=5
ROF=90
Range=4
Projectile=Float
Speed=8
Warhead=Trigger
[Float]
Image=FLOAT
[Launch]
Damage=1
ROF=240
Range=12
Projectile=Command
Spawner=yes
Warhead=Trigger
[Trigger]
[Command]
Inviso=yes
[Package]
MissileSpawn=yes
Speed=32
[General]
TestType=Package
TestDamage=70
TestPauseFrames=2
TestTiltFrames=3
[CombatDamage]
TestWarhead=Payload
[Payload]
Verses=50%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

fn launch(ground: Ground, x: i32) -> Sim {
    launch_with(ground, x, DUAL)
}

fn launch_with(ground: Ground, x: i32, text: &str) -> Sim {
    let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
    let mut sim = Sim::new(32);
    let mut terrain = TerrainGrid::new(0, 0, 18, 8);
    terrain.cell_mut(2, 2).unwrap().ground = Ground::Water;
    terrain.cell_mut(x as u16, 2).unwrap().ground = ground;
    sim.set_terrain(terrain);
    sim.configure_launchers(&["Skiff".into()], &rules);
    let spawn = |x, kind, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(2),
        loco: Loco::Ship,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon,
    };
    sim.step(&[
        spawn(2, 0, WeaponSpec::trigger(&rules, "Water")),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn(x, 1, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    sim
}

#[test]
fn dual_weapon_range_and_flight_use_the_same_target_class() {
    let mut water = launch(Ground::Water, 5);
    assert!(water.projectiles[0].launch.is_none());
    assert!(water.drain_events().iter().any(|e| matches!(
        e,
        Event::Fired {
            secondary: false,
            ..
        }
    )));
    for _ in 0..30 {
        water.step(&[]);
    }
    assert_eq!(water.units[1].hp, 95);
    assert!(launch(Ground::Water, 10).projectiles.is_empty());

    let mut land = launch(Ground::Clear, 10);
    let p = land.projectiles[0];
    assert_eq!(land.units[1].hp, 100);
    assert_eq!(p.launch.unwrap().remaining, 4);
    assert_eq!(land.projectile_motion(&p), Some((Fix::ZERO, Fix::ZERO)));
    assert!(land.drain_events().iter().any(|e| matches!(
        e,
        Event::Fired {
            secondary: true,
            ..
        }
    )));
    let mut hits = 0;
    for i in 1..=24 {
        land.step(if i == 1 {
            &[Command::Destroy { id: 1 }]
        } else {
            &[]
        });
        for event in land.drain_events() {
            if let Event::Impact {
                target: 2, origin, ..
            } = event
            {
                hits += 1;
                assert_eq!(i, 20);
                assert_eq!(origin.unwrap().damage, 70);
            }
        }
        if i == 2 || i == 9 {
            let save = land.save_bytes().unwrap();
            let loaded = Sim::from_save_bytes(&save).unwrap();
            assert_eq!(land.state_hash(), loaded.state_hash());
            land = loaded;
        }
    }
    assert_eq!(hits, 1);
    assert_eq!(land.units[0].hp, 65);
}

#[test]
fn loss_before_or_after_liftoff_cancels_the_payload() {
    for extra in [0, 9] {
        let mut sim = launch(Ground::Clear, 10);
        for _ in 0..extra {
            sim.step(&[]);
        }
        assert_eq!(sim.projectiles.len(), 1);
        sim.drain_events();
        sim.step(&[Command::Destroy { id: 2 }]);
        assert!(sim.projectiles.is_empty());
        assert!(!sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Impact { .. } | Event::ProjectileMoved { .. })));
    }
}

#[test]
fn delay_changes_the_state_hash_and_invalid_launch_state_is_rejected() {
    let sim = launch(Ground::Clear, 10);
    let mut other = sim.clone();
    other.projectiles[0].launch.as_mut().unwrap().remaining -= 1;
    assert_ne!(sim.state_hash(), other.state_hash());
    other.projectiles[0].launch.as_mut().unwrap().remaining = 6;
    assert!(other.save_bytes().is_err());
    let mut moved = sim.clone();
    moved.projectiles[0].x += Fix::ONE;
    assert!(moved.save_bytes().is_err());
    let mut lost = sim.clone();
    lost.launchers = Launchers::default();
    assert!(lost.save_bytes().is_err());
}

fn profile(rate: &str) -> String {
    DUAL.replace("Speed=32", "Speed=2").replace(
        "TestType=Package",
        &format!("TestType=Package\nTestAcceleration={rate}"),
    )
}

#[test]
fn accelerated_flight_caps_speed_after_lift_and_only_hits_on_arrival() {
    let mut sim = launch_with(Ground::Clear, 3, &profile("0.4"));
    let start = sim.projectiles[0].x;
    sim.step(&[Command::Destroy { id: 1 }]);
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert_eq!(sim.projectiles[0].x, start);
    assert_eq!(sim.projectiles[0].launch.unwrap().remaining, 0);
    sim.drain_events();
    for travelled in [1, 4, 9, 16, 24, 32, 40, 48] {
        sim.step(&[]);
        assert_eq!((sim.projectiles[0].x - start).raw(), travelled);
        let bytes = sim.save_bytes().unwrap();
        sim = Sim::from_save_bytes(&bytes).unwrap();
    }
    for _ in 0..27 {
        sim.step(&[]);
    }
    assert!(sim.projectiles.is_empty());
    assert_eq!(sim.units[0].hp, 65);
    assert_eq!(
        sim.drain_events()
            .iter()
            .filter(|e| matches!(e, Event::Impact { .. }))
            .count(),
        1
    );
}

#[test]
fn tiny_steps_accumulate_without_phantom_trails_and_lost_targets_cancel() {
    let mut sim = launch_with(Ground::Clear, 6, &profile("0.01"));
    let start = sim.projectiles[0].x;
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.projectiles[0].x, start);
    assert!(!sim
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::ProjectileMoved { .. })));
    sim.step(&[]);
    assert_eq!((sim.projectiles[0].x - start).raw(), 1);
    sim.step(&[Command::Destroy { id: 2 }]);
    assert!(sim.projectiles.is_empty());
    assert!(!sim
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::Impact { .. })));
}

#[test]
fn absent_rate_keeps_old_saves_and_water_shots_keep_their_speed() {
    let old = launch(Ground::Clear, 5);
    let bad = launch_with(
        Ground::Clear,
        5,
        &DUAL.replace("TestDamage=70", "TestDamage=70\nTestAcceleration=bad"),
    );
    assert_eq!(old.state_hash(), bad.state_hash());
    assert_eq!(old.save_bytes().unwrap(), bad.save_bytes().unwrap());
    let mut water = launch_with(Ground::Water, 5, &profile("0.4"));
    assert!(water.projectiles[0].launch.is_none());
    let first = water.projectiles[0].x;
    water.step(&[]);
    assert_eq!((water.projectiles[0].x - first).raw(), 32);
    let huge = launch_with(Ground::Clear, 5, &profile("9000000000000"));
    assert_eq!(huge.launchers.0[&0].acceleration, Some(8_000_000));
    assert!(huge.save_bytes().is_ok());
}

#[test]
fn motor_state_is_hashed_and_validated_before_resume() {
    let mut sim = launch_with(Ground::Clear, 5, &profile("0.4"));
    let mut invalid = sim.clone();
    invalid.projectiles[0].launch.as_mut().unwrap().motor = None;
    assert!(invalid.save_bytes().is_err());
    for rate in [0, -1, 8_000_001] {
        let mut invalid = sim.clone();
        invalid.launchers.0.get_mut(&0).unwrap().acceleration = Some(rate);
        assert_ne!(sim.state_hash(), invalid.state_hash());
        assert!(invalid.save_bytes().is_err());
    }
    for _ in 0..5 {
        sim.step(&[]);
    }
    let motor = sim.projectiles[0].launch.unwrap().motor.unwrap();
    assert_eq!(motor.speed, 1_600_000);
    assert_eq!(motor.remainder, [600_000, 0]);
    let mut waiting = launch_with(Ground::Clear, 5, &profile("0.4"));
    waiting.projectiles[0].launch.as_mut().unwrap().motor = Some(motor);
    assert!(waiting.save_bytes().is_err());
    for (speed, x, valid) in [
        (3_200_000, 600_000, true),
        (1_600_000, 599_999, true),
        (1_600_000, -1_000_000, false),
        (0, 1, false),
        (1, 0, false),
        (9_600_000, 0, false),
    ] {
        let mut other = sim.clone();
        other.projectiles[0].launch.as_mut().unwrap().motor = Some(Motor {
            speed,
            remainder: [x, 0],
        });
        assert_ne!(other.state_hash(), sim.state_hash());
        assert_eq!(other.save_bytes().is_ok(), valid);
    }
}
