use super::*;
use crate::{
    terrain::Loco, Command, Fix, Role, TerrainGrid, OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;

mod counters;
mod leaving;
mod saves;

const KINDS: [&str; 17] = [
    "Pup", "Man", "Ogre", "Bang", "Fitter", "Bot", "Tank", "Eel", "Van", "Ifv", "Yard", "Depot",
    "Mill", "Tower", "Hog", "Pebble", "Hut",
];
const PUP: u16 = 0;
const MAN: u16 = 1;
const OGRE: u16 = 2;
const BANG: u16 = 3;
const FITTER: u16 = 4;
const BOT: u16 = 5;
const TANK: u16 = 6;
const EEL: u16 = 7;
const VAN: u16 = 8;
const IFV: u16 = 9;
const YARD: u16 = 10;
const DEPOT: u16 = 11;
const MILL: u16 = 12;
const TOWER: u16 = 13;
const HOG: u16 = 14;
const PEBBLE: u16 = 15;
const HUT: u16 = 16;
const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
const N: u8 = OWNER_NEUTRAL;

/// The names, numbers and armours here are this test's own.
const RULES: &str = "\
[InfantryTypes]\n0=Pup\n1=Man\n2=Ogre\n3=Bang\n4=Fitter\n\
[VehicleTypes]\n0=Bot\n1=Tank\n2=Eel\n3=Van\n4=Ifv\n5=Hog\n6=Pebble\n\
[BuildingTypes]\n0=Yard\n1=Depot\n2=Mill\n3=Tower\n4=Hut\n\
[Pup]\nPrimary=Teeth\nSecondary=Nose\nNatural=yes\nDefaultToGuardArea=yes\nSize=1\n\
[Man]\nPrimary=Gun\nSize=1\n\
[Ogre]\nPrimary=Gun\nUnnatural=yes\nSize=1\n\
[Bang]\nExplodes=yes\nDeathWeapon=Blast\nSize=1\n\
[Fitter]\nEngineer=yes\nSize=1\nIFVMode=1\n\
[Bot]\nPrimary=Jump\nSecondary=Nose\nDefaultToGuardArea=yes\nParasiteable=no\n\
SuppressionThreshold=5\nSize=2\n\
[Tank]\nPrimary=Gun\nSize=3\n\
[Eel]\nPrimary=Gun\nParasiteable=no\n\
[Van]\nDeploysInto=Yard\nSize=3\n\
[Ifv]\nGunner=yes\nPassengers=1\nSizeLimit=1\nPrimary=Gun\nWeaponCount=2\n\
Weapon1=Gun\nWeapon2=Wrench\n\
[Hog]\nOmniCrusher=yes\nCrusher=yes\nMovementZone=CrusherAll\n\
[Pebble]\nPrimary=Pip\n\
[Yard]\n[Depot]\nUnitRepair=yes\n[Mill]\nGrinding=yes\n\
[Tower]\nSuperWeapon=Ward\n[Hut]\n\
[SuperWeaponTypes]\n0=Ward\n\
[Ward]\nType=IronCurtain\nRechargeTime=.005\nRange=1.4\n\
[CombatDamage]\nIronCurtainDuration=30\n\
[Teeth]\nDamage=30\nROF=7\nRange=1.5\nProjectile=Hop\nSpeed=30\nWarhead=Bite\n\
LimboLaunch=yes\n\
[Jump]\nDamage=20\nROF=9\nRange=1.8\nProjectile=Hop\nSpeed=30\nWarhead=Worm\n\
LimboLaunch=yes\n\
[Nose]\nDamage=1\nRange=5\nNeverUse=yes\nProjectile=Ray\nWarhead=Lead\n\
[Gun]\nDamage=30\nROF=20\nRange=5\nProjectile=Ray\nWarhead=Lead\n\
[Pip]\nDamage=4\nROF=5\nRange=5\nProjectile=Ray\nWarhead=Lead\n\
[Wrench]\nDamage=-10\nROF=5\nRange=3\nProjectile=Ray\nWarhead=Lead\n\
[Blast]\nDamage=80\nWarhead=Boom\nProjectile=Ray\n\
[Hop]\nROT=8\n\
[Ray]\nInviso=yes\n\
[Bite]\nParasite=yes\nVerses=100%,100%,100%,0%,0%,0%,0%,0%,0%,0%,0%\n\
[Worm]\nParasite=yes\nRocker=yes\n\
Verses=100%,100%,100%,100%,100%,100%,0%,0%,0%,0%,0%\n\
[Lead]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Boom]\nCellSpread=2\nPercentAtMax=1\n\
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

fn armor(kind: u16) -> u8 {
    match kind {
        PUP | MAN | BANG | FITTER => 0,
        OGRE => 2,
        EEL => 3,
        BOT => 9,
        _ => 5,
    }
}

fn kinds() -> Vec<String> {
    KINDS.map(str::to_owned).to_vec()
}

fn centre(c: i32) -> Fix {
    Fix::from_int(c) + Fix::from_raw(128)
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

    fn with(parasites: bool) -> Self {
        Self::with_rules(parasites, "")
    }

    fn with_rules(parasites: bool, changes: &str) -> Self {
        let mut ini = IniFile::parse(RULES);
        ini.merge_from(&IniFile::parse(changes));
        let rules = Rules::load(&ini, &IniFile::default());
        let kinds = kinds();
        let mut sim = Sim::new(5);
        sim.set_terrain(TerrainGrid::new(0, 0, 60, 60));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_engineers(&kinds, &rules);
        sim.configure_transports(&kinds, &rules);
        sim.configure_explosions(&kinds, &rules);
        sim.configure_support(&kinds, &rules);
        sim.configure_crushing(&kinds, &rules);
        sim.configure_omni_crushing(&kinds, &rules);
        sim.configure_powers(&kinds, &rules, true);
        sim.configure_suicides(&kinds, &rules);
        if parasites {
            sim.configure_parasites(&kinds, &rules);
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
        self.unit_hp(kind, owner, x, y, 200)
    }

    fn unit_hp(&mut self, kind: u16, owner: u8, x: i32, y: i32, hp: i64) -> u32 {
        let id = self.sim.next_id_peek();
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let foot = t.kind == yr_rules::TechnoKind::Infantry;
        let weapon = t
            .primary
            .as_ref()
            .and_then(|w| WeaponSpec::from_rules(&self.rules, w));
        self.arrival = self.step(&[
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(y),
                loco: if foot { Loco::Foot } else { Loco::Track },
                speed: Fix::from_raw(32),
                hp,
                armor: armor(kind),
                weapon,
            },
            Command::AssignOwner { id, owner },
        ]);
        id
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let id = self.sim.next_id_peek();
        self.sim.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 2,
            h: 2,
            hp: 900,
            armor: 7,
            power: 0,
            owner,
            role: match kind {
                YARD => Role::ConstructionYard,
                _ => Role::Combat,
            },
        }]);
        self.sim.drain_events();
        id
    }

    /// Someone far away keeps a side on the field.
    fn keep_sides(&mut self) {
        self.building(HUT, E, 50, 50);
        self.building(HUT, P, 2, 50);
    }

    fn get(&self, id: u32) -> &Unit {
        self.sim.ground_unit(id).unwrap()
    }

    fn there(&self, id: u32) -> bool {
        self.sim.ground_unit(id).is_some()
    }

    fn hidden(&self, id: u32) -> bool {
        self.sim.parasite_units().any(|u| u.id == id)
    }

    fn attack(&mut self, id: u32, target: u32) -> Vec<Event> {
        self.step(&[Command::Attack { id, target }])
    }

    /// Run until the host has someone inside.
    fn infest(&mut self, drone: u32, host: u32) {
        self.attack(drone, host);
        for _ in 0..20 {
            if self.sim.parasite_in(host) == Some(drone) {
                return;
            }
            self.step(&[]);
        }
        panic!("the drone never got in");
    }

    /// A player's tank carrying an enemy drone.
    fn infested_tank(&mut self) -> (u32, u32) {
        let tank = self.unit_hp(TANK, P, 20, 20, 2000);
        let drone = self.unit(BOT, E, 21, 20);
        self.infest(drone, tank);
        (tank, drone)
    }
}

