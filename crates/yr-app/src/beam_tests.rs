use super::*;
mod mind;
use yr_assets::AssetFs;
use yr_formats::{IniFile, MapFile};
use yr_render::{BeamStyle, LaserColor};
use yr_sim::{Command, Event, Fix, ShotOrigin, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

const BEAM_RULES: &str = "\
[MultiplayerDialogSettings]
UnitCount=0
[General]
RepairRate=0.01
RepairPercent=0.2
RepairStep=5
RefundPercent=0.5
BuildSpeed=0.001
PrismType=HELPER
PrismSupportModifier=150%
PrismSupportMax=8
PrismSupportDelay=45
PrismSupportHeight=420
[CombatDamage]
ControlledAnimationType=HALO
MindControlAttackLineFrames=20
[Radiation]
RadColor=0,255,0
[AudioVisual]
ChronoBeamColor=128,200,255
[BuildingTypes]
0=GACNST
1=GAPOWR
2=GAREFN
3=GAWEAP
4=GAPILE
5=TOWER
6=HELPER
7=COIL
[VehicleTypes]
0=AMCV
1=CMIN
2=MTNK
3=LASERH
4=BOLTU
5=RADU
6=GUNNER
7=BADBEAM
8=MINDER
[InfantryTypes]
0=E1
1=GARR
2=SHOCK
[AircraftTypes]
0=ORCA
[GACNST]
Owner=Americans
Strength=500
Cost=100
TechLevel=1
Factory=BuildingType
ConstructionYard=yes
[GAPOWR]
Owner=Americans
Strength=200
Cost=100
TechLevel=1
Prerequisite=GACNST
[GAREFN]
Owner=Americans
Strength=200
Cost=100
TechLevel=1
Prerequisite=GACNST
[GAWEAP]
Owner=Americans
Strength=200
Cost=100
TechLevel=1
Factory=UnitType
Prerequisite=GACNST
[GAPILE]
Owner=Americans
Strength=200
Cost=100
TechLevel=1
Factory=InfantryType
Prerequisite=GACNST
[AMCV]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
[CMIN]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Harvester=yes
[MTNK]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
[E1]
Owner=Americans
Strength=100
Cost=100
Speed=4
TechLevel=1
[ORCA]
Owner=Americans
Strength=100
Cost=100
Speed=4
TechLevel=1
[TOWER]
Owner=Americans
Strength=300
Cost=100
TechLevel=1
Prerequisite=GACNST
Primary=HouseLaser
[HELPER]
Owner=Americans
Strength=300
Cost=100
TechLevel=1
Prerequisite=GACNST
Primary=HouseLaser
Secondary=FixedLaser
[COIL]
Owner=Americans
Strength=300
Cost=100
TechLevel=1
Prerequisite=GACNST
Primary=NormalBolt
Secondary=AltBolt
Overpowerable=yes
[SHOCK]
Owner=Americans
Strength=100
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAPILE
Primary=NormalBolt
Secondary=ChargeBolt
[LASERH]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Primary=HouseLaser
ElitePrimary=EliteLaser
[BOLTU]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Primary=NormalBolt
Secondary=AltBolt
[RADU]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Primary=DesoBeam
Secondary=ChronoBeam
[GUNNER]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Gunner=yes
WeaponCount=2
Weapon1=NormalBolt
Weapon2=FixedLaser
EliteWeapon2=HouseLaser
[BADBEAM]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Primary=HostileLaser
[MINDER]
Owner=Americans
Strength=200
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAWEAP
Primary=TakeMind
[GARR]
Owner=Americans
Strength=100
Cost=100
Speed=4
TechLevel=1
Prerequisite=GAPILE
OccupyWeapon=DesoBeam
EliteOccupyWeapon=ChronoBeam
[HouseLaser]
Damage=25
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsLaser=yes
IsHouseColor=yes
[EliteLaser]
Damage=40
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsLaser=yes
LaserDuration=15
LaserInnerColor=255,40,40
LaserOuterColor=80,0,0
LaserOuterSpread=20,10,10
[FixedLaser]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsLaser=yes
LaserDuration=12
LaserInnerColor=220,0,180
LaserOuterColor=70,0,80
LaserOuterSpread=0,0,0
[NormalBolt]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsElectricBolt=yes
[AltBolt]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsElectricBolt=yes
IsAlternateColor=yes
[ChargeBolt]
Damage=10
ROF=25
Range=2
Projectile=BeamP
Warhead=ChargeWH
IsElectricBolt=yes
[DesoBeam]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsRadBeam=yes
[ChronoBeam]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=ChronoWH
IsRadBeam=yes
[TakeMind]
Damage=1
ROF=30
Range=10
Projectile=BeamP
Warhead=MindWH
[HostileLaser]
Damage=30
ROF=30
Range=10
Projectile=BeamP
Warhead=BeamWH
IsLaser=yes
LaserDuration=0
LaserInnerColor=999,0,0
[BeamP]
Inviso=yes
[BeamWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[MindWH]
MindControl=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[ChargeWH]
ElectricAssault=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[ChronoWH]
Temporal=yes
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

const BEAM_ART: &str = "\
[GACNST]
Foundation=2x2
[GAPOWR]
Foundation=1x1
[GAREFN]
Foundation=1x1
[GAWEAP]
Foundation=1x1
[GAPILE]
Foundation=1x1
[TOWER]
Foundation=2x2
PrimaryFireFLH=0,0,64
[HELPER]
Foundation=2x2
PrimaryFireFLH=0,0,378
[COIL]
Foundation=1x1
PrimaryFireFLH=0,0,300
SecondaryFireFLH=0,0,300
[LASERH]
PrimaryFireFLH=0,0,32
[MINDER]
PrimaryFireFLH=0,0,32
[HALO]
LoopCount=-1
Rate=450
[BOLTU]
PrimaryFireFLH=0,0,32
[RADU]
PrimaryFireFLH=0,0,32
[GUNNER]
Weapon2FLH=0,0,32
";

fn sample_palette_bytes() -> Vec<u8> {
    let mut raw = vec![0u8; 768];
    raw[5 * 3..5 * 3 + 3].copy_from_slice(&[63, 63, 21]);
    raw[10 * 3..10 * 3 + 3].copy_from_slice(&[20, 20, 63]);
    raw[15 * 3..15 * 3 + 3].copy_from_slice(&[63, 63, 63]);
    raw
}

fn authored_session(include_palette: bool) -> (Session, yr_rules::Rules) {
    let mut files = vec![
        ("RULESMD.INI".into(), BEAM_RULES.as_bytes().to_vec()),
        ("ARTMD.INI".into(), BEAM_ART.as_bytes().to_vec()),
        (
            "TEMPERATMD.INI".into(),
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
        ),
    ];
    if include_palette {
        files.push(("PALETTE.PAL".into(), sample_palette_bytes()));
    }
    let mut shp = Vec::new();
    for v in [0u16, 1, 1, 1, 0, 0, 1, 1] {
        shp.extend(v.to_le_bytes());
    }
    shp.extend(1u32.to_le_bytes());
    shp.extend([0; 8]);
    shp.extend(32u32.to_le_bytes());
    shp.push(1);
    for id in [
        "GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE", "TOWER", "HELPER", "COIL", "AMCV",
        "CMIN", "MTNK", "LASERH", "BOLTU", "RADU", "GUNNER", "BADBEAM", "MINDER", "HALO", "E1",
        "GARR", "SHOCK", "ORCA",
    ] {
        files.push((format!("{id}.SHP"), shp.clone()));
    }
    let mut tmp = Vec::new();
    for v in [1u32, 1, 8, 4, 20] {
        tmp.extend(v.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 16]);
    files.push(("CLEAR01.TEM".into(), tmp));
    let mut fs = AssetFs::from_files(files);
    let ini = IniFile::parse(BEAM_RULES);
    let art = IniFile::parse(BEAM_ART);
    let rules = yr_rules::Rules::load(&ini, &art);
    let mut map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,24,24\nLocalSize=0,0,24,24\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n\
         [Units]\n\
         0=Americans,LASERH,256,1,1,0,Guard,None\n\
         1=Americans,BOLTU,256,2,1,0,Guard,None\n\
         2=Americans,RADU,256,3,1,0,Guard,None\n\
         3=Americans,GUNNER,256,4,1,0,Guard,None\n\
         4=Americans,BADBEAM,256,5,1,0,Guard,None\n\
         5=Americans,MINDER,256,8,1,0,Guard,None\n\
         [Infantry]\n\
         0=Americans,GARR,256,6,1,0,Guard,0,None\n\
         1=Americans,SHOCK,256,7,1,0,Guard,0,None\n",
    )
    .unwrap();
    map.tiles = (0..24)
        .flat_map(|y| {
            (0..24).map(move |x| yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            })
        })
        .collect();
    let mut session = yr_app::session::setup(&mut fs, &map, &rules, &[], 42).unwrap();
    session.sim = yr_sim::Sim::new(42);
    session
        .sim
        .set_terrain(yr_sim::TerrainGrid::new(0, 0, 24, 24));
    session.owner_colors[usize::from(OWNER_PLAYER)] = [40, 120, 240];
    session.owner_colors[usize::from(OWNER_ENEMY)] = [240, 50, 40];
    (session, rules)
}

