use super::*;
use crate::{
    terrain::Loco, BuildingSpec, Command, EngineerAction, Factory, Fix, GarrisonType, Harvest,
    Power, Product, RepairSpec, Role, TerrainGrid, UnitSpec, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Decimal;

const KINDS: [&str; 23] = [
    "Tank", "Vault", "Man", "Truck", "Mortar", "House", "Works", "Yard", "Mill", "Tower", "Bug",
    "Fitter", "Relic", "Rocket", "Sapper", "Pad", "Plane", "Flak", "Van", "Camp", "Plain", "Hut",
    "Miner",
];
const TANK: u16 = 0;
const VAULT: u16 = 1;
const MAN: u16 = 2;
const TRUCK: u16 = 3;
const MORTAR: u16 = 4;
const HOUSE: u16 = 5;
const WORKS: u16 = 6;
const YARD: u16 = 7;
const MILL: u16 = 8;
const TOWER: u16 = 9;
const BUG: u16 = 10;
const FITTER: u16 = 11;
const RELIC: u16 = 12;
const ROCKET: u16 = 13;
const SAPPER: u16 = 14;
const PAD: u16 = 15;
const PLANE: u16 = 16;
const FLAK: u16 = 17;
const VAN: u16 = 18;
const CAMP: u16 = 19;
const PLAIN: u16 = 20;
const HUT: u16 = 21;
const MINER: u16 = 22;
const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
const N: u8 = OWNER_NEUTRAL;

/// The names, prices and weapons here are this test's own.
const RULES: &str = "\
[General]\nFlightLevel=800\nReloadRate=.3\nPadAircraft=Plane\n\
[InfantryTypes]\n0=Man\n1=Fitter\n2=Sapper\n\
[VehicleTypes]\n0=Tank\n1=Vault\n2=Truck\n3=Mortar\n4=Bug\n5=Relic\n6=Flak\n7=Van\n8=Plain\n9=Miner\n\
[AircraftTypes]\n0=Rocket\n1=Plane\n\
[BuildingTypes]\n0=House\n1=Works\n2=Yard\n3=Mill\n4=Tower\n5=Pad\n6=Camp\n7=Hut\n\
[Tank]\nCost=100\nCrusher=yes\nPrimary=Gun\n\
[Vault]\nCost=1000\nSoylent=400\n\
[Man]\nCost=7\nSize=1\nCrushable=yes\nOccupier=yes\n\
[Truck]\nCost=30\nPassengers=3\nSizeLimit=1\n\
[Mortar]\nCost=40\nPrimary=Lob\n\
[House]\nCost=60\nCanBeOccupied=yes\n\
[Works]\nCost=70\nCapturable=yes\n\
[Yard]\nCost=80\n[Mill]\nCost=90\nGrinding=yes\n\
[Tower]\nCost=11\nSuperWeapon=Ward\n\
[Bug]\nCost=12\nPrimary=Jump\nParasiteable=no\nSize=2\n\
[Fitter]\nCost=13\nEngineer=yes\n\
[Relic]\nCost=14\nInsignificant=yes\n\
[Rocket]\nCost=15\nDontScore=yes\n\
[Sapper]\nCost=16\nC4=yes\nPrimary=Pip\n\
[Pad]\nCost=17\nFactory=AircraftType\nHelipad=yes\nNumberOfDocks=4\n\
[Plane]\nCost=18\nSpeed=14\nROT=3\nAmmo=1\nDock=Pad\nAirportBound=yes\nFighter=yes\n\
Landable=yes\nPrimary=Gun\n\
[Flak]\nCost=19\nPrimary=Skyward\n\
[Van]\nCost=20\nDeploysInto=Camp\n\
[Camp]\nCost=21\nUndeploysInto=Van\n\
[Plain]\n\
[Hut]\nCost=22\n\
[Miner]\nCost=24\n\
[SuperWeaponTypes]\n0=Ward\n\
[Ward]\nType=IronCurtain\nRechargeTime=.005\nIsPowered=false\nRange=1.4\n\
[CombatDamage]\nIronCurtainDuration=30\nC4Delay=.03\nC4Warhead=Hit\n\
[Gun]\nDamage=5000\nROF=8\nRange=6\nProjectile=Ray\nWarhead=Hit\n\
[Pip]\nDamage=1\nROF=8\nRange=1.5\nProjectile=Ray\nWarhead=Hit\n\
[Lob]\nDamage=5000\nROF=200\nRange=9\nSpeed=16\nProjectile=Shell\nWarhead=Hit\n\
[Skyward]\nDamage=5000\nROF=8\nRange=8\nSpeed=100\nProjectile=Skyshell\nWarhead=Hit\n\
[Jump]\nDamage=90\nROF=9\nRange=1.8\nProjectile=Hop\nSpeed=30\nWarhead=Worm\nLimboLaunch=yes\n\
[Ray]\nInviso=yes\n[Shell]\nImage=SHELL\n[Skyshell]\nAA=yes\nAG=no\n[Hop]\nROT=8\n\
[Hit]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Worm]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

const ART: &str = "[Pad]\nFoundation=3x2\nDockingOffset0=0,-128,0\nDockingOffset1=0,128,0\n";

fn kinds() -> Vec<String> {
    KINDS.map(String::from).to_vec()
}

fn rules_with(extra: &str) -> Rules {
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse(extra));
    Rules::load(&ini, &IniFile::parse(ART))
}

