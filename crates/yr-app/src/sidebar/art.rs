//! Side-specific sidebar assets, kept outside the world's shared filename namespace.

use super::Layout;
use crate::match_config::Side;
use yr_assets::AssetFs;
use yr_formats::{mix_id, MixArchive, Palette, ShpFile, UnicodeFont};

pub(crate) struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Default)]
pub struct SidebarArt {
    pub(super) layout: Layout,
    pub(crate) font: Option<UnicodeFont>,
    pub(super) credits: Option<Image>,
    pub(super) top: Option<Image>,
    pub(super) radar: Vec<Image>,
    pub(super) header: Option<Image>,
    pub(super) row: Option<Image>,
    pub(super) bottom: Option<Image>,
    pub(super) repair: Vec<Image>,
    pub(super) sell: Vec<Image>,
    pub(super) power: Vec<Image>,
    pub(super) tabs: [Vec<Image>; 4],
    // Keep one index per pixel for all 55 phases, including loose overrides.
    pub(super) clock: Vec<Vec<u8>>,
    pub(super) clock_palette: Option<Box<Palette>>,
}

// A malformed optional sheet must not hide the remaining panel. Limit
// decoded size to the expected canvas and convert each frame as it arrives.
fn decode<T>(
    data: Option<&[u8]>,
    name: &str,
    dimensions: (u16, u16, usize),
    check_cancel: &impl Fn() -> Result<(), &'static str>,
    convert: impl Fn(Vec<u8>) -> T,
) -> Result<Vec<T>, &'static str> {
    check_cancel()?;
    let Some(shp) = data.and_then(|bytes| ShpFile::parse(bytes).ok()) else {
        return Ok(Vec::new());
    };
    if (shp.width, shp.height, shp.frames.len()) != dimensions {
        eprintln!("OpenYR: unexpected sidebar sheet {name}");
        return Ok(Vec::new());
    }
    let mut frames = Vec::with_capacity(shp.frames.len());
    for frame in 0..shp.frames.len() {
        if frame != 0 && frame.is_multiple_of(4) {
            check_cancel()?;
        }
        let Ok(indices) = shp.decode_frame_canvas(frame) else {
            return Ok(Vec::new());
        };
        frames.push(convert(indices));
    }
    Ok(frames)
}

impl SidebarArt {
    pub fn load(fs: &AssetFs) -> Self {
        Self::load_for_side(fs, Side::Allied)
    }

    pub fn load_for_side(fs: &AssetFs, side: Side) -> Self {
        Self::load_for_side_with_cancel(fs, side, &|| false)
            .expect("sidebar loading without cancellation")
    }

