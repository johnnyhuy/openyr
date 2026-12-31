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
fn an_order_ends_when_its_target_leaves_the_range() {
    let mut s = setup(OWNER_PLAYER);
    let [Command::Spawn { x, y, .. }, _] = enemy(3, 14 * 256, OWNER_ENEMY) else {
        panic!("not a spawn");
    };
    s.step(&[
        Command::Spawn {
            kind: 2,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::from_int(1),
            hp: 500,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 3 },
    ]);
    assert_eq!(s.defence_attack_order(1), Some(3));
    let away = Command::Move {
        id: 3,
        x: Fix::from_int(28),
        y,
    };
    let near = enemy(4, 13 * 256, OWNER_ENEMY);
    s.step(&[vec![away], near.to_vec()].concat());
    shots(&mut s);
    let mut hit = Vec::new();
    for _ in 0..30 {
        s.step(&[]);
        hit.extend(shots(&mut s));
        // The order must never sit beside a burst at someone else, which a
        // save refuses.
        let bytes = s.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().state_hash(),
            s.state_hash()
        );
    }
    assert!(s.units().iter().any(|u| u.id == 3 && u.hp > 0));
    assert_eq!(s.defence_attack_order(1), None);
    assert!(
        hit.contains(&(4, false)) && hit.contains(&(4, true)),
        "{hit:?}"
    );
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

const CANNON_RULES: &str =
    "[BuildingTypes]\n0=Cannon\n1=Plant\n[InfantryTypes]\n0=Worker\n[Worker]\nEngineer=yes\n\
    [Cannon]\nPowered=yes\nCapturable=yes\nIsGattling=yes\nWeaponCount=6\n\
    Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
    WeaponStages=3\nStage1=3\nStage2=6\nStage3=9\nRateUp=1\nRateDown=2\n\
    [Plant]\n\
    [G1]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [G2]\nDamage=2\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [G3]\nDamage=3\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [A1]\nDamage=11\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [A2]\nDamage=12\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [A3]\nDamage=13\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n\
    [Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";

fn cannon_sim(patch: &str) -> Sim {
    let mut ini = IniFile::parse(CANNON_RULES);
    ini.merge_from(&IniFile::parse(patch));
    let rules = Rules::load(&ini, &IniFile::default());
    let kinds = ["Cannon", "Plant", "Target", "Worker"].map(str::to_owned);
    let mut s = Sim::new(31);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    s.configure_blasts(&kinds, &rules);
    s.configure_engineers(&kinds, &rules);
    s.step(&[site(0, 8, OWNER_PLAYER, -50), site(1, 2, OWNER_PLAYER, 50)]);
    s.drain_events();
    s
}

fn cannon_step(s: &mut Sim, commands: &[Command]) -> Vec<Event> {
    let bytes = s.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), s.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy.step(commands);
    s.step(commands);
    assert_eq!(copy.state_hash(), s.state_hash());
    let events = s.drain_events();
    assert_eq!(copy.drain_events(), events);
    events
}

fn cannon_target(s: &mut Sim, x: i32, loco: Loco) -> u32 {
    let id = s.next_id_peek();
    cannon_step(
        s,
        &[
            Command::Spawn {
                kind: 2,
                x: Fix::from_raw(x),
                y: Fix::from_int(9),
                loco,
                speed: Fix::ZERO,
                hp: 1_000_000,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: crate::OWNER_NEUTRAL,
            },
        ],
    );
    id
}

fn cannon_hp(s: &Sim, id: u32) -> i64 {
    s.units().iter().find(|u| u.id == id).unwrap().hp
}

fn cannon_dial(s: &Sim) -> Option<(i32, u8)> {
    s.defences
        .active
        .get(&1)
        .and_then(|b| b.spin)
        .map(|spin| (spin.timer(), spin.stage() + 1))
}

fn cannon_damage(s: &mut Sim, target: u32, ticks: usize) -> Vec<i64> {
    (0..ticks)
        .map(|tick| {
            let before = cannon_hp(s, target);
            let neutral =
                s.units().iter().find(|u| u.id == target).unwrap().owner == crate::OWNER_NEUTRAL;
            if tick == 0 && neutral {
                let foe = if s.buildings()[0].owner == OWNER_PLAYER {
                    OWNER_ENEMY
                } else {
                    OWNER_PLAYER
                };
                cannon_step(
                    s,
                    &[Command::AssignOwner {
                        id: target,
                        owner: foe,
                    }],
                );
            } else {
                cannon_step(s, &[]);
            }
            before - cannon_hp(s, target)
        })
        .collect()
}

fn cannon_modes(events: &[Event]) -> Vec<Option<u8>> {
    events
        .iter()
        .filter_map(|e| match *e {
            Event::Fired {
                shooter: 1, mode, ..
            } => Some(mode),
            _ => None,
        })
        .collect()
}

