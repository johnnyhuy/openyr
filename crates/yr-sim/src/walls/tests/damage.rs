//! What hurts a wall, how much it takes and what its neighbours get.
use super::*;

/// The unit fires at the ground of `cell` until it has shot `shots` times and
/// the last round is down. Each tick also runs on a copy from the save.
fn shoot(sim: &mut Sim, id: u32, cell: (u16, u16), shots: u32) {
    let fired = |sim: &Sim| sim.ground_unit(id).unwrap().shots;
    let end = fired(sim) + shots;
    let (x, y) = centre(cell);
    let mut orders = vec![Command::AttackGround { id, x, y }];
    for _ in 0..200 {
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        copy.step(&orders);
        sim.step(&orders);
        assert_eq!(copy.state_hash(), sim.state_hash());
        orders.clear();
        if fired(sim) == end {
            orders.push(Command::Stop { id });
            if sim.projectiles().is_empty() {
                sim.step(&orders);
                return;
            }
        }
    }
    panic!("the unit never fired {shots} times");
}

fn hp(sim: &Sim, cell: (u16, u16)) -> Option<i64> {
    sim.wall_at(cell).map(|w| w.hp)
}

#[test]
fn the_warhead_decides_which_walls_a_shot_hurts() {
    let (mut sim, r) = setup_sim();
    sim.place_map_wall(13, 10, WALL_A, 0);
    sim.place_map_wall(17, 10, FENCE, 0);
    let rifle = spawn_shooter(&mut sim, &r, RIFLE, "RifleGun", (13, 12));
    let flamer = spawn_shooter(&mut sim, &r, FLAMER, "FlameGun", (15, 12));
    let nuker = spawn_shooter(&mut sim, &r, NUKER, "NukeGun", (15, 13));
    // Neither flag.
    shoot(&mut sim, rifle, (13, 10), 2);
    shoot(&mut sim, rifle, (17, 10), 2);
    assert_eq!(hp(&sim, (13, 10)), Some(900));
    assert_eq!(hp(&sim, (17, 10)), Some(200));
    // `Wood=yes` hurts only wood, and by the printed damage of 60.
    shoot(&mut sim, flamer, (13, 10), 1);
    shoot(&mut sim, flamer, (17, 10), 1);
    assert_eq!(hp(&sim, (13, 10)), Some(900));
    assert_eq!(hp(&sim, (17, 10)), Some(140));
    // `WallAbsoluteDestroyer=yes` needs one hit of 10.
    shoot(&mut sim, nuker, (13, 10), 1);
    assert_eq!(hp(&sim, (13, 10)), None);
}

#[test]
fn each_damage_level_takes_the_whole_strength() {
    let (mut sim, r) = setup_sim();
    // Three levels of 300. The gun does 200, whatever it does to concrete.
    sim.place_map_wall(13, 10, WALL_A, 0);
    let prism = spawn_shooter(&mut sim, &r, PRISM, "PrismBeam", (13, 13));
    for (left, stage) in [(700, 0), (500, 1), (300, 2), (100, 2)] {
        shoot(&mut sim, prism, (13, 10), 1);
        let wall = sim.wall_at((13, 10)).unwrap();
        assert_eq!((wall.hp, wall.stage), (left, stage));
        assert_eq!(wall.frame, usize::from(stage) * 16);
    }
    sim.drain_events();
    shoot(&mut sim, prism, (13, 10), 1);
    assert_eq!(hp(&sim, (13, 10)), None);
    assert!(sim.drain_events().contains(&Event::WallDestroyed {
        x: 13,
        y: 10,
        kind: WALL_A,
    }));
    let grid = sim.terrain().unwrap();
    assert_eq!(grid.cell(13, 10).unwrap().overlay, Overlay::None);
    assert!(grid.passable(Loco::Track, 13, 10));
}

