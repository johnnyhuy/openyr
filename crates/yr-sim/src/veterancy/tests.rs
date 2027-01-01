use super::*;
use crate::{
    terrain::Loco, BuildingSpec, Command, Fix, GarrisonType, RepairSpec, Role, TerrainGrid,
    UnitSpec, WeaponSpec, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;
use Rank::*;

mod bonuses;

const KINDS: [&str; 14] = [
    "Tank", "Van", "Rifle", "Crate", "Vault", "Relic", "Drone", "Miner", "Camp", "Rack", "Office",
    "Truck", "Mortar", "Fitter",
];
const TANK: u16 = 0;
const VAN: u16 = 1;
const RIFLE: u16 = 2;
const CRATE: u16 = 3;
const VAULT: u16 = 4;
const RELIC: u16 = 5;
const DRONE: u16 = 6;
const MINER: u16 = 7;
const CAMP: u16 = 8;
const RACK: u16 = 9;
const OFFICE: u16 = 10;
const TRUCK: u16 = 11;
const MORTAR: u16 = 12;
const FITTER: u16 = 13;

/// Two crates make a tank a veteran and four an elite. The ratio is just under
/// two because reaching a multiple exactly is not enough.
const RULES: &str = "[General]
VeteranRatio=1.99
VeteranCap=2
TestType=Package
TestDamage=1000
[CombatDamage]
TestWarhead=Hit
OccupyWeaponRange=6
[VehicleTypes]
0=Tank
1=Van
3=Crate
4=Vault
5=Relic
6=Drone
7=Miner
9=Rack
11=Truck
12=Mortar
[InfantryTypes]
0=Rifle
1=Fitter
[AircraftTypes]
0=Package
[BuildingTypes]
0=Camp
1=Office
[Tank]
Cost=100
Crusher=yes
Primary=Gun
[Van]
Cost=100
Primary=Pop
Passengers=1
SizeLimit=1
Gunner=yes
WeaponCount=3
Weapon1=Pop
Weapon2=Gun
Weapon3=Mend
[Rifle]
Cost=50
Size=1
Occupier=yes
Primary=Gun
IFVMode=1
[Fitter]
Cost=50
Size=1
IFVMode=2
[Crate]
Cost=100
[Vault]
Cost=1000
[Relic]
[Drone]
Cost=100
Trainable=no
Primary=Gun
[Miner]
Cost=100
Primary=Gun
DeploysInto=Camp
[Camp]
Cost=100
Trainable=yes
Primary=Gun
UndeploysInto=Miner
[Rack]
Cost=100
Primary=Launch
Spawns=Package
[Office]
Cost=100
CanBeOccupied=yes
CanOccupyFire=yes
[Truck]
Cost=100
Passengers=2
SizeLimit=1
[Mortar]
Cost=100
Primary=Lob
[Package]
MissileSpawn=yes
Speed=32
[Gun]
Damage=1000
ROF=8
Range=6
Projectile=Ray
Warhead=Hit
[Pop]
Damage=1000
ROF=8
Range=6
Projectile=Ray
Warhead=Hit
[Mend]
Damage=-10
ROF=8
Range=2
Projectile=Ray
Warhead=Hit
[Lob]
Damage=1000
ROF=200
Range=9
Speed=16
Projectile=Shell
Warhead=Burst
[Launch]
Damage=1
ROF=200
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
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
[Burst]
CellSpread=1
PercentAtMax=1
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%";

fn rules_with(extra: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(extra));
    Rules::load(&ini, &IniFile::default())
}

fn names() -> Vec<String> {
    KINDS.map(String::from).to_vec()
}

fn field(ranks: bool) -> Sim {
    let rules = rules_with("");
    let names = names();
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 34, 28));
    sim.set_field_timing(vec![0; KINDS.len()]);
    sim.configure_launchers(&names, &rules);
    sim.configure_target_rules(&names, &rules);
    sim.configure_defences(&names, &rules);
    sim.configure_crushing(&names, &rules);
    let mut types = vec![GarrisonType::Ineligible; KINDS.len()];
    types[usize::from(RIFLE)] = GarrisonType::Infantry;
    types[usize::from(OFFICE)] = GarrisonType::Building(2);
    sim.configure_garrisons(types);
    sim.configure_garrison_fire(&names, &rules);
    sim.configure_transports(&names, &rules);
    sim.configure_blasts(&names, &rules);
    if ranks {
        sim.configure_veterancy(&names, &rules);
        assert!(sim.promotes_units());
    }
    sim
}

