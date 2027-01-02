use crate::{
    terrain::{Ground, Loco},
    Command, Event, Fix, Role, Sim, TerrainGrid, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

mod targets;

const RULES: &str = "
[VehicleTypes]
0=CRUISER
1=GUNBOAT
2=BARGE
3=QUIET
4=SALVO
5=BOMBARD
6=MARK
7=TRUCK
8=ROVER
9=PROWLER
[AircraftTypes]
0=JET
1=ARROW
[BuildingTypes]
0=HUT
[CRUISER]
Primary=Battery
Naval=yes
OpportunityFire=yes
SpeedType=Float
[GUNBOAT]
Primary=Cannon
Naval=yes
OpportunityFire=yes
SpeedType=Float
[BARGE]
Primary=Battery
Naval=yes
SpeedType=Float
[QUIET]
Primary=Battery
Naval=yes
OpportunityFire=yes
CanPassiveAquire=no
SpeedType=Float
[SALVO]
Primary=Twin
Naval=yes
OpportunityFire=yes
SpeedType=Float
[BOMBARD]
Primary=Lobber
Naval=yes
CanPassiveAquire=no
Spawns=ARROW
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
SpeedType=Float
[MARK]
Naval=yes
SpeedType=Float
[TRUCK]
Primary=Lobber
CanPassiveAquire=no
Spawns=ARROW
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
[ROVER]
Primary=Lobber
Naval=yes
OpportunityFire=yes
Spawns=ARROW
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
SpeedType=Float
[PROWLER]
Primary=Cannon
Secondary=Lobber
Naval=yes
CanPassiveAquire=no
Spawns=ARROW
SpawnsNumber=2
SpawnRegenRate=80
SpawnReloadRate=0
SpeedType=Float
[JET]
[HUT]
[ARROW]
MissileSpawn=yes
Speed=18
[Battery]
Damage=10
ROF=15
Range=8
Projectile=Homing
Speed=100
Warhead=WH
OmniFire=yes
[Twin]
Damage=10
ROF=30
Range=8
Burst=2
Projectile=Homing
Speed=100
Warhead=WH
OmniFire=yes
[Cannon]
Damage=10
ROF=15
Range=8
Projectile=Homing
Speed=100
Warhead=WH
[Lobber]
Damage=50
ROF=50
Burst=2
Range=25
MinimumRange=8
Spawner=yes
Projectile=Command
Speed=15
Warhead=Special
OmniFire=yes
[Homing]
AA=yes
AG=no
ROT=20
[Command]
Inviso=yes
[WH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[Special]
[General]
ArrowType=ARROW
ArrowDamage=100
ArrowPauseFrames=2
ArrowTiltFrames=3
[CombatDamage]
ArrowWarhead=Boom
[Boom]
CellSpread=1.5
PercentAtMax=.25
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
";

const KINDS: [&str; 13] = [
    "CRUISER", "GUNBOAT", "BARGE", "QUIET", "SALVO", "BOMBARD", "MARK", "JET", "HUT", "ARROW",
    "TRUCK", "ROVER", "PROWLER",
];
const CRUISER: u16 = 0;
const GUNBOAT: u16 = 1;
const BARGE: u16 = 2;
const QUIET: u16 = 3;
const SALVO: u16 = 4;
const BOMBARD: u16 = 5;
const MARK: u16 = 6;
const JET: u16 = 7;
const HUT: u16 = 8;
const TRUCK: u16 = 10;
const ROVER: u16 = 11;
const PROWLER: u16 = 12;

fn rules() -> Rules {
    Rules::load(&IniFile::parse(RULES), &IniFile::default())
}

fn cell((x, y): (i32, i32)) -> (Fix, Fix) {
    let centre = |v| Fix::from_int(v) + Fix::from_raw(128);
    (centre(x), centre(y))
}

fn new_sim(fleet: bool) -> Sim {
    let rules = rules();
    let kinds = KINDS.map(String::from);
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 14);
    for y in 0..14 {
        for x in 0..40 {
            grid.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![10; KINDS.len()]);
    sim.enable_yard_turns([]);
    sim.enable_ground_fire();
    sim.configure_launchers(&kinds, &rules);
    sim.configure_minimum_ranges(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_vehicle_aim(&rules);
    sim.configure_suicides(&kinds, &rules);
    if fleet {
        sim.configure_fleet(&kinds, &rules);
    }
    sim
}

/// Spawn one unit of `kind` for `owner` and return its ID.
fn spawn(sim: &mut Sim, kind: u16, at: (i32, i32), owner: u8) -> u32 {
    let rules = rules();
    let (x, y) = cell(at);
    let id = sim.next_id_peek();
    let ground = sim.terrain().unwrap().cell(at.0 as u16, at.1 as u16);
    let loco = match ground.unwrap().ground {
        _ if kind == JET => Loco::Fly,
        Ground::Water => Loco::Ship,
        _ => Loco::Track,
    };
    let primary = rules
        .techno(KINDS[usize::from(kind)])
        .and_then(|t| t.primary.clone());
    sim.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco,
            speed: Fix::from_raw(40),
            hp: 1000,
            armor: 0,
            weapon: primary.and_then(|w| WeaponSpec::trigger(&rules, &w)),
        },
        Command::AssignOwner { id, owner },
    ]);
    id
}

