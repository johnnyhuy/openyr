//! The Aegis Cruiser, Sea Scorpion and Dreadnought that roster 9 adds (#1850),
//! with the installed rules, art and sounds.
use super::super::*;
use super::naval::{
    build_yard_and_ship, find_shore_pair, save_and_reload, spawn_kind, water_match, WATER_MAP,
};
use super::{slot, unit};
use yr_app::{audio::AudioScene, match_config::Country};
use yr_assets::AssetFs;
use yr_formats::IniFile;
use yr_render::sprites::{SpriteBank, UnitAppearance};
use yr_sim::{
    terrain::Ground, terrain::Loco, Command, Event, Fix, Role, WeaponSpec, OWNER_ENEMY,
    OWNER_PLAYER,
};

fn cell_of(s: &Session, id: u32) -> (u16, u16) {
    let u = unit(s, id);
    (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16)
}

fn centre((x, y): (u16, u16)) -> (Fix, Fix) {
    let at = |v| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
    (at(x), at(y))
}

/// The first water or building ground whose distance from `from` is in
/// `cells`.
fn site(s: &Session, from: (u16, u16), cells: (i32, i32), water: bool) -> (u16, u16) {
    let grid = s.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    let taken: Vec<_> = s.sim.units().iter().map(|u| cell_of(s, u.id)).collect();
    (0..grid.height())
        .flat_map(|ly| (0..grid.width()).map(move |lx| (lx, ly)))
        .map(|(lx, ly)| ((ox + lx as i32) as u16, (oy + ly as i32) as u16))
        .find(|&(x, y)| {
            let dx = i32::from(x.abs_diff(from.0));
            let dy = i32::from(y.abs_diff(from.1));
            let open = if water {
                grid.cell(x, y).is_some_and(|c| c.ground == Ground::Water)
                    && grid.passable(Loco::Ship, x, y)
            } else {
                grid.supports_foundation(x, y, 2, 2)
            };
            open && !taken.contains(&(x, y))
                && (cells.0 * cells.0..=cells.1 * cells.1).contains(&(dx * dx + dy * dy))
        })
        .unwrap_or_else(|| panic!("no site {cells:?} from {from:?}, water {water}"))
}

fn enemy(s: &mut Session, id: &str, at: (u16, u16), loco: Loco) -> u32 {
    spawn_kind(s, id, at, loco, OWNER_ENEMY, None)
}

/// An enemy plane in the air, `cells` from the ship.
fn overhead(s: &mut Session, ship: u32, cells: (i32, i32)) -> u32 {
    let at = site(s, cell_of(s, ship), cells, true);
    enemy(s, "ORCA", at, Loco::Fly)
}

/// What the ship takes of an enemy soldier, tank, building, ship, submarine
/// and flying plane, each spawned next to it and removed again.
fn takes(s: &mut Session, ship: u32) -> Vec<&'static str> {
    let from = cell_of(s, ship);
    let mut targets = Vec::new();
    for (name, id, loco, water) in [
        ("infantry", "E2", Loco::Foot, false),
        ("tank", "HTNK", Loco::Track, false),
        ("ship", "DEST", Loco::Ship, true),
        ("submarine", "SUB", Loco::Ship, true),
        ("flying plane", "ORCA", Loco::Fly, true),
    ] {
        let at = site(s, from, (9, 20), water);
        targets.push((name, enemy(s, id, at, loco)));
    }
    let (x, y) = site(s, from, (9, 20), false);
    let building = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16,
        x,
        y,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    targets.insert(2, ("building", building));
    let found = (targets.iter())
        .filter(|&&(_, target)| s.sim.can_attack_target(unit(s, ship), target))
        .map(|&(name, _)| name)
        .collect();
    for (_, target) in targets {
        s.step(&[Command::Destroy { id: target }]);
    }
    for _ in 0..200 {
        s.step(&[]);
    }
    s.sim.drain_events();
    found
}

