use crate::{match_config::Side, sidebar::art::Image};
use yr_assets::AssetFs;
use yr_formats::{mix_id, CsfFile, MixArchive, Palette, ShpFile, UnicodeFont};

pub(super) const RADAR_Y: i32 = 48;

#[derive(Default)]
pub struct Art {
    pub(super) font: Option<UnicodeFont>,
    pub(super) strings: Option<CsfFile>,
    pub(super) backgrounds: Vec<Image>,
    pub(super) yuri_backgrounds: Vec<Image>,
    pub(super) header: Option<Image>,
    pub(super) controls: Vec<Image>,
    pub(super) chrome: Vec<(Image, i32)>,
    pub(super) tabs: Vec<Image>,
    pub(super) bottom: Option<Image>,
    pub(super) row: Option<Image>,
}
impl Art {
    pub fn load(fs: &AssetFs) -> Self {
        let font = fs
            .read("GAME.FNT")
            .and_then(|b| UnicodeFont::parse(b).ok())
            .filter(|f| f.stride <= 8 && f.lines <= 32 && f.line_height <= 40);
        let strings = fs.read("RA2MD.CSF").and_then(|b| CsfFile::parse(b).ok());
        let yuri_backgrounds = fs
            .read(Side::Yuri.sidebar())
            .and_then(|bytes| MixArchive::parse(bytes).ok())
            .map_or_else(Vec::new, |archive| {
                plates(
                    &archive,
                    "UIBKGDY.PAL",
                    ["BKGDSMY.SHP", "BKGDMDY.SHP", "BKGDLGY.SHP"],
                )
            });
        let mut art = Self {
            yuri_backgrounds,
            font,
            strings,
            ..Self::default()
        };
        let Some(archive) = fs
            .read("SIDEC01.MIX")
            .and_then(|b| MixArchive::parse(b).ok())
        else {
            return art;
        };
        let palette = |name: &str| archive.get_by_id(mix_id(name)).and_then(Palette::parse);
        let named = |name: &str, w, h, n, palette: &Palette| {
            archive
                .get_by_id(mix_id(name))
                .map_or_else(Vec::new, |b| decode(b, w, h, n, palette))
        };
        art.backgrounds = plates(
            &archive,
            "UIBKGD.PAL",
            ["BKGDSM.SHP", "BKGDMD.SHP", "BKGDLG.SHP"],
        );
        let Some(side) = palette("SIDEBAR.PAL") else {
            return art;
        };
        // The filename has not been reverse-resolved. This scoped ID's retail
        // header and three 125x25 canvases are the menu control evidence.
        art.controls = archive
            .get_by_id(0x2f43_f08b)
            .map_or_else(Vec::new, |b| decode(b, 125, 25, 3, &side));
        art.header = archive
            .get_by_id(0xd508_c1a4)
            .and_then(|b| decode(b, 856, 32, 1, &side).pop());
        for (name, w, h, n, y) in [
            ("CREDITS.SHP", 168, 16, 1, 0),
            ("TOP.SHP", 168, 32, 1, 16),
            ("RADAR.SHP", 168, 110, 33, RADAR_Y),
            ("SIDE1.SHP", 168, 69, 1, 158),
        ] {
            if let Some(image) = named(name, w, h, n, &side).into_iter().next() {
                art.chrome.push((image, y));
            }
        }
        for i in 0..4 {
            if let Some(image) = named(&format!("TAB{i:02}.SHP"), 28, 27, 5, &side)
                .into_iter()
                .nth(2)
            {
                art.tabs.push(image);
            }
        }
        art.bottom = named("SIDE3.SHP", 168, 26, 1, &side).pop();
        art.row = named("SIDE2.SHP", 168, 50, 1, &side).pop();
        art
    }
    pub(super) fn label<'a>(&'a self, label: &str, fallback: &'a str) -> &'a str {
        self.strings
            .as_ref()
            .and_then(|csf| csf.get(label))
            .unwrap_or(fallback)
    }
}

fn plates(archive: &MixArchive<'_>, palette: &str, names: [&str; 3]) -> Vec<Image> {
    let Some(palette) = archive.get_by_id(mix_id(palette)).and_then(Palette::parse) else {
        return Vec::new();
    };
    names
        .into_iter()
        .zip([(472, 448), (632, 568), (856, 736)])
        .filter_map(|(name, (w, h))| {
            let bytes = archive.get_by_id(mix_id(name))?;
            decode(bytes, w, h, 1, &palette).pop()
        })
        .collect()
}

