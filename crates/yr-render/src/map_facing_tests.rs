use super::*;
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn shp(body: usize) -> Vec<u8> {
    let frames = body * 2;
    let mut bytes = Vec::new();
    for v in [0u16, 9, 9, frames as u16] {
        bytes.extend(v.to_le_bytes());
    }
    for i in 0..frames {
        for v in [0u16, 0, 9, 9] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(1u32.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend(((8 + 24 * frames + 81 * i) as u32).to_le_bytes());
    }
    let tips = [
        (4, 1),
        (1, 1),
        (1, 4),
        (1, 7),
        (4, 7),
        (7, 7),
        (7, 4),
        (7, 1),
    ];
    for i in 0..frames {
        let mut canvas = [0u8; 81];
        let d = i % 8;
        if i < body {
            let index = if body == 16 && i < 8 {
                48
            } else {
                40 + d as u8
            };
            canvas[4 * 9 + 4] = index;
            canvas[tips[d].1 * 9 + tips[d].0] = index;
        } else {
            canvas[8 * 9 + d] = 1;
        }
        bytes.extend(canvas);
    }
    assert!(ShpFile::parse(&bytes).is_ok());
    bytes
}
fn vxl() -> Vec<u8> {
    vxl_with_normal(0)
}

fn vxl_with_normal(normal: u8) -> Vec<u8> {
    // Authored asymmetric 16x3x3 body with a differently colored nose.
    let columns = 48usize;
    let mut spans = Vec::new();
    let mut starts = Vec::new();
    let mut ends = Vec::new();
    for i in 0..columns {
        starts.extend((spans.len() as i32).to_le_bytes());
        spans.extend([0, 3]);
        for _ in 0..3 {
            spans.extend([if i % 16 < 12 { 40 } else { 48 }, normal]);
        }
        spans.push(3);
        ends.extend(((spans.len() - 1) as i32).to_le_bytes());
    }
    let mut body = starts;
    body.extend(ends);
    body.extend(spans);
    let mut bytes = b"Voxel Animation\0".to_vec();
    for v in [1u32, 1, 1, body.len() as u32] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend([16, 31]);
    bytes.extend([0; 768]);
    let mut name = [0u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend(name);
    bytes.extend([0; 12]);
    bytes.extend(body);
    for v in [0u32, (columns * 4) as u32, (columns * 8) as u32] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(1f32.to_le_bytes());
    for v in [
        1f32, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -8., -1.5, 0., 8., 1.5, 3.,
    ] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend([16, 3, 3, 4]);
    assert!(yr_formats::VxlFile::parse(&bytes).is_ok());
    bytes
}
fn scratch() -> Fixture {
    for n in 0..128 {
        let path = std::env::temp_dir().join(format!("openyr-facing-{}-{n}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Fixture(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("cannot create {}: {e}", path.display()),
        }
    }
    panic!("no free facing fixture directory");
}

fn fixture() -> Fixture {
    let dir = scratch();
    let path = &dir.0;
    let mut pal = [0u8; 768];
    pal[3..6].copy_from_slice(&[8, 10, 8]);
    for i in 40..=48 {
        pal[i * 3..i * 3 + 3].copy_from_slice(&[
            10 + (i - 40) as u8 * 5,
            40 - (i - 40) as u8 * 3,
            20,
        ]);
    }
    fs::write(path.join("ISOTEM.PAL"), pal).unwrap();
    fs::write(path.join("UNITTEM.PAL"), pal).unwrap();
    fs::write(path.join("RULESMD.INI"),"[VehicleTypes]\n0=VEH\n[InfantryTypes]\n0=E1\n[AircraftTypes]\n0=ORCA\n[VEH]\nStrength=100\n[E1]\nStrength=100\n[ORCA]\nStrength=100\n").unwrap();
    fs::write(
        path.join("ARTMD.INI"),
        "[VEH]\nVoxel=yes\n[E1]\nSequence=READY\n[READY]\nReady=8,1,1\n[ORCA]\n",
    )
    .unwrap();
    fs::write(path.join("E1.SHP"), shp(16)).unwrap();
    fs::write(path.join("ORCA.SHP"), shp(8)).unwrap();
    fs::write(path.join("VEH.VXL"), vxl()).unwrap();
    fs::write(
        path.join("TEMPERATMD.INI"),
        "[TileSet0000]\nFileName=Clear\nTilesInSet=1\n",
    )
    .unwrap();
    let mut tmp = Vec::new();
    for v in [1u32, 1, 60, 30, 20] {
        tmp.extend(v.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 900]);
    fs::write(path.join("CLEAR01.TEM"), tmp).unwrap();
    dir
}
fn map(objects: &str) -> String {
    format!("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=EwAPACAUABQAAAAAAAAAAAAAAAARAAA=\n{objects}")
}

#[test]
fn addon_ini_registers_original_art_in_static_and_live_rendering() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("PACK.MAP"),
        map("[Units]\n0=Neutral,FIXBOT,256,20,20,0\n[FIXBOT]\nImage=MAPMODEL\n"),
    )
    .unwrap();
    let base = render_map(root, "PACK.MAP", 1).unwrap();
    let pack = dir.0.join("addons/fixture");
    fs::create_dir_all(pack.join("assets")).unwrap();
    fs::write(
        pack.join("rulesmd.ini"),
        "[VehicleTypes]\n1=FIXBOT\n[FIXBOT]\nStrength=200\nImage=UNUSED\n",
    )
    .unwrap();
    fs::write(pack.join("artmd.ini"), "[MAPMODEL]\nVoxel=yes\n").unwrap();
    fs::write(pack.join("assets/MAPMODEL.VXL"), vxl()).unwrap();

    let rendered = render_map(root, "PACK.MAP", 1).unwrap();
    assert_ne!(rendered.rgba, base.rgba);
    {
        let mut bank = sprites::SpriteBank::open(root, "PACK.MAP").unwrap();
        assert!(bank.get("FIXBOT", 0, [170; 3]).is_some());
    }
    fs::remove_dir_all(pack).unwrap();
    assert_eq!(render_map(root, "PACK.MAP", 1).unwrap().rgba, base.rgba);
    let mut bank = sprites::SpriteBank::open(root, "PACK.MAP").unwrap();
    assert!(bank.get("FIXBOT", 0, [170; 3]).is_none());
}

#[test]
fn unit_headings_keep_voxel_detail_and_sheet_directions() {
    let dir = fixture();
    fs::write(dir.0.join("FACE.MAP"), map("")).unwrap();
    let mut bank = sprites::SpriteBank::open(dir.0.to_str().unwrap(), "FACE.MAP").unwrap();
    let files = AssetFs::open(&dir.0).unwrap();
    let model = voxels::VoxelModel::load(&files, "VEH").unwrap();
    let pal = Palette::parse(files.read("UNITTEM.PAL").unwrap()).unwrap();
    let remap = [170; 3];
    let proof = std::env::var_os("OPENYR_MAP_FACING_PROOF").map(PathBuf::from);
    if let Some(out) = &proof {
        fs::create_dir_all(out).unwrap();
    }
    let mut mismatches = Vec::new();
    let mut sheets = std::collections::HashSet::new();
    for heading in 0..=u8::MAX {
        // Raw model rotation zero projects the long axis straight down.
        // In map coordinates that is (+x, +y), or heading 96.
        let rotation = (u16::from(heading) + 256 - 96) % 256;
        let expected = voxels::animated_sprite(
            &model,
            rotation,
            &[],
            voxels::VoxelPaint::plain(
                &pal,
                Some(remap),
                voxels::VoxelStyle::Vehicle { shadow: Some(0) },
            ),
        )
        .unwrap();
        let got = bank.get("VEH", heading, remap).unwrap();
        assert!(
            got.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| matches!(p[3], 0 | sprites::SHADOW_ALPHA | 255)),
            "fractional vehicle body at heading {heading}"
        );
        if (got.w, got.h, got.ax, got.ay) != (expected.w, expected.h, expected.ax, expected.ay)
            || got.rgba != expected.rgba
        {
            mismatches.push(heading);
        }
        if let Some(out) = &proof {
            if heading % 4 == 0 {
                fs::write(
                    out.join(format!("heading-{heading:03}.png")),
                    png::encode_rgba(got.w, got.h, &got.rgba),
                )
                .unwrap();
            }
        }
        sheets.insert(bank.get("E1", heading, remap).unwrap().rgba.clone());
    }
    println!(
        "{} of 256 unit headings match the projected model and anchor. SHP uses {} directions.",
        256 - mismatches.len(),
        sheets.len()
    );
    assert_eq!(sheets.len(), 8);
    assert!(
        mismatches.is_empty(),
        "first mismatch at {:?}",
        mismatches.first()
    );
}

