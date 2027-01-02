//! One lane of open ground. Unit 1 is the player's and gets the orders.
use super::*;
use crate::{Command, EngineerAction, TerrainGrid, WeaponSpec, OWNER_ENEMY};
use yr_formats::IniFile;

const RULES: &str = "[InfantryTypes]\n0=Grunt\n1=Wrench\n2=Runner\n\
    [VehicleTypes]\n0=Tank\n1=Rocket\n2=Digger\n3=Truck\n4=Post\n\
    [BuildingTypes]\n0=Depot\n\
    [Grunt]\nPrimary=Gun\n\
    [Wrench]\nEngineer=yes\nGuardRange=9\n\
    [Runner]\n\
    [Tank]\nPrimary=Gun\n\
    [Rocket]\nPrimary=Gun\nGuardRange=6\nCanPassiveAquire=no\n\
    [Digger]\nPrimary=Gun\n\
    [Truck]\n\
    [Post]\nPrimary=Gun\nCanApproachTarget=no\n\
    [Depot]\nCapturable=yes\n\
    [Gun]\nDamage=50\nROF=10\nRange=4\nSpeed=100\nProjectile=Shot\nWarhead=Hit\n\
    [Shot]\nInviso=yes\nAG=yes\n\
    [Hit]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [General]\nGuardAreaTargetingDelay=6\nGuardModeStray=2\nMaximumCheerRate=30\n\
    [AudioVisual]\nConditionRed=25%\n";

const KINDS: [&str; 9] = [
    "Grunt", "Wrench", "Runner", "Tank", "Rocket", "Digger", "Truck", "Post", "Depot",
];
const GRUNT: u16 = 0;
const WRENCH: u16 = 1;
const RUNNER: u16 = 2;
const TANK: u16 = 3;
const ROCKET: u16 = 4;
const DIGGER: u16 = 5;
const TRUCK: u16 = 6;
const POST: u16 = 7;
const DEPOT: u16 = 8;
/// 1.1 times twice the range of the gun, in cells.
const AREA: i32 = 8;

fn rules(more: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(more));
    Rules::load(&ini, &Default::default())
}

struct Field {
    s: Sim,
    rules: Rules,
    saved: Option<(u64, Vec<u8>)>,
}

impl Field {
    fn new(kind: u16) -> Self {
        Self::with(kind, "", true)
    }

    fn with(kind: u16, more: &str, orders: bool) -> Self {
        let rules = rules(more);
        let kinds = KINDS.map(str::to_owned);
        let mut s = Sim::new(7);
        s.set_terrain(TerrainGrid::new(0, 0, 50, 20));
        s.configure_engineers(&kinds, &rules);
        s.configure_suicides(&kinds, &rules);
        s.configure_target_rules(&kinds, &rules);
        s.set_field_timing(vec![0, 0, 0, 5, 5, 5, 5, 5, 0]);
        s.enable_measured_steering();
        s.enable_yard_turns([]);
        s.configure_stationary_guards(&kinds, &rules);
        let setup = s.setup_fingerprint_bytes().unwrap();
        if orders {
            s.configure_unit_orders(&kinds, &rules);
        }
        assert_eq!(s.setup_fingerprint_bytes().unwrap(), setup);
        let saved = None;
        let mut field = Self { s, rules, saved };
        field.add(kind, (10, 10), OWNER_PLAYER);
        field
    }

    fn add(&mut self, kind: u16, at: (u16, u16), owner: u8) -> u32 {
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let foot = t.kind == TechnoKind::Infantry;
        let spec = crate::UnitSpec {
            loco: if foot { Loco::Foot } else { Loco::Track },
            speed: Fix::from_raw(400),
            hp: 200,
            armor: 0,
            weapon: (t.primary.clone()).and_then(|w| WeaponSpec::trigger(&self.rules, &w)),
            role: if kind == DIGGER {
                Role::Harvester
            } else {
                Role::Combat
            },
        };
        self.saved = None;
        self.s.spawn_owned(kind, &spec, at, owner)
    }

