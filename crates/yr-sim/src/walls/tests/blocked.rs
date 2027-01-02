//! Line-of-sight blocking and projectile interception for `SubjectToWalls=yes` (#1888).
use super::super::{visit_line_cells, STAND_SEARCHES};
use super::*;
use crate::{
    air::{Flight, FlightPhase},
    garrison::centre,
    path::SEARCHES,
    terrain::Ground,
    FiringStance, GarrisonType,
};

const STONE: u16 = 0;
const FENCE: u16 = 1;
const PILLBOX: u16 = 2;
const GATT_TOWER: u16 = 3;
const HOUSE: u16 = 4;
const RIFLE: u16 = 5;
const TANK: u16 = 6;
const SABOT_TANK: u16 = 7;
const TESLA_TANK: u16 = 8;
const SHOCK_TROOPER: u16 = 9;
const MORTAR: u16 = 10;
const FLAK: u16 = 11;
const MINER: u16 = 12;
const IFV: u16 = 13;
const DOG: u16 = 14;
const DRONE: u16 = 15;
const PLANE: u16 = 16;

fn arena_kinds() -> Vec<String> {
    [
        "STONE",
        "FENCE",
        "PILLBOX",
        "GATT_TOWER",
        "HOUSE",
        "RIFLE",
        "TANK",
        "SABOT_TANK",
        "TESLA_TANK",
        "SHOCK_TROOPER",
        "MORTAR",
        "FLAK",
        "MINER",
        "IFV",
        "DOG",
        "DRONE",
        "PLANE",
    ]
    .map(String::from)
    .to_vec()
}

fn arena_rules() -> Rules {
    let all = ["100%"; 11].join(",");
    Rules::load(
        &IniFile::parse(&format!(
            "[General]\nVeteranRatio=1\nVeteranCap=2\n\
             [BuildingTypes]\n0=STONE\n1=FENCE\n2=PILLBOX\n3=GATT_TOWER\n4=HOUSE\n\
             [InfantryTypes]\n0=RIFLE\n1=SHOCK_TROOPER\n2=MORTAR\n3=FLAK\n4=DOG\n\
             [VehicleTypes]\n0=TANK\n1=SABOT_TANK\n2=TESLA_TANK\n3=MINER\n4=IFV\n5=DRONE\n\
             [AircraftTypes]\n0=PLANE\n\
             [Warheads]\n0=SA\n1=AP\n2=ULTRA\n3=ELEC\n4=SHOCK\n5=FLAKWH\n6=PARADOG\n7=PARADRON\n\
             [STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [FENCE]\nWall=yes\nStrength=100\nArmor=wood\nCrushable=yes\n\
             [PILLBOX]\nPrimary=RifleGun\nStrength=400\nArmor=steel\n\
             [GATT_TOWER]\nIsGattling=yes\nWeaponStages=2\nStage1=10\nStage2=20\nRateUp=2\nRateDown=1\n\
             WeaponCount=4\nWeapon1=RifleGun\nWeapon2=AirGun\nWeapon3=RifleGun\nWeapon4=AirGun\nStrength=500\nArmor=steel\n\
             [HOUSE]\nCanBeOccupied=yes\nCanOccupyFire=yes\nStrength=1000\nArmor=wood\n\
             [RIFLE]\nDeployer=yes\nDeployFire=yes\nPrimary=RifleGun\nSecondary=DeployedGun\nOccupyWeapon=RifleGun\nOccupier=yes\nIFVMode=1\nSize=1\nSpeed=4\nStrength=200\nArmor=none\n\
             [SHOCK_TROOPER]\nPrimary=ShockBolt\nSpeed=4\nStrength=200\nArmor=none\n\
             [MORTAR]\nPrimary=ArcGun\nIFVMode=2\nSize=1\nSpeed=4\nStrength=200\nArmor=none\n\
             [FLAK]\nPrimary=FlakGround\nSpeed=4\nStrength=200\nArmor=none\n\
             [DOG]\nPrimary=DogBite\nGuardRange=5\nSpeed=6\nStrength=150\nArmor=none\n\
             [TANK]\nPrimary=Cannon\nCrusher=yes\nSpeed=6\nStrength=400\nArmor=heavy\n\
             [SABOT_TANK]\nPrimary=SabotGun\nSpeed=6\nStrength=400\nArmor=heavy\n\
             [TESLA_TANK]\nPrimary=TeslaBolt\nSpeed=6\nStrength=400\nArmor=heavy\n\
             [MINER]\nCost=100\nPrimary=RifleGun\nElitePrimary=Cannon\nSpeed=6\nStrength=400\nArmor=heavy\n\
             [IFV]\nGunner=yes\nPassengers=1\nSizeLimit=1\nWeaponCount=3\nWeapon1=IfvMissile\nWeapon2=RifleGun\nWeapon3=ArcGun\nSpeed=8\nStrength=300\nArmor=light\n\
             [DRONE]\nPrimary=DroneLeap\nGuardRange=5\nSpeed=8\nStrength=150\nArmor=light\n\
             [PLANE]\nPrimary=Cannon\nSpeed=10\nStrength=300\nArmor=light\n\
             [RifleGun]\nDamage=20\nROF=5\nRange=5\nSpeed=100\nProjectile=InvisoLow\nWarhead=SA\n\
             [DeployedGun]\nDamage=30\nROF=5\nRange=6\nSpeed=100\nProjectile=InvisoLow\nWarhead=SA\n\
             [AirGun]\nDamage=20\nROF=5\nRange=6\nSpeed=100\nProjectile=AirOnly\nWarhead=SA\n\
             [Cannon]\nDamage=100\nROF=10\nRange=6\nSpeed=40\nProjectile=Shell\nWarhead=AP\n\
             [SabotGun]\nDamage=150\nROF=10\nRange=6\nSpeed=40\nProjectile=Shell\nWarhead=ULTRA\n\
             [TeslaBolt]\nDamage=120\nROF=10\nRange=5\nSpeed=100\nIsElectricBolt=yes\nProjectile=InvisoLow\nWarhead=ELEC\n\
             [ShockBolt]\nDamage=50\nROF=10\nRange=5\nSpeed=100\nIsElectricBolt=yes\nProjectile=InvisoLow\nWarhead=SHOCK\n\
             [ArcGun]\nDamage=80\nROF=10\nRange=6\nSpeed=40\nProjectile=ArcShell\nWarhead=AP\n\
             [FlakGround]\nDamage=40\nROF=10\nRange=6\nSpeed=40\nProjectile=FlakShell\nWarhead=FLAKWH\n\
             [IfvMissile]\nDamage=50\nROF=10\nRange=6\nSpeed=50\nProjectile=MissileP\nWarhead=AP\n\
             [DogBite]\nDamage=30\nROF=10\nRange=2.2\nSpeed=30\nLimboLaunch=yes\nProjectile=DogJump\nWarhead=PARADOG\n\
             [DroneLeap]\nDamage=50\nROF=10\nRange=2.2\nSpeed=30\nLimboLaunch=yes\nProjectile=DroneJump\nWarhead=PARADRON\n\
             [InvisoLow]\nInviso=yes\nAA=yes\nAG=yes\nSubjectToWalls=yes\n\
             [AirOnly]\nInviso=yes\nAA=yes\nAG=no\nSubjectToWalls=no\n\
             [Shell]\nInviso=no\nArcing=yes\nAA=yes\nAG=yes\nSubjectToWalls=yes\n\
             [ArcShell]\nInviso=no\nArcing=yes\nSubjectToWalls=no\n\
             [FlakShell]\nInviso=no\nArcing=yes\nSubjectToWalls=yes\n\
             [MissileP]\nInviso=no\nAA=yes\nAG=yes\nSubjectToWalls=no\n\
             [DogJump]\nInviso=no\nSubjectToWalls=yes\n\
             [DroneJump]\nInviso=no\nSubjectToWalls=yes\n\
             [SA]\nBullets=yes\nVerses={all}\n\
             [AP]\nWall=yes\nWood=yes\nCellSpread=.3\nPercentAtMax=1\nVerses={all}\n\
             [ULTRA]\nWall=yes\nWood=yes\nVerses={all}\n\
             [ELEC]\nWall=yes\nWood=yes\nVerses={all}\n\
             [SHOCK]\nWood=yes\nVerses={all}\n\
             [FLAKWH]\nCellSpread=1.0\nPercentAtMax=1\nVerses={all}\n\
             [PARADOG]\nParasite=yes\nVerses={all}\n\
             [PARADRON]\nParasite=yes\nVerses={all}\n"
        )),
        &IniFile::parse(
            "[STONE]\nToOverlay=STONE\nDamageLevels=3\n\
             [FENCE]\nToOverlay=FENCE\nDamageLevels=2\n\
             [RIFLE]\nSequence=Post\n\
             [Post]\nDeploy=0,1,0\nDeployed=1,1,1\nDeployedFire=2,1,1\nUndeploy=3,1,0\n",
        ),
    )
}