#[test]
fn map_unit_facing_static_and_live_share_directional_shp_and_voxel_art() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(dir.0.join("EMPTY.MAP"), map("")).unwrap();
    let base = render_map(root, "EMPTY.MAP", 1).unwrap();
    let proof = std::env::var_os("OPENYR_MAP_FACING_PROOF").map(PathBuf::from);
    if let Some(p) = &proof {
        fs::create_dir_all(p).unwrap();
    }
    let mut cases = Vec::new();
    for (section, kind, prefix) in [
        ("Units", "VEH", ""),
        ("Infantry", "E1", "0,Guard,"),
        ("Aircraft", "ORCA", ""),
    ] {
        let mut images = Vec::new();
        for raw in [
            "0", "32", "64", "96", "128", "160", "192", "224", "4", "17", "73", "255", "256",
            "65535", "bad", "",
        ] {
            let text = map(&format!(
                "[{section}]\n0=Neutral,{kind},256,20,20,{prefix}{raw}\n"
            ));
            fs::write(dir.0.join("FACE.MAP"), &text).unwrap();
            let parsed = MapFile::parse(&text).unwrap();
            let obj = parsed
                .units
                .iter()
                .chain(&parsed.infantry)
                .chain(&parsed.aircraft)
                .next()
                .unwrap();
            let expected = match raw {
                "256" | "65535" => 255,
                "bad" | "" => 0,
                _ => raw.parse().unwrap(),
            };
            assert_eq!(obj.initial_facing(), expected);
            let rendered = render_map(root, "FACE.MAP", 1).unwrap();
            assert_eq!(
                (
                    rendered.width,
                    rendered.height,
                    rendered.origin_x,
                    rendered.origin_y
                ),
                (base.width, base.height, base.origin_x, base.origin_y)
            );
            let mut bank = sprites::SpriteBank::open(root, "FACE.MAP").unwrap();
            let remap = bank.house_color("Neutral");
            let sprite = bank.get(kind, expected, remap).unwrap();
            let (cx, cy) = rendered.cell_to_px(20.5, 20.5);
            let mut opaque = 0;
            let mut shadows = 0;
            for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
                if p[3] != 255 && p[3] != sprites::SHADOW_ALPHA {
                    continue;
                }
                let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
                let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
                assert!(
                    x >= 0 && y >= 0 && x < rendered.width as i32 && y < rendered.height as i32
                );
                let at = ((y as u32 * rendered.width + x as u32) * 4) as usize;
                if p[3] == 255 {
                    assert_eq!(&rendered.rgba[at..at + 4], p, "{kind} {raw}");
                    opaque += 1;
                } else {
                    for c in 0..3 {
                        assert_eq!(
                            rendered.rgba[at + c],
                            base.rgba[at + c] / 2,
                            "shadow {kind} {raw}"
                        );
                    }
                    shadows += 1;
                }
            }
            assert!(opaque > 0);
            // The narrow vehicle can entirely hide its footprint between octants.
            if kind != "VEH" || expected.is_multiple_of(32) {
                assert!(shadows > 0, "{kind} at {expected}");
            }
            images.push(sprite.rgba.clone());
            if let Some(out) = &proof {
                if ["0", "64", "128", "192"].contains(&raw) {
                    fs::write(
                        out.join(format!("{kind}-{raw}-map.png")),
                        png::encode_rgba(rendered.width, rendered.height, &rendered.rgba),
                    )
                    .unwrap();
                    fs::write(
                        out.join(format!("{kind}-{raw}-live.png")),
                        png::encode_rgba(sprite.w, sprite.h, &sprite.rgba),
                    )
                    .unwrap();
                }
            }
            cases.push(format!(
                "{kind}:{raw:?}->{expected}:opaque={opaque}:shadow={shadows}"
            ));
        }
        assert_ne!(images[0], images[4], "opposite headings differ for {kind}");
    }
    if let Some(out) = proof {
        fs::write(out.join("cases.txt"), cases.join("\n")).unwrap();
    }
    println!("48 authored static/live facing cases: asymmetric VXL vehicle, directional Ready SHP infantry and SHP aircraft agree on opaque body anchors and source shadows; overflow/missing/malformed policies are shared. Original-game direction calibration and baked unit lifetime remain open.");
}

