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

pub(super) fn launch_with(ground: Ground, x: i32, text: &str) -> Sim {
    let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
    let mut sim = Sim::new(32);
    let mut terrain = TerrainGrid::new(0, 0, 18, 8);
    terrain.cell_mut(2, 2).unwrap().ground = Ground::Water;
    terrain.cell_mut(x as u16, 2).unwrap().ground = ground;
    sim.set_terrain(terrain);
    sim.configure_launchers(&["Skiff".into()], &rules);
    sim.configure_blasts(&["Skiff".into()], &rules);
    sim.configure_bursts(&["Skiff".into()], &rules);
    sim.configure_minimum_ranges(&["Skiff".into()], &rules);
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
fn saved_land_missile_cannot_lose_its_blast_or_use_the_water_weapon() {
    let text = DUAL
        .replace("[Trigger]", "[Trigger]\nCellSpread=1")
        .replace("[Payload]", "[Payload]\nCellSpread=2")
        .replace("Damage=5", "Damage=35");
    let sea = launch_with(Ground::Water, 5, &text);
    let mut land = launch_with(Ground::Clear, 5, &text);
    let missile = land.projectiles[0];
    let torpedo = sea.projectiles[0];
    assert_eq!(missile.damage, torpedo.damage);
    assert!(missile.blast.is_some() && torpedo.blast.is_some());
    assert_ne!(missile.blast, torpedo.blast);
    land.save_bytes().unwrap();
    land.projectiles[0].blast = torpedo.blast;
    assert!(land.save_bytes().is_err());
    land.projectiles[0].blast = None;
    assert!(land.save_bytes().is_err());
}

#[test]
fn dual_weapon_range_and_flight_use_the_same_target_class() {
    let mut water = launch(Ground::Water, 5);
    assert!(!water.attack_uses_secondary(1, 2));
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
    assert!(land.attack_uses_secondary(1, 2));
    assert!(!land.attack_uses_secondary(1, 999));
    assert_eq!(
        land.missile_source(0, true, false),
        p.origin.unwrap().weapon
    );
    assert_eq!(land.missile_source(0, false, false), None);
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

pub(crate) fn paired() -> String {
    DUAL.replace(
        "Spawns=Package",
        "Spawns=Package\nSpawnsNumber=2\nSpawnRegenRate=25\nSpawnReloadRate=4",
    )
    .replace("ROF=240", "ROF=12\nBurst=2")
}

#[test]
fn a_pair_needs_both_the_weapon_order_and_the_slots() {
    for text in [
        paired().replace("Burst=2", ""),
        paired().replace("SpawnsNumber=2", "SpawnsNumber=1"),
        paired().replace("SpawnRegenRate=25", "SpawnRegenRate=0"),
        paired().replace("SpawnReloadRate=4", "SpawnReloadRate=-1"),
        paired().replace("SpawnsNumber=2", "SpawnsNumber=65537"),
        paired().replace("SpawnRegenRate=25", "SpawnRegenRate=65536"),
    ] {
        let mut sim = launch_with(Ground::Clear, 10, &text);
        assert!(sim.launchers.0[&0].rack.is_none());
        for _ in 0..11 {
            sim.step(&[]);
        }
        assert_eq!(sim.units[0].shots, 1);
        sim.step(&[]);
        assert_eq!(sim.units[0].shots, 2);
    }
    let mut water = launch_with(Ground::Water, 5, &paired());
    for _ in 0..89 {
        water.step(&[]);
    }
    assert_eq!(water.units[0].shots, 1);
    assert!(water.units[0].rack.is_none());
    water.step(&[]);
    assert_eq!(water.units[0].shots, 2);
    assert!(water.projectiles[0].launch.is_none());
}

#[test]
fn each_release_has_its_own_flight_and_reload_requires_both_clocks() {
    for (regen, next) in [(25, 26), (5, 17)] {
        let text = paired().replace("RegenRate=25", &format!("RegenRate={regen}"));
        let mut sim = launch_with(Ground::Clear, 10, &text);
        for _ in 1..next {
            sim.step(&[]);
            if sim.tick() == 5 {
                let a = sim.projectiles[0].launch.unwrap();
                let b = sim.projectiles[1].launch.unwrap();
                assert!(!a.second && b.second);
                assert_eq!((a.remaining, b.remaining), (0, 4));
            }
            if sim.tick() < next {
                assert_eq!(sim.units[0].shots, if sim.tick() < 5 { 1 } else { 2 });
            }
            let bytes = sim.save_bytes().unwrap();
            let other = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(other.state_hash(), sim.state_hash());
            sim = other;
        }
        assert_eq!(sim.units[0].shots, 3);
    }
}

#[test]
fn cancelling_a_pair_neither_retracts_a_live_flight_nor_refunds_a_slot() {
    for command in [
        Command::Stop { id: 1 },
        Command::Destroy { id: 1 },
        Command::Destroy { id: 2 },
        Command::Attack { id: 1, target: 3 },
        Command::Move {
            id: 1,
            x: Fix::ONE,
            y: Fix::ONE,
        },
    ] {
        let mut sim = launch_with(Ground::Clear, 10, &paired());
        sim.drain_events();
        sim.step(&[
            Command::Spawn {
                kind: 1,
                x: Fix::from_int(8),
                y: Fix::from_int(2),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            command,
        ]);
        for _ in 0..23 {
            sim.step(&[]);
        }
        assert_eq!(sim.tick(), 25);
        let events = sim.drain_events();
        assert!(!events.iter().any(|e| matches!(e, Event::Fired { .. })));
        let hits = events
            .iter()
            .filter(|e| matches!(e, Event::Impact { target: 2, .. }))
            .count();
        assert_eq!(hits, usize::from(sim.target_pos(2).is_some()));
        assert!(sim.projectiles.is_empty());
        assert!(sim.save_bytes().is_ok());
    }
}

#[test]
fn follow_up_rechecks_the_target_position_and_weapon() {
    for (x, ground) in [(16, Ground::Clear), (5, Ground::Water)] {
        let mut sim = launch_with(Ground::Clear, 10, &paired());
        sim.units[1].x = Fix::from_int(x);
        sim.terrain
            .as_mut()
            .unwrap()
            .cell_mut(x as u16, 2)
            .unwrap()
            .ground = ground;
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert_eq!(sim.units[0].shots, 1);
        assert_eq!(sim.projectiles.len(), 1);
    }
}

#[test]
fn inner_limit_is_inclusive_and_belongs_to_the_selected_weapon() {
    let rules = DUAL.replace("Range=12", "Range=12\nMinimumRange=5");
    for (x, allowed, fired) in [
        (6, false, 0),
        (7, true, 1),
        (8, true, 1),
        (14, true, 1),
        (15, true, 0),
    ] {
        let sim = launch_with(Ground::Clear, x, &rules);
        let u = &sim.units[0];
        assert_eq!(sim.can_attack_target(u, 2), allowed, "x={x}");
        assert_eq!(u.attack.is_some(), allowed);
        assert_eq!(u.shots, fired);
        if !allowed {
            assert_eq!(u.target, None);
        }
    }
    let water = launch_with(Ground::Water, 5, &rules);
    assert!(water.projectiles[0].launch.is_none());

    let mut land = launch_with(Ground::Clear, 6, &rules);
    land.units[1].y = Fix::from_int(6);
    for offset in [-1, 0, 1] {
        land.units[1].x = Fix::from_int(5) + Fix::from_raw(offset);
        assert_eq!(land.can_attack_target(&land.units[0], 2), offset >= 0);
    }
    let fractional = rules.replace("MinimumRange=5", "MinimumRange=5.5");
    let mut sim = launch_with(Ground::Clear, 7, &fractional);
    for raw in [127, 128, 129] {
        sim.units[1].x = Fix::from_int(7) + Fix::from_raw(raw);
        assert_eq!(sim.can_attack_target(&sim.units[0], 2), raw >= 128);
    }
}

#[test]
fn close_enemy_cannot_mask_an_eligible_target_or_replace_an_order() {
    let rules = DUAL.replace("Range=12", "Range=12\nMinimumRange=5");
    let mut sim = launch_with(Ground::Clear, 5, &rules);
    sim.step(&[
        Command::AssignOwner {
            id: 2,
            owner: crate::OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(9),
            y: Fix::from_int(2),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 3,
            owner: crate::OWNER_ENEMY,
        },
    ]);
    assert_eq!(sim.units[0].attack, Some(3));
    assert_eq!(sim.units[0].shots, 1);
    sim.step(&[Command::Attack { id: 1, target: 2 }]);
    assert_eq!(sim.units[0].attack, Some(3));
    sim.units[2].x = Fix::from_int(6);
    sim.step(&[]);
    assert_eq!(sim.units[0].attack, None);
    assert_eq!(sim.units[0].target, None);
    sim.units[1].x = Fix::from_int(10);
    sim.step(&[]);
    assert_eq!(sim.units[0].attack, Some(2));
}

#[test]
fn entering_the_inner_radius_on_release_cancels_only_the_follow_up() {
    let rules = paired().replace("Range=12", "Range=12\nMinimumRange=5");
    let mut sim = launch_with(Ground::Clear, 7, &rules);
    sim.units[1].loco = Loco::Track;
    sim.units[1].speed = Fix::ONE;
    for _ in 0..3 {
        sim.step(&[]);
    }
    let bytes = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    sim.step(&[]);
    assert_eq!(sim.units[0].shots, 2);
    restored.step(&[Command::Move {
        id: 2,
        x: Fix::from_int(6),
        y: Fix::from_int(2),
    }]);
    assert!(restored.units[1].x < Fix::from_int(7));
    assert_eq!(restored.units[0].shots, 1);
    assert!(restored.units[0].slot_ready(true));
    assert!(!restored.units[0].slot_ready(false));
    for _ in 0..20 {
        restored.step(&[]);
    }
    assert_eq!(restored.units[1].hp, 65);
    assert_eq!(restored.units[0].attack, None);
    assert_eq!(restored.units[0].shots, 1);
}

#[test]
fn old_matches_keep_unrestricted_release_and_their_original_hash() {
    let shots = |min: &str| {
        launch_with(
            Ground::Clear,
            15,
            &DUAL.replace("Range=12", &format!("Range=12\nMinimumRange={min}")),
        )
    };
    let old = launch(Ground::Clear, 15);
    for value in ["0", "-1", "bad", "13", "99999999"] {
        let other = shots(value);
        assert_eq!(old.save_bytes().unwrap(), other.save_bytes().unwrap());
        assert_eq!(old.state_hash(), other.state_hash());
    }
    let limited = shots("5");
    assert_ne!(old.state_hash(), limited.state_hash());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        limited.setup_fingerprint_bytes().unwrap()
    );
    for (sim, expected) in [(old, 1), (limited, 0)] {
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        assert_eq!(copy.state_hash(), sim.state_hash());
        copy.units[1].x = Fix::from_int(5);
        copy.step(&[]);
        assert_eq!(copy.units[0].shots, expected);
        assert_eq!(copy.units[0].target, None);
    }
}

#[test]
fn a_mobile_launcher_closes_on_a_distant_target_but_stops_when_it_gets_too_close() {
    let rules = DUAL.replace("Range=12", "Range=12\nMinimumRange=5");
    let mut sim = launch_with(Ground::Clear, 16, &rules);
    sim.units[0].speed = Fix::ONE;
    sim.units[0].loco = Loco::Track;
    sim.terrain.as_mut().unwrap().cell_mut(2, 2).unwrap().ground = Ground::Clear;
    sim.step(&[]);
    let x = sim.units[0].x;
    assert!(x > Fix::from_int(2));
    sim.units[1].x = x + Fix::from_int(4);
    sim.step(&[]);
    let u = &sim.units[0];
    assert_eq!(u.x, x);
    assert_eq!((u.attack, u.target, u.shots), (None, None, 0));
    assert!(u.path.is_empty());
}

#[test]
fn a_water_burst_cannot_skip_the_land_launchers_reload() {
    let rules = paired().replace("ROF=90", "ROF=90\nBurst=2");
    let mut water = launch_with(Ground::Water, 5, &rules);
    assert!(water.has_projectile_burst(0, None, false, false));
    assert!(!water.has_projectile_burst(0, None, true, false));
    let mut change = water.clone();
    water.step(&[]);
    assert_eq!(water.units[0].shots, 2);
    assert!(water.projectiles.iter().all(|p| p.launch.is_none()));
    change.units[1].x = Fix::from_int(6);
    change.step(&[]);
    assert_eq!(change.units[0].shots, 1);
    assert_eq!(change.units[0].cooldown, 89);
    assert!(change.units[0].burst.is_none());
    let mut land = launch_with(Ground::Clear, 6, &rules);
    for _ in 0..3 {
        land.step(&[]);
    }
    assert_eq!(land.units[0].shots, 1);
    land.step(&[]);
    assert_eq!(land.units[0].shots, 2);
    assert!(land.projectiles[1].launch.unwrap().second);
}

#[test]
fn empty_rack_requires_every_slot_and_survives_save_and_cancellation() {
    let empty = |sim: &Sim| sim.missile_rack_empty(&sim.units[0]);
    let mut sim = launch_with(Ground::Clear, 10, &paired());
    assert!(!empty(&sim));
    let mut cancelled = sim.clone();
    cancelled.step(&[Command::Stop { id: 1 }]);
    for _ in 0..4 {
        cancelled.step(&[]);
        sim.step(&[]);
    }
    assert!(!empty(&cancelled));
    assert!(empty(&sim));
    sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.step(&[Command::Stop { id: 1 }]);
    while sim.tick() < 26 {
        assert!(empty(&sim));
        sim.step(&[]);
    }
    assert!(!empty(&sim));
    assert!(!sim.units[0].slot_ready(true));
    assert!(!empty(&launch_with(Ground::Water, 5, &paired())));
    assert!(!empty(&launch(Ground::Clear, 10)));
}