fn arena(size: usize, wall_shots: bool) -> (Sim, Rules) {
    let rules = arena_rules();
    let kinds = arena_kinds();
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, size, size));
    sim.configure_garrisons(vec![
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Building(2),
        GarrisonType::Infantry,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
        GarrisonType::Ineligible,
    ]);
    sim.configure_garrison_fire(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_gattlings(&kinds, &rules);
    sim.configure_defences(&kinds, &rules);
    sim.configure_defence_gattlings(&kinds, &rules);
    sim.configure_transports(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_parasites(&kinds, &rules);
    sim.configure_attack_move_ranges(&kinds, &rules);
    sim.configure_walls(&kinds, &rules);
    if wall_shots {
        sim.configure_wall_shots(&rules);
    }
    sim.enable_ground_fire();
    (sim, rules)
}

fn spawn(
    sim: &mut Sim,
    rules: &Rules,
    kind: u16,
    weapon_name: Option<&str>,
    cell: (u16, u16),
    owner: u8,
) -> u32 {
    let loco = match kind {
        PLANE => Loco::Fly,
        TANK | SABOT_TANK | TESLA_TANK | MINER | IFV | DRONE => Loco::Track,
        _ => Loco::Foot,
    };
    let spec = crate::UnitSpec {
        loco,
        speed: Fix::from_raw(48),
        hp: 400,
        armor: 0,
        weapon: weapon_name.map(|w| WeaponSpec::from_rules(rules, w).unwrap()),
        role: Role::Combat,
    };
    sim.spawn_owned(kind, &spec, cell, owner)
}

fn line_vec(a: (Fix, Fix), b: (Fix, Fix)) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    visit_line_cells(a, b, |c| {
        out.push(c);
        true
    });
    out
}

#[test]
fn line_cells_is_exact_reverse_in_both_directions_including_corners() {
    let pt = |x, y| (Fix::from_raw(x), Fix::from_raw(y));
    let pairs = [
        // Cardinal, horizontal and vertical.
        (centre((2, 5)), centre((9, 5))),
        (centre((5, 2)), centre((5, 9))),
        // Exact 45-degree diagonals through grid corners in all 4 quadrants.
        (centre((4, 4)), centre((7, 7))),
        (centre((4, 7)), centre((7, 4))),
        (centre((7, 7)), centre((4, 4))),
        (centre((7, 4)), centre((4, 7))),
        // Arbitrary slopes and sub-cell positions.
        (pt(512 + 37, 1024 + 211), pt(2048 + 199, 1536 + 13)),
        (pt(256 + 1, 256 + 255), pt(1792 + 254, 1024 + 7)),
        // Endpoints on exact grid boundaries and corners.
        (pt(1280, 1280), pt(768, 1280)),
        (pt(1024, 1024), pt(1280, 1280)),
        (pt(1280, 1280), pt(1280, 1792)),
        (pt(1024, 1280), pt(1792, 1536)),
        // Zero-length segment.
        (centre((5, 5)), centre((5, 5))),
    ];
    for (a, b) in pairs {
        let fwd = line_vec(a, b);
        let mut rev = line_vec(b, a);
        rev.reverse();
        assert_eq!(fwd, rev, "asymmetric traversal between {a:?} and {b:?}");
    }
    // Exact corner between (4,4) and (5,5) visits both orthogonal corner cells.
    let diag = line_vec(centre((4, 4)), centre((5, 5)));
    assert_eq!(diag, vec![(4, 4), (4, 5), (5, 4), (5, 5)]);
    // Reverse visits the exact reverse sequence.
    assert_eq!(
        line_vec(centre((5, 5)), centre((4, 4))),
        vec![(5, 5), (5, 4), (4, 5), (4, 4)]
    );
}

#[test]
fn wall_blocks_infantry_moves_to_clear_stand_and_fires() {
    let has_clear_line = |sim: &Sim, from: (Fix, Fix), to: (Fix, Fix)| {
        let start = (from.0.to_int_floor(), from.1.to_int_floor());
        let end = (to.0.to_int_floor(), to.1.to_int_floor());
        let mut clear = true;
        visit_line_cells(from, to, |c| {
            if c != start
                && c != end
                && u16::try_from(c.0)
                    .ok()
                    .zip(u16::try_from(c.1).ok())
                    .is_some_and(|cell| sim.wall_at(cell).is_some())
            {
                clear = false;
                return false;
            }
            true
        });
        clear
    };

    // Case 1: finite wall requiring a detour around the end.
    let (mut sim, rules) = arena(24, true);
    for y in 8..=12u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    let start_pos = {
        let u = sim.ground_unit(rifle).unwrap();
        (u.x, u.y)
    };
    let enemy_pos = {
        let e = sim.ground_unit(enemy).unwrap();
        (e.x, e.y)
    };
    sim.step(&[Command::Attack {
        id: rifle,
        target: enemy,
    }]);
    assert_eq!(
        sim.ground_unit(rifle).unwrap().shots,
        0,
        "rifle must not fire through wall from starting cell"
    );
    assert_eq!(sim.ground_unit(enemy).unwrap().hp, 400);
    let searches_before = SEARCHES.get();
    let mut fired_from = None;
    for _ in 0..120 {
        sim.step(&[]);
        let u = sim.ground_unit(rifle).unwrap();
        if u.shots > 0 {
            fired_from = Some((u.x, u.y));
            break;
        }
    }
    let fired_from = fired_from.expect("rifle should walk around wall and fire");
    assert_ne!(
        fired_from, start_pos,
        "rifle must move before firing its first shot"
    );
    assert_ne!(
        (fired_from.0.to_int_floor(), fired_from.1.to_int_floor()),
        (8, 10),
        "rifle must leave its blocked starting cell"
    );
    assert!(
        has_clear_line(&sim, fired_from, enemy_pos),
        "first shot must come from a position with a clear line to the enemy"
    );
    assert!(
        sim.ground_unit(enemy).unwrap().hp < 400,
        "enemy should take damage once line is clear"
    );
    let searches_used = SEARCHES.get() - searches_before;
    assert!(
        searches_used <= 4,
        "detour should not search every tick, ran {searches_used} searches"
    );

    // Case 2: impassable river plus single wall post. The target cell is unreachable,
    // yet stepping one cell north gives a clear line across the river.
    let (mut sim, rules) = arena(20, true);
    for y in 0..20u16 {
        sim.terrain
            .as_mut()
            .unwrap()
            .cell_mut(11, y)
            .unwrap()
            .ground = Ground::Water;
    }
    sim.place_map_wall(10, 10, STONE, 0);
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    let start_pos = {
        let u = sim.ground_unit(rifle).unwrap();
        (u.x, u.y)
    };
    let enemy_pos = {
        let e = sim.ground_unit(enemy).unwrap();
        (e.x, e.y)
    };
    sim.step(&[Command::Attack {
        id: rifle,
        target: enemy,
    }]);
    assert_eq!(
        sim.ground_unit(rifle).unwrap().shots,
        0,
        "rifle must not fire through river-side wall post from starting cell"
    );
    assert_eq!(sim.ground_unit(enemy).unwrap().hp, 400);
    let mut fired_from = None;
    for _ in 0..40 {
        sim.step(&[]);
        let u = sim.ground_unit(rifle).unwrap();
        if u.shots > 0 {
            fired_from = Some((u.x, u.y));
            break;
        }
    }
    let fired_from = fired_from.expect("rifle should sidestep wall and fire across water");
    assert_ne!(
        fired_from, start_pos,
        "river-side rifle must move before firing"
    );
    assert_ne!(
        (fired_from.0.to_int_floor(), fired_from.1.to_int_floor()),
        (8, 10),
        "river-side rifle must leave its blocked starting cell"
    );
    assert!(
        has_clear_line(&sim, fired_from, enemy_pos),
        "river-side first shot must come from a clear line"
    );
    assert!(sim.ground_unit(enemy).unwrap().hp < 400);
}