fn died(events: &[Event], id: u32) -> bool {
    events.contains(&Event::Died { id })
}

fn fired_by(events: &[Event], id: u32) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == id))
}

#[test]
fn a_dog_leaps_kills_a_soldier_outright_and_stands_where_it_stood() {
    let mut w = World::new();
    w.keep_sides();
    let dog = w.unit(PUP, P, 10, 10);
    // Far more health than the teeth print.
    let man = w.unit_hp(MAN, E, 11, 10, 500);
    assert!(fired_by(&w.arrival, dog));
    // In the air it is nowhere on the map, and one shot is in flight.
    assert!(!w.there(dog) && w.hidden(dog));
    assert_eq!(w.sim.projectiles().len(), 1);
    assert!(w.sim.contained_units().any(|u| u.id == dog));
    let events = w.run(5);
    assert!(events.contains(&Event::Hit {
        target: man,
        damage: 500,
        building_owner: None,
    }));
    assert!(died(&events, man) && !died(&events, dog));
    let u = w.get(dog);
    assert_eq!((u.x, u.y, u.hp), (centre(11), centre(10), 200));
    assert_eq!((u.attack, u.target, u.guard), (None, None, None));
    assert!(!w.hidden(dog) && w.sim.projectiles().is_empty());
}

#[test]
fn a_dog_takes_nothing_but_natural_prey() {
    let mut w = World::new();
    let dog = w.unit(PUP, P, 10, 10);
    let tank = w.unit(TANK, N, 11, 10);
    let ogre = w.unit(OGRE, N, 10, 11);
    let hut = w.building(HUT, N, 13, 10);
    let man = w.unit(MAN, N, 9, 10);
    for refused in [tank, ogre, hut] {
        assert!(!w.sim.can_attack_target(w.get(dog), refused), "{refused}");
        let events = w.attack(dog, refused);
        assert!(!fired_by(&events, dog));
        assert_eq!(w.get(dog).attack, None);
    }
    assert!(w.sim.can_attack_target(w.get(dog), man));
    // It looks for none of them by itself either.
    w.unit(TANK, E, 10, 9);
    w.unit(OGRE, E, 9, 9);
    w.run(3);
    assert_eq!(w.get(dog).attack, None);
}

