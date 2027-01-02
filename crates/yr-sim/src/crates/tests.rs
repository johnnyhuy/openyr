use super::*;
use crate::{ai::SkirmishAi, Command, GarrisonType, Role, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};
use yr_formats::IniFile;

mod bonuses;
mod gifts;
mod saves;

const KINDS: [&str; 23] = [
    "Tank", "Mortar", "Rocket", "Rifle", "Fort", "Shelter", "Office", "Singer", "Prism", "Bomb",
    "Hauler", "Home", "Yard", "Mill", "Dummy", "Boat", "Skiff", "Pup", "Plane", "Ashes", "Depot",
    "Mage", "Once",
];
const TANK: u16 = 0;
const MORTAR: u16 = 1;
const ROCKET: u16 = 2;
const RIFLE: u16 = 3;
const FORT: u16 = 4;
const SHELTER: u16 = 5;
const OFFICE: u16 = 6;
const SINGER: u16 = 7;
const PRISM: u16 = 8;
const BOMB: u16 = 9;
const HAULER: u16 = 10;
const HOME: u16 = 11;
const YARD: u16 = 12;
const MILL: u16 = 13;
const DUMMY: u16 = 14;
const BOAT: u16 = 15;
const SKIFF: u16 = 16;
const PUP: u16 = 17;
const PLANE: u16 = 18;
const ASHES: u16 = 19;
const DEPOT: u16 = 20;
const MAGE: u16 = 21;
const ONCE: u16 = 22;
const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
const YARD_SPEC: BuildingSpec = BuildingSpec {
    w: 2,
    h: 2,
    hp: 1000,
    armor: 0,
    power: 0,
    role: Role::ConstructionYard,
    base_normal: true,
    adjacent: 2,
    water_bound: false,
    free_unit: None,
    slaves: None,
};
/// Where a crate waits that no test walks onto.
const AWAY: (u16, u16) = (0, 0);