#[test]
fn sealed_wall_does_not_search_every_tick_and_resumes_when_breached() {
    let (mut sim, rules) = arena(20, true);
    for x in 10..=14u16 {
        sim.place_map_wall(x, 8, STONE, 0);
        sim.place_map_wall(x, 12, STONE, 0);
    }
    for y in 9..=11u16 {
        sim.place_map_wall(10, y, STONE, 0);
        sim.place_map_wall(14, y, STONE, 0);
    }
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    let stand_before_order = STAND_SEARCHES.get();
    sim.step(&[Command::Attack {
        id: rifle,
        target: enemy,
    }]);
    assert_eq!(
        STAND_SEARCHES.get() - stand_before_order,
        1,
        "first check should populate the firing-stand cache once"
    );
    let searches_before = SEARCHES.get();
    let stand_searches_before = STAND_SEARCHES.get();
    for _ in 0..50 {
        sim.step(&[]);
    }
    assert_eq!(sim.ground_unit(rifle).unwrap().shots, 0);
    assert_eq!(sim.ground_unit(enemy).unwrap().hp, 400);
    assert_eq!(
        SEARCHES.get() - searches_before,
        0,
        "sealed wall must not run A* searches every tick"
    );
    assert_eq!(
        STAND_SEARCHES.get() - stand_searches_before,
        0,
        "sealed wall must reuse the firing-stand cache rather than rescanning the grid"
    );
    // Destroy one wall cell: the cached stands invalidate and the rifle shoots through.
    sim.damage_wall_cell((10, 10), WallHit::Absolute, 1);
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert!(
        sim.ground_unit(rifle).unwrap().shots > 0,
        "rifle should fire once breach opens"
    );
    assert!(sim.ground_unit(enemy).unwrap().hp < 400);

    // Attack-move resumes its destination when a wall seals off its target.
    let (mut sim, rules) = arena(20, true);
    let shooter = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (6, 10),
        OWNER_PLAYER,
    );
    let foe = spawn(&mut sim, &rules, RIFLE, None, (10, 10), OWNER_ENEMY);
    let dest = centre((6, 16));
    sim.step(&[Command::AttackMove {
        id: shooter,
        x: dest.0,
        y: dest.1,
    }]);
    assert_eq!(sim.ground_unit(shooter).unwrap().attack, Some(foe));
    // Place a wall between shooter and foe.
    sim.place_map_wall(8, 10, STONE, 0);
    for _ in 0..3 {
        sim.step(&[]);
    }
    let u = sim.ground_unit(shooter).unwrap();
    assert_eq!(u.attack, None, "attack-move drops wall-blocked target");
    assert!(u.y > centre((6, 10)).1, "unit resumed attack-move");
}

#[test]
fn structures_garrisons_and_deployed_infantry_hold_fire_behind_wall() {
    let (mut sim, rules) = arena(24, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    // Pillbox, Gattling Tower, and Garrisoned House on the west side.
    sim.step(&[
        Command::PlaceBuilding {
            kind: PILLBOX,
            x: 7,
            y: 9,
            w: 1,
            h: 1,
            hp: 400,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: GATT_TOWER,
            x: 7,
            y: 12,
            w: 1,
            h: 1,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: HOUSE,
            x: 6,
            y: 6,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
    ]);
    let pillbox = sim.buildings()[0].id;
    let gatt = sim.buildings()[1].id;
    let house = sim.buildings()[2].id;
    let occ = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (5, 7),
        OWNER_PLAYER,
    );
    sim.step(&[Command::EnterBuilding {
        id: occ,
        building: house,
    }]);
    while sim.occupants(house).is_empty() {
        sim.step(&[]);
    }
    // Deployed GI at (8, 10).
    let gi = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let stance = FiringStance::from_rules(&rules, "RIFLE", RIFLE).unwrap();
    sim.step(&[Command::SetStance {
        id: gi,
        stance: Some(stance),
    }]);
    sim.step(&[]);
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    assert!(!sim.can_order_defence_attack(pillbox, enemy));
    assert!(!sim.can_order_defence_attack(gatt, enemy));
    assert!(!sim.can_order_garrison_attack(house, enemy));
    assert!(!sim.can_attack_target(sim.ground_unit(gi).unwrap(), enemy));
    for _ in 0..25 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(enemy).unwrap().hp,
        400,
        "structures, garrisons and deployed infantry must hold fire behind a wall"
    );
    // Air unit over the wall IS shot at by the Gattling Tower and Pillbox.
    let plane = spawn(&mut sim, &rules, PLANE, None, (12, 10), OWNER_ENEMY);
    let gun = WeaponSpec::from_rules(&rules, "RifleGun").unwrap();
    let air_target = |sim: &mut Sim, docked: bool| {
        let u = sim.units.iter_mut().find(|u| u.id == plane).unwrap();
        u.y = Fix::from_int(8) + Fix::from_raw(128);
        u.flight = docked.then(|| {
            Box::new(Flight {
                ammo: 0,
                reload_left: 0,
                repair_left: 0,
                altitude: 0,
                home: None,
                pad_bound: false,
                phase: FlightPhase::Docked { pad: 0, slot: 0 },
            })
        });
        [
            sim.can_order_defence_attack(pillbox, plane),
            sim.can_order_defence_attack(gatt, plane),
            sim.can_order_garrison_attack(house, plane),
            sim.can_attack_target(sim.ground_unit(gi).unwrap(), plane),
            sim.site_any(&sim.buildings()[0], OWNER_PLAYER, [Some((&gun, 0)); 2]),
        ]
    };
    // A plane on its dock stands on the ground, so the wall covers it.
    assert_eq!(air_target(&mut sim, true), [false; 5]);
    assert_eq!(air_target(&mut sim, false), [true; 5]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert!(
        sim.ground_unit(plane).unwrap().hp < 400,
        "defences must shoot air targets over walls"
    );
    // Break the wall in front of the Pillbox and deployed GI: now they fire.
    for y in 7..=13u16 {
        sim.damage_wall_cell((10, y), WallHit::Absolute, 1);
    }
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert!(
        sim.ground_unit(enemy).unwrap().hp < 400,
        "structures and deployed GI fire once the wall is gone"
    );
}

#[test]
fn auto_targeting_skips_walled_targets_unless_weapon_can_shoot_through_or_break() {
    let (mut sim, rules) = arena(24, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    // Idle rifle skips closer enemy behind wall (dist 3) and shoots open enemy (dist 4).
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let walled = spawn(&mut sim, &rules, RIFLE, None, (11, 10), OWNER_ENEMY);
    let open = spawn(&mut sim, &rules, RIFLE, None, (4, 10), OWNER_ENEMY);
    sim.step(&[]);
    assert_eq!(sim.ground_unit(rifle).unwrap().attack, Some(open));
    assert_eq!(sim.ground_unit(walled).unwrap().hp, 400);
    assert!(sim.ground_unit(open).unwrap().hp < 400);

    // Tank (moving Wall=yes), Tesla Tank (instant Wall=yes) and Mortar (SubjectToWalls=no)
    // all auto-acquire a target behind a concrete wall.
    for (kind, weapon) in [
        (TANK, "Cannon"),
        (TESLA_TANK, "TeslaBolt"),
        (MORTAR, "ArcGun"),
    ] {
        let (mut s, r) = arena(20, true);
        for y in 4..=16u16 {
            s.place_map_wall(10, y, STONE, 0);
        }
        let u = spawn(&mut s, &r, kind, Some(weapon), (8, 10), OWNER_PLAYER);
        let e = spawn(&mut s, &r, RIFLE, None, (12, 10), OWNER_ENEMY);
        s.step(&[]);
        assert_eq!(
            s.ground_unit(u).unwrap().attack,
            Some(e),
            "{weapon} should auto-acquire over concrete wall"
        );
    }

    // Shock trooper (Wood=yes, Wall=no, Inviso=yes): skips concrete wall, shoots over wood fence.
    for (wall_kind, should_shoot) in [(STONE, false), (FENCE, true)] {
        let (mut s, r) = arena(20, true);
        for y in 4..=16u16 {
            s.place_map_wall(10, y, wall_kind, 0);
        }
        let shock = spawn(
            &mut s,
            &r,
            SHOCK_TROOPER,
            Some("ShockBolt"),
            (8, 10),
            OWNER_PLAYER,
        );
        let e = spawn(&mut s, &r, RIFLE, None, (12, 10), OWNER_ENEMY);
        s.step(&[]);
        assert_eq!(
            s.ground_unit(shock).unwrap().shots > 0,
            should_shoot,
            "wall kind {wall_kind}"
        );
        assert_eq!(s.ground_unit(e).unwrap().hp < 400, should_shoot);
    }
}

#[test]
fn moving_wall_yes_shot_hits_first_wall_once_with_blast_and_ends_there() {
    for (kind, weapon, damage) in [(TANK, "Cannon", 100), (SABOT_TANK, "SabotGun", 150)] {
        let (mut sim, rules) = arena(20, true);
        sim.place_map_wall(10, 10, STONE, 0);
        let shooter = spawn(&mut sim, &rules, kind, Some(weapon), (7, 10), OWNER_PLAYER);
        let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
        sim.step(&[Command::Attack {
            id: shooter,
            target: enemy,
        }]);
        let mut saw_impact_at_wall = false;
        let mut impact_count = 0;
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for _ in 0..12 {
            let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            sim.step(&[]);
            copy.step(&[]);
            restored.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
            assert_eq!(sim.state_hash(), restored.state_hash());
            let events = sim.drain_events();
            assert_eq!(events, copy.drain_events());
            assert_eq!(events, restored.drain_events());
            for e in &events {
                if let Event::Impact {
                    target,
                    x,
                    y,
                    flight_from,
                    ..
                } = *e
                {
                    impact_count += 1;
                    assert_eq!(
                        target, 0,
                        "intercepted shell must not target enemy behind wall"
                    );
                    assert_eq!((x, y), centre((10, 10)), "impact must land at wall centre");
                    assert!(flight_from.is_some());
                    saw_impact_at_wall = true;
                }
            }
            if saw_impact_at_wall {
                break;
            }
        }
        assert!(saw_impact_at_wall, "{weapon} shell never hit wall");
        assert_eq!(impact_count, 1);
        assert_eq!(
            sim.wall_at((10, 10)).unwrap().hp,
            900 - damage,
            "{weapon} must hurt wall once for {damage}"
        );
        assert_eq!(
            sim.ground_unit(enemy).unwrap().hp,
            400,
            "enemy behind wall must remain unhurt"
        );
        assert!(sim.projectiles().is_empty(), "shell must end at the wall");
    }

    // Blast from intercepted shell hurts a bystander standing next to the wall,
    // and once the wall breaks, subsequent shots reach the enemy behind.
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, FENCE, 0); // 200 HP total -> 2 shots of 100 break it.
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (7, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: tank,
        target: enemy,
    }]);
    for _ in 0..80 {
        sim.step(&[]);
        if sim.ground_unit(enemy).unwrap().hp < 400 {
            break;
        }
    }
    assert!(sim.wall_at((10, 10)).is_none(), "wall should be destroyed");
    assert!(
        sim.ground_unit(enemy).unwrap().hp < 400,
        "subsequent shells must pass the breach and hurt the enemy"
    );
}

