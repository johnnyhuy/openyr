//! Tanks and a harvester drive east along row 16 past enemies beside it.
use crate::{
    combat::types, terrain::Loco, Command, Event, Fix, Role, Sim, TerrainGrid, WeaponSpec,
    OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const RULES: &str = "[VehicleTypes]\n0=Tank\n1=Plain\n2=Fixed\n3=Gatt\n4=Miner\n5=Foe\n6=Rack\n7=Free\n\
    [AircraftTypes]\n0=Package\n\
    [BuildingTypes]\n0=STONE\n\
    [Tank]\nTurret=yes\nROT=5\nOpportunityFire=yes\nPrimary=Gun\n\
    [Plain]\nTurret=yes\nROT=5\nPrimary=Gun\n\
    [Fixed]\nTurret=no\nROT=5\nOpportunityFire=yes\nPrimary=Gun\n\
    [Gatt]\nTurret=yes\nROT=10\nOpportunityFire=yes\nPrimary=Gun\nIsGattling=yes\nWeaponStages=2\n\
    Stage1=10\nStage2=20\nRateUp=2\nRateDown=1\nWeaponCount=4\nWeapon1=Gun\nWeapon2=Gun\n\
    Weapon3=Fast\nWeapon4=Fast\n\
    [Miner]\nTurret=yes\nROT=5\nOpportunityFire=yes\nPrimary=Gun\n\
    [Rack]\nTurret=yes\nROT=5\nOpportunityFire=yes\nPrimary=Launch\nSpawns=Package\nSpawnsNumber=1\n\
    SpawnRegenRate=25\nSpawnReloadRate=4\n\
    [Free]\nTurret=no\nROT=5\nOpportunityFire=yes\nPrimary=Ray\n\
    [Ray]\nDamage=10\nROF=12\nRange=5\nSpeed=100\nOmniFire=yes\nProjectile=Shot\nWarhead=Hit\n\
    [STONE]\nWall=yes\nStrength=300\nArmor=concrete\n\
    [Gun]\nDamage=10\nROF=12\nRange=5\nSpeed=100\nProjectile=Shot\nWarhead=Hit\n\
    [Fast]\nDamage=10\nROF=4\nRange=5\nSpeed=100\nProjectile=Shot\nWarhead=Hit\n\
    [Launch]\nDamage=1\nROF=60\nRange=8\nProjectile=Shot\nSpawner=yes\nWarhead=Hit\n\
    [Package]\nMissileSpawn=yes\nSpeed=32\n\
    [General]\nNormalTargetingDelay=1\nTestType=Package\nTestDamage=70\nTestPauseFrames=2\nTestTiltFrames=3\n\
    [CombatDamage]\nTestWarhead=Hit\n\
    [Shot]\nInviso=yes\nAA=yes\nAG=yes\nSubjectToWalls=yes\n\
    [Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

const KINDS: [&str; 9] = [
    "Tank", "Plain", "Fixed", "Gatt", "Miner", "Foe", "Rack", "STONE", "Free",
];
const TANK: u16 = 0;
const PLAIN: u16 = 1;
const FIXED: u16 = 2;
const GATT: u16 = 3;
const MINER: u16 = 4;
const FOE: u16 = 5;
const RACK: u16 = 6;
const STONE: u16 = 7;
const FREE: u16 = 8;

/// Where a vehicle was and which way its hull pointed, tick by tick.
type Way = Vec<(Fix, Fix, u8)>;
/// When it fired and at whom.
type Fired = Vec<(u64, u32)>;

struct Road {
    s: Sim,
    rules: Rules,
    /// Every tick is also a save.
    saves: bool,
}

impl Road {
    /// Unit 1, the player's, at (6, 16).
    fn new(kind: u16, passes: bool) -> Self {
        Self::with(kind, passes, RULES)
    }

    fn with(kind: u16, passes: bool, rules: &str) -> Self {
        let rules = Rules::load(
            &IniFile::parse(rules),
            &IniFile::parse("[STONE]\nToOverlay=STONE\nDamageLevels=3\n"),
        );
        let kinds = KINDS.map(str::to_owned);
        let mut s = Sim::new(5);
        s.set_terrain(TerrainGrid::new(0, 0, 30, 24));
        s.configure_launchers(&kinds, &rules);
        s.configure_bursts(&kinds, &rules);
        s.configure_target_rules(&kinds, &rules);
        let rates = (types(&kinds, &rules).into_iter())
            .map(|(_, t)| t.rot.and_then(|r| u8::try_from(r).ok()).unwrap_or(0));
        s.set_field_timing(rates.collect());
        s.enable_measured_steering();
        s.enable_yard_turns([]);
        s.configure_turrets(&kinds, &rules);
        s.configure_gattlings(&kinds, &rules);
        s.configure_walls(&kinds, &rules);
        s.configure_wall_shots(&rules);
        s.configure_vehicle_aim(&rules);
        s.configure_attack_move_ranges(&kinds, &rules);
        let setup = s.setup_fingerprint_bytes().unwrap();
        if passes {
            s.configure_passing_fire(&kinds, &rules);
        }
        assert_eq!(s.setup_fingerprint_bytes().unwrap(), setup);
        let mut road = Self {
            s,
            rules,
            saves: false,
        };
        road.add(kind, (6, 16), OWNER_PLAYER);
        road
    }

    fn add(&mut self, kind: u16, at: (u16, u16), owner: u8) -> u32 {
        let primary = (self.rules.techno(KINDS[usize::from(kind)])).and_then(|t| t.primary.clone());
        let spec = crate::UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(200),
            hp: 1_000,
            armor: 0,
            weapon: primary.and_then(|w| WeaponSpec::trigger(&self.rules, &w)),
            role: if kind == MINER {
                Role::Harvester
            } else {
                Role::Combat
            },
        };
        self.s.spawn_owned(kind, &spec, at, owner)
    }

    fn saved(mut self) -> Self {
        self.saves = true;
        self
    }

    /// Whom unit 1 fired at. A restored copy goes on beside the original
    /// where every tick is a save.
    fn step(&mut self, commands: &[Command]) -> Vec<u32> {
        let copy = (self.saves).then(|| {
            let bytes = self.s.save_bytes().unwrap();
            let mut copy = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(copy.state_hash(), self.s.state_hash());
            copy.step(commands);
            copy
        });
        self.s.step(commands);
        if let Some(copy) = copy {
            assert_eq!(copy.save_bytes().unwrap(), self.s.save_bytes().unwrap());
            assert_eq!(copy.state_hash(), self.s.state_hash());
        }
        (self.s.drain_events().into_iter())
            .filter_map(|e| match e {
                Event::Fired {
                    shooter: 1, target, ..
                } => Some(target),
                _ => None,
            })
            .collect()
    }

    fn drive(&self, x: i32) -> Command {
        Command::Move {
            id: 1,
            x: Fix::from_int(x) + Fix::from_raw(128),
            y: Fix::from_int(16) + Fix::from_raw(128),
        }
    }

    /// Where unit 1 is on each tick of a drive to column 26, and its shots.
    fn run(&mut self) -> (Way, Fired) {
        let (mut way, mut shots) = (vec![], vec![]);
        let mut orders = vec![self.drive(26)];
        for _ in 0..400 {
            let fired = self.step(&orders);
            orders.clear();
            shots.extend(fired.into_iter().map(|id| (self.s.tick(), id)));
            let u = &self.s.units()[0];
            way.push((u.x, u.y, u.facing));
            if u.target.is_none() {
                break;
            }
        }
        (way, shots)
    }
}

