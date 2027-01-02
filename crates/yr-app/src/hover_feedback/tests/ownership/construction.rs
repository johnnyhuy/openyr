use super::map_unit_lifetime::{fixture, map, shp};
use super::*;
use std::{fmt::Write, fs};
use yr_app::{
    match_config::{Country, MatchConfig},
    session, snapshot,
};
use yr_sim::{Role, OWNER_PLAYER};

#[test]
fn retail_construction_clocks_are_local_to_each_yard_and_survive_reload() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, frames, delay) in [
        (Country::America, 29, 1),
        (Country::Russia, 31, 1),
        (Country::Yuri, 27, 1),
    ] {
        let mut s = super::mobile_opening::match_on(root, country, 10);
        let id = s
            .sim
            .units()
            .iter()
            .find(|u| s.deploy(u.id).is_some())
            .unwrap()
            .id;
        for _ in 0..7 {
            s.step(&[]);
        }
        let deploy = s.deploy(id).unwrap();
        super::mobile_opening::deploy_yard(&mut s, deploy);
        let placed = s.sim.tick();
        assert_eq!(placed, 34);
        let yard = country.side().buildings()[0];
        let at = |s: &Session| {
            s.sim
                .buildings()
                .iter()
                .filter(|b| b.role == Role::ConstructionYard)
                .map(|b| (b.owner, s.construction_frame(b)))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        for b in s
            .sim
            .buildings()
            .iter()
            .filter(|b| b.role == Role::ConstructionYard)
        {
            assert_eq!(s.sight().building(b), b.owner == OWNER_PLAYER);
        }
        let output =
            std::env::var_os("OPENYR_CONSTRUCTION_PRIVATE").map(|d| PathBuf::from(d).join(yard));
        if let Some(path) = &output {
            fs::create_dir_all(path).unwrap();
            snapshot::save(&s, &path.join("start.oyrsave")).unwrap();
        }
        for age in 0..=frames * delay {
            let state = at(&s);
            let frame = |tick: usize| (tick < frames * delay).then_some(tick / delay);
            assert_eq!(state[&OWNER_PLAYER], frame(age), "{yard} age {age}");
            assert_eq!(state[&yr_sim::OWNER_ENEMY], frame(age + 7));
            if age == frames * delay / 2 {
                let bytes = snapshot::encode(&s).unwrap();
                let mut resumed = super::mobile_opening::match_on(root, country, 10);
                snapshot::restore(&mut resumed, &bytes).unwrap();
                assert_eq!(at(&resumed), state);
                assert!(snapshot::encode(&resumed).unwrap() == bytes);
                if let Some(path) = &output {
                    snapshot::save(&s, &path.join("middle.oyrsave")).unwrap();
                }
            }
            s.step(&[]);
        }
        println!("{yard} started on tick {placed} with {frames} frames and a delay of {delay} tick. Normal layers returned at tick {}.",placed as usize + frames*delay);
    }
}

// Authored sequence. A platform, two walls and a roof rise one stage at a time.
// The second half contains the corresponding ground shadows.
pub(super) fn tower(stages: &[i32]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let n = 2 * stages.len();
    for v in [0u16, 112, 104, n as u16] {
        bytes.extend(v.to_le_bytes());
    }
    for i in 0..n {
        for v in [0u16, 0, 112, 104] {
            bytes.extend(v.to_le_bytes());
        }
        for v in [1u32, 0, 0, (8 + 24 * n + i * 112 * 104) as u32] {
            bytes.extend(v.to_le_bytes());
        }
    }
    for i in 0..n {
        let height = stages[i % stages.len()] * 8;
        for y in 0..104i32 {
            for x in -56..56i32 {
                let edge = x.abs() / 2;
                let floor = 75 - edge;
                let roof = floor - height;
                let p = if i >= stages.len() {
                    u8::from((x - 9).abs() + 2 * (y - 67).abs() < 40)
                } else if x.abs() < 31 && (roof..floor).contains(&y) {
                    if y == roof || y >= floor - 3 {
                        43
                    } else if x.abs() % 10 < 2 || (y - roof) % 8 < 2 {
                        40
                    } else if x < 0 {
                        41
                    } else {
                        42
                    }
                } else if x.abs() + 2 * (y + height - 60).abs() <= 30 {
                    if (x.abs() + 2 * (y + height - 60).abs()) >= 27 {
                        44
                    } else {
                        45
                    }
                } else if x.abs() + 2 * (y - 64).abs() < 41 {
                    43
                } else {
                    0
                };
                bytes.push(p);
            }
        }
    }
    bytes
}

