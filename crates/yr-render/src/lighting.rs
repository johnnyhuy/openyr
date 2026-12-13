//! Map-wide ambient and RGB lighting for the world raster.

use yr_formats::IniFile;
use yr_rules::{Decimal, TechnoKind};

pub struct MapLighting([[u8; 256]; 3]);

impl MapLighting {
    pub(crate) fn from_ini(ini: &IniFile) -> Option<Box<Self>> {
        let ambient = factor(ini, "Ambient");
        let factors = ["Red", "Green", "Blue"].map(|key| ambient.saturating_mul(factor(ini, key)));
        (factors != [Decimal::ONE; 3]).then(|| {
            Box::new(Self(factors.map(|factor| {
                std::array::from_fn(|sample| factor.mul_int(sample as i64).min(255) as u8)
            })))
        })
    }

    pub fn apply(&self, rgba: &mut [u8]) {
        let [red, green, blue] = &self.0;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel[0] = red[usize::from(pixel[0])];
            pixel[1] = green[usize::from(pixel[1])];
            pixel[2] = blue[usize::from(pixel[2])];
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
}

impl ObjectLights {
    pub fn new(map: &IniFile, rules: &IniFile) -> Self {
        let ambient = factor(map, "Ambient");
        let mobile = |key| {
            let extra = rules
                .value("AudioVisual", key)
                .and_then(Decimal::parse)
                .filter(|v| *v > Decimal::ZERO)?;
            // An infantry sample at ambient 1 and extra light .2 fit a gain of 1.192.
            // Scale other boosts from that observation. See docs/formats/map.md.
            let gain = ambient.saturating_add(extra.saturating_mul(Decimal::parse(".96").unwrap()));
            let channel = |bits: u32| {
                let maximum = (1_i64 << bits) - 1;
                std::array::from_fn(|sample| {
                    let six = gain.mul_int((sample >> 2) as i64).min(63);
                    let value = six >> (6 - bits);
                    ((value * 255 + maximum / 2) / maximum) as u8
                })
            };
            Some(Box::new(MapLighting([channel(5), channel(6), channel(5)])))
        };
        Self {
            world: MapLighting::from_ini(map),
            infantry: mobile("ExtraInfantryLight"),
            vehicles: mobile("ExtraUnitLight"),
            aircraft: mobile("ExtraAircraftLight"),
        }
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

fn factor(ini: &IniFile, key: &str) -> Decimal {
    ini.value("Lighting", key)
        .and_then(Decimal::parse)
        .filter(|v| *v >= Decimal::ZERO)
        .unwrap_or(Decimal::ONE)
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
}
