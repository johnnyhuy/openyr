//! Map-wide ambient and RGB lighting for the world raster.

use yr_formats::IniFile;
use yr_rules::Decimal;

pub struct MapLighting([[u8; 256]; 3]);

impl MapLighting {
    pub(crate) fn from_ini(ini: &IniFile) -> Option<Box<Self>> {
        let factor = |key| {
            ini.value("Lighting", key)
                .and_then(Decimal::parse)
                .filter(|value| *value >= Decimal::ZERO)
                .unwrap_or(Decimal::ONE)
        };
        let ambient = factor("Ambient");
        let factors = ["Red", "Green", "Blue"].map(|key| ambient.saturating_mul(factor(key)));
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

#[cfg(test)]
mod tests {
    use super::*;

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