/// Selects, sends and orders the ship to attack `target`, runs until it has
/// fired, sinks it and checks that each cue its rules name was heard.
fn sounds(root: &str, s: &mut Session, ship: u32, target: u32, rules: &IniFile, end: &str) {
    let id = s.kinds[usize::from(unit(s, ship).kind)].clone();
    let capture = crate::menu_flow::Scratch::new();
    let mut audio = AudioScene::capture(root, WATER_MAP, s, capture.0.to_str().unwrap()).unwrap();
    let step = |s: &mut Session, audio: &mut AudioScene, orders: &[Command]| {
        audio.commands(s, orders);
        s.step(orders);
        let events = s.sim.drain_events();
        audio.update(s, &events);
        events
    };
    audio.select(s, [ship]);
    let (x, y) = centre(site(s, cell_of(s, ship), (3, 5), true));
    step(s, &mut audio, &[Command::Move { id: ship, x, y }]);
    for _ in 0..40 {
        step(s, &mut audio, &[]);
    }
    step(s, &mut audio, &[Command::Attack { id: ship, target }]);
    let mut fired = false;
    for _ in 0..600 {
        let events = step(s, &mut audio, &[]);
        fired |= events
            .iter()
            .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == ship));
        if fired {
            break;
        }
    }
    assert!(fired, "{id} never fired");
    step(s, &mut audio, &[Command::Destroy { id: ship }]);
    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    let weapon = rules.value(&id, "Primary").unwrap();
    let cues = [
        rules.value(&id, "VoiceSelect"),
        rules.value(&id, "VoiceMove"),
        rules.value(&id, "VoiceAttack"),
        rules.value(&id, "MoveSound"),
        // A launcher's weapon is silent and its missile has the sound.
        rules.value(weapon, "Report").or_else(|| {
            let missile = rules.value(&id, "Spawns")?;
            rules.value(missile, "AuxSound1")
        }),
        rules.value(&id, end),
    ];
    for cue in cues {
        let cue = cue.unwrap_or_else(|| panic!("{id} names no cue: {cues:?}"));
        assert!(log.contains(&format!("\t{cue}\t")), "{id} {cue}\n{log}");
    }
    let end = format!("\t{}\t", rules.value(&id, end).unwrap());
    assert_eq!(log.matches(&end).count(), 1, "{id} {end}\n{log}");
}

fn hp(s: &Session, id: u32) -> Option<i64> {
    s.sim.units().iter().find(|u| u.id == id).map(|u| u.hp)
}

#[test]
fn retail_aegis_takes_only_what_flies_and_fires_on_the_way() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let rules = AssetFs::open(&dir)
        .unwrap()
        .read_ini("RULESMD.INI")
        .unwrap();
    // The radar it needs is an airfield, which also parks a plane.
    let (mut s, aegis) =
        build_yard_and_ship(root, Country::America, "GAYARD", "AEGIS", Some("AMRADR"));
    assert!(s.sim.uses_fleet_rules());
    assert_eq!(takes(&mut s, aegis), ["flying plane"]);

    let (x, y) = site(&s, cell_of(&s, aegis), (3, 40), false);
    s.step(&[Command::PlaceBuilding {
        kind: s.kinds.iter().position(|k| k == "AMRADR").unwrap() as u16,
        x,
        y,
        w: 3,
        h: 2,
        hp: 600,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Airfield,
    }]);
    let order = s.produce(slot(&s, "ORCA")).expect("queue a Harrier");
    s.step(&[order]);
    let parked = (0..2000)
        .find_map(|_| {
            s.step(&[]);
            let plane = s.sim.units().iter().find(|u| u.flight().is_some());
            plane.map(|u| u.id)
        })
        .expect("a parked Harrier");
    assert!(!s.sim.can_attack_target(unit(&s, aegis), parked));
    s.step(&[Command::Destroy { id: parked }]);

    // It opens fire on a plane overhead while it keeps sailing past.
    let from = cell_of(&s, aegis);
    let plane = overhead(&mut s, aegis, (6, 8));
    let (x, y) = centre(site(&s, from, (6, 10), true));
    s.step(&[Command::Move { id: aegis, x, y }]);
    let full = hp(&s, plane);
    let mut sailing_shot = false;
    for _ in 0..60 {
        s.step(&[]);
        sailing_shot |= unit(&s, aegis).target.is_some() && hp(&s, plane) < full;
    }
    assert!(sailing_shot);
    let mut s = save_and_reload(root, WATER_MAP, &s);
    s.step(&[Command::Destroy { id: plane }]);
    // The move sound is heard as it sets off, so it has to be at rest.
    s.step(&[Command::Stop { id: aegis }]);
    for _ in 0..200 {
        s.step(&[]);
    }
    s.sim.drain_events();
    let plane = overhead(&mut s, aegis, (6, 8));
    sounds(root, &mut s, aegis, plane, &rules, "SinkingSound");

    // It goes under slowly, with its picture and a wake.
    let bank = &mut SpriteBank::open(root, WATER_MAP).unwrap();
    let mut scene = yr_app::effects::EffectScene::default();
    let (mut pixels, mut wakes) = (Vec::new(), 0);
    while let Some(&(wreck, sunk)) = yr_app::sinking::wrecks(&s).first() {
        let shown = UnitAppearance {
            kind: &s.kinds[usize::from(wreck.kind)],
            tilt: [0, 0],
            shadow_tilt: [0, 0],
            turret: wreck.turret,
            passenger: None,
            charge: None,
            empty_rack: false,
        };
        let pose = (wreck.facing, sunk);
        let sprite = bank.sinking_canvas(shown, pose, [30, 80, 220], Default::default(), 0, None);
        pixels.push(sprite.map_or(0, |s| {
            let yr_render::sprites::SpriteCanvas::Projected(s) = s else {
                panic!("a ship is a model");
            };
            s.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] != 0)
                .count()
        }));
        s.step(&[]);
        let events = s.sim.drain_events();
        scene.update(&s, &events, bank);
        wakes += scene
            .active
            .iter()
            .filter(|e| e.born == s.sim.tick())
            .count();
        assert!(scene
            .active
            .iter()
            .all(|e| Some(e.name.as_str()) == rules.value("General", "Wake")));
    }
    assert_eq!(pixels.len(), 80);
    assert!(pixels[0] > 500 && pixels[40] < pixels[1], "{pixels:?}");
    assert!(wakes > 10, "{wakes} wakes");
}

