//! Shots that reach a wall some other way than a plain shell, each counted once.
use super::*;

const STONE: u16 = 0;
const BUNKER: u16 = 1;
const TANK: u16 = 2;
const TERROR: u16 = 3;
const GI: u16 = 4;

fn scene() -> (Sim, Rules) {
    let all = ["100%"; 11].join(",");
    let rules = Rules::load(
        &IniFile::parse(&format!(
            "[General]\nVeteranRatio=2\nVeteranCap=2\n\
             [BuildingTypes]\n0=STONE\n1=BUNKER\n[VehicleTypes]\n0=TANK\n\
             [InfantryTypes]\n0=TERROR\n1=GI\n[Warheads]\n0=AP\n1=Boom\n\
             [STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [BUNKER]\nCanBeOccupied=yes\nCanOccupyFire=yes\nStrength=1000\n\
             [TANK]\nCost=100\nPrimary=Cannon\nElitePrimary=EliteCannon\nStrength=300\n\
             [TERROR]\nPrimary=Bomb\n[GI]\nPrimary=Mortar\nOccupier=yes\n\
             [Cannon]\nDamage=100\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
             [EliteCannon]\nDamage=150\nROF=5\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
             [Mortar]\nDamage=120\nROF=10\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=Boom\n\
             [Bomb]\nDamage=200\nROF=10\nRange=1.5\nProjectile=Inviso\nWarhead=Boom\nSuicide=yes\n\
             [Shell]\nInviso=no\n[Inviso]\nInviso=yes\n\
             [AP]\nWall=yes\nVerses={all}\n\
             [Boom]\nWall=yes\nCellSpread=1.5\nPercentAtMax=1\nVerses={all}\n"
        )),
        &IniFile::parse("[STONE]\nToOverlay=STONE\nDamageLevels=3\n"),
    );
    let kinds = ["STONE", "BUNKER", "TANK", "TERROR", "GI"].map(String::from);
    let mut sim = Sim::new(3);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    sim.configure_garrisons(vec![
        crate::GarrisonType::Ineligible,
        crate::GarrisonType::Building(2),
        crate::GarrisonType::Ineligible,
        crate::GarrisonType::Ineligible,
        crate::GarrisonType::Infantry,
    ]);
    sim.configure_garrison_fire(&kinds, &rules);
    sim.configure_veterancy(&kinds, &rules);
    sim.configure_elite_weapons(&kinds, &rules);
    sim.configure_suicides(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_walls(&kinds, &rules);
    sim.enable_ground_fire();
    for x in [8, 9, 11] {
        sim.place_map_wall(x, 8, STONE, 0);
    }
    (sim, rules)
}

fn unit(sim: &mut Sim, rules: &Rules, kind: u16, cell: (u16, u16), owner: u8) -> u32 {
    let weapon = match kind {
        TANK => Some("Cannon"),
        TERROR => Some("Bomb"),
        _ => None,
    };
    let spec = crate::UnitSpec {
        loco: if kind == TANK {
            Loco::Track
        } else {
            Loco::Foot
        },
        speed: Fix::from_raw(64),
        hp: 300,
        armor: 0,
        weapon: weapon.map(|w| WeaponSpec::from_rules(rules, w).unwrap()),
        role: Role::Combat,
    };
    sim.spawn_owned(kind, &spec, cell, owner)
}

/// What the walls at 8, 9 and 11 lose until `done` holds.
fn losses(mut sim: Sim, orders: &[Command], done: impl Fn(&Sim) -> bool) -> [i64; 3] {
    sim.step(orders);
    while !done(&sim) || !sim.projectiles().is_empty() {
        assert!(sim.tick() < 300, "it never happened");
        sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        sim.step(&[]);
    }
    [8, 9, 11].map(|x| 900 - sim.wall_at((x, 8)).map_or(0, |w| w.hp))
}

fn aim(id: u32, cell: (u16, u16)) -> [Command; 1] {
    let (x, y) = centre(cell);
    [Command::AttackGround { id, x, y }]
}

#[test]
fn a_suicide_bomber_sent_onto_a_wall_hurts_it_once() {
    let (mut sim, rules) = scene();
    let id = unit(&mut sim, &rules, TERROR, (8, 11), OWNER_PLAYER);
    let gone = move |sim: &Sim| sim.ground_unit(id).is_none();
    assert_eq!(losses(sim, &aim(id, (8, 8)), gone), [200, 200, 0]);
}

#[test]
fn an_elite_tank_hurts_a_wall_with_its_elite_gun() {
    for (experience, lost) in [(0, 100), (401, 150)] {
        let (mut sim, rules) = scene();
        let id = unit(&mut sim, &rules, TANK, (8, 12), OWNER_PLAYER);
        sim.units.last_mut().unwrap().experience = experience;
        let shot = move |sim: &Sim| sim.ground_unit(id).unwrap().shots > 0;
        assert_eq!(losses(sim, &aim(id, (8, 8)), shot), [lost, 0, 0]);
    }
}

#[test]
fn a_garrison_hurts_the_wall_beside_its_target_once() {
    let (mut sim, rules) = scene();
    sim.step(&[Command::PlaceBuilding {
        kind: BUNKER,
        x: 5,
        y: 11,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    let host = sim.buildings()[0].id;
    let id = unit(&mut sim, &rules, GI, (4, 12), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding { id, building: host }]);
    while sim.occupants(host).is_empty() {
        assert!(sim.tick() < 100, "it never went in");
        sim.step(&[]);
    }
    let enemy = unit(&mut sim, &rules, GI, (8, 9), OWNER_ENEMY);
    let attack = [Command::Attack {
        id: host,
        target: enemy,
    }];
    let hit = move |sim: &Sim| sim.ground_unit(enemy).unwrap().hp == 180;
    // The next cell of the row is 1.41 cells away.
    assert_eq!(losses(sim, &attack, hit), [120, 120, 0]);
}

#[test]
fn a_shell_whose_target_is_gone_leaves_the_walls_alone() {
    let (mut sim, rules) = scene();
    let id = unit(&mut sim, &rules, TANK, (10, 12), OWNER_PLAYER);
    let target = unit(&mut sim, &rules, GI, (10, 8), OWNER_ENEMY);
    sim.step(&[Command::Attack { id, target }]);
    while sim.projectiles().is_empty() {
        assert!(sim.tick() < 100, "it never fired");
        sim.step(&[]);
    }
    let orders = [Command::Destroy { id: target }, Command::Stop { id }];
    assert_eq!(losses(sim, &orders, |_| true), [0, 0, 0]);
}
