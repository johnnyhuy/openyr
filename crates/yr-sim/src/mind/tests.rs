use super::*;
use crate::{terrain::Loco, Command, Fix, Role, TerrainGrid, UnitSpec, OWNER_ENEMY};
use yr_formats::IniFile;

mod houses;

const KINDS: [&str; 20] = [
    "Mind", "Prime", "Tower", "Brain", "Man", "Dog", "Tank", "Bus", "Digger", "Van", "Yard",
    "Plant", "Barracks", "Vault", "Hut", "Wall", "Mage", "Vest", "Mill", "Well",
];
const MIND: u16 = 0;
const PRIME: u16 = 1;
const TOWER: u16 = 2;
const BRAIN: u16 = 3;
const MAN: u16 = 4;
const DOG: u16 = 5;
const TANK: u16 = 6;
const BUS: u16 = 7;
const DIGGER: u16 = 8;
const VAN: u16 = 9;
const YARD: u16 = 10;
const PLANT: u16 = 11;
const BARRACKS: u16 = 12;
const VAULT: u16 = 13;
const HUT: u16 = 14;
const MAGE: u16 = 16;
const VEST: u16 = 17;
const MILL: u16 = 18;
const WELL: u16 = 19;
const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
const N: u8 = OWNER_NEUTRAL;

/// The names, numbers and armours here are this test's own.
const RULES: &str = "\
[InfantryTypes]\n0=Mind\n1=Prime\n2=Man\n3=Dog\n4=Mage\n5=Vest\n\
[VehicleTypes]\n0=Brain\n1=Tank\n2=Bus\n3=Digger\n4=Van\n\
[BuildingTypes]\n0=Tower\n1=Yard\n2=Plant\n3=Barracks\n4=Vault\n5=Hut\n6=Wall\n\
[CombatDamage]\nOverloadCount=2,4,9\nOverloadDamage=0,7,90\nOverloadFrames=5,6,4\n\
[Mind]\nPrimary=One\nImmuneToPsionics=yes\nSize=1\nOccupier=yes\n\
[Prime]\nPrimary=Super\nSize=1\n\
[Brain]\nPrimary=Many\nImmuneToPsionics=yes\n\
[Tower]\nPrimary=Three\nPowered=yes\n\
[Man]\nPrimary=Gun\nSize=1\nOccupier=yes\n\
[Dog]\nPrimary=Gun\nImmuneToPsionics=yes\nSize=1\n\
[Tank]\nPrimary=Gun\n[Bus]\nPassengers=3\nSizeLimit=2\nPrimary=Gun\n\
[Digger]\nHarvester=yes\n[Van]\nDeploysInto=Yard\n\
[Yard]\nImmuneToPsionics=no\n[Plant]\nImmuneToPsionics=no\n\
[Barracks]\nImmuneToPsionics=no\n[Vault]\n[Hut]\nImmuneToPsionics=no\nCanBeOccupied=yes\n\
MaxNumberOccupants=2\nCanOccupyFire=yes\n\
[One]\nDamage=1\nROF=30\nRange=6\nProjectile=Ray\nWarhead=Ctl\n\
[Super]\nDamage=1\nROF=30\nRange=6\nProjectile=Ray\nWarhead=CtlAll\n\
[Mage]\nPrimary=One\nSecondary=Boom\nDeployer=yes\nDeployFire=yes\nUndeployDelay=6\n\
ImmuneToPsionics=yes\n\
[Boom]\nDamage=40\nROF=5\nRange=1\nProjectile=Ray\nWarhead=Pulse\nAreaFire=yes\n\
[Pulse]\nCellSpread=2\nPercentAtMax=.5\nPsychicDamage=yes\nAffectsAllies=no\n\
Verses=100%,100%,100%,50%,50%,50%,0%,0%,0%,0%,0%\n\
[Vest]\nPrimary=Bomb\nExplodes=yes\nDeathWeapon=Bomb\nCanPassiveAquire=no\n\
[Bomb]\nDamage=60\nROF=10\nRange=1.5\nProjectile=Ray\nWarhead=Bang\nSuicide=yes\n\
[Bang]\nCellSpread=1\nPercentAtMax=1\n\
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Three]\nDamage=3\nROF=4\nRange=6\nProjectile=Ray\nWarhead=Ctl\n\
[Many]\nDamage=2\nROF=3\nRange=6\nProjectile=Ray\nWarhead=Ctl\nInfiniteMindControl=yes\n\
[Gun]\nDamage=10\nROF=20\nRange=4\nProjectile=Ray\nWarhead=Lead\n\
[Ray]\nInviso=yes\n\
[Ctl]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,0%,0%,0%,100%,100%\n\
[CtlAll]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Lead]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

const ART: &str = "[Mage]\nSequence=Pose\n[Pose]\nDeploy=0,3,0\nDeployed=3,2,0\nUndeploy=5,2,0\n";