#[test]
fn a_wall_that_loses_a_level_hurts_its_neighbours() {
    let (mut sim, r) = setup_sim();
    for x in 12..=15 {
        sim.place_map_wall(x, 10, WALL_A, 0);
    }
    sim.place_map_wall(13, 9, FENCE, 0);
    let prism = spawn_shooter(&mut sim, &r, PRISM, "PrismBeam", (13, 13));
    let row = |sim: &Sim| [12, 13, 14, 15].map(|x| hp(sim, (x, 10)));
    // 200 of 300: nobody else feels it.
    shoot(&mut sim, prism, (13, 10), 1);
    assert_eq!(row(&sim), [900, 700, 900, 900].map(Some));
    // The first level goes, and the fence of 200 breaks with it.
    shoot(&mut sim, prism, (13, 10), 1);
    assert_eq!(row(&sim), [700, 500, 700, 900].map(Some));
    assert_eq!(hp(&sim, (13, 9)), None);
    // The second. The neighbours lose a level too and pass nothing on.
    shoot(&mut sim, prism, (13, 10), 1);
    assert_eq!(row(&sim), [500, 300, 500, 900].map(Some));
    shoot(&mut sim, prism, (13, 10), 2);
    assert_eq!(row(&sim), [Some(300), None, Some(300), Some(900)]);
    assert_eq!(sim.wall_at((14, 10)).unwrap().mask, 2, "west is open now");
}

#[test]
fn a_blast_reaches_the_walls_around_it() {
    let (mut sim, r) = setup_sim();
    for x in [13, 14, 16] {
        sim.place_map_wall(x, 10, WALL_A, 0);
    }
    // 120 within one and a half cells, without loss at the edge.
    let rocket = spawn_shooter(&mut sim, &r, ROCKET, "SplashGun", (13, 14));
    shoot(&mut sim, rocket, (13, 10), 1);
    let row = [13, 14, 16].map(|x| hp(&sim, (x, 10)));
    assert_eq!(row, [780, 780, 900].map(Some), "hit once each");
    // A shot at somebody beside a wall does the same.
    let victim = spawn_shooter(&mut sim, &r, RIFLE, "RifleGun", (16, 11));
    sim.step(&[Command::AssignOwner {
        id: victim,
        owner: OWNER_ENEMY,
    }]);
    sim.step(&[Command::Attack {
        id: rocket,
        target: victim,
    }]);
    for _ in 0..60 {
        sim.step(&[]);
        if hp(&sim, (16, 10)) != Some(900) {
            break;
        }
    }
    assert_eq!(hp(&sim, (16, 10)), Some(780));
}

#[test]
fn a_damaged_wall_can_be_built_over_but_not_yuris() {
    let (mut sim, _) = setup_sim();
    let (ally, yuri) = ((13, 10), (13, 12));
    sim.place_map_wall(ally.0, ally.1, WALL_A, 0);
    sim.place_map_wall(yuri.0, yuri.1, WALL_B, 0);
    let fits = |sim: &Sim, kind, at: (u16, u16)| {
        sim.can_place_kind(OWNER_PLAYER, kind, &wall_spec(), at.0, at.1)
    };
    assert!(!fits(&sim, WALL_A, ally), "it is whole");
    for cell in [ally, yuri] {
        sim.damage_wall_cell(cell, WallHit::Wall, 400);
    }
    assert!(fits(&sim, WALL_A, ally));
    assert!(!fits(&sim, WALL_B, ally), "another type");
    assert!(!fits(&sim, WALL_B, yuri));
    assert!(!fits(&sim, WALL_A, yuri));
    let far = (22, 22);
    sim.place_map_wall(far.0, far.1, WALL_A, 16);
    assert!(!fits(&sim, WALL_A, far), "too far from the base");
    for (loco, free) in [(Loco::Foot, false), (Loco::Fly, true)] {
        let mut sim = sim.clone();
        let spec = crate::UnitSpec {
            loco,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        };
        sim.spawn_owned(TANK, &spec, ally, OWNER_PLAYER);
        assert_eq!(fits(&sim, WALL_A, ally), free, "under a unit");
    }
    let credits = sim.credits();
    build_and_place_wall(&mut sim, WALL_A, ally.0, ally.1);
    assert_eq!(hp(&sim, ally), Some(900));
    assert_eq!(sim.credits(), credits - 100);
}

