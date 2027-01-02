//! Tanks roll over fences and sandbags. The Battle Fortress takes concrete.
use super::*;
use crate::{terrain::Ground, UnitSpec};

const CONCRETE: u16 = 0;
const SANDBAG: u16 = 1;
const KREMLIN: u16 = 2;
const GRIZZLY: u16 = 3;
const JEEP: u16 = 4;
const FORTRESS: u16 = 5;
const GI: u16 = 6;
const MINER: u16 = 7;
const GRINDER: u16 = 8;
const HOUSE: u16 = 9;

/// The fence or wall runs from the top of the map to the bottom.
const LINE: u16 = 10;
const SIZE: u16 = 20;

fn types() -> (Vec<String>, Rules) {
    let kinds: Vec<String> = [
        "GAWALL", "SAND", "KREML", "GRIZZLY", "JEEP", "FORT", "GI", "MINER", "GRIND", "HOUSE",
    ]
    .map(String::from)
    .into();
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=GAWALL\n1=SAND\n2=KREML\n3=GRIND\n4=HOUSE\n\
             [VehicleTypes]\n0=GRIZZLY\n1=JEEP\n2=FORT\n3=MINER\n\
             [InfantryTypes]\n0=GI\n\
             [GAWALL]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [SAND]\nWall=yes\nStrength=100\nArmor=wood\nCrushable=yes\n\
             [KREML]\nWall=yes\nStrength=300\nArmor=wood\nCrushable=no\n\
             [GRIZZLY]\nStrength=300\nCrusher=yes\n\
             [JEEP]\nStrength=200\nCrusher=no\n\
             [FORT]\nStrength=600\nCrusher=yes\nOmniCrusher=yes\n\
             [MINER]\nStrength=600\nCrusher=yes\n\
             [GI]\nStrength=125\nCrusher=yes\n\
             [GRIND]\nStrength=1000\nGrinding=yes\n\
             [HOUSE]\nStrength=500\n",
        ),
        &IniFile::parse("[GAWALL]\nDamageLevels=3\n"),
    );
    (kinds, rules)
}

fn field(wall: u16) -> Sim {
    let (kinds, rules) = types();
    let mut sim = Sim::new(5);
    sim.set_terrain(TerrainGrid::new(0, 0, SIZE.into(), SIZE.into()));
    sim.set_field_timing(vec![10; kinds.len()]);
    sim.configure_walls(&kinds, &rules);
    for y in 0..SIZE {
        sim.place_map_wall(LINE, y, wall, 0);
    }
    sim
}

fn spawn(sim: &mut Sim, kind: u16, cell: (u16, u16)) -> u32 {
    let foot = kind == GI;
    let spec = UnitSpec {
        loco: if foot { Loco::Foot } else { Loco::Track },
        speed: Fix::from_raw(64),
        hp: 300,
        armor: 0,
        weapon: None,
        role: if kind == MINER {
            Role::Harvester
        } else {
            Role::Combat
        },
    };
    sim.spawn_owned(kind, &spec, cell, OWNER_PLAYER)
}

fn place(kind: u16, (x, y): (u16, u16), (w, h): (u16, u16), role: Role, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w,
        h,
        hp: 500,
        armor: 0,
        power: 0,
        owner,
        role,
    }
}

fn go(id: u32, cell: (u16, u16)) -> Command {
    let (x, y) = centre(cell);
    Command::Move { id, x, y }
}

fn cell_of(sim: &Sim, id: u32) -> (u16, u16) {
    crate::garrison::cell(sim.units().iter().find(|u| u.id == id).unwrap())
}

/// Every wall that went down under a hull while the order was carried out.
fn drive(sim: &mut Sim, id: u32, to: (u16, u16)) -> Vec<(u16, u16)> {
    sim.step(&[go(id, to)]);
    let mut flat = Vec::new();
    for _ in 0..400 {
        for event in sim.drain_events() {
            match event {
                Event::WallFlattened { x, y, by, kind } => {
                    assert_eq!(by, id);
                    assert!(sim.is_wall_kind(kind));
                    flat.push((x, y));
                }
                Event::WallDestroyed { .. } => panic!("flattened, not blown up"),
                _ => {}
            }
        }
        sim.step(&[]);
    }
    flat
}

