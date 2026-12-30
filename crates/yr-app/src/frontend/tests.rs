use super::*;
use crate::menu::{Button, Effect, Layout, Page, State};
use crate::retail_directory;

#[test]
fn front_controls_advertise_the_available_game_data_route() {
    use crate::sidebar::{text::Typeface, Canvas};

    let mac = cfg!(target_os = "macos");
    let mut state = State {
        front: true,
        page: Page::Controls,
        ..Default::default()
    };
    let buttons = state.buttons();
    let index = buttons
        .iter()
        .position(|&(button, _)| button == Button::Folder)
        .unwrap();
    let enabled = buttons[index].1;
    let mut reference = vec![0; 800 * 600 * 4];
    Canvas {
        frame: &mut reference,
        width: 800,
        height: 600,
        face: Typeface(None),
    }
    .text(
        (32, 160),
        if mac {
            "Choose the game data folder through macOS."
        } else {
            "Set OPENYR_GAMEDIR before launch to use another folder."
        },
        [216, 232, 240, 255],
        64,
    );

    let mut mismatches = Vec::new();
    for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
        let layout = Layout::for_state(&state, width, height);
        let (x, y, w, h) = layout.button(index, Button::Folder);
        let point = (
            layout.origin.0 + f64::from(x + w / 2) * layout.scale,
            layout.origin.1 + f64::from(y + h / 2) * layout.scale,
        );
        let cursor = (-1.0, -1.0);
        let mut frame = vec![0; (width * height * 4) as usize];
        draw(
            &mut frame,
            width,
            height,
            &Art::default(),
            Scene {
                state: &state,
                movie: None,
                preview: None,
                phase: 0,
                cursor,
            },
        );
        let different = frame
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|&(i, pixel)| {
                let pos = ((i as u32 % width) as f64, (i as u32 / width) as f64);
                layout.local(pos).is_some_and(|(x, y)| {
                    (32..600).contains(&x)
                        && (160..172).contains(&y)
                        && ((pixel == &[216, 232, 240, 255])
                            != (reference[((y * 800 + x) * 4) as usize] != 0))
                })
            })
            .count();
        let hit = layout.hit(&state, point);
        println!("{width}x{height}: folder enabled={enabled}, hit={hit:?}, mismatched hint pixels={different}");
        if enabled != mac || hit != mac.then_some(Button::Folder) || different != 0 {
            mismatches.push((width, height, enabled, hit, different));
        }
        if width == 640 {
            if let Some(out) = std::env::var_os("OPENYR_FOLDER_ROUTE_PROOF") {
                let out = std::path::PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join("front-controls.png"),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
    state.focus = index - 1;
    state.navigate(1);
    assert_eq!(
        state.buttons()[state.focus].0,
        if mac { Button::Folder } else { Button::Back }
    );
    let effect = state.activate(Button::Folder);
    assert_eq!(matches!(effect, Effect::ChooseFolder), mac);
    assert_eq!(state.page, Page::Controls);
}

#[test]
fn battle_preview_errors_use_a_face_that_fits_both_reasons() {
    let mut state = State {
        front: true,
        page: Page::ChooseMap,
        ..Default::default()
    };
    state.maps.error = Some(
        "Could not render terrain: unknown theater UNKNOWN. Invalid map thumbnail (bad value in PreviewPack)".into(),
    );
    let tall = authored_menu_font(32);
    let fallback_art = Art::default();
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |state: &State, art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let changed = |a: &[u8], b: &[u8]| {
            let a = a.as_chunks::<4>().0;
            let b = b.as_chunks::<4>().0;
            (edge(492)..edge(568))
                .map(|y| {
                    let row = y * width as usize;
                    let span = row + edge(116)..row + edge(535);
                    a[span.clone()]
                        .iter()
                        .zip(&b[span])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let mut short = state.clone();
        short.maps.error = Some("Unknown theater".into());
        assert!(changed(&render(&short, &tall), &render(&short, &fallback_art)) > 0);
        let visible = render(&state, &tall);
        if let Some(out) =
            std::env::var_os("OPENYR_CHOOSER_ERROR_FONT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("chooser-errors.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        let pixels = changed(&visible, &render(&state, &fallback_art));
        println!("Battle chooser {width}x{height}, phase 0: {pixels} diagnostic pixels differ from fallback");
        differences.push(pixels);
    }
    assert_eq!(
        differences, [0; 2],
        "the fallback fits both failure reasons"
    );
}

#[test]
fn front_shell_hover_reveals_buttons_during_transitions() {
    use crate::{menu::ShellTransition, sidebar::art::Image};

    let mut state = State {
        front: true,
        page: Page::Main,
        ..Default::default()
    };
    let old_rows = state.shell_rows();
    state.set(Page::Options);
    let transition = ShellTransition::new(0, old_rows, state.shell_rows());
    let art = Art {
        buttons: (0..17)
            .map(|phase| {
                let color = match phase {
                    2 => [96, 24, 8, 255],
                    3 => [160, 40, 8, 255],
                    4 => [208, 60, 8, 255],
                    _ => [32 + phase * 8, 60, 72, 255],
                };
                Image {
                    width: 156,
                    height: 42,
                    pixels: color.repeat(156 * 42),
                }
            })
            .collect(),
        ..Art::default()
    };
    let mut mismatches = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let point = |x, y| (f64::from(x) * layout.scale, f64::from(y) * layout.scale);
        let keyboard = point(660, 210);
        let network = point(660, 252);
        assert_eq!(layout.hit(&state, keyboard), Some(Button::Keyboard));
        assert_eq!(layout.hit(&state, network), None);
        let render = |state: &State, phase, cursor| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state,
                    movie: None,
                    preview: None,
                    phase,
                    cursor,
                },
            );
            frame
        };
        let same_row = |a: &[u8], b: &[u8], y| {
            (edge(y)..edge(y + 42)).all(|row| {
                let start = (row * width as usize + edge(644)) * 4;
                let end = (row * width as usize + edge(800)) * 4;
                a[start..end] == b[start..end]
            })
        };
        let normal_hover = render(&state, 0, keyboard);
        let mut moving = state.clone();
        moving.transition = Some(transition.clone());
        for phase in [0, 6, 11] {
            let idle = render(&moving, phase, (-1.0, -1.0));
            let hovered = render(&moving, phase, keyboard);
            let disabled = render(&moving, phase, network);
            assert!(!same_row(&idle, &normal_hover, 199));
            assert!(same_row(&hovered, &idle, 325), "outgoing row keeps moving");
            assert!(same_row(&disabled, &idle, 241), "disabled row keeps moving");
            if let Some(out) =
                std::env::var_os("OPENYR_SHELL_HOVER_PROOF").filter(|_| width == 800 && phase == 6)
            {
                std::fs::write(
                    std::path::PathBuf::from(out).join("shell-hover.png"),
                    yr_render::png::encode_rgba(width, height, &hovered),
                )
                .unwrap();
            }
            let matches = same_row(&hovered, &normal_hover, 199);
            println!(
                "{width}x{height}, phase {phase}: moving Keyboard matches normal hover {matches}"
            );
            if !matches {
                mismatches.push((width, height, phase));
            }
        }
        assert!(same_row(&render(&moving, 12, keyboard), &normal_hover, 199));
    }
    assert!(
        mismatches.is_empty(),
        "missing hover feedback: {mismatches:?}"
    );
}

#[test]
fn front_shell_active_buttons_use_the_backdrop_during_transitions() {
    use crate::{menu::ShellTransition, sidebar::art::Image};

    let mut state = State {
        front: true,
        page: Page::Main,
        ..Default::default()
    };
    let old_rows = state.shell_rows();
    state.set(Page::Options);
    let transition = ShellTransition::new(0, old_rows, state.shell_rows());
    let art = Art {
        buttons: (0..17)
            .map(|phase| {
                let color = match phase {
                    2 => [96, 24, 8, 255],
                    3 => [160, 40, 8, 255],
                    4 => [208, 60, 8, 255],
                    _ => [48, 128, 160, 255],
                };
                let pixels = (0..156 * 42)
                    .flat_map(|index| {
                        let (x, y) = (index % 156, index / 156);
                        if phase <= 4 && !((8..148).contains(&x) && (5..37).contains(&y)) {
                            [0; 4]
                        } else {
                            color
                        }
                    })
                    .collect();
                Image {
                    width: 156,
                    height: 42,
                    pixels,
                }
            })
            .collect(),
        button_back: Some(Image {
            width: 168,
            height: 42,
            pixels: [16, 24, 32, 255].repeat(168 * 42),
        }),
        ..Art::default()
    };
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let hover = (660.0 * layout.scale, 210.0 * layout.scale);
        let off = (-1.0, -1.0);
        assert_eq!(layout.hit(&state, hover), Some(Button::Keyboard));
        for (cursor, pressed, keyboard_focus) in [
            (hover, None, false),
            (hover, Some(Button::Keyboard), false),
            (off, None, true),
        ] {
            let render = |animated: bool| {
                let mut state = state.clone();
                state.pressed = pressed;
                state.keyboard_focus = keyboard_focus;
                state.transition = animated.then(|| transition.clone());
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    &art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 6,
                        cursor,
                    },
                );
                frame
            };
            let animated = render(true);
            let steady = render(false);
            let row = (edge(199)..edge(241)).flat_map(|y| {
                let start = y * width as usize;
                start + edge(644)..start + edge(800)
            });
            let changed = row
                .filter(|&i| animated[i * 4..i * 4 + 4] != steady[i * 4..i * 4 + 4])
                .count();
            println!("{width}x{height}, pressed={pressed:?}, focus={keyboard_focus}: {changed} differed from the steady button");
            differences.push(changed);
            if let Some(out) = std::env::var_os("OPENYR_SHELL_TRANSPARENCY_PROOF")
                .filter(|_| width == 800 && cursor == hover && pressed.is_none())
            {
                std::fs::write(
                    std::path::PathBuf::from(out).join("shell-transparency.png"),
                    yr_render::png::encode_rgba(width, height, &animated),
                )
                .unwrap();
            }
        }
    }
    assert_eq!(
        differences, [0; 6],
        "the moving frame shows through the button"
    );
}