fn order_move(sim: &mut Sim, id: u32, to: (i32, i32)) {
    let (x, y) = cell(to);
    sim.step(&[Command::Move { id, x, y }]);
}

fn unit(sim: &Sim, id: u32) -> &crate::Unit {
    sim.units().iter().find(|u| u.id == id).unwrap()
}

fn shots(events: &[Event], id: u32) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == id))
        .count()
}

/// Save and load, and check that nothing changes.
fn reload(sim: &Sim) -> Sim {
    let bytes = sim.save_bytes().expect("save");
    let loaded = Sim::from_save_bytes(&bytes).expect("load");
    assert_eq!(loaded.state_hash(), sim.state_hash());
    assert_eq!(loaded.save_bytes().expect("save again"), bytes);
    loaded
}

/// Where a ship was and how it headed on one tick of its way.
type Course = Vec<(Fix, Fix, u8)>;

/// Sail a ship past an enemy aircraft and count the shots it fires on the way,
/// and record the way it took.
fn sail_past(kind: u16, jet: (i32, i32), to: (i32, i32), fleet: bool) -> (usize, Course) {
    let mut sim = new_sim(fleet);
    let ship = spawn(&mut sim, kind, (4, 5), OWNER_PLAYER);
    spawn(&mut sim, JET, jet, OWNER_ENEMY);
    sim.drain_events();
    order_move(&mut sim, ship, to);
    let mut sailing = 0;
    let mut course = Course::new();
    for _ in 0..600 {
        let fired = shots(&sim.drain_events(), ship);
        let u = unit(&sim, ship);
        if u.target.is_some() {
            sailing += fired;
            assert_eq!(u.attack, None, "the order is still to move");
            course.push((u.x, u.y, u.facing));
        }
        sim.step(&[]);
    }
    assert_eq!((unit(&sim, ship).x, unit(&sim, ship).y), cell(to));
    (sailing, course)
}

#[test]
fn a_ship_with_opportunity_fire_and_a_free_gun_shoots_while_it_sails() {
    // Straight ahead and on a slant.
    for to in [(18, 5), (18, 10)] {
        let (sailing, course) = sail_past(CRUISER, (9, 2), to, true);
        assert!(sailing > 1, "{to:?} {sailing}");
        // An older match holds its fire until the ship stands, and sails the
        // same way at the same pace.
        assert_eq!(sail_past(CRUISER, (9, 2), to, false), (0, course), "{to:?}");
    }
}

#[test]
fn only_opportunity_fire_with_a_weapon_that_needs_no_aim_fires_on_the_way() {
    // One aircraft off the side, and one the bow points at.
    for jet in [(9, 2), (16, 5)] {
        for kind in [GUNBOAT, BARGE, QUIET] {
            let name = KINDS[usize::from(kind)];
            assert_eq!(sail_past(kind, jet, (18, 5), true).0, 0, "{name} {jet:?}");
        }
    }
}

