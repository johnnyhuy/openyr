use super::*;

pub(super) fn retail_assets() -> Option<yr_assets::AssetFs> {
    let dir = if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let dir = PathBuf::from(path);
        assert!(
            dir.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            dir.display()
        );
        dir
    } else {
        let dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Games/RA2YR/prefix/drive_c/Westwood/RA2"));
        let Some(dir) = dir.filter(|dir| dir.is_dir()) else {
            eprintln!("skip: retail install not present");
            return None;
        };
        dir
    };
    Some(
        yr_assets::AssetFs::open(&dir).unwrap_or_else(|error| {
            panic!("could not open retail data at {}: {error}", dir.display())
        }),
    )
}

#[test]
fn long_save_names_keep_the_edited_suffix_visible() {
    fn check(art: &Art) {
        for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
            let render = |last| {
                let mut state = State::default();
                state.set(Page::Save);
                state.name = format!("{}{last}", "W".repeat(47));
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(&mut frame, width, height, art, &state, (-1.0, -1.0));
                frame
            };
            let a = render('A');
            let b = render('B');
            assert!(
                a != b,
                "the last edited character must remain visible at {width}x{height}"
            );
            let layout = Layout::new(width, height);
            for (i, (a, b)) in a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .enumerate()
            {
                if a != b {
                    let (x, y) = layout
                        .local(((i as u32 % width) as f64, (i as u32 / width) as f64))
                        .unwrap();
                    assert!(
                        (48..layout.width as i32 - 168 - 62).contains(&x)
                            && (414..444).contains(&y)
                    );
                }
            }
        }
    }
    check(&Art::default());
    if let Some(fs) = retail_assets() {
        let art = Art::load(&fs);
        assert!(art.font.is_some(), "retail GAME.FNT did not load");
        check(&art);
    }
}
#[test]
fn held_pause_button_shows_pressed_art_only_over_its_hit_box() {
    use crate::sidebar::art::Image;

    const IDLE: [u8; 4] = [28, 50, 84, 255];
    const PRESSED: [u8; 4] = [78, 42, 29, 255];
    const HOVER: [u8; 4] = [48, 82, 112, 255];
    let art = Art {
        controls: [IDLE, PRESSED, HOVER]
            .into_iter()
            .map(|color| Image {
                width: 125,
                height: 25,
                pixels: color.repeat(125 * 25),
            })
            .collect(),
        ..Art::default()
    };
    for (width, height) in [(320, 240), (800, 600), (1280, 800)] {
        let mut state = State::default();
        state.set(Page::Pause);
        let layout = Layout::new(width, height);
        let (x, y, _, _) = layout.button(0, Button::Controls);
        let physical = |x, y| {
            (
                layout.origin.0 + f64::from(x) * layout.scale,
                layout.origin.1 + f64::from(y) * layout.scale,
            )
        };
        let inside = physical(x + 6, y + 2);
        let outside = physical(x - 6, y + 2);
        let pixel = (inside.1 as usize * width as usize + inside.0 as usize) * 4;
        for (name, cursor, start_press, expected) in [
            ("idle", outside, false, IDLE),
            ("hover", inside, false, HOVER),
            ("pressed", inside, true, PRESSED),
            ("drag-out", outside, false, IDLE),
            ("drag-back", inside, false, PRESSED),
        ] {
            if start_press {
                state.press_button(Some(Button::Controls));
            }
            let press_owner = state.pressed;
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(&mut frame, width, height, &art, &state, cursor);
            assert_eq!(
                &frame[pixel..pixel + 4],
                &expected,
                "{width}x{height} {name}"
            );
            assert_eq!(state.pressed, press_owner);
            if let Some(dir) = std::env::var_os("OPENYR_PAUSE_BUTTON_PROOF") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    dir.join(format!("{width}x{height}-{name}.png")),
                    yr_render::png::encode_rgba(width, height, &frame),
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn modal_navigation_skips_disabled_controls_and_confirms_discard() {
    let mut state = State::default();
    state.set(Page::Pause);
    assert_eq!(
        state.activate(Button::Delete),
        Effect::OpenSaveList(Page::Delete)
    );
    state.set(Page::Delete);
    assert_eq!(state.activate(Button::Delete), Effect::None);
    state.escape();
    assert_eq!(state.page, Page::Pause);
    state.focus = 2;
    state.navigate(1);
    assert_eq!(state.focus, 3);
    state.activate(Button::Abort);
    assert_eq!(state.page, Page::Abort);
    assert_eq!(state.activate(Button::Restart), Effect::Restart);
    assert_eq!(state.escape(), Effect::Resume);
    assert!(!state.visible());
    state.set(Page::Load);
    assert_eq!(state.activate(Button::Load), Effect::None);
    state.slots = vec![Slot {
        name: "one".into(),
        path: "one.oyrsave".into(),
    }];
    state.select_slot(0);
    assert_eq!(state.activate(Button::Load), Effect::RequestLoad);
    state.set(Page::Confirm(Intent::Load("one.oyrsave".into())));
    assert_eq!(state.escape(), Effect::None);
    assert_eq!(state.page, Page::Load);
}
#[test]
fn names_geometry_and_small_surface_hits_are_bounded() {
    for name in ["", ".", "..", "../a", "/tmp/a", "a/b", "a\\b", "a:b", "a\n"] {
        assert!(save_name(name).is_none(), "{name:?}");
    }
    assert_eq!(save_name(" mission ").as_deref(), Some("mission.oyrsave"));
    let mut state = State::default();
    state.set(Page::Save);
    state.text(&"界".repeat(1000));
    assert_eq!(state.name.chars().count(), 48);
    for (w, h) in [(1280, 800), (1024, 768), (800, 600), (640, 480), (320, 240)] {
        let layout = Layout::new(w, h);
        let (x, y, _, _) = layout.button(0, Button::Save);
        let point = (
            layout.origin.0 + (f64::from(x) + 1.0) * layout.scale,
            layout.origin.1 + (f64::from(y) + 1.0) * layout.scale,
        );
        assert_eq!(layout.hit(&state, point), Some(Button::Save));
        assert_eq!(layout.hit(&state, (-1.0, 0.0)), None);
        assert!(layout.local((f64::NAN, 1.0)).is_none());
    }
}

#[test]
fn slot_listing_stays_bounded_and_never_follows_symlinks() {
    let path = std::env::temp_dir().join(format!(
        "openyr-menu-slots-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(slots(&path).unwrap().is_empty());
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("b.oyrsave"), []).unwrap();
    std::fs::write(path.join("a.oyrsave"), []).unwrap();
    std::fs::write(path.join("other.txt"), []).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(path.join("a.oyrsave"), path.join("linked.oyrsave")).unwrap();
    assert_eq!(
        slots(&path)
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn retail_dialog_and_control_pixels_use_the_scoped_source_palettes() {
    use yr_formats::{mix_id, MixArchive, Palette, ShpFile};
    let Some(fs) = retail_assets() else {
        return;
    };
    let art = Art::load(&fs);
    let archive = MixArchive::parse(fs.read("SIDEC01.MIX").expect("missing SIDEC01.MIX")).unwrap();
    let ui = Palette::parse(archive.get_by_id(mix_id("UIBKGD.PAL")).unwrap()).unwrap();
    let side = Palette::parse(archive.get_by_id(mix_id("SIDEBAR.PAL")).unwrap()).unwrap();
    assert_eq!(art.backgrounds.len(), 3);
    assert_eq!(art.controls.len(), 3);
    for (image, name) in art
        .backgrounds
        .iter()
        .zip(["BKGDSM.SHP", "BKGDMD.SHP", "BKGDLG.SHP"])
    {
        let shp = ShpFile::parse(archive.get_by_id(mix_id(name)).unwrap()).unwrap();
        let indices = shp.decode_frame_canvas(0).unwrap();
        for (p, &index) in indices.iter().enumerate() {
            assert_eq!(
                &image.pixels[p * 4..p * 4 + 4],
                &if index == 0 { [0; 4] } else { ui.rgba(index) }
            );
        }
    }
    let buttons = ShpFile::parse(archive.get_by_id(0x2f43_f08b).unwrap()).unwrap();
    for (i, control) in art.controls[..3].iter().enumerate() {
        let indices = buttons.decode_frame_canvas(i).unwrap();
        for (p, &index) in indices.iter().enumerate() {
            assert_eq!(
                &control.pixels[p * 4..p * 4 + 4],
                &if index == 0 { [0; 4] } else { side.rgba(index) }
            );
        }
    }
    let mut state = State::default();
    state.set(Page::Pause);
    let mut frame = vec![0; 1024 * 768 * 4];
    draw(&mut frame, 1024, 768, &art, &state, (-1.0, -1.0));
    let source = ShpFile::parse(archive.get_by_id(mix_id("BKGDLG.SHP")).unwrap())
        .unwrap()
        .decode_frame_canvas(0)
        .unwrap();
    for y in 80..736 {
        for x in 0..856 {
            let index = source[y * 856 + x];
            if index != 0 {
                assert_eq!(
                    &frame[(y * 1024 + x) * 4..(y * 1024 + x) * 4 + 4],
                    &ui.rgba(index)
                );
            }
        }
    }
    // The authored control's top/bottom bevel is not covered by label glyphs.
    let source = buttons.decode_frame_canvas(0).unwrap();
    for y in [0, 1, 2, 24] {
        for x in 0..125 {
            let index = source[y * 125 + x];
            if index != 0 {
                let at = ((228 + y) * 1024 + 879 + x) * 4;
                assert_eq!(&frame[at..at + 4], &side.rgba(index));
            }
        }
    }
}

#[test]
fn selected_save_name_replacement_filtering_and_navigation_keep_filename_rules() {
    let mut state = State::default();
    state.set(Page::Save);
    state.name = "Old checkpoint".into();
    state.name_selected = true;
    state.text("/\\:\n\t");
    assert_eq!(state.name, "Old checkpoint");
    assert!(
        state.name_selected,
        "invalid text must not consume selection"
    );
    state.text(&"界".repeat(100));
    assert_eq!(state.name.chars().count(), 48);
    assert!(!state.name_selected);
    state.name_selected = true;
    state.backspace_name();
    assert!(state.name.is_empty());
    state.text("new checkpoint");
    assert_eq!(
        save_name(&state.name).as_deref(),
        Some("new checkpoint.oyrsave")
    );
    state.set(Page::Pause);
    assert_eq!(
        state.name, "new checkpoint",
        "typed drafts survive navigation"
    );
    assert!(state.save_slot_path.is_none());
    state.set(Page::Save);
    state.name_selected = true;
    state.navigate(1);
    assert!(!state.name_selected);
    state.slots.push(Slot {
        name: "saved slot".into(),
        path: "saved slot.oyrsave".into(),
    });
    state.name_selected = true;
    state.select_slot(0);
    assert!(!state.name_selected);
    assert_eq!(state.name, "saved slot");
    state.name_selected = true;
    state.set(Page::Pause);
    state.backspace_name();
    state.text("ignored");
    assert!(state.name.is_empty());
    assert!(state.save_slot_path.is_none());
    assert!(state.selected.is_none());
    assert!(!state.name_selected);
}

#[test]
fn save_name_selection_is_visible_only_inside_the_editor_at_three_sizes() {
    let retail = retail_assets().map(|fs| {
        let art = Art::load(&fs);
        assert!(art.font.is_some(), "retail GAME.FNT did not load");
        art
    });
    for art in std::iter::once(Art::default()).chain(retail) {
        let mut state = State::default();
        state.set(Page::Save);
        state.name = format!("{}界", "W".repeat(47));
        for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
            let layout = Layout::for_state(&state, width, height);
            let mut plain = vec![0; (width * height * 4) as usize];
            draw(&mut plain, width, height, &art, &state, (-1.0, -1.0));
            state.name_selected = true;
            let mut selected = vec![0; plain.len()];
            draw(&mut selected, width, height, &art, &state, (-1.0, -1.0));
            let mut changed = 0;
            for (index, (a, b)) in plain
                .as_chunks::<4>()
                .0
                .iter()
                .zip(selected.as_chunks::<4>().0.iter())
                .enumerate()
            {
                if a != b {
                    changed += 1;
                    let p = layout
                        .local(((index as u32 % width) as f64, (index as u32 / width) as f64))
                        .unwrap();
                    assert!(
                        (38..layout.width as i32 - 206).contains(&p.0) && (414..444).contains(&p.1)
                    );
                    assert_eq!(*b, [32, 56, 88, 255]);
                }
            }
            assert!(changed > 1000);
            assert_eq!(state.name.chars().count(), 48);
            state.name_selected = false;
        }
    }
}

#[test]
fn confirmations_distinguish_their_target_save_files() {
    let art = Art::default();
    for (width, height) in [(640, 480), (800, 600), (1280, 800)] {
        for action in [Intent::Save, Intent::Load, Intent::Delete] {
            let render = |end| {
                let mut state = State::default();
                state.set(Page::Confirm(action(
                    format!("{}{}.oyrsave", "W".repeat(47), end).into(),
                )));
                let mut frame = vec![0; (width * height * 4) as usize];
                draw(&mut frame, width, height, &art, &state, (-1.0, -1.0));
                frame
            };
            assert!(
                render('A') != render('B'),
                "confirmation must identify the target file at {width}x{height}"
            );
        }
    }
}

#[test]
fn slot_navigation_bounds_large_deltas_without_overflow() {
    let mut state = State::default();
    state.set(Page::Load);
    state.slots = (0..25)
        .map(|i| Slot {
            name: i.to_string(),
            path: format!("{i}.oyrsave").into(),
        })
        .collect();
    state.select_slot(20);
    state.navigate_slot(i32::MAX);
    assert_eq!(state.selected, Some(24));
    assert_eq!(state.scroll, 15);
    state.navigate_slot(i32::MIN);
    assert_eq!(state.selected, Some(0));
    assert_eq!(state.scroll, 0);
    state.selected = Some(usize::MAX);
    state.navigate_slot(1);
    assert_eq!(state.selected, Some(24));
}
