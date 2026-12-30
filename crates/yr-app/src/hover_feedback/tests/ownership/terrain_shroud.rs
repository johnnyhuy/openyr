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

fn check_sample_bounds(map: &yr_render::RenderedMap) {
    let coverage = map.terrain_coverage.as_ref().unwrap();
    let width = map.width as usize;
    assert_eq!(coverage.sample_bounds().len(), coverage.cells().len());
    for slots in [coverage.owners(), coverage.scenery()] {
        for (pixel, &slot) in slots.iter().enumerate() {
            if slot != 0 {
                let [x, y] = &coverage.sample_bounds()[slot as usize - 1];
                assert!(x.contains(&((pixel % width) as i32)));
                assert!(y.contains(&((pixel / width) as i32)));
            }
        }
    }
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
        check_sample_bounds(&map);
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

        let mut terrain = crate::terrain_frame::TerrainFrame::default();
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
            let mut live = vec![0; frame.len()];
            let origin = app.view.cam_x;
            for offset in [0.0, 0.0, 8.0, 0.0] {
                app.view.cam_x = origin + offset;
                let now = std::time::Instant::now();
                app.draw_frame(&mut live, size.0, size.1, now, &mut terrain);
                app.compose_at(&mut frame, size.0, size.1, now);
                assert!(
                    live == frame,
                    "cached {phase} at scale {scale}, pan {offset}"
                );
            }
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

    // Scout in the opposite order. The crown must stop at the shroud
    // until the raised cell beneath it has also been scouted.
    let session = app.session.as_mut().unwrap();
    session.sim.enable_exploration(vec![2; session.kinds.len()]);
    spawn(session, 6, 4);
    let saved = yr_app::snapshot::encode(session).unwrap();
    let mut cache = crate::terrain_frame::TerrainFrame::default();
    let sample = (sample_y * size.0 + sample_x) as usize;
    let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
    for stage in ["covered", "scouted", "restored"] {
        let session = app.session.as_mut().unwrap();
        let scouted = stage == "scouted";
        if scouted {
            spawn(session, 11, 5);
        } else if stage == "restored" {
            yr_app::snapshot::restore(session, &saved).unwrap();
        }
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 8, 4),
            Some(CellKnowledge::Visible)
        );
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 9, 5),
            Some(if scouted {
                CellKnowledge::Visible
            } else {
                CellKnowledge::Unexplored
            })
        );
        let expected = if scouted { tree } else { [0, 0, 0, 255] };
        for _ in 0..2 {
            let mask = cache
                .draw(&app, app.map.as_ref().unwrap(), &mut frame, size)
                .unwrap();
            assert_eq!(mask[sample], if scouted { 127 } else { 0 }, "{stage}");
            assert_eq!(&frame[sample * 4..sample * 4 + 4], &expected, "{stage}");
        }
        app.compose(&mut frame, size.0, size.1);
        assert_eq!(&frame[sample * 4..sample * 4 + 4], &expected, "{stage}");
    }
}