fn authored_app(session: Session) -> App {
    let mut app = new_app(String::new(), String::new(), 1);
    app.frame_size = (640, 400);
    let mut rgba = vec![0u8; 1600 * 1200 * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    app.map = Some(yr_render::RenderedMap {
        width: 1600,
        height: 1200,
        rgba,
        terrain_coverage: None,
        lighting: None,
        summary: "Authored beam test map".into(),
        origin_x: -800,
        origin_y: -100,
        scale: 1,
    });
    app.session = Some(session);
    app.view.zoom = 1.0;
    app.center_world_at((10.0, 10.0), (640 - SIDEBAR_W, 400));
    app
}

fn kind_id(session: &Session, name: &str) -> u16 {
    session
        .kinds
        .iter()
        .position(|k| k.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("missing kind {name}")) as u16
}

fn compose_sized(app: &App) -> Vec<u8> {
    let (w, h) = app.frame_size;
    let mut frame = vec![0u8; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    frame
}

fn pixel_at(app: &App, frame: &[u8], cell: (f32, f32), offset: (f32, f32)) -> [u8; 3] {
    let map = app.map.as_ref().unwrap();
    let grid = app.session.as_ref().and_then(|s| s.sim.terrain());
    let (mx, my) = yr_app::interaction::ground_point(map, grid, cell);
    let (cam_x, cam_y) = app.camera.projection(&app.view);
    let sx = (cam_x.project(mx) + f64::from(offset.0) * f64::from(app.view.zoom)).floor() as usize;
    let sy = (cam_y.project(my) + f64::from(offset.1) * f64::from(app.view.zoom)).floor() as usize;
    let i = (sy * app.frame_size.0 as usize + sx) * 4;
    [frame[i], frame[i + 1], frame[i + 2]]
}

fn field_diff(a: &[u8], b: &[u8], size: (u32, u32)) -> Vec<(u32, u32, [u8; 3])> {
    let field_w = size.0.saturating_sub(SIDEBAR_W);
    let mut out = Vec::new();
    for y in 0..size.1 {
        for x in 0..field_w {
            let i = (y as usize * size.0 as usize + x as usize) * 4;
            if a[i..i + 3] != b[i..i + 3] {
                out.push((x, y, [a[i], a[i + 1], a[i + 2]]));
            }
        }
    }
    out
}

fn spawn_unit(kind: u16, x: i32, y: i32, hp: i64, weapon: Option<WeaponSpec>) -> Command {
    Command::Spawn {
        kind,
        x: Fix::from_int(x) + Fix::from_raw(128),
        y: Fix::from_int(y) + Fix::from_raw(128),
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::ZERO,
        hp,
        armor: 0,
        weapon,
    }
}

#[test]
fn authored_beam_weapons_draw_lasers_bolts_rad_and_chrono_waves_with_proof_frames() {
    let proof_dir = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof_dir {
        std::fs::create_dir_all(dir).unwrap();
    }

    // 1. Primary IsLaser with IsHouseColor=yes (player vs enemy colour, default 10 frames).
    let (session, rules) = authored_session(true);
    let laser_kind = kind_id(&session, "LASERH");
    let house_spec = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
    let mut app = authored_app(session);
    app.pending.extend([
        spawn_unit(laser_kind, 7, 10, 500, Some(house_spec)),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 13, 10, 500, None),
    ]);
    app.tick_session();
    let baseline = compose_sized(&app);
    assert!(app.effects.beams.is_empty());
    app.pending.extend([
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    app.tick_session();
    assert_eq!(app.effects.beams.len(), 1);
    let born = app.session.as_ref().unwrap().sim.tick();
    assert_eq!(app.effects.beams[0].born, born);
    assert_eq!(
        app.effects.beams[0].style,
        BeamStyle::Laser {
            duration: 10,
            color: LaserColor::House,
            outer_spread: [0, 0, 0],
        }
    );
    let first = compose_sized(&app);
    let diff = field_diff(&first, &baseline, app.frame_size);
    assert!(!diff.is_empty());
    // Player house colour [40, 120, 240] appears cleanly along the beam.
    assert!(diff.iter().any(|(_, _, rgb)| *rgb == [40, 120, 240]));
    // Muzzle endpoint and midpoint are both lit.
    let mid_px = pixel_at(&app, &first, (10.5, 10.5), (0.0, -2.0));
    assert!(
        mid_px[2] > mid_px[0],
        "player laser should be blue: {mid_px:?}"
    );

    // Advance to middle (age 5) for proof frame, then last frame (age 9), then expired (age 10).
    for _ in 0..5 {
        app.tick_session();
    }
    let mid_frame = compose_sized(&app);
    assert!(!field_diff(&mid_frame, &baseline, app.frame_size).is_empty());
    if let Some(dir) = &proof_dir {
        std::fs::write(
            dir.join("beam-laser-house.png"),
            yr_render::png::encode_rgba(app.frame_size.0, app.frame_size.1, &mid_frame),
        )
        .unwrap();
    }
    for _ in 0..4 {
        app.tick_session();
    }
    assert_eq!(app.effects.beams.len(), 1, "still alive at age 9");
    assert!(!field_diff(&compose_sized(&app), &baseline, app.frame_size).is_empty());
    app.tick_session();
    assert!(app.effects.beams.is_empty(), "expired at age 10");

    // Enemy house-coloured laser uses enemy colour [240, 50, 40].
    let (enemy_session, _) = authored_session(true);
    let mut enemy_app = authored_app(enemy_session);
    enemy_app.pending.extend([
        spawn_unit(laser_kind, 7, 10, 500, None),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 13, 10, 500, Some(house_spec)),
    ]);
    enemy_app.tick_session();
    let enemy_base = compose_sized(&enemy_app);
    enemy_app.pending.extend([
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 2, target: 1 },
    ]);
    enemy_app.tick_session();
    let enemy_frame = compose_sized(&enemy_app);
    let enemy_diff = field_diff(&enemy_frame, &enemy_base, enemy_app.frame_size);
    assert!(enemy_diff.iter().any(|(_, _, rgb)| *rgb == [240, 50, 40]));

    // 2. Elite weapon (ElitePrimary = red fixed laser with spread, 15 frames)
    // and passenger/gunner numbered weapon (mode = Some(1) = magenta FixedLaser, 12 frames).
    let (session, _) = authored_session(true);
    let gunner_kind = kind_id(&session, "GUNNER");
    let mut app = authored_app(session);
    app.pending.extend([
        spawn_unit(laser_kind, 7, 9, 500, None),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(gunner_kind, 7, 11, 500, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 13, 10, 500, None),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
    ]);
    app.tick_session();
    let baseline = compose_sized(&app);
    let s = app.session.as_ref().unwrap();
    let tick = s.sim.tick();
    let target_pos = (
        Fix::from_int(13) + Fix::from_raw(128),
        Fix::from_int(10) + Fix::from_raw(128),
    );
    let events = [
        Event::Fired {
            shooter: 1,
            target: 3,
            mode: None,
            secondary: false,
            follow_up: false,
            elite: true,
        },
        Event::Impact {
            target: 3,
            x: target_pos.0,
            y: target_pos.1,
            origin: Some(ShotOrigin {
                shooter: 1,
                weapon: None,
                damage: 40,
            }),
            flight_from: None,
        },
        Event::Fired {
            shooter: 2,
            target: 3,
            mode: Some(1),
            secondary: false,
            follow_up: false,
            elite: false,
        },
        Event::Impact {
            target: 3,
            x: target_pos.0,
            y: target_pos.1,
            origin: Some(ShotOrigin {
                shooter: 2,
                weapon: None,
                damage: 30,
            }),
            flight_from: None,
        },
    ];
    app.effects.update_with_bank(s, &events, None);
    assert_eq!(app.effects.beams.len(), 2);
    assert_eq!(app.effects.beams[0].style.duration(), 15);
    assert_eq!(
        app.effects.beams[1].style,
        BeamStyle::Laser {
            duration: 12,
            color: LaserColor::Fixed {
                inner: [220, 0, 180],
                outer: [70, 0, 80],
            },
            outer_spread: [0, 0, 0],
        }
    );
    let combined = compose_sized(&app);
    let diff = field_diff(&combined, &baseline, app.frame_size);
    assert!(diff.iter().any(|(_, _, rgb)| *rgb == [255, 40, 40]));
    assert!(diff.iter().any(|(_, _, rgb)| *rgb == [220, 0, 180]));
    assert_eq!(app.effects.beams[0].born, tick);
    if let Some(dir) = &proof_dir {
        for _ in 0..6 {
            app.tick_session();
        }
        std::fs::write(
            dir.join("beam-laser-fixed.png"),
            yr_render::png::encode_rgba(app.frame_size.0, app.frame_size.1, &compose_sized(&app)),
        )
        .unwrap();
    }

    // 3. Electric bolts (normal palette 10/15 and alternate 5/15) + shape changing per frame.
    for (secondary, expected_primary, proof_name) in [
        (false, [81, 81, 255], "beam-bolt-normal.png"),
        (true, [255, 255, 85], "beam-bolt-alt.png"),
    ] {
        let (session, _) = authored_session(true);
        let bolt_kind = kind_id(&session, "BOLTU");
        let mut app = authored_app(session);
        app.pending.extend([
            spawn_unit(bolt_kind, 7, 10, 500, None),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn_unit(bolt_kind, 13, 10, 500, None),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
        ]);
        app.tick_session();
        let baseline = compose_sized(&app);
        let s = app.session.as_ref().unwrap();
        let events = [Event::Fired {
            shooter: 1,
            target: 2,
            mode: None,
            secondary,
            follow_up: false,
            elite: false,
        }];
        app.effects.update_with_bank(s, &events, None);
        assert_eq!(app.effects.beams.len(), 1);
        let f0 = compose_sized(&app);
        assert_eq!(compose_sized(&app), f0, "redraw on same tick is identical");
        let diff0 = field_diff(&f0, &baseline, app.frame_size);
        assert!(diff0.iter().any(|(_, _, rgb)| *rgb == expected_primary));
        assert!(diff0.iter().any(|(_, _, rgb)| *rgb == [255, 255, 255]));
        app.tick_session();
        let f1 = compose_sized(&app);
        assert_ne!(f0, f1, "bolt shape must change between frames");
        for _ in 0..6 {
            app.tick_session();
        }
        if let Some(dir) = &proof_dir {
            std::fs::write(
                dir.join(proof_name),
                yr_render::png::encode_rgba(
                    app.frame_size.0,
                    app.frame_size.1,
                    &compose_sized(&app),
                ),
            )
            .unwrap();
        }
        for _ in 0..7 {
            app.tick_session();
        }
        assert_eq!(app.effects.beams.len(), 1, "last frame age 14");
        app.tick_session();
        assert!(app.effects.beams.is_empty(), "expired at age 15");
    }

    // 4. Radiation beam (Desolator green RadColor) and temporal Chrono beam (ChronoBeamColor).
    for (secondary, expected_color, proof_name) in [
        (false, [0, 255, 0], "beam-rad-deso.png"),
        (true, [128, 200, 255], "beam-rad-chrono.png"),
    ] {
        let (session, _) = authored_session(true);
        let rad_kind = kind_id(&session, "RADU");
        let mut app = authored_app(session);
        app.pending.extend([
            spawn_unit(rad_kind, 7, 10, 500, None),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn_unit(rad_kind, 13, 10, 500, None),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
        ]);
        app.tick_session();
        let baseline = compose_sized(&app);
        let s = app.session.as_ref().unwrap();
        let events = [Event::Fired {
            shooter: 1,
            target: 2,
            mode: None,
            secondary,
            follow_up: false,
            elite: false,
        }];
        app.effects.update_with_bank(s, &events, None);
        assert_eq!(app.effects.beams.len(), 1);
        let f0 = compose_sized(&app);
        let diff = field_diff(&f0, &baseline, app.frame_size);
        assert!(diff.iter().any(|(_, _, rgb)| *rgb == expected_color));
        for _ in 0..7 {
            app.tick_session();
        }
        if let Some(dir) = &proof_dir {
            std::fs::write(
                dir.join(proof_name),
                yr_render::png::encode_rgba(
                    app.frame_size.0,
                    app.frame_size.1,
                    &compose_sized(&app),
                ),
            )
            .unwrap();
        }
        for _ in 0..7 {
            app.tick_session();
        }
        assert_eq!(app.effects.beams.len(), 1, "last frame age 14");
        app.tick_session();
        assert!(app.effects.beams.is_empty(), "expired at age 15");
    }
}

#[test]
fn beam_survives_same_tick_death_supports_buildings_windows_cap_and_hostile_rules() {
    let (session, rules) = authored_session(true);
    let laser_kind = kind_id(&session, "LASERH");
    let tower_kind = kind_id(&session, "TOWER");
    let garr_kind = kind_id(&session, "GARR");
    let bad_kind = kind_id(&session, "BADBEAM");
    let house_spec = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
    let mut app = authored_app(session);
    app.pending.extend([
        // Both 1 HP units start on the same side so tick 1 is peaceful.
        spawn_unit(laser_kind, 7, 10, 1, Some(house_spec)),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 12, 10, 1, Some(house_spec)),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        Command::PlaceBuilding {
            kind: tower_kind,
            x: 8,
            y: 13,
            w: 2,
            h: 2,
            hp: 300,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: yr_sim::Role::Combat,
        },
        spawn_unit(bad_kind, 6, 8, 200, None),
    ]);
    app.tick_session();
    assert!(app.effects.beams.is_empty());
    // Both units fire lethal beams at each other and die on the exact same tick.
    app.pending.extend([
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
        Command::Attack { id: 2, target: 1 },
    ]);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let tick = s.sim.tick();
    assert!(s.sim.units().iter().all(|u| u.id != 1 && u.id != 2));
    assert_eq!(app.effects.beams.len(), 2);
    assert!(app.effects.beams.iter().all(|b| b.born == tick));
    assert_eq!(app.effects.beams[0].shooter, 1);
    assert_eq!(app.effects.beams[1].shooter, 2);
    assert_eq!(
        app.effects.beams[0].to,
        (
            Fix::from_int(12) + Fix::from_raw(128),
            Fix::from_int(10) + Fix::from_raw(128)
        )
    );
    assert_eq!(
        app.effects.beams[1].to,
        (
            Fix::from_int(7) + Fix::from_raw(128),
            Fix::from_int(10) + Fix::from_raw(128)
        )
    );
    // Keep drawing the beams after both shooter and target are gone.
    let frame = compose_sized(&app);
    assert!(frame
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[..3] == [40, 120, 240]));

    // Building shooter (#1806 readiness), garrison window (ordinary and elite), and hostile weapon.
    let s = app.session.as_ref().unwrap();
    let ground_hit = (
        Fix::from_int(14) + Fix::from_raw(128),
        Fix::from_int(13) + Fix::from_raw(128),
    );
    let events = [
        Event::Fired {
            shooter: 3, // TOWER building
            target: 99, // bare ground / missing entity resolved via Impact
            mode: None,
            secondary: false,
            follow_up: false,
            elite: false,
        },
        Event::Impact {
            target: 99,
            x: ground_hit.0,
            y: ground_hit.1,
            origin: Some(ShotOrigin {
                shooter: 3,
                weapon: house_spec.source,
                damage: 25,
            }),
            flight_from: None,
        },
        Event::GarrisonFired {
            elite: false,
            building: 3,
            shooter: 50,
            kind: garr_kind,
            slot: 0,
            target: 99,
        },
        Event::Impact {
            target: 99,
            x: ground_hit.0,
            y: ground_hit.1,
            origin: Some(ShotOrigin {
                shooter: 50,
                weapon: None,
                damage: 30,
            }),
            flight_from: None,
        },
        Event::GarrisonFired {
            elite: true,
            building: 3,
            shooter: 51,
            kind: garr_kind,
            slot: 1,
            target: 99,
        },
        Event::Impact {
            target: 99,
            x: ground_hit.0,
            y: ground_hit.1,
            origin: Some(ShotOrigin {
                shooter: 51,
                weapon: None,
                damage: 30,
            }),
            flight_from: None,
        },
        // Hostile weapon draws nothing.
        Event::Fired {
            shooter: 4,
            target: 3,
            mode: None,
            secondary: false,
            follow_up: false,
            elite: false,
        },
    ];
    app.effects.beams.clear();
    app.effects.update_with_bank(s, &events, None);
    assert_eq!(app.effects.beams.len(), 3);
    assert!(app.effects.beams[0].from_foundation.is_some());
    assert_eq!(app.effects.beams[0].to, ground_hit);
    assert_eq!(
        app.effects.beams[1].style,
        BeamStyle::RadBeam {
            color: [0, 255, 0],
            duration: 15,
            amplitude: 40,
        }
    );
    assert_eq!(
        app.effects.beams[2].style,
        BeamStyle::RadBeam {
            color: [128, 200, 255],
            duration: 15,
            amplitude: 40,
        }
    );

    // Cap at MAX_BEAMS.
    app.effects.beams.clear();
    let flood: Vec<_> = (0..yr_app::effects::MAX_BEAMS + 12)
        .flat_map(|_| {
            [
                Event::Fired {
                    shooter: 3,
                    target: 99,
                    mode: None,
                    secondary: false,
                    follow_up: false,
                    elite: false,
                },
                Event::Impact {
                    target: 99,
                    x: ground_hit.0,
                    y: ground_hit.1,
                    origin: Some(ShotOrigin {
                        shooter: 3,
                        weapon: house_spec.source,
                        damage: 25,
                    }),
                    flight_from: None,
                },
            ]
        })
        .collect();
    app.effects.update_with_bank(s, &flood, None);
    assert_eq!(app.effects.beams.len(), yr_app::effects::MAX_BEAMS);

    // Missing PALETTE.PAL causes electric bolts to produce nothing without crashing.
    let (no_pal, _) = authored_session(false);
    let bolt_kind = kind_id(&no_pal, "BOLTU");
    let mut no_pal_app = authored_app(no_pal);
    no_pal_app.pending.extend([
        spawn_unit(bolt_kind, 7, 10, 200, None),
        spawn_unit(bolt_kind, 11, 10, 200, None),
    ]);
    no_pal_app.tick_session();
    let s = no_pal_app.session.as_ref().unwrap();
    no_pal_app.effects.update_with_bank(
        s,
        &[Event::Fired {
            shooter: 1,
            target: 2,
            mode: None,
            secondary: false,
            follow_up: false,
            elite: false,
        }],
        None,
    );
    assert!(no_pal_app.effects.beams.is_empty());
}

