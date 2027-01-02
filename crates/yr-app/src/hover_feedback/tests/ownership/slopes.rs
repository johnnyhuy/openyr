use super::*;
use boarding::prepare_scene;
use map_unit_lifetime::voxel_part;
use yr_sim::{
    terrain::{Loco, TerrainGrid},
    OWNER_PLAYER,
};

const DRIVE: &str = "{4A582741-9839-11d1-B709-00A024DDAFD1}";
const HOVER: &str = "{4A582742-9839-11d1-B709-00A024DDAFD1}";
const TUNNEL: &str = "{4A582743-9839-11d1-B709-00A024DDAFD1}";
const TELEPORT: &str = "{4A582747-9839-11d1-B709-00A024DDAFD1}";
const SHIP: &str = "{2BEA74E1-7CCA-11d3-BE14-00104B62A16C}";

/// Asymmetric tank: bright yellow front nose (index 14), dark red rear deck (index 11),
/// dark treads (index 1) along the bottom, turret and long barrel on top.
fn slope_tank_files() -> Vec<(String, Vec<u8>)> {
    let hull = voxel_part([34, 20, 9], [-17., -10., 0.], |x, y, z| {
        let edge = y.min(19 - y);
        match z {
            0..=4 if edge < 4 && x.min(33 - x) + z.min(4 - z) >= 2 => {
                if z == 0 {
                    1
                } else if z == 4 && x % 4 == 0 {
                    8
                } else {
                    7
                }
            }
            2..=6 if edge >= 3 => {
                if x >= 27 {
                    14
                } else if x <= 6 {
                    11
                } else {
                    9
                }
            }
            7..=8 if edge >= 4 && (6..26).contains(&x) => 10,
            _ => 0,
        }
    });
    let turret = voxel_part([14, 12, 6], [-7., -6., 9.], |x, y, z| {
        if x.abs_diff(7) + y.abs_diff(6) > 9 {
            0
        } else if z == 5 && x > 9 {
            14
        } else {
            6
        }
    });
    let barrel = voxel_part([18, 3, 3], [7., -1., 11.], |x, _, z| {
        if x > 14 {
            3
        } else if z == 2 {
            14
        } else {
            9
        }
    });
    vec![
        ("SLOPE.VXL".into(), hull),
        ("SLOPETUR.VXL".into(), turret),
        ("SLOPEBARL.VXL".into(), barrel),
    ]
}

fn ramp_grid(ramp: u8) -> TerrainGrid {
    let mut tiles: Vec<(u16, u16, u8, u8, u8)> = (0..32)
        .flat_map(|y| (0..32).map(move |x| (x, y, 2, 13, 0)))
        .collect();
    let set = |tiles: &mut Vec<(u16, u16, u8, u8, u8)>, x: u16, y: u16, h: u8, r: u8| {
        tiles[usize::from(y) * 32 + usize::from(x)] = (x, y, h, 13, r);
    };
    set(&mut tiles, 16, 16, 2, ramp);
    match ramp {
        1 => {
            for x in 17..32 {
                set(&mut tiles, x, 16, 3, 0);
            }
        }
        2 => {
            for y in 17..32 {
                set(&mut tiles, 16, y, 3, 0);
            }
        }
        3 => {
            for x in 0..16 {
                set(&mut tiles, x, 16, 3, 0);
            }
        }
        4 => {
            for y in 0..16 {
                set(&mut tiles, 16, y, 3, 0);
            }
        }
        _ => {}
    }
    TerrainGrid::from_tiles(0, 0, 32, 32, tiles.into_iter())
}

fn dummy_shp() -> Vec<u8> {
    let mut shp = Vec::new();
    for v in [0u16, 1, 1, 1, 0, 0, 1, 1] {
        shp.extend(v.to_le_bytes());
    }
    shp.extend(1u32.to_le_bytes());
    shp.extend([0; 8]);
    shp.extend(32u32.to_le_bytes());
    shp.push(1);
    shp
}