fn kinds() -> Vec<String> {
    KINDS.map(str::to_owned).to_vec()
}

struct World {
    sim: Sim,
    rules: Rules,
    /// What the tick of the latest spawn did.
    arrival: Vec<Event>,
}

impl World {
    fn new() -> Self {
        Self::with(true)
    }

    fn with(minds: bool) -> Self {
        Self::with_rules(minds, "")
    }

    fn with_rules(minds: bool, changes: &str) -> Self {
        let mut ini = IniFile::parse(RULES);
        ini.merge_from(&IniFile::parse(changes));
        let rules = Rules::load(&ini, &IniFile::parse(ART));
        let kinds = kinds();
        let mut sim = Sim::new(5);
        sim.set_terrain(TerrainGrid::new(0, 0, 60, 60));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        sim.configure_engineers(&kinds, &rules);
        sim.configure_transports(&kinds, &rules);
        sim.configure_garrisons(
            KINDS
                .iter()
                .map(|name| match *name {
                    "Hut" => crate::GarrisonType::Bunker(2),
                    "Man" | "Mind" => crate::GarrisonType::Infantry,
                    _ => crate::GarrisonType::Ineligible,
                })
                .collect(),
        );
        sim.configure_explosions(&kinds, &rules);
        sim.configure_suicides(&kinds, &rules);
        if minds {
            sim.configure_mind_control(&kinds, &rules);
        }
        Self {
            sim,
            rules,
            arrival: Vec::new(),
        }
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

    fn run(&mut self, ticks: u32) -> Vec<Event> {
        (0..ticks).flat_map(|_| self.step(&[])).collect()
    }

    fn unit(&mut self, kind: u16, owner: u8, x: i32, y: i32) -> u32 {
        let id = self.sim.next_id_peek();
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let foot = t.kind == yr_rules::TechnoKind::Infantry;
        let weapon = t
            .primary
            .as_ref()
            .and_then(|w| WeaponSpec::from_rules(&self.rules, w));
        let centre = |c| Fix::from_int(c) + Fix::from_raw(128);
        let mut commands = vec![
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(y),
                loco: if foot { Loco::Foot } else { Loco::Track },
                speed: Fix::from_raw(32),
                hp: 200,
                armor: if foot { 0 } else { 5 },
                weapon,
            },
            Command::AssignOwner { id, owner },
        ];
        if kind == DIGGER {
            commands.push(Command::AssignRole {
                id,
                role: Role::Harvester,
            });
        }
        self.arrival = self.step(&commands);
        id
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16, power: i64) -> u32 {
        let id = self.sim.next_id_peek();
        self.sim.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 2,
            h: 2,
            hp: 900,
            armor: 7,
            power,
            owner,
            role: match kind {
                YARD => Role::ConstructionYard,
                BARRACKS => Role::Barracks,
                _ => Role::Combat,
            },
        }]);
        self.sim.drain_events();
        id
    }

    fn owner(&self, id: u32) -> u8 {
        self.sim.side_of(id).unwrap()
    }

    fn get(&self, id: u32) -> &Unit {
        self.sim.ground_unit(id).unwrap()
    }

    fn links(&self) -> Vec<(u32, u32)> {
        (self.sim.mind_links())
            .map(|l| (l.controller, l.victim))
            .collect()
    }

    fn attack(&mut self, id: u32, target: u32) -> Vec<Event> {
        self.step(&[Command::Attack { id, target }])
    }

    /// Someone far away keeps a side on the field.
    fn keep_sides(&mut self) {
        self.building(VAULT, E, 50, 50, 0);
        self.building(VAULT, P, 2, 50, 0);
    }
}

fn kill(id: u32) -> Command {
    Command::Destroy { id }
}

#[test]
fn a_shot_takes_the_unit_without_hurting_it_and_the_death_of_its_controller_returns_it() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 13, 10);
    let events = w.arrival.clone();
    assert!(events.contains(&Event::MindControlled {
        controller: yuri,
        victim: tank
    }));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == yuri)));
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Hit { target, .. } if *target == tank)));
    assert_eq!((w.owner(tank), w.get(tank).hp), (P, 200));
    assert_eq!(w.links(), [(yuri, tank)]);
    assert_eq!(w.sim.mind_controller(tank), Some(yuri));
    // It obeys the new side.
    w.step(&[Command::Move {
        id: tank,
        x: Fix::from_int(20),
        y: Fix::from_int(10),
    }]);
    w.run(30);
    assert!(w.get(tank).x > Fix::from_int(15));
    let events = w.step(&[kill(yuri)]);
    assert!(events.contains(&Event::MindReleased { id: tank }));
    assert_eq!(w.owner(tank), E);
    assert_eq!((w.links(), w.get(tank).target), (vec![], None));
}