#[test]
fn instant_wall_yes_shot_passes_wall_and_reaches_target() {
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    let tesla = spawn(
        &mut sim,
        &rules,
        TESLA_TANK,
        Some("TeslaBolt"),
        (8, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: tesla,
        target: enemy,
    }]);
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        900,
        "instant Wall=yes passes wall"
    );
    assert_eq!(sim.ground_unit(enemy).unwrap().hp, 280);
}

#[test]
fn wall_built_or_broken_mid_flight_changes_in_flight_shot() {
    // 1. Wall destroyed while tank shell is in flight: shell passes through and hits target.
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (6, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: tank,
        target: enemy,
    }]);
    assert_eq!(sim.projectiles().len(), 1);
    // Remove the shooter so only the already-launched shell can reach the enemy.
    sim.step(&[Command::Destroy { id: tank }]);
    // Destroy the wall before the shell reaches x=10.
    sim.damage_wall_cell((10, 10), WallHit::Absolute, 1);
    assert!(sim.wall_at((10, 10)).is_none());
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(enemy).unwrap().hp,
        300,
        "shell should pass once wall falls mid-flight"
    );

    // 2. Wall built while moving Wall=no flak shell is in flight: shell hits new wall.
    let (mut sim, rules) = arena(20, true);
    let flak = spawn(
        &mut sim,
        &rules,
        FLAK,
        Some("FlakGround"),
        (6, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: flak,
        target: enemy,
    }]);
    assert_eq!(sim.projectiles().len(), 1);
    sim.step(&[Command::Destroy { id: flak }]);
    // Place a wall in the shell's path.
    sim.place_map_wall(10, 10, STONE, 0);
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(enemy).unwrap().hp,
        400,
        "newly built wall must stop in-flight flak shell (projectiles left: {}, wall hp: {:?})",
        sim.projectiles().len(),
        sim.wall_at((10, 10)).map(|w| w.hp)
    );
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        900,
        "Wall=no flak shell must leave wall unhurt"
    );
    assert!(sim.projectiles().is_empty());
}

