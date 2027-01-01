//! The Crazy Ivan's bombs, the Engineer that removes them and the Navy
//! SEAL's charges in a new match (#1849).
use super::{
    infantry::build_infantry,
    minds::{building, enemy_at, run},
    *,
};
use yr_app::{bombs, effects::EffectScene};
use yr_assets::AssetFs;
use yr_render::sprites::SpriteBank;
use yr_sim::{Command, Fix, WeaponSpec};

/// Somebody with this weapon, standing at that point.
fn armed(
    s: &mut Session,
    root: &str,
    (id, weapon): (&str, &str),
    (x, y): (Fix, Fix),
    owner: u8,
) -> u32 {
    let fs = AssetFs::open(std::path::Path::new(root)).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let unit = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Foot,
            speed: Fix::from_raw(20),
            hp: 100,
            armor: 0,
            weapon: Some(WeaponSpec::from_rules(&rules, weapon).unwrap()),
        },
        Command::AssignOwner { id: unit, owner },
    ]);
    unit
}

fn cues(audio: AudioScene, capture: &crate::menu_flow::Scratch) -> String {
    audio.finish().unwrap();
    std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap()
}

fn assert_cues(cues: &str, wanted: &[&str]) {
    for cue in wanted {
        assert!(cues.contains(&format!("\t{cue}\t")), "{cue}\n{cues}");
    }
}

#[test]
fn retail_crazy_ivan_sticks_a_bomb_that_counts_down_and_goes_off() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Russia;
    let (mut s, ivan, mut audio, capture) = build_infantry(root, country, "IVAN", "NARADR", false);
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    let mut effects = EffectScene::default();
    let at = beside(&s, ivan, 3);
    let tank = enemy_at(&mut s, "HTNK", at);
    let order = Command::Attack {
        id: ivan,
        target: tank,
    };
    for order in std::iter::once(Some(order)).chain(std::iter::repeat_n(None, 90)) {
        run(&mut s, &mut audio, order.as_slice(), 1);
        if s.sim.bomb_on(tank).is_some() {
            break;
        }
    }
    assert!(s.sim.bomb_on(tank).is_some(), "never stuck");
    assert_eq!(unit(&s, tank).hp, 300);
    let icons = |s: &Session| {
        (bombs::icons(s).iter())
            .map(|i| (i.carrier, i.frame))
            .collect::<Vec<_>>()
    };
    assert_eq!(icons(&s), [(tank, 0)]);
    let (x, y) = beside(&s, ivan, 8);
    run(&mut s, &mut audio, &[Command::Move { id: ivan, x, y }], 100);
    // The second of six pictures, from a sixth of the way through.
    assert!(matches!(icons(&s)[..], [(_, 2 | 3)]), "{:?}", icons(&s));
    resume(root, country, &mut s);
    let mut exploded = false;
    let mut shown = false;
    for _ in 0..400 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        effects.update(&s, &events, &mut bank);
        exploded |= events
            .iter()
            .any(|e| matches!(e, Event::BombExploded { .. }));
        shown |= effects.active.iter().any(|e| e.name == "CRIVEXP");
    }
    assert!(exploded && shown, "{exploded} {shown}");
    assert!(s.sim.units().iter().all(|u| u.id != tank));
    assert!(icons(&s).is_empty());
    assert_cues(
        &cues(audio, &capture),
        &["CrazyIvanAttack", "CrazyIvanBombTick", "ExplosionCrazyIvan"],
    );
}

const SIZE: (u32, u32) = (800, 600);

/// A window looking at an enemy tank that carries the player's bomb.
fn looking_at_a_bomb(root: &str) -> (App, u32) {
    let (mut s, ivan, mut audio, _capture) =
        build_infantry(root, Country::Russia, "IVAN", "NARADR", false);
    let at = beside(&s, ivan, 3);
    let tank = enemy_at(&mut s, "HTNK", at);
    let stick = Command::Attack {
        id: ivan,
        target: tank,
    };
    run(&mut s, &mut audio, &[stick], 90);
    assert!(s.sim.bomb_on(tank).is_some());
    let cell = |v: Fix| v.raw() as f32 / 256.0;
    let at = (cell(unit(&s, tank).x), cell(unit(&s, tank).y));
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = SIZE;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.session = Some(s);
    app.center_world_at(at, (SIZE.0 - SIDEBAR_W, SIZE.1));
    (app, tank)
}

