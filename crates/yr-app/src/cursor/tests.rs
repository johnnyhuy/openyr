use super::*;

#[test]
fn bounded_cursor_decode_rejects_hostile_sheets() {
    let palette = [0; 768];
    for (w, h, count) in [(65535u16, 65535u16, 517u16), (55, 43, 65535), (1, 1, 517)] {
        let mut bytes = vec![0; 8 + 24 * 517];
        bytes[2..4].copy_from_slice(&w.to_le_bytes());
        bytes[4..6].copy_from_slice(&h.to_le_bytes());
        bytes[6..8].copy_from_slice(&count.to_le_bytes());
        assert!(Art::decode(&bytes, &palette, &|| false).is_err());
    }
    assert!(Art::decode(&[0; 7], &palette, &|| false).is_err());
    assert!(Art::decode(&[], &palette[..767], &|| false).is_err());
}

#[test]
fn cursor_load_cancels_during_frame_decode_and_retry_preserves_pixels() {
    use std::cell::Cell;

    for (filename, frame_count) in [("MOUSE.SHA", 517u16), ("MOUSE.SHP", 450)] {
        let pixel_start = 8 + 24 * u32::from(frame_count);
        let mut sheet = Vec::new();
        for value in [0, WIDTH as u16, HEIGHT as u16, frame_count] {
            sheet.extend_from_slice(&value.to_le_bytes());
        }
        for i in 0..u32::from(frame_count) {
            // Each frame has a raw 1x1 rectangle at the canvas origin.
            for value in [0u16, 0, 1, 1] {
                sheet.extend_from_slice(&value.to_le_bytes());
            }
            sheet.extend_from_slice(&1u32.to_le_bytes());
            sheet.extend_from_slice(&[0; 8]);
            sheet.extend_from_slice(&(pixel_start + i).to_le_bytes());
        }
        sheet.resize(pixel_start as usize + usize::from(frame_count), 1);
        *sheet.last_mut().unwrap() = 2;

        let mut palette = vec![0; 768];
        palette[3..9].copy_from_slice(&[63, 0, 0, 0, 63, 0]);
        let fs = AssetFs::from_files(vec![
            (filename.into(), sheet),
            ("MOUSEPAL.PAL".into(), palette),
        ]);
        let checks = Cell::new(0);
        let stopped = Art::load_with_cancel(&fs, &|| {
            checks.set(checks.get() + 1);
            checks.get() == 19
        });
        assert_eq!(stopped.err(), Some("Loading cancelled"));
        assert_eq!(checks.get(), 19);

        let retry = Art::load_with_cancel(&fs, &|| false).unwrap();
        assert_eq!(retry.frames.len(), usize::from(frame_count));
        assert_eq!(&retry.frames[0][..8], &[255, 0, 0, 255, 0, 0, 0, 0]);
        assert_eq!(&retry.frames.last().unwrap()[..4], &[0, 255, 0, 255]);
        assert_eq!(retry.frames, Art::load(&fs).frames);
        println!("{filename}: cancelled during frame decoding and verified all {frame_count} canvases on retry.");
    }
}

#[test]
fn lifecycle_edges_clipping_and_tick_clock_are_bounded() {
    let art = Art {
        frames: vec![vec![255; WIDTH * HEIGHT * 4]; 517],
    };
    let mut presence = Presence::default();
    assert!(!presence.custom(&art, (80, 60), (20.0, 30.0)));
    presence.inside = true;
    presence.focused = true;
    assert!(presence.custom(&art, (80, 60), (20.0, 30.0)));
    for pos in [(-0.1, 0.0), (80.0, 0.0), (0.0, 60.0), (f64::NAN, 0.0)] {
        assert!(!presence.custom(&art, (80, 60), pos));
        let mut frame = vec![0; 80 * 60 * 4];
        art.draw(&mut frame, (80, 60), pos, Kind::Pointer, 0);
        assert!(frame.iter().all(|&v| v == 0));
    }
    for kind in Kind::ALL {
        let (first, count) = kind.frames();
        for tick in [0, 1, 2, 99, u64::MAX] {
            assert!((first..first + count).contains(&kind.frame(tick)));
        }
        let mut frame = vec![0; 80 * 60 * 4];
        art.draw(&mut frame, (80, 60), (0.0, 0.0), kind, 0);
        assert!(frame.iter().any(|&v| v != 0));
        art.draw(&mut [0; 4], (80, 60), (20.0, 20.0), kind, 0);
    }
    presence.focused = false;
    assert!(!presence.custom(&art, (80, 60), (20.0, 30.0)));
    presence.focused = true;
    presence.inside = false;
    assert!(!presence.custom(&art, (80, 60), (20.0, 30.0)));
    assert!(!Presence {
        inside: true,
        focused: true
    }
    .custom(&Art::default(), (80, 60), (20.0, 30.0)));
}

