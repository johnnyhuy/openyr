//! World lighting and palette adjustments for objects on the battlefield.

mod ground;
pub(super) use ground::{GroundLight, GroundPalettes};

use std::collections::HashMap;
use yr_formats::{IniFile, MapFile};
use yr_rules::{Decimal, TechnoKind};

pub struct MapLighting {
    channels: [[u8; 256]; 3],
    palette_mask: u8,
}

impl MapLighting {
    pub(crate) fn from_ini(ini: &IniFile) -> Option<Box<Self>> {
        let ambient = factor(ini, "Ambient");
        let factors = ["Red", "Green", "Blue"].map(|key| ambient.saturating_mul(factor(ini, key)));
        (factors != [Decimal::ONE; 3]).then(|| {
            Box::new(Self {
                channels: factors.map(|factor| {
                    std::array::from_fn(|sample| factor.mul_int(sample as i64).min(255) as u8)
                }),
                palette_mask: 0xff,
            })
        })
    }

    // The same light applies to six-bit PAL entries and eight-bit team shades.
    // Drop the low bits of expanded PAL samples before looking up the result.
    fn palette(gain: Decimal) -> Self {
        Self::palette_rgb([gain; 3])
    }

    fn palette_rgb([r, g, b]: [Decimal; 3]) -> Self {
        let channel = |bits: u32, gain: Decimal| {
            let maximum = (1_i64 << bits) - 1;
            std::array::from_fn(|sample| {
                let value = gain.mul_int(sample as i64).min(255) >> (8 - bits);
                ((value * 255 + maximum / 2) / maximum) as u8
            })
        };
        Self {
            channels: [channel(5, r), channel(6, g), channel(5, b)],
            palette_mask: 0xfc,
        }
    }

    pub(super) fn team_rgb(&self, [r, g, b]: [u8; 3]) -> [u8; 3] {
        let [red, green, blue] = &self.channels;
        [red[r as usize], green[g as usize], blue[b as usize]]
    }

    pub fn apply(&self, rgba: &mut [u8]) {
        let [red, green, blue] = &self.channels;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[0] = red[usize::from(pixel[0] & self.palette_mask)];
            pixel[1] = green[usize::from(pixel[1] & self.palette_mask)];
            pixel[2] = blue[usize::from(pixel[2] & self.palette_mask)];
        }
    }
}

/// Lighting is resolved per map, before object and terrain pixels are blended.
#[derive(Default)]
pub(crate) struct ObjectLights {
    pub world: Option<Box<MapLighting>>,
    infantry: Option<Box<MapLighting>>,
    vehicles: Option<Box<MapLighting>>,
    aircraft: Option<Box<MapLighting>>,
    vehicle_extra: Option<Decimal>,
    local: Option<LocalLights>,
}

impl ObjectLights {
    fn new(map: &IniFile, rules: &IniFile) -> Self {
        let ambient = factor(map, "Ambient");
        let extra = |key| {
            rules
                .value("AudioVisual", key)
                .and_then(Decimal::parse)
                .filter(|v| *v > Decimal::ZERO)
        };
        let vehicle_extra = extra("ExtraUnitLight");
        let mobile = |extra: Option<Decimal>| {
            let extra = extra?;
            // An infantry sample at ambient 1 and extra light .2 fit a gain of 1.192.
            // Scale other boosts from that observation. See docs/formats/map.md.
            let gain = ambient.saturating_add(extra.saturating_mul(Decimal::parse(".96").unwrap()));
            Some(Box::new(MapLighting::palette(gain)))
        };
        Self {
            world: MapLighting::from_ini(map),
            infantry: mobile(extra("ExtraInfantryLight")),
            vehicles: mobile(vehicle_extra),
            aircraft: mobile(extra("ExtraAircraftLight")),
            vehicle_extra,
            local: None,
        }
    }

    pub fn for_map(
        map: &MapFile,
        rules: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut lights = Self::new(&map.ini, rules);
        let mut posts = Vec::new();
        for obj in &map.structures {
            crate::check_render_cancel(cancelled)?;
            if let Some(post) = LightPost::read(obj, rules) {
                posts.push(post);
            }
        }
        if !posts.is_empty() {
            lights.local = Some(LocalLights {
                ambient: factor(&map.ini, "Ambient"),
                posts,
                sites: HashMap::new(),
                palettes: HashMap::new(),
            });
        }
        Ok(lights)
    }