#[test]
fn a_gattling_cannon_steps_through_its_stages_on_the_ground_and_in_the_air() {
    for (loco, damages, modes) in [
        (Loco::Track, [1, 2, 3], [Some(0), Some(2), Some(4)]),
        (Loco::Fly, [11, 12, 13], [Some(1), Some(3), Some(5)]),
    ] {
        let mut s = cannon_sim("");
        let target = cannon_target(&mut s, 14 * 256, loco);
        let mut seen_modes = Vec::new();
        let mut seen_damage = Vec::new();
        for tick in 0..12 {
            let before = cannon_hp(&s, target);
            let activate = [Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            }];
            let events = cannon_step(&mut s, if tick == 0 { &activate } else { &[] });
            seen_damage.push(before - cannon_hp(&s, target));
            seen_modes.extend(cannon_modes(&events));
        }
        assert_eq!(
            seen_damage,
            [
                damages[0], damages[0], damages[0], damages[1], damages[1], damages[1], damages[2],
                damages[2], damages[2], damages[2], damages[2], damages[2]
            ],
            "{loco:?}"
        );
        assert_eq!(
            seen_modes,
            [
                modes[0], modes[0], modes[0], modes[1], modes[1], modes[1], modes[2], modes[2],
                modes[2], modes[2], modes[2], modes[2]
            ],
            "{loco:?}"
        );
        assert_eq!(cannon_dial(&s), Some((9, 3)), "{loco:?}");
    }
}

#[test]
fn a_gattling_cannon_falls_back_when_its_target_is_gone() {
    let mut s = cannon_sim("");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(
        cannon_damage(&mut s, target, 9),
        [1, 1, 1, 2, 2, 2, 3, 3, 3]
    );
    assert_eq!(cannon_dial(&s), Some((9, 3)));
    cannon_step(&mut s, &[Command::Destroy { id: target }]);
    assert_eq!(
        cannon_dial(&s),
        Some((7, 3)),
        "the destroy tick already falls"
    );
    for (timer, stage) in [(5, 2), (3, 1), (1, 1)] {
        cannon_step(&mut s, &[]);
        assert_eq!(cannon_dial(&s), Some((timer, stage)));
    }
    cannon_step(&mut s, &[]);
    assert_eq!(cannon_dial(&s), None, "a timer at rest needs no battery");
    let next = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, next, 4), [1, 1, 1, 2]);
}

#[test]
fn a_gattling_cannon_uses_the_range_of_the_weapon_for_the_target() {
    let mut s = cannon_sim("");
    let far_ground = cannon_target(&mut s, 18 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, far_ground, 3), [0, 0, 0]);
    assert!(!s.can_order_defence_attack(1, far_ground));
    let far_air = cannon_target(&mut s, 18 * 256, Loco::Fly);
    assert_eq!(cannon_damage(&mut s, far_air, 4), [11, 11, 11, 12]);
    assert!(s.can_order_defence_attack(1, far_air));
}

#[test]
fn losing_power_stops_a_gattling_cannon_and_lets_its_timer_fall() {
    let mut s = cannon_sim("");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 2, 2, 2]);
    assert_eq!(cannon_dial(&s), Some((6, 3)));
    cannon_step(&mut s, &[Command::Destroy { id: 2 }]);
    assert!(!s.can_order_defence_attack(1, target));
    assert_eq!(
        cannon_dial(&s),
        Some((4, 2)),
        "the powerless tick already falls"
    );
    assert_eq!(cannon_damage(&mut s, target, 1), [0]);
    assert_eq!(cannon_dial(&s), Some((2, 1)));
    assert_eq!(cannon_damage(&mut s, target, 1), [0]);
    assert_eq!(cannon_dial(&s), None);
    cannon_step(&mut s, &[site(1, 2, OWNER_PLAYER, 100)]);
    assert_eq!(cannon_damage(&mut s, target, 3), [1, 1, 2]);
}

#[test]
fn a_gattling_cannon_keeps_its_stage_across_orders_kinds_and_kills() {
    let mut s = cannon_sim("");
    let ground = cannon_target(&mut s, 14 * 256, Loco::Track);
    let air = cannon_target(&mut s, 15 * 256, Loco::Fly);
    let activate = |s: &mut Sim, id: u32| {
        cannon_step(
            s,
            &[Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            }],
        );
    };
    activate(&mut s, ground);
    assert_eq!(cannon_damage(&mut s, ground, 3), [1, 1, 2]);
    activate(&mut s, air);
    cannon_step(&mut s, &[Command::Attack { id: 1, target: air }]);
    assert_eq!(s.defence_attack_order(1), Some(air));
    assert_eq!(cannon_damage(&mut s, air, 2), [13, 13]);
    cannon_step(&mut s, &[Command::Stop { id: 1 }]);
    assert_eq!(s.defence_attack_order(1), None);
    // The nearer ground target is the automatic choice again.
    assert_eq!(cannon_damage(&mut s, ground, 1), [3]);
    cannon_step(&mut s, &[Command::Destroy { id: ground }]);
    assert_eq!(cannon_damage(&mut s, air, 1), [13], "no gap after a kill");
    assert_eq!(cannon_dial(&s), Some((9, 3)));
}