/// Only the turret cares about the enemy. The hull drives as if nobody were
/// there, cell for cell and tick for tick.
#[test]
fn a_tank_fires_on_its_way_and_keeps_its_course() {
    let empty = Road::new(TANK, true).run();
    assert!(empty.1.is_empty());
    let mut road = Road::new(TANK, true).saved();
    let foe = road.add(FOE, (14, 13), OWNER_ENEMY);
    let friend = road.add(FOE, (10, 15), OWNER_PLAYER);
    let nobody = road.add(FOE, (11, 15), OWNER_NEUTRAL);
    let (way, shots) = road.run();
    assert_eq!(way, empty.0);
    assert!(shots.len() > 3, "{shots:?}");
    assert!(shots.iter().all(|&(_, id)| id == foe), "{shots:?}");
    // The gun reloads at its own pace.
    assert!(shots.windows(2).all(|p| p[1].0 - p[0].0 >= 12), "{shots:?}");
    for id in [friend, nobody] {
        assert_eq!(road.s.ground_unit(id).unwrap().hp, 1_000);
    }
    assert!(road.s.ground_unit(foe).unwrap().hp < 1_000);
}

#[test]
fn only_a_gun_with_the_key_that_leaves_the_hull_alone_fires_on_the_way() {
    for (kind, passes) in [(TANK, false), (PLAIN, true), (FIXED, true), (RACK, true)] {
        let mut road = Road::new(kind, passes);
        road.add(FOE, (14, 15), OWNER_ENEMY);
        let (way, shots) = road.run();
        assert!(shots.is_empty(), "{} {shots:?}", KINDS[usize::from(kind)]);
        assert_eq!(way, Road::new(kind, passes).run().0);
    }
    // A weapon that needs no aim leaves the hull alone as well.
    let mut road = Road::new(FREE, true).saved();
    road.add(FOE, (14, 15), OWNER_ENEMY);
    let (way, shots) = road.run();
    assert!(shots.len() > 3, "{shots:?}");
    assert_eq!(way, Road::new(FREE, true).run().0);
}

