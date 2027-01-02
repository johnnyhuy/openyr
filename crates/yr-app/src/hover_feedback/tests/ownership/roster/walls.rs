//! Build, place, connect, render, damage and destroy walls (#1858).
use super::*;
use yr_app::{
    audio::AudioScene,
    cursor::Kind,
    effects::EffectScene,
    interaction,
    match_config::Country,
    sidebar::{self, ServiceMode},
};
use yr_assets::AssetFs;
use yr_render::sprites::SpriteBank;
use yr_sim::{terrain::Loco, Command, Fix, Role, WeaponSpec, OWNER_PLAYER};

/// Find a straight 6-cell horizontal strip of clear buildable ground near the
/// player's construction yard so both single placement and GuardRange=5 line
/// fill succeed.
fn clear_strip_near_yard(s: &Session, wall_slot: usize) -> (u16, u16) {
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
        .expect("player yard");
    let (yx, yy) = yard.cell;
    let x0 = yx.saturating_sub(8);
    let y0 = yy.saturating_sub(8);
    for y in y0..=yy.saturating_add(10) {
        for x in x0..=yx.saturating_add(10) {
            let ok = (0..6u16).all(|dx| {
                s.can_place(wall_slot, (x + dx, y))
                    && s.sight().cell(i32::from(x + dx), i32::from(y))
            });
            if ok {
                return (x, y);
            }
        }
    }
    panic!("no clear 6-cell strip within Adjacent=8 of yard at ({yx},{yy})");
}