#[test]
fn a_sold_or_destroyed_gattling_cannon_loses_its_timer() {
    for sell in [true, false] {
        let mut s = cannon_sim("");
        let target = cannon_target(&mut s, 14 * 256, Loco::Track);
        assert_eq!(
            cannon_damage(&mut s, target, 6),
            [1, 1, 1, 2, 2, 2],
            "sell {sell}"
        );
        assert_eq!(cannon_dial(&s), Some((6, 3)), "sell {sell}");
        let before = cannon_hp(&s, target);
        if sell {
            cannon_step(
                &mut s,
                &[Command::Sell {
                    id: 1,
                    cost: 100,
                    percent: yr_rules::Decimal::ONE,
                }],
            );
        } else {
            cannon_step(&mut s, &[Command::Destroy { id: 1 }]);
        }
        assert!(!s.defences.active.contains_key(&1), "sell {sell}");
        assert_eq!(cannon_damage(&mut s, target, 8), [0; 8], "sell {sell}");
        assert_eq!(cannon_hp(&s, target), before, "sell {sell}");
        assert!(
            Sim::from_save_bytes(&s.save_bytes().unwrap()).is_ok(),
            "sell {sell}"
        );
    }
}

#[test]
fn a_captured_gattling_cannon_loses_its_timer_and_fires_for_its_new_owner() {
    // The cannon starts as the enemy's, with plants on both sides so it is
    // powered before and after the capture.
    let rules = Rules::load(&IniFile::parse(CANNON_RULES), &IniFile::default());
    let kinds = ["Cannon", "Plant", "Target", "Worker"].map(str::to_owned);
    let mut s = Sim::new(31);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    s.configure_blasts(&kinds, &rules);
    s.configure_engineers(&kinds, &rules);
    let _ = &rules;
    cannon_step(
        &mut s,
        &[
            site(0, 8, OWNER_ENEMY, -50),
            site(1, 2, OWNER_ENEMY, 50),
            site(1, 20, OWNER_PLAYER, 100),
        ],
    );
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 2, 2, 2]);
    assert_eq!(cannon_dial(&s), Some((6, 3)));
    let engineer = s.next_id_peek();
    cannon_step(
        &mut s,
        &[
            Command::Spawn {
                kind: 3,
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
        ],
    );
    cannon_step(
        &mut s,
        &[Command::Engineer {
            id: engineer,
            building: 1,
            action: EngineerAction::Capture,
        }],
    );
    for _ in 0..6 {
        if s.buildings()[0].owner == OWNER_PLAYER {
            break;
        }
        cannon_step(&mut s, &[]);
    }
    assert_eq!(s.buildings()[0].owner, OWNER_PLAYER);
    assert_eq!(
        cannon_dial(&s),
        None,
        "the timer does not survive a capture"
    );
    let next = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(
        cannon_damage(&mut s, next, 4),
        [1, 1, 1, 2],
        "stage 1 again"
    );
}

#[test]
fn a_gattling_cannon_under_a_force_shield_waits_out_the_blackout() {
    let shield = "[BuildingTypes]\n2=Lab\n[Lab]\nSuperWeapon=Shield\n        [Shield]\nType=ForceShield\nRechargeTime=.01\n[General]\n        ForceShieldRadius=2\nForceShieldDuration=60\nForceShieldBlackoutDuration=4\n";
    let mut ini = IniFile::parse(CANNON_RULES);
    ini.merge_from(&IniFile::parse(shield));
    let rules = Rules::load(&ini, &IniFile::default());
    let kinds = ["Cannon", "Plant", "Lab", "Target"].map(str::to_owned);
    let mut s = Sim::new(31);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    s.configure_blasts(&kinds, &rules);
    s.configure_force_shield(&kinds, &rules);
    cannon_step(
        &mut s,
        &[
            site(0, 8, OWNER_PLAYER, -50),
            site(1, 2, OWNER_PLAYER, 50),
            site(2, 14, OWNER_PLAYER, 0),
        ],
    );
    while !s.force_shield_ready(OWNER_PLAYER) {
        cannon_step(&mut s, &[]);
        assert!(s.tick() < 100);
    }
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 2, 2, 2]);
    assert_eq!(cannon_dial(&s), Some((6, 3)));
    let before = cannon_hp(&s, target);
    cannon_step(
        &mut s,
        &[Command::FireForceShield {
            owner: OWNER_PLAYER,
            x: 8,
            y: 8,
        }],
    );
    assert!(s.building_shield_ticks(1) > 0);
    // The blackout cuts the grid, so the powered cannon stops and falls.
    assert_eq!(cannon_hp(&s, target), before);
    for _ in 0..3 {
        assert_eq!(cannon_damage(&mut s, target, 1), [0]);
    }
    assert_eq!(cannon_hp(&s, target), before);
    assert_eq!(cannon_dial(&s), None);
    // Cover alone does not stop it once power is back.
    assert!(s.building_shield_ticks(1) > 0);
    assert_eq!(cannon_damage(&mut s, target, 4), [1, 1, 1, 2]);
}

