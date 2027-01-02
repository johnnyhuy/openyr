//! Retail terrain-grid test: build a sim TerrainGrid from a real
//! temperate map and check passability on known cells.
//! Uses `OPENYR_GAMEDIR` when set; otherwise skips when the standard
//! `~/Games/RA2YR/prefix/drive_c/Westwood/RA2` install is absent.

mod retail_support;

use retail_support::install_dir;
use std::collections::HashMap;
use yr_assets::{AssetFs, Theater};
use yr_formats::{IniFile, MapFile, MixArchive, TileSetIndex, TmpFile};
use yr_sim::terrain::{Ground, Loco, TerrainGrid};

#[test]
fn temperate_map_builds_a_sane_terrain_grid() {
    let Some(dir) = install_dir() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let mix_data = std::fs::read(dir.join("mapsmd03.mix")).expect("mapsmd03 readable");
    let mix = MixArchive::parse(&mix_data).expect("mapsmd03 parses");
    let mut found = None;
    for e in mix.entries() {
        let text = String::from_utf8_lossy(mix.get_by_id(e.id).unwrap());
        if !text.contains("[IsoMapPack5]") {
            continue;
        }
        let map = MapFile::parse(&text).expect("map parses");
        if map.theater == "TEMPERATE" && map.tiles.len() > 5_000 {
            found = Some(map);
            break;
        }
    }
    let map = found.expect("a temperate map exists");
    let mut fs = AssetFs::open(&dir).expect("install opens");
    fs.set_theater(Theater::Temperate);
    let ini_name = Theater::Temperate
        .tileset_inis()
        .iter()
        .find(|n| fs.read(n).is_some())
        .unwrap();
    let ini = IniFile::parse(&String::from_utf8_lossy(fs.read(ini_name).unwrap()));
    let index = TileSetIndex::parse(&ini, Theater::Temperate.tile_extension()).unwrap();

    let mut tmps: HashMap<String, TmpFile> = HashMap::new();
    let mut rows: Vec<(u16, u16, u8, u8, u8)> = Vec::new();
    let mut water_cell = None;
    let mut cliff_cell = None;
    for t in &map.tiles {
        let Some(id) = t.tile else { continue };
        let Some(name) = index.file_for(id) else {
            continue;
        };
        let tmp = tmps.entry(name.to_string()).or_insert_with(|| {
            TmpFile::parse(fs.read(name).expect("TMP readable")).expect("TMP parses")
        });
        let Some(cell) = tmp.tiles.get(t.subtile as usize).and_then(Option::as_ref) else {
            continue;
        };
        rows.push((t.x, t.y, t.level, cell.terrain_type, cell.ramp_type));
        if cell.terrain_type == 9 && water_cell.is_none() {
            water_cell = Some((t.x, t.y));
        }
        if cell.terrain_type == 15 && cliff_cell.is_none() {
            cliff_cell = Some((t.x, t.y));
        }
    }
    // Iso tile coordinates run past the Size= rectangle (diamond map),
    // so the grid spans the tile extents.
    let (w, h) = rows.iter().fold((0usize, 0usize), |(w, h), r| {
        (w.max(r.0 as usize + 1), h.max(r.1 as usize + 1))
    });
    let grid = TerrainGrid::from_tiles(0, 0, w, h, rows.into_iter());
    let counts = grid.ground_counts();
    let count = |g: Ground| {
        counts
            .iter()
            .find(|(k, _)| *k == g)
            .map(|e| e.1)
            .unwrap_or(0)
    };
    assert!(
        count(Ground::Water) > 100,
        "temperate map has water: {counts:?}"
    );
    assert!(
        count(Ground::Cliff) > 100,
        "temperate map has cliffs: {counts:?}"
    );
    assert!(
        count(Ground::Clear) > 1_000,
        "temperate map is mostly clear: {counts:?}"
    );

    let (wx, wy) = water_cell.expect("water cell found");
    assert!(
        !grid.passable(Loco::Track, wx, wy),
        "vehicles cannot enter water"
    );
    assert!(grid.passable(Loco::Ship, wx, wy), "ships can enter water");
    let (cx, cy) = cliff_cell.expect("cliff cell found");
    assert!(!grid.passable(Loco::Foot, cx, cy), "cliffs block infantry");

    // The grid plugs into the sim and changes its fingerprint.
    let mut sim = yr_sim::Sim::new(1);
    let before = sim.state_hash();
    sim.set_terrain(grid);
    assert_ne!(
        sim.state_hash(),
        before,
        "terrain is part of the state hash"
    );
}

/// Live-object sprites resolve for the sandbox's units and base on EB1:
/// infantry SHP, voxel tank, NewTheater building art. With
/// `OPENYR_SPRITE_DUMP=<dir>` the 8 tank octants are written as PNGs
/// (eyeball check of facing).
#[test]
fn sprite_bank_resolves_sandbox_art() {
    let Some(dir) = install_dir() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let mut bank =
        yr_render::sprites::SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").expect("bank opens");
    let remap = bank.house_color("Americans");
    for id in [
        "E1", "MTNK", "GACNST", "GAWEAP", "GAPILE", "GAREFN", "GAPOWR",
    ] {
        let s = bank.get(id, 0, remap).unwrap_or_else(|| panic!("{id} art"));
        assert!(s.w > 0 && s.h > 0, "{id} empty");
        assert!(
            s.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255),
            "{id} blank"
        );
    }
    // Infantry facings pick distinct standing frames.
    let a = bank.get("E1", 0, remap).unwrap().rgba.clone();
    let b = bank.get("E1", 128, remap).unwrap().rgba.clone();
    assert_ne!(a, b, "facing changes the infantry frame");
    if let Ok(out) = std::env::var("OPENYR_SPRITE_DUMP") {
        std::fs::create_dir_all(&out).unwrap();
        for o in 0..8u8 {
            let s = bank.get("MTNK", o * 32, remap).unwrap();
            let mut rgba = vec![0; 128 * 128 * 4];
            for y in 0..s.h as i32 {
                for x in 0..s.w as i32 {
                    let (dx, dy) = (64 - s.ax + x, 64 - s.ay + y);
                    if (0..128).contains(&dx) && (0..128).contains(&dy) {
                        let src = (y as usize * s.w as usize + x as usize) * 4;
                        let dst = (dy as usize * 128 + dx as usize) * 4;
                        rgba[dst..dst + 4].copy_from_slice(&s.rgba[src..src + 4]);
                    }
                }
            }
            let png = yr_render::png::encode_rgba(128, 128, &rgba);
            std::fs::write(format!("{out}/mtnk-sim{:03}.png", o * 32), png).unwrap();
        }
    }
}

