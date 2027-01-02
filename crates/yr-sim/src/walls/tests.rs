use super::WallHit;
use crate::{
    combat::WeaponSpec,
    terrain::{Loco, Overlay},
    BuildingSpec, Command, Event, Factory, Fix, Product, Role, Sim, TerrainGrid, OWNER_ENEMY,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::{Armor, Rules};

mod crushed;
mod damage;
mod interception;
mod shots;

const YARD: u16 = 0;
const WALL_A: u16 = 1;
const WALL_B: u16 = 2;
const FENCE: u16 = 3;
const TANK: u16 = 4;
const RIFLE: u16 = 5;
const PRISM: u16 = 6;
const FLAMER: u16 = 7;
const NUKER: u16 = 8;
const ROCKET: u16 = 9;
const ENGINEER: u16 = 10;

fn kinds() -> Vec<String> {
    vec![
        "YARD".into(),
        "GAWALL".into(),
        "GAFWLL".into(),
        "FENCE".into(),
        "TANK".into(),
        "RIFLE".into(),
        "PRISM".into(),
        "FLAMER".into(),
        "NUKER".into(),
        "ROCKET".into(),
        "ENG".into(),
    ]
}

fn rules() -> Rules {
    let rules_ini = IniFile::parse(
        "[General]\nWallBuildSpeedCoefficient=3.0\n\
         [BuildingTypes]\n0=YARD\n1=GAWALL\n2=GAFWLL\n3=FENCE\n\
         [VehicleTypes]\n0=TANK\n1=PRISM\n2=NUKER\n3=ROCKET\n\
         [InfantryTypes]\n0=RIFLE\n1=FLAMER\n2=ENG\n\
         [Warheads]\n0=AP\n1=SA\n2=PRISMWH\n3=FIRE\n4=NUKE\n5=ROCKWH\n\
         [YARD]\nFactory=BuildingType\nConstructionYard=yes\nStrength=1000\nArmor=steel\nBaseNormal=yes\n\
         [GAWALL]\nWall=yes\nCost=100\nStrength=300\nArmor=concrete\nBuildCat=Combat\nGuardRange=5\nAdjacent=8\nBaseNormal=no\nRepairable=false\nSelectable=no\n\
         [GAFWLL]\nWall=yes\nCost=100\nStrength=300\nArmor=concrete\nBuildCat=Combat\nGuardRange=5\nAdjacent=8\nBaseNormal=no\nRepairable=false\nSelectable=no\n\
         [FENCE]\nWall=yes\nCost=25\nStrength=100\nArmor=wood\nBuildCat=Combat\nGuardRange=0\nAdjacent=4\nBaseNormal=no\nRepairable=false\nSelectable=no\n\
         [TANK]\nPrimary=Cannon\nSpeed=6\nStrength=300\nArmor=heavy\nTurret=yes\nROT=10\n\
         [RIFLE]\nPrimary=RifleGun\nSpeed=4\nStrength=100\nArmor=none\n\
         [PRISM]\nPrimary=PrismBeam\nSpeed=4\nStrength=150\nArmor=light\n\
         [FLAMER]\nPrimary=FlameGun\nSpeed=4\nStrength=100\nArmor=none\n\
         [NUKER]\nPrimary=NukeGun\nSpeed=4\nStrength=100\nArmor=heavy\n\
         [ROCKET]\nPrimary=SplashGun\nSpeed=4\nStrength=150\nArmor=light\n\
         [ENG]\nEngineer=yes\nSpeed=4\nStrength=75\nArmor=none\n\
         [Cannon]\nDamage=100\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
         [RifleGun]\nDamage=100\nROF=5\nRange=6\nSpeed=100\nProjectile=Inviso\nWarhead=SA\n\
         [PrismBeam]\nDamage=200\nROF=5\nRange=6\nSpeed=100\nIsLaser=yes\nProjectile=Inviso\nWarhead=PRISMWH\n\
         [FlameGun]\nDamage=60\nROF=5\nRange=6\nSpeed=100\nProjectile=Inviso\nWarhead=FIRE\n\
         [NukeGun]\nDamage=10\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=NUKE\n\
         [SplashGun]\nDamage=120\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=ROCKWH\n\
         [Shell]\nInviso=no\n\
         [Inviso]\nInviso=yes\n\
         [AP]\nWall=yes\nWood=yes\nVerses=100%,100%,100%,100%,100%,100%,65%,100%,60%,100%,100%\n\
         [SA]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,75%,100%,25%,100%,100%\n\
         [PRISMWH]\nWall=yes\nVerses=100%,100%,100%,100%,100%,100%,50%,100%,50%,100%,100%\n\
         [FIRE]\nWood=yes\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,10%,100%,100%\n\
         [NUKE]\nWood=yes\nWallAbsoluteDestroyer=yes\nCellSpread=2\nPercentAtMax=50%\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,10%,100%,100%\n\
         [ROCKWH]\nWall=yes\nWood=yes\nCellSpread=1.5\nPercentAtMax=100%\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    let art_ini = IniFile::parse(
        "[YARD]\nFoundation=2x2\n\
         [GAWALL]\nFoundation=1x1\nToOverlay=GAWALL\nDamageLevels=3\nNewTheater=yes\n\
         [GAFWLL]\nFoundation=1x1\nToOverlay=GAFWLL\nDamageLevels=3\nNewTheater=yes\n\
         [FENCE]\nFoundation=1x1\nToOverlay=FENCE\nDamageLevels=2\nNewTheater=yes\n",
    );
    Rules::load(&rules_ini, &art_ini)
}

fn wall_spec() -> BuildingSpec {
    BuildingSpec {
        w: 1,
        h: 1,
        hp: 300,
        armor: Armor::Concrete.index() as u8,
        power: 0,
        role: Role::Combat,
        adjacent: 8,
        base_normal: false,
        free_unit: None,
        slaves: None,
        water_bound: false,
    }
}

fn setup_sim() -> (Sim, Rules) {
    let r = rules();
    let k = kinds();
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.set_credits(2000);
    sim.set_field_timing(vec![10; k.len()]);
    sim.configure_turrets(&k, &r);
    sim.configure_blasts(&k, &r);
    sim.configure_engineers(&k, &r);
    sim.configure_walls(&k, &r);
    sim.enable_ground_fire();
    sim.step(&[Command::PlaceBuilding {
        kind: YARD,
        x: 10,
        y: 10,
        w: 2,
        h: 2,
        hp: 1000,
        armor: Armor::Steel.index() as u8,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::ConstructionYard,
    }]);
    sim.drain_events();
    (sim, r)
}

fn build_and_place_wall(sim: &mut Sim, kind: u16, x: u16, y: u16) -> Vec<Event> {
    sim.step(&[Command::Produce {
        factory: Factory::Defence,
        kind,
        product: Product::Building(wall_spec()),
        cost: 100,
        ticks: 1,
    }]);
    sim.drain_events();
    sim.step(&[Command::PlaceProduced { kind, x, y }]);
    sim.drain_events()
}

fn centre(cell: (u16, u16)) -> (Fix, Fix) {
    (
        Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
        Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
    )
}

fn spawn_shooter(sim: &mut Sim, r: &Rules, kind: u16, weapon_id: &str, cell: (u16, u16)) -> u32 {
    let w = WeaponSpec::from_rules(r, weapon_id).unwrap();
    let (x, y) = centre(cell);
    let loco = if matches!(kind, RIFLE | FLAMER | ENGINEER) {
        Loco::Foot
    } else {
        Loco::Track
    };
    sim.step(&[Command::Spawn {
        kind,
        x,
        y,
        loco,
        speed: Fix::from_raw(64),
        hp: 200,
        armor: Armor::Heavy.index() as u8,
        weapon: Some(w),
    }]);
    sim.units().last().unwrap().id
}

#[test]
fn single_wall_places_as_overlay_joins_same_type_and_blocks_movement() {
    let (mut sim, _) = setup_sim();
    let before_buildings = sim.buildings().len();
    let before_credits = sim.credits();

    let events = build_and_place_wall(&mut sim, WALL_A, 13, 10);
    assert_eq!(sim.credits(), before_credits - 100);
    assert_eq!(
        sim.buildings().len(),
        before_buildings,
        "a placed wall becomes an overlay, not a Building"
    );
    assert_eq!(
        sim.terrain().unwrap().cell(13, 10).unwrap().overlay,
        Overlay::Wall
    );
    assert!(!sim.terrain().unwrap().passable(Loco::Track, 13, 10));
    assert!(!sim.terrain().unwrap().passable(Loco::Foot, 13, 10));
    assert!(events.contains(&Event::WallPlaced {
        x: 13,
        y: 10,
        kind: WALL_A,
    }));

    let solo = sim.wall_at((13, 10)).expect("wall should stand at (13,10)");
    assert_eq!(
        (
            solo.kind,
            solo.hp,
            solo.max_hp,
            solo.mask,
            solo.stage,
            solo.frame
        ),
        (WALL_A, 900, 900, 0, 0, 0)
    );

    // Join north (bit 1), east (bit 2), south (bit 4), west (bit 8).
    build_and_place_wall(&mut sim, WALL_A, 13, 9);
    assert_eq!(
        sim.wall_at((13, 10)).unwrap().mask,
        1,
        "north neighbor sets bit 1"
    );
    assert_eq!(
        sim.wall_at((13, 9)).unwrap().mask,
        4,
        "south neighbor sets bit 4"
    );

    build_and_place_wall(&mut sim, WALL_A, 14, 10);
    assert_eq!(
        sim.wall_at((13, 10)).unwrap().mask,
        1 | 2,
        "east neighbor sets bit 2"
    );
    assert_eq!(
        sim.wall_at((14, 10)).unwrap().mask,
        8,
        "west neighbor sets bit 8"
    );

    build_and_place_wall(&mut sim, WALL_A, 13, 11);
    assert_eq!(sim.wall_at((13, 10)).unwrap().mask, 1 | 2 | 4);

    // A different wall type to the west must NOT join WALL_A.
    build_and_place_wall(&mut sim, WALL_B, 12, 10);
    assert_eq!(
        sim.wall_at((13, 10)).unwrap().mask,
        1 | 2 | 4,
        "different wall type does not join"
    );
    assert_eq!(sim.wall_at((12, 10)).unwrap().mask, 0);
}

#[test]
fn line_placement_fills_up_to_guard_range_for_free_and_stops_at_obstructions() {
    let (mut sim, r) = setup_sim();
    // Anchor at (12, 12).
    build_and_place_wall(&mut sim, WALL_A, 12, 12);
    let credits_after_anchor = sim.credits();

    // Preview at distance 5 (gap of 4 cells: 13, 14, 15, 16) shows all 5 cells.
    let preview = sim.wall_line_cells(WALL_A, (17, 12));
    assert_eq!(
        preview,
        vec![(17, 12), (16, 12), (15, 12), (14, 12), (13, 12)]
    );

    // Placing at (17, 12) fills the 4-cell gap for 0 extra credits (only the 100 paid for the piece).
    let events = build_and_place_wall(&mut sim, WALL_A, 17, 12);
    assert_eq!(sim.credits(), credits_after_anchor - 100);
    for x in 12..=17 {
        assert!(sim.wall_at((x, 12)).is_some(), "expected wall at ({x}, 12)");
        assert_eq!(
            sim.terrain().unwrap().cell(x, 12).unwrap().overlay,
            Overlay::Wall
        );
    }
    assert_eq!(sim.wall_at((12, 12)).unwrap().mask, 2);
    assert_eq!(sim.wall_at((14, 12)).unwrap().mask, 2 | 8);
    assert_eq!(sim.wall_at((17, 12)).unwrap().mask, 8);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::WallPlaced { .. }))
            .count(),
        5
    );

    // Distance 6 (> GuardRange=5) from (12, 12) south to (12, 18) does NOT fill.
    assert_eq!(sim.wall_line_cells(WALL_A, (12, 18)), vec![(12, 18)]);
    build_and_place_wall(&mut sim, WALL_A, 12, 18);
    assert!(sim.wall_at((12, 18)).is_some());
    assert!(
        sim.wall_at((12, 15)).is_none(),
        "beyond guard range must not fill"
    );

    // Obstruction (ore) between (12, 12) and (12, 8) refuses the fill across the obstacle,
    // while still placing the valid clicked piece at (12, 8).
    sim.terrain
        .as_mut()
        .unwrap()
        .set_resource(12, 10, Overlay::Ore, 5);
    assert_eq!(sim.wall_line_cells(WALL_A, (12, 8)), vec![(12, 8)]);
    build_and_place_wall(&mut sim, WALL_A, 12, 8);
    assert!(sim.wall_at((12, 8)).is_some());
    assert!(sim.wall_at((12, 9)).is_none());
    assert!(sim.wall_at((12, 11)).is_none());

    // A ground unit standing in the gap also stops line fill across it.
    let _blocker = spawn_shooter(&mut sim, &r, TANK, "Cannon", (14, 18));
    assert_eq!(sim.wall_line_cells(WALL_A, (16, 18)), vec![(16, 18)]);

    // Corner placement fills TWO cardinal directions at once:
    // Anchor at (17, 12) and (14, 15) -> placing at (17, 15) connects north (to 17,12) and west (to 14,15).
    build_and_place_wall(&mut sim, WALL_A, 14, 15);
    build_and_place_wall(&mut sim, WALL_A, 17, 15);
    for y in 12..=15 {
        assert!(sim.wall_at((17, y)).is_some(), "north arm at (17, {y})");
    }
    for x in 14..=17 {
        assert!(sim.wall_at((x, 15)).is_some(), "west arm at ({x}, 15)");
    }
    assert_eq!(sim.wall_at((17, 15)).unwrap().mask, 1 | 8);

    // Walls have BaseNormal=no: a cell > Adjacent=8 from YARD (10..12, 10..12) is refused even next to a wall.
    // YARD extends to x=11, Adjacent=8 allows up to x=20. x=21 is outside Adjacent=8.
    assert!(!sim.can_place(OWNER_PLAYER, &wall_spec(), 21, 12));
}

