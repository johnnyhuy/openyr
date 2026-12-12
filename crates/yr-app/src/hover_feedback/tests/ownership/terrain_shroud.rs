use super::*;
use crate::menu_flow::Scratch;
use yr_sim::{terrain::Loco, CellKnowledge, OWNER_PLAYER};

fn tile(foreground: bool) -> Vec<u8> {
    let mut data = Vec::new();
    for n in [1u32, 1, 60, 30, 20] {
        data.extend(n.to_le_bytes());
    }
    data.extend([0; 8]);
    data.extend((if foreground { 52u32 + 900 } else { 0 }).to_le_bytes());
    data.extend([0; 8]);
    for n in [32i32, -16, 4, 4, i32::from(foreground)] {
        data.extend(n.to_le_bytes());
    }
    data.extend([0, 13, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0]);
    for row in 0..30 {
        let width = 4 * if row < 15 { row + 1 } else { 29 - row };
        for col in (60 - width) / 2..(60 + width) / 2 {
            data.push(if !foreground {
                1
            } else if col < 16 {
                0
            } else {
                2
            });
        }
    }
    if foreground {
        data.extend([3; 16]);
    }
    assert!(yr_formats::TmpFile::parse(&data).is_ok());
    data
}

#[test]
fn battlefield_terrain_shroud_tracks_raised_tiles_explored_fog_and_save_restore() {
    let fixture = Scratch::new();
    let mut palette = vec![0; 768];
    palette[3..12].copy_from_slice(&[15, 20, 25, 30, 35, 40, 45, 50, 55]);
    // The height-2 cell (9,5) paints over the level-0 cell (8,4) at
    // exactly the same screen position. Its missing texels expose the rear.
    for (name, content) in [
        ("TERRAIN.MAP", b"[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=HgAaACsIAAQAAAAAAAAAAAkABQABAAAAAAIAAAAAABEAAA==\n".to_vec()),
        ("TEMPERATMD.INI", b"[TileSet0000]\nFileName=Clear\nTilesInSet=2\n".to_vec()),
        ("RULESMD.INI", b"[VehicleTypes]\n0=MTNK\n[MTNK]\nSight=1\n".to_vec()),
        ("ARTMD.INI", b"[General]\n".to_vec()),
        ("ISOTEM.PAL", palette.clone()),
        ("CLEAR01.TEM", tile(false)),
        ("CLEAR02.TEM", tile(true)),
    ] {
        std::fs::write(fixture.0.join(name), content).unwrap();
    }
    let palette = yr_formats::Palette::parse(&palette).unwrap();
    let size = (640, 480);
    let dir = fixture.0.to_str().unwrap();
    let proof_dir = std::env::var_os("OPENYR_TERRAIN_PROOF").map(PathBuf::from);
    for scale in [1, 2, 4] {
        let (mut app, own, enemy) = scene(size);
        let map = yr_render::render_map_background(dir, "TERRAIN.MAP", scale).unwrap();
        let static_map = yr_render::render_map(dir, "TERRAIN.MAP", scale).unwrap();
        assert!(static_map.terrain_coverage.is_none());
        assert_eq!(map.rgba, static_map.rgba);
        let sample = |dx, dy| {
            (
                (90 + dx - map.origin_x) / scale as i32,
                (180 + dy - map.origin_y) / scale as i32,
            )
        };
        let pixels = [sample(12, 12), sample(36, 12), sample(34, -16)];
        let coverage = map.terrain_coverage.as_ref().unwrap();
        let probes = [(8, 4), (9, 5), (9, 5)];
        for (((x, y), cell), index) in pixels.into_iter().zip(probes).zip(1..=3) {
            let p = (y as u32 * map.width + x as u32) as usize;
            assert_eq!(&map.rgba[p * 4..p * 4 + 4], &palette.rgba(index));
            assert_eq!(coverage.cells()[coverage.owners()[p] as usize - 1], cell);
        }
        app.view.zoom = scale as f32;
        app.view.cam_x = pixels[0].0 as f32 - 160.0 / app.view.zoom;
        app.view.cam_y = pixels[0].1 as f32 - 240.0 / app.view.zoom;
        app.map = Some(map);
        app.selected.clear();
        let session = app.session.as_mut().unwrap();
        session.sim.set_ai(None);
        session
            .sim
            .step(&[Command::Remove { id: own }, Command::Remove { id: enemy }]);
        let scout = session.sim.next_id_peek();
        let spawn = |id, x, y| {
            [
                Command::Spawn {
                    kind: 0,
                    x: Fix::from_int(x),
                    y: Fix::from_int(y),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]
        };

        let black = [0, 0, 0, 255];
        let rear = palette.rgba(1);
        let dim = [rear[0] / 2, rear[1] / 2, rear[2] / 2, 255];
        for (phase, expected) in [
            ("legacy", [rear, palette.rgba(2), palette.rgba(3)]),
            ("unexplored", [black; 3]),
            ("rear-visible", [rear, black, black]),
            ("rear-explored", [dim, black, black]),
            ("restored", [dim, black, black]),
            ("restored-fog-off", [rear, black, black]),
            ("front-visible", [rear, palette.rgba(2), palette.rgba(3)]),
        ] {
            let session = app.session.as_mut().unwrap();
            match phase {
                "unexplored" => session.sim.enable_exploration(vec![2; session.kinds.len()]),
                "rear-visible" => session.sim.step(&spawn(scout, 6, 4)),
                "rear-explored" => session.sim.step(&[Command::Remove { id: scout }]),
                "restored" | "restored-fog-off" => {
                    let saved = yr_app::snapshot::encode(session).unwrap();
                    let mut fresh = if phase == "restored-fog-off" {
                        super::session_with_rules("", "[MultiplayerDialogSettings]\nFogOfWar=no")
                    } else {
                        super::session()
                    };
                    yr_app::snapshot::restore(&mut fresh, &saved).unwrap();
                    assert_eq!(yr_app::snapshot::encode(&fresh).unwrap(), saved);
                    *session = fresh;
                }
                "front-visible" => session.sim.step(&spawn(session.sim.next_id_peek(), 9, 7)),
                _ => (),
            }
            if phase.starts_with("restored") {
                assert_eq!(
                    session.sim.cell_knowledge(OWNER_PLAYER, 8, 4),
                    Some(CellKnowledge::Explored)
                );
                assert_eq!(
                    session.sim.cell_knowledge(OWNER_PLAYER, 9, 5),
                    Some(CellKnowledge::Unexplored)
                );
            }
            let saved = yr_app::snapshot::encode(session).unwrap();
            let tick = session.sim.tick();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            for ((x, y), color) in pixels.into_iter().zip(expected) {
                let sx = ((x as f32 - app.view.cam_x) * app.view.zoom) as usize;
                let sy = ((y as f32 - app.view.cam_y) * app.view.zoom) as usize;
                let p = (sy * size.0 as usize + sx) * 4;
                assert_eq!(&frame[p..p + 4], &color, "{phase} at scale {scale}");
            }
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            if let Some(dir) = proof_dir.as_ref().filter(|_| scale == 1) {
                let picture = yr_render::png::encode_rgba(size.0, size.1, &frame);
                std::fs::write(dir.join(format!("{phase}.png")), picture).unwrap();
            }
            println!("Scale {scale}, tick {tick}, {phase}. Rear, raised front and extra RGBA {expected:?}");
        }
    }
}

fn wide_tree() -> Vec<u8> {
    let (w, h) = (60u16, 30u16);
    let mut bytes = Vec::new();
    for v in [0u16, w, h, 1, 0, 0, w, h] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(1u32.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(32u32.to_le_bytes());
    bytes.extend(vec![4u8; usize::from(w) * usize::from(h)]);
    assert!(yr_formats::ShpFile::parse(&bytes).is_ok());
    bytes
}

#[test]
fn baked_tree_uses_its_own_cell_when_it_overhangs_raised_terrain() {
    let fixture = Scratch::new();
    let mut palette = vec![0; 768];
    palette[3..15].copy_from_slice(&[15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70]);
    let map_text = b"[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=HgAaACsIAAQAAAAAAAAAAAkABQABAAAAAAIAAAAAABEAAA==\n[Terrain]\n4008=TREE\n".to_vec();
    for (name, content) in [
        ("TERRAIN.MAP", map_text),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=2\n".to_vec(),
        ),
        (
            "RULESMD.INI",
            b"[VehicleTypes]\n0=MTNK\n[MTNK]\nSight=2\n".to_vec(),
        ),
        ("ARTMD.INI", b"[TREE]\nImage=TREE\n".to_vec()),
        ("ISOTEM.PAL", palette.clone()),
        ("CLEAR01.TEM", tile(false)),
        ("CLEAR02.TEM", tile(true)),
        ("TREE.SHP", wide_tree()),
    ] {
        std::fs::write(fixture.0.join(name), content).unwrap();
    }
    let palette = yr_formats::Palette::parse(&palette).unwrap();
    let tree = palette.rgba(4);
    let dir = fixture.0.to_str().unwrap();
    let rendered = yr_render::render_map_background(dir, "TERRAIN.MAP", 1).unwrap();
    let pixels = &rendered.rgba;
    let coverage = rendered.terrain_coverage.as_ref().unwrap();
    let cells = coverage.cells();
    let overhang = coverage
        .scenery()
        .iter()
        .enumerate()
        .find_map(|(i, &slot)| {
            let scene = *cells.get(usize::try_from(slot).ok()?.checked_sub(1)?)?;
            let terrain_slot = coverage.owners()[i];
            let terrain = *cells.get(usize::try_from(terrain_slot).ok()?.checked_sub(1)?)?;
            (scene == (8, 4) && terrain == (9, 5) && pixels[i * 4..i * 4 + 4] == tree).then_some(i)
        });
    let pixel = overhang.expect("tree pixels must overhang the raised tile");
    let ground = coverage.ground()[pixel * 4..pixel * 4 + 4].to_vec();
    assert_ne!(ground.as_slice(), &tree);
    assert_eq!(ground.as_slice(), &palette.rgba(2));
    let (px, py) = (
        pixel % rendered.width as usize,
        pixel / rendered.width as usize,
    );

    let size = (640u32, 480u32);
    let (mut app, own, enemy) = scene(size);
    let zoom = 4.0f32;
    let sample_x = (size.0 - yr_app::sidebar::WIDTH) / 2;
    let sample_y = size.1 / 2;
    app.view.zoom = zoom;
    app.view.cam_x = px as f32 - sample_x as f32 / zoom;
    app.view.cam_y = py as f32 - sample_y as f32 / zoom;
    app.map = Some(rendered);
    app.selected.clear();
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    session
        .sim
        .step(&[Command::Remove { id: own }, Command::Remove { id: enemy }]);
    let spawn = |session: &mut yr_app::session::Session, x, y| {
        let id = session.sim.next_id_peek();
        session.sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
        id
    };
    let front = palette.rgba(2);
    let dim_tree = [tree[0] / 2, tree[1] / 2, tree[2] / 2, 255];
    let proof_dir = std::env::var_os("OPENYR_SCENERY_PROOF").map(PathBuf::from);
    let mut scout = 0;
    for (phase, expected) in [
        ("front-visible", front),
        ("tree-visible", tree),
        ("tree-explored", dim_tree),
        ("tree-explored-fog-off", tree),
    ] {
        let session = app.session.as_mut().unwrap();
        match phase {
            "front-visible" => {
                session.sim.enable_exploration(vec![2; session.kinds.len()]);
                scout = spawn(session, 11, 5);
            }
            "tree-visible" => {
                session.sim.step(&[Command::Remove { id: scout }]);
                scout = spawn(session, 6, 4);
            }
            "tree-explored" => session.sim.step(&[Command::Remove { id: scout }]),
            "tree-explored-fog-off" => session.explored_terrain_fog = false,
            _ => (),
        }
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 8, 4),
            Some(match phase {
                "tree-visible" => CellKnowledge::Visible,
                "tree-explored" | "tree-explored-fog-off" => CellKnowledge::Explored,
                _ => CellKnowledge::Unexplored,
            }),
            "{phase} tree cell"
        );
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 9, 5) == Some(CellKnowledge::Visible),
            phase == "front-visible",
            "{phase} front cell"
        );
        let saved = yr_app::snapshot::encode(session).unwrap();
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        let shown = ((sample_y * size.0 + sample_x) * 4) as usize;
        assert_eq!(&frame[shown..shown + 4], &expected, "{phase}");
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        if let Some(dir) = proof_dir.as_ref() {
            std::fs::create_dir_all(dir).unwrap();
            let picture = yr_render::png::encode_rgba(size.0, size.1, &frame);
            std::fs::write(dir.join(format!("{phase}.png")), picture).unwrap();
            let object = &app.map.as_ref().unwrap().rgba[pixel * 4..pixel * 4 + 4];
            std::fs::write(
                dir.join(format!("{phase}.txt")),
                format!(
                    "pixel=({px},{py}) object={object:?} ground={ground:?} shown={expected:?}\n"
                ),
            )
            .unwrap();
        }
        println!("{phase}: tree cell and raised tile disagree, shown {expected:?}");
    }
}
