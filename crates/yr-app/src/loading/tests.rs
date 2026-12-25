use super::*;
use crate::menu::{LoadStatus, Page};
use crate::retail_directory;

fn state() -> State {
    State {
        front: true,
        page: Page::Loading,
        loading: LoadStatus {
            name: "EB1.MMX".into(),
            map_name: "EB1.MMX".into(),
            battle: true,
            stage: LoadStage::Terrain,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn tiny_preview() -> Preview {
    Preview {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        authored: true,
        setup: Default::default(),
        starts: [None; 8],
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 1, 1),
        local_rect: (0, 0, 1, 1),
        generated_start_pixels: [None; 8],
    }
}

#[test]
fn loading_rejects_overflowing_pcx_flags_and_recovers_with_complete_art() {
    fn flag(overflow: bool) -> Vec<u8> {
        let mut bytes = vec![0; 128];
        bytes[..4].copy_from_slice(&[0x0A, 5, 1, 8]);
        bytes[8..10].copy_from_slice(&46u16.to_le_bytes());
        bytes[10..12].copy_from_slice(&22u16.to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&48u16.to_le_bytes());
        // 48 padded bytes per row, 23 rows: 17 full runs and 33 bytes.
        for _ in 0..17 {
            bytes.extend([0xFF, 7]);
        }
        bytes.extend([0xC0 | (33 + u8::from(overflow)), 7]);
        bytes.push(0x0C);
        bytes.extend([0; 768]);
        let palette = bytes.len() - 768;
        bytes[palette + 7 * 3..palette + 7 * 3 + 3].copy_from_slice(&[12, 34, 56]);
        bytes
    }
    let valid = flag(false);
    let malformed = flag(true);
    let fs = AssetFs::from_files(vec![
        (Country::America.flag().into(), malformed.clone()),
        (Country::Korea.flag().into(), valid.clone()),
    ]);
    let art = Art::load(&fs);
    assert_eq!(art.flags.len(), 1);
    assert_eq!(art.flags[0].0, Country::Korea);
    assert_eq!(fs.read(Country::America.flag()), Some(malformed.as_slice()));
    let recovered = Art::load(&AssetFs::from_files(vec![
        (Country::America.flag().into(), valid.clone()),
        (Country::Korea.flag().into(), valid),
    ]));
    assert_eq!(recovered.flags.len(), 2);
    assert!(recovered.flags.iter().all(|(_, image)| image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| *p == [12, 34, 56, 255])));
    let state = state();
    for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
        let mut frame = vec![0; (width * height * 4) as usize];
        draw(&mut frame, width, height, &art, &state, None, (-1.0, -1.0));
        assert!(frame.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        if let Some(out) = std::env::var_os("OPENYR_PCX_RUN_PROOF") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("loading-{width}x{height}.png")),
                yr_render::png::encode_rgba(width, height, &frame),
            )
            .unwrap();
        }
    }
    println!("Loading: malformed PCX flag skipped, valid neighbor retained, replacement recovers exact authored pixels; three fallback compositions remain opaque. No retail data used.");
}

#[test]
fn specialty_title_stays_legible_without_matching_country_art() {
    let state = state();
    let country = state.loading.config.players[0].country;
    let background = [184, 208, 232, 255];
    let render = |name, country_art: Option<Country>| {
        let art = Art {
            backgrounds: country_art
                .into_iter()
                .map(|country| {
                    (
                        country,
                        Image {
                            width: 800,
                            height: 600,
                            pixels: background.repeat(800 * 600),
                        },
                    )
                })
                .collect(),
            ..Art::default()
        };
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            &state,
            Some(&tiny_preview()),
            (-1.0, -1.0),
        );
        if let Some(out) = std::env::var_os("OPENYR_LOADING_TITLE_PROOF") {
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        frame
    };
    let fallback = render("missing-art", None);
    let other_country = render("other-country-art", Some(Country::Korea));
    let with_art = render("matching-art", Some(country));
    assert_eq!(fallback, other_country);

    let pixel = |frame: &[u8], x: usize, y: usize| -> [u8; 4] {
        frame[(y * 800 + x) * 4..][..4].try_into().unwrap()
    };
    let mut glyph_pixels = 0;
    let mut light_pixels = 0;
    for y in 90..108 {
        for x in 20..130 {
            match pixel(&with_art, x, y) {
                [0, 0, 0, 255] => {
                    glyph_pixels += 1;
                    light_pixels += usize::from(pixel(&fallback, x, y) == [224, 232, 240, 255]);
                }
                p => {
                    assert_eq!(p, background);
                    assert_eq!(pixel(&fallback, x, y), [0, 8, 24, 255]);
                }
            }
        }
    }
    println!("Specialty title has {glyph_pixels} black glyph pixels with matching art and {light_pixels} light glyph pixels without it.");
    assert!(glyph_pixels > 0);
    assert_eq!(light_pixels, glyph_pixels);
}