#[test]
fn a_match_without_the_table_keeps_the_old_shot() {
    let mut w = World::with(false);
    assert!(!w.sim.controls_minds());
    let before = String::from_utf8_lossy(&w.sim.save_bytes().unwrap()[12..]).into_owned();
    assert!(!before.contains("\"mind\""));
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 13, 10);
    w.attack(yuri, tank);
    assert_eq!((w.owner(tank), w.get(tank).hp), (E, 199));
    // The setup key does not see the table either.
    let key = |minds| World::with(minds).sim.setup_fingerprint_bytes().unwrap();
    assert_eq!(key(true), key(false));
}

#[test]
fn the_new_side_gets_a_unit_without_orders_and_friends_stop_shooting_at_it() {
    let mut w = World::new();
    w.keep_sides();
    let man = w.unit(MAN, E, 30, 30);
    let tank = w.unit(TANK, E, 13, 10);
    let friend = w.unit(TANK, P, 13, 20);
    w.step(&[
        Command::AttackMove {
            id: tank,
            x: Fix::from_int(13),
            y: Fix::from_int(11),
        },
        Command::Attack {
            id: friend,
            target: tank,
        },
    ]);
    w.unit(MIND, P, 10, 10);
    w.run(2);
    assert_eq!(w.owner(tank), P);
    let u = w.get(tank);
    assert_eq!(
        (u.target, u.guard, u.attack, u.path.len()),
        (None, None, None, 0)
    );
    assert_eq!(w.get(friend).attack, None);
    // Its old friends are hostile now, in both directions.
    let old = w.unit(MAN, E, 15, 10);
    w.run(1);
    assert_eq!(w.get(old).attack, Some(tank));
    assert_eq!(w.get(tank).attack, Some(old));
    assert_eq!(w.owner(man), E);
}

#[test]
fn a_controller_of_one_keeps_its_mind_until_it_is_ordered_to_trade() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let first = w.unit(TANK, E, 13, 10);
    w.run(1);
    let second = w.unit(MAN, E, 10, 15);
    // It looks for no second one by itself, and its reload is over.
    w.run(40);
    assert_eq!(w.links(), [(yuri, first)]);
    assert!(w.sim.can_control(yuri, second, true));
    assert!(!w.sim.can_control(yuri, second, false));
    let events = w.attack(yuri, second);
    assert!(events.contains(&Event::MindReleased { id: first }));
    assert_eq!(w.links(), [(yuri, second)]);
    assert_eq!((w.owner(first), w.owner(second)), (E, P));
    assert_eq!(w.get(yuri).attack, None);
}

#[test]
fn immune_targets_dead_ends_and_double_control_are_refused() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let dog = w.unit(DOG, E, 13, 10);
    w.run(3);
    assert_eq!((w.links(), w.get(yuri).attack), (vec![], None));
    w.attack(yuri, dog);
    assert_eq!(
        (w.get(yuri).attack, w.get(dog).hp, w.owner(dog)),
        (None, 200, E)
    );
    assert!(!w.sim.can_attack_target(w.get(yuri), dog));
    let friend = w.unit(TANK, P, 12, 12);
    assert!(!w.sim.can_control(yuri, friend, true));
    w.step(&[kill(friend)]);
    // Somebody else's victim cannot change hands.
    let tank = w.unit(TANK, E, 10, 13);
    w.run(1);
    assert_eq!(w.links(), [(yuri, tank)]);
    let other = w.unit(MIND, E, 14, 14);
    assert!(!w.sim.can_control(other, tank, true));
    w.attack(other, tank);
    assert_eq!((w.links(), w.get(other).attack), (vec![(yuri, tank)], None));
}

#[test]
fn a_neutral_unit_is_taken_only_by_order_and_goes_back_to_nobody() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let bus = w.unit(TANK, N, 13, 10);
    w.run(3);
    assert_eq!(w.links(), []);
    w.attack(yuri, bus);
    assert_eq!(w.owner(bus), P);
    w.step(&[kill(yuri)]);
    assert_eq!(w.owner(bus), N);
}

#[test]
fn a_controller_that_is_controlled_lets_go_first() {
    let mut w = World::new();
    w.keep_sides();
    let tank = w.unit(TANK, P, 20, 10);
    let prime = w.unit(PRIME, E, 20, 13);
    w.run(1);
    assert_eq!(w.links(), [(prime, tank)]);
    assert_eq!(w.owner(tank), E);
    let yuri = w.unit(MIND, P, 20, 17);
    assert!(w.arrival.contains(&Event::MindReleased { id: tank }));
    assert_eq!(w.links(), [(yuri, prime)]);
    assert_eq!((w.owner(tank), w.owner(prime)), (P, P));
    // Turned round, it takes minds for its new side.
    let foe = w.unit(TANK, E, 23, 13);
    w.run(40);
    assert_eq!(w.links(), [(yuri, prime), (prime, foe)]);
    // The whole chain falls with its first controller.
    w.step(&[kill(yuri)]);
    assert_eq!(w.links(), []);
    assert_eq!((w.owner(prime), w.owner(foe)), (E, E));
}

