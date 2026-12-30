use super::*;
use crate::{terrain::Loco, Command, Fix, Role, TerrainGrid, OWNER_ENEMY};
use yr_formats::IniFile;

fn setup(owner: u8) -> Sim {
    let data = IniFile::parse("[BuildingTypes]\n0=Battery\n1=Plant\n[Battery]\nPrimary=Round\nPowered=yes\n\
        [Round]\nDamage=10\nROF=7\nRange=6\nMinimumRange=2\nBurst=2\nSpeed=32\nProjectile=Shell\nWarhead=AP\n\
        [Shell]\nAA=yes\nAG=yes\n[AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%");
    let rules = Rules::load(&data, &IniFile::default());
    let kinds = ["Battery", "Plant", "Target"].map(str::to_owned);
    let mut s = Sim::new(17);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.step(&[site(0, 8, owner, -50), site(1, 2, owner, 50)]);
    s
}
fn site(kind: u16, x: u16, owner: u8, power: i64) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y: 8,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    }
}
fn enemy(id: u32, x: i32, owner: u8) -> [Command; 2] {
    [
        Command::Spawn {
            kind: 2,
            x: Fix::from_raw(x),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 500,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]
}
fn shots(s: &mut Sim) -> Vec<(u32, bool)> {
    s.drain_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Fired {
                shooter: 1,
                target,
                follow_up,
                ..
            } => Some((target, follow_up)),
            _ => None,
        })
        .collect()
}

#[test]
fn guard_checks_sight_ownership_both_range_edges_and_stable_ties() {
    for (x, fires) in [
        (12 * 256 - 1, false),
        (12 * 256, true),
        (16 * 256, true),
        (16 * 256 + 1, false),
    ] {
        let mut s = setup(OWNER_PLAYER);
        s.step(&enemy(3, x, OWNER_ENEMY));
        assert_eq!(s.can_order_defence_attack(1, 3), fires);
        assert_eq!(!shots(&mut s).is_empty(), fires);
    }
    for (owner, other) in [
        (OWNER_PLAYER, OWNER_PLAYER),
        (OWNER_PLAYER, OWNER_NEUTRAL),
        (OWNER_NEUTRAL, OWNER_PLAYER),
    ] {
        let mut s = setup(owner);
        s.step(&enemy(3, 14 * 256, other));
        assert!(shots(&mut s).is_empty());
    }
    let mut s = setup(OWNER_ENEMY);
    s.step(
        &[
            enemy(3, 14 * 256, OWNER_PLAYER),
            enemy(4, 4 * 256, OWNER_PLAYER),
        ]
        .concat(),
    );
    assert_eq!(shots(&mut s), [(3, false)]);
    assert!(!s.can_order_defence_attack(1, 4));
    let mut s = setup(OWNER_PLAYER);
    s.enable_exploration(vec![0; 3]);
    s.step(&enemy(3, 14 * 256, OWNER_ENEMY));
    s.step(&[]);
    assert!(shots(&mut s).is_empty());
    assert!(!s.can_order_defence_attack(1, 3));
}

#[test]
fn grid_loss_cancels_the_pair_without_recalling_the_first_round() {
    let mut s = setup(OWNER_PLAYER);
    s.step(&[site(1, 20, OWNER_ENEMY, 500)]);
    s.step(&enemy(4, 14 * 256, OWNER_ENEMY));
    assert_eq!(shots(&mut s), [(4, false)]);
    s.step(&[Command::Destroy { id: 2 }]);
    assert!(s.low_power());
    assert!(!s.can_order_defence_attack(1, 4));
    for _ in 0..11 {
        s.step(&[]);
    }
    assert!(shots(&mut s).is_empty());
    assert_eq!(s.units()[0].hp, 490);
    s.step(&[site(1, 2, OWNER_PLAYER, 100)]);
    assert_eq!(shots(&mut s), [(4, false)]);
    s.step(&[]);
    assert_eq!(shots(&mut s), [(4, true)]);
    s.step(&[Command::Destroy { id: 1 }]);
    assert!(s.defence_facing(1).is_none());
    let mut copy = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    for _ in 0..11 {
        copy.step(&[]);
    }
    assert_eq!(copy.units()[0].hp, 470);
}

