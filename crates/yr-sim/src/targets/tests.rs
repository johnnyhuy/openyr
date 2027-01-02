use super::*;
use crate::{terrain::Loco, Command, Event, Fix, OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;

const RULES: &str = "[VehicleTypes]
0=Dual
1=Guard
2=Gun
3=Scout
[Dual]
Primary=Shell
Secondary=Seeker
[Guard]
Primary=Seeker
[Gun]
Primary=Shell
[Scout]
Primary=Volley
[Shell]
Damage=40
ROF=50
Range=2
Projectile=Slug
Speed=64
Warhead=Hit
[Slug]
Image=Round
[Seeker]
Damage=17
Burst=2
ROF=30
Range=6
MinimumRange=2
Projectile=Rocket
Speed=32
Warhead=Hit
[Rocket]
AA=yes
AG=no
[Volley]
Damage=3
Range=6
ROF=50
Projectile=Mixed
Speed=32
Warhead=Hit
[Mixed]
AA=yes
AG=yes
[Hit]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";

fn setup(kind: u16, air: i32, ground: i32) -> Sim {
    let r = Rules::load(&IniFile::parse(RULES), &IniFile::default());
    let kinds = ["Dual", "Guard", "Gun", "Scout"].map(String::from);
    let mut s = Sim::new(1);
    s.configure_target_rules(&kinds, &r);
    s.configure_bursts(&kinds, &r);
    s.configure_minimum_ranges(&kinds, &r);
    let name = r
        .techno(&kinds[kind as usize])
        .unwrap()
        .primary
        .as_ref()
        .unwrap();
    let spawn = |x, loco, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::ONE,
        loco,
        speed: Fix::ZERO,
        hp: 200,
        armor: 0,
        weapon,
    };
    s.step(&[
        spawn(0, Loco::Track, WeaponSpec::trigger(&r, name)),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn(air, Loco::Fly, None),
        spawn(ground, Loco::Track, None),
    ]);
    s
}

fn attack(target: u32) -> Command {
    Command::Attack { id: 1, target }
}

#[test]
fn secondary_range_is_used_for_orders_acquisition_release_and_reload() {
    for (x, order, release) in [
        (1, false, false),
        (2, true, true),
        (6, true, true),
        (7, true, false),
    ] {
        let mut s = setup(0, x, 9);
        assert_eq!(s.can_attack_target(&s.units[0], 2), order);
        s.step(&[attack(2)]);
        assert_eq!(s.units[0].attack, order.then_some(2));
        assert_eq!(s.projectiles.len(), usize::from(release));
        if !release {
            continue;
        }
        assert_eq!(s.projectiles[0].damage, 17);
        assert_eq!(s.units[0].cooldown, 30);
        let mut restored = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
        for _ in 0..15 {
            s.step(&[]);
            restored.step(&[]);
            assert_eq!(s.state_hash(), restored.state_hash());
        }
        assert_eq!(s.units[1].hp, 166);
        assert_eq!(s.units[0].shots, 2);
        let fired: Vec<_> = s
            .drain_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Fired {
                    secondary,
                    follow_up,
                    ..
                } => Some((secondary, follow_up)),
                _ => None,
            })
            .collect();
        assert_eq!(fired, [(true, false), (true, true)]);
    }
    let mut s = setup(0, 5, 2);
    s.step(&[attack(2)]);
    s.step(&[attack(3)]);
    assert_eq!(s.units[0].shots, 1);
    assert_eq!(s.units[0].cooldown, 29);
    assert_eq!(s.projectiles[0].target, 2);
}