#[test]
fn default_loading_art_keeps_player_name_and_progress_visible() {
    let state = state();
    let player = &state.loading.config.players[0];
    let color_key = COLOR_NAMES[usize::from(player.color)];
    let rules = |hsv| {
        let rules = format!("[Colors]\n{color_key}={hsv}\n");
        let mut art = Art::load(&AssetFs::from_files(vec![(
            "RULESMD.INI".into(),
            rules.into_bytes(),
        )]));
        art.backgrounds.push((
            player.country,
            Image {
                width: 800,
                height: 600,
                pixels: [184, 208, 232, 255].repeat(800 * 600),
            },
        ));
        art
    };
    let render = |name, art: &Art| {
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            art,
            &state,
            Some(&tiny_preview()),
            (-1.0, -1.0),
        );
        if let Some(out) = std::env::var_os("OPENYR_LOADING_PLAYER_PROOF") {
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        frame
    };
    let fallback = render("default-art", &Art::default());
    let authored_red = render("rules-red", &rules("0,255,255"));
    let authored_black = render("rules-black", &rules("0,0,0"));
    let pixel = |frame: &[u8], x: usize, y: usize| -> [u8; 4] {
        frame[(y * 800 + x) * 4..][..4].try_into().unwrap()
    };
    let border = pixel(&fallback, 21, 329);
    let fill = pixel(&fallback, 23, 331);
    println!("Default player row border {border:?}, Terrain stage fill {fill:?}.");
    let gray = [168, 168, 168, 255];
    assert_eq!(border, gray);
    assert_eq!(fill, [120, 120, 120, 255]);
    assert_eq!(pixel(&fallback, 50, 331), [0, 0, 0, 255]);
    assert_eq!(pixel(&authored_red, 21, 329), [248, 0, 0, 255]);
    assert_eq!(pixel(&authored_red, 23, 331), [176, 0, 0, 255]);
    assert_eq!(pixel(&authored_black, 21, 329), [0, 0, 0, 255]);
    let mut name_pixels = 0;
    for y in 326..340 {
        for x in 174..290 {
            if pixel(&authored_red, x, y) == [248, 0, 0, 255] {
                name_pixels += 1;
                assert_eq!(pixel(&fallback, x, y), gray);
                assert_eq!(pixel(&authored_black, x, y), [0, 0, 0, 255]);
            }
        }
    }
    assert!(name_pixels > 0);
    println!("All {name_pixels} name glyph pixels use the expected default, red, or black color.");
}

#[test]
fn long_loading_player_names_keep_the_suffix_and_brackets() {
    let mut state = state();
    let art = Art::default();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |state: &State| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(&mut frame, width, height, &art, state, None, (-1.0, -1.0));
            frame
        };
        let mut previous = None;
        for id in ['A', 'B'] {
            state.loading.config.players[0].name = format!("Allied skirmish commander slot {id}");
            assert!(state.loading.config.validate().is_ok());
            let visible = render(&state);
            if width == 800 {
                if let Some(out) = std::env::var_os("OPENYR_LOADING_PLAYER_LABEL_PROOF") {
                    let out = std::path::PathBuf::from(out);
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(
                        out.join(format!("player-{id}.png")),
                        yr_render::png::encode_rgba(width, height, &visible),
                    )
                    .unwrap();
                }
            }
            // Reserve both delimiters in the 30-glyph fallback field.
            state.loading.config.players[0].name = format!(".. skirmish commander slot {id}");
            assert!(
                visible == render(&state),
                "{width}x{height} needs the name suffix and brackets"
            );
            if let Some(previous) = previous {
                assert!(visible != previous, "the names must remain distinct");
            }
            previous = Some(visible);
        }
    }
}