#[test]
fn a_gattling_cannon_save_from_before_it_could_fire_stays_quiet() {
    let mut s = cannon_sim("");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 2, 2, 2]);
    let bytes = s.save_bytes().unwrap();
    // The shape of a save written before this change: no gattling gun in the
    // defence table, no building in the gattling table, and no timer. The
    // keys come out of the text so every other byte stays as written.
    let stripped = {
        let without = |text: &str, key: &str| {
            let needle = format!("\"{key}\":");
            let start = text.find(&needle).unwrap();
            let rest = &text[start + needle.len()..];
            let mut depth = 0;
            let mut quoted = false;
            let mut escaped = false;
            let mut end = rest.len();
            for (i, c) in rest.char_indices() {
                if quoted {
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        quoted = false;
                    }
                    continue;
                }
                match c {
                    '"' => quoted = true,
                    '{' | '[' => depth += 1,
                    '}' | ']' => {
                        depth -= 1;
                        if depth == 0 {
                            end = i + 1;
                            break;
                        }
                    }
                    ',' if depth == 0 => {
                        end = i;
                        break;
                    }
                    _ => {}
                }
            }
            let mut out = text[..start].to_string();
            let tail = &rest[end..];
            out.push_str(tail.strip_prefix(',').unwrap_or(tail));
            if out.ends_with(',') && out.len() == start + 1 {
                out.pop();
            }
            out
        };
        let text = String::from_utf8(bytes[12..].to_vec()).unwrap();
        let text = without(&without(&text, "defences"), "gattlings");
        let mut out = bytes[..12].to_vec();
        out.extend(text.into_bytes());
        out
    };
    let mut old = Sim::from_save_bytes(&stripped).unwrap();
    assert_eq!(old.save_bytes().unwrap(), stripped);
    assert!(!old.spins_defence_gattlings());
    let before = cannon_hp(&old, target);
    for _ in 0..12 {
        old.step(&[]);
    }
    assert_eq!(cannon_hp(&old, target), before);
    assert!(old
        .drain_events()
        .iter()
        .all(|e| !matches!(e, Event::Fired { shooter: 1, .. })));
}

#[test]
fn hostile_gattling_cannon_state_is_refused() {
    let mut s = cannon_sim("");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    cannon_damage(&mut s, target, 6);
    let bytes = s.save_bytes().unwrap();
    let load = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        f(&mut json);
        let mut out = bytes[..12].to_vec();
        out.extend(serde_json::to_vec(&json).unwrap());
        Sim::from_save_bytes(&out)
    };
    assert!(load(&|_| {}).is_ok());
    use serde_json::json;
    for (path, value) in [
        ("/defences/active/1/spin/timer", json!(10)),
        ("/defences/active/1/spin/timer", json!(-1)),
        ("/defences/active/1/spin/stage", json!(3)),
        ("/defences/active/1/spin", json!({"timer": 0, "stage": 0})),
        ("/defences/guns/0/weapon/damage", json!(0)),
        // A weapon that is not the first stage weapon of the table.
        ("/defences/guns/0/weapon/damage", json!(7)),
        // A reload longer than any weapon the gun can pick.
        ("/defences/active/1/remaining", json!(99)),
        // A stage slot that does not exist would overflow unchecked maths.
        ("/gattlings/0/stages/0/slot", json!(255)),
        ("/gattlings/0/stages/0/slot", json!(254)),
    ] {
        let shown = value.clone();
        let set = load(&|json| *json.pointer_mut(path).unwrap() = value.clone());
        assert!(set.is_err(), "{path} {shown}");
    }
    let all_slots = load(&|json| {
        for stage in json["gattlings"]["0"]["stages"].as_array_mut().unwrap() {
            stage["slot"] = serde_json::json!(255);
        }
    });
    assert!(
        all_slots.is_err(),
        "stage slots of 255 must not panic or pass"
    );
    let no_table = load(&|json| {
        json.as_object_mut().unwrap().remove("gattlings");
    });
    assert!(no_table.is_err(), "a gattling gun without its stage table");
    let ordinary = load(&|json| {
        json["defences"]["guns"]["0"]["gattling"] = json!(false);
        json["defences"]["active"]["1"]
            .as_object_mut()
            .unwrap()
            .remove("spin");
    });
    assert!(
        ordinary.is_err(),
        "an ordinary gun cannot hit with a primary"
    );
    // A timer on a battery whose gun is not a gattling is refused.
    let mut plain = cannon_sim("");
    plain.defences.guns.get_mut(&0).unwrap().gattling = false;
    let spin = s.defences.active[&1].spin.unwrap();
    plain.defences.active.insert(
        1,
        Battery {
            spin: Some(spin),
            ..Default::default()
        },
    );
    assert!(plain.save_bytes().is_err());
}