fn decode(bytes: &[u8], w: u16, h: u16, count: usize, palette: &Palette) -> Vec<Image> {
    let Ok(shp) = ShpFile::parse(bytes) else {
        return Vec::new();
    };
    if (shp.width, shp.height, shp.frames.len()) != (w, h, count) {
        return Vec::new();
    }
    (0..count)
        .map(|i| {
            Some(Image {
                width: u32::from(w),
                height: u32::from(h),
                pixels: shp
                    .decode_frame_canvas(i)
                    .ok()?
                    .into_iter()
                    .flat_map(|p| if p == 0 { [0; 4] } else { palette.rgba(p) })
                    .collect(),
            })
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shp(width: u16, height: u16, frames: u16) -> Vec<u8> {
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

    fn mix(entries: &[(u32, &[u8])]) -> Vec<u8> {
        let size: usize = entries.iter().map(|(_, data)| data.len()).sum();
        let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
        bytes.extend((size as u32).to_le_bytes());
        let mut offset = 0;
        for &(id, data) in entries {
            let size = data.len() as u32;
            bytes.extend([id, offset, size].into_iter().flat_map(u32::to_le_bytes));
            offset += size;
        }
        for &(_, data) in entries {
            bytes.extend_from_slice(data);
        }
        bytes
    }

    #[test]
    fn yuri_pause_loads_all_three_plates_without_the_allied_archive() {
        let mut palette = [0; 768];
        palette[3..6].copy_from_slice(&[37, 12, 51]);
        let small = shp(472, 448, 1);
        let medium = shp(632, 568, 1);
        let large = shp(856, 736, 1);
        let archive = mix(&[
            (mix_id("UIBKGDY.PAL"), &palette),
            (mix_id("BKGDSMY.SHP"), &small),
            (mix_id("BKGDMDY.SHP"), &medium),
            (mix_id("BKGDLGY.SHP"), &large),
        ]);
        let art = Art::load(&AssetFs::from_files(vec![(
            Side::Yuri.sidebar().into(),
            archive,
        )]));
        assert!(art.backgrounds.is_empty());
        assert_eq!(art.yuri_backgrounds.len(), 3);
        for (plate, size) in art
            .yuri_backgrounds
            .iter()
            .zip([(472, 448), (632, 568), (856, 736)])
        {
            assert_eq!((plate.width, plate.height), size);
            assert_eq!(&plate.pixels[..4], &[150, 48, 207, 255]);
        }
        println!("All three Yuri pause plates use UIBKGDY.PAL without Allied art.");
    }

    #[test]
    fn pause_art_uses_each_available_palette_independently() {
        use crate::menu::{draw, Page, State};

        let plate = shp(472, 448, 1);
        let buttons = shp(125, 25, 3);
        let chrome = shp(168, 16, 1);
        let mut ui = [0; 768];
        ui[3..6].copy_from_slice(&[21, 31, 41]);
        let mut side = [0; 768];
        side[3..6].copy_from_slice(&[40, 24, 12]);
        let state = State {
            page: Page::Pause,
            ..Default::default()
        };

        let mut observations = Vec::new();
        for (case, has_ui, has_side) in [
            ("complete", true, true),
            ("plate-only", true, false),
            ("controls-only", false, true),
            ("plain", false, false),
        ] {
            let mut entries = vec![
                (mix_id("BKGDSM.SHP"), plate.as_slice()),
                (0x2f43_f08b, buttons.as_slice()),
                (mix_id("CREDITS.SHP"), chrome.as_slice()),
            ];
            if has_ui {
                entries.push((mix_id("UIBKGD.PAL"), &ui));
            } else {
                entries.push((mix_id("UIBKGD.PAL"), &[1]));
            }
            if has_side {
                entries.push((mix_id("SIDEBAR.PAL"), &side));
            }
            let art = Art::load(&AssetFs::from_files(vec![(
                "SIDEC01.MIX".into(),
                mix(&entries),
            )]));
            let mut frame = vec![0; 640 * 480 * 4];
            draw(&mut frame, 640, 480, &art, &state, (-1.0, -1.0));
            if let Some(out) = std::env::var_os("OPENYR_PAUSE_PALETTE_PROOF") {
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(
                    std::path::PathBuf::from(out).join(format!("{case}.png")),
                    yr_render::png::encode_rgba(640, 480, &frame),
                )
                .unwrap();
            }
            let pixel = |x: usize, y: usize| {
                let offset = (y * 640 + x) * 4;
                <[u8; 4]>::try_from(&frame[offset..offset + 4]).unwrap()
            };
            let actual = [pixel(10, 10), pixel(496, 229), pixel(475, 5)];
            println!("{case}: plate, control, chrome = {actual:?}");
            let plain = [5, 9, 24, 255];
            let styled_side = [162, 97, 48, 255];
            let expected = [
                if has_ui { [85, 125, 166, 255] } else { plain },
                if has_side {
                    styled_side
                } else {
                    [24, 64, 100, 255]
                },
                if has_side { styled_side } else { plain },
            ];
            observations.push((case, actual, expected));
        }
        for (case, actual, expected) in observations {
            assert_eq!(actual, expected, "{case}");
        }
    }

    #[test]
    fn optional_menu_art_rejects_hostile_or_unexpected_canvases() {
        let palette = Palette::parse(&[0; 768]).unwrap();
        assert!(decode(&[], 125, 25, 3, &palette).is_empty());
        let mut header = vec![0; 8 + 24];
        header[2..4].copy_from_slice(&u16::MAX.to_le_bytes());
        header[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
        header[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(decode(&header, 125, 25, 3, &palette).is_empty());
        header[6..8].copy_from_slice(&1u16.to_le_bytes());
        assert!(decode(&header, 125, 25, 3, &palette).is_empty());
    }
}
