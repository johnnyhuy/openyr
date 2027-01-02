use super::*;
use crate::sidebar::{self, Category};
use std::path::PathBuf;
use yr_formats::{mix_id, MixArchive, Palette, ShpFile};
use yr_sim::{Command, Role, OWNER_ENEMY};

#[test]
fn clock_uses_sim_ticks_reverses_without_jumps_and_freezes_on_redraw() {
    let mut clock = Clock::default();
    clock.reset(1, false);
    clock.observe(2, true);
    assert_eq!(clock.frame, 0);
    for t in 3..=32 {
        clock.observe(t, true);
    }
    assert_eq!(clock.frame, 15);
    for _ in 0..10 {
        clock.observe(32, true);
    }
    assert_eq!(clock.frame, 15);
    clock.observe(33, false);
    assert_eq!(clock.frame, 15);
    clock.observe(43, false);
    assert_eq!(clock.frame, 10);
    clock.observe(44, true);
    clock.observe(88, true);
    assert!(clock.ready());
    clock.observe(89, false);
    assert!(!clock.ready(), "power loss immediately blocks input");
    clock.observe(u64::MAX, false);
    assert_eq!(clock.frame, 0);
    clock.observe(1, true);
    assert!(clock.ready(), "rewinding uses the reset policy");
}

#[test]
fn letterboxing_targets_only_painted_cells() {
    let radar = Radar {
        terrain: Terrain {
            width: 2,
            height: 1,
            offset: (0, 0),
            map_width: 2,
            colors: vec![[40, 50, 60]; 2],
            cells: vec![Some((4, 5)), None],
        },
        clock: Clock {
            frame: 32,
            enabled: true,
            tick: Some(1),
            remainder: 0,
        },
        ..Radar::default()
    };
    let rect = radar.terrain.fit(1280).unwrap();
    assert_eq!((rect.w, rect.h), (140, 70));
    assert_eq!(
        radar.target(1280, (f64::from(rect.x), f64::from(rect.y))),
        Some((4.5, 5.5))
    );
    assert_eq!(
        radar.target(1280, (f64::from(rect.x + 70), f64::from(rect.y))),
        None
    );
    for pos in [
        (rect.x - 1, rect.y),
        (rect.x, rect.y - 1),
        (rect.x + rect.w, rect.y),
        (rect.x, rect.y + rect.h),
    ] {
        assert_eq!(
            radar.target(1280, (f64::from(pos.0), f64::from(pos.1))),
            None
        );
    }
}

fn scout_radar(cell: [u8; 3]) -> Radar {
    let mut terrain = Terrain {
        width: 31,
        height: 16,
        offset: (0, -9),
        map_width: 16,
        colors: vec![[0; 3]; 31 * 16],
        cells: vec![None; 31 * 16],
    };
    for y in 0..16 {
        for x in 0..16 {
            let (rx, ry) = terrain.project((f32::from(x), f32::from(y)));
            let index = terrain.index(rx as i32, ry.floor() as i32).unwrap();
            terrain.cells[index] = Some((x, y));
            terrain.colors[index] = cell;
        }
    }
    Radar {
        terrain,
        providers: ["E1".into()].into(),
        colors: [[72, 160, 250], [220, 50, 60], [170; 3], [170; 3]],
        ..Radar::default()
    }
}

#[test]
fn garrison_radar_returns_to_neutral_after_exit_and_keeps_shroud() {
    use crate::session::save_tests::fresh;
    use yr_sim::{terrain::Loco, Fix, GarrisonType, TerrainGrid, OWNER_NEUTRAL};
    let mut s = fresh("Scout", 100, None);
    s.kinds.push("HOUSE".into());
    s.radar = scout_radar([80, 144, 96]);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    let building = |kind, x, y, owner| Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 100,
        owner,
        role: Role::Combat,
    };
    s.sim.step(&[
        building(0, 1, 1, OWNER_PLAYER),
        building(1, 8, 6, OWNER_NEUTRAL),
    ]);
    s.radar.reset(&s.sim, &s.kinds);
    let pixel = |s: &Session| {
        let mut frame = vec![0; WIDTH as usize * 200 * 4];
        sidebar::draw(&mut frame, WIDTH, 200, s, Category::Structures, None);
        let (x, y) = s
            .radar
            .point(s.radar.terrain.fit(WIDTH).unwrap(), (8.5, 6.5));
        let at = (y as usize * WIDTH as usize + x as usize) * 4;
        frame[at..at + 4].to_vec()
    };
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_NEUTRAL));
    s.sim.enable_exploration(vec![2, 0]);
    assert_eq!(pixel(&s), [0, 0, 0, 255]);
    let id = s.sim.next_id_peek();
    s.sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(7),
            y: Fix::from_int(6),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_NEUTRAL));
    let empty = s.sim.clone();
    s.sim
        .configure_garrisons(vec![GarrisonType::Infantry, GarrisonType::Bunker(1)]);
    s.sim.step(&[Command::EnterBuilding { id, building: 2 }]);
    assert_eq!(s.sim.occupants(2).len(), 1);
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_NEUTRAL));
    s.sim = empty;
    s.sim
        .configure_garrisons(vec![GarrisonType::Infantry, GarrisonType::Building(1)]);
    s.sim.step(&[Command::EnterBuilding { id, building: 2 }]);
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_PLAYER));
    assert_eq!(s.sim.buildings()[1].owner, OWNER_NEUTRAL);
    s.sim.step(&[Command::Evacuate { building: 2 }]);
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_NEUTRAL));
    s.explored_terrain_fog = true;
    s.sim.step(&[Command::AssignOwner {
        id,
        owner: yr_sim::OWNER_ENEMY,
    }]);
    let fog = pixel(&s);
    s.sim.step(&[Command::EnterBuilding { id, building: 2 }]);
    assert_eq!(s.sim.occupants(2).len(), 1);
    assert_eq!(pixel(&s), fog);
    s.sim = yr_sim::Sim::from_save_bytes(&s.sim.save_bytes().unwrap()).unwrap();
    assert_eq!(pixel(&s), fog);
    s.sim.step(&[building(0, 8, 7, OWNER_PLAYER)]);
    assert_eq!(pixel(&s), s.radar.object_color(yr_sim::OWNER_ENEMY));
}

