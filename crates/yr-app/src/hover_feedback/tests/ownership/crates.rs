//! Drop crates in a match from a small authored install (#1860).
use super::*;
use crate::blend_diamond;
use yr_app::{
    match_config::MatchConfig,
    session::{self, StartOptions},
    snapshot,
};
use yr_sim::{exploration::CellKnowledge, terrain::Loco, OWNER_ENEMY, OWNER_PLAYER};

const MAP: &str = "CRATES.MAP";
const SIZE: (u32, u32) = (640, 400);
/// Cells from here on are water.
const SHORE: u16 = 36;
const WIDTH: u16 = 32;

/// The iso map pack is raw here: one long literal run in every chunk.
fn iso_pack() -> String {
    let mut raw = Vec::new();
    for y in 1..2 * WIDTH {
        for x in 1..2 * WIDTH {
            let across = i32::from(x) - i32::from(y) + i32::from(WIDTH) - 1;
            let down = (i32::from(x + y) - i32::from(WIDTH) - 1).div_euclid(2);
            if (0..i32::from(WIDTH) * 2 - 1).contains(&across)
                && (0..i32::from(WIDTH)).contains(&down)
            {
                raw.extend(x.to_le_bytes());
                raw.extend(y.to_le_bytes());
                raw.extend(u32::from(x >= SHORE).to_le_bytes());
                raw.extend([0; 3]);
            }
        }
    }
    raw.extend([0; 4]);
    let mut pack = Vec::new();
    for bytes in raw.chunks(8000) {
        let length = bytes.len() - 19;
        let mut lzo = vec![0; 1 + length / 255];
        lzo.push((1 + length % 255) as u8);
        lzo.extend_from_slice(bytes);
        lzo.extend([0x11, 0, 0]);
        pack.extend((lzo.len() as u16).to_le_bytes());
        pack.extend((bytes.len() as u16).to_le_bytes());
        pack.extend(lzo);
    }
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    (pack.chunks(3))
        .flat_map(|c| {
            let at = |i: usize| u32::from(*c.get(i).unwrap_or(&0));
            let n = at(0) << 16 | at(1) << 8 | at(2);
            let count = c.len();
            (0..4).map(move |i| match i <= count {
                true => char::from(DIGITS[(n >> (18 - 6 * i) & 63) as usize]),
                false => '=',
            })
        })
        .collect()
}

fn shp(size: u16, frames: &[Vec<u8>]) -> Vec<u8> {
    let count = frames.len() as u32;
    let mut out = Vec::new();
    for v in [0, size, size, count as u16] {
        out.extend(v.to_le_bytes());
    }
    for i in 0..count {
        for v in [0, 0, size, size] {
            out.extend(v.to_le_bytes());
        }
        let at = 8 + count * 24 + i * u32::from(size) * u32::from(size);
        for v in [1u32, 0, 0, at] {
            out.extend(v.to_le_bytes());
        }
    }
    frames.iter().for_each(|f| out.extend(f));
    out
}

/// A box of planks, and on the second frame its shadow.
fn crate_art(size: u16, edge: u8, plank: u8) -> Vec<u8> {
    let n = i32::from(size);
    let paint =
        |f: &dyn Fn(i32, i32) -> u8| -> Vec<u8> { (0..n * n).map(|i| f(i % n, i / n)).collect() };
    let (half, top) = (n / 2, n / 4);
    let body = |x: i32, y: i32| {
        let slope = (x - half).abs() / 2;
        if y < slope + 2 || y >= n - 2 - slope || (x - half).abs() > half - 3 {
            0
        } else if y < 2 * top - slope {
            edge
        } else if (x - half).abs() < 2 || x % 5 == 0 || y > n - 6 - slope {
            plank + 1
        } else {
            plank
        }
    };
    let shadow = |x: i32, y: i32| u8::from(x > half && y > n / 2 && x - half < 2 * (n - y));
    shp(size, &[paint(&body), paint(&shadow)])
}

fn palette(entries: &[(usize, [u8; 3])]) -> Vec<u8> {
    let mut out = vec![0; 768];
    for &(i, rgb) in entries {
        out[i * 3..i * 3 + 3].copy_from_slice(&rgb);
    }
    out
}

fn tile(land: u8) -> Vec<u8> {
    let mut tmp = Vec::new();
    for v in [1u32, 1, 8, 4, 20] {
        tmp.extend(v.to_le_bytes());
    }
    tmp.extend([0; 52]);
    tmp[61] = land;
    tmp.extend([1; 16]);
    tmp
}