#[test]
fn two_controllers_cannot_take_each_other_on_one_tick() {
    let mut w = World::new();
    w.keep_sides();
    let a = w.unit(PRIME, N, 10, 10);
    let b = w.unit(PRIME, N, 13, 10);
    w.step(&[
        Command::AssignOwner { id: a, owner: P },
        Command::AssignOwner { id: b, owner: E },
    ]);
    assert_eq!(w.links(), [(a, b)]);
    assert_eq!((w.owner(a), w.owner(b)), (P, P));
}

#[test]
fn a_victim_whose_side_is_gone_belongs_to_nobody() {
    let mut w = World::new();
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 13, 10);
    w.run(1);
    w.step(&[kill(yuri)]);
    assert_eq!(w.owner(tank), N);
}

#[test]
fn cargo_stays_with_the_unit() {
    let mut w = World::new();
    w.keep_sides();
    let digger = w.unit(DIGGER, E, 13, 10);
    let i = w.sim.units.iter().position(|u| u.id == digger).unwrap();
    w.sim.units[i].cargo = 75;
    w.sim.units[i].bails = 3;
    w.sim.units[i].harvest = crate::Harvest::ToOre(30, 30);
    w.unit(MIND, P, 10, 10);
    w.run(1);
    let u = w.get(digger);
    assert_eq!((u.owner, u.cargo, u.bails), (P, 75, 3));
    assert_eq!((u.harvest, u.target), (crate::Harvest::Idle, None));
}

fn board(w: &mut World, bus: u32, man: u32) {
    w.step(&[Command::Board {
        id: man,
        carrier: bus,
    }]);
    w.run(60);
    assert_eq!(w.sim.passengers(bus).len(), 1);
}

#[test]
fn a_controlled_carrier_keeps_its_passengers_and_shuts_its_doors() {
    let mut w = World::new();
    w.keep_sides();
    let bus = w.unit(BUS, P, 20, 20);
    let rider = w.unit(MAN, P, 20, 22);
    board(&mut w, bus, rider);
    let late = w.unit(MAN, P, 20, 30);
    w.step(&[Command::Board {
        id: late,
        carrier: bus,
    }]);
    let yuri = w.unit(MIND, E, 15, 20);
    w.run(2);
    assert_eq!(w.links(), [(yuri, bus)]);
    assert_eq!(w.get(late).target, None);
    assert_eq!(w.sim.passengers(bus)[0].owner, P);
    assert!(!w.sim.can_unload(w.get(bus)));
    w.step(&[kill(yuri)]);
    assert_eq!(w.owner(bus), P);
    assert!(w.sim.can_unload(w.get(bus)));
    // Lost in the hands of the enemy, it lets them out on their own side.
    let yuri = w.unit(MIND, E, 15, 20);
    w.run(2);
    assert_eq!(w.links(), [(yuri, bus)]);
    w.step(&[kill(bus)]);
    assert_eq!((w.owner(rider), w.links()), (P, vec![]));
}

#[test]
fn neither_end_of_a_link_goes_through_a_door() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 20, 20);
    let bus = w.unit(BUS, P, 24, 24);
    assert!(w.sim.passenger_size(w.get(yuri)).is_some());
    assert!(w.sim.can_occupy(w.get(yuri)));
    let man = w.unit(MAN, E, 20, 23);
    w.run(1);
    assert_eq!(w.links(), [(yuri, man)]);
    for id in [yuri, man] {
        assert_eq!(w.sim.passenger_size(w.get(id)), None);
        assert!(!w.sim.can_occupy(w.get(id)));
    }
    assert_eq!(w.sim.free_seats(w.get(bus)), 3);
}