#[test]
fn elite_weapons_and_ifv_gunner_slots_follow_their_own_projectile_flag() {
    // Elite War Miner switches from InvisibleLow (Wall=no) to Cannon (Wall=yes, moving).
    let (mut sim, rules) = arena(20, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    let miner = spawn(
        &mut sim,
        &rules,
        MINER,
        Some("RifleGun"),
        (7, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(miner).unwrap().shots,
        0,
        "rookie miner blocked by wall"
    );
    // Promote miner to elite (strictly past VeteranRatio * Cost * VeteranCap).
    sim.units
        .iter_mut()
        .find(|u| u.id == miner)
        .unwrap()
        .experience = 201;
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert!(
        sim.ground_unit(miner).unwrap().shots > 0,
        "elite miner switches to Wall=yes Cannon and fires at wall"
    );
    assert!(
        sim.wall_at((10, 10)).unwrap().hp < 900,
        "elite miner shell hits the wall"
    );
    assert_eq!(sim.ground_unit(enemy).unwrap().hp, 400);

    // IFV: empty missile (SubjectToWalls=no) shoots over wall; with rifle passenger
    // (SubjectToWalls=yes, Wall=no) is blocked; with mortar passenger (SubjectToWalls=no) shoots over.
    let (mut sim, rules) = arena(20, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    let ifv = spawn(
        &mut sim,
        &rules,
        IFV,
        Some("IfvMissile"),
        (7, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert!(
        sim.ground_unit(enemy).unwrap().hp < 400,
        "empty IFV missile shoots over wall"
    );
    // Board a rifleman -> switches to Weapon2 (RifleGun, SubjectToWalls=yes, Wall=no).
    sim.step(&[Command::Stop { id: ifv }]);
    let rider = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (6, 10),
        OWNER_PLAYER,
    );
    sim.step(&[Command::Board {
        id: rider,
        carrier: ifv,
    }]);
    while sim.passengers(ifv).is_empty() {
        sim.step(&[]);
    }
    // Let any missile launched before boarding land before measuring rifleman slot.
    for _ in 0..15 {
        if sim.projectiles().is_empty() {
            break;
        }
        sim.step(&[]);
    }
    let hp_after_board = sim.ground_unit(enemy).unwrap().hp;
    let shots_after_board = sim.ground_unit(ifv).unwrap().shots;
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(ifv).unwrap().shots,
        shots_after_board,
        "IFV carrying rifleman must not fire through wall"
    );
    assert_eq!(
        sim.ground_unit(enemy).unwrap().hp,
        hp_after_board,
        "IFV carrying rifleman must not shoot through wall"
    );
}

#[test]
fn dogs_and_terror_drones_cannot_leap_walls_and_never_hang_in_air() {
    for (kind, weapon) in [(DOG, "DogBite"), (DRONE, "DroneLeap")] {
        // 1. Idle hunter ignores target behind wall; explicit order routes around wall.
        let (mut sim, rules) = arena(20, true);
        for y in 9..=11u16 {
            sim.place_map_wall(10, y, STONE, 0);
        }
        let hunter = spawn(&mut sim, &rules, kind, Some(weapon), (9, 10), OWNER_PLAYER);
        let victim = spawn(
            &mut sim,
            &rules,
            if kind == DOG { RIFLE } else { TANK },
            None,
            (11, 10),
            OWNER_ENEMY,
        );
        for _ in 0..15 {
            sim.step(&[]);
        }
        assert_eq!(
            sim.ground_unit(hunter).unwrap().shots,
            0,
            "idle hunter {weapon} must not leap over wall"
        );
        // Explicit order: hunter walks around the short wall and attacks from clear side.
        sim.step(&[Command::Attack {
            id: hunter,
            target: victim,
        }]);
        let mut struck = false;
        for _ in 0..120 {
            sim.step(&[]);
            if sim.ground_unit(victim).is_none() || sim.parasite_in(victim) == Some(hunter) {
                struck = true;
                break;
            }
        }
        assert!(struck, "hunter {weapon} should walk around wall and strike");

        // 2. Wall built mid-leap stops the leap and lands the hunter on the near side
        // without hanging in the air (explicit order is kept and resumes around a
        // finite wall; tested in detail in
        // `aborted_leap_keeps_explicit_order_for_all_eight_directions_and_drops_self_chosen`).
        // Here a sealed wall prevents flanking so the victim stays untouched.
        let (mut sim, rules) = arena(20, true);
        for y in 0..20u16 {
            if y != 10 {
                sim.place_map_wall(10, y, STONE, 0);
            }
        }
        let hunter = spawn(&mut sim, &rules, kind, Some(weapon), (9, 10), OWNER_PLAYER);
        let victim = spawn(
            &mut sim,
            &rules,
            if kind == DOG { RIFLE } else { TANK },
            None,
            (11, 10),
            OWNER_ENEMY,
        );
        // Place victim within leap range across cell (10, 10) while keeping
        // the leap's first tick strictly inside cell 9 before the wall goes up.
        sim.units.iter_mut().find(|u| u.id == hunter).unwrap().x =
            Fix::from_int(9) + Fix::from_raw(72);
        sim.units.iter_mut().find(|u| u.id == victim).unwrap().x =
            Fix::from_int(11) + Fix::from_raw(10);
        sim.step(&[Command::Attack {
            id: hunter,
            target: victim,
        }]);
        assert!(
            sim.leaper(hunter).is_some(),
            "hunter {weapon} should be mid-leap"
        );
        assert_eq!(
            sim.projectiles()[0].x.to_int_floor(),
            9,
            "leap must still be on near side before wall is built"
        );
        // Build a wall on cell (10, 10) while the leap is in flight.
        sim.place_map_wall(10, 10, STONE, 0);
        for _ in 0..10 {
            let bytes = sim.save_bytes().unwrap();
            let mut copy = Sim::from_save_bytes(&bytes).unwrap();
            sim.step(&[]);
            copy.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
        }
        assert!(
            sim.leaper(hunter).is_none(),
            "hunter {weapon} must never hang in the air"
        );
        let landed = sim
            .ground_unit(hunter)
            .expect("hunter must be back on the ground");
        assert!(
            landed.x.to_int_floor() < 10,
            "hunter {weapon} should land on near side of wall, got x={}",
            landed.x.to_int_floor()
        );
        assert_eq!(
            sim.ground_unit(victim).unwrap().hp,
            400,
            "victim behind newly built wall must be unhurt"
        );
        assert!(sim.parasite_in(victim).is_none());

        // 3. Same mid-leap wall check leaping right-to-left so landing on `from`
        // (not the wall cell's spiral default) is proven in both directions.
        let (mut sim, rules) = arena(20, true);
        for y in 0..20u16 {
            if y != 10 {
                sim.place_map_wall(10, y, STONE, 0);
            }
        }
        let hunter = spawn(&mut sim, &rules, kind, Some(weapon), (11, 10), OWNER_PLAYER);
        let victim = spawn(
            &mut sim,
            &rules,
            if kind == DOG { RIFLE } else { TANK },
            None,
            (9, 10),
            OWNER_ENEMY,
        );
        sim.units.iter_mut().find(|u| u.id == hunter).unwrap().x =
            Fix::from_int(11) + Fix::from_raw(184);
        sim.units.iter_mut().find(|u| u.id == victim).unwrap().x =
            Fix::from_int(9) + Fix::from_raw(246);
        sim.step(&[Command::Attack {
            id: hunter,
            target: victim,
        }]);
        assert!(sim.leaper(hunter).is_some());
        assert_eq!(
            sim.projectiles()[0].x.to_int_floor(),
            11,
            "right-to-left leap must still be on near side before wall is built"
        );
        sim.place_map_wall(10, 10, STONE, 0);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert!(sim.leaper(hunter).is_none());
        let landed = sim
            .ground_unit(hunter)
            .expect("hunter must land after right-to-left wall hit");
        assert!(
            landed.x.to_int_floor() > 10,
            "hunter {weapon} must land on near (right) side of wall, got x={}",
            landed.x.to_int_floor()
        );
    }
}

#[test]
fn force_fire_ground_and_wall_behind_wall() {
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    sim.place_map_wall(12, 10, STONE, 0);
    // Tank force-firing at wall W2 (12, 10) behind wall W1 (10, 10) hits W1 first.
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (7, 10),
        OWNER_PLAYER,
    );
    let w2 = centre((12, 10));
    sim.step(&[Command::AttackGround {
        id: tank,
        x: w2.0,
        y: w2.1,
    }]);
    for _ in 0..12 {
        sim.step(&[]);
        if sim.wall_at((10, 10)).unwrap().hp < 900 {
            break;
        }
    }
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        800,
        "first wall took one hit"
    );
    assert_eq!(
        sim.wall_at((12, 10)).unwrap().hp,
        900,
        "second wall untouched"
    );

    // Tank force-firing directly at W1 (no wall in front) hits W1 once (no double hit).
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (7, 10),
        OWNER_PLAYER,
    );
    let w1 = centre((10, 10));
    sim.step(&[Command::AttackGround {
        id: tank,
        x: w1.0,
        y: w1.1,
    }]);
    for _ in 0..12 {
        sim.step(&[]);
        if sim.wall_at((10, 10)).unwrap().hp < 900 {
            break;
        }
    }
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        800,
        "direct wall shot hurts once"
    );

    // Rifle force-firing directly at W1 works (0 damage); bare ground behind W1 moves rifle around.
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let w1 = centre((10, 10));
    sim.step(&[Command::AttackGround {
        id: rifle,
        x: w1.0,
        y: w1.1,
    }]);
    assert_eq!(sim.ground_unit(rifle).unwrap().shots, 1);
    assert_eq!(sim.wall_at((10, 10)).unwrap().hp, 900);
    let behind = centre((12, 10));
    sim.step(&[Command::AttackGround {
        id: rifle,
        x: behind.0,
        y: behind.1,
    }]);
    assert_eq!(
        sim.ground_unit(rifle).unwrap().shots,
        1,
        "rifle must not force-fire through wall at bare ground"
    );
    for _ in 0..40 {
        sim.step(&[]);
        if sim.ground_unit(rifle).unwrap().shots > 1 {
            break;
        }
    }
    assert!(
        sim.ground_unit(rifle).unwrap().shots > 1,
        "rifle moved to clear line and force-fired at bare ground"
    );
}