#[test]
fn progress_border_survives_compact_sampling() {
    let art = Art::default();
    let mut state = state();
    let border = [168, 168, 168, 255];
    let black = [0, 0, 0, 255];
    let fill = [120, 120, 120, 255];
    let proof = std::env::var_os("OPENYR_PROGRESS_BORDER_PROOF").map(std::path::PathBuf::from);
    for (width, height) in [(800, 600), (640, 480), (713, 507)] {
        let layout = Layout::for_state(&state, width, height);
        let project =
            |origin: f64, edge: i32| (origin + f64::from(edge) * layout.scale).ceil() as usize;
        let x = |edge| project(layout.origin.0, edge);
        let y = |edge| project(layout.origin.1, edge);
        for (stage, filled) in [
            (LoadStage::Terrain, 27),
            (LoadStage::Session, 0),
            (LoadStage::Artwork, 54),
        ] {
            state.loading.stage = stage;
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                &state,
                Some(&tiny_preview()),
                (-1.0, -1.0),
            );
            if let Some(dir) = proof.as_ref().filter(|_| stage == LoadStage::Terrain) {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(
                    dir.join(format!("{width}x{height}-terrain.png")),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
            let pixel = |column, row| frame.as_chunks::<4>().0[row * width as usize + column];
            for column in x(21)..x(107) {
                assert_eq!(pixel(column, y(329)), border, "{width}x{height} top edge");
                assert_eq!(
                    pixel(column, y(340) - 1),
                    border,
                    "{width}x{height} bottom edge"
                );
            }
            for row in y(329)..y(340) {
                assert_eq!(pixel(x(21), row), border, "{width}x{height} left edge");
                assert_eq!(
                    pixel(x(107) - 1, row),
                    border,
                    "{width}x{height} right edge"
                );
            }
            for column in x(23)..x(105) {
                let expected = if column < x(23 + filled) { fill } else { black };
                assert_eq!(
                    pixel(column, y(331)),
                    expected,
                    "{width}x{height} {stage:?}"
                );
            }
        }
    }
}

#[test]
fn loading_fonts_fit_the_cancel_control() {
    use font8x8::{UnicodeFonts, BASIC_FONTS};

    let font = |repeat: u32, glyph_width| {
        let rows = 8 * repeat;
        let mut data = b"fonT".to_vec();
        for field in [8, 1, rows, rows + 1, 95, rows + 1] {
            data.extend(field.to_le_bytes());
        }
        data.resize(28 + 2 * 65536, 0);
        for (index, byte) in (b' '..=b'~').enumerate() {
            let at = 28 + usize::from(byte) * 2;
            data[at..at + 2].copy_from_slice(&(index as u16 + 1).to_le_bytes());
            data.push(glyph_width);
            for row in BASIC_FONTS.get(char::from(byte)).unwrap() {
                data.extend(std::iter::repeat_n(row.reverse_bits(), repeat as usize));
            }
        }
        Art::load(&AssetFs::from_files(vec![("GAME.FNT".into(), data)]))
    };
    let usable = font(2, 6);
    let wide = font(2, 8);
    let tall = font(3, 8);
    let fallback = Art::load(&AssetFs::from_files(Vec::new()));
    let mut state = state();
    state.keyboard_focus = true;
    assert_eq!(usable.font.as_ref().unwrap().lines, 16);
    assert_eq!(wide.font.as_ref().unwrap().lines, 16);

    for (width, height) in [(800, 600), (640, 480)] {
        let layout = Layout::for_state(&state, width, height);
        let (x, y, w, h) = layout.button(0, Button::Back);
        let scale =
            |origin: f64, edge: i32| (origin + f64::from(edge) * layout.scale).ceil() as usize;
        let left = scale(layout.origin.0, x);
        let right = scale(layout.origin.0, x + w);
        let top = scale(layout.origin.1, y);
        let bottom = scale(layout.origin.1, y + h);
        let same_control = |a: &[u8], b: &[u8]| {
            (top..bottom).all(|row| {
                let start = row * width as usize;
                let span = (start + left) * 4..(start + right) * 4;
                a[span.clone()] == b[span]
            })
        };
        let render = |name, art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            let cursor = (
                layout.origin.0 + 25.0 * layout.scale,
                layout.origin.1 + 576.0 * layout.scale,
            );
            draw(&mut frame, width, height, art, &state, None, cursor);
            if let Some(out) = std::env::var_os("OPENYR_LOADING_FONT_PROOF") {
                let out = std::path::PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join(format!("{width}x{height}-{name}.png")),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
            frame
        };
        let oversize = render("oversize-font", &tall);
        let stock_height = render("stock-height-font", &usable);
        let wide_face = render("wide-font", &wide);
        let default = render("fallback-font", &fallback);
        assert!(
            oversize == default,
            "{width}x{height} must use fallback glyphs"
        );
        assert!(
            !same_control(&stock_height, &default),
            "{width}x{height} must use the fitting font"
        );
        assert!(
            same_control(&wide_face, &default),
            "{width}x{height} Cancel must use the full fallback label and underline"
        );
        let above_control = ..top * width as usize * 4;
        assert!(
            wide_face[above_control] != default[above_control],
            "{width}x{height} must keep the wide font on other labels"
        );
    }
    assert!(tall.font.is_none());
}

#[test]
fn preview_keeps_its_aspect_ratio_and_invalid_art_stays_recoverable() {
    let art = Art::default();
    let state = state();
    let mut preview = tiny_preview();
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        &art,
        &state,
        Some(&preview),
        (-1.0, -1.0),
    );
    let pixel =
        |frame: &[u8], x: usize, y: usize| frame[(y * 800 + x) * 4..(y * 800 + x) * 4 + 4].to_vec();
    assert_eq!(pixel(&frame, 500, 408), [0, 0, 0, 255]);
    assert_eq!(pixel(&frame, 500, 409), [248, 0, 0, 255]);
    assert_eq!(pixel(&frame, 607, 516), [248, 0, 0, 255]);
    assert_eq!(pixel(&frame, 608, 409), [0, 0, 248, 255]);
    assert_eq!(pixel(&frame, 715, 516), [0, 0, 248, 255]);
    assert_eq!(pixel(&frame, 715, 517), [0, 0, 0, 255]);
    for (width, height, rgba) in [
        (0, 1, vec![]),
        (u32::MAX, u32::MAX, vec![]),
        (2, 1, vec![0; 7]),
    ] {
        preview.width = width;
        preview.height = height;
        preview.rgba = rgba;
        draw(
            &mut frame,
            800,
            600,
            &art,
            &state,
            Some(&preview),
            (-1.0, -1.0),
        );
        assert_eq!(pixel(&frame, 608, 450), [0, 0, 0, 255]);
    }
    assert!(decode_background(&[], &[0; 768]).is_none());
    let mut hostile = vec![0, 0, 255, 255, 255, 255, 255, 255];
    hostile.resize(32, 0);
    assert!(decode_background(&hostile, &[0; 768]).is_none());
    let mut wrong_size = vec![0, 0, 1, 0, 1, 0, 1, 0];
    wrong_size.resize(32, 0);
    assert!(decode_background(&wrong_size, &[0; 768]).is_none());
}

