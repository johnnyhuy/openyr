//! Each installed repair depot and a shipyard repair what drives onto them
//! (#1885). Every number is read from the installed rules and art.
use super::naval::{ensure_water_site, save_and_reload, water_match, WATER_MAP};
use super::*;
use yr_app::animation::BuildingAnimations;
use yr_assets::AssetFs;
use yr_render::sprites::{RepairAnimation, SpriteBank};
use yr_rules::Rules;
use yr_sim::Building;

struct Installed {
    rules: Rules,
    art: yr_formats::IniFile,
}

fn installed(dir: &std::path::Path) -> Installed {
    let fs = AssetFs::open(dir).unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = Rules::load(&fs.read_ini("RULESMD.INI").unwrap(), &art);
    Installed { rules, art }
}

/// The building's foundation in cells, and where its dock is from the top
/// left corner: the centre moved by `DockingOffset0=`.
fn shape(game: &Installed, id: &str) -> ((u16, u16), (u16, u16)) {
    let art = game.rules.techno(id).unwrap().art.as_ref().unwrap();
    let (w, h) = art.foundation.unwrap();
    let text = game.art.value(&art.section, "DockingOffset0");
    let offset: Vec<i32> = text
        .map(|t| t.split(',').map(|v| v.trim().parse().unwrap()).collect())
        .unwrap_or_else(|| vec![0, 0]);
    let dock = |cells: u8, by: i32| ((i32::from(cells) * 128 + by) / 256) as u16;
    (
        (w.into(), h.into()),
        (dock(w, offset[0]), dock(h, offset[1])),
    )
}

fn put(s: &mut Session, id: &str, at: (u16, u16), size: (u16, u16), role: Role) -> u32 {
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let building = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind,
        x: at.0,
        y: at.1,
        w: size.0,
        h: size.1,
        hp: 1000,
        armor: 0,
        power: 1000,
        owner: OWNER_PLAYER,
        role,
    }]);
    building
}

/// A vehicle of the player's at half health.
fn damaged(s: &mut Session, game: &Installed, id: &str, cell: (u16, u16), loco: Loco) -> u32 {
    let kind = s.kinds.iter().position(|k| k == id).unwrap() as u16;
    let unit = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
            loco,
            speed: Fix::from_raw(48),
            hp: game.rules.techno(id).unwrap().strength.unwrap(),
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: unit,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitHealth {
            id: unit,
            health: 128,
        },
    ]);
    unit
}