fn centre(c: u16) -> Fix {
    Fix::from_int(i32::from(c)) + Fix::from_raw(128)
}

const TANK_SPEC: UnitSpec = UnitSpec {
    loco: Loco::Track,
    speed: Fix::from_raw(64),
    hp: 100,
    armor: 0,
    weapon: None,
    role: Role::Combat,
};

const HUT_SPEC: BuildingSpec = BuildingSpec {
    w: 2,
    h: 2,
    hp: 500,
    armor: 0,
    power: 0,
    role: Role::Combat,
    adjacent: 8,
    base_normal: true,
    free_unit: None,
    slaves: None,
    water_bound: false,
};

struct World {
    sim: Sim,
    rules: Rules,
}

impl World {
    fn new() -> Self {
        let mut w = Self::uncounted();
        w.sim.configure_scores(&kinds(), &w.rules);
        w
    }

    fn uncounted() -> Self {
        let rules = rules_with("");
        let kinds = kinds();
        let mut sim = Sim::new(9);
        sim.set_terrain(TerrainGrid::new(0, 0, 60, 60));
        sim.set_field_timing(vec![0; KINDS.len()]);
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_engineers(&kinds, &rules);
        sim.configure_transports(&kinds, &rules);
        sim.configure_support(&kinds, &rules);
        sim.configure_crushing(&kinds, &rules);
        sim.configure_demolitions(&kinds, &rules);
        sim.configure_powers(&kinds, &rules, true);
        sim.configure_parasites(&kinds, &rules);
        sim.configure_air(&kinds, &rules);
        let mut types = vec![GarrisonType::Ineligible; KINDS.len()];
        types[usize::from(MAN)] = GarrisonType::Infantry;
        types[usize::from(HOUSE)] = GarrisonType::Building(5);
        sim.configure_garrisons(types);
        sim.set_credits_of(P, 10_000);
        sim.set_credits_of(E, 10_000);
        Self { sim, rules }
    }

    /// Both copies of the match must go on alike from a save on any tick.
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

    fn until(&mut self, what: &str, done: impl Fn(&Sim) -> bool) {
        for _ in 0..400 {
            if done(&self.sim) {
                return;
            }
            self.step(&[]);
        }
        panic!("never happened: {what}");
    }

    fn gone(&mut self, id: u32) {
        self.until("loss", |s| !there(s, id));
    }