#[test]
fn guard_skips_nearer_ineligible_contacts_and_a_bad_order_keeps_its_lock() {
    for (kind, air, ground, expected) in [(0, 4, 3, 2), (1, 4, 1, 2), (2, 1, 2, 3), (3, 1, 2, 2)] {
        for guarding in [false, true] {
            let mut s = setup(kind, air, ground);
            let mut orders = vec![
                Command::AssignOwner {
                    id: 2,
                    owner: OWNER_ENEMY,
                },
                Command::AssignOwner {
                    id: 3,
                    owner: OWNER_ENEMY,
                },
            ];
            if guarding {
                orders.push(Command::AttackMove {
                    id: 1,
                    x: Fix::from_int(9),
                    y: Fix::ONE,
                });
            }
            s.step(&orders);
            assert_eq!(s.units[0].attack, Some(expected));
            assert_eq!(s.projectiles[0].target, expected);
            if kind == 1 || kind == 2 {
                let other = 5 - expected;
                assert!(!s.can_attack_target(&s.units[0], other));
                s.step(&[attack(other)]);
                assert_eq!(s.units[0].attack, Some(expected));
                assert_eq!(s.units[0].guard.is_some(), guarding);
            }
        }
    }
}

#[test]
fn old_saves_keep_unrestricted_primaries_and_new_profiles_are_validated() {
    let mut s = setup(0, 2, 4);
    let mut old = s.clone();
    old.target_rules = TargetRules::default();
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        s.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(old.state_hash(), s.state_hash());
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("target_rules"));
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    copy.step(&[attack(2)]);
    assert_eq!(copy.projectiles[0].damage, 40);
    s.step(&[attack(2)]);
    for n in 0..5 {
        let mut invalid = s.clone();
        let p = invalid.target_rules.0.get_mut(&0).unwrap();
        match n {
            0 => p.air_weapon.as_mut().unwrap().range = Fix::ZERO,
            1 => {
                p.slots.insert(OCCUPANT + 1, Targets::Both);
            }
            2 => {
                p.slots.insert(SECONDARY, Targets::Ground);
            }
            3 => p.air_weapon = None,
            _ => invalid.units[1].loco = Loco::Foot,
        }
        assert!(invalid.save_bytes().is_err());
    }
}

const ARMOUR_RULES: &str = "
[InfantryTypes]
1=Brute
[Brute]
Primary=Punch
Secondary=Smash
[Punch]
Damage=20
ROF=12
Range=1
Projectile=Contact
Warhead=PunchDamage
[Smash]
Damage=50
ROF=18
Range=3
Projectile=Contact
Warhead=SmashDamage
[Contact]
Inviso=yes
[PunchDamage]
Bullets=yes
Verses=100%,100%,100%,0%,0%,0%,100%,100%,100%,0%,0%
[SmashDamage]
Bullets=yes
Verses=0%,0%,0%,100%,20%,100%,0%,0%,0%,0%,0%
";

fn armour_match(ini: &str, armour: u8, x: i32, building: bool, current: bool) -> Sim {
    let rules = Rules::load(&IniFile::parse(ini), &IniFile::default());
    let kinds = ["Brute".into()];
    let mut s = Sim::new(42);
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    if current {
        s.configure_armour_weapons(&kinds, &rules);
    }
    let spawn = |x, armor, loco, weapon| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::ONE,
        loco,
        speed: Fix::ZERO,
        hp: 200,
        armor,
        weapon,
    };
    let target = if building {
        Command::PlaceBuilding {
            kind: 0,
            x: x as u16,
            y: 0,
            w: 1,
            h: 1,
            hp: 200,
            armor: armour,
            power: 0,
            owner: crate::OWNER_NEUTRAL,
            role: crate::Role::Combat,
        }
    } else {
        spawn(x, armour, Loco::Track, None)
    };
    s.step(&[
        spawn(1, 0, Loco::Foot, WeaponSpec::trigger(&rules, "Punch")),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        target,
    ]);
    s
}

#[test]
fn armour_selects_a_ground_secondary_at_its_own_range() {
    let mut tank = armour_match(ARMOUR_RULES, 4, 4, false, true);
    tank.step(&[attack(2)]);
    let hp = tank.units[1].hp;
    let slot = tank.events().iter().find_map(|event| match event {
        Event::Fired { secondary, .. } => Some(*secondary),
        _ => None,
    });
    eprintln!("tank at tick {}: hp={hp}, secondary={slot:?}", tank.tick());
    assert_eq!((hp, slot), (190, Some(true)));
    assert_eq!(tank.units[0].cooldown, 18);

    for (armour, building) in [(0, false), (6, true)] {
        let mut s = armour_match(ARMOUR_RULES, armour, 1, building, true);
        s.step(&[attack(2)]);
        assert!(s.events().iter().any(|e| matches!(
            e,
            Event::Fired {
                secondary: false,
                ..
            }
        )));
        let hp = if building {
            s.buildings[0].hp
        } else {
            s.units[1].hp
        };
        assert_eq!(hp, 180);
        assert_eq!(s.units[0].cooldown, 12);
    }

    let mut immune = armour_match(ARMOUR_RULES, 9, 2, false, true);
    assert!(!immune.can_attack_target(&immune.units[0], 2));
    immune.step(&[attack(2)]);
    assert_eq!(immune.units[0].attack, None);
    assert_eq!(immune.units[0].shots, 0);
}