#[test]
fn powered_radar_uses_player_sight_through_scouting_power_and_restore() {
    use crate::{session::save_tests::fresh, snapshot};
    use yr_sim::{
        terrain::{Loco, Overlay},
        Fix, TerrainGrid,
    };

    const CELL: [u8; 3] = [80, 144, 96];
    const GROUND: [u8; 4] = [80, 144, 96, 255];
    const DIM: [u8; 4] = [40, 72, 48, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const ENEMY: [u8; 4] = [220, 50, 60, 255];

    let mut session = fresh("Scout", 100, None);
    session.radar = scout_radar(CELL);
    let mut grid = TerrainGrid::new(0, 0, 16, 16);
    grid.set_resource(7, 6, Overlay::Ore, 10);
    session.sim.set_terrain(grid);
    let building = |x, y, w, power, owner| Command::PlaceBuilding {
        kind: 0,
        x,
        y,
        w,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    };
    let unit = |x, y| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    };
    let plant = building(0, 1, 1, 100, OWNER_PLAYER);
    const SCOUT: u32 = 4;
    session.step(&[
        plant,
        building(2, 1, 1, -25, OWNER_PLAYER),
        building(8, 6, 2, 0, OWNER_ENEMY),
        unit(2, 6),
        Command::AssignOwner {
            id: SCOUT,
            owner: OWNER_PLAYER,
        },
        unit(6, 7),
        Command::AssignOwner {
            id: 5,
            owner: OWNER_ENEMY,
        },
    ]);
    session.radar.reset(&session.sim, &session.kinds);

    let frame = |session: &Session, name| {
        let mut frame = vec![0; WIDTH as usize * 200 * 4];
        sidebar::draw(&mut frame, WIDTH, 200, session, Category::Structures, None);
        if let Some(dir) = std::env::var_os("OPENYR_RADAR_EXPLORATION_PROOF") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                PathBuf::from(dir).join(format!("{name}.png")),
                yr_render::png::encode_rgba(WIDTH, 200, &frame),
            )
            .unwrap();
        }
        println!(
            "Radar {name}, tick {}, power {:?}",
            session.sim.tick(),
            session.sim.power()
        );
        frame
    };
    let pixel = |session: &Session, frame: &[u8], x, y| -> [u8; 4] {
        let rect = session.radar.terrain.fit(WIDTH).unwrap();
        let (x, y) = session
            .radar
            .point(rect, (f32::from(x) + 0.5, f32::from(y) + 0.5));
        let at = (y as usize * WIDTH as usize + x as usize) * 4;
        frame[at..at + 4].try_into().unwrap()
    };
    let full = frame(&session, "untracked");
    assert_eq!(pixel(&session, &full, 6u16, 7u16), ENEMY);
    session.sim.enable_exploration(vec![2]);
    let before = frame(&session, "before-scouting");
    assert_eq!(pixel(&session, &before, 3, 6), GROUND);
    assert_eq!(pixel(&session, &before, 6, 7), BLACK);
    assert_eq!(pixel(&session, &before, 7, 6), BLACK);
    assert_eq!(pixel(&session, &before, 8, 6), BLACK);
    assert_eq!(
        session.sim.cell_knowledge(OWNER_ENEMY, 6, 7),
        Some(CellKnowledge::Visible)
    );

    session.step(&[Command::Move {
        id: SCOUT,
        x: Fix::from_int(6),
        y: Fix::from_int(6),
    }]);
    for _ in 0..12 {
        session.step(&[]);
    }
    let scouting = frame(&session, "scouting");
    assert_eq!(pixel(&session, &scouting, 3, 6), DIM);
    assert_eq!(pixel(&session, &scouting, 6, 7), ENEMY);
    assert_eq!(pixel(&session, &scouting, 7, 6), [220, 200, 32, 255]);
    assert_eq!(pixel(&session, &scouting, 8, 6), ENEMY);
    assert_eq!(
        pixel(&session, &scouting, 9, 6),
        BLACK,
        "only one footprint cell is visible"
    );

    session.step(&[Command::Destroy { id: 1 }]);
    assert!(!session.radar.ready());
    session.step(&[Command::Move {
        id: SCOUT,
        x: Fix::from_int(6),
        y: Fix::from_int(12),
    }]);
    for _ in 0..64 {
        session.step(&[]);
    }
    let powered_off = frame(&session, "power-off");
    assert_ne!(pixel(&session, &powered_off, 6, 7), ENEMY);
    assert_eq!(
        session.sim.cell_knowledge(OWNER_PLAYER, 6, 7),
        Some(CellKnowledge::Explored)
    );
    assert_eq!(
        session.sim.cell_knowledge(OWNER_PLAYER, 6, 13),
        Some(CellKnowledge::Visible)
    );
    let saved = snapshot::encode(&session).unwrap();
    snapshot::restore(&mut session, &saved).unwrap();
    assert!(!session.radar.ready());
    assert_eq!(snapshot::encode(&session).unwrap(), saved);

    session.step(&[plant]);
    for _ in 0..64 {
        session.step(&[]);
    }
    assert!(session.radar.ready());
    let recovered = frame(&session, "power-restored");
    for (x, y) in [(3, 6), (6, 7), (7, 6), (8, 6)] {
        assert_eq!(pixel(&session, &recovered, x, y), DIM);
    }
    assert_eq!(pixel(&session, &recovered, 9, 6), BLACK);
    assert_eq!(pixel(&session, &recovered, 6, 13), GROUND);
    assert_eq!(
        session.sim.cell_knowledge(OWNER_ENEMY, 6, 7),
        Some(CellKnowledge::Visible)
    );
    let saved = snapshot::encode(&session).unwrap();
    session.explored_terrain_fog = false;
    // Restore rebuilds the radar colours from the session palette.
    let restored_enemy = session.radar.object_color(OWNER_ENEMY);
    assert_ne!(restored_enemy, GROUND);
    let without_fog = frame(&session, "power-restored-fog-off");
    for (x, y) in [(3, 6), (6, 13)] {
        assert_eq!(pixel(&session, &without_fog, x, y), GROUND);
    }
    assert_eq!(pixel(&session, &without_fog, 6, 7), restored_enemy);
    assert_eq!(pixel(&session, &without_fog, 7, 6), [220, 200, 32, 255]);
    assert_eq!(pixel(&session, &without_fog, 8, 6), restored_enemy);
    assert_eq!(pixel(&session, &without_fog, 9, 6), BLACK);
    assert_eq!(snapshot::encode(&session).unwrap(), saved);
    println!("Radar shows live contacts on explored cells only when fog is off.");
}