#[test]
fn narrow_map_previews_remain_visible() {
    let mut failures = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for (page, front, (left, top, pane_width, pane_height)) in [
            (Page::Skirmish, true, (644, 37, 145, 113)),
            (Page::ChooseMap, true, (643, 37, 146, 114)),
            (Page::Loading, true, PREVIEW),
            (Page::Loading, false, PREVIEW),
        ] {
            let mut state = state();
            state.page = page;
            state.front = front;
            let layout = Layout::for_state(&state, width, height);
            let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
            for (sw, sh) in [(1, 640), (640, 1)] {
                let mut map = tiny_preview();
                map.width = sw;
                map.height = sh;
                map.rgba = [255, 0, 255, 255].repeat((sw * sh) as usize);
                let mut frame = vec![0; (width * height * 4) as usize];
                if state.page == Page::Loading {
                    draw(
                        &mut frame,
                        width,
                        height,
                        &Art::default(),
                        &state,
                        Some(&map),
                        (-1.0, -1.0),
                    );
                } else {
                    crate::frontend::draw(
                        &mut frame,
                        width,
                        height,
                        &crate::frontend::Art::default(),
                        crate::frontend::Scene {
                            state: &state,
                            movie: None,
                            preview: Some(&map),
                            phase: 0,
                            cursor: (-1.0, -1.0),
                        },
                    );
                }
                if let Some(out) = std::env::var_os("OPENYR_NARROW_PREVIEW_PROOF")
                    .filter(|_| width == 640 && state.page == Page::Loading && front && sh == 1)
                {
                    std::fs::write(
                        std::path::PathBuf::from(out).join("narrow-preview.png"),
                        yr_render::png::encode_rgba(width, height, &frame),
                    )
                    .unwrap();
                }
                let paint: Vec<_> = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, pixel)| **pixel == [248, 0, 248, 255])
                    .map(|(at, _)| (at % width as usize, at / width as usize))
                    .collect();
                let x_range = edge(left)..edge(left + pane_width);
                let y_range = edge(top)..edge(top + pane_height);
                assert!(paint
                    .iter()
                    .all(|(x, y)| x_range.contains(x) && y_range.contains(y)));
                if let Some(&(x, y)) = paint.first() {
                    let (minor_center, minor, major, major_expected) = if sw == 1 {
                        (
                            edge(left + pane_width / 2),
                            x,
                            paint.last().unwrap().1 - y + 1,
                            y_range.len(),
                        )
                    } else {
                        (
                            edge(top + pane_height / 2),
                            y,
                            paint.last().unwrap().0 - x + 1,
                            x_range.len(),
                        )
                    };
                    assert!(minor.abs_diff(minor_center) <= 1);
                    assert!(major.abs_diff(major_expected) <= 1);
                    assert!((major..=2 * major).contains(&paint.len()));
                } else {
                    failures.push((width, height, format!("{:?}", state.page), front, sw, sh));
                }
                println!(
                    "{:?}, front={front}, {width}x{height}, {sw}x{sh} source: {} visible pixels",
                    state.page,
                    paint.len()
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "valid thumbnails disappeared: {failures:?}"
    );
}

