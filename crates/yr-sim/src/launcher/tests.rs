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
    let rules = Rules::load(&IniFile::parse(DUAL), &IniFile::default());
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