fn capture(session: &Session, name: &str) {
    if let Some(dir) = std::env::var_os("OPENYR_RADAR_DUMP") {
        std::fs::create_dir_all(&dir).unwrap();
        let mut frame = vec![0; 1280 * 800 * 4];
        sidebar::draw(&mut frame, 1280, 800, session, Category::Structures, None);
        session
            .radar
            .draw_viewport(&mut frame, 1280, 800, [(79.0, 75.0), (94.0, 80.0)]);
        std::fs::write(
            PathBuf::from(&dir).join(format!("{name}.png")),
            yr_render::png::encode_rgba(1280, 800, &frame),
        )
        .unwrap();
    }
}

fn save(session: &Session, name: &str) {
    if let Some(dir) = std::env::var_os("OPENYR_RADAR_DUMP") {
        std::fs::create_dir_all(&dir).unwrap();
        let path = PathBuf::from(dir).join(format!("{name}.oyrsave"));
        crate::snapshot::save(session, &path).unwrap();
        println!(
            "{name}: tick {}, hash {:016x}, power {:?}",
            session.sim.tick(),
            session.sim.state_hash(),
            session.sim.power()
        );
    }
}

#[test]
fn retail_radar_frames_rules_power_live_map_and_save_roundtrip() {
    let Some(dir) = sidebar::retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = AssetFs::open(&dir).unwrap();
    let rules_ini = IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    let art_ini = IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap()));
    let rules = Rules::load(&rules_ini, &art_ini);
    for id in [
        "AMRADR", "GAAIRC", "NARADR", "NAPSIS", "GASPYSAT", "CACHIG05", "CANEWY05",
    ] {
        assert_eq!(rules.techno(id).unwrap().radar, Some(true), "{id}");
    }
    assert_ne!(rules.techno("GAPOWR").unwrap().radar, Some(true));
    let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    session.sim.set_ai(None);
    let raw_map = MapFile::parse(&String::from_utf8_lossy(fs.read("EB1.MMX").unwrap())).unwrap();
    let mut bad_map = raw_map.clone();
    bad_map.local_size.2 = i32::MAX;
    assert!(Terrain::load(&fs, &bad_map, &|| false).is_err());
    assert_eq!(
        (session.radar.terrain.width, session.radar.terrain.height),
        (112, 52)
    );
    assert!(session.radar.terrain.cells.iter().flatten().count() > 5000);
    assert!(
        session
            .radar
            .terrain
            .colors
            .iter()
            .filter(|&&c| c != [0; 3])
            .count()
            > 5000
    );
    capture(&session, "off");
    save(&session, "off");
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "AMRADR")
        .unwrap();
    // Enemy ownership and enemy power cannot supply or disable player radar.
    let grid = session.sim.terrain().unwrap();
    let enemy_spot = (0..grid.height())
        .find_map(|ly| {
            (0..grid.width())
                .map(|lx| grid.cell_at_local(lx, ly))
                .find(|&cell| session.can_place(slot, cell))
        })
        .unwrap();
    session.step(&[Command::PlaceBuilding {
        kind: slot as u16,
        x: enemy_spot.0,
        y: enemy_spot.1,
        w: 3,
        h: 2,
        hp: 600,
        armor: 0,
        power: -5000,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    assert!(!session.radar.available(&session.sim, &session.kinds));
    session.step(&[session.produce(slot).unwrap()]);
    while session.ready_structure().is_none() {
        session.step(&[]);
        assert!(session.sim.tick() < 2000);
    }
    let yard = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
        .unwrap()
        .cell;
    let spot = (0..16)
        .find_map(|r| {
            (-r..=r).find_map(|dy| {
                (-r..=r).find_map(|dx| {
                    let x = u16::try_from(i32::from(yard.0) + dx).ok()?;
                    let y = u16::try_from(i32::from(yard.1) + dy).ok()?;
                    session.can_place(slot, (x, y)).then_some((x, y))
                })
            })
        })
        .unwrap();
    session.step(&[session.place(slot, spot).unwrap()]);
    assert!(session.radar.available(&session.sim, &session.kinds));
    assert!(!session.radar.ready());
    let provider = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && usize::from(b.kind) == slot)
        .unwrap()
        .id;
    for phase in 0..=32 {
        assert_eq!(session.radar.clock.frame, phase);
        capture(&session, &format!("opening-{phase:02}"));
        if phase < 32 {
            session.step(&[]);
            session.step(&[]);
        }
    }
    assert!(session.radar.ready());
    save(&session, "active");
    let before = crate::snapshot::encode(&session).unwrap();
    let hash = session.sim.state_hash();
    // All authored frame pixels, including transparent source pixels, are
    // checked separately from the generated minimap in the open state.
    let mix = MixArchive::parse(fs.read("SIDEC01.MIX").unwrap()).unwrap();
    let shp = ShpFile::parse(mix.get_by_id(mix_id("RADAR.SHP")).unwrap()).unwrap();
    let pal = Palette::parse(mix.get_by_id(mix_id("SIDEBAR.PAL")).unwrap()).unwrap();
    assert_eq!(shp.frames.len(), 33);
    for i in 0..33 {
        session.radar.clock.frame = i as u8;
        session.radar.clock.enabled = false;
        let mut frame = vec![0; 168 * 800 * 4];
        sidebar::draw(&mut frame, 168, 800, &session, Category::Structures, None);
        for (p, index) in shp.decode_frame_canvas(i).unwrap().into_iter().enumerate() {
            let at = ((48 + p / 168) * 168 + p % 168) * 4;
            let expected = if index == 0 {
                super::super::PANEL
            } else {
                pal.rgba(index)
            };
            assert_eq!(&frame[at..at + 4], &expected, "radar frame {i} pixel {p}");
        }
    }
    session.radar.reset(&session.sim, &session.kinds);
    assert_eq!(
        crate::snapshot::encode(&session).unwrap(),
        before,
        "presentation stays outside saves"
    );
    assert_eq!(session.sim.state_hash(), hash);
    let rect = session.radar.terrain.fit(1280).unwrap();
    let mut sampled = 0;
    for y in 0..rect.h {
        for x in 0..rect.w {
            let pos = (f64::from(rect.x + x) + 0.5, f64::from(rect.y + y) + 0.5);
            if let Some((cx, cy)) = session.radar.target(1280, pos) {
                assert!(
                    session
                        .sim
                        .terrain()
                        .unwrap()
                        .cell(cx.floor() as u16, cy.floor() as u16)
                        .is_some(),
                    "painted minimap targets must have simulation terrain"
                );
                let sx = x as usize * 112 / rect.w as usize;
                let sy = y as usize * 52 / rect.h as usize;
                assert_eq!(
                    session.radar.terrain.cells[sy * 112 + sx],
                    Some((cx.floor() as u16, cy.floor() as u16))
                );
                sampled += 1;
            }
        }
    }
    assert!(sampled > 8000);
    for &(x, y) in session.radar.terrain.cells.iter().flatten() {
        let point = session
            .radar
            .point(rect, (f32::from(x) + 0.5, f32::from(y) + 0.5));
        assert_eq!(
            session
                .radar
                .target(1280, (f64::from(point.0), f64::from(point.1))),
            Some((f32::from(x) + 0.5, f32::from(y) + 0.5)),
            "marker/click source cell {x},{y}"
        );
    }
    capture(&session, "active");
    let mut restored = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    crate::snapshot::restore(&mut restored, &before).unwrap();
    assert!(restored.radar.ready());
    assert_eq!(restored.sim.state_hash(), hash);
    let mut original_frame = vec![0; 1280 * 800 * 4];
    let mut restored_frame = original_frame.clone();
    sidebar::draw(
        &mut original_frame,
        1280,
        800,
        &session,
        Category::Structures,
        None,
    );
    sidebar::draw(
        &mut restored_frame,
        1280,
        800,
        &restored,
        Category::Structures,
        None,
    );
    assert_eq!(
        original_frame, restored_frame,
        "active radar is reconstructed on load"
    );
    // The viewport changes only pixels inside the active fitted image.
    let baseline = original_frame.clone();
    session
        .radar
        .draw_viewport(&mut original_frame, 1280, 800, [(79.0, 75.0), (94.0, 80.0)]);
    let changed: Vec<_> = original_frame
        .as_chunks::<4>()
        .0
        .iter()
        .zip(baseline.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| (i % 1280, i / 1280))
        .collect();
    assert!(changed.len() > 10);
    assert!(changed.iter().all(|&(x, y)| x >= rect.x as usize
        && x < (rect.x + rect.w) as usize
        && y >= rect.y as usize
        && y < (rect.y + rect.h) as usize));
    // A removed unit must disappear rather than remain baked into the map.
    let unit = restored
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .clone();
    let marker = restored.radar.point(
        rect,
        (unit.x.raw() as f32 / 256.0, unit.y.raw() as f32 / 256.0),
    );
    let at = (marker.1 as usize * 1280 + marker.0 as usize) * 4;
    assert_eq!(
        &restored_frame[at..at + 4],
        &restored.radar.object_color(OWNER_PLAYER)
    );
    restored.step(&[Command::Remove { id: unit.id }]);
    sidebar::draw(
        &mut restored_frame,
        1280,
        800,
        &restored,
        Category::Structures,
        None,
    );
    assert_ne!(
        &restored_frame[at..at + 4],
        &restored.radar.object_color(OWNER_PLAYER)
    );
    let plant = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .unwrap()
        .clone();
    let destroy: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && b.power > 0)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    session.step(&destroy);
    assert!(!session.radar.ready());
    assert!(session.radar.target(1280, (1200.0, 100.0)).is_none());
    for phase in (0..=32).rev() {
        assert_eq!(session.radar.clock.frame, phase);
        capture(&session, &format!("closing-{:02}", 32 - phase));
        if phase > 0 {
            session.step(&[]);
            session.step(&[]);
        }
    }
    save(&session, "low-power");
    session.step(&[Command::PlaceBuilding {
        kind: plant.kind,
        x: plant.cell.0,
        y: plant.cell.1,
        w: plant.size.0,
        h: plant.size.1,
        hp: plant.max_hp,
        armor: plant.armor,
        power: plant.power,
        owner: OWNER_PLAYER,
        role: plant.role,
    }]);
    for _ in 0..64 {
        session.step(&[]);
    }
    assert!(session.radar.ready());
    capture(&session, "recovered");
    save(&session, "recovered");
    session.step(&[Command::Destroy { id: provider }]);
    assert!(!session.radar.ready());
    for _ in 0..64 {
        session.step(&[]);
    }
    assert_eq!(session.radar.clock.frame, 0);
    capture(&session, "provider-lost");
    save(&session, "provider-lost");
}