#[test]
fn routes_change_mid_drive_when_a_wall_goes_up_or_comes_down() {
    let (mut sim, r) = setup_sim();
    // Part 1: wall goes UP in front of a driving tank -> tank detours around it and still arrives!
    let tank = spawn_shooter(&mut sim, &r, TANK, "Cannon", (4, 14));
    let dest = centre((16, 14));
    sim.step(&[Command::Move {
        id: tank,
        x: dest.0,
        y: dest.1,
    }]);
    // Drive partway across clear row y=14.
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == tank)
            .unwrap()
            .y
            .to_int_floor(),
        14
    );
    // Put up a wall line across x=10, y=13..=15 right in its path!
    sim.place_map_wall(10, 13, WALL_A, 0);
    sim.place_map_wall(10, 14, WALL_A, 0);
    sim.place_map_wall(10, 15, WALL_A, 0);
    // Also place a player wall via build_and_place_wall on y=16 to trigger live placement reroute.
    build_and_place_wall(&mut sim, WALL_A, 10, 16);

    for _ in 0..500 {
        sim.step(&[]);
        let u = sim.units().iter().find(|u| u.id == tank).unwrap();
        let cell = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
        assert!(
            sim.wall_at(cell).is_none(),
            "tank must never drive through a wall at {cell:?}"
        );
        if u.target.is_none() {
            break;
        }
    }
    let u = sim.units().iter().find(|u| u.id == tank).unwrap();
    assert_eq!(
        (u.x.to_int_floor(), u.y.to_int_floor()),
        (16, 14),
        "tank detoured around the new wall and reached its destination (target={:?} path={:?} facing={} pos=({:?},{:?}))",
        u.target,
        u.path,
        u.facing,
        u.x,
        u.y,
    );

    // Part 2: wall comes DOWN mid-drive -> tank stops detouring and cuts straight through the breach!
    let (mut sim, r) = setup_sim();
    // Long barrier across x=10 from y=2..=23 (leaving only y=1 open far to the north).
    for y in 2..=23 {
        sim.place_map_wall(10, y, WALL_A, 0);
    }
    let driver = spawn_shooter(&mut sim, &r, TANK, "Cannon", (6, 18));
    let breaker = spawn_shooter(&mut sim, &r, NUKER, "NukeGun", (7, 18));
    let goal = centre((14, 18));
    sim.step(&[Command::Move {
        id: driver,
        x: goal.0,
        y: goal.1,
    }]);
    // Let driver turn and head north on the long detour.
    for _ in 0..45 {
        sim.step(&[]);
    }
    let mid_y = sim
        .units()
        .iter()
        .find(|u| u.id == driver)
        .unwrap()
        .y
        .to_int_floor();
    assert!(mid_y < 18, "driver started detouring north, y={mid_y}");

    // Now break the wall at (10, 18) while driver is still far south of y=1!
    let breach = centre((10, 18));
    sim.step(&[Command::AttackGround {
        id: breaker,
        x: breach.0,
        y: breach.1,
    }]);
    let mut min_y = 24;
    for _ in 0..500 {
        sim.step(&[]);
        let u = sim.units().iter().find(|u| u.id == driver).unwrap();
        min_y = min_y.min(u.y.to_int_floor());
        if u.target.is_none() {
            break;
        }
    }
    let u = sim.units().iter().find(|u| u.id == driver).unwrap();
    assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (14, 18));
    assert!(
        min_y > 5,
        "driver should cut through the breach instead of walking all the way to y=1 (min_y={min_y})"
    );
}