fn centre(cell: u16) -> Fix {
    Fix::from_int(i32::from(cell)) + Fix::from_raw(128)
}

fn spawn(
    id: u32,
    kind: u16,
    owner: u8,
    at: (u16, u16),
    weapon: Option<WeaponSpec>,
) -> [Command; 2] {
    [
        Command::Spawn {
            kind,
            x: centre(at.0),
            y: centre(at.1),
            loco: if [RIFLE, FITTER].contains(&kind) {
                Loco::Foot
            } else {
                Loco::Track
            },
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon,
        },
        Command::AssignOwner { id, owner },
    ]
}

/// A unit with its own weapon.
fn place(sim: &mut Sim, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
    let id = sim.next_id_peek();
    let rules = rules_with("");
    let ty = rules.techno(KINDS[usize::from(kind)]).unwrap();
    let weapon = (ty.primary.as_deref()).and_then(|w| WeaponSpec::trigger(&rules, w));
    sim.step(&spawn(id, kind, owner, (x, y), weapon));
    id
}

/// An enemy that cannot shoot back.
fn target(sim: &mut Sim, kind: u16, x: u16, y: u16) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&spawn(id, kind, OWNER_ENEMY, (x, y), None));
    id
}

fn site(sim: &mut Sim, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
    let id = sim.next_id_peek();
    sim.step(&[Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner,
        role: Role::Combat,
    }]);
    id
}

fn everyone(sim: &Sim) -> impl Iterator<Item = &Unit> {
    sim.units().iter().chain(sim.contained_units())
}

/// Credits and rank of a unit wherever it is, including indoors.
fn record(sim: &Sim, id: u32) -> (i64, Rank) {
    let u = everyone(sim).find(|u| u.id == id).unwrap();
    (u.experience, sim.rank(u))
}

fn alive(sim: &Sim, id: u32) -> bool {
    everyone(sim).any(|u| u.id == id)
}

/// Every state on the way must load, hash and encode the same.
fn step(sim: &mut Sim, commands: &[Command]) {
    sim.step(commands);
    let bytes = sim.save_bytes().unwrap();
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    *sim = copy;
}

fn run_until(sim: &mut Sim, name: &str, done: impl Fn(&Sim) -> bool) {
    for _ in 0..400 {
        if done(sim) {
            return;
        }
        step(sim, &[]);
    }
    panic!("never happened: {name}");
}

fn attack(id: u32, target: u32) -> Command {
    Command::Attack { id, target }
}

/// Let a waiting gun kill one more victim and return its new record.
fn feed(sim: &mut Sim, shooter: u32, victim: u16, x: u16, y: u16) -> (i64, Rank) {
    let target = target(sim, victim, x, y);
    run_until(sim, "kill", |s| !alive(s, target));
    record(sim, shooter)
}

#[test]
fn kills_add_up_to_veteran_and_then_elite() {
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    assert_eq!(record(&sim, tank), (0, Rookie));
    // Progress past the first threshold counts towards the second.
    for expected in [
        (100, Rookie),
        (200, Veteran),
        (300, Veteran),
        (399, Elite),
        (399, Elite),
    ] {
        assert_eq!(feed(&mut sim, tank, CRATE, 8, 5), expected);
    }
    // A cheaper unit needs less. The same crates are worth twice as much.
    let rifle = place(&mut sim, RIFLE, OWNER_PLAYER, 20, 5);
    assert_eq!(feed(&mut sim, rifle, CRATE, 23, 5), (100, Veteran));
    assert_eq!(feed(&mut sim, rifle, CRATE, 23, 5), (200, Elite));
}

#[test]
fn one_valuable_victim_can_give_both_ranks() {
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    assert_eq!(feed(&mut sim, tank, VAULT, 8, 5), (399, Elite));
}