#[test]
fn a_controlled_base_vehicle_cannot_settle_and_a_controlled_yard_cannot_pack() {
    let mut w = World::new();
    w.keep_sides();
    let van = w.unit(VAN, E, 13, 10);
    let yard = crate::BuildingSpec {
        w: 2,
        h: 2,
        hp: 900,
        armor: 7,
        power: 0,
        role: Role::ConstructionYard,
        adjacent: 0,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    let yuri = w.unit(MIND, P, 10, 10);
    w.run(1);
    assert_eq!(w.links(), [(yuri, van)]);
    assert!(!w.sim.can_deploy(van, VAN, &yard));
    let own = w.unit(VAN, P, 30, 30);
    assert!(w.sim.can_deploy(own, VAN, &yard));

    let base = w.building(YARD, E, 20, 20, 0);
    let prime = w.unit(PRIME, P, 20, 24);
    w.run(4);
    assert_eq!(w.owner(base), E, "a building is taken only by order");
    w.attack(prime, base);
    assert_eq!(w.owner(base), P);
    let vehicle = UnitSpec {
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 900,
        armor: 5,
        weapon: None,
        role: Role::Combat,
    };
    assert!(!w.sim.can_undeploy(base, YARD, &vehicle));
    let mine = w.building(YARD, P, 40, 20, 0);
    assert!(w.sim.can_undeploy(mine, YARD, &vehicle));
}

#[test]
fn only_a_warhead_that_reaches_buildings_takes_one_that_allows_it() {
    let mut w = World::new();
    w.keep_sides();
    let plant = w.building(PLANT, E, 20, 20, 150);
    let vault = w.building(VAULT, E, 20, 15, 0);
    let yuri = w.unit(MIND, P, 23, 23);
    let prime = w.unit(PRIME, P, 23, 20);
    assert!(!w.sim.can_control(yuri, plant, true));
    assert!(!w.sim.can_control(prime, vault, true));
    assert_eq!(w.sim.power(), (0, 0));
    w.attack(prime, plant);
    assert_eq!((w.owner(plant), w.sim.power()), (P, (150, 0)));
    w.step(&[kill(prime)]);
    assert_eq!((w.owner(plant), w.sim.power()), (E, (0, 0)));
}

#[test]
fn a_controlled_factory_builds_for_its_new_side_only() {
    let mut w = World::new();
    w.keep_sides();
    let own = w.building(BARRACKS, E, 20, 20, 0);
    w.sim.set_rally(own, Some((25, 25)));
    let prime = w.unit(PRIME, P, 20, 24);
    w.attack(prime, own);
    let host = |w: &World, side| {
        w.sim
            .production_host(side, Role::Barracks)
            .map(|b| (b.id, b.rally))
    };
    assert_eq!((host(&w, P), host(&w, E)), (Some((own, None)), None));
    w.step(&[kill(prime)]);
    assert_eq!((host(&w, P), host(&w, E)), (None, Some((own, None))));
}

#[test]
fn a_sold_victim_ends_the_link() {
    let mut w = World::new();
    w.keep_sides();
    let plant = w.building(PLANT, E, 20, 20, 150);
    let prime = w.unit(PRIME, P, 23, 20);
    w.attack(prime, plant);
    w.step(&[Command::Sell {
        id: plant,
        cost: 600,
        percent: Decimal::HALF,
    }]);
    assert_eq!((w.links(), w.sim.credits()), (vec![], 300));
}

#[test]
fn a_tower_holds_three_and_lets_them_go_without_power() {
    let mut w = World::new();
    w.keep_sides();
    let plant = w.building(PLANT, P, 2, 2, 100);
    let tower = w.building(TOWER, P, 20, 20, -60);
    let men: Vec<u32> = (0..4).map(|n| w.unit(MAN, E, 17 + 3 * n, 24)).collect();
    w.run(30);
    let held = w.links();
    assert_eq!(held.len(), 3);
    assert!(held.iter().all(|(c, v)| *c == tower && men.contains(v)));
    let free = *men
        .iter()
        .find(|m| w.sim.mind_controller(**m).is_none())
        .unwrap();
    assert!(!w.sim.can_order_defence_attack(tower, free));
    let events = w.step(&[kill(plant)]);
    let back = |e: &&Event| matches!(e, Event::MindReleased { .. });
    assert_eq!(events.iter().filter(back).count(), 3);
    w.run(10);
    assert_eq!(w.links(), []);
    assert!(men.iter().all(|&m| w.owner(m) == E));
    // It starts again when the power returns.
    w.building(PLANT, P, 2, 2, 100);
    w.run(30);
    assert_eq!(w.links().len(), 3);
    w.step(&[kill(tower)]);
    assert!(men.iter().all(|&m| w.owner(m) == E));
}

#[test]
fn a_match_without_the_table_leaves_the_tower_silent() {
    let mut w = World::with(false);
    w.building(TOWER, P, 20, 20, 0);
    w.unit(MAN, E, 22, 24);
    assert!(!w.run(10).iter().any(|e| matches!(e, Event::Fired { .. })));
}

#[test]
fn too_many_minds_hurt_the_one_without_a_limit() {
    let mut w = World::new();
    w.keep_sides();
    let brain = w.unit(BRAIN, P, 20, 20);
    let mut men = Vec::new();
    for n in 0..2 {
        men.push(w.unit(DIGGER, E, 17 + 2 * n, 23));
    }
    w.run(30);
    assert_eq!((w.links().len(), w.get(brain).hp), (2, 200));
    men.push(w.unit(DIGGER, E, 23, 23));
    // The third one starts the second step: 7 damage every 6 ticks.
    let mut hits = Vec::new();
    let mut warned = Vec::new();
    for tick in 0..30 {
        let events = if tick == 0 {
            w.arrival.clone()
        } else {
            w.step(&[])
        };
        for e in events {
            match e {
                Event::MindOverloaded { id } if id == brain => warned.push(tick),
                Event::Hit { target, damage, .. } if target == brain => {
                    hits.push((tick, damage));
                }
                _ => {}
            }
        }
    }
    assert_eq!(w.links().len(), 3);
    assert_eq!(warned.len(), 1);
    let start = warned[0];
    let expected: Vec<_> = (1..)
        .map(|n| (start + 6 * n - 1, 7))
        .take(hits.len())
        .collect();
    assert!(hits.len() >= 3);
    assert_eq!(hits, expected);
    // Below the limit it is safe again, and a new excess is a new warning.
    w.step(&[kill(men[2])]);
    let hp = w.get(brain).hp;
    w.run(20);
    assert_eq!(w.get(brain).hp, hp);
    w.unit(DIGGER, E, 23, 23);
    let warns = |e: &Event| matches!(e, Event::MindOverloaded { .. });
    assert!(w.arrival.iter().any(warns) || w.run(5).iter().any(warns));
}

#[test]
fn an_overloaded_controller_dies_and_everybody_goes_home() {
    let mut w = World::new();
    w.keep_sides();
    let brain = w.unit(BRAIN, P, 20, 20);
    let men: Vec<u32> = (0..6).map(|n| w.unit(DIGGER, E, 15 + 2 * n, 23)).collect();
    let events = w.run(60);
    assert!(events.contains(&Event::Died { id: brain }));
    assert!(men.iter().all(|&m| w.owner(m) == E));
    assert_eq!((w.links(), w.sim.mind.strain.len()), (vec![], 0));
}

#[test]
fn a_computer_uses_what_it_takes_and_forgets_what_it_loses() {
    let mut w = World::new();
    w.keep_sides();
    let mut ai = crate::ai::SkirmishAi::new(E, P, Vec::new());
    let tank = w.unit(TANK, E, 13, 10);
    ai.attackers.push(tank);
    w.sim.set_ai(Some(ai));
    let yuri = w.unit(MIND, P, 10, 10);
    w.run(1);
    assert_eq!(w.links(), [(yuri, tank)]);
    assert!(w.sim.ai().unwrap().attackers.is_empty());
    w.run(200);
    let u = w.get(tank);
    assert_eq!((u.owner, u.guard, u.target), (P, None, None));
}

#[test]
fn a_save_refuses_links_that_cannot_be() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 13, 10);
    let brain = w.unit(BRAIN, P, 40, 40);
    w.run(1);
    assert!(w.sim.save_bytes().is_ok());
    type Edit = fn(&mut MindControl, [u32; 3]);
    let edits: [(&str, Edit); 9] = [
        ("no controllers", |m, _| m.controllers.clear()),
        ("no capacity", |m, _| {
            m.controllers.get_mut(&MIND).unwrap().capacity = 0
        }),
        ("unknown armour", |m, _| {
            m.controllers.get_mut(&MIND).unwrap().armors = 1 << 11
        }),
        ("own controller", |m, [_, t, _]| {
            m.links.get_mut(&t).unwrap().controller = t
        }),
        ("home is here", |m, [_, t, _]| {
            m.links.get_mut(&t).unwrap().home = P
        }),
        ("from the future", |m, [_, t, _]| {
            m.links.get_mut(&t).unwrap().since = 1 << 40
        }),
        ("missing victim", |m, [_, t, _]| {
            let l = m.links[&t];
            m.links.insert(999, l);
        }),
        ("strain without victims", |m, [_, _, b]| {
            m.strain.insert(b, 1);
        }),
        ("overload order", |m, _| m.overload.swap(0, 1)),
    ];
    for (name, edit) in edits {
        let mut bad = w.sim.clone();
        edit(&mut bad.mind, [yuri, tank, brain]);
        assert!(bad.save_bytes().is_err(), "{name}");
    }
    let hash = w.sim.state_hash();
    let mut other = w.sim.clone();
    other.mind.links.get_mut(&tank).unwrap().since = 0;
    assert_ne!(other.state_hash(), hash);
}

