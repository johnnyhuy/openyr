//! Spy Satellite, Gap Generator and Psychic Sensor tests (#1848).
use super::*;
use yr_sim::{CellKnowledge, Fix};

#[test]
fn psychic_sensor_draws_enemy_colored_dashed_line_across_shroud_and_drops_on_low_power() {
    let mut app = new_app(String::new(), String::new(), 1);
    let mut session = super::super::session();
    session.kinds = vec!["PLANT".into(), "SENSOR".into(), "TANK".into()];
    session.owner_colors[usize::from(OWNER_ENEMY)] = [220, 40, 60];
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[BuildingTypes]\n0=PLANT\n1=SENSOR\n\
             [PLANT]\nSight=2\n\
             [SENSOR]\nPsychicDetectionRadius=6\nPowered=true\nSight=2\n\
             [VehicleTypes]\n0=TANK\n[TANK]\nSight=2\n",
        ),
        &Default::default(),
    );
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 24, 24));
    session.sim.enable_exploration_with_geometry(
        vec![2, 2, 2],
        yr_sim::exploration::SightGeometry::BuildingOrigin,
    );
    session.sim.configure_vision(&session.kinds, &rules);
    session.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 12,
            y: 12,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 50,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 14,
            y: 12,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: -50,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
    ]);
    let enemy = session.sim.next_id_peek();
    session.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(3) + Fix::from_raw(128),
            y: Fix::from_int(12) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_raw(16),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy,
            owner: OWNER_ENEMY,
        },
        Command::Move {
            id: enemy,
            x: Fix::from_int(14) + Fix::from_raw(128),
            y: Fix::from_int(12) + Fix::from_raw(128),
        },
    ]);
    assert_eq!(
        session.sim.cell_knowledge(OWNER_PLAYER, 3, 12),
        Some(CellKnowledge::Unexplored),
        "enemy starts under shroud"
    );
    assert_eq!(session.sim.psychic_orders(OWNER_PLAYER).count(), 1);

    let map = yr_render::RenderedMap {
        width: 1600,
        height: 1200,
        rgba: Vec::new(),
        terrain_coverage: None,
        lighting: None,
        summary: "Synthetic psychic sensor canvas".into(),
        origin_x: -600,
        origin_y: -200,
        scale: 1,
    };
    let (px, py) = yr_app::interaction::ground_point(&map, session.sim.terrain(), (9.0, 12.0));
    app.map = Some(map);
    app.session = Some(session);
    app.view.zoom = 1.0;
    app.view.cam_x = px - 240.0;
    app.view.cam_y = py - 200.0;

    let size = (640u32, 400u32);
    let mut powered_frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    app.draw_psychic_orders(&mut powered_frame, size, 3);
    let enemy_pixels = powered_frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| **px == [220, 40, 60, 255])
        .count();
    assert!(
        enemy_pixels > 20,
        "powered psychic sensor draws enemy-house dashed line pixels (got {enemy_pixels})"
    );

    // Cut all player power -> sensor stops drawing dashed lines.
    let cut: Vec<Command> = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    app.session.as_mut().unwrap().step(&cut);
    assert!(app.session.as_ref().unwrap().sim.low_power());
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .psychic_orders(OWNER_PLAYER)
            .count(),
        0
    );
    let mut unpowered_frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    app.draw_psychic_orders(&mut unpowered_frame, size, 3);
    assert_eq!(
        unpowered_frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| **px == [220, 40, 60, 255])
            .count(),
        0,
        "unpowered psychic sensor draws no lines"
    );
}

