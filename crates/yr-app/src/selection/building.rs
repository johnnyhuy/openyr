//! Screen-space building status. The foundation follows zoom, the UI pixels do not.
use super::{AssetFs, Colour, Palette, ShpFile, TechnoKind};
use crate::{
    localization::SidebarNames,
    session::Session,
    sidebar::{text::Typeface, Canvas, WIDTH},
};
use yr_formats::IniFile;
use yr_rules::Rules;
use yr_sim::Building;

mod health;
type Icon = Vec<(i32, i32, Colour)>;

#[derive(Default)]
pub(crate) struct BuildingUi {
    kinds: Vec<Kind>,
    primary: String,
    occupant_icons: [Option<Icon>; 13],
    health: health::Strip,
}

#[derive(Default)]
struct Kind {
    name: Option<String>,
    height: Option<u8>,
    unselectable: bool,
    hidden: bool,
    occupant_frame: usize,
}

impl BuildingUi {
    pub(crate) fn load(
        fs: &AssetFs,
        rules: &Rules,
        map: &IniFile,
        ids: &[String],
        names: &SidebarNames,
    ) -> Self {
        let kinds = ids
            .iter()
            .map(|id| {
                let Some(t) = rules.techno(id) else {
                    return Kind::default();
                };
                Kind {
                    name: (t.kind == TechnoKind::Building).then(|| names.building_label(t)),
                    height: t.art.as_ref().and_then(|a| a.height),
                    unselectable: t.selectable == Some(false),
                    hidden: t.invisible_in_game == Some(true),
                    occupant_frame: occupant_frame(map, id, t.occupy_pip.as_deref()),
                }
            })
            .collect();
        let mut ui = Self {
            kinds,
            primary: names.primary_label(),
            ..Default::default()
        };
        if let Some((sheet, palette)) = pip_sheet(fs) {
            // Both shapes use the same 16x16 canvas, including the short
            // green mark whose visible pixels start lower and further left.
            for frame in [1, 6, 7, 8, 9, 10, 11, 12] {
                ui.occupant_icons[frame] = decode_icon(&sheet, &palette, frame, (5, 1));
            }
            if let Some(strip) = health::Strip::load(&sheet, &palette) {
                ui.health = strip;
            }
        }
        ui
    }

    pub(crate) fn hidden(&self, kind: u16) -> bool {
        self.kinds.get(usize::from(kind)).is_some_and(|k| k.hidden)
    }
}

fn occupant_frame(map: &IniFile, id: &str, pip: Option<&str>) -> usize {
    // A map section without OccupyPip resets this one display setting.
    // The merged rules still supply the other infantry properties.
    if map
        .section(id)
        .is_some_and(|section| section.get("OccupyPip").is_none())
    {
        return 1;
    }
    match pip.unwrap_or_default().to_ascii_lowercase().as_str() {
        "green" => 1,
        "personyellow" => 8,
        "personwhite" => 9,
        "personred" => 10,
        "personblue" => 11,
        "personpurple" => 12,
        _ => 7,
    }
}

fn pip_sheet(fs: &AssetFs) -> Option<(ShpFile<'_>, Palette)> {
    let sheet = ShpFile::parse(fs.read("PIPS.SHP")?).ok()?;
    if (sheet.width, sheet.height) != (16, 16) {
        return None;
    }
    Some((sheet, Palette::parse(fs.read("PALETTE.PAL")?)?))
}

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

impl Session {
    fn draw_seat(
        &self,
        guest: Option<&yr_sim::Unit>,
        x: i32,
        y: i32,
        put: &mut impl FnMut(i32, i32, Colour),
    ) {
        let frame = guest.map_or(6, |u| {
            self.building_ui
                .kinds
                .get(usize::from(u.kind))
                .map_or(7, |k| k.occupant_frame)
        });
        if let Some(pixels) = &self.building_ui.occupant_icons[frame] {
            for &(u, v, c) in pixels {
                put(x + u, y + v, c);
            }
        } else {
            let color = if guest.is_some() {
                [96, 236, 100, 255]
            } else {
                [76, 82, 91, 255]
            };
            for j in 0..6 {
                for k in 0..3 {
                    put(x + k, y + j, color);
                }
            }
        }
    }

    pub fn building_selectable(&self, id: u32) -> bool {
        self.sim
            .buildings()
            .iter()
            .find(|b| b.id == id)
            .is_some_and(|b| {
                !self.sim.occupants(id).is_empty()
                    || !self
                        .building_ui
                        .kinds
                        .get(usize::from(b.kind))
                        .is_some_and(|k| k.unselectable)
            })
    }

    pub fn draw_building_name(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        kind: u16,
        cursor: (f64, f64),
    ) {
        let Some(name) = self
            .building_ui
            .kinds
            .get(usize::from(kind))
            .and_then(|k| k.name.as_ref())
        else {
            return;
        };
        let (width, height) = size;
        let world = width.saturating_sub(WIDTH) as i32;
        let face = Typeface(self.sidebar_art.font.as_ref());
        let h = face.line_height() + 4;
        if world < 20
            || (height as i32) < h
            || !valid(frame, size)
            || !(0.0..f64::from(world)).contains(&cursor.0)
            || !(0.0..f64::from(height)).contains(&cursor.1)
        {
            return;
        }
        let mut text = String::new();
        for c in name.chars().take(80) {
            text.push(c);
            if face.width(&text) + 8 > world {
                text.pop();
                break;
            }
        }
        if text.is_empty() {
            return;
        }
        let w = face.width(&text) + 8;
        let x = (cursor.0 as i32).clamp(0, world - w);
        let y = if cursor.1 as i32 + 17 + h <= height as i32 {
            cursor.1 as i32 + 17
        } else {
            (cursor.1 as i32 - h - 17).max(0)
        };
        let mut canvas = Canvas {
            frame,
            width,
            height,
            face,
        };
        canvas.rect((x, y), (w, h), [180, 200, 212, 255]);
        canvas.rect((x + 1, y + 1), (w - 2, h - 2), [0, 0, 0, 255]);
        canvas.text((x + 4, y + 2), &text, [140, 206, 255, 255], 80);
    }