#[test]
fn retail_yr_and_ra2_frames_palette_and_final_hotspot_pixels_match_source() {
    use std::path::PathBuf;
    let dir = if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        path
    } else {
        let path = PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
        if !path.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        path
    };
    let fs = AssetFs::open(&dir).unwrap();
    let palette = Palette::parse(fs.read("MOUSEPAL.PAL").unwrap()).unwrap();
    let yr = fs.read("MOUSE.SHA").unwrap();
    let ra2 = fs.read("MOUSE.SHP").unwrap();
    let art = Art::load(&fs);
    assert_eq!(art.frames.len(), 517);
    let source = ShpFile::parse(yr).unwrap();
    let old = ShpFile::parse(ra2).unwrap();
    assert_eq!(
        (source.width, source.height, source.frames.len()),
        (55, 43, 517)
    );
    assert_eq!(old.frames.len(), 450);
    for (i, pixels) in art.frames[..517].iter().enumerate() {
        let raw = source.decode_frame_canvas(i).unwrap();
        for (p, &index) in raw.iter().enumerate() {
            assert_eq!(
                &pixels[p * 4..p * 4 + 4],
                &if index == 0 {
                    [0; 4]
                } else {
                    palette.rgba(index)
                },
                "frame {i}, pixel {p}"
            );
        }
        if i < 450 {
            assert_eq!(
                raw,
                old.decode_frame_canvas(i).unwrap(),
                "YR preserves RA2 frame {i}"
            );
        }
    }
    // The two adjacent rest frames straddle the boundary of the entry loop.
    for index in [92, 95, 98] {
        assert_eq!(art.frames[89], art.frames[index]);
    }
    assert_ne!(art.frames[89], art.frames[90]);
    assert_ne!(art.frames[98], art.frames[99]);
    for kind in Kind::ALL {
        let (start, count) = kind.frames();
        for offset in 0..count {
            let raw = source.decode_frame_canvas(start + offset).unwrap();
            for speed in GameSpeed::ALL {
                let tick = offset as u64 * kind.ticks_per_frame(speed);
                let mut frame = vec![0; 140 * 110 * 4];
                art.draw_at_speed(&mut frame, (140, 110), (65.75, 55.5), kind, tick, speed);
                let (hx, hy) = kind.hotspot();
                for (p, &index) in raw.iter().enumerate() {
                    let (x, y) = (65 - hx + (p % 55) as i32, 55 - hy + (p / 55) as i32);
                    let at = (y * 140 + x) as usize * 4;
                    assert_eq!(
                        &frame[at..at + 4],
                        &if index == 0 {
                            [0; 4]
                        } else {
                            palette.rgba(index)
                        },
                        "draw {kind:?} at {speed:?}, phase {offset}, pixel {p}"
                    );
                }
            }
        }
    }
    assert!(Art::decode(
        &yr[..source.frames.last().unwrap().offset as usize],
        fs.read("MOUSEPAL.PAL").unwrap(),
        &|| false,
    )
    .is_err());
    assert!(Art::decode(yr, &[0; 767], &|| false).is_err());
    println!(
        "Checked {} cursor frames, {} RA2 prefix frames and all supported hotspot-relative phases at all four speeds.",
        source.frames.len(),
        old.frames.len()
    );
    if let Some(path) = std::env::var_os("OPENYR_CURSOR_PROOF") {
        let path = PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        for kind in Kind::ALL {
            let (_, count) = kind.frames();
            for phase in 0..count {
                let mut frame = vec![0; 140 * 110 * 4];
                art.draw(
                    &mut frame,
                    (140, 110),
                    (65.0, 55.0),
                    kind,
                    phase as u64 * kind.ticks_per_frame(GameSpeed::default()),
                );
                std::fs::write(
                    path.join(format!("{kind:?}-{phase:02}.png")),
                    yr_render::png::encode_rgba(140, 110, &frame),
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn scroll_canvases_remain_inside_each_viewport_edge() {
    let art = Art {
        frames: vec![vec![255; WIDTH * HEIGHT * 4]; 517],
    };
    for direction in Direction::ALL {
        let (x, y) = direction.axes();
        assert_eq!(Direction::from_axes(x, y), Some(direction));
        let axis = |a: i8, size: u32| match a {
            -1 => 0.0,
            1 => f64::from(size - 1),
            _ => f64::from(size / 2),
        };
        for blocked in [false, true] {
            let kind = Kind::Scroll(direction, blocked);
            assert_eq!(
                kind.frames(),
                (2 + direction as usize + usize::from(blocked) * 8, 1)
            );
            let mut frame = vec![0; 140 * 110 * 4];
            art.draw(
                &mut frame,
                (140, 110),
                (axis(x, 140), axis(y, 110)),
                kind,
                u64::MAX,
            );
            assert_eq!(
                frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] != 0)
                    .count(),
                WIDTH * HEIGHT
            );
        }
    }
    assert_eq!(Direction::from_axes(0, 0), None);
    assert_eq!(Direction::from_axes(2, 1), None);
}

#[test]
fn movement_and_building_cursors_use_the_observed_frames_and_centred_hotspots() {
    for (kind, start, count) in [
        (Kind::Move, 31, 10),
        (Kind::Select, 18, 13),
        (Kind::Enter, 89, 10),
        (Kind::NoEnter, 99, 1),
        (Kind::NoVehicleRepair, 99, 1),
        (Kind::Evacuate, 110, 9),
        (Kind::Deploy, 110, 9),
        (Kind::NoDeploy, 119, 1),
        (Kind::ForceShield, 450, 10),
        (Kind::NoForceShield, 460, 10),
    ] {
        assert_eq!(kind.hotspot(), (27, 21));
        for (speed, hold) in [
            (GameSpeed::Slow, 1),
            (GameSpeed::Normal, 1),
            (GameSpeed::Fast, 2),
            (GameSpeed::VeryFast, 4),
        ] {
            for tick in (0..2 * count * hold).chain([u64::MAX]) {
                let expected = start + (tick / hold % count) as usize;
                assert_eq!(
                    kind.frame_at_speed(tick, speed),
                    expected,
                    "{kind:?} {speed:?} tick {tick}"
                );
            }
        }
    }
    // A 450-frame RA2 sheet lacks the Yuri's Revenge Force Shield rows and
    // falls back safely without panicking.
    let ra2 = Art {
        frames: vec![vec![255; WIDTH * HEIGHT * 4]; 450],
    };
    for kind in [Kind::ForceShield, Kind::NoForceShield] {
        assert!(!ra2.has_visible_frame((80, 60), (40.0, 30.0), kind, 0, GameSpeed::Normal));
        let mut frame = vec![0; 80 * 60 * 4];
        ra2.draw(&mut frame, (80, 60), (40.0, 30.0), kind, 0);
        assert!(frame.iter().all(|&b| b == 0));
    }
}

/// Frames in the installed `MOUSE.SHA`; see docs/formats/cursors.md.
#[test]
fn charge_and_bomb_cursors_use_their_own_frames() {
    assert_eq!(Kind::Demolish.frames(), (309, 10));
    assert_eq!(Kind::IvanBomb.frames(), (204, 5));
    assert_eq!(Kind::Disarm.frames(), (369, 15));
    for kind in [Kind::Demolish, Kind::IvanBomb, Kind::Disarm] {
        assert!(Kind::ALL.contains(&kind));
        // Interval 4 in the original, so about 15 frames a second.
        for speed in [GameSpeed::Slow, GameSpeed::Fast] {
            assert_eq!(
                kind.ticks_per_frame(speed),
                Kind::ForceShield.ticks_per_frame(speed),
                "{kind:?}"
            );
        }
    }
}