/// The names and numbers here are this test's own.
const RULES: &str = "\
[General]\nVeteranRatio=2.0\nVeteranCap=2\nVeteranCombat=2.0\nVeteranArmor=2.0\n\
VeteranSpeed=2.0\nVeteranROF=1.0\nBaseUnit=Home\nHarvesterUnit=Hauler\nRepairStep=5\n\
URepairRate=.01\nRepairPercent=20%\n\
[AI]\nBuildRefinery=Mill\n\
[Radiation]\nRadDurationMultiple=1\nRadApplicationDelay=4\nRadLevelMax=100\nRadLevelDelay=10\n\
RadLightDelay=20\nRadLevelFactor=.5\nRadLightFactor=.2\nRadTintFactor=.8\nRadColor=1,2,3\n\
RadSiteWarhead=Dust\n\
[Dust]\nRadiation=yes\nVerses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%\n\
[CombatDamage]\nBunkerDamageMultiplier=2.0\nBunkerROFMultiplier=1.0\n\
BunkerWeaponRangeBonus=1\nOpenToppedDamageMultiplier=2.0\nOpenToppedRangeBonus=1\n\
OccupyDamageMultiplier=1.0\nOccupyWeaponRange=6\nTestType=Package\nTestDamage=10\n\
TestWarhead=Hit\n\
[InfantryTypes]\n0=Rifle\n1=Pup\n2=Ashes\n3=Mage\n4=Once\n\
[VehicleTypes]\n0=Tank\n1=Mortar\n2=Rocket\n3=Fort\n4=Singer\n5=Prism\n6=Bomb\n7=Hauler\n\
8=Home\n9=Dummy\n10=Boat\n11=Skiff\n\
[AircraftTypes]\n0=Package\n1=Plane\n\
[BuildingTypes]\n0=Shelter\n1=Office\n2=Yard\n3=Mill\n4=Depot\n\
[Tank]\nCost=100\nTurret=yes\nPrimary=Gun\nCrateGoodie=yes\nVeteranAbilities=FIREPOWER,STRONGER,FASTER\n\
[Mortar]\nCost=100\nPrimary=Lob\n\
[Rocket]\nCost=100\nPrimary=Launch\nSpawns=Package\nCrateGoodie=yes\n\
[Rifle]\nCost=100\nSize=1\nOccupier=yes\nPrimary=Gun\n\
[Pup]\nCost=100\nSize=1\nPrimary=Teeth\n\
[Ashes]\nCost=100\nSize=1\nPrimary=Gun\nSecondary=Ground\nDeployer=yes\nDeployFire=yes\n\
[Mage]\nCost=100\nSize=1\nPrimary=Grip\nSecondary=Wave\nDeployer=yes\nDeployFire=yes\n\
UndeployDelay=6\n\
[Once]\nCost=100\nSize=1\nPrimary=Gun\nSecondary=Single\nDeployer=yes\nDeployFire=yes\n\
UndeployDelay=6\n\
[Fort]\nCost=100\nPassengers=3\nSizeLimit=2\nOpenTopped=yes\n\
[Singer]\nCost=100\nPrimary=Song\n\
[Prism]\nCost=100\nPrimary=Comet\n\
[Bomb]\nCost=100\nPrimary=Charge\n\
[Hauler]\nCost=100\nTrainable=no\nHarvester=yes\nCrateGoodie=yes\n\
[Home]\nCost=100\nDeploysInto=Yard\nCrateGoodie=yes\n\
[Dummy]\nCost=100\n\
[Boat]\nCost=100\nNaval=yes\nPrimary=Gun\n\
[Skiff]\nCost=100\nSpeedType=Hover\n\
[Package]\nMissileSpawn=yes\nSpeed=32\n\
[Plane]\nCost=100\n\
[Shelter]\nBunker=yes\nNumberOfDocks=1\n\
[Office]\nCanBeOccupied=yes\nCanOccupyFire=yes\n\
[Yard]\nFactory=BuildingType\nUndeploysInto=Home\n\
[Mill]\nRefinery=yes\n\
[Depot]\nUnitRepair=yes\nNumberOfDocks=1\n\
[Gun]\nDamage=10\nROF=500\nRange=6\nProjectile=Ray\nWarhead=Hit\n\
[Lob]\nDamage=10\nROF=500\nRange=9\nSpeed=60\nProjectile=Shell\nWarhead=Burst\n\
[Launch]\nDamage=1\nROF=500\nRange=12\nProjectile=Ray\nSpawner=yes\nWarhead=Hit\n\
[Song]\nDamage=1\nAmbientDamage=10\nROF=500\nRange=6\nProjectile=Ray\nWarhead=Hit\nIsSonic=yes\n\
[Comet]\nDamage=10\nROF=500\nRange=6\nProjectile=Glass\nWarhead=Hit\n\
[Shard]\nDamage=10\nROF=500\nRange=3\nProjectile=Ray\nWarhead=Hit\n\
[Charge]\nDamage=10\nROF=500\nRange=1.5\nProjectile=Ray\nWarhead=Burst\nSuicide=yes\n\
[Teeth]\nDamage=10\nROF=500\nRange=1.5\nProjectile=Hop\nSpeed=30\nWarhead=Bite\nLimboLaunch=yes\n\
[Ground]\nDamage=10\nROF=500\nRange=3\nSpeed=1\nProjectile=Ray\nWarhead=Burst\nAreaFire=yes\n\
FireOnce=no\nRadLevel=1\n\
[Wave]\nDamage=10\nROF=500\nRange=3\nSpeed=1\nProjectile=Ray\nWarhead=Mind\nAreaFire=yes\n\
[Single]\nDamage=10\nROF=500\nRange=3\nSpeed=1\nProjectile=Ray\nWarhead=Burst\nAreaFire=yes\n\
FireOnce=yes\nRadLevel=1\n\
[Grip]\nDamage=1\nROF=500\nRange=3\nProjectile=Ray\nWarhead=Hold\n\
[Ray]\nInviso=yes\n[Shell]\nImage=SHELL\n[Hop]\nROT=8\n\
[Glass]\nInviso=yes\nShrapnelWeapon=Shard\nShrapnelCount=1\n\
[Hit]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Burst]\nCellSpread=1\nPercentAtMax=1\n\
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Mind]\nPsychicDamage=yes\nCellSpread=1\nPercentAtMax=1\n\
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Hold]\nMindControl=yes\nVerses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,100%\n\
[Bite]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[CrateRules]\nCrateMinimum=1\nCrateMaximum=255\nCrateRadius=3.0\nCrateRegen=100\nFreeMCV=yes\n\
UnitCrateType=none\n\
[MultiplayerDialogSettings]\nBases=yes\nCrates=yes\n\
[Powerups]\n";