#[test]
fn thresholds_are_exact_for_a_fractional_ratio_and_a_lower_cap() {
    let mut sim = field(true);
    let load = |sim: &mut Sim, text: &str| {
        sim.configure_veterancy(&names(), &rules_with(text));
        sim.veterancy.clone()
    };
    let t = load(&mut sim, "[General]\nVeteranRatio=1.5\n[Tank]\nCost=101\n");
    let ranks = [151, 152, 303, 304].map(|n| t.rank(TANK, n));
    assert_eq!(ranks, [Rookie, Veteran, Veteran, Elite]);
    assert_eq!(t.limit(TANK), 304);
    let t = load(&mut sim, "[General]\nVeteranRatio=3\n");
    let ranks = [0, 300, 301, 600, 601].map(|n| t.rank(TANK, n));
    assert_eq!(ranks, [Rookie, Rookie, Veteran, Veteran, Elite]);
    let t = load(&mut sim, "[General]\nVeteranCap=1\n");
    assert_eq!((t.limit(TANK), t.rank(TANK, 200)), (200, Veteran));
    // There is no rank above elite.
    let t = load(&mut sim, "[General]\nVeteranCap=9\n");
    assert_eq!((t.limit(TANK), t.rank(TANK, 399)), (399, Elite));
}

#[test]
fn only_other_sides_and_objects_that_score_earn_anything() {
    for (kind, owner, rules, expected) in [
        (CRATE, OWNER_ENEMY, "", 100),
        (CRATE, OWNER_NEUTRAL, "", 100),
        (CRATE, OWNER_PLAYER, "", 0),
        (RELIC, OWNER_ENEMY, "", 0),
        (CRATE, OWNER_ENEMY, "[Crate]\nInsignificant=yes\n", 0),
        (CRATE, OWNER_ENEMY, "[Crate]\nDontScore=yes\n", 0),
    ] {
        let mut sim = field(true);
        sim.configure_veterancy(&names(), &rules_with(rules));
        let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
        let victim = place(&mut sim, kind, owner, 8, 5);
        step(&mut sim, &[attack(tank, victim)]);
        run_until(&mut sim, "loss", |s| !alive(s, victim));
        assert_eq!(record(&sim, tank), (expected, Rookie), "{owner} {rules}");
    }
    // An untrainable killer never earns, however much it destroys.
    let mut sim = field(true);
    let drone = place(&mut sim, DRONE, OWNER_PLAYER, 5, 5);
    assert_eq!(feed(&mut sim, drone, VAULT, 8, 5), (0, Rookie));
    // Enemy structures count like units.
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    let camp = site(&mut sim, OFFICE, OWNER_ENEMY, 8, 5);
    step(&mut sim, &[attack(tank, camp)]);
    run_until(&mut sim, "ruin", |s| s.buildings().is_empty());
    assert_eq!(record(&sim, tank), (100, Rookie));
}

#[test]
fn both_sides_can_be_promoted() {
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_ENEMY, 5, 5);
    let victim = place(&mut sim, VAULT, OWNER_PLAYER, 8, 5);
    run_until(&mut sim, "kill", |s| !alive(s, victim));
    assert_eq!(record(&sim, tank), (399, Elite));
}

/// A shell on its way from a mortar to a crate.
fn shell() -> (Sim, u32, u32) {
    let mut sim = field(true);
    let mortar = place(&mut sim, MORTAR, OWNER_PLAYER, 5, 5);
    let crate_ = target(&mut sim, CRATE, 13, 5);
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    (sim, mortar, crate_)
}

#[test]
fn a_shell_pays_only_while_its_shooter_lives() {
    let (mut sim, mortar, victim) = shell();
    let mut lost = sim.clone();
    let bystander = place(&mut lost, MORTAR, OWNER_PLAYER, 30, 20);
    step(&mut lost, &[Command::Destroy { id: mortar }]);
    run_until(&mut lost, "impact", |s| !alive(s, victim));
    assert_eq!(record(&lost, bystander), (0, Rookie));
    assert_eq!(everyone(&lost).count(), 1);
    run_until(&mut sim, "impact", |s| !alive(s, victim));
    assert_eq!(record(&sim, mortar), (100, Rookie));
}

#[test]
fn a_shell_pays_by_its_hashed_owner() {
    // The origin only describes the shot for drawing and is not hashed.
    let (mut sim, mortar, victim) = shell();
    let hash = sim.state_hash();
    sim.projectiles[0].origin = None;
    assert_eq!(sim.state_hash(), hash);
    let mut sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    run_until(&mut sim, "impact", |s| !alive(s, victim));
    assert_eq!(record(&sim, mortar), (100, Rookie));
}