#[test]
fn radar_uses_the_same_ground_edges_after_reloading_reordered_cells() {
    let diamond = |colour| {
        let mut file: Vec<_> = [1u32, 1, 8, 4, 20]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        file.extend([0; 52]);
        file[63..69].fill(colour);
        file.extend([1; 16]);
        file
    };
    let ini = "[General]\nSandTile=1\nClearToSandLat=2\n\
               [TileSet0000]\nFileName=Plain\nTilesInSet=1\n\
               [TileSet0001]\nFileName=Dune\nTilesInSet=1\n\
               [TileSet0002]\nFileName=Edge\nTilesInSet=16\n";
    let fs = AssetFs::from_files(vec![
        ("TEMPERATMD.INI".into(), ini.as_bytes().to_vec()),
        ("PLAIN01.TEM".into(), diamond(1)),
        ("DUNE01.TEM".into(), diamond(2)),
        ("EDGE16.TEM".into(), diamond(3)),
        ("EDGE16A.TEM".into(), diamond(4)),
    ]);
    let mut map = MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,16,16\nLocalSize=0,0,16,16\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    map.tiles = [(10, 11), (9, 11), (11, 11), (10, 10), (10, 12)]
        .map(|(x, y)| yr_formats::IsoTile {
            x,
            y,
            tile: (x == 10 && y == 11).then_some(1),
            subtile: 0,
            level: 0,
        })
        .to_vec();
    let first = Terrain::load(&fs, &map, &|| false).unwrap();
    let i = first
        .cells
        .iter()
        .position(|&pos| pos == Some((10, 11)))
        .unwrap();
    assert_eq!(first.colors[i], [4; 3]);
    map.tiles.reverse();
    let second = Terrain::load(&fs, &map, &|| false).unwrap();
    assert_eq!(second.colors, first.colors);
    assert_eq!(second.cells, first.cells);
}