#[test]
fn nobody_leaps_at_bare_ground() {
    let mut w = World::new();
    w.sim.enable_ground_fire();
    let dog = w.unit(PUP, P, 10, 10);
    let drone = w.unit(BOT, P, 10, 12);
    let man = w.unit(MAN, P, 10, 14);
    let orders = [(dog, 10), (drone, 12), (man, 14)].map(|(id, y)| Command::AttackGround {
        id,
        x: centre(11),
        y: centre(y),
    });
    let mut events = w.step(&orders);
    assert_eq!(w.get(man).attack_ground, Some((centre(11), centre(14))));
    events.extend(w.run(20));
    assert!(fired_by(&events, man), "a gun does shoot at the ground");
    for leaper in [dog, drone] {
        assert!(!fired_by(&events, leaper) && w.there(leaper));
        assert_eq!(w.get(leaper).attack_ground, None);
    }
}

#[test]
fn an_idle_dog_goes_for_a_soldier_within_twice_its_guard_range() {
    // Nose reaches 5, so area guard looks 5 * 2 * 1.1 = 11 cells.
    let mut w = World::new();
    w.keep_sides();
    let dog = w.unit(PUP, P, 10, 10);
    let far = w.unit(MAN, E, 22, 10);
    w.run(2);
    assert_eq!(w.get(dog).attack, None, "12 cells away");
    assert_eq!(w.get(dog).x, centre(10));
    w.step(&[Command::Destroy { id: far }]);
    let near = w.unit(MAN, E, 21, 10);
    assert_eq!(w.get(dog).attack, Some(near), "11 cells away");
    let events = w.run(200);
    assert!(died(&events, near) && w.there(dog));
}

#[test]
fn a_guard_range_replaces_the_longest_weapon_and_the_cap_is_sixteen_cells() {
    let mut w = World::with_rules(true, "[Pup]\nGuardRange=2\n");
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit(MAN, E, 15, 10);
    w.run(2);
    assert_eq!(w.get(dog).attack, None, "5 cells, past 2 * 2 * 1.1");
    w.step(&[Command::Destroy { id: man }]);
    let man = w.unit(MAN, E, 14, 10);
    assert_eq!(w.get(dog).attack, Some(man));

    let mut w = World::with_rules(true, "[Pup]\nGuardRange=30\n");
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit(MAN, E, 28, 10);
    w.run(2);
    assert_eq!(w.get(dog).attack, None, "18 cells, past 16 * 1.1");
    w.step(&[Command::Destroy { id: man }]);
    let man = w.unit(MAN, E, 27, 10);
    assert_eq!(w.get(dog).attack, Some(man));
}

#[test]
fn a_dog_on_attack_move_takes_what_it_meets_and_goes_on() {
    let mut w = World::new();
    w.keep_sides();
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit(MAN, N, 14, 14);
    w.step(&[Command::AttackMove {
        id: dog,
        x: centre(30),
        y: centre(10),
    }]);
    w.step(&[Command::AssignOwner { id: man, owner: E }]);
    let events = w.run(40);
    assert!(died(&events, man));
    w.run(200);
    assert_eq!(w.get(dog).x, centre(30));
}

