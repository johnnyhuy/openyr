//! What a rank changes, each number worked out here from the rules text.
use super::*;
use crate::FiringStance;

mod elites;

const NAMES: [&str; 12] = [
    "Tank", "Rifle", "Mortar", "Volley", "Rack", "Van", "Truck", "Office", "Plain", "Medic",
    "Barrel", "Dummy",
];
const TANK: u16 = 0;
const RIFLE: u16 = 1;
const MORTAR: u16 = 2;
const VOLLEY: u16 = 3;
const RACK: u16 = 4;
const VAN: u16 = 5;
const TRUCK: u16 = 6;
const OFFICE: u16 = 7;
const PLAIN: u16 = 8;
const MEDIC: u16 = 9;
const BARREL: u16 = 10;
const DUMMY: u16 = 11;
const RANKS: [Rank; 3] = [Rookie, Veteran, Elite];

/// The factors, lists and repair rate are the installed ones. Every type
/// costs 100, so 301 credits make a veteran and 601 an elite.
const RULES: &str = "[General]
VeteranRatio=3.0
VeteranCombat=1.1
VeteranSpeed=1.2
VeteranSight=0.0
VeteranArmor=1.5
VeteranROF=0.6
VeteranCap=2
RepairRate=.016
TestType=Package
TestDamage=70
TestPauseFrames=2
TestTiltFrames=3
[CombatDamage]
TestWarhead=Burst
OccupyWeaponRange=6
OccupyDamageMultiplier=1.2
OccupyROFMultiplier=1.2
[VehicleTypes]
0=Tank
1=Mortar
2=Volley
3=Rack
4=Van
5=Truck
6=Plain
7=Barrel
8=Dummy
[InfantryTypes]
0=Rifle
1=Medic
[AircraftTypes]
0=Package
[BuildingTypes]
0=Office
[Tank]
Cost=100
Crusher=yes
Primary=Gun
VeteranAbilities=STRONGER,FIREPOWER,SIGHT,FASTER
EliteAbilities=SELF_HEAL,STRONGER,FIREPOWER,ROF
[Rifle]
Cost=100
Size=1
Occupier=yes
Deployer=yes
DeployFire=yes
Primary=Small
Secondary=Heavy
IFVMode=1
VeteranAbilities=STRONGER,FIREPOWER,ROF,SIGHT,FASTER
EliteAbilities=SELF_HEAL,STRONGER,FIREPOWER,ROF
[Medic]
Cost=100
Size=1
IFVMode=2
[Mortar]
Cost=100
Primary=Lob
VeteranAbilities=FIREPOWER
EliteAbilities=ROF
[Volley]
Cost=100
Primary=Salvo
VeteranAbilities=FIREPOWER
EliteAbilities=ROF
[Rack]
Cost=100
Primary=Launch
Spawns=Package
SpawnsNumber=2
SpawnRegenRate=25
SpawnReloadRate=4
VeteranAbilities=STRONGER,FIREPOWER,ROF,SIGHT,FASTER
EliteAbilities=SELF_HEAL,STRONGER,FIREPOWER,ROF
[Van]
Cost=100
Primary=Gun
Passengers=1
SizeLimit=1
Gunner=yes
WeaponCount=3
Weapon1=Gun
Weapon2=Small
Weapon3=Mend
VeteranAbilities=STRONGER,FIREPOWER,SIGHT,FASTER
EliteAbilities=SELF_HEAL,STRONGER,FIREPOWER,ROF
[Truck]
Cost=100
Passengers=2
SizeLimit=1
[Office]
Cost=100
CanBeOccupied=yes
CanOccupyFire=yes
[Plain]
Cost=100
Primary=Gun
[Barrel]
Cost=100
Explodes=yes
DeathWeapon=Lob
VeteranAbilities=FIREPOWER
[Dummy]
[Package]
MissileSpawn=yes
Speed=32
[Gun]
Damage=65
ROF=60
Range=6
Projectile=Ray
Warhead=Hit
[Small]
Damage=15
ROF=20
Range=5
Projectile=Ray
Warhead=Hit
[Heavy]
Damage=25
ROF=15
Range=6
Projectile=Ray
Warhead=Hit
[Mend]
Damage=-50
ROF=20
Range=3
Projectile=Ray
Warhead=Hit
[Lob]
Damage=55
ROF=30
Range=9
Speed=16
Projectile=Shell
Warhead=Burst
[Salvo]
Damage=35
ROF=30
Burst=3
Range=9
Speed=16
Projectile=Shell
Warhead=Burst
[Launch]
Damage=1
ROF=40
Burst=2
Range=12
Projectile=Ray
Spawner=yes
Warhead=Hit
[Ray]
Inviso=yes
[Shell]
Image=SHELL
[Hit]
Bullets=yes
Verses=90%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[Burst]
CellSpread=2
PercentAtMax=.5
Verses=50%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";
const ART: &str = "[Rifle]
Sequence=Post
[Post]
Deploy=0,3,0
Deployed=3,1,1
DeployedFire=11,1,1
Undeploy=19,2,0";

fn load(extra: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(extra));
    Rules::load(&ini, &IniFile::parse(ART))
}

fn kinds() -> Vec<String> {
    NAMES.map(String::from).to_vec()
}

#[derive(Clone, Copy, PartialEq)]
enum Match {
    /// From before ranks.
    Older,
    /// From part one, with a marker and nothing else.
    Marker,
    Current,
}