#[test]
fn radar_load_cancels_during_ini_index_and_painting_and_retries_cleanly() {
    use std::cell::Cell;

    let mut tmp = Vec::new();
    for value in [1u32, 1, 8, 4, 20] {
        tmp.extend(value.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[63..69].copy_from_slice(&[60, 100, 140, 100, 140, 180]);
    tmp.extend([1; 16]);
    let mut alternate = tmp.clone();
    alternate[63..69].copy_from_slice(&[80, 20, 40, 120, 60, 80]);
    alternate[72..].fill(2);
    let ini = format!(
        "[TileSet0000]\nFileName=Clear\nTilesInSet=512\n{}",
        "; padding\n".repeat(61)
    );
    let fs = AssetFs::from_files(vec![
        ("TEMPERATMD.INI".into(), ini.into_bytes()),
        ("CLEAR01.TEM".into(), tmp),
        ("CLEAR01B.TEM".into(), alternate),
    ]);
    let mut map = MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,16,16\nLocalSize=0,0,16,16\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    map.tiles = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            })
        })
        .collect();
    let rules = Rules::default();
    let colors = [[127; 3]; 4];
    let open = |cancelled: &dyn Fn() -> bool| Radar::load(&fs, &map, &rules, colors, cancelled);
    let total = Cell::new(0);
    let expected = open(&|| {
        total.set(total.get() + 1);
        false
    })
    .unwrap();
    let terrain = &expected.terrain;
    let colours = [[80, 120, 160], [100, 40, 60]];
    for colour in colours {
        assert!(terrain.colors.contains(&colour));
    }
    for (cell, colour) in terrain.cells.iter().zip(&terrain.colors) {
        if let Some((x, y)) = cell {
            assert_eq!(*colour, colours[usize::from((x ^ y) & 1)]);
        }
    }

    for (stage, abort_at) in [
        ("INI", 2),
        ("index", 3),
        ("variants", 15),
        ("tile painting", total.get() - 1),
    ] {
        let checks = Cell::new(0);
        let cancelled = open(&|| {
            checks.set(checks.get() + 1);
            checks.get() == abort_at
        });
        assert_eq!(cancelled.err().as_deref(), Some("Loading cancelled"));
        assert_eq!(checks.get(), abort_at);
        let retry = open(&|| false).unwrap();
        assert_eq!(retry.terrain.colors, expected.terrain.colors);
        assert_eq!(retry.terrain.cells, expected.terrain.cells);
        println!("Cancelled radar {stage} at check {abort_at}. Retry reproduced identical terrain colours and cells.");
    }

    let absent = AssetFs::from_files(Vec::new());
    let fallback = Radar::load(&absent, &map, &rules, colors, &|| false).unwrap();
    assert!(fallback.terrain.cells.is_empty());
}