#[test]
fn a_crusher_drives_straight_through_a_fence_and_nobody_else_does() {
    for kind in [GRIZZLY, MINER, FORTRESS] {
        let mut sim = field(SANDBAG);
        let id = spawn(&mut sim, kind, (5, 8));
        assert_eq!(drive(&mut sim, id, (15, 8)), [(LINE, 8)], "kind {kind}");
        assert_eq!(cell_of(&sim, id), (15, 8));
        assert_eq!(sim.wall_at((LINE, 8)), None);
        assert_eq!(
            sim.terrain().unwrap().cell(LINE, 8).unwrap().overlay,
            Overlay::None
        );
        let end = sim.wall_at((LINE, 7)).unwrap();
        assert_eq!(end.mask, 1, "the fence now ends beside the gap");
        assert_eq!(sim.walls().len(), usize::from(SIZE) - 1);
    }
    for kind in [JEEP, GI] {
        let mut sim = field(SANDBAG);
        let id = spawn(&mut sim, kind, (5, 8));
        assert!(drive(&mut sim, id, (15, 8)).is_empty(), "kind {kind}");
        assert!(cell_of(&sim, id).0 < LINE);
        assert_eq!(sim.walls().len(), usize::from(SIZE));
    }
}

#[test]
fn only_a_fortress_drives_through_solid_walls() {
    for wall in [CONCRETE, KREMLIN] {
        for (kind, through) in [(GRIZZLY, false), (MINER, false), (FORTRESS, true)] {
            let mut sim = field(wall);
            let id = spawn(&mut sim, kind, (5, 8));
            let flat = drive(&mut sim, id, (15, 8));
            assert_eq!(flat.len(), usize::from(through), "wall {wall} kind {kind}");
            assert_eq!(cell_of(&sim, id).0 > LINE, through);
        }
    }
}

#[test]
fn others_follow_through_the_gap_and_a_shot_at_the_fence_is_called_off() {
    let mut sim = field(SANDBAG);
    // Otherwise the jeep would go on shooting at the bare ground.
    sim.enable_ground_fire();
    let tank = spawn(&mut sim, GRIZZLY, (5, 8));
    let jeep = spawn(&mut sim, JEEP, (5, 12));
    let i = sim.units.iter().position(|u| u.id == jeep).unwrap();
    sim.units[i].attack_ground = Some(centre((LINE, 8)));
    sim.units[i].weapon = Some(crate::combat::WeaponSpec {
        source: None,
        damage: 1,
        rof_ticks: 10,
        range: Fix::from_int(20),
        projectile_speed: Fix::ONE,
        verses: [yr_rules::Decimal::ONE; 11],
    });
    drive(&mut sim, tank, (15, 8));
    let i = sim.units.iter().position(|u| u.id == jeep).unwrap();
    assert_eq!(sim.units[i].attack_ground, None);
    drive(&mut sim, jeep, (15, 12));
    assert_eq!(cell_of(&sim, jeep), (15, 12));
}

#[test]
fn the_order_cursor_and_group_orders_know_what_a_tank_flattens() {
    let mut sim = field(SANDBAG);
    let tank = spawn(&mut sim, GRIZZLY, (5, 8));
    let gi = spawn(&mut sim, GI, (5, 9));
    let (x, y) = centre((LINE, 8));
    assert!(sim.can_move_to(tank, x, y));
    sim.step(&[go(tank, (LINE, 8)), go(gi, (LINE, 8))]);
    for _ in 0..400 {
        sim.step(&[]);
    }
    // The group spreads out, so the tank takes the piece of fence beside it.
    let (x, y) = cell_of(&sim, tank);
    assert_eq!((x, sim.wall_at((x, y))), (LINE, None));
    assert!(cell_of(&sim, gi).0 < LINE);
}