fn iso_pack(entries: &[[u8; 11]]) -> String {
    let mut raw = Vec::new();
    for entry in entries {
        raw.extend(entry);
    }
    raw.extend([0; 4]);
    let mut lzo = vec![17 + raw.len() as u8];
    lzo.extend(&raw);
    lzo.extend([0x11, 0, 0]);
    let mut chunk = Vec::new();
    chunk.extend((lzo.len() as u16).to_le_bytes());
    chunk.extend((raw.len() as u16).to_le_bytes());
    chunk.extend(lzo);
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::new();
    for part in chunk.chunks(3) {
        let a = part[0];
        let b = part.get(1).copied().unwrap_or(0);
        let c = part.get(2).copied().unwrap_or(0);
        encoded.push(ALPHABET[(a >> 2) as usize] as char);
        encoded.push(ALPHABET[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        encoded.push(if part.len() > 1 {
            ALPHABET[(((b & 15) << 2) | (c >> 6)) as usize] as char
        } else {
            '='
        });
        encoded.push(if part.len() > 2 {
            ALPHABET[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

fn iso_entry(x: u16, y: u16, tile: i32, level: u8) -> [u8; 11] {
    let mut entry = [0; 11];
    entry[0..2].copy_from_slice(&x.to_le_bytes());
    entry[2..4].copy_from_slice(&y.to_le_bytes());
    entry[4..8].copy_from_slice(&tile.to_le_bytes());
    entry[9] = level;
    entry
}

fn mask_sheet(frames: usize, paint: &[(usize, i32, i32, u8)]) -> yr_render::BoundarySheet {
    let mut pixels = vec![vec![127u8; 60 * 30]; frames];
    for &(frame, x, y, index) in paint {
        pixels[frame][(y * 60 + x) as usize] = index;
    }
    let mut data = Vec::new();
    data.extend(0u16.to_le_bytes());
    data.extend(60u16.to_le_bytes());
    data.extend(30u16.to_le_bytes());
    data.extend((frames as u16).to_le_bytes());
    let mut offset = 8 + frames * 24;
    for frame in &pixels {
        data.extend(0u16.to_le_bytes());
        data.extend(0u16.to_le_bytes());
        data.extend(60u16.to_le_bytes());
        data.extend(30u16.to_le_bytes());
        data.extend(1u32.to_le_bytes());
        data.extend([0; 8]);
        data.extend((offset as u32).to_le_bytes());
        offset += frame.len();
    }
    for frame in &pixels {
        data.extend(frame);
    }
    yr_render::BoundarySheet::parse(&data).unwrap()
}

fn wipe_units(session: &mut yr_app::session::Session) {
    let ids: Vec<_> = session.sim.units().iter().map(|unit| unit.id).collect();
    if ids.is_empty() {
        return;
    }
    session.sim.step(
        &ids.into_iter()
            .map(|id| Command::Remove { id })
            .collect::<Vec<_>>(),
    );
}

fn place_unit(session: &mut yr_app::session::Session, x: i32, y: i32, owner: u8) {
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
        Command::AssignOwner { id, owner },
    ]);
}

fn place_scouts(
    session: &mut yr_app::session::Session,
    cells: &[(i32, i32)],
    enemy: Option<(i32, i32)>,
) {
    wipe_units(session);
    for &(x, y) in cells {
        place_unit(session, x, y, OWNER_PLAYER);
    }
    if let Some((x, y)) = enemy {
        place_unit(session, x, y, yr_sim::OWNER_ENEMY);
    }
}

struct MaskPixel {
    buffer: (i32, i32),
    local: (i32, i32),
}

fn find_mask_pixel(
    map: &yr_render::RenderedMap,
    cell: (u16, u16),
    scenery: Option<(u16, u16)>,
    color: [u8; 4],
    pred: impl Fn((i32, i32)) -> bool,
) -> Option<MaskPixel> {
    let coverage = map.terrain_coverage.as_ref()?;
    let cells = coverage.cells();
    let levels = coverage.levels();
    for (index, (&owner, &scene)) in coverage.owners().iter().zip(coverage.scenery()).enumerate() {
        let Some(slot) = usize::try_from(owner)
            .ok()
            .and_then(|slot| slot.checked_sub(1))
        else {
            continue;
        };
        let Some(&terrain) = cells.get(slot) else {
            continue;
        };
        if terrain != cell {
            continue;
        }
        let scene_cell = usize::try_from(scene)
            .ok()
            .and_then(|slot| slot.checked_sub(1))
            .and_then(|slot| cells.get(slot).copied());
        if scene != 0 && scene_cell != scenery {
            continue;
        }
        if scene == 0 && scenery.is_some() {
            continue;
        }
        let pixel = index * 4;
        if map.rgba.get(pixel..pixel + 4) != Some(color.as_slice()) {
            continue;
        }
        let buffer = (
            (index % map.width as usize) as i32,
            (index / map.width as usize) as i32,
        );
        let level = levels[slot];
        let local = yr_render::boundary_mask_pixel(
            (map.origin_x, map.origin_y),
            map.scale,
            cell,
            level,
            buffer,
        );
        if pred(local) {
            return Some(MaskPixel { buffer, local });
        }
    }
    None
}

fn paint(frame: &[u8], size: (u32, u32), cam: (f32, f32), zoom: f32, pixel: (i32, i32)) -> [u8; 4] {
    let sx = ((pixel.0 as f32 - cam.0) * zoom) as usize;
    let sy = ((pixel.1 as f32 - cam.1) * zoom) as usize;
    let at = (sy * size.0 as usize + sx) * 4;
    frame[at..at + 4].try_into().unwrap()
}

fn knowledge(app: &App, x: u16, y: u16) -> Option<CellKnowledge> {
    app.session
        .as_ref()
        .unwrap()
        .sim
        .cell_knowledge(OWNER_PLAYER, x, y)
}

/// A tree pixel whose terrain cell is the raised tile. Prefer the right edge so
/// the painted frame-2 texel does not land on a core sample.
fn find_overhang(map: &yr_render::RenderedMap) -> Option<(MaskPixel, [u8; 4])> {
    let coverage = map.terrain_coverage.as_ref()?;
    let cells = coverage.cells();
    let levels = coverage.levels();
    let mut fallback = None;
    for (index, (&owner, &scene)) in coverage.owners().iter().zip(coverage.scenery()).enumerate() {
        let Some(slot) = usize::try_from(owner)
            .ok()
            .and_then(|slot| slot.checked_sub(1))
        else {
            continue;
        };
        let Some(&terrain) = cells.get(slot) else {
            continue;
        };
        if terrain != (9, 5) {
            continue;
        }
        let scene_cell = usize::try_from(scene)
            .ok()
            .and_then(|slot| slot.checked_sub(1))
            .and_then(|slot| cells.get(slot).copied());
        if scene_cell != Some((8, 4)) {
            continue;
        }
        let pixel = index * 4;
        let Some(bytes) = map.rgba.get(pixel..pixel + 4) else {
            continue;
        };
        let mut color = [0; 4];
        color.copy_from_slice(bytes);
        let buffer = (
            (index % map.width as usize) as i32,
            (index / map.width as usize) as i32,
        );
        let local = yr_render::boundary_mask_pixel(
            (map.origin_x, map.origin_y),
            map.scale,
            terrain,
            levels[slot],
            buffer,
        );
        if !(0..60).contains(&local.0) || !(0..30).contains(&local.1) {
            continue;
        }
        let found = (MaskPixel { buffer, local }, color);
        if local.0 >= 50 {
            return Some(found);
        }
        if fallback.is_none() && !(20..=40).contains(&local.0) {
            fallback = Some(found);
        }
    }
    fallback
}

#[test]
fn boundary_masks_follow_orientation_height_zoom_save_and_overhang() {
    let fixture = Scratch::new();
    let mut palette = vec![0; 768];
    palette[3..15].copy_from_slice(&[15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70]);
    // The two-choice template gives (9,4) the lettered ground and
    // (6,2) the base. Both keep their colours through the camera changes.
    let mut base = tile(false);
    base[72..].fill(3);
    let packed = iso_pack(&[
        iso_entry(6, 2, 0, 0),
        iso_entry(8, 4, 0, 0),
        iso_entry(9, 4, 0, 0),
        iso_entry(9, 5, 1, 2),
    ]);
    let map_text = format!(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1={packed}\n"
    );
    for (name, content) in [
        ("TERRAIN.MAP", map_text.clone().into_bytes()),
        (
            "OVERHANG.MAP",
            format!("{map_text}[Terrain]\n4008=TREE\n").into_bytes(),
        ),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=2\n".to_vec(),
        ),
        (
            "RULESMD.INI",
            b"[VehicleTypes]\n0=MTNK\n[MTNK]\nSight=1\n".to_vec(),
        ),
        ("ARTMD.INI", b"[TREE]\nImage=TREE\n".to_vec()),
        ("ISOTEM.PAL", palette.clone()),
        ("CLEAR01.TEM", base),
        ("CLEAR01A.TEM", tile(false)),
        ("CLEAR02.TEM", tile(true)),
        ("TREE.SHP", wide_tree()),
    ] {
        std::fs::write(fixture.0.join(name), content).unwrap();
    }
    let palette = yr_formats::Palette::parse(&palette).unwrap();
    let flat = palette.rgba(1);
    let raised = palette.rgba(2);
    let shroud_black = [0, 0, 0, 255];
    let fogged = [24, 40, 48, 255];
    let dir = fixture.0.to_str().unwrap();
    let size = (640u32, 480u32);
    let rendered_tree = yr_render::render_map_background(dir, "OVERHANG.MAP", 1).unwrap();
    check_sample_bounds(&rendered_tree);
    let (overhang, tree_color) =
        find_overhang(&rendered_tree).expect("tree overhang on raised tile");
    let mut rendered_tree = Some(rendered_tree);
    for scale in [1u32, 2, 4] {
        let (mut app, own, enemy) = scene(size);
        let map = yr_render::render_map_background(dir, "TERRAIN.MAP", scale).unwrap();
        let flat_edge = find_mask_pixel(&map, (9, 4), None, flat, |local| {
            local.0 >= 50 && (10..=18).contains(&local.1)
        })
        .unwrap_or_else(|| panic!("no flat edge at scale {scale}"));
        let flat_core = find_mask_pixel(&map, (9, 4), None, flat, |local| {
            (25..=35).contains(&local.0) && (10..=18).contains(&local.1)
        })
        .unwrap_or_else(|| panic!("no flat core at scale {scale}"));
        let flat_bottom = find_mask_pixel(&map, (9, 4), None, flat, |local| {
            local.1 >= 24 && (25..=35).contains(&local.0)
        })
        .unwrap_or_else(|| panic!("no flat bottom at scale {scale}"));
        let raised_edge = find_mask_pixel(&map, (9, 5), None, raised, |local| {
            local.0 >= 50 && (8..=20).contains(&local.1)
        })
        .unwrap_or_else(|| panic!("no raised edge at scale {scale}"));
        let raised_core = find_mask_pixel(&map, (9, 5), None, raised, |local| {
            (20..=40).contains(&local.0) && (8..=20).contains(&local.1)
        })
        .unwrap_or_else(|| panic!("no raised core at scale {scale}"));
        let unknown = find_mask_pixel(&map, (6, 2), None, palette.rgba(3), |local| {
            (20..=40).contains(&local.0) && (8..=20).contains(&local.1)
        })
        .unwrap_or_else(|| panic!("no unknown cell at scale {scale}"));
        let shroud = mask_sheet(
            45,
            &[
                (17, flat_edge.local.0, flat_edge.local.1, 0),
                (17, flat_bottom.local.0, flat_bottom.local.1, 68),
                (2, raised_edge.local.0, raised_edge.local.1, 0),
                (25, overhang.local.0, overhang.local.1, 0),
                (34, flat_bottom.local.0, flat_bottom.local.1, 0),
            ],
        );
        let fog = mask_sheet(45, &[(2, flat_edge.local.0, flat_edge.local.1, 64)]);
        let masks = yr_render::BoundaryMasks::new(shroud, fog);
        app.view.zoom = 1.0;
        let samples = [
            flat_edge.buffer,
            flat_core.buffer,
            flat_bottom.buffer,
            raised_edge.buffer,
            raised_core.buffer,
            unknown.buffer,
        ];
        let min_x = samples.iter().map(|pixel| pixel.0).min().unwrap() - 40;
        let min_y = samples.iter().map(|pixel| pixel.1).min().unwrap() - 40;
        app.view.cam_x = min_x as f32;
        app.view.cam_y = min_y as f32;
        app.map = Some(map);
        app.selected.clear();
        app.boundary_masks = None;
        let session = app.session.as_mut().unwrap();
        session.sim.set_ai(None);
        session
            .sim
            .step(&[Command::Remove { id: own }, Command::Remove { id: enemy }]);
        session.sim.enable_exploration(vec![1; session.kinds.len()]);
        let cam = (app.view.cam_x, app.view.cam_y);
        let mut terrain = crate::terrain_frame::TerrainFrame::default();
        let mut show = |app: &App, pixel: (i32, i32)| {
            let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            let mut live = vec![0; frame.len()];
            let now = std::time::Instant::now();
            app.draw_frame(&mut live, size.0, size.1, now, &mut terrain);
            app.compose_at(&mut frame, size.0, size.1, now);
            assert!(live == frame, "cached boundary at scale {scale}");
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            paint(
                &frame,
                size,
                (app.view.cam_x, app.view.cam_y),
                app.view.zoom,
                pixel,
            )
        };
        // +X and the far left corner of (9,4) are dark, so the sheet uses frame 17.
        place_scouts(
            app.session.as_mut().unwrap(),
            &[(9, 3), (9, 6), (7, 4)],
            Some((6, 2)),
        );
        assert_eq!(knowledge(&app, 9, 4), Some(CellKnowledge::Visible));
        assert_eq!(knowledge(&app, 10, 4), Some(CellKnowledge::Unexplored));
        assert_eq!(knowledge(&app, 8, 5), Some(CellKnowledge::Unexplored));
        assert_eq!(knowledge(&app, 6, 2), Some(CellKnowledge::Unexplored));
        assert_eq!(
            show(&app, flat_edge.buffer),
            flat,
            "scale {scale} hard edge"
        );
        assert_eq!(
            show(&app, unknown.buffer),
            shroud_black,
            "scale {scale} unknown"
        );
        let contact = {
            let map = app.map.as_ref().unwrap();
            let session = app.session.as_ref().unwrap();
            let (gx, gy) =
                yr_app::interaction::ground_point(map, session.sim.terrain(), (6.0, 2.0));
            show(&app, (gx as i32, gy as i32))
        };
        assert_ne!(contact, ENEMY_COL, "scale {scale} hidden contact");
        app.boundary_masks = Some(masks);
        app.session.as_mut().unwrap().blended_fog = false;
        assert_eq!(
            show(&app, flat_edge.buffer),
            flat,
            "scale {scale} blending off"
        );
        assert_eq!(show(&app, unknown.buffer), shroud_black);
        app.session.as_mut().unwrap().blended_fog = true;
        assert_eq!(
            show(&app, flat_edge.buffer),
            shroud_black,
            "scale {scale} +X"
        );
        assert_eq!(show(&app, flat_core.buffer), flat, "scale {scale} clear");
        let partial = [24, 36, 48, 255];
        app.view.cam_x += 11.0;
        app.view.cam_y += 7.0;
        assert_eq!(show(&app, flat_core.buffer), flat, "scale {scale} panned");
        assert_eq!(
            show(&app, flat_bottom.buffer),
            partial,
            "scale {scale} panned edge"
        );
        (app.view.cam_x, app.view.cam_y) = cam;
        assert_eq!(
            show(&app, flat_bottom.buffer),
            partial,
            "scale {scale} partial"
        );
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut restored = super::session();
        yr_app::snapshot::restore(&mut restored, &saved).unwrap();
        assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), saved);
        *app.session.as_mut().unwrap() = restored;
        assert_eq!(
            show(&app, flat_bottom.buffer),
            partial,
            "scale {scale} restored partial"
        );
        assert_eq!(
            show(&app, flat_edge.buffer),
            shroud_black,
            "scale {scale} restored"
        );
        // Only the bottom diagonal of (9,4) stays unexplored.
        place_scouts(
            app.session.as_mut().unwrap(),
            &[(9, 3), (8, 4), (9, 6), (10, 3)],
            None,
        );
        assert_eq!(knowledge(&app, 9, 4), Some(CellKnowledge::Visible));
        assert_eq!(knowledge(&app, 10, 5), Some(CellKnowledge::Unexplored));
        assert_eq!(
            show(&app, flat_bottom.buffer),
            shroud_black,
            "scale {scale} diagonal"
        );
        assert_eq!(
            show(&app, flat_core.buffer),
            flat,
            "scale {scale} diagonal core"
        );
        // Raised before any scout visits (10,5). That neighbour has to stay unexplored.
        place_scouts(
            app.session.as_mut().unwrap(),
            &[(9, 3), (8, 6), (9, 6)],
            None,
        );
        assert_eq!(knowledge(&app, 9, 5), Some(CellKnowledge::Visible));
        assert_eq!(knowledge(&app, 10, 5), Some(CellKnowledge::Unexplored));
        assert_eq!(
            show(&app, raised_edge.buffer),
            shroud_black,
            "scale {scale} raised"
        );
        assert_eq!(
            show(&app, raised_core.buffer),
            raised,
            "scale {scale} raised core"
        );
        // Visit +X, leave it explored, then keep every other neighbour in sight.
        place_scouts(app.session.as_mut().unwrap(), &[(10, 4)], None);
        wipe_units(app.session.as_mut().unwrap());
        place_scouts(
            app.session.as_mut().unwrap(),
            &[(9, 3), (8, 4), (9, 6), (10, 6)],
            None,
        );
        assert_eq!(knowledge(&app, 9, 4), Some(CellKnowledge::Visible));
        assert_eq!(knowledge(&app, 10, 4), Some(CellKnowledge::Explored));
        assert_eq!(show(&app, flat_edge.buffer), fogged, "scale {scale} fog");
        app.session.as_mut().unwrap().explored_terrain_fog = false;
        assert_eq!(show(&app, flat_edge.buffer), flat, "scale {scale} fog off");
        app.session.as_mut().unwrap().explored_terrain_fog = true;
        if scale == 1 {
            let pixel = overhang.buffer;
            app.view.cam_x = pixel.0 as f32 - 40.0;
            app.view.cam_y = pixel.1 as f32 - 40.0;
            app.map = Some(rendered_tree.take().unwrap());
            // The raised cell is still visible and its +X neighbour is now explored,
            // so put the unexplored neighbour back by reseeding sight around (9,5) only.
            let session = app.session.as_mut().unwrap();
            wipe_units(session);
            session.sim.enable_exploration(vec![1; session.kinds.len()]);
            place_scouts(session, &[(9, 3), (8, 6), (9, 6)], None);
            // The tree cell is the unseen top corner, in addition to +X.
            assert_eq!(knowledge(&app, 8, 4), Some(CellKnowledge::Unexplored));
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            let shown = paint(&frame, size, (app.view.cam_x, app.view.cam_y), 1.0, pixel);
            assert_eq!(shown, shroud_black, "scale {scale} overhang");
            assert_ne!(shown, tree_color, "scale {scale} tree hidden");
        }
        println!(
            "Scale {scale}: +X frame, diagonal frame, raised cell, fog sheet and overhang matched the mask."
        );
    }
    let (mut app, own, enemy) = scene(size);
    let map = yr_render::render_map_background(dir, "TERRAIN.MAP", 1).unwrap();
    let flat_edge = find_mask_pixel(&map, (9, 4), None, flat, |local| {
        local.0 >= 50 && (10..=18).contains(&local.1)
    })
    .unwrap();
    let flat_core = find_mask_pixel(&map, (9, 4), None, flat, |local| {
        (25..=35).contains(&local.0) && (10..=18).contains(&local.1)
    })
    .unwrap();
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(45, &[(2, flat_edge.local.0, flat_edge.local.1, 0)]),
        mask_sheet(45, &[]),
    ));
    app.map = Some(map);
    app.selected.clear();
    app.view.zoom = 4.0;
    app.view.cam_x = flat_edge.buffer.0 as f32 - 40.0;
    app.view.cam_y = flat_edge.buffer.1 as f32 - 40.0;
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    session
        .sim
        .step(&[Command::Remove { id: own }, Command::Remove { id: enemy }]);
    session.sim.enable_exploration(vec![4; session.kinds.len()]);
    place_scouts(session, &[(9, 0), (9, 8), (5, 4)], None);
    let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
    app.compose(&mut frame, size.0, size.1);
    let cam = (app.view.cam_x, app.view.cam_y);
    assert_eq!(
        paint(&frame, size, cam, 4.0, flat_edge.buffer),
        shroud_black
    );
    assert_eq!(paint(&frame, size, cam, 4.0, flat_core.buffer), flat);
    println!("Zoom 4 keeps the same shroud edge and clear centre.");
}