#[test]
fn a_wall_takes_the_numbers_of_its_overlay() {
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=GATE\n1=STONE\n2=LONE\n\
             [GATE]\nWall=yes\nStrength=300\nArmor=concrete\nGuardRange=5\n\
             [STONE]\nWall=yes\nStrength=100\nArmor=concrete\nGuardRange=5\n\
             [LONE]\nWall=yes\nStrength=70\nArmor=concrete\n",
        ),
        &IniFile::parse(
            "[GATE]\nToOverlay=STONE\nDamageLevels=3\n\
             [STONE]\nToOverlay=STONE\nDamageLevels=2\n\
             [LONE]\nToOverlay=NOWHERE\nDamageLevels=1\n",
        ),
    );
    let mut sim = Sim::new(1);
    sim.set_terrain(TerrainGrid::new(0, 0, 12, 12));
    sim.configure_walls(&["GATE", "STONE", "LONE"].map(String::from), &rules);
    sim.place_map_wall(5, 5, 0, 0);
    sim.place_map_wall(7, 7, 2, 0);
    let gate = sim.wall_at((5, 5)).unwrap();
    assert_eq!((gate.kind, gate.hp, gate.max_hp), (1, 200, 200));
    let lone = sim.wall_at((7, 7)).unwrap();
    assert_eq!((lone.kind, lone.hp, lone.max_hp), (2, 70, 70));
    let bytes = sim.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&bytes).is_ok());
    // A wall never stands as the building it came from.
    let mut v: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    assert_eq!(v["walls"]["cells"][0]["kind"], 1);
    v["walls"]["cells"][0]["kind"] = 0.into();
    let bad = [&bytes[..12], &serde_json::to_vec(&v).unwrap()].concat();
    assert!(Sim::from_save_bytes(&bad).is_err());
}

#[test]
fn explosions_and_bombs_hurt_the_walls_beside_them() {
    let all = ["100%"; 11].join(",");
    let rules = Rules::load(
        &IniFile::parse(&format!(
            "[BuildingTypes]\n0=STONE\n[VehicleTypes]\n0=BARREL\n1=TRUCK\n\
             [InfantryTypes]\n0=IVAN\n[Warheads]\n0=Boom\n1=Stick\n\
             [STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
             [BARREL]\nExplodes=yes\nDeathWeapon=Bang\nDeathWeaponDamageModifier=.5\n\
             [TRUCK]\nStrength=5000\n\
             [IVAN]\nIvan=yes\nExplodes=yes\nPrimary=Bomber\n\
             [Bang]\nDamage=180\nWarhead=Boom\n\
             [Bomber]\nDamage=60\nROF=50\nRange=1.5\nProjectile=Inviso\nWarhead=Stick\n\
             [Inviso]\nInviso=yes\n[Stick]\nIvanBomb=yes\nVerses={all}\n\
             [Boom]\nWall=yes\nCellSpread=1.5\nPercentAtMax=.5\nVerses={all}\n\
             [CombatDamage]\nIvanWarhead=Boom\nIvanDamage=150\nIvanTimedDelay=450\nCanDetonateTimeBomb=yes\n"
        )),
        &IniFile::parse("[STONE]\nToOverlay=STONE\nDamageLevels=3\n"),
    );
    let kinds = ["STONE", "BARREL", "TRUCK", "IVAN"].map(String::from);
    let scene = || {
        let mut sim = Sim::new(3);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        sim.configure_explosions(&kinds, &rules);
        sim.configure_demolitions(&kinds, &rules);
        sim.configure_walls(&kinds, &rules);
        sim.place_map_wall(8, 8, 0, 0);
        sim
    };
    let unit = |sim: &mut Sim, kind, cell, hp| {
        let weapon = (kind == 3).then(|| WeaponSpec::from_rules(&rules, "Bomber").unwrap());
        let spec = crate::UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp,
            armor: 0,
            weapon,
            role: Role::Combat,
        };
        sim.spawn_owned(kind, &spec, cell, OWNER_PLAYER)
    };
    // One cell away, two thirds of a blast are left.
    let after = |mut sim: Sim, orders: &[Command]| {
        sim.step(orders);
        for _ in 0..3 {
            sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            sim.step(&[]);
        }
        900 - hp(&sim, (8, 8)).unwrap()
    };
    for (kind, lost) in [(1, 60), (2, 0), (3, 40)] {
        let mut sim = scene();
        let id = unit(&mut sim, kind, (9, 8), 100);
        assert_eq!(after(sim, &[Command::Destroy { id }]), lost, "kind {kind}");
    }
    let mut sim = scene();
    let truck = unit(&mut sim, 2, (9, 8), 5000);
    let ivan = unit(&mut sim, 3, (10, 8), 100);
    sim.step(&[Command::Attack {
        id: ivan,
        target: truck,
    }]);
    while sim.bomb_on(truck).is_none() {
        assert!(sim.tick() < 100, "no bomb");
        sim.step(&[]);
    }
    sim.step(&[Command::Remove { id: ivan }]);
    assert_eq!(after(sim, &[Command::DetonateBomb { id: truck }]), 100);
}