#[test]
fn air_units_shoot_and_are_shot_at_over_walls() {
    let (mut sim, rules) = arena(20, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    // Plane with SubjectToWalls=yes moving Cannon shoots over wall at ground target.
    let plane = spawn(
        &mut sim,
        &rules,
        PLANE,
        Some("Cannon"),
        (7, 10),
        OWNER_PLAYER,
    );
    let ground_enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: plane,
        target: ground_enemy,
    }]);
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        900,
        "air shooter must fly its shell over the wall"
    );
    assert!(sim.ground_unit(ground_enemy).unwrap().hp < 400);

    // Ground rifle and ground tank shoot over wall at flying target.
    let (mut sim, rules) = arena(20, true);
    for y in 4..=16u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    let rifle = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let tank = spawn(&mut sim, &rules, TANK, Some("Cannon"), (7, 9), OWNER_PLAYER);
    let air_enemy = spawn(&mut sim, &rules, PLANE, None, (12, 10), OWNER_ENEMY);
    sim.step(&[
        Command::Attack {
            id: rifle,
            target: air_enemy,
        },
        Command::Attack {
            id: tank,
            target: air_enemy,
        },
    ]);
    for _ in 0..15 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.wall_at((10, 10)).unwrap().hp,
        900,
        "shots at air targets must not hit walls"
    );
    assert!(sim.ground_unit(rifle).unwrap().shots > 0);
    assert!(sim.ground_unit(air_enemy).unwrap().hp < 300);
}

#[test]
fn old_matches_keep_every_shot_and_hostile_saves_are_rejected() {
    let (mut old, rules) = arena(20, false);
    old.place_map_wall(10, 10, STONE, 0);
    let old_bytes = old.save_bytes().unwrap();
    let old_json = std::str::from_utf8(&old_bytes[12..]).unwrap();
    assert!(!old_json.contains("subject_to_walls"));
    assert!(!old_json.contains("stops_at_walls"));
    let rifle = spawn(
        &mut old,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (8, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut old, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    old.step(&[Command::Attack {
        id: rifle,
        target: enemy,
    }]);
    assert!(
        old.ground_unit(enemy).unwrap().hp < 400,
        "old match keeps shooting through wall"
    );

    // Hostile save checks on new match with mid-flight wall-stopped projectile.
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, STONE, 0);
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (6, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);
    let plane = spawn(&mut sim, &rules, PLANE, None, (12, 12), OWNER_ENEMY);
    sim.step(&[Command::Attack {
        id: tank,
        target: enemy,
    }]);
    assert_eq!(sim.projectiles().len(), 1);
    let valid = sim.save_bytes().unwrap();
    let base: serde_json::Value = serde_json::from_slice(&valid[12..]).unwrap();
    let try_load = |v: serde_json::Value| {
        let mut bytes = valid[..12].to_vec();
        serde_json::to_writer(&mut bytes, &v).unwrap();
        Sim::from_save_bytes(&bytes).is_err()
    };
    // 1. stops_at_walls without subject_to_walls table.
    let mut v = base.clone();
    v["walls"]
        .as_object_mut()
        .unwrap()
        .remove("subject_to_walls");
    assert!(try_load(v), "must reject stops_at_walls without table");
    // 2. stops_at_walls targeting an air unit.
    let mut v = base.clone();
    v["projectiles"][0]["target"] = serde_json::json!(plane);
    assert!(try_load(v), "must reject stops_at_walls targeting air");
    // 3. stops_at_walls with speed 0.
    let mut v = base.clone();
    v["projectiles"][0]["speed"] = serde_json::json!(0);
    assert!(try_load(v), "must reject stops_at_walls with speed 0");
    // 4. stops_at_walls on a non-SubjectToWalls weapon source.
    let mut v = base.clone();
    v["projectiles"][0]["origin"]["weapon"] = serde_json::json!(999_999u64);
    assert!(try_load(v), "must reject stops_at_walls on non-STW weapon");
    // 5. subject_to_walls without wall types.
    let mut v = base.clone();
    v["walls"]["types"] = serde_json::json!({});
    v["walls"]["cells"] = serde_json::json!([]);
    assert!(try_load(v), "must reject wall shots without wall types");
    // 6. ordered_hunters naming a non-hunter or missing unit.
    let mut v = base.clone();
    v["walls"]["ordered_hunters"] = serde_json::json!([tank]);
    assert!(try_load(v), "must reject non-hunter in ordered_hunters");
}

#[test]
fn aborted_leap_keeps_explicit_order_for_all_eight_directions_and_drops_self_chosen() {
    let axis = |dir: i32, off: i32| -> Fix {
        match dir {
            -1 => Fix::from_int(10) - Fix::from_raw(off),
            1 => Fix::from_int(11) + Fix::from_raw(off),
            _ => Fix::from_int(10) + Fix::from_raw(128),
        }
    };
    let dirs = [
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
    ];

    for (kind, weapon) in [(DOG, "DogBite"), (DRONE, "DroneLeap")] {
        let prey_kind = if kind == DOG { RIFLE } else { TANK };

        // 1. Explicit player order across all eight directions: wall built mid-leap
        // drops the hunter on the exact near cell, preserves the order and routes
        // around the wall to strike, matching a save/load on every tick.
        for (idx, &(dx, dy)) in dirs.iter().enumerate() {
            let (mut sim, rules) = arena(20, true);
            let near_cell = ((10 + dx) as u16, (10 + dy) as u16);
            let far_cell = ((10 - dx) as u16, (10 - dy) as u16);
            let hunter = spawn(
                &mut sim,
                &rules,
                kind,
                Some(weapon),
                near_cell,
                OWNER_PLAYER,
            );
            let victim = spawn(&mut sim, &rules, prey_kind, None, far_cell, OWNER_ENEMY);
            let diag = dx != 0 && dy != 0;
            let h_off = if diag { 100 } else { 184 };
            let v_off = 10;
            {
                let h = sim.units.iter_mut().find(|u| u.id == hunter).unwrap();
                h.x = axis(dx, h_off);
                h.y = axis(dy, h_off);
            }
            {
                let v = sim.units.iter_mut().find(|u| u.id == victim).unwrap();
                v.x = axis(-dx, v_off);
                v.y = axis(-dy, v_off);
            }
            sim.step(&[Command::Attack {
                id: hunter,
                target: victim,
            }]);
            assert!(
                sim.leaper(hunter).is_some(),
                "{weapon} dir ({dx},{dy}) should be mid-leap"
            );
            assert_eq!(
                (
                    sim.projectiles()[0].x.to_int_floor(),
                    sim.projectiles()[0].y.to_int_floor(),
                ),
                (10 + dx, 10 + dy),
                "{weapon} dir ({dx},{dy}) must still be on near cell before wall goes up"
            );
            sim.place_map_wall(10, 10, STONE, 0);
            // Save/load check on the abort tick and every tick through routing and strike
            // (full every-tick save/load on cardinal and diagonal representative directions
            // plus abort-tick save/load on all eight).
            let check_every_tick = idx == 0 || idx == 1;
            let abort_bytes = sim.save_bytes().unwrap();
            let mut abort_copy = Sim::from_save_bytes(&abort_bytes).unwrap();
            sim.step(&[]);
            abort_copy.step(&[]);
            assert_eq!(sim.state_hash(), abort_copy.state_hash());
            assert!(
                sim.leaper(hunter).is_none(),
                "{weapon} dir ({dx},{dy}) must land immediately on wall hit"
            );
            let landed = sim
                .ground_unit(hunter)
                .expect("hunter must be back on the ground after wall abort");
            assert_eq!(
                (landed.x.to_int_floor(), landed.y.to_int_floor()),
                (10 + dx, 10 + dy),
                "{weapon} dir ({dx},{dy}) must land on its near cell"
            );
            assert_eq!(
                landed.attack,
                Some(victim),
                "{weapon} dir ({dx},{dy}) must keep explicit attack order after wall abort"
            );

            let mut struck = false;
            for _ in 0..120 {
                if check_every_tick {
                    let bytes = sim.save_bytes().unwrap();
                    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
                    sim.step(&[]);
                    copy.step(&[]);
                    assert_eq!(sim.state_hash(), copy.state_hash());
                } else {
                    sim.step(&[]);
                }
                if sim.parasite_in(victim) == Some(hunter)
                    || sim.ground_unit(victim).is_none_or(|u| u.hp < 400)
                {
                    struck = true;
                    break;
                }
            }
            assert!(
                struck,
                "{weapon} dir ({dx},{dy}) should walk around the wall and strike prey"
            );
        }

        // 2. Self-chosen (idle auto-acquired) leap forgets its prey when a wall aborts it.
        let (mut sim, rules) = arena(20, true);
        let hunter = spawn(&mut sim, &rules, kind, Some(weapon), (9, 10), OWNER_PLAYER);
        let victim = spawn(&mut sim, &rules, prey_kind, None, (11, 10), OWNER_ENEMY);
        sim.units.iter_mut().find(|u| u.id == hunter).unwrap().x =
            Fix::from_int(9) + Fix::from_raw(72);
        sim.units.iter_mut().find(|u| u.id == victim).unwrap().x =
            Fix::from_int(11) + Fix::from_raw(10);
        // No explicit command: idle hunter chooses the victim by itself and leaps.
        sim.step(&[]);
        assert!(
            sim.leaper(hunter).is_some(),
            "idle {weapon} should auto-acquire and leap"
        );
        sim.place_map_wall(10, 10, STONE, 0);
        for _ in 0..40 {
            let bytes = sim.save_bytes().unwrap();
            let mut copy = Sim::from_save_bytes(&bytes).unwrap();
            sim.step(&[]);
            copy.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
        }
        let landed = sim
            .ground_unit(hunter)
            .expect("self-chosen hunter must land safely");
        assert_eq!(
            landed.attack, None,
            "self-chosen {weapon} must forget its prey after wall abort"
        );
        assert!(landed.x.to_int_floor() < 10);
        assert_eq!(
            sim.ground_unit(victim).unwrap().hp,
            400,
            "self-chosen {weapon} must not route around wall to strike"
        );
        assert!(sim.parasite_in(victim).is_none());
    }
}

#[test]
fn firing_stand_cache_is_bounded_for_moving_targets_without_changing_results() {
    let (mut sim, rules) = arena(24, true);
    // Long solid wall dividing west and east halves; no wall or building changes during run.
    for y in 0..24u16 {
        sim.place_map_wall(10, y, STONE, 0);
    }
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 3), OWNER_ENEMY);
    // Slow the enemy so it visits hundreds of distinct lepton positions while walking.
    sim.units.iter_mut().find(|u| u.id == enemy).unwrap().speed = Fix::from_raw(16);

    // Ten shooters staggered by one tick each so the moving target's position is
    // queried on every tick (each shooter rechecks every BLOCKED_REPLAN_TICKS = 10).
    let mut shooters = Vec::new();
    for row in 0..10u16 {
        shooters.push(spawn(
            &mut sim,
            &rules,
            RIFLE,
            Some("RifleGun"),
            (8, 6 + row),
            OWNER_PLAYER,
        ));
    }
    let south = centre((12, 20));
    let north = centre((12, 3));
    let mut going_south = true;
    let mut max_cached = 0usize;
    let mut distinct_positions = std::collections::BTreeSet::new();

    for tick in 0..340usize {
        let mut cmds = Vec::new();
        if tick < shooters.len() {
            cmds.push(Command::Attack {
                id: shooters[tick],
                target: enemy,
            });
        }
        let e = sim.ground_unit(enemy).unwrap();
        distinct_positions.insert((e.x.raw(), e.y.raw()));
        if e.target.is_none() {
            let dest = if going_south { south } else { north };
            going_south = !going_south;
            cmds.push(Command::Move {
                id: enemy,
                x: dest.0,
                y: dest.1,
            });
        }
        sim.step(&cmds);
        let count = sim.terrain().unwrap().cached_stand_count();
        assert!(
            count <= crate::terrain::MAX_CACHED_STANDS,
            "firing-stand cache grew past cap at tick {tick}: {count}"
        );
        max_cached = max_cached.max(count);
    }
    assert!(
        distinct_positions.len() > crate::terrain::MAX_CACHED_STANDS,
        "test must visit more distinct target positions than cache cap, saw {}",
        distinct_positions.len()
    );
    assert_eq!(
        max_cached,
        crate::terrain::MAX_CACHED_STANDS,
        "cache should fill to its cap and evict rather than grow unbounded"
    );

    // Reloading from save starts with an empty cache; stepping both further must
    // yield identical hashes and events proving eviction cannot alter simulation state.
    let saved = sim.save_bytes().unwrap();
    let mut fresh_cache = Sim::from_save_bytes(&saved).unwrap();
    assert_eq!(fresh_cache.terrain().unwrap().cached_stand_count(), 0);
    for _ in 0..60 {
        sim.step(&[]);
        fresh_cache.step(&[]);
        assert_eq!(sim.state_hash(), fresh_cache.state_hash());
        assert_eq!(sim.drain_events(), fresh_cache.drain_events());
    }
}

