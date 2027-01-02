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
        ground_pal: Palette::parse(&palette).unwrap(),
        infantry: Default::default(),
        passenger_art: Default::default(),
        charge_art: Default::default(),
        cache: Default::default(),
        voxels: Default::default(),
        buildings: Default::default(),
        building_order: Default::default(),
        wall_files: Default::default(),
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

/// Where the middle of an authored gun must land for one heading. Heading 0
/// is one cell towards -Y, headings run clockwise, a cell is 30 * sqrt(2)
/// model units wide and draws 30 pixels across and 15 down.
fn gun_middle(heading: u8, forward: f32, up: f32) -> (f32, f32) {
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    let (dx, dy) = match heading {
        0 => (0., -1.),
        32 => (diagonal, -diagonal),
        64 => (1., 0.),
        96 => (diagonal, diagonal),
        128 => (0., 1.),
        160 => (-diagonal, diagonal),
        192 => (-1., 0.),
        224 => (-diagonal, -diagonal),
        other => panic!("no worked direction for {other}"),
    };
    let cells = forward / (30. * std::f32::consts::SQRT_2);
    (
        (dx - dy) * 30. * cells,
        (dx + dy) * 15. * cells - up * 3f32.sqrt() / 2.,
    )
}

fn middle(points: impl Iterator<Item = (usize, usize)>) -> (f32, f32) {
    let (mut x, mut y, mut n) = (0., 0., 0.);
    for (px, py) in points {
        x += px as f32 + 0.5;
        y += py as f32 + 0.5;
        n += 1.;
    }
    assert!(n > 20., "only {n} gun pixels");
    (x / n, y / n)
}

const GUN_RULES: &str = "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=GUNTUR\n\
     TurretAnimIsVoxel=yes\nTurretAnimX=6\nTurretAnimY=-4\n";

#[test]
fn building_turret_and_barrel_point_along_the_firing_heading() {
    // The turret is a small block and the barrel reaches 44 units forward, so
    // the drawing's middle moves with the barrel.
    let mut bank = turret_bank(
        GUN_RULES,
        "",
        vec![
            ("GUNTUR.VXL".into(), bar_vxl(-1., 2, 0., 18)),
            ("GUNTURBARL.VXL".into(), bar_vxl(4., 40, 0., 42)),
        ],
    );
    for facing in (0..=255u8).step_by(32) {
        let sprites = bank
            .get_building(
                "GUNSITE",
                [220, 30, 30],
                BuildingAnimation {
                    turret_facing: facing,
                    ..Default::default()
                },
            )
            .unwrap();
        let s = sprites.layers[sprites.turret_index.unwrap()];
        let got = middle(
            (0..s.h as usize)
                .flat_map(|y| (0..s.w as usize).map(move |x| (x, y)))
                .filter(|(x, y)| s.rgba[(y * s.w as usize + x) * 4 + 3] == 255),
        );
        let got = (got.0 - s.ax as f32, got.1 - s.ay as f32);
        // The block at the origin is a few of the pixels: allow the middle to
        // sit up to two short of the barrel's own.
        let (x, y) = gun_middle(facing, 24., 1.5);
        let want = (6. + x, -15. - 4. + y);
        assert!(
            (got.0 - want.0).abs() < 2.5 && (got.1 - want.1).abs() < 2.5,
            "heading {facing}: drawn {got:?}, expected {want:?}"
        );
    }
}