#[test]
fn older_saves_omit_walls_and_hostile_wall_saves_are_rejected() {
    // Older sim without configure_walls has no walls JSON and refuses wall AttackGround.
    let mut old = Sim::new(7);
    old.set_terrain(TerrainGrid::new(0, 0, 10, 10));
    old.terrain
        .as_mut()
        .unwrap()
        .set_overlay(5, 5, Overlay::Wall);
    let bytes = old.save_bytes().unwrap();
    let json = String::from_utf8_lossy(&bytes[12..]);
    assert!(
        !json.contains("\"walls\""),
        "unused walls table must be omitted"
    );
    assert!(!crate::save::names_walls(&bytes));
    assert_eq!(
        Sim::from_save_bytes(&bytes).unwrap().state_hash(),
        old.state_hash()
    );

    // New sim with a wall round-trips and validates hostile mutations.
    let (mut sim, _) = setup_sim();
    build_and_place_wall(&mut sim, WALL_A, 13, 10);
    let valid = sim.save_bytes().unwrap();
    assert!(crate::save::names_walls(&valid));
    assert!(!crate::save::names_walls(&valid[..valid.len() / 2]));
    assert_eq!(
        Sim::from_save_bytes(&valid).unwrap().state_hash(),
        sim.state_hash()
    );

    let tamper = |edit: fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_slice(&valid[12..]).unwrap();
        edit(&mut v);
        let mut bad = valid[..12].to_vec();
        bad.extend(serde_json::to_vec(&v).unwrap());
        Sim::from_save_bytes(&bad)
    };

    assert!(tamper(|v| v["walls"]["cells"][0]["hp"] = 0.into()).is_err());
    assert!(tamper(|v| v["walls"]["cells"][0]["hp"] = 901.into()).is_err());
    assert!(tamper(|v| v["walls"]["cells"][0]["kind"] = 999.into()).is_err());
    assert!(tamper(|v| {
        let dup = v["walls"]["cells"][0].clone();
        v["walls"]["cells"].as_array_mut().unwrap().push(dup);
    })
    .is_err());
    assert!(tamper(|v| {
        // Terrain overlay cleared while wall cell still claims to stand there.
        let idx = 10 * 24 + 13;
        v["terrain"]["cells"][idx]["overlay"] = "None".into();
    })
    .is_err());
    assert!(tamper(|v| {
        v["walls"]["types"]["1"]["damage_levels"] = 0.into();
    })
    .is_err());
    assert!(tamper(|v| {
        v["walls"]["types"]["1"]["guard_range"] = 99.into();
    })
    .is_err());
    for (field, damage) in [
        ("deaths", -50),
        ("deaths", i64::MAX),
        ("elite_crashes", -50),
        ("bomb", -50),
    ] {
        let mut v: serde_json::Value = serde_json::from_slice(&valid[12..]).unwrap();
        v["walls"][field] = match field {
            "bomb" => serde_json::json!(["Wall", damage]),
            _ => serde_json::json!({ "1": ["Wall", damage] }),
        };
        let mut bad = valid[..12].to_vec();
        bad.extend(serde_json::to_vec(&v).unwrap());
        assert!(Sim::from_save_bytes(&bad).is_err(), "{field} {damage}");
    }
}

