//! Which installed vehicles fire at what they drive past (#1897).
use super::super::*;
use super::naval::spawn_kind;
use super::{beside, resume, start, unit};
use yr_app::match_config::Country;
use yr_assets::AssetFs;
use yr_formats::IniFile;
use yr_sim::{terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

/// Hurt, dead or under the control of the player.
fn struck(s: &Session, id: u32, full: i64) -> bool {
    let unit = s.sim.units().iter().find(|u| u.id == id);
    unit.is_none_or(|u| u.hp < full || u.owner != OWNER_ENEMY)
}

fn arm(root: &str, s: &mut Session, id: &str, distance: i32) -> u32 {
    let rules = yr_rules::Rules::load(
        &(AssetFs::open(std::path::Path::new(root)).unwrap())
            .read_ini("RULESMD.INI")
            .unwrap(),
        &IniFile::default(),
    );
    assert_eq!(rules.globals.normal_targeting_delay, Some(27));
    let primary = rules.techno(id).unwrap().primary.clone().unwrap();
    let anyone = s.sim.units()[0].id;
    let (x, y) = beside(s, anyone, distance);
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let uid = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::ONE,
            hp: 600,
            armor: 5,
            weapon: WeaponSpec::trigger(&rules, &primary),
        },
        Command::AssignOwner {
            id: uid,
            owner: OWNER_PLAYER,
        },
    ]);
    uid
}

fn cell((x, y): (Fix, Fix)) -> (u16, u16) {
    (x.to_int_floor() as u16, y.to_int_floor() as u16)
}

/// Drive a vehicle past an enemy soldier that cannot fight back. Returns
/// whether it struck the soldier before it came to a stop.
fn strikes_in_passing(
    root: &str,
    s: &mut Session,
    country: Country,
    id: &str,
    soldier: &str,
) -> bool {
    let tank = arm(root, s, id, 6);
    let at = cell(beside(s, tank, 3));
    let soldier = spawn_kind(s, soldier, at, Loco::Foot, OWNER_ENEMY, None);
    let (x, y) = beside(s, tank, 9);
    s.step(&[Command::Move { id: tank, x, y }]);
    let from = (unit(s, tank).x, unit(s, tank).y);
    let full = unit(s, soldier).hp;
    let mut hit = false;
    for tick in 0..300 {
        if unit(s, tank).target.is_none() {
            break;
        }
        assert_eq!(unit(s, tank).attack, None, "{id}");
        hit |= struck(s, soldier, full);
        if hit {
            break;
        }
        if tick == 60 {
            let u = unit(s, tank);
            assert_ne!((u.x, u.y), from, "{id} stands still");
        }
        if tick == 20 {
            resume(root, country, s);
        }
        s.step(&[]);
    }
    s.step(&[
        Command::Destroy { id: tank },
        Command::Destroy { id: soldier },
    ]);
    hit
}

#[test]
fn retail_tanks_with_the_key_fire_at_what_they_drive_past() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, soldier, ids) in [
        (
            Country::America,
            "E1",
            &[("MTNK", true), ("FV", false), ("MGTK", false)][..],
        ),
        (Country::Russia, "E2", &[("HTNK", true), ("APOC", false)]),
        (
            Country::Yuri,
            "INIT",
            &[
                ("LTNK", true),
                ("YTNK", true),
                ("SMIN", true),
                ("MIND", true),
                // It waits to be told whom to lift.
                ("TELE", false),
            ],
        ),
    ] {
        let mut s = start(root, country);
        assert!(s.sim.uses_passing_fire());
        for &(id, fires) in ids {
            let hit = strikes_in_passing(root, &mut s, country, id, soldier);
            assert_eq!(hit, fires, "{id}");
        }
    }
}

/// A War Miner defends itself on its way to the ore and while it loads. A
/// Chrono Miner has no gun.
#[test]
fn retail_war_miner_fires_at_work() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::Russia);
    let miner = arm(root, &mut s, "HARV", 6);
    s.step(&[Command::AssignRole {
        id: miner,
        role: Role::Harvester,
    }]);
    // First on its way, then at rest.
    for drives in [true, false] {
        let (x, y) = beside(&s, miner, 9);
        if drives {
            s.step(&[Command::Move { id: miner, x, y }]);
        } else {
            s.step(&[Command::Stop { id: miner }]);
        }
        for _ in 0..12 {
            s.step(&[]);
        }
        let at = cell(beside(&s, miner, 2));
        let soldier = spawn_kind(&mut s, "E2", at, Loco::Foot, OWNER_ENEMY, None);
        let full = unit(&s, soldier).hp;
        for wait in 0.. {
            assert!(wait < 90, "drives {drives}");
            assert_eq!(unit(&s, miner).attack, None);
            assert_eq!(
                unit(&s, miner).target.is_some(),
                drives,
                "after {wait} ticks"
            );
            if struck(&s, soldier, full) {
                break;
            }
            s.step(&[]);
        }
        resume(root, Country::Russia, &mut s);
        s.step(&[Command::Destroy { id: soldier }]);
    }
}