/// Order the damaged vehicle onto the dock and hold the whole visit to the
/// installed numbers, its sounds and its art.
#[allow(clippy::too_many_arguments)]
fn repair(
    root: &str,
    map: &str,
    game: &Installed,
    mut s: Session,
    depot: u32,
    id: &str,
    vehicle: u32,
    dock: (u16, u16),
    reload: bool,
) {
    let g = &game.rules.globals;
    let t = game.rules.techno(id).unwrap();
    let (strength, cost) = (t.strength.unwrap(), t.cost.unwrap());
    let step = g.repair_step.unwrap();
    let price = g
        .repair_percent
        .unwrap()
        .mul_int(cost / (strength / step).max(1))
        .max(1);
    let interval = (g.urepair_rate.unwrap().units() * 900 + 999_999) / 1_000_000;
    let steps = (strength - unit(&s, vehicle).hp + step - 1) / step;
    assert!(steps > 1, "{id}");
    let building = |s: &Session| -> Building {
        s.sim
            .buildings()
            .iter()
            .find(|b| b.id == depot)
            .unwrap()
            .clone()
    };
    let kind = s.kinds[usize::from(building(&s).kind)].clone();
    assert!(
        s.sim.can_enter_support(unit(&s, vehicle), &building(&s)),
        "{kind}"
    );
    s.sim.set_credits(10_000);

    let capture = crate::menu_flow::Scratch::new();
    let out = capture.0.to_str().unwrap();
    let mut audio = AudioScene::capture(root, map, &s, out).unwrap();
    // Once whole it comes back to where it started.
    let home = {
        let u = unit(&s, vehicle);
        (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16)
    };
    s.step(&[Command::SetRally {
        id: depot,
        cell: home,
    }]);
    assert_eq!(building(&s).rally, Some(home), "{kind}");
    s.sim.drain_events();
    let enter = Command::EnterBuilding {
        id: vehicle,
        building: depot,
    };
    audio.commands(&s, std::slice::from_ref(&enter));
    let mut orders = vec![enter];
    let (mut docked, mut done) = (None, None);
    for _ in 0..4000 {
        s.step(&std::mem::take(&mut orders));
        let events = s.sim.drain_events();
        audio.update(&s, &events);
        for event in &events {
            match *event {
                Event::DockStarted { id, building } if (id, building) == (vehicle, depot) => {
                    docked = Some(s.sim.tick());
                }
                Event::UnitRepaired { id, building } if (id, building) == (vehicle, depot) => {
                    done = Some(s.sim.tick());
                }
                _ => {}
            }
        }
        if done.is_some() {
            break;
        }
        if docked == Some(s.sim.tick()) {
            let u = unit(&s, vehicle);
            let b = building(&s);
            assert_eq!(
                (u.x.to_int_floor(), u.y.to_int_floor()),
                (i32::from(b.cell.0 + dock.0), i32::from(b.cell.1 + dock.1)),
                "{kind}"
            );
            // The art opens, then works, then closes, and none of that is
            // what the resting building shows.
            let animation = BuildingAnimations::for_session(&s).get(&b);
            assert_eq!(animation.repair, Some(RepairAnimation::Working(0)));
            let mut bank = SpriteBank::open(root, map).unwrap();
            let colour = bank.house_color("Americans");
            let mut frames = |repair| {
                let mut animation = animation;
                animation.repair = repair;
                bank.get_building(&kind, colour, animation)
                    .unwrap()
                    .layers
                    .iter()
                    .map(|layer| layer.rgba.clone())
                    .collect::<Vec<_>>()
            };
            let resting = frames(None);
            // 20 ticks in, 200 ticks in and 12 ticks after, in the
            // installed sheets: `Rate=200` holds a frame 4 ticks, 400 two.
            let expected = match kind.as_str() {
                "GADEPT" | "YADEPT" => [("GGDEPT_A", 5), ("GGDEPT_B", 2), ("GGDEPT_C", 3)],
                "NADEPT" => [("NGDEPT_C", 10), ("NGDEPT_C", 22), ("NGDEPT_C", 35)],
                "CAOUTP" => [("CTOUTP_A", 5), ("CTOUTP_B", 3), ("CTOUTP_C", 3)],
                "GAYARD" => [("GGYARD_S", 6), ("GGYARD_S", 9), ("GGYARD_S", 16)],
                other => panic!("no frames named for {other}"),
            };
            let states = [
                RepairAnimation::Working(20),
                RepairAnimation::Working(200),
                RepairAnimation::Closing(12),
            ];
            // The dry map and the water map are both temperate.
            let mut assets = AssetFs::open(std::path::Path::new(root)).unwrap();
            assets.set_theater(yr_assets::Theater::Temperate);
            for (state, (sheet, frame)) in states.into_iter().zip(expected) {
                let file = assets.read(&format!("{sheet}.SHP")).expect(sheet);
                let canvas = yr_formats::ShpFile::parse(file)
                    .unwrap()
                    .decode_frame_canvas(frame)
                    .unwrap();
                // A layer's solid pixels are the frame's; shadows are not solid.
                let holds = |layer: &Vec<u8>| {
                    layer.len() == canvas.len() * 4
                        && layer
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(&canvas)
                            .all(|(p, &i)| (p[3] == 255) == (i != 0))
                };
                assert!(
                    frames(Some(state)).iter().any(holds),
                    "{kind} {state:?} {sheet} {frame}"
                );
                assert!(
                    !resting.iter().any(holds),
                    "{kind} rests on {sheet} {frame}"
                );
            }
            assert_eq!(
                frames(Some(RepairAnimation::Closing(900))),
                resting,
                "{kind}"
            );
            // A save in the middle of the repair goes on the same.
            if reload {
                let mut copy = save_and_reload(root, map, &s);
                let mut here = save_and_reload(root, map, &s);
                for _ in 0..20 {
                    here.step(&[]);
                    copy.step(&[]);
                    assert_eq!(copy.sim.state_hash(), here.sim.state_hash());
                }
            }
        }
    }
    let (docked, done) = (docked.expect("never docked"), done.expect("never whole"));
    assert_eq!(unit(&s, vehicle).hp, strength, "{kind}");
    assert_eq!(done - docked, (steps * interval) as u64, "{kind}");
    assert_eq!(s.sim.credits(), 10_000 - steps * price, "{kind}");
    // It drives off and the dock closes up.
    let b = building(&s);
    let closing = |s: &Session| BuildingAnimations::for_session(s).get(&b).repair;
    assert_eq!(closing(&s), Some(RepairAnimation::Closing(0)), "{kind}");
    for _ in 0..200 {
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    assert_eq!(closing(&s), Some(RepairAnimation::Closing(200)), "{kind}");
    let u = unit(&s, vehicle);
    let (x, y) = (u.x.to_int_floor(), u.y.to_int_floor());
    let inside = |v: i32, from: u16, size: u16| v >= i32::from(from) && v < i32::from(from + size);
    assert!(
        !(inside(x, b.cell.0, b.size.0) && inside(y, b.cell.1, b.size.1)),
        "{kind}: still on the building"
    );
    assert_eq!(s.sim.docked_at(vehicle), None);
    for _ in 0..1000 {
        if unit(&s, vehicle).target.is_none() {
            break;
        }
        s.step(&[]);
        let events = s.sim.drain_events();
        audio.update(&s, &events);
    }
    let u = unit(&s, vehicle);
    assert_eq!(
        (u.x.to_int_floor(), u.y.to_int_floor()),
        (home.0.into(), home.1.into()),
        "{kind}"
    );
    audio.finish().unwrap();
    let cues = std::fs::read_to_string(capture.0.join("audio-cues.tsv")).unwrap();
    for line in ["EVA_Repairing", "EVA_UnitRepaired"] {
        assert_eq!(
            cues.matches(&format!("\tEva\t{line}\t")).count(),
            1,
            "{kind} {line}\n{cues}"
        );
    }
}

/// Put `depot` on open ground of the dry map with a damaged vehicle of the
/// player's a few cells west of it.
fn depot_repairs(country: Country, depot: &str, vehicle: &str, reload: bool) {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let game = installed(&dir);
    assert_eq!(game.rules.techno(depot).unwrap().unit_repair, Some(true));
    let (size, dock) = shape(&game, depot);
    let mut s = start(root, country);
    assert!(s.sim.repairs_units());
    if !s.kinds.iter().any(|k| k == depot) {
        // No map or list places it, so the match has to be told of it.
        s.kinds.push(depot.into());
        s.sim.configure_depots(&s.kinds, &game.rules);
    }
    let grid = s.sim.terrain().unwrap();
    let (x, y) = (0..200)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .find(|&(x, y)| grid.supports_foundation(x, y, size.0 + 5, size.1 + 2))
        .unwrap();
    let at = (x + 4, y + 1);
    let building = put(&mut s, depot, at, size, Role::Combat);
    let tank = damaged(&mut s, &game, vehicle, (x, y + 2), Loco::Track);
    repair(root, MAP, &game, s, building, vehicle, tank, dock, reload);
}

#[test]
fn retail_allied_service_depot_repairs_a_grizzly() {
    depot_repairs(Country::America, "GADEPT", "MTNK", true);
}

#[test]
fn retail_soviet_service_depot_repairs_a_rhino() {
    depot_repairs(Country::Russia, "NADEPT", "HTNK", true);
}

#[test]
fn retail_yuri_service_depot_repairs_a_lasher() {
    // `YADEPT` is left out of `RepairBay=` and no build list names it.
    depot_repairs(Country::Yuri, "YADEPT", "LTNK", false);
}

#[test]
fn retail_captured_outpost_repairs_a_grizzly() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let game = installed(&dir);
    let (size, dock) = shape(&game, "CAOUTP");
    // The map places one, and an Engineer takes it as in a real match.
    let mut s = water_match(root, Country::America);
    let outpost = s
        .sim
        .buildings()
        .iter()
        .find(|b| s.kinds[usize::from(b.kind)] == "CAOUTP")
        .expect("the map has an outpost")
        .clone();
    assert_eq!((outpost.size, outpost.owner), (size, yr_sim::OWNER_NEUTRAL));
    let west = (outpost.cell.0 - 3, outpost.cell.1 + 1);
    let tank = damaged(&mut s, &game, "MTNK", west, Loco::Track);
    assert!(!s.sim.can_enter_support(unit(&s, tank), &outpost));
    let engineer = {
        let kind = s.kinds.iter().position(|k| k == "ENGINEER").unwrap() as u16;
        let id = s.sim.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(i32::from(west.0) + 2) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(west.1)) + Fix::from_raw(128),
                loco: Loco::Foot,
                speed: Fix::from_raw(48),
                hp: 75,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
        ]);
        id
    };
    s.step(&[Command::Engineer {
        id: engineer,
        building: outpost.id,
        action: yr_sim::EngineerAction::Capture,
    }]);
    let mine = |s: &Session| {
        let b = s.sim.buildings().iter().find(|b| b.id == outpost.id);
        b.unwrap().owner == OWNER_PLAYER
    };
    for _ in 0..600 {
        if mine(&s) {
            break;
        }
        s.step(&[]);
    }
    assert!(mine(&s), "never captured");
    repair(
        root, WATER_MAP, &game, s, outpost.id, "MTNK", tank, dock, true,
    );
}

#[test]
fn retail_allied_shipyard_repairs_a_destroyer() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let game = installed(&dir);
    let (size, dock) = shape(&game, "GAYARD");
    let mut s = water_match(root, Country::America);
    let yard_slot = slot(&s, "GAYARD");
    let at = ensure_water_site(&mut s, yard_slot);
    let building = put(&mut s, "GAYARD", at, size, Role::Shipyard);
    let grid = s.sim.terrain().unwrap();
    let cell = (1..12u16)
        .flat_map(|r| {
            [
                (at.0 + size.0 + r, at.1 + 1),
                (at.0.saturating_sub(r + 1), at.1 + 1),
                (at.0 + 1, at.1 + size.1 + r),
                (at.0 + 1, at.1.saturating_sub(r + 1)),
            ]
        })
        .find(|&(x, y)| grid.passable(Loco::Ship, x, y))
        .expect("open water beside the yard");
    let ship = damaged(&mut s, &game, "DEST", cell, Loco::Ship);
    repair(
        root, WATER_MAP, &game, s, building, "DEST", ship, dock, true,
    );
}