fn build_wall(s: &mut Session, audio: &mut AudioScene, wall_slot: usize) {
    let order = s.produce(wall_slot).expect("wall order should queue");
    audio.commands(s, std::slice::from_ref(&order));
    s.step(&[order]);
    let events = s.sim.drain_events();
    audio.update(s, &events);
    let limit = u64::from(s.buildables[wall_slot].ticks) * 2 + 10;
    for _ in 0..limit {
        if s.slot_ready(wall_slot) {
            return;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(s, &events);
    }
    panic!("wall slot {wall_slot} never finished building");
}

fn spawn_armed(
    s: &mut Session,
    root: &str,
    unit_id: &str,
    weapon_id: &str,
    cell: (u16, u16),
    loco: Loco,
) -> u32 {
    let fs = AssetFs::open(std::path::Path::new(root)).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let kind = s.kinds.iter().position(|k| k == unit_id).unwrap() as u16;
    let id = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
            loco,
            speed: Fix::from_raw(32),
            hp: 200,
            armor: 0,
            weapon: Some(WeaponSpec::from_rules(&rules, weapon_id).unwrap()),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    id
}

fn verify_retail_wall(
    country: Country,
    wall_id: &str,
    barracks_id: &str,
    tank_id: &str,
    tank_weapon: &str,
    rifle_id: &str,
    rifle_weapon: &str,
) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, country);
    let idx = slot(&s, wall_id);
    assert_eq!(s.buildables[idx].category, sidebar::Category::Defences);
    assert_eq!(s.buildables[idx].cost, 100);
    assert_eq!(s.buildables[idx].ticks, 189);
    assert!(s.buildables[idx].cameo.is_some(), "{wall_id} cameo missing");
    assert!(
        s.is_wall_slot(idx),
        "{wall_id} must be registered as a wall"
    );
    // The default skirmish base includes the barracks; selling it locks the wall
    // until a new barracks stands.
    let barracks_kind = s.kinds.iter().position(|k| k == barracks_id).unwrap() as u16;
    if let Some(id) = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.kind == barracks_kind)
        .map(|b| b.id)
    {
        s.step(&[Command::Sell {
            id,
            cost: 0,
            percent: yr_rules::Decimal::ZERO,
        }]);
    }
    assert!(
        s.produce(idx).is_none(),
        "{wall_id} must wait for {barracks_id}"
    );

    own(&mut s, barracks_id);
    assert!(s.slot_available(idx), "{wall_id} opens after {barracks_id}");

    let capture = crate::menu_flow::Scratch::new();
    let mut audio = AudioScene::capture(root, MAP, &s, capture.0.to_str().unwrap()).unwrap();
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    let mut effects = EffectScene::default();

    let (x, y) = clear_strip_near_yard(&s, idx);
    let buildings_before = s.sim.buildings().len();

    // Build and place anchor piece at (x, y).
    build_wall(&mut s, &mut audio, idx);
    let place = s.place(idx, (x, y)).expect("anchor cell valid");
    s.step(&[place]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert_eq!(
        s.sim.buildings().len(),
        buildings_before,
        "{wall_id} places as an overlay, not a Building"
    );
    assert_eq!(s.sim.wall_at((x, y)).unwrap().mask, 0);

    // Build second piece, verify line preview up to GuardRange=5 (gap of 4 cells),
    // and place at (x + 5, y) for 0 extra credits.
    build_wall(&mut s, &mut audio, idx);
    let preview = s.wall_line_cells(idx, (x + 5, y));
    assert_eq!(
        preview.len(),
        5,
        "{wall_id} should fill 4 gap cells + anchor"
    );
    let credits_before_place = s.sim.credits();
    let place_end = s.place(idx, (x + 5, y)).expect("end cell valid");
    s.step(&[place_end]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert_eq!(
        s.sim.credits(),
        credits_before_place,
        "auto-filled wall segments cost no extra credits"
    );
    for dx in 0..=5u16 {
        assert!(
            s.sim.wall_at((x + dx, y)).is_some(),
            "wall at ({}, {y})",
            x + dx
        );
    }
    assert_eq!(s.sim.wall_at((x, y)).unwrap().mask, 2);
    assert_eq!(s.sim.wall_at((x + 2, y)).unwrap().mask, 2 | 8);
    assert_eq!(s.sim.wall_at((x + 5, y)).unwrap().mask, 8);

    // Live art decodes cleanly for intact and damaged frames.
    let base_mask = usize::from(s.sim.wall_at((x + 2, y)).unwrap().mask);
    for stage in 0..3usize {
        let sprite = bank
            .wall_sprite(wall_id, stage * 16 + base_mask, (x + 2, y))
            .unwrap_or_else(|| panic!("{wall_id} stage {stage} sprite must decode"));
        assert!(
            sprite.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
            "{wall_id} stage {stage} sprite had no body pixels"
        );
    }

    // Walls cannot be selected, sold or repaired.
    let cell = (i32::from(x + 2), i32::from(y));
    let empty = std::collections::BTreeSet::new();
    assert_eq!(
        interaction::at(&s, &empty, cell, false, false, ServiceMode::Sell).cursor,
        Kind::NoSell
    );
    assert_eq!(
        interaction::at(&s, &empty, cell, false, false, ServiceMode::Repair).cursor,
        Kind::NoRepair
    );
    assert_eq!(
        interaction::at(&s, &empty, cell, false, false, ServiceMode::None).select,
        None
    );

    // Save/load preserves walls byte for byte.
    resume(root, country, &mut s);

    // Rifle with Wall=no warhead deals 0 damage on force-fire.
    let stand = (x + 2, y + 2);
    let rifle = spawn_armed(&mut s, root, rifle_id, rifle_weapon, stand, Loco::Foot);
    let target = (
        Fix::from_int(i32::from(x + 2)) + Fix::from_raw(128),
        Fix::from_int(i32::from(y)) + Fix::from_raw(128),
    );
    s.step(&[Command::AttackGround {
        id: rifle,
        x: target.0,
        y: target.1,
    }]);
    for _ in 0..30 {
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
    }
    assert_eq!(
        s.sim.wall_at((x + 2, y)).unwrap().hp,
        900,
        "Wall=no rifle must leave {wall_id} undamaged"
    );

    // Tank with Wall=yes warhead damages through stages and destroys the wall.
    let tank = spawn_armed(
        &mut s,
        root,
        tank_id,
        tank_weapon,
        (x + 3, y + 2),
        Loco::Track,
    );
    let mut selected = std::collections::BTreeSet::new();
    selected.insert(tank);
    let force = interaction::at_frame_with_force_fire(
        &s,
        &s.animations,
        &selected,
        (f32::from(x + 2) + 0.5, f32::from(y) + 0.5),
        false,
        true,
        false,
        ServiceMode::None,
    );
    assert_eq!(force.cursor, Kind::Attack);
    assert!(!force.commands.is_empty());
    s.step(&force.commands);

    let mut saw_stage_1 = false;
    let mut saw_stage_2 = false;
    let mut destroyed = false;
    for _ in 0..3000 {
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
        if let Some(w) = s.sim.wall_at((x + 2, y)) {
            saw_stage_1 |= w.stage == 1;
            saw_stage_2 |= w.stage == 2;
        } else {
            destroyed = true;
            break;
        }
    }
    assert!(
        saw_stage_1 && saw_stage_2 && destroyed,
        "{wall_id} stages: {saw_stage_1} {saw_stage_2} {destroyed}"
    );
    assert!(
        s.sim.terrain().unwrap().passable(Loco::Track, x + 2, y),
        "breach at ({}, {y}) must be passable",
        x + 2
    );
    assert_eq!(s.sim.wall_at((x + 1, y)).unwrap().mask, 8);
    assert_eq!(s.sim.wall_at((x + 3, y)).unwrap().mask, 2);

    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(
        log.contains("\tPlaceBuilding\t"),
        "missing PlaceBuilding cue:\n{log}"
    );
    assert!(
        log.contains("\tBuildingGenericDie\t"),
        "missing BuildingGenericDie cue:\n{log}"
    );
}

#[test]
fn retail_allied_wall_builds_places_line_renders_and_breaks() {
    verify_retail_wall(
        Country::America,
        "GAWALL",
        "GAPILE",
        "MTNK",
        "105mm",
        "E1",
        "M60",
    );
}

#[test]
fn retail_soviet_wall_builds_places_line_and_breaks() {
    verify_retail_wall(
        Country::Russia,
        "NAWALL",
        "NAHAND",
        "HTNK",
        "120mm",
        "E2",
        "M1Carbine",
    );
}

#[test]
fn retail_yuri_citadel_wall_uses_generic_art_and_places() {
    verify_retail_wall(
        Country::Yuri,
        "GAFWLL",
        "YABRCK",
        "LTNK",
        "ATGUN",
        "INIT",
        "PsychicJab",
    );
}

#[test]
fn authored_wall_interaction_refuses_sell_repair_and_allows_force_fire() {
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[BuildingTypes]\n0=WALLA\n\
             [VehicleTypes]\n0=TANK\n\
             [Warheads]\n0=AP\n\
             [WALLA]\nWall=yes\nStrength=300\nArmor=concrete\nGuardRange=5\n\
             [TANK]\nPrimary=Cannon\nSpeed=6\n\
             [Cannon]\nDamage=100\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
             [Shell]\nInviso=no\n\
             [AP]\nWall=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &yr_formats::IniFile::parse("[WALLA]\nFoundation=1x1\nToOverlay=WALLA\nDamageLevels=3\n"),
    );
    let mut s = session_with_rules("", "");
    s.kinds = vec!["WALLA".into(), "TANK".into()];
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
    s.sim.enable_ground_fire();
    s.sim.configure_walls(&s.kinds, &rules);
    s.sim.place_map_wall(8, 8, 0, 0);
    let tank = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(8) + Fix::from_raw(128),
            y: Fix::from_int(10) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_raw(32),
            hp: 200,
            armor: 0,
            weapon: WeaponSpec::from_rules(&rules, "Cannon"),
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_PLAYER,
        },
    ]);
    let empty = std::collections::BTreeSet::new();
    assert_eq!(
        interaction::at(&s, &empty, (8, 8), false, false, ServiceMode::Sell).cursor,
        Kind::NoSell
    );
    assert_eq!(
        interaction::at(&s, &empty, (8, 8), false, false, ServiceMode::Repair).cursor,
        Kind::NoRepair
    );
    assert_eq!(
        interaction::at(&s, &empty, (8, 8), false, false, ServiceMode::None).select,
        None
    );
    let mut selected = std::collections::BTreeSet::new();
    selected.insert(tank);
    let force = interaction::at_frame_with_force_fire(
        &s,
        &s.animations,
        &selected,
        (8.5, 8.5),
        false,
        true,
        false,
        ServiceMode::None,
    );
    assert_eq!(force.cursor, Kind::Attack);
    assert_eq!(
        force.commands,
        vec![Command::AttackGround {
            id: tank,
            x: Fix::from_int(8) + Fix::from_raw(128),
            y: Fix::from_int(8) + Fix::from_raw(128),
        }]
    );
}

