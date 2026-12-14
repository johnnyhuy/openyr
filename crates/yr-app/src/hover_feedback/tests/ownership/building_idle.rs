use super::*;

struct Install(PathBuf);
impl Drop for Install {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn shp(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0u16, 5, 5, frames.len() as u16] {
        bytes.extend(value.to_le_bytes());
    }
    for (i, _) in frames.iter().enumerate() {
        for value in [0u16, 0, 5, 5] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(1u32.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((8 + 24 * frames.len() + 25 * i).to_le_bytes()[..4].iter());
    }
    for frame in frames {
        bytes.extend(frame);
    }
    assert!(yr_formats::ShpFile::parse(&bytes).is_ok());
    bytes
}
fn install() -> Install {
    let path = std::env::temp_dir().join(format!(
        "openyr-idle-building-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&path).unwrap();
    let mut palette = vec![0; 768];
    for (index, rgb) in [
        (1, [12, 16, 12]),
        (2, [0, 63, 0]),
        (3, [0, 0, 63]),
        (4, [63, 63, 0]),
        (22, [41, 0, 0]),
    ] {
        palette[index * 3..index * 3 + 3].copy_from_slice(&rgb);
    }
    std::fs::write(path.join("ISOTEM.PAL"), &palette).unwrap();
    std::fs::write(path.join("UNITTEM.PAL"), &palette).unwrap();
    std::fs::write(path.join("RULESMD.INI"),"[Colors]\nFixtureBlue=160,255,200\nLightGrey=0,0,170\n[FixtureHouse]\nColor=FixtureBlue\n[BuildingTypes]\n0=GACNST\n1=BADBODY\n[GACNST]\nStrength=100\n[BADBODY]\nStrength=100\n").unwrap();
    std::fs::write(
        path.join("ARTMD.INI"),
        "[BADBODY]\nImage=NOTTHERE\nFoundation=1x1\n\
         [GACNST]\nFoundation=1x1\nActiveAnim=BLINK\nActiveAnimTwo=MISSING\n\
         ActiveAnimThree=BROKEN\nIdleAnim=BEACON\n\
         [BEACON]\nLoopEnd=2\nRate=150\n\
         [BLINK]\nLoopStart=0\nLoopEnd=2\nRate=225\n\
         [BROKEN]\nImage=BLINK\nRate=0\n",
    )
    .unwrap();
    std::fs::write(path.join("IDLE.MAP"),"[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=EwAPACAUABQAAAAAAAAAAAAAAAARAAA=\n[Structures]\n0=FixtureHouse,GACNST,256,20,20,0\n1=FixtureHouse,BADBODY,256,21,20,0\n").unwrap();
    std::fs::write(
        path.join("TEMPERATMD.INI"),
        "[TileSet0000]\nFileName=Clear\nTilesInSet=1\n",
    )
    .unwrap();
    let mut tmp = Vec::new();
    for value in [1u32, 1, 8, 4, 20] {
        tmp.extend(value.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 16]);
    std::fs::write(path.join("CLEAR01.TEM"), tmp).unwrap();
    std::fs::write(
        path.join("GACNST.SHP"),
        shp(&[vec![22; 25], vec![4; 25], vec![0; 25], vec![0; 25]]),
    )
    .unwrap();
    let mut a = vec![0; 25];
    a[12] = 2;
    let mut b = vec![0; 25];
    b[12] = 3;
    std::fs::write(
        path.join("BLINK.SHP"),
        shp(&[a, b, vec![0; 25], vec![0; 25]]),
    )
    .unwrap();
    let mut left = vec![0; 25];
    let mut right = vec![0; 25];
    left[1] = 4;
    right[3] = 4;
    std::fs::write(
        path.join("BEACON.SHP"),
        shp(&[left, right, vec![0; 25], vec![0; 25]]),
    )
    .unwrap();
    Install(path)
}

#[test]
fn building_idle_background_excludes_known_structures_but_preview_keeps_them() {
    let dir = install();
    let path = dir.0.to_str().unwrap();
    let background = yr_render::render_map_background(path, "IDLE.MAP", 1).unwrap();
    let preview = yr_render::render_map(path, "IDLE.MAP", 1).unwrap();
    assert_eq!(
        (
            background.width,
            background.height,
            background.origin_x,
            background.origin_y
        ),
        (
            preview.width,
            preview.height,
            preview.origin_x,
            preview.origin_y
        )
    );
    assert_ne!(
        background.rgba, preview.rgba,
        "the preview retains its static body; match background must not bake it"
    );
    let bank = yr_render::sprites::SpriteBank::open(path, "IDLE.MAP").unwrap();
    assert_eq!(
        bank.map_structure_color("gacnst", (20, 20)),
        Some(bank.house_color("FixtureHouse"))
    );
    assert_ne!(
        bank.map_structure_color("GACNST", (20, 20)),
        Some(bank.house_color(""))
    );
    assert_eq!(bank.map_structure_color("GACNST", (21, 20)), None);
    assert_eq!(bank.map_structure_color("BADBODY", (21, 20)), None);
    assert!(
        background
            .rgba
            .as_chunks::<4>()
            .0
            .contains(&[255, 0, 200, 255]),
        "unsupported bodies retain the original static fallback"
    );
    println!("Authored match/preview maps retain identical layout but omit the match's known building body; original map-house remap is recovered by type/cell rather than neutral fallback.");
}

#[test]
fn map_lighting_tints_static_and_live_world_but_keeps_sidebar_and_saves() {
    let dir = install();
    let path = dir.0.to_str().unwrap();
    let neutral_text = std::fs::read_to_string(dir.0.join("IDLE.MAP")).unwrap();
    std::fs::write(
        dir.0.join("LIT.MAP"),
        format!("{neutral_text}\n[Lighting]\nAmbient=0.5\nRed=0.5\nGreen=1\nBlue=2\n"),
    )
    .unwrap();
    let tint = |[r, g, b, a]: [u8; 4]| [r / 4, g / 2, b, a];
    let size = (640, 480);
    let (mut app, _, _) = scene(size);
    app.selected.clear();
    let session = app.session.as_mut().unwrap();
    let kind = session.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
    let id = session.sim.next_id_peek();
    session.sim.step(&[Command::PlaceBuilding {
        kind,
        x: 20,
        y: 20,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_NEUTRAL,
        role: yr_sim::Role::Combat,
    }]);
    while session.sim.tick() < 8 {
        session.sim.step(&[]);
    }
    let saved = yr_app::snapshot::encode(session).unwrap();
    let viewport = (size.0 - SIDEBAR_W) as usize;
    let captures = std::env::var_os("OPENYR_MAP_LIGHTING_PROOF").map(PathBuf::from);

    for scale in [1, 2, 4] {
        let neutral_static = yr_render::render_map(path, "IDLE.MAP", scale).unwrap();
        let lit_static = yr_render::render_map(path, "LIT.MAP", scale).unwrap();
        let neutral = yr_render::render_map_background(path, "IDLE.MAP", scale).unwrap();
        let lit = yr_render::render_map_background(path, "LIT.MAP", scale).unwrap();
        assert_ne!(neutral_static.rgba, neutral.rgba);
        assert_ne!(neutral_static.rgba, lit_static.rgba);
        // Terrain and sprites now receive light independently before blending.
        assert_eq!(neutral.rgba.len(), lit.rgba.len());
        for (base, world) in neutral
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(lit.rgba.as_chunks::<4>().0)
        {
            assert_eq!(*world, tint(*base));
        }
        for (untinted, tinted) in neutral_static
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(lit_static.rgba.as_chunks::<4>().0)
        {
            assert_eq!(*tinted, tint(*untinted));
        }

        let mut frames = Vec::new();
        for (name, map) in [("IDLE.MAP", neutral), ("LIT.MAP", lit)] {
            app.map = Some(map);
            app.view.zoom = 6.0 * scale as f32;
            app.sprites = Some(std::cell::RefCell::new(
                yr_render::sprites::SpriteBank::open(path, name).unwrap(),
            ));
            point_at(&mut app, id, size);
            app.invalidate_pointer();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            if let Some(dir) = captures.as_ref().filter(|_| scale == 1) {
                std::fs::write(
                    dir.join(format!("{name}.png")),
                    yr_render::png::encode_rgba(size.0, size.1, &frame),
                )
                .unwrap();
            }
            frames.push(frame);
        }
        // One tile projects its canvas 15 pixels above the cell centre at 1x.
        // The three map scales here all draw at six screen pixels per art pixel.
        let center = ((size.1 as usize / 2 - 15 * 6) * size.0 as usize + viewport / 2) * 4;
        assert_eq!(&frames[0][center..center + 4], &[0, 255, 0, 255]);
        assert_eq!(&frames[1][center..center + 4], &[0, 127, 0, 255]);
        let pitch = size.0 as usize * 4;
        for (neutral, lit) in frames[0]
            .chunks_exact(pitch)
            .zip(frames[1].chunks_exact(pitch))
        {
            assert_eq!(&neutral[viewport * 4..], &lit[viewport * 4..]);
            for (untinted, tinted) in neutral[..viewport * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(lit[..viewport * 4].as_chunks::<4>().0)
            {
                assert_eq!(*tinted, tint(*untinted));
            }
        }
    }
    println!("Matching static and live map lighting at scales 1, 2 and 4. Sidebar pixels and full save bytes match.");
}

#[test]
fn building_idle_neutral_layers_animate_without_production_or_saved_state_changes() {
    let dir = install();
    let path = dir.0.to_str().unwrap();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (mut app, own, _) = scene(size);
        app.map = Some(yr_render::render_map_background(path, "IDLE.MAP", 1).unwrap());
        let session = app.session.as_mut().unwrap();
        let kind = session.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
        let id = session.sim.next_id_peek();
        session.sim.step(&[Command::PlaceBuilding {
            kind,
            x: 20,
            y: 20,
            w: 1,
            h: 1,
            hp: 100,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_NEUTRAL,
            role: yr_sim::Role::Combat,
        }]);
        app.sprites = Some(std::cell::RefCell::new(
            yr_render::sprites::SpriteBank::open(path, "IDLE.MAP").unwrap(),
        ));
        app.pending = vec![Command::Stop { id: own }];
        point_at(&mut app, id, size);
        app.pointer_moved((50.0, 50.0));
        let map_color = app
            .sprites
            .as_ref()
            .unwrap()
            .borrow()
            .house_color("FixtureHouse");
        let body = app
            .sprites
            .as_ref()
            .unwrap()
            .borrow_mut()
            .get_building(
                "GACNST",
                map_color,
                yr_render::sprites::BuildingAnimation {
                    powered: true,
                    ..Default::default()
                },
            )
            .unwrap()
            .layers[0]
            .rgba[..4]
            .to_vec();
        let mut captured = Vec::new();
        for (tick, pixel) in [
            (4, [0, 0, 255, 255]),
            (5, [0, 0, 255, 255]),
            (6, [0, 0, 255, 255]),
            (7, [0, 0, 255, 255]),
            (8, [0, 255, 0, 255]),
        ] {
            let session = app.session.as_mut().unwrap();
            while session.sim.tick() < tick {
                session.sim.step(&[]);
            }
            assert_eq!(session.sim.tick(), tick);
            assert!(session.sim.production_of(yr_sim::OWNER_NEUTRAL).is_empty());
            let before = yr_app::snapshot::encode(session).unwrap();
            let hash = session.sim.state_hash();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            let center = (((size.1 / 2 - 15) * size.0 + (size.0 - SIDEBAR_W) / 2) * 4) as usize;
            assert_eq!(&frame[center..center + 4], &pixel);
            // The idle beacon moves while the active light holds its colour.
            let top = center - size.0 as usize * 4 * 2;
            let (lit, unlit) = if tick < 6 {
                (top - 4, top + 4)
            } else {
                (top + 4, top - 4)
            };
            assert_eq!(
                &frame[lit..lit + 4],
                &[255, 255, 0, 255],
                "idle tick {tick}"
            );
            assert_eq!(&frame[unlit..unlit + 4], body.as_slice());
            assert!(frame
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p.as_slice() == body));
            assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                before
            );
            assert_eq!(app.pending, [Command::Stop { id: own }]);
            assert_eq!(app.selected, [own].into());
            {
                let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
                for i in 0..300 {
                    assert!(bank
                        .get_building(&format!("MISSING{i}"), map_color, Default::default())
                        .is_none());
                }
            }
            let mut rebuilt = vec![0; frame.len()];
            app.compose(&mut rebuilt, size.0, size.1);
            assert_eq!(
                rebuilt, frame,
                "definition eviction preserves composed pixels"
            );
            assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                before
            );
            assert_eq!(app.pending, [Command::Stop { id: own }]);
            assert_eq!(app.selected, [own].into());
            capture(&app, size, tick, &frame, id, map_color);
            captured.push(frame);
        }
        assert_eq!(captured[0], captured[1]);
        assert_ne!(captured[1], captured[2]);
        assert_eq!(captured[2], captured[3]);
        assert_ne!(captured[3], captured[4]);
        app.session
            .as_mut()
            .unwrap()
            .sim
            .step(&[Command::Destroy { id }]);
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        let center = (((size.1 / 2 - 15) * size.0 + (size.0 - SIDEBAR_W) / 2) * 4) as usize;
        let (mx, my) = app.window_to_map((
            f64::from(size.0 - SIDEBAR_W) * 0.5,
            f64::from(size.1) * 0.5 - 15.,
        ));
        let map = app.map.as_ref().unwrap();
        let source = ((my as u32 * map.width + mx as u32) * 4) as usize;
        assert_eq!(
            &frame[center..center + 4],
            &map.rgba[source..source + 4],
            "destroyed building leaves no baked body"
        );
    }
    println!("Three authored neutral-building layouts move the idle beacon at tick 6 while the active light holds blue until tick 8 with no production, retain source map-house body colors and skip missing/malformed optional overlays. Draws preserve full Session bytes/hash, selection and pending orders; destruction leaves no baked body.");
}
fn capture(app: &App, size: (u32, u32), tick: u64, frame: &[u8], id: u32, color: [u8; 3]) {
    let Some(dir) = std::env::var_os("OPENYR_BUILDING_IDLE_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let name = format!("{}-{tick}", size.0);
    std::fs::write(
        dir.join(format!("{name}.png")),
        yr_render::png::encode_rgba(size.0, size.1, frame),
    )
    .unwrap();
    let session = app.session.as_ref().unwrap();
    std::fs::write(dir.join(format!("{name}.json")),serde_json::to_vec_pretty(&serde_json::json!({
        "tick":session.sim.tick(),"building":id,"owner":"neutral","map_house_remap":color,
        "sim_hash":format!("{:016x}",session.sim.state_hash()),"snapshot_bytes":yr_app::snapshot::encode(session).unwrap().len(),
        "selected":app.selected,"pending":format!("{:?}",app.pending),"production_idle":true,"retail_art":false,
    })).unwrap()).unwrap();
}

#[test]
fn building_light_matches_preview_and_live_pixels_over_tinted_terrain() {
    let dir = install();
    let path = dir.0.to_str().unwrap();
    let text = std::fs::read_to_string(dir.0.join("IDLE.MAP")).unwrap();
    // A tiny house with a slate roof, cream walls and windows.
    let mut pal = std::fs::read(dir.0.join("UNITTEM.PAL")).unwrap();
    for (i, rgb) in [
        (5, [28, 28, 22]),
        (6, [18, 16, 12]),
        (7, [13, 13, 19]),
        (8, [40, 37, 29]),
    ] {
        pal[i * 3..i * 3 + 3].copy_from_slice(&rgb);
    }
    std::fs::write(dir.0.join("UNITTEM.PAL"), pal).unwrap();
    let body = vec![
        0, 6, 6, 6, 0, 6, 5, 5, 5, 6, 8, 7, 8, 7, 8, 8, 8, 6, 8, 8, 6, 6, 7, 6, 6,
    ];
    std::fs::write(dir.0.join("GACNST.SHP"), shp(&[body, vec![0; 25]])).unwrap();
    let size = (640, 480);
    let (mut app, _, _) = scene(size);
    app.selected.clear();
    let session = app.session.as_mut().unwrap();
    let kind = session.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
    let id = session.sim.next_id_peek();
    session.sim.step(&[Command::PlaceBuilding {
        kind,
        x: 20,
        y: 20,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: yr_sim::OWNER_NEUTRAL,
        role: yr_sim::Role::Combat,
    }]);
    let saved = yr_app::snapshot::encode(session).unwrap();
    for (distance, expected, ground) in [
        (16, [107, 109, 82, 255], [41, 49, 33, 255]),
        (14, [115, 117, 90, 255], [49, 53, 33, 255]),
        (0, [165, 166, 132, 255], [66, 77, 49, 255]),
    ] {
        let name = format!("POST{distance}.MAP");
        std::fs::write(
            dir.0.join(&name),
            format!(
                "{text}2=Neutral,LAMP,256,20,{},0\n\
            [LAMP]\nInvisibleInGame=yes\nLightVisibility=4000\nLightIntensity=.5\n\
            [Lighting]\nAmbient=1\nGreen=.8\nBlue=.68\n",
                20 - distance
            ),
        )
        .unwrap();
        let preview = yr_render::render_map(path, &name, 1).unwrap();
        let (x, y) = preview.cell_to_px(20., 20.);
        let at = (((y as usize - 1) * preview.width as usize) + x as usize) * 4;
        assert_eq!(
            &preview.rgba[at..at + 4],
            &expected,
            "preview at {distance}"
        );
        let background = yr_render::render_map_background(path, &name, 1).unwrap();
        let coverage = background.terrain_coverage.as_ref().unwrap();
        let tile = coverage
            .owners()
            .iter()
            .position(|owner| *owner != 0)
            .unwrap()
            * 4;
        assert_eq!(&coverage.ground()[tile..tile + 4], &ground);
        assert_eq!(&preview.rgba[tile..tile + 4], &ground);
        app.map = Some(background);
        app.sprites = Some(std::cell::RefCell::new(
            yr_render::sprites::SpriteBank::open(path, &name).unwrap(),
        ));
        point_at(&mut app, id, size);
        app.invalidate_pointer();
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        let center = (((size.1 / 2 - 15 - 1) * size.0 + (size.0 - SIDEBAR_W) / 2) * 4) as usize;
        assert_eq!(&frame[center..center + 4], &expected, "live at {distance}");
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        super::capture(&app, &format!("building-light-{distance}"));
    }
}

#[test]
fn building_light_post_stays_hidden_even_when_its_art_exists() {
    let dir = install();
    let path = dir.0.to_str().unwrap();
    let text = std::fs::read_to_string(dir.0.join("IDLE.MAP")).unwrap();
    std::fs::write(
        dir.0.join("HIDDEN.MAP"),
        format!("{text}\n[GACNST]\nInvisibleInGame=yes\nLightVisibility=512\nLightIntensity=.2\n"),
    )
    .unwrap();
    let live = yr_render::sprites::SpriteBank::open(path, "HIDDEN.MAP").unwrap();
    assert!(live.map_structure_color("GACNST", (20, 20)).is_none());
    let background = yr_render::render_map_background(path, "HIDDEN.MAP", 1).unwrap();
    let preview = yr_render::render_map(path, "HIDDEN.MAP", 1).unwrap();
    assert!(preview.rgba == background.rgba);
    let visible = yr_render::render_map_background(path, "IDLE.MAP", 1).unwrap();
    let coverage = background.terrain_coverage.as_ref().unwrap();
    let unlit = visible.terrain_coverage.as_ref().unwrap();
    assert!(coverage.owners() == unlit.owners());
    assert!(coverage.ground() != unlit.ground());
    // The light can change the tile, but cannot add a body or marker.
    for (i, owner) in coverage.owners().iter().enumerate() {
        let pixel = i * 4..i * 4 + 4;
        let expected = if *owner == 0 {
            &visible.rgba[pixel.clone()]
        } else {
            &coverage.ground()[pixel.clone()]
        };
        assert_eq!(&preview.rgba[pixel], expected);
    }
}