#[test]
fn static_map_preview_draws_building_turrets_at_their_placed_heading() {
    let mut pal = vec![0u8; 768];
    pal[13 * 3..13 * 3 + 3].copy_from_slice(&[10, 14, 8]);
    pal[42 * 3..42 * 3 + 3].copy_from_slice(&[60, 60, 10]);
    pal[50 * 3..50 * 3 + 3].copy_from_slice(&[30, 30, 30]);
    let mut tile = Vec::new();
    for v in [1u32, 1, 60, 30, 20] {
        tile.extend(v.to_le_bytes());
    }
    tile.extend([0; 52]);
    tile[61] = 13;
    tile.extend([1; 900]);
    let render = |heading: u8, gun: Option<Vec<u8>>, art: &str| {
        let mut files = vec![
            (
                "RULESMD.INI".into(),
                format!("[BuildingTypes]\n0=GUNSITE\n{GUN_RULES}").into_bytes(),
            ),
            (
                "ARTMD.INI".into(),
                format!("[GUNSITE]\nFoundation=1x1\n{art}").into_bytes(),
            ),
            (
                "TEMPERATMD.INI".into(),
                b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
            ),
            ("CLEAR01.TEM".into(), tile.clone()),
            ("ISOTEM.PAL".into(), pal.clone()),
            ("UNITTEM.PAL".into(), pal.clone()),
            ("GUNSITE.SHP".into(), shp_sheet(2, 50)),
        ];
        files.extend(gun.map(|gun| ("GUNTUR.VXL".to_owned(), gun)));
        let mut map = yr_formats::MapFile::parse(&format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,16,16\nLocalSize=0,0,16,16\n\
             [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n\
             0=Neutral,GUNSITE,256,12,12,{heading},None,0,0,1,0,0,None,None,None,0,0\n"
        ))
        .unwrap();
        for (x, y) in (8..=16).flat_map(|x| (8..=16).map(move |y| (x, y))) {
            map.tiles.push(yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            });
        }
        crate::render_parsed_map_with_cancel(
            &mut AssetFs::from_files(files),
            &map,
            "GUN.MAP",
            1,
            crate::MapLayers::Full,
            &|| false,
        )
        .unwrap()
    };
    let gun = || Some(bar_vxl(4., 40, 0., 42));
    let bare = render(0, None, "NewTheater=yes\n");
    let changed = |other: &crate::RenderedMap| -> Vec<(usize, usize)> {
        assert_eq!(
            (other.width, other.height, other.origin_x, other.origin_y),
            (bare.width, bare.height, bare.origin_x, bare.origin_y)
        );
        (bare.rgba.as_chunks::<4>().0.iter())
            .zip(other.rgba.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| (i % bare.width as usize, i / bare.width as usize))
            .collect()
    };
    for heading in (0..=255u8).step_by(32) {
        let (x, y) = middle(changed(&render(heading, gun(), "NewTheater=yes\n")).into_iter());
        // Cell 12,12 has its top vertex at pixel (0, 24 * 15) of the map.
        let got = (x + bare.origin_x as f32, y + bare.origin_y as f32 - 360.);
        let (x, y) = gun_middle(heading, 24., 1.5);
        let want = (6. + x, -4. + y);
        assert!(
            (got.0 - want.0).abs() < 1.5 && (got.1 - want.1).abs() < 1.5,
            "heading {heading}: drawn {got:?}, expected {want:?}"
        );
    }
    // Without `NewTheater=yes` the turret is not drawn at all.
    for art in ["NewTheater=no\n", ""] {
        assert_eq!(changed(&render(64, gun(), art)), [], "{art:?}");
    }
    assert_eq!(
        changed(&render(64, Some(b"bad".to_vec()), "NewTheater=yes\n")),
        []
    );
}

#[test]
fn building_turret_mount_needs_a_model_that_draws() {
    let mount = |art: &str, extra: &str, files: Vec<(String, Vec<u8>)>| {
        let rules = Rules::load(
            &IniFile::parse(&format!("[BuildingTypes]\n0=GUNSITE\n{GUN_RULES}{extra}")),
            &IniFile::parse(&format!("[GUNSITE]\n{art}")),
        );
        crate::building_turret_mount(
            &AssetFs::from_files(files),
            rules.techno("GUNSITE").unwrap(),
        )
    };
    let gun = || vec![("GUNTUR.VXL".to_owned(), bar_vxl(4., 10, 0., 42))];
    let one = "Foundation=1x1\nNewTheater=yes\n";
    // Half a cell above the first cell, plus the authored (6, -4).
    assert_eq!(mount(one, "", gun()), Some((6., -19.)));
    // The centre of a 4x3 footprint is 15 across and 37.5 below that cell.
    assert_eq!(
        mount("Foundation=4x3\nNewTheater=yes\n", "", gun()),
        Some((-9., -56.5))
    );
    // Nothing is drawn, so the shot keeps leaving from the centre.
    assert_eq!(mount("Foundation=1x1\n", "", gun()), None);
    assert_eq!(mount(one, "", Vec::new()), None);
    let broken = vec![("GUNTUR.VXL".to_owned(), b"bad".to_vec())];
    assert_eq!(mount(one, "", broken), None);
}

