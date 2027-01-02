use super::*;
use crate::WeaponSpec;
use yr_formats::IniFile;

fn setup(patch: &str) -> Sim {
    let mut ini = IniFile::parse(
        "[VehicleTypes]\n0=Van\n[InfantryTypes]\n0=Courier\n1=Fitter\n\
         [Van]\nPassengers=1\nSizeLimit=1\nGunner=yes\nPrimary=Launcher\n\
         WeaponCount=4\nWeapon1=Launcher\nWeapon3=Riveter\nWeapon4=Tool\n\
         [Courier]\nSize=1\nIFVMode=2\n[Fitter]\nSize=1\nIFVMode=3\n\
         [Launcher]\nRange=3\nROF=4\nDamage=1\nWarhead=Test\n\
         [Riveter]\nRange=6\nROF=2\nDamage=7\nWarhead=Test\n\
         [Tool]\nRange=2\nROF=3\nDamage=-15\nWarhead=Test\n\
         [Test]\nVerses=100%,0%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
    );
    ini.merge_from(&IniFile::parse(patch));
    let rules = Rules::load(&ini, &IniFile::default());
    let mut s = Sim::new(42);
    s.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    let kinds = ["Van".into(), "Courier".into(), "Fitter".into()];
    s.configure_transports(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_target_rules(&kinds, &rules);
    spawn(&mut s, 0, (10, 10));
    s.units[0].weapon = WeaponSpec::from_rules(&rules, "Launcher");
    s
}

#[test]
fn gunner_range_reload_and_exit_follow_admission() {
    let mut s = setup("");
    let courier = spawn(&mut s, 1, (7, 10));
    let target = spawn(&mut s, 0, (15, 10));
    s.step(&[
        board(courier),
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    assert_eq!(s.unit_weapon(&s.units[0]), s.units[0].weapon);
    assert!(s.passengers(1).is_empty());
    for _ in 0..6 {
        s.step(&[]);
        if !s.passengers(1).is_empty() {
            break;
        }
    }
    let w = s.unit_weapon(&s.units[0]).unwrap();
    assert_eq!((w.range, w.damage, w.rof_ticks), (Fix::from_int(6), 7, 2));
    let hp = s.ground_unit(target).unwrap().hp;
    s.step(&[]);
    assert!(s.drain_events().contains(&Event::Fired {
        follow_up: false,
        secondary: false,
        shooter: 1,
        target,
        mode: Some(2),
        elite: false,
    }));
    assert_eq!(s.ground_unit(target).unwrap().hp, hp - 7);
    s.step(&[]);
    assert_eq!(s.ground_unit(target).unwrap().hp, hp - 7);
    let mut s = resume(&s);
    s.step(&[]);
    assert_eq!(s.ground_unit(target).unwrap().hp, hp - 14);
    s.step(&[UNLOAD]);
    for _ in 0..32 {
        s.step(&[]);
    }
    assert!(s.passengers(1).is_empty());
    assert_eq!(s.unit_weapon(&s.units[0]).unwrap().damage, 1);
    assert_eq!(s.ground_unit(target).unwrap().hp, hp - 14);
}

#[test]
fn gunner_modes_do_not_slide_over_missing_slots_or_arm_ordinary_carriers() {
    for patch in [
        "[Courier]\nIFVMode=1",
        "[Courier]\nIFVMode=-1",
        "[Courier]\nIFVMode=256",
        "[Van]\nGunner=no",
        "[Van]\nPassengers=2",
        "[Van]\nWeaponCount=2",
        "[Van]\nWeapon3=Missing",
        "[Riveter]\nROF=0",
    ] {
        let mut s = setup(patch);
        let id = spawn(&mut s, 1, (9, 10));
        s.step(&[board(id)]);
        assert_eq!(s.passengers(1).len(), 1, "{patch}");
        assert_eq!(s.unit_weapon(&s.units[0]), s.units[0].weapon, "{patch}");
    }
}

#[test]
fn elite_slots_neither_fill_a_gap_nor_replace_a_passengers_weapon() {
    for (mode, damage) in [(1, 1), (2, 7)] {
        let base = format!("[Courier]\nIFVMode={mode}");
        let mut ordinary = setup(&base);
        let mut extra = setup(&format!(
            "{base}\n[Van]\nEliteWeapon2=Rocket\nEliteWeapon3=Rocket\n\
             [Rocket]\nDamage=50\nRange=9\nMinimumRange=4\nROF=8\nBurst=2\nSpeed=12\n\
             Projectile=Tip\nWarhead=Test\n[Tip]\nImage=Dart"
        ));
        for s in [&mut ordinary, &mut extra] {
            let courier = spawn(s, 1, (9, 10));
            let target = spawn(s, 0, (12, 10));
            s.step(&[board(courier)]);
            assert_eq!(s.passengers(1).len(), 1);
            assert_eq!(s.unit_weapon(&s.units[0]).unwrap().damage, damage);
            let hp = s.ground_unit(target).unwrap().hp;
            s.step(&[Command::Attack { id: 1, target }]);
            assert_eq!(s.ground_unit(target).unwrap().hp, hp - damage);
            assert!(s.projectiles().is_empty());
        }
        assert_eq!(ordinary.state_hash(), extra.state_hash());
        assert_eq!(ordinary.save_bytes().unwrap(), extra.save_bytes().unwrap());
    }
}

#[test]
fn gunner_repair_follows_a_friendly_vehicle_and_stops_at_full_health() {
    let mut s = setup("");
    let id = spawn(&mut s, 2, (9, 10));
    let target = spawn(&mut s, 0, (16, 10));
    let person = spawn(&mut s, 1, (9, 12));
    s.step(&[board(id)]);
    assert!(s.is_repair_carrier(1));
    let repair = Command::RepairVehicle { id: 1, target };
    for invalid in [1, person, id, 99] {
        s.step(&[Command::RepairVehicle {
            id: 1,
            target: invalid,
        }]);
        assert!(s.units[0].attack.is_none());
    }
    s.units[1].armor = 1;
    assert!(!s.can_repair_vehicle(1, target));
    s.units[1].armor = 0;
    for loco in [Loco::Hover, Loco::Track] {
        s.units[1].loco = loco;
        assert!(s.can_repair_vehicle(1, target), "{loco:?}");
    }
    s.step(&[
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
        repair,
        Command::Attack { id: 1, target },
    ]);
    assert!(s.units[0].attack.is_none());
    s.step(&[
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        repair,
    ]);
    assert!(s.units[0].x > centre((10, 10)).0);
    assert_eq!(s.units[1].hp, 40);
    let mut s = resume(&s);
    for _ in 0..25 {
        s.step(&[]);
        if s.units[1].hp > 40 {
            break;
        }
    }
    assert_eq!(s.units[1].hp, 55);
    assert_eq!(s.units[0].cooldown, 3);
    let mut s = resume(&s);
    for hp in [55, 55, 70, 70, 70, 80, 80] {
        s.step(&[]);
        assert_eq!(s.units[1].hp, hp);
    }
    assert_eq!(s.units[0].shots, 3);
    assert!(!s.can_repair_vehicle(1, target));
    assert_eq!(s.units[0].attack, None);
    assert!(s.projectiles().is_empty());
    assert!(!s
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::Hit { .. } | Event::Impact { .. })));
}

#[test]
fn gunner_rules_are_hashed_checked_and_upgraded_for_older_saves() {
    let mut s = setup("");
    let changed = setup("[Riveter]\nROF=3");
    assert_ne!(s.state_hash(), changed.state_hash());
    assert!(!s.restore_transports(changed.transport_rules()));
    let table = s.transport_rules().cloned();
    s.transports.rules.as_mut().unwrap().gunners = None;
    let mut old = resume(&s);
    assert!(old.restore_transports(table.as_ref()));
    assert_eq!(old.transport_rules(), table.as_ref());
    let mut invalid = serde_json::to_value(old.transport_rules().unwrap()).unwrap();
    invalid["gunners"]["modes"]["1"] = 64.into();
    old.transports.rules = Some(serde_json::from_value(invalid).unwrap());
    assert!(old.validate_transports().is_err());
}

#[test]
fn gunner_cancels_old_targets_on_boarding_and_cannot_finish_a_repair_after_exit() {
    let mut s = setup("");
    let fitter = spawn(&mut s, 2, (9, 10));
    let enemy = spawn(&mut s, 0, (12, 10));
    s.step(&[
        Command::AssignOwner {
            id: enemy,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: 1,
            target: enemy,
        },
        board(fitter),
    ]);
    assert_eq!(s.units[0].attack, None);
    assert_eq!(s.units[0].shots, 0);
    let target = spawn(&mut s, 0, (18, 10));
    let repair = Command::RepairVehicle { id: 1, target };
    s.step(&[repair]);
    assert_eq!(s.units[0].attack, Some(target));
    s.step(&[Command::AssignOwner {
        id: target,
        owner: OWNER_ENEMY,
    }]);
    assert_eq!(s.units[0].attack, None);
    assert!(s.units[0].target.is_none());
    s.step(&[
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        repair,
    ]);
    s.step(&[UNLOAD]);
    for _ in 0..35 {
        s.step(&[]);
    }
    assert!(s.passengers(1).is_empty());
    s.step(&[repair]);
    assert_ne!(s.units[0].attack, Some(target));
    assert_eq!(s.ground_unit(target).unwrap().hp, 40);
}

#[test]
fn minimum_range_switches_with_the_passenger_and_survives_reload() {
    let mut s = setup("[Riveter]\nMinimumRange=4");
    let courier = spawn(&mut s, 1, (9, 10));
    let target = spawn(&mut s, 0, (12, 10));
    assert!(s.can_attack_target(&s.units[0], target));
    s.step(&[board(courier)]);
    assert_eq!(s.passengers(1).len(), 1);
    assert!(!s.can_attack_target(&s.units[0], target));
    let mut s = resume(&s);
    s.step(&[Command::Attack { id: 1, target }]);
    assert_eq!(s.units[0].shots, 0);
    s.step(&[UNLOAD]);
    for _ in 0..32 {
        s.step(&[]);
    }
    assert!(s.can_attack_target(&s.units[0], target));
}

#[test]
fn a_projectile_burst_cannot_transfer_between_passenger_and_base_slots() {
    for loaded in [false, true] {
        let mut s = setup(
            "[Launcher]\nBurst=2\nSpeed=12\nProjectile=Tip\n\
            [Riveter]\nBurst=2\nSpeed=12\nProjectile=Tip\n[Tip]\nImage=Dart",
        );
        let courier = spawn(&mut s, 1, (9, 10));
        let target = spawn(&mut s, 0, (13, 10));
        if loaded {
            s.step(&[board(courier)]);
        }
        s.step(&[Command::Attack { id: 1, target }]);
        assert_eq!(s.units[0].shots, 1);
        let mut same = resume(&s);
        same.step(&[]);
        assert_eq!(same.units[0].shots, 2);
        assert_eq!(same.projectiles().len(), 2);
        assert!(same.drain_events().iter().any(|e| matches!(e,
            Event::Fired {follow_up:true, mode,..} if *mode==loaded.then_some(2))));
        s.step(&[if loaded { UNLOAD } else { board(courier) }]);
        assert_eq!(s.units[0].shots, 1);
        assert!(s.units[0].burst.is_none());
        assert_eq!(s.projectiles().len(), 1);
        if !loaded {
            assert_eq!(s.passengers(1).len(), 1);
        }
        resume(&s);
    }
}

#[test]
fn boarding_with_a_ground_only_weapon_cancels_an_aircraft_order() {
    let mut s = setup(
        "[Launcher]\nProjectile=Both\n[Both]\nAA=yes\nAG=yes\nInviso=yes\n\
        [Riveter]\nProjectile=Ground\n[Ground]\nAA=no\nInviso=yes",
    );
    let courier = spawn(&mut s, 1, (9, 10));
    let target = spawn(&mut s, 0, (12, 10));
    s.units.iter_mut().find(|u| u.id == target).unwrap().loco = Loco::Fly;
    assert!(s.can_attack_target(&s.units[0], target));
    s.step(&[Command::Attack { id: 1, target }]);
    assert_eq!(s.units[0].attack, Some(target));
    s.step(&[board(courier)]);
    assert_eq!(s.passengers(1).len(), 1);
    assert!(!s.can_attack_target(&s.units[0], target));
    s.step(&[]);
    assert_eq!(s.units[0].attack, None);
    assert_eq!(s.units[0].shots, 1);
}

/// On guard an Engineer's vehicle looks for damaged friends by itself.
#[test]
fn gunner_repairs_around_its_post_while_on_guard() {
    let rules = Rules::load(
        &IniFile::parse("[VehicleTypes]\n0=Van\n[Van]\nGuardRange=4\n"),
        &IniFile::default(),
    );
    let mut s = setup("");
    s.configure_unit_orders(&["Van".into(), "Courier".into(), "Fitter".into()], &rules);
    let fitter = spawn(&mut s, 2, (9, 10));
    let target = spawn(&mut s, 0, (16, 10));
    s.step(&[board(fitter)]);
    for _ in 0..12 {
        s.step(&[]);
    }
    assert!(s.is_repair_carrier(1));
    let hurt = |s: &mut Sim| {
        let u = s.units.iter_mut().find(|u| u.id == target).unwrap();
        u.hp = u.max_hp - 20;
    };
    hurt(&mut s);
    for _ in 0..50 {
        s.step(&[]);
    }
    assert_eq!(s.units[0].attack, None);
    let home = (s.units[0].x, s.units[0].y);
    s.step(&[Command::Guard { id: 1, post: None }]);
    for _ in 0..200 {
        s.step(&[]);
        s = resume(&s);
    }
    let whole = s.ground_unit(target).unwrap();
    assert_eq!(whole.hp, whole.max_hp);
    assert_eq!((s.units[0].x, s.units[0].y), home);
}