/// The turret has to come round first, and goes back to the front later.
#[test]
fn the_turret_turns_before_it_fires_and_returns_to_the_front() {
    let mut road = Road::new(TANK, true);
    road.add(FOE, (9, 12), OWNER_ENEMY);
    let order = road.drive(26);
    road.step(&[order]);
    let mut turned = 0;
    loop {
        let fired = road.step(&[]);
        let u = &road.s.units()[0];
        if !fired.is_empty() {
            break;
        }
        turned += u32::from(u.weapon_facing() != u.facing);
        assert!(road.s.tick() < 60, "never fired");
    }
    assert!(turned > 3, "fired after {turned} ticks of turning");
    while road.s.units()[0].target.is_some() {
        road.step(&[]);
    }
    let u = &road.s.units()[0];
    assert_eq!((u.weapon_facing(), u.passing), (u.facing, None));
}

/// Two enemies pass each other in distance while the tank drives between
/// them. It finishes with the first before it turns to the other.
#[test]
fn a_tank_stays_with_its_target_until_that_one_is_gone() {
    let mut road = Road::new(TANK, true);
    let first = road.add(FOE, (11, 13), OWNER_ENEMY);
    let second = road.add(FOE, (15, 19), OWNER_ENEMY);
    let (_, shots) = road.run();
    let change = shots.iter().position(|&(_, id)| id == second).unwrap();
    assert!(change > 1, "{shots:?}");
    assert!(shots[..change].iter().all(|&(_, id)| id == first));
    assert!(shots[change..].iter().all(|&(_, id)| id == second));
    // It came closer to the second one well before it let go of the first.
    let mut again = Road::new(TANK, true);
    let first = again.add(FOE, (11, 13), OWNER_ENEMY);
    let second = again.add(FOE, (15, 19), OWNER_ENEMY);
    let order = again.drive(26);
    again.step(&[order]);
    let mut closer = false;
    while again.s.tick() < shots[change].0 {
        again.step(&[]);
        let u = &again.s.units()[0];
        let far = |id| {
            let o = again.s.ground_unit(id).unwrap();
            crate::dist2(o.x - u.x, o.y - u.y)
        };
        closer |= u.passing == Some(first) && far(second) < far(first);
    }
    assert!(closer);
}

#[test]
fn a_target_that_dies_changes_sides_or_hides_is_let_go() {
    for case in ["dies", "joins", "hides"] {
        let mut road = Road::new(TANK, true).saved();
        let foe = road.add(FOE, (12, 14), OWNER_ENEMY);
        let order = road.drive(26);
        let mut fired = road.step(&[order]);
        while fired.is_empty() {
            fired = road.step(&[]);
            assert!(road.s.tick() < 80, "{case}");
        }
        assert_eq!(road.s.units()[0].passing, Some(foe));
        let mut orders = vec![];
        match case {
            "dies" => road.s.units[1].hp = 1,
            "joins" => orders.push(Command::AssignOwner {
                id: foe,
                owner: OWNER_PLAYER,
            }),
            _ => {
                for (x, y) in [(10, 14), (10, 15), (11, 14), (11, 15), (12, 15), (13, 15)] {
                    road.s.place_map_wall(x, y, STONE, 0);
                }
            }
        }
        let hp = road.s.ground_unit(foe).unwrap().hp;
        for _ in 0..20 {
            road.step(&orders);
            orders.clear();
        }
        assert_eq!(road.s.units()[0].passing, None, "{case}");
        if case == "dies" {
            assert!(road.s.ground_unit(foe).is_none());
        } else {
            assert_eq!(road.s.ground_unit(foe).unwrap().hp, hp, "{case}");
        }
        assert!(road.s.units()[0].target.is_some(), "{case}");
    }
}

