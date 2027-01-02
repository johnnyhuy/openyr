//! Installed-game test for hovering and the Allied Robot Tank (#1857).
use super::naval::{save_and_reload, water_match, WATER_MAP};
use super::*;
use yr_app::{
    audio::AudioScene,
    effects::EffectScene,
    match_config::{Country, MatchConfig, CURRENT_ROSTER},
};
use yr_render::sprites::{SpriteBank, UnitAppearance, SHADOW_ALPHA};
use yr_sim::terrain::{Ground, Loco};

#[test]
fn retail_robot_tank_hovers_crosses_water_obeys_control_centre_and_renders() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();

    // Roster 13 offers ROBO to Allies only; older roster 12 omits it.
    let old_cfg = MatchConfig {
        roster: CURRENT_ROSTER - 1,
        ..Default::default()
    };
    let old = session::load_with_config(root, WATER_MAP, 42, Default::default(), old_cfg).unwrap();
    assert!(!old.buildables.iter().any(|b| b.id == "ROBO"));

    let mut sov_cfg = MatchConfig::default();
    sov_cfg.players[0].country = Country::Russia;
    let sov = session::load_with_config(root, WATER_MAP, 42, Default::default(), sov_cfg).unwrap();
    assert!(!sov.buildables.iter().any(|b| b.id == "ROBO"));

    let mut s = water_match(root, Country::America);
    assert!(s.sim.uses_hover_rules());
    assert!(s.sim.uses_powered_units());
    assert_eq!(s.wake_anim(), Some("WAKE1"));

    let robo_slot = slot(&s, "ROBO");
    assert!(
        s.buildables[robo_slot].cameo.is_some(),
        "ROBO must carry its sidebar cameo ROBOICON"
    );
    assert!(
        s.produce(robo_slot).is_none(),
        "ROBO must wait for GAROBO prerequisite"
    );

    // Build prerequisites (GAWEAP + GAROBO + GAPOWR power) and produce ROBO.
    own(&mut s, "GAPOWR");
    own(&mut s, "GAWEAP");
    own(&mut s, "GAROBO");
    assert!(
        s.slot_available(robo_slot),
        "ROBO opens once GAWEAP and GAROBO stand"
    );

    let order = s.produce(robo_slot).unwrap();
    let ticks = u64::from(s.buildables[robo_slot].ticks);
    s.step(&[order]);
    let known: Vec<u32> = s.sim.units().iter().map(|u| u.id).collect();
    let ordered = s.sim.tick();
    let born = |s: &Session| {
        s.sim
            .units()
            .iter()
            .find(|u| usize::from(u.kind) == robo_slot && !known.contains(&u.id))
            .map(|u| u.id)
    };
    while born(&s).is_none() {
        assert!(s.sim.tick() <= ordered + ticks * 3, "ROBO never rolled out");
        s.step(&[]);
    }
    let robo_id = born(&s).unwrap();
    for _ in 0..80 {
        s.step(&[]);
        if unit(&s, robo_id).rolling_out_of().is_none() {
            break;
        }
    }
    assert_eq!(unit(&s, robo_id).loco, Loco::Hover);
    assert!(!s.sim.is_deactivated(robo_id));
    assert!(s.hover_lift(unit(&s, robo_id)) > 0);

    // Voxel ROBO.VXL renders body and ground shadow pixels.
    let mut bank = SpriteBank::open(root, WATER_MAP).unwrap();
    let remap = bank.house_color("Americans");
    let canvas = bank
        .unit_canvas_in_cell(
            UnitAppearance {
                kind: "ROBO",
                passenger: None,
                empty_rack: false,
                tilt: [0, 0],
                shadow_tilt: [0, 0],
                turret: Some(64),
                charge: None,
            },
            64,
            remap,
            Default::default(),
            s.sim.tick(),
            None,
        )
        .expect("ROBO.VXL must render");
    let sprite = match canvas {
        yr_render::sprites::SpriteCanvas::Sheet(sp)
        | yr_render::sprites::SpriteCanvas::Projected(sp) => sp,
    };
    let pixels = sprite.rgba.as_chunks::<4>().0;
    assert!(
        pixels.iter().any(|p| p[3] == 255),
        "ROBO voxel must have opaque body pixels"
    );
    assert!(
        pixels.iter().any(|p| p[3] == SHADOW_ALPHA),
        "ROBO voxel must cast ground shadow pixels"
    );

    // Audio cues for ROBO selection, deactivation, deactivated selection and reactivation.
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, WATER_MAP, &s, out).unwrap();
    audio.select(&s, [robo_id]);

    // Find a water strip for crossing, wake and sinking tests.
    let grid = s.sim.terrain().unwrap().clone();
    let (ox, oy) = grid.origin();
    let water_cell = (0..grid.height())
        .flat_map(|ly| {
            (0..grid.width()).map(move |lx| ((ox + lx as i32) as u16, (oy + ly as i32) as u16))
        })
        .find(|&(x, y)| {
            grid.cell(x, y).is_some_and(|c| c.ground == Ground::Water)
                && grid
                    .cell(x + 3, y)
                    .is_some_and(|c| c.ground == Ground::Water)
                && grid.passable(Loco::Hover, x, y)
                && grid.passable(Loco::Hover, x + 3, y)
        })
        .expect("open water strip on AMAZON.MMX");

    let robo_kind = s.kinds.iter().position(|k| k == "ROBO").unwrap() as u16;
    let water_robo = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: robo_kind,
            x: Fix::from_int(i32::from(water_cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(water_cell.1)) + Fix::from_raw(128),
            loco: Loco::Hover,
            speed: Fix::from_raw(256),
            hp: 180,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: water_robo,
            owner: OWNER_PLAYER,
        },
    ]);
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let dest = (
        Fix::from_int(i32::from(water_cell.0 + 3)) + Fix::from_raw(128),
        Fix::from_int(i32::from(water_cell.1)) + Fix::from_raw(128),
    );
    s.step(&[Command::Move {
        id: water_robo,
        x: dest.0,
        y: dest.1,
    }]);
    let mut saw_wake = false;
    for _ in 0..50 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        effects.update(&s, &evs, &mut bank);
        if effects.active.iter().any(|e| e.name == "WAKE1") {
            saw_wake = true;
        }
        s.step(&[]);
        if unit(&s, water_robo).x.to_int_floor() >= i32::from(water_cell.0 + 3) {
            break;
        }
    }
    assert!(saw_wake, "moving ROBO over water must spawn WAKE1");

    // Save and reload mid-match preserves hover and powered state identically.
    let mut s = save_and_reload(root, WATER_MAP, &s);

    // Low power stops the one on land and sinks the one on water.
    let drain = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 1,
        y: 1,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: -9000,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }]);
    let evs = s.sim.drain_events();
    audio.update(&s, &evs);
    assert!(s.sim.is_deactivated(robo_id));
    assert_eq!(s.hover_lift(unit(&s, robo_id)), 0);
    assert!(
        !s.sim.units().iter().any(|u| u.id == water_robo),
        "deactivated ROBO over water must sink"
    );
    audio.select(&s, [robo_id]);

    // With power again it rises.
    s.step(&[Command::Destroy { id: drain }]);
    let evs = s.sim.drain_events();
    audio.update(&s, &evs);
    assert!(!s.sim.is_deactivated(robo_id));
    assert!(s.hover_lift(unit(&s, robo_id)) > 0);
    audio.finish().unwrap();

    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert!(cues.contains("\tRobotTankSelect\t"), "{cues}");
    assert!(cues.contains("\tRobotTankOffline\t"), "{cues}");
    assert!(cues.contains("\tRobotTankSelectDeactivated\t"), "{cues}");
    assert!(cues.contains("\tRobotTankOnline\t"), "{cues}");

    // Repair dock (GADEPT) acceptance vs shipyard (GAYARD) refusal on retail data.
    own(&mut s, "GADEPT");
    let depot = s
        .sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == "GADEPT" && b.owner == OWNER_PLAYER)
        .unwrap()
        .clone();
    let yard_slot = slot(&s, "GAYARD");
    let yard_pos = super::naval::ensure_water_site(&mut s, yard_slot);
    let yard_kind = s.kinds.iter().position(|k| k == "GAYARD").unwrap() as u16;
    s.step(&[Command::PlaceBuilding {
        kind: yard_kind,
        x: yard_pos.0,
        y: yard_pos.1,
        w: 4,
        h: 4,
        hp: 1000,
        armor: 0,
        power: -25,
        owner: OWNER_PLAYER,
        role: yr_sim::Factory::Naval.role(),
    }]);
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == "GAYARD" && b.owner == OWNER_PLAYER)
        .unwrap()
        .clone();
    s.step(&[Command::SetMapUnitHealth {
        id: robo_id,
        health: 128,
    }]);
    assert!(unit(&s, robo_id).hp < unit(&s, robo_id).max_hp);
    assert!(
        s.sim.can_enter_support(unit(&s, robo_id), &depot),
        "GADEPT must repair damaged ROBO"
    );
    assert!(
        !s.sim.can_enter_support(unit(&s, robo_id), &yard),
        "GAYARD must refuse ROBO"
    );
}