#[test]
fn a_launcher_with_opportunity_fire_sails_past_without_lobbing() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, ROVER, (4, 5), OWNER_PLAYER);
    spawn(&mut sim, MARK, (30, 12), OWNER_ENEMY);
    sim.step(&[Command::Stop { id: ship }]);
    order_move(&mut sim, ship, (12, 5));
    sim.drain_events();
    // A ship that did both would be refused by the save.
    let mut sim = reload(&sim);
    while unit(&sim, ship).target.is_some() {
        assert_eq!(shots(&sim.drain_events(), ship), 0);
        sim.step(&[]);
    }
    // At rest it takes the same target.
    for _ in 0..5 {
        sim.step(&[]);
    }
    assert!(shots(&sim.drain_events(), ship) > 0);
}

#[test]
fn an_attack_move_still_stops_the_ship_to_engage() {
    let run = |fleet| {
        let mut sim = new_sim(fleet);
        let ship = spawn(&mut sim, CRUISER, (4, 5), OWNER_PLAYER);
        spawn(&mut sim, JET, (14, 5), OWNER_ENEMY);
        let (x, y) = cell((20, 5));
        sim.step(&[Command::AttackMove { id: ship, x, y }]);
        for _ in 0..200 {
            sim.step(&[]);
        }
        let u = unit(&sim, ship);
        (u.x, u.y, u.attack, u.shots)
    };
    let new = run(true);
    assert_eq!(new, run(false));
    assert!(new.2.is_some() && new.0 < cell((14, 5)).0);
}

#[test]
fn a_burst_fired_under_way_saves_and_loads_on_every_tick() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, SALVO, (4, 5), OWNER_PLAYER);
    spawn(&mut sim, JET, (9, 2), OWNER_ENEMY);
    sim.drain_events();
    order_move(&mut sim, ship, (18, 5));
    let mut fired = shots(&sim.drain_events(), ship);
    let mut copy = reload(&sim);
    let mut between = usize::from(unit(&sim, ship).burst.is_some());
    for _ in 0..200 {
        sim.step(&[]);
        copy.step(&[]);
        let events = sim.drain_events();
        assert_eq!(copy.drain_events(), events);
        assert_eq!(copy.state_hash(), sim.state_hash());
        fired += shots(&events, ship);
        between += usize::from(unit(&sim, ship).burst.is_some());
        copy = reload(&sim);
    }
    // Both rounds of a volley leave, and some saves fell between the two.
    assert!(
        fired >= 4 && fired.is_multiple_of(2) && between > 0,
        "{fired} {between}"
    );
}

#[test]
fn a_new_order_drops_the_round_that_was_to_follow_under_way() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, SALVO, (4, 5), OWNER_PLAYER);
    order_move(&mut sim, ship, (18, 5));
    spawn(&mut sim, JET, (7, 3), OWNER_ENEMY);
    assert!(unit(&sim, ship).burst.is_some());
    let (x, y) = cell((18, 5));
    for order in [Command::Stop { id: ship }, Command::Move { id: ship, x, y }] {
        let mut other = sim.clone();
        other.step(&[order]);
        reload(&other);
    }
}

#[test]
fn a_save_cannot_give_another_ship_a_round_without_an_order() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, SALVO, (4, 5), OWNER_PLAYER);
    order_move(&mut sim, ship, (18, 5));
    spawn(&mut sim, JET, (7, 3), OWNER_ENEMY);
    assert!(unit(&sim, ship).burst.is_some());
    reload(&sim);
    let mut forged = sim.clone();
    forged.fleet = Default::default();
    assert!(forged.save_bytes().is_err());
    // Nor to one that lies still.
    let index = sim.units().iter().position(|u| u.id == ship).unwrap();
    sim.units[index].target = None;
    assert!(sim.save_bytes().is_err());
}

#[test]
fn a_round_under_way_is_not_fired_at_somebody_who_changed_sides() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, SALVO, (4, 5), OWNER_PLAYER);
    order_move(&mut sim, ship, (18, 5));
    let jet = spawn(&mut sim, JET, (7, 3), OWNER_ENEMY);
    assert!(unit(&sim, ship).burst.is_some());
    sim.drain_events();
    let second = |owner| {
        let mut sim = sim.clone();
        sim.step(&[Command::AssignOwner { id: jet, owner }]);
        let fired = shots(&sim.drain_events(), ship);
        assert_eq!(unit(&sim, ship).burst, None);
        fired
    };
    assert_eq!(second(OWNER_ENEMY), 1);
    assert_eq!(second(OWNER_PLAYER), 0);
    assert_eq!(second(OWNER_NEUTRAL), 0);
}