fn slope_scene(ramp: u8, extra_rules: &str, extra_art: &str, extra_map: &str) -> (App, u32, u16) {
    let (mut app, _, _) = scene((320, 200));
    prepare_scene(&mut app);
    let buildings = ["GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"];
    let vehicles = ["AMCV", "CMIN", "MTNK"];
    let mut base_rules = "[MultiplayerDialogSettings]\nUnitCount=0\n[General]\nRepairRate=0.01\nRepairPercent=0.2\nRepairStep=5\nRefundPercent=0.5\nBuildSpeed=0.001\n[BuildingTypes]\n".to_string();
    for (i, id) in buildings.iter().enumerate() {
        base_rules.push_str(&format!("{i}={id}\n"));
    }
    base_rules.push_str("[VehicleTypes]\n");
    for (i, id) in vehicles.iter().enumerate() {
        base_rules.push_str(&format!("{i}={id}\n"));
    }
    base_rules.push_str("[InfantryTypes]\n0=E1\n[AircraftTypes]\n0=ORCA\n");
    let mut base_art = String::new();
    let mut files = slope_tank_files();
    files.extend(boarding::particles::rocket_files());
    files.push((
        "TEMPERATMD.INI".into(),
        b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
    ));
    let shp = dummy_shp();
    for id in buildings
        .iter()
        .chain(vehicles.iter())
        .chain(["E1", "ORCA"].iter())
    {
        base_rules.push_str(&format!(
            "[{id}]\nOwner=Americans\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\n"
        ));
        if *id == "GACNST" {
            base_rules.push_str("Factory=BuildingType\nConstructionYard=yes\n");
        }
        if *id == "CMIN" {
            base_rules.push_str("Harvester=yes\n");
        }
        if buildings.contains(id) {
            base_rules.push_str("Prerequisite=GACNST\n");
        }
        base_art.push_str(&format!("[{id}]\nFoundation=1x1\n"));
        files.push((format!("{id}.SHP"), shp.clone()));
    }
    files.push(("DRONSHP.SHP".into(), shp));
    let mut tmp = Vec::new();
    for v in [1u32, 1, 8, 4, 20] {
        tmp.extend(v.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 16]);
    files.push(("CLEAR01.TEM".into(), tmp));
    let rules_override = format!(
        "[MTNK]\nImage=SLOPE\nLocomotor={DRIVE}\nTurret=yes\nROT=5\nPrimary=Cannon\n\
         [Cannon]\nDamage=25\nROF=60\nRange=10\nSpeed=40\nProjectile=Shell\nWarhead=Bang\nAnim=PUFF\n\
         [Shell]\nImage=DART\n\
         [Bang]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         {extra_rules}"
    );
    let art_override = format!(
        "[SLOPE]\nVoxel=yes\nPrimaryFireFLH=150,0,80\n\
         [DART]\nUseLineTrail=yes\nLineTrailColor=255,160,32\nLineTrailColorDecrement=26\n\
         {extra_art}"
    );
    let full_rules = format!("{base_rules}{rules_override}");
    let full_art = format!("{base_art}{art_override}");
    let rules_ini = IniFile::parse(&full_rules);
    let art_ini = IniFile::parse(&full_art);
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
    let mut session_files = files.clone();
    session_files.push(("RULESMD.INI".into(), full_rules.as_bytes().to_vec()));
    session_files.push(("ARTMD.INI".into(), full_art.as_bytes().to_vec()));
    let mut fs = AssetFs::from_files(session_files);
    let mut map = MapFile::parse(&format!(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n{extra_map}"
    ))
    .unwrap();
    map.tiles = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            })
        })
        .collect();
    let mut s = yr_app::session::setup(&mut fs, &map, &rules, &[], 42).unwrap();
    s.sim.set_ai(None);
    s.sim.set_terrain(ramp_grid(ramp));
    app.sprites = Some(std::cell::RefCell::new(
        boarding::appearance::van_bank_with_art(&rules_override, &art_override, files),
    ));
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let id = s.sim.next_id_peek();
    app.install_session(s);
    app.selected.clear();
    app.view.zoom = 2.;
    app.center_world_at((16.5, 16.5), (320 - SIDEBAR_W, 200));
    app.pointer.inside = false;
    (app, id, kind)
}