#[test]
fn a_map_wall_starts_at_its_drawn_damage_level() {
    let (mut sim, _) = setup_sim();
    // Map-placed damaged wall (overlay_data=18 -> stage 1, mask 2) initializes at stage 1 HP.
    sim.place_map_wall(5, 5, WALL_A, 18);
    let w = sim.wall_at((5, 5)).unwrap();
    assert_eq!((w.stage, w.hp), (1, 600));
    // Nothing stands beside it, whatever joint the map drew.
    assert_eq!((w.mask, w.frame), (0, 16));
    // Placing an adjacent wall connects and updates mask while keeping stage 1.
    sim.place_map_wall(6, 5, WALL_A, 0);
    let w = sim.wall_at((5, 5)).unwrap();
    assert_eq!((w.stage, w.mask, w.frame), (1, 2, 18));
    // Verify ground cells off-map or absent cannot hold map walls.
    let mut sparse = Sim::new(1);
    sparse.set_terrain(TerrainGrid::from_tiles(
        0,
        0,
        4,
        4,
        [(0, 0, 0, 13, 0)].into_iter(),
    ));
    sparse.configure_walls(&kinds(), &rules());
    sparse.place_map_wall(2, 2, WALL_A, 0);
    assert!(sparse.wall_at((2, 2)).is_none());
}