const ART: &str = "[Ashes]\nSequence=Pose\n[Mage]\nSequence=Pose\n[Once]\nSequence=Pose\n\
[Pose]\nDeploy=0,3,0\nDeployed=3,2,0\nUndeploy=5,2,0\n";

/// The eight kinds that do something, with easy factors.
const ALL: &str =
    "Armor=1,A,yes,5.0\nFirepower=1,F,yes,3.0\nHealBase=1,H,yes\nMoney=1,M,yes,2000\n\
Reveal=1,R,yes\nSpeed=1,S,yes,1.5\nVeteran=1,V,yes,1\nUnit=1,<none>,no\n";

fn names() -> Vec<String> {
    KINDS.map(String::from).to_vec()
}

fn load(powerups: &str, changes: &str) -> Rules {
    let mut ini = IniFile::parse(&format!("{RULES}{powerups}"));
    ini.merge_from(&IniFile::parse(changes));
    Rules::load(&ini, &IniFile::parse(ART))
}

fn loco(kind: u16) -> Loco {
    match kind {
        RIFLE | PUP | ASHES | MAGE | ONCE => Loco::Foot,
        BOAT => Loco::Ship,
        SKIFF => Loco::Hover,
        PLANE => Loco::Fly,
        _ => Loco::Track,
    }
}

fn spec(rules: &Rules, kind: u16) -> UnitSpec {
    let t = rules.techno(KINDS[usize::from(kind)]).unwrap();
    UnitSpec {
        loco: loco(kind),
        speed: Fix::from_raw(32),
        hp: 1000,
        armor: 0,
        weapon: (t.primary.as_deref()).and_then(|w| WeaponSpec::trigger(rules, w)),
        role: if kind == HAULER {
            Role::Harvester
        } else {
            Role::Combat
        },
    }
}

fn setup(rules: &Rules) -> CrateSetup {
    let home = CrateHome {
        base: Some(HOME),
        miner: Some(HAULER),
        yard: Some((YARD, YARD_SPEC)),
    };
    CrateSetup {
        area: None,
        homes: [(P, home), (E, home)].into(),
        specs: [TANK, ROCKET, HAULER, HOME]
            .map(|k| (k, spec(rules, k)))
            .into(),
    }
}

struct World {
    sim: Sim,
    rules: Rules,
}

impl World {
    /// Every rule a crate can meet, and one crate that lies out of the way.
    fn new(powerups: &str, changes: &str) -> Self {
        let mut world = Self::bare(powerups, changes);
        world.put_away();
        world
    }

    fn bare(powerups: &str, changes: &str) -> Self {
        Self::bare_with(powerups, changes, true)
    }

    /// A match where crates were never configured at all.
    fn bare_without_crates(powerups: &str, changes: &str) -> Self {
        Self::bare_with(powerups, changes, false)
    }

    fn bare_with(powerups: &str, changes: &str, crates: bool) -> Self {
        let rules = load(powerups, changes);
        let names = names();
        let mut sim = Sim::new(42);
        let mut grid = TerrainGrid::new(0, 0, 40, 30);
        for y in 20..30 {
            for x in 0..40 {
                grid.cell_mut(x, y).unwrap().ground = Ground::Water;
            }
        }
        sim.set_terrain(grid);
        sim.set_field_timing(vec![0; KINDS.len()]);
        sim.configure_launchers(&names, &rules);
        sim.configure_target_rules(&names, &rules);
        sim.configure_turrets(&names, &rules);
        let mut types = vec![GarrisonType::Ineligible; KINDS.len()];
        types[usize::from(RIFLE)] = GarrisonType::Infantry;
        types[usize::from(OFFICE)] = GarrisonType::Building(2);
        sim.configure_garrisons(types);
        sim.configure_garrison_fire(&names, &rules);
        sim.configure_transports(&names, &rules);
        sim.configure_veterancy(&names, &rules);
        sim.configure_rank_bonuses(&names, &rules);
        sim.configure_blasts(&names, &rules);
        sim.configure_support(&names, &rules);
        sim.configure_depots(&names, &rules);
        sim.configure_naval(&names, &rules);
        sim.configure_parasites(&names, &rules);
        sim.configure_mind_control(&names, &rules);
        sim.configure_open_topped(&names, &rules);
        sim.configure_tank_bunkers(&names, &rules);
        sim.configure_split_shots(&names, &rules);
        sim.configure_suicides(&names, &rules);
        sim.configure_radiation(&names, &rules);
        sim.enable_exploration(vec![8; KINDS.len()]);
        if crates {
            sim.configure_crates(&names, &rules, setup(&rules));
        }
        Self { sim, rules }
    }

