use super::*;

const SIZE: (u32, u32) = (256, 128);

fn authored() -> Indicator {
    Indicator {
        width: 18,
        rise: 27.0,
        outline: vec![(-9, 0, [12; 4])],
        corners: vec![(8, 7, [15; 4])],
        pips: [1, 2, 3, 4].map(|v| [[v; 4]; 4]),
    }
}

fn at(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let start = (y * SIZE.0 as usize + x) * 4;
    &frame[start..start + 4]
}

#[test]
fn pip_thresholds_and_empty_slots_preserve_the_source_colours() {
    let art = authored();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (hp, tint, filled) in [
        (1.0, 1, 8),
        (0.51, 1, 5),
        (0.5, 2, 4),
        (0.25, 3, 2),
        (0.001, 3, 1),
        (0.0, 3, 0),
    ] {
        frame.fill(0);
        art.draw(&mut frame, SIZE, (40.0, 80.0), 1.0, hp, false);
        for x in 0..16 {
            for y in 50..52 {
                assert_eq!(
                    at(&frame, 32 + x, y),
                    [if x < filled * 2 { tint } else { 4 }; 4]
                );
            }
        }
        assert_eq!(at(&frame, 48, 87), [0; 4], "hover must not select");
    }
}

#[test]
fn zoom_lifts_the_bar_while_clipping_the_selection_to_the_world() {
    let art = authored();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    for (zoom, y) in [(0.5, 102), (1.0, 89), (2.0, 62), (4.0, 8)] {
        frame.fill(0);
        art.draw(&mut frame, SIZE, (40.0, 120.0), zoom, 1.0, true);
        assert_eq!(at(&frame, 31, y), [12; 4]);
        assert_eq!(at(&frame, 48, 127), [15; 4]);
        assert_eq!(at(&frame, 40, y + 4), [0; 4]);
    }
    frame.fill(0);
    art.draw(&mut frame, SIZE, (87.0, 80.0), 1.0, 1.0, true);
    assert_eq!(at(&frame, 87, 50), [1; 4]);
    for row in frame.as_chunks::<{ SIZE.0 as usize * 4 }>().0 {
        assert!(row[88 * 4..].iter().all(|&v| v == 0));
    }
    frame.fill(0);
    for x in [f32::NAN, f32::MAX, f32::NEG_INFINITY] {
        art.draw(&mut frame, SIZE, (x, 80.0), 1.0, 1.0, true);
    }
    art.draw(&mut frame[4..], SIZE, (40.0, 80.0), 1.0, 1.0, true);
    assert!(frame.iter().all(|&v| v == 0));
}

#[test]
fn missing_or_truncated_art_requests_native_fallback() {
    assert!(SelectionArt::load(&AssetFs::from_files(vec![])).is_none());
    let fs = AssetFs::from_files(vec![
        ("PALETTE.PAL".into(), vec![0; 768]),
        ("SELECT.SHP".into(), vec![0, 0, 75, 0, 64, 0, 255, 255]),
        ("PIPS.SHP".into(), vec![0; 8]),
    ]);
    assert!(SelectionArt::load(&fs).is_none());
}

#[test]
fn retail_selection_matches_both_sheet_frames_and_every_pip_pixel() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let art = SelectionArt::load(&fs).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    let pips = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let select = ShpFile::parse(fs.read("SELECT.SHP").unwrap()).unwrap();
    for (class, i, width, y) in [
        (TechnoKind::Infantry, 2, 18, 49),
        (TechnoKind::Vehicle, 3, 36, 48),
        (TechnoKind::Aircraft, 3, 36, 48),
    ] {
        let indicator = art.for_class(class).unwrap();
        assert_eq!(indicator.width, width);
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        for (health, n) in [(1.0, 16), (0.5, 17), (0.25, 18), (0.0, 19)] {
            indicator.draw(&mut frame, SIZE, (40.0, 80.0), 1.0, health, true);
            let left = 40 - width as usize / 2;
            let canvas = select.decode_frame_canvas(i).unwrap();
            for (off, &v) in canvas.iter().enumerate().filter(|(_, v)| **v != 0) {
                let x = left + off % 75 - usize::from(select.frames[i].x);
                let row = off / 75;
                let py = if row < 32 {
                    80 + row - 36
                } else {
                    80 + row - 32
                };
                assert_eq!(at(&frame, x, py), palette.rgba(v));
            }
            let pip = pips.decode_frame_canvas(n).unwrap();
            for dy in 0..2 {
                for dx in 0..2 {
                    assert_eq!(
                        at(&frame, left + 1 + dx, y + 1 + dy),
                        palette.rgba(pip[(dy + 6) * 16 + 7 + dx])
                    );
                }
            }
        }
    }
    assert!(art.for_class(TechnoKind::Building).is_none());
}

#[test]
fn passenger_strips_anchor_to_the_wide_bar_and_leave_free_slots_clear() {
    let mut frame = vec![11; (SIZE.0 * SIZE.1 * 4) as usize];
    let tint = [1, 2, 3, 4].map(|v| [v; 4]);
    for (places, filled) in [(1, 0), (1, 1), (5, 0), (5, 3), (5, 5), (10, 10)] {
        frame.fill(11);
        passenger_strip(&mut frame, SIZE, (40.0, 80.0), places, filled, tint);
        for y in 0..SIZE.1 as usize {
            for x in 0..SIZE.0 as usize {
                let expected = if (21..57).contains(&x) && (83..91).contains(&y) {
                    let col = x - 21;
                    let row = y - 83;
                    let i = row / 4 * 9 + col / 4;
                    match (i, col % 4, row % 4) {
                        (i, _, _) if i >= places => [11; 4],
                        (_, 0 | 3, _) | (_, _, 0 | 3) => [0, 0, 0, 255],
                        (i, dx, dy) if i < filled => tint[2 * (dy - 1) + dx - 1],
                        _ => [11; 4],
                    }
                } else {
                    [11; 4]
                };
                assert_eq!(at(&frame, x, y), expected, "x {x}, y {y}, places {places}");
            }
        }
    }
}

#[test]
fn passenger_strips_clip_at_the_world_edge_and_ignore_invalid_buffers() {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let tint = [[1; 4]; 4];
    passenger_strip(&mut frame, SIZE, (100., 123.), 5, 3, tint);
    assert_eq!(at(&frame, 86, 127), [1; 4]);
    for row in frame.as_chunks::<{ SIZE.0 as usize * 4 }>().0 {
        assert!(row[88 * 4..].iter().all(|v| *v == 0));
    }
    frame.fill(0);
    passenger_strip(&mut frame[4..], SIZE, (50., 45.), 5, 3, tint);
    for x in [f32::NAN, f32::MAX, f32::NEG_INFINITY] {
        passenger_strip(&mut frame, SIZE, (x, 45.), 5, 3, tint);
    }
    assert!(frame.iter().all(|v| *v == 0));
}

#[test]
fn passenger_bevel_shades_the_active_colour_without_tinting_alpha() {
    let light = [241, 128, 83, 255];
    let mid = [170, 85, 34, 255];
    assert_eq!(
        seat_tint(light, [200, 100, 40, 255]),
        [light, mid, mid, [140, 70, 28, 255]]
    );
}