#[test]
fn tileset_budget_error_reaches_radar_terrain_loading() {
    let fs = AssetFs::from_files(vec![(
        "TEMPERATMD.INI".into(),
        b"[TileSet0000]\nFileName=Clear\nTilesInSet=4294967295\n".to_vec(),
    )]);
    let map = MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    let error = Terrain::load(&fs, &map, &|| false).err().unwrap();
    assert_eq!(
        error,
        "radar tileset: theater tile index exceeds 65536 filenames"
    );
    let radar = Radar::load(&fs, &map, &Rules::default(), [[127; 3]; 4], &|| false).unwrap();
    assert!(radar.terrain.cells.is_empty());
    println!("Radar terrain loader returned: {error}");
}

#[test]
fn map_extent_budget_revalidates_programmatic_radar_maps_before_loading() {
    let mut map=MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,2,2\nLocalSize=0,0,2,2\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    map.tiles.push(yr_formats::map::IsoTile {
        x: u16::MAX,
        y: u16::MAX,
        tile: Some(0),
        subtile: 0,
        level: 0,
    });
    let fs = AssetFs::from_files(Vec::new());
    assert_eq!(
        Terrain::load(&fs, &map, &|| false).err().unwrap(),
        "map terrain coordinate extent exceeds 262144 cells"
    );
    println!("Programmatic radar input rejects excessive declared terrain extents before loading assets or coordinate-sized buffers.");
}