#[test]
fn beam_sight_masks_hidden_ends_and_depth_orders_behind_foreground_building() {
    let (mut session, rules) = authored_session(true);
    let laser_kind = kind_id(&session, "LASERH");
    let tower_kind = kind_id(&session, "TOWER");
    let house_spec = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
    // Only player units give sight; set sight radius to 2 cells for every kind.
    let sight_table = vec![2u8; session.kinds.len()];
    session.sim.enable_exploration(sight_table);
    session.explored_terrain_fog = true;
    let mut app = authored_app(session);
    app.pending.extend([
        // Hidden enemy shooter at (4, 10)
        spawn_unit(laser_kind, 4, 10, 500, Some(house_spec)),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        },
        // Visible player target at (10, 10) with sight radius 2 -> visible cells around x=8..12
        spawn_unit(laser_kind, 10, 10, 500, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
        // Completely hidden enemy pair far away at (1, 2) -> (3, 2)
        spawn_unit(laser_kind, 1, 2, 500, Some(house_spec)),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
        spawn_unit(laser_kind, 3, 2, 500, None),
        Command::AssignOwner {
            id: 4,
            owner: OWNER_ENEMY,
        },
    ]);
    app.tick_session();
    // Enemy 1 may auto-fire on tick 1; clear transient beams to take a clean baseline
    // and then fire on a fresh tick via direct events or after cooldown.
    app.effects.beams.clear();
    let baseline = compose_sized(&app);
    // Verify enemy at (4,10) is indeed outside player sight while (10,10) is inside.
    {
        let sight = app.session.as_ref().unwrap().sight();
        assert!(!sight.cell(4, 10));
        assert!(!sight.cell(6, 10));
        assert!(sight.cell(9, 10));
        assert!(sight.cell(10, 10));
        assert!(!sight.cell(1, 2));
        assert!(!sight.cell(3, 2));
    }
    // Hidden enemy (1) fires at visible player (2), AND hidden (3) fires at hidden (4).
    {
        let s = app.session.as_ref().unwrap();
        let events = [
            Event::Fired {
                shooter: 1,
                target: 2,
                mode: None,
                secondary: false,
                follow_up: false,
                elite: false,
            },
            Event::Fired {
                shooter: 3,
                target: 4,
                mode: None,
                secondary: false,
                follow_up: false,
                elite: false,
            },
        ];
        app.effects.update_with_bank(s, &events, None);
    }
    assert_eq!(
        app.effects.beams.len(),
        1,
        "completely hidden beam must not be kept"
    );
    let partial = compose_sized(&app);
    // Hidden shooter end (4,10) and (5,10) must not draw any beam pixels.
    assert_eq!(
        pixel_at(&app, &partial, (4.5, 10.5), (0.0, 0.0)),
        pixel_at(&app, &baseline, (4.5, 10.5), (0.0, 0.0))
    );
    assert_eq!(
        pixel_at(&app, &partial, (5.5, 10.5), (0.0, 0.0)),
        pixel_at(&app, &baseline, (5.5, 10.5), (0.0, 0.0))
    );
    // Visible segment near (9.5, 10.5) must draw in enemy red.
    let visible_diff = field_diff(&partial, &baseline, app.frame_size);
    assert!(
        visible_diff.iter().any(|(_, _, rgb)| *rgb == [240, 50, 40]),
        "visible end of beam from hidden shooter must still draw"
    );

    // Reverse: visible player (2) fires into fog at hidden enemy (1).
    app.effects.beams.clear();
    let s = app.session.as_ref().unwrap();
    app.effects.update_with_bank(
        s,
        &[Event::Fired {
            shooter: 2,
            target: 1,
            mode: None,
            secondary: false,
            follow_up: false,
            elite: false,
        }],
        None,
    );
    let outward = compose_sized(&app);
    assert_eq!(
        pixel_at(&app, &outward, (4.5, 10.5), (0.0, 0.0)),
        pixel_at(&app, &baseline, (4.5, 10.5), (0.0, 0.0))
    );
    assert!(field_diff(&outward, &baseline, app.frame_size)
        .iter()
        .any(|(_, _, rgb)| *rgb == [40, 120, 240]));

    // Depth test: foreground building covers a beam behind it, while a beam in front draws over it.
    let (session, _) = authored_session(true);
    let mut app = authored_app(session);
    app.pending.push(Command::PlaceBuilding {
        kind: tower_kind,
        x: 9,
        y: 9,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    });
    app.tick_session();
    let baseline = compose_sized(&app);
    let tick = app.session.as_ref().unwrap().sim.tick();
    // Building fallback diamond sits around centre (10.0, 10.0) in player colour [40, 120, 240].
    let building_pixels: Vec<usize> = (0..(app.frame_size.0 * app.frame_size.1) as usize)
        .filter(|&p| {
            let x = p % app.frame_size.0 as usize;
            x < (app.frame_size.0 - SIDEBAR_W) as usize
                && baseline[p * 4..p * 4 + 3] == [40, 120, 240]
        })
        .collect();
    assert!(!building_pixels.is_empty());

    // Rear beam from (8.5, 10.0) to (10.0, 8.5) passes across the upper part of the
    // building diamond on screen while sorting behind its (9..11, 9..11) footprint.
    app.effects.beams.push(yr_app::effects::Beam {
        shooter: 10,
        owner: OWNER_ENEMY,
        from: (Fix::from_raw(8 * 256 + 128), Fix::from_int(10)),
        window_cell: None,
        from_offset: (0.0, 0.0),
        to: (Fix::from_int(10), Fix::from_raw(8 * 256 + 128)),
        to_offset: (0.0, 0.0),
        from_foundation: None,
        to_foundation: None,
        born: tick,
        style: BeamStyle::Laser {
            duration: 10,
            color: LaserColor::Fixed {
                inner: [255, 0, 0],
                outer: [120, 0, 0],
            },
            outer_spread: [0, 0, 0],
        },
    });
    let rear_frame = compose_sized(&app);
    assert!(
        building_pixels
            .iter()
            .all(|&p| rear_frame[p * 4..p * 4 + 3] == [40, 120, 240]),
        "foreground building must cover every pixel of a rear beam"
    );
    assert!(
        field_diff(&rear_frame, &baseline, app.frame_size)
            .iter()
            .any(|(_, _, rgb)| *rgb == [255, 0, 0]),
        "rear beam ends outside the building must still be visible"
    );

    // Front beam with midpoint (11.0, 11.0) sorts in front of (9..11, 9..11) and draws
    // directly across the building diamond.
    app.effects.beams[0].from = (Fix::from_raw(10 * 256 + 128), Fix::from_raw(11 * 256 + 128));
    app.effects.beams[0].to = (Fix::from_raw(11 * 256 + 128), Fix::from_raw(10 * 256 + 128));
    app.effects.beams[0].from_offset = (0.0, -20.0);
    let front_frame = compose_sized(&app);
    assert!(
        building_pixels
            .iter()
            .any(|&p| front_frame[p * 4..p * 4 + 3] != [40, 120, 240]),
        "front beam must draw over a rear building"
    );
}