    fn unit(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        self.armed(kind, owner, x, y, true)
    }

    fn armed(&mut self, kind: u16, owner: u8, x: u16, y: u16, armed: bool) -> u32 {
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let weapon = (t.primary.as_deref().filter(|_| armed))
            .and_then(|w| WeaponSpec::trigger(&self.rules, w));
        let loco = match t.kind {
            TechnoKind::Infantry => Loco::Foot,
            _ => Loco::Track,
        };
        let spec = UnitSpec {
            loco,
            weapon,
            ..TANK_SPEC
        };
        self.sim.spawn_owned(kind, &spec, (x, y), owner)
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let id = self.sim.next_id_peek();
        let (w, h, role) = match kind {
            WORKS => (3, 3, Role::WarFactory),
            YARD => (3, 3, Role::ConstructionYard),
            PAD => (3, 2, Role::Airfield),
            _ => (2, 2, Role::Combat),
        };
        self.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w,
            h,
            hp: 500,
            armor: 0,
            power: 0,
            owner,
            role,
        }]);
        id
    }

    fn attack(&mut self, id: u32, target: u32) {
        self.step(&[Command::Attack { id, target }]);
    }

    fn of(&self, side: u8) -> Tally {
        self.sim.tally(side).unwrap()
    }

    fn produce(&mut self, factory: Factory, kind: u16, product: Product, cost: i64) {
        self.step(&[Command::Produce {
            factory,
            kind,
            product,
            cost,
            ticks: 4,
        }]);
    }
}

fn there(sim: &Sim, id: u32) -> bool {
    sim.ground_unit(id).is_some()
        || sim.buildings().iter().any(|b| b.id == id)
        || sim.contained_units().any(|u| u.id == id)
}

fn n(units: u32, buildings: u32) -> Count {
    Count { units, buildings }
}

#[test]
fn only_what_a_factory_or_yard_finished_was_built() {
    let mut w = World::new();
    w.building(WORKS, P, 5, 5);
    w.building(YARD, P, 12, 5);
    w.building(WORKS, E, 40, 40);
    w.unit(TANK, P, 30, 5);
    assert_eq!(w.of(P), Tally::default());
    w.produce(Factory::Vehicle, TANK, Product::Unit(TANK_SPEC), 100);
    w.until("tank", |s| s.units().len() == 2);
    assert_eq!(w.of(P).built, n(1, 0));
    // The computer's factories count as well.
    w.sim
        .queue_produce(E, Factory::Vehicle, VAULT, Product::Unit(TANK_SPEC), 50, 4);
    w.until("vault", |s| s.units().len() == 3);
    assert_eq!(w.of(E).built, n(1, 0));
    // A building counts once it stands, and the unit it comes with does not.
    let spec = BuildingSpec {
        free_unit: Some((MINER, TANK_SPEC)),
        ..HUT_SPEC
    };
    w.produce(Factory::Building, HUT, Product::Building(spec), 80);
    w.until("ready hut", |s| s.production().iter().any(|o| o.done()));
    assert_eq!(w.of(P).built, n(1, 0));
    w.step(&[Command::PlaceProduced {
        kind: HUT,
        x: 12,
        y: 12,
    }]);
    assert_eq!(w.sim.units().len(), 4);
    assert_eq!(w.of(P).built, n(1, 1));
    // A kind that never scores is not built either.
    w.produce(Factory::Vehicle, RELIC, Product::Unit(TANK_SPEC), 14);
    w.until("relic", |s| s.units().len() == 5);
    assert_eq!(w.of(P).built, n(1, 1));
    assert_eq!(w.of(P).lost, n(0, 0));
}

