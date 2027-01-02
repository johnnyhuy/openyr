//! Installed-game tests for the three amphibious hover transports (#1850).
use super::naval::{ensure_water_site, save_and_reload, water_match, WATER_MAP};
use super::*;
use yr_app::{
    audio::AudioScene,
    effects::EffectScene,
    match_config::{Country, MatchConfig},
};
use yr_render::sprites::{SpriteBank, UnitAppearance, SHADOW_ALPHA};
use yr_sim::{
    terrain::{Ground, Loco},
    Factory,
};

fn build_yard_and_craft(
    root: &str,
    country: Country,
    yard_id: &str,
    craft_id: &str,
) -> (Session, u32) {
    let mut s = water_match(root, country);
    let yard_slot = slot(&s, yard_id);
    let craft_slot = slot(&s, craft_id);
    assert!(
        s.buildables[yard_slot].cameo.is_some(),
        "{yard_id} cameo should load"
    );
    assert!(
        s.buildables[craft_slot].cameo.is_some(),
        "{craft_id} cameo should load"
    );
    assert!(
        sidebar::entries(&s, sidebar::Category::Structures)
            .any(|e| e == sidebar::Entry::Slot(yard_slot)),
        "{yard_id} visible on water map"
    );
    assert!(
        !s.slot_available(craft_slot),
        "{craft_id} must wait for {yard_id}"
    );

    let order = s.produce(yard_slot).expect("queue yard");
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(yard_slot) {
            break;
        }
        s.step(&[]);
    }
    assert!(s.slot_ready(yard_slot), "{yard_id} should finish building");
    let site = ensure_water_site(&mut s, yard_slot);
    s = save_and_reload(root, WATER_MAP, &s);
    s.step(&[Command::PlaceProduced {
        kind: yard_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Shipyard)
        .expect("shipyard placed")
        .clone();
    assert_eq!(s.kinds[usize::from(yard.kind)], yard_id);
    assert!(yard.accepts_rally());

    // Set a shipyard rally point on open water so the produced craft moves out cleanly.
    let grid = s.sim.terrain().unwrap().clone();
    let rally = (-8..=8i32)
        .flat_map(|dy| (-8..=8i32).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dx.abs().max(dy.abs()) >= 4)
        .filter_map(|(dx, dy)| {
            let x = u16::try_from(i32::from(yard.cell.0) + dx).ok()?;
            let y = u16::try_from(i32::from(yard.cell.1) + dy).ok()?;
            (grid.cell(x, y)?.ground == Ground::Water && grid.passable(Loco::Hover, x, y))
                .then_some((x, y))
        })
        .next();
    if let Some((rx, ry)) = rally {
        s.step(&[Command::SetRally {
            id: yard.id,
            cell: (rx, ry),
        }]);
        assert_eq!(
            s.sim
                .buildings()
                .iter()
                .find(|b| b.id == yard.id)
                .unwrap()
                .rally,
            Some((rx, ry))
        );
    }
    s = save_and_reload(root, WATER_MAP, &s);

    assert!(
        s.slot_available(craft_slot),
        "{craft_id} unlocked by {yard_id}"
    );
    let order = s.produce(craft_slot).expect("queue hover transport");
    assert!(matches!(
        order,
        Command::Produce {
            factory: Factory::Naval,
            ..
        }
    ));
    s.step(&[order]);
    let mut craft_uid = None;
    let limit = (s.buildables[craft_slot].ticks as usize) * 2 + 10;
    for _ in 0..limit {
        s.step(&[]);
        for event in s.sim.drain_events() {
            if let Event::Produced { id, kind } = event {
                if usize::from(kind) == craft_slot {
                    craft_uid = Some(id);
                }
            }
        }
        if craft_uid.is_some() {
            break;
        }
    }
    let craft_uid = craft_uid.expect("hover transport produced from shipyard");
    let craft = s
        .sim
        .units()
        .iter()
        .find(|u| u.id == craft_uid)
        .expect("hover transport present");
    assert_eq!(craft.loco, Loco::Hover);
    assert_eq!(s.kinds[usize::from(craft.kind)], craft_id);
    let (cx, cy) = (craft.x.to_int_floor() as u16, craft.y.to_int_floor() as u16);
    assert_eq!(
        s.sim.terrain().unwrap().cell(cx, cy).unwrap().ground,
        Ground::Water
    );
    let s = save_and_reload(root, WATER_MAP, &s);
    (s, craft_uid)
}

struct HoverTransportCase {
    country: Country,
    yard: &'static str,
    id: &'static str,
    depot: &'static str,
    vehicle: &'static str,
    soldier: &'static str,
    select_voice: &'static str,
    move_voice: &'static str,
    crushes: bool,
}

fn check_hover_transport(case: HoverTransportCase) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();

    // Older roster 13 omits all three hover transports.
    let mut old_cfg = MatchConfig {
        roster: 13,
        ..Default::default()
    };
    old_cfg.players[0].country = case.country;
    let old = session::load_with_config(root, WATER_MAP, 42, Default::default(), old_cfg).unwrap();
    assert!(!old.buildables.iter().any(|b| b.id == case.id));

    // Build shipyard and hover transport on AMAZON.MMX.
    let (mut s, craft_id) = build_yard_and_craft(root, case.country, case.yard, case.id);
    assert!(s.sim.uses_vehicle_transports());
    assert!(s.sim.uses_hover_rules());
    assert_eq!(s.wake_anim(), Some("WAKE1"));
    assert_eq!(unit(&s, craft_id).loco, Loco::Hover);
    assert_eq!(s.sim.transport_capacity(unit(&s, craft_id)), Some(12));
    assert!(s.hover_lift(unit(&s, craft_id)) > 0);
    assert!(s.shows_wake(unit(&s, craft_id)));

    // Voxel renders opaque body and shadow pixels (used over both land and water).
    let mut bank = SpriteBank::open(root, WATER_MAP).unwrap();
    let remap = bank.house_color(case.country.id());
    let canvas = bank
        .unit_canvas_in_cell(
            UnitAppearance {
                kind: case.id,
                passenger: None,
                empty_rack: false,
                tilt: [0, 0],
                shadow_tilt: [0, 0],
                turret: None,
                charge: None,
            },
            64,
            remap,
            Default::default(),
            s.sim.tick(),
            None,
        )
        .unwrap_or_else(|| panic!("{} voxel must render", case.id));
    let sprite = match canvas {
        yr_render::sprites::SpriteCanvas::Sheet(sp)
        | yr_render::sprites::SpriteCanvas::Projected(sp) => sp,
    };
    let pixels = sprite.rgba.as_chunks::<4>().0;
    assert!(
        pixels.iter().any(|p| p[3] == 255),
        "{} voxel must have opaque body pixels",
        case.id
    );
    assert!(
        pixels.iter().any(|p| p[3] == SHADOW_ALPHA),
        "{} voxel must cast shadow pixels",
        case.id
    );

    // Find an open water strip for wake, water-unload refusal, and sinking checks,
    // plus a clear dry land patch for boarding, 12-pip display, and unloading.
    let grid = s.sim.terrain().unwrap().clone();
    let (ox, oy) = grid.origin();
    let all_cells: Vec<(u16, u16)> = (0..grid.height())
        .flat_map(|ly| {
            (0..grid.width()).map(move |lx| ((ox + lx as i32) as u16, (oy + ly as i32) as u16))
        })
        .collect();

    let water_cell = all_cells
        .iter()
        .copied()
        .find(|&(x, y)| {
            (0..=3).all(|dx| {
                grid.cell(x + dx, y)
                    .is_some_and(|c| c.ground == Ground::Water)
                    && grid.passable(Loco::Hover, x + dx, y)
            })
        })
        .expect("open water strip on AMAZON.MMX");

    let land_cell = all_cells
        .iter()
        .copied()
        .find(|&(x, y)| {
            x > 3
                && y > 3
                && (-2..=2).all(|dy| {
                    (-2..=2).all(|dx| {
                        let cx = (i32::from(x) + dx) as u16;
                        let cy = (i32::from(y) + dy) as u16;
                        grid.cell(cx, cy).is_some_and(|c| c.ground == Ground::Clear)
                            && grid.passable(Loco::Track, cx, cy)
                            && grid.passable(Loco::Foot, cx, cy)
                    })
                })
                && s.sim.units().iter().all(|u| {
                    (u.x.to_int_floor() - i32::from(x))
                        .abs()
                        .max((u.y.to_int_floor() - i32::from(y)).abs())
                        > 3
                })
        })
        .expect("open dry land patch on AMAZON.MMX");

    let half = Fix::from_raw(128);
    let cell_pt = |(x, y): (u16, u16)| {
        (
            Fix::from_int(i32::from(x)) + half,
            Fix::from_int(i32::from(y)) + half,
        )
    };

    // Spawn a craft on land, board a vehicle (Size=3) and a soldier (Size=1) -> 4/12 pips.
    let craft_kind = s.kinds.iter().position(|k| k == case.id).unwrap() as u16;
    let veh_kind = s.kinds.iter().position(|k| k == case.vehicle).unwrap() as u16;
    let sol_kind = s.kinds.iter().position(|k| k == case.soldier).unwrap() as u16;

    let land_craft = s.sim.next_id_peek();
    let (lx, ly) = cell_pt(land_cell);
    s.step(&[
        Command::Spawn {
            kind: craft_kind,
            x: lx,
            y: ly,
            loco: Loco::Hover,
            speed: Fix::from_raw(6 * 256 / 10),
            hp: 300,
            armor: 1,
            weapon: None,
        },
        Command::AssignOwner {
            id: land_craft,
            owner: OWNER_PLAYER,
        },
    ]);
    let tank = s.sim.next_id_peek();
    let (tx, ty) = cell_pt((land_cell.0 - 1, land_cell.1));
    s.step(&[
        Command::Spawn {
            kind: veh_kind,
            x: tx,
            y: ty,
            loco: Loco::Track,
            speed: Fix::from_raw(7 * 256 / 10),
            hp: 300,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: OWNER_PLAYER,
        },
    ]);
    let soldier = s.sim.next_id_peek();
    let (sx, sy) = cell_pt((land_cell.0 + 1, land_cell.1));
    s.step(&[
        Command::Spawn {
            kind: sol_kind,
            x: sx,
            y: sy,
            loco: Loco::Foot,
            speed: Fix::from_raw(4 * 256 / 10),
            hp: 125,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: soldier,
            owner: OWNER_PLAYER,
        },
    ]);

    // Audio capture for select, move, enter and leave transport cues.
    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, WATER_MAP, &s, out).unwrap();
    audio.select(&s, [land_craft]);

    let board_cmds = [
        Command::Board {
            id: tank,
            carrier: land_craft,
        },
        Command::Board {
            id: soldier,
            carrier: land_craft,
        },
    ];
    audio.commands(&s, &board_cmds);
    s.step(&board_cmds);
    for _ in 0..80 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if s.sim.passengers(land_craft).len() == 2 {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(s.sim.passengers(land_craft).len(), 2);
    assert_eq!(s.sim.occupied_seats(unit(&s, land_craft)), 4);

    // 12-pip indicator draws 12 boxes with 4 filled.
    let mut pip_frame = vec![0u8; 320 * 128 * 4];
    s.draw_passengers(&mut pip_frame, (320, 128), land_craft, (120.0, 64.0));
    let drawn_pixels = pip_frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .count();
    assert_eq!(
        drawn_pixels,
        12 * 12 + 4 * 4,
        "{} must draw 12 pip frames with 4 filled interiors",
        case.id
    );

    // Save/reload mid-carry preserves passengers and exact bytes.
    let mut s = save_and_reload(root, WATER_MAP, &s);
    assert_eq!(s.sim.passengers(land_craft).len(), 2);

    // Unload on land emits LeaveTransportSound and restores both vehicle and soldier.
    s.step(&[Command::Unload { id: land_craft }]);
    for _ in 0..120 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if s.sim.passengers(land_craft).is_empty()
            && !s.sim.units().iter().any(|u| u.disembarking())
        {
            break;
        }
        s.step(&[]);
    }
    assert!(s.sim.passengers(land_craft).is_empty());
    assert!(s.sim.units().iter().any(|u| u.id == tank));
    assert!(s.sim.units().iter().any(|u| u.id == soldier));

    // Move a craft across open water -> spawns WAKE1 and plays MoveSound + VoiceMove.
    let water_craft = s.sim.next_id_peek();
    let (wx, wy) = cell_pt(water_cell);
    s.step(&[
        Command::Spawn {
            kind: craft_kind,
            x: wx,
            y: wy,
            loco: Loco::Hover,
            speed: Fix::from_raw(6 * 256 / 10),
            hp: 300,
            armor: 1,
            weapon: None,
        },
        Command::AssignOwner {
            id: water_craft,
            owner: OWNER_PLAYER,
        },
    ]);
    let spawn_evs = s.sim.drain_events();
    audio.update(&s, &spawn_evs);
    let mut effects = EffectScene::default();
    effects.remember(&s);
    let (dest_x, dest_y) = cell_pt((water_cell.0 + 3, water_cell.1));
    let move_cmd = [Command::Move {
        id: water_craft,
        x: dest_x,
        y: dest_y,
    }];
    audio.commands(&s, &move_cmd);
    s.step(&move_cmd);
    let mut saw_wake = false;
    for _ in 0..80 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        effects.update(&s, &evs, &mut bank);
        if effects.active.iter().any(|e| e.name == "WAKE1") {
            saw_wake = true;
        }
        s.step(&[]);
        if unit(&s, water_craft).x.to_int_floor() >= i32::from(water_cell.0 + 3) {
            break;
        }
    }
    assert!(saw_wake, "moving {} over water must spawn WAKE1", case.id);
    assert!(
        !s.sim.can_unload(unit(&s, water_craft)),
        "{} must never unload on water",
        case.id
    );

    // Destroying the transport emits DieSound (GenVehicleDie).
    s.step(&[Command::Destroy { id: water_craft }]);
    let evs = s.sim.drain_events();
    audio.update(&s, &evs);

    // Crushing an enemy soldier on land: SAPC and YHVR crush and play TankCrush; LCRF does not.
    let enemy_soldier = s.sim.next_id_peek();
    let (ex, ey) = cell_pt((land_cell.0 + 2, land_cell.1));
    s.step(&[
        Command::Spawn {
            kind: sol_kind,
            x: ex,
            y: ey,
            loco: Loco::Foot,
            speed: Fix::from_raw(4 * 256 / 10),
            hp: 125,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy_soldier,
            owner: 1,
        },
        Command::Move {
            id: land_craft,
            x: ex,
            y: ey,
        },
    ]);
    for _ in 0..80 {
        let evs = s.sim.drain_events();
        audio.update(&s, &evs);
        if !s.sim.units().iter().any(|u| u.id == enemy_soldier) {
            break;
        }
        s.step(&[]);
    }
    let crushed = !s.sim.units().iter().any(|u| u.id == enemy_soldier);
    assert_eq!(crushed, case.crushes, "{} crush behaviour", case.id);

    audio.finish().unwrap();

    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for expected in [
        case.select_voice,
        case.move_voice,
        "LandingCraftMoveStart",
        "EnterTransport",
        "ExitTransport",
        "GenVehicleDie",
    ] {
        assert!(
            cues.contains(&format!("\t{expected}\t")),
            "{} missing cue {expected}\n{cues}",
            case.id
        );
    }
    if case.crushes {
        assert!(
            cues.contains("\tInfantrySquish\t"),
            "{} missing InfantrySquish cue\n{cues}",
            case.id
        );
    }

    // Both shipyard and Service Depot repair damaged amphibious hover transports.
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == case.yard && b.owner == OWNER_PLAYER)
        .unwrap()
        .clone();
    s.step(&[Command::SetMapUnitHealth {
        id: land_craft,
        health: 128,
    }]);
    assert!(
        s.sim.can_enter_support(unit(&s, land_craft), &yard),
        "{} must repair at {}",
        case.id,
        case.yard
    );
    if s.kinds.iter().any(|k| k == case.depot) {
        own(&mut s, case.depot);
        let depot = s
            .sim
            .buildings()
            .iter()
            .find(|b| s.kinds[usize::from(b.kind)] == case.depot && b.owner == OWNER_PLAYER)
            .unwrap()
            .clone();
        assert!(
            s.sim.can_enter_support(unit(&s, land_craft), &depot),
            "{} must also repair at {}",
            case.id,
            case.depot
        );
    }
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    assert_eq!(
        rules_ini
            .section(case.id)
            .and_then(|s| s.get_bool("Crusher")),
        Some(case.crushes),
        "{} Crusher rule",
        case.id
    );
}