    fn build(&mut self, at: (u16, u16), owner: u8, hp: i64) -> u32 {
        let id = self.s.next_id_peek();
        self.step(&[Command::PlaceBuilding {
            kind: DEPOT,
            x: at.0,
            y: at.1,
            w: 2,
            h: 2,
            hp: 1_000,
            armor: 0,
            power: 0,
            role: Role::Combat,
            owner,
        }]);
        let b = self.s.buildings.iter_mut().find(|b| b.id == id).unwrap();
        b.hp = hp;
        self.saved = None;
        id
    }

    /// Every tick is also a save. The copy goes on beside the original, and
    /// its bytes are the next save.
    fn step(&mut self, commands: &[Command]) -> Vec<Event> {
        let bytes = match self.saved.take() {
            Some((tick, bytes)) if tick == self.s.tick() => bytes,
            _ => self.s.save_bytes().unwrap(),
        };
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        copy.step(commands);
        self.s.step(commands);
        copy.drain_events();
        let events = self.s.drain_events();
        let bytes = self.s.save_bytes().unwrap();
        assert!(
            copy.save_bytes().unwrap() == bytes,
            "the copy went its own way"
        );
        assert_eq!(copy.state_hash(), self.s.state_hash());
        self.saved = Some((self.s.tick(), bytes));
        events
    }

    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step(&[]);
        }
    }

    /// Until `done`, for no longer than a minute of the match.
    fn until(&mut self, what: &str, done: impl Fn(&Sim) -> bool) {
        for _ in 0..900 {
            if done(&self.s) {
                return;
            }
            self.step(&[]);
        }
        panic!("never: {what}");
    }

    fn unit(&self, id: u32) -> &Unit {
        self.s.ground_unit(id).unwrap()
    }

    fn cell(&self, id: u32) -> (u16, u16) {
        garrison::cell(self.unit(id))
    }

    /// Cells between a unit and a place, rounded down.
    fn gap(&self, id: u32, at: (u16, u16)) -> i32 {
        let u = self.unit(id);
        (distance((u.x, u.y), garrison::centre(at)) / 256) as i32
    }
}

fn guard(id: u32) -> Command {
    Command::Guard { id, post: None }
}

fn place(at: (u16, u16)) -> Option<GuardPost> {
    let (x, y) = garrison::centre(at);
    Some(GuardPost::Place(x, y))
}

fn walk(id: u32, at: (u16, u16)) -> Command {
    let (x, y) = garrison::centre(at);
    Command::Move { id, x, y }
}

/// Twice the range and a tenth more, as far as sixteen cells and a tenth.
#[test]
fn a_guard_looks_further_than_its_weapon_reaches() {
    let f = Field::new(TANK);
    let orders = f.s.orders.as_ref().unwrap();
    assert_eq!(orders.areas[&TANK], 2 * 4 * 256 * 11 / 10);
    assert_eq!(orders.areas[&ROCKET], 2 * 6 * 256 * 11 / 10);
    assert_eq!(orders.areas[&WRENCH], 9 * 256);
    assert!(!orders.areas.contains_key(&TRUCK));
    assert!(!orders.areas.contains_key(&DEPOT));
    assert_eq!((orders.every, orders.cheer_rate), (6, 30));
    assert_eq!(orders.stray, 2 * 256);
    let far = Field::with(TANK, "[Tank]\nGuardRange=30\n", true);
    assert_eq!(
        far.s.orders.as_ref().unwrap().areas[&TANK],
        16 * 256 * 11 / 10
    );
    // The primary weapon counts, and the secondary one only without it.
    let long = "[Long]\nDamage=50\nROF=10\nRange=8\nSpeed=100\nProjectile=Shot\nWarhead=Hit\n";
    let both = Field::with(
        TANK,
        &format!("[Tank]\nSecondary=Long\n[Truck]\nSecondary=Long\n{long}"),
        true,
    );
    let areas = &both.s.orders.as_ref().unwrap().areas;
    assert_eq!(areas[&TANK], 2 * 4 * 256 * 11 / 10);
    assert_eq!(areas[&TRUCK], 16 * 256 * 11 / 10);
}