#[test]
fn resource_overlay_depletion_keeps_ground_and_drill_across_reload() {
    use yr_sim::terrain::Overlay;
    let fixture = Scratch::new();
    let dir = fixture.0.to_str().unwrap();
    let entries: Vec<_> = (3..=5)
        .flat_map(|y| (7..=9).map(move |x| iso_entry(x, y, 0, 0)))
        .collect();
    let cells = iso_pack(&entries);
    let text = format!("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1={cells}\n[Terrain]\n4008=DRILL\n");
    let mut palette = vec![0u8; 768];
    palette[3..18].copy_from_slice(&[17, 29, 17, 16, 32, 20, 42, 28, 22, 45, 49, 51, 63, 60, 11]);
    let mut deposit = wide_tree();
    let mut drill = wide_tree();
    drill[32..].fill(0);
    deposit[32..].fill(0);
    for y in 12..29 {
        for x in 23..38 {
            if (x + y) % 3 != 1 {
                deposit[32 + y * 60 + x] = 5;
            }
        }
    }
    for y in 12..18 {
        for x in 28..33 {
            drill[32 + y * 60 + x] = 4;
        }
    }
    let rules = b"[OverlayTypes]\n0=TIB01\n1=GEM01\n[TIB01]\nTiberium=yes\n\
        [GEM01]\nTiberium=yes\n[DRILL]\nSpawnsTiberium=yes\n";
    let art = b"[TIB01]\nTheater=yes\n[GEM01]\nTheater=yes\n[DRILL]\nImage=DRILL\n";
    for (name, data) in [
        ("ORE.MAP", text.into_bytes()),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
        ),
        ("RULESMD.INI", rules.to_vec()),
        ("ARTMD.INI", art.to_vec()),
        ("ISOTEM.PAL", palette.clone()),
        ("TEMPERAT.PAL", palette.clone()),
        ("CLEAR01.TEM", tile(false)),
        ("DRILL.SHP", drill),
        ("TIB01.TEM", deposit.clone()),
        ("GEM01.TEM", deposit),
    ] {
        std::fs::write(fixture.0.join(name), data).unwrap();
    }
    let palette = yr_formats::Palette::parse(&palette).unwrap();
    let (mut vfs, mut data) = yr_render::load_map_with_cancel(dir, "ORE.MAP", &|| false).unwrap();
    for (index, kind) in [Overlay::Ore, Overlay::Gem].into_iter().enumerate() {
        data.overlay[4 * 512 + 8] = index as u8;
        let map = yr_render::render_parsed_map_with_cancel(
            &mut vfs,
            &data,
            "ORE.MAP",
            1,
            yr_render::MapLayers::MatchBackground,
            &|| false,
        )
        .unwrap();
        let size = (map.width, map.height);
        check_sample_bounds(&map);
        let (cx, cy) = map.cell_to_px(8.5, 4.5);
        let center = (cy as usize * map.width as usize + cx as usize) * 4;
        let highlight = center - 12 * map.width as usize * 4;
        let (mut app, _, _) = scene(size);
        app.view.zoom = 1.;
        app.view.cam_x = 0.;
        app.view.cam_y = 0.;
        let mut terrain = crate::terrain_frame::TerrainFrame::default();
        let mut grid = yr_sim::TerrainGrid::new(0, 0, 16, 16);
        grid.set_resource(8, 4, kind, 2);
        let mut frame = vec![0; map.rgba.len()];
        for phase in [
            "full", "partial", "empty", "reload", "hidden", "visible", "refilled", "drained",
        ] {
            let session = app.session.as_mut().unwrap();
            match phase {
                "full" => {
                    session.sim = yr_sim::Sim::new(123);
                    session.sim.set_terrain(grid.clone());
                }
                "partial" | "empty" => {
                    assert_eq!(grid.take_bail(8, 4), Some(kind));
                    session.sim.set_terrain(grid.clone());
                }
                "reload" => {
                    let bytes = session.sim.save_bytes().unwrap();
                    session.sim = yr_sim::Sim::from_save_bytes(&bytes).unwrap();
                }
                "hidden" => session.sim.enable_exploration(vec![3]),
                "visible" => place_unit(session, 8, 4, OWNER_PLAYER),
                "refilled" | "drained" => {
                    // Change the deposit without moving the scout or advancing time.
                    if phase == "refilled" {
                        grid.set_resource(8, 4, kind, 1);
                    } else {
                        assert_eq!(grid.take_bail(8, 4), Some(kind));
                    }
                    session.sim.set_terrain(grid.clone());
                    assert_eq!(
                        session.sim.cell_knowledge(OWNER_PLAYER, 8, 4),
                        Some(CellKnowledge::Visible)
                    );
                }
                _ => unreachable!(),
            }
            if matches!(phase, "refilled" | "drained") {
                app.view.cam_x = if phase == "refilled" {
                    2.34375
                } else {
                    -2.34375
                };
                let current = terrain_and_hits(&app, &map, size, &mut terrain);
                let fresh = terrain_and_hits(&app, &map, size, &mut Default::default());
                assert!(current == fresh, "{kind:?} during {phase} pan");
                app.view.cam_x = 0.;
            }
            terrain.draw(&app, &map, &mut frame, size);
            let expected = match phase {
                "full" | "partial" | "refilled" => [248, 240, 40, 255],
                "hidden" => [0, 0, 0, 255],
                _ => palette.rgba(1),
            };
            assert_eq!(
                frame[highlight..highlight + 4],
                expected,
                "{kind:?} {phase}"
            );
            if phase != "hidden" {
                assert_eq!(frame[center..center + 4], palette.rgba(4));
            }
            if let Some(path) = std::env::var_os("OPENYR_RESOURCE_PROOF") {
                let path = PathBuf::from(path);
                std::fs::create_dir_all(&path).unwrap();
                std::fs::write(
                    path.join(format!("{kind:?}-{phase}.png")),
                    yr_render::png::encode_rgba(size.0, size.1, &frame),
                )
                .unwrap();
            }
        }
    }
}