#[test]
fn a_victim_is_a_loss_for_one_side_and_a_kill_worth_its_price_for_the_other() {
    let mut w = World::new();
    let tank = w.unit(TANK, P, 5, 5);
    let vault = w.unit(VAULT, E, 8, 5);
    w.attack(tank, vault);
    w.gone(vault);
    let hut = w.building(HUT, E, 8, 7);
    w.attack(tank, hut);
    w.gone(hut);
    let (me, foe) = (w.of(P), w.of(E));
    assert_eq!((me.killed, me.lost, me.points), (n(1, 1), n(0, 0), 1022));
    assert_eq!((foe.killed, foe.lost, foe.points), (n(0, 0), n(1, 1), 0));
}

#[test]
fn rules_decide_what_scores_and_neutral_objects_count_for_their_killer_only() {
    for (kind, owner, killed, points) in [
        (RELIC, E, 0, 0),
        (ROCKET, E, 0, 0),
        // It has no price.
        (PLAIN, E, 1, 0),
        (VAULT, N, 1, 1000),
        // Your own count as well.
        (VAULT, P, 1, 1000),
    ] {
        let mut w = World::new();
        let tank = w.unit(TANK, P, 5, 5);
        let victim = w.unit(kind, owner, 8, 5);
        w.attack(tank, victim);
        w.gone(victim);
        let me = w.of(P);
        assert_eq!((me.killed, me.points), (n(killed, 0), points), "{kind}");
        let lost = u32::from(killed == 1 && owner != N);
        let holder = if owner == N { E } else { owner };
        assert_eq!(w.of(holder).lost, n(lost, 0), "{kind} {owner}");
        assert!(!w.sim.scores.as_ref().unwrap().sides.contains_key(&N));
    }
}

#[test]
fn a_shell_still_scores_for_a_gun_that_is_gone() {
    for sold in [false, true] {
        let mut w = World::new();
        let gun = w.unit(MORTAR, P, 5, 5);
        let vault = w.unit(VAULT, E, 13, 5);
        w.attack(gun, vault);
        w.until("launch", |s| !s.projectiles().is_empty());
        assert!(w.sim.scores.as_ref().unwrap().gone.is_empty());
        if sold {
            let mill = w.building(MILL, P, 2, 5);
            w.step(&[Command::EnterBuilding {
                id: gun,
                building: mill,
            }]);
            w.gone(gun);
            assert!(!w.sim.projectiles().is_empty(), "it landed too early");
        } else {
            w.step(&[Command::Destroy { id: gun }]);
        }
        assert_eq!(w.sim.scores.as_ref().unwrap().gone.len(), 1);
        w.gone(vault);
        assert_eq!((w.of(P).killed, w.of(P).points), (n(1, 0), 1000));
        assert_eq!(w.of(P).lost, n(u32::from(!sold), 0));
        // Nothing is left to come, so nobody has to be remembered.
        assert!(w.sim.scores.as_ref().unwrap().gone.is_empty());
    }
}

#[test]
fn a_loss_belongs_to_whoever_held_it_at_the_time() {
    let mut w = World::new();
    let tank = w.unit(TANK, E, 5, 5);
    w.step(&[Command::AssignOwner { id: tank, owner: P }]);
    w.step(&[Command::Destroy { id: tank }]);
    assert_eq!((w.of(P).lost, w.of(E).lost), (n(1, 0), n(0, 0)));
    // Nobody shot it.
    assert_eq!((w.of(P).killed, w.of(E).killed), (n(0, 0), n(0, 0)));
}