#[test]
fn beam_drawing_preserves_state_hash_and_save_and_loaded_match_starts_without_beams() {
    let setup = || {
        let (session, rules) = authored_session(true);
        let laser_kind = kind_id(&session, "LASERH");
        let bolt_kind = kind_id(&session, "BOLTU");
        let rad_kind = kind_id(&session, "RADU");
        let laser = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
        let bolt = WeaponSpec::from_rules(&rules, "NormalBolt").unwrap();
        let rad = WeaponSpec::from_rules(&rules, "DesoBeam").unwrap();
        let mut app = authored_app(session);
        app.pending.extend([
            spawn_unit(laser_kind, 7, 9, 500, Some(laser)),
            spawn_unit(bolt_kind, 7, 10, 500, Some(bolt)),
            spawn_unit(rad_kind, 7, 11, 500, Some(rad)),
            spawn_unit(laser_kind, 12, 10, 2000, None),
            Command::AssignOwner {
                id: 4,
                owner: OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 4 },
            Command::Attack { id: 2, target: 4 },
            Command::Attack { id: 3, target: 4 },
        ]);
        app
    };
    let mut drawn = setup();
    let mut headless = setup();
    let mut saw_beams = false;
    for _ in 0..25 {
        drawn.tick_session();
        headless.tick_session();
        let _ = compose_sized(&drawn);
        let s_drawn = drawn.session.as_ref().unwrap();
        let s_headless = headless.session.as_ref().unwrap();
        assert_eq!(s_drawn.sim.state_hash(), s_headless.sim.state_hash());
        let save_drawn = yr_app::snapshot::encode(s_drawn).unwrap();
        let save_headless = yr_app::snapshot::encode(s_headless).unwrap();
        assert_eq!(save_drawn, save_headless);
        if drawn.effects.beams.len() == 3 && !saw_beams {
            saw_beams = true;
            // Restoring a match starts with no beams, like other transients.
            let (mut fresh, _) = authored_session(true);
            yr_app::snapshot::restore(&mut fresh, &save_drawn).unwrap();
            let mut loaded_app = authored_app(fresh);
            let session = loaded_app.session.take().unwrap();
            loaded_app.install_session(session);
            assert!(loaded_app.effects.beams.is_empty());
        }
    }
    assert!(saw_beams, "expected all three beam kinds to fire");
}