#[test]
fn a_shell_still_pays_a_soldier_who_has_boarded_since() {
    let (mut sim, mortar, victim) = shell();
    let truck = place(&mut sim, TRUCK, OWNER_PLAYER, 5, 20);
    // Hand the round to a rifle and seat it before the impact.
    let rifle = place(&mut sim, RIFLE, OWNER_PLAYER, 6, 20);
    let round = &mut sim.projectiles[0];
    round.owner = rifle;
    round.origin.as_mut().unwrap().shooter = rifle;
    step(
        &mut sim,
        &[Command::Board {
            id: rifle,
            carrier: truck,
        }],
    );
    run_until(&mut sim, "impact", |s| !alive(s, victim));
    assert_eq!(sim.passengers(truck).len(), 1);
    assert_eq!(record(&sim, rifle), (100, Veteran));
    assert_eq!(record(&sim, mortar), (0, Rookie));
}

#[test]
fn a_blast_credits_everything_it_kills_on_other_sides() {
    let mut sim = field(true);
    let mortar = place(&mut sim, MORTAR, OWNER_PLAYER, 5, 5);
    let around = [
        target(&mut sim, RIFLE, 13, 5),
        target(&mut sim, RIFLE, 13, 6),
        place(&mut sim, CRATE, OWNER_PLAYER, 12, 5),
        place(&mut sim, CRATE, OWNER_NEUTRAL, 13, 4),
    ];
    step(&mut sim, &[attack(mortar, around[0])]);
    run_until(&mut sim, "impact", |s| !alive(s, around[0]));
    assert!(around.iter().all(|&id| !alive(&sim, id)));
    // Two rifles at fifty each and the neutral crate. The friend adds nothing.
    assert_eq!(record(&sim, mortar), (200, Veteran));
}

#[test]
fn an_explosion_on_death_pays_nobody() {
    let rules = rules_with("[Crate]\nExplodes=yes\nDeathWeapon=Lob\n");
    let mut sim = field(true);
    sim.configure_explosions(&names(), &rules);
    let barrel = target(&mut sim, CRATE, 9, 5);
    let beside = target(&mut sim, VAULT, 10, 5);
    // The tank comes last because it opens fire as soon as it has a target.
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    run_until(&mut sim, "shot", |s| !alive(s, barrel));
    assert!(!alive(&sim, beside));
    // It earns the crate it shot, not the vault the crate took with it.
    assert_eq!(record(&sim, tank), (100, Rookie));
}

#[test]
fn a_victim_hit_twice_on_one_tick_is_credited_to_the_lethal_hit() {
    // Neither round kills alone. The second one to land does.
    for (first, second, winner) in [(60, 60, 1), (100, 100, 0), (40, 60, 1), (1000, 1, 0)] {
        let mut sim = field(true);
        let guns = [5, 7].map(|y| place(&mut sim, TANK, OWNER_PLAYER, 5, y));
        for (u, damage) in sim.units.iter_mut().zip([first, second]) {
            u.weapon.as_mut().unwrap().damage = damage;
        }
        let target = target(&mut sim, CRATE, 8, 6);
        let hits = |s: &Sim| {
            let on = |e: &&Event| matches!(e, Event::Impact { target: t, .. } if *t == target);
            s.events().iter().filter(on).count()
        };
        run_until(&mut sim, "hits", |s| hits(s) > 0);
        assert_eq!(hits(&sim), 2);
        assert!(!alive(&sim, target));
        for (i, id) in guns.into_iter().enumerate() {
            let expected = if i == winner { 100 } else { 0 };
            assert_eq!(record(&sim, id).0, expected, "{first} and {second}");
        }
    }
    // The same for two shells arriving together.
    let mut sim = field(true);
    let guns = [5, 7].map(|y| place(&mut sim, MORTAR, OWNER_PLAYER, 5, y));
    let target = target(&mut sim, CRATE, 13, 6);
    run_until(&mut sim, "impact", |s| !alive(s, target));
    assert!(sim.projectiles().is_empty());
    assert_eq!(guns.map(|id| record(&sim, id).0), [100, 0]);
}