#[test]
fn retail_sea_scorpion_has_a_gun_for_each_and_keeps_to_water() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let rules = AssetFs::open(&dir)
        .unwrap()
        .read_ini("RULESMD.INI")
        .unwrap();
    let (mut s, boat) = build_yard_and_ship(root, Country::Russia, "NAYARD", "HYD", Some("NARADR"));
    assert_eq!(
        takes(&mut s, boat),
        [
            "infantry",
            "tank",
            "building",
            "ship",
            "submarine",
            "flying plane"
        ]
    );
    let from = cell_of(&s, boat);
    let plane = overhead(&mut s, boat, (8, 10));
    let infantry = site(&s, from, (1, 40), false);
    assert!(s.sim.can_attack_target(unit(&s, boat), plane));
    assert!(s.sim.attack_uses_secondary(boat, plane));
    // An order to the shore ends in the water.
    let (x, y) = centre(infantry);
    s.step(&[Command::Move { id: boat, x, y }]);
    for _ in 0..600 {
        s.step(&[]);
        let (x, y) = cell_of(&s, boat);
        let ground = s.sim.terrain().unwrap().cell(x, y).unwrap().ground;
        assert_eq!(ground, Ground::Water);
    }
    s.step(&[Command::Destroy { id: plane }]);
    let from = cell_of(&s, boat);
    let at = site(&s, from, (3, 4), true);
    let prey = enemy(&mut s, "DEST", at, Loco::Ship);
    assert!(!s.sim.attack_uses_secondary(boat, prey));
    // A light ship dies to its own sound and does not sink.
    assert_eq!(rules.value("HYD", "SinkingSound"), None);
    sounds(root, &mut s, boat, prey, &rules, "DieSound");
}