    pub(crate) fn load_for_side_with_cancel(
        fs: &AssetFs,
        side: Side,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, &'static str> {
        let check_cancel = || -> Result<(), &'static str> {
            if cancelled() {
                Err("Loading cancelled")
            } else {
                Ok(())
            }
        };
        check_cancel()?;
        let layout = match side {
            Side::Allied => Layout::ALLIED,
            Side::Soviet | Side::Yuri => Layout::SOVIET,
        };
        let (control_w, control_h) = layout.service_size;
        let (tab_w, tab_h) = layout.tab_size;
        let font = fs
            .read("GAME.FNT")
            .and_then(|data| match UnicodeFont::parse(data) {
                Ok(font) if font.stride <= 8 && font.lines <= 32 && font.line_height <= 40 => {
                    Some(font)
                }
                Ok(_) => {
                    eprintln!("OpenYR: UI font exceeds supported text dimensions");
                    None
                }
                Err(e) => {
                    eprintln!("OpenYR: UI font unavailable ({e})");
                    None
                }
            });
        // Yuri supplies the radar and its palette in an expansion archive.
        // Resolve each name locally so a missing sheet cannot pull in art
        // from an unrelated side through the shared filename namespace.
        let archive = |side: Side| {
            MixArchive::parse(fs.read(side.sidebar())?)
                .inspect_err(|_| eprintln!("OpenYR: cannot decode {}", side.sidebar()))
                .ok()
        };
        let selected = archive(side);
        let base = (side == Side::Yuri)
            .then(|| archive(Side::Soviet))
            .flatten();
        let read = |name: &str| {
            fs.read_loose(name).or_else(|| {
                let id = mix_id(name);
                selected
                    .as_ref()
                    .and_then(|a| a.get_by_id(id))
                    .or_else(|| base.as_ref()?.get_by_id(id))
            })
        };
        let decode_frames = |name: &str, w, h, count, palette: &Palette| {
            decode(read(name), name, (w, h, count), &check_cancel, |data| {
                Image {
                    width: u32::from(w),
                    height: u32::from(h),
                    pixels: data
                        .into_iter()
                        .flat_map(|i| if i == 0 { [0; 4] } else { palette.rgba(i) })
                        .collect(),
                }
            })
        };
        let palette = read("SIDEBAR.PAL").and_then(Palette::parse);
        let radar = if side == Side::Yuri {
            if let Some(pal) = read("RADARYURI.PAL").and_then(Palette::parse) {
                decode_frames("RADARY.SHP", 168, 110, 33, &pal)?
            } else {
                Vec::new()
            }
        } else if let Some(pal) = &palette {
            decode_frames("RADAR.SHP", 168, 110, 33, pal)?
        } else {
            Vec::new()
        };
        let Some(palette) = palette else {
            check_cancel()?;
            return Ok(Self {
                font,
                radar,
                layout,
                ..Self::default()
            });
        };
        let frames = |name: &str, w, h, count| decode_frames(name, w, h, count, &palette);
        let one = |name, w, h| frames(name, w, h, 1).map(|mut images| images.pop());
        let art = Self {
            font,
            layout,
            credits: one("CREDITS.SHP", 168, 16)?,
            top: one("TOP.SHP", 168, 32)?,
            radar,
            header: one("SIDE1.SHP", 168, 69)?,
            row: one("SIDE2.SHP", 168, 50)?,
            bottom: one("SIDE3.SHP", 168, 26)?,
            repair: frames("REPAIR.SHP", control_w, control_h, 2)?,
            sell: frames("SELL.SHP", control_w, control_h, 2)?,
            power: frames("POWERP.SHP", layout.pip_width, 2, 5)?,
            tabs: [
                frames("TAB00.SHP", tab_w, tab_h, 5)?,
                frames("TAB01.SHP", tab_w, tab_h, 5)?,
                frames("TAB02.SHP", tab_w, tab_h, 5)?,
                frames("TAB03.SHP", tab_w, tab_h, 5)?,
            ],
            clock: decode(
                read("GCLOCK2.SHP"),
                "GCLOCK2.SHP",
                (60, 48, 55),
                &check_cancel,
                std::convert::identity,
            )?,
            clock_palette: Some(Box::new(palette)),
        };
        check_cancel()?;
        Ok(art)
    }
    pub(crate) fn radar_frame(&self, index: usize) -> Option<&Image> {
        self.radar.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::{self, Category};
    use std::path::PathBuf;

    #[test]
    fn sidebar_art_cancels_mid_sheet_and_retries_with_yuri_palette() {
        use std::cell::Cell;

        let mut sheet: Vec<u8> = [0u16, 168, 110, 33]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        let offset = 8 + 24 * 33;
        for _ in 0..33 {
            sheet.extend([0u16, 0, 168, 110].into_iter().flat_map(u16::to_le_bytes));
            sheet.extend([1u32, 0, 0, offset].into_iter().flat_map(u32::to_le_bytes));
        }
        sheet.resize(offset as usize + 168 * 110, 1);
        let mut palette = [0; 768];
        palette[3..6].copy_from_slice(&[21, 31, 41]);
        let files: [(&str, &[u8]); 2] = [("RADARY.SHP", &sheet), ("RADARYURI.PAL", &palette)];
        let mut archive = 2u16.to_le_bytes().to_vec();
        archive.extend(((sheet.len() + palette.len()) as u32).to_le_bytes());
        let mut offset = 0;
        for (name, bytes) in files {
            let len = bytes.len() as u32;
            archive.extend(
                [mix_id(name), offset, len]
                    .into_iter()
                    .flat_map(u32::to_le_bytes),
            );
            offset += len;
        }
        for (_, bytes) in files {
            archive.extend(bytes);
        }
        let fs = AssetFs::from_files(vec![("SIDEC02MD.MIX".into(), archive)]);
        let checks = Cell::new(0);
        let cancelled = SidebarArt::load_for_side_with_cancel(&fs, Side::Yuri, &|| {
            checks.set(checks.get() + 1);
            // Entry, sheet lookup and three frame-batch checkpoints.
            checks.get() == 5
        });
        assert!(matches!(cancelled, Err("Loading cancelled")));
        assert_eq!(checks.get(), 5);

        let yuri = SidebarArt::load_for_side_with_cancel(&fs, Side::Yuri, &|| false).unwrap();
        assert_eq!(yuri.radar.len(), 33);
        for frame in &yuri.radar {
            assert_eq!((frame.width, frame.height), (168, 110));
            assert_eq!(frame.pixels.len(), 168 * 110 * 4);
            assert!(frame
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [85, 125, 166, 255]));
        }
        assert!(yuri.tabs.iter().all(Vec::is_empty));
        assert!(SidebarArt::load(&fs).radar.is_empty());
        println!("Cancelled during Yuri radar decoding. The retry verified every pixel in all 33 frames against RADARYURI.PAL.");
    }

    #[test]
    fn retail_sidebar_soviet_and_yuri_controls_match_source_and_hit_masks() {
        use crate::match_config::Country;
        use sidebar::ServiceMode::{Repair, Sell};
        let Some(dir) = sidebar::retail_directory() else {
            eprintln!("skip: retail install not present");
            return;
        };
        let fs = AssetFs::open(&dir).unwrap();
        let archive = MixArchive::parse(fs.read("SIDEC02.MIX").unwrap()).unwrap();
        let palette = Palette::parse(archive.get_by_id(mix_id("SIDEBAR.PAL")).unwrap()).unwrap();
        let mask = |name: &str| {
            ShpFile::parse(archive.get_by_id(mix_id(name)).unwrap())
                .unwrap()
                .decode_frame_canvas(0)
                .unwrap()
        };
        let buttons = [
            (33, Repair, mask("REPAIR.SHP")),
            (85, Sell, mask("SELL.SHP")),
        ];
        for country in [Country::Russia, Country::Yuri] {
            let mut config = crate::match_config::MatchConfig::default();
            config.players[0].country = country;
            let session = crate::session::load_with_config(
                dir.to_str().unwrap(),
                "EB1.MMX",
                42,
                Default::default(),
                config,
            )
            .unwrap();
            let art = &session.sidebar_art;
            assert_eq!(art.radar.len(), 33);
            assert_eq!(art.clock.len(), 55);
            assert!(art.tabs.iter().all(|frames| frames.len() == 5));
            for (name, images, dimensions) in [
                ("REPAIR.SHP", &art.repair, (52, 32, 2)),
                ("SELL.SHP", &art.sell, (52, 32, 2)),
                ("POWERP.SHP", &art.power, (16, 2, 5)),
                ("TAB00.SHP", &art.tabs[0], (32, 28, 5)),
            ] {
                assert_eq!(images.len(), dimensions.2);
                let source = ShpFile::parse(archive.get_by_id(mix_id(name)).unwrap()).unwrap();
                for (index, image) in images.iter().enumerate() {
                    assert_eq!((image.width, image.height), (dimensions.0, dimensions.1));
                    let expected: Vec<_> = source
                        .decode_frame_canvas(index)
                        .unwrap()
                        .into_iter()
                        .flat_map(|i| if i == 0 { [0; 4] } else { palette.rgba(i) })
                        .collect();
                    assert_eq!(image.pixels, expected, "{name} frame {index}");
                }
            }
            for y in 160..201 {
                for x in 0..168 {
                    let expected = buttons.iter().find_map(|(left, mode, pixels)| {
                        let (dx, dy) = (x - left, y - 165);
                        ((0..52).contains(&dx)
                            && (0..32).contains(&dy)
                            && pixels[(dy * 52 + dx) as usize] != 0)
                            .then_some(*mode)
                    });
                    assert_eq!(
                        sidebar::control_at(168, &session, (f64::from(x), f64::from(y))),
                        expected,
                        "{country:?} {x},{y}"
                    );
                }
            }
            for (i, category) in Category::ALL.into_iter().enumerate() {
                assert_eq!(
                    sidebar::session_tab_at(168, &session, ((20 + i * 32 + 31) as f64, 224.0)),
                    Some(category)
                );
            }
        }
    }

    #[test]
    fn retail_sidebar_matches_source_pixels_and_all_clock_phases() {
        let Some(dir) = sidebar::retail_directory() else {
            eprintln!("skip: retail install not present");
            return;
        };
        let fs = AssetFs::open(&dir).unwrap();
        let archive = MixArchive::parse(fs.read("SIDEC01.MIX").unwrap()).unwrap();
        let source = |name: &str| ShpFile::parse(archive.get_by_id(mix_id(name)).unwrap()).unwrap();
        let palette = Palette::parse(archive.get_by_id(mix_id("SIDEBAR.PAL")).unwrap()).unwrap();
        let mut session = crate::session::load(dir.to_str().unwrap(), "EB1.MMX", 11).unwrap();
        session.sim.set_ai(None);
        let art = &session.sidebar_art;
        assert_eq!(art.clock.len(), 55);
        let clock = source("GCLOCK2.SHP");
        let mut previous = 0;
        for (i, mask) in art.clock[..55].iter().enumerate() {
            let raw = clock.decode_frame_canvas(i).unwrap();
            assert_eq!(mask.len(), 60 * 48);
            for (&pixel, &coverage) in raw.iter().zip(mask) {
                assert_eq!(coverage, pixel, "clock {i}");
            }
            let covered = raw.iter().filter(|&&p| p != 0).count();
            if i > 1 {
                assert!(covered < previous, "clock coverage shrinks after frame 1");
            }
            previous = covered;
        }

        assert!(art.clock[0].iter().all(|&p| p == 0));
        assert_eq!(previous, 60, "last unfinished mask is one column");

        // Check the actual drawn canvas at the observed screen coordinates,
        // using separately decoded SHPs rather than the cached RGBA images.
        let width = 1280;
        let height = 800;
        let x0 = width - sidebar::WIDTH;
        // The first strip below the icons, two of which share a row. The power
        // gauge fills its left columns further down, so they are read higher up.
        let rows = sidebar::slots(&session, Category::Vehicles)
            .count()
            .div_ceil(2);
        let bare_strip = 227 + 50 * rows as u32;
        let mut frame = vec![0; width as usize * height as usize * 4];
        sidebar::draw(
            &mut frame,
            width,
            height,
            &session,
            Category::Vehicles,
            None,
        );
        for (name, frame_index, x, y, columns) in [
            ("CREDITS.SHP", 0, x0, 0, 0..168),
            ("TOP.SHP", 0, x0, 16, 0..168),
            ("RADAR.SHP", 0, x0, 48, 0..168),
            ("TAB00.SHP", 0, x0 + 26, 197, 0..168),
            ("TAB01.SHP", 0, x0 + 55, 197, 0..168),
            ("TAB02.SHP", 0, x0 + 84, 197, 0..168),
            ("TAB03.SHP", 1, x0 + 113, 197, 0..168),
            ("SIDE2.SHP", 0, x0, 427, 0..22),
            ("SIDE2.SHP", 0, x0, bare_strip, 22..168),
            ("SIDE3.SHP", 0, x0, 774, 0..168),
        ] {
            let shp = source(name);
            let indices = shp.decode_frame_canvas(frame_index).unwrap();
            let mut checked = 0;
            for (p, &index) in indices.iter().enumerate() {
                let (dx, dy) = (
                    p as u32 % u32::from(shp.width),
                    p as u32 / u32::from(shp.width),
                );
                // Credit glyphs overlay the source strip.
                if index == 0
                    || !columns.contains(&dx)
                    || (name == "CREDITS.SHP" && (4..15).contains(&dy))
                {
                    continue;
                }
                let at = (((y + dy) * width + x + dx) * 4) as usize;
                assert_eq!(&frame[at..at + 4], &palette.rgba(index), "{name} {dx},{dy}");
                checked += 1;
            }
            assert!(checked > 100, "{name} checked visible source pixels");
        }
        assert!(
            fs.read("SIDE1.SHP").is_none(),
            "side namespace stays separate"
        );

        // Every real queue phase is compared to the raw retail mask over
        // the untouched cameo. A credit stall must freeze its coverage.
        let slot = sidebar::slots(&session, Category::Structures)
            .next()
            .unwrap();
        sidebar::draw(
            &mut frame,
            width,
            height,
            &session,
            Category::Structures,
            None,
        );
        let baseline = frame.clone();
        session.step(&[session.produce(slot).unwrap()]);
        let mut phases = std::collections::BTreeSet::new();
        while session.ready_structure().is_none() {
            let (_, Some((done, total))) = session.slot_status(slot) else {
                panic!("queue head")
            };
            let phase = 1 + ((i128::from(done) * 54) / i128::from(total)) as usize;
            let mask = clock.decode_frame_canvas(phase).unwrap();
            sidebar::draw(
                &mut frame,
                width,
                height,
                &session,
                Category::Structures,
                None,
            );
            for (p, &coverage) in mask.iter().enumerate() {
                let at = (((228 + p as u32 / 60) * width + x0 + 22 + p as u32 % 60) * 4) as usize;
                for c in 0..3 {
                    let expected = if coverage != 0 {
                        let tint = palette.rgba(coverage)[c];
                        let step = [8, 4, 8][c];
                        (baseline[at + c] / (2 * step) + tint / (2 * step)) * step
                    } else {
                        baseline[at + c]
                    };
                    assert_eq!(
                        frame[at + c],
                        expected,
                        "phase {phase} pixel {p} channel {c}"
                    );
                }
            }
            if phases.insert(phase) {
                if let Some(out) = std::env::var_os("OPENYR_RETAIL_UI_DUMP") {
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(
                        PathBuf::from(out).join(format!("clock-{:02}.png", phase - 1)),
                        yr_render::png::encode_rgba(width, height, &frame),
                    )
                    .unwrap();
                }
            }
            if phase == 27 {
                let funded = frame.clone();
                session.sim.set_credits(0);
                sidebar::draw(
                    &mut frame,
                    width,
                    height,
                    &session,
                    Category::Structures,
                    None,
                );
                for y in 228..276 {
                    let start = ((y * width + x0 + 22) * 4) as usize;
                    assert_eq!(&frame[start..start + 60 * 4], &funded[start..start + 60 * 4],
                        "an active paid head keeps its brightness when credits fall below full price");
                }
                let status = session.slot_status(slot);
                for _ in 0..8 {
                    session.step(&[]);
                }
                assert_eq!(
                    session.slot_status(slot),
                    status,
                    "credit starvation freezes the clock"
                );
                session.sim.set_credits(10_000);
            }
            session.step(&[]);
        }
        assert_eq!(phases.len(), 54, "all unfinished phases covered");
        assert_eq!(session.ready_structure(), Some(slot));
        let hash = session.sim.state_hash();
        sidebar::draw(
            &mut frame,
            width,
            height,
            &session,
            Category::Structures,
            None,
        );
        sidebar::draw_tooltip(
            &mut frame,
            width,
            height,
            &session,
            Category::Structures,
            (f64::from(x0 + 24), 229.0),
        );
        assert_eq!(session.sim.state_hash(), hash);
        assert_eq!(
            sidebar::slot_at(
                width,
                260,
                &session,
                Category::Structures,
                (f64::from(x0 + 24), 229.0)
            ),
            None,
            "a clipped cameo cannot be clicked"
        );
        if let Some(out) = std::env::var_os("OPENYR_RETAIL_UI_DUMP") {
            std::fs::write(
                PathBuf::from(out).join("ready-tooltip.png"),
                yr_render::png::encode_rgba(width, height, &frame),
            )
            .unwrap();
        }
    }
}