#[test]
fn retail_infantry_and_tank_shots_obey_walls() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::America);
    assert!(s.sim.walls_stop_shots());
    let wall_slot = slot(&s, "GAWALL");
    own(&mut s, "GAPILE");

    let capture = crate::menu_flow::Scratch::new();
    let mut audio = AudioScene::capture(root, MAP, &s, capture.0.to_str().unwrap()).unwrap();
    let mut bank = SpriteBank::open(root, MAP).unwrap();
    let mut effects = EffectScene::default();

    // Find a clear 5x5 patch near the player's yard where we can place a short wall
    // with unobstructed flanking room around it.
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
        .expect("player yard");
    let (yx, yy) = yard.cell;
    let mut patch = None;
    'search: for y in yy.saturating_sub(8)..=yy.saturating_add(10) {
        for x in yx.saturating_sub(8)..=yx.saturating_add(10) {
            let clear = (0..5u16).all(|dy| {
                (0..5u16).all(|dx| {
                    let c = (x + dx, y + dy);
                    s.sim.terrain().unwrap().passable(Loco::Track, c.0, c.1)
                        && s.sight().cell(i32::from(c.0), i32::from(c.1))
                        && !s.sim.units().iter().any(|u| {
                            (u.x.to_int_floor(), u.y.to_int_floor())
                                == (i32::from(c.0), i32::from(c.1))
                        })
                })
            });
            let wall_ok = (1..=3u16).all(|dy| s.can_place(wall_slot, (x + 2, y + dy)));
            if clear && wall_ok {
                patch = Some((x, y));
                break 'search;
            }
        }
    }
    let (px, py) = patch.expect("clear 5x5 patch near yard");
    let wall_kind = s.kinds.iter().position(|k| k == "GAWALL").unwrap() as u16;
    for dy in 1..=3u16 {
        s.sim.place_map_wall(px + 2, py + dy, wall_kind, 0);
    }

    // Spawn an enemy GI on the far side of the wall (unarmed so it stands still).
    let gi_kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let enemy = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: gi_kind,
            x: Fix::from_int(i32::from(px + 4)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(py + 2)) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 400,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy,
            owner: yr_sim::OWNER_ENEMY,
        },
    ]);

    // 1. Allied GI (M60 -> InvisibleLow, SubjectToWalls=yes, Wall=no) behind GAWALL:
    // idle auto-acquire leaves the walled enemy alone; explicit Attack moves around the wall.
    let gi = spawn_armed(&mut s, root, "E1", "M60", (px, py + 2), Loco::Foot);
    for _ in 0..20 {
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
    }
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == gi).unwrap().shots,
        0,
        "idle GI must not fire through GAWALL"
    );
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == enemy).unwrap().hp,
        400
    );

    s.step(&[Command::Attack {
        id: gi,
        target: enemy,
    }]);
    let mut gi_fired = false;
    for _ in 0..250 {
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
        if s.sim.units().iter().find(|u| u.id == gi).unwrap().shots > 0 {
            gi_fired = true;
            break;
        }
    }
    assert!(gi_fired, "GI should flank GAWALL and shoot the enemy");
    assert!(
        s.sim.units().iter().find(|u| u.id == enemy).unwrap().hp < 400,
        "enemy should take damage once GI clears GAWALL"
    );
    s.step(&[Command::Destroy { id: gi }]);

    // 2. Allied Grizzly (105mm -> Cannon, SubjectToWalls=yes, Wall=yes) behind GAWALL:
    // aims over GAWALL, shell hits GAWALL first with impact effect/audio and breaks it
    // before hitting the enemy behind it.
    let hp_before_tank = s.sim.units().iter().find(|u| u.id == enemy).unwrap().hp;
    let tank = spawn_armed(&mut s, root, "MTNK", "105mm", (px, py + 2), Loco::Track);
    s.step(&[Command::Attack {
        id: tank,
        target: enemy,
    }]);
    let wall_cell = (px + 2, py + 2);
    let mut hit_wall = false;
    let mut saved_mid_flight = false;
    for _ in 0..200 {
        if !saved_mid_flight && !s.sim.projectiles().is_empty() {
            resume(root, Country::America, &mut s);
            saved_mid_flight = true;
        }
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
        if s.sim.wall_at(wall_cell).is_some_and(|w| w.hp < 900) {
            hit_wall = true;
            break;
        }
    }
    assert!(saved_mid_flight, "Grizzly shell should be saved mid-flight");
    assert!(hit_wall, "Grizzly 105mm shell must hit GAWALL first");
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == enemy).unwrap().hp,
        hp_before_tank,
        "enemy behind GAWALL must not be hurt by first intercepted shell"
    );

    // Keep firing until GAWALL breaks and a subsequent shell hits the enemy.
    let mut broke_and_hit = false;
    for _ in 0..2000 {
        s.step(&[]);
        let ev = s.sim.drain_events();
        audio.update(&s, &ev);
        effects.update(&s, &ev, &mut bank);
        if s.sim.wall_at(wall_cell).is_none()
            && s.sim.units().iter().find(|u| u.id == enemy).unwrap().hp < hp_before_tank
        {
            broke_and_hit = true;
            break;
        }
    }
    assert!(
        broke_and_hit,
        "Grizzly must break GAWALL and then hit enemy behind it"
    );
    audio.finish().unwrap();
    let log = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(
        log.contains("\tBuildingGenericDie\t"),
        "missing wall destruction cue:\n{log}"
    );
}
