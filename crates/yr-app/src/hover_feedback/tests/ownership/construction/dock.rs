use super::super::building_turret::shp;
use super::super::map_unit_lifetime::{self, Fixture};
use super::*;
use yr_app::animation::BuildingAnimations;
use yr_render::sprites::RepairAnimation;

const W: i32 = 320;
const H: i32 = 192;
const ARM: u8 = 45;

/// An arm that covers the whole of the pad.
fn arm() -> Vec<u8> {
    let frame = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x - W / 2, y - H / 2)))
        .map(|(x, y)| {
            if x.abs() < 60 && (5..85).contains(&y) {
                ARM
            } else {
                0
            }
        })
        .collect();
    shp(W as u16, H as u16, &[frame, vec![0; (W * H) as usize]])
}

fn depot_install() -> Fixture {
    let dir = rollout::garage();
    let edit = |file: &str, change: &dyn Fn(String) -> String| {
        let path = dir.0.join(file);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, change(text)).unwrap();
    };
    let building = "Owner=Americans\nStrength=200\nCost=100\nTechLevel=1\nSight=10";
    edit("RULESMD.INI", &|text| {
        let text = text
            .replace(
                "[General]\n",
                "[General]\nRepairStep=8\nURepairRate=.016\nRepairPercent=15%\n",
            )
            .replace("[BuildingTypes]\n", "[BuildingTypes]\n9=GADEPT\n")
            .replace("[MTNK]\n", "[MTNK]\nSight=10\n");
        format!("{text}[GADEPT]\n{building}\nUnitRepair=yes\nPrerequisite=GACNST\n")
    });
    edit("ARTMD.INI", &|text| {
        format!(
            "{text}[GADEPT]\nFoundation=3x3\nSpecialAnim=ARM\nSpecialAnimTwo=ARM\nSpecialAnimThree=ARM\n\
             [ARM]\nLoopEnd=1\n"
        )
    });
    fs::write(dir.0.join("GADEPT.SHP"), map_unit_lifetime::shp(8)).unwrap();
    fs::write(dir.0.join("ARM.SHP"), arm()).unwrap();
    dir
}

/// A 3x3 depot, and a tank of the player's at half health beside it.
fn damaged_beside_depot(root: &str) -> (Session, u32, u32) {
    let mut s = rollout::start(root);
    let tag = |s: &Session, id: &str| s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let depot = s.sim.next_id_peek();
    s.step(&[
        Command::Destroy {
            id: s.sim.units()[0].id,
        },
        Command::PlaceBuilding {
            kind: tag(&s, "GADEPT"),
            x: 18,
            y: 20,
            w: 3,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
    ]);
    let vehicle = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: tag(&s, "MTNK"),
            x: Fix::from_int(23),
            y: Fix::from_int(21),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::from_int(40),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: vehicle,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitHealth {
            id: vehicle,
            health: 128,
        },
    ]);
    (s, depot, vehicle)
}

#[test]
fn a_dock_arm_covers_the_vehicle_on_it() {
    let dir = depot_install();
    let root = dir.0.to_str().unwrap();
    let (s, depot, vehicle) = damaged_beside_depot(root);

    let mut app = new_app(root.into(), MAP.into(), 1);
    let size = (800, 600);
    app.frame_size = size;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    app.install_session(s);
    point_at(&mut app, depot, size);
    app.invalidate_pointer();
    // Each pixel, and whether it picks the vehicle.
    let draw = |app: &App| {
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut pixels, size.0, size.1);
        let hits = app.object_hits.borrow();
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let pos = ((i % 800) as f64, (i / 800) as f64);
                (p, hits.at(app, pos))
            })
            .collect::<Vec<_>>()
    };
    let before = draw(&app);
    assert!(before.iter().filter(|p| p.1 == Some(vehicle)).count() > 100);

    let s = app.session.as_mut().unwrap();
    s.step(&[Command::EnterBuilding {
        id: vehicle,
        building: depot,
    }]);
    for _ in 0..200 {
        if s.sim.repair_time(depot).is_some() {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(s.sim.repair_time(depot), Some(0));

    let docked = draw(&app);
    let (arm, rest): (Vec<&_>, Vec<&_>) =
        docked.iter().partition(|(p, _)| p[..3] == [93, 227, 203]);
    assert!(arm.len() > 3000, "{}", arm.len());
    assert!(arm.iter().all(|p| p.1 == Some(depot)));
    assert_eq!(rest.iter().filter(|p| p.1 == Some(vehicle)).count(), 0);
}

#[test]
fn a_load_forgets_the_closing_arm_of_the_match_it_replaces() {
    let dir = depot_install();
    let root = dir.0.to_str().unwrap();
    let (mut s, depot, vehicle) = damaged_beside_depot(root);
    let repair = |s: &Session| {
        let b = s.sim.buildings().iter().find(|b| b.id == depot).unwrap();
        BuildingAnimations::for_session(s).get(b).repair
    };
    let saved = snapshot::encode(&s).unwrap();
    s.step(&[Command::EnterBuilding {
        id: vehicle,
        building: depot,
    }]);
    for _ in 0..600 {
        if matches!(repair(&s), Some(RepairAnimation::Closing(_))) {
            break;
        }
        s.step(&[]);
    }
    assert_eq!(repair(&s), Some(RepairAnimation::Closing(0)));
    snapshot::restore(&mut s, &saved).unwrap();
    assert_eq!(repair(&s), None);
}