#[test]
fn a_soldier_earns_from_a_window_and_keeps_the_rank_outside() {
    let mut sim = field(true);
    let office = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
    let rifle = place(&mut sim, RIFLE, OWNER_PLAYER, 9, 10);
    // Half way to elite before going in.
    assert_eq!(feed(&mut sim, rifle, CRATE, 6, 10), (100, Veteran));
    let enter = Command::EnterBuilding {
        id: rifle,
        building: office,
    };
    step(&mut sim, &[enter]);
    run_until(&mut sim, "entry", |s| !s.occupants(office).is_empty());
    assert_eq!(record(&sim, rifle), (100, Veteran));
    assert_eq!(feed(&mut sim, rifle, RIFLE, 14, 11), (150, Veteran));
    assert_eq!(sim.occupants(office).len(), 1);
    assert_eq!(sim.buildings()[0].experience, 0);
    assert_eq!(feed(&mut sim, rifle, RIFLE, 14, 11), (200, Elite));
    step(&mut sim, &[Command::Evacuate { building: office }]);
    assert!(sim.occupants(office).is_empty());
    assert_eq!(record(&sim, rifle), (200, Elite));
}

#[test]
fn a_gunner_vehicle_earns_instead_of_its_passenger() {
    let mut sim = field(true);
    let van = place(&mut sim, VAN, OWNER_PLAYER, 5, 5);
    let rifle = place(&mut sim, RIFLE, OWNER_PLAYER, 6, 5);
    assert_eq!(feed(&mut sim, rifle, RIFLE, 12, 5).0, 50);
    let board = Command::Board {
        id: rifle,
        carrier: van,
    };
    step(&mut sim, &[board]);
    run_until(&mut sim, "boarding", |s| !s.passengers(van).is_empty());
    let before = record(&sim, van).0;
    let target = target(&mut sim, CRATE, 8, 5);
    run_until(&mut sim, "kill", |s| !alive(s, target));
    let passenger_mode = Event::Fired {
        follow_up: false,
        secondary: false,
        shooter: van,
        target,
        mode: Some(1),
        elite: false,
    };
    assert!(sim.events().contains(&passenger_mode));
    assert_eq!(record(&sim, van).0, before + 100);
    assert_eq!(record(&sim, rifle), (50, Rookie));
    // The passenger brings its own progress back out.
    step(&mut sim, &[Command::Unload { id: van }]);
    run_until(&mut sim, "exit", |s| s.passengers(van).is_empty());
    assert_eq!(record(&sim, rifle), (50, Rookie));
}

#[test]
fn a_launcher_earns_the_kills_of_its_missiles() {
    let mut sim = field(true);
    let rack = place(&mut sim, RACK, OWNER_PLAYER, 5, 5);
    let target = target(&mut sim, VAULT, 14, 5);
    run_until(&mut sim, "launch", |s| !s.projectiles().is_empty());
    assert!(sim.projectiles()[0].launch.is_some());
    assert_eq!(record(&sim, rack), (0, Rookie));
    run_until(&mut sim, "impact", |s| !alive(s, target));
    assert_eq!(record(&sim, rack), (399, Elite));
}

#[test]
fn a_vehicle_earns_the_infantry_it_crushes() {
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    sim.units[0].weapon = None;
    let line: Vec<_> = (7..11).map(|x| target(&mut sim, RIFLE, x, 5)).collect();
    let go = Command::Move {
        id: tank,
        x: centre(14),
        y: centre(5),
    };
    step(&mut sim, &[go]);
    for (n, id) in line.into_iter().enumerate() {
        run_until(&mut sim, "contact", |s| !alive(s, id));
        let earned = 50 * (n as i64 + 1);
        let rank = if earned < 200 { Rookie } else { Veteran };
        assert_eq!(record(&sim, tank), (earned, rank));
    }
}

/// Orders to set up vehicle `id` and to pack up structure `id`.
fn camp(id: u32) -> [Command; 2] {
    let rules = rules_with("");
    let deploy = Command::Deploy {
        id,
        vehicle_kind: MINER,
        building_kind: CAMP,
        building: BuildingSpec {
            w: 2,
            h: 2,
            hp: 100,
            armor: 0,
            power: 0,
            role: Role::Refinery,
            adjacent: 0,
            base_normal: false,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    };
    let pack = Command::Undeploy {
        id,
        building_kind: CAMP,
        vehicle_kind: MINER,
        packing_ticks: 0,
        destination: None,
        vehicle: UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: WeaponSpec::trigger(&rules, "Gun"),
            role: Role::Combat,
        },
    };
    [deploy, pack]
}

fn deployed(sim: &Sim) -> (i64, Rank) {
    let b = &sim.buildings()[0];
    (b.experience, sim.building_rank(b))
}