#[test]
fn map_unit_facing_invalid_ready_and_short_body_retain_source_shadow() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(dir.0.join("EMPTY.MAP"), map("")).unwrap();
    let base = render_map(root, "EMPTY.MAP", 1).unwrap();
    for (section, kind, body, fields) in [
        ("Infantry", "E1", 8, "0,Guard,0"),
        ("Aircraft", "ORCA", 1, "0"),
    ] {
        fs::write(dir.0.join(format!("{kind}.SHP")), shp(body)).unwrap();
        fs::write(
            dir.0.join("FACE.MAP"),
            map(&format!(
                "[{section}]\n0=Neutral,{kind},256,20,20,{fields}\n"
            )),
        )
        .unwrap();
        let rendered = render_map(root, "FACE.MAP", 1).unwrap();
        let mut bank = sprites::SpriteBank::open(root, "FACE.MAP").unwrap();
        let remap = bank.house_color("Neutral");
        let sprite = bank.get(kind, 0, remap).unwrap();
        let (cx, cy) = rendered.cell_to_px(20.5, 20.5);
        let mut checked_shadow = false;
        for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
            let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            let at = ((y as u32 * rendered.width + x as u32) * 4) as usize;
            if p[3] == 255 {
                assert_eq!(&rendered.rgba[at..at + 4], p);
            }
            if p[3] == sprites::SHADOW_ALPHA {
                assert!(base.rgba[at] > 0, "shadow must darken visible terrain");
                for c in 0..3 {
                    assert_eq!(rendered.rgba[at + c], base.rgba[at + c] / 2);
                }
                checked_shadow = true;
            }
        }
        assert!(checked_shadow);
    }
    println!("Invalid Ready and short SHP body select bounded fallback bodies and their corresponding shadows over nonblack terrain, never shadow frames as bodies.");
}

#[test]
fn ore_drills_use_unit_colours_and_ordinary_terrain_keeps_iso_colours() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut unit = [0; 768];
    unit[120..123].copy_from_slice(&[50, 25, 10]);
    fs::write(dir.0.join("UNITTEM.PAL"), unit).unwrap();
    fs::write(dir.0.join("PROP.SHP"), shp(8)).unwrap();
    // Both terrain types reference the same source pixels.
    fs::write(
        dir.0.join("ARTMD.INI"),
        "[DRILL]\nImage=PROP\n[TREE]\nImage=PROP\n",
    )
    .unwrap();
    for (kind, expected) in [("DRILL", [203, 101, 40, 255]), ("TREE", [40, 162, 81, 255])] {
        fs::write(
            dir.0.join("TEST.MAP"),
            map(&format!(
                "[Terrain]\n20020={kind}\n[DRILL]\nSpawnsTiberium=yes\n"
            )),
        )
        .unwrap();
        for render in [render_map, render_map_background] {
            let frame = render(root, "TEST.MAP", 1).unwrap();
            let (x, y) = frame.cell_to_px(20.5, 20.5);
            let at = (y as usize * frame.width as usize + x as usize) * 4;
            assert_eq!(frame.rgba[at..at + 4], expected, "{kind}");
        }
    }
}

#[test]
fn vehicle_light_table_recolours_static_and_live_bodies() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("TEST.MAP"),
        map("[Units]\n0=Neutral,VEH,256,20,20,0\n"),
    )
    .unwrap();
    let baseline = render_map(root, "TEST.MAP", 1).unwrap();
    let mut vpl = vec![0; 16 + 768 + 32 * 256];
    vpl[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    vpl[784..].fill(44);
    fs::write(dir.0.join("VOXELS.VPL"), &vpl).unwrap();
    let frame = render_map(root, "TEST.MAP", 1).unwrap();
    assert_ne!(frame.rgba, baseline.rgba);
    let mut bank = sprites::SpriteBank::open(root, "TEST.MAP").unwrap();
    let sprite = bank.get("VEH", 0, [170; 3]).unwrap();
    let (cx, cy) = frame.cell_to_px(20.5, 20.5);
    let mut opaque = 0;
    for (i, pixel) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
        if pixel[3] == 255 {
            let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            let at = (y as usize * frame.width as usize + x as usize) * 4;
            assert_eq!(*pixel, [121, 113, 81, 255]);
            assert_eq!(frame.rgba[at..at + 4], *pixel);
            opaque += 1;
        }
    }
    assert!(opaque > 10);
    fs::write(dir.0.join("VOXELS.VPL"), &vpl[..800]).unwrap();
    assert_eq!(render_map(root, "TEST.MAP", 1).unwrap().rgba, baseline.rgba);
}