#[test]
fn a_guard_drives_out_at_an_enemy_and_comes_back() {
    let mut f = Field::new(TANK);
    let foe = f.add(TRUCK, (17, 10), OWNER_ENEMY);
    f.run(40);
    assert_eq!(f.cell(1), (10, 10), "an idle tank waits for its range");
    f.step(&[guard(1)]);
    let home = (f.unit(1).x, f.unit(1).y);
    f.until("fired", |s| s.ground_unit(1).unwrap().shots > 0);
    assert!(f.cell(1).0 > 11, "{:?}", f.cell(1));
    f.until("killed", |s| s.ground_unit(foe).is_none());
    f.until("home", |s| {
        let u = s.ground_unit(1).unwrap();
        (u.x, u.y) == home && u.target.is_none()
    });
    assert_eq!(f.s.guard_post(1), Some(GuardPost::Place(home.0, home.1)));
    // It does the same again for the next one.
    f.add(TRUCK, (10, 17), OWNER_ENEMY);
    f.until("out again", |s| s.ground_unit(1).unwrap().attack.is_some());
}

/// Without the order the tank stays where its last target led it.
#[test]
fn a_unit_off_guard_does_not_return() {
    let mut f = Field::new(TANK);
    f.step(&[guard(1)]);
    f.add(TRUCK, (17, 10), OWNER_ENEMY);
    f.until("gone out", |s| {
        garrison::cell(s.ground_unit(1).unwrap()).0 > 11
    });
    f.step(&[Command::Stop { id: 1 }]);
    assert_eq!(f.s.guard_post(1), None);
    let at = f.cell(1);
    f.run(60);
    assert!(f.cell(1).0 >= at.0);
}

#[test]
fn a_guard_leaves_what_is_outside_its_area() {
    let mut f = Field::new(TANK);
    f.step(&[guard(1)]);
    f.add(TRUCK, (10 + AREA as u16 + 2, 10), OWNER_ENEMY);
    f.add(TRUCK, (14, 10), OWNER_NEUTRAL);
    f.run(60);
    assert_eq!((f.cell(1), f.unit(1).attack), ((10, 10), None));
}

/// A truck drives past and away. The guard breaks off at the edge.
/// It looks on every sixth tick, also for what its gun reaches already.
#[test]
fn a_guard_looks_at_the_pace_of_the_rules() {
    for start in 1..=6 {
        let mut f = Field::new(TANK);
        f.step(&[guard(1)]);
        f.run(start);
        f.add(TRUCK, (12, 10), OWNER_ENEMY);
        while f.unit(1).attack.is_none() {
            f.step(&[]);
        }
        assert!(f.s.tick().is_multiple_of(6), "{}", f.s.tick());
    }
}

#[test]
fn a_guard_gives_up_on_an_enemy_that_gets_away() {
    let mut f = Field::with(TANK, "[Gun]\nDamage=1\n", true);
    f.step(&[guard(1)]);
    let foe = f.add(TRUCK, (16, 10), OWNER_ENEMY);
    f.until("fires", |s| s.ground_unit(1).unwrap().shots > 0);
    let from = f.gap(1, (10, 10));
    f.step(&[walk(foe, (48, 10))]);
    let mut far = 0;
    while f.unit(foe).target.is_some() {
        f.step(&[]);
        far = far.max(f.gap(1, (10, 10)));
    }
    assert!((from + 2..=AREA).contains(&far), "{from} {far}");
    f.until("home", |s| {
        garrison::cell(s.ground_unit(1).unwrap()) == (10, 10)
    });
    f.run(20);
    assert_eq!(f.unit(1).attack, None);
}

#[test]
fn a_guard_goes_to_its_place_before_it_fights() {
    let mut f = Field::new(TANK);
    let passed = f.add(TRUCK, (18, 12), OWNER_ENEMY);
    let post = place((40, 10));
    f.step(&[Command::Guard { id: 1, post }]);
    assert_eq!(f.s.guard_post(1), post);
    f.until("there", |s| {
        garrison::cell(s.ground_unit(1).unwrap()) == (40, 10)
    });
    assert_eq!(f.unit(passed).hp, 200);
    f.add(TRUCK, (46, 10), OWNER_ENEMY);
    f.until("fights", |s| s.ground_unit(1).unwrap().shots > 0);
}