#[test]
fn drive_tank_on_slope_leans_and_lifts_its_front_uphill() {
    let (mut app, id, kind) = slope_scene(1, "", "", "");
    app.pending.extend([
        Command::Spawn {
            kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_raw(64),
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing: 64 },
    ]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let tilt = s.vehicle_tilt(id);
    assert_eq!(tilt, [-99, 0], "ramp 1 full face should tilt [-99, 0]");
    // The ground rises to the east, and so does the end of the tank there.
    let level = |x| s.sim.terrain().unwrap().cell(x, 16).unwrap().height;
    assert!(level(17) > level(15));
    for (facing, rises) in [(64, true), (192, false)] {
        let nose = |tilt| yr_render::tilted_firing_offset(facing, [200, 0, 0], tilt).1;
        assert_eq!(nose(tilt) < nose([0; 2]), rises, "facing {facing}");
        assert!((nose(tilt) - nose([0; 2])).abs() > 4., "facing {facing}");
    }
}

#[test]
fn locomotors_select_slope_lean_ignoring_istilter() {
    let extra_rules = format!(
        "[VehicleTypes]\n3=DRV_NO\n4=HOV_YES\n5=TUN\n6=SHP_V\n7=SHP_SHP\n8=TELE\n9=CMIN_T\n\
         [DRV_NO]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={DRIVE}\nIsTilter=no\n\
         [HOV_YES]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={HOVER}\nIsTilter=yes\n\
         [TUN]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={TUNNEL}\n\
         [SHP_V]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={SHIP}\n\
         [SHP_SHP]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=DRONSHP\nLocomotor={DRIVE}\n\
         [TELE]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={TELEPORT}\n\
         [CMIN_T]\nOwner=Americans\nPrerequisite=GACNST\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\nImage=SLOPE\nLocomotor={TELEPORT}\nTeleporter=yes\n"
    );
    let extra_art = "[DRONSHP]\nVoxel=no\n";
    let extra_map = "[Units]\n\
        0=Americans,DRV_NO,256,2,2,0\n\
        1=Americans,HOV_YES,256,3,2,0\n\
        2=Americans,TUN,256,4,2,0\n\
        3=Americans,SHP_V,256,5,2,0\n\
        4=Americans,SHP_SHP,256,6,2,0\n\
        5=Americans,TELE,256,7,2,0\n\
        6=Americans,CMIN_T,256,8,2,0\n";
    let (mut app, base_id, _) = slope_scene(1, &extra_rules, extra_art, extra_map);
    let names = [
        "DRV_NO", "HOV_YES", "TUN", "SHP_V", "SHP_SHP", "TELE", "CMIN_T", "E1", "ORCA",
    ];
    let mut ids = Vec::new();
    for (idx, name) in names.iter().enumerate() {
        let kind = app
            .session
            .as_ref()
            .unwrap()
            .kinds
            .iter()
            .position(|k| k == name)
            .unwrap() as u16;
        let id = base_id + idx as u32;
        ids.push((*name, id));
        let loco = match *name {
            "E1" => Loco::Foot,
            "ORCA" => Loco::Fly,
            "SHP_V" => Loco::Ship,
            _ => Loco::Track,
        };
        app.pending.extend([
            Command::Spawn {
                kind,
                x: Fix::from_int(16) + Fix::from_raw(128),
                y: Fix::from_int(16) + Fix::from_raw(128),
                loco,
                speed: Fix::from_raw(64),
                hp: 200,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
    }
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let tilt_of = |name: &str| {
        let id = ids.iter().find(|(n, _)| *n == name).unwrap().1;
        s.vehicle_tilt(id)
    };
    assert_eq!(tilt_of("DRV_NO"), [-99, 0], "Drive ignores IsTilter=no");
    assert_eq!(tilt_of("TUN"), [-99, 0], "Tunnel tilts on slopes");
    assert_eq!(tilt_of("SHP_V"), [-99, 0], "Ship voxel tilts on slopes");
    assert_eq!(
        tilt_of("HOV_YES"),
        [0, 0],
        "Hover stays level despite IsTilter=yes"
    );
    assert_eq!(tilt_of("SHP_SHP"), [0, 0], "SHP vehicle never tilts");
    assert_eq!(
        tilt_of("TELE"),
        [0, 0],
        "Teleport without Teleporter stays level"
    );
    assert_eq!(
        tilt_of("CMIN_T"),
        [0, 0],
        "Chrono Miner stays level while parked"
    );
    assert_eq!(tilt_of("E1"), [0, 0], "Infantry stays level");
    assert_eq!(tilt_of("ORCA"), [0, 0], "Aircraft stays level");

    // Hover shadow still leans on the slope while SHP/infantry/aircraft shadows stay flat.
    let shadow_of = |name: &str| {
        let id = ids.iter().find(|(n, _)| *n == name).unwrap().1;
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        s.vehicle_tilts(u).1
    };
    assert_eq!(
        shadow_of("HOV_YES"),
        [-99, 0],
        "Hover shadow leans on slope"
    );
    assert_eq!(
        shadow_of("TELE"),
        [-99, 0],
        "Teleport shadow leans on slope"
    );
    assert_eq!(
        shadow_of("CMIN_T"),
        [-99, 0],
        "Chrono Miner shadow leans on slope"
    );
    assert_eq!(shadow_of("SHP_SHP"), [0, 0], "SHP shadow stays level");
    assert_eq!(shadow_of("E1"), [0, 0], "Infantry shadow stays level");
    assert_eq!(shadow_of("ORCA"), [0, 0], "Aircraft shadow stays level");

    // Hover body pixels stay level while shadow pixels shift onto the slope.
    let extract = |s: &yr_render::sprites::Sprite, want_shadow: bool| {
        s.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                if want_shadow {
                    p[3] == yr_render::sprites::SHADOW_ALPHA
                } else {
                    p[3] != 0 && p[3] != yr_render::sprites::SHADOW_ALPHA
                }
            })
            .map(|(i, &c)| {
                (
                    i as i32 % s.w as i32 - s.ax,
                    i as i32 / s.w as i32 - s.ay,
                    c,
                )
            })
            .collect::<Vec<_>>()
    };
    let (hov_flat_body, hov_flat_shadow, hov_slope_body, hov_slope_shadow) = {
        let mut hov_bank = app.sprites.as_ref().unwrap().borrow_mut();
        let flat = hov_bank
            .get_unit_in_cell(
                yr_render::sprites::UnitAppearance {
                    kind: "HOV_YES",
                    passenger: None,
                    empty_rack: false,
                    tilt: [0, 0],
                    shadow_tilt: [0, 0],
                    turret: None,
                    charge: None,
                },
                64,
                [70, 130, 240],
                Default::default(),
                0,
                None,
            )
            .unwrap();
        let fb = extract(flat, false);
        let fs = extract(flat, true);
        let sloped = hov_bank
            .get_unit_in_cell(
                yr_render::sprites::UnitAppearance {
                    kind: "HOV_YES",
                    passenger: None,
                    empty_rack: false,
                    tilt: [0, 0],
                    shadow_tilt: [-99, 0],
                    turret: None,
                    charge: None,
                },
                64,
                [70, 130, 240],
                Default::default(),
                0,
                None,
            )
            .unwrap();
        (fb, fs, extract(sloped, false), extract(sloped, true))
    };
    assert_eq!(
        hov_flat_body, hov_slope_body,
        "Hover body pixels must stay level on a slope"
    );
    assert_ne!(
        hov_flat_shadow, hov_slope_shadow,
        "Hover shadow pixels must lean with the slope"
    );

    // Chrono Miner (Teleport + Teleporter=yes) leans while it drives across the ramp,
    // and returns to level once it stops.
    let cmin_id = ids.iter().find(|(n, _)| *n == "CMIN_T").unwrap().1;
    app.pending.push(Command::Move {
        id: cmin_id,
        x: Fix::from_int(17) + Fix::from_raw(128),
        y: Fix::from_int(16) + Fix::from_raw(128),
    });
    let mut tilted_while_driving = false;
    for _ in 0..8 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == cmin_id).unwrap();
        if u.x < Fix::from_int(17) && s.vehicle_tilt(cmin_id) != [0, 0] {
            tilted_while_driving = true;
            break;
        }
    }
    assert!(
        tilted_while_driving,
        "Chrono Miner must lean while driving on a slope"
    );
    app.pending.push(Command::Stop { id: cmin_id });
    app.tick_session();
    app.tick_session();
    assert_eq!(
        app.session.as_ref().unwrap().vehicle_tilt(cmin_id),
        [0, 0],
        "Chrono Miner must return to level once stopped"
    );
}

