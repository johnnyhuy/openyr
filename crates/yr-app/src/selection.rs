//! Mobile unit status art from the active installation. See docs/formats/shp.md.
use yr_assets::AssetFs;
use yr_formats::{Palette, ShpFile};
use yr_rules::TechnoKind;
use yr_sim::Rank;

mod building;
pub(crate) use building::BuildingUi;

/// Display metadata reconstructed from the map's rules at setup.
#[derive(Clone, Copy)]
pub struct RangeIndicator {
    pub radius_cells: f32,
    pub concentric: bool,
}

impl RangeIndicator {
    fn load(t: &yr_rules::TechnoType, rules: &yr_rules::Rules) -> Option<Self> {
        use yr_rules::Decimal;
        if t.kind != TechnoKind::Building || t.has_radial_indicator != Some(true) {
            return None;
        }
        let gap = t
            .gap_radius_in_cells
            .filter(|_| t.gap_generator == Some(true));
        let vision_radius = |radius: i64| (1..=127).contains(&radius);
        let limit = Decimal::from_int(127);
        let radius = gap
            .filter(|&r| vision_radius(r))
            .or(t.psychic_detection_radius.filter(|&r| vision_radius(r)))
            .map(Decimal::from_int)
            .or_else(|| {
                let id = t.primary.as_ref()?;
                rules
                    .weapons
                    .get(id)?
                    .range
                    .filter(|&r| r > Decimal::ZERO && r <= limit)
            })?;
        Some(Self {
            radius_cells: radius.units() as f32 / Decimal::ONE.units() as f32,
            concentric: t.concentric_radial_indicator == Some(true),
        })
    }
}

type Colour = [u8; 4];
type Pip = [Colour; 4];
type Icon = Vec<(i32, i32, Colour)>;

fn decode_icon(
    sheet: &ShpFile<'_>,
    palette: &Palette,
    frame: usize,
    (x, y): (i32, i32),
) -> Option<Icon> {
    let pixels: Icon = sheet
        .decode_frame_canvas(frame)
        .ok()?
        .into_iter()
        .enumerate()
        .filter(|(_, index)| *index != 0)
        .map(|(j, index)| {
            (
                (j % 16) as i32 - x,
                (j / 16) as i32 - y,
                palette.rgba(index),
            )
        })
        .collect();
    (!pixels.is_empty()).then_some(pixels)
}

pub(crate) struct SelectionArt {
    infantry: Indicator,
    vehicle: Indicator,
    /// One chevron, then three. Both stand on the same baseline.
    ranks: Option<[Icon; 2]>,
}