/// Every rule, picture and place of this install is made up for the tests.
fn install(changes: &str) -> crate::menu_flow::Scratch {
    let dir = crate::menu_flow::Scratch::new();
    let mut rules = "[MultiplayerDialogSettings]\nUnitCount=0\nCrates=yes\nBases=yes\n\
        [General]\nRepairRate=0.01\nRepairPercent=0.2\nRepairStep=5\nRefundPercent=0.5\n\
        BuildSpeed=0.001\nBaseUnit=AMCV\nHarvesterUnit=CMIN\n[AI]\nBuildRefinery=GAREFN\n\
        [BuildingTypes]\n0=GACNST\n1=GAPOWR\n2=GAREFN\n3=GAWEAP\n4=GAPILE\n\
        [VehicleTypes]\n0=AMCV\n1=CMIN\n2=MTNK\n3=CART\n[InfantryTypes]\n0=E1\n\
        [AircraftTypes]\n0=ORCA\n\
        [CrateRules]\nCrateMinimum=40\nCrateMaximum=255\nCrateRadius=3.0\nCrateRegen=100\n\
        CrateImg=BOX\nWaterCrateImg=RAFT\n\
        [Powerups]\nMoney=1,CASH,yes,2000\n[CART]\nCrateGoodie=yes\n"
        .to_string();
    for (id, extra) in [
        ("GACNST", "Factory=BuildingType\nConstructionYard=yes\n"),
        ("GAPOWR", "Prerequisite=GACNST\n"),
        ("GAREFN", "Prerequisite=GACNST\nRefinery=yes\n"),
        ("GAWEAP", "Prerequisite=GACNST\n"),
        ("GAPILE", "Prerequisite=GACNST\n"),
        ("AMCV", "DeploysInto=GACNST\n"),
        ("CMIN", "Harvester=yes\n"),
        ("MTNK", ""),
        ("CART", ""),
        ("E1", ""),
        ("ORCA", ""),
    ] {
        rules += &format!(
            "[{id}]\nOwner=Americans\nStrength=100\nCost=100\nSpeed=6\nSight=4\nTechLevel=1\n{extra}"
        );
    }
    let mut rules = IniFile::parse(&rules);
    rules.merge_from(&IniFile::parse(changes));
    let text: String = (rules.sections.iter())
        .map(|s| {
            let lines: String = (s.entries.iter())
                .map(|(k, v)| format!("{k}={v}\n"))
                .collect();
            format!("[{}]\n{lines}", s.name)
        })
        .collect();
    let art: String = ["GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"]
        .map(|id| format!("[{id}]\nFoundation=1x1\n"))
        .concat();
    let art = format!("{art}[BOX]\nTheater=yes\n[RAFT]\nTheater=yes\n[CASH]\nRate=120\n");
    let map = format!(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,{WIDTH},{WIDTH}\nLocalSize=2,3,28,26\n\
         [Waypoints]\n0=30020\n1=20032\n[IsoMapPack5]\n1={}\n",
        iso_pack()
    );
    let tilesets = "[TileSet0000]\nFileName=Clear\nTilesInSet=1\n\
                    [TileSet0001]\nFileName=Water\nTilesInSet=1\n";
    let ground = palette(&[(5, [60, 48, 26]), (7, [46, 32, 14]), (8, [26, 18, 8])]);
    let units = palette(&[(3, [20, 44, 20]), (5, [0, 0, 63]), (7, [0, 0, 63])]);
    let cash: Vec<u8> = (0..400)
        .map(|i| ((i % 20 - 10i32).pow(2) + (i / 20 - 10i32).pow(2) < 70) as u8 * 6)
        .collect();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("RULESMD.INI".into(), text.into()),
        ("ARTMD.INI".into(), art.into()),
        (MAP.into(), map.into()),
        ("TEMPERATMD.INI".into(), tilesets.into()),
        ("CLEAR01.TEM".into(), tile(13)),
        ("WATER01.TEM".into(), tile(9)),
        ("ISOTEM.PAL".into(), ground),
        ("UNITTEM.PAL".into(), units),
        ("ANIM.PAL".into(), palette(&[(6, [63, 0, 63])])),
        ("BOX.TEM".into(), crate_art(36, 5, 7)),
        ("RAFT.TEM".into(), crate_art(44, 5, 7)),
        ("CASH.SHP".into(), shp(20, &vec![cash; 8])),
    ];
    for id in ["GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"] {
        files.push((format!("{id}.SHP"), shp(20, &vec![vec![3; 400]; 2])));
    }
    for id in ["AMCV", "CMIN", "MTNK", "CART", "E1", "ORCA"] {
        files.push((format!("{id}.SHP"), shp(8, &vec![vec![3; 64]; 16])));
    }
    for (name, bytes) in files {
        std::fs::write(dir.0.join(name), bytes).unwrap();
    }
    dir
}

