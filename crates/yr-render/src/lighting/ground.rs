//! Per-tile lighting for the TMP diamond and its projecting pixels.

use super::{configured_factor, factor, lit, LightPost, MapLighting, ObjectLights};
use std::collections::HashMap;
use yr_formats::{IsoTile, MapFile, Palette};
use yr_rules::Decimal;

type Colours = [[u8; 4]; 256];

const MAX_POST_CHECKS: usize = 64 * 1024 * 1024;
const MAX_PALETTES: usize = 256;

/// Keep fractional bands until the shroud has attenuated the tile light.
/// This also keeps bright lamps from clipping before the fade.
#[derive(Clone, Copy)]
pub(crate) struct GroundLight {
    milli_bands: u32,
    tint: [u16; 3],
}

impl GroundLight {
    fn new(brightness: Decimal, channels: [i64; 3]) -> Self {
        // The strongest channel increases brightness. The remaining tint
        // fits steps of 32 thousandths. See docs/formats/map.md.
        let peak = channels.into_iter().max().unwrap().clamp(1000, 2000);
        let milli_bands = brightness.mul_int(26 * peak).clamp(0, i64::from(u32::MAX)) as u32;
        let tint = if channels == [1000; 3] {
            [1000; 3]
        } else {
            channels.map(|value| (value.clamp(0, peak) * 1000 / peak / 32 * 32) as u16)
        };
        Self { milli_bands, tint }
    }

    fn gains(self, index: u8) -> [Decimal; 3] {
        let level = (u64::from(self.milli_bands) * u64::from(index) / 127_000).min(1640);
        let gain = Decimal::trunc_ratio(1, 26)
            .unwrap()
            .saturating_mul(Decimal::from_int(level as i64));
        self.tint
            .map(|t| gain.saturating_mul(Decimal::trunc_ratio(t.into(), 1000).unwrap()))
    }

    pub(crate) fn shade(self, [r, g, b, a]: [u8; 4], index: u8) -> [u8; 4] {
        let [red, green, blue] = self.gains(index);
        let sample = |value: u8, gain: Decimal, mask: u8| {
            gain.mul_int(i64::from(value & 0xfc)).min(255) as u8 & mask
        };
        [
            sample(r, red, 0xf8),
            sample(g, green, 0xfc),
            sample(b, blue, 0xf8),
            a,
        ]
    }
}

pub(crate) struct GroundPalettes<'a> {
    source: &'a Palette,
    uniform: Option<(Colours, GroundLight)>,
    posts: &'a [LightPost],
    ambient: Decimal,
    step: Decimal,
    channels: [i64; 3],
    palettes: HashMap<[Decimal; 3], Box<Colours>>,
}

impl<'a> GroundPalettes<'a> {
    pub(crate) fn new(
        map: &MapFile,
        source: &'a Palette,
        lights: &'a ObjectLights,
    ) -> Result<Self, String> {
        let posts = lights
            .local
            .as_ref()
            .map_or(&[][..], |local| local.posts.as_slice());
        // Limit work even on maps with thousands of overlapping lights.
        if map.tiles.len().saturating_mul(posts.len()) > MAX_POST_CHECKS {
            return Err("Map exceeds terrain lighting budget".into());
        }
        let offset = |key| {
            map.ini
                .value("Lighting", key)
                .and_then(Decimal::parse)
                .unwrap_or_default()
        };
        let ground = offset("Ground");
        let step = offset("Level");
        let configured_ambient = configured_factor(&map.ini, "Ambient");
        let ambient = configured_ambient
            .unwrap_or(Decimal::ONE)
            .saturating_sub(ground);
        let factors = ["Red", "Green", "Blue"].map(|key| factor(&map.ini, key));
        let channels = factors.map(|f| f.mul_int(1000));
        let uniform =
            (posts.is_empty() && ground == Decimal::ZERO && step == Decimal::ZERO).then(|| {
                let light = GroundLight::new(ambient, channels);
                // Explicit neutral light uses the same bands all the way to full
                // visibility. An omitted Ambient preserves the authored palette.
                let neutral = configured_ambient.is_some() && factors == [Decimal::ONE; 3];
                let colours = std::array::from_fn(|i| {
                    let colour = source.rgba(i as u8);
                    if neutral {
                        light.shade(colour, 127)
                    } else {
                        lit(lights.world.as_deref(), colour)
                    }
                });
                (colours, light)
            });
        Ok(Self {
            source,
            uniform,
            posts,
            ambient,
            step,
            channels,
            palettes: HashMap::new(),
        })
    }