#[test]
fn an_occupied_building_keeps_its_side() {
    let mut w = World::new();
    w.keep_sides();
    let hut = w.building(HUT, E, 20, 20, 0);
    let prime = w.unit(PRIME, P, 20, 24);
    assert!(w.sim.can_control(prime, hut, true));
    let man = w.unit(MAN, E, 40, 40);
    let i = w.sim.units.iter().position(|u| u.id == man).unwrap();
    let guest = w.sim.units.remove(i);
    w.sim.garrisons.inside.insert(hut, vec![guest]);
    assert!(!w.sim.can_control(prime, hut, true));
}

fn deploy(w: &World, id: u32) -> Command {
    let stance = w.sim.area_stance(MAGE).unwrap();
    w.get(id).stance_order(stance).unwrap()
}

#[test]
fn deploying_hurts_everybody_around_once_and_then_packs_up() {
    let mut w = World::new();
    w.keep_sides();
    let mage = w.unit(MAGE, P, 20, 20);
    let near = w.unit(MAN, N, 21, 20);
    let edge = w.unit(MAN, N, 22, 20);
    let far = w.unit(MAN, N, 23, 20);
    let tank = w.unit(TANK, N, 20, 21);
    let dog = w.unit(DOG, N, 19, 20);
    let friend = w.unit(MAN, P, 20, 19);
    let hut = w.building(HUT, N, 18, 21, 0);
    let order = deploy(&w, mage);
    let mut log = Vec::new();
    for tick in 0..16 {
        let orders = [order];
        for e in w.step(if tick == 0 { &orders } else { &[] }) {
            match e {
                Event::Hit { target, damage, .. } => log.push((tick, target, damage)),
                Event::StanceChanged { id, deploying } => {
                    log.push((tick, id, i64::from(deploying)));
                }
                Event::Fired {
                    shooter, secondary, ..
                } => log.push((tick, shooter, if secondary { -1 } else { -2 })),
                _ => {}
            }
        }
        // It has no other weapon until it stands again.
        if tick < 11 {
            assert!(w.get(mage).infantry_phase().is_some(), "{tick}");
            assert!(!w.sim.can_attack_target(w.get(mage), near));
        }
    }
    // Three frames to deploy, six to wait and two to pack up.
    assert_eq!(
        log,
        [
            (0, mage, 1),
            (3, mage, -1),
            (3, near, 30),
            (3, edge, 20),
            (3, tank, 15),
            (9, mage, 0),
        ]
    );
    assert_eq!(w.get(mage).infantry_phase(), None);
    for id in [far, dog, friend, mage] {
        assert_eq!(w.get(id).hp, 200, "{id}");
    }
    assert!(w.sim.buildings().iter().any(|b| b.id == hut && b.hp == 900));
}