/// A harvester has no order while it loads or waits, and never goes after
/// anybody.
#[test]
fn a_harvester_fires_while_it_drives_and_while_it_stands() {
    let mut road = Road::new(MINER, true).saved();
    let foe = road.add(FOE, (14, 14), OWNER_ENEMY);
    let (_, shots) = road.run();
    assert!(shots.iter().any(|&(_, id)| id == foe));
    for passes in [true, false] {
        let mut road = Road::new(MINER, passes);
        road.add(FOE, (9, 14), OWNER_ENEMY);
        road.add(FOE, (16, 16), OWNER_ENEMY);
        let at = (road.s.units()[0].x, road.s.units()[0].y);
        let shots = (0..60).flat_map(|_| road.step(&[])).count();
        assert_eq!(shots > 3, passes);
        let u = &road.s.units()[0];
        assert_eq!((u.x, u.y, u.attack), (at.0, at.1, None));
    }
}

#[test]
fn a_gattling_spins_up_on_its_way() {
    let stage = |passes| {
        let mut road = Road::new(GATT, passes).saved();
        road.add(FOE, (12, 14), OWNER_ENEMY);
        road.run().1
    };
    let shots = stage(true);
    let gaps: Vec<_> = shots.windows(2).map(|p| p[1].0 - p[0].0).collect();
    assert!(gaps.contains(&12) && gaps.contains(&4), "{gaps:?}");
    assert!(stage(false).is_empty());
}

/// The hull of a vehicle that left a cell off its centre steers back a little
/// on every tick. A shot used to end that, and the tank stopped to line up.
#[test]
fn a_shot_leaves_the_steering_of_the_hull_alone() {
    let drive = |enemy: bool| {
        let mut road = Road::new(TANK, true);
        road.s.units[0].x = Fix::from_int(6) + Fix::from_raw(1);
        road.s.units[0].y += Fix::from_raw(30);
        road.s.units[0].weapon.as_mut().unwrap().rof_ticks = 1;
        if enemy {
            road.add(FOE, (10, 17), OWNER_ENEMY);
        }
        road.saved().run()
    };
    let ((alone, none), (way, shots)) = (drive(false), drive(true));
    assert!(none.is_empty() && shots.len() > 20, "{shots:?}");
    assert_eq!(way, alone);
}

/// Nobody gives orders to a neutral vehicle, and it has no enemies.
#[test]
fn a_tank_that_turns_neutral_holds_its_fire() {
    let mut road = Road::new(TANK, true).saved();
    let foe = road.add(FOE, (9, 15), OWNER_ENEMY);
    let order = road.drive(26);
    let mut fired = road.step(&[order]);
    while fired.is_empty() {
        fired = road.step(&[]);
        assert!(road.s.tick() < 80);
    }
    assert_eq!(road.s.units()[0].passing, Some(foe));
    let given = Command::AssignOwner {
        id: 1,
        owner: OWNER_NEUTRAL,
    };
    assert!(road.step(&[given]).is_empty());
    assert!((0..40).all(|_| road.step(&[]).is_empty()));
    assert_eq!(road.s.units()[0].passing, None);
}