    fn put_away(&mut self) {
        self.sim.crates.live = vec![Crate {
            cell: AWAY,
            left: 100_000,
        }];
    }

    /// Every state on the way must load, hash and go on the same.
    fn step(&mut self, commands: &[Command]) -> Vec<Event> {
        let bytes = self.sim.save_bytes().unwrap();
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), self.sim.state_hash());
        copy.step(commands);
        self.sim.step(commands);
        assert_eq!(copy.state_hash(), self.sim.state_hash());
        assert_eq!(copy.save_bytes().unwrap(), self.sim.save_bytes().unwrap());
        self.sim.drain_events()
    }

    /// The same without the saves, for what only leads up to a test.
    fn quiet(&mut self, ticks: u32) {
        (0..ticks).for_each(|_| self.sim.step(&[]));
        self.sim.drain_events();
    }

    fn run(&mut self, ticks: u32) -> Vec<Event> {
        (0..ticks).flat_map(|_| self.step(&[])).collect()
    }

    fn unit(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let spec = spec(&self.rules, kind);
        self.sim.spawn_owned(kind, &spec, (x, y), owner)
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let id = self.sim.next_id_peek();
        self.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner,
            role: match kind {
                YARD => Role::ConstructionYard,
                MILL => Role::Refinery,
                _ => Role::Combat,
            },
        }]);
        id
    }

    fn get(&self, id: u32) -> &Unit {
        (self.sim.units.iter())
            .chain(self.sim.contained_units())
            .find(|u| u.id == id)
            .unwrap()
    }

    fn get_mut(&mut self, id: u32) -> &mut Unit {
        (self.sim.units.iter_mut())
            .chain(self.sim.garrisons.inside.values_mut().flatten())
            .chain(self.sim.transports.inside.values_mut().flatten())
            .find(|u| u.id == id)
            .unwrap()
    }

    /// Lay a crate under this unit and let it open.
    fn open(&mut self, id: u32) -> Powerup {
        let u = self.get(id);
        let cell = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
        self.sim.crates.live[0].cell = cell;
        self.sim.step(&[]);
        let events = self.sim.drain_events();
        self.put_away();
        let [got] = opened(&events)[..] else {
            panic!("one crate opens");
        };
        got
    }
}

fn opened(events: &[Event]) -> Vec<Powerup> {
    (events.iter())
        .filter_map(|e| match e {
            Event::CrateOpened { powerup, .. } => Some(*powerup),
            _ => None,
        })
        .collect()
}

fn computer(sim: &mut Sim) {
    sim.set_ai(Some(SkirmishAi::new(E, P, Vec::new())));
}