    fn tile_light(
        &self,
        tile: IsoTile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<GroundLight, String> {
        let mut brightness = self.ambient.saturating_add(
            self.step
                .saturating_mul(Decimal::from_int(tile.level.into())),
        );
        let mut channels = self.channels;
        for (i, post) in self.posts.iter().enumerate() {
            if i != 0 && i.is_multiple_of(256) {
                crate::check_render_cancel(cancelled)?;
            }
            let weight = post.falloff((tile.x, tile.y));
            if weight == Decimal::ZERO {
                continue;
            }
            brightness = brightness.saturating_add(post.intensity.saturating_mul(weight));
            for (value, tint) in channels.iter_mut().zip(post.tint) {
                *value = value.saturating_add(tint.saturating_mul(weight).mul_int(1000));
            }
        }

        Ok(GroundLight::new(brightness, channels))
    }

    pub(crate) fn for_tile(
        &mut self,
        tile: IsoTile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(&Colours, GroundLight), String> {
        if let Some((colours, light)) = &self.uniform {
            return Ok((colours, *light));
        }
        let light = self.tile_light(tile, cancelled)?;
        let gains = light.gains(127);
        // Bound the palette cache on custom maps with many distinct tints.
        if self.palettes.len() >= MAX_PALETTES && !self.palettes.contains_key(&gains) {
            self.palettes.clear();
        }
        let colours = self.palettes.entry(gains).or_insert_with(|| {
            let light = MapLighting::palette_rgb(gains);
            Box::new(std::array::from_fn(|i| {
                lit(Some(&light), self.source.rgba(i as u8))
            }))
        });
        Ok((colours, light))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(config: &str, level: u8) -> [u8; 4] {
        tile_colours(config, level).0
    }

    fn tile_colours(config: &str, level: u8) -> ([u8; 4], GroundLight) {
        let map = MapFile::parse(&format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
             [IsoMapPack5]\n1=EwAPACAUABQAAAAAAAAAAAAAAAARAAA=\n{config}"
        ))
        .unwrap();
        let palette = Palette::parse(&[40; 768]).unwrap();
        let lights = ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
        let mut ground = GroundPalettes::new(&map, &palette, &lights).unwrap();
        let tile = IsoTile {
            level,
            ..map.tiles[0]
        };
        let (colours, light) = ground.for_tile(tile, &|| false).unwrap();
        (colours[1], light)
    }

    #[test]
    fn partial_shroud_scales_the_light_before_rounding_or_clipping() {
        let (raw, neutral) = tile_colours("", 0);
        assert_eq!(neutral.shade(raw, 48), [48, 52, 48, 255]);
        assert_eq!(neutral.shade([0, 4, 8, 73], 127), [0, 0, 0, 73]);
        assert_eq!(neutral.shade([255; 4], 127), [248, 248, 248, 255]);
        for index in 49..=53 {
            assert_eq!(neutral.shade(raw, index), [56, 60, 56, 255]);
        }
        // At three quarters brightness, 19.5 bands give 5 here. Using
        // the already rounded level of 19 would only give 4.
        let (_, dim) = tile_colours("[Lighting]\nAmbient=.75", 0);
        assert_eq!(dim.shade(raw, 33), [24, 28, 24, 255]);
        let (white, bright) = tile_colours("[Lighting]\nLevel=1", 1);
        assert_eq!(white, [255; 4]);
        assert_eq!(bright.shade(raw, 64), [152, 156, 152, 255]);
        let (_, tint) = tile_colours("[Lighting]\nRed=.5\nBlue=.8", 0);
        assert_eq!(tint.shade(raw, 64), [32, 76, 56, 255]);
        for light in [neutral, dim, bright, tint] {
            let mut prev = [0; 3];
            for i in 1..=127 {
                let [r, g, b, a] = light.shade(raw, i);
                assert!(r >= prev[0] && g >= prev[1] && b >= prev[2]);
                assert_eq!([r & 7, g & 3, b & 7, a], [0, 0, 0, 255]);
                prev = [r, g, b];
            }
        }
    }

    #[test]
    fn neutral_terrain_light_uses_the_last_shroud_band_only_with_explicit_ambient() {
        for (ambient, expected) in [
            ("1", [152, 156, 152, 255]),
            ("75%", [112, 116, 112, 255]),
            ("0", [0, 0, 0, 255]),
        ] {
            let config = format!("[Lighting]\nAmbient={ambient}\nRed=1\nBlue=100%");
            let (colour, light) = tile_colours(&config, 0);
            assert_eq!(colour, expected);
            assert_eq!(colour, light.shade([162, 162, 162, 255], 127));
        }
        for ambient in ["bad", "-1"] {
            assert_eq!(
                sample(&format!("[Lighting]\nAmbient={ambient}"), 0),
                [162, 162, 162, 255]
            );
        }
        assert_eq!(
            sample("[Lighting]\nAmbient=1\nGreen=.5", 0),
            [162, 81, 162, 255]
        );
    }

    #[test]
    fn terrain_light_offsets_use_the_tile_height_and_keep_unconfigured_maps_unchanged() {
        assert_eq!(sample("", 2), [162, 162, 162, 255]);
        assert_eq!(
            sample("[Lighting]\nGround=bad\nLevel=NaN", 2),
            [162, 162, 162, 255]
        );
        let raised = "[Lighting]\nLevel=.039";
        assert_eq!(sample(raised, 2), [173, 174, 173, 255]);
        assert_eq!(sample(raised, 3), [181, 178, 181, 255]);
        let blue = "[Lighting]\nAmbient=.68\nGround=.06\nLevel=.057\nRed=.68\nGreen=.8";
        assert_eq!(sample(blue, 2), [74, 93, 115, 255]);
        assert_eq!(
            sample("[Lighting]\nGround=9000000000000", 0),
            [0, 0, 0, 255]
        );
        assert_eq!(sample("[Lighting]\nLevel=9000000000000", 255), [255; 4]);
    }

    #[test]
    fn terrain_light_bounds_work_and_checks_cancellation_inside_a_cluster() {
        let mut map = MapFile::parse(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
             [IsoMapPack5]\n1=EwAPACAUABQAAAAAAAAAAAAAAAARAAA=\n\
             [Structures]\n0=Neutral,LAMP,256,20,20,0\n\
             [LAMP]\nInvisibleInGame=yes\nLightIntensity=.01\nLightVisibility=1024",
        )
        .unwrap();
        map.structures.resize(1024, map.structures[0].clone());
        let lights = ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
        let palette = Palette::parse(&[40; 768]).unwrap();
        let mut ground = GroundPalettes::new(&map, &palette, &lights).unwrap();
        let tile = map.tiles[0];
        assert!(ground.for_tile(tile, &|| true).is_err());
        assert!(ground.palettes.is_empty());
        map.tiles
            .resize(MAX_POST_CHECKS / map.structures.len() + 1, tile);
        assert!(GroundPalettes::new(&map, &palette, &lights).is_err());
    }

    #[test]
    fn terrain_light_combines_posts_before_choosing_the_colour_and_brightness() {
        let lamp = "[LAMP]\nInvisibleInGame=yes\nLightIntensity=.5\nLightVisibility=1024\n\
            LightRedTint=bad\nLightGreenTint=1.5\nLightBlueTint=.01\n[Structures]\n";
        let one = format!("{lamp}0=Neutral,LAMP,256,20,18,0\n");
        let two = format!("{one}1=Neutral,LAMP,256,20,22,0\n");
        let centre = format!("{lamp}0=Neutral,LAMP,256,20,20,0\n");
        assert_eq!(sample(&two, 0), sample(&centre, 0));
        let [r, g, b, a] = sample(&one, 0);
        assert!(g > r && g > b && a == 255);
        let out = format!("{lamp}0=Neutral,LAMP,256,20,16,0\n");
        assert_eq!(
            sample(&out, 0),
            sample(&format!("{out}1=Neutral,LAMP,0,20,20,0\n"), 0)
        );
        assert_ne!(sample(&out, 0), sample(&one, 0));
    }
}
