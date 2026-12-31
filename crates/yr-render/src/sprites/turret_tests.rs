use super::*;
use crate::retail_support::install_dir;

fn shp_sheet(frames: u16, colour: u8) -> Vec<u8> {
    let count = frames * 2;
    let mut data = Vec::new();
    for n in [0u16, 4, 4, count] {
        data.extend(n.to_le_bytes());
    }
    for i in 0..count {
        for n in [0u16, 0, 4, 4] {
            data.extend(n.to_le_bytes());
        }
        for n in [1u32, 0, 0, 8 + u32::from(count) * 24 + u32::from(i) * 16] {
            data.extend(n.to_le_bytes());
        }
    }
    for i in 0..count {
        let fill = if i < frames {
            colour.saturating_add(i as u8)
        } else {
            0
        };
        data.extend([fill; 16]);
    }
    data
}

/// Solid single-limb voxel box with explicit model-space bounds and grid size.
fn box_vxl(min: [f32; 3], max: [f32; 3], size: [u8; 3], colour: u8) -> Vec<u8> {
    let columns = usize::from(size[0]) * usize::from(size[1]);
    let (mut starts, mut ends, mut spans) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..columns {
        starts.extend((spans.len() as i32).to_le_bytes());
        spans.extend([0, size[2]]);
        for _ in 0..size[2] {
            spans.extend([colour, 0]);
        }
        spans.push(size[2]);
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
    bytes.extend(b"turret\0\0\0\0\0\0\0\0\0\0");
    bytes.extend([0; 12]);
    bytes.extend(body);
    for v in [0u32, (columns * 4) as u32, (columns * 8) as u32] {
        bytes.extend(v.to_le_bytes());
    }
    for v in [
        1f32, 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., min[0], min[1], min[2], max[0],
        max[1], max[2],
    ] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(size);
    bytes.push(4);
    assert!(yr_formats::VxlFile::parse(&bytes).is_ok());
    bytes
}

fn bar_vxl(x_start: f32, length: u8, z: f32, colour: u8) -> Vec<u8> {
    box_vxl(
        [x_start, -1.5, z],
        [x_start + f32::from(length), 1.5, z + 3.],
        [length, 3, 3],
        colour,
    )
}

fn turret_bank(rules_extra: &str, art_extra: &str, files: Vec<(String, Vec<u8>)>) -> SpriteBank {
    let rules_ini = IniFile::parse(&format!(
        "[BuildingTypes]\n0=GUNSITE\n[ColorAdd]\nFirst=0,0,12\n\
         [AudioVisual]\nForceShieldColor=0\n{rules_extra}"
    ));
    let art_ini = IniFile::parse(&format!(
        "[GUNSITE]\nFoundation=1x1\nNewTheater=yes\n{art_extra}"
    ));
    let mut palette = vec![0u8; 768];
    for i in 16..=31 {
        palette[i * 3] = 63 - 3 * (i - 16) as u8;
    }
    palette[42 * 3..42 * 3 + 3].copy_from_slice(&[20, 40, 50]);
    palette[50 * 3..50 * 3 + 3].copy_from_slice(&[55, 55, 10]);
    palette[51 * 3..51 * 3 + 3].copy_from_slice(&[35, 35, 10]);
    let mut all_files = vec![("GUNSITE.SHP".into(), shp_sheet(2, 50))];
    all_files.extend(files);
    SpriteBank {
        vfs: AssetFs::from_files(all_files),
        rules: Rules::load(&rules_ini, &art_ini),
        rules_ini,
        art_ini,
        theater: Theater::Temperate,
        lights: Default::default(),
        houses: Default::default(),
        unit_pal: Palette::parse(&palette).unwrap(),
        infantry: Default::default(),
        passenger_art: Default::default(),
        cache: Default::default(),
        voxels: Default::default(),
        buildings: Default::default(),
        building_order: Default::default(),
        map_structures: Default::default(),
        map_unit_kinds: Default::default(),
        layers: Default::default(),
        turrets: Default::default(),
        effects: Default::default(),
        projectiles: Default::default(),
    }
}

fn opaque_count(sprite: &Sprite) -> usize {
    sprite
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0 && p[3] != SHADOW_ALPHA)
        .count()
}

