use super::*;
use crate::{terrain::Loco, Command, EngineerAction, Fix, Role, TerrainGrid, OWNER_ENEMY};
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
        ("[Round]\nIsLaser=yes", true, true),
        ("[Round]\nIsElectricBolt=yes", true, true),
        ("[Shot]\nInviso=no", true, false),
        ("[Shot]\nFlakScatter=yes", true, false),
        ("[Hit]\nMindControl=yes", true, false),
        ("[Hit]\nBullets=no", true, false),
        ("[Hit]\nBullets=no\n[Round]\nIsLaser=yes", true, true),
        ("[Hit]\nMindControl=yes\n[Round]\nIsLaser=yes", true, false),
        ("[Shot]\nFlakScatter=yes\n[Round]\nIsLaser=yes", true, false),
        ("[Round]\nIsLaser=yes\nWarhead=Missing", true, false),
        ("[Round]\nIsLaser=yes\n[Battery]\nTechLevel=0", true, true),
        ("[Round]\nIsLaser=yes\n[Battery]\nTechLevel=-1", true, false),
        (
            "[Round]\nIsLaser=yes\n[Battery]\nTechLevel=-1\nOwner=Russians",
            true,
            true,
        ),
        ("[Battery]\nTechLevel=-1", true, true),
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

fn beam_sim(owner: u8, flag: &str, kinds: &[&str]) -> Sim {
    let data = IniFile::parse(&format!(
        "[BuildingTypes]\n0=Battery\n1=Plant\n[InfantryTypes]\n0=Worker\n\
         [Battery]\nPrimary=Beam\nPowered=yes\nCapturable=yes\n\
         [Plant]\n[Worker]\nEngineer=yes\n\
         [Beam]\nDamage=50\nROF=7\nRange=7\nProjectile=InvisibleHigh\nWarhead=Electric\n{flag}\n\
         [InvisibleHigh]\nInviso=yes\n\
         [Electric]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%"
    ));
    let rules = Rules::load(&data, &IniFile::default());
    let kinds: Vec<String> = kinds.iter().map(|s| s.to_string()).collect();
    let mut s = Sim::new(23);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_blasts(&kinds, &rules);
    s.configure_engineers(&kinds, &rules);
    s.step(&[site(0, 8, owner, -50), site(1, 2, owner, 100)]);
    s.drain_events();
    s
}