fn arena_with(extra: &str, mode: Match) -> Sim {
    let (rules, kinds) = (load(extra), kinds());
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 32, 27));
    sim.set_field_timing(vec![0; NAMES.len()]);
    sim.configure_launchers(&kinds, &rules);
    sim.configure_bursts(&kinds, &rules);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_crushing(&kinds, &rules);
    sim.configure_explosions(&kinds, &rules);
    if mode != Match::Older {
        sim.configure_veterancy(&kinds, &rules);
    }
    if mode == Match::Current {
        sim.configure_rank_bonuses(&kinds, &rules);
    }
    let mut types = vec![GarrisonType::Ineligible; NAMES.len()];
    types[usize::from(RIFLE)] = GarrisonType::Infantry;
    types[usize::from(OFFICE)] = GarrisonType::Building(2);
    sim.configure_garrisons(types);
    sim.configure_garrison_fire(&kinds, &rules);
    sim.configure_transports(&kinds, &rules);
    sim.configure_blasts(&kinds, &rules);
    sim
}

fn arena() -> Sim {
    let sim = arena_with("", Match::Current);
    assert!(sim.grants_rank_bonuses());
    sim
}

/// A sturdy unit in the first armour class, with its own weapon if `armed`.
fn put(sim: &mut Sim, kind: u16, owner: u8, at: (u16, u16), armed: bool) -> u32 {
    let id = sim.next_id_peek();
    let rules = load("");
    let t = rules.techno(NAMES[usize::from(kind)]).unwrap();
    let weapon =
        (t.primary.as_deref().filter(|_| armed)).and_then(|name| WeaponSpec::trigger(&rules, name));
    let mut commands = spawn(id, kind, owner, at, weapon);
    if let Command::Spawn {
        loco, hp, speed, ..
    } = &mut commands[0]
    {
        *loco = if [RIFLE, MEDIC].contains(&kind) {
            Loco::Foot
        } else {
            Loco::Track
        };
        *hp = 10_000;
        // Speed=7 in the rules.
        *speed = Fix::from_raw(179);
    }
    sim.step(&commands);
    id
}

fn find(sim: &mut Sim, id: u32) -> &mut Unit {
    (sim.units.iter_mut())
        .chain(sim.garrisons.inside.values_mut().flatten())
        .chain(sim.transports.inside.values_mut().flatten())
        .find(|u| u.id == id)
        .unwrap()
}

fn credits(rank: Rank) -> i64 {
    match rank {
        Rookie => 0,
        Veteran => 301,
        Elite => 601,
    }
}

fn give(sim: &mut Sim, id: u32, rank: Rank) {
    find(sim, id).experience = credits(rank);
}

fn hp(sim: &Sim, id: u32) -> i64 {
    everyone(sim).find(|u| u.id == id).unwrap().hp
}

/// Ticks between the next shots, with a save and reload on each.
fn shots(sim: &mut Sim, shooter: u32, count: usize) -> Vec<u64> {
    shots_by(sim, shooter, count, |sim| step(sim, &[]))
}

fn shots_by(sim: &mut Sim, shooter: u32, count: usize, advance: fn(&mut Sim)) -> Vec<u64> {
    let mut at = Vec::new();
    for _ in 0..900 {
        sim.drain_events();
        advance(sim);
        let fired = |e: &Event| match e {
            Event::Fired { shooter: s, .. } | Event::GarrisonFired { shooter: s, .. } => {
                *s == shooter
            }
            _ => false,
        };
        if sim.events().iter().any(fired) {
            at.push(sim.tick());
            if at.len() == count {
                return at.windows(2).map(|w| w[1] - w[0]).collect();
            }
        }
    }
    panic!("{shooter} fired {} times", at.len());
}

/// Health lost by a rookie to one shot from a unit of this kind and rank.
fn dealt(kind: u16, rank: Rank) -> i64 {
    let mut sim = arena();
    let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (10, 5), false);
    let gun = put(&mut sim, kind, OWNER_PLAYER, (28, 5), true);
    find(&mut sim, gun).x = centre(6);
    give(&mut sim, gun, rank);
    run_until(&mut sim, "hit", |s| hp(s, dummy) < 10_000);
    10_000 - hp(&sim, dummy)
}

fn taken(rank: Rank, damage: i64) -> i64 {
    let mut sim = arena();
    let tank = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), false);
    give(&mut sim, tank, rank);
    sim.apply_impact(tank, damage, None, None);
    10_000 - hp(&sim, tank)
}

/// Leptons covered in ten ticks of open road.
fn pace(kind: u16, rank: Rank) -> i32 {
    let mut sim = arena();
    let id = put(&mut sim, kind, OWNER_PLAYER, (5, 5), false);
    give(&mut sim, id, rank);
    let go = Command::Move {
        id,
        x: centre(28),
        y: centre(5),
    };
    step(&mut sim, &[go]);
    let from = find(&mut sim, id).x;
    for _ in 0..10 {
        step(&mut sim, &[]);
    }
    (find(&mut sim, id).x - from).raw()
}

fn interval(kind: u16, rank: Rank) -> u64 {
    let mut sim = arena();
    put(&mut sim, DUMMY, OWNER_ENEMY, (9, 5), false);
    let gun = put(&mut sim, kind, OWNER_PLAYER, (5, 5), true);
    give(&mut sim, gun, rank);
    let gaps = shots_by(&mut sim, gun, 3, |sim| sim.step(&[]));
    assert_eq!(gaps[0], gaps[1]);
    gaps[0]
}

fn regained(rank: Rank, ticks: u32) -> i64 {
    let mut sim = arena();
    let tank = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), false);
    give(&mut sim, tank, rank);
    find(&mut sim, tank).hp = 100;
    for _ in 0..ticks {
        sim.step(&[]);
    }
    hp(&sim, tank) - 100
}

