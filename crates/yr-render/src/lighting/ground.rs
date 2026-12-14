//! Per-tile lighting for the TMP diamond and its projecting pixels.

use super::{factor, lit, LightPost, MapLighting, ObjectLights};
use std::collections::HashMap;
use yr_formats::{IsoTile, MapFile, Palette};
use yr_rules::Decimal;

type Colours = [[u8; 4]; 256];

const MAX_POST_CHECKS: usize = 64 * 1024 * 1024;
const MAX_PALETTES: usize = 256;

pub(crate) struct GroundPalettes<'a> {
    source: &'a Palette,
    uniform: Option<Colours>,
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
        let uniform = (posts.is_empty() && ground == Decimal::ZERO && step == Decimal::ZERO)
            .then(|| std::array::from_fn(|i| lit(lights.world.as_deref(), source.rgba(i as u8))));
        Ok(Self {
            source,
            uniform,
            posts,
            ambient: factor(&map.ini, "Ambient").saturating_sub(ground),
            step,
            channels: ["Red", "Green", "Blue"].map(|key| factor(&map.ini, key).mul_int(1000)),
            palettes: HashMap::new(),
        })
    }

    fn gains(&self, tile: IsoTile, cancelled: &dyn Fn() -> bool) -> Result<[Decimal; 3], String> {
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

        // The strongest channel increases brightness. The remaining tint
        // fits steps of 32 thousandths. See docs/formats/map.md.
        let peak = channels.into_iter().max().unwrap().clamp(1000, 2000);
        let level = (brightness.mul_int(26 * peak) / 1000).clamp(0, 1640);
        let gain = Decimal::trunc_ratio(1, 26)
            .unwrap()
            .saturating_mul(Decimal::from_int(level));
        if channels == [1000; 3] {
            return Ok([gain; 3]);
        }
        Ok(channels.map(|value| {
            let tint = value.clamp(0, peak) * 1000 / peak / 32 * 32;
            gain.saturating_mul(Decimal::trunc_ratio(tint as u64, 1000).unwrap())
        }))
    }

    pub(crate) fn for_tile(
        &mut self,
        tile: IsoTile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<&Colours, String> {
        if let Some(colours) = &self.uniform {
            return Ok(colours);
        }
        let gains = self.gains(tile, cancelled)?;
        // Bound the palette cache on custom maps with many distinct tints.
        if self.palettes.len() >= MAX_PALETTES && !self.palettes.contains_key(&gains) {
            self.palettes.clear();
        }
        Ok(self.palettes.entry(gains).or_insert_with(|| {
            let light = MapLighting::palette_rgb(gains);
            Box::new(std::array::from_fn(|i| {
                lit(Some(&light), self.source.rgba(i as u8))
            }))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(config: &str, level: u8) -> [u8; 4] {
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
        ground.for_tile(tile, &|| false).unwrap()[1]
    }

    #[test]
    fn terrain_light_offsets_use_the_tile_height_and_keep_uniform_maps_unchanged() {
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
