//! Play a match with crates on an installed map until every kind was found (#1860).
use super::super::*;
use std::collections::{BTreeMap, BTreeSet};
use yr_app::{
    audio::AudioScene,
    effects::EffectScene,
    match_config::MatchConfig,
    session::{self, StartOptions},
    snapshot,
};
use yr_rules::Powerup;
use yr_sim::{terrain::Loco, Event, OWNER_ENEMY, OWNER_PLAYER};

const MAP: &str = "EB1.MMX";

fn start(root: &str) -> Session {
    let config = MatchConfig {
        crates: true,
        ..Default::default()
    };
    let options = StartOptions {
        shared_forces: true,
        ..Default::default()
    };
    session::load_with_config(root, MAP, 42, options, config).unwrap()
}

/// A scout next to the crate and its way onto it.
fn scout(s: &mut Session, cell: (u16, u16), afloat: bool) -> u32 {
    let (id, loco) = if afloat {
        ("DEST", Loco::Ship)
    } else {
        ("MTNK", Loco::Track)
    };
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let (cx, cy) = (i32::from(cell.0), i32::from(cell.1));
    let (x, y) = {
        let grid = s.sim.terrain().unwrap();
        let free = |x: i32, y: i32| {
            grid.passable(loco, x as u16, y as u16)
                && (s.sim.units().iter())
                    .all(|u| (u.x.to_int_floor(), u.y.to_int_floor()) != (x, y))
        };
        (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (cx + dx, cy + dy)))
            .find(|&(x, y)| (x, y) != (cx, cy) && free(x, y))
            .expect("a cell beside the crate")
    };
    let at = |v: i32| Fix::from_int(v) + Fix::from_raw(128);
    let unit = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: at(x),
            y: at(y),
            loco,
            speed: Fix::from_raw(40),
            hp: 400,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: unit,
            owner: OWNER_PLAYER,
        },
    ]);
    s.step(&[Command::Move {
        id: unit,
        x: at(cx),
        y: at(cy),
    }]);
    unit
}

#[test]
fn a_match_on_an_installed_map_gives_every_kind_of_crate() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root);
    assert!(s.sim.drops_crates());
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();
    let mut bank = yr_render::sprites::SpriteBank::open(root, MAP).unwrap();
    let rules = yr_assets::AssetFs::open(&dir)
        .unwrap()
        .read_ini("RULESMD.INI")
        .unwrap();
    let mut scene = EffectScene::default();
    let listed: Vec<(Powerup, Option<&str>)> = (Powerup::ALL.into_iter())
        .filter_map(|p| {
            let mut fields = rules.value("Powerups", p.name())?.split(',').map(str::trim);
            let share: i64 = fields.next()?.parse().ok()?;
            let anim = fields.next().filter(|name| *name != "<none>");
            (share > 0).then_some((p, anim))
        })
        .collect();
    assert_eq!(listed.len(), 8);
    let mut found: BTreeMap<Powerup, usize> = BTreeMap::new();
    let mut given = BTreeSet::new();
    let (mut floated, mut resumed) = (0, false);
    for round in 0..400 {
        if listed.iter().all(|(p, _)| found.contains_key(p)) && found.len() == 8 && resumed {
            break;
        }
        let (cell, afloat) = (0..30)
            .find_map(|_| {
                s.step(&[]);
                s.sim.crates().next()
            })
            .expect("a crate lies somewhere");
        s.sim.drain_events();
        let image = s.drawn_crates()[0].1.to_owned();
        assert!(bank.crate_sprite(&image, cell).is_some(), "{image}");
        floated += usize::from(afloat);
        let id = scout(&mut s, cell, afloat);
        let units = s.sim.units().len();
        let mut opened = None;
        for _ in 0..400 {
            scene.remember(&s);
            s.step(&[]);
            let events = s.sim.drain_events();
            audio.update(&s, &events);
            scene.update(&s, &events, &mut bank);
            opened = events.iter().find_map(|e| match *e {
                Event::CrateOpened { powerup, owner, .. } => Some((powerup, owner)),
                _ => None,
            });
            if opened.is_some() {
                break;
            }
        }
        let (powerup, owner) = opened.unwrap_or_else(|| panic!("round {round}: {cell:?}"));
        *found.entry(powerup).or_default() += 1;
        assert!([OWNER_PLAYER, OWNER_ENEMY].contains(&owner));
        let anim = listed.iter().find(|(p, _)| *p == powerup).unwrap().1;
        if let Some(anim) = anim.filter(|_| owner == OWNER_PLAYER) {
            assert!(scene.active.iter().any(|e| e.name == anim), "{anim}");
        }
        if powerup == Powerup::Unit && s.sim.units().len() > units {
            let kind = s.sim.units().last().unwrap().kind;
            given.insert(s.kinds[usize::from(kind)].clone());
        }
        if round == 5 {
            // A save in the middle of it all goes on the same.
            let saved = snapshot::encode(&s).unwrap();
            let mut copy = start(root);
            snapshot::restore(&mut copy, &saved).unwrap();
            assert_eq!(snapshot::encode(&copy).unwrap(), saved);
            for _ in 0..200 {
                s.step(&[]);
                copy.step(&[]);
                assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
            }
            resumed = true;
        }
        s.step(&[Command::Destroy { id }]);
    }
    println!("found {found:?}, afloat {floated}, vehicles {given:?}");
    assert_eq!(found.len(), 8, "{found:?}");
    let goodie = |id: &String| {
        let listed = |key| rules.value(id, key).is_some_and(|v| v.starts_with('y'));
        listed("CrateGoodie") || id.ends_with("MCV")
    };
    assert!(!given.is_empty() && given.iter().all(goodie), "{given:?}");
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for (section, key) in [
        ("AudioVisual", "CrateMoneySound"),
        ("AudioVisual", "CrateRevealSound"),
        ("AudioVisual", "CrateFireSound"),
        ("AudioVisual", "CrateArmourSound"),
        ("AudioVisual", "CrateSpeedSound"),
        ("AudioVisual", "CratePromoteSound"),
        ("AudioVisual", "CrateUnitSound"),
        ("CrateRules", "HealCrateSound"),
    ] {
        let name = rules.value(section, key).unwrap();
        assert!(cues.contains(&format!("\t{name}\t")), "{key}={name}");
    }
}
