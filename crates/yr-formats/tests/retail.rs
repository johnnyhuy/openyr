//! Retail corpus tests: parse the real Yuri's Revenge archives from the local
//! testbed and check invariants that only hold if the parse is correct.
//!
//! Set `OPENYR_GAMEDIR` to the user-supplied corpus. With the variable unset,
//! the standard home installation is optional.

use std::fs;
use std::path::PathBuf;
use yr_formats::names::known_name;
use yr_formats::{
    mix_id, CsfFile, HvaFile, IniFile, MapFile, MixArchive, Palette, PcxImage, PcxPixels, ShpFile,
    TmpFile, VxlFile,
};

/// Retail install from the configured directory, or the local home copy.
/// An explicit path must never turn a missing install into a pass.
fn retail_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let dir =
        PathBuf::from(std::env::var("HOME").ok()?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}

fn read(name: &str) -> Option<Vec<u8>> {
    let path = retail_directory()?.join(name);
    Some(
        fs::read(&path)
            .unwrap_or_else(|err| panic!("required retail archive {}: {err}", path.display())),
    )
}

/// Read `top` then descend through nested archives by filename or `0x` ID.
fn nested(top: &str, path: &[&str]) -> Option<Vec<u8>> {
    let mut cur = read(top)?;
    for name in path {
        let mix = MixArchive::parse(&cur).expect("nested archive parses");
        let entry = match name.strip_prefix("0x") {
            Some(hex) => mix.get_by_id(u32::from_str_radix(hex, 16).unwrap()),
            None => mix.get(name),
        };
        cur = entry.unwrap_or_else(|| panic!("{name} present")).to_vec();
    }
    Some(cur)
}

#[test]
fn theme_mix_is_classic_with_wav_themes() {
    let Some(data) = read("theme.mix") else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mix = MixArchive::parse(&data).expect("theme.mix parses as classic MIX");
    assert_eq!(mix.entries().len(), 16);
    assert!(!mix.is_encrypted());
    assert!(!mix.has_checksum());
    for e in mix.entries() {
        let head = &mix.get_by_id(e.id).unwrap()[..4];
        assert_eq!(head, b"RIFF", "theme entry 0x{:08x} is WAV", e.id);
    }
}

#[test]
fn langmd_mix_csf_known_answer() {
    let Some(data) = read("langmd.mix") else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mix = MixArchive::parse(&data).expect("langmd.mix parses");
    assert_eq!(mix.entries().len(), 10);
    assert!(mix.has_checksum());
    assert!(!mix.is_encrypted());

    // The known-answer hash test: RA2MD.CSF is in this archive under the CRC id.
    let csf_raw = mix.get("ra2md.csf").expect("RA2MD.CSF present");
    assert_eq!(
        mix.get_by_id(mix_id("RA2MD.CSF")).map(|d| d.len()),
        Some(csf_raw.len())
    );

    let csf = CsfFile::parse(csf_raw).expect("CSF parses");
    assert_eq!(csf.version, 3);
    assert_eq!(csf.entries.len(), 5211);
    // Sanity: real labels resolve to real strings.
    assert!(csf.entries.iter().all(|e| !e.label.is_empty()));
    assert!(csf
        .entries
        .iter()
        .any(|e| e.value.as_deref().map(|v| !v.is_empty()).unwrap_or(false)));
    // WRTS records carry the EVA sound stem (e.g. VOX:ceva001 -> ceva001e).
    let vox = csf
        .entries
        .iter()
        .find(|e| e.label.starts_with("VOX:"))
        .expect("VOX labels present");
    assert_eq!(vox.sound.as_deref(), Some("ceva001e"));
    assert!(vox.value.as_deref().unwrap().starts_with("Warning:"));
}

#[test]
fn langmd_checksum_trailer_matches_body() {
    let Some(data) = read("langmd.mix") else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mix = MixArchive::parse(&data).unwrap();
    let trailer = mix.checksum_trailer().unwrap();
    assert_eq!(trailer.len(), 20);
    // Discovered semantics (see docs/formats/mix.md): SHA-1 of the body only.
    assert_eq!(trailer, mix.body_sha1().as_slice());
}

#[test]
fn encrypted_archives_parse() {
    for name in [
        "ra2.mix",
        "ra2md.mix",
        "language.mix",
        "expandmd01.mix",
        "maps01.mix",
        "multi.mix",
        "wdt.mix",
    ] {
        let Some(data) = read(name) else {
            eprintln!("skip: retail corpus not present");
            return;
        };
        let mix = MixArchive::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(mix.is_encrypted(), "{name} should be encrypted");
        assert!(
            mix.entries().iter().all(|e| e.size > 0),
            "{name} entries have sizes"
        );
        eprintln!(
            "{name}: {} files, {} encrypted",
            mix.entries().len(),
            mix.is_encrypted()
        );
    }
}