#[test]
fn firepower_multiplies_the_damage_of_a_shot_once() {
    // 65 against 90 percent armour, then 65 * 1.1 = 71.5 dropped to 71.
    assert_eq!(RANKS.map(|r| dealt(TANK, r)), [58, 63, 63]);
    // 55 and 60 against half. The lists differ, so an elite keeps the bonus.
    assert_eq!(RANKS.map(|r| dealt(MORTAR, r)), [27, 30, 30]);
}

#[test]
fn stronger_divides_the_damage_of_a_hit_once() {
    assert_eq!(RANKS.map(|r| taken(r, 100)), [100, 66, 66]);
    // A hit of one still counts.
    assert_eq!(RANKS.map(|r| taken(r, 1)), [1, 1, 1]);
    assert_eq!(RANKS.map(|r| taken(r, 0)), [0, 0, 0]);
}

#[test]
fn faster_multiplies_the_top_speed() {
    // A stored 179 moves (179 + 2) / 4 = 45 leptons a tick, and
    // 179 * 1.2 = 214 moves 54. Walkers use the same budget.
    assert_eq!(RANKS.map(|r| pace(TANK, r)), [450, 540, 540]);
    let walk = RANKS.map(|r| pace(RIFLE, r));
    assert_eq!(walk, [450, 540, 540]);
}

#[test]
fn every_kind_of_vehicle_timing_speeds_up_too() {
    let covered = |rank, timing: fn(&mut Sim)| {
        let mut sim = arena();
        timing(&mut sim);
        let id = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), false);
        give(&mut sim, id, rank);
        find(&mut sim, id).facing = 64;
        let go = Command::Move {
            id,
            x: centre(28),
            y: centre(5),
        };
        step(&mut sim, &[go]);
        // The first step, before any stop at a waypoint.
        (find(&mut sim, id).x - centre(5)).raw()
    };
    // From 179 and 214. (n * 4 + 12) / 25, then (n * 5 + 4) / 8, then as is.
    let field = |sim: &mut Sim| sim.set_field_timing(vec![5; NAMES.len()]);
    assert_eq!(RANKS.map(|r| covered(r, field)), [29, 34, 34]);
    let steady = |sim: &mut Sim| sim.set_calibrated_vehicle_timing(vec![5; NAMES.len()]);
    assert_eq!(RANKS.map(|r| covered(r, steady)), [112, 134, 134]);
    let instant = |sim: &mut Sim| sim.vehicle_turn_rates = None;
    assert_eq!(RANKS.map(|r| covered(r, instant)), [179, 214, 214]);
}

#[test]
fn rof_multiplies_the_interval_for_the_ranks_that_list_it() {
    assert_eq!(RANKS.map(|r| interval(TANK, r)), [60, 60, 36]);
    assert_eq!(RANKS.map(|r| interval(RIFLE, r)), [20, 12, 12]);
}

#[test]
fn an_elite_heals_one_point_every_repair_step() {
    // .016 of a 900 tick minute is 14.4, rounded up.
    assert_eq!(RANKS.map(|r| regained(r, 150)), [0, 0, 10]);
    // It stops at full health and never starts for the dead or the stored.
    let mut sim = arena();
    let tank = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), false);
    give(&mut sim, tank, Elite);
    find(&mut sim, tank).hp = 9_998;
    let mut healed = Vec::new();
    for _ in 0..60 {
        let before = hp(&sim, tank);
        step(&mut sim, &[]);
        if hp(&sim, tank) != before {
            healed.push(sim.tick());
        }
    }
    assert_eq!(hp(&sim, tank), 10_000);
    assert_eq!(healed, [15, 30], "every unit heals on the match clock");
}

#[test]
fn a_type_without_lists_gains_nothing_and_unknown_words_are_ignored() {
    for lists in [
        "",
        "[Plain]\nVeteranAbilities=SIGHT,SCATTER,CLOAK\nEliteAbilities=Nonsense,,SENSORS\n",
    ] {
        for rank in RANKS {
            let mut sim = arena_with(lists, Match::Current);
            put(&mut sim, DUMMY, OWNER_ENEMY, (9, 5), false);
            let plain = put(&mut sim, PLAIN, OWNER_PLAYER, (5, 5), true);
            give(&mut sim, plain, rank);
            assert_eq!(sim.rank(find(&mut sim.clone(), plain)), rank);
            find(&mut sim, plain).hp = 5_000;
            let gaps = shots_by(&mut sim, plain, 3, |sim| sim.step(&[]));
            assert_eq!(gaps, [60, 60]);
            assert_eq!(hp(&sim, plain), 5_000);
            sim.apply_impact(plain, 100, None, None);
            assert_eq!(hp(&sim, plain), 4_900);
        }
    }
    let mut sim = arena_with("[Plain]\nEliteAbilities=SIGHT, firepower\n", Match::Current);
    let plain = put(&mut sim, PLAIN, OWNER_PLAYER, (5, 5), true);
    give(&mut sim, plain, Elite);
    let u = find(&mut sim, plain).clone();
    let armed = sim.veterancy.armed(&u, u.weapon.unwrap());
    assert_eq!((armed.damage, armed.rof_ticks), (71, 60));
}

/// Damage to the target and to a neighbour one cell away from a round of
/// `base` through half armour and a falloff to half at two cells.
fn area(base: i64) -> (i64, i64) {
    let full = base / 2;
    (full, full * 3 / 4)
}

/// A round in flight towards two dummies, fired at this rank.
fn round(kind: u16, rank: Rank) -> (Sim, u32, [u32; 2]) {
    let mut sim = arena();
    let near = [(13, 5), (13, 6)].map(|at| put(&mut sim, DUMMY, OWNER_ENEMY, at, false));
    let gun = put(&mut sim, kind, OWNER_PLAYER, (28, 20), true);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    give(&mut sim, gun, rank);
    step(&mut sim, &[attack(gun, near[0])]);
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    find(&mut sim, gun).cooldown = 900;
    find(&mut sim, gun).cancel_salvo();
    (sim, gun, near)
}