#[test]
fn a_rank_survives_deploying_and_packing_up() {
    let mut sim = field(true);
    let miner = place(&mut sim, MINER, OWNER_PLAYER, 10, 10);
    feed(&mut sim, miner, CRATE, 13, 10);
    assert_eq!(feed(&mut sim, miner, CRATE, 13, 10), (200, Veteran));
    let [deploy, _] = camp(miner);
    step(&mut sim, &[deploy]);
    assert!(sim.units().is_empty());
    assert_eq!(deployed(&sim), (200, Veteran));
    // The camp has the same gun and carries on from there.
    let target = target(&mut sim, CRATE, 14, 10);
    run_until(&mut sim, "kill", |s| !alive(s, target));
    assert_eq!(deployed(&sim), (300, Veteran));
    let [_, pack] = camp(sim.buildings()[0].id);
    step(&mut sim, &[pack]);
    assert!(sim.buildings().is_empty());
    let id = sim.units()[0].id;
    assert_eq!(record(&sim, id), (300, Veteran));
    assert_eq!(feed(&mut sim, id, CRATE, 13, 10), (399, Elite));
}

#[test]
fn repairs_leave_the_rank_alone() {
    let mut sim = field(true);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    feed(&mut sim, tank, CRATE, 8, 5);
    assert_eq!(feed(&mut sim, tank, CRATE, 8, 5), (200, Veteran));
    let van = place(&mut sim, VAN, OWNER_PLAYER, 6, 5);
    let fitter = place(&mut sim, FITTER, OWNER_PLAYER, 6, 6);
    let board = Command::Board {
        id: fitter,
        carrier: van,
    };
    step(&mut sim, &[board]);
    run_until(&mut sim, "boarding", |s| !s.passengers(van).is_empty());
    sim.units[0].hp = 70;
    step(
        &mut sim,
        &[Command::RepairVehicle {
            id: van,
            target: tank,
        }],
    );
    run_until(&mut sim, "repair", |s| s.units()[0].hp == 100);
    assert_eq!(record(&sim, tank), (200, Veteran));

    // A deployed vehicle is mended as a structure.
    let mut sim = field(true);
    let miner = place(&mut sim, MINER, OWNER_PLAYER, 10, 10);
    feed(&mut sim, miner, CRATE, 13, 10);
    step(&mut sim, &[camp(miner)[0]]);
    let id = sim.buildings()[0].id;
    sim.buildings[0].hp = 50;
    sim.set_credits(1000);
    let spec = Some(RepairSpec {
        cost: 100,
        percent: Decimal::ONE,
        step: 10,
        interval: 1,
    });
    step(&mut sim, &[Command::Repair { id, spec }]);
    run_until(&mut sim, "repair", |s| s.buildings()[0].hp == 100);
    assert_eq!(deployed(&sim), (100, Rookie));
}

/// Everything at once, resumed from the save of every tick.
#[test]
fn a_busy_match_saves_and_resumes_on_every_tick() {
    let mut sim = field(true);
    let office = site(&mut sim, OFFICE, OWNER_NEUTRAL, 10, 10);
    let guard = place(&mut sim, RIFLE, OWNER_PLAYER, 9, 11);
    let truck = place(&mut sim, TRUCK, OWNER_PLAYER, 5, 20);
    let rider = place(&mut sim, RIFLE, OWNER_PLAYER, 6, 20);
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 3, 25);
    let miner = place(&mut sim, MINER, OWNER_PLAYER, 25, 10);
    let mortar = place(&mut sim, MORTAR, OWNER_PLAYER, 25, 22);
    let [deploy, _] = camp(miner);
    let mut saved = sim.save_bytes().unwrap();
    let mut promoted = BTreeSet::new();
    for tick in 0..260u32 {
        let id = sim.next_id_peek();
        let enemy = |kind, x, y| spawn(id, kind, OWNER_ENEMY, (x, y), None).to_vec();
        let commands = match tick {
            0 => vec![
                Command::EnterBuilding {
                    id: guard,
                    building: office,
                },
                Command::Board {
                    id: rider,
                    carrier: truck,
                },
            ],
            10 | 90 | 170 => enemy(CRATE, 14, 11),
            20 | 60 | 100 | 140 => enemy(RIFLE, 3 + tick as u16 / 10, 25),
            30 | 80 | 120 => enemy(CRATE, 28, 10),
            40 | 150 => enemy(CRATE, 33, 21),
            50 => vec![Command::AttackMove {
                id: tank,
                x: centre(30),
                y: centre(25),
            }],
            70 => vec![Command::Unload { id: truck }],
            85 => enemy(CRATE, 3, 15),
            95 => vec![deploy],
            200 => vec![Command::Evacuate { building: office }],
            210 => vec![Command::Destroy { id: mortar }],
            _ => Vec::new(),
        };
        let before: Vec<_> = everyone(&sim).map(|u| (u.id, sim.rank(u))).collect();
        // Each save is a step from the last, so all of them reach the end.
        let mut copy = Sim::from_save_bytes(&saved).unwrap();
        copy.step(&commands);
        sim.step(&commands);
        saved = (sim.save_bytes()).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        assert_eq!(copy.state_hash(), sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), saved, "tick {tick}");
        for (id, rank) in before {
            if alive(&sim, id) && record(&sim, id).1 > rank {
                promoted.insert(id);
            }
        }
    }
    println!("promoted {promoted:?}");
    assert!([guard, rider, tank].iter().all(|id| promoted.contains(id)));
    assert_eq!(sim.building_rank(sim.buildings().last().unwrap()), Veteran);
    assert!(!alive(&sim, mortar));
}