fn tower_art(fixture: &Scratch, objects: &str) -> yr_formats::Palette {
    let packed = iso_pack(
        &(7..=10)
            .flat_map(|x| (3..=6).map(move |y| iso_entry(x, y, 0, 0)))
            .collect::<Vec<_>>(),
    );
    let map_text = format!("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1={packed}\n{objects}");
    let mut palette = vec![0; 768];
    palette[3..15].copy_from_slice(&[15, 20, 25, 17, 39, 53, 62, 44, 12, 58, 61, 63]);
    // A tower with a gold cap one tile above its foundation.
    let mut tower = Vec::new();
    for v in [0u16, 32, 64, 2] {
        tower.extend(v.to_le_bytes());
    }
    for frame in 0..2u32 {
        for v in [0u16, 0, 32, 64] {
            tower.extend(v.to_le_bytes());
        }
        tower.extend(1u32.to_le_bytes());
        tower.extend([0; 8]);
        tower.extend((56 + frame * 32 * 64).to_le_bytes());
    }
    for y in 0..64 {
        for x in 0i32..32 {
            let d = (x - 16).abs();
            tower.push(match y {
                0..=6 if d <= 1 => 4,
                7..=18 if d <= y - 5 => 3,
                19..=21 if d <= 14 => 4,
                22..=51 if d <= 11 => 2,
                _ => 0,
            });
        }
    }
    tower.extend([0; 32 * 64]);
    for (name, data) in [
        ("ROOF.MAP", map_text.into_bytes()),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
        ),
        (
            "RULESMD.INI",
            b"[BuildingTypes]\n0=GAPOWR\n[GAPOWR]\nStrength=100\n".to_vec(),
        ),
        ("ARTMD.INI", b"[GAPOWR]\nFoundation=1x1\n".to_vec()),
        ("ISOTEM.PAL", palette.clone()),
        ("UNITTEM.PAL", palette.clone()),
        ("CLEAR01.TEM", tile(false)),
        ("GAPOWR.SHP", tower),
    ] {
        std::fs::write(fixture.0.join(name), data).unwrap();
    }
    yr_formats::Palette::parse(&palette).unwrap()
}