    pub fn building_level(&mut self, cell: (u16, u16)) -> Option<u16> {
        Some(self.local.as_mut()?.level(cell, Decimal::ZERO))
    }

    pub fn vehicle_level(&mut self, kind: TechnoKind, cell: (u16, u16)) -> Option<u16> {
        if kind != TechnoKind::Vehicle {
            return None;
        }
        Some(self.local.as_mut()?.level(cell, self.vehicle_extra?))
    }

    pub fn building(&self, level: Option<u16>) -> Option<&MapLighting> {
        self.at_level(TechnoKind::Building, level)
    }

    pub fn at_level(&self, kind: TechnoKind, level: Option<u16>) -> Option<&MapLighting> {
        level
            .and_then(|level| self.local.as_ref()?.palettes.get(&level).map(Box::as_ref))
            .or_else(|| self.get(kind))
    }

    pub fn get(&self, kind: TechnoKind) -> Option<&MapLighting> {
        match kind {
            TechnoKind::Infantry => &self.infantry,
            TechnoKind::Vehicle => &self.vehicles,
            TechnoKind::Aircraft => &self.aircraft,
            TechnoKind::Building => &self.world,
        }
        .as_deref()
        .or(self.world.as_deref())
    }
}

struct LightPost {
    cell: (u16, u16),
    radius: u64,
    intensity: Decimal,
    tint: [Decimal; 3],
}

impl LightPost {
    fn read(obj: &yr_formats::MapObject, rules: &IniFile) -> Option<Self> {
        let section = rules.section(&obj.kind)?;
        if !section.get_bool("InvisibleInGame")? || obj.health == 0 {
            return None;
        }
        let radius = u64::try_from(section.get_i64("LightVisibility")?).ok()?;
        let intensity = Decimal::parse(section.get("LightIntensity")?)?;
        (radius > 0 && intensity != Decimal::ZERO).then_some(Self {
            cell: (obj.x, obj.y),
            radius,
            intensity,
            tint: ["LightRedTint", "LightGreenTint", "LightBlueTint"].map(|key| {
                section
                    .get(key)
                    .and_then(Decimal::parse)
                    .unwrap_or_default()
            }),
        })
    }

    fn falloff(&self, cell: (u16, u16)) -> Decimal {
        let dx = u64::from(self.cell.0.abs_diff(cell.0)) * 256;
        let dy = u64::from(self.cell.1.abs_diff(cell.1)) * 256;
        if dx >= self.radius || dy >= self.radius {
            return Decimal::ZERO;
        }
        let distance = (dx * dx + dy * dy).isqrt();
        if distance >= self.radius {
            return Decimal::ZERO;
        }
        Decimal::trunc_ratio(self.radius - distance, self.radius).unwrap()
    }
}

struct LocalLights {
    ambient: Decimal,
    posts: Vec<LightPost>,
    sites: HashMap<(u16, u16), Decimal>,
    palettes: HashMap<u16, Box<MapLighting>>,
}

impl LocalLights {
    fn level(&mut self, cell: (u16, u16), extra: Decimal) -> u16 {
        // A building and a moving vehicle can share the same cell light.
        // Add the class bonus before rounding to a palette level.
        let intensity = self.sites.get(&cell).copied().unwrap_or_else(|| {
            let value = self.posts.iter().fold(self.ambient, |sum, post| {
                sum.saturating_add(post.intensity.saturating_mul(post.falloff(cell)))
            });
            if cell.0 < 512 && cell.1 < 512 {
                self.sites.insert(cell, value);
            }
            value
        });
        let level = intensity.saturating_add(extra).mul_int(26).clamp(0, 1640) as u16;
        self.palettes.entry(level).or_insert_with(|| {
            // Shared step measured on The Alamo and Hail Mary.
            Box::new(MapLighting::palette(level_gain(level)))
        });
        level
    }
}

fn level_gain(level: u16) -> Decimal {
    Decimal::from_int(i64::from(level)).saturating_mul(Decimal::parse(".03844").unwrap())
}