#[test]
fn a_save_on_the_tick_of_a_promotion_keeps_it() {
    let mut sim = field(true);
    let rifle = place(&mut sim, RIFLE, OWNER_PLAYER, 5, 5);
    let target = target(&mut sim, CRATE, 8, 5);
    let mut waited = 0;
    while record(&sim, rifle).1 == Rookie {
        sim.step(&[]);
        waited += 1;
        assert!(waited < 100, "never promoted");
    }
    // The death is still waiting in the event list.
    assert!(sim.events().contains(&Event::Died { id: target }));
    let bytes = sim.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(record(&copy, rifle), (100, Veteran));
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    // Loading does not count the reported kill a second time.
    copy.step(&[]);
    sim.step(&[]);
    assert_eq!(record(&copy, rifle), (100, Veteran));
    assert_eq!(copy.state_hash(), sim.state_hash());
}

#[test]
fn an_older_save_counts_no_kills_and_encodes_the_same_bytes() {
    let scene = |ranks| {
        let mut sim = field(ranks);
        place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
        for y in [4, 5, 6] {
            target(&mut sim, VAULT, 8, y);
        }
        sim
    };
    let mut old = scene(false);
    let bytes = old.save_bytes().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("veterancy") && !text.contains("experience"));
    let mut loaded = Sim::from_save_bytes(&bytes).unwrap();
    assert!(!loaded.promotes_units());
    assert_eq!(loaded.save_bytes().unwrap(), bytes);
    assert_eq!(loaded.state_hash(), old.state_hash());
    let mut current = scene(true);
    assert_ne!(current.state_hash(), old.state_hash());
    for _ in 0..60 {
        for sim in [&mut old, &mut loaded, &mut current] {
            sim.step(&[]);
        }
        assert_eq!(loaded.save_bytes().unwrap(), old.save_bytes().unwrap());
        assert_eq!(loaded.state_hash(), old.state_hash());
        // A rank changes nothing else about the match yet.
        assert_eq!(current.events(), old.events());
        let mut plain = current.clone();
        plain.veterancy = Default::default();
        plain.units[0].experience = 0;
        assert_eq!(plain.save_bytes().unwrap(), old.save_bytes().unwrap());
    }
    assert_eq!(old.units().len(), 1);
    assert_eq!(record(&old, 1), (0, Rookie));
    assert_eq!(record(&current, 1), (399, Elite));
}