#[test]
fn a_gattling_cannon_burst_finishes_with_the_weapon_that_began_it() {
    let burst =
        "[Cannon]\nWeapon1=B1\nWeapon2=C1\nWeapon3=B2\nWeapon4=C2\nWeapon5=B3\nWeapon6=C3\n\
        Stage1=2\nStage2=4\nStage3=99\n\
        [B1]\nDamage=1\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [B2]\nDamage=2\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [B3]\nDamage=3\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C1]\nDamage=11\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C2]\nDamage=12\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C3]\nDamage=13\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [Dart]\nImage=Dart\nAA=yes\n";
    let mut s = cannon_sim(burst);
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    let mut fired = Vec::new();
    for tick in 1..=12 {
        let activate = [Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        }];
        let events = cannon_step(&mut s, if tick == 1 { &activate } else { &[] });
        for mode in cannon_modes(&events) {
            fired.push((tick, mode));
        }
    }
    // The timer keeps rising through the reload, so the next burst opens
    // from stage 3 even though stage 2 began it.
    assert_eq!(
        fired,
        [
            (1, Some(0)),
            (2, Some(0)),
            (3, Some(0)),
            (11, Some(4)),
            (12, Some(4))
        ]
    );
}

#[test]
fn a_gattling_cannon_skips_a_stage_without_an_end_and_resets_at_rate_down_zero() {
    let mut s = cannon_sim("[Cannon]\nStage2=\n");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 3, 3, 3]);
    let mut s = cannon_sim("[Cannon]\nRateDown=0\n");
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 6), [1, 1, 1, 2, 2, 2]);
    assert_eq!(cannon_dial(&s), Some((6, 3)));
    cannon_step(&mut s, &[Command::Destroy { id: target }]);
    assert_eq!(cannon_dial(&s), None, "a rate down of zero resets at once");
}

#[test]
fn the_stage_table_gains_a_structure_only_with_its_gun() {
    let rules = Rules::load(&IniFile::parse(CANNON_RULES), &IniFile::default());
    let kinds = ["Cannon", "Plant", "Target", "Worker"].map(str::to_owned);
    let mut s = Sim::new(31);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    assert!(
        s.gattlings.table(0).is_none(),
        "vehicles only, so an older match restarts unchanged"
    );
    s.configure_defences(&kinds, &rules);
    s.configure_defence_gattlings(&kinds, &rules);
    assert!(s.gattlings.table(0).is_some());
    assert!(s.spins_defence_gattlings());
}

#[test]
fn a_gattling_cannon_fires_when_one_armour_takes_no_damage_yet() {
    // Stage 1 takes 0 percent of concrete, the later stages 25 percent.
    let patch =
        "[G1]\nDamage=25\nWarhead=H1\n[G2]\nDamage=25\nWarhead=H2\n[G3]\nDamage=25\nWarhead=H3\n\
        [H1]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,0%,100%,100%\n\
        [H2]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,25%,100%,100%\n\
        [H3]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,25%,100%,100%";
    let mut s = cannon_sim(patch);
    let target = {
        let id = s.next_id_peek();
        cannon_step(
            &mut s,
            &[
                Command::Spawn {
                    kind: 2,
                    x: Fix::from_raw(14 * 256),
                    y: Fix::from_int(9),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 1_000_000,
                    armor: 8,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: crate::OWNER_NEUTRAL,
                },
            ],
        );
        id
    };
    assert_eq!(
        cannon_damage(&mut s, target, 9),
        [0, 0, 0, 6, 6, 6, 6, 6, 6]
    );
    assert_eq!(cannon_dial(&s), Some((9, 3)), "it spun up on zero damage");
}

#[test]
fn a_gattling_cannon_respects_the_minimum_range_of_each_weapon() {
    let close = "[G1]\nMinimumRange=3\n[G2]\nMinimumRange=3\n[G3]\nMinimumRange=3\n\
        [A1]\nMinimumRange=3\n[A2]\nMinimumRange=3\n[A3]\nMinimumRange=3";
    let mut s = cannon_sim(close);
    let target = cannon_target(&mut s, 12 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 4), [0, 0, 0, 0]);
    assert_eq!(cannon_dial(&s), None);
    assert!(!s.can_order_defence_attack(1, target));
}

#[test]
fn a_gattling_cannon_prefers_a_nearer_aircraft_to_a_farther_ground_target() {
    let mut s = cannon_sim("");
    let ground = cannon_target(&mut s, 16 * 256, Loco::Track);
    let air = cannon_target(&mut s, 13 * 256, Loco::Fly);
    let activate = [Command::AssignOwner {
        id: ground,
        owner: OWNER_ENEMY,
    }];
    let events = cannon_step(&mut s, &activate);
    let _ = events;
    cannon_step(
        &mut s,
        &[Command::AssignOwner {
            id: air,
            owner: OWNER_ENEMY,
        }],
    );
    let fired_at = |events: &[Event]| {
        events.iter().find_map(|e| match *e {
            Event::Fired {
                shooter: 1, target, ..
            } => Some(target),
            _ => None,
        })
    };
    // Both were activated by now; the nearer aircraft is the automatic pick.
    let events = cannon_step(&mut s, &[]);
    assert_eq!(fired_at(&events), Some(air));
}