#[test]
fn neutral_roof_crosses_scouted_ground_without_becoming_a_contact() {
    let fixture = Scratch::new();
    let dir = fixture.0.to_str().unwrap();
    let objects = "[Structures]\n0=Neutral,GAPOWR,256,9,5,0\n";
    let palette = tower_art(&fixture, objects);
    let size = (640, 480);
    let (mut app, _, _) = scene(size);
    app.sprites = load_sprites(dir, "ROOF.MAP");
    app.selected.clear();
    let fresh = || session_with_rules(objects, "[MultiplayerDialogSettings]\nFogOfWar=no");
    let mut s = fresh();
    let tower = s.sim.buildings().iter().find(|b| b.cell == (9, 5)).unwrap();
    let (id, kind) = (tower.id, tower.kind);
    s.sim.set_ai(None);
    wipe_units(&mut s);
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    app.session = Some(s);
    app.map = Some(yr_render::render_map_background(dir, "ROOF.MAP", 1).unwrap());
    let (x, y) = app.map.as_ref().unwrap().cell_to_px(9.5, 5.5);
    app.view.zoom = 3.;
    app.view.cam_x = x - 80.;
    app.view.cam_y = y - 95.;
    let base = (240., 285.);
    let roof = (240., 195.);
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut edge = Vec::new();
    let mut save = Vec::new();
    for phase in [
        "unseen", "edge", "enemy", "reloaded", "fog", "scouted", "removed",
    ] {
        let session = app.session.as_mut().unwrap();
        match phase {
            "edge" | "scouted" => {
                session.explored_terrain_fog = false;
                let (x, y) = if phase == "edge" { (7, 3) } else { (10, 6) };
                place_unit(session, x, y, OWNER_PLAYER);
                wipe_units(session);
            }
            "enemy" => {
                // Even the same art on the same cell cannot expose an enemy.
                session.sim.step(&[
                    Command::Destroy { id },
                    Command::PlaceBuilding {
                        kind,
                        x: 9,
                        y: 5,
                        w: 1,
                        h: 1,
                        hp: 100,
                        armor: 0,
                        power: 0,
                        owner: yr_sim::OWNER_ENEMY,
                        role: yr_sim::Role::Combat,
                    },
                ]);
                let replacement = session
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| b.cell == (9, 5))
                    .unwrap();
                assert_eq!(replacement.owner, yr_sim::OWNER_ENEMY);
                assert!(!session.sight().building(replacement));
            }
            "reloaded" => {
                *session = fresh();
                yr_app::snapshot::restore(session, &save).unwrap();
                assert_eq!(yr_app::snapshot::encode(session).unwrap(), save);
            }
            "fog" => session.explored_terrain_fog = true,
            "removed" => session.sim.step(&[Command::Destroy { id }]),
            _ => (),
        };
        let saved = yr_app::snapshot::encode(session).unwrap();
        let tick = session.sim.tick();
        let contact = phase == "scouted";
        assert_eq!(
            session.sight().target_position(id).is_some(),
            contact,
            "{phase}"
        );
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.pointer.inside = false;
        app.draw_frame(&mut frame, size.0, size.1, Instant::now(), &mut terrain);
        let pixel = |(x, y): (f64, f64)| {
            let i = (y as usize * size.0 as usize + x as usize) * 4;
            &frame[i..i + 4]
        };
        let black = [0, 0, 0, 255];
        if phase == "unseen" {
            assert_eq!(pixel(roof), black);
        }
        if matches!(phase, "edge" | "reloaded" | "scouted") {
            assert_eq!(pixel(roof), palette.rgba(3), "{phase} roof");
        }
        if phase == "enemy" {
            assert_eq!(pixel(roof), palette.rgba(1));
        }
        if phase == "fog" {
            assert_eq!(pixel(roof), [30, 40, 50, 255]);
        }
        match phase {
            "scouted" => assert_eq!(pixel(base), palette.rgba(2)),
            "removed" => {
                assert_eq!(pixel(base), palette.rgba(1));
                assert_eq!(pixel(roof), palette.rgba(1));
            }
            _ => assert_eq!(pixel(base), black, "{phase} base"),
        }
        if phase == "reloaded" {
            assert!(edge == frame);
        }
        for pos in [roof, base] {
            app.pointer_moved(pos);
            let action = app.world_action(pos).unwrap();
            let target = contact.then_some(id);
            assert_eq!(action.building_target, target, "{phase} at {pos:?}");
            assert_eq!(action.select, target);
            assert_eq!(app.hover_target(size).map(|t| t.id), target);
            assert_eq!(
                app.cursor_kind(size),
                if target.is_some() {
                    Kind::Select
                } else {
                    Kind::Pointer
                }
            );
            assert!(action.commands.is_empty());
        }
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        if let Some(dir) = std::env::var_os("OPENYR_ROOF_PROOF") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                PathBuf::from(dir).join(format!("{phase}.png")),
                yr_render::png::encode_rgba(size.0, size.1, &frame),
            )
            .unwrap();
        }
        println!(
            "{phase} at tick {tick}, contact {contact}, roof {:?}, base {:?}",
            pixel(roof),
            pixel(base)
        );
        if phase == "edge" {
            save = saved;
            edge = frame;
        }
    }
}
fn flat_shroud_fixture() -> Scratch {
    let fixture = Scratch::new();
    let mut palette = vec![0; 768];
    palette[3..6].copy_from_slice(&[15, 20, 25]);
    let packed = iso_pack(&[
        iso_entry(8, 4, 0, 0),
        iso_entry(8, 5, 0, 0),
        iso_entry(9, 4, 0, 0),
        iso_entry(9, 5, 0, 0),
    ]);
    let text = format!(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1={packed}\n"
    );
    for (name, content) in [
        ("FLAT.MAP", text.into_bytes()),
        (
            "TEMPERATMD.INI",
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
        ),
        ("RULESMD.INI", b"[General]\n".to_vec()),
        ("ARTMD.INI", b"[General]\n".to_vec()),
        ("ISOTEM.PAL", palette),
        ("CLEAR01.TEM", tile(false)),
    ] {
        std::fs::write(fixture.0.join(name), content).unwrap();
    }
    fixture
}