// The drill follows ambient intensity without the terrain RGB tint. At
// full light its original palette steps survive without rounding down.
pub(super) fn drill_light(map: &IniFile, local: Option<u16>) -> MapLighting {
    let level = local.unwrap_or_else(|| factor(map, "Ambient").mul_int(26).clamp(0, 1640) as u16);
    MapLighting::palette(if level == 26 {
        Decimal::ONE
    } else {
        level_gain(level)
    })
}

fn factor(ini: &IniFile, key: &str) -> Decimal {
    configured_factor(ini, key).unwrap_or(Decimal::ONE)
}

fn configured_factor(ini: &IniFile, key: &str) -> Option<Decimal> {
    ini.value("Lighting", key)
        .and_then(Decimal::parse)
        .filter(|v| *v >= Decimal::ZERO)
}

pub(super) fn lit(light: Option<&MapLighting>, mut pixel: [u8; 4]) -> [u8; 4] {
    if let Some(light) = light {
        light.apply(&mut pixel);
    }
    pixel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn building_light_uses_only_valid_invisible_posts_and_limits_extremes() {
        let map = MapFile::parse(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
            [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=Neutral,LAMP,256,4,4,0\n",
        )
        .unwrap();
        let load = |hidden, radius, amount| {
            let ini = IniFile::parse(&format!(
                "[LAMP]\nInvisibleInGame={hidden}\nLightVisibility={radius}\nLightIntensity={amount}\n"
            ));
            ObjectLights::for_map(&map, &ini, &|| false).unwrap()
        };
        for (hidden, radius, intensity) in [
            ("no", "500", "1"),
            ("yes", "0", "1"),
            ("yes", "-1", "1"),
            ("yes", "500", "NaN"),
            ("yes", "500", "0"),
        ] {
            assert!(load(hidden, radius, intensity)
                .building_level((4, 4))
                .is_none());
        }
        let mut shade = load("yes", "1024", "-50%");
        assert_eq!(shade.building_level((4, 4)), Some(13));
        assert_eq!(shade.building_level((6, 4)), Some(19));
        assert_eq!(shade.building_level((8, 4)), Some(26));
        assert_eq!(shade.building_level((u16::MAX, u16::MAX)), Some(26));
        let mut bright = load("yes", "9223372036854775807", "9000000000000");
        let level = bright.building_level((u16::MAX, 0));
        assert_eq!(
            lit(bright.building(level), [4, 4, 4, 97]),
            [255, 255, 255, 97]
        );
        assert_eq!(load("yes", "1024", "-4").building_level((4, 4)), Some(0));
        assert!(ObjectLights::for_map(&map, &map.ini, &|| true).is_err());
    }

    #[test]
    fn vehicle_light_rounds_after_combining_the_post_and_class_bonus() {
        for (x, y, radius, intensity, samples) in [
            (
                64,
                13,
                4000,
                ".5",
                &[
                    (61, 16, 40),
                    (61, 20, 37),
                    (61, 24, 34),
                    (69, 20, 37),
                    (69, 16, 39),
                ][..],
            ),
            (
                84,
                73,
                5000,
                ".2",
                &[
                    (85, 57, 32),
                    (85, 61, 33),
                    (89, 57, 31),
                    (93, 61, 32),
                    (93, 57, 31),
                    (93, 59, 31),
                ][..],
            ),
        ] {
            let map = MapFile::parse(&format!(
                "[Map]\nTheater=TEMPERATE\nSize=0,0,128,128\nLocalSize=0,0,128,128\n\
                 [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=Neutral,LAMP,256,{x},{y},0\n\
                 [LAMP]\nInvisibleInGame=yes\nLightVisibility={radius}\nLightIntensity={intensity}\n\
                 [AudioVisual]\nExtraUnitLight=.2\n"
            )).unwrap();
            let mut lights = ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
            for &(a, b, expected) in samples {
                let site = (a, b);
                let building = lights.building_level(site);
                assert_eq!(
                    lights.vehicle_level(TechnoKind::Vehicle, site),
                    Some(expected)
                );
                assert_eq!(lights.building_level(site), building);
                assert_eq!(lights.vehicle_level(TechnoKind::Infantry, site), None);
                assert_eq!(lights.vehicle_level(TechnoKind::Aircraft, site), None);
            }
        }
    }

    #[test]
    fn unit_pixels_handle_missing_invalid_and_extreme_extra_light() {
        let map = IniFile::parse("[Lighting]\nAmbient=.5\nGreen=.5\nBlue=0");
        let rules = IniFile::parse(
            "[AudioVisual]\nExtraUnitLight=-1\nExtraInfantryLight=bad\nExtraAircraftLight=9000000000000",
        );
        let lights = ObjectLights::new(&map, &rules);
        for kind in [
            TechnoKind::Vehicle,
            TechnoKind::Infantry,
            TechnoKind::Building,
        ] {
            assert_eq!(
                lit(lights.get(kind), [160, 140, 128, 127]),
                [80, 35, 0, 127]
            );
        }
        assert_eq!(
            lit(lights.get(TechnoKind::Aircraft), [160, 140, 128, 127]),
            [255, 255, 255, 127]
        );
        let empty = IniFile::parse("");
        let plain = ObjectLights::new(&empty, &empty);
        for kind in TechnoKind::ALL {
            assert!(plain.get(kind).is_none());
        }
    }

    #[test]
    fn unit_pixels_round_six_bit_samples_to_display_levels() {
        let map = IniFile::parse("[Lighting]\nGreen=.8\nBlue=.68");
        let rules = IniFile::parse("[AudioVisual]\nExtraInfantryLight=.2");
        let lights = ObjectLights::new(&map, &rules);
        let light = lights.get(TechnoKind::Infantry);
        for (input, output) in [
            ([4, 4, 4, 255], [0, 4, 0, 255]),
            ([40, 40, 65, 255], [41, 45, 74, 255]),
            ([69, 130, 44, 255], [82, 154, 49, 255]),
            ([215, 190, 121, 255], [255, 227, 140, 255]),
            ([0, 0, 0, 128], [0, 0, 0, 128]),
        ] {
            assert_eq!(lit(light, input), output);
        }
    }

    #[test]
    fn malformed_factors_default_independently_and_rgb_saturates() {
        let light = |text| MapLighting::from_ini(&IniFile::parse(text));
        for text in [
            "",
            "[Lighting]\nAmbient=1.0\nRed=100%\nGreen=1\nBlue=1",
            "[Lighting]\nAmbient=NaN\nRed=-1\nGreen=garbage\nBlue=999999999999999999999",
        ] {
            assert!(light(text).is_none(), "{text}");
        }
        let mut rgba = [120, 80, 150, 97, 0, 0, 0, 255];
        light("[Lighting]\nAmbient=0.5\nRed=0.5\nGreen=invalid\nBlue=12")
            .unwrap()
            .apply(&mut rgba);
        assert_eq!(rgba, [30, 40, 255, 97, 0, 0, 0, 255]);
    }
    #[test]
    fn team_colours_keep_the_low_bits_without_changing_palette_lighting() {
        let palette = yr_formats::Palette::parse(&[17; 768]).unwrap();
        for text in ["0", "0.75", "1.03788", "1.192", "1.26852", "100"] {
            let gain = Decimal::parse(text).unwrap();
            let light = MapLighting::palette(gain);
            for sample in 0..=255u8 {
                let six = gain.mul_int(i64::from(sample >> 2)).min(63);
                let red = (((six >> 1) * 255 + 15) / 31) as u8;
                let green = ((six * 255 + 31) / 63) as u8;
                assert_eq!(
                    lit(Some(&light), [sample, sample, sample, 128]),
                    [red, green, red, 128],
                    "gain {text} sample {sample}"
                );
            }
            let colours = crate::colours::IndexedColours::new(&palette, Some(&light), None);
            for i in 16..=31 {
                assert_eq!(colours.rgba(i), lit(Some(&light), palette.rgba(i)));
            }
        }
        let light = MapLighting::palette(Decimal::parse("1.192").unwrap());
        assert_eq!(light.team_rgb([0, 17, 34]), [0, 20, 41]);
        assert_eq!(lit(Some(&light), [0, 17, 34, 255]), [0, 16, 33, 255]);
    }
}