#[test]
fn losing_power_during_a_reload_stops_a_gattling_cannon_and_lets_its_timer_fall() {
    let slow = "[G1]\nROF=8\n[G2]\nROF=8\n[G3]\nROF=8\n[A1]\nROF=8\n[A2]\nROF=8\n[A3]\nROF=8";
    let mut s = cannon_sim(slow);
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 1), [1]);
    assert_eq!(cannon_dial(&s), Some((1, 1)));
    cannon_step(&mut s, &[Command::Destroy { id: 2 }]);
    // The destroying tick is a reload tick without power.
    assert_eq!(cannon_dial(&s), None);
    assert_eq!(cannon_damage(&mut s, target, 8), [0; 8]);
    cannon_step(&mut s, &[site(1, 2, OWNER_PLAYER, 100)]);
    // The restoring tick fired stage 1 and started the reload. The timer
    // kept rising through it, so the next round is a stage 3 round.
    assert_eq!(
        cannon_damage(&mut s, target, 9),
        [0, 0, 0, 0, 0, 0, 0, 3, 0]
    );
}

#[test]
fn a_dead_order_does_not_cost_a_reloading_gattling_cannon_its_speed() {
    let slow = "[Cannon]\nStage1=30\nStage2=60\nStage3=90\n\
        [G1]\nROF=8\n[G2]\nROF=8\n[G3]\nROF=8\n[A1]\nROF=8\n[A2]\nROF=8\n[A3]\nROF=8";
    let mut s = cannon_sim(slow);
    let first = cannon_target(&mut s, 14 * 256, Loco::Track);
    let second = cannon_target(&mut s, 15 * 256, Loco::Track);
    cannon_step(
        &mut s,
        &[
            Command::AssignOwner {
                id: first,
                owner: OWNER_ENEMY,
            },
            Command::AssignOwner {
                id: second,
                owner: OWNER_ENEMY,
            },
        ],
    );
    cannon_step(
        &mut s,
        &[Command::Attack {
            id: 1,
            target: first,
        }],
    );
    assert_eq!(s.defence_attack_order(1), Some(first));
    // The first shot left on the order tick. Kill the ordered target now,
    // eight reload ticks follow, and the timer must not fall.
    cannon_step(&mut s, &[Command::Destroy { id: first }]);
    assert_eq!(s.defence_attack_order(1), None, "a dead order goes at once");
    for _ in 0..7 {
        cannon_step(&mut s, &[]);
    }
    // The reload finished inside those ticks and the gun fired at the
    // second target without losing a single tick of timer.
    assert_eq!(cannon_dial(&s), Some((10, 1)));
    assert!(cannon_hp(&s, second) < 1_000_000);
}

#[test]
fn a_burst_whose_target_dies_does_not_slow_a_gattling_cannon() {
    let burst = "[Cannon]\nStage1=30\nStage2=60\nStage3=90\nRateDown=50\n\
        [G1]\nROF=8\nBurst=3\nSpeed=100\nProjectile=Dart\n[Dart]\nImage=Dart";
    for company in [true, false] {
        let mut s = cannon_sim(burst);
        let first = cannon_target(&mut s, 14 * 256, Loco::Track);
        let second = cannon_target(&mut s, 15 * 256, Loco::Track);
        let mut attack = vec![Command::AssignOwner {
            id: first,
            owner: OWNER_ENEMY,
        }];
        if company {
            attack.push(Command::AssignOwner {
                id: second,
                owner: OWNER_ENEMY,
            });
        }
        cannon_step(&mut s, &attack);
        cannon_step(&mut s, &[]);
        assert_eq!(cannon_dial(&s), Some((2, 1)));
        // Two of the three rounds are out. The third has nobody to follow.
        let events = cannon_step(&mut s, &[Command::Destroy { id: first }]);
        assert_eq!(cannon_modes(&events), []);
        assert_eq!(cannon_dial(&s), company.then_some((3, 1)));
    }
}

#[test]
fn a_burst_that_kills_its_target_can_still_be_saved() {
    let burst =
        "[G1]\nDamage=1000000\nROF=8\nBurst=3\nSpeed=2000\nProjectile=Dart\n[Dart]\nImage=Dart";
    let mut s = cannon_sim(burst);
    let target = cannon_target(&mut s, 10 * 256, Loco::Track);
    let attack = [Command::AssignOwner {
        id: target,
        owner: OWNER_ENEMY,
    }];
    let mut left_over = false;
    for tick in 0..4 {
        // Every step saves, loads and compares.
        cannon_step(&mut s, if tick == 0 { &attack } else { &[] });
        let pending = s.defences.active.get(&1).and_then(|gun| gun.pending);
        left_over |= pending.is_some() && s.units().is_empty();
    }
    assert!(left_over, "no round outlived its target");
}