fn landed(mut sim: Sim, near: [u32; 2]) -> (i64, i64) {
    run_until(&mut sim, "impact", |s| s.projectiles().is_empty());
    let [a, b] = near.map(|id| 10_000 - hp(&sim, id));
    (a, b)
}

#[test]
fn a_round_in_the_air_keeps_the_damage_it_was_fired_with() {
    for (kind, base) in [(MORTAR, 55), (RACK, 70)] {
        let boosted = base * 11 / 10;
        for (fired, later, expected) in [
            (Rookie, Rookie, base),
            (Rookie, Veteran, base),
            (Rookie, Elite, base),
            (Veteran, Veteran, boosted),
            (Veteran, Elite, boosted),
            (Elite, Rookie, boosted),
        ] {
            let (mut sim, gun, near) = round(kind, fired);
            give(&mut sim, gun, later);
            let origin = sim.projectiles()[0].origin.unwrap();
            assert_eq!((origin.shooter, origin.damage), (gun, expected));
            assert_eq!(landed(sim, near), area(expected), "{kind} {fired:?}");
        }
        for rank in RANKS {
            let (mut sim, gun, near) = round(kind, rank);
            step(&mut sim, &[Command::Destroy { id: gun }]);
            let expected = if rank == Rookie { base } else { boosted };
            assert_eq!(landed(sim, near), area(expected), "lost {kind} {rank:?}");
        }
    }
}

#[test]
fn every_round_of_a_burst_has_the_rank_it_left_with() {
    let mut sim = arena();
    let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (13, 5), false);
    let gun = put(&mut sim, VOLLEY, OWNER_PLAYER, (28, 20), true);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    let mut damage = Vec::new();
    for rank in RANKS {
        give(&mut sim, gun, rank);
        let commands = [attack(gun, dummy)];
        step(&mut sim, if rank == Rookie { &commands } else { &[] });
        damage.push(sim.projectiles().last().unwrap().damage);
        // The promotion can come between a round and the save of its tick.
        for later in RANKS {
            let mut promoted = sim.clone();
            if credits(later) > credits(rank) {
                give(&mut promoted, gun, later);
            }
            step(&mut promoted, &[]);
        }
    }
    // 35 and 38 against half.
    assert_eq!(damage, [17, 19, 19]);
    // The elite reload is 18, counted from the third round.
    let gaps = shots(&mut sim, gun, 4);
    assert_eq!(gaps, [1, 1, 18]);
}

#[test]
fn an_earlier_salvo_can_promote_the_unit_between_two_rounds() {
    let mut sim = arena();
    let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (13, 5), false);
    let weak = put(&mut sim, PLAIN, OWNER_ENEMY, (13, 6), false);
    let gun = put(&mut sim, VOLLEY, OWNER_PLAYER, (28, 20), true);
    let u = find(&mut sim, gun);
    (u.x, u.y) = (centre(5), centre(5));
    // One credit short of elite, which is when this kind gains ROF.
    u.experience = 600;
    // The second round to land finishes it, as the next salvo begins.
    find(&mut sim, weak).hp = 15;
    step(&mut sim, &[attack(gun, dummy)]);
    // Each step saves and reloads, including the one that promotes.
    run_until(&mut sim, "promotion", |s| record(s, gun).1 == Elite);
    let u = find(&mut sim, gun);
    assert!(u.burst.is_some());
    assert_eq!(u.cooldown, 30);
    assert_eq!(shots(&mut sim, gun, 4), [1, 18, 1]);
}

#[test]
fn a_pair_of_missiles_keeps_its_gap_and_reloads_across_a_promotion() {
    for (first, later) in [
        (Rookie, Rookie),
        (Rookie, Veteran),
        (Veteran, Elite),
        (Elite, Elite),
    ] {
        let mut sim = arena();
        let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (15, 5), false);
        let rack = put(&mut sim, RACK, OWNER_PLAYER, (28, 20), true);
        let u = find(&mut sim, rack);
        (u.x, u.y) = (centre(5), centre(5));
        give(&mut sim, rack, first);
        step(&mut sim, &[attack(rack, dummy)]);
        let damage = |s: &Sim| s.projectiles().last().unwrap().origin.unwrap().damage;
        assert_eq!(damage(&sim), if first == Rookie { 70 } else { 77 });
        give(&mut sim, rack, later);
        assert!(find(&mut sim, rack).rack.is_some());
        // The second missile leaves four ticks after the first and starts the
        // reload again. ROF=40 becomes 24.
        let reload = if later == Rookie { 40 } else { 24 };
        assert_eq!(shots(&mut sim, rack, 3), [reload, 4]);
        assert_eq!(damage(&sim), if later == Rookie { 70 } else { 77 });
    }
}

#[test]
fn a_soldier_at_a_window_uses_their_own_rank() {
    let run = |rank| {
        let mut sim = arena();
        let office = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
        let rifle = put(&mut sim, RIFLE, OWNER_PLAYER, (9, 10), true);
        give(&mut sim, rifle, rank);
        let building = office;
        step(
            &mut sim,
            &[Command::EnterBuilding {
                id: rifle,
                building,
            }],
        );
        run_until(&mut sim, "entry", |s| !s.occupants(office).is_empty());
        let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (14, 11), false);
        let gaps = shots(&mut sim, rifle, 3);
        // An injured soldier gets no treatment indoors.
        find(&mut sim, rifle).hp = 50;
        let before = hp(&sim, dummy);
        shots(&mut sim, rifle, 1);
        assert_eq!(hp(&sim, rifle), 50);
        let shot = before - hp(&sim, dummy);
        // A promotion at the window counts from the next shot.
        give(&mut sim, rifle, Elite);
        let before = hp(&sim, dummy);
        shots(&mut sim, rifle, 1);
        assert_eq!(before - hp(&sim, dummy), 17);
        (gaps, shot)
    };
    // OccupyDamageMultiplier makes 15 into 18 and a rank makes that 19, at
    // 90 percent. The interval is 20 / 1.2 and 12 / 1.2, rounded up.
    assert_eq!(run(Rookie), (vec![17, 17], 16));
    assert_eq!(run(Veteran), (vec![10, 10], 17));
    assert_eq!(run(Elite), (vec![10, 10], 17));
}

