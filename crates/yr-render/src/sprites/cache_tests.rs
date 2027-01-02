use super::*;
use crate::retail_support::install_dir;

fn sheet(frames: u16) -> Vec<u8> {
    let count = frames * 2;
    let mut data = Vec::new();
    for n in [0u16, 2, 2, count] {
        data.extend(n.to_le_bytes());
    }
    for i in 0..count {
        for n in [0u16, 0, 2, 2] {
            data.extend(n.to_le_bytes());
        }
        for n in [1u32, 0, 0, 8 + u32::from(count) * 24 + u32::from(i) * 4] {
            data.extend(n.to_le_bytes());
        }
    }
    for i in 0..count {
        data.extend(if i < frames {
            [0, 16, 32, 33 + (i % 30) as u8]
        } else {
            [1, 0, 0, 0]
        });
    }
    data
}

fn bank() -> SpriteBank {
    let rules_ini = IniFile::parse("[BuildingTypes]\n0=BASE\n[BASE]\nStrength=100\n");
    let art_ini = IniFile::parse(
        "[BASE]\nFoundation=1x1\nActiveAnim=WORK\nBibShape=BIB\n\
         [WORK]\nRate=225\nLoopEnd=600\nShadow=yes\n",
    );
    let palette: Vec<_> = (0..768).map(|n| (n % 64) as u8).collect();
    SpriteBank {
        vfs: AssetFs::from_files(vec![
            ("BASE.SHP".into(), sheet(2)),
            ("BIB.SHP".into(), sheet(2)),
            ("WORK.SHP".into(), sheet(600)),
        ]),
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

fn signature(sprites: BuildingSprites<'_>) -> Vec<(u32, u32, i32, i32, Vec<u8>)> {
    sprites
        .bib
        .into_iter()
        .chain(sprites.layers)
        .map(|s| (s.w, s.h, s.ax, s.ay, s.rgba.clone()))
        .collect()
}

#[test]
fn building_light_cache_keeps_layers_separate_by_brightness() {
    let mut bank = bank();
    let map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
        [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=Neutral,LAMP,256,1,1,0\n\
        [LAMP]\nInvisibleInGame=yes\nLightVisibility=1024\nLightIntensity=0.5\n",
    )
    .unwrap();
    bank.lights = crate::lighting::ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
    let draw = |bank: &mut SpriteBank, cell| {
        let state = BuildingAnimation {
            cell: Some(cell),
            ..Default::default()
        };
        signature(bank.get_building("BASE", [60, 90, 230], state).unwrap())
    };
    let bright = draw(&mut bank, (1, 1));
    let dim = draw(&mut bank, (5, 1));
    assert_eq!(bright.len(), 3);
    for (a, b) in bright.iter().zip(&dim) {
        assert_ne!(&a.4[8..], &b.4[8..]);
        assert_eq!(&a.4[..4], &[0, 0, 0, SHADOW_ALPHA]);
        assert_eq!(&a.4[..4], &b.4[..4]);
    }
    assert_eq!(draw(&mut bank, (1, 1)), bright);
    let entries = bank.layers.len();
    assert_eq!(draw(&mut bank, (20, 4)), dim);
    assert_eq!(bank.layers.len(), entries);
}

#[test]
fn building_idle_layers_share_the_clock_but_yield_to_work() {
    let mut bank = bank();
    bank.art_ini = IniFile::parse(
        "[BASE]\nFoundation=1x1\nActiveAnim=RUN\nIdleAnim=REST\nIdleAnimDamaged=HURT\n\
         IdleAnimPowered=yes\nIdleAnimTwo=SIGN\nIdleAnimTwoDamaged=MISSING\n\
         ProductionAnim=WORK\nSpecialAnim=WORK\n\
         [RUN]\nImage=WORK\nLoopEnd=3\nRate=900\n\
         [REST]\nImage=WORK\nLoopStart=3\nLoopEnd=5\nRate=225\n\
         [HURT]\nImage=WORK\nLoopStart=5\nLoopEnd=7\nRate=450\n\
         [SIGN]\nImage=WORK\nLoopStart=7\nLoopEnd=10\nRate=450\n\
         [WORK]\nLoopStart=10\nLoopEnd=12\nRate=900\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let mut draw = |state| {
        let sprites = bank.get_building("BASE", [80, 160, 240], state).unwrap();
        // Each authored frame has a distinct final pixel.
        sprites.layers[1..]
            .iter()
            .map(|layer| layer.rgba.as_chunks::<4>().0[3])
            .collect::<Vec<_>>()
    };
    let idle = BuildingAnimation {
        powered: true,
        ..Default::default()
    };
    let start = draw(idle);
    assert_eq!(start.len(), 3, "active and both idle attachments");
    let later = BuildingAnimation { elapsed: 4, ..idle };
    let moved = draw(later);
    assert!(start.iter().zip(&moved).all(|(a, b)| a != b));
    let dark = draw(BuildingAnimation {
        powered: false,
        ..later
    });
    assert_eq!(dark, [moved[0], start[1], moved[2]]);
    let paused = draw(BuildingAnimation {
        elapsed: 8,
        powered_elapsed: Some(4),
        powered: false,
        ..idle
    });
    let clock = draw(BuildingAnimation { elapsed: 8, ..idle });
    assert_eq!(paused, [clock[0], moved[1], clock[2]]);
    let restored = draw(BuildingAnimation {
        elapsed: 9,
        powered_elapsed: Some(5),
        ..idle
    });
    assert_eq!(restored[1], moved[1]);
    let hurt = draw(BuildingAnimation {
        damaged: true,
        ..later
    });
    assert_ne!(moved[1], hurt[1]);
    assert_eq!(
        moved[2], hurt[2],
        "missing damaged sign uses the normal clip"
    );
    let busy = draw(BuildingAnimation {
        production: Some(1),
        ..later
    });
    assert_eq!(busy.len(), 2);
    assert_eq!(busy[0], moved[0]);
    assert_ne!(busy[1], moved[1]);
    assert_eq!(
        draw(BuildingAnimation {
            unloading: Some(1),
            ..later
        }),
        busy
    );
    assert_eq!(
        draw(BuildingAnimation {
            unloading: Some(2),
            ..later
        }),
        [moved[0]]
    );
    assert_eq!(
        draw(later),
        moved,
        "redrawing after work resumes the idle phase"
    );
    assert_eq!(
        draw(BuildingAnimation {
            elapsed: 24,
            ..idle
        }),
        start
    );
}

#[test]
fn wind_up_replaces_active_and_idle_for_its_length_and_uses_damaged_art() {
    let mut bank = bank();
    bank.art_ini = IniFile::parse(
        "[BASE]\nFoundation=1x1\n\
         ActiveAnim=ACT\nIdleAnim=IDL\n\
         SpecialAnim=CHG\nSpecialAnimDamaged=CHGD\n\
         IsAnimDelayedFire=yes\nDelayedFireDelay=6\n\
         [ACT]\nImage=WORK\nLoopStart=0\nLoopEnd=2\nRate=450\n\
         [IDL]\nImage=WORK\nLoopStart=2\nLoopEnd=4\nRate=450\n\
         [CHG]\nImage=WORK\nStart=4\nEnd=6\nRate=300\n\
         [CHGD]\nImage=WORK\nStart=7\nEnd=9\nRate=300\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let remap = [80, 160, 240];
    let mut draw = |state| {
        let sprites = bank.get_building("BASE", remap, state).unwrap();
        sprites.layers[1..]
            .iter()
            .map(|layer| layer.rgba.as_chunks::<4>().0[3])
            .collect::<Vec<_>>()
    };
    let rest = BuildingAnimation {
        powered: true,
        ..Default::default()
    };
    let at_rest = draw(rest);
    assert_eq!(at_rest.len(), 2, "active and idle layers at rest");
    // Rate=300 -> 3 ticks/frame, 3 frames (0..=2) -> 9 ticks total (ages 0..=8).
    let normal_start = draw(BuildingAnimation {
        wind_up: Some(0),
        ..rest
    });
    assert_eq!(normal_start.len(), 1, "active and idle replaced by special");
    assert_ne!(normal_start[0], at_rest[0]);
    let normal_end = draw(BuildingAnimation {
        wind_up: Some(8),
        ..rest
    });
    assert_eq!(normal_end.len(), 1);
    assert_ne!(normal_end[0], normal_start[0]);
    let damaged_start = draw(BuildingAnimation {
        wind_up: Some(0),
        damaged: true,
        ..rest
    });
    assert_eq!(damaged_start.len(), 1);
    assert_ne!(
        damaged_start[0], normal_start[0],
        "damaged uses SpecialAnimDamaged"
    );
    // At tick 9 the one-shot clip has finished, so active and idle return.
    assert_eq!(
        draw(BuildingAnimation {
            wind_up: Some(9),
            ..rest
        }),
        at_rest
    );
}

#[test]
fn garrison_body_tracks_occupancy_health_and_rubble_without_changing_the_bib() {
    let mut bank = bank();
    bank.rules_ini = IniFile::parse(
        "[BuildingTypes]\n0=CIV\n1=BUNKER\n2=SHORT\n3=BROKEN\n\
         [CIV]\nLeaveRubble=yes\n[BUNKER]\nTechLevel=1\nLeaveRubble=no\n[SHORT]\nStrength=20\n[BROKEN]\nStrength=20\n",
    );
    bank.art_ini = IniFile::parse(
        "[CIV]\nFoundation=1x1\nBibShape=BIB\nActiveAnim=LIGHT\nActiveAnimGarrisoned=FLAG\n\
         [BUNKER]\nFoundation=1x1\n[SHORT]\nFoundation=1x1\n[BROKEN]\nFoundation=1x1\n\
         [LIGHT]\nImage=BIB\nLoopEnd=1\n[FLAG]\nImage=BIB\nLoopStart=1\nLoopEnd=2\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let mut broken = sheet(3);
    broken[8 + 2 * 24 + 8] = 4;
    bank.vfs = AssetFs::from_files(vec![
        ("CIV.SHP".into(), sheet(4)),
        ("BUNKER.SHP".into(), sheet(4)),
        ("BIB.SHP".into(), sheet(2)),
        ("SHORT.SHP".into(), sheet(2)),
        ("BROKEN.SHP".into(), broken),
    ]);
    let mut draw = |id, occupied: bool, damaged| {
        let sprites = bank
            .get_building(
                id,
                [50, 160, 230],
                BuildingAnimation {
                    garrison_owner: occupied.then_some(0),
                    damaged,
                    ..Default::default()
                },
            )
            .unwrap();
        sprites
            .bib
            .into_iter()
            .chain(sprites.layers)
            .map(|layer| layer.rgba.as_chunks::<4>().0[3])
            .collect::<Vec<_>>()
    };
    // Frame i has palette entry 33+i as its last pixel.
    let palette = Palette::parse(&(0..768).map(|n| (n % 64) as u8).collect::<Vec<_>>()).unwrap();
    let [empty, hurt, full, fourth] = [33, 34, 35, 36].map(|i| palette.rgba(i));
    assert_eq!(draw("CIV", false, false), [empty, empty, empty]);
    assert_eq!(draw("CIV", true, false), [empty, full, hurt]);
    assert_eq!(draw("CIV", true, true), [hurt, full, hurt]);
    assert_eq!(draw("CIV", false, true), [hurt, hurt, empty]);
    assert_eq!(draw("CIV", false, false), [empty, empty, empty]);
    assert_eq!(draw("BUNKER", true, true), [fourth]);
    assert_eq!(draw("BUNKER", true, false), [full]);
    for id in ["SHORT", "BROKEN"] {
        assert_eq!(draw(id, true, true), [hurt]);
        assert_eq!(draw(id, true, false), [empty]);
    }
}

#[test]
fn rubble_requires_a_configured_map_site_and_decodable_fourth_body() {
    let mut bank = bank();
    bank.rules_ini = IniFile::parse(
        "[BuildingTypes]\n0=CIV\n1=BUNKER\n2=SHORT\n3=BROKEN\n4=OTHER\n\
         [CIV]\nCanBeOccupied=yes\nLeaveRubble=yes\n\
         [BUNKER]\nTechLevel=1\nCanBeOccupied=yes\nLeaveRubble=yes\n\
         [SHORT]\nCanBeOccupied=yes\nLeaveRubble=yes\n\
         [BROKEN]\nCanBeOccupied=yes\nLeaveRubble=yes\n\
         [OTHER]\nCanBeOccupied=yes\nLeaveRubble=no\n",
    );
    bank.art_ini = IniFile::parse(
        "[CIV]\nFoundation=1x1\nBibShape=BIB\n[BUNKER]\nFoundation=1x1\n\
         [SHORT]\nFoundation=1x1\n[BROKEN]\nFoundation=1x1\n[OTHER]\nFoundation=1x1\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let mut broken = sheet(4);
    broken[8 + 3 * 24 + 8] = 4;
    bank.vfs = AssetFs::from_files(vec![
        ("CIV.SHP".into(), sheet(4)),
        ("BIB.SHP".into(), sheet(2)),
        ("BUNKER.SHP".into(), sheet(4)),
        ("SHORT.SHP".into(), sheet(3)),
        ("BROKEN.SHP".into(), broken),
        ("OTHER.SHP".into(), sheet(4)),
    ]);
    let color = [50, 160, 230];
    for id in ["CIV", "BUNKER", "SHORT", "BROKEN", "OTHER"] {
        bank.map_structures.insert(
            (id.into(), 2, 3),
            MapStructure {
                color,
                idle_extent: (1, 1),
            },
        );
    }
    let fourth = bank
        .decode_shp(
            "CIV.SHP",
            3,
            true,
            Some(color),
            crate::buildings::CANVAS_OFFSET,
            None,
            None,
            &bank.unit_pal,
        )
        .unwrap();
    assert!(bank.map_rubble("CIV", (2, 4)).is_none());
    for _ in 0..2 {
        assert_eq!(bank.map_rubble("civ", (2, 3)).unwrap().rgba, fourth.rgba);
        for id in ["BUNKER", "SHORT", "BROKEN", "OTHER"] {
            assert!(bank
                .get_building(id, color, BuildingAnimation::default())
                .is_some());
            assert!(bank.map_rubble(id, (2, 3)).is_none(), "{id}");
        }
    }
}

#[test]
fn a_crate_takes_the_ground_palette_and_a_wall_the_one_of_units() {
    let mut bank = bank();
    bank.art_ini = IniFile::parse("[BOX]\nTheater=yes\n");
    bank.vfs = AssetFs::from_files(vec![("BOX.TEM".into(), sheet(1))]);
    let ground: Vec<_> = (0..768).map(|n| (n % 61) as u8).collect();
    bank.ground_pal = Palette::parse(&ground).unwrap();
    let pixel = |s: &Sprite| s.rgba[12..16].to_vec();
    let centre = |s: &Sprite| (s.ax, s.ay);
    let wall = bank.wall_sprite("BOX", 0, (2, 3)).unwrap();
    let (wall, middle) = (pixel(wall), centre(wall));
    let (ground, unit) = (bank.ground_pal.rgba(33), bank.unit_pal.rgba(33));
    assert_ne!(ground, unit);
    assert_eq!(wall, unit);
    for _ in 0..2 {
        let found = bank.crate_sprite("box", (2, 3)).unwrap();
        assert_eq!(pixel(found), ground);
        assert_eq!(centre(found), middle);
        // The pixel without a body keeps the shadow.
        assert_eq!(found.rgba[3], SHADOW_ALPHA);
    }
    assert!(bank.crate_sprite("MISSING", (2, 3)).is_none());
}

#[test]
fn damaged_building_body_and_bib_fall_back_to_normal_frames() {
    let make_bank = |invalid_base: &[usize], invalid_bib: &[usize]| {
        let mut bank = bank();
        let state_sheet = |invalid: &[usize]| {
            let mut data = sheet(2);
            // Only the normal state casts a shadow in this fixture.
            data[8 + 4 * 24 + 3 * 4] = 0;
            for frame in invalid {
                // Invalidate the codec without changing the frame table.
                data[8 + frame * 24 + 8] = 4;
            }
            data
        };
        bank.vfs = AssetFs::from_files(vec![
            ("BASE.SHP".into(), state_sheet(invalid_base)),
            ("BIB.SHP".into(), state_sheet(invalid_bib)),
            ("WORK.SHP".into(), sheet(600)),
        ]);
        bank
    };
    let remap = [80, 160, 240];
    let damaged_state = BuildingAnimation {
        damaged: true,
        ..Default::default()
    };
    let mut intact = make_bank(&[], &[]);
    let normal = signature(
        intact
            .get_building("BASE", remap, Default::default())
            .unwrap(),
    );
    let damaged = signature(intact.get_building("BASE", remap, damaged_state).unwrap());
    assert_eq!(normal.len(), 3, "bib, body and active attachment");
    assert_eq!(damaged.len(), 3);
    assert_ne!(damaged[0], normal[0]);
    assert_ne!(damaged[1], normal[1]);
    assert_eq!(normal[0].4[3], SHADOW_ALPHA);
    assert_eq!(normal[1].4[3], SHADOW_ALPHA);
    assert_eq!(damaged[0].4[3], 0);
    assert_eq!(damaged[1].4[3], 0);

    for (invalid_base, invalid_bib) in [(true, false), (false, true), (true, true)] {
        let mut bank = make_bank(
            if invalid_base { &[1] } else { &[] },
            if invalid_bib { &[1] } else { &[] },
        );
        let mut expected = damaged.clone();
        if invalid_bib {
            expected[0] = normal[0].clone();
        }
        if invalid_base {
            expected[1] = normal[1].clone();
        }
        for _ in 0..2 {
            let sprites = bank
                .get_building("BASE", remap, damaged_state)
                .expect("a readable normal body keeps the building visible");
            assert_eq!(signature(sprites), expected);
        }
    }

    let mut unreadable = make_bank(&[0, 1], &[]);
    assert!(unreadable
        .get_building("BASE", remap, damaged_state)
        .is_none());
}

#[test]
fn damaged_building_overlays_fall_back_only_when_the_selected_frame_cannot_decode() {
    let mut bank = bank();
    let mut damaged = sheet(2);
    // Keep the frame table valid and make the second body frame undecodable.
    damaged[8 + 24 + 8] = 4;
    bank.vfs = AssetFs::from_files(vec![
        ("BASE.SHP".into(), sheet(2)),
        ("BIB.SHP".into(), sheet(2)),
        ("WORK.SHP".into(), sheet(5)),
        ("BROKEN.SHP".into(), damaged),
    ]);
    bank.art_ini = IniFile::parse(
        "[BASE]\nFoundation=1x1\nBibShape=BIB\n\
         ActiveAnim=WORK\nActiveAnimDamaged=BROKEN\n\
         ProductionAnim=WORK\nProductionAnimDamaged=BROKEN\n\
         SpecialAnim=WORK\nSpecialAnimDamaged=BROKEN\n\
         [WORK]\nLoopStart=2\nLoopEnd=5\nRate=225\nShadow=yes\n\
         [BROKEN]\nLoopEnd=2\nRate=225\nShadow=yes\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let remap = [80, 160, 240];
    let draw = |bank: &mut SpriteBank, ticks, damaged| {
        signature(
            bank.get_building(
                "BASE",
                remap,
                BuildingAnimation {
                    construction: None,
                    cell: None,
                    garrison_owner: None,
                    elapsed: ticks,
                    powered_elapsed: None,
                    production: Some(ticks),
                    unloading: Some(ticks),
                    wind_up: None,
                    bunker_walls: None,
                    damaged,
                    red_health: damaged,
                    powered: true,
                    shielded: false,
                    turret_facing: 0,
                    repair: None,
                },
            )
            .unwrap(),
        )
    };

    let working = draw(&mut bank, 0, true);
    let regular = draw(&mut bank, 0, false);
    assert_eq!(working.len(), 5);
    assert_ne!(
        working[2], regular[2],
        "working damaged frame takes priority"
    );
    assert!(working[2..].iter().all(|layer| *layer == working[2]));

    let normal_fallback = draw(&mut bank, 4, false);
    for _ in 0..2 {
        let fallback = draw(&mut bank, 4, true);
        assert_eq!(fallback.len(), 5, "all three attachments remain visible");
        assert_eq!(
            fallback[..2],
            working[..2],
            "damaged bib and body stay visible"
        );
        assert_eq!(fallback[2..], normal_fallback[2..]);
    }

    let finished = draw(&mut bank, 8, true);
    assert_eq!(finished.len(), 4, "ended special clip stays hidden");
    assert_eq!(
        finished[2..],
        working[2..4],
        "looping clips wrap to frame zero"
    );
    println!("Valid damaged pixels retained, three broken attachment frames fall back to normal pixels, and the one-shot clip ends on schedule.");
}

#[test]
fn building_definition_history_bounds_valid_and_missing_names_and_rebuilds_layers() {
    let mut bank = bank();
    let mut rules = String::from("[BuildingTypes]\n");
    for i in 0..300 {
        rules.push_str(&format!("{i}=TYPE{i}\n"));
    }
    for i in 0..300 {
        rules.push_str(&format!("[TYPE{i}]\nImage=BASE\nStrength=100\n"));
    }
    bank.rules_ini = IniFile::parse(&rules);
    bank.art_ini = IniFile::parse(
        "[BASE]\nFoundation=2x1\nActiveAnim=WORK\nActiveAnimPowered=yes\n\
         BibShape=BIB\nProductionAnim=WORK\nSpecialAnim=WORK\nUnderDoorAnim=BIB\n\
         [WORK]\nRate=225\nLoopEnd=600\nShadow=yes\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    let states = [
        BuildingAnimation {
            elapsed: 37,
            production: Some(12),
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: 51,
            damaged: true,
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: 65,
            unloading: Some(9),
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: u64::MAX,
            powered: false,
            ..Default::default()
        },
    ];
    let remap = [80, 160, 240];
    let expected: Vec<_> = states
        .iter()
        .map(|&state| {
            let result = signature(bank.get_building("TYPE0", remap, state).unwrap());
            assert!(result.len() >= 4, "bib, body, shell and active art");
            result
        })
        .collect();
    for i in 0..300 {
        assert!(bank
            .get_building(&format!("TYPE{i}"), remap, states[0])
            .is_some());
        assert!(
            bank.buildings.len() <= 128,
            "valid definition history at type {i}"
        );
        assert_eq!(bank.building_order.len(), bank.buildings.len());
    }
    assert!(!bank.buildings.contains_key("TYPE0"));
    assert_eq!(bank.buildings.len(), 128);
    for i in 0..300 {
        assert!(bank
            .get_building(&format!("MISSING{i}"), remap, states[0])
            .is_none());
        assert!(
            bank.buildings.len() <= 128,
            "negative definition history at name {i}"
        );
        assert_eq!(bank.building_order.len(), bank.buildings.len());
    }
    assert!(bank.buildings.values().all(Option::is_none));
    // Case-normalised hits, including negative hits, must not consume capacity
    // or refresh FIFO order. The oldest miss leaves on the next new request.
    for _ in 0..300 {
        assert!(bank.get_building("missing172", remap, states[0]).is_none());
    }
    assert_eq!(bank.buildings.len(), 128);
    bank.layers = Default::default();
    for (i, state) in states.into_iter().enumerate() {
        assert_eq!(
            signature(bank.get_building("type0", remap, state).unwrap()),
            expected[i]
        );
        assert_eq!(bank.buildings.len(), 128);
    }
    assert!(!bank.buildings.contains_key("MISSING172"));
    assert!(bank.buildings.contains_key("MISSING173"));
    assert_eq!(bank.building_order.len(), bank.buildings.len());
    println!("300 valid types and 300 missing names retain at most 128 building definitions; normal/damaged/production/unloading/unpowered layers reconstruct exactly.");
}

#[test]
fn building_layer_history_is_bounded_and_evicted_frames_rebuild() {
    let mut bank = bank();
    let animation = BuildingAnimation::default();
    let remap = [80, 160, 240];
    let initial = signature(bank.get_building("BASE", remap, animation).unwrap());
    assert_eq!(initial.len(), 3, "bib, body and working overlay");
    for color in [remap, [240, 80, 160]] {
        for tick in 0..600 {
            let drawn = signature(
                bank.get_building(
                    "BASE",
                    color,
                    BuildingAnimation {
                        elapsed: tick,
                        ..animation
                    },
                )
                .unwrap(),
            );
            assert_eq!(drawn.len(), 3, "current layers survive eviction");
            assert!(
                bank.layers.len() <= 512,
                "building history grows at tick {tick}"
            );
        }
    }
    assert_eq!(
        signature(bank.get_building("BASE", remap, animation).unwrap()),
        initial,
        "evicted body, shadow, remap and anchors reconstruct exactly"
    );
    println!("1,200 authored phase/remap requests stay within 512 entries; evicted layers reconstruct exactly.");
}

#[test]
fn building_request_protects_all_current_layers_under_entry_and_byte_pressure() {
    for cache in [
        DecodedCache::with_limits(3, 1024),
        DecodedCache::with_limits(512, 48),
    ] {
        let mut bank = bank();
        bank.layers = cache;
        let mut fresh = self::bank();
        for (tick, damaged, remap) in [
            (0, false, [80, 160, 240]),
            (1, false, [80, 160, 240]),
            (599, true, [240, 80, 160]),
            (1, false, [80, 160, 240]),
            (0, false, [80, 160, 240]),
        ] {
            let animation = BuildingAnimation {
                elapsed: tick,
                damaged,
                ..Default::default()
            };
            let expected = signature(fresh.get_building("BASE", remap, animation).unwrap());
            assert_eq!(
                signature(bank.get_building("BASE", remap, animation).unwrap()),
                expected
            );
            assert_eq!(bank.layers.len(), 3);
        }
    }
}

#[test]
fn oversized_building_working_set_keeps_base_and_retries_optional_art() {
    let mut bank = bank();
    let animation = BuildingAnimation::default();
    let remap = [80, 160, 240];
    let expected = signature(bank.get_building("BASE", remap, animation).unwrap());
    bank.layers = DecodedCache::with_limits(512, 32);
    let result = signature(bank.get_building("BASE", remap, animation).unwrap());
    assert_eq!(
        result,
        expected[1..],
        "base and first active layer have priority over bib"
    );
    assert_eq!(bank.layers.len(), 2);
    bank.buildings
        .get_mut("BASE")
        .unwrap()
        .as_mut()
        .unwrap()
        .active
        .clear();
    let result = signature(bank.get_building("BASE", remap, animation).unwrap());
    assert_eq!(
        result,
        expected[..2],
        "bib retries when the working set shrinks"
    );
    assert_eq!(bank.layers.len(), 2);
}

#[test]
fn retail_building_cache_churn_preserves_complete_layer_pixels() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let states = [
        BuildingAnimation {
            elapsed: 37,
            production: Some(12),
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: 51,
            damaged: true,
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: 65,
            unloading: Some(9),
            powered: true,
            ..Default::default()
        },
        BuildingAnimation {
            elapsed: u64::MAX,
            powered: false,
            ..Default::default()
        },
    ];
    let remap = [220, 30, 30];
    let requests: Vec<_> = ["GAWEAP", "GAREFN", "NACNST", "NAWEAP", "YACNST", "YAWEAP"]
        .into_iter()
        .flat_map(|kind| states.into_iter().map(move |state| (kind, state)))
        .collect();
    let expected: Vec<_> = requests
        .iter()
        .map(|&(kind, state)| signature(bank.get_building(kind, remap, state).unwrap()))
        .collect();
    for i in 0..300 {
        assert!(bank
            .get_building(&format!("MISSING{i}"), remap, states[0])
            .is_none());
        assert!(bank.buildings.len() <= 128);
        assert_eq!(bank.building_order.len(), bank.buildings.len());
    }
    assert!(bank.buildings.values().all(Option::is_none));
    let mut peak = (0, 0);
    for color in 0..600 {
        let color = [color as u8, (color / 256) as u8, 100];
        assert!(bank.get_building("GACNST", color, states[0]).is_some());
        let (entries, bytes, order) = bank.layers.stats();
        assert!(entries <= 512);
        assert!(bytes <= 128 * 1024 * 1024);
        assert_eq!(entries, order);
        peak = (peak.0.max(entries), peak.1.max(bytes));
    }
    let output = std::env::var_os("OPENYR_BUILDING_CACHE_PROOF").map(std::path::PathBuf::from);
    if let Some(out) = &output {
        std::fs::create_dir_all(out).unwrap();
    }
    for (index, &(kind, state)) in requests.iter().enumerate() {
        let rebuilt = signature(bank.get_building(kind, remap, state).unwrap());
        assert_eq!(rebuilt, expected[index], "{kind}, request {index}");
        if let Some(out) = &output {
            // One factory's complete body/bib/shell/active/production set.
            if index == 0 {
                for (phase, layers) in [("cold", &expected[index]), ("rebuilt", &rebuilt)] {
                    for (layer, (w, h, _, _, rgba)) in layers.iter().enumerate() {
                        std::fs::write(
                            out.join(format!("{phase}-{kind}-layer-{layer}.png")),
                            crate::png::encode_rgba(*w, *h, rgba),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    println!("300 missing names evict all retail definitions within 128 records; 600 retail color requests: peak {} entries, {} RGBA bytes; 24 complete factory/refinery/yard requests rebuild exactly (normal, damaged, production, unloading and unpowered).", peak.0, peak.1);
}

#[test]
fn unit_sprite_byte_budget_bounds_valid_sparse_canvases() {
    let mut bank = bank();
    let rules = IniFile::parse("[InfantryTypes]\n0=UNIT\n[UNIT]\nStrength=100\n");
    bank.rules = Rules::load(&rules, &IniFile::parse(""));
    let mut data = sheet(1);
    // A small legal body and shadow inside a larger transparent canvas.
    data[2..6].copy_from_slice(&[0, 4, 0, 4]);
    bank.vfs = AssetFs::from_files(vec![("UNIT.SHP".into(), data)]);
    let mut peak = 0;
    for color in 0..34 {
        let sprite = bank.get("UNIT", 0, [color, 120, 200]).unwrap();
        assert_eq!((sprite.w, sprite.h), (1024, 1024));
        let (entries, bytes, order) = bank.cache.stats();
        assert_eq!(entries, order);
        peak = peak.max(bytes);
        assert!(
            bytes <= 128 * 1024 * 1024,
            "unit cache retains {bytes} bytes at remap {color}"
        );
    }
    println!("34 valid sparse 1024x1024 unit canvases retain at most {peak} RGBA bytes.");
}

fn unit_signature(s: &Sprite) -> (u32, u32, i32, i32, Vec<u8>) {
    (s.w, s.h, s.ax, s.ay, s.rgba.clone())
}

fn authored_unit_bank() -> SpriteBank {
    let mut bank = bank();
    bank.rules_ini = IniFile::parse("[InfantryTypes]\n0=UNIT\n[UNIT]\nStrength=100\n");
    bank.art_ini = IniFile::parse(
        "[UNIT]\nSequence=SEQ\n[SEQ]\nReady=0,1,1\nWalk=8,6,6\n\
         FireUp=164,6,6\nIdle1=56,15,0,S\nIdle2=71,15,0,E\n",
    );
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    bank.vfs = AssetFs::from_files(vec![("UNIT.SHP".into(), sheet(220))]);
    bank.infantry =
        load_infantry_sequences(&bank.vfs, &bank.rules, &bank.art_ini, &|| false).unwrap();
    assert!(bank.infantry.contains_key("UNIT"));
    bank
}

#[test]
fn unit_cache_pressure_preserves_frames_shadows_remaps_and_missing_art_bounds() {
    let mut bank = authored_unit_bank();
    let mut fresh = authored_unit_bank();
    bank.cache = DecodedCache::with_limits(512, 48);
    let actions = [
        InfantryAnimation::default(),
        InfantryAnimation {
            stance: None,
            moving: true,
            elapsed: 7,
            since_shot: None,
            since_cheer: None,
        },
        InfantryAnimation {
            stance: None,
            moving: false,
            elapsed: 9,
            since_shot: Some(5),
            since_cheer: None,
        },
        InfantryAnimation {
            stance: None,
            moving: false,
            elapsed: IDLE_WAIT_TICKS + 5,
            since_shot: None,
            since_cheer: None,
        },
    ];
    let initial = unit_signature(bank.get("UNIT", 0, [80, 160, 240]).unwrap());
    for remap in [[80, 160, 240], [240, 80, 160]] {
        for facing in (0..=224).step_by(32) {
            for action in actions {
                let expected =
                    unit_signature(fresh.get_animated("UNIT", facing, remap, action).unwrap());
                let actual =
                    unit_signature(bank.get_animated("UNIT", facing, remap, action).unwrap());
                assert_eq!(actual, expected);
                assert_eq!(&actual.4[..4], &[0, 0, 0, SHADOW_ALPHA]);
                let (entries, bytes, order) = bank.cache.stats();
                assert!(entries <= 3 && bytes <= 48);
                assert_eq!(entries, order);
            }
        }
    }
    assert_eq!(
        unit_signature(bank.get("UNIT", 0, [80, 160, 240]).unwrap()),
        initial
    );
    for color in 0..600 {
        assert!(bank
            .get("MISSING", 0, [color as u8, (color / 256) as u8, 0])
            .is_none());
        let (entries, bytes, order) = bank.cache.stats();
        assert!(entries <= 512 && bytes <= 48);
        assert_eq!(entries, order);
    }
    assert_eq!(bank.cache.stats(), (512, 0, 512));
    assert_eq!(
        unit_signature(bank.get("UNIT", 0, [80, 160, 240]).unwrap()),
        initial
    );
    println!("64 authored action/facing/remap requests retain exact body/shadow/anchor pixels under a 48-byte budget; 600 missing-art requests stay bounded and valid art rebuilds.");
}

#[test]
fn retail_unit_byte_pressure_rebuilds_infantry_and_voxel_poses_exactly() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let actions = [
        InfantryAnimation::default(),
        InfantryAnimation {
            stance: None,
            moving: true,
            elapsed: 7,
            since_shot: None,
            since_cheer: None,
        },
        InfantryAnimation {
            stance: None,
            moving: false,
            elapsed: 9,
            since_shot: Some(5),
            since_cheer: None,
        },
    ];
    let mut cases = Vec::new();
    for kind in ["E1", "GGI", "ENGINEER", "MTNK", "HARV", "SHAD"] {
        for facing in (0..=224).step_by(32) {
            for (index, action) in actions.into_iter().enumerate() {
                let tick = index as u64 * 2;
                let remap = [80, 160, 240];
                let expected = unit_signature(
                    bank.get_animated_at(kind, facing, remap, action, tick)
                        .unwrap(),
                );
                cases.push((kind, facing, remap, action, tick, expected));
            }
        }
    }
    // Retain at most two of the largest observed canvases. This exercises
    // actual byte eviction long before the normal 512-entry limit.
    let budget = cases.iter().map(|c| c.5 .4.len()).max().unwrap() * 2;
    bank.cache = DecodedCache::with_limits(512, budget);
    bank.voxels = Default::default();
    bank.voxels.limits(1, usize::MAX);
    let output = std::env::var_os("OPENYR_UNIT_CACHE_PROOF").map(std::path::PathBuf::from);
    if let Some(out) = &output {
        std::fs::create_dir_all(out).unwrap();
    }
    let mut peak = (0, 0);
    for pass in 0..2 {
        for (index, (kind, facing, remap, action, tick, expected)) in cases.iter().enumerate() {
            let actual = unit_signature(
                bank.get_animated_at(kind, *facing, *remap, *action, *tick)
                    .unwrap(),
            );
            assert_eq!(
                &actual, expected,
                "{kind}, facing {facing}, tick {tick}, pass {pass}"
            );
            assert!(bank.voxels.len() <= 1);
            let (entries, bytes, order) = bank.cache.stats();
            assert!(entries <= 512 && bytes <= budget);
            assert_eq!(entries, order);
            peak = (peak.0.max(entries), peak.1.max(bytes));
            if let Some(out) = &output {
                if index % 24 == 1 && pass == 1 {
                    for (phase, sprite) in [("cold", expected), ("rebuilt", &actual)] {
                        std::fs::write(
                            out.join(format!("{phase}-{kind}-t{tick:03}.png")),
                            crate::png::encode_rgba(sprite.0, sprite.1, &sprite.4),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    assert!(
        peak.0 < cases.len(),
        "the full cohort did not remain cached"
    );
    println!("{} retail infantry/tank/harvester/rotor requests repeated twice: peak {} entries, {} RGBA bytes within {budget}; all frames, remaps, shadows and anchors rebuild exactly.", cases.len(), peak.0, peak.1);
}

fn voxel() -> Vec<u8> {
    // One column containing one opaque voxel, with identity limb transform.
    let mut bytes = b"Voxel Animation\0".to_vec();
    for n in [1u32, 1, 1, 13] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend([16, 31]);
    bytes.extend([0; 768]);
    bytes.extend(b"body\0\0\0\0\0\0\0\0\0\0\0\0");
    bytes.extend([0; 12]);
    for n in [0u32, 4] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend([0, 1, 42, 0, 1]);
    for n in [0u32, 4, 8] {
        bytes.extend(n.to_le_bytes());
    }
    for n in [
        1f32, 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -2., -2., -2., 2., 2., 2.,
    ] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend([1, 1, 1, 4]);
    bytes
}

fn hva() -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(b"body\0\0\0\0\0\0\0\0\0\0\0\0");
    for shift in [0f32, 3.] {
        for n in [1f32, 0., 0., shift, 0., 1., 0., 0., 0., 0., 1., 0.] {
            bytes.extend(n.to_le_bytes());
        }
    }
    bytes
}

fn voxel_bank() -> SpriteBank {
    let mut bank = bank();
    let mut rules = String::from("[VehicleTypes]\n");
    for i in 0..300 {
        rules.push_str(&format!("{i}=TYPE{i}\n{}=BAD{i}\n", i + 300));
    }
    for i in 0..300 {
        rules.push_str(&format!(
            "[TYPE{i}]\nImage=MODEL{i}\nStrength=100\n[BAD{i}]\nImage=BROKEN{i}\n"
        ));
    }
    let mut art = String::new();
    let mut files = Vec::new();
    for i in 0..300 {
        art.push_str(&format!("[MODEL{i}]\nVoxel=yes\n[BROKEN{i}]\nVoxel=yes\n"));
        files.push((format!("MODEL{i}.VXL"), voxel()));
        files.push((format!("MODEL{i}.HVA"), hva()));
        files.push((format!("MODEL{i}TUR.VXL"), voxel()));
        if i % 2 == 0 {
            files.push((format!("BROKEN{i}.VXL"), vec![0; 17]));
        }
    }
    bank.rules_ini = IniFile::parse(&rules);
    bank.art_ini = IniFile::parse(&art);
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    bank.vfs = AssetFs::from_files(files);
    bank
}

#[test]
fn unit_model_history_bounds_valid_missing_and_malformed_sources() {
    let mut bank = voxel_bank();
    let mut fresh = voxel_bank();
    let remap = [80, 160, 240];
    let expected = unit_signature(
        fresh
            .get_animated_at("TYPE0", 0, remap, Default::default(), 2)
            .unwrap(),
    );
    for i in 0..300 {
        assert!(bank.get(&format!("TYPE{i}"), 0, remap).is_some());
        assert!(bank.voxels.len() <= 128);
        let (entries, bytes, order) = bank.voxels.stats();
        assert_eq!(entries, order);
        assert!(bytes <= 128 * 1024 * 1024);
    }
    assert!(!bank
        .voxels
        .contains_key(&("TYPE0".into(), Default::default())));
    assert!(bank.get("type172", 0, remap).is_some());
    assert!(bank.get("TYPE172", 0, remap).is_some());
    assert!(!bank
        .voxels
        .contains_key(&("TYPE0".into(), Default::default())));
    for i in 0..300 {
        assert!(bank.get(&format!("BAD{i}"), 0, remap).is_none());
        assert_eq!(bank.voxels.len(), 128);
    }
    assert_eq!(bank.voxels.stats(), (128, 0, 128));
    bank.cache = Default::default();
    assert_eq!(
        unit_signature(
            bank.get_animated_at("TYPE0", 0, remap, Default::default(), 2)
                .unwrap()
        ),
        expected
    );
    println!("300 valid body/turret models and 300 malformed/missing sources stay within 128 records; evicted art reconstructs exactly.");
}

#[test]
fn unit_model_byte_pressure_and_oversized_requests_preserve_exact_poses() {
    let mut bank = voxel_bank();
    let mut fresh = voxel_bank();
    let bytes = crate::voxels::VoxelModel::load(&bank.vfs, "MODEL0")
        .unwrap()
        .retained_bytes();
    assert!(bytes > 0);
    bank.voxels.limits(128, bytes * 2);
    for i in 0..12 {
        assert!(bank.get(&format!("TYPE{i}"), 0, [80, 160, 240]).is_some());
        let (entries, retained, order) = bank.voxels.stats();
        assert_eq!(entries, order);
        assert!(entries <= 2 && retained <= bytes * 2);
    }
    assert!(!bank
        .voxels
        .contains_key(&("TYPE0".into(), Default::default())));
    for oversized in [false, true] {
        if oversized {
            bank.voxels = Default::default();
            bank.voxels.limits(128, bytes - 1);
        }
        for tick in [0, 2, 4, u64::MAX] {
            for facing in (0..=224).step_by(32) {
                for remap in [[80, 160, 240], [240, 80, 160]] {
                    bank.cache = Default::default();
                    let expected = unit_signature(
                        fresh
                            .get_animated_at("TYPE0", facing, remap, Default::default(), tick)
                            .unwrap(),
                    );
                    let actual = unit_signature(
                        bank.get_animated_at("type0", facing, remap, Default::default(), tick)
                            .unwrap(),
                    );
                    assert_eq!(actual, expected);
                    if oversized {
                        assert_eq!(bank.voxels.stats(), (0, 0, 0));
                    }
                }
            }
        }
    }
    println!("128 facing/pose/remap comparisons preserve complete RGBA and anchors under byte eviction and transient oversized-model requests.");
}

#[test]
fn vehicle_light_cache_uses_brightness_instead_of_position() {
    let mut bank = bank();
    let map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
         [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n[Structures]\n0=Neutral,LAMP,256,8,8,0\n\
         [LAMP]\nInvisibleInGame=yes\nLightVisibility=1024\nLightIntensity=.5\n\
         [AudioVisual]\nExtraUnitLight=.2\n",
    )
    .unwrap();
    bank.rules_ini =
        IniFile::parse("[VehicleTypes]\n0=CAR\n1=BUS\n[CAR]\nStrength=100\n[BUS]\nStrength=100\n");
    bank.art_ini = IniFile::parse("[CAR]\nVoxel=yes\n[BUS]\n");
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    bank.vfs = AssetFs::from_files(vec![
        ("CAR.VXL".into(), voxel()),
        ("BUS.SHP".into(), sheet(8)),
    ]);
    bank.unit_pal.entries[42] = (30, 23, 17);
    bank.lights = crate::lighting::ObjectLights::for_map(&map, &map.ini, &|| false).unwrap();
    for id in ["CAR", "BUS"] {
        let draw = |bank: &mut SpriteBank, cell| {
            unit_signature(
                bank.get_animated_in_cell(id, 0, [145, 30, 40], Default::default(), 0, Some(cell))
                    .unwrap(),
            )
        };
        let count = bank.cache.len();
        let bright = draw(&mut bank, (8, 7));
        let dim = draw(&mut bank, (8, 12));
        assert_ne!(bright, dim);
        assert_eq!(bright, draw(&mut bank, (8, 9)));
        assert_eq!(dim, draw(&mut bank, (24, 21)));
        assert_eq!(bright, draw(&mut bank, (8, 7)));
        assert_eq!(bank.cache.len(), count + 2);
    }
}

#[test]
fn engineer_flag_uses_a_full_colour_loop_only_for_an_explicit_unshadowed_clip() {
    let mut b = bank();
    let mut flag = sheet(2);
    // Replace both shadow masks with unique, opaque frames.
    let n = flag.len();
    flag[n - 8..].copy_from_slice(&[16, 0, 0, 0, 0, 0, 16, 0]);
    b.vfs = AssetFs::from_files(vec![
        ("BASE.SHP".into(), sheet(2)),
        ("FLAG.SHP".into(), flag),
    ]);
    b.art_ini=IniFile::parse("[BASE]\nFoundation=1x1\nActiveAnim=FLAG\nActiveAnimTwo=PAIRED\nActiveAnimThree=INVALID\nActiveAnimFour=SHORT\n\
        [FLAG]\nLoopEnd=4\n[PAIRED]\nImage=FLAG\nLoopEnd=4\nShadow=yes\n[INVALID]\nImage=FLAG\nLoopEnd=5\n[SHORT]\nImage=FLAG\nLoopEnd=3\n");
    let draw = |b: &mut SpriteBank, elapsed| {
        let frame = b
            .get_building(
                "BASE",
                [230, 46, 78],
                BuildingAnimation {
                    elapsed,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(frame.layers.len(), 2);
        frame.layers[1]
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| c[3])
            .collect::<Vec<_>>()
    };
    assert_eq!(draw(&mut b, 2), [255, 0, 0, 0]);
    assert_eq!(draw(&mut b, 3), [0, 0, 255, 0]);
    assert_eq!(draw(&mut b, 4), draw(&mut b, 0));
}

#[test]
fn retail_engineer_oil_flag_loops_while_the_shed_changes_colour() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    let gray = [150; 3];
    let team = [240, 200, 55];
    let delay = crate::anim_clock::frame_delay(Some("300")).unwrap().get();
    let draw = |bank: &mut SpriteBank, phase, color| {
        let drawn = bank
            .get_building(
                "CAOILD",
                color,
                BuildingAnimation {
                    elapsed: phase * delay,
                    powered: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(drawn.layers.len(), 3, "base, pump and flag");
        (drawn.layers[0].rgba.clone(), drawn.layers[2].rgba.clone())
    };
    let mut counts = Vec::new();
    for phase in 0..16 {
        let (shed, flag) = draw(&mut bank, phase, team);
        let (neutral_shed, neutral_flag) = draw(&mut bank, phase, gray);
        assert!(shed != neutral_shed);
        assert!(flag == neutral_flag);
        counts.push(flag.as_chunks::<4>().0.iter().filter(|c| c[3] != 0).count());
    }
    assert_eq!(
        counts,
        [526, 538, 534, 532, 533, 543, 538, 538, 522, 509, 514, 523, 537, 533, 523, 520]
    );
    assert!(draw(&mut bank, 16, team) == draw(&mut bank, 0, team));
}

#[test]
fn construction_replaces_all_layers_and_broken_frames_fall_back() {
    let mut b = bank();
    b.art_ini.merge_from(&IniFile::parse(
        "[BASE]\nBuildup=UNFOLD\n[UNFOLD]\nImage=RISING\n",
    ));
    b.rules_ini = IniFile::parse(
        "[General]\nBuildupTime=.02\n[BuildingTypes]\n0=BASE\n[BASE]\nStrength=100\n",
    );
    b.rules = Rules::load(&b.rules_ini, &b.art_ini);
    let mut stages = sheet(3);
    stages[8 + 24 + 8] = 4;
    b.vfs = AssetFs::from_files(vec![
        ("BASE.SHP".into(), sheet(2)),
        ("BIB.SHP".into(), sheet(2)),
        ("WORK.SHP".into(), sheet(600)),
        ("RTSING.SHP".into(), stages),
    ]);
    b.vfs.set_theater(Theater::Temperate);
    let clip = ConstructionClip::load(&b.vfs, &b.rules, &b.art_ini, "BASE").unwrap();
    let remap = [90, 123, 222];
    let mut draw = |frame| {
        signature(
            b.get_building(
                "BASE",
                remap,
                BuildingAnimation {
                    construction: frame,
                    damaged: true,
                    production: Some(8),
                    ..Default::default()
                },
            )
            .unwrap(),
        )
    };
    let complete = draw(None);
    assert_eq!(complete.len(), 3);
    let first = draw(clip.frame(0));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].4[3], SHADOW_ALPHA);
    assert_eq!(first, draw(clip.frame(2)));
    assert_eq!(complete, draw(clip.frame(3)));
    let last = draw(clip.frame(8));
    assert_eq!(last.len(), 1);
    assert_ne!(first, last);
    assert_eq!(complete, draw(clip.frame(9)));
    assert_eq!(complete, draw(Some(usize::MAX)));
    assert_eq!(first, draw(clip.frame(0)));
}

#[test]
fn building_anchor_is_shared_by_construction_body_bib_overlays_and_shadows() {
    for size in ["1x1", "4x4", "5x3", "2x3"] {
        let mut b = bank();
        b.art_ini.merge_from(&IniFile::parse(&format!(
            "[BASE]\nFoundation={size}\nBuildup=WORK\nActiveAnimX=7\nActiveAnimY=-11\n"
        )));
        b.rules = Rules::load(&b.rules_ini, &b.art_ini);
        let remap = [80, 160, 240];
        let anchor = |s: &Sprite| (s.w as i32 / 2 - s.ax, s.h as i32 / 2 - s.ay);
        assert_eq!(anchor(b.get("BASE", 0, remap).unwrap()), (0, -15));
        for stage in [Some(0), Some(599), None] {
            let frame = b
                .get_building(
                    "BASE",
                    remap,
                    BuildingAnimation {
                        construction: stage,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(anchor(frame.layers[0]), (0, -15));
            assert_eq!(frame.layers[0].rgba[3], SHADOW_ALPHA);
            if stage.is_some() {
                assert!(frame.bib.is_none());
                assert_eq!(frame.layers.len(), 1);
            } else {
                assert_eq!(anchor(frame.bib.unwrap()), (0, -15));
                assert_eq!(anchor(frame.layers[1]), (7, -26));
            }
        }
    }
}

#[test]
fn passenger_appearance_uses_final_pairs_and_rejects_unknown_art() {
    let mut bank = bank();
    let mut ini = IniFile::parse(
        "[VehicleTypes]\n0=VAN\n[InfantryTypes]\n0=TECH\n1=VISITOR\n2=BAD\n\
        [VAN]\nImage=COACH\nGunner=yes\nTurretCount=3\nNormalTurretIndex=0\n\
        ServiceTurretWeapon=6\nServiceTurretIndex=2\nBadTurretWeapon=8\nBadTurretIndex=3\n\
        [TECH]\nIFVMode=6\n[VISITOR]\nIFVMode=4\n[BAD]\nIFVMode=8\n",
    );
    ini.merge_from(&IniFile::parse(
        "[VAN]\nserviceturretindex=1\nServiceTurretWeapon=4\n",
    ));
    bank.art_ini = IniFile::parse("[COACH]\nVoxel=yes\n");
    bank.rules = Rules::load(&ini, &bank.art_ini);
    bank.passenger_art = passenger::PassengerArt::load(&bank.rules, &ini, &|| false).unwrap();
    bank.rules_ini = ini;
    for id in ["TECH", "BAD", "MISSING"] {
        assert_eq!(bank.passenger_art.variant("VAN", Some(id)), 0);
    }
    assert_eq!(bank.passenger_art.variant("VAN", Some("visitor")), 1);
    let mut invisible = voxel();
    let scale = invisible.len() - 80;
    invisible[scale..scale + 4].copy_from_slice(&0f32.to_le_bytes());
    assert!(yr_formats::VxlFile::parse(&invisible).is_ok());
    for broken in [None, Some(vec![0; 23]), Some(invisible)] {
        let mut files = vec![
            ("COACH.VXL".to_string(), voxel()),
            ("COACHTUR.VXL".into(), voxel()),
            ("COACHTUR.HVA".into(), hva()),
        ];
        if let Some(data) = broken {
            files.push(("COACHTUR1.VXL".into(), data));
        }
        bank.vfs = AssetFs::from_files(files);
        bank.voxels = Default::default();
        bank.cache = Default::default();
        let normal = unit_signature(
            bank.get_animated_at("VAN", 64, [30, 90, 160], Default::default(), 2)
                .unwrap(),
        );
        let art = UnitAppearance {
            kind: "van",
            passenger: Some("visitor"),
            empty_rack: false,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret: None,
            charge: None,
        };
        assert_eq!(
            normal,
            unit_signature(
                bank.get_unit_in_cell(art, 64, [30, 90, 160], Default::default(), 2, None)
                    .unwrap()
            )
        );
    }
}

#[test]
fn retail_passenger_appearance_keeps_body_shadow_and_cache_separate() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    for (name, variant) in [("E1", 1), ("ENGINEER", 2), ("E2", 1), ("GGI", 3)] {
        assert_eq!(bank.passenger_art.variant("FV", Some(name)), variant);
        assert_eq!(bank.passenger_art.variant("HTK", Some(name)), 0);
    }
    let render = |b: &mut SpriteBank, kind: &str, passenger: Option<&str>, facing: u8| {
        let s = b
            .get_unit_in_cell(
                UnitAppearance {
                    kind,
                    passenger,
                    empty_rack: false,
                    tilt: [0; 2],
                    shadow_tilt: [0; 2],
                    turret: None,
                    charge: None,
                },
                facing,
                [70, 130, 240],
                Default::default(),
                7,
                Some((60, 61)),
            )
            .unwrap();
        unit_signature(s)
    };
    let shadow = |sprite: &(u32, u32, i32, i32, Vec<u8>)| {
        sprite
            .4
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| p[3] == SHADOW_ALPHA)
            .map(|(i, _)| {
                (
                    (i as i32 % sprite.0 as i32) - sprite.2,
                    (i as i32 / sprite.0 as i32) - sprite.3,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut expected = Vec::new();
    for facing in (0..=224).step_by(32) {
        let empty = render(&mut bank, "FV", None, facing);
        let mut poses = vec![empty.clone()];
        for id in ["E1", "ENGINEER", "GGI"] {
            let full = render(&mut bank, "FV", Some(id), facing);
            assert!(!poses.contains(&full), "{id} facing {facing}");
            assert!(!shadow(&full).is_empty());
            assert_eq!(shadow(&full), shadow(&empty), "{id} facing {facing}");
            poses.push(full);
        }
        assert_eq!(poses[1], render(&mut bank, "FV", Some("E2"), facing));
        assert_eq!(empty, render(&mut bank, "FV", None, facing));
        assert_eq!(
            render(&mut bank, "HTK", None, facing),
            render(&mut bank, "HTK", Some("E2"), facing)
        );
        expected.push((facing, poses));
    }
    assert_eq!(bank.voxels.len(), 5);
    bank.voxels = Default::default();
    bank.voxels.limits(1, usize::MAX);
    bank.cache = DecodedCache::with_limits(1, usize::MAX);
    for (heading, poses) in expected {
        for (passenger, pose) in [None, Some("E1"), Some("ENGINEER"), Some("GGI")]
            .into_iter()
            .zip(poses)
        {
            assert_eq!(render(&mut bank, "FV", passenger, heading), pose);
            assert_eq!(bank.voxels.len(), 1);
        }
    }
    println!("Rebuilt 32 carrier poses over eight headings with a one-model cache");
}

fn rack_sprite(
    bank: &mut SpriteBank,
    kind: &str,
    heading: u8,
    empty_rack: bool,
) -> (u32, u32, i32, i32, Vec<u8>) {
    unit_signature(
        bank.get_unit_in_cell(
            UnitAppearance {
                kind,
                passenger: None,
                empty_rack,
                tilt: [0; 2],
                shadow_tilt: [0; 2],
                turret: None,
                charge: None,
            },
            heading,
            [70, 130, 240],
            Default::default(),
            7,
            Some((60, 61)),
        )
        .unwrap(),
    )
}

#[test]
fn empty_rack_falls_back_to_the_regular_body_when_optional_art_is_unusable() {
    let mut invisible = voxel();
    let scale = invisible.len() - 80;
    invisible[scale..scale + 4].copy_from_slice(&0f32.to_le_bytes());
    for broken in [None, Some(vec![0; 23]), Some(invisible)] {
        let mut b = bank();
        b.rules_ini = IniFile::parse("[VehicleTypes]\n0=VAN\n[VAN]\nImage=COACH\nNoSpawnAlt=yes\n");
        b.art_ini = IniFile::parse("[COACH]\nVoxel=yes\n");
        b.rules = Rules::load(&b.rules_ini, &b.art_ini);
        let mut files = vec![("COACH.VXL".into(), voxel())];
        if let Some(data) = broken {
            files.push(("COACHWO.VXL".into(), data));
        }
        b.vfs = AssetFs::from_files(files);
        assert!(rack_sprite(&mut b, "VAN", 64, true) == rack_sprite(&mut b, "VAN", 64, false));
    }
}

#[test]
fn retail_empty_rack_uses_separate_models_for_opted_in_missile_launchers() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut b = SpriteBank::open(dir.to_str().unwrap(), "XMP29U2.MAP").unwrap();
    let mut launchers: Vec<_> = b
        .rules
        .technos()
        .filter(|t| {
            t.all_weapons()
                .iter()
                .any(|w| b.rules.weapons.get(w).is_some_and(|w| w.missile.is_some()))
        })
        .map(|t| (t.id.clone(), t.no_spawn_alt))
        .collect();
    launchers.sort();
    assert_eq!(
        launchers,
        [
            ("BSUB".into(), false),
            ("DRED".into(), true),
            ("V3".into(), true),
            ("VLAD".into(), true)
        ]
    );
    b.voxels.limits(1, usize::MAX);
    for (id, alternate) in launchers {
        for heading in (0..=255).step_by(16) {
            let loaded = rack_sprite(&mut b, &id, heading, false);
            let empty = rack_sprite(&mut b, &id, heading, true);
            assert_eq!(loaded != empty, alternate, "{id} at {heading}");
            assert!(loaded == rack_sprite(&mut b, &id, heading, false));
            assert_eq!(b.voxels.len(), 1);
        }
    }
}

#[test]
fn building_force_shield_tint_adds_color_add_to_bodies_only() {
    let mut b = bank();
    let rules_ini = IniFile::parse(
        "[BuildingTypes]\n0=BASE\n[BASE]\nStrength=100\n\
         [AudioVisual]\nForceShieldColor=1\n\
         [ColorAdd]\nNone=0,0,0\nHighBlue=0,0,24\n",
    );
    b.rules = Rules::load(&rules_ini, &b.art_ini);
    b.rules_ini = rules_ini;
    let plain = BuildingAnimation::default();
    let shielded = BuildingAnimation {
        shielded: true,
        ..plain
    };
    let (plain_bib, plain_layers): (Vec<u8>, Vec<Vec<u8>>) = {
        let s = b.get_building("BASE", [40, 80, 20], plain).unwrap();
        (
            s.bib.unwrap().rgba.clone(),
            s.layers.iter().map(|l| l.rgba.clone()).collect(),
        )
    };
    let (shield_bib, shield_layers): (Vec<u8>, Vec<Vec<u8>>) = {
        let s = b.get_building("BASE", [40, 80, 20], shielded).unwrap();
        (
            s.bib.unwrap().rgba.clone(),
            s.layers.iter().map(|l| l.rgba.clone()).collect(),
        )
    };
    assert_eq!(shield_bib, plain_bib, "ground bib stays untinted");
    let add = crate::color_add_rgb([0, 0, 24]);
    assert_eq!(add, [0, 0, 197]);
    assert_eq!(shield_layers.len(), plain_layers.len());
    for (before, after) in plain_layers.iter().zip(&shield_layers) {
        assert_eq!(
            &after[..4],
            &[0, 0, 0, SHADOW_ALPHA],
            "shadow pixel stays dark"
        );
        for pixel in 1..4 {
            let i = pixel * 4;
            assert_eq!(after[i], before[i].saturating_add(add[0]));
            assert_eq!(after[i + 1], before[i + 1].saturating_add(add[1]));
            assert_eq!(after[i + 2], before[i + 2].saturating_add(add[2]));
            assert_eq!(after[i + 3], before[i + 3]);
        }
    }
    // Missing or out-of-range [ColorAdd] leaves the building untouched.
    let bad_ini = IniFile::parse(
        "[BuildingTypes]\n0=BASE\n[BASE]\nStrength=100\n[AudioVisual]\nForceShieldColor=9\n",
    );
    b.rules = Rules::load(&bad_ini, &b.art_ini);
    b.rules_ini = bad_ini;
    let fallback: Vec<Vec<u8>> = b
        .get_building("BASE", [40, 80, 20], shielded)
        .unwrap()
        .layers
        .iter()
        .map(|l| l.rgba.clone())
        .collect();
    assert_eq!(fallback, plain_layers);
}

#[test]
fn a_working_dock_arm_is_marked_above_the_vehicle() {
    let Some(dir) = install_dir() else {
        return;
    };
    let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
    let color = bank.house_color("Americans");
    let animation = BuildingAnimation {
        powered: true,
        repair: Some(RepairAnimation::Working(20)),
        ..Default::default()
    };
    let sprites = bank
        .get_building_with_ramp("GADEPT", color, animation, true)
        .expect("GADEPT art");
    assert!(
        sprites.roof_start.is_some(),
        "a working dock arm has no layer marked to draw above the vehicle"
    );
}

#[test]
fn a_soldier_in_the_air_casts_the_shadow_that_its_body_would_hide() {
    let mut bank = bank();
    bank.rules_ini = IniFile::parse("[InfantryTypes]\n0=FLYER\n[FLYER]\nStrength=100\n");
    bank.art_ini = IniFile::parse("[FLYER]\n");
    bank.rules = Rules::load(&bank.rules_ini, &bank.art_ini);
    // The body hides three of the four pixels that the shadow darkens.
    let mut file = sheet(1);
    let end = file.len();
    file[end - 4..].fill(1);
    bank.vfs = AssetFs::from_files(vec![("FLYER.SHP".into(), file)]);
    let unit = UnitAppearance {
        kind: "flyer",
        empty_rack: false,
        passenger: None,
        tilt: [0; 2],
        shadow_tilt: [0; 2],
        turret: None,
        charge: None,
    };
    let alpha = |canvas: Option<SpriteCanvas<'_>>| {
        let Some(SpriteCanvas::Sheet(sprite)) = canvas else {
            panic!("a soldier is a sheet");
        };
        sprite
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect::<Vec<_>>()
    };
    // Neither picture may be served for the other.
    for _ in 0..2 {
        let whole = bank.shadow_canvas(unit, 0, Default::default(), 0);
        assert_eq!(alpha(whole), [SHADOW_ALPHA; 4]);
        let body = bank.unit_canvas_in_cell(unit, 0, [0; 3], Default::default(), 0, None);
        assert_eq!(alpha(body), [SHADOW_ALPHA, 255, 255, 255]);
    }
}
