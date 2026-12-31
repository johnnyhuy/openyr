use super::*;
use std::path::Path;
use yr_sim::{Command, Fix, Role, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER};

struct Install(PathBuf);
impl Drop for Install {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shp(w: u16, h: u16, frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for v in [0u16, w, h, frames.len() as u16] {
        bytes.extend(v.to_le_bytes());
    }
    let area = usize::from(w) * usize::from(h);
    for i in 0..frames.len() {
        for v in [0u16, 0, w, h] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(1u32.to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend((8 + 24 * frames.len() + area * i).to_le_bytes()[..4].iter());
    }
    for frame in frames {
        assert_eq!(frame.len(), area);
        bytes.extend(frame);
    }
    assert!(yr_formats::ShpFile::parse(&bytes).is_ok());
    bytes
}

fn bar_vxl(colour: u8) -> Vec<u8> {
    let size = [16u8, 5, 6];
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
        1f32, 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -2., -2.5, 4., 14., 2.5, 10.,
    ] {
        bytes.extend(v.to_le_bytes());
    }
    bytes.extend(size);
    bytes.push(4);
    assert!(yr_formats::VxlFile::parse(&bytes).is_ok());
    bytes
}

fn iso_pack_rect(x0: u16, y0: u16, x1: u16, y1: u16) -> String {
    let mut raw = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            raw.extend(x.to_le_bytes());
            raw.extend(y.to_le_bytes());
            raw.extend([0; 7]);
        }
    }
    raw.extend([0; 4]);
    let mut packed = Vec::new();
    for slice in raw.chunks(220) {
        let mut lzo = vec![17 + slice.len() as u8];
        lzo.extend_from_slice(slice);
        lzo.extend([0x11, 0, 0]);
        packed.extend((lzo.len() as u16).to_le_bytes());
        packed.extend((slice.len() as u16).to_le_bytes());
        packed.extend(lzo);
    }
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in packed.chunks(3) {
        let n = (usize::from(part[0]) << 16)
            | (usize::from(*part.get(1).unwrap_or(&0)) << 8)
            | usize::from(*part.get(2).unwrap_or(&0));
        out.push(ALPHABET[(n >> 18) & 63] as char);
        out.push(ALPHABET[(n >> 12) & 63] as char);
        out.push(if part.len() > 1 {
            ALPHABET[(n >> 6) & 63] as char
        } else {
            '='
        });
        out.push(if part.len() > 2 {
            ALPHABET[n & 63] as char
        } else {
            '='
        });
    }
    out
}

fn tile_60x30() -> Vec<u8> {
    let mut data = Vec::new();
    for n in [1u32, 1, 60, 30, 20] {
        data.extend(n.to_le_bytes());
    }
    data.extend([0; 20]);
    for n in [32i32, -16, 4, 4, 0] {
        data.extend(n.to_le_bytes());
    }
    data.extend([0, 13, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0]);
    for row in 0..30 {
        let width = 4 * if row < 15 { row + 1 } else { 29 - row };
        data.extend(std::iter::repeat_n(1u8, width));
    }
    assert!(yr_formats::TmpFile::parse(&data).is_ok());
    data
}