#[test]
fn rulesmd_ini_is_reachable() {
    let mut found = None;
    for name in ["expandmd01.mix", "ra2md.mix"] {
        let Some(data) = read(name) else {
            eprintln!("skip: retail corpus not present");
            return;
        };
        let mix = MixArchive::parse(&data).unwrap();
        if let Some(ini_raw) = mix.get("rulesmd.ini") {
            found = Some((name, ini_raw.to_vec()));
            break;
        }
    }
    let (where_, raw) = found.expect("RULESMD.INI found in the YR install");
    let text = String::from_utf8_lossy(&raw);
    let ini = IniFile::parse(&text);
    assert!(
        ini.section("General").is_some(),
        "rulesmd.ini in {where_} has [General]"
    );
    eprintln!(
        "rulesmd.ini in {where_}: {} sections, {} bytes",
        ini.sections.len(),
        raw.len()
    );
}

#[test]
fn cameo_shp_is_60x48() {
    let Some(data) = nested("language.mix", &["CAMEO.MIX", "HTNKICON.SHP"]) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let shp = ShpFile::parse(&data).expect("cameo parses");
    assert_eq!((shp.width, shp.height, shp.frames.len()), (60, 48, 1));
    let px = shp.decode_frame(0).unwrap();
    assert_eq!(px.len(), 60 * 48);
    assert!(
        px.iter().filter(|&&p| p != 0).count() > 60 * 48 / 2,
        "cameo is mostly opaque"
    );
}

#[test]
fn yuri_side_archive_is_fully_named_and_decodes() {
    let Some(data) = nested("ra2md.mix", &["SIDEC02MD.MIX"]) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mix = MixArchive::parse(&data).expect("SIDEC02MD parses");
    assert_eq!(mix.entries().len(), 7);
    for e in mix.entries() {
        assert!(known_name(e.id).is_some(), "entry {:#x} is named", e.id);
    }
    for (name, w, h, frames) in [
        ("RADARY.SHP", 168, 110, 33),
        ("BKGDSMY.SHP", 472, 448, 1),
        ("BKGDMDY.SHP", 632, 568, 1),
        ("BKGDLGY.SHP", 856, 736, 1),
    ] {
        let shp = ShpFile::parse(mix.get(name).expect(name)).expect("SHP parses");
        assert_eq!(
            (shp.width, shp.height, shp.frames.len()),
            (w, h, frames),
            "{name}"
        );
        for i in 0..frames {
            let canvas = shp.decode_frame_canvas(i).unwrap();
            assert_eq!(canvas.len(), usize::from(w) * usize::from(h));
            assert!(
                canvas.iter().any(|&p| p != 0),
                "{name} frame {i} has pixels"
            );
        }
    }
    for name in ["UIBKGDY.PAL", "RADARYURI.PAL"] {
        let pal = Palette::parse(mix.get(name).expect(name)).expect("palette parses");
        assert!(pal.rgba(1) != pal.rgba(2), "{name} has distinct colours");
    }
    let key = IniFile::parse(std::str::from_utf8(mix.get("KEY.INI").unwrap()).unwrap());
    assert!(key.section("PublicKey").is_some());
}

#[test]
fn building_shp_decodes_every_frame() {
    let Some(data) = nested("ra2.mix", &["SNOW.MIX", "GACNST.SHP"]) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let shp = ShpFile::parse(&data).expect("GACNST parses");
    assert_eq!((shp.width, shp.height), (284, 226));
    for i in 0..shp.frames.len() {
        let canvas = shp.decode_frame_canvas(i).unwrap();
        assert_eq!(canvas.len(), 284 * 226);
        assert!(canvas.iter().any(|&p| p != 0), "frame {i} has pixels");
    }
}

#[test]
fn vehicle_vxl_and_hva_pair_up() {
    let (Some(vxl), Some(hva)) = (
        nested("ra2.mix", &["LOCAL.MIX", "HTNK.VXL"]),
        nested("ra2.mix", &["LOCAL.MIX", "HTNK.HVA"]),
    ) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let vxl = VxlFile::parse(&vxl).expect("HTNK.VXL parses");
    let hva = HvaFile::parse(&hva).expect("HTNK.HVA parses");
    assert_eq!(vxl.remap, (16, 31), "player colour remap range");
    let names: Vec<_> = vxl.limbs.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, hva.limbs);
    let body = &vxl.limbs[0];
    assert_eq!(body.size, [46, 34, 12]);
    assert_eq!(body.voxels.len(), 4816);
    assert!((body.scale - 1.0 / 12.0).abs() < 1e-6);
    for v in &body.voxels {
        assert!(v.x < body.size[0] && v.y < body.size[1] && v.z < body.size[2]);
    }
    // Westwood's asset path leaks into the HVA name field.
    assert!(hva.name.starts_with("N:\\RA2\\ASSETS"));
}