#[test]
fn same_tick_first_shell_breaks_wall_and_second_flies_through() {
    let (mut sim, rules) = arena(20, true);
    sim.place_map_wall(10, 10, FENCE, 0);
    // Bring wall down to 100 HP so a single Cannon hit breaks it.
    sim.damage_wall_cell((10, 10), WallHit::Wall, 100);
    assert_eq!(sim.wall_at((10, 10)).unwrap().hp, 100);

    let tank1 = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (7, 10),
        OWNER_PLAYER,
    );
    let enemy = spawn(&mut sim, &rules, RIFLE, None, (12, 10), OWNER_ENEMY);

    // Tick 1: tank1 (at x=7.5) fires first; end of tick 1 its shell is at x=8.125.
    sim.step(&[Command::Attack {
        id: tank1,
        target: enemy,
    }]);
    assert_eq!(sim.projectiles().len(), 1);
    // Spawn tank2 after tick 1 so it fires on tick 2 (not via idle acquire on tick 1).
    let tank2 = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (8, 10),
        OWNER_PLAYER,
    );
    // Tick 2: tank2 (at x=8.5) fires second; end of tick 2 p1=8.75, p2=9.125.
    sim.step(&[
        Command::Destroy { id: tank1 },
        Command::Attack {
            id: tank2,
            target: enemy,
        },
    ]);
    assert_eq!(sim.projectiles().len(), 2);
    // Tick 3: remove tank2 so only the two in-flight shells remain; p1=9.375, p2=9.75.
    sim.step(&[Command::Destroy { id: tank2 }]);
    assert!(
        sim.wall_at((10, 10)).is_some(),
        "wall must still stand before tick 4"
    );
    assert_eq!(sim.projectiles().len(), 2);

    // Tick 4: both shells cross x=10 in the same tick. p1 breaks the wall; p2 flies on.
    sim.step(&[]);
    assert!(
        sim.wall_at((10, 10)).is_none(),
        "first shell must break the wall on tick 4"
    );
    assert_eq!(
        sim.projectiles().len(),
        1,
        "second shell must fly through the same-tick breach instead of stopping"
    );

    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(
        sim.ground_unit(enemy).unwrap().hp,
        300,
        "second shell must reach and hurt the enemy behind the broken wall"
    );
    assert!(sim.projectiles().is_empty());
}