#[test]
fn the_order_cursor_offers_the_middle_of_a_wide_field_of_sandbags() {
    let mut sim = field(SANDBAG);
    for x in LINE - 6..=LINE + 6 {
        for y in 0..SIZE {
            sim.place_map_wall(x, y, SANDBAG, 0);
        }
    }
    // Nothing that stops at sandbags finds open ground close enough. One
    // set of previews answers for all three, so they must not share results.
    let ids = [JEEP, GRIZZLY, FORTRESS, JEEP].map(|kind| spawn(&mut sim, kind, (2, 8 + kind)));
    let routes = sim.routes();
    for cell in [(LINE, 8), (LINE + 8, 8)] {
        let (x, y) = centre(cell);
        let offered = ids.map(|id| routes.can_move_to(id, x, y));
        assert_eq!(offered, [false, true, true, false], "{cell:?}");
    }
}

#[test]
fn a_miner_brings_ore_home_through_a_fence() {
    let mut sim = field(SANDBAG);
    let grid = sim.terrain.as_mut().unwrap();
    grid.set_resource(14, 8, Overlay::Ore, 20);
    sim.step(&[place(HOUSE, (3, 7), (2, 2), Role::Refinery, OWNER_PLAYER)]);
    let id = spawn(&mut sim, MINER, (14, 12));
    // It starts on the far side, and only the way home leads over the fence.
    let (before, walls) = (sim.credits(), sim.walls().len());
    sim.step(&[Command::Harvest { id }]);
    for _ in 0..4000 {
        sim.step(&[]);
        if sim.credits() > before {
            break;
        }
    }
    assert!(sim.credits() > before);
    assert_eq!(sim.walls().len(), walls - 1);
}

#[test]
fn a_rally_point_may_sit_on_a_fence_and_survives_a_wall() {
    let mut sim = field(SANDBAG);
    sim.step(&[
        place(HOUSE, (2, 2), (5, 3), Role::WarFactory, OWNER_PLAYER),
        place(GRINDER, (2, 12), (3, 2), Role::Barracks, OWNER_PLAYER),
    ]);
    let [factory, barracks] = [0, 1].map(|i: usize| sim.buildings[i].clone());
    assert!(sim.can_rally_to(&factory, (LINE, 8)));
    assert!(!sim.can_rally_to(&barracks, (LINE, 8)));
    for wall in [CONCRETE, SANDBAG] {
        let mut sim = sim.clone();
        for b in &mut sim.buildings {
            b.rally = Some((7, 8 + b.id as u16));
        }
        for y in 7..12 {
            sim.place_map_wall(7, y, wall, 0);
        }
        assert!(!sim.can_rally_to(&barracks, (7, 9)));
        let copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        assert_eq!(copy.state_hash(), sim.state_hash());
    }
}

#[test]
fn a_miner_finds_ore_behind_a_fence_but_not_behind_concrete() {
    for (wall, found) in [(SANDBAG, true), (CONCRETE, false)] {
        let mut sim = field(wall);
        sim.terrain
            .as_mut()
            .unwrap()
            .set_resource(14, 8, Overlay::Ore, 5);
        let miner = spawn(&mut sim, MINER, (5, 8));
        let unit = sim.units().iter().find(|u| u.id == miner).unwrap().clone();
        let routes = sim.routes();
        assert_eq!(routes.can_harvest_at(&unit, (14, 8)), found);
        assert_eq!(routes.nearest_reachable_resource(&unit).is_some(), found);
    }
}

#[test]
fn a_fast_hull_flattens_everything_it_crosses_in_one_tick() {
    let mut sim = field(SANDBAG);
    for x in [LINE + 1, LINE + 2] {
        sim.place_map_wall(x, 8, SANDBAG, 0);
    }
    let id = spawn(&mut sim, GRIZZLY, (5, 8));
    // Three tiles a tick, so none of them ends on the first or third piece.
    sim.units[0].speed = Fix::from_raw(768 * 25 / 4);
    let mut flat = drive(&mut sim, id, (15, 8));
    flat.sort_unstable();
    assert_eq!(flat, [(LINE, 8), (LINE + 1, 8), (LINE + 2, 8)]);
}