#[test]
fn the_rules_decide_whom_a_wave_spares() {
    let damaged = |changes: &str, kind, owner| {
        let mut w = World::with_rules(true, changes);
        w.keep_sides();
        let mage = w.unit(MAGE, P, 20, 20);
        let other = w.unit(kind, owner, 21, 20);
        let order = deploy(&w, mage);
        w.step(&[order]);
        w.run(4);
        w.get(other).hp < 200
    };
    let open = "[Pulse]\nAffectsAllies=yes\n[Mage]\nImmuneToPsionicWeapons=no\n";
    assert!(!damaged("", MAN, P) && damaged(open, MAN, P));
    assert!(!damaged("", MAGE, N) && damaged(open, MAGE, N));
    let kin = format!("{open}TypeImmune=yes\n");
    assert!(damaged(open, MAGE, P) && !damaged(&kin, MAGE, P));
    assert!(damaged(&kin, MAGE, N), "only its own side");
    assert!(!damaged("", DOG, N));
    assert!(damaged("[Dog]\nImmuneToPsionicWeapons=no\n", DOG, N));
}

#[test]
fn a_running_wave_cannot_be_cut_short_or_moved_by_a_save() {
    let mut w = World::new();
    w.keep_sides();
    let mage = w.unit(MAGE, P, 20, 20);
    let order = deploy(&w, mage);
    w.step(&[order]);
    w.run(4);
    let stance = w.sim.area_stance(MAGE).unwrap();
    assert_eq!(w.get(mage).stance_order(stance), None);
    w.step(&[Command::SetStance {
        id: mage,
        stance: None,
    }]);
    assert_eq!(
        w.get(mage).infantry_phase(),
        Some(crate::InfantryPhase::Deployed)
    );
    let hut = w.building(HUT, P, 22, 20, 0);
    let (x, y) = (Fix::from_int(30), Fix::from_int(20));
    for order in [
        Command::Move { id: mage, x, y },
        Command::AttackMove { id: mage, x, y },
        Command::AttackGround { id: mage, x, y },
        Command::Stop { id: mage },
        Command::EnterBuilding {
            id: mage,
            building: hut,
        },
    ] {
        let mut copy = w.sim.clone();
        copy.step(std::slice::from_ref(&order));
        let u = copy.ground_unit(mage).unwrap();
        assert_eq!(
            u.infantry_phase(),
            Some(crate::InfantryPhase::Deployed),
            "{order:?}"
        );
        assert!(copy.save_bytes().is_ok(), "{order:?}");
    }
    // A match without the table does not know the order.
    let mut old = World::with(false);
    old.keep_sides();
    let id = old.unit(MAGE, P, 20, 20);
    old.step(&[Command::SetStance {
        id,
        stance: Some(stance),
    }]);
    assert_eq!(old.get(id).infantry_phase(), None);
    let mut stray = w.sim.clone();
    stray.mind = Default::default();
    assert!(stray.save_bytes().is_err());
}