#[test]
fn split_impacts_draw_beams_from_the_parent_impact_and_evict_the_oldest() {
    let (mut session, rules) = authored_session(true);
    let laser_kind = kind_id(&session, "LASERH");
    let spec = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
    let source = spec.source.unwrap();
    // Two player units so the scene knows both ends; no combat happens.
    session.sim.step(&[
        spawn_unit(laser_kind, 7, 10, 500, None),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 13, 10, 500, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
    ]);
    session.sim.drain_events();
    let mut app = authored_app(session);
    let s = app.session.as_ref().unwrap();
    let from = (Fix::from_int(10), Fix::from_int(10));
    let split = |target: u32, x: i32| Event::SplitImpact {
        target,
        x: Fix::from_int(x),
        y: Fix::from_int(10),
        from,
        origin: Some(ShotOrigin {
            shooter: 1,
            weapon: Some(source),
            damage: 30,
        }),
    };
    app.effects.update_with_bank(s, &[split(2, 13)], None);
    assert_eq!(app.effects.beams.len(), 1);
    let beam = app.effects.beams[0];
    assert_eq!(beam.from, from, "the beam starts at the parent impact");
    assert_eq!(beam.to, (Fix::from_int(13), Fix::from_int(10)));
    assert_eq!(beam.style.duration(), 10);

    // A volley past the cap keeps the newest beams and drops the oldest.
    let volley: Vec<Event> = (0..300).map(|i| split(0, 8 + (i % 5))).collect();
    app.effects.update_with_bank(s, &volley, None);
    assert_eq!(app.effects.beams.len(), 256);
    assert_eq!(
        app.effects.beams[0].to,
        (Fix::from_int(8 + (44 % 5)), Fix::from_int(10)),
        "the oldest 45 beams were evicted"
    );
}