#[test]
fn retail_spy_satellite_reveals_map_plays_uplink_sounds_and_survives_low_power() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &Default::default());
    // Confirm the two civilian technology skyscrapers also carry SpySat=yes.
    for id in ["GASPYSAT", "CACHIG05", "CANEWY05"] {
        assert_eq!(
            rules.techno(id).and_then(|t| t.spy_sat),
            Some(true),
            "{id} should set SpySat=yes in retail rules"
        );
    }
    let on_sound = rules_ini
        .value("AudioVisual", "SpySatActivationSound")
        .unwrap()
        .to_string();
    let off_sound = rules_ini
        .value("AudioVisual", "SpySatDeactivationSound")
        .unwrap()
        .to_string();
    assert!(!on_sound.is_empty() && !off_sound.is_empty());

    let mut s = start(root, Country::America);
    assert!(s.sim.has_vision());
    assert!(!s.sim.satellite_online(OWNER_PLAYER));

    // Find a distant present cell that is currently Unexplored.
    let grid = s.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    let far = (oy..oy + grid.height() as i32)
        .flat_map(|y| (ox..ox + grid.width() as i32).map(move |x| (x as u16, y as u16)))
        .find(|&(x, y)| s.sim.cell_knowledge(OWNER_PLAYER, x, y) == Some(CellKnowledge::Unexplored))
        .expect("map starts with unexplored ground");

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, MAP, &s, out).unwrap();

    // Place GASPYSAT for the player -> reveals whole map and plays SpySatActivationSound.
    let sat_kind = s.kinds.iter().position(|k| k == "GASPYSAT").unwrap() as u16;
    let sat_id = s.sim.next_id_peek();
    let spot = (oy..oy + grid.height() as i32)
        .flat_map(|y| (ox..ox + grid.width() as i32).map(move |x| (x as u16, y as u16)))
        .find(|&(x, y)| grid.supports_foundation(x, y, 2, 2))
        .unwrap();
    s.step(&[Command::PlaceBuilding {
        kind: sat_kind,
        x: spot.0,
        y: spot.1,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: -100,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(s.sim.satellite_online(OWNER_PLAYER));
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, far.0, far.1),
        Some(CellKnowledge::Visible)
    );
    resume(root, Country::America, &mut s);

    // Cut all player power plants -> low power keeps SpySat map visibility online.
    let power_plants: Vec<Command> = s
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    s.step(&power_plants);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(s.sim.low_power());
    assert!(s.sim.satellite_online(OWNER_PLAYER));
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, far.0, far.1),
        Some(CellKnowledge::Visible)
    );

    // Destroy the satellite -> resets map shroud and plays SpySatDeactivationSound.
    s.step(&[Command::Destroy { id: sat_id }]);
    let events = s.sim.drain_events();
    audio.update(&s, &events);
    assert!(!s.sim.satellite_online(OWNER_PLAYER));
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, far.0, far.1),
        Some(CellKnowledge::Unexplored)
    );

    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        cues.matches(&format!("\t{on_sound}\t")).count(),
        1,
        "expected {on_sound} once\n{cues}"
    );
    assert_eq!(
        cues.matches(&format!("\t{off_sound}\t")).count(),
        1,
        "expected {off_sound} once\n{cues}"
    );
}

