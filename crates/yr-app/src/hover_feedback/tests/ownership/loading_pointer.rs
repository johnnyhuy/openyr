use super::*;

fn cursor_art(index: usize, origin: (u16, u16)) -> yr_app::cursor::Art {
    // One authored 10x10 swatch at the selected cursor frame.
    let mut sheet = Vec::new();
    for value in [0u16, 55, 43, 450] {
        sheet.extend_from_slice(&value.to_le_bytes());
    }
    sheet.resize(8 + index * 24, 0);
    for value in [origin.0, origin.1, 10, 10] {
        sheet.extend_from_slice(&value.to_le_bytes());
    }
    sheet.extend_from_slice(&1u32.to_le_bytes());
    sheet.extend_from_slice(&[0; 8]);
    sheet.extend_from_slice(&(8u32 + 450 * 24).to_le_bytes());
    sheet.resize(8 + 450 * 24, 0);
    sheet.extend_from_slice(&[1; 100]);
    let mut palette = vec![0; 768];
    palette[3..6].copy_from_slice(&[63, 0, 63]);
    let art = yr_app::cursor::Art::load(&AssetFs::from_files(vec![
        ("MOUSE.SHA".into(), sheet),
        ("MOUSEPAL.PAL".into(), palette),
    ]));
    assert!(art.available());
    art
}

#[test]
fn battle_loading_pointer_uses_the_surface_cursor_cache() {
    let now = Instant::now();
    let proof = std::env::var_os("OPENYR_LOADING_POINTER_PROOF").map(PathBuf::from);
    for size in [(1280, 800), (800, 600), (640, 480)] {
        for front in [true, false] {
            for loading_cursor in [false, true] {
                let (mut app, _, _) = scene(size);
                let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                app.menu.front = front;
                app.menu.loading.battle = true;
                if loading_cursor {
                    app.loading_art.cursor = cursor_art(0, (0, 0));
                } else if front {
                    app.front_art.cursor = cursor_art(0, (0, 0));
                } else {
                    app.session.as_mut().unwrap().cursor_art = cursor_art(0, (0, 0));
                }
                app.open_menu(Page::Loading);
                app.pointer_moved((42.0, 42.0));
                let (width, height) = size;
                let mut frame = vec![0; (width * height * 4) as usize];
                app.compose_at(&mut frame, width, height, now);
                let custom = app.custom_cursor(size).is_some();
                app.focus_changed(false);
                assert!(app.custom_cursor(size).is_none());
                let mut inactive = vec![0; frame.len()];
                app.compose_at(&mut inactive, width, height, now);
                let changed = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(inactive.as_chunks::<4>().0)
                    .filter(|(a, b)| a != b)
                    .count();
                let context = if front { "front" } else { "pause" };
                if let Some(dir) = &proof {
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(
                        dir.join(format!("{width}-{context}-{loading_cursor}.png")),
                        yr_render::png::encode_rgba(width, height, &frame),
                    )
                    .unwrap();
                }
                println!("{width}x{height} {context} loading art {loading_cursor}, software pixels {changed}, request OS hidden {custom}");
                assert_eq!(changed, if loading_cursor { 100 } else { 0 });
                assert_eq!(custom, loading_cursor);
                app.focus_changed(true);
                assert!(app.custom_cursor(size).is_none());
                app.pointer_moved((42.0, 42.0));
                assert_eq!(app.custom_cursor(size).is_some(), loading_cursor);
                app.menu.loading.battle = false;
                assert_eq!(app.custom_cursor(size).is_some(), !loading_cursor);
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
}

#[test]
fn transparent_cursor_frame_leaves_the_system_pointer_visible() {
    let size = (640, 480);
    let now = Instant::now();
    let proof = std::env::var_os("OPENYR_CURSOR_HANDOFF_PROOF").map(PathBuf::from);
    for battle_loading in [true, false] {
        let (mut app, _, enemy) = scene(size);
        let kind = if battle_loading {
            app.menu.front = true;
            app.menu.loading.battle = true;
            app.open_menu(Page::Loading);
            app.pointer_moved((42.0, 42.0));
            Kind::Pointer
        } else {
            let map = app.map.as_mut().unwrap();
            map.rgba = [30, 40, 30, 255].repeat((map.width * map.height) as usize);
            point_at(&mut app, enemy, size);
            assert_eq!(app.cursor_kind(size), Kind::Attack);
            Kind::Attack
        };
        let session = app.session.as_ref().unwrap();
        let tick = session.sim.tick();
        let saved = yr_app::snapshot::encode(session).unwrap();
        let mut idle = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose_at(&mut idle, size.0, size.1, now);

        for opaque in [false, true] {
            let index = if opaque {
                kind.frame(tick)
            } else if battle_loading {
                Kind::Attack.frame(tick)
            } else {
                Kind::Pointer.frame(tick)
            };
            if battle_loading {
                app.loading_art.cursor = cursor_art(index, (0, 0));
            } else {
                app.session.as_mut().unwrap().cursor_art = cursor_art(index, (0, 0));
            }
            let mut frame = vec![0; idle.len()];
            app.compose_at(&mut frame, size.0, size.1, now);
            let hidden = app.custom_cursor(size).is_some();
            let pixels = frame
                .as_chunks::<4>()
                .0
                .iter()
                .zip(idle.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            let context = if battle_loading { "loading" } else { "match" };
            let opacity = if opaque { "opaque" } else { "transparent" };
            println!("{context} {kind:?} {opacity}: {pixels} software pixels, system pointer hidden request {hidden}");
            if let Some(dir) = &proof {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join(format!("{context}-{opacity}.png")),
                    yr_render::png::encode_rgba(size.0, size.1, &frame),
                )
                .unwrap();
            }
            assert_eq!(pixels, if opaque { 100 } else { 0 });
            assert_eq!(hidden, opaque);
        }
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        assert!(app.pending.is_empty());
    }
}

#[test]
fn fully_clipped_cursor_leaves_the_system_pointer_visible() {
    let size = (640, 480);
    let now = Instant::now();
    let proof = std::env::var_os("OPENYR_CURSOR_CLIP_PROOF").map(PathBuf::from);
    let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
    app.resize_window(size, 1.0).unwrap();
    app.menu.front = true;
    app.menu.loading.battle = true;
    app.open_menu(Page::Loading);
    let mut idle = vec![0; (size.0 * size.1 * 4) as usize];
    app.compose_at(&mut idle, size.0, size.1, now);
    app.loading_art.cursor = cursor_art(0, (5, 4));

    for (name, point, expected) in [
        ("right-clipped", (635.5, 240.0), 0),
        ("right-visible", (634.5, 240.0), 10),
        ("bottom-clipped", (300.0, 476.5), 0),
        ("bottom-visible", (300.0, 475.5), 10),
        ("interior", (300.0, 240.0), 100),
    ] {
        app.pointer_moved(point);
        assert!(app.pointer.active(size, app.cursor));
        let mut frame = vec![0; idle.len()];
        app.compose_at(&mut frame, size.0, size.1, now);
        let hidden = app.custom_cursor(size).is_some();
        let pixels = frame
            .as_chunks::<4>()
            .0
            .iter()
            .zip(idle.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        println!("{name}: {pixels} software pixels, system pointer hidden request {hidden}");
        if let Some(dir) = &proof {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join(format!("{name}.png")),
                yr_render::png::encode_rgba(size.0, size.1, &frame),
            )
            .unwrap();
        }
        assert_eq!(pixels, expected);
        assert_eq!(hidden, expected != 0);
    }
}