#[test]
fn building_light_post_has_no_contact_or_pointer_target() {
    use crate::{
        interaction, localization::SidebarNames, selection::BuildingUi, session::save_tests::fresh,
        sidebar::ServiceMode,
    };
    use yr_sim::{TerrainGrid, OWNER_NEUTRAL};
    let mut session = fresh("Scout", 100, None);
    session.kinds.push("LAMP".into());
    session.radar = scout_radar([80, 144, 96]);
    session.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    let building = |kind, x, y, owner| Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 100,
        owner,
        role: Role::Combat,
    };
    session.sim.step(&[building(0, 1, 1, OWNER_PLAYER)]);
    session.radar.reset(&session.sim, &session.kinds);
    let radar = |s: &Session| {
        let mut frame = vec![0; WIDTH as usize * 200 * 4];
        sidebar::draw(&mut frame, WIDTH, 200, s, Category::Structures, None);
        frame
    };
    let empty = radar(&session);
    session.sim.step(&[building(1, 8, 6, OWNER_NEUTRAL)]);
    assert!(empty != radar(&session));
    let fs = AssetFs::from_files(vec![]);
    let names = SidebarNames::load_with_cancel(&fs, &|| false).unwrap();
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=LAMP\n[LAMP]\nStrength=100\nInvisibleInGame=yes\nSelectable=yes\n",
        ),
        &IniFile::parse(""),
    );
    session.building_ui =
        BuildingUi::load(&fs, &rules, &IniFile::parse(""), &session.kinds, &names);
    assert!(!session.sight().building(&session.sim.buildings()[1]));
    assert!(empty == radar(&session));
    for mode in [ServiceMode::None, ServiceMode::Sell, ServiceMode::Repair] {
        let action = interaction::at(&session, &Default::default(), (8, 6), false, false, mode);
        assert!(action.select.is_none());
        assert!(action.building_target.is_none());
        assert!(action.commands.is_empty());
    }
}

#[test]
fn gap_generator_hides_satellite_and_scouted_cells_on_radar_until_unpowered_or_scouted() {
    use crate::session::save_tests::fresh;
    use yr_sim::{terrain::Loco, Fix, TerrainGrid};

    const CELL: [u8; 3] = [80, 144, 96];
    const GROUND: [u8; 4] = [80, 144, 96, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const ENEMY_COLOR: [u8; 4] = [220, 50, 60, 255];

    let ini = IniFile::parse(
        "[BuildingTypes]\n0=RADAR\n1=SAT\n2=GAP\n3=PLANT\n\
         [RADAR]\nRadar=yes\nSight=2\n\
         [SAT]\nSpySat=yes\nSight=2\n\
         [GAP]\nGapGenerator=yes\nGapRadiusInCells=4\nPowered=true\nSight=2\n\
         [PLANT]\nSight=2\n",
    );
    let rules = Rules::load(&ini, &IniFile::default());
    let mut session = fresh("RADAR", 100, None);
    session.kinds = vec!["RADAR".into(), "SAT".into(), "GAP".into(), "PLANT".into()];
    session.radar = scout_radar(CELL);
    session.radar.providers.insert("RADAR".into());
    session.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    session.sim.enable_exploration(vec![2, 2, 2, 2]);
    session.sim.configure_vision(&session.kinds, &rules);
    let place = |kind, x, y, power, owner| Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power,
        owner,
        role: Role::Combat,
    };
    session.step(&[
        place(0, 1, 1, 100, OWNER_PLAYER),
        place(1, 2, 1, 0, OWNER_PLAYER),
        place(2, 10, 8, -10, OWNER_ENEMY),
        place(3, 14, 14, 20, OWNER_ENEMY),
    ]);
    session.radar.reset(&session.sim, &session.kinds);
    let pixel = |s: &Session, cell: (f32, f32)| {
        let mut frame = vec![0; WIDTH as usize * 200 * 4];
        sidebar::draw(&mut frame, WIDTH, 200, s, Category::Structures, None);
        let rect = s.radar.terrain.fit(WIDTH).unwrap();
        let (x, y) = s.radar.point(rect, cell);
        let i = (y as usize * WIDTH as usize + x as usize) * 4;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    };
    // Satellite reveals distant ground, but powered enemy Gap blanks terrain and itself on radar.
    assert_eq!(pixel(&session, (14.5, 14.5)), ENEMY_COLOR);
    assert_eq!(pixel(&session, (10.5, 8.5)), BLACK);
    assert_eq!(pixel(&session, (11.5, 8.5)), BLACK);

    // A player scout entering the gap reveals the gap on radar; destroying it re-shrouds.
    let scout = session.sim.next_id_peek();
    session.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(9) + Fix::from_raw(128),
            y: Fix::from_int(8) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: scout,
            owner: OWNER_PLAYER,
        },
    ]);
    assert_eq!(pixel(&session, (10.5, 8.5)), ENEMY_COLOR);
    session.step(&[Command::Destroy { id: scout }]);
    assert_eq!(pixel(&session, (10.5, 8.5)), BLACK);

    // Destroying the enemy power plant drops the gap and satellite restores radar immediately.
    session.step(&[Command::Destroy { id: 4 }]);
    assert_eq!(pixel(&session, (10.5, 8.5)), ENEMY_COLOR);
    assert_eq!(pixel(&session, (11.5, 8.5)), GROUND);
}