#[test]
fn a_group_takes_places_of_its_own() {
    let mut f = Field::new(GRUNT);
    for y in 11..14 {
        f.add(GRUNT, (10, y), OWNER_PLAYER);
    }
    let orders = [1, 2, 3, 4].map(|id| Command::Guard {
        id,
        post: place((25, 12)),
    });
    f.step(&orders);
    let posts: BTreeSet<_> = (1..5)
        .map(|id| match f.s.guard_post(id) {
            Some(GuardPost::Place(x, y)) => (x.raw(), y.raw()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(posts.len(), 4);
    f.run(200);
    assert!((1..5).all(|id| f.gap(id, (25, 12)) < 3));
}

#[test]
fn an_escort_follows_and_fights_on_the_way() {
    let mut f = Field::new(TANK);
    let truck = f.add(TRUCK, (13, 10), OWNER_PLAYER);
    let post = Some(GuardPost::Object(truck));
    f.step(&[Command::Guard { id: 1, post }]);
    f.run(40);
    assert!(f.gap(1, f.cell(truck)) <= 2);
    let still = (f.unit(1).x, f.unit(1).y);
    f.run(20);
    assert_eq!((f.unit(1).x, f.unit(1).y), still, "it waits beside it");
    f.step(&[walk(truck, (40, 14))]);
    while f.unit(truck).target.is_some() {
        f.step(&[]);
        assert!(f.gap(1, f.cell(truck)) <= 5, "fell behind");
    }
    f.run(40);
    assert!(f.gap(1, (40, 14)) <= 2);
    let foe = f.add(TRUCK, (46, 14), OWNER_ENEMY);
    f.until("fights", |s| s.ground_unit(foe).is_none_or(|u| u.hp < 200));
    f.until("won", |s| s.ground_unit(foe).is_none());
    f.run(60);
    assert!(f.gap(1, (40, 14)) <= 2, "{:?}", f.cell(1));
}

#[test]
fn a_guard_stays_where_it_is_when_it_has_lost_its_charge() {
    for case in ["dies", "leaves", "boards"] {
        let mut f = Field::new(TANK);
        let truck = f.add(TRUCK, (13, 10), OWNER_PLAYER);
        let post = Some(GuardPost::Object(truck));
        f.step(&[Command::Guard { id: 1, post }]);
        f.run(12);
        match case {
            "leaves" => {
                let owner = OWNER_ENEMY;
                f.step(&[Command::AssignOwner { id: truck, owner }]);
            }
            _ => {
                f.step(&[Command::Remove { id: truck }]);
            }
        }
        let u = f.unit(1);
        let here = Some(GuardPost::Place(u.x, u.y));
        assert_eq!(f.s.guard_post(1), here, "{case}");
        if case == "leaves" {
            f.until("turned on it", |s| s.ground_unit(1).unwrap().shots > 0);
        }
    }
}

#[test]
fn a_building_is_guarded_from_the_nearest_side() {
    let mut f = Field::new(TANK);
    let depot = f.build((20, 10), OWNER_PLAYER, 1_000);
    let post = Some(GuardPost::Object(depot));
    f.step(&[Command::Guard { id: 1, post }]);
    f.run(120);
    assert!((18..20).contains(&f.cell(1).0), "{:?}", f.cell(1));
    let foe = f.add(TRUCK, (25, 10), OWNER_ENEMY);
    f.until("won", |s| s.ground_unit(foe).is_none());
    f.run(80);
    assert!(f.gap(1, (20, 10)) <= 3, "{:?}", f.cell(1));
    f.step(&[Command::Destroy { id: depot }]);
    assert!(matches!(f.s.guard_post(1), Some(GuardPost::Place(..))));
}

#[test]
fn every_other_order_ends_the_guard() {
    let (x, y) = garrison::centre((20, 18));
    let enemy = 2;
    for order in [
        walk(1, (20, 18)),
        Command::AttackMove { id: 1, x, y },
        Command::Attack {
            id: 1,
            target: enemy,
        },
        Command::Stop { id: 1 },
        Command::Scatter { id: 1 },
    ] {
        let mut f = Field::new(TANK);
        assert_eq!(f.add(TRUCK, (40, 10), OWNER_ENEMY), enemy);
        f.step(&[guard(1)]);
        assert!(f.s.guard_post(1).is_some());
        f.step(&[order]);
        assert_eq!(f.s.guard_post(1), None, "{order:?}");
        // And guard ends those.
        f.step(&[guard(1)]);
        let u = f.unit(1);
        assert_eq!((u.target, u.attack, u.guard), (None, None, None));
    }
    // Only an order that the unit accepts counts.
    let mut f = Field::new(TANK);
    f.step(&[guard(1)]);
    f.step(&[Command::Engineer {
        id: 1,
        building: 99,
        action: EngineerAction::Repair,
    }]);
    assert!(f.s.guard_post(1).is_some());
}

#[test]
fn guard_passes_over_miners_and_strangers() {
    let mut f = Field::new(DIGGER);
    f.step(&[guard(1)]);
    assert_eq!(f.s.guard_post(1), None);
    let mut f = Field::new(TANK);
    let foe = f.add(TRUCK, (30, 10), OWNER_ENEMY);
    for id in [foe, 77] {
        let post = Some(GuardPost::Object(id));
        f.step(&[Command::Guard { id: 1, post }]);
        assert_eq!(f.s.guard_post(1), None);
    }
    // A unit cannot follow itself, so it guards where it stands.
    let post = Some(GuardPost::Object(1));
    f.step(&[Command::Guard { id: 1, post }]);
    assert!(matches!(f.s.guard_post(1), Some(GuardPost::Place(..))));
    let post = place((90, 90));
    f.step(&[Command::Stop { id: 1 }, Command::Guard { id: 1, post }]);
    assert_eq!(f.s.guard_post(1), None);
}

#[test]
fn a_unit_that_changes_sides_or_goes_away_is_off_guard() {
    let mut f = Field::new(TANK);
    f.step(&[guard(1)]);
    let owner = OWNER_ENEMY;
    f.step(&[Command::AssignOwner { id: 1, owner }]);
    assert_eq!(f.s.guard_post(1), None);
    let mut f = Field::new(TANK);
    f.step(&[guard(1)]);
    f.step(&[Command::Remove { id: 1 }]);
    assert_eq!(f.s.guard_post(1), None);
}

/// `CanPassiveAquire=no` holds a launcher back until it is on guard.
#[test]
fn a_launcher_with_a_guard_range_chooses_targets_on_guard() {
    let mut f = Field::new(ROCKET);
    f.add(TRUCK, (13, 10), OWNER_ENEMY);
    f.run(40);
    assert_eq!(f.unit(1).shots, 0);
    f.step(&[guard(1)]);
    f.until("fires", |s| s.ground_unit(1).unwrap().shots > 0);
    let mut f = Field::with(ROCKET, "[Rocket]\nGuardRange=0\n", true);
    f.add(TRUCK, (13, 10), OWNER_ENEMY);
    f.step(&[guard(1)]);
    f.run(40);
    assert_eq!(f.unit(1).shots, 0);
}

#[test]
fn a_kind_that_cannot_approach_fires_from_its_post() {
    let mut f = Field::new(POST);
    f.step(&[guard(1)]);
    let far = f.add(TRUCK, (16, 10), OWNER_ENEMY);
    f.run(40);
    assert_eq!((f.cell(1), f.unit(far).hp), ((10, 10), 200));
    f.add(TRUCK, (10, 13), OWNER_ENEMY);
    f.until("fires", |s| s.ground_unit(1).unwrap().shots > 0);
    assert_eq!(f.cell(1), (10, 10));
}

/// A lake keeps the two apart, and the guard does not walk along its shore.
#[test]
fn a_guard_leaves_what_it_cannot_get_near() {
    let mut f = Field::new(TANK);
    let grid = f.s.terrain.as_mut().unwrap();
    for y in 0..20 {
        for x in 12..14 {
            grid.cell_mut(x, y).unwrap().ground = crate::terrain::Ground::Cliff;
        }
    }
    f.step(&[guard(1)]);
    f.add(TRUCK, (17, 10), OWNER_ENEMY);
    for _ in 0..40 {
        f.step(&[]);
        assert_eq!((f.cell(1), f.unit(1).attack), ((10, 10), None));
    }
}

#[test]
fn an_engineer_on_guard_repairs_and_captures() {
    // Yellow is not bad enough, and nobody asked for a neutral one.
    for (owner, hp, goes) in [
        (OWNER_PLAYER, 250, true),
        (OWNER_PLAYER, 260, false),
        (OWNER_ENEMY, 1_000, true),
        (OWNER_NEUTRAL, 100, false),
    ] {
        let mut f = Field::new(WRENCH);
        let depot = f.build((16, 10), owner, hp);
        f.run(20);
        assert!(f.s.ground_unit(1).is_some(), "it waits for the order");
        f.step(&[guard(1)]);
        f.run(80);
        assert_eq!(f.s.ground_unit(1).is_none(), goes, "{owner} {hp}");
        if goes {
            let b = f.s.buildings.iter().find(|b| b.id == depot).unwrap();
            assert_eq!((b.owner, b.hp == 1_000), (OWNER_PLAYER, true));
        }
    }
    let mut f = Field::new(WRENCH);
    f.build((22, 10), OWNER_ENEMY, 1_000);
    f.step(&[guard(1)]);
    f.run(60);
    assert_eq!(f.cell(1), (10, 10), "out of its nine cells");
}

#[test]
fn one_engineer_goes_and_comes_back_if_the_job_is_gone() {
    let mut f = Field::new(WRENCH);
    f.add(WRENCH, (10, 12), OWNER_PLAYER);
    let depot = f.build((17, 10), OWNER_ENEMY, 1_000);
    f.step(&[guard(1), guard(2)]);
    f.until("sent", |s| !s.engineers.orders.is_empty());
    assert_eq!(f.s.engineers.orders.len(), 1);
    f.run(8);
    assert_eq!(f.s.engineers.orders.len(), 1);
    let id = *f.s.engineers.orders.keys().next().unwrap();
    let home = f.s.guard_post(id);
    f.step(&[Command::Destroy { id: depot }]);
    f.until("home", |s| {
        let u = s.ground_unit(id).unwrap();
        Some(GuardPost::Place(u.x, u.y)) == home
    });
    assert_eq!(f.s.units.len(), 2);
    // An order of the player's own is not taken back.
    let depot = f.build((17, 10), OWNER_ENEMY, 1_000);
    let action = EngineerAction::Capture;
    f.step(&[Command::Engineer {
        id,
        building: depot,
        action,
    }]);
    assert_eq!(f.s.guard_post(id), None);
}

#[test]
fn scatter_steps_to_a_free_cell_beside_the_unit() {
    let mut f = Field::new(TANK);
    for (x, y) in [(11, 10), (10, 11), (11, 11)] {
        f.add(TANK, (x, y), OWNER_PLAYER);
    }
    let before: Vec<_> = (1..5).map(|id| f.cell(id)).collect();
    f.step(&[1, 2, 3, 4].map(|id| Command::Scatter { id }));
    f.run(40);
    let after: BTreeSet<_> = (1..5).map(|id| f.cell(id)).collect();
    assert_eq!(after.len(), 4);
    for (id, from) in (1..5).zip(before) {
        let to = f.cell(id);
        let gap = from.0.abs_diff(to.0).max(from.1.abs_diff(to.1));
        assert_eq!(gap, 1, "{id} {from:?} {to:?}");
    }
    // One way out of eight is free.
    let mut f = Field::new(TANK);
    for (dx, dy) in AROUND.into_iter().filter(|&way| way != (-1, 1)) {
        f.add(TANK, ((10 + dx) as u16, (10 + dy) as u16), OWNER_PLAYER);
    }
    f.step(&[Command::Scatter { id: 1 }]);
    assert_eq!(f.unit(1).target, Some(garrison::centre((9, 11))));
    // The direction is left to chance.
    let ways: BTreeSet<_> = (0..12)
        .map(|n| {
            let mut f = Field::new(TANK);
            for _ in 0..n {
                f.s.next_random();
            }
            f.step(&[Command::Scatter { id: 1 }]);
            f.run(40);
            f.cell(1)
        })
        .collect();
    assert!(ways.len() > 3, "{ways:?}");
}

#[test]
fn a_scattered_miner_steps_aside_and_goes_back_to_work() {
    use crate::{terrain::Overlay, Harvest};
    let mut f = Field::new(DIGGER);
    f.s.enable_reachable_ore();
    let cell = f.s.terrain.as_mut().unwrap().cell_mut(10, 10).unwrap();
    (cell.overlay, cell.resource) = (Overlay::Ore, 10);
    f.s.units[0].harvest = Harvest::Loading(5);
    f.saved = None;
    f.step(&[Command::Scatter { id: 1 }]);
    assert!(f.unit(1).target.is_some());
    f.until("aside", |s| garrison::cell(&s.units[0]) != (10, 10));
    f.until("at work", |s| s.units[0].bails > 1);
    assert_eq!(f.cell(1), (10, 10));
    // One on its way with a load keeps going.
    f.s.units[0].harvest = Harvest::ToRefinery(3, 3);
    assert!(!f.s.can_scatter(f.unit(1)));
}

/// `[Harvest] Scatter=no` is about threats, so a hit leaves it at work.
#[test]
fn a_hit_does_not_scatter_a_miner_at_work() {
    let mut f = Field::with(DIGGER, "[CombatDamage]\nPlayerScatter=yes\n", true);
    f.s.enable_reachable_ore();
    f.s.units[0].harvest = crate::Harvest::Loading(500);
    f.add(TANK, (13, 10), OWNER_ENEMY);
    f.until("hit", |s| s.ground_unit(1).unwrap().hp < 200);
    assert_eq!(f.unit(1).target, None);
}

#[test]
fn scatter_leaves_units_without_room() {
    let mut f = Field::new(TANK);
    let grid = f.s.terrain.as_mut().unwrap();
    for (dx, dy) in AROUND {
        let cell = grid.cell_mut((10 + dx) as u16, (10 + dy) as u16);
        cell.unwrap().ground = crate::terrain::Ground::Cliff;
    }
    f.step(&[guard(1)]);
    f.step(&[Command::Scatter { id: 1 }]);
    assert_eq!(f.unit(1).target, None);
    assert!(f.s.guard_post(1).is_some());
}

#[test]
fn player_scatter_moves_an_idle_unit_that_is_hit() {
    for (key, steps) in [("no", false), ("yes", true)] {
        let more = format!("[CombatDamage]\nPlayerScatter={key}\n");
        let mut f = Field::with(TRUCK, &more, true);
        f.add(TANK, (13, 10), OWNER_ENEMY);
        f.until("hit", |s| s.ground_unit(1).unwrap().hp < 200);
        assert_eq!(f.unit(1).target.is_some(), steps, "{key}");
        let mut f = Field::with(TRUCK, &more, true);
        f.step(&[Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        }]);
        f.add(TANK, (13, 10), OWNER_PLAYER);
        f.until("hit", |s| s.ground_unit(1).unwrap().hp < 200);
        assert_eq!(f.unit(1).target, None, "the key is for the player");
    }
}

#[test]
fn soldiers_cheer_no_more_often_than_the_rules_allow() {
    let mut f = Field::new(TANK);
    let cheers = |events: Vec<Event>| events.contains(&Event::Cheered);
    let all = [Command::Cheer];
    assert!(!cheers(f.step(&all)), "nobody to cheer");
    f.add(RUNNER, (20, 10), OWNER_ENEMY);
    assert!(!cheers(f.step(&all)));
    f.add(RUNNER, (20, 12), OWNER_PLAYER);
    let first = f.s.tick();
    assert!(cheers(f.step(&all)));
    assert_eq!(f.s.cheered(), Some(first));
    let mut ticks = vec![];
    while f.s.tick() < first + 65 {
        let tick = f.s.tick();
        if cheers(f.step(&all)) {
            ticks.push(tick - first);
        }
    }
    assert_eq!(ticks, [30, 60]);
}

/// A match saved before the table existed keeps its bytes and its hash.
#[test]
fn a_match_without_the_table_refuses_the_orders() {
    let mut old = Field::with(TANK, "", false);
    let mut plain = Field::with(TANK, "", false);
    old.add(RUNNER, (10, 14), OWNER_PLAYER);
    plain.add(RUNNER, (10, 14), OWNER_PLAYER);
    assert!(!old.s.can_guard(old.unit(1)) && !old.s.can_scatter(old.unit(1)));
    let orders = [guard(1), Command::Scatter { id: 1 }, Command::Cheer];
    assert!(old.step(&orders).is_empty());
    plain.step(&[]);
    assert_eq!(old.s.save_bytes().unwrap(), plain.s.save_bytes().unwrap());
    assert_eq!(old.s.state_hash(), plain.s.state_hash());
    let json: serde_json::Value =
        serde_json::from_slice(&old.s.save_bytes().unwrap()[12..]).unwrap();
    assert!(json.get("orders").is_none());
}

type Edit<'a> = (&'a str, &'a dyn Fn(&mut serde_json::Value));

/// Load a match whose tank guards a truck, after an edit of its orders.
fn edited(edit: &dyn Fn(&mut serde_json::Value)) -> Result<Sim, SaveError> {
    let mut f = Field::new(TANK);
    let truck = f.add(TRUCK, (13, 10), OWNER_PLAYER);
    f.add(TRUCK, (15, 10), OWNER_ENEMY);
    f.step(&[Command::Guard {
        id: 1,
        post: Some(GuardPost::Object(truck)),
    }]);
    let bytes = f.s.save_bytes().unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    edit(&mut json["orders"]);
    let mut changed = bytes[..12].to_vec();
    changed.extend(serde_json::to_vec(&json).unwrap());
    Sim::from_save_bytes(&changed)
}

fn object(id: u32) -> serde_json::Value {
    serde_json::json!({ "Object": id })
}

#[test]
fn the_hash_covers_every_part_of_the_orders() {
    let edits: [Edit; 9] = [
        ("area", &|o| o["areas"]["3"] = 300.into()),
        ("roused", &|o| o["roused"] = serde_json::json!([])),
        ("delay", &|o| o["every"] = 7.into()),
        ("stray", &|o| o["stray"] = 600.into()),
        ("rate", &|o| o["cheer_rate"] = 31.into()),
        ("scatter", &|o| o["player_scatter"] = true.into()),
        ("away", &|o| o["guards"]["1"]["away"] = true.into()),
        ("post", &|o| {
            o["guards"]["1"]["post"] = serde_json::json!({ "Place": [2688, 2688] });
        }),
        ("cheer", &|o| o["cheered"] = 0.into()),
    ];
    let plain = edited(&|_| ()).unwrap().state_hash();
    for (what, edit) in edits {
        assert_ne!(edited(edit).unwrap().state_hash(), plain, "{what}");
    }
}

#[test]
fn a_damaged_guard_list_is_refused() {
    let place = |x: i32| serde_json::json!({ "Place": [x * 256, 2688] });
    assert!(edited(&|o| o["guards"]["1"]["post"] = place(49)).is_ok());
    let edits: [Edit; 12] = [
        ("off the map", &|o| o["guards"]["1"]["post"] = place(50)),
        ("roused", &|o| o["roused"] = serde_json::json!([DEPOT])),
        ("nobody", &|o| {
            let entry = o["guards"]["1"].clone();
            o["guards"]["9"] = entry;
        }),
        ("owner", &|o| o["guards"]["1"]["owner"] = 1.into()),
        ("itself", &|o| o["guards"]["1"]["post"] = object(1)),
        ("enemy", &|o| o["guards"]["1"]["post"] = object(3)),
        ("gone", &|o| o["guards"]["1"]["post"] = object(42)),
        ("area", &|o| o["areas"]["3"] = 0.into()),
        ("stray", &|o| o["stray"] = 0.into()),
        ("delay", &|o| o["every"] = 0.into()),
        ("rate", &|o| o["cheer_rate"] = 0.into()),
        ("later", &|o| o["cheered"] = 5_000.into()),
    ];
    for (what, edit) in edits {
        assert!(edited(edit).is_err(), "{what}");
    }
}