#[test]
fn crates_fill_exactly_the_open_flat_cells_in_play() {
    let mut w = World::bare(ALL, "[CrateRules]\nCrateMinimum=255\n");
    // A small island of land and water, so that every cell can be listed.
    let mut grid = TerrainGrid::new(0, 0, 8, 6);
    let edit = |g: &mut TerrainGrid, x, y, f: fn(&mut crate::terrain::Cell)| {
        f(g.cell_mut(x, y).unwrap());
    };
    (0..8).for_each(|x| edit(&mut grid, x, 5, |c| c.ground = Ground::Water));
    edit(&mut grid, 0, 0, |c| c.ground = Ground::Cliff);
    edit(&mut grid, 1, 0, |c| c.ramp = 3);
    grid.set_resource(2, 0, Overlay::Ore, 5);
    grid.set_overlay(3, 0, Overlay::Wall);
    grid.set_overlay(4, 0, Overlay::Other);
    w.sim.exploration = None;
    w.sim.set_terrain(grid);
    w.sim.crates.table.as_mut().unwrap().area = Some([-3, 6, 1, 11]);
    w.unit(DUMMY, P, 2, 2);
    w.unit(BOAT, E, 6, 5);
    w.building(OFFICE, P, 4, 2);
    let taken = [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (2, 2), (6, 5)];
    let built = |x, y| (4..6).contains(&x) && (2..4).contains(&y);
    let expected: BTreeSet<(u16, u16)> = (0..6)
        .flat_map(|y| (0..8).map(move |x| (x, y)))
        .filter(|&(x, y)| !taken.contains(&(x, y)) && !built(x, y))
        .filter(|&(x, y)| {
            let (x, y) = (i32::from(x), i32::from(y));
            (-3..=6).contains(&(x - y)) && (1..=11).contains(&(x + y))
        })
        .collect();
    // Crates from the first tick that the building has pushed away stay gone.
    w.run(16);
    let lying: BTreeSet<_> = w.sim.crates().map(|(cell, _)| cell).collect();
    assert_eq!(lying, expected);
    assert!(w.sim.crates().all(|((_, y), water)| water == (y == 5)));
}

#[test]
fn absent_crate_rules_use_their_documented_defaults() {
    // ModEnc's CrateRules table: CrateMinimum 1, CrateMaximum 255,
    // CrateRadius 2.5 cells (640 leptons), CrateRegen 10 minutes.
    let mut rules = load(ALL, "");
    rules.crates.minimum = None;
    rules.crates.maximum = None;
    rules.crates.radius = None;
    rules.crates.regen = None;
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 40, 30));
    sim.configure_crates(&names(), &rules, setup(&rules));
    assert!(sim.drops_crates(), "CrateMinimum defaults to 1");
    let table = sim.crates.table.as_ref().expect("crate table");
    assert_eq!(table.count, 1);
    assert_eq!(table.radius, 640);
    assert_eq!(table.lasts, [4500, 18000]);
    let mut high = load(ALL, "");
    high.crates.minimum = Some(999);
    high.crates.maximum = None;
    let mut capped = Sim::new(42);
    capped.set_terrain(TerrainGrid::new(0, 0, 40, 30));
    capped.configure_crates(&names(), &high, setup(&high));
    assert_eq!(capped.crates.table.as_ref().unwrap().count, 255);
}

#[test]
fn the_first_crates_come_at_once_and_never_more_than_the_rules_allow() {
    for (minimum, maximum, count) in [(1, 255, 1), (7, 255, 7), (7, 3, 3), (900, 999, 255)] {
        let keys = format!("[CrateRules]\nCrateMinimum={minimum}\nCrateMaximum={maximum}\n");
        let mut w = World::bare(ALL, &keys);
        w.step(&[]);
        assert_eq!(w.sim.crates().count(), count);
        w.run(20);
        assert_eq!(w.sim.crates().count(), count);
    }
    for off in ["CrateMinimum=0", "CrateMaximum=0"] {
        let w = World::bare(ALL, &format!("[CrateRules]\n{off}\n"));
        assert!(!w.sim.drops_crates());
    }
    assert!(!World::bare("Money=0,M,yes,5\n", "").sim.drops_crates());
    assert!(!World::bare("", "").sim.drops_crates());
}

#[test]
fn a_crate_nobody_finds_moves_on_within_half_and_twice_the_average() {
    // A tenth of a minute is 90 ticks.
    let mut w = World::bare(ALL, "[CrateRules]\nCrateRegen=.1\n");
    w.step(&[]);
    let mut stays = Vec::new();
    let (mut at, mut since) = (w.sim.crates().next().unwrap(), w.sim.tick());
    for _ in 0..3000 {
        w.sim.step(&[]);
        let found = w.sim.crates().next().expect("the next one comes at once");
        if found != at {
            stays.push(w.sim.tick() - since);
            (at, since) = (found, w.sim.tick());
        }
    }
    assert!(stays.len() > 15, "{stays:?}");
    assert!(stays.iter().all(|t| (45..=180).contains(t)), "{stays:?}");
    assert!(stays.iter().any(|t| *t < 75) && stays.iter().any(|t| *t > 150));
    assert!(opened(&w.sim.drain_events()).is_empty());
    // Without an average a crate waits for somebody.
    let mut w = World::bare(ALL, "[CrateRules]\nCrateRegen=0\n");
    w.step(&[]);
    let first = w.sim.crates().next();
    (0..4000).for_each(|_| w.sim.step(&[]));
    assert_eq!(w.sim.crates().next(), first);
}