fn sea() -> yr_sim::TerrainGrid {
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 16, 16);
    for (x, y) in (0..16).flat_map(|y| (0..16).map(move |x| (x, y))) {
        grid.cell_mut(x, y).unwrap().ground = yr_sim::terrain::Ground::Water;
    }
    grid
}

#[test]
fn a_hidden_submarine_is_off_the_radar_and_out_of_reach_of_the_cursor() {
    use crate::session::save_tests::fresh;
    use yr_sim::{terrain::Loco, Fix};
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[General]\nCloakDelay=.001\nCloakingStages=1\n[VehicleTypes]\n0=E1\n1=PING\n\
             [E1]\nUnderwater=yes\nCloakable=yes\n[PING]\nSensorsSight=8\n",
        ),
        &Default::default(),
    );
    let mut s = fresh("Scout", 100, None);
    s.kinds.push("PING".into());
    s.radar = scout_radar([80, 144, 96]);
    s.sim.set_terrain(sea());
    s.sim.configure_diving(&s.kinds, &rules);
    s.sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 1,
        y: 1,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 100,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    s.radar.reset(&s.sim, &s.kinds);
    let put = |s: &mut Session, kind, x, owner| {
        let id = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(6),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner },
        ]);
        for _ in 0..5 {
            s.sim.step(&[]);
        }
        id
    };
    let pixel = |s: &Session| {
        let mut frame = vec![0; WIDTH as usize * 200 * 4];
        sidebar::draw(&mut frame, WIDTH, 200, s, Category::Structures, None);
        let (x, y) = s
            .radar
            .point(s.radar.terrain.fit(WIDTH).unwrap(), (8.5, 6.5));
        let at = (y as usize * WIDTH as usize + x as usize) * 4;
        frame[at..at + 4].to_vec()
    };
    let ground = pixel(&s);
    let enemy = put(&mut s, 0, 8, OWNER_ENEMY);
    assert!(s.sim.submerged(enemy));
    assert_eq!(pixel(&s), ground);
    assert!(s.sight().contact(enemy).is_none());
    assert!(s.sight().projectile_target(enemy).is_none());
    // The player's own shows all the time.
    let own = put(&mut s, 0, 3, OWNER_PLAYER);
    assert!(s.sim.submerged(own) && s.sight().contact(own).is_some());
    // A sensor finds the other.
    put(&mut s, 1, 12, OWNER_PLAYER);
    assert_eq!(pixel(&s), s.radar.object_color(OWNER_ENEMY));
    assert!(s.sight().contact(enemy).is_some());
}

#[test]
fn a_detector_shows_a_boat_farther_off_than_its_side_sees() {
    use crate::session::save_tests::fresh;
    use yr_sim::{terrain::Loco, CellKnowledge, Fix};
    // PING sees 4 cells and detects 8.
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[General]\nCloakDelay=.001\nCloakingStages=1\n[VehicleTypes]\n0=E1\n1=PING\n\
             [E1]\nUnderwater=yes\nCloakable=yes\n[PING]\nSensorsSight=8\n",
        ),
        &Default::default(),
    );
    let mut s = fresh("Scout", 100, None);
    s.kinds.push("PING".into());
    s.radar = scout_radar([80, 144, 96]);
    s.sim.set_terrain(sea());
    s.sim.enable_exploration(vec![0, 4]);
    s.sim.configure_diving(&s.kinds, &rules);
    s.radar.reset(&s.sim, &s.kinds);
    let put = |s: &mut Session, kind, x, owner| {
        let id = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(6),
                loco: Loco::Ship,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner },
        ]);
        id
    };
    let boat = put(&mut s, 0, 9, OWNER_ENEMY);
    let other = put(&mut s, 1, 9, OWNER_ENEMY);
    let ping = put(&mut s, 1, 3, OWNER_PLAYER);
    for _ in 0..5 {
        s.sim.step(&[]);
    }
    assert!(s.sim.submerged(boat));
    let seen = |s: &Session, id| s.sight().contact(id).is_some();
    let knows = |s: &Session| s.sim.cell_knowledge(OWNER_PLAYER, 9, 6);
    // Black ground hides everybody.
    s.explored_terrain_fog = true;
    assert_ne!(knows(&s), Some(CellKnowledge::Visible));
    assert_ne!(knows(&s), Some(CellKnowledge::Explored));
    assert!(!seen(&s, boat) && !seen(&s, other));
    // Somebody has been there since, so only the detector shows anything.
    let scout = put(&mut s, 1, 7, OWNER_PLAYER);
    s.sim.step(&[Command::Remove { id: scout }]);
    s.sim.step(&[]);
    assert_eq!(knows(&s), Some(CellKnowledge::Explored));
    assert!(seen(&s, boat) && !seen(&s, other));
    s.explored_terrain_fog = false;
    assert!(seen(&s, boat) && seen(&s, other));
    s.explored_terrain_fog = true;
    s.sim.step(&[Command::Remove { id: ping }]);
    s.sim.step(&[]);
    assert!(!seen(&s, boat));
}