#[test]
fn sloped_tank_agrees_across_flash_shell_line_rocking_save_and_picking() {
    let extra_rules = "[AudioVisual]\nDirectRockingCoefficient=1.5\n\
        [MTNK]\nWeight=1\n\
        [Cannon]\nWarhead=RockWH\n\
        [RockWH]\nRocker=yes\nCellSpread=2\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
    let (mut app, base_id, kind) = slope_scene(1, extra_rules, "", "");
    let rules = yr_rules::Rules::load(
        &IniFile::parse(
            "[VehicleTypes]\n0=MTNK\n[MTNK]\nPrimary=Cannon\n\
             [Cannon]\nDamage=60\nROF=20\nRange=10\nSpeed=40\nProjectile=Shell\nWarhead=RockWH\n\
             [Shell]\nImage=DART\n\
             [RockWH]\nRocker=yes\nCellSpread=2\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &IniFile::default(),
    );
    let weapon = yr_sim::WeaponSpec::trigger(&rules, "Cannon").unwrap();
    let shooter = base_id;
    let target = base_id + 1;
    let attacker = base_id + 2;
    app.pending.extend([
        Command::Spawn {
            kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id: shooter,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: shooter,
            facing: 64,
        },
        Command::Spawn {
            kind,
            x: Fix::from_int(21) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind,
            x: Fix::from_int(18) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id: attacker,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: attacker,
            facing: 192,
        },
    ]);
    app.tick_session();

    // Check picking follows the leaning body rather than the flat body.
    let size = (320u32, 200u32);
    app.frame_size = size;
    app.view.zoom = 2.;
    app.center_world_at((16.5, 16.5), (size.0 - SIDEBAR_W, size.1));
    let mut frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    app.compose(&mut frame, size.0, size.1);
    let sloped_picks: Vec<(u32, u32)> = app
        .object_hits
        .borrow()
        .ids()
        .iter()
        .enumerate()
        .filter(|(_, &id)| id == shooter)
        .map(|(i, _)| (i as u32 % size.0, i as u32 / size.0))
        .collect();
    assert!(!sloped_picks.is_empty());

    // Compare against the exact same tank on flat ground at the same screen anchor.
    let (mut flat_app, flat_id, flat_kind) = slope_scene(0, extra_rules, "", "");
    flat_app.pending.extend([
        Command::Spawn {
            kind: flat_kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: Some(weapon),
        },
        Command::AssignOwner {
            id: flat_id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: flat_id,
            facing: 64,
        },
    ]);
    flat_app.tick_session();
    flat_app.frame_size = size;
    flat_app.view.zoom = 2.;
    flat_app.center_world_at((16.5, 16.5), (size.0 - SIDEBAR_W, size.1));
    let mut flat_frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    flat_app.compose(&mut flat_frame, size.0, size.1);
    let flat_picks: std::collections::BTreeSet<(u32, u32)> = flat_app
        .object_hits
        .borrow()
        .ids()
        .iter()
        .enumerate()
        .filter(|(_, &id)| id == flat_id)
        .map(|(i, _)| (i as u32 % size.0, i as u32 / size.0))
        .collect();
    // Sloped hull lifts pixels into rows that were empty on flat ground, and
    // clicking on those lifted pixels selects the vehicle.
    let lifted_only = sloped_picks
        .iter()
        .copied()
        .find(|p| !flat_picks.contains(p))
        .expect("leaning tank must occupy pixels outside its flat silhouette");
    assert_eq!(
        app.object_hits
            .borrow()
            .at(&app, (f64::from(lifted_only.0), f64::from(lifted_only.1))),
        Some(shooter)
    );
    // A pixel vacated by the tilt is no longer picked as the tank.
    let vacated = flat_picks
        .iter()
        .copied()
        .find(|p| !sloped_picks.contains(p))
        .expect("leaning tank must vacate pixels from its flat silhouette");
    assert_ne!(
        app.object_hits
            .borrow()
            .at(&app, (f64::from(vacated.0), f64::from(vacated.1))),
        Some(shooter)
    );

    // Fire from the sloped tank while it is rocked further uphill by a blast
    // from behind (east -> west pushes tilt more negative, sum exceeds 64).
    app.pending.push(Command::Attack {
        id: attacker,
        target: shooter,
    });
    let mut rocked_on_slope = false;
    for _ in 0..12 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let tilt = s.vehicle_tilt(shooter);
        if tilt[0] < -99 {
            rocked_on_slope = true;
            break;
        }
    }
    assert!(
        rocked_on_slope,
        "blast rocking must add to slope tilt past 99/256 rad"
    );

    // Order the sloped, rocked tank to fire east and confirm flash, line trail,
    // shell start and save/restore all agree on the exact tilted barrel mount.
    app.pending.push(Command::Attack {
        id: shooter,
        target,
    });
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    let fire_tilt = s.vehicle_tilt(shooter);
    assert!(fire_tilt[0] < -99, "the blast must still rock it");
    let expected_muzzle = yr_render::tilted_firing_offset(64, [150, 0, 80], fire_tilt);
    let flash = app
        .effects
        .active
        .iter()
        .find(|e| e.shooter == Some(shooter))
        .expect("muzzle flash on sloped tank");
    assert!(
        (flash.offset.0 - expected_muzzle.0).abs() < 0.01
            && (flash.offset.1 - expected_muzzle.1).abs() < 0.01,
        "flash {:?} != expected {:?}",
        flash.offset,
        expected_muzzle
    );
    s.present_motion(0.);
    let (shots, _) = s.flight_layer();
    let round = shots
        .iter()
        .find(|sh| {
            sh.position
                == (
                    Fix::from_int(16) + Fix::from_raw(128),
                    Fix::from_int(16) + Fix::from_raw(128),
                )
        })
        .expect("shell starting on sloped tank");
    assert!(
        (round.offset.0 - expected_muzzle.0).abs() < 0.01
            && (round.offset.1 - expected_muzzle.1).abs() < 0.01,
        "shell {:?} != expected {:?}",
        round.offset,
        expected_muzzle
    );
    s.present_motion(0.5);
    let (_, trails) = s.flight_layer();
    let tail = trails
        .iter()
        .find(|t| t.shooter == Some(shooter))
        .expect("line trail from sloped tank");
    assert!(
        (tail.offsets[0].0 - expected_muzzle.0).abs() < 0.01
            && (tail.offsets[0].1 - expected_muzzle.1).abs() < 0.01,
        "trail {:?} != expected {:?}",
        tail.offsets[0],
        expected_muzzle
    );

    // Save and restore with >64 tilt in effect history and trail launch.
    let save = yr_app::snapshot::encode(s).unwrap();
    let mut restored = slope_scene(1, extra_rules, "", "").0;
    let mut copy = restored.session.take().unwrap();
    yr_app::snapshot::restore(&mut copy, &save).unwrap();
    restored.install_session(copy);
    let restored_flash = restored
        .effects
        .active
        .iter()
        .find(|e| e.born == app.session.as_ref().unwrap().sim.tick())
        .expect("restored muzzle flash");
    assert_eq!(restored_flash.offset, flash.offset);
    restored.frame_size = size;
    for phase in [0., 0.5] {
        let mut seen = [&mut app, &mut restored].map(|game| {
            let s = game.session.as_mut().unwrap();
            s.present_motion(phase);
            let (shots, trails) = s.flight_layer();
            assert!(!shots.is_empty() && !trails.is_empty());
            let shots: Vec<_> = shots.iter().map(|s| (s.position, s.offset)).collect();
            let trails: Vec<_> = trails.iter().map(|t| t.offsets).collect();
            game.compose(&mut frame, size.0, size.1);
            (shots, trails, game.object_hits.borrow().ids().to_vec())
        });
        let [kept, loaded] = &mut seen;
        assert!(kept.2.contains(&shooter));
        assert!(kept == loaded, "after loading at {phase}");
    }
}