#[test]
fn split_beams_stay_hidden_without_sight() {
    let (mut session, rules) = authored_session(true);
    let laser_kind = kind_id(&session, "LASERH");
    let spec = WeaponSpec::from_rules(&rules, "HouseLaser").unwrap();
    let source = spec.source.unwrap();
    session
        .sim
        .enable_exploration(vec![2u8; session.kinds.len()]);
    session.explored_terrain_fog = true;
    session.sim.step(&[
        spawn_unit(laser_kind, 2, 2, 500, None),
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        spawn_unit(laser_kind, 20, 20, 500, None),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
    ]);
    session.sim.drain_events();
    let mut app = authored_app(session);
    let s = app.session.as_ref().unwrap();
    let far = Event::SplitImpact {
        target: 2,
        x: Fix::from_int(20),
        y: Fix::from_int(20),
        from: (Fix::from_int(19), Fix::from_int(20)),
        origin: Some(ShotOrigin {
            shooter: 2,
            weapon: Some(source),
            damage: 30,
        }),
    };
    app.effects.update_with_bank(s, &[far], None);
    assert!(app.effects.beams.is_empty(), "hidden splits draw nothing");
    let near = Event::SplitImpact {
        target: 1,
        x: Fix::from_int(2),
        y: Fix::from_int(2),
        from: (Fix::from_int(3), Fix::from_int(2)),
        origin: Some(ShotOrigin {
            shooter: 2,
            weapon: Some(source),
            damage: 30,
        }),
    };
    app.effects.update_with_bank(s, &[near], None);
    assert_eq!(app.effects.beams.len(), 1, "a split in sight is drawn");
    // The split keeps the firer's house for house-coloured beams.
    assert_eq!(app.effects.beams[0].owner, OWNER_ENEMY);
}