fn first_opaque(sprite: &Sprite) -> [u8; 4] {
    *sprite
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .find(|p| p[3] == 255)
        .expect("opaque pixel")
}

#[test]
fn building_turret_draws_with_offsets_facing_and_owner_colour() {
    let mut bank = turret_bank(
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=GUNTUR\n\
         TurretAnimIsVoxel=yes\nTurretAnimX=7\nTurretAnimY=-11\nTurretAnimZAdjust=-20\n",
        "",
        vec![("GUNTUR.VXL".into(), bar_vxl(2., 12, 4., 18))],
    );
    let zero_state = BuildingAnimation::default();
    let red = bank
        .get_building("GUNSITE", [220, 30, 30], zero_state)
        .unwrap();
    assert_eq!((red.layers.len(), red.turret_index), (2, Some(1)));
    let (red_rgba, red_anchor, red_px) = (
        red.layers[1].rgba.clone(),
        (red.layers[1].ax, red.layers[1].ay),
        first_opaque(red.layers[1]),
    );
    assert!(
        red_px[0] > red_px[2],
        "red owner tints turret red: {red_px:?}"
    );

    let mut zero_ofs = turret_bank(
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=GUNTUR\nTurretAnimIsVoxel=yes\n",
        "",
        vec![("GUNTUR.VXL".into(), bar_vxl(2., 12, 4., 18))],
    );
    let base_turret = zero_ofs
        .get_building("GUNSITE", [220, 30, 30], zero_state)
        .unwrap()
        .layers[1];
    assert_eq!(red_anchor, (base_turret.ax - 7, base_turret.ay + 11));

    let blue = bank
        .get_building("GUNSITE", [30, 80, 230], zero_state)
        .unwrap();
    let blue_px = first_opaque(blue.layers[1]);
    assert!(blue_px[2] > blue_px[0] && blue.layers[1].rgba != red_rgba);

    let mut poses = HashSet::new();
    for facing in [0u8, 32, 64, 96, 128, 160, 192, 224] {
        let state = BuildingAnimation {
            turret_facing: facing,
            ..zero_state
        };
        let s = bank
            .get_building("GUNSITE", [220, 30, 30], state)
            .unwrap()
            .layers[1];
        assert!(
            poses.insert((s.w, s.h, s.ax, s.ay, s.rgba.clone())),
            "facing {facing}"
        );
    }
    let cached = bank.turrets.len();
    assert_eq!(
        bank.get_building("GUNSITE", [220, 30, 30], zero_state)
            .unwrap()
            .layers[1]
            .rgba,
        red_rgba
    );
    assert_eq!(bank.turrets.len(), cached);
}

#[test]
fn building_turret_attaches_barrel_and_falls_back_on_broken_or_oversized_barrel() {
    let turret_only = bar_vxl(-4., 8, 4., 18);
    let barrel = bar_vxl(4., 18, 4., 42);
    let rules =
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=CANNONTUR\nTurretAnimIsVoxel=yes\n";
    let mut with_barrel = turret_bank(
        rules,
        "",
        vec![
            ("CANNONTUR.VXL".into(), turret_only.clone()),
            ("CANNONBARL.VXL".into(), barrel),
        ],
    );
    let mut without_barrel = turret_bank(
        rules,
        "",
        vec![("CANNONTUR.VXL".into(), turret_only.clone())],
    );
    let s_with = with_barrel
        .get_building("GUNSITE", [220, 30, 30], BuildingAnimation::default())
        .unwrap()
        .layers[1];
    let s_without = without_barrel
        .get_building("GUNSITE", [220, 30, 30], BuildingAnimation::default())
        .unwrap()
        .layers[1];
    assert!(opaque_count(s_with) > opaque_count(s_without));

    for bad_barrel in [
        b"corrupt barrel".to_vec(),
        box_vxl([400., 400., 0.], [410., 410., 10.], [1, 1, 1], 42),
    ] {
        let mut fallback = turret_bank(
            rules,
            "",
            vec![
                ("CANNONTUR.VXL".into(), turret_only.clone()),
                ("CANNONBARL.VXL".into(), bad_barrel),
            ],
        );
        let s = fallback
            .get_building("GUNSITE", [220, 30, 30], BuildingAnimation::default())
            .unwrap()
            .layers[1];
        assert_eq!(s.rgba, s_without.rgba);
    }
}