#[test]
fn armour_orders_refuse_immune_targets_and_keep_legacy_saves() {
    let no_secondary = ARMOUR_RULES.replace(
        "Secondary=Smash
",
        "",
    );
    let mut current = armour_match(&no_secondary, 4, 2, false, true);
    let previous = armour_match(&no_secondary, 4, 2, false, false);
    assert_eq!(
        current.setup_fingerprint_bytes().unwrap(),
        previous.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(current.state_hash(), previous.state_hash());
    let old_bytes = previous.save_bytes().unwrap();
    let mut previous = Sim::from_save_bytes(&old_bytes).unwrap();
    assert_eq!(previous.save_bytes().unwrap(), old_bytes);

    assert!(!current.can_attack_target(&current.units[0], 2));
    current.step(&[attack(2)]);
    assert_eq!(current.units[0].attack, None);
    assert_eq!(current.units[0].shots, 0);

    assert!(previous.can_attack_target(&previous.units[0], 2));
    previous.step(&[attack(2)]);
    assert_eq!(previous.units[0].attack, Some(2));
    assert_eq!((previous.units[0].shots, previous.units[1].hp), (1, 200));

    let mut guard = armour_match(ARMOUR_RULES, 4, 4, false, true);
    guard.step(&[Command::AssignOwner {
        id: 2,
        owner: OWNER_ENEMY,
    }]);
    assert_eq!((guard.units[0].attack, guard.units[1].hp), (Some(2), 190));
}

#[test]
fn ground_secondary_burst_survives_reload() {
    let rules = ARMOUR_RULES.replace(
        "Range=3
Projectile=Contact",
        "Range=3
Projectile=Shell
Speed=64
Burst=2",
    ) + "
[Shell]
Image=Round
";
    let mut s = armour_match(&rules, 4, 4, false, true);
    s.step(&[attack(2)]);
    assert!(s.units[0].burst.is_some());
    let bytes = s.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.save_bytes().unwrap(), bytes);
    for _ in 0..15 {
        s.step(&[]);
        restored.step(&[]);
        assert_eq!(restored.state_hash(), s.state_hash());
    }
    assert_eq!((s.units[0].shots, s.units[1].hp), (2, 180));
}

#[test]
fn an_elite_uses_its_own_armour_secondary() {
    let ini = ARMOUR_RULES.replace(
        "[Brute]",
        "[Brute]\nCost=100\nTrainable=yes\nEliteSecondary=SmashE",
    ) + "\n[General]\nVeteranRatio=1\nVeteranCap=2\n[SmashE]\nDamage=75\nROF=15\nRange=3\nProjectile=Contact\nWarhead=SmashDamage\n";
    let rules = Rules::load(&IniFile::parse(&ini), &IniFile::default());
    let kinds = ["Brute".into()];
    let mut s = armour_match(&ini, 4, 4, false, false);
    s.configure_veterancy(&kinds, &rules);
    s.configure_elite_weapons(&kinds, &rules);
    s.configure_armour_weapons(&kinds, &rules);
    s.units[0].experience = 300;
    assert_eq!(s.rank(&s.units[0]), crate::veterancy::Rank::Elite);
    s.step(&[attack(2)]);
    assert_eq!((s.units[0].cooldown, s.units[1].hp), (15, 185));
    assert!(s.events().iter().any(|event| matches!(
        event,
        Event::Fired {
            secondary: true,
            elite: true,
            ..
        }
    )));
}
