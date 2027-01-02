use crate::{cursor, menu::setup::THUMB_WIDTH, sidebar::art::Image};
use yr_assets::AssetFs;
use yr_formats::{CsfFile, MixArchive, Palette, PcxImage, ShpFile, UnicodeFont};
#[derive(Default)]
pub struct Art {
    pub(super) colors: [[u8; 3]; 8],
    pub cursor: cursor::Art,
    pub(super) font: Option<UnicodeFont>,
    pub(super) strings: Option<CsfFile>,
    pub(super) top: Vec<Image>,
    pub(super) warning: Vec<Image>,
    pub(super) bottom: Option<Image>,
    pub(super) status: Option<Image>,
    pub(super) background: Option<Image>,
    pub(super) setup_background: Option<Image>,
    pub(super) chooser_background: Option<Image>,
    pub(super) buttons: Vec<Image>,
    pub(super) button_back: Option<Image>,
    pub(super) start_markers: [Option<Image>; 8],
    pub(super) scrollbar: Vec<Image>,
    pub(super) setup_thumb: Option<Image>,
    pub(super) checked_box: Option<Image>,
    pub(super) setup_checkbox: Option<Image>,
    pub(super) setup_well: Option<Image>,
    pub(super) score: super::score::Art,
}
impl Art {
    pub fn load(fs: &AssetFs) -> Self {
        let mut art = Self {
            colors: {
                let rules = fs.read_ini("RULESMD.INI").unwrap_or_default();
                std::array::from_fn(|i| {
                    let name = crate::match_config::COLOR_NAMES[i];
                    // Two stock setup swatches differ from the in-match colours.
                    // Preserve the rules value for custom palettes.
                    match (name, yr_render::named_color(&rules, name)) {
                        ("Gold", [252, 255, 16]) => [216, 224, 8],
                        ("DarkBlue", [34, 105, 212]) => [40, 116, 224],
                        (_, rgb) => rgb,
                    }
                })
            },
            cursor: cursor::Art::load(fs),
            font: fs
                .read("GAME.FNT")
                .and_then(|b| UnicodeFont::parse(b).ok())
                .filter(|f| f.stride <= 8 && f.lines <= 32 && f.line_height <= 40),
            strings: fs.read("RA2MD.CSF").and_then(|b| CsfFile::parse(b).ok()),
            ..Self::default()
        };
        let localmd = fs
            .read("LOCALMD.MIX")
            .and_then(|bytes| MixArchive::parse(bytes).ok());
        if let Some(mix) = &localmd {
            let widget = |id, width, height| {
                let image = PcxImage::parse(mix.get_by_id(id)?).ok()?;
                if (image.width, image.height) != (width, height) {
                    return None;
                }
                Some(Image {
                    width,
                    height,
                    pixels: image.to_rgba(),
                })
            };
            art.setup_thumb = widget(0x5c26a605, THUMB_WIDTH as u32, 22);
            art.checked_box = widget(0x04de6c4b, 18, 18);
            art.setup_checkbox = widget(0x429d62c3, 18, 18);
        }
        let shell = fs.read("SHELL.PAL").and_then(Palette::parse);
        let shell2 = fs.read("SHELL2.PAL").and_then(Palette::parse);
        let button = fs.read("SDBTNANM.PAL").and_then(Palette::parse);
        let read = |name, w, h, n, palette: Option<&Palette>| -> Vec<Image> {
            let Some(palette) = palette else {
                return Vec::new();
            };
            let Some(s) = fs.read(name).and_then(|b| ShpFile::parse(b).ok()) else {
                return Vec::new();
            };
            if (s.width, s.height, s.frames.len()) != (w, h, n) {
                return Vec::new();
            }
            (0..n)
                .map(|i| {
                    Some(Image {
                        width: w.into(),
                        height: h.into(),
                        pixels: s
                            .decode_frame_canvas(i)
                            .ok()?
                            .into_iter()
                            .flat_map(|v| if v == 0 { [0; 4] } else { palette.rgba(v) })
                            .collect(),
                    })
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
        };
        // LOCALMD.MIX entry 3b7f5065 is the observed 18x18 marker background.
        // Its filename is unresolved; formats/front-preview.md records the evidence.
        let marker = localmd
            .as_ref()
            .and_then(|mix| mix.get_by_id(0x3b7f5065))
            .and_then(|bytes| ShpFile::parse(bytes).ok())
            .filter(|s| (s.width, s.height, s.frames.len()) == (18, 18, 1))
            .and_then(|s| s.decode_frame_canvas(0).ok());
        if let (Some(indices), Some(font), Some(shell)) = (marker, &art.font, &shell) {
            art.start_markers = std::array::from_fn(|index| {
                let digit = char::from(b'1' + index as u8);
                let glyph = font.glyph(digit).filter(|glyph| glyph.width != 0)?;
                let mut pixels: Vec<u8> = indices
                    .iter()
                    .flat_map(|&i| if i == 0 { [0; 4] } else { shell.rgba(i) })
                    .collect();
                for y in 0..glyph.height.min(18) {
                    for x in 0..u32::from(glyph.width).min(11) {
                        if glyph.pixel(x, y) {
                            let at = ((y * 18 + x + 7) * 4) as usize;
                            pixels[at..at + 4].copy_from_slice(&[248, 236, 96, 255]);
                        }
                    }
                }
                Some(Image {
                    width: 18,
                    height: 18,
                    pixels,
                })
            });
        }
        art.scrollbar = localmd
            .as_ref()
            .and_then(|mix| {
                [
                    (0xeec2554b, 22),
                    (0x85ff1b15, 22),
                    (0x145c99ef, 30),
                    (0x3085cabc, 2),
                    (0xe50a2b3a, 2),
                ]
                .into_iter()
                .map(|(id, height)| {
                    let image = PcxImage::parse(mix.get_by_id(id)?).ok()?;
                    if (image.width, image.height) != (18, height) {
                        return None;
                    }
                    Some(Image {
                        width: 18,
                        height,
                        pixels: image.to_rgba(),
                    })
                })
                .collect::<Option<Vec<_>>>()
            })
            .unwrap_or_default();
        art.setup_well = setup_well(fs);
        art.top = read("SDTP.SHP", 168, 199, 2, shell.as_ref());
        art.warning = read("SDWRNANM.SHP", 92, 53, 91, shell2.as_ref());
        art.bottom = read("SDBTM.SHP", 168, 65, 1, shell.as_ref()).pop();
        art.status = read("LWSCRNL.SHP", 632, 32, 1, shell.as_ref()).pop();
        art.background = read("MNSCRNL.SHP", 632, 568, 1, shell.as_ref()).pop();
        art.setup_background = backdrop(fs, 0x1fb68421, 0xd833dd7e);
        art.chooser_background = backdrop(fs, 0x2eec89db, 0x78a45e31);
        art.buttons = read("SDBTNANM.SHP", 156, 42, 17, button.as_ref());
        art.button_back = read("SDBTNBKGD.SHP", 168, 42, 1, shell2.as_ref()).pop();
        art
    }
    /// The shell of the screen after a match.
    pub fn load_with_score(fs: &AssetFs, side: crate::match_config::Side) -> Self {
        Self {
            score: super::score::Art::load(fs, side),
            ..Self::load(fs)
        }
    }
    pub(super) fn label<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.strings
            .as_ref()
            .and_then(|s| s.get(key))
            .unwrap_or(fallback)
    }
}

fn setup_well(fs: &AssetFs) -> Option<Image> {
    // These classic skin pieces match the observed 50x24 value box.
    // See formats/skirmish-setup.md for archive IDs and composition evidence.
    let mix = MixArchive::parse(fs.read("LOCAL.MIX")?).ok()?;
    let mut parts = Vec::new();
    for (id, width) in [(0x4c8719b4, 8), (0x802d192a, 114), (0x25b63aad, 10)] {
        let image = PcxImage::parse(mix.get_by_id(id)?).ok()?;
        if (image.width, image.height) != (width, 24) {
            return None;
        }
        parts.push(image.to_rgba());
    }
    let box_width = 50;
    let center_origin = (box_width - 114) / 2;
    let right_origin = box_width - 10;
    let mut pixels = Vec::with_capacity(48 * 22 * 4);
    // Preserve the separately drawn bevel by copying only the interior.
    for y in 1..23 {
        for x in 1..49 {
            let (part, width, source_x) = if x < 8 {
                (0, 8, x)
            } else if x >= right_origin {
                (2, 10, x - right_origin)
            } else {
                (1, 114, x - center_origin)
            };
            let at = ((y * width + source_x) * 4) as usize;
            pixels.extend_from_slice(&parts[part][at..at + 4]);
        }
    }
    Some(Image {
        width: 48,
        height: 22,
        pixels,
    })
}

fn backdrop(fs: &AssetFs, image_id: u32, palette_id: u32) -> Option<Image> {
    // The original setup/chooser pair is identified by pixels and archive IDs.
    // Filenames remain unresolved; formats/front-backdrop.md records the evidence.
    let mix = MixArchive::parse(fs.read("NTRLMD.MIX")?).ok()?;
    let palette = Palette::parse(mix.get_by_id(palette_id)?)?;
    let shape = ShpFile::parse(mix.get_by_id(image_id)?).ok()?;
    if (shape.width, shape.height, shape.frames.len()) != (632, 568, 1) {
        return None;
    }
    Some(Image {
        width: 632,
        height: 568,
        pixels: shape
            .decode_frame_canvas(0)
            .ok()?
            .into_iter()
            .flat_map(|index| palette.rgba(index))
            .collect(),
    })
}