#[test]
fn an_ordered_structure_keeps_a_reloading_gattling_cannon_turning() {
    let mut s = cannon_sim("[Cannon]\nStage1=30\nStage2=60\nStage3=90\n[G1]\nROF=8");
    s.step(&[site(1, 14, OWNER_ENEMY, 0)]);
    s.drain_events();
    // A cannon never picks a structure by itself.
    assert_eq!(cannon_modes(&cannon_step(&mut s, &[])), []);
    assert_eq!(cannon_dial(&s), None);
    let order = [Command::Attack { id: 1, target: 3 }];
    assert_eq!(cannon_modes(&cannon_step(&mut s, &order)), [Some(0)]);
    for tick in 2..=8 {
        assert_eq!(cannon_modes(&cannon_step(&mut s, &[])), []);
        assert_eq!(cannon_dial(&s), Some((tick, 1)));
    }
}

#[test]
fn a_beam_monument_gets_no_gattling_gun() {
    let beams = "[Cannon]\nTechLevel=-1\nWeapon1=Beam\nWeapon2=Beam\nWeapon3=Beam\n\
        Weapon4=Beam\nWeapon5=Beam\nWeapon6=Beam\n\
        [Beam]\nDamage=5\nROF=1\nRange=6\nIsLaser=yes\nProjectile=Low\nWarhead=Hit";
    let mut s = cannon_sim(beams);
    assert!(!s.spins_defence_gattlings());
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 3), [0, 0, 0]);
}

#[test]
fn a_gattling_cannon_with_no_weapon_in_its_first_stage_gets_no_gun() {
    let mut s = cannon_sim("[Cannon]\nWeapon1=\nWeapon2=");
    assert!(!s.spins_defence_gattlings());
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 4), [0, 0, 0, 0]);
}

#[test]
fn a_gattling_cannon_blast_uses_the_slot_that_fired() {
    let blast = "[Cannon]\nWeapon1=B1\nWeapon2=C1\nWeapon3=B2\nWeapon4=C2\nWeapon5=B3\nWeapon6=C3\n\
        [B1]\nDamage=10\nROF=8\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [B2]\nDamage=10\nROF=8\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [B3]\nDamage=10\nROF=8\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [C1]\nDamage=10\nROF=8\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [C2]\nDamage=10\nROF=8\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [C3]\nDamage=10\nROF=8\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Boom\n\
        [Dart]\nImage=Dart\nAA=yes\n\
        [Boom]\nCellSpread=1\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
    let mut s = cannon_sim(blast);
    let target = cannon_target(&mut s, 15 * 256, Loco::Track);
    let neighbour = cannon_target(&mut s, 16 * 256, Loco::Track);
    let before = cannon_hp(&s, neighbour);
    for id in [target, neighbour] {
        cannon_step(
            &mut s,
            &[Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            }],
        );
    }
    for _ in 0..10 {
        cannon_step(&mut s, &[]);
        if cannon_hp(&s, neighbour) < before {
            break;
        }
    }
    assert!(
        cannon_hp(&s, neighbour) < before,
        "the blast reached the neighbour"
    );
}

#[test]
fn the_gattling_tag_counts_towards_the_hash() {
    let mut a = cannon_sim("");
    let mut b = cannon_sim("");
    b.defences.guns.get_mut(&0).unwrap().gattling = false;
    assert_ne!(a.state_hash(), b.state_hash());
    let target = cannon_target(&mut a, 14 * 256, Loco::Track);
    let _ = target;
    assert_ne!(a.state_hash(), b.state_hash());
}