/// Screen-space pixels relative to the centre of the unit.
pub struct Indicator {
    width: i32,
    rise: f32,
    outline: Colour,
    pips: [Pip; 4],
    benefit: Option<Icon>,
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
        let mut infantry = Indicator::decode(&select, 2, 18, &palette, pips)?;
        let mut vehicle = Indicator::decode(&select, 3, 36, &palette, pips)?;
        // The two canvases share a horizontal origin at the end of the bar.
        infantry.benefit = decode_icon(&sheet, &palette, 13, (4, 6));
        vehicle.benefit = decode_icon(&sheet, &palette, 20, (4, 2));
        let rank = |frame| decode_icon(&sheet, &palette, frame, (4, 14));
        Some(Self {
            infantry,
            vehicle,
            ranks: rank(14).zip(rank(15)).map(<[Icon; 2]>::from),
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
        mut pips: [Pip; 4],
    ) -> Option<Self> {
        let f = sheet.frames.get(i)?;
        let mid = sheet.height / 2;
        if f.width != width || f.y.checked_add(4)? > mid {
            return None;
        }
        let mut outline = None;
        let pixels = sheet.decode_frame(i).ok()?;
        for (n, &index) in pixels.iter().enumerate() {
            let col = n % usize::from(width);
            let y = (n / usize::from(width)) as i32;
            if y < 4 {
                let border = y == 0 || y == 3 || col == 0 || col + 1 == usize::from(width);
                if border != (index != 0) {
                    return None;
                }
            } else if index == 0 {
                continue;
            } else if y + i32::from(f.y) >= i32::from(mid) {
                // Selection uses the bright corner colour on the upper
                // outline. The lower marks do not appear at the feet.
                outline.get_or_insert_with(|| palette.rgba(index));
            } else {
                return None;
            }
        }
        // Empty places alternate dark and grey columns. The two widths
        // start on opposite columns in the offline field samples.
        let grey = palette.rgba(141);
        let column = usize::from(width == 18);
        pips[3][column] = grey;
        pips[3][column + 2] = grey;
        Some(Self {
            width: i32::from(width),
            rise: f32::from(mid - f.y) - if width == 18 { 4.0 } else { 0.0 },
            outline: outline?,
            pips,
            benefit: None,
        })
    }

    /// Draw relative to the same rounded corner as the health strip.
    pub fn draw_benefit(&self, anchor: (i64, i64), mut put: impl FnMut(i64, i64, Colour)) -> bool {
        let Some(icon) = &self.benefit else {
            return false;
        };
        for &(x, y, c) in icon {
            put(
                anchor.0 + i64::from(self.width + x),
                anchor.1 + i64::from(y),
                c,
            );
        }
        true
    }

    /// Keep the strip four pixels high at every zoom. Only a selection
    /// has an outline and a background under the missing health. Return
    /// the top left corner so adjacent labels follow the same rounding.
    pub fn draw(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        centre: (f32, f32),
        scale: f32,
        health: f32,
        selected: bool,
    ) -> Option<(i64, i64)> {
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
            return None;
        }
        let cx = i64::from(centre.0.round() as i32) + i64::from(self.width == 18);
        let cy = i64::from(centre.1.round() as i32);
        let top = cy - i64::from((self.rise * scale).ceil() as i32) - 4;
        let mut pixel = |dx: i32, y: i64, colour: Colour| {
            let x = cx + i64::from(dx);
            if x >= 0 && x < i64::from(world) && y >= 0 && y < i64::from(height) {
                let at = (y as usize * width as usize + x as usize) * 4;
                frame[at..at + 4].copy_from_slice(&colour);
            }
        };
        let left = -self.width / 2;
        if selected {
            for x in left..left + self.width {
                pixel(x, top, self.outline);
                pixel(x, top + 3, self.outline);
            }
            for y in [top + 1, top + 2] {
                pixel(left, y, self.outline);
                pixel(left + self.width - 1, y, self.outline);
            }
        }
        let count = (self.width - 2) / 2;
        let filled = ((health.clamp(0.0, 1.0) * count as f32) as i32).max(i32::from(health > 0.0));
        let tint = if health > 0.5 {
            0
        } else if health > 0.25 {
            1
        } else {
            2
        };
        let visible = if selected { count } else { filled };
        for slot in 0..visible {
            let pip = self.pips[if slot < filled { tint } else { 3 }];
            let x = left + 1 + slot * 2;
            pixel(x, top + 1, pip[0]);
            pixel(x + 1, top + 1, pip[1]);
            pixel(x, top + 2, pip[2]);
            pixel(x + 1, top + 2, pip[3]);
        }
        Some((cx + i64::from(left), top))
    }
}

/// Fixed screen pixels at the lower right of the body. The offset follows the
/// zoom. Its distance from the unit is an OpenYR choice.
fn draw_rank(
    art: Option<&[Icon; 2]>,
    frame: &mut [u8],
    (w, h): (u32, u32),
    rank: Rank,
    infantry: bool,
    centre: (f32, f32),
    scale: f32,
) {
    let (icon, chevrons) = match rank {
        Rank::Rookie => return,
        Rank::Veteran => (0, 1),
        Rank::Elite => (1, 3),
    };
    if !centre.0.is_finite() || !centre.1.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let (right, down) = if infantry { (6.0, 3.0) } else { (18.0, 8.0) };
    let left = i64::from((centre.0 + right * scale).round() as i32);
    let bottom = i64::from((centre.1 + down * scale).round() as i32);
    let world = i64::from(w.saturating_sub(crate::sidebar::WIDTH));
    let mut put = |x: i32, y: i32, colour: Colour| {
        let (x, y) = (left + i64::from(x), bottom + i64::from(y));
        if (0..world).contains(&x) && (0..i64::from(h)).contains(&y) {
            let at = (y as usize * w as usize + x as usize) * 4;
            if let Some(pixel) = frame.get_mut(at..at + 4) {
                pixel.copy_from_slice(&colour);
            }
        }
    };
    if let Some(ranks) = art {
        for &(x, y, colour) in &ranks[icon] {
            put(x, y, colour);
        }
        return;
    }
    for (row, colour) in [(1, [24, 22, 15, 255]), (0, [255, 222, 83, 255])] {
        for n in 0..chevrons {
            for x in 0..7 {
                let y = (x - 3i32).abs() - 5 - 4 * n + row;
                put(x, y, colour);
                put(x, y + 1, colour);
            }
        }
    }
}