#[test]
fn building_turret_tries_the_next_barrel_file_when_one_is_too_big() {
    let rules =
        "[GUNSITE]\nStrength=400\nTurret=yes\nTurretAnim=CANNONTUR\nTurretAnimIsVoxel=yes\n";
    let turret = || ("CANNONTUR.VXL".to_owned(), bar_vxl(-4., 8, 4., 18));
    let barrel = |name: &str| (name.to_owned(), bar_vxl(4., 18, 4., 42));
    let draw = |files| {
        turret_bank(rules, "", files)
            .get_building("GUNSITE", [220, 30, 30], BuildingAnimation::default())
            .unwrap()
            .layers[1]
            .rgba
            .clone()
    };
    let wanted = draw(vec![turret(), barrel("CANNONTURBARL.VXL")]);
    assert_ne!(wanted, draw(vec![turret()]));
    let huge = box_vxl([400., 400., 0.], [410., 410., 10.], [1, 1, 1], 42);
    for next in ["CANNONBARL.VXL", "GUNSITEBARL.VXL"] {
        for unusable in [huge.clone(), b"corrupt".to_vec()] {
            let files = vec![
                turret(),
                ("CANNONTURBARL.VXL".into(), unusable),
                barrel(next),
            ];
            assert_eq!(draw(files), wanted, "{next}");
        }
    }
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

#[test]
fn retail_firing_points_start_on_the_drawn_gun() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    // The farthest a shot may start from the nearest pixel the turret draws,
    // and the least it was off at worst when shots left the centre instead.
    for (id, on, centre) in [
        ("NALASR", 2.5, 0.),
        ("NASAM", 1., 9.),
        ("GTGCAN", 1., 0.),
        ("NAFLAK", 1., 3.5),
        ("YAGGUN", 3.5, 0.),
        ("YAREFN", 1., 28.),
        ("CAOUTP", 1., 50.),
    ] {
        let techno = bank.rules.techno(id).unwrap().clone();
        let point: Vec<i16> = bank
            .art_ini
            .value(&techno.image, "PrimaryFireFLH")
            .and_then(|v| v.split(';').next())
            .unwrap()
            .split(',')
            .map(|n| n.trim().parse().unwrap())
            .collect();
        let mount = crate::building_turret_mount(&bank.vfs, &techno).unwrap();
        let (w, h) = techno.art.unwrap().foundation.unwrap();
        // Sprites are placed from the first cell, shots from the middle.
        let middle = (
            (f32::from(w) - f32::from(h)) * 15.,
            (f32::from(w) + f32::from(h) - 2.) * 7.5,
        );
        let mut worst = [0f32; 2];
        for facing in (0..=255u8).step_by(16) {
            let animation = BuildingAnimation {
                turret_facing: facing,
                ..Default::default()
            };
            let sprites = bank.get_building(id, [220, 30, 30], animation).unwrap();
            let s = sprites.layers[sprites.turret_index.unwrap()];
            let (px, py) = crate::firing_offset(facing, [point[0], point[1], point[2]]);
            for (worst, (mx, my)) in worst.iter_mut().zip([mount, (0., 0.)]) {
                let (fx, fy) = (middle.0 + mx + px, middle.1 + my + py);
                let nearest = (0..s.h as i32)
                    .flat_map(|y| (0..s.w as i32).map(move |x| (x, y)))
                    .filter(|&(x, y)| s.rgba[((y * s.w as i32 + x) * 4 + 3) as usize] == 255)
                    .map(|(x, y)| {
                        let (x, y) = ((x - s.ax) as f32 + 0.5, (y - s.ay) as f32 + 0.5);
                        (x - fx).hypot(y - fy)
                    })
                    .fold(f32::MAX, f32::min);
                *worst = worst.max(nearest);
            }
        }
        println!("{id}: {:.1} from the gun, {:.1} before", worst[0], worst[1]);
        assert!(worst[0] <= on && worst[1] >= centre, "{id}: {worst:?}");
    }
}

fn aimed_at(facing: u8) -> BuildingAnimation {
    BuildingAnimation {
        turret_facing: facing,
        ..Default::default()
    }
}

#[test]
fn a_turning_gun_builds_the_picture_of_each_heading_once() {
    let files = vec![
        ("GUNTUR.VXL".into(), bar_vxl(-1., 2, 0., 18)),
        ("GUNTURBARL.VXL".into(), bar_vxl(4., 40, 0., 42)),
    ];
    let mut bank = turret_bank(GUN_RULES, "", files);
    let red = [220, 30, 30];
    let mut drawn = Vec::new();
    for pass in 0..3 {
        for facing in 0..=255u8 {
            let sprites = bank.get_building("GUNSITE", red, aimed_at(facing)).unwrap();
            // The same allocation comes back while the picture is kept.
            let picture = sprites.layers[sprites.turret_index.unwrap()].rgba.as_ptr();
            if pass == 0 {
                drawn.push(picture);
            }
            assert_eq!(picture, drawn[usize::from(facing)], "{pass} {facing}");
        }
        assert_eq!(bank.turrets.len(), 256);
        assert_eq!(bank.voxels.len(), 1);
    }
}

