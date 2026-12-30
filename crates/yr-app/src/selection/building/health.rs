//! Building health uses overlapping icons on the upper left roof edge.
use super::{decode_icon, Building, Colour, Icon, Palette, ShpFile};

pub(super) struct Strip {
    empty: Icon,
    green: Icon,
    yellow: Icon,
    red: Icon,
}

impl Strip {
    pub(super) fn load(sheet: &ShpFile<'_>, palette: &Palette) -> Option<Self> {
        // The visible 10x7 box starts at (3,5) on the 16x16 canvas.
        let icon = |index| decode_icon(sheet, palette, index, (1, 6));
        Some(Self {
            empty: icon(0)?,
            green: icon(1)?,
            yellow: icon(2)?,
            red: icon(4)?,
        })
    }

    pub(super) fn draw(
        &self,
        (x, y): (i32, i32),
        span: i32,
        b: &Building,
        red: bool,
        put: &mut impl FnMut(i32, i32, Colour),
    ) {
        let count = (span / 4).clamp(1, 256);
        let max = b.max_hp.max(1);
        let hp = b.hp.clamp(0, max);
        // Keep a visible mark for a surviving building below one full slot.
        let filled =
            ((i128::from(hp) * i128::from(count) / i128::from(max)) as i32).max(i32::from(hp > 0));
        let colour = if red {
            &self.red
        } else if hp <= max / 2 {
            &self.yellow
        } else {
            &self.green
        };
        // The lower icon covers the left edge of the preceding one.
        for i in (0..count).rev() {
            let icon = if i < count - filled {
                &self.empty
            } else {
                colour
            };
            for &(u, v, c) in icon {
                put(x + i * 4 + u, y - i * 2 + v, c);
            }
        }
    }
}

impl Default for Strip {
    fn default() -> Self {
        // Plain steps for installations without a complete set of icons.
        let step = |light, dark| {
            let mut pixels = Vec::new();
            for x in 0..4 {
                for (y, colour) in [[0, 0, 0, 255], light, light, dark, dark, [0, 0, 0, 255]]
                    .into_iter()
                    .enumerate()
                {
                    pixels.push((x + 2, y as i32 + 1 - x / 2, colour));
                }
            }
            pixels
        };
        Self {
            empty: step([52, 60, 68, 255], [23, 29, 31, 255]),
            green: step([0, 255, 0, 255], [0, 140, 0, 255]),
            yellow: step([255, 238, 74, 255], [175, 135, 0, 255]),
            red: step([255, 60, 24, 255], [164, 20, 0, 255]),
        }
    }
}