#[test]
fn baked_voxel_keeps_its_coverage_over_scenery() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("RULESMD.INI"),
        "[BuildingTypes]\n0=VEH\n[VEH]\nStrength=100\n",
    )
    .unwrap();
    let (w, h) = (40u16, 20u16);
    let mut tree = Vec::new();
    for v in [0u16, w, h, 1, 0, 0, w, h] {
        tree.extend(v.to_le_bytes());
    }
    tree.extend(1u32.to_le_bytes());
    tree.extend([0; 8]);
    tree.extend(32u32.to_le_bytes());
    tree.extend(vec![48u8; usize::from(w) * usize::from(h)]);
    fs::write(dir.0.join("TREE.SHP"), tree).unwrap();
    let scenery = "[Terrain]\n20020=TREE\n";
    let building = "[Structures]\n0=Neutral,VEH,256,20,20,0\n";
    for (name, objects) in [
        ("GROUND.MAP", String::new()),
        ("TREE.MAP", scenery.to_string()),
        ("VOXEL.MAP", building.to_string()),
        ("BOTH.MAP", format!("{scenery}{building}")),
    ] {
        fs::write(dir.0.join(name), map(&objects)).unwrap();
    }

    for scale in [1, 2, 4] {
        let ground = render_map_background(root, "GROUND.MAP", scale).unwrap();
        let tree = render_map_background(root, "TREE.MAP", scale).unwrap();
        let voxel = render_map_background(root, "VOXEL.MAP", scale).unwrap();
        let both = render_map_background(root, "BOTH.MAP", scale).unwrap();
        let tree_coverage = tree.terrain_coverage.as_ref().unwrap();
        let both_coverage = both.terrain_coverage.as_ref().unwrap();
        let mut replaced = 0;
        let mut unchanged = 0;
        let mut partial = 0;
        for (i, &scene) in tree_coverage.scenery().iter().enumerate() {
            if scene == 0 {
                continue;
            }
            let pixel = i * 4..i * 4 + 4;
            if both.rgba[pixel.clone()] == voxel.rgba[pixel.clone()]
                && both.rgba[pixel.clone()] != tree.rgba[pixel.clone()]
            {
                assert_eq!(both_coverage.scenery()[i], 0, "scale {scale}, pixel {i}");
                replaced += 1;
            } else if both.rgba[pixel.clone()] == tree.rgba[pixel.clone()] {
                assert_eq!(both_coverage.scenery()[i], scene);
                unchanged += 1;
            } else {
                assert_eq!(both_coverage.scenery()[i], scene);
                assert_eq!(
                    both_coverage.ground()[pixel.clone()],
                    voxel.rgba[pixel],
                    "scale {scale}, partially covered pixel {i}"
                );
                partial += 1;
            }
        }
        assert!(
            replaced > 0 && partial > 0 && unchanged > 0,
            "scale {scale}: {replaced} opaque, {partial} partial, {unchanged} unchanged"
        );
        println!("Scale {scale}: {replaced} opaque voxel samples, {partial} partially covered samples, {unchanged} unchanged scenery samples");
        assert_ne!(ground.rgba, voxel.rgba);
        assert_eq!(tree_coverage.owners(), both_coverage.owners());
    }
}

#[test]
fn unit_pixels_respect_class_light_without_tinting_twice() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut vpl = vec![0; 16 + 768 + 32 * 256];
    vpl[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    vpl[784..].fill(40);
    fs::write(dir.0.join("VOXELS.VPL"), vpl).unwrap();
    let path = dir.0.join("RULESMD.INI");
    let mut rules = fs::read_to_string(&path).unwrap();
    rules.push_str(
        "[AudioVisual]\nExtraInfantryLight=.2\nExtraUnitLight=.1\nExtraAircraftLight=.3\n",
    );
    fs::write(path, rules).unwrap();
    for (section, kind, prefix, expected) in [
        ("Infantry", "E1", "0,Guard,", [41, 190, 90, 255]),
        ("Units", "VEH", "", [41, 174, 82, 255]),
        ("Aircraft", "ORCA", "", [49, 206, 99, 255]),
    ] {
        let data = map(&format!(
            "[{section}]\n0=Neutral,{kind},256,20,20,{prefix}224\n[Lighting]\nAmbient=1\nGreen=.8\nBlue=.68\n"
        ));
        fs::write(dir.0.join("LIGHT.MAP"), data).unwrap();
        let rendered = render_map(root, "LIGHT.MAP", 1).unwrap();
        let mut bank = sprites::SpriteBank::open(root, "LIGHT.MAP").unwrap();
        let sprite = bank.get(kind, 224, [170; 3]).unwrap();
        let (cx, cy) = rendered.cell_to_px(20.5, 20.5);
        let mut body = 0;
        for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
            if p[3] != 255 {
                continue;
            }
            let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            let at = (y as usize * rendered.width as usize + x as usize) * 4;
            assert_eq!(*p, expected, "{kind}");
            assert_eq!(rendered.rgba[at..at + 4], expected, "{kind}");
            body += 1;
        }
        assert!(body > 0);
        println!("{kind} matched {body} opaque pixels in map and live paths");
    }
}

#[test]
fn unit_pixels_choose_a_lit_surface_colour_without_averaging() {
    let dir = fixture();
    fs::write(dir.0.join("PIXEL.MAP"), map("")).unwrap();
    let mut vpl = vec![0; 16 + 768 + 32 * 256];
    vpl[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    for row in vpl[784..].as_chunks_mut::<256>().0 {
        row[40] = 40;
        row[48] = 48;
    }
    fs::write(dir.0.join("VOXELS.VPL"), vpl).unwrap();
    let mut bank = sprites::SpriteBank::open(dir.0.to_str().unwrap(), "PIXEL.MAP").unwrap();
    let mut total = 0;
    let mut mixed = 0;
    for h in 0..=255 {
        let s = bank.get("VEH", h, [170; 3]).unwrap();
        for p in s.rgba.as_chunks::<4>().0 {
            if matches!(p[3], 0 | sprites::SHADOW_ALPHA) {
                continue;
            }
            total += 1;
            if !matches!(p[..3], [40, 162, 81] | [203, 65, 81]) {
                mixed += 1;
            }
        }
    }
    println!("256 headings, {total} covered pixels, {mixed} colours outside the two source shades");
    assert!(total > 0);
    assert_eq!(mixed, 0);
}

#[test]
fn team_colours_match_in_live_and_preview_infantry() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let rules = fs::read_to_string(dir.0.join("RULESMD.INI")).unwrap();
    let mut sheet = shp(16);
    // The body carries two rows of eight team indices and an ordinary pixel.
    for frame in sheet[8 + 32 * 24..]
        .as_chunks_mut::<81>()
        .0
        .iter_mut()
        .take(16)
    {
        for shade in 0..16 {
            frame[9 * (2 + shade / 8) + shade % 8] = 16 + shade as u8;
        }
    }
    fs::write(dir.0.join("E1.SHP"), sheet).unwrap();
    fs::write(
        dir.0.join("TEAM.MAP"),
        map("[Infantry]\n0=Neutral,E1,256,20,20,0,Guard,32\n"),
    )
    .unwrap();
    let mut rows = vec![];
    for (team, hsv, expected) in [
        ("Blue", "153,214,212", [25, 69, 132, 255]),
        ("Yellow", "43,239,255", [165, 162, 16, 255]),
        ("Red", "0,230,255", [165, 20, 16, 255]),
    ] {
        fs::write(dir.0.join("RULESMD.INI"), format!("{rules}\n[Neutral]\nColor={team}\n[Colors]\n{team}={hsv}\n[AudioVisual]\nExtraInfantryLight=.2\n")).unwrap();
        let preview = render_map(root, "TEAM.MAP", 1).unwrap();
        let (x, y) = preview.cell_to_px(20.5, 20.5);
        let mut bank = sprites::SpriteBank::open(root, "TEAM.MAP").unwrap();
        let base = bank.house_color("Neutral");
        let sprite = bank.get("E1", 32, base).unwrap();
        for i in 0..16 {
            let dx = i % 8;
            let dy = 2 + i / 8;
            let src = (dy * 9 + dx) * 4;
            let left = x as i32 - sprite.ax;
            let top = y as i32 - sprite.ay;
            let dst = 4 * ((top as usize + dy) * preview.width as usize + left as usize + dx);
            let pixel = &sprite.rgba[src..src + 4];
            assert_eq!(pixel, &preview.rgba[dst..dst + 4], "{team} shade {i}");
            if i == 8 {
                assert_eq!(pixel, expected);
            }
            if i == 15 {
                assert_eq!(pixel, [0, 0, 0, 255]);
            }
            rows.extend_from_slice(pixel);
        }
    }
    if let Some(out) = std::env::var_os("OPENYR_TEAM_PROOF") {
        fs::create_dir_all(&out).unwrap();
        fs::write(
            PathBuf::from(out).join("shades.png"),
            png::encode_rgba(16, 3, &rows),
        )
        .unwrap();
    }
}