fn beam_target(s: &mut Sim, x: i32, loco: Loco, owner: u8) -> u32 {
    let id = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 3,
            x: Fix::from_raw(x),
            y: Fix::from_int(9),
            loco,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

fn hp(s: &Sim, id: u32) -> i64 {
    s.units().iter().find(|u| u.id == id).unwrap().hp
}

#[test]
fn beam_guns_hit_one_ground_target_and_reload_without_a_projectile() {
    for flag in ["IsLaser=yes", "IsElectricBolt=yes"] {
        let mut s = beam_sim(
            OWNER_PLAYER,
            &format!("[Beam]\n{flag}\n[Electric]\nCellSpread=1\nPercentAtMax=1"),
            &["Battery", "Plant", "Worker", "Target"],
        );
        // The gun never aims at a friend, so only a splash could hurt this one.
        let neighbour = beam_target(&mut s, 14 * 256 + 64, Loco::Track, OWNER_PLAYER);
        let target = beam_target(&mut s, 14 * 256, Loco::Track, OWNER_ENEMY);
        assert_eq!(shots(&mut s), [(target, false)], "{flag}");
        assert_eq!(hp(&s, target), 950, "{flag}");
        assert!(s.projectiles().is_empty());
        for step in 1..=7 {
            s.step(&[]);
            assert_eq!(!shots(&mut s).is_empty(), step == 7, "{flag} step {step}");
        }
        assert_eq!(hp(&s, target), 900);
        assert_eq!(hp(&s, neighbour), 1000, "a beam has no splash: {flag}");
    }
}

#[test]
fn beam_guns_stop_at_the_range_edge_and_never_fire_at_aircraft() {
    for (x, fires) in [(17 * 256, true), (17 * 256 + 1, false)] {
        let mut s = beam_sim(
            OWNER_PLAYER,
            "[Beam]\nIsElectricBolt=yes",
            &["Battery", "Plant", "Worker", "Target"],
        );
        let target = beam_target(&mut s, x, Loco::Track, OWNER_ENEMY);
        assert_eq!(!shots(&mut s).is_empty(), fires, "x {x}");
        assert_eq!(hp(&s, target), if fires { 950 } else { 1000 });
    }
    let mut s = beam_sim(
        OWNER_PLAYER,
        "[Beam]\nIsLaser=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    let air = beam_target(&mut s, 14 * 256, Loco::Fly, OWNER_ENEMY);
    for _ in 0..16 {
        s.step(&[]);
    }
    assert!(shots(&mut s).is_empty());
    assert_eq!(hp(&s, air), 1000);
    assert!(!s.can_order_defence_attack(1, air));
}

#[test]
fn beam_guns_follow_power_sight_and_the_computers_owner() {
    let mut s = beam_sim(
        OWNER_ENEMY,
        "[Beam]\nIsElectricBolt=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    let target = beam_target(&mut s, 14 * 256, Loco::Track, OWNER_PLAYER);
    assert_eq!(
        shots(&mut s),
        [(target, false)],
        "an enemy site defends itself"
    );
    s.step(&[Command::Destroy { id: 2 }]);
    for _ in 0..10 {
        s.step(&[]);
    }
    assert!(shots(&mut s).is_empty(), "power loss stops the beam");
    assert_eq!(hp(&s, target), 950);
    s.step(&[site(1, 2, OWNER_ENEMY, 100)]);
    assert_eq!(
        shots(&mut s),
        [(target, false)],
        "restored power resumes fire"
    );
    assert_eq!(hp(&s, target), 900);

    let mut hidden = beam_sim(
        OWNER_PLAYER,
        "[Beam]\nIsLaser=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    hidden.enable_exploration(vec![0; 8]);
    let unseen = beam_target(&mut hidden, 14 * 256, Loco::Track, OWNER_ENEMY);
    hidden.step(&[]);
    assert!(shots(&mut hidden).is_empty());
    assert_eq!(hp(&hidden, unseen), 1000);
}

#[test]
fn beam_guns_take_manual_orders_stop_and_do_not_fire_after_sale_or_destruction() {
    let mut s = beam_sim(
        OWNER_PLAYER,
        "[Beam]\nIsLaser=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    s.step(&[site(1, 15, OWNER_ENEMY, 0)]);
    let plant = s.buildings()[2].id;
    assert!(s.can_order_defence_attack(1, plant));
    s.step(&[Command::Attack {
        id: 1,
        target: plant,
    }]);
    assert_eq!(s.buildings()[2].hp, 450, "a manual order hits a building");
    assert_eq!(s.defence_attack_order(1), Some(plant));
    s.step(&[Command::Stop { id: 1 }]);
    assert_eq!(s.defence_attack_order(1), None);
    for _ in 0..10 {
        s.step(&[]);
    }
    assert_eq!(s.buildings()[2].hp, 450);

    for sell in [true, false] {
        let mut s = beam_sim(
            OWNER_PLAYER,
            "[Beam]\nIsElectricBolt=yes",
            &["Battery", "Plant", "Worker", "Target"],
        );
        let target = beam_target(&mut s, 14 * 256, Loco::Track, OWNER_ENEMY);
        assert_eq!(shots(&mut s), [(target, false)]);
        if sell {
            s.step(&[Command::Sell {
                id: 1,
                cost: 100,
                percent: yr_rules::Decimal::ONE,
            }]);
        } else {
            s.step(&[Command::Destroy { id: 1 }]);
        }
        for _ in 0..14 {
            s.step(&[]);
        }
        assert!(shots(&mut s).is_empty(), "sell {sell}");
        assert_eq!(hp(&s, target), 950, "sell {sell}");
        assert!(Sim::from_save_bytes(&s.save_bytes().unwrap()).is_ok());
    }
}

#[test]
fn beam_guns_survive_a_save_on_every_tick_and_reject_hostile_batteries() {
    let mut s = beam_sim(
        OWNER_PLAYER,
        "[Beam]\nIsElectricBolt=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    let target = beam_target(&mut s, 14 * 256, Loco::Track, OWNER_ENEMY);
    for _ in 0..16 {
        let bytes = s.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), bytes);
        s.step(&[]);
        restored.step(&[]);
        assert_eq!(s.state_hash(), restored.state_hash());
        assert_eq!(s.drain_events(), restored.drain_events());
    }
    assert!(hp(&s, target) < 1000);
    for n in 0..4 {
        let mut bad = s.clone();
        match n {
            0 => bad.defences.guns.get_mut(&0).unwrap().weapon.damage = 0,
            1 => bad.defences.guns.get_mut(&0).unwrap().weapon.range = Fix::ZERO,
            2 => bad.defences.active.get_mut(&1).unwrap().remaining = 8,
            _ => {
                bad.defences.active.insert(2, Battery::default());
            }
        }
        assert!(bad.save_bytes().is_err(), "hostile case {n}");
    }
    let mut old = beam_sim(
        OWNER_PLAYER,
        "[Beam]\nIsLaser=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    old.defences = Defences::default();
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("defences"));
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(
        copy.save_bytes().unwrap(),
        bytes,
        "an older save keeps its bytes"
    );
    let target = beam_target(&mut copy, 14 * 256, Loco::Track, OWNER_ENEMY);
    copy.step(&[]);
    assert!(shots(&mut copy).is_empty());
    assert_eq!(hp(&copy, target), 1000);
}

#[test]
fn a_captured_beam_site_fires_for_its_new_owner() {
    let mut s = beam_sim(
        OWNER_ENEMY,
        "[Beam]\nIsElectricBolt=yes",
        &["Battery", "Plant", "Worker", "Target"],
    );
    // The player plant supplies the captured site once it changes hands.
    s.step(&[site(1, 20, OWNER_PLAYER, 100)]);
    let engineer = s.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(7) + Fix::from_raw(128),
            y: Fix::from_int(8) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 90,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: engineer,
            owner: OWNER_PLAYER,
        },
    ]);
    s.step(&[Command::Engineer {
        id: engineer,
        building: 1,
        action: EngineerAction::Capture,
    }]);
    for _ in 0..4 {
        s.step(&[]);
        if s.buildings()[0].owner == OWNER_PLAYER {
            break;
        }
    }
    assert_eq!(s.buildings()[0].owner, OWNER_PLAYER);
    s.drain_events();
    let target = beam_target(&mut s, 14 * 256, Loco::Track, OWNER_ENEMY);
    assert_eq!(shots(&mut s), [(target, false)]);
    assert_eq!(hp(&s, target), 950);
}