const MAP: &str = "TOWER.MAP";

fn tower_install() -> super::map_unit_lifetime::Fixture {
    let dir = fixture();
    let side = Country::America.side();
    let mut rules = String::from(
        "[General]\nBuildupTime=.04\n[MultiplayerDialogSettings]\nUnitCount=0\n[VehicleTypes]\n0=AMCV\n1=CMIN\n2=MTNK\n[InfantryTypes]\n0=E1\n[BuildingTypes]\n",
    );
    let mut art = String::new();
    for (i, id) in side.buildings().iter().enumerate() {
        writeln!(rules, "{i}={id}").unwrap();
    }
    for id in side.buildings().into_iter().chain(side.force()) {
        writeln!(
            rules,
            "[{id}]\nOwner=Americans\nStrength=200\nCost=100\nSpeed=8\nTechLevel=1"
        )
        .unwrap();
        writeln!(art, "[{id}]\nFoundation=2x2").unwrap();
        match id {
            "AMCV" => rules.push_str("DeploysInto=GACNST\n"),
            "CMIN" => rules.push_str("Harvester=yes\n"),
            "GACNST" => {
                rules.push_str("Factory=BuildingType\nConstructionYard=yes\nUndeploysInto=AMCV\n");
                art.push_str("Buildup=RISING\n");
            }
            _ => {}
        }
        fs::write(
            dir.0.join(format!("{id}.SHP")),
            if id == "GACNST" {
                tower(&[6, 3])
            } else {
                shp(8)
            },
        )
        .unwrap();
    }
    let mut pal = [0; 768];
    for (i, rgb) in [
        [8, 13, 19],
        [13, 39, 43],
        [15, 27, 36],
        [51, 34, 13],
        [63, 52, 26],
        [23, 56, 50],
    ]
    .into_iter()
    .enumerate()
    {
        pal[(i + 40) * 3..(i + 41) * 3].copy_from_slice(&rgb);
    }
    fs::write(dir.0.join("UNITTEM.PAL"), pal).unwrap();
    fs::write(dir.0.join("RISING.SHP"), tower(&[0, 1, 2, 3, 4, 5])).unwrap();
    fs::write(dir.0.join("RULESMD.INI"), rules).unwrap();
    fs::write(dir.0.join("ARTMD.INI"), art).unwrap();
    fs::write(dir.0.join(MAP), map("[Waypoints]\n0=21021\n")).unwrap();
    dir
}

mod crane;
mod dock;
mod packing;
mod powered;
mod rollout;