#[test]
fn vehicle_shadows_respect_overrides_and_never_stack_in_previews() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let render = |objects: &str| {
        fs::write(dir.0.join("SHADOW.MAP"), map(objects)).unwrap();
        render_map(root, "SHADOW.MAP", 1).unwrap()
    };
    let vehicle = "[Units]\n0=Neutral,VEH,256,20,20,96\n";
    let base = render("");
    let single = render(vehicle);
    let double = render(&format!("{vehicle}1=Neutral,VEH,256,20,20,96\n"));
    let mut bank = sprites::SpriteBank::open(root, "SHADOW.MAP").unwrap();
    let sprite = bank.get("VEH", 96, [170; 3]).unwrap();
    let (cx, cy) = single.cell_to_px(20.5, 20.5);
    let shadows = sprite
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[3] == sprites::SHADOW_ALPHA)
        .map(|(i, _)| {
            let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            ((y as u32 * base.width + x as u32) * 4) as usize
        })
        .collect::<Vec<_>>();
    assert!(!shadows.is_empty());
    let mut body = single.rgba.clone();
    for at in shadows {
        for c in at..at + 3 {
            assert!(base.rgba[c] > 0);
            assert_eq!(single.rgba[c], base.rgba[c] / 2);
            assert_eq!(double.rgba[c], single.rgba[c]);
            body[c] = base.rgba[c];
        }
    }
    let check_disabled = |objects: &str| {
        assert_eq!(render(objects).rgba, body);
        let mut bank = sprites::SpriteBank::open(root, "SHADOW.MAP").unwrap();
        let sprite = bank.get("VEH", 96, [170; 3]).unwrap();
        assert!(sprite
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| matches!(p[3], 0 | 255)));
    };
    check_disabled(&format!("{vehicle}[VEH]\nNoShadow=yes\n"));
    for limb in ["-1", "9999999999999999999999", "1"] {
        fs::write(
            dir.0.join("ARTMD.INI"),
            format!("[VEH]\nVoxel=yes\nShadowIndex={limb}\n"),
        )
        .unwrap();
        check_disabled(vehicle);
    }
}

#[test]
fn vehicle_light_preserves_indexed_team_shades_and_preview_contact() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut vpl = vec![0; 784 + 32 * 256];
    vpl[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    for row in vpl[784..].as_chunks_mut::<256>().0 {
        row[40] = 40;
        row[48] = 26;
    }
    fs::write(dir.0.join("VOXELS.VPL"), vpl).unwrap();
    let mut masks = Vec::new();
    // Keep the body over the fixture tile. Move the light for each preview.
    for (offset, hull, paint) in [
        (4, [41, 190, 90, 255], [115, 121, 8, 255]),
        (3, [49, 210, 107, 255], [132, 134, 8, 255]),
        (2, [58, 227, 115, 255], [140, 142, 8, 255]),
        (1, [58, 247, 123, 255], [156, 154, 8, 255]),
    ] {
        let post = 20 + offset;
        let lights = format!(
            "[Structures]\n0=Neutral,LAMP,256,20,{post},0\n\
            [LAMP]\nInvisibleInGame=yes\nLightVisibility=1024\nLightIntensity=.5\n\
            [Neutral]\nColor=Yellow\n[Colors]\nYellow=43,239,255\n\
            [Lighting]\nAmbient=1\nBlue=.6\n[AudioVisual]\nExtraUnitLight=.2\n"
        );
        let path = dir.0.join("POST.MAP");
        fs::write(&path, map(&lights)).unwrap();
        let ground = render_map(root, "POST.MAP", 1).unwrap();
        fs::write(
            &path,
            map(&format!("{lights}[Units]\n0=Neutral,VEH,256,20,20,0\n")),
        )
        .unwrap();
        let preview = render_map(root, "POST.MAP", 1).unwrap();
        let mut bank = sprites::SpriteBank::open(root, "POST.MAP").unwrap();
        let base = bank.house_color("Neutral");
        let sprite = bank
            .get_animated_in_cell("VEH", 0, base, Default::default(), 0, Some((20, 20)))
            .unwrap();
        let (x, y) = preview.cell_to_px(20.5, 20.5);
        let pixels = sprite.rgba.as_chunks::<4>().0;
        assert!(pixels.contains(&hull) && pixels.contains(&paint));
        assert!(pixels.iter().any(|p| p[3] == sprites::SHADOW_ALPHA));
        for (i, &pixel) in pixels.iter().enumerate() {
            let dx = x as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let dy = y as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            let at = (dy as usize * preview.width as usize + dx as usize) * 4;
            let mut expected = <[u8; 4]>::try_from(&ground.rgba[at..at + 4]).unwrap();
            match pixel[3] {
                255 => {
                    assert!(pixel == hull || pixel == paint);
                    expected = pixel;
                }
                sprites::SHADOW_ALPHA => expected[..3].iter_mut().for_each(|c| *c /= 2),
                0 => {}
                _ => panic!("unexpected alpha"),
            }
            assert_eq!(
                preview.rgba[at..at + 4],
                expected,
                "distance {offset}, pixel {i}"
            );
        }
        masks.push(pixels.iter().map(|p| p[3]).collect::<Vec<_>>());
        if let Some(dir) = std::env::var_os("OPENYR_VEHICLE_LIGHT_PROOF").map(PathBuf::from) {
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join(format!("distance-{offset}.png")),
                png::encode_rgba(sprite.w, sprite.h, &sprite.rgba),
            )
            .unwrap();
        }
    }
    assert!(masks.windows(2).all(|p| p[0] == p[1]));
}