const AREA_WINDOW: &str = "[Rifle]\nOccupyWeapon=Lob\n";

#[test]
fn a_soldier_at_a_window_fires_an_area_round_with_their_rank() {
    // OccupyDamageMultiplier makes 55 into 66 and a rank makes that 72.
    for (fired, later, expected) in [
        (Rookie, Rookie, 66),
        (Rookie, Elite, 66),
        (Veteran, Veteran, 72),
        (Elite, Rookie, 72),
    ] {
        let mut sim = arena_with(AREA_WINDOW, Match::Current);
        let building = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
        let id = put(&mut sim, RIFLE, OWNER_PLAYER, (9, 10), true);
        give(&mut sim, id, fired);
        step(&mut sim, &[Command::EnterBuilding { id, building }]);
        run_until(&mut sim, "entry", |s| !s.occupants(building).is_empty());
        let near = [(14, 11), (14, 12)].map(|at| put(&mut sim, DUMMY, OWNER_ENEMY, at, false));
        run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
        find(&mut sim, id).cooldown = 900;
        give(&mut sim, id, later);
        let aim = |e: &Event| matches!(e, Event::GarrisonFired { shooter, .. } if *shooter == id);
        assert!(sim.events().iter().any(aim), "{fired:?}");
        assert_eq!(landed(sim, near), area(expected), "{fired:?} {later:?}");
    }
}

#[test]
fn area_profiles_must_match_the_ranks_beside_them() {
    let sim = arena_with(AREA_WINDOW, Match::Current);
    let table = serde_json::to_value(&sim.blasts).unwrap();
    // The first weapon of a kind is slot 64 and a window is 66. Adding 128
    // gives the damage of a rank with FIREPOWER.
    let slots = |kind: &str| -> Vec<&String> { table[kind].as_object().unwrap().keys().collect() };
    assert_eq!(slots("1"), ["194", "66"]);
    assert_eq!(slots("2"), ["192", "64"]);
    assert!(sim.save_bytes().is_ok());

    type Edit = fn(&mut serde_json::Value);
    let edits: [(&str, Edit); 7] = [
        ("a window without its ranked profile", |t| {
            t["1"].as_object_mut().unwrap().remove("194");
        }),
        ("a weapon without its ranked profile", |t| {
            t["2"].as_object_mut().unwrap().remove("192");
        }),
        ("a ranked profile alone", |t| {
            t["1"].as_object_mut().unwrap().remove("66");
        }),
        ("another radius", |t| t["1"]["194"]["radius"] = 256.into()),
        ("another falloff", |t| t["1"]["194"]["edge"] = 0.into()),
        ("another layer", |t| {
            t["1"]["194"]["airburst"] = true.into();
        }),
        ("a kind without FIREPOWER", |t| t["8"] = t["2"].clone()),
    ];
    for (name, edit) in edits {
        let (mut changed, mut table) = (sim.clone(), table.clone());
        edit(&mut table);
        changed.blasts = serde_json::from_value(table).unwrap();
        assert!(changed.save_bytes().is_err(), "{name}");
    }
    let mut plain = sim.clone();
    plain.veterancy.bonuses = None;
    assert!(plain.save_bytes().is_err(), "ranked profiles without ranks");
    // A match from before the bonuses has only the plain ones.
    let older = arena_with(AREA_WINDOW, Match::Marker);
    let table = serde_json::to_value(&older.blasts).unwrap();
    assert_eq!(table["1"].as_object().unwrap().len(), 1);
    assert!(older.save_bytes().is_ok());
}

/// A van with this passenger, at these ranks.
fn crewed(kind: u16, van: Rank, passenger: Rank) -> (Sim, u32) {
    let mut sim = arena();
    let id = put(&mut sim, VAN, OWNER_PLAYER, (5, 5), true);
    let crew = put(&mut sim, kind, OWNER_PLAYER, (6, 5), true);
    step(
        &mut sim,
        &[Command::Board {
            id: crew,
            carrier: id,
        }],
    );
    run_until(&mut sim, "boarding", |s| !s.passengers(id).is_empty());
    give(&mut sim, id, van);
    give(&mut sim, crew, passenger);
    (sim, id)
}

#[test]
fn a_gunner_vehicle_uses_its_own_rank_and_not_the_passengers() {
    for (van, passenger, damage, ticks) in [
        (Rookie, Elite, 13, 20),
        (Veteran, Rookie, 14, 20),
        (Elite, Rookie, 14, 12),
    ] {
        let (mut sim, id) = crewed(RIFLE, van, passenger);
        let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (9, 5), false);
        assert_eq!(shots(&mut sim, id, 3), [ticks, ticks]);
        // 15 and 16 at 90 percent.
        let before = hp(&sim, dummy);
        shots(&mut sim, id, 1);
        assert_eq!(before - hp(&sim, dummy), damage);
    }
    // The repair arm is a weapon too. 50 and 55 at 90 percent.
    for (van, mended) in [(Rookie, 45), (Veteran, 49), (Elite, 49)] {
        let (mut sim, id) = crewed(MEDIC, van, Rookie);
        let tank = put(&mut sim, TANK, OWNER_PLAYER, (6, 5), false);
        find(&mut sim, tank).hp = 5_000;
        step(&mut sim, &[Command::RepairVehicle { id, target: tank }]);
        run_until(&mut sim, "repair", |s| hp(s, tank) > 5_000);
        assert_eq!(hp(&sim, tank), 5_000 + mended, "{van:?}");
    }
}