#[test]
#[ignore = "manual timing of the installed guns; run in release"]
fn retail_gun_sweep_cost() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    for id in [
        "NALASR", "NASAM", "GTGCAN", "NAFLAK", "YAGGUN", "YAREFN", "CAOUTP",
    ] {
        bank.get_building(id, [220, 30, 30], Default::default())
            .unwrap();
        bank.turrets = Default::default();
        let mut time = [std::time::Duration::ZERO; 2];
        for time in &mut time {
            let start = std::time::Instant::now();
            for facing in 0..=255 {
                bank.get_building(id, [220, 30, 30], aimed_at(facing))
                    .unwrap();
            }
            *time = start.elapsed();
        }
        let [first, kept] = time.map(|t| t.as_secs_f64() * 1e6 / 256.);
        let bytes = bank.turrets.stats().1;
        println!("{id}: {first:.0} us new, {kept:.1} us kept, {bytes} bytes for 256 headings");
    }
}

/// Forty guns and a hundred tanks that all sweep, at four frames a tick for
/// 200 ticks. A moving gun is rounded to `grid`. With `drive` a
/// quarter of the hulls turn as well.
#[test]
#[ignore = "manual timing of the installed guns; run in release"]
fn retail_crowd_sweep_cost() {
    const FRAMES: usize = 800;
    let Some(dir) = install_dir() else {
        return;
    };
    let (red, blue) = ([220, 30, 30], [30, 30, 220]);
    let guns = ["NALASR", "NASAM", "GTGCAN", "NAFLAK", "YAGGUN", "GAPILL"];
    let tanks = ["HTNK", "MTNK", "LTNK", "APOC", "FV", "SREF", "YTNK", "HTK"];
    for (entries, grid, drive) in [
        (512, 1, false),
        (8_192, 1, false),
        (8_192, 4, false),
        (8_192, 1, true),
        (8_192, 4, true),
    ] {
        // Back and forth over a different arc for each gun.
        let exact = |n: usize, step: f64, frame: usize| {
            let arc = 40. + (n * 37 % 90) as f64;
            let way = (n * 53) as f64 + step * frame as f64 / 4.;
            (n * 71) as f64 + arc - (way % (2. * arc) - arc).abs()
        };
        let heading = |n: usize, step: f64, frame: usize| {
            ((exact(n, step, frame) / f64::from(grid)).round() * f64::from(grid)) as usize as u8
        };
        // The fastest of five runs leaves out what else the computer does.
        let mut times = vec![[f64::MAX; 2]; FRAMES];
        let mut kept = [0; 2];
        for _ in 0..5 {
            let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
            bank.turrets = DecodedCache::with_limits(entries, 128 << 20);
            bank.cache = DecodedCache::with_limits(entries, 128 << 20);
            for (frame, best) in times.iter_mut().enumerate() {
                let start = std::time::Instant::now();
                for n in 0..40 {
                    let step = [8., 6., 1., 6., 8., 8.][n % guns.len()];
                    let side = if n % 2 == 0 { red } else { blue };
                    bank.get_building(
                        guns[n % guns.len()],
                        side,
                        aimed_at(heading(n, step, frame)),
                    );
                }
                let middle = start.elapsed().as_secs_f64() * 1e3;
                for n in 0..100 {
                    let step = if n % 8 == 6 { 8. } else { 5. };
                    let side = if n % 2 == 0 { red } else { blue };
                    let unit = UnitAppearance {
                        kind: tanks[n % tanks.len()],
                        passenger: None,
                        empty_rack: false,
                        tilt: [0; 2],
                        shadow_tilt: [0; 2],
                        turret: Some(heading(n, step, frame)),
                        charge: None,
                    };
                    let hull = if drive && n % 4 == 0 {
                        heading(n + 7, 5., frame)
                    } else {
                        (n * 32) as u8
                    };
                    bank.get_unit_in_cell(unit, hull, side, Default::default(), 0, None);
                }
                let all = start.elapsed().as_secs_f64() * 1e3;
                *best = [best[0].min(middle), best[1].min(all - middle)];
            }
            kept = [bank.turrets.stats().1, bank.cache.stats().1].map(|bytes| bytes >> 10);
        }
        let mean = |part: usize| times.iter().map(|t| t[part]).sum::<f64>() / FRAMES as f64;
        let mut all: Vec<_> = times[1..].iter().map(|t| t[0] + t[1]).collect();
        all.sort_by(f64::total_cmp);
        println!(
            "{entries} entries, grid {grid}, drive {drive}: guns {:.2} ms, tanks {:.2} ms, \
             99th {:.2} ms, worst {:.2} ms, first {:.1} ms, {kept:?} KiB",
            mean(0),
            mean(1),
            all[FRAMES * 99 / 100],
            all[FRAMES - 2],
            times[0][0] + times[0][1]
        );
    }
}