#[test]
fn retail_allied_landing_craft_carries_vehicles_and_soldiers_across_water() {
    check_hover_transport(HoverTransportCase {
        country: Country::America,
        yard: "GAYARD",
        id: "LCRF",
        depot: "GADEPT",
        vehicle: "MTNK",
        soldier: "E1",
        select_voice: "HoverAlliedSelect",
        move_voice: "HoverAlliedMove",
        crushes: false,
    });
}

#[test]
fn retail_soviet_armored_transport_carries_vehicles_and_soldiers_across_water() {
    check_hover_transport(HoverTransportCase {
        country: Country::Russia,
        yard: "NAYARD",
        id: "SAPC",
        depot: "NADEPT",
        vehicle: "HTNK",
        soldier: "E2",
        select_voice: "HoverSovietSelect",
        move_voice: "HoverSovietMove",
        crushes: true,
    });
}

#[test]
fn retail_yuri_hover_transport_carries_vehicles_and_soldiers_across_water() {
    check_hover_transport(HoverTransportCase {
        country: Country::Yuri,
        yard: "YAYARD",
        id: "YHVR",
        depot: "GADEPT",
        vehicle: "LTNK",
        soldier: "INIT",
        select_voice: "HoverYuriSelect",
        move_voice: "HoverYuriMove",
        crushes: true,
    });
}

#[test]
fn retail_water_map_ai_runs_cleanly_with_hover_transports_in_roster() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut cfg = MatchConfig::default();
    cfg.players[0].country = Country::America;
    cfg.players[1].country = Country::Russia;
    let mut s = session::load_with_config(root, WATER_MAP, 42, Default::default(), cfg).unwrap();
    assert!(s.sim.uses_vehicle_transports());
    for tick in 0..300 {
        s.step(&[]);
        if tick == 150 {
            s = save_and_reload(root, WATER_MAP, &s);
        }
    }
    let _ = save_and_reload(root, WATER_MAP, &s);
}