#[test]
fn terrain_tmp_known_answers() {
    let (Some(clear), Some(road)) = (
        nested("ra2.mix", &["ISOTEMP.MIX", "CLEAR01.TEM"]),
        nested("ra2.mix", &["ISOURB.MIX", "PROAD15.URB"]),
    ) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let clear = TmpFile::parse(&clear).expect("CLEAR01.TEM parses");
    assert_eq!((clear.cells_x, clear.cells_y), (1, 1));
    assert_eq!((clear.tile_width, clear.tile_height), (60, 30));
    let tile = clear.tiles[0].as_ref().unwrap();
    assert_eq!((tile.height, tile.ramp_type), (0, 0));
    assert_eq!(tile.pixels.len(), 900);
    assert!(tile.depth.is_some() && tile.extra.is_none());

    let road = TmpFile::parse(&road).expect("PROAD15.URB parses");
    assert_eq!((road.cells_x, road.cells_y), (3, 4));
    assert_eq!(road.tiles.iter().flatten().count(), 12);
}

#[test]
fn pcx_both_flavours_decode() {
    let (Some(menu), Some(emblem)) = (
        nested("ra2.mix", &["LOCAL.MIX", "0x58da0eb1"]),
        nested("ra2.mix", &["NEUTRAL.MIX", "0xf1f8cf8a"]),
    ) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let menu = PcxImage::parse(&menu).expect("8-bit PCX parses");
    assert_eq!((menu.width, menu.height), (640, 400));
    assert!(matches!(menu.pixels, PcxPixels::Indexed { .. }));
    let emblem = PcxImage::parse(&emblem).expect("24-bit PCX parses");
    assert_eq!((emblem.width, emblem.height), (472, 448));
    let PcxPixels::Rgb(rgb) = &emblem.pixels else {
        panic!("expected 24-bit");
    };
    // The Soviet emblem is dominated by red: R exceeds B on average.
    let (r, b) = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .fold((0u64, 0u64), |(r, b), p| {
            (r + u64::from(p[0]), b + u64::from(p[2]))
        });
    assert!(r > b * 2, "plane order is R, G, B");
}

#[test]
fn classic_header_archives_use_crc_ids() {
    // AUDIOMD.MIX has a classic (no flags) header but CRC32 entry IDs.
    let Some(audio) = nested("langmd.mix", &["AUDIOMD.MIX"]) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mix = MixArchive::parse(&audio).unwrap();
    assert_eq!(mix.version(), yr_formats::MixVersion::Classic);
    let wav = mix
        .get("CEVA060.WAV")
        .expect("EVA line resolves by CRC name");
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(mix.resolve("CEVA060.WAV"), Some(mix_id("CEVA060.WAV")));
}

#[test]
fn audio_containers_decode() {
    let (Some(aud), Some(idx), Some(bag), Some(wav)) = (
        nested("ra2.mix", &["SIDENC01.MIX", "EFFICIEN.AUD"]),
        nested("language.mix", &["AUDIO.MIX", "AUDIO.IDX"]),
        nested("language.mix", &["AUDIO.MIX", "AUDIO.BAG"]),
        nested("langmd.mix", &["AUDIOMD.MIX", "CEVA060.WAV"]),
    ) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    // AUD whose final chunk overstates its output by one sample.
    let pcm = yr_formats::AudFile::decode(&aud).expect("EFFICIEN.AUD decodes");
    assert_eq!((pcm.sample_rate, pcm.channels), (22050, 1));
    assert_eq!(pcm.samples.len(), 11966 / 2 - 1);

    let index = yr_formats::audio::parse_bag_index(&idx).expect("AUDIO.IDX parses");
    assert_eq!(index.len(), 1153);
    let last = index.iter().map(|e| e.offset + e.size).max().unwrap();
    assert_eq!(last as usize, bag.len(), "entries tile the bag");
    let atta = index.iter().find(|e| e.name == "ichratta").unwrap();
    assert_eq!((atta.flags, atta.chunk_size), (12, 512));
    let pcm = atta.decode(&bag).expect("bag entry decodes");
    assert_eq!(
        pcm.samples.len(),
        71148 / 512 * 1017 + (71148 % 512 - 4) * 2 + 1
    );

    let pcm = yr_formats::audio::decode_wav(&wav).expect("EVA WAV decodes");
    assert_eq!(pcm.samples.len(), 26383, "fact chunk frame count");
}

