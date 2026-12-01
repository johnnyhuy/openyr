use super::*;

fn cursor_art() -> yr_app::cursor::Art {
    // One authored 10x10 swatch on a pointer sheet of the expected size.
    let mut sheet = Vec::new();
    for value in [0u16, 55, 43, 450, 0, 0, 10, 10] {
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
                    app.loading_art.cursor = cursor_art();
                } else if front {
                    app.front_art.cursor = cursor_art();
                } else {
                    app.session.as_mut().unwrap().cursor_art = cursor_art();
                }
                app.open_menu(Page::Loading);
                app.pointer_moved((42.0, 42.0));
                let (width, height) = size;
                let mut frame = vec![0; (width * height * 4) as usize];
                app.compose_at(&mut frame, width, height, now);
                let custom = app.custom_cursor_art(size).is_some();
                app.focus_changed(false);
                assert!(app.custom_cursor_art(size).is_none());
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
                assert!(app.custom_cursor_art(size).is_none());
                app.pointer_moved((42.0, 42.0));
                assert_eq!(app.custom_cursor_art(size).is_some(), loading_cursor);
                app.menu.loading.battle = false;
                assert_eq!(app.custom_cursor_art(size).is_some(), !loading_cursor);
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    saved
                );
            }
        }
    }
}