#[test]
fn manual_order_beats_auto_fire_but_cannot_transfer_a_pending_round() {
    let mut s = setup(OWNER_PLAYER);
    s.step(&[site(1, 14, OWNER_ENEMY, 0)]);
    assert!(shots(&mut s).is_empty());
    assert!(s.can_order_defence_attack(1, 3));
    let [spawn, assign] = enemy(4, 12 * 256, OWNER_ENEMY);
    s.step(&[spawn, assign, Command::Attack { id: 1, target: 3 }]);
    assert_eq!(shots(&mut s), [(3, false)]);
    assert_eq!(s.defence_attack_order(1), Some(3));
    let mut resumed = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    for _ in 0..9 {
        s.step(&[]);
        resumed.step(&[]);
        assert_eq!(s.state_hash(), resumed.state_hash());
    }
    assert_eq!(shots(&mut s), [(3, true), (3, false), (3, true)]);
    s.step(&[Command::Stop { id: 1 }]);
    assert_eq!(s.defence_attack_order(1), None);
    for _ in 0..6 {
        s.step(&[]);
    }
    assert_eq!(shots(&mut s), [(4, false)]);
    s.step(&[Command::Attack { id: 1, target: 3 }]);
    assert!(shots(&mut s).is_empty());
    for _ in 0..6 {
        s.step(&[]);
    }
    assert_eq!(shots(&mut s), [(3, false)]);
}

#[test]
fn invalid_battery_state_is_rejected_and_old_matches_stay_quiet() {
    let mut s = setup(OWNER_PLAYER);
    let mut old = s.clone();
    old.defences = Defences::default();
    assert_eq!(
        s.setup_fingerprint_bytes().unwrap(),
        old.setup_fingerprint_bytes().unwrap()
    );
    assert_ne!(s.state_hash(), old.state_hash());
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("defences"));
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    copy.step(&enemy(3, 14 * 256, OWNER_ENEMY));
    assert!(shots(&mut copy).is_empty());
    s.step(&enemy(3, 14 * 256, OWNER_ENEMY));
    for n in 0..6 {
        let mut bad = s.clone();
        let state = bad.defences.active.get_mut(&1).unwrap();
        match n {
            0 => state.remaining = 8,
            1 => state.remaining = 6,
            2 => state.order = Some(2),
            3 => bad.defences.guns.get_mut(&0).unwrap().weapon.damage = 0,
            4 => {
                bad.defences
                    .guns
                    .get_mut(&0)
                    .unwrap()
                    .weapon
                    .projectile_speed = Fix::ZERO
            }
            _ => {
                bad.defences.active.insert(2, Battery::default());
            }
        }
        assert_ne!(s.state_hash(), bad.state_hash());
        assert!(bad.save_bytes().is_err());
    }
}

#[test]
fn instant_guns_check_power_and_manual_range_and_reject_special_effects() {
    for (flags, online, fires) in [
        ("", true, true),
        ("", false, false),
        ("[Round]\nIsLaser=yes", true, false),
        ("[Round]\nIsElectricBolt=yes", true, false),
        ("[Shot]\nInviso=no", true, false),
        ("[Shot]\nFlakScatter=yes", true, false),
        ("[Hit]\nMindControl=yes", true, false),
        ("[Hit]\nBullets=no", true, false),
    ] {
        let data = IniFile::parse(&format!(
            "[BuildingTypes]\n0=Battery\n1=Plant\n[Battery]\nPrimary=Round\nPowered=yes\n\
            [Round]\nDamage=10\nROF=7\nRange=6\nProjectile=Shot\nWarhead=Hit\n\
            [Shot]\nInviso=yes\n[Hit]\nBullets=yes\n{flags}"
        ));
        let rules = Rules::load(&data, &IniFile::default());
        let kinds = ["Battery", "Plant", "Target"].map(str::to_owned);
        let mut s = Sim::new(17);
        s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
        s.configure_target_rules(&kinds, &rules);
        s.configure_defences(&kinds, &rules);
        s.step(&[
            site(0, 8, OWNER_PLAYER, 0),
            site(1, 2, OWNER_PLAYER, if online { 0 } else { -1 }),
            site(1, 15, OWNER_ENEMY, 0),
            site(1, 20, OWNER_ENEMY, 0),
        ]);
        assert!(shots(&mut s).is_empty());
        assert!(!s.can_order_defence_attack(1, 4));
        assert_eq!(s.can_order_defence_attack(1, 3), fires, "{flags}");
        s.step(&[Command::Attack { id: 1, target: 3 }]);
        assert_eq!(!shots(&mut s).is_empty(), fires);
        assert_eq!(s.buildings()[2].hp, if fires { 490 } else { 500 });
        assert!(s.projectiles().is_empty());
    }
}