#[test]
fn retail_vehicles_follow_locomotor_rules_on_eb1_slope() {
    let Some(dir) = crate::hover_feedback::retail_directory() else {
        return;
    };
    let dir = dir.to_str().unwrap();
    let mut session = yr_app::session::load(dir, "EB1.MMX", 42).unwrap();
    session.sim.set_ai(None);
    let grid = session.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    let (rx, ry, ramp) = (oy as u16 + 2..oy as u16 + grid.height() as u16 - 2)
        .find_map(|y| {
            (ox as u16 + 2..ox as u16 + grid.width() as u16 - 2).find_map(|x| {
                let c = grid.cell(x, y)?;
                ((1..=4).contains(&c.ramp) && grid.passable(Loco::Track, x, y))
                    .then_some((x, y, c.ramp))
            })
        })
        .expect("EB1.MMX must contain a traversable straight ramp");
    let expected = yr_app::interaction::ground_slope_tilt(
        Some(grid),
        (f32::from(rx) + 0.5, f32::from(ry) + 0.5),
    );
    assert_ne!(expected, [0, 0], "ramp {ramp} at ({rx}, {ry}) must tilt");

    let remove: Vec<_> = session
        .sim
        .units()
        .iter()
        .map(|u| Command::Remove { id: u.id })
        .collect();
    session.step(&remove);

    let spawn_kind = |session: &mut Session, name: &str| -> u32 {
        let kind = session.kinds.iter().position(|k| k == name).unwrap() as u16;
        let id = session.sim.next_id_peek();
        session.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(i32::from(rx)) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(ry)) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::from_raw(48),
                hp: 300,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
        id
    };

    let mtnk = spawn_kind(&mut session, "MTNK");
    let fv = spawn_kind(&mut session, "FV");
    let cmin = spawn_kind(&mut session, "CMIN");
    let e1 = spawn_kind(&mut session, "E1");

    let tilts = |s: &Session, id: u32| {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        s.vehicle_tilts(u)
    };
    assert_eq!(tilts(&session, mtnk), (expected, expected), "MTNK leans");
    assert_eq!(tilts(&session, fv), (expected, expected), "FV leans");
    assert_eq!(
        tilts(&session, e1),
        ([0, 0], [0, 0]),
        "E1 infantry stays level"
    );
    assert_eq!(
        tilts(&session, cmin),
        ([0, 0], expected),
        "CMIN parked stays level with leaning shadow"
    );

    // Move CMIN onto a passable neighbor of the ramp so it drives on the slope.
    let neighbor = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let (nx, ny) = ((i32::from(rx) + dx) as u16, (i32::from(ry) + dy) as u16);
            session
                .sim
                .terrain()
                .unwrap()
                .passable(Loco::Track, nx, ny)
                .then_some((nx, ny))
        })
        .expect("ramp on EB1 must have a passable neighbor");
    // Clear the other units and let CMIN turn and drive off the ramp.
    session.step(&[
        Command::Remove { id: mtnk },
        Command::Remove { id: fv },
        Command::Remove { id: e1 },
        Command::Move {
            id: cmin,
            x: Fix::from_int(i32::from(neighbor.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(neighbor.1)) + Fix::from_raw(128),
        },
    ]);
    let mut cmin_tilted = false;
    for _ in 0..48 {
        session.step(&[]);
        if session.vehicle_tilt(cmin) != [0, 0] {
            cmin_tilted = true;
            break;
        }
    }
    assert!(
        cmin_tilted,
        "retail CMIN must lean while driving on an EB1 slope"
    );

    // The Terror Drone is a sprite. The Chaos Drone says IsTilter=no, which
    // the original game ignores.
    for (country, name, lean) in [
        (yr_app::match_config::Country::Russia, "DRON", [0, 0]),
        (yr_app::match_config::Country::Yuri, "CAOS", expected),
    ] {
        let mut config = yr_app::match_config::MatchConfig::default();
        config.players[0].country = country;
        let options = yr_app::session::StartOptions::default();
        let mut s = yr_app::session::load_with_config(dir, "EB1.MMX", 42, options, config).unwrap();
        let id = spawn_kind(&mut s, name);
        assert_eq!(tilts(&s, id), (lean, lean), "{name}");
    }
}