#[test]
fn all_retail_maps_parse_and_align() {
    // Every map in the retail multiplayer/map archives must parse, and the
    // three coordinate systems (iso tiles, [Terrain] keys, overlay grid,
    // placed objects) must agree on the (x, y) convention. See
    // docs/formats/map.md for the probe evidence behind these invariants.
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let mut maps = 0usize;
    for top in [
        "multimd.mix",
        "mapsmd03.mix",
        "expandmd01.mix",
        "maps01.mix",
        "maps02.mix",
    ] {
        let path = dir.join(top);
        let data = fs::read(&path)
            .unwrap_or_else(|err| panic!("required retail archive {}: {err}", path.display()));
        let mix = MixArchive::parse(&data).expect("archive parses");
        for e in mix.entries() {
            let text = String::from_utf8_lossy(mix.get_by_id(e.id).unwrap());
            if !text.contains("[IsoMapPack5]") {
                continue;
            }
            let m =
                MapFile::parse(&text).unwrap_or_else(|err| panic!("{top}/0x{:08x}: {err}", e.id));
            if let Some(preview) = m
                .preview()
                .unwrap_or_else(|error| panic!("{top}/0x{:08x} preview: {error}", e.id))
            {
                assert_eq!(
                    preview.rgb.len(),
                    preview.width as usize * preview.height as usize * 3
                );
            }
            maps += 1;
            let cells: std::collections::HashSet<(u16, u16)> =
                m.tiles.iter().map(|t| (t.x, t.y)).collect();
            assert_eq!(cells.len(), m.tiles.len(), "{top}: duplicate iso cells");
            for (x, y, _) in &m.terrain {
                assert!(
                    cells.contains(&(*x, *y)),
                    "{top}: terrain at ({x},{y}) has a tile"
                );
            }
            for s in m
                .structures
                .iter()
                .chain(&m.units)
                .chain(&m.infantry)
                .chain(&m.aircraft)
            {
                assert!(
                    cells.contains(&(s.x, s.y)),
                    "{top}: {} at ({},{}) has a tile",
                    s.kind,
                    s.x,
                    s.y
                );
            }
            for (i, &o) in m.overlay.iter().enumerate() {
                if o != 0xFF {
                    let c = ((i % 512) as u16, (i / 512) as u16);
                    assert!(cells.contains(&c), "{top}: overlay cell {c:?} has a tile");
                }
            }
            assert!(
                m.tiles.iter().all(|t| t.level <= 12),
                "{top}: levels in range"
            );
        }
    }
    assert_eq!(maps, 234, "retail map count");
}

#[test]
fn game_font_matches_every_retail_unicode_glyph() {
    let Some(data) = nested("ra2.mix", &["LOCAL.MIX", "GAME.FNT"]) else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let font = yr_formats::UnicodeFont::parse(&data).expect("retail GAME.FNT");
    assert_eq!(data.len(), 1_584_195);
    assert_eq!(
        (font.stride, font.lines, font.line_height, font.glyph_count),
        (3, 16, 17, 29655)
    );
    assert_eq!(font.ideographic_space_width, 20);
    let mut seen = std::collections::BTreeSet::new();
    for code in 0..=u16::MAX {
        let Some(ch) = char::from_u32(u32::from(code)) else {
            continue;
        };
        let at = 28 + usize::from(code) * 2;
        let index = u16::from_le_bytes(data[at..at + 2].try_into().unwrap());
        if index == 0 {
            assert!(font.glyph(ch).is_none());
            continue;
        }
        let offset = 131100 + (usize::from(index) - 1) * 49;
        let glyph = font.glyph(ch).unwrap();
        assert_eq!(glyph.width, data[offset], "U+{code:04X} width");
        if !seen.insert(index) {
            continue;
        }
        for y in 0..16 {
            for x in 0..u32::from(glyph.width) {
                let byte = data[offset + 1 + y as usize * 3 + x as usize / 8];
                assert_eq!(
                    glyph.pixel(x, y),
                    byte & (128 >> (x % 8)) != 0,
                    "U+{code:04X}, glyph {index}, {x},{y}"
                );
            }
        }
    }
    assert_eq!(seen.len(), 29655, "all physical glyphs checked");
    for (ch, width) in [
        ('0', 5),
        ('1', 4),
        ('i', 2),
        ('W', 11),
        (' ', 4),
        ('界', 15),
    ] {
        assert_eq!(font.glyph(ch).unwrap().width, width, "{ch}");
    }
}