#[test]
fn whoever_dies_inside_is_lost_too() {
    let mut w = World::new();
    let truck = w.unit(TRUCK, P, 10, 10);
    let men = [(9, 10), (11, 10)].map(|(x, y)| w.unit(MAN, P, x, y));
    let board = men.map(|id| Command::Board { id, carrier: truck });
    w.step(&board);
    w.until("boarding", |s| s.passengers(truck).len() == 2);
    // The carrier goes over to the enemy and the crew is lost.
    w.step(&[Command::AssignOwner {
        id: truck,
        owner: E,
    }]);
    assert_eq!((w.of(P).lost, w.of(E).lost), (n(2, 0), n(0, 0)));
    // Survivors who climb out of a wreck are not.
    let man = w.unit(MAN, E, 9, 10);
    w.step(&[Command::Board {
        id: man,
        carrier: truck,
    }]);
    w.until("boarding", |s| s.passengers(truck).len() == 1);
    w.step(&[Command::Destroy { id: truck }]);
    assert!(there(&w.sim, man));
    assert_eq!(w.of(E).lost, n(1, 0));
}

#[test]
fn a_parasite_scores_for_its_side_and_is_lost_when_it_is_driven_out() {
    for healthy in [false, true] {
        let mut w = World::new();
        let vault = w.unit(VAULT, E, 10, 10);
        let bug = w.unit(BUG, P, 11, 10);
        w.attack(bug, vault);
        w.until("infestation", |s| s.parasite_in(vault) == Some(bug));
        if healthy {
            w.sim.cure(vault);
            assert_eq!((w.of(P).lost, w.of(E).killed), (n(1, 0), n(0, 0)));
        } else {
            w.gone(vault);
            assert!(there(&w.sim, bug));
            assert_eq!((w.of(P).killed, w.of(P).points), (n(1, 0), 1000));
            assert_eq!((w.of(P).lost, w.of(E).lost), (n(0, 0), n(1, 0)));
        }
    }
}

#[test]
fn crushing_somebody_is_a_kill() {
    let mut w = World::new();
    let tank = w.armed(TANK, P, 5, 5, false);
    let man = w.unit(MAN, E, 8, 5);
    w.step(&[Command::Move {
        id: tank,
        x: centre(11),
        y: centre(5),
    }]);
    w.gone(man);
    assert_eq!((w.of(P).killed, w.of(P).points), (n(1, 0), 7));
    assert_eq!(w.of(E).lost, n(1, 0));
}

#[test]
fn sold_ground_and_deployed_objects_are_neither_lost_nor_built() {
    let mut w = World::new();
    let hut = w.building(HUT, P, 5, 5);
    let half = Decimal::parse(".5").unwrap();
    w.step(&[Command::Sell {
        id: hut,
        cost: 22,
        percent: half,
    }]);
    assert_eq!((w.of(P).lost, w.of(P).earned), (n(0, 0), 11));
    let mill = w.building(MILL, P, 5, 10);
    let vault = w.unit(VAULT, P, 8, 10);
    w.step(&[Command::EnterBuilding {
        id: vault,
        building: mill,
    }]);
    w.gone(vault);
    assert_eq!((w.of(P).lost, w.of(P).earned), (n(0, 0), 411));
    let van = w.unit(VAN, P, 20, 20);
    w.step(&[Command::Deploy {
        id: van,
        vehicle_kind: VAN,
        building_kind: CAMP,
        building: BuildingSpec {
            role: Role::Refinery,
            ..HUT_SPEC
        },
    }]);
    assert!(!there(&w.sim, van));
    let camp = w.sim.buildings().last().unwrap().id;
    w.step(&[Command::Undeploy {
        id: camp,
        building_kind: CAMP,
        vehicle_kind: VAN,
        vehicle: TANK_SPEC,
        packing_ticks: 0,
        destination: None,
    }]);
    w.gone(camp);
    let me = w.of(P);
    assert_eq!((me.built, me.lost, me.killed), (n(0, 0), n(0, 0), n(0, 0)));
    assert_eq!(w.sim.credits(), 10_411);
}

