//! Guard, scatter, cheer and the radar events with the installed rules.
use super::super::*;
use super::naval::spawn_kind;
use super::{beside, resume, slot, start, unit};
use yr_app::match_config::Country;
use yr_assets::AssetFs;
use yr_sim::{terrain::Loco, Command, Event, Fix, GuardPost, Role, OWNER_ENEMY, OWNER_PLAYER};

fn rules(root: &str) -> yr_rules::Rules {
    let fs = AssetFs::open(std::path::Path::new(root)).unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    yr_rules::Rules::load(&fs.read_ini("RULESMD.INI").unwrap(), &art)
}

fn cell((x, y): (Fix, Fix)) -> (u16, u16) {
    (x.to_int_floor() as u16, y.to_int_floor() as u16)
}

/// A unit of the player's with the weapon that the rules give it.
fn arm(s: &mut Session, root: &str, id: &str, at: (u16, u16), loco: Loco) -> u32 {
    let rules = rules(root);
    let primary = rules.techno(id).unwrap().primary.clone();
    let kind = slot(s, id) as u16;
    let (owner, id) = (OWNER_PLAYER, s.sim.next_id_peek());
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(at.0.into()) + Fix::from_raw(128),
            y: Fix::from_int(at.1.into()) + Fix::from_raw(128),
            loco,
            speed: Fix::from_raw(48),
            hp: 300,
            armor: 0,
            weapon: primary.and_then(|w| yr_sim::WeaponSpec::trigger(&rules, &w)),
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

#[test]
fn retail_orders_read_the_installed_keys() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let globals = rules(dir.to_str().unwrap()).globals;
    let n = |text| yr_rules::Decimal::parse(text);
    assert_eq!(globals.orders.guard_area_targeting_delay, Some(36));
    assert_eq!(globals.orders.guard_mode_stray, n("2"));
    assert_eq!(globals.orders.maximum_cheer_rate, Some(300));
    assert!(!globals.orders.player_scatter);
    let radar = globals.radar_events;
    assert_eq!(radar.suppression, [8, 8, 8, 8, 8, 6]);
    assert_eq!(radar.visible, [200; 6]);
    assert_eq!(radar.lasts, [400; 6]);
    assert_eq!((radar.min_radius, radar.speed), (n("8"), n("1.2")));
    assert_eq!((radar.rotation, radar.color), (n(".05"), n(".1")));
    assert_eq!((radar.flash_frame, radar.combat_flash), (Some(7), Some(49)));
}

/// A Grizzly goes out at a soldier that it would not notice by itself, and
/// comes back. A V3 chooses targets on guard and at no other time.
#[test]
fn retail_guards_go_out_and_return() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, id, soldier) in [
        (Country::America, "MTNK", "E1"),
        (Country::Russia, "V3", "E2"),
    ] {
        let mut s = start(root, country);
        assert!(s.sim.uses_unit_orders());
        let grid = s.sim.terrain().unwrap();
        let (x, y) = (0..200)
            .flat_map(|y| (0..200).map(move |x| (x, y)))
            .find(|&(x, y)| grid.supports_foundation(x, y, 9, 3))
            .unwrap();
        // Seven cells are in sight, and out of the range of the tank's gun.
        let tank = arm(&mut s, root, id, (x + 1, y + 1), Loco::Track);
        let at = (x + 8, y + 1);
        let foe = spawn_kind(&mut s, soldier, at, Loco::Foot, OWNER_ENEMY, None);
        for _ in 0..60 {
            s.step(&[]);
        }
        assert_eq!(unit(&s, tank).attack, None, "{id} waits");
        s.step(&[Command::Guard {
            id: tank,
            post: None,
        }]);
        let home = (unit(&s, tank).x, unit(&s, tank).y);
        let sees = (0..80).any(|_| {
            s.step(&[]);
            unit(&s, tank).attack == Some(foe)
        });
        assert!(sees, "{id} on guard");
        resume(root, country, &mut s);
        let fires = (0..300).any(|_| {
            s.step(&[]);
            unit(&s, tank).shots > 0
        });
        assert!(fires, "{id} fires");
        // The rocket of a V3 reaches that far from its place.
        let u = unit(&s, tank);
        assert_eq!((u.x, u.y) != home, id == "MTNK", "{id} goes out");
        s.step(&[Command::Destroy { id: foe }]);
        for _ in 0..200 {
            s.step(&[]);
        }
        let u = unit(&s, tank);
        assert_eq!((u.x, u.y, u.target), (home.0, home.1, None), "{id}");
    }
}

/// An Engineer looks nine cells around itself for a building of the enemy.
#[test]
fn retail_engineer_on_guard_captures_a_near_building() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::America);
    let grid = s.sim.terrain().unwrap();
    let (x, y) = (0..200)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .find(|&(x, y)| grid.supports_foundation(x, y, 12, 4))
        .unwrap();
    let kind = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let plant = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind,
        x: x + 8,
        y,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let engineer = arm(&mut s, root, "ENGINEER", (x, y + 1), Loco::Foot);
    // Somebody of the player's has to see the building.
    arm(&mut s, root, "E1", (x + 7, y + 3), Loco::Foot);
    let owner = |s: &Session| {
        let b = s.sim.buildings().iter().find(|b| b.id == plant);
        b.map(|b| b.owner)
    };
    for _ in 0..60 {
        s.step(&[]);
    }
    assert_eq!(owner(&s), Some(OWNER_ENEMY));
    s.step(&[Command::Guard {
        id: engineer,
        post: None,
    }]);
    assert!(matches!(
        s.sim.guard_post(engineer),
        Some(GuardPost::Place(..))
    ));
    resume(root, Country::America, &mut s);
    let taken = (0..900).any(|_| {
        s.step(&[]);
        owner(&s) == Some(OWNER_PLAYER)
    });
    assert!(taken);
    // The capture is one of the events that Space goes to.
    let at = s.radar.next_mark().unwrap();
    let near = (at.0 - f32::from(x + 9)).hypot(at.1 - f32::from(y + 1));
    assert!(near < 1.0, "{at:?}");
}

/// The picture of a cheering G.I. is not the one of a waiting one, and it
/// waits again when the sequence is over.
#[test]
fn retail_soldiers_cheer_and_are_held_to_the_rate() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::America);
    let anyone = s.sim.units()[0].id;
    let at = cell(beside(&s, anyone, 5));
    let soldier = arm(&mut s, root, "E1", at, Loco::Foot);
    for _ in 0..3 {
        s.step(&[]);
    }
    let mut bank = yr_render::sprites::SpriteBank::open(root, super::MAP).unwrap();
    let mut picture = |s: &Session| {
        let pose = s.animations.get(soldier);
        bank.get_animated_at("E1", 128, [200, 0, 0], pose, 0)
            .map(|sprite| sprite.rgba.clone())
            .unwrap()
    };
    let waits = picture(&s);
    s.sim.drain_events();
    s.step(&[Command::Cheer]);
    assert!(s.sim.drain_events().contains(&Event::Cheered));
    resume(root, Country::America, &mut s);
    assert_ne!(picture(&s), waits);
    for _ in 0..40 {
        s.step(&[]);
    }
    assert_eq!(picture(&s), waits);
    assert!(!s.sim.can_cheer());
    for _ in 0..250 {
        s.step(&[]);
    }
    assert!(s.sim.can_cheer());
}