#[test]
fn front_shell_button_captions_clear_the_focus_underline() {
    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(29);
    let fallback_art = Art::default();
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let state = State {
            front: true,
            page: Page::Main,
            keyboard_focus: true,
            focus: 0,
            ..Default::default()
        };
        let layout = Layout::for_state(&state, width, height);
        assert_eq!(state.buttons()[0], (Button::SinglePlayer, true));
        let (x, y, w, h) = layout.button(0, Button::SinglePlayer);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let render = |art: &Art, keyboard_focus| {
            let mut state = state.clone();
            state.keyboard_focus = keyboard_focus;
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let changed = |a: &[u8], b: &[u8], top, bottom| {
            let a = a.as_chunks::<4>().0;
            let b = b.as_chunks::<4>().0;
            (edge(top)..edge(bottom))
                .map(|row| {
                    let start = row * width as usize;
                    let span = start + edge(x)..start + edge(x + w);
                    a[span.clone()]
                        .iter()
                        .zip(&b[span])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let fallback = render(&fallback_art, false);
        let visible = render(&tall, false);
        let fits = render(&fitting, false);
        let cue_top = y + h - 7;
        assert!(changed(&fits, &fallback, y, cue_top) > 0);
        assert_eq!(changed(&fits, &fallback, cue_top, y + h), 0);
        assert_eq!(changed(&fits, &render(&fitting, true), y, cue_top), 0);
        let focused = render(&tall, true);
        assert!(changed(&visible, &focused, cue_top, y + h) > 0);

        if let Some(out) =
            std::env::var_os("OPENYR_SHELL_BUTTON_CAPTION_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("shell-buttons.png"),
                yr_render::png::encode_rgba(width, height, &focused),
            )
            .unwrap();
        }
        let caption = changed(&visible, &fallback, y, cue_top);
        let strip = changed(&visible, &fallback, cue_top, y + h);
        println!("{width}x{height} Solo play: {caption} caption and {strip} underline-strip pixels differ from fallback");
        differences.push((caption, strip));
    }
    assert_eq!(
        differences,
        [(0, 0); 2],
        "tall button text reaches the focus strip"
    );
}

#[test]
fn front_shell_keeps_full_captions_when_a_wide_font_would_clip_them() {
    use crate::sidebar::text::Typeface;

    let assets = authored_font_assets_with_width(8, 32);
    let wide = Art::load(&assets);
    let fallback = Art::default();
    let face = Typeface(wide.font.as_ref());
    assert!(face.width("Confirm") > 144);
    assert!(face.width("Keep current") > 144);
    assert!(face.width("Exit") <= 144);

    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let mut state = State {
            front: true,
            page: Page::Main,
            keyboard_focus: true,
            focus: 5,
            ..Default::default()
        };
        let render = |art: &Art, state: &State| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let changed = |a: &[u8], b: &[u8], state: &State, index, button| {
            let layout = Layout::for_state(state, width, height);
            let (x, y, w, h) = layout.button(index, button);
            let edge = |at| (f64::from(at) * layout.scale).ceil() as usize;
            (edge(y)..edge(y + h))
                .flat_map(|row| {
                    let start = row * width as usize;
                    start + edge(x)..start + edge(x + w)
                })
                .filter(|&i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4])
                .count()
        };
        assert!(
            changed(
                &render(&wide, &state),
                &render(&fallback, &state),
                &state,
                5,
                Button::Quit,
            ) > 0,
            "a fitting Exit caption should use the supplied bitmap"
        );

        state.set(Page::Exit);
        state.keyboard_focus = true;
        let visible = render(&wide, &state);
        let expected = render(&fallback, &state);
        let confirm = changed(&visible, &expected, &state, 0, Button::Accept);
        let keep = changed(&visible, &expected, &state, 1, Button::Decline);
        println!("{width}x{height}, Exit phase 0: {confirm} Confirm and {keep} Keep current pixels differ from the full captions");
        differences.push((confirm, keep));

        if let Some(out) = std::env::var_os("OPENYR_WIDE_SHELL_PROOF").filter(|_| width == 640) {
            let out = std::path::PathBuf::from(out);
            std::fs::write(out.join("GAME.FNT"), assets.read("GAME.FNT").unwrap()).unwrap();
            std::fs::write(
                out.join("exit.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
    }
    assert_eq!(differences, [(0, 0); 2], "Exit captions were clipped");
}

#[test]
fn wide_bitmap_fonts_keep_map_titles_visible_in_chooser_and_setup() {
    use crate::menu::maps::{MapChoice, ROW_HEIGHT};

    let names = [
        ("NORTH.MAP", "Border Crossing Allied Training Annex North"),
        ("SOUTH.MAP", "Border Crossing Allied Training Annex South"),
        ("HQ.MAP", "HQ"),
    ];
    let assets = authored_font_assets_with_width(8, 64);
    let wide = Art::load(&assets);
    let fallback = Art::default();
    let mut state = State {
        front: true,
        page: Page::ChooseMap,
        ..Default::default()
    };
    state.maps.entries = names
        .iter()
        .map(|&(asset, title)| MapChoice {
            asset: asset.into(),
            title: title.into(),
        })
        .collect();
    state.maps.ready = Some(0);
    let mut mismatches = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let mut state = state.clone();
        let layout = Layout::for_state(&state, width, height);
        let edge = |at| (f64::from(at) * layout.scale).ceil() as usize;
        let render = |art: &Art, state: &State| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let label_pixels = |frame: &[u8], (x, y, w, h)| {
            (edge(y)..edge(y + h))
                .flat_map(|row| {
                    let start = row * width as usize;
                    start + edge(x)..start + edge(x + w)
                })
                .map(|i| frame[i * 4..i * 4 + 4] == [248, 252, 0, 255])
                .collect::<Vec<_>>()
        };
        let changed = |visible: &[bool], expected: &[bool]| {
            assert!(expected.iter().any(|&ink| ink), "reference title is blank");
            visible.iter().zip(expected).filter(|(a, b)| a != b).count()
        };
        let chooser = render(&wide, &state);
        let reference = render(&fallback, &state);
        let proof = std::env::var_os("OPENYR_WIDE_MAP_TITLES_PROOF")
            .filter(|_| width == 640)
            .map(std::path::PathBuf::from);
        for (row, (asset, _)) in names.into_iter().enumerate() {
            let rect = (341, 128 + row as i32 * ROW_HEIGHT, 171, ROW_HEIGHT);
            let actual = label_pixels(&chooser, rect);
            let expected = label_pixels(&reference, rect);
            let diff = changed(&actual, &expected);
            println!(
                "{width}x{height} chooser {asset}: {diff} caption pixels differ from fallback"
            );
            if row == 2 {
                assert!(
                    diff > 0 && actual.iter().any(|&ink| ink),
                    "HQ should keep its bitmap"
                );
            } else {
                mismatches.push(diff);
            }
        }

        state.set(Page::Skirmish);
        let mut expected_labels = Vec::new();
        for (asset, _) in names.into_iter().take(2) {
            state.map_name = asset.into();
            let visible = render(&wide, &state);
            let rect = (650, 189, 136, 22);
            let expected = label_pixels(&render(&fallback, &state), rect);
            let diff = changed(&label_pixels(&visible, rect), &expected);
            println!("{width}x{height} setup {asset}: {diff} caption pixels differ from fallback");
            mismatches.push(diff);
            expected_labels.push(expected);
            if let Some(out) = proof.as_ref().filter(|_| asset == "SOUTH.MAP") {
                std::fs::write(
                    out.join("setup.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
        }
        assert_ne!(expected_labels[0], expected_labels[1]);

        if let Some(out) = proof {
            std::fs::write(out.join("GAME.FNT"), assets.read("GAME.FNT").unwrap()).unwrap();
            std::fs::write(
                out.join("chooser.png"),
                yr_render::png::encode_rgba(width, height, &chooser),
            )
            .unwrap();
        }
    }
    assert_eq!(mismatches, [0; 8], "wide bitmap left map captions blank");
}

#[test]
fn wide_front_fonts_keep_preview_loading_messages_readable() {
    use crate::menu::{maps::MapChoice, LoadStage};

    let assets = authored_font_assets_with_width(8, 64);
    let wide = Art::load(&assets);
    let narrow = authored_menu_font(8);
    let fallback = Art::default();
    let mut state = State {
        front: true,
        page: Page::Loading,
        ..Default::default()
    };
    state.loading.name = "HQ".into();
    state.loading.stage = LoadStage::Preview;
    state.maps.entries.push(MapChoice {
        asset: "HQ.MAP".into(),
        title: "HQ".into(),
    });

    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for (page, regions, filename) in [
            (
                Page::Loading,
                &[
                    ("stage", (0, 168, 632, 32)),
                    ("cancellation hint", (0, 248, 632, 32)),
                    ("footer", (0, 578, 620, 22)),
                ][..],
                "loading.png",
            ),
            (
                Page::ChooseMap,
                &[("chooser progress", (0, 492, 800, 32))][..],
                "chooser.png",
            ),
        ] {
            state.set(page);
            let layout = Layout::for_state(&state, width, height);
            let edge = |at| (f64::from(at) * layout.scale).ceil() as usize;
            let render = |art: &Art| {
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                frame
            };
            let visible = render(&wide);
            let expected = render(&fallback);
            let fitting = render(&narrow);
            let changed = |a: &[u8], b: &[u8], (x, y, w, h)| {
                (edge(y)..edge(y + h))
                    .flat_map(|row| {
                        let start = row * width as usize;
                        start + edge(x)..start + edge(x + w)
                    })
                    .filter(|&i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4])
                    .count()
            };
            for &(label, rect) in regions {
                assert!(
                    changed(&fitting, &expected, rect) > 0,
                    "{label} lost its fitting bitmap"
                );
                let pixels = changed(&visible, &expected, rect);
                println!("{width}x{height} {label} at phase 0: {pixels} pixels differ from the complete message");
                differences.push(pixels);
            }
            if let Some(out) =
                std::env::var_os("OPENYR_WIDE_PREVIEW_MESSAGES_PROOF").filter(|_| width == 640)
            {
                let out = std::path::PathBuf::from(out);
                std::fs::write(out.join("GAME.FNT"), assets.read("GAME.FNT").unwrap()).unwrap();
                std::fs::write(
                    out.join(filename),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
        }
    }
    assert_eq!(
        differences, [0; 8],
        "preview messages were clipped or overflowed"
    );
}

#[test]
fn front_preview_labels_cancellation_for_mouse_and_keyboard() {
    use crate::menu::LoadStage;
    use crate::sidebar::{text::Typeface, Canvas};
    use yr_formats::{CsfEntry, CsfFile};

    let face = Typeface(None);
    let hint = "Escape or Enter cancels loading.";
    let mut expected_hint = vec![0; 800 * 600 * 4];
    Canvas {
        frame: &mut expected_hint,
        width: 800,
        height: 600,
        face,
    }
    .text(
        (316 - face.width(hint) / 2, 248),
        hint,
        [216, 232, 240, 255],
        64,
    );
    let authored = Art {
        strings: Some(CsfFile {
            version: 3,
            entries: [("GUI:Back", "Go back"), ("GUI:Cancel", "Stop preview")]
                .into_iter()
                .map(|(key, value)| CsfEntry {
                    label: key.into(),
                    value: Some(value.into()),
                    sound: None,
                })
                .collect(),
        }),
        ..Art::default()
    };
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for (localization, art) in [("fallback", &Art::default()), ("authored", &authored)] {
            let render = |page| {
                let mut state = State {
                    front: true,
                    page,
                    ..Default::default()
                };
                state.loading.stage = LoadStage::Preview;
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                (frame, state)
            };
            let (visible, state) = render(Page::Loading);
            let (chooser, _) = render(Page::ChooseMap);
            let layout = Layout::for_state(&state, width, height);
            let (bx, by, bw, bh) = layout.button(0, Button::Back);
            let point = (
                layout.origin.0 + f64::from(bx + bw / 2) * layout.scale,
                layout.origin.1 + f64::from(by + bh / 2) * layout.scale,
            );
            assert_eq!(layout.hit(&state, point), Some(Button::Back));
            assert_eq!(state.clone().activate(Button::Back), Effect::CancelLoad);
            assert_eq!(state.clone().escape(), Effect::CancelLoad);
            let mut button_differences = 0;
            let mut hint_differences = 0;
            for (i, (actual, reference)) in visible
                .as_chunks::<4>()
                .0
                .iter()
                .zip(chooser.as_chunks::<4>().0)
                .enumerate()
            {
                let point = (f64::from(i as u32 % width), f64::from(i as u32 / width));
                let Some((x, y)) = layout.local(point) else {
                    continue;
                };
                if (bx..bx + bw).contains(&x) && (by..by + bh).contains(&y) {
                    button_differences += usize::from(actual != reference);
                }
                if (0..632).contains(&x) && (248..268).contains(&y) {
                    let at = ((y * 800 + x) * 4) as usize;
                    let ink = expected_hint[at + 3] != 0;
                    hint_differences += usize::from((actual == &[216, 232, 240, 255]) != ink);
                }
            }
            println!("{width}x{height} {localization}: {button_differences} Cancel label and {hint_differences} keyboard hint pixels differ");
            differences.push((button_differences, hint_differences));
            if let Some(out) = std::env::var_os("OPENYR_PREVIEW_CANCEL_LABEL_PROOF")
                .filter(|_| width == 640 && localization == "fallback")
            {
                let out = std::path::PathBuf::from(out);
                std::fs::write(
                    out.join("preview.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
                let (single_player, _) = render(Page::SinglePlayer);
                std::fs::write(
                    out.join("single-player.png"),
                    yr_render::png::encode_rgba(width, height, &single_player),
                )
                .unwrap();
            }
        }
    }
    assert_eq!(differences, [(0, 0); 4]);
}

#[test]
fn battle_chooser_highlights_the_resulting_skirmish_mode() {
    use crate::menu::{maps::MapChoice, setup::Field};

    let mut starts = [None; 8];
    starts[..3].copy_from_slice(&[Some((2, 2)), Some((8, 8)), Some((12, 12))]);
    let compatible = Preview {
        width: 1,
        height: 1,
        rgba: vec![64, 128, 64, 255],
        authored: true,
        setup: Default::default(),
        starts,
        free_for_all_starts: [true; 8],
        map_rect: (0, 0, 20, 20),
        local_rect: (0, 0, 20, 20),
        generated_start_pixels: [None; 8],
    };
    let mut blocked = compatible.free_for_all_starts;
    blocked[2] = false;
    let blocked = Preview {
        free_for_all_starts: blocked,
        rgba: compatible.rgba.clone(),
        ..compatible
    };
    let mut aliases = starts;
    aliases[2] = aliases[0];
    let aliased = Preview {
        starts: aliases,
        rgba: compatible.rgba.clone(),
        ..compatible
    };

    let mut state = State {
        front: true,
        page: Page::ChooseMap,
        ..Default::default()
    };
    state.maps.entries.push(MapChoice {
        asset: "AUTHOR.MAP".into(),
        title: "Authored map".into(),
    });
    state.setup.set_starts(&starts, [true; 8]);
    let art = Art::default();
    let mut mismatches = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        for (label, current, preview, expected) in [
            ("Battle on a compatible map", 0, Some(&compatible), 0),
            ("Free For All while loading", 1, None, 1),
            ("Free For All on a compatible map", 1, Some(&compatible), 1),
            ("Free For All with a blocked start", 1, Some(&blocked), 0),
            ("Free For All with aliased starts", 1, Some(&aliased), 0),
        ] {
            state.setup.set(Field::FreeForAll, current);
            state.maps.ready = preview.map(|_| 0);
            let mut resulting_setup = state.setup.clone();
            if let Some(preview) = preview {
                resulting_setup.set_starts(&preview.starts, preview.free_for_all_starts);
            }
            assert_eq!(resulting_setup.value(Field::FreeForAll), expected as i64);
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            let selected: Vec<_> = [137, 156, 175]
                .into_iter()
                .enumerate()
                .filter_map(|(row, y)| {
                    let start = (edge(y) * width as usize + edge(300)) * 4;
                    (frame[start..start + 4] == [248, 0, 0, 255]).then_some(row)
                })
                .collect();
            println!("{width}x{height}, {label}: highlighted {selected:?}, expected [{expected}]");
            if selected != [expected] {
                mismatches.push((width, height, label));
            }
            if let Some(out) = std::env::var_os("OPENYR_CHOOSER_MODE_PROOF").filter(|_| {
                width == 800 && current == 1 && label == "Free For All on a compatible map"
            }) {
                std::fs::write(
                    std::path::PathBuf::from(out).join("chooser-mode.png"),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "incorrect mode highlights: {mismatches:?}"
    );
}

#[test]
fn battle_chooser_headings_clear_both_list_borders() {
    let state = State {
        front: true,
        page: Page::ChooseMap,
        ..Default::default()
    };
    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(28);
    let fallback_art = Art::default();
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let fallback = render(&fallback_art);
        let changed = |frame: &[u8], (left, top, right, bottom)| {
            let pixels = frame.as_chunks::<4>().0;
            let reference = fallback.as_chunks::<4>().0;
            (edge(top)..edge(bottom))
                .map(|y| {
                    let row = y * width as usize;
                    let span = row + edge(left)..row + edge(right);
                    pixels[span.clone()]
                        .iter()
                        .zip(&reference[span])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let visible = render(&tall);
        let fits = render(&fitting);
        assert!(
            changed(&visible, (120, 33, 508, 65)) > 0,
            "the Select Engagement heading keeps the tall font"
        );
        if let Some(out) =
            std::env::var_os("OPENYR_CHOOSER_HEADING_HEIGHT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("chooser-headings.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        for (left, right) in [(115, 314), (337, 536)] {
            assert!(
                changed(&fits, (left, 98, right, 126)) > 0,
                "the fitting bitmap stays visible"
            );
            assert_eq!(
                changed(&fits, (left, 126, right, 134)),
                0,
                "the fitting bitmap clears the list"
            );
            let headings = changed(&visible, (left, 98, right, 126));
            let border = changed(&visible, (left, 126, right, 134));
            println!(
                "Battle chooser {width}x{height}, list at x={left}: {headings} heading and {border} list pixels differ from fallback"
            );
            differences.push((headings, border));
        }
    }
    assert_eq!(differences, [(0, 0); 4], "tall headings exceed their rows");
}

#[test]
fn skirmish_headings_stay_inside_their_columns() {
    use yr_formats::{CsfEntry, CsfFile};

    let state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let headings = [
        ("GUI:Players", "Player participant or computer name", 28),
        ("GUI:Side", "Country and faction selection", 16),
        ("GUI:Color", "Player color", 7),
        ("GUI:StartPosition", "Starting position", 6),
        ("GUI:Team", "Selected team", 10),
    ];
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |fit: bool| {
            let art = Art {
                strings: Some(CsfFile {
                    version: 3,
                    entries: headings
                        .into_iter()
                        .map(|(label, value, columns)| CsfEntry {
                            label: label.into(),
                            value: Some(if fit {
                                value.chars().take(columns).collect()
                            } else {
                                value.into()
                            }),
                            sound: None,
                        })
                        .collect(),
                }),
                ..Art::default()
            };
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let visible = render(false);
        if width == 800 {
            if let Some(out) = std::env::var_os("OPENYR_SETUP_HEADINGS_PROOF") {
                let out = std::path::PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    out.join("skirmish.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
        }
        assert!(
            visible == render(true),
            "{width}x{height} headings must fit independently"
        );
    }
}

#[test]
fn skirmish_country_and_color_choices_stay_readable() {
    use crate::menu::setup::{Field, POPUP_ROW_HEIGHT};

    let colors = [
        [224, 192, 16],
        [216, 48, 40],
        [48, 100, 224],
        [48, 176, 64],
        [224, 128, 24],
        [144, 48, 176],
        [16, 180, 180],
        [224, 72, 144],
    ];
    let mut wide = Art::load(&authored_font_assets_with_width(8, 64));
    wide.colors = colors;
    let mut fitting = authored_menu_font(8);
    fitting.colors = colors;
    let fallback = Art {
        colors,
        ..Art::default()
    };
    let proof = std::env::var_os("OPENYR_SKIRMISH_CHOICES_PROOF");
    let mut mismatches = Vec::new();

    for (width, height) in [(800, 600), (640, 480)] {
        for (name, field) in [("Country", Field::Country(0)), ("Color", Field::Color(0))] {
            let mut state = State {
                front: true,
                page: Page::Skirmish,
                keyboard_focus: true,
                ..Default::default()
            };
            state.setup.press(field, field.rect().0);
            let (left, top, popup_width, popup_height) = state.setup.popup_rect().unwrap();
            let layout = Layout::for_state(&state, width, height);
            let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
            let stride = width as usize * 4;
            let render_popup = |art: &Art| {
                let mut frame = vec![0; stride * height as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                (edge(top)..edge(top + popup_height))
                    .flat_map(|y| {
                        let row = y * stride;
                        frame[row + edge(left) * 4..row + edge(left + popup_width) * 4]
                            .iter()
                            .copied()
                    })
                    .collect::<Vec<_>>()
            };
            let actual = render_popup(&wide);
            let expected = render_popup(&fallback);
            assert!(render_popup(&fitting) != expected, "fitting {name} glyphs");
            let different = actual
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            println!("{width}x{height} {name}: {different} popup pixels differ");
            if different != 0 {
                mismatches.push((width, height, name, different));
            }

            if let Some(path) = proof.as_ref().filter(|_| width == 800 && name == "Color") {
                std::fs::write(
                    path,
                    yr_render::png::encode_rgba(popup_width as u32, popup_height as u32, &actual),
                )
                .unwrap();
            }

            if field == Field::Color(0) {
                assert!(!state.setup.available(field, 1));
                state
                    .setup
                    .popup_hit(Some((left + 10, top + POPUP_ROW_HEIGHT + 10)));
                assert_eq!(state.setup.popup.unwrap().selected, 0);
                assert_eq!(state.setup.value(field), 0);
            }
            assert!(state.setup.available(field, 3));
            let chosen = layout.local((
                (f64::from(left) + 10.5) * layout.scale,
                (f64::from(top + 3 * POPUP_ROW_HEIGHT) + 10.5) * layout.scale,
            ));
            state.setup.popup_hit(chosen);
            assert_eq!(state.setup.value(field), 3);
            assert!(state.setup.popup.is_none());
        }
    }
    assert!(
        mismatches.is_empty(),
        "wide popup labels were clipped: {mismatches:?}"
    );
}

#[test]
fn skirmish_participant_arrows_keep_to_their_fields() {
    use crate::menu::setup::{Field, POPUP_ROW_HEIGHT};

    let wide = Art::load(&authored_font_assets_with_width(8, 64));
    let fitting = authored_menu_font(12);
    let proof = std::env::var_os("OPENYR_PARTICIPANT_ARROW_PROOF");
    let mut mismatches = Vec::new();

    for (width, height) in [(800, 600), (640, 480)] {
        let mut state = State {
            front: true,
            page: Page::Skirmish,
            keyboard_focus: true,
            ..Default::default()
        };
        state.setup.focus = Some(Field::Country(0));
        let layout = Layout::for_state(&state, width, height);
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let actual = render(&wide);
        let expected = render(&Art {
            colors: wide.colors,
            ..Art::default()
        });
        let fitting = render(&fitting);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let stride = width as usize * 4;
        let count_differences = |a: &[u8], b: &[u8], y, left, right| {
            (edge(y + 4)..edge(y + 21))
                .map(|row| {
                    let range = row * stride + edge(left) * 4..row * stride + edge(right) * 4;
                    a[range.clone()]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(b[range].as_chunks::<4>().0)
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };

        if let Some(out) = proof.as_ref().filter(|_| width == 800) {
            const CROP_WIDTH: u32 = 220;
            const CROP_HEIGHT: u32 = 60;
            let crop: Vec<_> = (54..54 + CROP_HEIGHT as usize)
                .flat_map(|y| {
                    let start = y * stride + 282 * 4;
                    actual[start..start + CROP_WIDTH as usize * 4]
                        .iter()
                        .copied()
                })
                .collect();
            std::fs::write(
                out,
                yr_render::png::encode_rgba(CROP_WIDTH, CROP_HEIGHT, &crop),
            )
            .unwrap();
        }

        for row in 0..2 {
            let (_, y, _, _) = Field::Country(row).rect();
            let label = count_differences(&actual, &expected, y, 291, 389);
            assert!(count_differences(&fitting, &expected, y, 291, 389) > 0);
            let country = count_differences(&actual, &expected, y, 395, 423);
            let color = count_differences(&actual, &expected, y, 453, 486);
            assert!(count_differences(&fitting, &expected, y, 395, 423) > 0);
            assert!(count_differences(&fitting, &expected, y, 453, 486) > 0);

            let swatch = edge(y + 12) * stride + edge(433) * 4;
            let player = state.setup.participant(row).unwrap();
            let [r, g, b] = wide.colors[usize::from(player.color)];
            assert_eq!(actual[swatch..swatch + 4], [r & 248, g & 252, b & 248, 255]);
            if row == 0 {
                let focus_y = y + 23 - i32::from(layout.scale < 1.0);
                let focus = edge(focus_y) * stride + edge(291) * 4;
                assert_eq!(actual[focus..focus + 4], [248, 252, 0, 255]);
            }

            println!("{width}x{height} row {row}: {label} Country label, {country} Country arrow and {color} Color arrow pixels differ");
            if label != 0 || country != 0 || color != 0 {
                mismatches.push((width, height, row, label, country, color));
            }

            for (field, arrow_x) in [(Field::Country(row), 399.5), (Field::Color(row), 457.5)] {
                let at = layout
                    .local((arrow_x * layout.scale, (f64::from(y) + 10.5) * layout.scale))
                    .unwrap();
                assert_eq!(state.setup.hit(at), Some(field));
                state.setup.press(field, at.0);
                assert_eq!(state.setup.focus, Some(field));

                let (left, top, _, _) = state.setup.popup_rect().unwrap();
                let choice = 3 + row;
                assert!(state.setup.available(field, choice));
                state
                    .setup
                    .popup_hit(Some((left + 8, top + choice as i32 * POPUP_ROW_HEIGHT + 8)));
                assert_eq!(state.setup.value(field), choice as i64);
                assert!(state.setup.popup.is_none());
            }
        }
    }

    assert!(
        mismatches.is_empty(),
        "participant labels or arrows exceeded their bounds: {mismatches:?}"
    );
}

#[test]
fn skirmish_speed_text_fits_the_selector_and_popup() {
    use crate::{match_config::GameSpeed, menu::setup::Field};

    let wide = Art::load(&authored_font_assets_with_width(8, 64));
    let fitting = authored_menu_font(8);
    let fallback = Art::default();
    let proof = std::env::var_os("OPENYR_SETUP_SPEED_PROOF").map(std::path::PathBuf::from);
    let mut mismatches = Vec::new();

    for (width, height) in [(800, 600), (640, 480)] {
        let mut state = State {
            front: true,
            page: Page::Skirmish,
            keyboard_focus: true,
            ..Default::default()
        };
        let layout = Layout::for_state(&state, width, height);
        let render = |art: &Art, state: &State| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let difference = |actual: &[u8], expected: &[u8], ((left, top), (right, bottom))| {
            let edge = |n: i32| (f64::from(n) * layout.scale).ceil() as usize;
            let stride = width as usize * 4;
            (edge(top)..edge(bottom))
                .map(|y| {
                    let range = y * stride + edge(left) * 4..y * stride + edge(right) * 4;
                    actual[range.clone()]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(expected[range].as_chunks::<4>().0)
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let selector = ((404, 284), (632, 308));
        let (x, y) = (526, 292);

        for speed in GameSpeed::ALL {
            state.setup.config.speed = speed;
            state.setup.focus = Some(Field::Speed);
            let actual = render(&wide, &state);
            let control = render(&fallback, &state);
            let selector_diff = difference(&actual, &control, selector);
            assert!(difference(&render(&fitting, &state), &control, selector) > 0);

            assert_eq!(state.setup.hit((x, y)), Some(Field::Speed));
            state.setup.press(Field::Speed, x);
            let (left, top, w, h) = state.setup.popup_rect().unwrap();
            let popup = ((left, top), (left + w, top + h));
            let expanded = render(&wide, &state);
            let control = render(&fallback, &state);
            let popup_diff = difference(&expanded, &control, popup);
            assert!(difference(&render(&fitting, &state), &control, popup) > 0);

            if let Some(out) = proof
                .as_ref()
                .filter(|_| width == 800 && speed == GameSpeed::VeryFast)
            {
                for (name, frame) in [("selector", actual), ("choices", expanded)] {
                    std::fs::write(
                        out.join(format!("{name}.png")),
                        yr_render::png::encode_rgba(width, height, &frame),
                    )
                    .unwrap();
                }
            }
            println!(
                "{width}x{height} {}: {selector_diff} selector and {popup_diff} popup pixels differ from the fitting reference",
                speed.label()
            );
            if selector_diff != 0 || popup_diff != 0 {
                mismatches.push((width, height, speed, selector_diff, popup_diff));
            }

            state.setup.popup_hit(Some((left + 8, top + 8)));
            assert_eq!(state.setup.config.speed, GameSpeed::Slow);
            assert!(state.setup.popup.is_none());
        }
    }
    assert!(
        mismatches.is_empty(),
        "wide speed text was clipped: {mismatches:?}"
    );
}

#[test]
fn skirmish_setting_captions_fit_their_columns() {
    use yr_formats::{CsfEntry, CsfFile};

    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let mut starts = [None; 8];
    starts[..3].copy_from_slice(&[Some((10, 10)), Some((20, 20)), Some((30, 30))]);
    state.setup.set_starts(
        &starts,
        [true, true, true, false, false, false, false, false],
    );
    let captions = [
        ("GUI:ShortGame", 21),
        ("GUI:MCVRepacks", 21),
        ("GUI:CratesAppear", 21),
        ("GUI:Superweapons", 21),
        ("GUI:BuildOffAlly", 37),
        ("GUI:GameSpeed", 12),
        ("GUI:Credits", 12),
        ("GUI:UnitCount", 12),
        ("GUI:FreeForAll", 21),
    ];
    let mut overflow = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |short: bool| {
            let art = Art {
                strings: Some(CsfFile {
                    version: 3,
                    entries: captions
                        .into_iter()
                        .map(|(label, limit)| CsfEntry {
                            label: label.into(),
                            value: Some("W".repeat(if short { limit } else { 44 })),
                            sound: None,
                        })
                        .collect(),
                }),
                ..Art::default()
            };
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let visible = render(false);
        let expected = render(true);
        if width == 800 {
            if let Some(out) = std::env::var_os("OPENYR_SETUP_CAPTION_PROOF") {
                std::fs::write(
                    std::path::PathBuf::from(out).join("skirmish.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
        }
        let differing_pixels = visible
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        println!("{width}x{height} Skirmish captions: {differing_pixels} differing pixels");
        if differing_pixels != 0 {
            overflow.push((width, height, differing_pixels));
        }
    }
    assert!(
        overflow.is_empty(),
        "captions exceed their columns: {overflow:?}"
    );
}

#[test]
fn skirmish_headings_clear_the_participant_fields() {
    let state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(25);
    let fallback_art = Art {
        colors: tall.colors,
        ..Art::default()
    };
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let fallback = render(&fallback_art);
        let changed = |frame: &[u8], top, bottom| {
            let pixels = frame.as_chunks::<4>().0;
            let reference = fallback.as_chunks::<4>().0;
            (edge(top)..edge(bottom))
                .map(|y| {
                    let row = y * width as usize;
                    let span = row + edge(59)..row + edge(632);
                    pixels[span.clone()]
                        .iter()
                        .zip(&reference[span])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let visible = render(&tall);
        let fits = render(&fitting);
        assert!(changed(&fits, 34, 59) > 0, "fitting bitmap stays visible");
        assert_eq!(changed(&fits, 59, 85), 0, "fitting bitmap clears fields");
        if let Some(out) =
            std::env::var_os("OPENYR_SKIRMISH_HEADING_HEIGHT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("skirmish-headings.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        let headings = changed(&visible, 34, 59);
        let fields = changed(&visible, 59, 85);
        println!("Skirmish {width}x{height}, phase 0: {headings} heading and {fields} field pixels differ from fallback");
        differences.push((headings, fields));
    }
    assert_eq!(differences, [(0, 0); 2], "tall headings exceed their row");
}

#[test]
fn skirmish_settings_keep_tall_glyphs_inside_their_rows() {
    use crate::menu::setup::Field;

    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(17);
    let mut state = State {
        front: true,
        page: Page::Skirmish,
        keyboard_focus: true,
        ..Default::default()
    };
    state.setup.focus = Some(Field::Speed);
    state.setup.set(Field::ShortGame, 1);
    state.setup.set(Field::McvRepacks, 1);
    let mut starts = [None; 8];
    starts[..3].copy_from_slice(&[Some((10, 10)), Some((20, 20)), Some((30, 30))]);
    state.setup.set_starts(
        &starts,
        [true, true, true, false, false, false, false, false],
    );
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let changed = |a: &[u8], b: &[u8]| {
            let a = a.as_chunks::<4>().0;
            let b = b.as_chunks::<4>().0;
            (edge(282)..edge(430))
                .map(|y| {
                    let row = y * width as usize;
                    let range = row + edge(59)..row + edge(632);
                    a[range.clone()]
                        .iter()
                        .zip(&b[range])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let visible = render(&tall);
        let fallback = render(&Art::default());
        let different = changed(&visible, &fallback);
        assert!(changed(&render(&fitting), &fallback) > 0);
        if let Some(out) =
            std::env::var_os("OPENYR_SKIRMISH_SETTINGS_FONT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("skirmish-settings.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        println!("Skirmish {width}x{height}, phase 0: {different} settings pixels differ from the fitting fallback");
        differences.push(different);
    }
    assert_eq!(
        differences,
        [0, 0],
        "tall glyphs overflowed the Skirmish settings"
    );
}

#[test]
fn skirmish_country_popup_uses_the_field_translation() {
    use crate::{
        match_config::Country,
        menu::setup::Field,
        sidebar::{text::Typeface, Canvas},
    };
    use yr_formats::{CsfEntry, CsfFile};

    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let field = Field::Country(0);
    state.setup.press(field, field.rect().0);
    state.setup.popup_move(2);
    assert_eq!(
        Country::ALL[state.setup.popup.unwrap().selected],
        Country::France
    );
    let art = Art {
        strings: Some(CsfFile {
            version: 3,
            entries: vec![CsfEntry {
                label: "Name:French".into(),
                value: Some("FRANCAIS".into()),
                sound: None,
            }],
        }),
        ..Art::default()
    };
    let render = |state: &State, art: &Art| {
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            art,
            Scene {
                state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        frame
    };
    let visible = render(&state, &art);
    if let Some(out) = std::env::var_os("OPENYR_COUNTRY_LABEL_PROOF") {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(
            out.join("country-popup.png"),
            yr_render::png::encode_rgba(800, 600, &visible),
        )
        .unwrap();
    }

    let mut expected = render(&state, &Art::default());
    let mut canvas = Canvas {
        frame: &mut expected,
        width: 800,
        height: 600,
        face: Typeface(None),
    };
    canvas.rect((291, 131), (64, 8), [64, 24, 16, 255]);
    canvas.text((291, 131), "FRANCAIS", [248, 252, 0, 255], 8);
    assert!(
        visible == expected,
        "only the translated country row should change"
    );

    state.setup.popup_accept();
    assert_eq!(state.setup.participant(0).unwrap().country, Country::France);
    let closed = render(&state, &art);
    let fallback = render(&state, &Art::default());
    assert!(
        closed != fallback,
        "the closed field uses the same translation"
    );
}

fn authored_menu_font(rows: u32) -> Art {
    Art::load(&authored_font_assets(rows))
}

#[test]
fn front_footer_fits_status_and_version_to_their_own_rows() {
    let state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let tall = authored_menu_font(32);
    let status_only = authored_menu_font(22);
    let both = authored_menu_font(19);
    let mut results = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let fallback = render(&Art::default());
        let changed = |frame: &[u8], (left, right)| {
            let a = frame.as_chunks::<4>().0;
            let b = fallback.as_chunks::<4>().0;
            (edge(578)..height as usize)
                .map(|y| {
                    let row = y * width as usize;
                    let range = row + edge(left)..row + edge(right);
                    a[range.clone()]
                        .iter()
                        .zip(&b[range])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let compare = |frame: &[u8]| (changed(frame, (0, 632)), changed(frame, (632, 800)));
        let visible = render(&tall);
        let clipped = compare(&visible);
        let status_fits = compare(&render(&status_only));
        let both_fit = compare(&render(&both));
        if let Some(out) = std::env::var_os("OPENYR_FOOTER_FONT_PROOF").filter(|_| width == 800) {
            std::fs::write(
                std::path::PathBuf::from(out).join("front-footer.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        println!("Front footer {width}x{height}, phase 0, changed status/version pixels: 32 rows {clipped:?}, 22 rows {status_fits:?}, 19 rows {both_fit:?}");
        results.push((clipped, status_fits, both_fit));
    }
    for (clipped, status_fits, both_fit) in results {
        assert_eq!(clipped, (0, 0), "tall glyphs clipped at the front footer");
        assert!(status_fits.0 > 0);
        assert_eq!(status_fits.1, 0);
        assert!(both_fit.0 > 0 && both_fit.1 > 0);
    }
}

fn authored_font_assets(rows: u32) -> yr_assets::AssetFs {
    authored_font_assets_with_width(rows, 8)
}

fn authored_font_assets_with_width(rows: u32, width: u8) -> yr_assets::AssetFs {
    use font8x8::{UnicodeFonts, BASIC_FONTS};

    let stride = u32::from(width).div_ceil(8);
    let mut data = b"fonT".to_vec();
    for field in [
        u32::from(width),
        stride,
        rows,
        rows + 1,
        95,
        rows * stride + 1,
    ] {
        data.extend(field.to_le_bytes());
    }
    data.resize(28 + 2 * 65536, 0);
    for (index, byte) in (b' '..=b'~').enumerate() {
        let at = 28 + usize::from(byte) * 2;
        data[at..at + 2].copy_from_slice(&(index as u16 + 1).to_le_bytes());
        let bitmap = BASIC_FONTS.get(char::from(byte)).unwrap();
        data.push(width);
        for row in 0..rows as usize {
            let bits = bitmap[row * 8 / rows as usize];
            let mut scaled = 0u64;
            for x in 0..width {
                if bits & (1 << (u32::from(x) * 8 / u32::from(width))) != 0 {
                    scaled |= 1 << (63 - x);
                }
            }
            data.extend_from_slice(&scaled.to_be_bytes()[..stride as usize]);
        }
    }
    yr_assets::AssetFs::from_files(vec![("GAME.FNT".into(), data)])
}

#[test]
fn in_match_fixed_text_fields_fit_tall_bitmaps() {
    let tall = authored_font_assets(32);
    let fitting = authored_font_assets(19);
    let fallback = crate::menu::Art::default();
    let tall_art = crate::menu::Art::load(&tall);
    let fitting_art = crate::menu::Art::load(&fitting);
    let mut mismatches = Vec::new();
    for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
        let layout = Layout::new(width, height);
        let world = layout.width as i32 - 168;
        let h = layout.height as i32;
        let count = |a: &[u8], b: &[u8], (x, y, w, h): (i32, i32, i32, i32)| {
            let x = x as usize + layout.origin.0 as usize;
            let y = y as usize + layout.origin.1 as usize;
            (y..y + h as usize)
                .map(|row| {
                    let left = (row * width as usize + x) * 4;
                    let end = left + w as usize * 4;
                    a[left..end]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(b[left..end].as_chunks::<4>().0)
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        for (page, region) in [
            (Page::Pause, (world + 23, 228, 125, h - 228)),
            (Page::Pause, (0, h - 24, world, 24)),
            (Page::Save, (38, 414, world - 76, 40)),
            (Page::Controls, (40, 72, world - 80, 64)),
        ] {
            let state = State {
                page: page.clone(),
                name: "Authored checkpoint".into(),
                name_selected: true,
                music_track: Some("Authored track".into()),
                ..Default::default()
            };
            let render = |art: &crate::menu::Art| {
                let mut frame = vec![0; (width * height * 4) as usize];
                crate::menu::draw(&mut frame, width, height, art, &state, (-1.0, -1.0));
                frame
            };
            let expected = render(&fallback);
            let actual = render(&tall_art);
            let pixels = count(&actual, &expected, region);
            println!(
                "{width}x{height} {page:?} at y={}: {pixels} pixels differ from fallback",
                region.1
            );
            if pixels != 0 {
                mismatches.push((width, height, page.clone(), region.1, pixels));
            }
            let fitted = render(&fitting_art);
            assert!(count(&fitted, &expected, region) > 0);
            if width == 640 && page == Page::Pause && region.1 == 228 {
                if let Some(out) = std::env::var_os("OPENYR_PAUSE_FONT_PROOF") {
                    let out = std::path::PathBuf::from(out);
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(
                        out.join("pause.png"),
                        yr_render::png::encode_rgba(width, height, &actual),
                    )
                    .unwrap();
                    std::fs::write(
                        out.join("pause-fitting.png"),
                        yr_render::png::encode_rgba(width, height, &fitted),
                    )
                    .unwrap();
                    std::fs::write(out.join("GAME.FNT"), tall.read("GAME.FNT").unwrap()).unwrap();
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

#[test]
fn skirmish_popup_keeps_tall_glyphs_inside_their_rows() {
    use crate::menu::setup::Field;

    let tall = authored_menu_font(24);
    let fitting = authored_menu_font(18);
    assert_eq!(tall.font.as_ref().unwrap().lines, 24);
    assert_eq!(fitting.font.as_ref().unwrap().lines, 18);

    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let field = Field::Country(0);
    state.setup.press(field, field.rect().0);
    state.setup.popup_move(2);
    let (x, y, w, h) = state.setup.popup_rect().unwrap();

    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let same_popup = |a: &[u8], b: &[u8]| {
            (edge(y)..edge(y + h)).all(|row| {
                let start = row * width as usize;
                let span = (start + edge(x)) * 4..(start + edge(x + w)) * 4;
                a[span.clone()] == b[span]
            })
        };
        let visible = render(&tall);
        let fallback = render(&Art::default());
        if let Some(out) = std::env::var_os("OPENYR_POPUP_FONT_PROOF") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                out.join(format!("{width}x{height}.png")),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        assert!(
            same_popup(&visible, &fallback),
            "{width}x{height} tall popup"
        );
        assert!(
            !same_popup(&render(&fitting), &fallback),
            "{width}x{height} fitting popup"
        );
        let headings = ..edge(y - 25) * width as usize * 4;
        assert_ne!(&visible[headings], &fallback[headings]);
    }
}

#[test]
fn skirmish_participant_rows_fit_labels_and_keep_focus_visible() {
    use crate::menu::setup::Field;
    use yr_assets::AssetFs;

    let tall = authored_menu_font(24);
    let fitting = authored_menu_font(17);
    let fallback = Art::load(&AssetFs::from_files(Vec::new()));
    assert_eq!(tall.font.as_ref().unwrap().lines, 24);
    assert_eq!(fitting.font.as_ref().unwrap().lines, 17);

    let mut state = State {
        front: true,
        keyboard_focus: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    state.setup.focus = Some(Field::Name(1));

    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let same_participants = |a: &[u8], b: &[u8]| {
            (edge(59)..edge(115)).all(|row| {
                let start = row * width as usize;
                let span = (start + edge(59)) * 4..(start + edge(585)) * 4;
                a[span.clone()] == b[span]
            })
        };
        let visible = render(&tall);
        let plain = render(&fallback);
        if let Some(out) = std::env::var_os("OPENYR_PARTICIPANT_FONT_PROOF") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                out.join(format!("{width}x{height}.png")),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        assert!(
            same_participants(&visible, &plain),
            "{width}x{height} tall participant fields"
        );
        assert!(
            !same_participants(&render(&fitting), &plain),
            "{width}x{height} fitting participant fields"
        );
        let headings = ..edge(59) * width as usize * 4;
        assert_ne!(&visible[headings], &plain[headings]);
    }
}

#[test]
fn chooser_labels_stay_inside_their_rows_and_columns() {
    use crate::menu::maps::{MapChoice, VISIBLE};
    use yr_formats::{CsfEntry, CsfFile};

    let labels = [
        ("GUI:Battle", "Battle Tournament Qualifier Matches"),
        ("GUI:FreeForAll", "Free For All Tournament Qualifier"),
        ("GUI:TeamGame", "Team Alliance Tournament Qualifier"),
    ];
    let with_labels = |mut art: Art, columns: usize| {
        art.strings = Some(CsfFile {
            version: 3,
            entries: labels
                .into_iter()
                .map(|(label, value)| CsfEntry {
                    label: label.into(),
                    value: Some(value.chars().take(columns).collect()),
                    sound: None,
                })
                .collect(),
        });
        art
    };
    let tall = with_labels(authored_menu_font(24), usize::MAX);
    let fitting = with_labels(authored_menu_font(19), usize::MAX);
    let fitting_short = with_labels(authored_menu_font(19), 21);
    let fallback = with_labels(Art::default(), 23);
    let mut state = State {
        front: true,
        page: Page::ChooseMap,
        ..Default::default()
    };
    state.maps.entries = (1..=VISIBLE)
        .map(|i| MapChoice {
            asset: format!("M{i}.MAP"),
            title: format!("Practice Ground {i:02}"),
        })
        .collect();
    state.maps.selected = VISIBLE - 1;
    state.maps.ready = Some(VISIBLE - 1);

    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let same_lists = |a: &[u8], b: &[u8]| {
            (edge(128)..edge(480)).all(|row| {
                let start = row * width as usize;
                let span = (start + edge(117)) * 4..(start + edge(515)) * 4;
                a[span.clone()] == b[span]
            })
        };
        let tall_frame = render(&tall);
        let fitting_frame = render(&fitting);
        let fallback_frame = render(&fallback);
        if let Some(out) = std::env::var_os("OPENYR_CHOOSER_LABEL_PROOF") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            for (name, frame) in [("tall", &tall_frame), ("fitting", &fitting_frame)] {
                std::fs::write(
                    out.join(format!("{name}-{width}x{height}.png")),
                    yr_render::png::encode_rgba(width, height, frame),
                )
                .unwrap();
            }
        }
        assert!(
            same_lists(&tall_frame, &fallback_frame),
            "{width}x{height} tall glyphs stay in both lists"
        );
        assert!(
            same_lists(&fitting_frame, &render(&fitting_short)),
            "{width}x{height} mode labels fit their column"
        );
        assert!(
            !same_lists(&fitting_frame, &fallback_frame),
            "{width}x{height} fitting glyphs keep the bitmap font"
        );
    }
}

#[test]
fn saved_list_fonts_stay_inside_their_clickable_rows() {
    use crate::menu::Slot;

    let tall = authored_font_assets(32);
    let fitting = authored_font_assets(22);
    let front_art = [Art::default(), Art::load(&tall), Art::load(&fitting)];
    let pause_art = [
        crate::menu::Art::default(),
        crate::menu::Art::load(&tall),
        crate::menu::Art::load(&fitting),
    ];
    let mut state = State {
        slots: (1..=12)
            .map(|index| Slot {
                name: format!("Campaign {index:02}"),
                path: format!("Campaign {index:02}.oyrsave").into(),
            })
            .collect(),
        scroll: 2,
        selected: Some(11),
        ..State::default()
    };
    let mut overflowing = Vec::new();
    for front in [true, false] {
        state.front = front;
        for page in [Page::Load, Page::Delete, Page::Save] {
            if front && page == Page::Save {
                continue;
            }
            state.page = page;
            for (width, height) in [(800, 600), (640, 480)] {
                let render = |font: usize| {
                    let mut frame = vec![0; (width * height * 4) as usize];
                    let cursor = (-1.0, -1.0);
                    if front {
                        draw(
                            &mut frame,
                            width,
                            height,
                            &front_art[font],
                            Scene {
                                state: &state,
                                movie: None,
                                preview: None,
                                phase: 0,
                                cursor,
                            },
                        );
                    } else {
                        crate::menu::draw(
                            &mut frame,
                            width,
                            height,
                            &pause_art[font],
                            &state,
                            cursor,
                        );
                    }
                    frame
                };
                let layout = Layout::for_state(&state, width, height);
                let edge =
                    |at: i32, origin: f64| (origin + f64::from(at) * layout.scale).ceil() as usize;
                let same_list = |a: &[u8], b: &[u8]| {
                    let left = edge(38, layout.origin.0);
                    let right = edge(layout.width as i32 - 206, layout.origin.0);
                    (edge(142, layout.origin.1)..edge(400, layout.origin.1)).all(|row| {
                        let row = row * width as usize;
                        let span = (row + left) * 4..(row + right) * 4;
                        a[span.clone()] == b[span]
                    })
                };
                let compact = render(0);
                let oversized = render(1);
                let fitted = render(2);
                if !same_list(&oversized, &compact) {
                    overflowing.push((front, state.page.clone(), width, height));
                }
                assert!(
                    !same_list(&fitted, &compact),
                    "fitting bitmap face is visible"
                );
                for (local_y, index) in [
                    (149.0, None),
                    (150.5, Some(2)),
                    (389.0, Some(11)),
                    (391.0, None),
                ] {
                    assert_eq!(
                        layout.slot(
                            &state,
                            (
                                layout.origin.0 + 50.0 * layout.scale,
                                layout.origin.1 + local_y * layout.scale,
                            )
                        ),
                        index,
                    );
                }
                if width == 800 && state.page == Page::Load {
                    if let Some(out) = std::env::var_os("OPENYR_SAVED_FONT_PROOF") {
                        let out = std::path::PathBuf::from(out);
                        let skin = if front { "front" } else { "pause" };
                        std::fs::create_dir_all(&out).unwrap();
                        std::fs::write(
                            out.join(format!("{skin}.png")),
                            yr_render::png::encode_rgba(width, height, &oversized),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    assert!(
        overflowing.is_empty(),
        "oversized labels in {overflowing:?}"
    );
    println!("Both saved-match list skins bound 32-pixel glyphs to the 24-pixel rows. A fitting 22-pixel font stays visible and first/last row hits match their labels.");
}

#[test]
fn empty_saved_lists_keep_the_full_notice_inside_the_panel() {
    let wide = authored_font_assets_with_width(8, 64);
    let fitting = authored_font_assets(8);
    let front_art = [Art::default(), Art::load(&wide), Art::load(&fitting)];
    let pause_art = [
        crate::menu::Art::default(),
        crate::menu::Art::load(&wide),
        crate::menu::Art::load(&fitting),
    ];
    assert_eq!(
        crate::sidebar::text::Typeface(front_art[1].font.as_ref()).width("No saved matches"),
        1039
    );
    let proof = std::env::var_os("OPENYR_EMPTY_SAVED_LIST_PROOF").map(std::path::PathBuf::from);
    if let Some(out) = &proof {
        std::fs::create_dir_all(out).unwrap();
        std::fs::write(out.join("GAME.FNT"), wide.read("GAME.FNT").unwrap()).unwrap();
    }

    let mut overflowing = Vec::new();
    for (front, page) in [
        (true, Page::Load),
        (true, Page::Delete),
        (false, Page::Load),
        (false, Page::Delete),
        (false, Page::Save),
    ] {
        let state = State {
            front,
            page,
            ..State::default()
        };
        for (width, height) in [(640, 480), (800, 600)] {
            let render = |font: usize| {
                let mut frame = vec![0; (width * height * 4) as usize];
                let cursor = (-1.0, -1.0);
                if front {
                    draw(
                        &mut frame,
                        width,
                        height,
                        &front_art[font],
                        Scene {
                            state: &state,
                            movie: None,
                            preview: None,
                            phase: 0,
                            cursor,
                        },
                    );
                } else {
                    crate::menu::draw(&mut frame, width, height, &pause_art[font], &state, cursor);
                }
                frame
            };
            let layout = Layout::for_state(&state, width, height);
            let edge = |y: f64| (layout.origin.1 + y * layout.scale).ceil() as usize;
            let row_bytes = width as usize * 4;
            let strip = edge(154.0) * row_bytes..edge(162.0) * row_bytes;
            let fallback = render(0);
            let oversized = render(1);
            let fitted = render(2);
            let different_pixels = oversized[strip.clone()]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(fallback[strip.clone()].as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            let skin = if front { "front" } else { "pause" };
            println!(
                "{skin} {:?} {width}x{height}: {different_pixels} notice-band pixels differ from fallback",
                state.page
            );
            if different_pixels != 0 {
                overflowing.push((skin, state.page.clone(), width, height));
            }
            assert_ne!(fitted[strip.clone()], fallback[strip]);

            if let Some(out) = proof.as_ref().filter(|_| front && width == 640) {
                let name = if state.page == Page::Load {
                    "load"
                } else {
                    "delete"
                };
                std::fs::write(
                    out.join(format!("{name}.png")),
                    yr_render::png::encode_rgba(width, height, &oversized),
                )
                .unwrap();
            }
        }
    }
    assert!(
        overflowing.is_empty(),
        "oversized notices in {overflowing:?}"
    );
}

#[test]
fn front_saved_headings_keep_the_full_title_and_refresh_colour() {
    for (page, title) in [
        (Page::Load, "Saved matches"),
        (Page::Delete, "Delete saved match"),
    ] {
        for refreshed in [false, true] {
            check_saved_label(page.clone(), SavedLabel::Heading(title, refreshed));
        }
    }
}

#[test]
fn front_saved_shortcuts_keep_the_full_keyboard_hint() {
    for page in [Page::Load, Page::Delete] {
        check_saved_label(page, SavedLabel::Shortcuts);
    }
}

#[test]
fn front_saved_version_keeps_the_full_number_with_wide_glyphs() {
    for page in [Page::Load, Page::Delete] {
        check_saved_label(page, SavedLabel::Version);
    }
}

#[test]
fn front_saved_localised_titles_need_a_complete_fallback() {
    use crate::sidebar::text::Typeface;

    let art = Art::load(&authored_font_assets_with_width(8, 64));
    let face = Typeface(art.font.as_ref());
    assert!(face.for_label("Parties sauvegardées", 151).0.is_some());
    assert!(face.for_label("保存したゲーム", 151).0.is_some());
    assert!(face.for_label("Parties sauvées", 151).0.is_none());
}

enum SavedLabel {
    Heading(&'static str, bool),
    Shortcuts,
    Version,
}

fn check_saved_label(page: Page, field: SavedLabel) {
    use crate::sidebar::{text::Typeface, Canvas};

    let (label, top, region, available) = match field {
        SavedLabel::Heading(title, _) => (title, 9, 632..800, 151),
        SavedLabel::Version => ("OpenYR 0.1", 581, 632..800, 144),
        SavedLabel::Shortcuts => (
            "PgUp/PgDn page; Home/End jump; Esc returns.",
            578,
            0..632,
            610,
        ),
    };
    let state = State {
        front: true,
        page,
        heading_refreshed: matches!(field, SavedLabel::Heading(_, true)),
        ..State::default()
    };
    let initial = matches!(field, SavedLabel::Heading(_, false));
    let proof = std::env::var_os("OPENYR_SAVED_LABEL_PROOF")
        .filter(|_| initial)
        .map(std::path::PathBuf::from);
    if let Some(dir) = &proof {
        std::fs::create_dir_all(dir).unwrap();
    }
    // At eight columns only the longer Delete heading needs a different face.
    for columns in [7, 8, 64] {
        let art = Art::load(&authored_font_assets_with_width(8, columns));
        let font = art.font.as_ref().unwrap();
        let measured = (i32::from(columns) + 1) * label.chars().count() as i32 - 1;
        let face = Typeface((measured <= available).then_some(font));

        // Paint the complete label without the front shell's fitting or clipping.
        let mut reference = vec![0; 800 * 600 * 4];
        let mut canvas = Canvas {
            frame: &mut reference,
            width: 800,
            height: 600,
            face,
        };
        canvas.rect((0, top), (800, 8), [8, 12, 16, 255]);
        let x = match field {
            SavedLabel::Heading(..) => 635 + (163 - face.width(label)) / 2,
            SavedLabel::Shortcuts => 8,
            SavedLabel::Version => 716 - face.width(label) / 2,
        };
        canvas.text((x, top), label, [248, 252, 0, 255], usize::MAX);
        if initial {
            let last = &label[label.char_indices().next_back().unwrap().0..];
            let right = x + face.width(label);
            canvas.text(
                (right - face.width(last), top),
                last,
                [248, 252, 24, 255],
                1,
            );
        }

        for (width, height) in [(640, 480), (800, 600)] {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            let layout = Layout::for_state(&state, width, height);
            let mut different = 0;
            for (i, pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
                let pos = (f64::from(i as u32 % width), f64::from(i as u32 / width));
                let (x, y) = layout.local(pos).unwrap();
                if (top..top + 8).contains(&y) && region.contains(&x) {
                    let offset = ((y * 800 + x) * 4) as usize;
                    different += usize::from(pixel != &reference[offset..offset + 4]);
                }
            }
            if let Some(dir) = &proof {
                std::fs::write(
                    dir.join(format!("{:?}-{width}-{columns}.png", state.page)),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
            assert_eq!(
                different, 0,
                "{label}, {columns} columns at {width}x{height}, initial={initial}"
            );
        }
    }
}

#[test]
fn skirmish_credit_well_shows_all_digits_of_the_largest_allowed_value() {
    use crate::menu::setup::{Field, Profile};
    use font8x8::{UnicodeFonts, BASIC_FONTS};

    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..State::default()
    };
    state
        .setup
        .update_profile(Profile::from_ini(&yr_formats::IniFile::parse(
            "[MultiplayerDialogSettings]\nMaxMoney=1000000000\nMoney=1000000000",
        )));
    assert_eq!(state.setup.value(Field::Credits), 1_000_000_000);
    assert_eq!(state.setup.hit((482, 325)), Some(Field::Credits));
    assert_eq!(state.setup.hit((485, 325)), None);

    let glyphs: Vec<_> = "1000000000"
        .chars()
        .map(|digit| BASIC_FONTS.get(digit).unwrap())
        .collect();
    let mut mismatches = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let mut frame = vec![0; (width * height * 4) as usize];
        draw(
            &mut frame,
            width,
            height,
            &Art::default(),
            Scene {
                state: &state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        if let Some(out) = std::env::var_os("OPENYR_WIDE_CREDITS_PROOF") {
            let out = std::path::PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                out.join(format!("{width}x{height}.png")),
                yr_render::png::encode_rgba(width, height, &frame),
            )
            .unwrap();
        }
        let layout = Layout::for_state(&state, width, height);
        let mut different = 0;
        let mut visible = 0;
        for (index, pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
            let point = (
                (index % width as usize) as f64,
                (index / width as usize) as f64,
            );
            let Some((x, y)) = layout.local(point) else {
                continue;
            };
            if !(404..565).contains(&x) || !(316..324).contains(&y) {
                continue;
            }
            let expected = if x >= 485 {
                let dx = (x - 485) as usize;
                glyphs[dx / 8][(y - 316) as usize] & (1 << (dx % 8)) != 0
            } else {
                false
            };
            visible += usize::from(expected);
            if (*pixel == [248, 252, 0, 255]) != expected {
                different += 1;
            }
        }
        assert!(visible > 100, "all ten digits must be sampled");
        if different != 0 {
            mismatches.push((width, height, different));
        }
    }
    assert!(
        mismatches.is_empty(),
        "credits ink outside its intended well {mismatches:?}"
    );
    println!("The widened well displays all ten digits at 800x600 and 640x480. Oversized glyphs use the fallback face in the standard well, and the track hit area is unchanged.");
}

#[test]
fn preview_finishing_cancels_authored_color_conversion() {
    let mut rgb = [10, 20, 30].repeat(4096);
    rgb.extend([40, 50, 60]);
    let calls = std::cell::Cell::new(0);
    let stop = || {
        calls.set(calls.get() + 1);
        Err("Preview loading cancelled".to_owned())
    };
    assert_eq!(
        preview_rgba(&rgb, &stop).unwrap_err(),
        "Preview loading cancelled"
    );
    assert_eq!(calls.get(), 1);

    let mut expected = [10, 20, 30, 255].repeat(4096);
    expected.extend([40, 50, 60, 255]);
    assert_eq!(preview_rgba(&rgb, &|| Ok(())).unwrap(), expected);
    println!("Authored color conversion stopped at a batch boundary. Retry kept every RGBA byte.");
}

#[test]
fn preview_finishing_cancels_generated_start_lookup() {
    let first = IsoTile {
        x: 5,
        y: 7,
        tile: Some(0),
        subtile: 0,
        level: 1,
    };
    let last = IsoTile { level: 3, ..first };
    let other = IsoTile { x: 6, ..first };
    let mut tiles = vec![first, last];
    tiles.extend([other; 512]);
    let mut starts = [None; 8];
    starts[0] = Some((5, 7));
    starts[4] = Some((9, 9));
    starts[7] = starts[0];
    let calls = std::cell::Cell::new(0);
    let stop = || {
        calls.set(calls.get() + 1);
        Err("Preview loading cancelled".to_owned())
    };
    assert_eq!(
        preview_start_tiles(&tiles, starts, &stop).unwrap_err(),
        "Preview loading cancelled"
    );
    assert_eq!(calls.get(), 1);

    let mut expected = [None; 8];
    expected[0] = Some(last);
    expected[7] = Some(last);
    assert_eq!(
        preview_start_tiles(&tiles, starts, &|| Ok(())).unwrap(),
        expected
    );
    println!("Generated start lookup stopped between batches. Retry kept sparse starts, aliases and the last tile.");
}

#[test]
fn retail_chooser_backdrop_matches_original_unobstructed_pixels() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    let preview = load_preview(directory.to_str().unwrap(), "XMP29U2.MAP", 1).unwrap();
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.maps.entries = crate::menu::maps::catalog(&fs).unwrap();
    state.maps.ready = Some(0);
    state.set(Page::ChooseMap);
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        &art,
        Scene {
            state: &state,
            movie: None,
            preview: Some(&preview),
            phase: 0,
            cursor: (-1.0, -1.0),
        },
    );
    let exclusions = [
        (120, 33, 388, 22),
        (116, 98, 197, 18),
        (338, 98, 197, 18),
        (114, 125, 201, 349),
        (336, 125, 201, 349),
    ];
    let mut hash = 0xcbf29ce484222325u64;
    let mut samples = 0;
    for y in 0..568 {
        for x in 0..632 {
            if exclusions
                .iter()
                .any(|&(rx, ry, w, h)| x >= rx && x < rx + w && y >= ry && y < ry + h)
            {
                continue;
            }
            samples += 1;
            for byte in &frame[(y * 800 + x) * 4..(y * 800 + x + 1) * 4] {
                hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
            }
        }
    }
    if let Some(path) = std::env::var_os("OPENYR_BACKDROP_PROOF") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            path.join("chooser.png"),
            yr_render::png::encode_rgba(800, 600, &frame),
        )
        .unwrap();
    }
    assert_eq!(samples, 203050);
    assert_eq!(hash, 0xff1d6ca05c26268d, "original chooser backdrop");
    // The other two game modes remain unavailable and deliberately gray.
    let mut body_hash = 0xcbf29ce484222325u64;
    let mut body_samples = 0;
    for y in 0..568 {
        for x in 0..632 {
            if (117..312).contains(&x) && (147..185).contains(&y) {
                continue;
            }
            body_samples += 1;
            for byte in &frame[(y * 800 + x) * 4..(y * 800 + x + 1) * 4] {
                body_hash = (body_hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
            }
        }
    }
    assert_eq!(body_samples, 351566);
    assert_eq!(
        body_hash, 0xd0f73ad2035e4de5,
        "original chooser body and controls"
    );
}

#[test]
fn retail_skirmish_backdrop_matches_original_unobstructed_lower_body() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    let preview = load_preview(directory.to_str().unwrap(), "XMP29U2.MAP", 1).unwrap();
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.set(Page::Skirmish);
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        &art,
        Scene {
            state: &state,
            movie: None,
            preview: Some(&preview),
            phase: 0,
            cursor: (-1.0, -1.0),
        },
    );
    if let Some(path) = std::env::var_os("OPENYR_BACKDROP_PROOF") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            path.join("skirmish.png"),
            yr_render::png::encode_rgba(800, 600, &frame),
        )
        .unwrap();
    }
    let hash = (400..568)
        .flat_map(|y| frame[(y * 800) * 4..(y * 800 + 632) * 4].iter().copied())
        .fold(0xcbf29ce484222325u64, |h, byte| {
            (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    assert_eq!(hash, 0x63e66974d0db60a9, "original lower Skirmish body");
}

#[test]
fn retail_front_headings_match_original_renderer_captures() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let art = Art::load(&fs);
    let preview = load_preview(dir.to_str().unwrap(), "EB1.MMX", 1).unwrap();
    assert!(preview.authored);
    let proof = std::env::var_os("OPENYR_TITLE_PROOF").map(std::path::PathBuf::from);
    if let Some(path) = &proof {
        std::fs::create_dir_all(path).unwrap();
    }
    let mut mismatches = Vec::new();
    // Original RGBA at (632,0,168,height), including each heading frame.
    for (name, page, height, expected) in [
        ("main", Page::Main, 40, 0xe789aaaf10a7f8d1u64),
        ("single-player", Page::SinglePlayer, 40, 0x29e7b0529ab9bf19),
        ("skirmish", Page::Skirmish, 40, 0x1091ed8ace62e049),
        ("chooser", Page::ChooseMap, 40, 0x60d607f89aace19d),
    ] {
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(page);
        let mut pixels = vec![0; 800 * 600 * 4];
        draw(
            &mut pixels,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: matches!(&state.page, Page::Skirmish).then_some(&preview),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        let hash = (0..height)
            .flat_map(|row| {
                let at = (row * 800 + 632) * 4;
                pixels[at..at + 168 * 4].iter().copied()
            })
            .fold(0xcbf29ce484222325u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        if hash != expected {
            mismatches.push((name, hash, expected));
        }
        if let Some(path) = &proof {
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &pixels),
            )
            .unwrap();
        }
    }
    assert!(mismatches.is_empty(), "original headings: {mismatches:?}");
}

#[test]
fn retail_skirmish_preview_matches_original_unoccluded_pixels() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let art = Art::load(&fs);
    let proof = std::env::var_os("OPENYR_PREVIEW_PROOF").map(std::path::PathBuf::from);
    let mut mismatches = Vec::new();
    for (name, asset, size, top, markers, expected, expected_samples) in [
        (
            "alamo",
            "XMP29U2.MAP",
            (110, 50),
            0,
            [(765, 65, 18, 18), (647, 107, 18, 18)],
            0x4ab7b3efc5ec5dc9u64,
            25_392,
        ),
        (
            "lake",
            "XMP08T2.MAP",
            (70, 67),
            37,
            [(668, 49, 18, 18), (698, 126, 18, 18)],
            0x22dd8120185cff9d,
            19_176,
        ),
    ] {
        let map = load_preview(dir.to_str().unwrap(), asset, 1).unwrap();
        assert!(map.authored);
        assert_eq!((map.width, map.height), size);
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(Page::Skirmish);
        let mut pixels = vec![0; 800 * 600 * 4];
        draw(
            &mut pixels,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: Some(&map),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        if let Some(path) = &proof {
            std::fs::create_dir_all(path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &pixels),
            )
            .unwrap();
        }
        let mut hash = 0xcbf29ce484222325u64;
        let mut samples = 0;
        // Marker and heading lifecycle checks are separate (#152, #153).
        // This earlier Lake observation checks the preview and surrounding rim.
        for y in top..155 {
            for x in 632..800 {
                if markers
                    .iter()
                    .any(|&(mx, my, w, h)| (mx..mx + w).contains(&x) && (my..my + h).contains(&y))
                {
                    continue;
                }
                let at = (y * 800 + x) * 4;
                for &byte in &pixels[at..at + 4] {
                    hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                }
                samples += 1;
            }
        }
        assert_eq!(samples, expected_samples, "{name}");
        if hash != expected {
            mismatches.push((name, hash, expected));
        }
    }
    assert!(mismatches.is_empty(), "original previews: {mismatches:?}");
}

#[test]
fn preview_client_fits_both_axes_and_keeps_invalid_images_black() {
    let render = |preview: Option<&Preview>| {
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(Page::Skirmish);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &Art::default(),
            Scene {
                state: &state,
                movie: None,
                preview,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        frame
    };
    let pixel = |frame: &[u8], x: usize, y: usize| {
        let at = (y * 800 + x) * 4;
        <[u8; 4]>::try_from(&frame[at..at + 4]).unwrap()
    };
    let red = [248, 0, 0, 255];
    let green = [0, 252, 0, 255];
    let black = [0, 0, 0, 255];
    let mut map = Preview {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 255, 0, 255],
        authored: true,
        setup: Default::default(),
        starts: [None; 8],
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 0, 0),
        local_rect: (0, 0, 0, 0),
        generated_start_pixels: [None; 8],
    };
    let wide = render(Some(&map));
    assert_eq!(pixel(&wide, 644, 57), red);
    assert_eq!(pixel(&wide, 715, 128), red);
    assert_eq!(pixel(&wide, 716, 57), green);
    assert_eq!(pixel(&wide, 787, 128), green);
    for (x, y) in [(644, 37), (644, 56), (788, 57), (787, 129), (788, 149)] {
        assert_eq!(pixel(&wide, x, y), black);
    }
    map.width = 1;
    map.height = 2;
    let tall = render(Some(&map));
    assert_eq!(pixel(&tall, 688, 37), red);
    assert_eq!(pixel(&tall, 743, 92), red);
    assert_eq!(pixel(&tall, 688, 93), green);
    assert_eq!(pixel(&tall, 743, 148), green);
    for (x, y) in [(687, 37), (744, 37), (688, 149)] {
        assert_eq!(pixel(&tall, x, y), black);
    }
    for (width, height, rgba) in [
        (0, 1, Vec::new()),
        (1, 0, Vec::new()),
        (2, 1, vec![0; 7]),
        (u32::MAX, u32::MAX, Vec::new()),
    ] {
        map.width = width;
        map.height = height;
        map.rgba = rgba;
        let frame = render(Some(&map));
        assert_eq!(pixel(&frame, 644, 37), black);
        assert_eq!(pixel(&frame, 788, 149), black);
    }
    let unavailable = render(None);
    assert_eq!(pixel(&unavailable, 700, 50), [8, 12, 16, 255]);
}

#[test]
fn retail_front_static_regions_match_original_renderer_observations() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let art = Art::load(&fs);
    // FNV-1a of RGBA crops from the local retail renderer, 2026-11-01.
    // Coordinates, raw capture SHA256 and scope are in formats/front-menu.md.
    for (page, regions) in [
        (
            Page::Main,
            vec![
                ((632, 0, 168, 8), 0xbb8be164b63a8b65u64),
                ((632, 140, 168, 59), 0x3800aa0f95589be5),
                ((0, 570, 632, 8), 0x5916703b917a4c81),
                ((632, 409, 168, 126), 0xf479b292bacc4861),
                ((632, 577, 168, 4), 0x81c8ee303ad1f191),
                ((644, 199, 156, 12), 0x8b0d40ddf7ddee4d),
                ((644, 230, 156, 11), 0xaa9d92d10df12785),
                ((644, 199, 156, 42), 0x5cc895a15249c25d),
                ((644, 367, 156, 42), 0x7f8187862b1871fd),
                ((644, 535, 156, 42), 0xef59c7ba54f7c219),
            ],
        ),
        (
            Page::SinglePlayer,
            vec![
                ((632, 325, 168, 210), 0xb72a48ec29d9b121),
                ((644, 283, 156, 42), 0xfd4fc484ed4c627d),
                ((644, 535, 156, 42), 0x84ab987638a33ca5),
            ],
        ),
    ] {
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(page);
        let mut pixels = vec![0; 800 * 600 * 4];
        draw(
            &mut pixels,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        for ((x, y, width, height), expected) in regions {
            let hash = (y..y + height)
                .flat_map(|row| {
                    let at = (row * 800 + x) * 4;
                    pixels[at..at + width * 4].iter().copied()
                })
                .fold(0xcbf29ce484222325u64, |h, byte| {
                    (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(
                hash, expected,
                "{:?} region ({x},{y},{width},{height})",
                state.page
            );
        }
    }
}
#[test]
fn front_navigation_geometry_and_disabled_modes_are_consistent() {
    let mut s = State {
        front: true,
        ..State::default()
    };
    s.set(Page::Main);
    assert!(!s.keyboard_focus);
    s.navigate(1);
    assert!(s.keyboard_focus);
    assert_eq!(s.buttons()[s.focus].0, Button::SinglePlayer);
    s.navigate(1);
    assert_eq!(s.buttons()[s.focus].0, Button::Controls);
    s.navigate(-1);
    assert_eq!(s.buttons()[s.focus].0, Button::SinglePlayer);
    s.set(Page::Main);
    s.navigate(-1);
    assert_eq!(s.buttons()[s.focus].0, Button::Quit);
    s.set(Page::Main);
    assert!(!s.keyboard_focus);
    for b in [Button::Internet, Button::Network, Button::Movies] {
        assert_eq!(s.activate(b), Effect::None);
        assert_eq!(s.page, Page::Main);
    }
    s.activate(Button::SinglePlayer);
    assert_eq!(s.page, Page::SinglePlayer);
    assert_eq!(s.activate(Button::Campaign), Effect::None);
    assert_eq!(s.activate(Button::Load), Effect::OpenSaveList(Page::Load));
    s.set(Page::Load);
    s.escape();
    assert_eq!(s.page, Page::SinglePlayer);
    s.activate(Button::MainMenu);
    s.activate(Button::Controls);
    s.escape();
    assert_eq!(s.page, Page::Main);
    s.escape();
    assert_eq!(s.page, Page::Exit);
    s.escape();
    assert_eq!(s.page, Page::Main);
    for (w, h) in [(1280, 800), (800, 600), (640, 480), (400, 300)] {
        let l = Layout::for_state(&s, w, h);
        let (x, y, _, _) = l.button(0, Button::SinglePlayer);
        assert_eq!(
            l.hit(
                &s,
                (
                    l.origin.0 + f64::from(x + 4) * l.scale,
                    l.origin.1 + f64::from(y + 4) * l.scale
                )
            ),
            Some(Button::SinglePlayer)
        );
        assert_eq!(l.hit(&s, (-1.0, 0.0)), None);
    }
}
#[test]
fn retail_shell_uses_its_own_button_palette_and_preserves_source_pixels() {
    use yr_formats::{Palette, ShpFile};
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let art = Art::load(&fs);
    if let Some(out) = std::env::var_os("OPENYR_FRONT_CALIBRATION_PROOF") {
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let write = |name: &str, width, height, pixels: &[u8]| {
            std::fs::write(
                out.join(format!("{name}.png")),
                yr_render::png::encode_rgba(width, height, pixels),
            )
            .unwrap();
        };
        for (name, page) in [("main", Page::Main), ("single-player", Page::SinglePlayer)] {
            let mut state = State {
                front: true,
                ..State::default()
            };
            state.set(page);
            let mut pixels = vec![0; 800 * 600 * 4];
            draw(
                &mut pixels,
                800,
                600,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            write(name, 800, 600, &pixels);
        }
    }
    for (name, palette, images) in [
        ("SDTP.SHP", "SHELL.PAL", &art.top),
        ("SDWRNANM.SHP", "SHELL2.PAL", &art.warning),
        ("SDBTNANM.SHP", "SDBTNANM.PAL", &art.buttons),
    ] {
        let s = ShpFile::parse(fs.read(name).unwrap()).unwrap();
        let p = Palette::parse(fs.read(palette).unwrap()).unwrap();
        assert_eq!(images.len(), s.frames.len());
        for (i, image) in images.iter().enumerate() {
            for (index, value) in s.decode_frame_canvas(i).unwrap().into_iter().enumerate() {
                assert_eq!(
                    &image.pixels[index * 4..index * 4 + 4],
                    &if value == 0 { [0; 4] } else { p.rgba(value) },
                    "{name} frame {i}"
                );
            }
        }
    }
    let s = State {
        front: true,
        page: Page::Main,
        ..State::default()
    };
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        &art,
        Scene {
            state: &s,
            movie: None,
            preview: None,
            phase: 0,
            cursor: (-1.0, -1.0),
        },
    );
    for y in [0, 1, 2, 40, 41] {
        for x in 0..156 {
            let source = (y * 156 + x) * 4;
            let pixel = &art.buttons[2].pixels[source..source + 4];
            if pixel[3] != 0 {
                let dest = ((199 + y) * 800 + 644 + x) * 4;
                assert_eq!(
                    &frame[dest..dest + 4],
                    &[pixel[0] & 0xf8, pixel[1] & 0xfc, pixel[2] & 0xf8, pixel[3]],
                );
            }
        }
    }
}

#[test]
fn authored_previews_show_numbered_fallback_markers_with_missing_art() {
    use font8x8::{UnicodeFonts, BASIC_FONTS};

    let mut starts = [None; 8];
    starts[0] = Some((35, 25));
    starts[7] = Some((30, 44));
    let preview = Preview {
        width: 2,
        height: 2,
        rgba: [8, 20, 24, 255].repeat(4),
        authored: true,
        setup: Default::default(),
        starts,
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 40, 40),
        local_rect: (0, 0, 40, 40),
        generated_start_pixels: [None; 8],
    };
    let mut frame = vec![0; 800 * 600 * 4];
    for (page, positions) in [
        (Page::Skirmish, [(723, 56), (688, 75)]),
        (Page::ChooseMap, [(723, 57), (688, 77)]),
    ] {
        let mut state = State::default();
        state.set(page.clone());
        draw(
            &mut frame,
            800,
            600,
            &Art::default(),
            Scene {
                state: &state,
                movie: None,
                preview: Some(&preview),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        for ((x, y), digit) in positions.into_iter().zip(['1', '8']) {
            for (row, mask) in BASIC_FONTS.get(digit).unwrap().into_iter().enumerate() {
                for col in 0..8 {
                    let at = ((y + 5 + row) * 800 + x + 5 + col) * 4;
                    assert_eq!(
                        frame[at..at + 4] == [248, 236, 96, 255],
                        mask & (1 << col) != 0,
                        "{page:?} marker {digit}, glyph pixel ({col}, {row})"
                    );
                }
            }
        }
        println!("{page:?} kept sparse markers 1 and 8 at their authored positions.");
    }
}

#[test]
fn preview_markers_clip_to_the_control_and_keep_sparse_start_numbers() {
    use crate::sidebar::art::Image;
    let render = |map: &Preview, art: &Art| {
        let mut state = State::default();
        state.set(Page::Skirmish);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            art,
            Scene {
                state: &state,
                movie: None,
                preview: Some(map),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        frame
    };
    let mut map = Preview {
        width: 2,
        height: 1,
        rgba: [0, 0, 0, 255].repeat(2),
        authored: true,
        setup: Default::default(),
        starts: [None; 8],
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 2, 2),
        local_rect: (1, 1, 2, 12),
        generated_start_pixels: [None; 8],
    };
    map.starts[7] = Some((0, 0));
    let mut art = Art {
        start_markers: std::array::from_fn(|index| {
            Some(Image {
                width: 18,
                height: 18,
                pixels: if index == 7 {
                    [248, 0, 0, 255].repeat(18 * 18)
                } else {
                    [0, 252, 0, 255].repeat(18 * 18)
                },
            })
        }),
        ..Art::default()
    };
    for (local_rect, expected_rect) in [
        ((1, 1, 2, 12), (644..652, 37..51)),
        ((-146, -95, 146, 72), (780..789, 144..150)),
    ] {
        map.local_rect = local_rect;
        let starts = std::mem::take(&mut map.starts);
        let baseline = render(&map, &Art::default());
        map.starts = starts;
        let frame = render(&map, &art);
        for (index, (actual, original)) in frame
            .as_chunks::<4>()
            .0
            .iter()
            .zip(baseline.as_chunks::<4>().0)
            .enumerate()
        {
            let (x, y) = (index % 800, index / 800);
            if expected_rect.0.contains(&x) && expected_rect.1.contains(&y) {
                assert_eq!(actual, &[248, 0, 0, 255], "marker at {x},{y}");
            } else {
                assert_eq!(actual, original, "outside clipped marker at {x},{y}");
            }
        }
    }
    for (map_width, local_rect, start, authored) in [
        (0, (1, 1, 2, 12), (0, 0), true),
        (2, (1, 1, 1, 12), (0, 0), true),
        (2, (1, 1, 2, 0), (0, 0), true),
        (2, (1, 1, 2, 12), (u16::MAX, u16::MAX), true),
        (
            i32::MAX,
            (i32::MIN, i32::MIN, i32::MAX, i32::MAX),
            (0, 0),
            true,
        ),
        (2, (1, 1, 2, 12), (0, 0), false),
    ] {
        map.map_rect.2 = map_width;
        map.local_rect = local_rect;
        map.starts[7] = Some(start);
        map.authored = authored;
        assert_eq!(render(&map, &art), render(&map, &Art::default()));
    }
    map.map_rect.2 = 2;
    map.local_rect = (1, 1, 2, 12);
    map.starts[7] = Some((0, 0));
    map.authored = true;
    art.start_markers[7].as_mut().unwrap().pixels.pop();
    assert_eq!(render(&map, &art), render(&map, &Art::default()));
}

#[test]
fn retail_preview_start_markers_match_complete_original_regions() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    let mut mismatches = Vec::new();
    for (name, asset, top, expected) in [
        ("alamo", "XMP29U2.MAP", 0, 0x2913314c62930011u64),
        ("lake", "XMP08T2.MAP", 37, 0x060d22eec9926af9),
        ("killer", "XKiller.MAP", 37, 0x562cd380ba327ba9),
        ("city", "XEB1.MAP", 37, 0x1aded70f160d841d),
        ("bering", "XMP26S6.MAP", 37, 0xdd2be7a2b9f0dcbd),
        ("heck", "XMP32S8.MAP", 37, 0x753cab68b2aac751),
        ("death", "XDeath.MAP", 37, 0xc93c6001335149b5),
    ] {
        let preview = load_preview(directory.to_str().unwrap(), asset, 1).unwrap();
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(Page::Skirmish);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: Some(&preview),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        let hash = (top..155)
            .flat_map(|y| {
                let at = (y * 800 + 632) * 4;
                frame[at..at + 168 * 4].iter().copied()
            })
            .fold(0xcbf29ce484222325u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        if hash != expected {
            mismatches.push((name, hash, expected));
        }
        if let Some(path) = std::env::var_os("OPENYR_MARKER_PROOF") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
    }
    assert!(
        mismatches.is_empty(),
        "original start markers: {mismatches:?}"
    );
}

#[test]
fn start_point_indices_are_bounded_and_keep_authored_cells() {
    let ini = yr_formats::IniFile::parse("[Waypoints]\n0=97052\n1=20065\n2=-1\n3=4294967295\n4=wrong\n5=65535999\n6=65536000\n7=50027\n8=87082\n98=60060\n");
    assert_eq!(
        start_points(&ini),
        [
            Some((52, 97)),
            Some((65, 20)),
            None,
            None,
            None,
            Some((999, 65535)),
            None,
            Some((27, 50))
        ]
    );
    assert_eq!(start_points(&yr_formats::IniFile::default()), [None; 8]);
}

#[test]
fn retail_marker_art_matches_original_sprite_and_digit_pixels() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    assert!(art.start_markers.iter().all(Option::is_some));
    for (index, expected) in [(0, 0x49aba43fcef760a5u64), (1, 0xbc89e15fafcd7f89)] {
        let hash = art.start_markers[index]
            .as_ref()
            .unwrap()
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0] & 248, p[1] & 252, p[2] & 248, p[3]])
            .fold(0xcbf29ce484222325u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        assert_eq!(hash, expected, "original marker {}", index + 1);
    }
    for image in art.start_markers.iter().flatten() {
        assert_eq!(
            (image.width, image.height, image.pixels.len()),
            (18, 18, 18 * 18 * 4)
        );
        assert_eq!(
            image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] != 0)
                .count(),
            234
        );
    }
}

#[test]
fn retail_chooser_previews_match_complete_original_regions() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    let mut mismatches = Vec::new();
    for (name, asset, expected) in [
        ("alamo", "XMP29U2.MAP", 0xbd6be85001f36221u64),
        ("killer", "XKiller.MAP", 0x9e9165bc71bf17c9u64),
        ("city", "XEB1.MAP", 0x31f36c5d27661ae1u64),
        ("bering", "XMP26S6.MAP", 0x48d61eceda06bcc9u64),
        ("heck", "XMP32S8.MAP", 0x6a53eb9b57f7b6bdu64),
        ("death", "XDeath.MAP", 0xf150eef1077fff65u64),
    ] {
        let preview = load_preview(directory.to_str().unwrap(), asset, 1).unwrap();
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(Page::ChooseMap);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: Some(&preview),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        // #164 retains the one-pixel gap at Killer Instinct's second marker.
        // Check its complete remaining region; the other five crops are unmasked.
        let mut hash = 0xcbf29ce484222325u64;
        for y in 37..155 {
            for x in 632..800 {
                if name == "killer" && (709..728).contains(&x) && (80..98).contains(&y) {
                    continue;
                }
                for byte in &frame[(y * 800 + x) * 4..(y * 800 + x + 1) * 4] {
                    hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
                }
            }
        }
        if hash != expected {
            mismatches.push((name, hash, expected));
        }
        if let Some(path) = std::env::var_os("OPENYR_CHOOSER_PROOF") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
    }
    assert!(
        mismatches.is_empty(),
        "original chooser previews: {mismatches:?}"
    );
}

#[test]
fn retail_battle_catalog_previews_every_available_map() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let entries = crate::menu::maps::catalog(&fs).unwrap();
    assert_eq!(entries.len(), 91);
    for entry in entries {
        let preview = load_preview(directory.to_str().unwrap(), &entry.asset, 1)
            .unwrap_or_else(|error| panic!("{}: {error}", entry.asset));
        assert!(preview.width > 0 && preview.height > 0, "{}", entry.asset);
        assert_eq!(
            preview.rgba.len(),
            preview.width as usize * preview.height as usize * 4
        );
        assert!(
            preview.starts.iter().filter(|s| s.is_some()).count() >= 2,
            "{}",
            entry.asset
        );
    }
}

#[test]
fn skirmish_slider_thumbs_render_at_their_grab_positions() {
    use crate::menu::setup::{Field, Setup};

    let mut pcx = vec![0; 128];
    pcx[..4].copy_from_slice(&[0x0a, 5, 1, 8]);
    pcx[8..10].copy_from_slice(&11u16.to_le_bytes());
    pcx[10..12].copy_from_slice(&21u16.to_le_bytes());
    pcx[65] = 1;
    pcx[66..68].copy_from_slice(&12u16.to_le_bytes());
    for _ in 0..22 {
        pcx.extend([0xcc, 1]);
    }
    pcx.push(0x0c);
    let palette = pcx.len();
    pcx.resize(palette + 768, 0);
    pcx[palette + 3..palette + 6].copy_from_slice(&[64, 144, 216]);
    let mut mix = 1u16.to_le_bytes().to_vec();
    let size = (pcx.len() as u32).to_le_bytes();
    mix.extend(size);
    mix.extend(0x5c26a605u32.to_le_bytes());
    mix.extend(0u32.to_le_bytes());
    mix.extend(size);
    mix.extend(pcx);
    let authored = Art::load(&yr_assets::AssetFs::from_files(vec![(
        "LOCALMD.MIX".into(),
        mix,
    )]));
    let fallback = Art::default();
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.set(Page::Skirmish);
    let out = std::env::var_os("OPENYR_SETUP_THUMB_PROOF").map(std::path::PathBuf::from);
    let render = |state: &State, art: &Art, name| {
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            art,
            Scene {
                state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        if let Some(out) = &out {
            std::fs::write(
                out.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        frame
    };

    for (name, credits, units, expected_x) in [
        ("min", 5000, 0, 405),
        ("mid", 7500, 5, 438),
        ("max", 10000, 10, 471),
    ] {
        state.setup.set(Field::Credits, credits);
        state.setup.set(Field::Units, units);
        let missing = render(&state, &fallback, format!("fallback-{name}"));
        let loaded = render(&state, &authored, format!("authored-{name}"));
        for field in [Field::Credits, Field::Units] {
            let x = state.setup.thumb_x(field);
            let y = Setup::y(field);
            assert_eq!(x, expected_x);
            let pixel = |frame: &[u8], x: i32, y: i32| -> [u8; 4] {
                frame[((y * 800 + x) * 4) as usize..][..4]
                    .try_into()
                    .unwrap()
            };
            println!(
                "{name} {field:?} thumb at ({x},{y}), fallback edge {:?}",
                pixel(&missing, x, y)
            );
            assert_eq!(pixel(&missing, x, y), [160, 188, 192, 255]);
            assert_eq!(pixel(&missing, x + 6, y + 10), [128, 128, 128, 255]);
            assert_eq!(pixel(&loaded, x + 6, y + 10), [64, 144, 216, 255]);
            assert_ne!(pixel(&missing, x + 12, y + 10), [128, 128, 128, 255]);
            let mut input = state.setup.clone();
            input.press(field, x + 11);
            assert_eq!(input.value(field), state.setup.value(field));
        }
    }
}

#[test]
fn retail_setup_sliders_match_complete_original_captures() {
    let directory = retail_directory();
    if !directory.is_dir() {
        return;
    }
    let fs = yr_assets::AssetFs::open(&directory).unwrap();
    let art = Art::load(&fs);
    let preview = load_preview(directory.to_str().unwrap(), "XMP29U2.MAP", 1).unwrap();
    let mut mismatches = Vec::new();
    for (name, money, units, expected) in [
        ("setup-initial", 10000, 10, 0xbe2e10c6611e7645u64),
        ("setup-both-max", 10000, 10, 0xe682f6cc82481545u64),
        ("setup-credits-min", 5000, 10, 0xc544bd7e870b18d9u64),
        ("setup-both-min", 5000, 0, 0x82e5b625daaeaa25u64),
        ("setup-both-mid", 7400, 5, 0xa545223260222399u64),
    ] {
        let mut state = State {
            front: true,
            ..State::default()
        };
        state.set(Page::Skirmish);
        state.map_name = "XMP29U2.MAP".into();
        state.setup.update_profile(preview.setup);
        if name != "setup-initial" {
            state.setup.set(crate::menu::setup::Field::Credits, money);
            if name != "setup-credits-min" {
                state.setup.set(crate::menu::setup::Field::Units, units);
            }
        }
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: Some(&preview),
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        let hash = (310..364)
            .flat_map(|y| {
                frame[(y * 800 + 300) * 4..(y * 800 + 536) * 4]
                    .iter()
                    .copied()
            })
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        if hash != expected {
            mismatches.push((name, hash, expected));
        }
        if let Some(path) = std::env::var_os("OPENYR_SETUP_PROOF") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
    }
    assert!(
        mismatches.is_empty(),
        "Complete original sliders: {mismatches:?}"
    );
}

#[test]
fn front_art_groups_survive_unrelated_shell_palette_failures() {
    fn solid_shp(width: u16, height: u16, frames: u16) -> Vec<u8> {
        let mut bytes: Vec<u8> = [0, width, height, frames]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        let offset = 8 + 24 * u32::from(frames);
        for _ in 0..frames {
            bytes.extend([0, 0, width, height].into_iter().flat_map(u16::to_le_bytes));
            bytes.extend([1, 0, 0, offset].into_iter().flat_map(u32::to_le_bytes));
        }
        bytes.resize(
            offset as usize + usize::from(width) * usize::from(height),
            1,
        );
        bytes
    }

    fn palette(rgb: [u8; 3]) -> Vec<u8> {
        let mut palette = vec![0; 768];
        palette[3..6].copy_from_slice(&rgb);
        palette
    }

    fn widget(width: u16, height: u16) -> Vec<u8> {
        let mut pcx = vec![0; 128];
        pcx[..4].copy_from_slice(&[0x0a, 5, 1, 8]);
        pcx[8..10].copy_from_slice(&(width - 1).to_le_bytes());
        pcx[10..12].copy_from_slice(&(height - 1).to_le_bytes());
        pcx[65] = 1;
        pcx[66..68].copy_from_slice(&width.to_le_bytes());
        for _ in 0..height {
            let mut remaining = width;
            while remaining > 0 {
                let run = remaining.min(63);
                pcx.extend([0xc0 | run as u8, 1]);
                remaining -= run;
            }
        }
        pcx.push(0x0c);
        pcx.extend(palette([64, 144, 216]));
        pcx
    }

    fn mix(entries: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
        let size: usize = entries.iter().map(|(_, data)| data.len()).sum();
        let mut mix = (entries.len() as u16).to_le_bytes().to_vec();
        mix.extend((size as u32).to_le_bytes());
        let mut offset = 0;
        for (id, data) in &entries {
            let size = data.len() as u32;
            mix.extend([*id, offset, size].into_iter().flat_map(u32::to_le_bytes));
            offset += size;
        }
        mix.extend(entries.into_iter().flat_map(|(_, data)| data));
        mix
    }

    let mut font = b"fonT".to_vec();
    font.extend([8u32, 1, 2, 3, 1, 3].into_iter().flat_map(u32::to_le_bytes));
    font.resize(28 + 65536 * 2, 0);
    font[28 + 2 * usize::from(b'8')] = 1;
    font.extend([3, 0b1010_0000, 0b0100_0000]);

    let files = [
        ("GAME.FNT", font),
        ("MNSCRNL.SHP", solid_shp(632, 568, 1)),
        ("SDBTNBKGD.SHP", solid_shp(168, 42, 1)),
        ("SDBTNANM.SHP", solid_shp(156, 42, 17)),
        (
            "NTRLMD.MIX",
            mix(vec![
                (0x1fb68421, solid_shp(632, 568, 1)),
                (0xd833dd7e, palette([8, 12, 16])),
                (0x2eec89db, solid_shp(632, 568, 1)),
                (0x78a45e31, palette([16, 12, 8])),
            ]),
        ),
        (
            "LOCALMD.MIX",
            mix([
                (0xeec2554b, 22),
                (0x85ff1b15, 22),
                (0x145c99ef, 30),
                (0x3085cabc, 2),
                (0xe50a2b3a, 2),
            ]
            .into_iter()
            .map(|(id, h)| (id, widget(18, h)))
            .chain([(0x3b7f5065, solid_shp(18, 18, 1))])
            .collect()),
        ),
        (
            "LOCAL.MIX",
            mix([(0x4c8719b4, 8), (0x802d192a, 114), (0x25b63aad, 10)]
                .map(|(id, w)| (id, widget(w, 24)))
                .to_vec()),
        ),
    ];
    let palettes = ["SHELL.PAL", "SHELL2.PAL", "SDBTNANM.PAL"];
    for (case, omitted, invalid) in [
        ("complete", None, false),
        ("missing-shell", Some(0), false),
        ("missing-shell2", Some(1), false),
        ("missing-buttons", Some(2), false),
        ("invalid-buttons", Some(2), true),
    ] {
        let mut input = files.to_vec();
        for (index, name) in palettes.into_iter().enumerate() {
            if omitted != Some(index) {
                input.push((name, palette([24, 20, 16])));
            } else if invalid {
                input.push((name, vec![1]));
            }
        }
        let fs = yr_assets::AssetFs::from_files(
            input
                .into_iter()
                .map(|(name, data)| (name.into(), data))
                .collect(),
        );
        let art = Art::load(&fs);
        assert!(art.start_markers[..7].iter().all(Option::is_none), "{case}");
        assert_eq!(art.start_markers[7].is_some(), omitted != Some(0), "{case}");
        let render = |page, name| {
            let state = State {
                front: true,
                page,
                ..Default::default()
            };
            let mut frame = vec![0; 800 * 600 * 4];
            draw(
                &mut frame,
                800,
                600,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            if case == "missing-shell" {
                if let Some(out) = std::env::var_os("OPENYR_PARTIAL_ART_PROOF") {
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(
                        std::path::PathBuf::from(out).join(format!("{name}.png")),
                        yr_render::png::encode_rgba(800, 600, &frame),
                    )
                    .unwrap();
                }
            }
            frame
        };
        let pixel = |frame: &[u8], x: usize, y: usize| {
            let at = (y * 800 + x) * 4;
            <[u8; 4]>::try_from(&frame[at..at + 4]).unwrap()
        };
        let setup = render(Page::Skirmish, "skirmish");
        let chooser = render(Page::ChooseMap, "chooser");
        println!(
            "{case}: setup {:?}, chooser {:?}, scrollbar {:?}, value well {:?}",
            pixel(&setup, 10, 10),
            pixel(&chooser, 10, 10),
            pixel(&chooser, 517, 129),
            pixel(&setup, 487, 316),
        );
        assert_eq!(pixel(&setup, 10, 10), [32, 48, 64, 255], "{case}");
        assert_eq!(pixel(&chooser, 10, 10), [64, 48, 32, 255], "{case}");
        assert_eq!(pixel(&chooser, 517, 129), [64, 144, 216, 255], "{case}");
        assert_eq!(pixel(&setup, 487, 316), [64, 144, 216, 255], "{case}");
        assert_eq!(art.background.is_some(), omitted != Some(0), "{case}");
        assert_eq!(art.button_back.is_some(), omitted != Some(1), "{case}");
        assert_eq!(
            art.buttons.len(),
            if omitted == Some(2) { 0 } else { 17 },
            "{case}"
        );
    }
}

#[test]
fn skirmish_preview_caption_follows_the_active_mode() {
    use crate::{
        menu::setup::Field,
        sidebar::{text::Typeface, Canvas},
    };
    let art = Art::default();
    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let starts = [
        Some((1, 1)),
        Some((2, 2)),
        Some((3, 3)),
        None,
        None,
        None,
        None,
        None,
    ];
    state.setup.set_starts(
        &starts,
        [true, true, true, false, false, false, false, false],
    );

    let face = Typeface(None);
    let ink = [248, 252, 0, 255];
    let mut frame = vec![0; 800 * 600 * 4];
    for (enabled, label) in [(0, "Battle"), (1, "Free For All"), (0, "Battle")] {
        state.setup.set(Field::FreeForAll, enabled);
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        let mut expected = vec![0; 136 * 16 * 4];
        Canvas {
            frame: &mut expected,
            width: 136,
            height: 16,
            face,
        }
        .text(((136 - face.width(label)) / 2, 0), label, ink, 28);
        for (row, expected) in expected.as_chunks::<{ 136 * 4 }>().0.iter().enumerate() {
            let at = ((167 + row) * 800 + 650) * 4;
            assert!(
                frame[at..at + 136 * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected.as_chunks::<4>().0)
                    .all(|(actual, expected)| (*actual == ink) == (*expected == ink)),
                "{label} caption mismatch in row {row}"
            );
        }
        println!("Skirmish preview showed the complete {label} caption.");
    }
}

#[test]
fn skirmish_preview_captions_keep_tall_glyphs_apart() {
    let mut state = State {
        front: true,
        page: Page::Skirmish,
        map_name: "NORTH.MAP".into(),
        ..Default::default()
    };
    state.maps.entries.push(crate::menu::maps::MapChoice {
        asset: state.map_name.clone(),
        title: "Community Skirmish North Pass".into(),
    });
    let preview = Preview {
        width: 2,
        height: 1,
        rgba: vec![64, 128, 96, 255, 96, 160, 112, 255],
        authored: true,
        setup: Default::default(),
        starts: [None; 8],
        free_for_all_starts: [false; 8],
        map_rect: (0, 0, 0, 0),
        local_rect: (0, 0, 0, 0),
        generated_start_pixels: [None; 8],
    };
    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(22);
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: Some(&preview),
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let differing_pixels = |a: &[u8], b: &[u8]| {
            let a = a.as_chunks::<4>().0;
            let b = b.as_chunks::<4>().0;
            (edge(167)..edge(221))
                .map(|y| {
                    let row = y * width as usize;
                    let range = row + edge(650)..row + edge(786);
                    a[range.clone()]
                        .iter()
                        .zip(&b[range])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let actual = render(&tall);
        let fallback = render(&Art::default());
        let different = differing_pixels(&actual, &fallback);
        assert!(differing_pixels(&render(&fitting), &fallback) > 0);
        if let Some(out) =
            std::env::var_os("OPENYR_PREVIEW_CAPTION_FONT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("skirmish-preview.png"),
                yr_render::png::encode_rgba(width, height, &actual),
            )
            .unwrap();
        }
        println!("Skirmish {width}x{height}, phase 0: {different} preview caption pixels differ from the fitting fallback");
        differences.push(different);
    }
    assert_eq!(
        differences,
        [0, 0],
        "tall Skirmish preview captions overlap"
    );
}

#[test]
fn compact_skirmish_fields_show_complete_start_and_team_labels() {
    use crate::{
        menu::setup::Field,
        sidebar::{text::Typeface, Canvas},
    };

    let art = Art::default();
    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let mut starts = [None; 8];
    starts[2] = Some((1, 1));
    state.setup.set_starts(&starts, [false; 8]);
    let face = Typeface(None);
    let gray = [128, 128, 128, 255];
    for explicit in [false, true] {
        if explicit {
            state.setup.set(Field::Start(0), 3);
            state.setup.set(Field::Team(0), 2);
        }
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        let name = if explicit { "explicit" } else { "default" };
        if let Some(out) = std::env::var_os("OPENYR_COMPACT_LABEL_PROOF") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                std::path::PathBuf::from(out).join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }

        for row in 0..2 {
            let chosen = explicit && row == 0;
            for (field, label) in [
                (Field::Start(row), if chosen { "3" } else { "Auto" }),
                (Field::Team(row), if chosen { "2" } else { "---" }),
            ] {
                let (x, y, w, _) = field.rect();
                let width = face.width(label);
                let label_x = if chosen { x + 4 } else { x + 2 };
                let mut expected = vec![0; (width * 8 * 4) as usize];
                Canvas {
                    frame: &mut expected,
                    width: width as u32,
                    height: 8,
                    face,
                }
                .text((0, 0), label, gray, 4);
                let matches = (0..8).all(|row| {
                    (0..width).all(|col| {
                        let src = ((row * width + col) * 4) as usize;
                        let at = (((y + 3 + row) * 800 + label_x + col) * 4) as usize;
                        (expected[src..src + 4] == gray) == (frame[at..at + 4] == gray)
                    })
                });
                println!("{name} {field:?} {label}: full glyph mask {matches}");
                assert!(matches);
                if !chosen {
                    let arrow = (((y + 9) * 800 + x + w - 5) * 4) as usize;
                    assert_eq!(frame[arrow..arrow + 4], gray, "{field:?} dropdown cue");
                }
            }
        }
    }
}

#[test]
fn options_checkbox_captions_stay_inside_their_rows() {
    use yr_formats::{CsfEntry, CsfFile};

    let state = State {
        front: true,
        page: Page::Options,
        keyboard_focus: true,
        focus: 3,
        ..Default::default()
    };
    assert_eq!(state.buttons()[3], (Button::Tooltips, true));
    let long = "Show extra tooltips on the battlefield";
    let clipped: String = long.chars().take(21).collect();
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |rows: Option<u32>, label: &str| {
            let mut art = rows.map_or_else(Art::default, authored_menu_font);
            art.strings = Some(CsfFile {
                version: 3,
                entries: vec![CsfEntry {
                    label: "GUI:Tooltips".into(),
                    value: Some(label.into()),
                    sound: None,
                }],
            });
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let changed = |a: &[u8], b: &[u8], (left, top, right, bottom)| {
            (edge(top)..edge(bottom))
                .flat_map(|y| {
                    let row = y * width as usize;
                    row + edge(left)..row + edge(right)
                })
                .filter(|&i| a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4])
                .count()
        };
        let visible = render(None, long);
        if let Some(out) =
            std::env::var_os("OPENYR_OPTIONS_CHECKBOX_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("options-checkbox.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        let wide = changed(&visible, &render(None, &clipped), (140, 306, 632, 330));
        let fallback = render(None, "Tooltips");
        let tall = changed(
            &render(Some(32), "Tooltips"),
            &fallback,
            (140, 306, 336, 386),
        );
        let fitting = render(Some(16), "Tooltips");
        assert!(changed(&fitting, &fallback, (166, 306, 336, 322)) > 0);
        assert_eq!(changed(&fitting, &fallback, (140, 322, 336, 330)), 0);
        println!("{width}x{height} Options checkboxes: {wide} long-label and {tall} tall-font pixels differ");
        differences.push((wide, tall));
    }
    assert_eq!(differences, [(0, 0); 2], "checkbox text exceeds the row");
}

#[test]
fn options_scroll_caption_clears_the_speed_and_slider() {
    use yr_formats::{CsfEntry, CsfFile};

    let mut state = State {
        front: true,
        page: Page::Options,
        ..Default::default()
    };
    state.settings.scroll = 3;
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |label: &str, rows: Option<u32>| {
            let mut art = rows.map_or_else(Art::default, authored_menu_font);
            art.strings = Some(CsfFile {
                version: 3,
                entries: vec![CsfEntry {
                    label: "GUI:ScrollRate".into(),
                    value: Some(label.into()),
                    sound: None,
                }],
            });
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let changed = |a: &[u8], b: &[u8], (left, top, right, bottom)| {
            let a = a.as_chunks::<4>().0;
            let b = b.as_chunks::<4>().0;
            (edge(top)..edge(bottom))
                .map(|y| {
                    let row = y * width as usize;
                    let span = row + edge(left)..row + edge(right);
                    a[span.clone()]
                        .iter()
                        .zip(&b[span])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let visible = render("Scrolling camera responsiveness", None);
        let expected = render("Scrolling camera", None);
        let fitting = render("Scroll Rate", Some(22));
        let fallback = render("Scroll Rate", None);
        assert!(
            changed(&fitting, &fallback, (357, 306, 538, 328)) > 0,
            "a fitting bitmap stays visible"
        );
        assert_eq!(changed(&fitting, &fallback, (355, 328, 540, 354)), 0);
        if let Some(out) =
            std::env::var_os("OPENYR_OPTIONS_SCROLL_CAPTION_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("options-scroll.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        let wide = changed(&visible, &expected, (350, 306, 632, 330));
        let tall = changed(
            &render("Scroll Rate", Some(32)),
            &fallback,
            (355, 306, 540, 354),
        );
        println!("{width}x{height} Scroll Rate: {wide} overlong-caption and {tall} tall-font pixels differ from the fitting reference");
        differences.push((wide, tall));
    }
    assert_eq!(
        differences,
        [(0, 0); 2],
        "the captions fit above the slider"
    );
}

#[test]
fn options_volume_captions_fit_their_controls() {
    use yr_formats::{CsfEntry, CsfFile};

    let mut state = State {
        front: true,
        page: Page::Options,
        ..Default::default()
    };
    state.settings.volume = [0, 7, 7];
    let captions = [
        ("GUI:MusicVolume", "Music volume adjustment"),
        ("GUI:SoundVolume", "Sound effects level"),
        ("GUI:VoiceVolume", "Voice playback level"),
    ];
    let mut overflow = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |columns| {
            let art = Art {
                strings: Some(CsfFile {
                    version: 3,
                    entries: captions
                        .into_iter()
                        .map(|(label, caption)| CsfEntry {
                            label: label.into(),
                            value: Some(caption.chars().take(columns).collect()),
                            sound: None,
                        })
                        .collect(),
                }),
                ..Art::default()
            };
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let visible = render(usize::MAX);
        // The authored fallback advances eight pixels per character.
        let expected = render(16);
        if width == 800 {
            if let Some(out) = std::env::var_os("OPENYR_OPTIONS_VOLUME_CAPTION_PROOF") {
                std::fs::write(
                    std::path::PathBuf::from(out).join("options.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
        }
        let differing_pixels = visible
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        println!("{width}x{height} Options volume row: {differing_pixels} differing pixels");
        if differing_pixels != 0 {
            overflow.push((width, height, differing_pixels));
        }
    }
    assert!(
        overflow.is_empty(),
        "volume captions exceed their controls: {overflow:?}"
    );
}

#[test]
fn options_volume_captions_clear_slider_borders() {
    let state = State {
        front: true,
        page: Page::Options,
        ..Default::default()
    };
    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(23);
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        let render = |art: &Art| {
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                art,
                Scene {
                    state: &state,
                    movie: None,
                    preview: None,
                    phase: 0,
                    cursor: (-1.0, -1.0),
                },
            );
            frame
        };
        let layout = Layout::for_state(&state, width, height);
        let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
        let fallback = render(&Art::default());
        let changed = |frame: &[u8], top, bottom| {
            let a = frame.as_chunks::<4>().0;
            let b = fallback.as_chunks::<4>().0;
            (edge(top)..edge(bottom))
                .map(|y| {
                    let row = y * width as usize;
                    let range = row + edge(121)..row + edge(547);
                    a[range.clone()]
                        .iter()
                        .zip(&b[range])
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .sum::<usize>()
        };
        let visible = render(&tall);
        let fitting = render(&fitting);
        assert!(changed(&fitting, 445, 468) > 0, "fitting font");
        assert_eq!(changed(&fitting, 468, 495), 0, "fitting borders");
        if let Some(out) =
            std::env::var_os("OPENYR_OPTIONS_VOLUME_HEIGHT_PROOF").filter(|_| width == 800)
        {
            std::fs::write(
                std::path::PathBuf::from(out).join("options-volume.png"),
                yr_render::png::encode_rgba(width, height, &visible),
            )
            .unwrap();
        }
        let caption = changed(&visible, 445, 468);
        let sliders = changed(&visible, 468, 495);
        println!("Options {width}x{height}, phase 0: {caption} caption and {sliders} slider pixels differ from the fitting fallback");
        differences.push((caption, sliders));
    }
    assert_eq!(
        differences,
        [(0, 0), (0, 0)],
        "tall volume captions overflowed their rows"
    );
}

#[test]
fn localized_keyboard_action_captions_fit_the_buttons() {
    use crate::menu::options::AttackKey;
    use yr_formats::{CsfEntry, CsfFile};

    let state = State {
        front: true,
        page: Page::Keyboard,
        keyboard_focus: true,
        focus: 1,
        proposed_key: Some(AttackKey::U),
        ..Default::default()
    };
    let captions = [
        (
            "GUI:Assign",
            "Assign this keyboard shortcut to the selected command",
        ),
        (
            "GUI:ResetAll",
            "Reset all keyboard shortcuts to their default values",
        ),
    ];
    let mut overflows = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for (bitmap, fitting_columns) in [(false, 15), (true, 13)] {
            let render = |columns| {
                let mut art = if bitmap {
                    authored_menu_font(8)
                } else {
                    Art::default()
                };
                art.strings = Some(CsfFile {
                    version: 3,
                    entries: captions
                        .into_iter()
                        .map(|(label, text)| CsfEntry {
                            label: label.into(),
                            value: Some(text.chars().take(columns).collect()),
                            sound: None,
                        })
                        .collect(),
                });
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    &art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                frame
            };
            let visible = render(usize::MAX);
            // The 122-pixel interior fits 15 fallback columns or 13 bitmap columns.
            let expected = render(fitting_columns);
            if let Some(out) = std::env::var_os("OPENYR_KEYBOARD_LABEL_WIDTH_PROOF")
                .filter(|_| width == 800 && bitmap)
            {
                std::fs::write(
                    std::path::PathBuf::from(out).join("keyboard-labels.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
            let pixels = visible
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            println!("Keyboard {width}x{height}, bitmap={bitmap}, phase 0: {pixels} pixels differ from the fitting labels");
            overflows.push(pixels);
        }
    }
    assert_eq!(overflows, [0; 4], "translated Keyboard captions overflowed");
}

#[test]
fn keyboard_hotkey_prompt_clears_the_focus_underline() {
    use crate::menu::options::AttackKey;
    use yr_formats::{CsfEntry, CsfFile};

    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for (awaiting_key, proposed_key) in
            [(false, None), (true, None), (false, Some(AttackKey::G))]
        {
            let state = State {
                front: true,
                page: Page::Keyboard,
                awaiting_key,
                proposed_key,
                keyboard_focus: true,
                focus: 0,
                ..Default::default()
            };
            let render = |rows: Option<u32>, keyboard_focus| {
                let mut art = rows.map_or_else(Art::default, authored_menu_font);
                // Isolate the prompt from the heading above the editor.
                art.strings = Some(CsfFile {
                    version: 3,
                    entries: vec![CsfEntry {
                        label: "GUI:PressShortcut".into(),
                        value: Some(String::new()),
                        sound: None,
                    }],
                });
                let mut state = state.clone();
                state.keyboard_focus = keyboard_focus;
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    &art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                frame
            };
            let layout = Layout::for_state(&state, width, height);
            assert_eq!(state.buttons()[0], (Button::NewKey, true));
            let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
            let changed = |a: &[u8], b: &[u8], top, bottom| {
                let a = a.as_chunks::<4>().0;
                let b = b.as_chunks::<4>().0;
                (edge(top)..edge(bottom))
                    .map(|y| {
                        let row = y * width as usize;
                        let span = row + edge(94)..row + edge(285);
                        a[span.clone()]
                            .iter()
                            .zip(&b[span])
                            .filter(|(a, b)| a != b)
                            .count()
                    })
                    .sum::<usize>()
            };
            let fallback = render(None, true);
            let visible = render(Some(32), true);
            let fitting = render(Some(20), true);
            assert!(changed(&fitting, &fallback, 400, 420) > 0);
            assert_eq!(changed(&fitting, &fallback, 420, 432), 0);
            assert!(changed(&fitting, &render(Some(20), false), 420, 422) > 0);
            if let Some(out) = std::env::var_os("OPENYR_HOTKEY_PROMPT_PROOF")
                .filter(|_| width == 800 && awaiting_key)
            {
                std::fs::write(
                    std::path::PathBuf::from(out).join("hotkey-prompt.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
            let prompt = changed(&visible, &fallback, 400, 420);
            let strip = changed(&visible, &fallback, 420, 432);
            println!("{width}x{height}, awaiting={awaiting_key}, proposed={proposed_key:?}: {prompt} prompt and {strip} lower pixels differ from fallback");
            differences.push((prompt, strip));
        }
    }
    assert_eq!(
        differences,
        [(0, 0); 6],
        "the tall prompt enters the underline"
    );
}

#[test]
fn keyboard_action_captions_clear_the_focus_underline() {
    use crate::menu::options::AttackKey;

    let tall = authored_menu_font(32);
    let fitting = authored_menu_font(20);
    let mut differences = Vec::new();
    for (width, height) in [(800, 600), (640, 480)] {
        for button in [Button::AssignKey, Button::ResetKeys] {
            let mut state = State {
                front: true,
                page: Page::Keyboard,
                keyboard_focus: true,
                proposed_key: Some(AttackKey::G),
                ..Default::default()
            };
            state.focus = state
                .buttons()
                .iter()
                .position(|entry| *entry == (button, true))
                .unwrap();
            let layout = Layout::for_state(&state, width, height);
            let (x, y, w, h) = layout.button(state.focus, button);
            let edge = |at: i32| (f64::from(at) * layout.scale).ceil() as usize;
            let render = |art: &Art| {
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(
                    &mut frame,
                    width,
                    height,
                    art,
                    Scene {
                        state: &state,
                        movie: None,
                        preview: None,
                        phase: 0,
                        cursor: (-1.0, -1.0),
                    },
                );
                frame
            };
            let fallback = render(&Art::default());
            let changed = |frame: &[u8], top, bottom| {
                let a = frame.as_chunks::<4>().0;
                let b = fallback.as_chunks::<4>().0;
                (edge(top)..edge(bottom))
                    .map(|py| {
                        let row = py * width as usize;
                        let range = row + edge(x)..row + edge(x + w);
                        a[range.clone()]
                            .iter()
                            .zip(&b[range])
                            .filter(|(a, b)| a != b)
                            .count()
                    })
                    .sum::<usize>()
            };
            let visible = render(&tall);
            let fitting_frame = render(&fitting);
            let underline_y = y + h - if width < 800 { 2 } else { 1 };
            let cue = (edge(underline_y) * width as usize + edge(x + 4)) * 4;
            assert_eq!(visible[cue..cue + 4], [248, 252, 0, 255]);
            assert!(changed(&fitting_frame, y + 3, underline_y) > 0);
            assert_eq!(changed(&fitting_frame, underline_y, y + 35), 0);
            if let Some(out) = std::env::var_os("OPENYR_KEYBOARD_ACTION_CAPTION_PROOF")
                .filter(|_| width == 800 && button == Button::AssignKey)
            {
                std::fs::write(
                    std::path::PathBuf::from(out).join("keyboard-actions.png"),
                    yr_render::png::encode_rgba(width, height, &visible),
                )
                .unwrap();
            }
            let caption = changed(&visible, y + 3, underline_y);
            let underneath = changed(&visible, underline_y, y + 35);
            println!("Keyboard {width}x{height}, {button:?}, phase 0: {caption} caption and {underneath} underline or lower pixels differ from fallback");
            differences.push((caption, underneath));
        }
    }
    assert_eq!(differences, [(0, 0); 4], "tall action captions overflowed");
}

#[test]
fn retail_options_and_keyboard_match_original_menu_regions() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let art = Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.settings.volume = [0, 7, 7];
    for (page, regions) in [
        (
            Page::Options,
            vec![
                ((0, 495, 632, 73), 0x26751a5507db91b1u64),
                ((29, 29, 170, 18), 0xd941bc244dd21061),
                ((140, 306, 95, 18), 0xe913ef6702c78461),
                ((121, 468, 133, 26), 0x217e6f0015514555),
                ((267, 468, 133, 26), 0x974645de4f178b81),
                ((414, 468, 133, 26), 0xb8609560ca6d48f1),
                ((644, 199, 156, 42), 0x5b9d1827ba0487ed),
                ((644, 535, 156, 42), 0x84ab987638a33ca5),
                ((635, 9, 163, 18), 0x4b47a71d3d88ce69),
            ],
        ),
        (
            Page::Keyboard,
            vec![
                ((0, 495, 632, 73), 0x26751a5507db91b1),
                ((95, 111, 200, 16), 0x346592de174a4a11),
                ((336, 111, 205, 16), 0x427e987afe20efbd),
                ((104, 73, 439, 19), 0x7cc98cdb99d6bc68),
                ((644, 535, 156, 42), 0x7b9b2a941af571b1),
                ((635, 9, 163, 18), 0x4106dc031e341c49),
            ],
        ),
    ] {
        state.set(page);
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state: &state,
                phase: 0,
                movie: None,
                preview: None,
                cursor: (-1.0, -1.0),
            },
        );
        for ((x, y, w, h), expected) in regions {
            let hash = (y..y + h)
                .flat_map(|row| &frame[(row * 800 + x) * 4..(row * 800 + x + w) * 4])
                .fold(0xcbf29ce484222325u64, |v, b| {
                    (v ^ u64::from(*b)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(hash, expected, "{:?} at ({x},{y},{w},{h})", state.page);
        }
    }
}

#[test]
fn team_colours_follow_skirmish_order_without_reassigning_save_ids() {
    use crate::menu::setup::Field;
    let art = Art::load(&yr_assets::AssetFs::from_files(vec![(
        "RULESMD.INI".into(),
        b"[Colors]\nGold=43,239,255\nDarkRed=0,230,255\nDarkBlue=153,214,212\n\
        DarkGreen=81,200,210\nOrange=25,230,255\nPurple=201,201,189\n\
        DarkSky=131,200,230\nMagenta=221,102,255\n"
            .to_vec(),
    )]));
    let custom = Art::load(&yr_assets::AssetFs::from_files(vec![(
        "RULESMD.INI".into(),
        b"[Colors]\nGold=0,0,80\nDarkBlue=0,0,35\n".to_vec(),
    )]));
    assert_eq!(custom.colors[0], [80; 3]);
    assert_eq!(custom.colors[2], [35; 3]);
    let mut state = State {
        front: true,
        page: Page::Skirmish,
        ..Default::default()
    };
    let render = |state: &State| {
        let mut frame = vec![0; 800 * 600 * 4];
        draw(
            &mut frame,
            800,
            600,
            &art,
            Scene {
                state,
                movie: None,
                preview: None,
                phase: 0,
                cursor: (-1.0, -1.0),
            },
        );
        frame
    };
    let field = Field::Color(0);
    let other = Field::Color(1);
    assert_eq!(
        state.setup.choices(field),
        ["Yellow", "Red", "Blue", "Green", "Orange", "Cyan", "Purple", "Pink"]
    );
    // Sample the same point as the eight original selector captures.
    for (slot, expected) in [
        [216, 224, 8],
        [248, 24, 24],
        [40, 116, 224],
        [56, 208, 40],
        [248, 160, 24],
        [48, 212, 224],
        [144, 40, 184],
        [248, 152, 232],
    ]
    .into_iter()
    .enumerate()
    {
        state.setup.config.players[1].color = if slot == 1 { 0 } else { 1 };
        state.setup.set(field, slot as i64);
        let frame = render(&state);
        let at = (70 * 800 + 436) * 4;
        assert_eq!(frame[at..at + 3], expected, "slot {slot}");
    }
    state.setup.config.players[0].color = 5;
    state.setup.press(field, 436);
    assert_eq!(state.setup.popup.unwrap().selected, 6);
    assert!(!state.setup.available(other, 6));
    assert!(state.setup.available(other, 5));
    // Selector swatches use the menu compositor's unexpanded RGB565 values.
    let cyan = [48, 212, 224];
    let purple = [144, 40, 184];
    for (row, swatch) in [(6, purple), (5, cyan)] {
        let frame = render(&state);
        let pixel = |x: usize, y: usize| &frame[(800 * y + x) * 4..(800 * y + x) * 4 + 3];
        assert_eq!(pixel(436, 70), swatch);
        let (x, y, _, _) = state.setup.popup_rect().unwrap();
        assert_eq!(pixel(x as usize + 10, y as usize + 5 * 22 + 10), cyan);
        assert_eq!(pixel(x as usize + 10, y as usize + 6 * 22 + 10), purple);
        assert_eq!(state.setup.popup.unwrap().selected, row);
        if let Some(dir) = std::env::var_os("OPENYR_TEAM_PROOF") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("selector-{row}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        if row == 6 {
            state.setup.popup_move(-1);
            state.setup.popup_accept();
            assert_eq!(state.setup.config.players[0].color, 6);
            assert!(!state.setup.available(other, 5));
            assert!(state.setup.available(other, 6));
            state.setup.press(field, 436);
        }
    }
    let (x, y, _, _) = state.setup.popup_rect().unwrap();
    state.setup.popup_hit(Some((x + 10, y + 6 * 22 + 8)));
    assert_eq!(state.setup.config.players[0].color, 5);
}