#[test]
fn a_deployed_soldier_uses_the_rank_with_the_deployed_weapon() {
    for (rank, damage, ticks) in [(Rookie, 22, 15), (Veteran, 24, 9), (Elite, 24, 9)] {
        let mut sim = arena();
        let dummy = put(&mut sim, DUMMY, OWNER_ENEMY, (10, 5), false);
        let rifle = put(&mut sim, RIFLE, OWNER_PLAYER, (5, 5), true);
        give(&mut sim, rifle, rank);
        let stance = FiringStance::from_rules(&load(""), "Rifle", RIFLE).unwrap();
        let order = find(&mut sim, rifle).stance_order(stance).unwrap();
        step(&mut sim, &[order]);
        shots(&mut sim, rifle, 1);
        let before = hp(&sim, dummy);
        assert_eq!(shots(&mut sim, rifle, 3), [ticks, ticks]);
        // 25 and 27 at 90 percent.
        assert_eq!(before - hp(&sim, dummy), 3 * damage);
    }
}

#[test]
fn crushing_and_explosions_on_death_get_no_bonus() {
    for rank in RANKS {
        let mut sim = arena();
        let beside = put(&mut sim, DUMMY, OWNER_ENEMY, (10, 6), false);
        let barrel = put(&mut sim, BARREL, OWNER_ENEMY, (10, 5), false);
        give(&mut sim, barrel, rank);
        sim.apply_impact(barrel, 1_000_000, None, None);
        sim.reap_dead();
        step(&mut sim, &[]);
        assert_eq!(10_000 - hp(&sim, beside), area(55).1, "{rank:?}");

        // An elite soldier under the tracks dies like any other.
        let mut sim = arena();
        let tank = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), false);
        let rifle = put(&mut sim, RIFLE, OWNER_ENEMY, (7, 5), false);
        give(&mut sim, rifle, rank);
        let go = Command::Move {
            id: tank,
            x: centre(12),
            y: centre(5),
        };
        step(&mut sim, &[go]);
        run_until(&mut sim, "contact", |s| !alive(s, rifle));
    }
}

#[test]
fn an_explosion_beside_a_veteran_is_divided() {
    let mut sim = arena();
    let tank = put(&mut sim, TANK, OWNER_ENEMY, (10, 6), false);
    give(&mut sim, tank, Veteran);
    let barrel = put(&mut sim, BARREL, OWNER_ENEMY, (10, 5), false);
    sim.apply_impact(barrel, 1_000_000, None, None);
    sim.reap_dead();
    step(&mut sim, &[]);
    assert_eq!(10_000 - hp(&sim, tank), area(55).1 * 2 / 3);
}

/// Every kind at once, at a mix of ranks, promoted by its own kills.
fn melee(mode: Match) -> (Sim, Vec<u32>) {
    let mut sim = arena_with("", mode);
    let office = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
    let mut ids = Vec::new();
    for (kind, at, rank) in [
        (RIFLE, (9, 11), Rookie),
        (RIFLE, (12, 14), Elite),
        (TANK, (20, 5), Rookie),
        (TANK, (20, 7), Elite),
        (MORTAR, (20, 9), Veteran),
        (VOLLEY, (20, 11), Rookie),
        (VOLLEY, (20, 13), Elite),
        (RACK, (18, 15), Rookie),
        (RACK, (18, 17), Elite),
        (VAN, (20, 19), Veteran),
        (RIFLE, (19, 19), Elite),
        (TRUCK, (5, 25), Elite),
        (RIFLE, (6, 25), Elite),
        (RIFLE, (20, 21), Veteran),
    ] {
        let id = put(&mut sim, kind, OWNER_PLAYER, at, true);
        if mode != Match::Older {
            give(&mut sim, id, rank);
        }
        find(&mut sim, id).hp = 9_000;
        ids.push(id);
    }
    let stance = FiringStance::from_rules(&load(""), "Rifle", RIFLE).unwrap();
    let deploy = find(&mut sim, ids[13]).stance_order(stance).unwrap();
    let board = |id, carrier| Command::Board { id, carrier };
    let enter = |id| Command::EnterBuilding {
        id,
        building: office,
    };
    sim.step(&[
        enter(ids[0]),
        enter(ids[1]),
        board(ids[10], ids[9]),
        board(ids[12], ids[11]),
        deploy,
    ]);
    (sim, ids)
}

/// New enemies for the melee. The weak ones are worth a promotion in threes.
fn wave(sim: &Sim, tick: u32) -> Vec<Command> {
    let mut commands = Vec::new();
    let y = 4 + (tick * 7 % 20) as u16;
    let arrivals = [(PLAIN, 24, false), (TANK, 25, true)];
    for (id, (kind, x, sturdy)) in (sim.next_id_peek()..).zip(arrivals) {
        let gun = WeaponSpec::trigger(&load(""), "Gun").filter(|_| sturdy);
        let mut new = spawn(id, kind, OWNER_ENEMY, (x, y), gun);
        if let Command::Spawn { hp, .. } = &mut new[0] {
            *hp = if sturdy { 400 } else { 30 };
        }
        commands.extend(new);
    }
    commands
}