fn flat_scout(app: &mut App, cell: (i32, i32)) {
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    wipe_units(session);
    session.sim.enable_exploration_with_geometry(
        vec![1; session.kinds.len()],
        yr_sim::exploration::SightGeometry::Octagonal,
    );
    session.blended_fog = true;
    place_scouts(session, &[cell], None);
}

fn shared_row_samples() -> Vec<(usize, i32, i32, u8)> {
    let mut samples = Vec::new();
    for x in 0..30 {
        samples.push((8, x + 30, 29 - x / 2, 68));
        samples.push((1, x, 29 - (29 - x) / 2, 100));
    }
    samples
}

#[test]
fn flat_shroud_uses_the_upper_tile_only_on_the_shared_ground_row() {
    let fixture = flat_shroud_fixture();
    let samples = shared_row_samples();
    let size = (320, 240);
    let dir = fixture.0.to_str().unwrap();
    for scale in [1, 2, 4] {
        let (mut app, _, _) = scene(size);
        app.map = Some(yr_render::render_map_background(dir, "FLAT.MAP", scale).unwrap());
        app.boundary_masks = Some(yr_render::BoundaryMasks::new(
            mask_sheet(10, &samples),
            mask_sheet(10, &[]),
        ));
        flat_scout(&mut app, (9, 5));
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut terrain = crate::terrain_frame::TerrainFrame::default();
        for zoom in [1., 2.] {
            app.view.zoom = zoom;
            let map = app.map.as_ref().unwrap();
            let cam_x = (90 - map.origin_x) / scale as i32 - 3;
            let cam_y = (210 - map.origin_y) / scale as i32 - 5;
            app.view.cam_x = cam_x as f32;
            app.view.cam_y = cam_y as f32;
            let coverage = map.terrain_coverage.as_ref().unwrap();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            let mut ids = vec![0; frame.len() / 4];
            let mask = terrain.draw(&app, map, &mut frame, size).unwrap();
            let mut probes = Vec::new();
            for (pixel, &slot) in coverage.owners().iter().enumerate() {
                if slot == 0 || coverage.cells()[slot as usize - 1] != (9, 5) {
                    continue;
                }
                let x = (pixel % map.width as usize) as i32;
                let y = (pixel / map.width as usize) as i32;
                let col = map.origin_x + x * scale as i32 - 90;
                let row = map.origin_y + y * scale as i32 - 210;
                let top = row == 14 - col.min(59 - col) / 2;
                let at = ((y - cam_y) * zoom as i32 * size.0 as i32 + (x - cam_x) * zoom as i32)
                    as usize;
                assert_eq!(mask[at], 127);
                let expected = match (top, col < 30) {
                    (false, _) => [60, 81, 101, 255],
                    (true, true) => [24, 36, 48, 255],
                    (true, false) => [40, 60, 72, 255],
                };
                probes.push((at, top, expected));
            }
            if scale == 1 {
                assert_eq!(probes.len(), 900);
                assert_eq!(probes.iter().filter(|(_, top, _)| *top).count(), 60);
            }
            let &first = probes.iter().find(|(_, top, _)| *top).unwrap();
            terrain.apply_shroud(&mut frame, &mut ids);
            if let Some(path) =
                std::env::var_os("OPENYR_FLAT_SHROUD_PROOF").filter(|_| scale == 1 && zoom == 1.)
            {
                // Export only the authored centre diamond.
                let mut tile = vec![0; 60 * 30 * 4];
                for &(at, _, _) in &probes {
                    let x = at % size.0 as usize - 3;
                    let y = at / size.0 as usize - 5;
                    tile.as_chunks_mut::<4>().0[y * 60 + x] = frame.as_chunks::<4>().0[at];
                }
                std::fs::write(path, yr_render::png::encode_rgba(60, 30, &tile)).unwrap();
            }
            for &(at, _, expected) in &probes {
                assert_eq!(
                    frame.as_chunks::<4>().0[at],
                    expected,
                    "scale {scale}, zoom {zoom}"
                );
            }
            terrain.draw(&app, map, &mut frame, size);
            ids[first.0] = 8;
            terrain.apply_shroud(&mut frame, &mut ids);
            assert_eq!(frame.as_chunks::<4>().0[first.0], [60, 81, 101, 255]);
            assert_eq!(ids[first.0], 8);
        }
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
    }
}

#[test]
fn flat_shroud_keeps_the_sprite_mask_when_ground_across_the_edge_is_clear_or_hidden() {
    let fixture = flat_shroud_fixture();
    let dir = fixture.0.to_str().unwrap();
    let size = (60, 30);
    let (mut app, _, _) = scene(size);
    let map = yr_render::render_map_background(dir, "FLAT.MAP", 1).unwrap();
    app.view.zoom = 1.;
    app.view.cam_x = (90 - map.origin_x) as f32;
    app.view.cam_y = (210 - map.origin_y) as f32;
    // The upper left sample is shared. The next row belongs to the same
    // tile and uses the same local mask pixel in both views.
    let at = 28;
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut frame = vec![0; 60 * 30 * 4];
    let mut ids = vec![0; 60 * 30];
    let partial = [24, 36, 48, 255];
    let clear = [60, 81, 101, 255];
    for (cell, expected) in [((8, 5), clear), ((10, 5), [0, 0, 0, 255])] {
        flat_scout(&mut app, cell);
        app.boundary_masks = Some(yr_render::BoundaryMasks::new(
            mask_sheet(10, &[(2, 28, 1, 68), (8, 28, 1, 68)]),
            mask_sheet(10, &[]),
        ));
        let mask = terrain.draw(&app, &map, &mut frame, size).unwrap();
        assert_eq!(mask[at], 68);
        ids.fill(0);
        terrain.apply_shroud(&mut frame, &mut ids);
        assert_eq!(frame.as_chunks::<4>().0[at], expected);
        assert_eq!(frame.as_chunks::<4>().0[at + 60], partial);
        terrain.draw(&app, &map, &mut frame, size);
        ids[at] = 12;
        terrain.apply_shroud(&mut frame, &mut ids);
        assert_eq!(ids[at], 12);
        assert_eq!(
            frame.as_chunks::<4>().0[at],
            yr_render::shade_toward_black(clear, 68)
        );
    }
    // The scout has seen the left neighbour but now only remembers it.
    flat_scout(&mut app, (9, 5));
    let session = app.session.as_mut().unwrap();
    session.explored_terrain_fog = true;
    place_scouts(session, &[(10, 5)], None);
    assert_eq!(knowledge(&app, 8, 5), Some(CellKnowledge::Explored));
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(10, &[]),
        mask_sheet(10, &[(8, 28, 1, 68)]),
    ));
    ids.fill(0);
    let mask = terrain.draw(&app, &map, &mut frame, size).unwrap();
    assert_eq!(mask[at], 68);
    terrain.apply_shroud(&mut frame, &mut ids);
    assert_eq!(
        frame.as_chunks::<4>().0[at],
        yr_render::shade_toward_black(clear, 68)
    );
}