#[test]
fn vehicle_normal_alone_changes_the_visible_shade_in_both_draw_paths() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("TEST.MAP"),
        map("[Units]\n0=Neutral,VEH,256,20,20,0\n"),
    )
    .unwrap();
    let mut vpl = vec![0; 784 + 32 * 256];
    vpl[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
    for (i, row) in vpl[784..].as_chunks_mut::<256>().0.iter_mut().enumerate() {
        row[40] = 40 + (i / 4) as u8;
        row[48] = 48;
    }
    fs::write(dir.0.join("VOXELS.VPL"), vpl).unwrap();
    let draw = |index| {
        fs::write(dir.0.join("VEH.VXL"), vxl_with_normal(index)).unwrap();
        let preview = render_map(root, "TEST.MAP", 1).unwrap();
        let (cx, cy) = preview.cell_to_px(20.5, 20.5);
        let mut bank = sprites::SpriteBank::open(root, "TEST.MAP").unwrap();
        let sprite = bank.get("VEH", 0, [170; 3]).unwrap();
        for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
            if p[3] != 255 {
                continue;
            }
            let x = cx as i32 - sprite.ax + (i % sprite.w as usize) as i32;
            let y = cy as i32 - sprite.ay + (i / sprite.w as usize) as i32;
            let at = (y as usize * preview.width as usize + x as usize) * 4;
            assert_eq!(&preview.rgba[at..at + 4], p);
        }
        if let Some(path) = std::env::var_os("OPENYR_NORMAL_PROOF").map(PathBuf::from) {
            fs::create_dir_all(&path).unwrap();
            fs::write(
                path.join(format!("direction-{index}.png")),
                png::encode_rgba(sprite.w, sprite.h, &sprite.rgba),
            )
            .unwrap();
        }
        (
            (sprite.w, sprite.h, sprite.ax, sprite.ay),
            sprite.rgba.clone(),
        )
    };
    let (bounds, away) = draw(16);
    let (same, towards) = draw(7);
    assert_eq!(bounds, same);
    let mut changed = 0;
    for (a, b) in away
        .as_chunks::<4>()
        .0
        .iter()
        .zip(towards.as_chunks::<4>().0)
    {
        assert_eq!(a[3], b[3]);
        if a != b {
            assert_eq!(a[3], 255);
            assert!(a[0] < b[0]);
            changed += 1;
        }
    }
    assert!(changed > 10);
}

#[test]
fn building_anchor_matches_the_first_tile_in_static_and_live_maps() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    fs::write(
        dir.0.join("RULESMD.INI"),
        "[BuildingTypes]\n0=DEPOT\n[DEPOT]\nStrength=100\n",
    )
    .unwrap();
    fs::write(dir.0.join("ARTMD.INI"), "[DEPOT]\nFoundation=5x3\n").unwrap();
    fs::write(dir.0.join("DEPOT.SHP"), shp(1)).unwrap();
    fs::write(
        dir.0.join("DEPOT.MAP"),
        map("[Structures]\n0=Neutral,DEPOT,256,20,20,0\n"),
    )
    .unwrap();
    let still = render_map(root, "DEPOT.MAP", 1).unwrap();
    let mut bank = sprites::SpriteBank::open(root, "DEPOT.MAP").unwrap();
    let body = bank
        .get_building("DEPOT", [170; 3], Default::default())
        .unwrap()
        .layers[0];
    let (x, y) = still.cell_to_px(20., 20.);
    // Two painted pixels identify the canvas centre and the tip above it.
    for dy in [0, -3] {
        let index = ((y as i32 + dy) as usize * still.width as usize + x as usize) * 4;
        let source = ((body.ay - 15 + dy) as usize * body.w as usize + body.ax as usize) * 4;
        assert_eq!(body.rgba[source + 3], 255);
        assert_eq!(still.rgba[index..index + 4], body.rgba[source..source + 4]);
    }
}

#[test]
fn neutral_terrain_light_matches_across_preview_and_the_last_shroud_step() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut palette = [0; 768];
    palette[3..6].copy_from_slice(&[54, 46, 28]);
    fs::write(dir.0.join("ISOTEM.PAL"), palette).unwrap();
    fs::write(dir.0.join("GRID.MAP"), map("[Lighting]\nAmbient=1\n")).unwrap();
    let (mut vfs, grid) = load_map_with_cancel(root, "GRID.MAP", &|| false).unwrap();
    for scale in [1, 2, 4] {
        let mut render = |layers| {
            render_parsed_map_with_cancel(&mut vfs, &grid, "GRID.MAP", scale, layers, &|| false)
                .unwrap()
        };
        let preview = render(MapLayers::Full);
        let live = render(MapLayers::MatchBackground);
        let coverage = live.terrain_coverage.as_ref().unwrap();
        assert!(live.lighting.is_none());
        assert!(preview.rgba == live.rgba && coverage.ground() == live.rgba);
        let (x, y) = live.terrain_center_pixel(grid.tiles[0]).unwrap();
        let at = (y * live.width + x) as usize;
        let colour = live.rgba.as_chunks::<4>().0[at];
        assert_eq!(colour, [208, 180, 104, 255]);
        assert_eq!(
            coverage.shrouded_ground(at, colour, 126),
            Some([200, 176, 104, 255])
        );
        assert_eq!(coverage.shrouded_ground(at, colour, 127), None);
        assert_eq!(
            coverage.shrouded_ground(at, [219, 186, 113, 255], 126),
            None
        );
    }
}