#[test]
fn retail_double_click_sets_off_a_bomb_only_where_the_rules_allow() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let (mut app, tank) = looking_at_a_bomb(root);
    let middle = (f64::from(SIZE.0 - SIDEBAR_W) / 2., f64::from(SIZE.1) / 2.);
    let detonations = |app: &mut App| {
        let orders = std::mem::take(&mut app.pending);
        (orders.into_iter())
            .filter(|c| matches!(c, Command::DetonateBomb { .. }))
            .collect::<Vec<_>>()
    };
    // CanDetonateTimeBomb=no, as installed.
    app.left_click(middle);
    app.left_click(middle);
    assert_eq!(detonations(&mut app), []);
    let fs = AssetFs::open(&dir).unwrap();
    let mut ini = fs.read_ini("RULESMD.INI").unwrap();
    ini.merge_from(&yr_formats::IniFile::parse(
        "[CombatDamage]\nCanDetonateTimeBomb=yes\n",
    ));
    let rules = yr_rules::Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let s = app.session.as_mut().unwrap();
    s.sim.configure_demolitions(&s.kinds, &rules);
    app.left_click(middle);
    assert_eq!(detonations(&mut app), [], "one click");
    app.left_click(middle);
    let orders = detonations(&mut app);
    assert_eq!(orders, [Command::DetonateBomb { id: tank }]);
    let s = app.session.as_mut().unwrap();
    s.step(&orders);
    s.step(&[]);
    assert!(s.sim.units().iter().all(|u| u.id != tank));
}

#[test]
fn retail_bomb_picture_is_drawn_over_its_carrier() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let (mut app, _) = looking_at_a_bomb(root);
    let now = std::time::Instant::now();
    let compose = |app: &App| {
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        app.compose_at(&mut frame, SIZE.0, SIZE.1, now);
        frame
    };
    let with = compose(&app);
    app.session.as_mut().unwrap().bomb_art = None;
    let without = compose(&app);
    let changed: Vec<(i32, i32)> = (with
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0))
    .enumerate()
    .filter(|(_, (a, b))| a != b)
    .map(|(i, _)| ((i as u32 % SIZE.0) as i32, (i as u32 / SIZE.0) as i32))
    .collect();
    assert!(changed.len() > 20, "{}", changed.len());
    let middle = (((SIZE.0 - SIDEBAR_W) / 2) as i32, (SIZE.1 / 2) as i32);
    for (x, y) in changed {
        assert!(
            (x - middle.0).abs() < 40 && (y - middle.1).abs() < 60,
            "{x},{y}"
        );
    }
}

#[test]
fn retail_engineer_takes_a_bomb_off_a_tank() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let country = Country::Russia;
    let (mut s, ivan, mut audio, capture) = build_infantry(root, country, "IVAN", "NARADR", false);
    let at = beside(&s, ivan, 3);
    let tank = enemy_at(&mut s, "HTNK", at);
    let stick = Command::Attack {
        id: ivan,
        target: tank,
    };
    run(&mut s, &mut audio, &[stick], 90);
    assert!(s.sim.bomb_on(tank).is_some());
    let at = beside(&s, tank, 2);
    let engineer = armed(&mut s, root, ("SENGINEER", "DefuseKit"), at, OWNER_PLAYER);
    let order = Command::Attack {
        id: engineer,
        target: tank,
    };
    let events = run(&mut s, &mut audio, &[order], 90);
    assert!(events.contains(&Event::BombDisarmed {
        engineer,
        carrier: tank
    }));
    assert_eq!(unit(&s, tank).hp, 300);
    assert_cues(&cues(audio, &capture), &["DefuseKit"]);
}

#[test]
fn retail_navy_seal_blows_up_a_power_plant() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    // GAAIRC is the British airfield and radar.
    let country = Country::Britain;
    let (mut s, seal, mut audio, capture) = build_infantry(root, country, "GHOST", "GAAIRC", false);
    let plant = building(&mut s, seal, "GAPOWR", OWNER_ENEMY, 100);
    let standing = |s: &Session| s.sim.buildings().iter().any(|b| b.id == plant);
    let order = Command::Attack {
        id: seal,
        target: plant,
    };
    for order in std::iter::once(Some(order)).chain(std::iter::repeat_n(None, 200)) {
        run(&mut s, &mut audio, order.as_slice(), 1);
        if s.sim.charge_on(plant).is_some() {
            break;
        }
    }
    assert!(s.sim.charge_on(plant).is_some(), "never planted");
    assert!(standing(&s));
    resume(root, country, &mut s);
    run(&mut s, &mut audio, &[], 30);
    assert!(!standing(&s));
    assert!(s.sim.units().iter().any(|u| u.id == seal));
    assert_cues(&cues(audio, &capture), &["SealPlaceBomb"]);
}