#[test]
fn loading_cancel_names_both_keyboard_shortcuts() {
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        &Art::default(),
        &state(),
        None,
        (-1.0, -1.0),
    );
    let mut expected = [0; 144 * 8 * 4];
    let mut canvas = Canvas {
        frame: &mut expected,
        width: 144,
        height: 8,
        face: Typeface(None),
    };
    canvas.rect((0, 0), (144, 8), [0, 8, 24, 255]);
    canvas.text((0, 0), "Cancel (Esc/Enter)", FALLBACK_CAPTION, 18);
    for (row, expected_row) in expected.as_chunks::<{ 144 * 4 }>().0.iter().enumerate() {
        let start = ((573 + row) * 800 + 24) * 4;
        assert!(
            &frame[start..start + expected_row.len()] == expected_row,
            "the loading Cancel label should show both shortcuts"
        );
    }
}

#[test]
fn loading_cancel_hit_matches_the_visible_control_on_front_and_pause_surfaces() {
    let art = Art::default();
    let mut state = state();
    for front in [false, true] {
        state.front = front;
        for (width, height) in [(1, 1), (400, 300), (640, 480), (800, 600), (1280, 800)] {
            let mut frame = vec![17; (width * height * 4) as usize];
            draw(&mut frame, width, height, &art, &state, None, (-1.0, -1.0));
            assert!(frame.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
            let layout = Layout::for_state(&state, width, height);
            let (x, y, w, h) = layout.button(0, Button::Back);
            assert_eq!((x, y, w, h), (16, 568, 160, 25));
            let position = (
                layout.origin.0 + f64::from(x + 12) * layout.scale,
                layout.origin.1 + f64::from(y + 12) * layout.scale,
            );
            assert_eq!(layout.hit(&state, position), Some(Button::Back));
            assert_eq!(layout.hit(&state, (-1.0, -1.0)), None);
        }
    }
    let mut invalid = [23; 3];
    draw(&mut invalid, 800, 600, &art, &state, None, (-1.0, -1.0));
    assert_eq!(invalid, [23; 3]);
    draw(&mut [], 0, 0, &art, &state, None, (-1.0, -1.0));
}

#[test]
fn retail_loading_preserves_the_stock_country_map_and_uses_the_selected_preview() {
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    assert!(
        art.backgrounds.len() == Country::ALL.len(),
        "retail country artwork should load"
    );
    let mut state = state();
    let proof = std::env::var_os("OPENYR_LOADING_PROOF").map(std::path::PathBuf::from);
    let mut preview_hashes = Vec::new();
    for map in ["EB1.MMX", "XMP29U2.MAP"] {
        let preview = crate::frontend::load_preview(directory.to_str().unwrap(), map, 1).unwrap();
        state.loading.map_name = map.into();
        state.loading.name = map.into();
        let mut frame = vec![0; 800 * 600 * 4];
        for stage in [LoadStage::Session, LoadStage::Terrain, LoadStage::Artwork] {
            state.loading.stage = stage;
            draw(
                &mut frame,
                800,
                600,
                &art,
                &state,
                Some(&preview),
                (-1.0, -1.0),
            );
            // Independent receipt: raw 802-byte SHP rows, source MPLSU.PAL,
            // RGB565 output. This is a source-art check, not original runtime parity.
            let country = hash(&frame, (450, 32, 316, 268));
            assert_eq!(country, 0x12a2489dceca70f1);
            if let Some(proof) = &proof {
                std::fs::create_dir_all(proof).unwrap();
                std::fs::write(
                    proof.join(format!("loading-{map}-{stage:?}.png")),
                    yr_render::png::encode_rgba(800, 600, &frame),
                )
                .unwrap();
            }
        }
        preview_hashes.push(hash(&frame, PREVIEW));
    }
    assert_ne!(
        preview_hashes[0], preview_hashes[1],
        "the chosen map changes the loading thumbnail"
    );
}

fn hash(frame: &[u8], rect: (i32, i32, i32, i32)) -> u64 {
    let mut hash = 0xcbf29ce484222325;
    for y in rect.1..rect.1 + rect.3 {
        for x in rect.0..rect.0 + rect.2 {
            for byte in &frame[((y * 800 + x) * 4) as usize..((y * 800 + x) * 4 + 4) as usize] {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
            }
        }
    }
    hash
}

#[test]
fn retail_country_choices_preserve_each_source_map_and_selected_bar_color() {
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    assert_eq!(
        art.backgrounds.len(),
        Country::ALL.len(),
        "retail country artwork should load"
    );
    let rules =
        yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    assert_eq!(
        art.captions[0],
        yr_render::named_color(&rules, "AlliedLoad")
    );
    assert_eq!(
        art.captions[1],
        yr_render::named_color(&rules, "SovietLoad")
    );
    assert_eq!(art.captions[2], [255, 20, 20]);
    let mut state = state();
    state.loading.config.players[0].name = "Johnny".into();
    state.loading.config.players[0].color = 6;
    for country in Country::ALL {
        state.loading.config.players[0].country = country;
        assert!(
            art.strings
                .as_ref()
                .unwrap()
                .get(&format!("Name:{}", country.id()))
                .is_some(),
            "{country:?} name"
        );
        assert!(
            art.strings
                .as_ref()
                .unwrap()
                .get(&format!("LoadBrief:{}", country.brief()))
                .is_some(),
            "{country:?} brief"
        );
        let (shp, pal) = country.loading_art();
        let bytes = fs.read(shp).unwrap();
        let palette = fs.read(pal).unwrap();
        assert_eq!(bytes.len(), 481232);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(&mut frame, 800, 600, &art, &state, None, (-1.0, -1.0));
        // Independent compression-2 row traversal, without the SHP decoder.
        for y in 32..300usize {
            let row = &bytes[32 + y * 802..32 + (y + 1) * 802];
            assert_eq!(u16::from_le_bytes(row[..2].try_into().unwrap()), 802);
            for x in 450..766usize {
                let index = usize::from(row[2 + x]);
                let rgb: [u8; 3] = std::array::from_fn(|c| {
                    let v = if index == 0 {
                        0
                    } else {
                        palette[3 * index + c]
                    };
                    ((v << 2) | (v >> 4)) & [248, 252, 248][c]
                });
                let at = (y * 800 + x) * 4;
                assert_eq!(&frame[at..at + 3], &rgb, "{country:?} {x},{y}");
            }
        }
        let rgb = art.colors[6];
        let at = (329 * 800 + 21) * 4;
        assert_eq!(
            &frame[at..at + 4],
            &[rgb[0] & 248, rgb[1] & 252, rgb[2] & 248, 255]
        );
        assert_eq!(art.flags.len(), Country::ALL.len());
        assert!(art
            .strings
            .as_ref()
            .unwrap()
            .get(&format!("Name:{}", country.specialty()))
            .is_some());
        if let Some(out) = std::env::var_os("OPENYR_LOADING_PROOF") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("country-{country:?}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
    }
}

#[test]
fn long_loading_names_keep_the_distinguishing_suffix() {
    let art = Art::default();
    let mut state = state();
    state.loading.map_name.clear();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |state: &State| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(&mut frame, width, height, &art, state, None, (-1.0, -1.0));
            frame
        };
        let mut previous = None;
        for id in ['A', 'B'] {
            state.loading.name = format!("Evening checkpoint for an Allied skirmish {id}");
            let visible = render(&state);
            if width == 800 {
                if let Some(out) = std::env::var_os("OPENYR_LOADING_NAME_PROOF") {
                    let out = std::path::PathBuf::from(out);
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(
                        out.join(format!("checkpoint-{id}.png")),
                        yr_render::png::encode_rgba(width, height, &visible),
                    )
                    .unwrap();
                }
            }
            // At eight pixels per fallback glyph, the caption fits 33 glyphs.
            state.loading.name = format!("..kpoint for an Allied skirmish {id}");
            let expected = render(&state);
            assert!(
                visible == expected,
                "{width}x{height} checkpoint {id} must show its suffix"
            );
            if let Some(previous) = previous {
                assert!(visible != previous, "checkpoint labels must differ");
            }
            previous = Some(visible);
        }

        state.loading.name = format!("{}A", "X".repeat(10_000));
        let oversized = render(&state);
        state.loading.name = format!("..{}A", "X".repeat(30));
        assert!(
            oversized == render(&state),
            "retain the end of an oversized name"
        );
    }
}