#[test]
fn hunter_attack_move_limits_pursuit_to_the_range_only_weapon() {
    for (kind, victim) in [(PUP, MAN), (BOT, TANK)] {
        let mut w = World::new();
        w.keep_sides();
        w.sim.configure_attack_move_ranges(&kinds(), &w.rules);
        let hunter = w.unit(kind, P, 10, 10);
        let prey = w.unit(victim, N, 15, 10);
        let goal = (centre(10), centre(30));
        let events = w.step(&[
            Command::AttackMove {
                id: hunter,
                x: goal.0,
                y: goal.1,
            },
            Command::AssignOwner { id: prey, owner: E },
        ]);
        assert_eq!(w.get(hunter).attack, Some(prey), "scanner edge");
        assert!(!fired_by(&events, hunter), "the scanner is not fired");
        eprintln!("hunter kind {kind} acquired the victim five cells away without firing");

        let events = w.step(&[]);
        assert_eq!(
            w.get(hunter).attack,
            Some(prey),
            "still within scanner range"
        );
        assert!(!fired_by(&events, hunter));

        let x = w.get(hunter).x + Fix::from_int(6);
        w.sim.units.iter_mut().find(|u| u.id == prey).unwrap().x = x;
        let save = w.sim.save_bytes().unwrap();
        let mut resumed = Sim::from_save_bytes(&save).unwrap();
        resumed.step(&[]);
        let events = w.step(&[]);
        assert_eq!(resumed.state_hash(), w.sim.state_hash());
        assert_eq!(resumed.drain_events(), events);
        let u = w.get(hunter);
        assert_eq!(u.attack, None, "six cells is beyond the scanner");
        assert_eq!(u.guard, Some(goal));
        assert_eq!(u.target, Some(goal));
        eprintln!("hunter kind {kind} resumed the order at six cells after reload");
    }

    let mut w = World::with_rules(true, "[Nose]\nNeverUse=no\n");
    w.keep_sides();
    w.sim.configure_attack_move_ranges(&kinds(), &w.rules);
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit(MAN, N, 15, 10);
    w.step(&[
        Command::AttackMove {
            id: dog,
            x: centre(10),
            y: centre(30),
        },
        Command::AssignOwner { id: man, owner: E },
    ]);
    assert!(
        w.get(dog).attack.is_none(),
        "an ordinary secondary lends no range"
    );
}

#[test]
fn a_dog_bites_its_own_side_only_when_ordered() {
    let mut w = World::new();
    let dog = w.unit(PUP, P, 10, 10);
    let own = w.unit(MAN, P, 11, 10);
    w.run(3);
    assert!(w.there(own) && w.there(dog));
    w.attack(dog, own);
    let events = w.run(5);
    assert!(died(&events, own) && w.there(dog));
}

#[test]
fn a_neutral_dog_and_a_neutral_victim_are_left_alone() {
    let mut w = World::new();
    let stray = w.unit(PUP, N, 10, 10);
    let man = w.unit(MAN, E, 11, 10);
    let mine = w.unit(PUP, P, 30, 30);
    let passer = w.unit(MAN, N, 31, 30);
    w.run(5);
    assert!(w.there(stray) && w.there(man) && w.there(passer));
    assert_eq!(w.get(mine).attack, None);
}

#[test]
fn a_drone_gets_inside_and_bites_on_its_reload_clock_until_the_vehicle_dies() {
    let mut w = World::new();
    w.keep_sides();
    let tank = w.unit_hp(TANK, E, 11, 10, 100);
    let drone = w.unit(BOT, P, 10, 10);
    let mut bites = Vec::new();
    let mut events = w.arrival.clone();
    for _ in 0..60 {
        if events.contains(&Event::Hit {
            target: tank,
            damage: 20,
            building_owner: None,
        }) {
            bites.push(w.sim.tick());
        }
        if died(&events, tank) {
            break;
        }
        if !bites.is_empty() {
            assert!(!w.there(drone) && w.hidden(drone));
            assert_eq!(w.sim.parasite_in(tank), Some(drone));
        }
        events = w.step(&[]);
    }
    let first = bites[0];
    assert_eq!(bites, (0..5).map(|n| first + 9 * n).collect::<Vec<_>>());
    assert!(!died(&events, drone));
    let u = w.get(drone);
    assert_eq!((u.x, u.y, u.hp), (centre(11), centre(10), 200));
    assert_eq!((u.attack, u.target, u.cooldown), (None, None, 0));
    assert_eq!(w.sim.parasite_in(tank), None);
}

