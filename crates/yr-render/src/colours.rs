//! Indexed sprite and vehicle colours shared by previews and live matches.

use crate::lighting::{lit, MapLighting};
use std::collections::HashMap;
use yr_formats::{IniFile, Palette};

const RGB_SCALE: u64 = 255 * 255;

// Keep the full numerator until the sprite shade is known. RGB for the
// menu, radar and saved match configuration still truncates to whole bytes.
fn components(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split(';').next()?.split(',');
    let mut next = || parts.next()?.trim().parse::<u8>().ok().map(u64::from);
    let (hue, saturation, value) = (next()?, next()?, next()?);
    if parts.next().is_some() {
        return None;
    }
    let phase = hue * 6;
    let fraction = phase % 255;
    let high = value * RGB_SCALE;
    let low = value * (255 - saturation) * 255;
    let rising = value * (RGB_SCALE - saturation * (255 - fraction));
    let falling = value * (RGB_SCALE - saturation * fraction);
    Some(match phase / 255 % 6 {
        0 => [high, rising, low],
        1 => [falling, high, low],
        2 => [low, high, rising],
        3 => [low, falling, high],
        4 => [rising, low, high],
        _ => [high, low, falling],
    })
}

fn rgb(base: [u64; 3]) -> [u8; 3] {
    base.map(|c| (c / RGB_SCALE) as u8)
}

/// RGB for a named entry in the retail rules palette.
pub fn named_color(rules: &IniFile, name: &str) -> [u8; 3] {
    rules
        .section("Colors")
        .and_then(|s| s.get(name))
        .and_then(components)
        .map_or([170; 3], rgb)
}

/// Expand a validated `[ColorAdd]` RGB565 triplet `(0..=31, 0..=63, 0..=31)`
/// into 8-bit additive RGB channels.
pub fn color_add_rgb([r, g, b]: [u8; 3]) -> [u8; 3] {
    [
        ((u16::from(r.min(31)) * 255 + 15) / 31) as u8,
        ((u16::from(g.min(63)) * 255 + 31) / 63) as u8,
        ((u16::from(b.min(31)) * 255 + 15) / 31) as u8,
    ]
}

// Value and saturation as basis points of the team's HSV components.
// The same curve fits several teams at different levels of map light.
// See docs/formats/shp.md for the measurement and residual errors.
const SCALE: u64 = 10_000;
const HOUSE_SHADES: [(u64, u64); 16] = [
    (9800, 7650),
    (9066, 7926),
    (8680, 8210),
    (8260, 8480),
    (7795, 8732),
    (7267, 8940),
    (6660, 9130),
    (6040, 9320),
    (5370, 9481),
    (4658, 9641),
    (3943, 9763),
    (3157, 9920),
    (2400, 9920),
    (1603, 9960),
    (804, 9990),
    (0, 10000),
];

type Ramp = [[u8; 3]; 16];

fn ramp(base: [u64; 3]) -> Ramp {
    let peak = base[0].max(base[1]).max(base[2]);
    const DENOMINATOR: u64 = RGB_SCALE * SCALE * SCALE;
    HOUSE_SHADES.map(|(value, saturation)| {
        // Interpolate towards grey at constant hue, then scale brightness.
        base.map(|c| {
            let mixed = c * saturation + peak * (SCALE - saturation);
            ((mixed * value + DENOMINATOR / 2) / DENOMINATOR) as u8
        })
    })
}

#[derive(Default)]
pub(super) struct HouseRamps(HashMap<[u8; 3], Ramp>);

impl HouseRamps {
    pub fn from_rules(rules: &IniFile) -> Self {
        let mut ramps = HashMap::new();
        if let Some(section) = rules.section("Colors") {
            // Keep the lookup bounded even for a mod with a large colour list.
            for (_, raw) in section.entries.iter().rev().take(256) {
                if let Some(base) = components(raw) {
                    ramps.entry(rgb(base)).or_insert_with(|| ramp(base));
                }
            }
        }
        Self(ramps)
    }

    pub fn shades(&self, base: [u8; 3]) -> Ramp {
        self.0.get(&base).copied().unwrap_or_else(|| {
            // Callers can also supply arbitrary RGB values without a rules entry.
            ramp(base.map(|c| u64::from(c) * RGB_SCALE))
        })
    }
}

pub(super) struct IndexedColours<'a> {
    palette: &'a Palette,
    light: Option<&'a MapLighting>,
    house: Option<[[u8; 4]; 16]>,
}

impl<'a> IndexedColours<'a> {
    pub fn new(palette: &'a Palette, light: Option<&'a MapLighting>, team: Option<Ramp>) -> Self {
        let house = team.map(|shades| {
            shades.map(|shade| {
                let [r, g, b] = light.map_or(shade, |l| l.team_rgb(shade));
                [r, g, b, 255]
            })
        });
        Self {
            palette,
            light,
            house,
        }
    }

    pub fn rgba(&self, index: u8) -> [u8; 4] {
        match (&self.house, index) {
            (Some(shades), 16..=31) => shades[usize::from(index - 16)],
            _ => lit(self.light, self.palette.rgba(index)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_colours_keep_the_vehicle_midtones_before_lighting() {
        let rules = IniFile::parse("[Colors]\nGold=43,239,255\n");
        let shades = HouseRamps::from_rules(&rules).shades(named_color(&rules, "Gold"));
        assert_eq!(shades[9], [118, 119, 11]);
        assert_eq!(shades[10], [99, 101, 9]);
    }

    #[test]
    fn team_colours_preserve_rule_precision_and_support_plain_rgb() {
        let rules = IniFile::parse("[Colors]\nCyan=131,200,230 ; comment\nInvalid=1,2,3,4\n");
        let cyan = named_color(&rules, "Cyan");
        assert_eq!(cyan, [49, 215, 230]);
        assert_eq!(named_color(&rules, "Invalid"), [170; 3]);
        let houses = HouseRamps::from_rules(&rules);
        // The red channel of this shade crosses an RGB565 boundary in bright light.
        assert_eq!(houses.shades(cyan)[3], [64, 180, 190]);
        assert_eq!(HouseRamps::default().shades(cyan)[3][0], 63);
        for colour in [[0; 3], [255; 3], [38, 161, 199], cyan] {
            let shades = houses.shades(colour);
            assert_eq!(shades[15], [0; 3]);
            for pair in shades.windows(2) {
                assert!((0..3).all(|i| pair[0][i] >= pair[1][i]));
            }
        }
    }
}