#[test]
fn terrain_light_matches_preview_and_live_ground_at_every_scale() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let proof = std::env::var_os("OPENYR_GROUND_LIGHT_PROOF").map(PathBuf::from);
    let mut pal = [0; 768];
    pal[3..9].copy_from_slice(&[37, 37, 37, 26, 26, 26]);
    fs::write(dir.0.join("ISOTEM.PAL"), pal).unwrap();
    let tmp_path = dir.0.join("CLEAR01.TEM");
    let mut tmp = fs::read(&tmp_path).unwrap();
    let rows = TmpFile::parse(&tmp).unwrap().diamond_rows();
    let mut pixels = tmp[72..].iter_mut();
    // The grey border makes each authored tile visible in the comparison.
    for (_, _, width) in rows {
        for x in 0..width {
            *pixels.next().unwrap() = if x < 2 || x + 2 >= width { 2 } else { 1 };
        }
    }
    fs::write(tmp_path, tmp).unwrap();
    let tint = "[Lighting]\nAmbient=.68\nRed=.68\nGreen=.8\nBlue=1\n";
    let raised = format!("{tint}Ground=.06\nLevel=.075\n");
    let lamp = format!(
        "{raised}[LAMP]\nInvisibleInGame=yes\nLightIntensity=.06\n\
        LightVisibility=1600\nLightGreenTint=1.5\n[Structures]\n0=Neutral,LAMP,256,14,20,0\n"
    );
    let both = format!(
        "{lamp}1=Neutral,GLOW,256,20,14,0\n[GLOW]\nInvisibleInGame=yes\n\
        LightVisibility=1600\nLightIntensity=.1\nLightRedTint=1.4\nLightGreenTint=.35\n"
    );
    for scale in [1, 2, 4] {
        let mut samples = Vec::new();
        for (name, settings) in [
            ("base", tint),
            ("raised", &raised),
            ("lamp", &lamp),
            ("both", &both),
        ] {
            fs::write(dir.0.join("GRID.MAP"), map(settings)).unwrap();
            let (mut vfs, mut grid) = load_map_with_cancel(root, "GRID.MAP", &|| false).unwrap();
            let tile = grid.tiles[0];
            grid.tiles = (10..=24)
                .flat_map(|x| {
                    (10..=24).map(move |y| yr_formats::IsoTile {
                        x,
                        y,
                        level: ((x + y - 18) / 5) as u8,
                        ..tile
                    })
                })
                .collect();
            let mut render = |layers| {
                render_parsed_map_with_cancel(&mut vfs, &grid, "GRID.MAP", scale, layers, &|| false)
                    .unwrap()
            };
            let preview = render(MapLayers::Full);
            let live = render(MapLayers::MatchBackground);
            let coverage = live.terrain_coverage.as_ref().unwrap();
            assert!(preview.rgba == live.rgba && coverage.ground() == live.rgba);
            let sample = |x, y| {
                let tile = grid.tiles.iter().find(|t| (t.x, t.y) == (x, y)).unwrap();
                let (cx, cy) = live.terrain_center_pixel(*tile).unwrap();
                let at = (cy * live.width + cx) as usize;
                assert_eq!(coverage.cells()[coverage.owners()[at] as usize - 1], (x, y));
                live.rgba.as_chunks::<4>().0[at]
            };
            samples.push([
                sample(10, 10),
                sample(24, 24),
                sample(14, 20),
                sample(20, 14),
            ]);
            if scale == 1 {
                if let Some(out) = &proof {
                    fs::create_dir_all(out).unwrap();
                    fs::write(
                        out.join(format!("{name}.png")),
                        png::encode_rgba(live.width, live.height, &live.rgba),
                    )
                    .unwrap();
                }
            }
        }
        let [base, raised, lamp, both] = samples.as_slice() else {
            unreachable!()
        };
        assert_eq!(base[0], base[1]);
        assert!(raised[1][2] > raised[0][2]);
        assert_eq!(raised[..2], both[..2]);
        assert_eq!(raised[3], lamp[3]);
        assert_eq!(lamp[2], both[2]);
        assert!(both[2][1] > raised[2][1]);
        assert!(both[3][0] > raised[3][0]);
    }
}

#[test]
fn resource_overlay_uses_the_cell_variant_density_and_unlit_colour() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut pal = [0u8; 768];
    pal[120..123].copy_from_slice(&[30, 31, 20]);
    pal[123..126].copy_from_slice(&[63, 63, 24]);
    pal[126..129].copy_from_slice(&[11, 28, 63]);
    fs::write(dir.0.join("TEMPERAT.PAL"), pal).unwrap();
    for (base, variant) in [("TIB01", "TIB05"), ("GEM01", "GEM05")] {
        let text = map(&format!(
            "[OverlayTypes]\n0={base}\n[{base}]\nTiberium=yes\n[Lighting]\nGreen=.5\n"
        ));
        fs::write(dir.0.join("ORE.MAP"), text).unwrap();
        fs::write(
            dir.0.join("ARTMD.INI"),
            format!("[{base}]\nTheater=yes\n[{variant}]\nTheater=yes\n"),
        )
        .unwrap();
        fs::write(dir.0.join(format!("{base}.TEM")), shp(8)).unwrap();
        let variant_file = dir.0.join(format!("{variant}.TEM"));
        let mut alternative = shp(8);
        // Only the centre of the second density frame differs.
        alternative[8 + 24 * 16 + 81 + 40] = 42;
        fs::write(&variant_file, &alternative).unwrap();
        for (density, expected, available) in [
            (1, [40, 112, 248, 255], true),
            (0, [120, 124, 80, 255], true),
            (1, [248, 252, 96, 255], false),
        ] {
            if !available {
                fs::remove_file(&variant_file).unwrap();
            }
            let (mut vfs, mut map) = load_map_with_cancel(root, "ORE.MAP", &|| false).unwrap();
            map.overlay[20 * 512 + 20] = 0;
            map.overlay_data[20 * 512 + 20] = density;
            for layers in [MapLayers::Full, MapLayers::MatchBackground] {
                let frame =
                    render_parsed_map_with_cancel(&mut vfs, &map, "ORE.MAP", 1, layers, &|| false)
                        .unwrap();
                let (x, y) = frame.terrain_center_pixel(map.tiles[0]).unwrap();
                let at = |y| {
                    let i = ((y * frame.width + x) * 4) as usize;
                    &frame.rgba[i..i + 4]
                };
                assert_eq!(at(y - 12), expected, "{base} at density {density}");
                assert_eq!(at(y), [32, 20, 32, 255]);
            }
        }
    }
}