#[test]
fn retail_dreadnought_lobs_two_missiles_and_waits_for_its_orders() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let rules = AssetFs::open(&dir)
        .unwrap()
        .read_ini("RULESMD.INI")
        .unwrap();
    let (mut s, dred) =
        build_yard_and_ship(root, Country::Russia, "NAYARD", "DRED", Some("NATECH"));
    assert_eq!(
        takes(&mut s, dred),
        ["infantry", "tank", "building", "ship", "submarine"]
    );
    let from = cell_of(&s, dred);
    let at = site(&s, from, (2, 6), false);
    let near = enemy(&mut s, "HTNK", at, Loco::Track);
    assert!(!s.sim.can_attack_target(unit(&s, dred), near));
    s.step(&[Command::Destroy { id: near }]);
    let at = site(&s, from, (11, 18), false);
    let tank = enemy(&mut s, "HTNK", at, Loco::Track);
    // Neither sitting still nor on an attack move does it pick the tank.
    let (x, y) = centre(site(&s, from, (3, 5), true));
    s.step(&[Command::AttackMove { id: dred, x, y }]);
    for _ in 0..200 {
        s.step(&[]);
        assert!(s.sim.projectiles().is_empty());
    }

    let bank = &mut SpriteBank::open(root, WATER_MAP).unwrap();
    let mut picture = |empty_rack| {
        let shown = UnitAppearance {
            kind: "DRED",
            tilt: [0, 0],
            shadow_tilt: [0, 0],
            turret: None,
            passenger: None,
            charge: None,
            empty_rack,
        };
        let sprite = bank.get_unit_in_cell(shown, 64, [220, 30, 30], Default::default(), 0, None);
        sprite.expect("a model").rgba.clone()
    };
    assert_ne!(picture(false), picture(true), "no picture without missiles");

    assert!(!s.sim.missile_rack_empty(unit(&s, dred)));
    s.sim.drain_events();
    s.step(&[Command::Attack {
        id: dred,
        target: tank,
    }]);
    let full = hp(&s, tank);
    let mut left = Vec::new();
    for tick in 0..100 {
        let fired = |e: &Event| matches!(e, Event::Fired { shooter, .. } if *shooter == dred);
        left.extend(s.sim.drain_events().into_iter().filter(fired).map(|_| tick));
        if s.sim.missile_rack_empty(unit(&s, dred)) {
            break;
        }
        s.step(&[]);
    }
    assert!(matches!(left[..], [a, b] if b - a == 20), "{left:?}");
    assert!(
        s.sim.missile_rack_empty(unit(&s, dred)),
        "the rack never emptied"
    );
    assert_eq!(s.sim.projectiles().len(), 2);
    // Both are on their way, whatever the ship does next.
    s.step(&[Command::Stop { id: dred }]);
    let mut impacts = 0;
    for _ in 0..600 {
        s.step(&[]);
        let events = s.sim.drain_events();
        impacts += (events.iter())
            .filter(|e| matches!(e, Event::Impact { .. }))
            .count();
    }
    assert_eq!(impacts, 2);
    assert!(hp(&s, tank) < full);
    let mut s = save_and_reload(root, WATER_MAP, &s);
    for _ in 0..100 {
        s.step(&[]);
    }
    assert!(!s.sim.missile_rack_empty(unit(&s, dred)));
    sounds(root, &mut s, dred, tank, &rules, "SinkingSound");
}

/// The rocket of a V3 and the cruise missile of a Boomer come down where
/// their target stood, and a tank that drove off gets away (#1900).
#[test]
fn retail_rockets_come_down_where_their_target_stood() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let rules = yr_rules::Rules::load(
        &AssetFs::open(&dir)
            .unwrap()
            .read_ini("RULESMD.INI")
            .unwrap(),
        &IniFile::default(),
    );
    for (country, id) in [(Country::Russia, "V3"), (Country::Yuri, "BSUB")] {
        let mut s = water_match(root, country);
        assert!(s.sim.aims_rockets_at_cells());
        let (water, land) = find_shore_pair(&s);
        let (from, loco) = if id == "V3" {
            (land, Loco::Track)
        } else {
            (water, Loco::Ship)
        };
        let primary = rules.techno(id).unwrap().primary.clone().unwrap();
        let weapon = WeaponSpec::trigger(&rules, &primary);
        let launcher = spawn_kind(&mut s, id, from, loco, OWNER_PLAYER, weapon);
        let at = site(&s, from, (11, 15), false);
        let tank = s.sim.next_id_peek();
        let (x, y) = centre(at);
        let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
        s.step(&[
            Command::Spawn {
                kind,
                x,
                y,
                loco: Loco::Track,
                speed: Fix::from_raw(40),
                hp: 400,
                armor: 5,
                weapon: None,
            },
            Command::AssignOwner {
                id: tank,
                owner: OWNER_ENEMY,
            },
        ]);
        s.step(&[Command::Attack {
            id: launcher,
            target: tank,
        }]);
        for _ in 0..60 {
            if s.sim.projectiles().is_empty() {
                s.step(&[]);
            }
        }
        assert_eq!(s.sim.projectiles().len(), 1, "{id}");
        let (x, y) = centre(site(&s, at, (5, 9), false));
        s.step(&[
            Command::Stop { id: launcher },
            Command::Move { id: tank, x, y },
        ]);
        s.sim.drain_events();
        let mut s = save_and_reload(root, WATER_MAP, &s);
        let mut hits = Vec::new();
        for _ in 0..600 {
            s.step(&[]);
            hits.extend(s.sim.drain_events().into_iter().filter_map(|e| match e {
                Event::Impact { x, y, .. } => Some((x, y)),
                _ => None,
            }));
            if s.sim.projectiles().is_empty() {
                break;
            }
        }
        assert_eq!(hits, [centre(at)], "{id}");
        assert_ne!(cell_of(&s, tank), at, "{id}");
        assert_eq!(hp(&s, tank), Some(400), "{id}");
    }
}