fn config(crates: bool) -> MatchConfig {
    MatchConfig {
        crates,
        ..Default::default()
    }
}

fn load(root: &str, crates: bool) -> Session {
    let options = StartOptions {
        shared_forces: true,
        ..Default::default()
    };
    session::load_with_config(root, MAP, 42, options, config(crates)).unwrap()
}

fn root(dir: &crate::menu_flow::Scratch) -> &str {
    dir.0.to_str().unwrap()
}

/// A screen with the session in the middle of it.
fn show(root: &str, s: Session) -> App {
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = SIZE;
    app.pointer.inside = false;
    let size = (2400u32, 1400u32);
    let mut map = yr_render::RenderedMap {
        width: size.0,
        height: size.1,
        rgba: [40, 62, 48, 255].repeat((size.0 * size.1) as usize),
        terrain_coverage: None,
        lighting: None,
        summary: "Authored crate field".into(),
        origin_x: -1200,
        origin_y: 200,
        scale: 1,
    };
    for x in 1..2 * WIDTH {
        for y in 1..2 * WIDTH {
            let (cx, cy) = map.cell_to_px(f32::from(x) + 0.5, f32::from(y) + 0.5);
            let shade = ((x + y) % 2) as u8 * 5;
            let colour = if x >= SHORE {
                [34, 66 + shade, 104 + shade, 255]
            } else {
                [72 + shade, 96 + shade, 58, 255]
            };
            blend_diamond(&mut map.rgba, size.0, size.1, cx, cy, 30., colour);
        }
    }
    app.map = Some(map);
    let bank = yr_render::sprites::SpriteBank::open(root, MAP).unwrap();
    app.sprites = Some(std::cell::RefCell::new(bank));
    app.install_session(s);
    app
}

fn spawn(s: &mut Session, id: &str, owner: u8, (x, y): (u16, u16), loco: Loco) -> u32 {
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let unit = s.sim.next_id_peek();
    let at = |v: u16| Fix::from_int(v.into()) + Fix::from_raw(128);
    s.step(&[
        Command::Spawn {
            kind,
            x: at(x),
            y: at(y),
            loco,
            speed: Fix::from_raw(100),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id: unit, owner },
    ]);
    unit
}

/// How many pixels of the field have this colour.
fn count(app: &App, colour: [u8; 3]) -> usize {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    let field = SIZE.0 - SIDEBAR_W;
    (frame.as_chunks::<4>().0.iter().enumerate())
        .filter(|(i, p)| (*i as u32 % SIZE.0) < field && p[..3] == colour)
        .count()
}

/// Six bits of a palette in eight.
fn screen(rgb: [u8; 3]) -> [u8; 3] {
    let mut bytes = vec![0; 768];
    bytes[3..6].copy_from_slice(&rgb);
    let [r, g, b, _] = yr_formats::Palette::parse(&bytes).unwrap().rgba(1);
    [r, g, b]
}

/// The crates a match starts with, which come within its first second.
fn first(s: &mut Session) -> Vec<((u16, u16), bool)> {
    for _ in 0..15 {
        s.step(&[]);
    }
    s.sim.crates().collect()
}