#[test]
fn a_ranked_match_saves_and_resumes_on_every_tick() {
    let (mut sim, ids) = melee(Match::Current);
    // Vehicles that have to turn keep more state between ticks.
    sim.set_field_timing(vec![5; NAMES.len()]);
    let mut saved = sim.save_bytes().unwrap();
    let mut seen = BTreeSet::new();
    for tick in 0..300u32 {
        let commands = match tick {
            t if t % 9 == 0 && t < 200 => wave(&sim, t),
            220 => vec![
                Command::Unload { id: ids[9] },
                Command::Unload { id: ids[11] },
            ],
            230 => vec![Command::AttackMove {
                id: ids[3],
                x: centre(30),
                y: centre(20),
            }],
            _ => Vec::new(),
        };
        let before: Vec<_> = everyone(&sim).map(|u| (u.id, sim.rank(u), u.hp)).collect();
        let mut copy = Sim::from_save_bytes(&saved).unwrap();
        copy.step(&commands);
        sim.drain_events();
        sim.step(&commands);
        copy.events.clone_from(&sim.events);
        saved = (sim.save_bytes()).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), saved, "tick {tick}");
        // Name what each reload covered.
        for u in everyone(&sim) {
            let ranked = sim.rank(u) != Rookie;
            for (state, name) in [
                (u.burst.is_some(), "burst"),
                (u.rack.is_some(), "rack"),
                (u.infantry_phase().is_some(), "deployed"),
                (sim.contained_units().any(|c| c.id == u.id), "inside"),
            ] {
                if ranked && state {
                    seen.insert(name);
                }
            }
            if let Some(&(_, rank, hp)) = before.iter().find(|b| b.0 == u.id) {
                if sim.rank(u) > rank {
                    seen.insert("promoted");
                }
                if u.hp == hp + 1 {
                    seen.insert("healed");
                }
            }
        }
    }
    println!("{seen:?}");
    for name in ["burst", "rack", "deployed", "inside", "promoted", "healed"] {
        assert!(seen.contains(name), "never saw {name}: {seen:?}");
    }
}

/// The fight with no table at all is the control for both kinds of save.
#[test]
fn earlier_saves_keep_their_numbers_and_bytes() {
    let (mut older, _) = melee(Match::Older);
    let (mut marker, ids) = melee(Match::Marker);
    let (mut current, _) = melee(Match::Current);
    assert!(!older.grants_rank_bonuses() && !marker.grants_rank_bonuses());
    assert!(!older.promotes_units() && marker.promotes_units());
    let text = |s: &Sim| String::from_utf8(s.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!text(&older).contains("veterancy"));
    assert!(text(&marker).contains("veterancy") && !text(&marker).contains("bonuses"));
    assert!(text(&current).contains("bonuses"));
    let mut differed = false;
    for tick in 0..120u32 {
        let commands = if tick % 9 == 0 {
            wave(&older, tick)
        } else {
            Vec::new()
        };
        for sim in [&mut older, &mut marker] {
            let bytes = sim.save_bytes().unwrap();
            let mut copy = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(copy.save_bytes().unwrap(), bytes);
            assert_eq!(copy.state_hash(), sim.state_hash());
            sim.step(&commands);
            copy.step(&commands);
            assert_eq!(copy.save_bytes().unwrap(), sim.save_bytes().unwrap());
        }
        current.step(&commands);
        // The part one save still promotes and nothing else moves.
        assert_eq!(marker.events(), older.events(), "tick {tick}");
        let mut plain = marker.clone();
        plain.veterancy = Default::default();
        let ids: Vec<_> = everyone(&plain).map(|u| u.id).collect();
        for id in ids {
            find(&mut plain, id).experience = 0;
        }
        assert_eq!(plain.save_bytes().unwrap(), older.save_bytes().unwrap());
        differed |= current.events() != older.events();
    }
    assert!(differed);
    assert_eq!(record(&marker, ids[3]).1, Elite);
}

/// State hashes measured at commit 6d48a2bb, before a rank had any effect.
#[test]
fn earlier_matches_keep_the_hash_they_had() {
    let hashes = [Match::Older, Match::Marker].map(|mode| {
        let (mut sim, _) = melee(mode);
        for tick in 0..300u32 {
            let commands = if tick % 9 == 0 {
                wave(&sim, tick)
            } else {
                Vec::new()
            };
            sim.step(&commands);
        }
        sim.state_hash()
    });
    assert_eq!(hashes, [10179436988051496484, 14329399159054969210]);
}