#[test]
fn crossing_a_fence_survives_a_save_on_every_tick() {
    let mut sim = field(SANDBAG);
    let id = spawn(&mut sim, GRIZZLY, (5, 8));
    sim.step(&[go(id, (15, 8))]);
    let mut loaded = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for tick in 0..260 {
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(sim.state_hash(), loaded.state_hash(), "tick {tick}");
        loaded = Sim::from_save_bytes(&loaded.save_bytes().unwrap()).unwrap();
    }
    assert_eq!(cell_of(&loaded, id), (15, 8));
}

#[test]
fn a_save_cannot_mix_up_fences_and_walls() {
    let mut sim = field(SANDBAG);
    spawn(&mut sim, GRIZZLY, (5, 8));
    let valid = sim.save_bytes().unwrap();
    let tamper = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_slice(&valid[12..]).unwrap();
        edit(&mut v);
        let mut bad = valid[..12].to_vec();
        bad.extend(serde_json::to_vec(&v).unwrap());
        Sim::from_save_bytes(&bad)
    };
    assert!(tamper(&|_| {}).is_ok());
    let fence = usize::from(8 * SIZE + LINE);
    assert!(tamper(&|v| v["terrain"]["cells"][fence]["overlay"] = "Wall".into()).is_err());
    assert!(tamper(&|v| v["terrain"]["cells"][fence + 1]["overlay"] = "Fence".into()).is_err());
    assert!(tamper(&|v| v["walls"]["types"]["1"]["crushable"] = false.into()).is_err());
    assert!(tamper(&|v| v["walls"]["crushers"]["3"] = "Nothing".into()).is_err());
    // What a vehicle flattens decides how a match goes on.
    let weaker = tamper(&|v| v["walls"]["crushers"]["5"] = "Fences".into()).unwrap();
    assert_ne!(weaker.state_hash(), sim.state_hash());
    assert!(!sim.wall_kinds_fit(usize::from(MINER)));
    assert!(sim.wall_kinds_fit(usize::from(MINER) + 1));
}

#[test]
fn a_match_that_knows_no_walls_saves_the_fences_of_its_map() {
    let mut sim = Sim::new(5);
    let mut ground = TerrainGrid::new(0, 0, SIZE.into(), SIZE.into());
    ground.set_overlay(LINE, 3, Overlay::Fence);
    sim.set_terrain(ground);
    let bytes = sim.save_bytes().unwrap();
    assert_eq!(
        Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
        bytes
    );
}

#[test]
fn a_wall_that_goes_up_later_stops_a_tank_but_not_a_fortress() {
    for (wall, kind, through) in [
        (SANDBAG, GRIZZLY, true),
        (CONCRETE, GRIZZLY, false),
        (CONCRETE, FORTRESS, true),
    ] {
        let mut sim = field(SANDBAG);
        for y in 0..SIZE {
            sim.remove_wall((LINE, y));
        }
        let id = spawn(&mut sim, kind, (2, 8));
        // Under way on open ground, with the way ahead already worked out.
        sim.step(&[go(id, (15, 8))]);
        for y in 0..SIZE {
            sim.place_map_wall(LINE, y, wall, 0);
        }
        for _ in 0..400 {
            sim.step(&[]);
        }
        assert_eq!(
            cell_of(&sim, id).0 > LINE,
            through,
            "wall {wall} kind {kind}"
        );
        assert_eq!(sim.wall_at((LINE, 8)).is_none(), through);
    }
}

#[test]
fn a_ship_that_crushes_still_keeps_to_the_water() {
    // The installed rules give cruisers and tugs `Crusher=yes` as well.
    let mut sim = field(SANDBAG);
    let grid = sim.terrain.as_mut().unwrap();
    for x in 0..SIZE {
        grid.cell_mut(x, 19).unwrap().ground = Ground::Water;
    }
    grid.set_overlay(LINE, 19, Overlay::None);
    // Infantry never enters the list, whatever its entry says.
    let crushers: Vec<u16> = sim.walls.crushers.keys().copied().collect();
    assert_eq!(crushers, [GRIZZLY, FORTRESS, MINER]);
    for loco in [Loco::Ship, Loco::Foot, Loco::Fly] {
        assert_eq!(sim.kind_mover(GRIZZLY, loco), loco.into());
    }
    let grid = sim.terrain().unwrap();
    let ship = sim.kind_mover(GRIZZLY, Loco::Ship);
    assert!(grid.can_reach(ship, false, (2, 19), (17, 19)));
    assert!(!grid.can_reach(ship, false, (2, 19), (17, 8)));
}