#[test]
fn a_crate_shows_on_explored_ground_and_its_finder_sees_the_prize() {
    let dir = install("");
    let root = root(&dir);
    let mut s = load(root, true);
    s.sim.set_ai(None);
    assert_eq!(first(&mut s).len(), 40);
    s.sim.drain_events();
    let (top, magenta) = (screen([60, 48, 26]), screen([63, 0, 63]));
    for afloat in [false, true] {
        // Away from everything else the crate is the only thing to see.
        let crates: Vec<_> = s.sim.crates().collect();
        let far = |(x, y): (u16, u16)| {
            let gap = |(a, b): (u16, u16)| a.abs_diff(x).max(b.abs_diff(y));
            (crates.iter().filter(|c| gap(c.0) < 5)).count() == 1
                && s.sim.buildings().iter().all(|b| gap(b.cell) > 8)
        };
        let &(cell, _) = (crates.iter())
            .find(|c| c.1 == afloat && far(c.0))
            .expect("a crate by itself");
        let loco = if afloat { Loco::Ship } else { Loco::Track };
        let start = (cell.0, cell.1 - 3);
        // Explore the cell, then take the scout away so fog hides it again.
        let scout = spawn(&mut s, "MTNK", OWNER_PLAYER, start, loco);
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, cell.0, cell.1),
            Some(CellKnowledge::Visible),
            "{cell:?}"
        );
        s.step(&[Command::Destroy { id: scout }]);
        s.sim.drain_events();
        for _ in 0..10 {
            if s.sim.cell_knowledge(OWNER_PLAYER, cell.0, cell.1) == Some(CellKnowledge::Explored) {
                break;
            }
            s.step(&[]);
        }
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, cell.0, cell.1),
            Some(CellKnowledge::Explored),
            "{cell:?}"
        );
        assert!(!s.sight().cell(i32::from(cell.0), i32::from(cell.1)));
        let mut app = show(root, s);
        app.view.zoom = 1.;
        let centre = (f32::from(cell.0) + 0.5, f32::from(cell.1) + 0.5);
        app.center_world_at(centre, (SIZE.0 - SIDEBAR_W, SIZE.1));
        assert_eq!(
            count(&app, top),
            0,
            "explored ground under fog hides {cell:?}"
        );
        let session = app.session.as_mut().unwrap();
        let id = spawn(session, "MTNK", OWNER_PLAYER, start, loco);
        assert!(count(&app, top) > 60, "{cell:?}");
        let drawn = app.session.as_ref().unwrap().drawn_crates();
        let image = if afloat { "RAFT" } else { "BOX" };
        assert!(drawn.contains(&(cell, image)));
        if !afloat {
            if let Some(out) = std::env::var_os("OPENYR_CRATE_PROOF") {
                picture(&mut app, cell, std::path::Path::new(&out));
            }
        }
        let to = |v: u16| Fix::from_int(v.into()) + Fix::from_raw(128);
        let order = Command::Move {
            id,
            x: to(cell.0),
            y: to(cell.1),
        };
        app.pending.push(order);
        let credits = app.session.as_ref().unwrap().sim.credits();
        let here = |app: &App| {
            let s = app.session.as_ref().unwrap();
            s.sim.crates().any(|c| c.0 == cell)
        };
        for tick in 0.. {
            assert!(tick < 300, "the crate is never reached");
            app.tick_session();
            if !here(&app) {
                break;
            }
        }
        let found = app.session.as_ref().unwrap().sim.credits() - credits;
        assert!((2000..=2900).contains(&found), "{found}");
        assert!(count(&app, magenta) > 60, "the prize shows");
        assert_eq!(count(&app, top), 0);
        for _ in 0..60 {
            app.tick_session();
        }
        assert_eq!(count(&app, magenta), 0, "the animation ends");
        s = app.session.take().unwrap();
        s.step(&[Command::Destroy { id }]);
        s.sim.drain_events();
    }
}

#[test]
fn a_prize_that_nobody_saw_does_not_show_when_the_ground_is_explored() {
    let dir = install("");
    let root = root(&dir);
    let mut s = load(root, true);
    s.sim.set_ai(None);
    let crates = first(&mut s);
    let hidden = |(x, y): (u16, u16)| !s.sight().cell(x.into(), y.into());
    let &(cell, _) = (crates.iter())
        .find(|&&((x, y), afloat)| !afloat && y > 3 && hidden((x, y)) && hidden((x, y - 3)))
        .expect("a crate out of sight");
    s.sim.drain_events();
    let mut app = show(root, s);
    let centre = (f32::from(cell.0) + 0.5, f32::from(cell.1) + 0.5);
    app.center_world_at(centre, (SIZE.0 - SIDEBAR_W, SIZE.1));
    let session = app.session.as_mut().unwrap();
    let near = (cell.0, cell.1 - 3);
    let id = spawn(session, "MTNK", OWNER_ENEMY, near, Loco::Track);
    let to = |v: u16| Fix::from_int(v.into()) + Fix::from_raw(128);
    session.step(&[Command::Move {
        id,
        x: to(cell.0),
        y: to(cell.1),
    }]);
    let lies = |app: &App| {
        let s = app.session.as_ref().unwrap();
        s.sim.crates().any(|c| c.0 == cell)
    };
    for tick in 0.. {
        assert!(tick < 300, "the crate is never reached");
        app.tick_session();
        if !lies(&app) {
            break;
        }
    }
    spawn(
        app.session.as_mut().unwrap(),
        "MTNK",
        OWNER_PLAYER,
        near,
        Loco::Track,
    );
    let s = app.session.as_ref().unwrap();
    assert!(s.sight().cell(cell.0.into(), cell.1.into()));
    assert_eq!(count(&app, screen([63, 0, 63])), 0);
}