impl crate::session::Session {
    pub fn draw_rank(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        rank: Rank,
        infantry: bool,
        centre: (f32, f32),
        scale: f32,
    ) {
        let art = self.selection.as_ref().and_then(|art| art.ranks.as_ref());
        draw_rank(art, frame, size, rank, infantry, centre, scale);
    }

    pub fn draw_passengers(&self, frame: &mut [u8], size: (u32, u32), id: u32, centre: (f32, f32)) {
        if self.sim.transport_rules().is_none() {
            return;
        }
        let units = self.sim.units();
        let Ok(i) = units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        let Some(places) = self.sim.transport_capacity(&units[i]) else {
            return;
        };
        let filled = self
            .sim
            .passengers(id)
            .iter()
            .filter_map(|u| self.sim.passenger_size(u))
            .sum();
        let (light, base) = self
            .unit_indicator(units[i].kind)
            .map_or(([255, 112, 60, 255], [238, 78, 38, 255]), |art| {
                (art.pips[2][0], art.pips[2][2])
            });
        passenger_strip(frame, size, centre, places, filled, seat_tint(light, base));
    }

    /// Draw ammo pips for `PipScale=Ammo` aircraft without passenger pips.
    /// ModEnc PipScale: Red Alert 2 draws one mark per round when `PipWrap=0`
    /// and nothing for empty ammo pips.
    pub fn draw_ammo(&self, frame: &mut [u8], size: (u32, u32), id: u32, centre: (f32, f32)) {
        let units = self.sim.units();
        let Ok(i) = units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        let unit = &units[i];
        if self.sim.transport_capacity(unit).is_some() || !self.sim.shows_ammo_pips(unit.kind) {
            return;
        }
        let Some((ammo, _max)) = self.sim.unit_ammo(unit) else {
            return;
        };
        let filled = usize::from(ammo);
        if filled == 0 {
            return;
        }
        let (light, base) = self
            .unit_indicator(unit.kind)
            .map_or(([252, 252, 80, 255], [220, 180, 32, 255]), |art| {
                (art.pips[1][0], art.pips[1][2])
            });
        passenger_strip(frame, size, centre, filled, filled, seat_tint(light, base));
    }
}

// Give each place an independent bevel, since its neighbour may be empty.
fn seat_tint(light: Colour, base: Colour) -> Pip {
    let shade = |percent: u16| {
        let mut c = base;
        for v in &mut c[..3] {
            *v = (u16::from(*v) * percent / 100) as u8;
        }
        c
    };
    [light, shade(85), shade(85), shade(70)]
}

/// The vehicle strip uses fixed screen pixels. Its first box sits one pixel
/// left of the wide health outline. Open places leave the centre untouched.
fn passenger_strip(
    frame: &mut [u8],
    (w, h): (u32, u32),
    centre: (f32, f32),
    places: usize,
    filled: usize,
    tint: Pip,
) {
    if !centre.0.is_finite()
        || !centre.1.is_finite()
        || (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            != Some(frame.len())
    {
        return;
    }
    let left = i64::from(centre.0.round() as i32) - 19;
    let top = i64::from(centre.1.round() as i32) + 3;
    let world = i64::from(w.saturating_sub(crate::sidebar::WIDTH));
    for slot in 0..places {
        let x = left + 4 * (slot % 9) as i64;
        let y = top + 4 * (slot / 9) as i64;
        for dy in 0..4 {
            for dx in 0..4 {
                let (px, py) = (x + dx, y + dy);
                if px < 0 || px >= world || py < 0 || py >= i64::from(h) {
                    continue;
                }
                let colour = if dx == 0 || dx == 3 || dy == 0 || dy == 3 {
                    [0, 0, 0, 255]
                } else if slot < filled {
                    tint[((dy - 1) * 2 + dx - 1) as usize]
                } else {
                    continue;
                };
                let at = (py as usize * w as usize + px as usize) * 4;
                frame[at..at + 4].copy_from_slice(&colour);
            }
        }
    }
}

#[cfg(test)]
mod tests;