#[test]
fn a_save_with_impossible_fleet_rules_is_refused() {
    let sim = new_sim(true);
    assert!(sim.save_bytes().is_ok());
    let mut lobbing = sim.clone();
    // It launches nothing and holds its fire under way.
    lobbing.fleet.at_cell.insert(GUNBOAT);
    assert!(lobbing.save_bytes().is_err());
    let mut both = sim;
    both.fleet.under_way.insert(BOMBARD);
    assert!(both.save_bytes().is_err());
}

#[test]
fn the_fleet_rules_are_saved_and_hashed_only_when_a_match_has_them() {
    let (new, old) = (new_sim(true), new_sim(false));
    assert!(new.uses_fleet_rules() && !old.uses_fleet_rules());
    assert_ne!(new.state_hash(), old.state_hash());
    assert_eq!(
        new.setup_fingerprint_bytes().unwrap(),
        old.setup_fingerprint_bytes().unwrap()
    );
    let text = String::from_utf8(old.save_bytes().unwrap()).unwrap();
    assert!(!text.contains("\"fleet\""));
    assert!(reload(&new).uses_fleet_rules());
    // Each rule counts.
    let mut changed = [new.clone(), new.clone(), new.clone()];
    changed[0].fleet.under_way.clear();
    changed[1].fleet.at_cell.clear();
    changed[2].fleet.spaced = false;
    for other in &changed {
        assert_ne!(other.state_hash(), new.state_hash());
    }
}

#[test]
fn the_second_missile_of_a_volley_leaves_twenty_ticks_later() {
    let volleys = |fleet| {
        let mut sim = new_sim(fleet);
        let ship = spawn(&mut sim, BOMBARD, (4, 5), OWNER_PLAYER);
        let mark = spawn(&mut sim, MARK, (20, 5), OWNER_ENEMY);
        sim.step(&[Command::Stop { id: ship }]);
        sim.drain_events();
        sim.step(&[Command::Attack {
            id: ship,
            target: mark,
        }]);
        let mut left = Vec::new();
        for tick in 0..170 {
            left.extend(vec![tick; shots(&sim.drain_events(), ship)]);
            sim = reload(&sim);
            sim.step(&[]);
        }
        left
    };
    assert_eq!(volleys(true), [0, 20, 80, 100, 160]);
    // An older match sends it on the next tick.
    assert_eq!(volleys(false), [0, 1, 80, 81, 160, 161]);
}

/// Attack `target` with a launcher, run `at_launch` after the first missile
/// left and stop after the second. Returns the sim once nothing is in the air.
fn shell_from(
    kind: u16,
    mut sim: Sim,
    target: (i32, i32),
    at_launch: &dyn Fn(u32, u32) -> Vec<Command>,
) -> Sim {
    if kind == PROWLER {
        // A second weapon that launches missiles is for what stands ashore.
        let mut grid = sim.terrain().unwrap().clone();
        for (x, y) in (12..40).flat_map(|x| (0..14).map(move |y| (x, y))) {
            grid.cell_mut(x, y).unwrap().ground = Ground::Clear;
        }
        sim.set_terrain(grid);
    }
    let ship = spawn(&mut sim, kind, (4, 5), OWNER_PLAYER);
    let mark = spawn(&mut sim, MARK, target, OWNER_ENEMY);
    sim.drain_events();
    sim.step(&[Command::Attack {
        id: ship,
        target: mark,
    }]);
    // A Boomer turns to its target first.
    for _ in 0..40 {
        if sim.projectiles().is_empty() {
            sim.step(&[]);
        }
    }
    assert_eq!(sim.projectiles().len(), 1, "{}", KINDS[usize::from(kind)]);
    sim.step(&at_launch(ship, mark));
    while hp(&sim, ship).is_some() && unit(&sim, ship).mid_salvo() {
        sim.step(&[]);
    }
    sim.step(&[Command::Stop { id: ship }]);
    for _ in 0..400 {
        if sim.projectiles().is_empty() {
            return sim;
        }
        reload(&sim);
        sim.step(&[]);
    }
    panic!("the missiles never arrived");
}