#[test]
fn a_captured_building_is_lost_to_its_owner_and_scored_by_the_taker() {
    for (owner, lost) in [(E, 1), (N, 0)] {
        let mut w = World::new();
        w.building(WORKS, owner, 10, 10);
        let works = w.sim.buildings()[0].id;
        let fitter = w.unit(FITTER, P, 9, 11);
        w.step(&[Command::Engineer {
            id: fitter,
            building: works,
            action: EngineerAction::Capture,
        }]);
        w.until("capture", |s| s.buildings()[0].owner == P);
        assert_eq!((w.of(P).killed, w.of(P).points), (n(0, 1), 70));
        assert_eq!(w.of(E).lost, n(0, lost));
        // The engineer did its job.
        assert_eq!((w.of(P).lost, w.of(P).built), (n(0, 0), n(0, 0)));
    }
}

#[test]
fn a_charge_scores_for_a_planter_that_died() {
    let mut w = World::new();
    let hut = w.building(HUT, E, 10, 10);
    let sapper = w.unit(SAPPER, P, 9, 10);
    w.attack(sapper, hut);
    w.until("charge", |s| s.demolitions.planters().next().is_some());
    w.step(&[Command::Destroy { id: sapper }]);
    w.gone(hut);
    assert_eq!((w.of(P).killed, w.of(P).lost), (n(0, 1), n(1, 0)));
    assert!(w.sim.scores.as_ref().unwrap().gone.is_empty());
}

#[test]
fn soldiers_under_an_iron_curtain_score_for_the_side_that_fired_it() {
    let mut w = World::new();
    w.building(TOWER, E, 30, 30);
    w.unit(MAN, P, 10, 10);
    w.unit(MAN, E, 11, 10);
    w.until("recharge", |s| s.power_ready(E, Power::Curtain));
    w.step(&[Command::FirePower {
        owner: E,
        power: Power::Curtain,
        x: 10,
        y: 10,
    }]);
    assert!(w.sim.units().is_empty());
    assert_eq!((w.of(E).killed, w.of(E).lost), (n(2, 0), n(1, 0)));
    assert_eq!((w.of(P).killed, w.of(P).lost), (n(0, 0), n(1, 0)));
}

#[test]
fn a_plane_counts_once_when_it_hits_the_ground() {
    for flak_dies in [false, true] {
        let mut w = World::new();
        let pad = w.building(PAD, E, 20, 20);
        let plane = (w.sim)
            .spawn_docked(
                E,
                PLANE,
                &UnitSpec {
                    loco: Loco::Fly,
                    ..TANK_SPEC
                },
                pad,
            )
            .unwrap();
        w.step(&[Command::Move {
            id: plane,
            x: centre(5),
            y: centre(20),
        }]);
        w.until("take-off", |s| {
            s.ground_unit(plane).unwrap().altitude() >= 700
        });
        let at = w.sim.ground_unit(plane).unwrap();
        let cell = (at.x.to_int_floor() as u16, at.y.to_int_floor() as u16 + 3);
        let flak = w.unit(FLAK, P, cell.0, cell.1);
        w.attack(flak, plane);
        w.until("hit", |s| s.ground_unit(plane).unwrap().is_falling());
        assert_eq!((w.of(P).killed, w.of(E).lost), (n(0, 0), n(0, 0)));
        if flak_dies {
            w.step(&[Command::Destroy { id: flak }]);
        }
        w.gone(plane);
        assert_eq!((w.of(P).killed, w.of(P).points), (n(1, 0), 18));
        assert_eq!(w.of(E).lost, n(1, 0));
    }
}