#[test]
fn construction_restores_exact_pixels_and_stops_on_pack_or_removal() {
    let dir = tower_install();
    let root = dir.0.to_str().unwrap();
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = (640, 480);
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    let restart = || {
        session::load_with_config(
            root,
            MAP,
            42,
            Default::default(),
            MatchConfig {
                mobile_start: true,
                ..Default::default()
            },
        )
        .unwrap()
    };
    // A stale order blocked by a new arrival cannot start a construction clock.
    let mut blocked = restart();
    let vehicle = &blocked.sim.units()[0];
    let stale = blocked.deploy(vehicle.id).unwrap();
    blocked.step(&[
        Command::Spawn {
            kind: vehicle.kind,
            x: vehicle.x,
            y: vehicle.y,
            loco: yr_sim::terrain::Loco::Track,
            speed: yr_sim::Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        stale,
    ]);
    assert!(blocked.sim.buildings().is_empty());
    assert_eq!(blocked.sim.units().len(), 2);
    assert_eq!(
        &snapshot::encode(&blocked).unwrap()[8..12],
        &4u32.to_le_bytes()
    );

    app.session = Some(restart());
    app.center_world_at((21.0, 21.0), (640 - SIDEBAR_W, 480));
    let s = app.session.as_ref().unwrap();
    app.pending.push(s.deploy(s.sim.units()[0].id).unwrap());
    app.tick_session();
    let mut saved = Vec::new();
    let mut captures: Vec<Vec<u8>> = Vec::new();
    let proof = std::env::var_os("OPENYR_CONSTRUCTION_PROOF").map(PathBuf::from);
    for age in 0..=18 {
        let s = app.session.as_ref().unwrap();
        let b = &s.sim.buildings()[0];
        assert_eq!(s.construction_frame(b), (age < 18).then_some(age / 3));
        let mut pixels = vec![0; 640 * 480 * 4];
        app.compose(&mut pixels, 640, 480);
        let save = snapshot::encode(s).unwrap();
        if age == 9 {
            saved = save.clone();
        }
        if age % 3 == 0 {
            if let Some(path) = &proof {
                fs::create_dir_all(path).unwrap();
                fs::write(
                    path.join(format!("tick-{}.png", s.sim.tick())),
                    yr_render::png::encode_rgba(640, 480, &pixels),
                )
                .unwrap();
            }
        }
        if let Some(prev) = captures.last() {
            // The credit strip counts independently. Compare the battlefield
            // across ticks and the complete screen on save/load below.
            let world_changed = prev
                .as_chunks::<{ 640 * 4 }>()
                .0
                .iter()
                .zip(pixels.as_chunks::<{ 640 * 4 }>().0)
                .any(|(a, b)| {
                    a[..(640 - SIDEBAR_W as usize) * 4] != b[..(640 - SIDEBAR_W as usize) * 4]
                });
            assert_eq!(world_changed, age % 3 == 0, "construction stage {age}");
        }
        captures.push(pixels);
        assert_eq!(
            u32::from_le_bytes(save[8..12].try_into().unwrap()),
            if age < 18 { 7 } else { 4 }
        );
        app.tick_session();
    }
    let mut resumed = restart();
    snapshot::restore(&mut resumed, &saved).unwrap();
    app.session = Some(resumed);
    app.sprites = load_sprites(root, MAP);
    for expected in &captures[9..] {
        let mut pixels = vec![0; 640 * 480 * 4];
        app.compose(&mut pixels, 640, 480);
        assert!(&pixels == expected);
        app.tick_session();
    }
    for pack in [false, true] {
        let mut s = restart();
        snapshot::restore(&mut s, &saved).unwrap();
        let id = s.sim.buildings()[0].id;
        let cmd = if pack {
            s.undeploy(id).unwrap()
        } else {
            Command::Destroy { id }
        };
        s.step(&[cmd]);
        if pack {
            // At age nine the first ten ticks of construction have played.
            for age in (0..10).rev() {
                let yard = &s.sim.buildings()[0];
                assert_eq!(s.construction_frame(yard), Some(age / 3));
                s.step(&[]);
            }
        }
        assert!(s.sim.buildings().is_empty());
        assert_eq!(&snapshot::encode(&s).unwrap()[8..12], &4u32.to_le_bytes());
    }
    // Profile 4, no infantry history, one twelve-byte construction record.
    let mut s = restart();
    let initial = snapshot::encode(&s).unwrap();
    for (start, bad) in [
        (42, 0u32),
        (42, 11),
        (42, u32::MAX),
        (46, 0),
        (46, 9999),
        (50, 0),
        (50, 12),
    ] {
        let mut bytes = saved.clone();
        bytes[start..start + 4].copy_from_slice(&bad.to_le_bytes());
        assert!(snapshot::restore(&mut s, &bytes).is_err());
        assert!(snapshot::encode(&s).unwrap() == initial);
    }
    println!("The six authored stages advanced every three ticks. All ten frames from the tick 11 save matched through completion on tick 20.");
}
