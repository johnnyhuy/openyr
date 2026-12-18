use super::*;
use yr_app::match_config::Side;

// Authored flat-color SHPs and classic MIX records, without game bytes.
pub(super) fn shp(w: u16, h: u16, frames: u16, index: u8) -> Vec<u8> {
    let area = u32::from(w) * u32::from(h);
    let start = 8 + u32::from(frames) * 24;
    let mut bytes = Vec::new();
    for v in [0, w, h, frames] {
        bytes.extend(v.to_le_bytes());
    }
    for frame in 0..u32::from(frames) {
        for v in [0, 0, w, h] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(1u32.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((start + frame * area).to_le_bytes());
    }
    bytes.extend(std::iter::repeat_n(
        index,
        area as usize * usize::from(frames),
    ));
    bytes
}
fn mix(files: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend((files.len() as u16).to_le_bytes());
    bytes.extend((files.iter().map(|(_, b)| b.len()).sum::<usize>() as u32).to_le_bytes());
    let mut offset = 0u32;
    for (name, b) in &files {
        bytes.extend(yr_formats::mix_id(name).to_le_bytes());
        bytes.extend(offset.to_le_bytes());
        bytes.extend((b.len() as u32).to_le_bytes());
        offset += b.len() as u32;
    }
    for (_, b) in files {
        bytes.extend(b);
    }
    bytes
}
fn palette() -> Vec<u8> {
    let mut p = vec![0; 768];
    for (i, c) in [[40, 0, 0], [0, 50, 0], [0, 0, 60], [63, 0, 63]]
        .into_iter()
        .enumerate()
    {
        p[(i + 1) * 3..(i + 1) * 3 + 3].copy_from_slice(&c);
    }
    p
}
fn dimensions(side: Side) -> (u16, u16) {
    if side == Side::Allied {
        (28, 27)
    } else {
        (32, 28)
    }
}
fn files() -> Vec<(String, Vec<u8>)> {
    let archive = |side| {
        let (w, h) = dimensions(side);
        mix(vec![
            ("SIDEBAR.PAL", palette()),
            (
                "TAB00.SHP",
                shp(w, h, 5, if side == Side::Allied { 1 } else { 3 }),
            ),
            ("TAB01.SHP", shp(w, h, 5, 2)),
            ("TAB02.SHP", shp(w, h, 5, 3)),
            ("CREDITS.SHP", shp(168, 16, 1, 2)),
        ])
    };
    vec![
        ("SIDEC01.MIX".into(), archive(Side::Allied)),
        ("SIDEC02.MIX".into(), archive(Side::Soviet)),
        (
            "RA2MD.MIX".into(),
            mix(vec![
                ("SIDEBAR.PAL", vec![63; 768]),
                ("TAB00.SHP", shp(28, 27, 5, 4)),
            ]),
        ),
    ]
}
fn canvas(size: (u32, u32)) -> App {
    let (mut app, _, _) = scene(size);
    let map = app.map.as_mut().unwrap();
    map.rgba = [30, 40, 30, 255]
        .into_iter()
        .cycle()
        .take((map.width * map.height * 4) as usize)
        .collect();
    app.pointer_moved((200., 200.));
    app
}
fn frame(app: &App) -> Vec<u8> {
    let size = app.camera_size();
    let mut p = vec![0; (size.0 * size.1 * 4) as usize];
    app.compose(&mut p, size.0, size.1);
    p
}
fn origins(side: Side) -> [u32; 4] {
    match side {
        Side::Allied => [26, 55, 84, 113],
        Side::Soviet | Side::Yuri => [20, 52, 84, 116],
    }
}
fn assert_hits(app: &App, side: Side) {
    let session = app.session.as_ref().unwrap();
    let (w, h) = dimensions(side);
    let left = app.camera_size().0 - 168;
    for (i, category) in sidebar::Category::ALL.into_iter().enumerate() {
        let x = left + origins(side)[i];
        for (dx, dy) in [(0, 0), (w - 1, h - 1)] {
            assert_eq!(
                sidebar::session_tab_at(
                    app.camera_size().0,
                    session,
                    (f64::from(x) + f64::from(dx), 197. + f64::from(dy))
                ),
                Some(category)
            );
        }
        assert_eq!(
            sidebar::session_tab_at(
                app.camera_size().0,
                session,
                (f64::from(x), 197. + f64::from(h))
            ),
            None
        );
    }
}

fn assert_tab(app: &App, side: Side, tab: u32, color: [u8; 4]) {
    assert_hits(app, side);
    let size = app.camera_size();
    let (w, h) = dimensions(side);
    let p = frame(app);
    let left = size.0 - 168 + origins(side)[tab as usize];
    for y in 200..197 + u32::from(h) - 4 {
        for x in left + 4..left + u32::from(w) - 4 {
            let at = ((y * size.0 + x) * 4) as usize;
            assert_eq!(&p[at..at + 4], &color, "{side:?} tab {tab} at {x},{y}");
        }
    }
}
fn assert_fallback(app: &App, side: Side) {
    assert_hits(app, side);
    let size = app.camera_size();
    let p = frame(app);
    let at = ((201 * size.0 + size.0 - 168 + 30) * 4) as usize;
    assert_eq!(&p[at..at + 4], &[255, 220, 96, 255]);
}

#[test]
fn sidebar_loose_overrides_preserve_selected_archive_isolation_and_session_bytes() {
    for size in [(640, 480), (1280, 800)] {
        for side in [Side::Allied, Side::Soviet, Side::Yuri] {
            let mut app = canvas(size);
            let mut f = files();
            let fs = AssetFs::from_files(f.clone());
            assert!(
                fs.read("TAB00.SHP").is_some(),
                "shared namespace contains a misleading sheet"
            );
            assert!(fs.read_loose("TAB00.SHP").is_none());
            let before = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            app.session.as_mut().unwrap().sidebar_art =
                sidebar::SidebarArt::load_for_side(&fs, side);
            assert_tab(
                &app,
                side,
                0,
                if side == Side::Allied {
                    [162, 0, 0, 255]
                } else {
                    [0, 0, 243, 255]
                },
            );
            assert_tab(&app, side, 1, [0, 203, 0, 255]);
            capture(&app, side, "archive");
            let (w, h) = dimensions(side);
            f.push(("tAb00.sHp".into(), shp(w, h, 5, 4)));
            let fs = AssetFs::from_files(f.clone());
            app.session.as_mut().unwrap().sidebar_art =
                sidebar::SidebarArt::load_for_side(&fs, side);
            assert_tab(&app, side, 0, [255, 0, 255, 255]);
            assert_tab(&app, side, 1, [0, 203, 0, 255]);
            capture(&app, side, "sheet");
            let mut pal = palette();
            pal[12..15].copy_from_slice(&[0, 63, 63]);
            f.push(("sidebar.pal".into(), pal));
            let fs = AssetFs::from_files(f);
            app.session.as_mut().unwrap().sidebar_art =
                sidebar::SidebarArt::load_for_side(&fs, side);
            assert_tab(&app, side, 0, [0, 255, 255, 255]);
            assert_tab(&app, side, 1, [0, 203, 0, 255]);
            capture(&app, side, "palette");
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                before
            );
        }
    }
    println!("Six side/layout cases resolve selected-archive art before shared mounts, then case-insensitive loose sheet/palette overrides; exact compositor crops and complete Session bytes agree.");
}
#[test]
fn sidebar_loose_overrides_work_without_a_valid_side_archive() {
    for broken in [false, true] {
        let mut app = canvas((640, 480));
        let mut f = vec![
            ("SIDEBAR.PAL".into(), palette()),
            ("TAB00.SHP".into(), shp(28, 27, 5, 4)),
        ];
        if broken {
            f.push(("SIDEC01.MIX".into(), b"bad archive".to_vec()));
        }
        let fs = AssetFs::from_files(f);
        app.session.as_mut().unwrap().sidebar_art = sidebar::SidebarArt::load(&fs);
        assert_tab(&app, Side::Allied, 0, [255, 0, 255, 255]);
    }
    println!("Loose palette/sheet pairs load independently of missing or malformed selected-side archives.");
}
#[test]
fn sidebar_loose_overrides_bound_bad_art_without_falling_through_to_other_archives() {
    for side in [Side::Allied, Side::Soviet, Side::Yuri] {
        for bad in 0..4 {
            let mut app = canvas((640, 480));
            let (w, h) = dimensions(side);
            let mut f = files();
            let mut bytes = match bad {
                0 => b"bad shp".to_vec(),
                1 => shp(w + 1, h, 5, 4),
                2 => shp(w, h, 1, 4),
                _ => shp(w, h, 5, 4),
            };
            if bad == 3 {
                bytes[2..4].copy_from_slice(&u16::MAX.to_le_bytes());
                bytes[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
            }
            f.push(("TAB00.SHP".into(), bytes));
            let fs = AssetFs::from_files(f);
            app.session.as_mut().unwrap().sidebar_art =
                sidebar::SidebarArt::load_for_side(&fs, side);
            assert_fallback(&app, side);
            assert_tab(&app, side, 1, [0, 203, 0, 255]);
            capture(&app, side, "invalid");
        }
    }
    for side in [Side::Allied, Side::Soviet, Side::Yuri] {
        let mut app = canvas((640, 480));
        for mut f in [files(), Vec::new()] {
            f.push(("SIDEBAR.PAL".into(), b"bad palette".to_vec()));
            app.session.as_mut().unwrap().sidebar_art =
                sidebar::SidebarArt::load_for_side(&AssetFs::from_files(f), side);
            assert_fallback(&app, side);
        }
    }
    println!("Twelve malformed/dimension/count/hostile-canvas overrides suppress only the affected sheet; invalid palette retains safe fallback without cross-side/shared-archive recovery.");
}
fn capture(app: &App, side: Side, phase: &str) {
    if app.camera_size().0 != 640 {
        return;
    }
    let Some(dir) = std::env::var_os("OPENYR_SIDEBAR_OVERRIDES_PROOF") else {
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let size = app.camera_size();
    std::fs::write(
        dir.join(format!("{side:?}-{phase}.png")),
        yr_render::png::encode_rgba(size.0, size.1, &frame(app)),
    )
    .unwrap();
}

#[test]
fn sidebar_yuri_resolves_each_sheet_without_replacing_the_radar_palette() {
    let mut app = canvas((640, 480));
    let mut base = files();
    let mut radar_pal = palette();
    radar_pal[3..6].copy_from_slice(&[40, 0, 56]);
    let extra = mix(vec![
        ("RADARYURI.PAL", radar_pal),
        ("RADARY.SHP", shp(168, 110, 33, 1)),
        ("TAB01.SHP", shp(32, 28, 5, 4)),
        ("TAB02.SHP", b"bad sheet".to_vec()),
    ]);
    // The expansion deliberately lacks the control palette and first tab.
    base.push(("SIDEC02MD.MIX".into(), extra));
    let load = |app: &mut App, files| {
        app.session.as_mut().unwrap().sidebar_art =
            sidebar::SidebarArt::load_for_side(&AssetFs::from_files(files), Side::Yuri);
    };
    let radar = |app: &App| {
        let p = frame(app);
        let at = (100 * 640 + 556) * 4;
        assert_eq!(&p[at..at + 4], &[162, 0, 227, 255]);
    };
    load(&mut app, base.clone());
    radar(&app);
    assert_tab(&app, Side::Yuri, 0, [0, 0, 243, 255]);
    assert_tab(&app, Side::Yuri, 1, [255, 0, 255, 255]);
    // The corrupt expansion sheet must not expose the lower-priority tab.
    let at = (201 * 640 + 472 + 84 + 4) * 4;
    assert_eq!(&frame(&app)[at..at + 4], &[24, 26, 32, 255]);
    capture(&app, Side::Yuri, "combined");
    let mut invalid = base.clone();
    invalid.push(("sidebar.pal".into(), vec![0]));
    load(&mut app, invalid);
    radar(&app);
    assert_fallback(&app, Side::Yuri);
    let mut loose = base.clone();
    loose.push(("Tab01.shp".into(), shp(32, 28, 5, 1)));
    load(&mut app, loose);
    radar(&app);
    assert_tab(&app, Side::Yuri, 1, [162, 0, 0, 255]);
    capture(&app, Side::Yuri, "combined-loose");
    for broken in ["SIDEC02.MIX", "SIDEC02MD.MIX"] {
        let mut data = base.clone();
        data.iter_mut().find(|(name, _)| name == broken).unwrap().1 = vec![1];
        load(&mut app, data);
        if broken == "SIDEC02.MIX" {
            radar(&app);
            assert_fallback(&app, Side::Yuri);
            capture(&app, Side::Yuri, "radar-only");
        } else {
            assert_tab(&app, Side::Yuri, 0, [0, 0, 243, 255]);
            assert_tab(&app, Side::Yuri, 1, [0, 203, 0, 255]);
        }
    }
}

fn clock_art() -> sidebar::SidebarArt {
    let mut pal = palette();
    pal[3..6].copy_from_slice(&[60, 48, 20]);
    // An authored horizontal wipe makes the tinted edge easy to check.
    let mut clock = shp(60, 48, 55, 0);
    for (i, mask) in clock[8 + 24 * 55..]
        .as_chunks_mut::<{ 60 * 48 }>()
        .0
        .iter_mut()
        .enumerate()
        .skip(1)
    {
        for row in mask.as_chunks_mut::<60>().0 {
            row[i..].fill(1);
        }
    }
    let base = mix(vec![("SIDEBAR.PAL", pal), ("GCLOCK2.SHP", clock)]);
    sidebar::SidebarArt::load_for_side(
        &AssetFs::from_files(vec![("SIDEC02.MIX".into(), base)]),
        Side::Yuri,
    )
}

#[test]
fn sidebar_yuri_clock_keeps_its_mask_on_hold_and_clears_when_ready() {
    let mut app = canvas((640, 480));
    let s = app.session.as_mut().unwrap();
    s.sidebar_art = clock_art();
    let slots: Vec<_> = sidebar::slots(s, sidebar::Category::Structures)
        .take(2)
        .collect();
    let slot = slots[0];
    s.buildables[slot].ticks = 120;
    for &id in &slots {
        let pixels = (0..60 * 48)
            .flat_map(|i| {
                if (i % 60 / 6 + i / 360) % 2 == 0 {
                    [32, 80, 112, 255]
                } else {
                    [64, 192, 176, 255]
                }
            })
            .collect();
        s.buildables[id].cameo = Some((60, 48, pixels));
    }
    let check = |app: &App, name: &str, tinted: bool, label: bool| {
        let s = app.session.as_ref().unwrap();
        let before = yr_app::snapshot::encode(s).unwrap();
        let p = frame(app);
        let pixel = |x: usize, y: usize| {
            let at = ((228 + y) * 640 + 472 + 22 + x) * 4;
            &p[at..at + 4]
        };
        assert_eq!(
            pixel(59, 42),
            if tinted {
                &[136, 136, 96, 255]
            } else {
                &[32, 80, 112, 255]
            },
            "{name}"
        );
        if s.slot_head(slot).is_some() {
            assert_eq!(
                pixel(63 + 59, 42),
                &[16, 40, 56, 255],
                "other building dims"
            );
        }
        assert_eq!(
            (0..14).any(|y| (0..60).any(|x| pixel(x, y) == [248, 252, 0, 255])),
            label,
            "{name}"
        );
        capture(app, Side::Yuri, name);
        assert!(before == yr_app::snapshot::encode(s).unwrap());
        println!("Authored sidebar {name} at tick {}", s.sim.tick());
    };
    check(&app, "idle", false, false);
    app.sidebar_click(slot);
    app.tick_session();
    for _ in 0..36 {
        app.tick_session();
    }
    check(&app, "paid", true, false);
    app.sidebar_right_click(slot);
    app.tick_session();
    check(&app, "held", true, true);
    app.sidebar_click(slot);
    app.tick_session();
    for _ in 0..40 {
        app.tick_session();
    }
    check(&app, "resumed", true, false);
    for _ in 0..500 {
        if app.session.as_ref().unwrap().ready_structure() == Some(slot) {
            break;
        }
        app.tick_session();
    }
    assert_eq!(app.session.as_ref().unwrap().ready_structure(), Some(slot));
    check(&app, "ready", false, true);
}

#[test]
fn sidebar_yard_queues_keep_other_page_bright_and_animate_both_clocks() {
    use sidebar::Category::{Defences, Structures};
    let mut app = canvas((640, 480));
    let mut s = session_with_rules("", "[GAPILE]\nBuildCat=Combat\n");
    s.sim.set_ai(None);
    s.sim.set_credits(10000);
    s.sidebar_art = clock_art();
    let [a, b] = [Structures, Defences].map(|page| sidebar::slots(&s, page).next().unwrap());
    let competing = sidebar::slots(&s, Structures).nth(1).unwrap();
    for (slot, colour, ticks) in [
        (a, [32, 80, 112, 255], 90),
        (b, [74, 158, 134, 255], 60),
        (competing, [32, 80, 112, 255], 90),
    ] {
        s.buildables[slot].ticks = ticks;
        s.buildables[slot].cameo = Some((60, 48, colour.repeat(60 * 48)));
    }
    app.session = Some(s);
    let advance = |app: &mut App| {
        app.tick_session();
        let Some(dir) = std::env::var_os("OPENYR_YARD_PROOF") else {
            return;
        };
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = app.session.as_ref().unwrap();
        for page in [Structures, Defences] {
            let mut pixels = vec![0; 168 * 480 * 4];
            sidebar::draw(&mut pixels, 168, 480, s, page, None);
            std::fs::write(
                dir.join(format!("{}-{:03}.png", page.file_name(), s.sim.tick())),
                yr_render::png::encode_rgba(168, 480, &pixels),
            )
            .unwrap();
        }
    };
    let check = |app: &mut App, name: &str| {
        println!(
            "Yard queues {name} at tick {}",
            app.session.as_ref().unwrap().sim.tick()
        );
        let mut colours = Vec::new();
        for page in [Structures, Defences] {
            app.sidebar_view.select(page);
            let pixels = frame(app);
            let at = ((228 + 42) * 640 + 472 + 22 + 59) * 4;
            colours.push(<[u8; 4]>::try_from(&pixels[at..at + 4]).unwrap());
            capture(
                app,
                Side::Yuri,
                &format!("queues-{name}-{}", page.file_name()),
            );
        }
        colours
    };
    let available = check(&mut app, "available");
    app.sidebar_click(a);
    app.sidebar_click(competing);
    assert_eq!(app.pending.len(), 1);
    advance(&mut app);
    let first = check(&mut app, "first");
    assert_ne!(first[0], available[0]);
    assert_eq!(first[1], available[1]);
    app.sidebar_click(b);
    for _ in 0..18 {
        advance(&mut app);
    }
    let both = check(&mut app, "both");
    assert_ne!(both[1], available[1]);
    app.sidebar_right_click(a);
    advance(&mut app);
    let held = *app.session.as_ref().unwrap().slot_head(a).unwrap();
    assert!(held.held);
    for _ in 0..48 {
        advance(&mut app);
    }
    let split = check(&mut app, "held");
    assert_eq!(split, [first[0], available[1]]);
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.slot_head(a), Some(&held));
    assert!(s.slot_ready(b));
    app.sidebar_click(a);
    for _ in 0..90 {
        advance(&mut app);
    }
    assert_eq!(check(&mut app, "ready"), available);
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        sidebar::ready_categories(s).collect::<Vec<_>>(),
        [Structures, Defences]
    );
    app.sidebar_right_click(a);
    advance(&mut app);
    assert_eq!(app.session.as_ref().unwrap().ready_structure(), Some(b));
    check(&mut app, "cancelled");
}