#[test]
fn unresolved_saved_identity_does_not_show_the_previous_country_or_names() {
    let mut art = Art::default();
    art.backgrounds.push((
        Country::America,
        Image {
            width: 800,
            height: 600,
            pixels: [255, 0, 0, 255].repeat(800 * 600),
        },
    ));
    let mut state = state();
    state.loading.map_name.clear();
    let mut frame = vec![0; 800 * 600 * 4];
    draw(&mut frame, 800, 600, &art, &state, None, (-1.0, -1.0));
    assert_eq!(
        &frame[(90 * 800 + 24) * 4..(90 * 800 + 24) * 4 + 4],
        &[0, 8, 24, 255]
    );
    assert_eq!(
        &frame[(506 * 800 + 24) * 4..(506 * 800 + 24) * 4 + 4],
        &[0, 8, 24, 255]
    );
    assert_eq!(
        &frame[(32 * 800 + 450) * 4..(32 * 800 + 450) * 4 + 4],
        &[0, 8, 24, 255]
    );
}

#[test]
fn retail_loading_glyph_masks_and_badge_match_public_original_capture() {
    let directory = retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let fs = AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    // The published reference draws the Yuri plate directly. Selectable
    // Yuri matches use the same files through Country::loading_art.
    let background = decode_background(
        fs.read("LS800YURI.SHP").expect("missing LS800YURI.SHP"),
        fs.read("MPYLS.PAL").unwrap(),
    )
    .unwrap();
    let flag = decode_flag(PcxImage::parse(fs.read("YRII.PCX").unwrap()).unwrap()).unwrap();
    let strings = art.strings.as_ref().unwrap();
    let mut pixels = vec![0; 800 * 600 * 4];
    let mut canvas = Canvas {
        frame: &mut pixels,
        width: 800,
        height: 600,
        face: Typeface(art.font.as_ref()),
    };
    canvas.image((0, 0), &background);
    let caption = [255, 20, 20, 255];
    text(
        &mut canvas,
        (20, 300),
        390,
        strings.get("GUI:LoadingEx").unwrap(),
        caption,
    );
    details(
        &mut canvas,
        strings.get("Name:yuri").unwrap(),
        strings.get("LoadBrief:YuriCountry").unwrap(),
        strings.get("Name:YuriCountry").unwrap(),
        [0, 0, 0, 255],
        caption,
    );
    client(
        &mut canvas,
        Some(&flag),
        "New Player",
        [58, 210, 41, 255],
        1,
        1,
    );
    // Independent masks from CodeWeavers' 800x600 original-game PNG. Both
    // sides are normalized to RGB565 high bits; the source file stays external.
    for (rect, color, count, expected) in [
        ((20, 300, 51, 17), [248, 20, 16], 201, 0x02c7db9ea5a9d8f8u64),
        ((20, 90, 23, 16), [0, 0, 0], 119, 0x090493d155a000a8),
        ((20, 160, 400, 34), [248, 20, 16], 2854, 0xfa9a01cc55233b1f),
        ((714, 307, 30, 21), [248, 20, 16], 89, 0x100784c427d8e6e8),
        ((174, 326, 69, 17), [56, 208, 40], 306, 0x9d2610e8fffc7d69),
    ] {
        let mut hash = 0xcbf29ce484222325u64;
        let mut actual = 0;
        for y in rect.1..rect.1 + rect.3 {
            for x in rect.0..rect.0 + rect.2 {
                let at = (y * 800 + x) * 4;
                let matches = (0..3).all(|c| pixels[at + c] & [248, 252, 248][c] == color[c]);
                actual += usize::from(matches);
                hash = (hash ^ u64::from(matches)).wrapping_mul(0x100000001b3);
            }
        }
        assert_eq!(
            (actual, hash),
            (count, expected),
            "original glyph mask {rect:?}"
        );
    }
    let mut badge_hash = 0xcbf29ce484222325u64;
    for (i, pixel) in flag.pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] == 0 {
            continue;
        }
        let at = (((323 + i / 47) * 800) + 117 + i % 47) * 4;
        assert_eq!(&pixels[at..at + 4], pixel);
        for (value, mask) in pixels[at..at + 4].iter().zip([248, 252, 248, 255]) {
            badge_hash = (badge_hash ^ u64::from(value & mask)).wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(
        badge_hash, 0x04c633e7d9bfb83d,
        "original non-magenta badge pixels"
    );
    if let Some(out) = std::env::var_os("OPENYR_LOADING_PROOF") {
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            std::path::PathBuf::from(out).join("shared-layout-yuri-reference.png"),
            yr_render::png::encode_rgba(800, 600, &pixels),
        )
        .unwrap();
    }
}

