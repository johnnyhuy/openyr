//! Mobile unit status art from the active installation. See docs/formats/shp.md.
use yr_assets::AssetFs;
use yr_formats::{Palette, ShpFile};
use yr_rules::TechnoKind;

mod building;
pub(crate) use building::BuildingUi;

type Colour = [u8; 4];
type Pip = [Colour; 4];

pub(crate) struct SelectionArt {
    infantry: Indicator,
    vehicle: Indicator,
}

/// Screen-space pixels relative to the centre of the unit.
pub struct Indicator {
    width: i32,
    rise: f32,
    outline: Vec<(i32, i32, Colour)>,
    corners: Vec<(i32, i32, Colour)>,
    pips: [Pip; 4],
}

impl SelectionArt {
    pub(crate) fn load(fs: &AssetFs) -> Option<Self> {
        let palette = Palette::parse(fs.read("PALETTE.PAL")?)?;
        let select = ShpFile::parse(fs.read("SELECT.SHP")?).ok()?;
        let sheet = ShpFile::parse(fs.read("PIPS.SHP")?).ok()?;
        if (select.width, select.height) != (75, 64) || (sheet.width, sheet.height) != (16, 16) {
            return None;
        }
        let pip = |i: usize| {
            let f = sheet.frames.get(i)?;
            if (f.width, f.height) != (2, 2) {
                return None;
            }
            let pixels: [u8; 4] = sheet.decode_frame(i).ok()?.try_into().ok()?;
            (!pixels.contains(&0)).then(|| pixels.map(|index| palette.rgba(index)))
        };
        let pips = [pip(16)?, pip(17)?, pip(18)?, pip(19)?];
        Some(Self {
            infantry: Indicator::decode(&select, 2, 18, &palette, pips)?,
            vehicle: Indicator::decode(&select, 3, 36, &palette, pips)?,
        })
    }

    pub(crate) fn for_class(&self, class: TechnoKind) -> Option<&Indicator> {
        match class {
            TechnoKind::Infantry => Some(&self.infantry),
            TechnoKind::Vehicle | TechnoKind::Aircraft => Some(&self.vehicle),
            TechnoKind::Building => None,
        }
    }
}

impl Indicator {
    fn decode(
        sheet: &ShpFile<'_>,
        i: usize,
        width: u16,
        palette: &Palette,
        pips: [Pip; 4],
    ) -> Option<Self> {
        let f = sheet.frames.get(i)?;
        let mid = sheet.height / 2;
        if f.width != width || f.y.checked_add(4)? > mid {
            return None;
        }
        let mut outline = Vec::new();
        let mut corners = Vec::new();
        let pixels = sheet.decode_frame(i).ok()?;
        for (n, &index) in pixels.iter().enumerate() {
            let col = n % usize::from(width);
            let x = col as i32 - i32::from(width / 2);
            let y = (n / usize::from(width)) as i32;
            if y < 4 {
                let border = y == 0 || y == 3 || col == 0 || col + 1 == usize::from(width);
                if border != (index != 0) {
                    return None;
                }
                if border {
                    outline.push((x, y, palette.rgba(index)));
                }
            } else if index == 0 {
                continue;
            } else if y + i32::from(f.y) >= i32::from(mid) {
                corners.push((x, y + i32::from(f.y) - i32::from(mid), palette.rgba(index)));
            } else {
                return None;
            }
        }
        if corners.is_empty() {
            return None;
        }
        Some(Self {
            width: i32::from(width),
            rise: f32::from(mid - f.y),
            outline,
            corners,
            pips,
        })
    }

    /// Keep pips legible at every zoom. Move the bottom of the bar with
    /// the unit's height and leave the lower corners at its feet.
    pub fn draw(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        centre: (f32, f32),
        scale: f32,
        health: f32,
        selected: bool,
    ) {
        let (width, height) = size;
        let world = width.saturating_sub(crate::sidebar::WIDTH);
        if !centre.0.is_finite()
            || !centre.1.is_finite()
            || !health.is_finite()
            || !scale.is_finite()
            || scale <= 0.0
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                != Some(frame.len())
        {
            return;
        }
        let cx = i64::from(centre.0.round() as i32);
        let cy = i64::from(centre.1.round() as i32);
        let top = cy - i64::from((self.rise * scale).ceil() as i32) - 4;
        let mut pixel = |dx: i32, y: i64, colour: Colour| {
            let x = cx + i64::from(dx);
            if x >= 0 && x < i64::from(world) && y >= 0 && y < i64::from(height) {
                let at = (y as usize * width as usize + x as usize) * 4;
                frame[at..at + 4].copy_from_slice(&colour);
            }
        };
        for &(x, y, colour) in &self.outline {
            pixel(x, top + i64::from(y), colour);
        }
        if selected {
            for &(x, y, colour) in &self.corners {
                pixel(x, cy + i64::from(y), colour);
            }
        }
        let count = (self.width - 2) / 2;
        let filled = (health.clamp(0.0, 1.0) * count as f32).ceil() as i32;
        let tint = if health > 0.5 {
            0
        } else if health > 0.25 {
            1
        } else {
            2
        };
        for slot in 0..count {
            let pip = self.pips[if slot < filled { tint } else { 3 }];
            let x = 1 - self.width / 2 + slot * 2;
            pixel(x, top + 1, pip[0]);
            pixel(x + 1, top + 1, pip[1]);
            pixel(x, top + 2, pip[2]);
            pixel(x + 1, top + 2, pip[3]);
        }
    }
}

#[cfg(test)]
mod tests;