#[test]
fn whatever_drives_walks_or_sails_onto_a_crate_opens_it() {
    let open = |kind: u16, owner: u8, y: u16| {
        let mut w = World::new("Money=1,M,yes,2000\n", "");
        computer(&mut w.sim);
        let id = w.unit(kind, owner, 5, y);
        let before = w.sim.credits_of(owner);
        w.sim.crates.live[0].cell = (8, y);
        // It passes through and does not stop.
        let mut events = w.step(&[Command::Move {
            id,
            x: Fix::from_int(12),
            y: Fix::from_int(y.into()) + Fix::from_raw(128),
        }]);
        events.extend(w.run(120));
        let found = opened(&events);
        assert!(found.len() <= 1);
        assert_eq!(w.sim.crates().count(), 1);
        assert_eq!(w.sim.credits_of(owner) >= before + 2000, !found.is_empty());
        !found.is_empty()
    };
    for (kind, owner, y) in [
        (TANK, P, 5),
        (RIFLE, P, 5),
        (HAULER, P, 5),
        (SKIFF, P, 5),
        (SKIFF, P, 25),
        (BOAT, P, 25),
        (TANK, E, 5),
        (HAULER, E, 5),
    ] {
        assert!(
            open(kind, owner, y),
            "{} of {owner}",
            KINDS[usize::from(kind)]
        );
    }
    assert!(
        !open(TANK, OWNER_NEUTRAL, 5),
        "nobody plays the neutral side"
    );
    assert!(!open(PLANE, P, 5), "a plane flies over it");
}

#[test]
fn a_dead_unit_finds_nothing_and_two_arrivals_open_one_crate() {
    let mut w = World::new("Money=1,M,yes,2000\n", "");
    let first = w.unit(RIFLE, P, 5, 5);
    let second = w.unit(RIFLE, E, 5, 5);
    w.sim.crates.live[0].cell = (5, 5);
    let events = w.step(&[]);
    assert_eq!(opened(&events), [Powerup::Money]);
    assert!(w.sim.credits_of(P) >= 2000 && w.sim.credits_of(E) == 0);
    w.get_mut(first).hp = 0;
    w.get_mut(second).hp = 0;
    assert_eq!(w.sim.finder((5, 5)), None);
}

#[test]
fn building_on_a_crate_removes_it_without_a_prize() {
    let mut w = World::new(ALL, "");
    w.sim.crates.live[0].cell = (11, 11);
    let id = w.sim.next_id_peek();
    let events = w.step(&[Command::PlaceBuilding {
        kind: OFFICE,
        x: 10,
        y: 10,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: P,
        role: Role::Combat,
    }]);
    assert!(w.sim.buildings().iter().any(|b| b.id == id));
    assert!(opened(&events).is_empty());
    let (cell, _) = w.sim.crates().next().expect("another one lies elsewhere");
    assert_ne!(cell, (11, 11));
}

#[test]
fn shots_do_not_destroy_a_crate() {
    let mut w = World::new(ALL, "");
    w.sim.enable_ground_fire();
    let gun = w.unit(MORTAR, P, 5, 5);
    w.sim.crates.live[0].cell = (9, 5);
    let mut events = w.step(&[Command::AttackGround {
        id: gun,
        x: Fix::from_int(9) + Fix::from_raw(128),
        y: Fix::from_int(5) + Fix::from_raw(128),
    }]);
    events.extend(w.run(60));
    let landed = |e: &Event| matches!(e, Event::Impact { target: 0, .. });
    assert!(events.iter().any(landed), "the shell came down");
    assert_eq!(w.sim.crates().next(), Some(((9, 5), false)));
}