#[test]
fn a_match_keeps_its_crates_through_saves_and_restarts() {
    let dir = install("");
    let root = root(&dir);
    let mut s = load(root, true);
    for _ in 0..40 {
        s.step(&[]);
    }
    let path = dir.0.join("one.oyrsave");
    snapshot::save(&s, &path).unwrap();
    let saved = snapshot::encode(&s).unwrap();
    let mut copy = snapshot::load(root, MAP, &path).unwrap();
    assert_eq!(snapshot::encode(&copy).unwrap(), saved);
    for _ in 0..60 {
        s.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
    }
    assert_eq!(copy.sim.crates().count(), 40);
    let restart = |of: &Session| {
        session::load_with_map_and_rules(
            root,
            MAP,
            42,
            StartOptions {
                shared_forces: true,
                ..Default::default()
            },
            of.match_config.clone(),
            of.restart_mode(),
            &|| false,
        )
        .unwrap()
        .session
    };
    // The same start has the same crates, and another match may have none.
    let wanted = first(&mut load(root, true));
    assert_eq!(wanted.len(), 40);
    assert_eq!(first(&mut restart(&copy)), wanted);
    let mut older = load(root, false);
    assert!(!older.sim.drops_crates());
    assert_eq!(older.sim.crates().count(), 0);
    older.step(&[]);
    let bytes = snapshot::encode(&older).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("crates"));
    assert!(!restart(&older).sim.drops_crates());
    // A list that lacks what crates hold cannot take the save.
    let mut plain = load(root, false);
    assert!(snapshot::restore(&mut plain, &saved).is_err());
    let mut with = load(root, true);
    snapshot::restore(&mut with, &saved).unwrap();
}

#[test]
fn any_side_can_set_up_a_construction_vehicle_from_a_crate() {
    let yard = "[VehicleTypes]\n4=SMCV\n[BuildingTypes]\n5=NACNST\n\
        [SMCV]\nOwner=Russians\nStrength=100\nCost=100\nSpeed=6\nTechLevel=1\nCrateGoodie=yes\n\
        DeploysInto=NACNST\n\
        [NACNST]\nOwner=Russians\nStrength=100\nCost=100\nFactory=BuildingType\n\
        ConstructionYard=yes\nUndeploysInto=SMCV\n";
    let dir = install(yard);
    let path = dir.0.join("ARTMD.INI");
    let art = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{art}[NACNST]\nFoundation=2x2\n")).unwrap();
    let mut s = load(root(&dir), true);
    s.sim.set_ai(None);
    let cell = {
        let grid = s.sim.terrain().unwrap();
        (20..34)
            .flat_map(|y| (20..34).map(move |x| (x, y)))
            .find(|&(x, y)| {
                grid.supports_foundation(x - 2, y - 2, 5, 5)
                    && (s.sim.buildings().iter())
                        .all(|b| b.cell.0.abs_diff(x).max(b.cell.1.abs_diff(y)) > 4)
            })
            .unwrap()
    };
    let id = spawn(&mut s, "SMCV", OWNER_PLAYER, cell, Loco::Track);
    let order = s.deploy(id).expect("the vehicle can be set up");
    s.step(&[order]);
    for _ in 0..60 {
        s.step(&[]);
    }
    let kind = s.kinds.iter().position(|k| k == "NACNST").unwrap() as u16;
    let built = |b: &&yr_sim::Building| b.kind == kind && b.owner == OWNER_PLAYER;
    assert_eq!(s.sim.buildings().iter().filter(built).count(), 1);
}

/// The same crate, for the report of a change.
fn picture(app: &mut App, cell: (u16, u16), out: &std::path::Path) {
    app.view.zoom = 2.;
    let centre = (f32::from(cell.0) + 0.5, f32::from(cell.1) + 0.5);
    app.center_world_at(centre, (SIZE.0 - SIDEBAR_W, SIZE.1));
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
    std::fs::write(out.join("crate.png"), png).unwrap();
    app.view.zoom = 1.;
}