const TANK_AND_CANNON_RULES: &str = "[BuildingTypes]\n0=Cannon\n1=Plant\n\
    [VehicleTypes]\n0=Van\n[InfantryTypes]\n0=Worker\n[Worker]\nEngineer=yes\n\
    [Cannon]\nPowered=yes\nCapturable=yes\nIsGattling=yes\nWeaponCount=6\n\
    Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
    WeaponStages=3\nStage1=3\nStage2=6\nStage3=9\nRateUp=1\nRateDown=2\n\
    [Van]\nIsGattling=yes\nWeaponCount=6\n\
    Weapon1=G1\nWeapon2=A1\nWeapon3=G2\nWeapon4=A2\nWeapon5=G3\nWeapon6=A3\n\
    WeaponStages=3\nStage1=3\nStage2=6\nStage3=9\nRateUp=1\nRateDown=2\n\
    [Plant]\n\
    [G1]\nDamage=1\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [G2]\nDamage=2\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [G3]\nDamage=3\nROF=1\nRange=6\nProjectile=Low\nWarhead=Hit\n\
    [A1]\nDamage=11\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [A2]\nDamage=12\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [A3]\nDamage=13\nROF=1\nRange=9\nProjectile=High\nWarhead=Hit\n\
    [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n\
    [Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";

fn tank_and_cannon_sim(defence_gattlings: bool) -> Sim {
    let rules = Rules::load(&IniFile::parse(TANK_AND_CANNON_RULES), &IniFile::default());
    let kinds = ["Cannon", "Plant", "Van", "Target"].map(str::to_owned);
    let mut s = Sim::new(31);
    s.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    s.configure_target_rules(&kinds, &rules);
    s.configure_minimum_ranges(&kinds, &rules);
    s.configure_bursts(&kinds, &rules);
    s.configure_gattlings(&kinds, &rules);
    s.configure_defences(&kinds, &rules);
    if defence_gattlings {
        s.configure_defence_gattlings(&kinds, &rules);
    }
    s.configure_blasts(&kinds, &rules);
    // The cannon stands out of range, so the two matches play the same
    // history and differ only in their tables.
    s.step(&[
        site(0, 24, OWNER_PLAYER, -50),
        site(1, 2, OWNER_PLAYER, 50),
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(12),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1_000_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 3,
            x: Fix::from_raw(14 * 256),
            y: Fix::from_int(9),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1_000_000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 4,
            owner: crate::OWNER_NEUTRAL,
        },
    ]);
    s.step(&[
        Command::AssignOwner {
            id: 4,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 3, target: 4 },
    ]);
    for _ in 0..5 {
        s.step(&[]);
    }
    s.drain_events();
    s
}

#[test]
fn an_older_match_with_gattling_tanks_keeps_its_hash_and_bytes() {
    let reference = tank_and_cannon_sim(false);
    let full = tank_and_cannon_sim(true);
    assert!(reference.spins_gattlings());
    assert!(!reference.spins_defence_gattlings());
    assert!(full.spins_defence_gattlings());
    // The shape of the full match as the older code wrote it: no cannon
    // gun, no cannon in the stage table, and no cannon battery.
    let stripped = {
        let bytes = full.save_bytes().unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        json["defences"]["guns"]
            .as_object_mut()
            .unwrap()
            .remove("0");
        json["gattlings"].as_object_mut().unwrap().remove("0");
        json["defences"]["active"]
            .as_object_mut()
            .unwrap()
            .remove("1");
        let mut out = bytes[..12].to_vec();
        out.extend(serde_json::to_vec(&json).unwrap());
        out
    };
    let mut loaded = Sim::from_save_bytes(&stripped).unwrap();
    assert_eq!(loaded.state_hash(), reference.state_hash());
    assert_eq!(
        loaded.save_bytes().unwrap(),
        reference.save_bytes().unwrap()
    );
    // The tank still spins up in the loaded match, and the cannon stays
    // silent, exactly as in the reference.
    let target_hp = |s: &Sim| s.units().iter().find(|u| u.id == 4).unwrap().hp;
    let mut reference = reference;
    for _ in 0..6 {
        reference.step(&[]);
        loaded.step(&[]);
    }
    assert_eq!(loaded.state_hash(), reference.state_hash());
    assert!(target_hp(&loaded) < 1_000_000, "the tank kept firing");
    assert!(loaded
        .drain_events()
        .iter()
        .all(|e| !matches!(e, Event::Fired { shooter: 1, .. })));
}

#[test]
fn a_pending_round_from_the_wrong_kind_of_weapon_is_refused() {
    let burst =
        "[Cannon]\nWeapon1=B1\nWeapon2=C1\nWeapon3=B2\nWeapon4=C2\nWeapon5=B3\nWeapon6=C3\n\
        [B1]\nDamage=1\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [B2]\nDamage=2\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [B3]\nDamage=3\nROF=8\nBurst=3\nRange=6\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C1]\nDamage=11\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C2]\nDamage=12\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [C3]\nDamage=13\nROF=8\nBurst=3\nRange=9\nSpeed=100\nProjectile=Dart\nWarhead=Hit\n\
        [Dart]\nImage=Dart\nAA=yes\n";
    let mut s = cannon_sim(burst);
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    // One round of the ground burst, so a second is pending at the ground target.
    cannon_damage(&mut s, target, 1);
    assert!(s.defences.active[&1].pending.is_some());
    let bytes = s.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&bytes).is_ok());
    let swapped = {
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        json["defences"]["active"]["1"]["pending"]["slot"] = serde_json::json!(1);
        let mut out = bytes[..12].to_vec();
        out.extend(serde_json::to_vec(&json).unwrap());
        out
    };
    assert!(
        Sim::from_save_bytes(&swapped).is_err(),
        "an air weapon cannot be pending at a ground target"
    );
}

#[test]
fn a_gattling_cannon_with_a_weapon_a_defence_cannot_fire_gets_no_gun() {
    // No speed and not instant: the same refusal a primary gun gets.
    let dud = "[G1]\nProjectile=Shell\nWarhead=Dud\n[Shell]\nImage=Shell\n\
        [Dud]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
    let mut s = cannon_sim(dud);
    assert!(!s.spins_defence_gattlings());
    let target = cannon_target(&mut s, 14 * 256, Loco::Track);
    assert_eq!(cannon_damage(&mut s, target, 3), [0, 0, 0]);
}