#[test]
fn money_in_and_out_explains_the_balance() {
    let mut w = World::new();
    let balance = |w: &World, side| {
        let t = w.of(side);
        assert_eq!(10_000 + t.earned - t.spent, w.sim.credits_of(side));
        (t.earned, t.spent)
    };
    w.building(WORKS, P, 5, 5);
    w.produce(Factory::Vehicle, TANK, Product::Unit(TANK_SPEC), 100);
    w.step(&[]);
    let (earned, spent) = balance(&w, P);
    assert!(earned == 0 && (1..100).contains(&spent), "{spent}");
    w.step(&[Command::CancelProduce {
        factory: Factory::Vehicle,
        kind: TANK,
    }]);
    assert_eq!(balance(&w, P), (0, 0));
    w.produce(Factory::Vehicle, TANK, Product::Unit(TANK_SPEC), 100);
    w.until("tank", |s| s.units().len() == 1);
    assert_eq!(balance(&w, P), (0, 100));
    // Repairs cost money.
    let hut = w.building(HUT, P, 15, 5);
    w.sim.buildings.iter_mut().find(|b| b.id == hut).unwrap().hp = 400;
    let spec = RepairSpec {
        cost: 1000,
        percent: Decimal::parse(".5").unwrap(),
        step: 50,
        interval: 2,
    };
    w.step(&[Command::Repair {
        id: hut,
        spec: Some(spec),
    }]);
    w.until("repair", |s| !s.repairing(hut));
    assert_eq!(balance(&w, P), (0, 200));
    // So does the other side's income count for the other side.
    w.sim.earn(E, 150);
    assert_eq!(balance(&w, E), (150, 0));
    // A full purse takes no more.
    w.sim.set_credits_of(E, MAX_STAT - 10);
    w.sim.earn(E, 150);
    assert_eq!(w.of(E).earned, 160);
}

#[test]
fn a_load_of_ore_is_income_and_scores_by_the_bail() {
    let mut w = World::new();
    w.step(&[Command::PlaceBuilding {
        kind: HUT,
        x: 10,
        y: 10,
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner: P,
        role: Role::Refinery,
    }]);
    let miner = w.unit(MINER, P, 9, 10);
    let u = w.sim.units.iter_mut().find(|u| u.id == miner).unwrap();
    (u.role, u.bails, u.cargo) = (Role::Harvester, 6, 300);
    u.harvest = Harvest::Unloading(0);
    w.step(&[]);
    let me = w.of(P);
    assert_eq!((me.earned, me.spent, me.points), (300, 0, 30));
    assert_eq!(w.sim.credits(), 10_300);
}

/// A match in which every part of the table holds something.
fn busy() -> Sim {
    let mut w = World::new();
    let tank = w.unit(TANK, P, 5, 5);
    let hut = w.building(HUT, E, 8, 5);
    w.attack(tank, hut);
    w.gone(hut);
    let gun = w.unit(MORTAR, P, 5, 20);
    let vault = w.unit(VAULT, E, 13, 20);
    w.attack(gun, vault);
    w.until("launch", |s| !s.projectiles().is_empty());
    w.step(&[Command::Destroy { id: gun }]);
    w.sim
}

#[test]
fn a_match_without_the_table_keeps_its_bytes_and_counts_nothing() {
    let old = World::uncounted().sim;
    let bytes = old.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("scores"));
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.tally(P), None);
    let new = World::new().sim;
    assert_eq!(new.tally(P), Some(Tally::default()));
    assert_ne!(new.state_hash(), old.state_hash());
    assert_eq!(
        new.setup_fingerprint_bytes().unwrap(),
        old.setup_fingerprint_bytes().unwrap()
    );
}

type Edit = fn(&mut Scores);

#[test]
fn every_count_is_in_the_hash() {
    let sim = busy();
    let edits: [Edit; 12] = [
        |s| s.worth.values_mut().for_each(|v| *v += 1),
        |s| s.structures.clear(),
        |s| s.gone.clear(),
        |s| s.gone.values_mut().for_each(|v| *v = E),
        |s| s.sides.get_mut(&P).unwrap().built.units += 1,
        |s| s.sides.get_mut(&P).unwrap().built.buildings += 1,
        |s| s.sides.get_mut(&P).unwrap().lost.units += 1,
        |s| s.sides.get_mut(&P).unwrap().killed.buildings += 1,
        |s| s.sides.get_mut(&P).unwrap().earned += 1,
        |s| s.sides.get_mut(&P).unwrap().spent += 1,
        |s| s.sides.get_mut(&P).unwrap().points += 1,
        |s| s.sides.clear(),
    ];
    for (i, edit) in edits.into_iter().enumerate() {
        let mut copy = sim.clone();
        edit(copy.scores.as_mut().unwrap());
        assert_ne!(copy.state_hash(), sim.state_hash(), "edit {i}");
    }
}