// EB1 has neutral ambient light and the installed infantry boost is .2.
// Compare each decoded source shade in its expected RGB565 display colour.
fn infantry_pixel([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let level = |c: u8, levels: u32| {
        let six = (f64::from(c / 4) * 1.192).floor().min(63.) as u32;
        let v = six * levels / 64;
        (f64::from(v) * 255. / f64::from(levels - 1)).round() as u8
    };
    [level(r, 32), level(g, 64), level(b, 32), a]
}

/// Check live animation against independently selected retail body and
/// shadow canvases. Optional dumps contain EA art and stay outside git.
#[test]
fn infantry_animation_matches_retail_sequence_canvases() {
    use yr_render::sprites::{screen_octant, InfantryAnimation, SpriteBank, SHADOW_ALPHA};
    use yr_sim::InfantryPhase::*;

    let Some(dir) = install_dir() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let mut fs = AssetFs::open(&dir).expect("install opens");
    fs.set_theater(Theater::Temperate);
    let palette = yr_formats::Palette::parse(fs.read("UNITTEM.PAL").unwrap()).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let remap = bank.house_color("Americans");
    let out = std::env::var("OPENYR_ANIMATION_DUMP").ok();
    if let Some(out) = &out {
        std::fs::create_dir_all(out).unwrap();
    }
    // artmd.ini: GISequence and GuardianGISequence both walk at 8,
    // idle at 56/71, but FireUp starts at 164 and 204 respectively.
    for (id, image, fire_start) in [("E1", "GI.SHP", 164), ("GGI", "GGI.SHP", 204)] {
        let shp = yr_formats::ShpFile::parse(fs.read(image).unwrap()).unwrap();
        for facing in (0..=224u8).step_by(32) {
            let direction = usize::from((8 - screen_octant(facing)) % 8);
            let (held, fire, pack) = if id == "E1" {
                (292, 315, 276)
            } else {
                (315, 323, 180)
            };
            let pose = |stance, since_shot| InfantryAnimation {
                stance: Some(stance),
                since_shot,
                ..Default::default()
            };
            for phase in 0..15u64 {
                for (action, animation, expected) in [
                    (
                        "deploy",
                        pose(Deploying(phase as u8), None),
                        300 + phase as usize,
                    ),
                    (
                        "deployed",
                        pose(Deployed, Some(phase)),
                        if phase < 6 {
                            fire + direction * 6 + phase as usize
                        } else {
                            held + direction
                        },
                    ),
                    (
                        "pack",
                        pose(Packing((phase % 2) as u8), None),
                        pack + direction * 2 + (phase % 2) as usize,
                    ),
                    (
                        "walk",
                        InfantryAnimation {
                            stance: None,
                            moving: true,
                            elapsed: phase * 6,
                            since_shot: None,
                            since_cheer: None,
                        },
                        8 + direction * 6 + (phase % 6) as usize,
                    ),
                    (
                        "fire",
                        InfantryAnimation {
                            stance: None,
                            moving: false,
                            elapsed: 0,
                            since_shot: Some(phase * 3),
                            since_cheer: None,
                        },
                        if phase < 6 {
                            fire_start + direction * 6 + phase as usize
                        } else {
                            direction
                        },
                    ),
                    (
                        "idle",
                        InfantryAnimation {
                            stance: None,
                            moving: false,
                            elapsed: 180 + phase,
                            since_shot: None,
                            since_cheer: None,
                        },
                        56 + phase as usize,
                    ),
                ] {
                    let sprite = bank.get_animated(id, facing, remap, animation).unwrap();
                    let body = shp.decode_frame_canvas(expected).unwrap();
                    let shadow = shp
                        .decode_frame_canvas(expected + shp.frames.len() / 2)
                        .unwrap();
                    for (p, &index) in body.iter().enumerate() {
                        let pixel = &sprite.rgba[p * 4..p * 4 + 4];
                        let alpha = if index != 0 {
                            255
                        } else if shadow[p] != 0 {
                            SHADOW_ALPHA
                        } else {
                            0
                        };
                        assert_eq!(
                            pixel[3], alpha,
                            "{id} {action} facing {facing} phase {phase}, pixel {p}"
                        );
                        if index != 0 && !(16..=31).contains(&index) {
                            assert_eq!(
                                pixel,
                                infantry_pixel(palette.rgba(index)),
                                "retail body pixel"
                            );
                        }
                    }
                    if let Some(out) = &out {
                        std::fs::write(
                            format!("{out}/{id}-{action}-{facing:03}-{phase:02}.png"),
                            yr_render::png::encode_rgba(sprite.w, sprite.h, &sprite.rgba),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}

fn expand_565(word: u16) -> [u8; 4] {
    let scale = |n: u16, top: u16| ((n * 255 + top / 2) / top) as u8;
    [
        scale(word >> 11, 31),
        scale((word >> 5) & 63, 63),
        scale(word & 31, 31),
        255,
    ]
}

#[test]
fn retail_team_colours_apply_to_infantry_at_the_observed_heading() {
    use yr_formats::{Palette, ShpFile};
    use yr_render::sprites::{screen_octant, SpriteBank};

    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    let rules = IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    for file in [
        "UNITTEM.PAL",
        "UNITSNO.PAL",
        "UNITURB.PAL",
        "UNITDES.PAL",
        "UNITLUN.PAL",
        "UNITUBN.PAL",
    ] {
        let palette = Palette::parse(fs.read(file).unwrap()).unwrap();
        let ramp = &palette.entries[16..32];
        assert_eq!(ramp[0], (63, 0, 0), "{file}");
        assert_eq!(ramp[15], (8, 0, 0), "{file}");
        assert!(ramp.windows(2).all(|pair| pair[0].0 > pair[1].0), "{file}");
        assert!(ramp.iter().all(|&(_, g, b)| g == 0 && b == 0), "{file}");
    }

    fs.set_theater(Theater::Temperate);
    let shp = ShpFile::parse(fs.read("GI.SHP").unwrap()).unwrap();
    let facing = 32;
    let ready_frame = usize::from((8 - screen_octant(facing)) % 8);
    let source = shp.decode_frame_canvas(ready_frame).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    // The observed standing GI uses eleven distinct house indices. The blue
    // row is measured. The remaining rows lock down the other skirmish hues.
    const INDICES: [u8; 11] = [18, 20, 23, 24, 25, 26, 27, 28, 29, 30, 31];
    #[rustfmt::skip]
    let rows: [(&str, [u16; 11]); 8] = [
        ("Gold", [0xffe7, 0xef65, 0xb5a2, 0xa502, 0x8c61, 0x73c1, 0x5b00, 0x4a40, 0x2980, 0x10c0, 0x0000]),
        ("DarkRed", [0xfa08, 0xe986, 0xb0e3, 0xa0a2, 0x8882, 0x7861, 0x6041, 0x4820, 0x3020, 0x1800, 0x0000]),
        ("DarkBlue", [0x441b, 0x3378, 0x2293, 0x1a30, 0x11ee, 0x118c, 0x0929, 0x08e7, 0x00a5, 0x0042, 0x0000]),
        ("DarkGreen", [0x5ec9, 0x4e07, 0x34a5, 0x2c24, 0x23a3, 0x1b02, 0x1262, 0x11c1, 0x0941, 0x00a0, 0x0000]),
        ("Orange", [0xfda8, 0xece6, 0xb3c3, 0xa342, 0x8ac2, 0x7a61, 0x61e1, 0x4960, 0x30e0, 0x1860, 0x0000]),
        ("Purple", [0xa238, 0x89b5, 0x6910, 0x60ef, 0x50cd, 0x40ab, 0x3868, 0x2846, 0x1844, 0x0802, 0x0000]),
        ("DarkSky", [0x571d, 0x465a, 0x2cf4, 0x2452, 0x1baf, 0x1b2d, 0x128a, 0x09e8, 0x0945, 0x00a2, 0x0000]),
        ("Magenta", [0xfd9e, 0xecdb, 0xb395, 0xa332, 0x8ab0, 0x7a4d, 0x61cb, 0x4968, 0x30e5, 0x1862, 0x0000]),
    ];
    for (team, expected) in rows {
        assert!(rules.value("Colors", team).is_some(), "{team}");
        let base = yr_render::named_color(&rules, team);
        let sprite = bank.get("E1", facing, base).unwrap();
        assert_eq!(source.len() * 4, sprite.rgba.len(), "{team}");
        let mut shades = std::collections::BTreeSet::new();
        for (&index, pixel) in source.iter().zip(sprite.rgba.as_chunks::<4>().0) {
            if (16..=31).contains(&index) {
                let slot = INDICES.iter().position(|&shade| shade == index).unwrap();
                let expected = expand_565(expected[slot]);
                assert_eq!(*pixel, expected, "{team} index {index}");
                shades.insert(index);
            }
        }
        assert_eq!(shades.into_iter().collect::<Vec<_>>(), INDICES, "{team}");
    }
}

#[test]
fn infantry_deaths_match_retail_body_shadow_and_house_pixels() {
    use yr_render::sprites::{SpriteBank, SHADOW_ALPHA};
    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let palette = yr_formats::Palette::parse(fs.read("UNITTEM.PAL").unwrap()).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    // Reference display words for two synthetic colours in the death frames.
    #[rustfmt::skip]
    let ramps: [([u8; 3], [u16; 16]); 2] = [
        ([220, 30, 30], [0xfaaa, 0xea49, 0xe208, 0xd9c7, 0xc986, 0xb945, 0xa924, 0x98e3, 0x88c3, 0x78a2, 0x6082, 0x5041, 0x3841, 0x2820, 0x1000, 0x0000]),
        ([30, 30, 220], [0x52bf, 0x4a5d, 0x421c, 0x39db, 0x3199, 0x2957, 0x2135, 0x18f3, 0x18d1, 0x10af, 0x108c, 0x084a, 0x0847, 0x0025, 0x0002, 0x0000]),
    ];
    for (id, image) in [("E1", "GI.SHP"), ("GGI", "GGI.SHP")] {
        let shp = yr_formats::ShpFile::parse(fs.read(image).unwrap()).unwrap();
        for (sequence, start, delay) in [(1, 134, 3), (2, 149, 1)] {
            for age in 0..15 * delay {
                let phase = (age / delay) as usize;
                let body = shp.decode_frame_canvas(start + phase).unwrap();
                let shadow = shp
                    .decode_frame_canvas(start + phase + shp.frames.len() / 2)
                    .unwrap();
                for (remap, shades) in ramps {
                    for facing in (0..=224u8).step_by(32) {
                        let s = bank
                            .get_infantry_death(id, sequence, facing, remap, age)
                            .unwrap();
                        assert_eq!(
                            (s.ax, s.ay),
                            (i32::from(shp.width) / 2, i32::from(shp.height) / 2)
                        );
                        for (p, &index) in body.iter().enumerate() {
                            let expected = if (16..=31).contains(&index) {
                                expand_565(shades[usize::from(index - 16)])
                            } else if index != 0 {
                                infantry_pixel(palette.rgba(index))
                            } else if shadow[p] != 0 {
                                [0, 0, 0, SHADOW_ALPHA]
                            } else {
                                [0; 4]
                            };
                            assert_eq!(
                                s.rgba[p * 4..p * 4 + 4],
                                expected,
                                "{id} Die{sequence} age {age} phase {phase} pixel {p}"
                            );
                        }
                    }
                }
            }
            for age in [15 * delay, u64::MAX] {
                assert!(bank
                    .get_infantry_death(id, sequence, 0, [0; 3], age)
                    .is_none());
            }
        }
    }
    assert!(bank.infantry_death_sequence("MTNK", 0).is_none());
    assert!(bank.infantry_death_sequence("E1", u64::MAX).is_none());
    for sequence in [0, 11, 255] {
        assert!(bank
            .get_infantry_death("E1", sequence, 0, [0; 3], 0)
            .is_none());
    }
}

/// Check each resolved layer against independent retail SHP canvases,
/// including damaged ranges, shadow flags, anchors and production gating.
#[test]
fn building_layers_match_retail_canvases() {
    use yr_formats::{IniFile, Palette, ShpFile};
    use yr_render::sprites::{BuildingAnimation, Sprite, SpriteBank, SHADOW_ALPHA};

    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Temperate);
    let art = IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap()));
    let delay = |id: &str, key: &str, damaged: bool| {
        let damaged_key = format!("{key}Damaged");
        let clip = if damaged {
            art.value(id, &damaged_key)
        } else {
            None
        };
        let clip = clip.or_else(|| art.value(id, key)).unwrap();
        art.value(clip, "Rate")
            .map_or(1, |rate| (900 / rate.parse::<u64>().unwrap()).max(1))
    };
    let palette = Palette::parse(fs.read("UNITTEM.PAL").unwrap()).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let remap = bank.house_color("Americans");
    let out = std::env::var("OPENYR_BUILDING_DUMP").ok();
    if let Some(out) = &out {
        std::fs::create_dir_all(out).unwrap();
    }
    let check = |sprite: &Sprite, file: &str, frame, shadow: bool, foundation: (i32, i32)| {
        let shp = ShpFile::parse(fs.read(file).unwrap()).unwrap();
        assert_eq!(
            (sprite.w, sprite.h),
            (u32::from(shp.width), u32::from(shp.height)),
            "{file}"
        );
        assert_eq!(
            (sprite.ax, sprite.ay),
            (i32::from(shp.width) / 2, i32::from(shp.height) / 2 + 15),
            "{file} on {foundation:?}"
        );
        let body = shp.decode_frame_canvas(frame).unwrap();
        let mask = shadow.then(|| {
            shp.decode_frame_canvas(frame + shp.frames.len() / 2)
                .unwrap()
        });
        for (p, &index) in body.iter().enumerate() {
            let pixel = &sprite.rgba[p * 4..p * 4 + 4];
            if index != 0 {
                assert_eq!(pixel[3], 255, "{file}, frame {frame}, pixel {p}");
                if !(16..=31).contains(&index) {
                    assert_eq!(pixel, palette.rgba(index));
                }
            } else {
                assert_eq!(
                    pixel[3],
                    if mask.as_ref().is_some_and(|pixels| pixels[p] != 0) {
                        SHADOW_ALPHA
                    } else {
                        0
                    },
                    "{file}, frame {frame}, pixel {p}"
                );
            }
        }
    };
    for damaged in [false, true] {
        let d = usize::from(damaged);
        for tick in 0..80 {
            let phase = |id, key| (tick / delay(id, key, damaged)) as usize;
            for (id, image, foundation, overlays, bib) in [
                (
                    "GACNST",
                    "GGCNST",
                    (4, 4),
                    vec![(
                        "GGCNST_A.SHP",
                        d * 3 + phase("GACNST", "ActiveAnim") % 3,
                        false,
                    )],
                    None,
                ),
                (
                    "GAPOWR",
                    "GGPOWR",
                    (2, 2),
                    vec![(
                        "GGPOWR_A.SHP",
                        d * 8 + phase("GAPOWR", "ActiveAnim") % 8,
                        false,
                    )],
                    None,
                ),
                (
                    "GAPILE",
                    "GGPILE",
                    (3, 2),
                    vec![(
                        "GGPILE_A.SHP",
                        d * 16 + phase("GAPILE", "ActiveAnim") % 15,
                        true,
                    )],
                    None,
                ),
                (
                    "GAWEAP",
                    "GGWEAP",
                    (5, 3),
                    vec![
                        (
                            "GGWEAP_A.SHP",
                            d * 16 + phase("GAWEAP", "ActiveAnim") % if damaged { 13 } else { 15 },
                            false,
                        ),
                        ("GGWEAP_B.SHP", phase("GAWEAP", "ActiveAnimTwo") % 5, false),
                    ],
                    Some("GGWEAPBB.SHP"),
                ),
                (
                    "GAREFN",
                    "GGREFN",
                    (4, 3),
                    [
                        ("GGREFNL1.SHP", "ActiveAnim"),
                        ("GGREFNL2.SHP", "ActiveAnimTwo"),
                        ("GGREFNL3.SHP", "ActiveAnimThree"),
                    ]
                    .map(|(file, key)| (file, phase("GAREFN", key) % 3, false))
                    .to_vec(),
                    Some("GGREFNBB.SHP"),
                ),
            ] {
                for production in [None, Some(tick)] {
                    let state = BuildingAnimation {
                        construction: None,
                        cell: None,
                        garrison_owner: None,
                        elapsed: tick,
                        powered_elapsed: None,
                        production,
                        repair: None,
                        unloading: None,
                        wind_up: None,
                        bunker_walls: None,
                        damaged,
                        red_health: damaged,
                        powered: true,
                        shielded: false,
                        turret_facing: 0,
                    };
                    let sprites = bank.get_building(id, remap, state).unwrap();
                    let mut expected = vec![(format!("{image}.SHP"), d, true)];
                    if id == "GAWEAP" {
                        expected.extend([
                            ("GGWEAP_1.SHP".into(), d, false),
                            ("GGWEAP_4.SHP".into(), d, false),
                            ("GGWEAP_3.SHP".into(), d, false),
                            ("GGWEAP_2.SHP".into(), d, false),
                        ]);
                    }
                    expected.extend(
                        overlays
                            .iter()
                            .map(|&(file, frame, shadow)| (file.to_string(), frame, shadow)),
                    );
                    if id == "GACNST" && production.is_some() {
                        expected.push((
                            "GGCNST_B.SHP".into(),
                            d * 20 + phase("GACNST", "ProductionAnim") % 20,
                            !damaged,
                        ));
                    }
                    assert_eq!(sprites.layers.len(), expected.len(), "{id}");
                    for (sprite, (file, frame, shadow)) in sprites.layers.iter().zip(expected) {
                        check(sprite, &file, frame, shadow, foundation);
                    }
                    assert_eq!(sprites.bib.is_some(), bib.is_some());
                    if let Some((sprite, file)) = sprites.bib.zip(bib) {
                        check(sprite, file, d, true, foundation);
                    }
                    if let Some(out) = &out {
                        if production.is_some() {
                            // All probed layers share their parent's canvas and anchor.
                            let base = sprites.layers[0];
                            for before in [false, true] {
                                if before && id != "GAWEAP" {
                                    continue;
                                }
                                let layers: Vec<_> = sprites
                                    .bib
                                    .into_iter()
                                    .chain(sprites.layers.iter().copied().enumerate().filter_map(
                                        |(i, sprite)| {
                                            // Omit only the newly added shells to reproduce
                                            // the previous renderer at the same health/tick.
                                            (!before || !(1..=4).contains(&i)).then_some(sprite)
                                        },
                                    ))
                                    .collect();
                                let mut rgba = vec![0u8; base.rgba.len()];
                                for alpha in [SHADOW_ALPHA, 255] {
                                    for sprite in &layers {
                                        assert_eq!(
                                            (sprite.w, sprite.h, sprite.ax, sprite.ay),
                                            (base.w, base.h, base.ax, base.ay)
                                        );
                                        for (dst, src) in rgba
                                            .as_chunks_mut::<4>()
                                            .0
                                            .iter_mut()
                                            .zip(sprite.rgba.as_chunks::<4>().0)
                                        {
                                            if src[3] == alpha {
                                                dst.copy_from_slice(src);
                                            }
                                        }
                                    }
                                }
                                std::fs::write(
                                    format!(
                                        "{out}/{id}-{}-{tick:02}{}.png",
                                        if damaged { "damaged" } else { "normal" },
                                        if before { "-before" } else { "" }
                                    ),
                                    yr_render::png::encode_rgba(base.w, base.h, &rgba),
                                )
                                .unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    // Check every yard through the return to idle. The damaged clips
    // on the latter two yards have different lengths and start frames.
    let ini = IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    let rules = yr_rules::Rules::load(&ini, &art);
    for (id, file, intact, damaged_start, damaged_len) in [
        ("GACNST", "GGCNST_B.SHP", 20, 20, 20),
        ("NACNST", "NGCNST_B.SHP", 21, 22, 20),
        ("YACNST", "YGCNST_B.SHP", 18, 19, 17),
    ] {
        let clip = yr_render::sprites::PlacementClip::load(&fs, &rules, &art, id).unwrap();
        for (damaged, start, count) in [(false, 0, intact), (true, damaged_start, damaged_len)] {
            for age in 0..=count * 4 {
                let playing = clip.playing(age, damaged);
                assert_eq!(playing, age < count * 4, "{id} age {age} damaged {damaged}");
                let state = BuildingAnimation {
                    elapsed: age + 7,
                    production: playing.then_some(age),
                    damaged,
                    powered: true,
                    ..Default::default()
                };
                let sprites = bank.get_building(id, remap, state).unwrap();
                if playing {
                    assert_eq!(sprites.layers.len(), 3);
                    check(
                        sprites.layers[2],
                        file,
                        start + (age / 4) as usize,
                        !damaged || id != "GACNST",
                        (4, 4),
                    );
                } else {
                    assert_eq!(sprites.layers.len(), if id == "GACNST" { 2 } else { 3 });
                }
            }
            assert!(!clip.playing(u64::MAX, damaged));
        }
    }
    // The active outpost flag precedes its idle arm. Both flag sheets
    // use the entire file for colour, including frames 8 through 15.
    for (id, file, key, index, foundation) in [
        ("CAOUTP", "CTOUTP_F.SHP", "ActiveAnim", 1, (4, 3)),
        ("CAOILD", "CTOILD_F.SHP", "ActiveAnimTwo", 2, (2, 2)),
    ] {
        for step in 0..=16 {
            let state = BuildingAnimation {
                elapsed: step * delay(id, key, false),
                powered: true,
                ..Default::default()
            };
            let sprites = bank.get_building(id, remap, state).unwrap();
            check(
                sprites.layers[index],
                file,
                (step % 16) as usize,
                false,
                foundation,
            );
        }
    }
    // Each row gives the number of layers before the idle attachment,
    // the foundation, and the normal/damaged body ranges from ARTMD.INI.
    let mut idle_samples = 0;
    for (id, file, index, foundation, ranges) in [
        ("GADEPT", "GGDEPT_D", 1, (3, 3), [0..1, 1..2]),
        ("GAYARD", "GGYARD_A", 2, (4, 4), [0..15, 15..30]),
        ("NACNST", "NGCNST_C", 2, (4, 4), [0..1, 1..2]),
        ("NADEPT", "NGDEPT_B", 1, (4, 3), [0..9, 10..19]),
        ("NAYARD", "NGYARD_A", 3, (4, 4), [0..15, 15..30]),
        ("CAOUTP", "CTOUTP_D", 2, (4, 3), [0..1, 1..2]),
        ("YACNST", "YGCNST_C", 2, (4, 4), [0..1, 1..2]),
        ("YAPOWR", "YGPOWR_C", 3, (2, 2), [0..5, 6..10]),
        ("YAYARD", "YGYARD_A", 2, (4, 4), [0..16, 17..32]),
        ("YADEPT", "GGDEPT_D", 1, (3, 3), [0..1, 1..2]),
        ("NAINDP", "NGINDP_A", 1, (3, 3), [0..12, 13..26]),
        ("YAGRND", "YGGRND_A", 2, (3, 3), [0..11, 0..11]),
        ("YAGRND", "YGGRND_C", 3, (3, 3), [0..1, 1..2]),
        ("YAREFN", "YGREFN_A", 1, (2, 2), [0..2, 0..2]),
    ] {
        let section = if id == "YADEPT" { "GADEPT" } else { id };
        let key = if file == "YGGRND_C" {
            "IdleAnimTwo"
        } else {
            "IdleAnim"
        };
        for (damage, frames) in ranges.into_iter().enumerate() {
            let damaged = damage == 1;
            let hold = delay(section, key, damaged);
            let first = frames.start;
            for (step, frame) in frames.chain([first]).enumerate() {
                let state = BuildingAnimation {
                    elapsed: step as u64 * hold,
                    powered: true,
                    damaged,
                    ..Default::default()
                };
                let sprites = bank.get_building(id, remap, state).unwrap();
                let layer = sprites
                    .layers
                    .get(index)
                    .unwrap_or_else(|| panic!("{id} missing {key} at {state:?}"));
                check(
                    layer,
                    &format!("{file}.SHP"),
                    frame,
                    file != "YGGRND_A",
                    foundation,
                );
                idle_samples += 1;
            }
        }
    }
    println!("{idle_samples} idle frame checks across 13 retail building entries, including damage and wrap.");
    // Static shell selection is independent of elapsed time, power and
    // queue progress. Soviet damaged sections redirect Image explicitly;
    // Allied and Yuri shells select the damaged half without a redirect.
    for (id, prefix, order) in [
        ("GAWEAP", "GGWEAP", [1, 4, 3, 2]),
        ("NAWEAP", "NGWEAP", [1, 3, 4, 2]),
        ("YAWEAP", "YGWEAP", [1, 4, 3, 2]),
    ] {
        for damaged in [false, true] {
            for elapsed in [0, 17, u64::MAX] {
                let state = BuildingAnimation {
                    elapsed,
                    production: Some(elapsed),
                    damaged,
                    powered: false,
                    ..Default::default()
                };
                let opened = [order[1], order[2], 1, 2];
                for (open, parts) in [(false, order), (true, opened), (false, order)] {
                    let sprites = bank.get_building_with_ramp(id, remap, state, open).unwrap();
                    assert_eq!(sprites.roof_start, Some(4));
                    for (&part, sprite) in parts.iter().zip(&sprites.layers[1..5]) {
                        let file = format!("{prefix}_{part}.SHP");
                        let shp = ShpFile::parse(fs.read(&file).unwrap()).unwrap();
                        assert_eq!(shp.frames.len(), 4, "{file} has two health states");
                        check(sprite, &file, usize::from(damaged), false, (5, 3));
                    }
                }
            }
        }
    }
    // SpecialAnim is a one-shot tied to unloading, with normal art as
    // the damaged fallback. Inspect every selected body pixel directly.
    for damaged in [false, true] {
        let delay = delay("GAREFN", "SpecialAnim", damaged);
        for elapsed in 0..=19 * delay {
            let phase = (elapsed / delay) as usize;
            let sprites = bank
                .get_building(
                    "GAREFN",
                    remap,
                    BuildingAnimation {
                        unloading: Some(elapsed),
                        damaged,
                        powered: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(sprites.layers.len(), 4 + usize::from(phase < 19));
            if phase < 19 {
                check(sprites.layers[4], "GGREFNOR.SHP", phase, false, (4, 3));
            }
        }
    }
    // Prism Tower and Tesla Coil SpecialAnim wind-up replaces ActiveAnim for
    // its 10 frames (30 ticks at Rate=300), in both normal and damaged states.
    for (id, special_file, active_file) in [
        ("ATESLA", "GGPRIS_A.SHP", "GGPRIS_B.SHP"),
        ("TESLA", "NGTSLA_B.SHP", "NGTSLA_A.SHP"),
    ] {
        let clip = yr_render::sprites::WindUpClip::load(&fs, &rules, &art, id).unwrap();
        for damaged in [false, true] {
            let start = if damaged { 10 } else { 0 };
            for elapsed in 0..30u64 {
                assert!(
                    clip.playing(elapsed, damaged),
                    "{id} damaged={damaged} tick {elapsed}"
                );
                let sprites = bank
                    .get_building(
                        id,
                        remap,
                        BuildingAnimation {
                            wind_up: Some(elapsed),
                            damaged,
                            powered: true,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                assert_eq!(sprites.layers.len(), 2, "{id} replaces ActiveAnim");
                let frame = start + (elapsed / 3) as usize;
                check(sprites.layers[1], special_file, frame, true, (1, 1));
            }
            assert!(!clip.playing(30, damaged), "{id} ends at tick 30");
            let after = bank
                .get_building(
                    id,
                    remap,
                    BuildingAnimation {
                        wind_up: Some(30),
                        damaged,
                        powered: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(after.layers.len(), 2);
            let active_frame = if damaged {
                if id == "ATESLA" {
                    9
                } else {
                    10
                }
            } else {
                0
            };
            check(after.layers[1], active_file, active_frame, true, (1, 1));
        }
    }
    assert!(bank
        .get_building("E1", remap, BuildingAnimation::default())
        .is_none());
    assert!(bank
        .get_building("MISSING", remap, BuildingAnimation::default())
        .is_none());
}

#[test]
fn garrison_uses_the_occupied_body_team_pixels_and_matching_shadow() {
    use yr_formats::ShpFile;
    use yr_render::sprites::{BuildingAnimation, SpriteBank, SHADOW_ALPHA};
    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Urban);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    let team = [42, 160, 238];
    for (id, file, damaged_occupied) in [
        ("CATEXS07", "CUTEXS07.SHP", 2),
        ("CAMIAM01", "CUMIAM01.SHP", 2),
        ("CAFARM01", "CUFARM01.SHP", 2),
        ("NABNKR", "NGBNKR.SHP", 3),
    ] {
        let sheet = ShpFile::parse(fs.read(file).unwrap()).unwrap();
        let bunker = id == "NABNKR";
        for (occupied, damaged, red_health, index) in [
            (false, false, false, 0),
            (false, true, false, usize::from(bunker)),
            (true, false, false, 2),
            (true, true, false, damaged_occupied),
            (false, true, true, 1),
            (false, false, false, 0),
        ] {
            let state = BuildingAnimation {
                damaged,
                red_health,
                garrison_owner: if occupied { Some(0) } else { None },
                ..Default::default()
            };
            let data = sheet.decode_frame_canvas(index).unwrap();
            let mask = sheet
                .decode_frame_canvas(index + sheet.frames.len() / 2)
                .unwrap();
            let sprite = bank.get_building(id, team, state).unwrap().layers[0];
            assert_eq!(sprite.rgba.len(), data.len() * 4);
            for ((pixel, &source), shadow) in
                sprite.rgba.as_chunks::<4>().0.iter().zip(&data).zip(mask)
            {
                let alpha = if source != 0 {
                    255
                } else if shadow != 0 {
                    SHADOW_ALPHA
                } else {
                    0
                };
                assert_eq!(pixel[3], alpha, "{id} frame {index}");
            }
            if occupied && !damaged {
                let first = sprite.rgba.clone();
                let other = bank.get_building(id, [230, 68, 12], state).unwrap().layers[0];
                let mut changed = 0;
                for ((a, b), entry) in first
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(other.rgba.as_chunks::<4>().0)
                    .zip(data)
                {
                    if a != b {
                        assert!((16..=31).contains(&entry));
                        changed += 1;
                    }
                }
                assert!(changed > 0, "{id} has no visible team markings");
                println!("{id} occupied frame {index} changed {changed} team pixels.");
            }
        }
    }
}

#[test]
fn retail_office_rubble_uses_the_fourth_body_and_its_own_shadow() {
    use yr_render::sprites::{SpriteBank, SHADOW_ALPHA};
    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Urban);
    let sheet = yr_formats::ShpFile::parse(fs.read("CUTEXS07.SHP").unwrap()).unwrap();
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    let rubble = bank.map_rubble("CATEXS07", (70, 37)).unwrap();
    let body = sheet.decode_frame_canvas(3).unwrap();
    let shadow = sheet.decode_frame_canvas(7).unwrap();
    assert_eq!(rubble.rgba.len(), body.len() * 4);
    let mut pixels = 0;
    let mut shadows = 0;
    for ((p, &colour), mask) in rubble.rgba.as_chunks::<4>().0.iter().zip(&body).zip(shadow) {
        let alpha = if colour != 0 {
            pixels += 1;
            255
        } else if mask != 0 {
            shadows += 1;
            SHADOW_ALPHA
        } else {
            0
        };
        assert_eq!(p[3], alpha);
    }
    assert!(pixels > 0 && shadows > 0);
    println!("Office rubble has {pixels} body pixels and {shadows} exposed shadow pixels");
}

#[test]
fn snow_garrison_never_uses_civilian_rubble_as_a_damaged_exterior() {
    use yr_render::sprites::{BuildingAnimation, SpriteBank};
    let Some(dir) = install_dir() else { return };
    let map = MapFile::parse(
        "[Map]\nTheater=SNOW\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
         [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    )
    .unwrap();
    let mut bank =
        SpriteBank::from_parsed_map_with_cancel(AssetFs::open(&dir).unwrap(), &map, &|| false)
            .unwrap();
    // In snow CARUS02G has four bodies without LeaveRubble and CASTL01
    // declares LeaveRubble but has only three bodies.
    for id in ["CARUS02G", "CASTL01"] {
        let mut body = |damaged, garrison_owner| {
            bank.get_building(
                id,
                [42, 160, 238],
                BuildingAnimation {
                    damaged,
                    garrison_owner,
                    ..Default::default()
                },
            )
            .unwrap()
            .layers[0]
                .rgba
                .clone()
        };
        let occupied = body(false, Some(0));
        assert!(
            occupied != body(false, None),
            "{id} lacks an occupied exterior"
        );
        assert!(occupied == body(true, Some(0)), "{id} switched to rubble");
    }
}

#[test]
fn building_light_matches_four_sites_on_the_alamo() {
    use yr_formats::ShpFile;
    use yr_render::sprites::{BuildingAnimation, SpriteBank};
    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    fs.set_theater(Theater::Urban);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    // Compare the same palette entries seen on two nearby offices. The
    // second office receives light from two posts. Revisit the first last.
    let mut check = |id: &str, file: &str, cell, index, rgb: [u8; 3]| {
        let source = ShpFile::parse(fs.read(file).unwrap())
            .unwrap()
            .decode_frame_canvas(0)
            .unwrap();
        let state = BuildingAnimation {
            cell: Some(cell),
            powered: true,
            ..Default::default()
        };
        let sprite = bank.get_building(id, [32, 96, 200], state).unwrap().layers[0];
        let mut count = 0;
        for (&i, dst) in source.iter().zip(sprite.rgba.as_chunks::<4>().0) {
            if i == index {
                assert_eq!(&dst[..3], &rgb, "{id} at {cell:?}, palette entry {i}");
                count += 1;
            }
        }
        assert!(count > 0);
        println!("{id} at {cell:?}: {count} pixels at index {index} matched {rgb:?}");
    };
    check("CATEXS07", "CUTEXS07.SHP", (70, 37), 72, [115, 117, 90]);
    check("CATEXS06", "CUTEXS06.SHP", (70, 42), 72, [140, 138, 107]);
    check("CAOILD", "CUOILD.SHP", (71, 31), 64, [206, 206, 181]);
    check("GACNST", "GGCNST.SHP", (65, 20), 56, [66, 65, 66]);
    check("CATEXS07", "CUTEXS07.SHP", (70, 37), 121, [74, 65, 49]);
}

#[test]
fn retail_team_colours_match_the_occupied_office_and_yard() {
    use yr_formats::ShpFile;
    use yr_render::sprites::{BuildingAnimation, SpriteBank};
    let Some(dir) = install_dir() else { return };
    let mut fs = AssetFs::open(&dir).unwrap();
    let rules = fs.read_ini("RULESMD.INI").unwrap();
    fs.set_theater(Theater::Urban);
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    let output = std::env::var_os("OPENYR_TEAM_PRIVATE").map(std::path::PathBuf::from);
    if let Some(path) = &output {
        std::fs::create_dir_all(path).unwrap();
    }
    for (id, file, cell, frame) in [
        ("CATEXS07", "CUTEXS07.SHP", (70, 37), 2),
        ("GACNST", "GGCNST.SHP", (65, 20), 0),
    ] {
        let body = ShpFile::parse(fs.read(file).unwrap())
            .unwrap()
            .decode_frame_canvas(frame)
            .unwrap();
        let animation = BuildingAnimation {
            cell: Some(cell),
            powered: true,
            garrison_owner: (frame == 2).then_some(0),
            ..Default::default()
        };
        // Observed highlights and midtones at levels 27 and 33. Revisit
        // Blue after the other colours to exercise cached layers.
        let blue = (
            "DarkBlue",
            [[74, 134, 214], [33, 89, 156]],
            [[90, 162, 255], [49, 105, 197]],
        );
        for (team, office, yard) in [
            blue,
            (
                "Gold",
                [[255, 255, 74], [189, 194, 25]],
                [[255, 255, 90], [239, 235, 33]],
            ),
            (
                "DarkRed",
                [[255, 77, 74], [197, 36, 33]],
                [[255, 97, 99], [239, 45, 41]],
            ),
            (
                "DarkSky",
                [[90, 223, 239], [49, 162, 173]],
                [[115, 255, 255], [58, 198, 214]],
            ),
            blue,
        ] {
            let base = yr_render::named_color(&rules, team);
            let sprite = bank.get_building(id, base, animation).unwrap().layers[0];
            if team == "DarkSky" && frame == 0 {
                let at = body.iter().position(|&i| i == 19).unwrap() * 4;
                assert_eq!(sprite.rgba[at..at + 4], [82, 231, 247, 255]);
            }
            let [bright, mid] = if frame == 2 { office } else { yard };
            assert_eq!(body.len() * 4, sprite.rgba.len());
            for (index, rgb) in [(16, bright), (21, mid), (31, [0; 3])] {
                let mut n = 0;
                for (pixel, &src) in sprite.rgba.as_chunks::<4>().0.iter().zip(&body) {
                    if src == index {
                        assert_eq!(&pixel[..3], &rgb, "{id} {team} index {index}");
                        assert_eq!(pixel[3], 255);
                        n += 1;
                    }
                }
                assert!(n > 0, "{id} index {index}");
            }
            if let Some(path) = &output {
                std::fs::write(path.join(format!("{id}-{team}.rgba")), &sprite.rgba).unwrap();
            }
        }
    }
}

#[test]
fn retail_vehicle_light_changes_with_the_cell_and_restores_on_return() {
    use yr_render::sprites::SpriteBank;
    let Some(dir) = install_dir() else { return };
    let assets = AssetFs::open(&dir).unwrap();
    let rules = assets.read_ini("RULESMD.INI").unwrap();
    let gold = yr_render::named_color(&rules, "Gold");
    for (map, brighter, darker, same, expected) in [
        ("XMP29U2.MAP", (69, 20), (61, 24), (61, 20), 8),
        ("XHAILMARY.MAP", (93, 61), (93, 59), (85, 57), 3),
    ] {
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), map).unwrap();
        let mut draw = |cell| {
            let sprite = bank
                .get_animated_in_cell("MTNK", 0, gold, Default::default(), 0, Some(cell))
                .unwrap();
            (
                sprite.w,
                sprite.h,
                sprite.ax,
                sprite.ay,
                sprite.rgba.clone(),
            )
        };
        let a = draw(brighter);
        let b = draw(darker);
        assert_eq!(draw(same), a);
        assert_eq!(draw(brighter), a);
        assert_eq!((a.0, a.1, a.2, a.3), (b.0, b.1, b.2, b.3));
        let mut delta = 0i64;
        let mut samples = 0i64;
        for (p, q) in a.4.as_chunks::<4>().0.iter().zip(b.4.as_chunks::<4>().0) {
            assert_eq!(p[3], q[3]);
            if p[3] != 255 {
                assert_eq!(p, q);
                continue;
            }
            for c in 0..3 {
                assert!(p[c] >= q[c]);
                delta += i64::from(p[c] - q[c]);
                samples += 1;
            }
        }
        // Mean channel changes measured across the same parked pose.
        assert!(samples > 0);
        assert!(
            (delta - expected * samples).abs() <= samples,
            "{map} channel delta {delta}/{samples}"
        );
    }
}

#[test]
fn retail_wall_sprites_decode_all_damage_levels_and_gafwll_uses_generic_fallback() {
    use yr_render::sprites::{SpriteBank, SHADOW_ALPHA};
    let Some(dir) = install_dir() else { return };
    let root = dir.to_str().unwrap();
    // XMP29U2 is Urban (GAFWLL must fall back to GGFWLL.SHP in GENERMD.MIX);
    // EB1 is Temperate (GAWALL -> GTWALL.SHP, NAWALL -> NTWALL.SHP, GAFWLL -> GGFWLL.SHP).
    for map in ["EB1.MMX", "XMP29U2.MAP"] {
        let mut bank = SpriteBank::open(root, map).unwrap();
        for id in ["GAWALL", "NAWALL", "GAFWLL"] {
            for frame in [0usize, 15, 16, 31, 32, 47] {
                let sprite = bank
                    .wall_sprite(id, frame, (20, 20))
                    .unwrap_or_else(|| panic!("{map}: missing {id} frame {frame}"));
                let body = sprite
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] == 255)
                    .count();
                let shadow = sprite
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] == SHADOW_ALPHA)
                    .count();
                assert!(body > 0, "{map} {id} frame {frame} had no body pixels");
                assert!(shadow > 0, "{map} {id} frame {frame} had no shadow pixels");
            }
        }
    }
}