#[test]
fn twenty_soldiers_through_one_gap_all_fire_without_oscillating() {
    let (mut sim, rules) = arena(28, true);
    // Solid wall across the map with one single-cell gap at (10, 13).
    for y in 0..28u16 {
        if y != 13 {
            sim.place_map_wall(10, y, STONE, 0);
        }
    }
    // Tough 2x2 enemy house at (16, 12) (centre 17, 13): out of range from the gap
    // itself (7 cells > Range=5) so soldiers walk through the gap and fan out on the east.
    sim.step(&[Command::PlaceBuilding {
        kind: HOUSE,
        x: 16,
        y: 12,
        w: 2,
        h: 2,
        hp: 100_000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let house = sim.buildings()[0].id;

    let mut soldiers = Vec::with_capacity(20);
    for dx in 0..5u16 {
        for dy in 0..4u16 {
            soldiers.push(spawn(
                &mut sim,
                &rules,
                RIFLE,
                Some("RifleGun"),
                (4 + dx, 11 + dy),
                OWNER_PLAYER,
            ));
        }
    }
    let orders: Vec<Command> = soldiers
        .iter()
        .map(|&id| Command::Attack { id, target: house })
        .collect();
    sim.step(&orders);

    let mut prev_x: Vec<i32> = soldiers
        .iter()
        .map(|&id| sim.ground_unit(id).unwrap().x.raw())
        .collect();
    let mut last_dir: Vec<i8> = vec![0; soldiers.len()];
    let mut reversals: Vec<u32> = vec![0; soldiers.len()];

    for _ in 0..500 {
        sim.step(&[]);
        let mut all_fired = true;
        for (idx, &id) in soldiers.iter().enumerate() {
            let u = sim.ground_unit(id).unwrap();
            let x = u.x.raw();
            let dir = (x - prev_x[idx]).signum() as i8;
            if dir != 0 {
                if last_dir[idx] != 0 && dir != last_dir[idx] {
                    reversals[idx] += 1;
                }
                last_dir[idx] = dir;
            }
            prev_x[idx] = x;
            if u.shots == 0 {
                all_fired = false;
            }
        }
        if all_fired {
            break;
        }
    }
    let fired = soldiers
        .iter()
        .filter(|&&id| sim.ground_unit(id).unwrap().shots > 0)
        .count();
    let unfired: Vec<_> = soldiers
        .iter()
        .filter_map(|&id| {
            let u = sim.ground_unit(id).unwrap();
            (u.shots == 0).then_some((
                id,
                (u.x.to_int_floor(), u.y.to_int_floor()),
                u.target.map(|p| (p.0.to_int_floor(), p.1.to_int_floor())),
                u.path.len(),
                u.blocked,
            ))
        })
        .collect();
    assert_eq!(
        fired, 20,
        "all 20 soldiers must pass the single gap and fire, only {fired} fired; unfired={unfired:?}"
    );
    let max_rev = reversals.iter().copied().max().unwrap_or(0);
    assert!(
        max_rev <= 2,
        "soldiers should not run back and forth, max x-reversals was {max_rev}: {reversals:?}"
    );
}

#[test]
fn crusher_tank_standing_on_flattened_fence_fires_and_is_fired_at() {
    let (mut sim, rules) = arena(20, true);
    for y in 8..=12u16 {
        sim.place_map_wall(10, y, FENCE, 0);
    }
    let tank = spawn(
        &mut sim,
        &rules,
        TANK,
        Some("Cannon"),
        (8, 10),
        OWNER_PLAYER,
    );
    let rifle_open = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (13, 10),
        OWNER_ENEMY,
    );
    // Second rifle whose line to (10, 10) crosses the intact fence at (10, 9).
    let rifle_blocked = spawn(
        &mut sim,
        &rules,
        RIFLE,
        Some("RifleGun"),
        (11, 6),
        OWNER_ENEMY,
    );

    // Drive the crusher tank onto (10, 10) to flatten that fence cell and stand there.
    // While the fence still stands, neither enemy rifle can shoot through it.
    let fence_centre = centre((10, 10));
    sim.step(&[Command::Move {
        id: tank,
        x: fence_centre.0,
        y: fence_centre.1,
    }]);
    let mut reached = false;
    let mut saw_blocked_approach = false;
    for _ in 0..30 {
        let bytes = sim.save_bytes().unwrap();
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        sim.step(&[]);
        copy.step(&[]);
        assert_eq!(sim.state_hash(), copy.state_hash());
        if sim.wall_at((10, 10)).is_some() {
            saw_blocked_approach = true;
            assert_eq!(
                sim.ground_unit(rifle_open).unwrap().shots,
                0,
                "rifle must stay blocked while fence at (10, 10) still stands"
            );
            assert_eq!(sim.ground_unit(rifle_blocked).unwrap().shots, 0);
        }
        let t = sim.ground_unit(tank).unwrap();
        if (t.x.to_int_floor(), t.y.to_int_floor()) == (10, 10) {
            reached = true;
            break;
        }
    }
    assert!(saw_blocked_approach);
    assert!(reached, "crusher tank should drive onto the fence cell");
    assert!(
        sim.wall_at((10, 10)).is_none(),
        "fence cell under tank must be flattened"
    );
    assert!(
        sim.wall_at((10, 9)).is_some() && sim.wall_at((10, 11)).is_some(),
        "neighbouring fence cells must still stand"
    );

    // While standing on (10, 10), the tank fires at rifle_open and rifle_open fires back,
    // while rifle_blocked across intact fence (10, 9) stays blocked.
    sim.step(&[Command::Attack {
        id: tank,
        target: rifle_open,
    }]);
    let tank_shots_before = sim.ground_unit(tank).unwrap().shots;
    let tank_hp_before = sim.ground_unit(tank).unwrap().hp;
    for _ in 0..25 {
        sim.step(&[]);
        if sim.ground_unit(tank).unwrap().shots > tank_shots_before
            && sim.ground_unit(rifle_open).unwrap().shots > 0
            && sim.ground_unit(tank).unwrap().hp < tank_hp_before
            && sim.ground_unit(rifle_open).unwrap().hp < 400
        {
            break;
        }
    }
    assert!(
        sim.ground_unit(tank).unwrap().shots > tank_shots_before,
        "tank standing on flattened fence must fire"
    );
    assert!(
        sim.ground_unit(rifle_open).unwrap().hp < 400,
        "tank shot from flattened fence must hit enemy"
    );
    assert!(
        sim.ground_unit(rifle_open).unwrap().shots > 0
            && sim.ground_unit(tank).unwrap().hp < tank_hp_before,
        "enemy rifle must fire at and hit tank standing on flattened fence"
    );
    assert_eq!(
        sim.ground_unit(rifle_blocked).unwrap().shots,
        0,
        "enemy rifle behind intact fence (10, 9) must stay blocked"
    );
}

/// A kind with `CanApproachTarget=no` does not walk round a wall either
/// (#1814).
#[test]
fn a_guard_that_holds_its_ground_lets_go_of_a_target_behind_a_new_wall() {
    let stays = Rules::load(
        &IniFile::parse("[InfantryTypes]\n0=RIFLE\n[RIFLE]\nCanApproachTarget=no\n"),
        &Default::default(),
    );
    for holds in [true, false] {
        let (mut sim, rules) = arena(20, true);
        if holds {
            sim.configure_stationary_guards(&arena_kinds(), &stays);
        }
        let gun = Some("RifleGun");
        let guard = spawn(&mut sim, &rules, RIFLE, gun, (8, 10), OWNER_PLAYER);
        let enemy = spawn(&mut sim, &rules, MINER, None, (12, 10), OWNER_ENEMY);
        sim.step(&[]);
        assert_eq!(sim.ground_unit(guard).unwrap().attack, Some(enemy));
        sim.place_map_wall(10, 10, STONE, 0);
        let hp = sim.ground_unit(enemy).unwrap().hp;
        for _ in 0..60 {
            sim.step(&[]);
            let unit = sim.ground_unit(guard).unwrap();
            if holds {
                assert_eq!((unit.x, unit.y), centre((8, 10)), "tick {}", sim.tick());
                assert_eq!(unit.attack, None, "tick {}", sim.tick());
            }
        }
        // The ordinary guard found a place to fire from.
        let hurt = sim.ground_unit(enemy).unwrap().hp < hp;
        assert_eq!(hurt, !holds);
        if holds {
            sim.step(&[Command::Attack {
                id: guard,
                target: enemy,
            }]);
            for _ in 0..60 {
                sim.step(&[]);
            }
            assert!(sim.ground_unit(enemy).unwrap().hp < hp, "an order moves it");
        }
    }
}