fn fixture(extra_structures: &str) -> Install {
    let path = std::env::temp_dir().join(format!(
        "openyr-building-turret-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&path).unwrap();
    let mut palette = vec![0u8; 768];
    for (i, rgb) in [
        (1, [8, 12, 8]),
        (2, [0, 63, 0]),
        (3, [63, 63, 0]),
        (4, [60, 20, 60]),
    ] {
        palette[i * 3..i * 3 + 3].copy_from_slice(&rgb);
    }
    for i in 16..=31 {
        palette[i * 3] = 63 - 3 * (i - 16) as u8;
    }
    for pal in ["ISOTEM.PAL", "UNITTEM.PAL", "ANIM.PAL"] {
        std::fs::write(path.join(pal), &palette).unwrap();
    }
    std::fs::write(
        path.join("RULESMD.INI"),
        "[MultiplayerDialogSettings]\nUnitCount=0\n\
         [Colors]\nRed=0,255,255\nBlue=170,255,255\nLightGrey=0,0,170\n\
         [Americans]\nColor=Blue\n[Russians]\nColor=Red\n[Neutral]\nColor=LightGrey\n\
         [General]\nBuildupTime=0.01\nRefundPercent=0.5\nBuildSpeed=0.001\n\
         [BuildingTypes]\n0=GACNST\n1=GAPOWR\n2=GAREFN\n3=GAWEAP\n4=GAPILE\n5=TOWER\n6=STATUE\n\
         [VehicleTypes]\n0=AMCV\n1=CMIN\n2=MTNK\n[InfantryTypes]\n0=E1\n1=ENGI\n[AircraftTypes]\n0=ORCA\n\
         [GACNST]\nOwner=Americans\nStrength=500\nCost=100\nSight=8\nFactory=BuildingType\nConstructionYard=yes\nTechLevel=1\n\
         [GAPOWR]\nOwner=Americans\nStrength=500\nCost=100\nPrerequisite=GACNST\nTechLevel=1\n\
         [GAREFN]\nOwner=Americans\nStrength=500\nCost=100\nPrerequisite=GACNST\nTechLevel=1\n\
         [GAWEAP]\nOwner=Americans\nStrength=500\nCost=100\nPrerequisite=GACNST\nTechLevel=1\n\
         [GAPILE]\nOwner=Americans\nStrength=500\nCost=100\nPrerequisite=GACNST\nTechLevel=1\n\
         [AMCV]\nOwner=Americans\nStrength=500\nCost=100\nSpeed=4\nTechLevel=1\n\
         [CMIN]\nOwner=Americans\nStrength=500\nCost=100\nSpeed=4\nHarvester=yes\nTechLevel=1\n\
         [MTNK]\nOwner=Americans\nStrength=500\nCost=100\nSpeed=4\nTechLevel=1\n\
         [E1]\nOwner=Americans\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\n\
         [ORCA]\nOwner=Americans\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\n\
         [ENGI]\nOwner=Americans\nStrength=100\nCost=100\nTechLevel=1\nSpeed=4\nSight=4\nEngineer=yes\n\
         [TOWER]\nOwner=Americans\nStrength=500\nCost=10\nTechLevel=1\nPrerequisite=GACNST\nAdjacent=8\n\
         Sight=8\nPrimary=Zap\nCapturable=true\nTurret=yes\nTurretAnim=TOWTUR\nTurretAnimIsVoxel=yes\n\
         TurretAnimX=0\nTurretAnimY=4\nTurretAnimZAdjust=-20\n\
         [STATUE]\nStrength=500\nSight=0\nTurret=yes\nTurretAnim=TOWTUR\nTurretAnimIsVoxel=yes\n\
         TurretAnimX=0\nTurretAnimY=-24\nTurretAnimZAdjust=-40\n\
         [Zap]\nDamage=10\nROF=10\nRange=8\nSpeed=100\nProjectile=ZapProj\nWarhead=ZapWH\nAnim=FLASH\n\
         [ZapProj]\nInviso=yes\nAG=yes\n\
         [ZapWH]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    )
    .unwrap();
    std::fs::write(
        path.join("ARTMD.INI"),
        "[GACNST]\nFoundation=1x1\n[GAPOWR]\nFoundation=1x1\n[GAREFN]\nFoundation=1x1\n\
         [GAWEAP]\nFoundation=1x1\n[GAPILE]\nFoundation=1x1\n\
         [TOWER]\nFoundation=1x1\nNewTheater=yes\nBuildup=TOWMK\nPrimaryFireFLH=80,0,40\n\
         [STATUE]\nFoundation=1x1\nNewTheater=yes\n[ENGI]\n[FLASH]\nRate=450\nLoopEnd=2\n",
    )
    .unwrap();
    let packed = iso_pack_rect(10, 10, 22, 22);
    std::fs::write(
        path.join("TURRET.MAP"),
        format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n\
             [IsoMapPack5]\n1={packed}\n[Structures]\n{extra_structures}"
        ),
    )
    .unwrap();
    std::fs::write(
        path.join("TEMPERATMD.INI"),
        "[TileSet0000]\nFileName=Clear\nTilesInSet=1\n",
    )
    .unwrap();
    std::fs::write(path.join("CLEAR01.TEM"), tile_60x30()).unwrap();
    let dummy = shp(1, 1, &[vec![1], vec![0]]);
    for id in [
        "GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE", "AMCV", "CMIN", "E1", "ORCA",
    ] {
        std::fs::write(path.join(format!("{id}.SHP")), &dummy).unwrap();
    }
    let base = shp(
        14,
        14,
        &[vec![3; 196], vec![4; 196], vec![0; 196], vec![0; 196]],
    );
    std::fs::write(path.join("TOWER.SHP"), &base).unwrap();
    std::fs::write(path.join("STATUE.SHP"), &base).unwrap();
    std::fs::write(
        path.join("TOWMK.SHP"),
        shp(
            14,
            14,
            &[vec![4; 196], vec![4; 196], vec![0; 196], vec![0; 196]],
        ),
    )
    .unwrap();
    let mut car_frames = vec![vec![2; 56 * 56]; 8];
    car_frames.extend(vec![vec![0; 56 * 56]; 8]);
    std::fs::write(path.join("MTNK.SHP"), shp(56, 56, &car_frames)).unwrap();
    std::fs::write(path.join("ENGI.SHP"), shp(8, 8, &vec![vec![2; 64]; 16])).unwrap();
    std::fs::write(
        path.join("FLASH.SHP"),
        shp(4, 4, &[vec![3; 16], vec![3; 16]]),
    )
    .unwrap();
    std::fs::write(path.join("TOWTUR.VXL"), bar_vxl(18)).unwrap();
    Install(path)
}

fn build_app(dir: &Path) -> App {
    let root = dir.to_str().unwrap();
    let map = yr_render::render_map_background(root, "TURRET.MAP", 1).unwrap();
    let bank = yr_render::sprites::SpriteBank::open(root, "TURRET.MAP").unwrap();
    let mut fs = AssetFs::open(dir).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let parsed_map =
        MapFile::parse(std::str::from_utf8(fs.read("TURRET.MAP").unwrap()).unwrap()).unwrap();
    let mut session = yr_app::session::setup(&mut fs, &parsed_map, &rules, &[], 42).unwrap();
    session.sim.set_ai(None);
    session.sim.set_credits(10_000);
    session.owner_colors = [
        [220, 30, 30],
        [30, 80, 230],
        [230, 200, 30],
        [170, 170, 170],
    ];
    let mut app = new_app(root.into(), "TURRET.MAP".into(), 1);
    app.map = Some(map);
    app.sprites = Some(std::cell::RefCell::new(bank));
    app.install_session(session);
    app
}

fn render_with_terrain(app: &mut App) -> Vec<u8> {
    let mut frame = vec![0u8; (WIN_W * WIN_H * 4) as usize];
    let mut terrain = std::mem::take(&mut app.terrain_frame);
    app.draw_frame(&mut frame, WIN_W, WIN_H, Instant::now(), &mut terrain);
    app.terrain_frame = terrain;
    frame
}

fn count_colour(frame: &[u8], pred: impl Fn([u8; 4]) -> bool) -> usize {
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .filter(|&p| pred(p))
        .count()
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] > 140 && p[1] < 80 && p[2] < 80
}
fn is_blue(p: [u8; 4]) -> bool {
    p[2] > 140 && p[0] < 80 && p[1] < 100
}
fn is_green(p: [u8; 4]) -> bool {
    p[1] > 180 && p[0] < 40 && p[2] < 40
}

fn kind_id(app: &App, name: &str) -> u16 {
    app.session
        .as_ref()
        .unwrap()
        .kinds
        .iter()
        .position(|k| k == name)
        .unwrap() as u16
}

fn spawn(
    app: &mut App,
    kind: u16,
    x: Fix,
    y: Fix,
    owner: u8,
    loco: yr_sim::terrain::Loco,
    speed: Fix,
) -> u32 {
    let id = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.extend([
        Command::Spawn {
            kind,
            x,
            y,
            loco,
            speed,
            hp: 400,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

#[test]
fn building_turret_follows_depth_construction_firing_capture_sale_and_terrain_cache() {
    let dir = fixture("");
    let mut app = build_app(&dir.0);
    let (tower_kind, car_kind) = (kind_id(&app, "TOWER"), kind_id(&app, "MTNK"));
    let yard_cell = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER)
        .unwrap()
        .cell;
    let site = (yard_cell.0 + 2, yard_cell.1 + 2);
    app.center_world_at(
        (f32::from(site.0) + 0.5, f32::from(site.1) + 0.5),
        (WIN_W - SIDEBAR_W, WIN_H),
    );

    // Real yard build + placement: turret stays hidden during buildup and appears afterwards.
    let slot = app
        .session
        .as_ref()
        .unwrap()
        .buildables
        .iter()
        .position(|b| b.id == "TOWER")
        .unwrap();
    let produce = app
        .session
        .as_ref()
        .unwrap()
        .production_click(slot, false, &[])
        .unwrap();
    app.pending.push(produce);
    for _ in 0..30 {
        app.tick_session();
        if app.session.as_ref().unwrap().slot_ready(slot) {
            break;
        }
    }
    let place = app.session.as_ref().unwrap().place(slot, site).unwrap();
    app.pending.push(place);
    app.tick_session();
    assert_eq!(count_colour(&render_with_terrain(&mut app), is_red), 0);
    for _ in 0..12 {
        app.tick_session();
    }
    let red_pixels = count_colour(&render_with_terrain(&mut app), is_red);
    assert!(red_pixels > 20);

    // Depth sorting: rear unit stays behind turret, foreground unit covers turret.
    spawn(
        &mut app,
        car_kind,
        Fix::from_raw(i32::from(site.0) * 256 - 16),
        Fix::from_raw(i32::from(site.1) * 256 + 100),
        OWNER_PLAYER,
        yr_sim::terrain::Loco::Track,
        Fix::ZERO,
    );
    app.tick_session();
    let with_rear = render_with_terrain(&mut app);
    assert_eq!(count_colour(&with_rear, is_red), red_pixels);
    assert!(count_colour(&with_rear, is_green) > 0);
    spawn(
        &mut app,
        car_kind,
        Fix::from_raw(i32::from(site.0 + 1) * 256 + 16),
        Fix::from_raw(i32::from(site.1) * 256 + 100),
        OWNER_PLAYER,
        yr_sim::terrain::Loco::Track,
        Fix::ZERO,
    );
    app.tick_session();
    assert!(count_colour(&render_with_terrain(&mut app), is_red) < red_pixels);

    // Firing aim, muzzle mount, save/hash invariance, TerrainFrame reuse, sale and capture.
    let mut fresh = build_app(&dir.0);
    fresh.center_world_at(
        (f32::from(site.0) + 0.5, f32::from(site.1) + 0.5),
        (WIN_W - SIDEBAR_W, WIN_H),
    );
    fresh.pending.push(Command::PlaceBuilding {
        kind: tower_kind,
        x: site.0,
        y: site.1,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    });
    for _ in 0..4 {
        fresh.tick_session();
    }
    let before_shot = render_with_terrain(&mut fresh);
    let save = yr_app::snapshot::encode(fresh.session.as_ref().unwrap()).unwrap();
    let hash = fresh.session.as_ref().unwrap().sim.state_hash();
    assert_eq!(render_with_terrain(&mut fresh), before_shot);
    assert_eq!(fresh.session.as_ref().unwrap().sim.state_hash(), hash);
    assert_eq!(
        yr_app::snapshot::encode(fresh.session.as_ref().unwrap()).unwrap(),
        save
    );

    let enemy_cell = (
        if site.0 + 2 <= 21 {
            site.0 + 2
        } else {
            site.0 - 2
        },
        if site.1 + 2 <= 21 {
            site.1 + 2
        } else {
            site.1 - 2
        },
    );
    spawn(
        &mut fresh,
        car_kind,
        Fix::from_int(i32::from(enemy_cell.0)),
        Fix::from_int(i32::from(enemy_cell.1)),
        OWNER_ENEMY,
        yr_sim::terrain::Loco::Track,
        Fix::ZERO,
    );
    fresh.tick_session();
    let tower_id = fresh
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .find(|b| b.kind == tower_kind)
        .unwrap()
        .id;
    let aimed = fresh
        .session
        .as_ref()
        .unwrap()
        .sim
        .defence_facing(tower_id)
        .unwrap();
    assert_ne!(aimed, 0);
    let builds_before = fresh.terrain_frame.visibility_builds;
    let after_shot = render_with_terrain(&mut fresh);
    let moved_red = before_shot
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after_shot.as_chunks::<4>().0)
        .filter(|(&before, &after)| !is_red(before) && is_red(after))
        .count();
    assert!(moved_red > 10, "turret silhouette did not rotate on fire");
    assert_eq!(
        (
            fresh.terrain_frame.resampled,
            fresh.terrain_frame.visibility_builds
        ),
        (0, builds_before)
    );

    let flash = fresh
        .effects
        .active
        .iter()
        .find(|e| e.foundation.is_some())
        .unwrap();
    let turret = yr_rules::BuildingTurret {
        anim: "TOWTUR".into(),
        is_voxel: true,
        x: 0,
        y: 4,
        z_adjust: -20,
    };
    let (fx, fy) = yr_render::firing_offset(aimed, [80, 0, 40]);
    let (mx, my) = yr_render::building_turret_mount(&turret, (1, 1));
    assert!((flash.offset.0 - (fx + mx)).abs() < 0.01 && (flash.offset.1 - (fy + my)).abs() < 0.01);

    // Sale removes both base and turret.
    fresh.pending.push(Command::Sell {
        id: tower_id,
        cost: 500,
        percent: yr_rules::Decimal::parse("0.5").unwrap(),
    });
    fresh.tick_session();
    assert_eq!(count_colour(&render_with_terrain(&mut fresh), is_red), 0);

    // Enemy tower draws blue, then engineer capture switches its turret to player red.
    let enemy_tower = fresh.session.as_ref().unwrap().sim.next_id_peek();
    fresh.pending.push(Command::PlaceBuilding {
        kind: tower_kind,
        x: site.0,
        y: site.1,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    });
    fresh.tick_session();
    let enemy_frame = render_with_terrain(&mut fresh);
    assert!(count_colour(&enemy_frame, is_blue) > 20 && count_colour(&enemy_frame, is_red) == 0);

    let engi_kind = kind_id(&fresh, "ENGI");
    let engi_id = spawn(
        &mut fresh,
        engi_kind,
        Fix::from_int(i32::from(site.0)),
        Fix::from_int(i32::from(site.1) + 1),
        OWNER_PLAYER,
        yr_sim::terrain::Loco::Foot,
        Fix::from_raw(128),
    );
    fresh.pending.push(Command::Engineer {
        id: engi_id,
        building: enemy_tower,
        action: yr_sim::EngineerAction::Capture,
    });
    for _ in 0..8 {
        fresh.tick_session();
    }
    let captured = render_with_terrain(&mut fresh);
    assert!(count_colour(&captured, is_blue) == 0 && count_colour(&captured, is_red) > 20);
}

#[test]
fn building_turret_under_shroud_draws_exposed_copy_and_clips_at_black_edge() {
    let dir = fixture("0=Neutral,STATUE,256,20,20,0\n");
    let mut app = build_app(&dir.0);
    app.center_world_at((20.5, 20.5), (WIN_W - SIDEBAR_W, WIN_H));
    let preview = yr_render::render_map(dir.0.to_str().unwrap(), "TURRET.MAP", 1).unwrap();
    assert_ne!(preview.rgba, app.map.as_ref().unwrap().rgba);

    let sight_by_kind = vec![3u8; app.session.as_ref().unwrap().kinds.len()];
    let session = app.session.as_mut().unwrap();
    session.explored_terrain_fog = false;
    session.sim.enable_exploration(sight_by_kind);
    let car_kind = kind_id(&app, "MTNK");
    spawn(
        &mut app,
        car_kind,
        Fix::from_int(17),
        Fix::from_int(17),
        OWNER_PLAYER,
        yr_sim::terrain::Loco::Track,
        Fix::ZERO,
    );
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let statue = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_NEUTRAL)
        .unwrap();
    assert!(!s.sight().building(statue) && s.sight().neutral_exterior(statue));
    let extent = app
        .sprites
        .as_ref()
        .unwrap()
        .borrow()
        .map_structure("STATUE", (20, 20))
        .unwrap()
        .idle_extent;
    assert!(extent.1 > 40);

    let frame = render_with_terrain(&mut app);
    let mask = app.terrain_frame.shroud_mask().unwrap();
    let (mut hidden, mut exposed_turret) = (0usize, 0usize);
    for (i, &m) in mask.iter().enumerate() {
        let p = &frame[i * 4..i * 4 + 4];
        if m == 0 {
            hidden += 1;
            assert_eq!(&p[..3], &[0, 0, 0]);
        } else if m == 127 && p[0] > 90 && p[0] == p[1] && p[1] == p[2] {
            exposed_turret += 1;
        }
    }
    assert!(hidden > 0 && exposed_turret > 0);
}