#[test]
fn a_plane_flies_over_a_fence_and_leaves_it_alone() {
    for wall in [SANDBAG, CONCRETE] {
        for kind in [GRIZZLY, FORTRESS, JEEP] {
            let mut sim = field(wall);
            let id = spawn(&mut sim, kind, (5, 8));
            sim.units[0].loco = Loco::Fly;
            assert!(drive(&mut sim, id, (15, 8)).is_empty());
            assert_eq!(cell_of(&sim, id), (15, 8));
            assert_eq!(sim.walls().len(), usize::from(SIZE));
        }
    }
}

#[test]
fn a_tank_leaves_the_factory_over_a_fence_before_the_door() {
    for (kind, leaves) in [(GRIZZLY, true), (JEEP, false)] {
        let mut sim = field(SANDBAG);
        let grid = sim.terrain.as_mut().unwrap();
        grid.configure_land(&yr_rules::LandRules::default());
        sim.set_credits(1000);
        let unit = UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(64),
            hp: 300,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        };
        sim.step(&[
            place(HOUSE, (LINE - 5, 7), (5, 3), Role::WarFactory, OWNER_PLAYER),
            Command::Produce {
                factory: Factory::Vehicle,
                kind,
                product: Product::Unit(unit),
                cost: 100,
                ticks: 1,
            },
        ]);
        for _ in 0..200 {
            sim.step(&[]);
            let copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            assert_eq!(copy.state_hash(), sim.state_hash());
            let out = (sim.units().iter()).any(|u| u.x >= Fix::from_int(LINE.into()));
            let standing = usize::from(SIZE) - usize::from(out);
            assert_eq!(sim.walls().len(), standing, "it falls under the hull");
        }
        assert_eq!(sim.units().len(), usize::from(leaves), "kind {kind}");
    }
}

#[test]
fn a_tank_crosses_a_fence_to_a_grinder_or_to_wait_beside_a_house() {
    for (kind, crosses) in [(GRIZZLY, true), (JEEP, false)] {
        let mut sim = field(SANDBAG);
        let (kinds, rules) = types();
        sim.configure_support(&kinds, &rules);
        let mut garrisons = vec![crate::GarrisonType::Ineligible; kinds.len()];
        garrisons[usize::from(GI)] = crate::GarrisonType::Infantry;
        garrisons[usize::from(HOUSE)] = crate::GarrisonType::Building(2);
        sim.configure_garrisons(garrisons);
        sim.configure_infantry_movement(yr_rules::Decimal::ONE);
        sim.step(&[
            place(GRINDER, (14, 8), (1, 1), Role::Combat, OWNER_PLAYER),
            place(HOUSE, (14, 14), (2, 2), Role::Combat, crate::OWNER_NEUTRAL),
        ]);
        let (grinder, house) = (sim.buildings[0].id, sim.buildings[1].clone());
        let id = spawn(&mut sim, kind, (5, 8));
        let gi = spawn(&mut sim, GI, (13, 14));
        let group = std::collections::BTreeSet::from([gi, id]);
        let orders = sim.routes().garrison_group(&house, &group).unwrap();
        let waits = |c: &Command| matches!(c, Command::Move { id: who, .. } if *who == id);
        assert_eq!(orders.iter().any(waits), crosses, "kind {kind}: {orders:?}");

        let building = grinder;
        sim.step(&[Command::EnterBuilding { id, building }]);
        for _ in 0..400 {
            sim.step(&[]);
        }
        let gone = sim.units.iter().all(|u| u.id != id);
        assert_eq!(gone, crosses, "kind {kind}");
    }
}