#[test]
fn resource_overlay_drill_moves_its_body_and_shadow_together() {
    let dir = fixture();
    let mut pal = [0; 768];
    pal[120..123].copy_from_slice(&[52, 52, 46]);
    fs::write(dir.0.join("UNITTEM.PAL"), pal).unwrap();
    fs::write(dir.0.join("ARTMD.INI"), "[TIBTRE01]\nTheater=yes\n").unwrap();
    fs::write(dir.0.join("TIBTRE01.TEM"), shp(8)).unwrap();
    for (ambient, expected) in [("1", [208, 208, 184, 255]), (".60", [112, 116, 104, 255])] {
        let text=map(&format!("[Terrain]\n20020=TIBTRE01\n[TIBTRE01]\nSpawnsTiberium=yes\n[Lighting]\nAmbient={ambient}\nRed=.45\n"));
        fs::write(dir.0.join("ORE.MAP"), text).unwrap();
        let (mut fs, mut map) =
            load_map_with_cancel(dir.0.to_str().unwrap(), "ORE.MAP", &|| false).unwrap();
        let mut above = map.tiles[0];
        above.x -= 1;
        above.y -= 1;
        map.tiles.push(above);
        let frame = render_parsed_map_with_cancel(
            &mut fs,
            &map,
            "ORE.MAP",
            1,
            MapLayers::MatchBackground,
            &|| false,
        )
        .unwrap();
        let (x, y) = frame.terrain_center_pixel(map.tiles[0]).unwrap();
        let at = |x, y| ((y * frame.width + x) * 4) as usize;
        let body = at(x, y - 16);
        assert_eq!(frame.rgba[body..body + 4], expected);
        let shadow = at(x - 4, y - 12);
        let ground = frame.terrain_coverage.as_ref().unwrap().ground();
        assert!(ground[shadow + 1] > 0);
        assert_eq!(frame.rgba[shadow + 1], ground[shadow + 1] / 2);
    }
}

#[test]
fn ground_choices_survive_reordering_preview_and_background_scales() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let base = fs::read(dir.0.join("CLEAR01.TEM")).unwrap();
    fs::write(dir.0.join("GRID.MAP"), map("")).unwrap();
    let (mut vfs, mut grid) = load_map_with_cancel(root, "GRID.MAP", &|| false).unwrap();
    let cell = grid.tiles[0];
    grid.tiles = (8..16)
        .flat_map(|y| {
            (8..16).map(move |x| yr_formats::IsoTile {
                x,
                y,
                tile: if x % 2 == 0 { None } else { Some(0) },
                ..cell
            })
        })
        .collect();
    vfs.set_theater(Theater::Temperate);
    let terrain = build_terrain(&mut vfs, &grid, &[], Theater::Temperate).unwrap();
    for (i, letter) in ('A'..='G').enumerate() {
        let mut alt = base.clone();
        alt[72..].fill(40 + i as u8);
        fs::write(dir.0.join(format!("CLEAR01{letter}.TEM")), alt).unwrap();
    }
    let mut first = None;
    for scale in [1, 2, 4] {
        let (mut vfs, _) = load_map_with_cancel(root, "GRID.MAP", &|| false).unwrap();
        let preview = render_parsed_map_with_cancel(
            &mut vfs,
            &grid,
            "GRID.MAP",
            scale,
            MapLayers::Full,
            &|| false,
        )
        .unwrap();
        grid.tiles.reverse();
        let live = render_parsed_map_with_cancel(
            &mut vfs,
            &grid,
            "GRID.MAP",
            scale,
            MapLayers::MatchBackground,
            &|| false,
        )
        .unwrap();
        assert!(live.rgba == preview.rgba);
        let coverage = live.terrain_coverage.as_ref().unwrap();
        assert!(coverage.ground() == live.rgba);
        let world = build_terrain(&mut vfs, &grid, &[], Theater::Temperate).unwrap();
        let mut samples = std::collections::BTreeMap::new();
        for &t in &grid.tiles {
            assert_eq!(world.cell(t.x, t.y), terrain.cell(t.x, t.y));
            let (x, y) = live.terrain_center_pixel(t).unwrap();
            let pixel = (y * live.width + x) as usize;
            assert_eq!(
                coverage.cells()[coverage.owners()[pixel] as usize - 1],
                (t.x, t.y)
            );
            let colour = live.rgba.as_chunks::<4>().0[pixel];
            let faded = coverage.shrouded_ground(pixel, colour, 68).unwrap();
            samples.insert((t.x, t.y), (colour, faded));
        }
        let colours = samples
            .values()
            .map(|v| v.0)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(colours.len(), 8);
        assert_eq!(&samples, first.get_or_insert_with(|| samples.clone()));
    }
}

#[test]
fn flat_shroud_skips_ramps_missing_tiles_and_other_heights() {
    let dir = fixture();
    let root = dir.0.to_str().unwrap();
    let mut ramp = fs::read(dir.0.join("CLEAR01.TEM")).unwrap();
    ramp[62] = 1;
    fs::write(dir.0.join("CLEAR02.TEM"), ramp).unwrap();
    fs::write(
        dir.0.join("TEMPERATMD.INI"),
        "[TileSet0000]\nFileName=Clear\nTilesInSet=2\n",
    )
    .unwrap();
    fs::write(dir.0.join("GRID.MAP"), map("")).unwrap();
    let (mut vfs, mut grid) = load_map_with_cancel(root, "GRID.MAP", &|| false).unwrap();
    let tile = |x, y, level, id| yr_formats::IsoTile {
        x,
        y,
        level,
        tile: Some(id),
        subtile: 0,
    };
    grid.tiles = vec![
        tile(20, 20, 2, 0),
        tile(20, 19, 2, 1),
        tile(19, 20, 2, 0),
        tile(19, 19, 2, 0),
        tile(18, 20, 1, 0),
    ];
    let live = render_parsed_map_with_cancel(
        &mut vfs,
        &grid,
        "GRID.MAP",
        1,
        MapLayers::MatchBackground,
        &|| false,
    )
    .unwrap();
    let c = live.terrain_coverage.unwrap();
    let slot = |cell| c.cells().iter().position(|&xy| xy == cell).unwrap() + 1;
    assert_eq!(
        c.upper_ground_slots(slot((20, 20))),
        [slot((19, 20)) as u32, 0]
    );
    assert_eq!(
        c.upper_ground_slots(slot((19, 20))),
        [0, slot((19, 19)) as u32]
    );
    assert_eq!(c.upper_ground_slots(slot((20, 19))), [0, 0]);
    assert_eq!(c.upper_ground_slots(slot((19, 19))), [0, 0]);
}