#[test]
fn retail_gap_generator_shrouds_satellite_and_radar_until_scouted_or_unpowered() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::America);
    let sat_kind = s.kinds.iter().position(|k| k == "GASPYSAT").unwrap() as u16;
    let gap_kind = s.kinds.iter().position(|k| k == "GAGAP").unwrap() as u16;
    let plant_kind = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    let grid = s.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    let find_spot = |grid: &yr_sim::TerrainGrid, w, h, skip: Option<(u16, u16)>| {
        (oy..oy + grid.height() as i32)
            .flat_map(|y| (ox..ox + grid.width() as i32).map(move |x| (x as u16, y as u16)))
            .find(|&(x, y)| {
                grid.supports_foundation(x, y, w, h)
                    && skip.is_none_or(|(sx, sy)| sx.abs_diff(x) + sy.abs_diff(y) > 25)
            })
            .unwrap()
    };
    let sat_spot = find_spot(grid, 2, 2, None);
    let gap_spot = find_spot(grid, 1, 1, Some(sat_spot));
    let enemy_plant_spot = find_spot(grid, 2, 2, Some(gap_spot));
    let gap_id = s.sim.next_id_peek() + 1;
    let enemy_plant_id = s.sim.next_id_peek() + 2;
    s.step(&[
        Command::PlaceBuilding {
            kind: sat_kind,
            x: sat_spot.0,
            y: sat_spot.1,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: gap_kind,
            x: gap_spot.0,
            y: gap_spot.1,
            w: 1,
            h: 1,
            hp: 600,
            armor: 0,
            power: -100,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: plant_kind,
            x: enemy_plant_spot.0,
            y: enemy_plant_spot.1,
            w: 2,
            h: 2,
            hp: 750,
            armor: 0,
            power: 500,
            owner: OWNER_ENEMY,
            role: Role::Combat,
        },
    ]);
    assert!(s.sim.satellite_online(OWNER_PLAYER));
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, gap_spot.0, gap_spot.1),
        Some(CellKnowledge::Unexplored),
        "powered enemy GAGAP overrides GASPYSAT"
    );
    assert!(!s
        .sight()
        .building(s.sim.buildings().iter().find(|b| b.id == gap_id).unwrap()));

    // Spawn a player scout beside the gap -> local sight reveals the gap.
    let scout_id = s.sim.next_id_peek();
    let gi_kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let near = (-2..=2i32)
        .flat_map(|dy| (-2..=2i32).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dx != 0 || dy != 0)
        .map(|(dx, dy)| {
            (
                (i32::from(gap_spot.0) + dx) as u16,
                (i32::from(gap_spot.1) + dy) as u16,
            )
        })
        .find(|&(x, y)| s.sim.terrain().unwrap().passable(Loco::Foot, x, y))
        .unwrap();
    s.step(&[
        Command::Spawn {
            kind: gi_kind,
            x: Fix::from_int(i32::from(near.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(near.1)) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 125,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: scout_id,
            owner: OWNER_PLAYER,
        },
    ]);
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, gap_spot.0, gap_spot.1),
        Some(CellKnowledge::Visible)
    );
    resume(root, Country::America, &mut s);

    // Destroy the scout -> GAGAP re-shrouds immediately.
    s.step(&[Command::Destroy { id: scout_id }]);
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, gap_spot.0, gap_spot.1),
        Some(CellKnowledge::Unexplored)
    );

    // Cut enemy power -> GAGAP drops and GASPYSAT reveals the cell again.
    let mut cut: Vec<Command> = s
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_ENEMY && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    if !cut
        .iter()
        .any(|c| matches!(c, Command::Destroy { id } if *id == enemy_plant_id))
    {
        cut.push(Command::Destroy { id: enemy_plant_id });
    }
    s.step(&cut);
    assert_eq!(
        s.sim.cell_knowledge(OWNER_PLAYER, gap_spot.0, gap_spot.1),
        Some(CellKnowledge::Visible)
    );
}

#[test]
fn retail_psychic_sensor_detects_enemy_order_within_radius_and_stops_on_low_power() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = start(root, Country::Yuri);
    let sensor_kind = s.kinds.iter().position(|k| k == "NAPSIS").unwrap() as u16;
    let tank_kind = s.kinds.iter().position(|k| k == "LTNK").unwrap() as u16;
    let (ox, oy, gw, gh) = {
        let grid = s.sim.terrain().unwrap();
        let (ox, oy) = grid.origin();
        (ox, oy, grid.width() as i32, grid.height() as i32)
    };
    let sensor_spot = (oy..oy + gh)
        .flat_map(|y| (ox..ox + gw).map(move |x| (x as u16, y as u16)))
        .find(|&(x, y)| s.sim.terrain().unwrap().supports_foundation(x, y, 2, 2))
        .unwrap();
    let sensor_id = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind: sensor_kind,
        x: sensor_spot.0,
        y: sensor_spot.1,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: -50,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    // Ensure player has positive power.
    let plant_kind = s.kinds.iter().position(|k| k == "YAPOWR").unwrap() as u16;
    let plant_spot = (oy..oy + gh)
        .flat_map(|y| (ox..ox + gw).map(move |x| (x as u16, y as u16)))
        .find(|&(x, y)| s.sim.terrain().unwrap().supports_foundation(x, y, 2, 2))
        .unwrap();
    s.step(&[Command::PlaceBuilding {
        kind: plant_kind,
        x: plant_spot.0,
        y: plant_spot.1,
        w: 2,
        h: 2,
        hp: 750,
        armor: 0,
        power: 500,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    let enemy_spot = (oy..oy + gh)
        .flat_map(|y| (ox..ox + gw).map(move |x| (x as u16, y as u16)))
        .find(|&(x, y)| {
            s.sim.terrain().unwrap().passable(Loco::Track, x, y)
                && s.sim.cell_knowledge(OWNER_PLAYER, x, y) == Some(CellKnowledge::Unexplored)
        })
        .unwrap();
    let enemy_id = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: tank_kind,
            x: Fix::from_int(i32::from(enemy_spot.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(enemy_spot.1)) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_raw(32),
            hp: 300,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: enemy_id,
            owner: OWNER_ENEMY,
        },
        Command::Attack {
            id: enemy_id,
            target: sensor_id,
        },
    ]);
    let orders: Vec<u32> = s
        .sim
        .psychic_orders(OWNER_PLAYER)
        .map(|(u, _)| u.id)
        .collect();
    assert_eq!(orders, vec![enemy_id], "NAPSIS detects rival attack order");
    resume(root, Country::Yuri, &mut s);

    // Cut player power -> NAPSIS stops detecting orders.
    let cut: Vec<Command> = s
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    s.step(&cut);
    assert!(s.sim.low_power());
    assert_eq!(s.sim.psychic_orders(OWNER_PLAYER).count(), 0);
}