#[test]
fn building_turret_handles_construction_damage_shield_lighting_z_adjust_and_extent() {
    let mut bank = turret_bank(
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=GUNTUR\n\
         TurretAnimIsVoxel=yes\nTurretAnimX=24\nTurretAnimY=-30\nTurretAnimZAdjust=-20\n",
        "Buildup=GUNMK\n",
        vec![
            ("GUNMK.SHP".into(), shp_sheet(2, 42)),
            ("GUNTUR.VXL".into(), bar_vxl(0., 14, 6., 42)),
        ],
    );
    let remap = [200, 50, 50];
    let buildup = bank
        .get_building(
            "GUNSITE",
            remap,
            BuildingAnimation {
                construction: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((buildup.layers.len(), buildup.turret_index), (1, None));

    let intact_base = bank
        .get_building("GUNSITE", remap, Default::default())
        .unwrap()
        .layers[0]
        .rgba
        .clone();
    let damaged = bank
        .get_building(
            "GUNSITE",
            remap,
            BuildingAnimation {
                damaged: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((damaged.layers.len(), damaged.turret_index), (2, Some(1)));
    assert_ne!(damaged.layers[0].rgba, intact_base);

    let plain_px = first_opaque(
        bank.get_building("GUNSITE", remap, Default::default())
            .unwrap()
            .layers[1],
    );
    let shield_px = first_opaque(
        bank.get_building(
            "GUNSITE",
            remap,
            BuildingAnimation {
                shielded: true,
                ..Default::default()
            },
        )
        .unwrap()
        .layers[1],
    );
    assert!(
        shield_px[2] > plain_px[2],
        "Force Shield raises blue channel"
    );

    let map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
         [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=Neutral,LAMP,256,1,1,0\n\
         [LAMP]\nInvisibleInGame=yes\nLightVisibility=1024\nLightIntensity=0.5\n",
    )
    .unwrap();
    bank.lights = crate::lighting::ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
    let bright = bank
        .get_building(
            "GUNSITE",
            remap,
            BuildingAnimation {
                cell: Some((1, 1)),
                ..Default::default()
            },
        )
        .unwrap()
        .layers[1]
        .rgba
        .clone();
    let dim = bank
        .get_building(
            "GUNSITE",
            remap,
            BuildingAnimation {
                cell: Some((10, 10)),
                ..Default::default()
            },
        )
        .unwrap()
        .layers[1]
        .rgba
        .clone();
    assert_ne!(bright, dim);

    let extent = bank.buildings["GUNSITE"].as_ref().unwrap().idle_extent();
    assert!(extent.0 >= 38 && extent.1 >= 55, "extent {extent:?}");

    let mut behind = turret_bank(
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=GUNTUR\n\
         TurretAnimIsVoxel=yes\nTurretAnimZAdjust=20\n",
        "",
        vec![("GUNTUR.VXL".into(), bar_vxl(0., 10, 4., 18))],
    );
    let b = behind
        .get_building("GUNSITE", remap, Default::default())
        .unwrap();
    assert_eq!((b.layers.len(), b.turret_index), (2, Some(0)));
}

#[test]
fn building_turret_failures_and_hostile_specs_still_draw_base_and_resolve_once() {
    let valid = bar_vxl(0., 10, 4., 18);
    let cases = [
        (
            "missing",
            "TurretAnim=MISSING\nTurretAnimIsVoxel=yes\n",
            vec![],
        ),
        (
            "broken",
            "TurretAnim=BAD\nTurretAnimIsVoxel=yes\n",
            vec![("BAD.VXL".into(), b"bad".to_vec())],
        ),
        (
            "enormous",
            "TurretAnim=HUGE\nTurretAnimIsVoxel=yes\n",
            vec![(
                "HUGE.VXL".into(),
                box_vxl([400., 400., 0.], [410., 410., 10.], [1, 1, 1], 18),
            )],
        ),
        (
            "sheet_unsupported",
            "TurretAnim=GUNTUR\nTurretAnimIsVoxel=no\n",
            vec![("GUNTUR.VXL".into(), valid.clone())],
        ),
        (
            "hostile_offset",
            "TurretAnim=GUNTUR\nTurretAnimIsVoxel=yes\nTurretAnimX=999999\nTurretAnimY=-999999\n",
            vec![("GUNTUR.VXL".into(), valid)],
        ),
        (
            "hostile_name",
            "TurretAnim=../../etc/passwd\nTurretAnimIsVoxel=yes\n",
            vec![],
        ),
    ];
    for (label, extra, files) in cases {
        let mut bank = turret_bank(
            &format!("[GUNSITE]\nStrength=400\nTurret=yes\n{extra}"),
            "",
            files,
        );
        for turret_facing in [0u8, 64, 128] {
            let s = bank
                .get_building(
                    "GUNSITE",
                    [200, 50, 50],
                    BuildingAnimation {
                        turret_facing,
                        ..Default::default()
                    },
                )
                .unwrap_or_else(|| panic!("{label}: base must still draw"));
            assert_eq!((s.layers.len(), s.turret_index), (1, None), "{label}");
        }
        assert!(
            bank.buildings["GUNSITE"].as_ref().unwrap().turret.is_none(),
            "{label}"
        );
        assert_eq!((bank.voxels.len(), bank.turrets.len()), (0, 0), "{label}");
    }
}

#[test]
fn retail_all_eight_turret_buildings_draw_their_models() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let (red, blue) = ([220, 30, 30], [30, 90, 220]);
    for (id, expects_remap) in [
        ("NALASR", true),
        ("NASAM", true),
        ("GTGCAN", true),
        ("NAFLAK", true),
        ("YAGGUN", true),
        ("YAREFN", false),
        ("CAOUTP", true),
        ("CAEAST02", false),
    ] {
        let sprites = bank.get_building(id, red, Default::default()).expect(id);
        let ti = sprites.turret_index.expect(id);
        assert!(
            sprites.layers.len() >= 2 && opaque_count(sprites.layers[ti]) > 20,
            "{id}"
        );
        let at_0 = sprites.layers[ti].rgba.clone();
        let at_64 = bank
            .get_building(
                id,
                red,
                BuildingAnimation {
                    turret_facing: 64,
                    ..Default::default()
                },
            )
            .unwrap()
            .layers[ti]
            .rgba
            .clone();
        assert_ne!(at_0, at_64, "{id} turret rotates");
        let blue_rgba = bank
            .get_building(id, blue, Default::default())
            .unwrap()
            .layers[ti]
            .rgba
            .clone();
        if expects_remap {
            assert_ne!(at_0, blue_rgba, "{id} turret remaps owner colour");
        }
        if bank.buildings[id].as_ref().unwrap().construction.is_some() {
            let buildup = bank
                .get_building(
                    id,
                    red,
                    BuildingAnimation {
                        construction: Some(0),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(
                buildup.turret_index, None,
                "{id} hides turret during buildup"
            );
        }
    }
    assert!(
        crate::voxels::VoxelModel::load_building_turret(&bank.vfs, "GTGCANTUR", "GTGCAN")
            .expect("GTGCAN turret")
            .has_attachments()
    );
}