    fn draw_primary(&self, frame: &mut [u8], (width, height): (u32, u32), (cx, cy): (i32, i32)) {
        let face = Typeface(self.sidebar_art.font.as_ref());
        let text = &self.building_ui.primary;
        let (w, h) = (face.width(text) + 9, face.line_height() + 4);
        let world = width.saturating_sub(WIDTH) as i32;
        if text.is_empty() || w > world || cx < 0 || cx >= world || cy < 0 || cy >= height as i32 {
            return;
        }
        let x = (cx - w / 2).clamp(0, world - w);
        let y = cy - h / 2;
        let yellow = [240, 248, 64, 255];
        let mut canvas = Canvas {
            frame,
            width,
            height,
            face,
        };
        canvas.rect((x, y), (w, h), yellow);
        canvas.rect((x + 1, y + 1), (w - 2, h - 2), [0, 0, 0, 255]);
        canvas.text((x + 4, y + 2), text, yellow, 80);
    }

    pub fn draw_building_status(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        b: &Building,
        centre: (f32, f32),
        scale: f32,
        selected: bool,
    ) {
        if !valid(frame, size)
            || !centre.0.is_finite()
            || !centre.1.is_finite()
            || !scale.is_finite()
            || scale <= 0.0
        {
            return;
        }
        let (w, h) = size;
        let world = w.saturating_sub(WIDTH) as i32;
        let scale = scale.min(8.0);
        let height = self
            .building_ui
            .kinds
            .get(usize::from(b.kind))
            .and_then(|k| k.height)
            .unwrap_or_else(|| if b.factory().is_some() { 4 } else { 1 });
        // A tile projects to 60 x 30. Height is a separate art setting.
        let width = 30.0 * f32::from(b.size.0) * scale;
        let depth = 30.0 * f32::from(b.size.1) * scale;
        let dx = width.round() as i32;
        let dy = depth.round() as i32;
        let lift = (15.0 * f32::from(height) * scale).round() as i32;
        if centre.0.abs() > (world + dx + dy + 1024) as f32
            || centre.1.abs() > (h as i32 + dx + dy + lift + 1024) as f32
        {
            return;
        }
        // A 3x2 foundation has a half-pixel centre at 1x. Round only the vertex.
        let back = (
            (centre.0 + (depth - width) / 2.0).round() as i32,
            (centre.1 - (width + depth) / 4.0).round() as i32 - lift,
        );
        let left = (back.0 - dy, back.1 + dy / 2);
        let right = (back.0 + dx, back.1 + dx / 2);
        let mut put = |x: i32, y: i32, c: Colour| {
            if x >= 0 && x < world && y >= 0 && y < h as i32 {
                let offset = (y as usize * w as usize + x as usize) * 4;
                frame[offset..offset + 4].copy_from_slice(&c);
            }
        };
        if selected {
            let white = [255; 4];
            for (x, y) in [left, right, back] {
                for i in 0..(lift + 3) / 4 {
                    put(x, y + i, white);
                }
            }
            // The corner arms cover a quarter of each edge. Include the
            // left endpoint of a run and leave its right endpoint open.
            for ((x, y), span, slope) in [(left, dy, -1), (back, dx, 1)] {
                let length = span.min(1024);
                for i in 0..(length + 3) / 4 {
                    put(x + i, y + slope * (i / 2), white);
                }
                for i in 0..=length / 4 {
                    put(x + span - i, y + slope * ((span - i) / 2), white);
                }
            }
        }
        self.building_ui
            .health
            .draw(left, dy, b, self.sim.red_health(b), &mut put);
        if let Some(capacity) = self.sim.garrison_capacity(b) {
            let guests = self.sim.occupants(b.id);
            // The first person straddles the left ground corner. Paint towards
            // the front so each icon covers its neighbour's right edge.
            let columns = (dx / 4).clamp(1, 255) as usize;
            for i in 0..capacity {
                let x = left.0 + 3 + 4 * (i % columns) as i32;
                let y = left.1 + lift - 8 + 2 * (i % columns) as i32 + 15 * (i / columns) as i32;
                self.draw_seat(guests.get(i), x, y, &mut put);
            }
        }
        if selected
            && b.owner == yr_sim::OWNER_PLAYER
            && b.hp > 0
            && self.sight().building(b)
            && self.sim.is_primary_factory(b)
        {
            // The centre is eight native pixels below the first tile's tip.
            let anchor = (back.0, back.1 + lift + (8.0 * scale).round() as i32);
            self.draw_primary(frame, size, anchor);
        }
    }
}

fn valid(frame: &[u8], (w, h): (u32, u32)) -> bool {
    w <= i32::MAX as u32 / 2
        && h <= i32::MAX as u32 / 2
        && (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            == Some(frame.len())
}

#[cfg(test)]
mod tests;