#[test]
fn selected_building_ranges_project_the_rules_and_leave_picking_unchanged() {
    const SIZE: (u32, u32) = (640, 432);
    const INK: [u8; 4] = [80, 255, 144, 255];
    let now = Instant::now();
    let rules = "[GAPOWR]\nGapGenerator=yes\nGapRadiusInCells=4\nHasRadialIndicator=yes\n\
        [GAWEAP]\nPsychicDetectionRadius=4\nHasRadialIndicator=yes\nConcentricRadialIndicator=yes\n\
        [GAPILE]\nHasRadialIndicator=yes\nPrimary=RangeGun\n[RangeGun]\nRange=2.5\n\
        [GAREFN]\nHasRadialIndicator=yes\nPsychicDetectionRadius=128\n";
    for (kind, name, radius) in [
        ("GAPOWR", "gap", 4.0),
        ("GAWEAP", "sensor", 4.0),
        ("GAPILE", "weapon", 2.5),
        ("GAREFN", "invalid", 0.0),
    ] {
        let (mut app, _, _) = super::super::scene(SIZE);
        super::super::boarding::prepare_scene(&mut app);
        let mut session = super::super::session_with_rules("", rules);
        let kind = session.kinds.iter().position(|id| id == kind).unwrap() as u16;
        let id = session.sim.next_id_peek();
        session.step(&[Command::PlaceBuilding {
            kind,
            x: 16,
            y: 16,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        }]);
        assert!(session.sim.buildings().iter().any(|b| b.id == id));
        let map = app.map.as_ref().unwrap();
        let (x, y) = map.cell_to_px(16.5, 16.5);
        app.install_session(session);
        app.selected.clear();
        app.view.zoom = 1.0;
        app.view.cam_x = x - 240.0;
        app.view.cam_y = y - 216.0;
        app.pointer.inside = false;
        let draw = |app: &App| {
            let mut rgba = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
            app.compose_at(&mut rgba, SIZE.0, SIZE.1, now);
            rgba
        };
        let unselected = draw(&app);
        let picks = app.object_hits.borrow().ids().to_vec();
        let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        app.selected.insert(id);
        let selected = draw(&app);
        if let Some(dir) = std::env::var_os("OPENYR_RADIAL_INDICATOR_PROOF") {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &selected);
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("{name}.png")),
                png,
            )
            .unwrap();
        }
        let pixel = |image: &[u8], x: usize, y: usize| {
            let i = (y * SIZE.0 as usize + x) * 4;
            image[i..i + 4] == INK
        };
        let edge = (240.0 + radius * 30.0 * std::f32::consts::SQRT_2).round() as usize;
        assert_eq!(
            pixel(&selected, edge, 216),
            radius > 0.0,
            "{name} tick {} at x={edge}",
            app.session.as_ref().unwrap().sim.tick()
        );
        assert!(!pixel(&unselected, edge, 216));
        if name == "sensor" {
            assert!(pixel(&selected, 240, 258), "inner circle");
            assert!(!pixel(&selected, 290, 216), "no sweep hand");
        }
        if name == "gap" {
            assert!(!pixel(&selected, 240, 258), "no inner circle");
            assert!(pixel(&selected, 290, 216), "sweep hand");
        }
        for y in 0..SIZE.1 as usize {
            for x in (SIZE.0 - SIDEBAR_W) as usize..SIZE.0 as usize {
                assert!(!pixel(&selected, x, y), "indicator crossed the sidebar");
            }
        }
        assert_eq!(app.object_hits.borrow().ids(), picks);
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            bytes
        );
        app.selected.clear();
        assert_eq!(draw(&app), unselected);
    }
}