#[test]
fn the_drone_goes_straight_on_to_the_next_vehicle() {
    let mut w = World::new();
    w.keep_sides();
    let first = w.unit_hp(TANK, E, 11, 10, 20);
    let second = w.unit_hp(TANK, E, 12, 10, 200);
    let drone = w.unit(BOT, P, 10, 10);
    w.run(20);
    assert!(!w.there(first));
    assert_eq!(w.sim.parasite_in(second), Some(drone));
}

#[test]
fn a_ridden_vehicle_still_drives_and_shoots_and_cannot_hit_its_rider() {
    let mut w = World::new();
    w.keep_sides();
    let (tank, drone) = w.infested_tank();
    w.unit(MAN, E, 20, 23);
    // Long enough for the gun to reload from the shot it had at the drone.
    let events = w.run(25);
    assert!(fired_by(&events, tank));
    assert!(!w.sim.can_attack_target(w.get(tank), drone));
    w.step(&[Command::Move {
        id: tank,
        x: centre(30),
        y: centre(20),
    }]);
    w.run(40);
    assert!(w.get(tank).x > centre(23));
    assert_eq!(w.sim.parasite_in(tank), Some(drone));
}

#[test]
fn a_drone_kills_any_soldier_at_once() {
    let mut w = World::new();
    w.keep_sides();
    let drone = w.unit(BOT, P, 10, 10);
    let ogre = w.unit_hp(OGRE, E, 11, 10, 900);
    let events = w.run(5);
    assert!(died(&events, ogre));
    assert_eq!((w.get(drone).x, w.get(drone).y), (centre(11), centre(10)));
}

#[test]
fn some_types_refuse_a_parasite_and_buildings_are_never_entered() {
    let mut w = World::with_rules(
        true,
        "[Worm]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
    );
    let drone = w.unit(BOT, P, 10, 10);
    let eel = w.unit(EEL, E, 11, 10);
    let other = w.unit(BOT, E, 10, 11);
    let hut = w.building(HUT, E, 12, 11);
    for refused in [eel, other, hut] {
        assert!(!w.sim.can_attack_target(w.get(drone), refused), "{refused}");
        let events = w.attack(drone, refused);
        assert!(!fired_by(&events, drone));
    }
}

#[test]
fn one_vehicle_holds_one_rider() {
    let mut w = World::new();
    w.keep_sides();
    let first = w.unit(BOT, P, 10, 10);
    let second = w.unit(BOT, P, 12, 10);
    let tank = w.unit_hp(TANK, E, 11, 10, 2000);
    assert!(fired_by(&w.arrival, first) && fired_by(&w.arrival, second));
    w.run(6);
    assert_eq!(w.sim.parasite_in(tank), Some(first));
    assert!(w.there(second) && !w.hidden(second));
    assert_eq!(w.get(second).attack, None);
    assert!(!w.sim.can_attack_target(w.get(second), tank));
    let events = w.attack(second, tank);
    assert!(!fired_by(&events, second));
}

#[test]
fn a_dog_whose_prey_dies_in_mid_air_still_lands() {
    let mut w = World::new();
    w.keep_sides();
    let dog = w.unit(PUP, P, 10, 10);
    let man = w.unit(MAN, E, 11, 10);
    assert!(w.hidden(dog));
    let events = w.step(&[Command::Destroy { id: man }]);
    assert!(!died(&events, dog));
    assert!(w.there(dog) && !w.hidden(dog));
    assert!(w.sim.projectiles().is_empty());
}

#[test]
fn the_blast_of_a_victim_catches_the_dog_that_landed_on_it() {
    let mut w = World::new();
    w.keep_sides();
    let dog = w.unit_hp(PUP, P, 10, 10, 50);
    let bomb = w.unit(BANG, E, 11, 10);
    let events = w.run(6);
    assert!(died(&events, bomb) && died(&events, dog));
    assert!(!w.there(dog) && !w.hidden(dog));
}

#[test]
fn an_engineer_and_a_dog_can_reach_one_soldier_on_one_tick() {
    let mut w = World::new();
    w.keep_sides();
    let first = w.unit(PUP, P, 10, 10);
    let second = w.unit(PUP, P, 12, 10);
    let man = w.unit(MAN, E, 11, 10);
    let events = w.run(8);
    assert!(died(&events, man));
    assert!(w.there(first) && w.there(second));
    assert_ne!(
        crate::garrison::cell(w.get(first)),
        crate::garrison::cell(w.get(second))
    );
}