#[test]
fn loading_briefing_wraps_an_unbroken_translation() {
    let state = state();
    let render = |brief: String| {
        let art = Art {
            strings: Some(CsfFile {
                version: 3,
                entries: vec![yr_formats::CsfEntry {
                    label: "LoadBrief:USA".into(),
                    value: Some(brief),
                    sound: None,
                }],
            }),
            ..Art::default()
        };
        let mut frame = vec![0; 800 * 600 * 4];
        draw(&mut frame, 800, 600, &art, &state, None, (-1.0, -1.0));
        frame
    };
    let first = "A".repeat(50);
    let second = "B".repeat(50);
    let tail = format!("{} Begin here", "C".repeat(30));
    let visible = render(format!("{first}{second}{tail}"));
    if let Some(out) = std::env::var_os("OPENYR_BRIEF_WRAP_PROOF") {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join("briefing.png"),
            yr_render::png::encode_rgba(800, 600, &visible),
        )
        .unwrap();
    }
    let mut expected = render(String::new());
    let mut canvas = Canvas {
        frame: &mut expected,
        width: 800,
        height: 600,
        face: Typeface(None),
    };
    for (row, line) in [&first, &second, &tail].into_iter().enumerate() {
        canvas.text(
            (20, 158 + row as i32 * 17),
            line,
            FALLBACK_CAPTION,
            line.len(),
        );
    }
    assert!(
        visible == expected,
        "all three rows must reach the loading frame"
    );
}