/// Each vehicle looks around every `NormalTargetingDelay` ticks, 27 if the
/// rules do not say, and not all of them on the same one.
#[test]
fn a_tank_looks_for_a_target_now_and_then() {
    for (text, every) in [("=9", 9), ("=0", 1), ("=-5", 1), ("Else=9", 27)] {
        let rules = RULES.replace("TargetingDelay=1", &format!("TargetingDelay{text}"));
        let mut road = Road::with(TANK, true, &rules).saved();
        for x in [7, 8, 9] {
            road.add(TANK, (x, 16), OWNER_PLAYER);
        }
        road.add(FOE, (12, 15), OWNER_ENEMY);
        let Command::Move { x, y, .. } = road.drive(28) else {
            unreachable!()
        };
        let mut orders: Vec<_> = (1..=4).map(|id| Command::Move { id, x, y }).collect();
        let mut found = std::collections::BTreeMap::new();
        for _ in 0..90 {
            let before: Vec<_> = (road.s.units().iter().take(4)).map(|u| u.passing).collect();
            road.step(&orders);
            orders.clear();
            let tick = road.s.tick() - 1;
            for (u, before) in road.s.units().iter().take(4).zip(before) {
                if before.is_none() && u.passing.is_some() {
                    found.entry(u.id).or_insert(tick);
                }
            }
        }
        assert_eq!(found.len(), 4, "{every} {found:?}");
        for (id, tick) in found {
            assert_eq!((tick + u64::from(id)) % every, 0, "{every}");
        }
    }
}

/// An order names its own target, and an attack-move stops to fight.
#[test]
fn orders_come_before_what_stands_beside_the_road() {
    let mut road = Road::new(TANK, true);
    let near = road.add(FOE, (9, 15), OWNER_ENEMY);
    road.add(FOE, (20, 16), OWNER_ENEMY);
    assert_eq!(road.run().1[0].1, near, "without an order");

    let mut road = Road::new(TANK, true);
    let near = road.add(FOE, (9, 15), OWNER_ENEMY);
    let far = road.add(FOE, (20, 16), OWNER_ENEMY);
    let mut orders = vec![Command::Attack { id: 1, target: far }];
    let mut seen = vec![];
    for _ in 0..200 {
        seen.extend(road.step(&orders));
        orders.clear();
        assert_eq!(road.s.units()[0].passing, None);
    }
    assert!(!seen.is_empty() && seen.iter().all(|&id| id == far));
    assert_eq!(road.s.ground_unit(near).unwrap().hp, 1_000);

    let mut same = vec![];
    for passes in [true, false] {
        let mut road = Road::new(TANK, passes);
        road.add(FOE, (14, 14), OWNER_ENEMY);
        let Command::Move { id, x, y } = road.drive(26) else {
            unreachable!()
        };
        let mut orders = vec![Command::AttackMove { id, x, y }];
        let mut log = vec![];
        for _ in 0..200 {
            log.push(road.step(&orders));
            orders.clear();
            let u = &road.s.units()[0];
            log.push(vec![u.x.raw() as u32, u.facing.into()]);
        }
        same.push(log);
    }
    assert_eq!(same[0], same[1]);
}

#[test]
fn a_damaged_save_is_refused() {
    let mut road = Road::new(TANK, true);
    road.add(FOE, (9, 15), OWNER_ENEMY);
    let order = road.drive(26);
    road.step(&[order]);
    road.step(&[]);
    assert_eq!(road.s.units()[0].passing, Some(2));
    let text = String::from_utf8(road.s.save_bytes().unwrap()).unwrap();
    // Both fields count in the hash, so two matches that differ in them
    // cannot pass for one another.
    let mut other = road.s.clone();
    let hash = other.state_hash();
    other.units[0].passing = None;
    let without = other.state_hash();
    other.passing_fire.as_mut().unwrap().every = 2;
    let slower = other.state_hash();
    other.passing_fire = None;
    assert!(hash != without && without != slower && slower != other.state_hash());
    for (from, to) in [
        ("\"passing\":2", "\"passing\":1"),
        ("\"passing\":2", "\"passing\":0"),
        ("\"passing\":2", "\"passing\":99"),
        (
            "\"kinds\":[0,3,4,8],\"every\":1",
            "\"kinds\":[3,4,8],\"every\":1",
        ),
        (
            "\"kinds\":[0,3,4,8],\"every\":1",
            "\"kinds\":[0,3,4,8],\"every\":0",
        ),
        (
            "\"kinds\":[0,3,4,8],\"every\":1",
            "\"kinds\":[0,3,4,8],\"every\":10001",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        assert!(Sim::from_save_bytes(text.replace(from, to).as_bytes()).is_err());
    }
}