fn terrain_and_hits(
    app: &App,
    map: &yr_render::RenderedMap,
    size: (u32, u32),
    terrain: &mut crate::terrain_frame::TerrainFrame,
) -> (Vec<u8>, Vec<u8>, Vec<u32>) {
    let mut rgba = vec![0; size.0 as usize * size.1 as usize * 4];
    let mask = terrain.draw(app, map, &mut rgba, size).unwrap().to_vec();
    let mut ids = vec![0; mask.len()];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if i % 3 == 0 {
            ids[i] = 12;
            *pixel = [15, 63, 70, 200];
        }
    }
    terrain.apply_shroud(&mut rgba, &mut ids);
    (rgba, mask, ids)
}

#[test]
fn scrolling_matches_fresh_terrain_shroud_and_hits_through_partial_edges() {
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let size = (83, 47);
    let (mut app, _, _) = scene(size);
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(10, &[(2, 28, 1, 68), (8, 28, 1, 68)]),
        mask_sheet(10, &[]),
    ));
    let mut cache = crate::terrain_frame::TerrainFrame::default();
    let zoomed_out = 1. / 1.2 / 1.2;
    let step = 2.34375 / zoomed_out;
    let tile_bounds = map.terrain_coverage.as_ref().unwrap().sample_bounds().len();
    let proof = std::env::var_os("OPENYR_TERRAIN_BOUNDS_PROOF").map(std::path::PathBuf::from);
    let mut scans = Vec::new();
    let mut expected_scans = Vec::new();
    for cell in [(8, 5), (10, 5)] {
        flat_scout(&mut app, cell);
        for (index, (x, y, zoom)) in [
            (0., 0., 1.),
            (2.34375, 0., 1.),
            (0., 0., 1.),
            (-2.34375, 0., 1.),
            (5., 0., 1.),
            (-3., -4., 1.),
            (0., 2., 1.),
            (0., 0., 1.),
            (0., 0., 2.),
            (0.5, -0.5, 2.),
            (0.75, 0.25, 2.),
            (140., -1., 2.),
            (0., 0., 1.1),
            (3.21, -3.21, 1.1),
            (-1.8, -0.5, 1.1),
            (0., 0., 1.1),
            (0., 0., 0.8),
            (0.375, -2.875, 0.8),
            (-3.5, -1.25, 0.8),
            (0., 0., zoomed_out),
            (step, 0., zoomed_out),
            (0., 0., zoomed_out),
            (-step, step, zoomed_out),
            (0., 0., zoomed_out),
            (0., 0., 1.2),
            (1.5, 0.25, 4.),
            (0., 0., 0.25),
            (0.5, -0.5, 1.5),
            (0., 0., 1.),
        ]
        .into_iter()
        .enumerate()
        {
            app.view.cam_x = (90 - map.origin_x) as f32 + x;
            app.view.cam_y = (210 - map.origin_y) as f32 + y;
            app.view.zoom = zoom;
            let current = terrain_and_hits(&app, &map, size, &mut cache);
            scans.push(cache.bounds_scanned);
            expected_scans.push(if index == 0 { tile_bounds } else { 0 });
            if x == 0. && y == 0. && zoom == 1. {
                assert_eq!(current.1[28], 68);
            }
            assert!(
                current == terrain_and_hits(&app, &map, size, &mut Default::default()),
                "cell {cell:?} offset {x},{y} zoom {zoom}"
            );
            if let Some(dir) = proof.as_ref().filter(|_| cell == (8, 5) && index == 1) {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join("follow.png"),
                    yr_render::png::encode_rgba(size.0, size.1, &current.0),
                )
                .unwrap();
            }
        }
    }
    println!(
        "{} frames match fresh draws in terrain, shroud and hits. Terrain bounds scanned on {} frames, {} slots in total.",
        scans.len(),
        scans.iter().filter(|&&slots| slots != 0).count(),
        scans.iter().sum::<usize>()
    );
    assert_eq!(
        scans, expected_scans,
        "bounds should be scanned only when the shade table changes"
    );
}

#[test]
fn camera_motion_reuses_visibility_until_sight_or_fog_changes() {
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let size = (180, 120);
    let (mut app, _, _) = scene(size);
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(10, &[(2, 28, 1, 68), (8, 28, 1, 68)]),
        mask_sheet(10, &[]),
    ));
    flat_scout(&mut app, (8, 5));
    let mut cache = crate::terrain_frame::TerrainFrame::default();
    let mut builds = 0;
    let mut masks = None;
    for step in 0..18 {
        let session = app.session.as_mut().unwrap();
        match step {
            0 => session.explored_terrain_fog = true,
            4 => place_scouts(session, &[(10, 5)], None),
            6 => session.explored_terrain_fog = false,
            8 => session.blended_fog = false,
            10 => session.blended_fog = true,
            12 => masks = app.boundary_masks.take(),
            14 => app.boundary_masks = masks.take(),
            16 => place_scouts(session, &[(8, 4)], None),
            _ => session.sim.step(&[]),
        }
        let tick = session.sim.tick();
        let offset = [0., 2.34375, 4.6875, 2.34375][step % 4];
        app.view.cam_x = (30 - map.origin_x) as f32 + offset;
        app.view.cam_y = (105 - map.origin_y) as f32 - offset;
        app.view.zoom = if step % 4 == 2 { 0.8 } else { 1. };
        let current = terrain_and_hits(&app, &map, size, &mut cache);
        let fresh = terrain_and_hits(&app, &map, size, &mut Default::default());
        assert!(
            current == fresh,
            "colour, shroud or hits at step {step}, tick {tick}"
        );
        if matches!(step, 0 | 4 | 6 | 8 | 10 | 12 | 14 | 16) {
            builds += 1;
        }
        assert_eq!(
            cache.visibility_builds, builds,
            "visibility at step {step}, tick {tick}"
        );
    }
}

#[test]
fn changing_sight_reuses_unaffected_rows_during_a_pan() {
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let size = (180, 180);
    let (mut app, _, _) = scene(size);
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(10, &[(2, 28, 1, 68), (8, 28, 1, 68)]),
        mask_sheet(10, &[]),
    ));
    let mut cache = Default::default();
    for (step, (x, y, zoom)) in [
        (0., 0., 1.),
        (0., 0., 1.),
        (3.5, 3.5, 1.1),
        (0., 0., 1.1),
        (-3.5, -3.5, 0.8),
        (0., 0., 0.8),
        (180., 0., 1.),
        (180., 0., 1.),
    ]
    .into_iter()
    .enumerate()
    {
        flat_scout(&mut app, if step % 2 == 0 { (8, 5) } else { (10, 5) });
        app.view.cam_x = (30 - map.origin_x) as f32 + x;
        app.view.cam_y = (90 - map.origin_y) as f32 + y;
        app.view.zoom = zoom;
        let current = terrain_and_hits(&app, &map, size, &mut cache);
        let reference = terrain_and_hits(&app, &map, size, &mut Default::default());
        assert!(current == reference, "step {step} zoom {zoom}");
        println!("step {step} zoom {zoom} refreshed {}", cache.resampled);
        if step == 1 {
            // Four diamonds span at most 120 columns by 60 rows.
            assert!(cache.resampled > 0 && cache.resampled <= 120 * 60);
        } else if step == 7 {
            // The same change now lies entirely to the left of the viewport.
            assert_eq!(cache.resampled, 0);
        }
    }
}

