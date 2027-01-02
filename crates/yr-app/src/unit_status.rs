//! Shared world status raster. Geometry is native and remains uncalibrated.
use super::{hp_frac, App, OWNER_PLAYER, SIDEBAR_W};

/// Six-pixel corners track the ground footprint, clipped to the world viewport.
pub(super) fn draw_brackets(
    frame: &mut [u8],
    size: (u32, u32),
    center: (f32, f32),
    half: f32,
    color: [u8; 4],
) {
    let (width, height) = size;
    if (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        != Some(frame.len())
        || !center.0.is_finite()
        || !center.1.is_finite()
        || !half.is_finite()
        || half <= 0.0
    {
        return;
    }
    let world = width.saturating_sub(SIDEBAR_W);
    let rx = half.min(width as f32 + 16.0);
    let ry = (half * 0.5).min(height as f32 + 16.0);
    if center.0 < -rx
        || center.0 > world as f32 + rx
        || center.1 < -ry
        || center.1 > height as f32 + ry
    {
        return;
    }
    let pixel = |frame: &mut [u8], x: i64, y: i64| {
        if x >= 0 && y >= 0 && x < i64::from(world) && y < i64::from(height) {
            let at = ((y as usize * width as usize) + x as usize) * 4;
            frame[at..at + 4].copy_from_slice(&color);
        }
    };
    for sx in [-1, 1] {
        for sy in [-1, 1] {
            let x = center.0.round() as i64 + sx * rx.round() as i64;
            let y = center.1.round() as i64 + sy * ry.round() as i64;
            for step in 0..6 {
                pixel(frame, x - sx * step, y);
                pixel(frame, x, y - sy * step);
            }
        }
    }
}

/// Bordered pips, with a dark lower edge to separate health from terrain.
/// The existing 50/25 percent color thresholds are presentation policy.
pub(super) fn draw_health(
    frame: &mut [u8],
    size: (u32, u32),
    center: (f32, f32),
    width: f32,
    fraction: f32,
) -> Option<(i64, i64)> {
    let (fw, fh) = size;
    if (fw as usize)
        .checked_mul(fh as usize)
        .and_then(|n| n.checked_mul(4))
        != Some(frame.len())
        || !center.0.is_finite()
        || !center.1.is_finite()
        || !width.is_finite()
        || !fraction.is_finite()
        || width <= 0.0
    {
        return None;
    }
    // Fixed UI-pixel pips; zoom changes the number of pips, not their thickness.
    let count = ((width.clamp(12.0, 126.0) as i32) / 3).max(1);
    let span = count * 3 + 1;
    let world = fw.saturating_sub(SIDEBAR_W);
    if center.0 < -(span as f32)
        || center.0 > world as f32 + span as f32
        || center.1 < -5.0
        || center.1 > fh as f32
    {
        return None;
    }
    let x = center.0.round() as i64 - i64::from(span / 2);
    let y = center.1.round() as i64;
    let fraction = fraction.clamp(0.0, 1.0);
    // A living object keeps one pip. Zero health has no colored pixels.
    let filled = (fraction * count as f32).ceil() as i32;
    let (light, dark) = if fraction > 0.5 {
        ([0, 252, 0, 255], [0, 124, 0, 255])
    } else if fraction > 0.25 {
        ([252, 252, 0, 255], [124, 124, 0, 255])
    } else {
        ([252, 0, 0, 255], [124, 0, 0, 255])
    };
    for dx in 0..span {
        for dy in 0..4 {
            let px = x + i64::from(dx);
            let py = y + i64::from(dy);
            if px < 0 || py < 0 || px >= i64::from(world) || py >= i64::from(fh) {
                continue;
            }
            let inside = dy == 1 || dy == 2;
            let pip = dx > 0 && dx < span - 1 && (dx - 1) % 3 < 2;
            let color = if inside && pip && (dx - 1) / 3 < filled {
                if dy == 1 {
                    light
                } else {
                    dark
                }
            } else {
                [0, 0, 0, 255]
            };
            let at = (py as usize * fw as usize + px as usize) * 4;
            frame[at..at + 4].copy_from_slice(&color);
        }
    }
    Some((x, y))
}

impl App {
    pub(super) fn draw_mobile_status(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        unit: &yr_sim::Unit,
        center: (f32, f32),
    ) {
        let (Some(session), Some(map)) = (&self.session, &self.map) else {
            return;
        };
        session.draw_passengers(frame, size, unit.id, center);
        session.draw_ammo(frame, size, unit.id, center);
        let health = hp_frac(unit.hp, unit.max_hp);
        let indicator = session.unit_indicator(unit.kind);
        let bar = if let Some(indicator) = indicator {
            let scale = self.view.zoom / map.scale.max(1) as f32;
            indicator.draw(
                frame,
                size,
                center,
                scale,
                health,
                self.selected.contains(&unit.id),
            )
        } else {
            let half = (14.0 * self.view.zoom).max(5.0);
            draw_health(
                frame,
                size,
                (center.0, center.1 - (half.max(8.0) + 6.0) * 0.5 - 6.0),
                half * 2.0,
                health,
            )
        };
        let Some(anchor) = bar else { return };
        if unit.owner != OWNER_PLAYER || unit.hp <= 0 {
            return;
        }
        if let Some(number) = self.groups.number(unit.id) {
            team_number(frame, size, anchor, number);
        }
        if let Some(benefit) = session.sim.site_benefit(unit) {
            let edge = i64::from(size.0.saturating_sub(SIDEBAR_W));
            let mut put = |x: i64, y: i64, colour: [u8; 4]| {
                if (0..edge).contains(&x) && (0..i64::from(size.1)).contains(&y) {
                    let i = 4 * (y as usize * size.0 as usize + x as usize);
                    frame[i..i + 4].copy_from_slice(&colour);
                }
            };
            if !indicator.is_some_and(|art| art.draw_benefit(anchor, &mut put)) {
                let right = 2 * i64::from(center.0.round() as i32) - anchor.0;
                fallback_benefit(benefit, (right + 3, anchor.1 - 2), put);
            }
        }
    }
}

fn fallback_benefit(
    kind: yr_sim::SiteBenefit,
    (x, y): (i64, i64),
    mut put: impl FnMut(i64, i64, [u8; 4]),
) {
    let (rows, colour) = match kind {
        yr_sim::SiteBenefit::Hospital => ([0x18, 0x18, 0x7e, 0x7e, 0x18, 0x18], [245, 88, 75, 255]),
        yr_sim::SiteBenefit::MachineShop => {
            ([0x0a, 0x0e, 0x0c, 0x18, 0x30, 0x60], [211, 232, 250, 255])
        }
    };
    for (row, mask) in rows.into_iter().enumerate() {
        for col in 0..8 {
            if mask & (0x80 >> col) != 0 {
                put(x + col, y + row as i64, colour);
            }
        }
    }
}

// Keep the digit legible at low zoom and out of the unit hit map.
fn team_number(frame: &mut [u8], (width, height): (u32, u32), (left, top): (i64, i64), number: u8) {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let Some(glyph) = BASIC_FONTS.get(char::from(b'0' + number)) else {
        return;
    };
    let edge = i64::from(width.saturating_sub(SIDEBAR_W));
    for dy in 0..10 {
        let y = top + dy;
        if !(0..i64::from(height)).contains(&y) {
            continue;
        }
        for dx in 0..10 {
            let x = left - 11 + dx;
            if !(0..edge).contains(&x) {
                continue;
            }
            let ink = (1..=8).contains(&dy)
                && (1..=8).contains(&dx)
                && glyph[dy as usize - 1] & (1 << (dx - 1)) != 0;
            let rgb = if ink {
                [24, 22, 15, 255]
            } else {
                [255, 222, 83, 255]
            };
            let at = 4 * (y as usize * width as usize + x as usize);
            frame[at..at + 4].copy_from_slice(&rgb);
        }
    }
}

#[cfg(test)]
mod tests;