fn shell(fleet: bool, target: (i32, i32), at_launch: &dyn Fn(u32, u32) -> Vec<Command>) -> Sim {
    shell_from(BOMBARD, new_sim(fleet), target, at_launch)
}

fn impacts(sim: &mut Sim) -> Vec<(Fix, Fix)> {
    sim.drain_events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Impact { x, y, .. } => Some((x, y)),
            _ => None,
        })
        .collect()
}

fn hp(sim: &Sim, id: u32) -> Option<i64> {
    sim.units().iter().find(|u| u.id == id).map(|u| u.hp)
}

#[test]
fn a_spawned_missile_flies_to_where_its_target_stood() {
    let away = |_: u32, mark| {
        let (x, y) = cell((20, 12));
        vec![Command::Move { id: mark, x, y }]
    };
    let mut new = shell(true, (20, 5), &away);
    // The second missile goes to where the target has got to by then.
    let hits = impacts(&mut new);
    assert_eq!((hits.len(), hits[0]), (2, cell((20, 5))));
    assert!((6..11).any(|y| hits[1] == cell((20, y))), "{hits:?}");
    assert_eq!(hp(&new, 2), Some(1000));
    // An older match has its missiles follow.
    let old = shell(false, (20, 5), &away);
    assert!(hp(&old, 2).unwrap() < 1000);
    // So does any other launcher of a match that only knows the ships.
    for kind in [TRUCK, PROWLER] {
        let follows = shell_from(kind, new_sim(true), (20, 5), &away);
        assert!(hp(&follows, 2).unwrap() < 1000);
    }
}

fn with_rockets() -> Sim {
    let mut sim = new_sim(true);
    sim.configure_rocket_aim(&KINDS.map(String::from), &rules());
    sim
}

/// The V3 is such a truck, and a Boomer launches from its second weapon.
#[test]
fn a_rocket_flies_to_where_its_target_stood_too() {
    let away = |_: u32, mark| {
        let (x, y) = cell((20, 12));
        vec![Command::Move { id: mark, x, y }]
    };
    for kind in [TRUCK, PROWLER, BOMBARD] {
        let mut moved = shell_from(kind, with_rockets(), (20, 5), &away);
        let hits = impacts(&mut moved);
        assert_eq!((hits.len(), hits[0]), (2, cell((20, 5))));
        // A tank takes longer to turn away, so the edge of a blast may reach it.
        let least = if kind == PROWLER { 950 } else { 1000 };
        assert!(
            hp(&moved, 2).unwrap() >= least,
            "{}",
            KINDS[usize::from(kind)]
        );
        let stayed = shell_from(kind, with_rockets(), (20, 5), &|_, _| vec![]);
        assert_eq!(hp(&stayed, 2), Some(800), "{}", KINDS[usize::from(kind)]);
        let die = |_, mark| vec![Command::Destroy { id: mark }];
        let mut died = shell_from(kind, with_rockets(), (20, 5), &die);
        assert_eq!(impacts(&mut died), [cell((20, 5))]);
    }
}

/// A save refuses a ground target off the map, so such a rocket follows.
#[test]
fn a_rocket_does_not_aim_at_ground_off_the_map() {
    let mut sim = with_rockets();
    let mark = spawn(&mut sim, MARK, (9, 5), OWNER_ENEMY);
    assert!(sim.launch_point(TRUCK, mark).is_some());
    let i = sim.units.iter().position(|u| u.id == mark).unwrap();
    sim.units[i].x = Fix::from_int(-1);
    assert_eq!(sim.launch_point(TRUCK, mark), None);
}