#[test]
fn repeated_diagonal_pans_reuse_cached_terrain_and_clear_stale_fades() {
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let size = (180, 180);
    let (mut app, _, _) = scene(size);
    let mut samples = shared_row_samples();
    samples.extend([(2, 28, 1, 68), (8, 28, 1, 68)]);
    app.boundary_masks = Some(yr_render::BoundaryMasks::new(
        mask_sheet(16, &samples),
        mask_sheet(16, &[]),
    ));

    let zoom = 1.1;
    let step = 3.5 / zoom;
    let origin_x = (120 - map.origin_x) as f32 - size.0 as f32 / (2. * zoom);
    let origin_y = (210 - map.origin_y) as f32 - size.1 as f32 / (2. * zoom);
    app.view.zoom = zoom;
    app.view.cam_x = origin_x + 20. * step;
    app.view.cam_y = origin_y + 20. * step;
    flat_scout(&mut app, (8, 5));

    let mut cache = Default::default();
    // Two reversals bring the middle of the shroud boundary back into view.
    // Change sight once while moving and once between two held frames.
    for frame in 0..109 {
        match frame {
            100 => flat_scout(&mut app, (9, 5)),
            106 => flat_scout(&mut app, (10, 5)),
            _ => {}
        }
        let direction = match frame {
            0..=39 | 80..=100 => -1.,
            105..=107 => 0.,
            _ => 1.,
        };
        app.view.cam_x += direction * step;
        app.view.cam_y += direction * step;
        let mut fresh = Default::default();
        let (rgba, mask, ids) = terrain_and_hits(&app, &map, size, &mut cache);
        let reference = terrain_and_hits(&app, &map, size, &mut fresh);
        assert!(rgba == reference.0, "frame {frame} colour");
        assert!(mask == reference.1, "frame {frame} shroud");
        assert!(ids == reference.2, "frame {frame} hit IDs");
        let sampled = cache.resampled;
        match frame {
            0 => assert_eq!(sampled, fresh.resampled),
            // After 13 steps the new strips contain only shroud. Later
            // sight changes at 100 and 106 still need fresh ground.
            100 | 106 => assert!(sampled > 0 && sampled < fresh.resampled),
            _ if frame % 40 >= 13 => assert_eq!(sampled, 0, "frame {frame}"),
            _ => assert!(
                sampled > 0 && sampled < fresh.resampled,
                "frame {frame} sampled {sampled} of {}",
                fresh.resampled
            ),
        }
        if frame == 99 || frame == 106 {
            assert!(mask.iter().any(|&level| (1..127).contains(&level)));
            assert!(ids.contains(&12));
        }
    }
}

#[test]
fn hidden_ground_skips_sampling_but_keeps_the_map_border_and_remembered_tiles() {
    use crate::terrain_frame::{TerrainFrame, BORDER, OFF_MAP};
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let coverage = map.terrain_coverage.as_ref().unwrap();
    let size = (191, 125);
    let (mut app, _, _) = scene(size);
    app.boundary_masks = None;
    flat_scout(&mut app, (19, 19));
    let mut cache = TerrainFrame::default();
    let mut counts = Vec::new();
    let mut seen = [0; 4];
    for (step, (dx, dy, zoom)) in [
        (0., 0., 0.5),
        (3.5, 3.5, 0.5),
        (0., 0., 0.5),
        (0., 0., 0.5),
        (0., 0., 0.5),
        (1.25, -1.5, 1.25),
        (0., 0., 0.5),
        (0., 0., 0.5),
    ]
    .into_iter()
    .enumerate()
    {
        if step == 3 || step == 5 {
            let s = app.session.as_mut().unwrap();
            s.explored_terrain_fog = true;
            place_scouts(s, if step == 3 { &[(8, 5)] } else { &[(19, 19)] }, None);
        }
        if step == 7 {
            flat_scout(&mut app, (19, 19));
        }
        app.view.cam_x = (120 - map.origin_x) as f32 - 95. / zoom + dx;
        app.view.cam_y = (210 - map.origin_y) as f32 - 62. / zoom + dy;
        app.view.zoom = zoom;
        let (rgba, levels, hits) = terrain_and_hits(&app, &map, size, &mut cache);
        // Invert screen pixel centres directly, independent of the cache
        // or the tile bounds. This fixture has no scenery or edge masks.
        let source =
            |pixel: u32, origin: f32| (origin + (pixel as f32 + 0.5) / zoom).ceil() as i32 - 1;
        for (i, &colour) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let x = source(i as u32 % size.0, app.view.cam_x);
            let y = source(i as u32 / size.0, app.view.cam_y);
            let (expected, level, hit) =
                if !(0..map.width as i32).contains(&x) || !(0..map.height as i32).contains(&y) {
                    seen[0] += 1;
                    (BORDER, OFF_MAP, 0)
                } else {
                    let pixel = y as usize * map.width as usize + x as usize;
                    let slot = coverage.owners()[pixel] as usize;
                    let state = slot.checked_sub(1).and_then(|k| {
                        let (cx, cy) = coverage.cells()[k];
                        knowledge(&app, cx, cy)
                    });
                    let overlay = i % 3 == 0;
                    match state {
                        Some(CellKnowledge::Visible | CellKnowledge::Explored) => {
                            let mut ground = map.rgba.as_chunks::<4>().0[pixel];
                            if state == Some(CellKnowledge::Explored) {
                                seen[2] += 1;
                                for v in &mut ground[..3] {
                                    *v /= 2;
                                }
                            } else {
                                seen[3] += 1;
                            }
                            if overlay {
                                ([15, 63, 70, 200], 127, 12)
                            } else {
                                (ground, 127, 0)
                            }
                        }
                        _ => {
                            seen[1] += 1;
                            ([0, 0, 0, if overlay { 200 } else { 255 }], 0, 0)
                        }
                    }
                };
            assert_eq!(
                (colour, levels[i], hits[i]),
                (expected, level, hit),
                "step {step} at {x},{y}"
            );
        }
        counts.push(cache.resampled);
    }
    println!("terrain samples {counts:?}, border/hidden/explored/visible {seen:?}");
    assert!(seen.iter().all(|&n| n > 0));
    assert_eq!(&counts[..3], &[0, 0, 0]);
    assert!(counts[3] > 0);
    assert_eq!(counts[4], 0);
    assert_eq!(counts[7], 0);
}

#[test]
fn follow_pan_copies_only_known_ground_through_turns_and_sight_changes() {
    use crate::terrain_frame::TerrainFrame;
    let fixture = flat_shroud_fixture();
    let map = yr_render::render_map_background(fixture.0.to_str().unwrap(), "FLAT.MAP", 1).unwrap();
    let size = (192, 112);
    let (mut app, _, _) = scene(size);
    app.boundary_masks = None;
    flat_scout(&mut app, (8, 5));
    let mut cache = TerrainFrame::default();
    for step in 0..48 {
        match step {
            12 => flat_scout(&mut app, (9, 4)),
            32 => flat_scout(&mut app, (19, 19)),
            36 => flat_scout(&mut app, (8, 5)),
            _ => {}
        }
        let zoom = match step {
            16..24 => 1.1,
            24..32 => 1. / 1.2,
            _ => 1.,
        };
        let offset = 12. - (step as f32 - 24.).abs();
        app.view.zoom = zoom;
        app.view.cam_x = (120 - map.origin_x) as f32 + (offset * 2.34375 - 96.) / zoom;
        app.view.cam_y = (210 - map.origin_y) as f32 - 56. / zoom;
        let mut fresh = TerrainFrame::default();
        let actual = terrain_and_hits(&app, &map, size, &mut cache);
        let expected = terrain_and_hits(&app, &map, size, &mut fresh);
        assert!(actual == expected, "step {step} colour, shroud or hit IDs");
        if (32..36).contains(&step) {
            assert_eq!((cache.copied, cache.resampled), (0, 0));
        } else if step != 12 && step != 36 {
            assert_eq!(
                cache.copied + cache.resampled,
                fresh.resampled,
                "step {step} at tick {}",
                app.session.as_ref().unwrap().sim.tick()
            );
            if step == 1 {
                assert!(cache.copied > 0);
                assert_eq!(cache.resampled, 0);
            }
        }
    }
}