#[test]
fn the_bonus_table_follows_the_rules_and_rejects_impossible_saves() {
    let mut sim = arena();
    let table = sim.veterancy.bonuses.clone().unwrap();
    let text = serde_json::to_string(&table).unwrap();
    // FIREPOWER 1, STRONGER 2, FASTER 4, ROF 8 and SELF_HEAL 16.
    assert_eq!(
        text,
        r#"{"combat":1100000,"armor":1500000,"speed":1200000,"rof":600000,"heal_ticks":15,"kinds":{"0":[7,31],"1":[15,31],"2":[1,9],"3":[1,9],"4":[15,31],"5":[7,31],"10":[1,1]}}"#
    );
    let tank = put(&mut sim, TANK, OWNER_PLAYER, (5, 5), true);
    give(&mut sim, tank, Veteran);
    let hash = sim.state_hash();
    let edit = |from: &str, to: &str| {
        let mut changed = sim.clone();
        let text = text.replacen(from, to, 1);
        changed.veterancy.bonuses = serde_json::from_str(&text).unwrap();
        changed
    };
    for (from, to) in [
        ("1100000", "1200000"),
        ("1500000", "1600000"),
        ("\"speed\":1200000", "\"speed\":1300000"),
        ("600000,", "700000,"),
        ("15,", "14,"),
        ("[7,31]", "[6,31]"),
        ("[7,31]", "[7,15]"),
        ("\"10\":[1,1]", "\"9\":[1,1]"),
    ] {
        let changed = edit(from, to);
        assert_ne!(changed.state_hash(), hash, "{to}");
        assert!(changed.save_bytes().is_ok(), "{to}");
    }
    for (from, to) in [
        ("1100000", "0"),
        ("1500000", "-1"),
        ("\"speed\":1200000", "\"speed\":1000000001"),
        ("600000,", "0,"),
        ("[7,31]", "[7,32]"),
        ("[7,31]", "[7,24]"),
        ("[1,1]", "[0,0]"),
        // The dummy has no value, so it can never be promoted.
        ("\"10\"", "\"11\""),
    ] {
        assert!(edit(from, to).save_bytes().is_err(), "{to}");
    }
    let mut empty = sim.clone();
    empty.veterancy.bonuses =
        serde_json::from_str(&format!("{}{{}}}}", text.split_once("{\"0").unwrap().0)).unwrap();
    assert!(empty.save_bytes().is_err());

    // Nothing to give leaves nothing behind. A bad factor changes nothing.
    let u = find(&mut sim, tank).clone();
    let rules = load("");
    let configured = |names: &[String], rules: &Rules| {
        let mut sim = Sim::new(1);
        sim.configure_veterancy(names, rules);
        sim.configure_rank_bonuses(names, rules);
        sim
    };
    let bare = ["Plain".into(), "Office".into()];
    assert!(!configured(&bare, &rules).grants_rank_bonuses());
    assert!(!configured(&kinds(), &Rules::default()).grants_rank_bonuses());
    // A structure gains nothing even where the rules let it be promoted.
    let site = load("[Office]\nTrainable=yes\nVeteranAbilities=FIREPOWER\n");
    let sim = configured(&bare, &site);
    assert!(sim.promotes_units() && !sim.grants_rank_bonuses());
    for value in ["0", "-1", "5000", "none"] {
        let rules = load(&format!("[General]\nVeteranCombat={value}\n"));
        let sim = configured(&kinds(), &rules);
        assert!(sim.grants_rank_bonuses());
        assert_eq!(sim.veterancy.armed(&u, u.weapon.unwrap()).damage, 65);
    }
}

#[test]
fn extreme_factors_round_down_but_never_to_nothing() {
    let extreme =
        "[General]\nVeteranCombat=.001\nVeteranArmor=1000\nVeteranSpeed=.001\nVeteranROF=.001\n";
    let mut sim = arena_with(extreme, Match::Current);
    let rifle = put(&mut sim, RIFLE, OWNER_PLAYER, (5, 5), true);
    give(&mut sim, rifle, Veteran);
    let u = find(&mut sim, rifle).clone();
    let w = u.weapon.unwrap();
    let small = sim.veterancy.armed(&u, w);
    assert_eq!((small.damage, small.rof_ticks), (1, 1));
    assert_eq!(sim.veterancy.absorbed(&u, 999), 1);
    assert_eq!(sim.veterancy.speed(&u).raw(), 1);
    let mut nothing = w;
    (nothing.damage, nothing.rof_ticks) = (0, 0);
    let armed = sim.veterancy.armed(&u, nothing);
    assert_eq!((armed.damage, armed.rof_ticks), (0, 0));
    // Repair is negative damage, and a small one must not start to hurt.
    nothing.damage = -50;
    assert_eq!(sim.veterancy.armed(&u, nothing).damage, -1);

    // The other end stays within what a save accepts.
    let extreme =
        "[General]\nVeteranCombat=1000\nVeteranArmor=.001\nVeteranSpeed=1000\nVeteranROF=1000\n";
    let mut sim = arena_with(extreme, Match::Current);
    let mut u = u;
    let mut w = w;
    (w.damage, w.rof_ticks) = (MAX_STAT, u32::MAX);
    u.speed = Fix::from_raw(1 << 24);
    let armed = sim.veterancy.armed(&u, w);
    assert!(crate::save::weapon(armed).is_ok());
    assert_eq!(i64::from(armed.rof_ticks), MAX_STAT);
    assert_eq!(sim.veterancy.speed(&u).raw(), 1 << 24);
    assert_eq!(sim.veterancy.absorbed(&u, i64::MAX), MAX_STAT);
    let id = put(&mut sim, RIFLE, OWNER_PLAYER, (5, 5), true);
    give(&mut sim, id, Elite);
    sim.apply_impact(id, 1, None, None);
    assert_eq!(hp(&sim, id), 9_000);
}

/// The proof table. `cargo test -p yr-sim --lib rank_bonus_table -- --nocapture`
#[test]
fn rank_bonus_table() {
    let rows = [
        (
            "Damage dealt per shot, 65 at 90%",
            RANKS.map(|r| dealt(TANK, r)),
            [58, 63, 63],
        ),
        (
            "Damage taken from a hit of 100",
            RANKS.map(|r| taken(r, 100)),
            [100, 66, 66],
        ),
        (
            "Leptons covered in 10 ticks",
            RANKS.map(|r| pace(TANK, r).into()),
            [450, 540, 540],
        ),
        (
            "Ticks between shots, ROF=60",
            RANKS.map(|r| interval(TANK, r) as i64),
            [60, 60, 36],
        ),
        (
            "Health regained in 150 ticks",
            RANKS.map(|r| regained(r, 150)),
            [0, 0, 10],
        ),
    ];
    println!("| Tank | Rookie | Veteran | Elite |\n| --- | ---: | ---: | ---: |");
    for (name, [a, b, c], expected) in rows {
        println!("| {name} | {a} | {b} | {c} |");
        assert_eq!([a, b, c], expected, "{name}");
    }
}