/// Arm the towers and coils of an authored match as a new one would.
fn arm_defences(session: &mut Session, rules: &yr_rules::Rules) {
    let kinds = session.kinds.clone();
    session.sim.configure_target_rules(&kinds, rules);
    session.sim.configure_defences(&kinds, rules);
    session.sim.configure_prism_support(&kinds, rules);
    session.sim.configure_overpower(&kinds, rules);
}

fn own_site(kind: u16, x: u16, y: u16, size: u16) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: size,
        h: size,
        hp: 300,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }
}

fn spawn_enemy(app: &mut App, x: i32, y: i32) {
    let kind = kind_id(app.session.as_ref().unwrap(), "MTNK");
    let id = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.extend([
        spawn_unit(kind, x, y, 100_000, None),
        Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        },
    ]);
    app.tick_session();
}

#[test]
fn a_helping_tower_aims_at_the_top_of_the_one_that_fires() {
    let (mut session, rules) = authored_session(true);
    arm_defences(&mut session, &rules);
    let helper = kind_id(&session, "HELPER");
    let mut app = authored_app(session);
    // The first tower reaches the enemy. The second stands too far back.
    app.pending
        .extend([own_site(helper, 9, 9, 2), own_site(helper, 3, 9, 2)]);
    app.tick_session();
    spawn_enemy(&mut app, 18, 10);
    let [support, shot] = app.effects.beams[..] else {
        panic!("one helper and one shot: {:?}", app.effects.beams);
    };
    let at = |n| Fix::from_int(n);
    assert_eq!((support.shooter, shot.shooter), (2, 1));
    assert_eq!(support.to, (at(10), at(10)), "the firing tower");
    assert_eq!(
        support.to_offset,
        yr_render::firing_offset(0, [0, 0, 420]),
        "PrismSupportHeight above its foot"
    );
    assert!(support.to_offset.1 < -50.0, "{:?}", support.to_offset);
    let high = yr_render::firing_offset(0, [0, 0, 378]);
    assert_eq!((support.from_offset, shot.from_offset), (high, high));
    assert_eq!(shot.to_offset, (0.0, 0.0), "a shot lands on its target");
    assert!(matches!(
        support.style,
        BeamStyle::Laser {
            color: LaserColor::Fixed { .. },
            ..
        }
    ));
    // The picture has the helper's beam up there and not at the foot.
    app.effects.beams.truncate(1);
    let with = compose_sized(&app);
    app.effects.beams.clear();
    let without = compose_sized(&app);
    let lit = field_diff(&with, &without, app.frame_size);
    let (top, bottom) = lit.iter().fold((u32::MAX, 0), |(top, bottom), &(_, y, _)| {
        (top.min(y), bottom.max(y))
    });
    let foot = {
        let map = app.map.as_ref().unwrap();
        let grid = app.session.as_ref().and_then(|s| s.sim.terrain());
        let (_, y) = yr_app::interaction::ground_point(map, grid, (10.0, 10.0));
        app.camera.projection(&app.view).1.project(y)
    };
    // The helper stands six cells to the west, which is 90 pixels further up.
    let start = foot - 90.0 + f64::from(support.from_offset.1);
    let end = foot + f64::from(support.to_offset.1);
    for (row, expected) in [(top, start), (bottom, end)] {
        assert!(
            (f64::from(row) - expected).abs() < 3.0,
            "lit rows {top}..{bottom}, from {start} to {end}"
        );
    }
}