#[test]
fn a_save_with_an_impossible_table_is_refused() {
    let sim = busy();
    assert!(Sim::from_save_bytes(&sim.save_bytes().unwrap()).is_ok());
    let edits: [Edit; 11] = [
        |s| s.worth.values_mut().for_each(|v| *v = -1),
        |s| s.worth.values_mut().for_each(|v| *v = MAX_STAT + 1),
        |s| {
            s.structures.insert(u16::MAX);
        },
        |s| {
            s.sides.insert(N, Tally::default());
        },
        |s| s.sides.get_mut(&P).unwrap().earned = -1,
        |s| s.sides.get_mut(&P).unwrap().spent = MOST + 1,
        |s| s.sides.get_mut(&P).unwrap().points = -1,
        // Nothing it fired is on its way.
        |s| {
            s.gone.insert(9999, P);
        },
        // It is still in the match.
        |s| {
            s.gone.insert(1, P);
        },
        |s| s.gone.values_mut().for_each(|v| *v = N),
        |s| {
            s.gone.insert(0, P);
        },
    ];
    for (i, edit) in edits.into_iter().enumerate() {
        let mut copy = sim.clone();
        edit(copy.scores.as_mut().unwrap());
        assert!(copy.save_bytes().is_err(), "edit {i}");
    }
    // A file that was changed by hand is checked on loading as well.
    let bytes = sim.save_bytes().unwrap();
    let text = std::str::from_utf8(&bytes[12..]).unwrap();
    for (from, to) in [
        ("\"spent\":0", "\"spent\":-1"),
        ("\"gone\":{", "\"gone\":{\"1\":0,"),
    ] {
        assert!(text.contains(from), "{from}");
        let mut changed = bytes[..12].to_vec();
        changed.extend(text.replacen(from, to, 1).bytes());
        assert!(Sim::from_save_bytes(&changed).is_err(), "{to}");
    }
}

#[test]
fn an_iron_curtain_kill_of_a_parasite_inside_a_covered_hull_is_counted() {
    let mut w = World::new();
    w.building(TOWER, E, 30, 30);
    let vault = w.unit(VAULT, E, 15, 15);
    let bug = w.unit(BUG, P, 16, 15);
    w.attack(bug, vault);
    w.until("infestation", |s| s.parasite_in(vault) == Some(bug));
    w.until("recharge", |s| s.power_ready(E, Power::Curtain));
    w.step(&[Command::FirePower {
        owner: E,
        power: Power::Curtain,
        x: 15,
        y: 15,
    }]);
    assert!(
        !there(&w.sim, bug),
        "the curtain destroys the hidden parasite"
    );
    assert_eq!(w.of(P).lost, n(1, 0), "its owner loses it");
    assert_eq!(w.of(E).killed, n(1, 0), "the curtain side gets the kill");
    assert_eq!(w.of(E).points, 12);
}

#[test]
fn a_save_with_an_unknown_side_id_is_refused() {
    let sim = busy();
    let mut copy = sim.clone();
    (copy.scores.as_mut().unwrap().sides).insert(200, Tally::default());
    assert!(
        copy.save_bytes().is_err(),
        "a side id that no player can hold must not load"
    );
    let mut copy = sim.clone();
    let scores = copy.scores.as_mut().unwrap();
    assert!(!scores.gone.is_empty());
    for side in scores.gone.values_mut() {
        *side = 200;
    }
    assert!(
        copy.save_bytes().is_err(),
        "a gone shooter's side must be one a player can hold"
    );
}