#[test]
fn sloped_untrailed_shell_beam_and_carried_turret_agree() {
    // The same model twice: the MTNK has a laser and the AMCV a shell.
    let weapons = "[Laser]\nDamage=20\nROF=20\nRange=10\nSpeed=100\nProjectile=BeamP\nWarhead=Bang\nIsLaser=yes\nLaserInnerColor=255,40,40\nLaserOuterColor=180,0,0\nLaserDuration=10\n\
         [BeamP]\nInviso=yes\n\
         [Slug]\nDamage=20\nROF=20\nRange=10\nSpeed=40\nProjectile=SlugP\nWarhead=Bang\n\
         [SlugP]\nImage=SLUG\n\
         [Bang]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
    let extra_rules = format!(
        "[MTNK]\nPrimary=Laser\n\
         [AMCV]\nImage=SLOPE\nLocomotor={DRIVE}\nTurret=yes\nROT=5\nPrimary=Slug\n{weapons}"
    );
    let (mut app, base_id, kind) = slope_scene(2, &extra_rules, "[SLUG]\nUseLineTrail=no\n", "");
    let kinds = &app.session.as_ref().unwrap().kinds;
    let gun_kind = kinds.iter().position(|k| k == "AMCV").unwrap() as u16;
    let rules = yr_rules::Rules::load(
        &IniFile::parse(&format!(
            "[VehicleTypes]\n0=MTNK\n1=AMCV\n[MTNK]\nPrimary=Laser\n[AMCV]\nPrimary=Slug\n{weapons}"
        )),
        &IniFile::default(),
    );
    let laser = yr_sim::WeaponSpec::trigger(&rules, "Laser").unwrap();
    let shooter = base_id;
    let target = base_id + 1;
    let gunner = base_id + 2;
    app.pending.extend([
        Command::Spawn {
            kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: Some(laser),
        },
        Command::AssignOwner {
            id: shooter,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: shooter,
            facing: 128,
        },
        Command::Spawn {
            kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(21) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        Command::Attack {
            id: shooter,
            target,
        },
    ]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let tilt = s.vehicle_tilt(shooter);
    assert_eq!(tilt, [0, -99], "ramp 2 full face tilts [0, -99]");
    let expected = yr_render::tilted_firing_offset(128, [150, 0, 80], tilt);
    let beam = app
        .effects
        .beams
        .iter()
        .find(|b| b.shooter == shooter)
        .expect("laser beam from sloped tank");
    assert!(
        (beam.from_offset.0 - expected.0).abs() < 0.01
            && (beam.from_offset.1 - expected.1).abs() < 0.01,
        "beam {:?} != expected {:?}",
        beam.from_offset,
        expected
    );

    // A shell without a trail leaves the same barrel.
    app.pending.extend([
        Command::Stop { id: shooter },
        Command::Spawn {
            kind: gun_kind,
            x: Fix::from_int(16) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: Some(yr_sim::WeaponSpec::trigger(&rules, "Slug").unwrap()),
        },
        Command::AssignOwner {
            id: gunner,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: gunner,
            facing: 128,
        },
    ]);
    app.tick_session();
    app.pending.push(Command::Attack { id: gunner, target });
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.vehicle_tilt(gunner), tilt);
    s.present_motion(0.);
    let (shots, trails) = s.flight_layer();
    assert!(trails.is_empty());
    let [shell] = &shots[..] else {
        panic!("one shell, not {}", shots.len());
    };
    let centre = Fix::from_int(16) + Fix::from_raw(128);
    assert_eq!(shell.position, (centre, centre));
    assert!(
        (shell.offset.0 - expected.0).abs() < 0.01 && (shell.offset.1 - expected.1).abs() < 0.01,
        "shell {:?} != expected {expected:?}",
        shell.offset,
    );

    // The turret that a passenger brings is a stack of parcels. Seen from
    // behind, its middle moves as a point 36 leptons back and 85 up does.
    let mut bank = boarding::appearance::van_bank();
    let mut middle = |aim, tilt| {
        let shown = yr_render::sprites::UnitAppearance {
            kind: "MTNK",
            passenger: Some("E1"),
            empty_rack: false,
            tilt,
            shadow_tilt: tilt,
            turret: Some(aim),
            charge: None,
        };
        let sprite = bank
            .get_unit_in_cell(shown, 0, [70, 130, 240], Default::default(), 0, None)
            .unwrap();
        let mut sum = (0., 0., 0.);
        for (i, p) in sprite.rgba.as_chunks::<4>().0.iter().enumerate() {
            // Only the parcels are more green than blue and hardly red.
            if p[3] == 255 && p[1] >= p[2] && p[1] > 2 * p[0].min(127) {
                let (x, y) = (i as i32 % sprite.w as i32, i as i32 / sprite.w as i32);
                sum.0 += (x - sprite.ax) as f32;
                sum.1 += (y - sprite.ay) as f32;
                sum.2 += 1.;
            }
        }
        assert!(sum.2 > 20., "{sum:?}");
        (sum.0 / sum.2, sum.1 / sum.2)
    };
    let apart = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    for aim in [0, 64] {
        let point = |tilt| yr_render::tilted_firing_offset(aim, [-36, 0, 85], tilt);
        assert!(apart(point([0; 2]), point(tilt)) > 3.);
        for lean in [[0; 2], tilt] {
            let (seen, expected) = (middle(aim, lean), point(lean));
            assert!(apart(seen, expected) < 1.5, "{aim} {seen:?} {expected:?}");
        }
    }
}