#[test]
fn the_table_follows_the_rules_and_rejects_impossible_saves() {
    let mut sim = field(true);
    let table = sim.veterancy.clone();
    assert_eq!(table.trainable, [0, 1, 2, 3, 4, 7, 8, 9, 11, 12, 13].into());
    assert_eq!(table.values.len(), KINDS.len() - 1);
    assert!(!table.values.contains_key(&RELIC));
    assert!(table.unpaid.is_empty());
    let tank = place(&mut sim, TANK, OWNER_PLAYER, 5, 5);
    place(&mut sim, DRONE, OWNER_PLAYER, 5, 6);
    site(&mut sim, OFFICE, OWNER_PLAYER, 20, 20);
    let hash = sim.state_hash();
    let edits: [fn(&mut Sim); 7] = [
        |s| s.veterancy.ratio = Decimal::ONE,
        |s| s.veterancy.cap = 1,
        |s| *s.veterancy.values.get_mut(&TANK).unwrap() += 1,
        |s| {
            s.veterancy.trainable.remove(&RACK);
        },
        |s| s.units[0].experience = 399,
        |s| s.buildings[0].experience = 3981,
        |s| {
            s.veterancy.unpaid.insert(CRATE);
        },
    ];
    for edit in edits {
        let mut changed = sim.clone();
        edit(&mut changed);
        assert_ne!(changed.state_hash(), hash);
        assert!(changed.save_bytes().is_ok());
    }
    let invalid: [fn(&mut Sim); 14] = [
        |s| s.veterancy.ratio = Decimal::ZERO,
        |s| s.veterancy.ratio = Decimal::from_int(1001),
        |s| s.veterancy.cap = 0,
        |s| s.veterancy.cap = 3,
        |s| s.veterancy.trainable.clear(),
        |s| {
            s.veterancy.trainable.insert(RELIC);
        },
        |s| {
            s.veterancy.values.insert(RELIC, 0);
        },
        |s| {
            s.veterancy.values.insert(RELIC, i64::MAX);
        },
        |s| s.units[0].experience = -1,
        |s| {
            s.veterancy.unpaid.insert(RELIC);
        },
        |s| s.units[0].experience = 400,
        // A drone cannot be trained at all.
        |s| s.units[1].experience = 1,
        |s| s.buildings[0].experience = 3982,
        |s| s.veterancy = Veterancy::default(),
    ];
    sim.units[0].experience = 399;
    for (n, edit) in invalid.into_iter().enumerate() {
        let mut changed = sim.clone();
        edit(&mut changed);
        assert!(changed.save_bytes().is_err(), "case {n}");
        let mut bytes = sim.save_bytes().unwrap();
        bytes.truncate(12);
        serde_json::to_writer(&mut bytes, &changed).unwrap();
        assert!(Sim::from_save_bytes(&bytes).is_err(), "case {n}");
    }
    assert_eq!(record(&sim, tank), (399, Elite));

    // Rules that cannot promote anyone leave nothing behind.
    for text in [
        "[General]\nVeteranCap=0\n",
        "[General]\nVeteranRatio=0\n",
        "[General]\nVeteranRatio=-1\n",
        "[General]\nVeteranRatio=5000\n",
    ] {
        sim.configure_veterancy(&names(), &rules_with(text));
        assert!(!sim.promotes_units(), "{text}");
    }
    sim.configure_veterancy(&["Drone".into(), "Office".into()], &rules_with(""));
    assert!(!sim.promotes_units());
    sim.configure_veterancy(&names(), &Default::default());
    assert!(!sim.promotes_units());
}

#[test]
fn a_cheaper_structure_keeps_the_total_its_vehicle_brought() {
    let mut sim = field(true);
    sim.configure_veterancy(&names(), &rules_with("[Camp]\nCost=10\n"));
    let miner = place(&mut sim, MINER, OWNER_PLAYER, 10, 10);
    assert_eq!(feed(&mut sim, miner, CRATE, 13, 10), (100, Rookie));
    step(&mut sim, &[camp(miner)[0]]);
    // The structure is elite at 40, far less than it already has.
    assert_eq!(sim.veterancy.limit(CAMP), 40);
    let id = sim.buildings()[0].id;
    sim.credit_kill(id, CRATE, OWNER_ENEMY);
    assert_eq!(sim.buildings()[0].experience, 100);
    step(&mut sim, &[camp(id)[1]]);
    assert_eq!(record(&sim, sim.units()[0].id), (100, Rookie));
}

#[test]
fn a_match_on_the_old_kernels_cannot_hold_ranks() {
    let mut old = Sim::new_with_legacy_kernels(42);
    old.configure_veterancy(&names(), &rules_with(""));
    assert!(old.promotes_units());
    assert!(old.save_bytes().is_err());
}

#[test]
fn packing_into_a_cheaper_vehicle_stays_within_its_limit() {
    let mut sim = field(true);
    let miner = place(&mut sim, MINER, OWNER_PLAYER, 10, 10);
    step(&mut sim, &[camp(miner)[0]]);
    // A hand-edited structure can hold as much as the dearest vehicle.
    sim.buildings[0].experience = 3981;
    let [_, pack] = camp(sim.buildings()[0].id);
    step(&mut sim, &[pack]);
    let id = sim.units()[0].id;
    assert_eq!(record(&sim, id), (399, Elite));
}