#[test]
fn where_rockets_aim_is_saved_hashed_and_checked() {
    let (new, old) = (with_rockets(), new_sim(true));
    assert!(new.aims_rockets_at_cells() && !old.aims_rockets_at_cells());
    assert!(reload(&new).aims_rockets_at_cells());
    // A match can have such launchers and no ships.
    let mut alone = new_sim(false);
    alone.configure_rocket_aim(&KINDS.map(String::from), &rules());
    assert!(reload(&alone).aims_rockets_at_cells());
    assert_ne!(new.state_hash(), old.state_hash());
    assert_eq!(
        new.setup_fingerprint_bytes().unwrap(),
        old.setup_fingerprint_bytes().unwrap()
    );
    let text = String::from_utf8(old.save_bytes().unwrap()).unwrap();
    assert!(!text.contains("rockets"));
    for (kind, ship) in [(GUNBOAT, false), (BOMBARD, true)] {
        let mut wrong = new.clone();
        assert_eq!(wrong.fleet.lobs(kind), ship);
        wrong.fleet.rockets.insert(kind);
        assert!(wrong.save_bytes().is_err());
    }
}

#[test]
fn a_missile_still_bursts_where_its_target_died() {
    let die = |_, mark| vec![Command::Destroy { id: mark }];
    assert_eq!(impacts(&mut shell(true, (20, 5), &die)), [cell((20, 5))]);
    assert!(impacts(&mut shell(false, (20, 5), &die)).is_empty());
}

#[test]
fn a_target_that_stays_takes_the_same_damage_as_before() {
    let nothing = |_, _| Vec::new();
    let (new, old) = (
        shell(true, (20, 5), &nothing),
        shell(false, (20, 5), &nothing),
    );
    assert_eq!(hp(&new, 2), Some(800));
    assert_eq!(hp(&old, 2), Some(800));
}

#[test]
fn a_missile_aimed_at_a_structure_hits_it_as_before() {
    let health = |fleet| {
        let mut sim = new_sim(fleet);
        let ship = spawn(&mut sim, BOMBARD, (4, 5), OWNER_PLAYER);
        let hut = hut(&mut sim);
        sim.step(&[Command::Attack {
            id: ship,
            target: hut,
        }]);
        for _ in 0..200 {
            sim.step(&[]);
        }
        sim.buildings().iter().find(|b| b.id == hut).unwrap().hp
    };
    assert_eq!(health(true), health(false));
    assert!(health(true) < 1000);
}

/// A building of the enemy from (20, 4) to (21, 5).
fn hut(sim: &mut Sim) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind: HUT,
        x: 20,
        y: 4,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    id
}

#[test]
fn a_missile_bursts_where_a_structure_stood_when_it_was_lost() {
    let hits = |fleet| {
        let mut sim = new_sim(fleet);
        let ship = spawn(&mut sim, BOMBARD, (4, 5), OWNER_PLAYER);
        let target = hut(&mut sim);
        sim.step(&[Command::Attack { id: ship, target }]);
        assert_eq!(sim.projectiles().len(), 1);
        sim.step(&[Command::Destroy { id: target }]);
        // Somebody beside it is still in danger.
        let beside = spawn(&mut sim, MARK, (22, 5), OWNER_ENEMY);
        sim.drain_events();
        for _ in 0..400 {
            sim.step(&[]);
            reload(&sim);
        }
        (impacts(&mut sim), hp(&sim, beside).unwrap() < 1000)
    };
    assert_eq!(hits(true), (vec![cell((21, 5))], true));
    assert_eq!(hits(false), (vec![], false));
}

#[test]
fn a_computer_fires_its_launcher_from_as_far_as_it_reaches() {
    let mut sim = new_sim(true);
    let ship = spawn(&mut sim, BOMBARD, (4, 5), OWNER_ENEMY);
    let target = spawn(&mut sim, MARK, (20, 5), OWNER_PLAYER);
    sim.set_ai(Some(crate::ai::SkirmishAi::new(
        OWNER_ENEMY,
        OWNER_PLAYER,
        Vec::new(),
    )));
    for _ in 0..600 {
        sim.step(&[]);
    }
    assert!(hp(&sim, target).is_none_or(|hp| hp < 1000));
    let u = unit(&sim, ship);
    assert_eq!((u.x, u.y), cell((4, 5)), "it had no reason to sail closer");
}

#[test]
fn a_sunk_ship_loses_the_missile_it_had_not_sent() {
    let sink = |ship, _| vec![Command::Destroy { id: ship }];
    let mut sim = shell(true, (20, 5), &sink);
    assert_eq!(impacts(&mut sim).len(), 1);
    assert_eq!(hp(&sim, 2), Some(900));
}