#[test]
fn a_held_unit_counts_toward_the_build_limit_of_the_new_side() {
    let changes = "[Tank]\nBuildLimit=1\n";
    let mut w = World::with_rules(true, changes);
    w.sim.configure_build_limits(&kinds(), &w.rules);
    w.keep_sides();
    let tank = w.unit(TANK, E, 13, 10);
    assert!(w.sim.within_build_limit(P, TANK));
    let yuri = w.unit(MIND, P, 10, 10);
    assert_eq!(w.owner(tank), P);
    assert!(!w.sim.within_build_limit(P, TANK));
    w.step(&[kill(yuri)]);
    assert_eq!(w.owner(tank), E);
    assert!(w.sim.within_build_limit(P, TANK));
}

fn at(x: i32, y: i32) -> (Fix, Fix) {
    let centre = |c| Fix::from_int(c) + Fix::from_raw(128);
    (centre(x), centre(y))
}

#[test]
fn a_held_bomber_that_goes_off_leaves_no_link_and_hurts_its_old_side() {
    for order in 0..3 {
        let mut w = World::new();
        w.keep_sides();
        let yuri = w.unit(MIND, P, 10, 10);
        let bomber = w.unit(VEST, E, 13, 10);
        assert_eq!(w.links(), [(yuri, bomber)]);
        let man = w.unit(DOG, E, 16, 10);
        let (x, y) = at(16, 10);
        let events = w.step(&[match order {
            0 => Command::Attack {
                id: bomber,
                target: man,
            },
            1 => Command::AttackGround { id: bomber, x, y },
            // Somebody shoots it down.
            _ => kill(bomber),
        }]);
        let events: Vec<_> = events.into_iter().chain(w.run(60)).collect();
        assert!(w.sim.ground_unit(bomber).is_none(), "{order}");
        assert_eq!(w.get(man).hp < 200, order < 2, "{order}");
        assert_eq!((w.links(), w.get(yuri).hp), (vec![], 200));
        // It is gone, so nobody hears that it went home.
        assert!(!events.contains(&Event::MindReleased { id: bomber }));
        // The place is free again.
        let tank = w.unit(TANK, E, 10, 14);
        w.run(40);
        assert_eq!(w.links(), [(yuri, tank)], "{order}");
    }
}

#[test]
fn a_controller_that_goes_off_frees_its_mind_on_that_tick() {
    let mut w = World::new();
    w.keep_sides();
    let yuri = w.unit(MIND, P, 10, 10);
    let tank = w.unit(TANK, E, 13, 10);
    assert_eq!(w.links(), [(yuri, tank)]);
    // From here on its weapon destroys it.
    let mut ini = IniFile::parse(RULES);
    ini.merge_from(&IniFile::parse("[One]\nSuicide=yes\n"));
    let rules = Rules::load(&ini, &IniFile::parse(ART));
    w.sim.configure_suicides(&kinds(), &rules);
    w.run(40);
    let (x, y) = at(10, 12);
    let events = w.step(&[Command::AttackGround { id: yuri, x, y }]);
    assert!(w.sim.ground_unit(yuri).is_none());
    assert!(events.contains(&Event::MindReleased { id: tank }));
    assert_eq!((w.links(), w.owner(tank), w.get(tank).hp), (vec![], E, 200));
}

#[test]
fn a_bomber_drops_its_order_at_the_ground_when_it_changes_sides() {
    let mut w = World::new();
    w.keep_sides();
    let bomber = w.unit(VEST, E, 13, 10);
    let (x, y) = at(30, 10);
    w.step(&[Command::AttackGround { id: bomber, x, y }]);
    assert!(w.get(bomber).attack_ground.is_some());
    let yuri = w.unit(MIND, P, 10, 10);
    assert_eq!(w.links(), [(yuri, bomber)]);
    assert_eq!(w.get(bomber).attack_ground, None);
    w.run(200);
    assert_eq!(w.get(bomber).hp, 200);
    // And again on the way home.
    w.step(&[Command::AttackGround { id: bomber, x, y }]);
    w.step(&[kill(yuri)]);
    assert_eq!((w.owner(bomber), w.get(bomber).attack_ground), (E, None));
    w.run(200);
    assert_eq!(w.get(bomber).hp, 200);
}

#[test]
fn only_an_area_weapon_with_a_psychic_warhead_makes_a_wave() {
    for (changes, wave) in [
        ("", true),
        ("[Boom]\nAreaFire=no\n", false),
        ("[Pulse]\nPsychicDamage=no\n", false),
        ("[Mage]\nUndeployDelay=0\n", false),
    ] {
        let w = World::with_rules(true, changes);
        assert_eq!(w.sim.area_stance(MAGE).is_some(), wave, "{changes}");
    }
}

#[test]
fn the_hash_knows_how_long_a_wave_takes() {
    let hash = |changes| World::with_rules(true, changes).sim.state_hash();
    assert_eq!(hash(""), hash("[Mage]\nUndeployDelay=6\n"));
    assert_ne!(hash(""), hash("[Mage]\nUndeployDelay=7\n"));
}