#[test]
fn long_briefs_missing_flags_and_client_progress_remain_bounded() {
    let face = Typeface(None);
    assert_eq!(wrap(face, "One  two\nthree", 64), ["One two", "three"]);
    assert_eq!(
        wrap(face, "\u{e9}\u{e9}\u{e9}\u{e9} Go", 24),
        ["\u{e9}\u{e9}\u{e9}", "\u{e9}", "Go"]
    );
    let lines = wrap(face, &"word ".repeat(10_000), 100);
    assert!(lines.len() <= 4 && lines.iter().all(|s| face.width(s) <= 100));
    assert!(decode_flag(PcxImage {
        width: 1,
        height: 1,
        pixels: yr_formats::PcxPixels::Rgb(vec![0; 3])
    })
    .is_none());
    let mut pixels = vec![0; 800 * 600 * 4];
    let mut canvas = Canvas {
        frame: &mut pixels,
        width: 800,
        height: 600,
        face,
    };
    client(&mut canvas, None, "Player", [255, 0, 0, 255], i32::MAX, 1);
    assert_eq!(
        &pixels[(331 * 800 + 104) * 4..(331 * 800 + 104) * 4 + 4],
        &[180, 0, 0, 255]
    );
    assert_eq!(
        &pixels[(331 * 800 + 105) * 4..(331 * 800 + 105) * 4 + 4],
        &[0, 0, 0, 255]
    );
}