#[test]
fn a_charged_coil_shows_and_saves_its_second_weapon() {
    let (session, rules) = authored_session(true);
    let coil = kind_id(&session, "COIL");
    let shock = kind_id(&session, "SHOCK");
    let style = |weapon: &str| {
        let palette = yr_formats::Palette::parse(&sample_palette_bytes()).unwrap();
        BeamStyle::for_weapon(
            &rules,
            &IniFile::parse(BEAM_RULES),
            rules.weapons.get(weapon).unwrap(),
            Some(&palette),
        )
    };
    let (normal, charged) = (style("NormalBolt"), style("AltBolt"));
    assert_ne!(normal, charged);
    for (trooper, expected) in [(false, normal), (true, charged)] {
        let (mut session, rules) = authored_session(true);
        arm_defences(&mut session, &rules);
        let mut app = authored_app(session);
        app.pending.extend([own_site(coil, 10, 10, 1)]);
        app.tick_session();
        if trooper {
            app.pending.extend([
                spawn_unit(
                    shock,
                    9,
                    10,
                    100,
                    WeaponSpec::from_rules(&rules, "NormalBolt"),
                ),
                Command::AssignOwner {
                    id: 2,
                    owner: OWNER_PLAYER,
                },
                Command::Attack { id: 2, target: 1 },
            ]);
            app.tick_session();
        }
        app.effects.beams.clear();
        spawn_enemy(&mut app, 16, 10);
        let bolt = app.effects.beams.iter().find(|b| b.shooter == 1).unwrap();
        assert_eq!(Some(bolt.style), expected, "charged: {trooper}");
        // The flash is part of the match's short history, so a save made
        // now has to load and keep it.
        let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let (mut fresh, rules) = authored_session(true);
        arm_defences(&mut fresh, &rules);
        yr_app::snapshot::restore(&mut fresh, &saved).unwrap();
        assert_eq!(yr_app::snapshot::encode(&fresh).unwrap(), saved);
    }
}
