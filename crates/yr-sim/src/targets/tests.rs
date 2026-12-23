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
