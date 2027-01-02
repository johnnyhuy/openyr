use crate::{
    terrain::{Ground, Loco},
    Command, Event, Fix, Role, Sim, TerrainGrid, UnitSpec, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::{Decimal, Rules};

const KINDS: [&str; 19] = [
    "Tank", "Boat", "Jet", "Man", "Ivan", "Eng", "Bot", "Cheap", "Depot", "Side", "Yard", "Plant",
    "Gen", "Hut", "Mill", "Fence", "Stone", "Prime", "Brain",
];
const TANK: u16 = 0;
const BOAT: u16 = 1;
const JET: u16 = 2;
const MAN: u16 = 3;
const IVAN: u16 = 4;
const ENG: u16 = 5;
const BOT: u16 = 6;
const CHEAP: u16 = 7;
const DEPOT: u16 = 8;
const SIDE: u16 = 9;
const YARD: u16 = 10;
const PLANT: u16 = 11;
const GEN: u16 = 12;
const HUT: u16 = 13;
const MILL: u16 = 14;
const FENCE: u16 = 15;
const STONE: u16 = 16;
const PRIME: u16 = 17;
const BRAIN: u16 = 18;

const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;

/// Names and numbers of this test's own. A step is 10 health every
/// `.01 * 900 = 9` ticks for a fifth of a tenth-of-a-step of the price:
/// a Tank pays 900 / (400 / 10) = 22, times 20% = 4.
const RULES: &str = "\
[General]\nRepairStep=10\nURepairRate=.01\nRepairPercent=20%\n\
VeteranRatio=3\nVeteranCap=2\n\
[Warheads]\n0=Boom\n\
[InfantryTypes]\n0=Man\n1=Ivan\n2=Eng\n3=Prime\n\
[VehicleTypes]\n0=Tank\n1=Boat\n2=Jet\n3=Bot\n4=Cheap\n5=Brain\n\
[BuildingTypes]\n0=Depot\n1=Side\n2=Yard\n3=Plant\n4=Gen\n5=Hut\n6=Mill\n7=Fence\n8=Stone\n\
[Tank]\nCost=900\nStrength=400\nPrimary=Gun\nCrusher=yes\nBuildLimit=1\n\
[Prime]\nPrimary=Super\nStrength=100\n[Brain]\nCost=900\nStrength=400\nPrimary=Many\n\
[Super]\nDamage=1\nROF=30\nRange=6\nProjectile=Inviso\nWarhead=Ctl\n\
[Many]\nDamage=2\nROF=3\nRange=6\nProjectile=Inviso\nWarhead=Ctl\nInfiniteMindControl=yes\n\
[Ctl]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Fence]\nWall=yes\nCrushable=yes\nStrength=100\n[Stone]\nWall=yes\nStrength=100\n\
[Boat]\nCost=1000\nStrength=600\nNaval=yes\n\
[Jet]\nCost=900\nStrength=400\nConsideredAircraft=yes\n\
[Cheap]\nCost=10\nStrength=400\nPassengers=2\nSizeLimit=2\n\
[Man]\nStrength=100\nSize=1\n\
[Ivan]\nIvan=yes\nPrimary=Bomber\nStrength=100\nAttackCursorOnFriendlies=yes\n\
[Eng]\nEngineer=yes\nBombSight=4\nStrength=100\n\
[Bot]\nCost=500\nStrength=200\nPrimary=Jump\nSecondary=Nose\nParasiteable=no\n\
[Depot]\nUnitRepair=yes\nCapturable=yes\nImmuneToPsionics=no\n[Side]\nUnitRepair=yes\n[Yard]\nUnitRepair=yes\nNaval=yes\n\
[Plant]\nUnitRepair=yes\nPowered=yes\n[Mill]\nGrinding=yes\n[Gen]\n[Hut]\n\
[Gun]\nDamage=30\nROF=20\nRange=5\nProjectile=Inviso\nWarhead=Lead\n\
[Bomber]\nDamage=400\nROF=50\nRange=1.5\nProjectile=Inviso\nWarhead=Stick\n\
[Jump]\nDamage=20\nROF=2000\nRange=1.8\nProjectile=Hop\nSpeed=30\nWarhead=Worm\nLimboLaunch=yes\n\
[Nose]\nDamage=1\nRange=5\nNeverUse=yes\nProjectile=Inviso\nWarhead=Lead\n\
[Inviso]\nInviso=yes\n[Hop]\nROT=8\n\
[Stick]\nIvanBomb=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Worm]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Lead]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Boom]\nCellSpread=1\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[CombatDamage]\nIvanWarhead=Boom\nIvanDamage=450\nIvanTimedDelay=450\nIvanIconFlickerRate=8\n";

const ART: &str = "[Side]\nDockingOffset0=256,0,0\n[Yard]\nDockingOffset0=384,-128,0\n";

fn kinds() -> Vec<String> {
    KINDS.map(str::to_owned).to_vec()
}

fn centre(c: i32) -> Fix {
    Fix::from_int(c) + Fix::from_raw(128)
}

struct World {
    sim: Sim,
    rules: Rules,
    /// Every event with the tick that raised it.
    log: Vec<(u64, Event)>,
}

impl World {
    fn new() -> Self {
        Self::with(true)
    }

    fn with(depots: bool) -> Self {
        let rules = Rules::load(&IniFile::parse(RULES), &IniFile::parse(ART));
        let kinds = kinds();
        let mut sim = Sim::new(5);
        let mut grid = TerrainGrid::new(0, 0, 60, 60);
        for y in 28..46 {
            for x in 24..48 {
                grid.cell_mut(x, y).unwrap().ground = Ground::Water;
            }
        }
        sim.set_terrain(grid);
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_engineers(&kinds, &rules);
        sim.configure_transports(&kinds, &rules);
        sim.configure_explosions(&kinds, &rules);
        sim.configure_support(&kinds, &rules);
        sim.configure_demolitions(&kinds, &rules);
        sim.configure_parasites(&kinds, &rules);
        sim.configure_mind_control(&kinds, &rules);
        if depots {
            sim.configure_depots(&kinds, &rules);
        }
        sim.set_credits_of(P, 1000);
        let mut world = Self {
            sim,
            rules,
            log: Vec::new(),
        };
        // Someone far away keeps each side on the field.
        world.building(HUT, E, 55, 2);
        world.building(HUT, P, 2, 55);
        world
    }

    /// Both copies of the match must go on alike from a save on any tick.
    fn step(&mut self, commands: &[Command]) {
        let bytes = self.sim.save_bytes().unwrap();
        let mut copy = Sim::from_save_bytes(&bytes).unwrap();
        assert_eq!(copy.state_hash(), self.sim.state_hash());
        let tick = self.sim.tick();
        copy.step(commands);
        self.sim.step(commands);
        assert_eq!(copy.state_hash(), self.sim.state_hash(), "tick {tick}");
        assert_eq!(copy.save_bytes().unwrap(), self.sim.save_bytes().unwrap());
        let events = self.sim.drain_events();
        self.log.extend(events.into_iter().map(|e| (tick, e)));
    }

    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step(&[]);
        }
    }

    fn unit(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let weapon = (t.primary.as_deref()).and_then(|w| WeaponSpec::from_rules(&self.rules, w));
        let loco = match kind {
            MAN | IVAN | ENG | PRIME => Loco::Foot,
            BOAT => Loco::Ship,
            _ => Loco::Track,
        };
        let spec = UnitSpec {
            loco,
            speed: Fix::from_raw(64),
            hp: t.strength.unwrap(),
            armor: 0,
            weapon,
            role: Role::Combat,
        };
        self.sim.spawn_owned(kind, &spec, (x, y), owner)
    }

    fn damaged(&mut self, kind: u16, owner: u8, x: u16, y: u16, hp: i64) -> u32 {
        let id = self.unit(kind, owner, x, y);
        self.set_hp(id, hp);
        id
    }

    fn set_hp(&mut self, id: u32, hp: i64) {
        self.sim.units.iter_mut().find(|u| u.id == id).unwrap().hp = hp;
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16) -> u32 {
        let id = self.sim.next_id_peek();
        let (side, power, role) = match kind {
            YARD => (4, 0, Role::Shipyard),
            PLANT => (3, -50, Role::Combat),
            GEN => (2, 100, Role::Combat),
            HUT => (2, 0, Role::Combat),
            _ => (3, 0, Role::Combat),
        };
        self.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w: side,
            h: side,
            hp: 900,
            armor: 7,
            power,
            owner,
            role,
        }]);
        id
    }

    fn get(&self, id: u32) -> &crate::Unit {
        self.sim.ground_unit(id).unwrap()
    }

    fn hp(&self, id: u32) -> i64 {
        self.get(id).hp
    }

    fn at(&self, id: u32) -> (i32, i32) {
        (self.get(id).x.to_int_floor(), self.get(id).y.to_int_floor())
    }

    fn credits(&self) -> i64 {
        self.sim.credits_of(P)
    }

    fn enter(&mut self, id: u32, building: u32) {
        self.step(&[Command::EnterBuilding { id, building }]);
    }

    fn can_enter(&self, id: u32, building: u32) -> bool {
        let b = self.sim.buildings().iter().find(|b| b.id == building);
        self.sim.can_enter_support(self.get(id), b.unwrap())
    }

    fn move_to(&mut self, id: u32, x: i32, y: i32) {
        self.step(&[Command::Move {
            id,
            x: centre(x),
            y: centre(y),
        }]);
    }

    /// The tick of the first such event, running until it comes.
    fn wait_for(&mut self, event: Event) -> u64 {
        for _ in 0..600 {
            if let Some(&(tick, _)) = self.log.iter().find(|(_, e)| *e == event) {
                return tick;
            }
            self.step(&[]);
        }
        panic!("no {event:?}");
    }

    fn happened(&self, event: Event) -> bool {
        self.log.iter().any(|(_, e)| *e == event)
    }

    /// Send a damaged vehicle to a depot and wait until it is on the dock.
    fn dock(&mut self, id: u32, building: u32) -> u64 {
        self.enter(id, building);
        self.wait_for(Event::DockStarted { id, building })
    }

    /// A controller of `side` takes `target` and stays where it is.
    fn take(&mut self, kind: u16, side: u8, x: u16, y: u16, target: u32) -> u32 {
        let controller = self.unit(kind, side, x, y);
        self.order_take(controller, target);
        controller
    }

    fn order_take(&mut self, controller: u32, target: u32) {
        self.step(&[Command::Attack {
            id: controller,
            target,
        }]);
        for _ in 0..90 {
            if (self.sim.mind_links()).any(|l| (l.controller, l.victim) == (controller, target)) {
                return;
            }
            self.step(&[]);
        }
        panic!("{target} was never taken");
    }

    fn owner(&self, id: u32) -> u8 {
        let building = self.sim.buildings().iter().find(|b| b.id == id);
        building.map_or_else(|| self.get(id).owner, |b| b.owner)
    }

    fn capture(&mut self, depot: u32, x: u16, y: u16) {
        let engineer = self.unit(ENG, P, x, y);
        self.step(&[Command::Engineer {
            id: engineer,
            building: depot,
            action: crate::EngineerAction::Capture,
        }]);
        for _ in 0..60 {
            if self.owner(depot) == P {
                return;
            }
            self.step(&[]);
        }
        panic!("the depot was never captured");
    }

    fn set_rally(&mut self, id: u32, cell: (u16, u16)) -> Option<(u16, u16)> {
        self.step(&[Command::SetRally { id, cell }]);
        (self.sim.buildings().iter().find(|b| b.id == id))
            .unwrap()
            .rally
    }

    /// Run until the vehicle on the dock is driving off it.
    fn until_leaving(&mut self, id: u32, building: u32) {
        self.wait_for(Event::UnitRepaired { id, building });
        assert_eq!(self.sim.docked_at(id), Some(building));
        assert!(self.get(id).walking_out());
    }

    /// Run until the vehicle stands still off every foundation.
    fn settle(&mut self, id: u32) {
        for _ in 0..600 {
            self.step(&[]);
            let (x, y) = self.at(id);
            let u = self.get(id);
            let inside = self.sim.buildings().iter().any(|b| {
                (i32::from(b.cell.0)..i32::from(b.cell.0 + b.size.0)).contains(&x)
                    && (i32::from(b.cell.1)..i32::from(b.cell.1 + b.size.1)).contains(&y)
            });
            if !inside
                && u.target.is_none()
                && u.path.is_empty()
                && self.sim.docked_at(id).is_none()
            {
                return;
            }
        }
        panic!("{id} is still on the move");
    }

    /// An Ivan of `side` sticks a bomb on `target` and walks away.
    fn bomb(&mut self, side: u8, x: u16, y: u16, target: u32) {
        let ivan = self.unit(IVAN, side, x, y);
        self.step(&[Command::Attack { id: ivan, target }]);
        for _ in 0..80 {
            if self.sim.bomb_on(target).is_some() {
                self.step(&[Command::Remove { id: ivan }]);
                return;
            }
            self.step(&[]);
        }
        panic!("the bomb was never stuck");
    }

    fn infest(&mut self, host: u32) -> u32 {
        let (x, y) = self.at(host);
        let drone = self.unit(BOT, E, x as u16 + 1, y as u16);
        self.step(&[Command::Attack {
            id: drone,
            target: host,
        }]);
        for _ in 0..30 {
            if self.sim.parasite_in(host) == Some(drone) {
                return drone;
            }
            self.step(&[]);
        }
        panic!("the drone never got in");
    }
}

/// Health and credits on each tick the health changed, counted from the dock.
fn steps(w: &mut World, tank: u32, from: u64, until: i64) -> Vec<(u64, i64, i64)> {
    let mut seen = Vec::new();
    let mut last = w.hp(tank);
    while last < until {
        let tick = w.sim.tick();
        assert!(tick < from + 400, "never reached {until}: {seen:?}");
        w.step(&[]);
        if w.hp(tank) != last {
            last = w.hp(tank);
            seen.push((tick - from, last, w.credits()));
        }
    }
    seen
}

#[test]
fn a_damaged_tank_drives_on_gains_a_step_at_a_time_and_drives_off() {
    let mut w = World::new();
    assert!(w.sim.repairs_units());
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 365);
    assert!(w.can_enter(tank, depot));
    let docked = w.dock(tank, depot);
    assert_eq!((w.get(tank).x, w.get(tank).y), (centre(21), centre(21)));
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    assert_eq!(w.sim.repair_time(depot), Some(0));
    assert_eq!((w.hp(tank), w.credits()), (365, 1000));
    assert_eq!(
        steps(&mut w, tank, docked, 400),
        [
            (9, 375, 996),
            (18, 385, 992),
            (27, 395, 988),
            (36, 400, 984)
        ]
    );
    let done = w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    assert_eq!(done, docked + 36);
    assert_eq!(w.sim.repair_time(depot), None);
    w.settle(tank);
    w.run(40);
    assert_eq!((w.hp(tank), w.credits()), (400, 984));
    assert_eq!(w.sim.docked_at(tank), None);
}

#[test]
fn the_dock_is_where_the_art_puts_it() {
    let mut w = World::new();
    let depot = w.building(SIDE, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 390);
    w.dock(tank, depot);
    assert_eq!((w.get(tank).x, w.get(tank).y), (centre(22), centre(21)));
}

#[test]
fn a_repair_waits_for_money_and_goes_on_the_tick_it_has_it() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 365);
    w.sim.set_credits_of(P, 9);
    let docked = w.dock(tank, depot);
    assert_eq!(
        steps(&mut w, tank, docked, 385),
        [(9, 375, 5), (18, 385, 1)]
    );
    w.run(100);
    assert_eq!((w.hp(tank), w.credits()), (385, 1));
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    w.sim.set_credits_of(P, 100);
    let back = w.sim.tick();
    assert_eq!(steps(&mut w, tank, back, 400), [(0, 395, 96), (9, 400, 92)]);
    w.settle(tank);
}

#[test]
fn a_step_costs_at_least_one_credit() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let cart = w.damaged(CHEAP, P, 14, 21, 380);
    let docked = w.dock(cart, depot);
    assert_eq!(
        steps(&mut w, cart, docked, 400),
        [(9, 390, 999), (18, 400, 998)]
    );
}

#[test]
fn a_step_drops_the_fraction_twice() {
    // 556 / 40 is 13.9. 15% of 13 is under two credits, 15% of 13.9 is not.
    let text = RULES
        .replace("RepairPercent=20%", "RepairPercent=15%")
        .replace("[Tank]\nCost=900", "[Tank]\nCost=556");
    let rules = Rules::load(&IniFile::parse(&text), &IniFile::parse(ART));
    let mut w = World::new();
    w.sim.configure_depots(&kinds(), &rules);
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 380);
    let docked = w.dock(tank, depot);
    assert_eq!(
        steps(&mut w, tank, docked, 400),
        [(9, 390, 999), (18, 400, 998)]
    );
}

#[test]
fn two_sent_at_once_take_turns() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let first = w.damaged(TANK, P, 14, 20, 380);
    let second = w.damaged(TANK, P, 14, 23, 380);
    w.step(&[
        Command::EnterBuilding {
            id: first,
            building: depot,
        },
        Command::EnterBuilding {
            id: second,
            building: depot,
        },
    ]);
    let mut waited = false;
    for _ in 0..300 {
        w.step(&[]);
        let docked = [first, second].map(|id| w.sim.docked_at(id).is_some());
        assert_ne!(docked, [true, true], "one pad, one vehicle");
        waited |= docked[0] != docked[1];
    }
    assert!(waited);
    let started = |w: &World, id| {
        let event = Event::DockStarted {
            id,
            building: depot,
        };
        w.log.iter().find(|(_, e)| *e == event).unwrap().0
    };
    let done = |w: &World, id| {
        let event = Event::UnitRepaired {
            id,
            building: depot,
        };
        w.log.iter().find(|(_, e)| *e == event).unwrap().0
    };
    let (a, b) = (started(&w, first), started(&w, second));
    let (early, late) = if a < b { (first, b) } else { (second, a) };
    assert!(late > done(&w, early), "the second waits for the pad");
    assert_eq!((w.hp(first), w.hp(second), w.credits()), (400, 400, 984));
    for id in [first, second] {
        w.settle(id);
    }
}

#[test]
fn a_new_order_takes_the_vehicle_off_with_what_it_gained() {
    for stop in [false, true] {
        let mut w = World::new();
        let depot = w.building(DEPOT, P, 20, 20);
        let tank = w.damaged(TANK, P, 14, 21, 300);
        let docked = w.dock(tank, depot);
        steps(&mut w, tank, docked, 320);
        if stop {
            w.step(&[Command::Stop { id: tank }]);
        } else {
            w.move_to(tank, 40, 21);
        }
        w.settle(tank);
        if !stop {
            assert_eq!(w.at(tank), (40, 21));
        }
        w.run(40);
        assert_eq!((w.hp(tank), w.credits()), (320, 992), "stop {stop}");
        assert_eq!(w.sim.docked_at(tank), None);
        assert_eq!(w.sim.repair_time(depot), None);
    }
}

#[test]
fn a_depot_that_goes_leaves_the_vehicle_where_it_stands() {
    for sell in [false, true] {
        let mut w = World::new();
        let depot = w.building(DEPOT, P, 20, 20);
        let tank = w.damaged(TANK, P, 14, 21, 300);
        let docked = w.dock(tank, depot);
        steps(&mut w, tank, docked, 320);
        if sell {
            w.step(&[Command::Sell {
                id: depot,
                cost: 800,
                percent: Decimal::HALF,
            }]);
        } else {
            w.step(&[Command::Destroy { id: depot }]);
        }
        assert!(!w.sim.buildings().iter().any(|b| b.id == depot), "{sell}");
        let credits = w.credits();
        w.run(40);
        assert_eq!(w.sim.docked_at(tank), None);
        assert_eq!(
            (w.hp(tank), w.credits(), w.at(tank)),
            (320, credits, (21, 21))
        );
        w.move_to(tank, 40, 21);
        w.settle(tank);
        assert_eq!(w.at(tank), (40, 21));
    }
}

#[test]
fn a_captured_depot_takes_the_vehicle_on_its_dock_along() {
    // Only the player's engineers capture, so the computer's tank is the one
    // on the dock.
    let mut w = World::new();
    w.sim.configure_build_limits(&kinds(), &w.rules);
    w.sim.configure_veterancy(&kinds(), &w.rules);
    w.sim.configure_scores(&kinds(), &w.rules);
    let depot = w.building(DEPOT, E, 20, 20);
    let tank = w.damaged(TANK, E, 14, 21, 100);
    w.sim
        .units
        .iter_mut()
        .find(|u| u.id == tank)
        .unwrap()
        .experience = 700;
    w.sim.set_credits_of(E, 1000);
    let docked = w.dock(tank, depot);
    steps(&mut w, tank, docked, 120);
    // One of each side was after it.
    let hunter = w.unit(CHEAP, P, 27, 27);
    let friend = w.unit(CHEAP, E, 27, 25);
    for id in [hunter, friend] {
        w.sim.units.iter_mut().find(|u| u.id == id).unwrap().attack = Some(tank);
    }
    assert!(w.sim.within_build_limit(P, TANK));
    w.capture(depot, 23, 21);
    assert_eq!(w.owner(tank), P);
    // Both are captured, so the score has both.
    let (taker, loser) = (w.sim.tally(P).unwrap(), w.sim.tally(E).unwrap());
    assert_eq!((taker.killed.units, taker.killed.buildings), (1, 1));
    assert_eq!((loser.lost.units, loser.lost.buildings), (1, 1));
    assert_eq!(w.get(tank).experience, 700);
    assert_eq!(w.get(hunter).attack, None);
    assert_eq!(w.get(friend).attack, None);
    assert!(!w.sim.within_build_limit(P, TANK));
    // The repair goes on, and the new side pays for the rest of it.
    assert!(w.sim.repair_time(depot).is_some());
    let (hp, old, new) = (w.hp(tank), w.sim.credits_of(E), w.credits());
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    assert_eq!(w.sim.credits_of(E), old);
    assert_eq!(new - w.credits(), (400 - hp + 9) / 10 * 4);
    w.settle(tank);
    w.move_to(tank, 40, 21);
    w.settle(tank);
    assert_eq!(w.at(tank), (40, 21));
}

#[test]
fn a_captured_transport_takes_its_passengers_along() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let carrier = w.damaged(CHEAP, P, 14, 21, 100);
    let man = w.unit(MAN, P, 14, 22);
    w.step(&[Command::Board { id: man, carrier }]);
    w.run(100);
    w.dock(carrier, depot);
    w.take(PRIME, E, 26, 21, depot);
    assert_eq!(w.owner(carrier), E);
    // They keep their own side, as in a transport taken by mind control.
    assert_eq!(w.sim.passengers(carrier).len(), 1);
    assert_eq!(w.sim.passengers(carrier)[0].owner, P);
    // The new side cannot let them out, and they get out of the wreck. On a
    // standing depot there would be no room beside it for them.
    w.step(&[Command::Unload { id: carrier }]);
    w.run(20);
    assert!(w.sim.ground_unit(man).is_none());
    w.step(&[Command::Destroy { id: depot }]);
    w.step(&[Command::Destroy { id: carrier }]);
    assert_eq!(w.owner(man), P);
}

#[test]
fn a_transport_that_goes_neutral_with_its_depot_keeps_its_passengers() {
    let mut w = World::new();
    let depot = w.building(DEPOT, crate::OWNER_NEUTRAL, 20, 20);
    let carrier = w.damaged(CHEAP, P, 14, 21, 100);
    let man = w.unit(MAN, P, 14, 22);
    w.step(&[Command::Board { id: man, carrier }]);
    w.run(100);
    let prime = w.take(PRIME, P, 26, 21, depot);
    w.dock(carrier, depot);
    w.step(&[Command::Destroy { id: prime }]);
    w.run(20);
    assert_eq!(w.owner(depot), crate::OWNER_NEUTRAL);
    assert_eq!(w.owner(carrier), crate::OWNER_NEUTRAL);
    assert_eq!(w.sim.passengers(carrier)[0].owner, P);
}

#[test]
fn a_controlled_depot_takes_the_vehicle_and_gives_back_one_still_on_it() {
    for stays in [true, false] {
        let mut w = World::new();
        let depot = w.building(DEPOT, E, 20, 20);
        let tank = w.damaged(TANK, E, 14, 21, 20);
        w.sim.set_credits_of(E, 1000);
        let docked = w.dock(tank, depot);
        steps(&mut w, tank, docked, 30);
        let prime = w.take(PRIME, P, 26, 21, depot);
        assert_eq!(w.owner(tank), P, "{stays}");
        let (hp, old) = (w.hp(tank), w.sim.credits_of(E));
        w.run(30);
        assert!(w.hp(tank) > hp);
        assert_eq!(w.sim.credits_of(E), old);
        if !stays {
            w.move_to(tank, 14, 21);
            w.settle(tank);
        }
        w.step(&[Command::Destroy { id: prime }]);
        w.run(2);
        assert_eq!(w.owner(depot), E);
        assert_eq!(w.owner(tank), if stays { E } else { P });
        if stays {
            let (hp, new) = (w.hp(tank), w.credits());
            w.run(30);
            assert!(w.hp(tank) > hp);
            assert_eq!(w.credits(), new);
        }
    }
}

#[test]
fn a_captured_vehicle_waiting_on_the_dock_forgets_its_order() {
    let mut w = World::new();
    let depot = w.building(DEPOT, E, 20, 20);
    let tank = w.damaged(TANK, E, 14, 21, 200);
    w.sim.set_credits_of(E, 1000);
    w.dock(tank, depot);
    w.wall(around_the_depot(), true);
    w.move_to(tank, 14, 21);
    w.run(40);
    assert!(w.get(tank).target.is_some(), "the order waits with it");
    w.take(PRIME, P, 26, 21, depot);
    assert_eq!(w.owner(tank), P);
    assert_eq!(w.get(tank).target, None);
    w.wall([(19, 21)].into_iter(), false);
    w.settle(tank);
    assert_ne!(w.at(tank), (14, 21));
}

#[test]
fn a_vehicle_driving_on_or_off_keeps_its_side() {
    for leaving in [false, true] {
        let mut w = World::new();
        let depot = w.building(DEPOT, E, 20, 20);
        let tank = w.damaged(TANK, E, 14, 21, 380);
        w.sim.set_credits_of(E, 1000);
        if leaving {
            w.dock(tank, depot);
            w.until_leaving(tank, depot);
        } else {
            w.half_way_on(tank, depot);
        }
        w.sim.change_sides(depot, P);
        w.sim.settle_docks();
        assert_eq!(w.owner(tank), E, "{leaving}");
        w.settle(tank);
        assert_eq!(w.owner(tank), E, "{leaving}");
    }
}

#[test]
fn a_dock_does_not_hand_over_a_vehicle_that_was_not_its_owners() {
    // Given to a third side with no way out, it waits on the dock.
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 380);
    w.dock(tank, depot);
    w.wall(around_the_depot(), true);
    w.step(&[Command::AssignOwner { id: tank, owner: 2 }]);
    w.run(4);
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    w.sim.change_sides(depot, E);
    assert_eq!((w.owner(depot), w.owner(tank)), (E, 2));
}

#[test]
fn a_controlled_vehicle_on_a_dock_stays_with_its_controller() {
    let mut w = World::new();
    let depot = w.building(DEPOT, E, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 100);
    w.take(PRIME, E, 10, 21, tank);
    w.sim.set_credits_of(E, 1000);
    w.dock(tank, depot);
    w.capture(depot, 23, 21);
    assert_eq!(w.owner(tank), E);
    assert!(w.sim.mind_links().any(|l| l.victim == tank));
    w.settle(tank);
    assert_eq!(w.owner(tank), E);
}

#[test]
fn a_captured_vehicle_lets_go_of_those_it_held() {
    let mut w = World::new();
    let depot = w.building(DEPOT, E, 20, 20);
    let brain = w.damaged(BRAIN, E, 14, 21, 100);
    let man = w.unit(MAN, P, 14, 24);
    w.order_take(brain, man);
    assert_eq!(w.owner(man), E);
    w.sim.set_credits_of(E, 1000);
    w.dock(brain, depot);
    w.capture(depot, 23, 21);
    assert_eq!((w.owner(brain), w.owner(man)), (P, P));
    assert_eq!(w.sim.mind_links().count(), 0);
}

#[test]
fn a_controller_taken_while_on_the_depot_it_holds_lets_everything_go() {
    let mut w = World::new();
    let depot = w.building(DEPOT, E, 20, 20);
    let tank = w.unit(TANK, E, 16, 26);
    let brain = w.damaged(BRAIN, P, 16, 21, 100);
    w.order_take(brain, depot);
    w.order_take(brain, tank);
    w.dock(brain, depot);
    w.take(PRIME, E, 26, 21, brain);
    assert_eq!((w.owner(depot), w.owner(tank), w.owner(brain)), (E, E, E));
}

#[test]
fn a_depot_sends_a_repaired_vehicle_to_its_rally_point() {
    // One that can be captured, and one that cannot.
    for kind in [DEPOT, SIDE] {
        let mut w = World::new();
        let depot = w.building(kind, P, 20, 20);
        let tank = w.damaged(TANK, P, 14, 21, 380);
        assert_eq!(w.set_rally(depot, (14, 14)), Some((14, 14)), "{kind}");
        w.dock(tank, depot);
        w.wait_for(Event::UnitRepaired {
            id: tank,
            building: depot,
        });
        w.settle(tank);
        assert_eq!(w.at(tank), (14, 14), "{kind}");
    }
}

#[test]
fn a_depot_rally_point_is_refused_where_nothing_could_go() {
    let mut w = World::new();
    w.sim.configure_walls(&kinds(), &w.rules);
    let depot = w.building(DEPOT, P, 20, 20);
    let enemy = w.building(DEPOT, E, 20, 10);
    let hut = w.building(HUT, P, 30, 20);
    // Water, its own foundation, another side and a building with no dock.
    for (id, cell) in [
        (depot, (30, 30)),
        (depot, (21, 21)),
        (enemy, (14, 14)),
        (hut, (14, 14)),
    ] {
        assert_eq!(w.set_rally(id, cell), None, "{id} {cell:?}");
    }
    // What drives out crushes fences, and no stone.
    w.sim.place_map_wall(12, 12, STONE, 0);
    assert_eq!(w.set_rally(depot, (12, 12)), None);
    w.sim.place_map_wall(13, 13, FENCE, 0);
    assert_eq!(w.set_rally(depot, (13, 13)), Some((13, 13)));
    w.step(&[Command::Stop { id: depot }]);
    assert_eq!(w.set_rally(depot, (30, 30)), None);

    // A dock for ships that builds none takes a point on water.
    let pad = w.building(YARD, P, 30, 32);
    let building = w.sim.buildings.iter_mut().find(|b| b.id == pad);
    building.unwrap().role = Role::Combat;
    assert_eq!(w.set_rally(pad, (14, 14)), None);
    assert_eq!(w.set_rally(pad, (28, 34)), Some((28, 34)));

    let mut old = World::with(false);
    let depot = old.building(DEPOT, P, 20, 20);
    assert_eq!(old.set_rally(depot, (14, 14)), None);
}

#[test]
fn a_save_with_a_rally_point_no_depot_could_have_is_refused() {
    for (depots, cell, loads) in [
        (true, (14, 14), true),
        (true, (30, 30), false),
        (false, (14, 14), false),
    ] {
        let mut w = World::with(depots);
        let depot = w.building(DEPOT, P, 20, 20);
        assert!(w.sim.save_bytes().is_ok());
        let building = w.sim.buildings.iter_mut().find(|b| b.id == depot);
        building.unwrap().rally = Some(cell);
        assert_eq!(w.sim.save_bytes().is_ok(), loads, "{depots} {cell:?}");
    }
}

#[test]
fn a_vehicle_that_changes_sides_drives_out() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 300);
    let docked = w.dock(tank, depot);
    steps(&mut w, tank, docked, 320);
    w.step(&[Command::AssignOwner { id: tank, owner: E }]);
    w.settle(tank);
    w.run(40);
    assert_eq!((w.hp(tank), w.credits()), (320, 992));
    assert_eq!(w.get(tank).owner, E);
}

#[test]
fn only_a_powered_dock_stops_in_a_blackout() {
    let mut w = World::new();
    let generator = w.building(GEN, P, 5, 5);
    let plant = w.building(PLANT, P, 20, 10);
    let depot = w.building(DEPOT, P, 20, 20);
    let one = w.damaged(TANK, P, 14, 11, 300);
    let two = w.damaged(TANK, P, 14, 21, 300);
    w.enter(one, plant);
    w.enter(two, depot);
    w.wait_for(Event::DockStarted {
        id: one,
        building: plant,
    });
    w.wait_for(Event::DockStarted {
        id: two,
        building: depot,
    });
    w.step(&[Command::Destroy { id: generator }]);
    assert!(w.sim.power_of(P).1 > w.sim.power_of(P).0);
    let (before_one, before_two) = (w.hp(one), w.hp(two));
    w.run(60);
    assert_eq!(w.sim.docked_at(one), None);
    assert_eq!(w.hp(one), before_one);
    assert!(w.hp(two) > before_two);
    // It waits beside the dead dock and goes on once the power is back.
    w.enter(one, plant);
    w.run(100);
    assert_eq!((w.sim.docked_at(one), w.hp(one)), (None, before_one));
    w.building(GEN, P, 8, 5);
    w.run(100);
    assert!(w.hp(one) > before_one);
}

#[test]
fn a_vehicle_that_dies_on_the_dock_frees_it() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let one = w.damaged(TANK, P, 14, 21, 100);
    let two = w.damaged(TANK, P, 14, 23, 390);
    w.dock(one, depot);
    w.enter(two, depot);
    w.run(60);
    assert_eq!(w.sim.docked_at(two), None);
    w.step(&[Command::Destroy { id: one }]);
    w.wait_for(Event::DockStarted {
        id: two,
        building: depot,
    });
}

#[test]
fn an_order_to_the_same_dock_changes_nothing_and_to_another_moves_on() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let other = w.building(SIDE, P, 30, 20);
    let tank = w.damaged(TANK, P, 14, 21, 300);
    let docked = w.dock(tank, depot);
    w.run(4);
    w.enter(tank, depot);
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    assert_eq!(
        steps(&mut w, tank, docked, 320),
        [(9, 310, 996), (18, 320, 992)]
    );
    w.enter(tank, other);
    w.wait_for(Event::DockStarted {
        id: tank,
        building: other,
    });
    assert_eq!(w.sim.docked_at(tank), Some(other));
    assert_eq!(w.at(tank), (32, 21));
}

#[test]
fn a_drone_is_dead_once_its_host_is_on_the_dock() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.unit(TANK, P, 14, 21);
    let drone = w.infest(tank);
    w.set_hp(tank, 380);
    w.enter(tank, depot);
    assert_eq!(w.sim.parasite_in(tank), Some(drone), "not before the dock");
    w.wait_for(Event::DockStarted {
        id: tank,
        building: depot,
    });
    assert_eq!(w.sim.parasite_in(tank), None);
    assert!(w.happened(Event::Died { id: drone }));
    w.settle(tank);
    assert_eq!((w.hp(tank), w.credits()), (400, 992));
}

#[test]
fn a_whole_vehicle_with_a_drone_goes_in_and_pays_nothing() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.unit(TANK, P, 14, 21);
    let drone = w.infest(tank);
    w.set_hp(tank, 400);
    w.enter(tank, depot);
    w.run(100);
    assert!(w.happened(Event::Died { id: drone }));
    assert!(!w.happened(Event::DockStarted {
        id: tank,
        building: depot
    }));
    w.settle(tank);
    assert_eq!((w.hp(tank), w.credits()), (400, 1000));
}

#[test]
fn the_dock_takes_a_bomb_off_a_whole_tank() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.unit(TANK, P, 14, 21);
    assert!(!w.can_enter(tank, depot), "nothing to do");
    w.bomb(P, 14, 22, tank);
    assert!(w.can_enter(tank, depot));
    w.enter(tank, depot);
    w.run(100);
    assert_eq!(w.sim.bomb_on(tank), None);
    w.settle(tank);
    w.run(500);
    assert_eq!((w.hp(tank), w.credits()), (400, 1000));
}

#[test]
fn a_bomb_nobody_has_seen_does_not_open_the_dock() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.unit(TANK, P, 14, 21);
    w.bomb(E, 14, 22, tank);
    assert!(!w.can_enter(tank, depot));
    w.enter(tank, depot);
    w.run(20);
    assert_eq!(w.at(tank), (14, 21));
    w.unit(ENG, P, 15, 23);
    assert!(w.can_enter(tank, depot));
    w.enter(tank, depot);
    w.run(100);
    assert_eq!(w.sim.bomb_on(tank), None);
}

#[test]
fn a_ship_repairs_at_a_yard_and_goes_to_its_rally_point() {
    let mut w = World::new();
    let yard = w.building(YARD, P, 30, 32);
    let depot = w.building(DEPOT, P, 10, 10);
    let boat = w.damaged(BOAT, P, 26, 34, 580);
    let tank = w.damaged(TANK, P, 20, 34, 300);
    assert!(!w.can_enter(tank, yard) && !w.can_enter(boat, depot));
    assert!(w.can_enter(boat, yard));
    w.step(&[Command::SetRally {
        id: yard,
        cell: (42, 40),
    }]);
    let docked = w.dock(boat, yard);
    // 384, -128 leptons from the centre of a 4 by 4 foundation at 30, 32.
    assert_eq!((w.get(boat).x, w.get(boat).y), (centre(33), centre(33)));
    // 1000 / (600 / 10) = 16, times 20% = 3.
    assert_eq!(
        steps(&mut w, boat, docked, 600),
        [(9, 590, 997), (18, 600, 994)]
    );
    w.settle(boat);
    assert_eq!(w.at(boat), (42, 40));
}

#[test]
fn only_damaged_vehicles_of_this_side_are_taken() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let enemy = w.building(DEPOT, E, 20, 10);
    let whole = w.unit(TANK, P, 14, 21);
    let man = w.damaged(MAN, P, 14, 22, 10);
    let jet = w.damaged(JET, P, 14, 23, 10);
    let tank = w.damaged(TANK, P, 14, 19, 10);
    for refused in [whole, man, jet] {
        assert!(!w.can_enter(refused, depot), "{refused}");
        let before = w.at(refused);
        w.enter(refused, depot);
        w.run(30);
        assert_eq!(w.at(refused), before);
    }
    assert!(!w.can_enter(tank, enemy));
    assert!(w.can_enter(tank, depot));
}

#[test]
fn a_queued_vehicle_that_is_told_to_stop_gives_up_its_turn() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let one = w.damaged(TANK, P, 14, 21, 100);
    let two = w.damaged(TANK, P, 14, 23, 390);
    w.dock(one, depot);
    w.enter(two, depot);
    w.run(60);
    w.step(&[Command::Stop { id: two }]);
    w.run(600);
    assert!(!w.happened(Event::DockStarted {
        id: two,
        building: depot
    }));
    assert_eq!(w.hp(two), 390);
}

#[test]
fn a_match_without_the_table_leaves_the_depot_as_it_was() {
    let mut w = World::with(false);
    assert!(!w.sim.repairs_units());
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 300);
    assert!(!w.can_enter(tank, depot));
    w.enter(tank, depot);
    w.run(100);
    assert_eq!((w.at(tank), w.hp(tank), w.credits()), ((14, 21), 300, 1000));
    let bytes = w.sim.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("\"docks\""));
    assert!(!Sim::from_save_bytes(&bytes).unwrap().repairs_units());
}

#[test]
fn a_docked_vehicle_holds_its_fire_and_can_be_shot() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 200);
    w.dock(tank, depot);
    w.sim.set_credits_of(P, 0);
    let health = w.hp(tank);
    let enemy = w.unit(TANK, E, 25, 21);
    let from = w.log.len();
    w.run(60);
    assert!(w.hp(tank) < health, "not hit");
    let fired = |w: &World, id| {
        w.log[from..]
            .iter()
            .any(|(_, e)| matches!(e, Event::Fired { shooter, .. } if *shooter == id))
    };
    assert!(fired(&w, enemy) && !fired(&w, tank));
    assert_eq!(w.get(tank).attack, None);
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    w.step(&[Command::Stop { id: tank }]);
    w.settle(tank);
    w.run(40);
    assert!(fired(&w, tank));
}

#[test]
fn a_waiting_vehicle_that_stopped_short_finds_its_way_again() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 8, 21, 390);
    w.enter(tank, depot);
    w.run(3);
    let u = w.sim.units.iter_mut().find(|u| u.id == tank).unwrap();
    u.target = None;
    u.path.clear();
    w.wait_for(Event::DockStarted {
        id: tank,
        building: depot,
    });
}

#[test]
fn a_vehicle_can_leave_a_dock_for_a_grinder() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let mill = w.building(MILL, P, 30, 20);
    let tank = w.damaged(TANK, P, 14, 21, 300);
    w.dock(tank, depot);
    w.enter(tank, mill);
    assert_eq!(w.sim.docked_at(tank), Some(depot), "still driving out");
    w.run(200);
    assert!(w.sim.ground_unit(tank).is_none(), "ground up");
    assert_eq!(w.sim.docked_at(tank), None);
}

#[test]
fn a_transport_keeps_its_passengers_while_it_is_on_the_dock() {
    let mut w = World::new();
    // The pad is on the edge of the foundation, beside free ground.
    let depot = w.building(SIDE, P, 20, 20);
    let carrier = w.damaged(CHEAP, P, 14, 21, 200);
    let man = w.unit(MAN, P, 14, 22);
    w.step(&[Command::Board { id: man, carrier }]);
    w.run(100);
    assert_eq!(w.sim.passengers(carrier).len(), 1);
    w.dock(carrier, depot);
    w.step(&[Command::Unload { id: carrier }]);
    w.run(20);
    assert_eq!(w.sim.docked_at(carrier), Some(depot));
    assert!(w.sim.ground_unit(man).is_none());
    w.wait_for(Event::UnitRepaired {
        id: carrier,
        building: depot,
    });
    w.settle(carrier);
    w.step(&[Command::Unload { id: carrier }]);
    w.run(50);
    assert!(w.sim.ground_unit(man).is_some(), "the soldier got out");
}

#[test]
fn a_depot_that_falls_while_a_vehicle_drives_on_or_off_lets_it_stop_there() {
    for leaving in [false, true] {
        let mut w = World::new();
        let depot = w.building(DEPOT, P, 20, 20);
        let tank = w.damaged(TANK, P, 14, 21, 380);
        w.enter(tank, depot);
        let there = |w: &World| {
            w.sim.docked_at(tank).is_some()
                && (!leaving
                    || w.happened(Event::UnitRepaired {
                        id: tank,
                        building: depot,
                    }))
        };
        for _ in 0..600 {
            if there(&w) {
                break;
            }
            w.step(&[]);
        }
        assert!(there(&w));
        w.run(1);
        assert!(w.get(tank).walking_out(), "leaving {leaving}");
        w.step(&[Command::Destroy { id: depot }]);
        assert_eq!(w.sim.docked_at(tank), None);
        assert!(!w.get(tank).walking_out());
        w.move_to(tank, 14, 21);
        w.settle(tank);
        assert_eq!(w.at(tank), (14, 21));
    }
}

#[test]
fn the_table_stays_out_of_the_setup_key() {
    let key = |depots| World::with(depots).sim.setup_fingerprint_bytes().unwrap();
    assert_eq!(key(true), key(false));
}

#[test]
fn every_part_of_a_visit_is_in_the_state_hash() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 200);
    w.dock(tank, depot);
    w.run(3);
    let changed = |change: &dyn Fn(&mut Sim)| {
        let mut sim = w.sim.clone();
        change(&mut sim);
        assert_ne!(sim.state_hash(), w.sim.state_hash());
    };
    let stage = |sim: &mut Sim, stage| sim.docks.visits.get_mut(&depot).unwrap().stage = stage;
    let since = w.sim.tick() - 3;
    changed(&|s| stage(s, super::Stage::Leaving));
    changed(&|s| stage(s, super::Stage::Repairing { since, wait: 2 }));
    changed(&|s| s.docks.visits.clear());
    changed(&|s| s.docks.step = 11);
    changed(&|s| s.docks.percent = Decimal::from_int(1));
    changed(&|s| stage(s, super::Stage::Waiting));
    changed(&|s| {
        stage(
            s,
            super::Stage::Repairing {
                since: since + 1,
                wait: 6,
            },
        )
    });
    changed(&|s| s.docks.interval += 1);
    changed(&|s| *s.docks.costs.get_mut(&TANK).unwrap() += 1);
    let bay = |sim: &mut Sim, change: fn(&mut super::Bay)| {
        change(sim.docks.bays.get_mut(&DEPOT).unwrap())
    };
    changed(&|s| bay(s, |b| b.offset.0 += 1));
    changed(&|s| bay(s, |b| b.offset.1 += 1));
    changed(&|s| bay(s, |b| b.powered = true));
    changed(&|s| bay(s, |b| b.naval = true));
}

#[test]
fn a_save_with_an_impossible_dock_is_refused() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 200);
    w.dock(tank, depot);
    w.run(3);
    assert!(w.sim.save_bytes().is_ok());
    let refused = |change: &dyn Fn(&mut Sim)| {
        let mut sim = w.sim.clone();
        change(&mut sim);
        assert!(sim.save_bytes().is_err());
    };
    let stage = |sim: &mut Sim, stage| sim.docks.visits.get_mut(&depot).unwrap().stage = stage;
    let tick = w.sim.tick();
    refused(&|s| s.docks.step = 0);
    refused(&|s| s.docks.interval = 0);
    refused(&|s| s.docks.percent = Decimal::from_int(11));
    refused(&|s| *s.docks.costs.get_mut(&TANK).unwrap() = -1);
    refused(&|s| s.docks.bays.get_mut(&DEPOT).unwrap().offset.0 = 5000);
    refused(&|s| s.docks.bays.clear());
    refused(&|s| {
        let visit = s.docks.visits[&depot];
        s.docks.visits.insert(999, visit);
    });
    refused(&|s| s.docks.visits.get_mut(&depot).unwrap().unit = 999);
    refused(&|s| stage(s, super::Stage::Repairing { since: 0, wait: 0 }));
    refused(&|s| stage(s, super::Stage::Repairing { since: 0, wait: 10 }));
    refused(&|s| {
        let since = tick + 1;
        stage(s, super::Stage::Repairing { since, wait: 1 })
    });
    refused(&|s| stage(s, super::Stage::Entering));
    refused(&|s| stage(s, super::Stage::Leaving));
    refused(&|s| s.units.iter_mut().find(|u| u.id == tank).unwrap().x += Fix::ONE);
    refused(&|s| s.units.iter_mut().find(|u| u.id == tank).unwrap().owner = E);
    refused(&|s| {
        s.support.orders.insert(tank, depot);
    });
    // A waiting vehicle is on its dock or on the way to it.
    refused(&|s| {
        stage(s, super::Stage::Waiting);
        s.units.iter_mut().find(|u| u.id == tank).unwrap().x += Fix::ONE;
    });
    refused(&|s| {
        stage(s, super::Stage::Waiting);
        s.units.iter_mut().find(|u| u.id == tank).unwrap().landing = Some((19, 21));
    });
}

/// A depot with water beside its east wall, a vehicle driving out of it and
/// another standing far away.
#[test]
fn a_save_with_an_impossible_way_out_is_refused() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 21, 30);
    let tank = w.damaged(TANK, P, 16, 31, 398);
    let other = w.unit(TANK, P, 10, 10);
    w.dock(tank, depot);
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    assert_eq!(w.sim.docks.visits[&depot].stage, super::Stage::Leaving);
    let out = w.get(tank).landing.unwrap();
    let refused = |change: &dyn Fn(&mut Sim)| {
        let mut sim = w.sim.clone();
        change(&mut sim);
        assert!(sim.save_bytes().is_err());
    };
    let exit = |sim: &mut Sim, to| {
        sim.units.iter_mut().find(|u| u.id == tank).unwrap().landing = Some(to);
    };
    assert!(w.sim.save_bytes().is_ok());
    // Beside the building, but water for a tracked vehicle.
    refused(&|s| exit(s, (24, 31)));
    // Open ground, but nowhere near it.
    refused(&|s| exit(s, (10, 31)));
    // Beside it and dry, but another vehicle stands there.
    refused(&|s| {
        let u = s.units.iter_mut().find(|u| u.id == other).unwrap();
        (u.x, u.y) = (centre(out.0.into()), centre(out.1.into()));
    });
}

#[test]
fn one_vehicle_on_two_docks_is_refused() {
    let mut w = World::new();
    let first = w.building(DEPOT, P, 20, 20);
    let second = w.building(DEPOT, P, 24, 20);
    let tank = w.damaged(TANK, P, 14, 21, 398);
    w.dock(tank, first);
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: first,
    });
    // The column between them is a way out of either.
    let mut sim = w.sim.clone();
    sim.units.iter_mut().find(|u| u.id == tank).unwrap().landing = Some((23, 21));
    assert!(sim.save_bytes().is_ok());
    let visit = sim.docks.visits[&first];
    sim.docks.visits.insert(second, visit);
    assert!(sim.save_bytes().is_err());
}

fn around_the_depot() -> impl Iterator<Item = (u16, u16)> {
    (19..=23)
        .flat_map(|y| (19..=23).map(move |x| (x, y)))
        .filter(|&(x, y)| !((20..23).contains(&x) && (20..23).contains(&y)))
}

impl World {
    fn wall(&mut self, cells: impl Iterator<Item = (u16, u16)>, wall: bool) {
        let grid = self.sim.terrain.as_mut().unwrap();
        for (x, y) in cells {
            grid.cell_mut(x, y).unwrap().overlay = if wall {
                crate::terrain::Overlay::Wall
            } else {
                crate::terrain::Overlay::None
            };
        }
    }

    /// Order the vehicle onto the dock and stop while it is still driving on.
    fn half_way_on(&mut self, id: u32, building: u32) {
        self.enter(id, building);
        for _ in 0..600 {
            if self.sim.docked_at(id).is_some() {
                break;
            }
            self.step(&[]);
        }
        self.run(2);
        assert_eq!(self.sim.docked_at(id), Some(building));
        assert!(self.get(id).walking_out());
    }
}

#[test]
fn a_walled_in_dock_does_not_drive_its_vehicle_through_the_wall() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 380);
    w.dock(tank, depot);
    w.wall(around_the_depot(), true);
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    w.run(80);
    assert_eq!(w.at(tank), (21, 21));
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    assert_eq!(w.sim.repair_time(depot), None, "still at work");
    // An order given meanwhile is kept and carried out once a way opens.
    w.move_to(tank, 14, 21);
    w.run(40);
    assert_eq!(w.at(tank), (21, 21));
    w.wall([(19, 21)].into_iter(), false);
    w.settle(tank);
    assert_eq!(w.at(tank), (14, 21));
    let finished = w
        .log
        .iter()
        .filter(|(_, e)| matches!(e, Event::UnitRepaired { .. }));
    assert_eq!(finished.count(), 1);
}

#[test]
fn a_tank_leaves_a_fenced_in_dock_over_the_fence() {
    // A Tank flattens fences and no stone. Nobody else flattens anything.
    for (kind, wall, leaves) in [
        (TANK, FENCE, true),
        (TANK, STONE, false),
        (CHEAP, FENCE, false),
    ] {
        let mut w = World::new();
        w.sim.configure_walls(&kinds(), &w.rules);
        let depot = w.building(DEPOT, P, 20, 20);
        let unit = w.damaged(kind, P, 14, 21, 380);
        w.dock(unit, depot);
        for (x, y) in around_the_depot() {
            w.sim.place_map_wall(x, y, wall, 0);
        }
        w.wait_for(Event::UnitRepaired {
            id: unit,
            building: depot,
        });
        w.run(80);
        let name = (KINDS[usize::from(kind)], KINDS[usize::from(wall)]);
        let gone = w
            .log
            .iter()
            .filter(|(_, e)| matches!(e, Event::WallFlattened { .. }));
        assert_eq!(gone.count(), usize::from(leaves), "{name:?}");
        assert_eq!(w.sim.docked_at(unit).is_none(), leaves, "{name:?}");
        assert_eq!(w.at(unit) != (21, 21), leaves, "{name:?}");
    }
}

#[test]
fn a_vehicle_called_off_with_no_way_out_stops_repairing_and_waits() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 200);
    w.half_way_on(tank, depot);
    w.wall(around_the_depot(), true);
    // Called off half way, it can only go on.
    w.move_to(tank, 14, 21);
    w.run(80);
    assert_eq!(w.at(tank), (21, 21));
    assert_eq!(w.sim.docked_at(tank), Some(depot));
    assert_eq!((w.hp(tank), w.credits()), (200, 1000));
    w.wall([(19, 21)].into_iter(), false);
    w.settle(tank);
    assert_eq!(w.at(tank), (14, 21));
}

#[test]
fn a_dock_way_out_is_a_step_the_vehicle_can_take() {
    // Only a corner is open, with walls on both sides of the step to it.
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 398);
    w.dock(tank, depot);
    w.wall(around_the_depot().filter(|&c| c != (19, 19)), true);
    w.run(40);
    assert_eq!(w.at(tank), (21, 21), "cut the corner");
    // Every side is a cliff.
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 398);
    w.dock(tank, depot);
    for (x, y) in around_the_depot() {
        let grid = w.sim.terrain.as_mut().unwrap();
        grid.cell_mut(x, y).unwrap().height = 4;
    }
    w.run(40);
    assert_eq!(w.at(tank), (21, 21), "drove up a cliff");
}

#[test]
fn a_vehicle_stopped_between_cells_does_not_share_the_cell_it_left() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 380);
    // Slow it so it is still in its approach cell while another drives in.
    w.sim.units.iter_mut().find(|u| u.id == tank).unwrap().speed = Fix::from_raw(16);
    w.enter(tank, depot);
    for _ in 0..600 {
        if w.sim.docked_at(tank).is_some() {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.docked_at(tank), Some(depot), "entering");
    let (ax, ay) = w.at(tank);
    assert_eq!(w.get(tank).landing, Some((21, 21)));
    let second = w.unit(TANK, P, (ax - 1) as u16, ay as u16);
    w.move_to(second, ax, ay);
    w.run(2);
    assert_eq!(w.at(second), (ax, ay));
    assert_eq!(w.at(tank), (ax, ay), "first still mid-cell");
    w.step(&[Command::Destroy { id: depot }]);
    assert_ne!(w.at(tank), w.at(second));
    assert_eq!(w.at(tank), (21, 21), "the cell it had reserved");
}

#[test]
fn a_vehicle_leaving_a_dock_that_falls_does_not_stop_on_another() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 14, 21, 398);
    let other = w.unit(TANK, P, 10, 10);
    w.dock(tank, depot);
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    let out = w.get(tank).landing.unwrap();
    for _ in 0..100 {
        if w.at(tank) != (21, 21) {
            break;
        }
        w.step(&[]);
    }
    let here = w.at(tank);
    assert_ne!(here, (i32::from(out.0), i32::from(out.1)), "already out");
    let u = w.sim.units.iter_mut().find(|u| u.id == other).unwrap();
    (u.x, u.y) = (centre(here.0), centre(here.1));
    w.step(&[Command::Destroy { id: depot }]);
    assert_eq!(w.at(tank), (i32::from(out.0), i32::from(out.1)));
    assert_eq!(w.at(other), here);
}

#[test]
fn ten_vehicles_sent_at_once_all_finish_and_clear_the_dock() {
    let mut w = World::new();
    let depot = w.building(DEPOT, P, 20, 20);
    let tanks: Vec<u32> = (0..10)
        .map(|i| w.damaged(TANK, P, 14, 16 + i, 392))
        .collect();
    let orders: Vec<Command> = tanks
        .iter()
        .map(|&id| Command::EnterBuilding {
            id,
            building: depot,
        })
        .collect();
    w.step(&orders);
    let all_done = |w: &World| {
        tanks
            .iter()
            .all(|&id| w.hp(id) == 400 && w.sim.docked_at(id).is_none())
    };
    for _ in 0..1600 {
        if all_done(&w) {
            break;
        }
        w.step(&[]);
    }
    assert!(all_done(&w), "not all ten finished");
    w.run(120);
    let mut cells = std::collections::BTreeSet::new();
    for &id in &tanks {
        let (x, y) = w.at(id);
        assert!(!((20..23).contains(&x) && (20..23).contains(&y)));
        assert!(cells.insert((x, y)), "tank {id} shares ({x},{y})");
    }
}

#[test]
fn a_ship_parked_on_the_exit_is_not_replaced_by_the_repaired_ship() {
    let mut w = World::new();
    let yard = w.building(YARD, P, 30, 32);
    let boat = w.damaged(BOAT, P, 26, 34, 580);
    let parked = w.unit(BOAT, P, 34, 33);
    let parked_at = w.at(parked);
    w.dock(boat, yard);
    w.wait_for(Event::UnitRepaired {
        id: boat,
        building: yard,
    });
    w.run(120);
    assert_eq!(w.sim.docked_at(boat), None, "the repaired ship stayed");
    assert_ne!(w.at(boat), parked_at);
    assert_eq!(w.at(parked), parked_at);
    assert_eq!((w.hp(boat), w.hp(parked)), (600, 600));
}

/// A vehicle on the dock with an enemy in range that never shoots back.
fn docked_beside_an_enemy(passing: bool) -> (World, u32, u32) {
    let mut w = World::new();
    if passing {
        let text = RULES.replace(
            "BuildLimit=1\n[Prime]",
            "BuildLimit=1\nTurret=yes\nROT=5\nOpportunityFire=yes\n[Prime]",
        );
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::parse(ART));
        w.sim.set_field_timing(vec![5; kinds().len()]);
        w.sim.configure_turrets(&kinds(), &rules);
        w.sim.configure_passing_fire(&kinds(), &rules);
        assert!(w.sim.uses_passing_fire());
    }
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 17, 21, 200);
    w.dock(tank, depot);
    w.sim.set_credits_of(P, 0);
    let enemy = w.unit(TANK, E, 25, 21);
    let unit = |w: &mut World, id, change: fn(&mut crate::Unit)| {
        change(w.sim.units.iter_mut().find(|u| u.id == id).unwrap());
    };
    unit(&mut w, enemy, |u| u.weapon = None);
    (w, depot, tank)
}

impl World {
    /// Whether `id` fires, picks a target or turns its turret in `ticks`.
    fn stirs(&mut self, id: u32, ticks: u32) -> bool {
        let (from, turret) = (self.log.len(), self.get(id).turret_aim);
        (0..ticks).any(|_| {
            self.step(&[]);
            let u = self.get(id);
            u.attack.is_some() || u.passing.is_some() || u.turret_aim != turret
        }) || (self.log[from..].iter())
            .any(|(_, e)| matches!(e, Event::Fired { shooter, .. } if *shooter == id))
    }
}

#[test]
fn nobody_on_a_dock_looks_for_a_target() {
    // A harvester fires in passing while it stands still, a tank only with
    // somewhere to go, and one on an attack-move whether it gets there or not.
    let to = (centre(28), centre(19));
    for (passing, harvester, order) in [
        (true, true, None),
        (true, false, None),
        (true, false, Some(false)),
        (false, false, Some(true)),
    ] {
        let (mut w, depot, tank) = docked_beside_an_enemy(passing);
        if harvester {
            let u = w.sim.units.iter_mut().find(|u| u.id == tank).unwrap();
            u.role = crate::Role::Harvester;
        }
        if let Some(attack) = order {
            w.wall(around_the_depot(), true);
            let (id, (x, y)) = (tank, to);
            w.step(&[if attack {
                Command::AttackMove { id, x, y }
            } else {
                Command::Move { id, x, y }
            }]);
            assert_eq!(w.sim.docks.visits[&depot].stage, super::Stage::Waiting);
            let u = w.get(tank);
            assert_eq!(if attack { u.guard } else { u.target }, Some(to));
        }
        let name = (passing, harvester, order);
        assert!(!w.stirs(tank, 90), "{name:?}");
        assert_eq!(w.sim.docked_at(tank), Some(depot), "{name:?}");
        // The same vehicle does look for one once it is off the dock.
        w.wall(around_the_depot(), false);
        if order.is_none() {
            w.step(&[Command::Move {
                id: tank,
                x: to.0,
                y: to.1,
            }]);
        }
        assert!(w.stirs(tank, 200), "{name:?} never looked");
    }
}

/// A tank that is done on its dock and has no way out.
fn done_with_no_way_out(kind: u16) -> (World, u32, u32) {
    let mut w = World::new();
    let depot = w.building(kind, P, 20, 20);
    if kind == PLANT {
        w.building(GEN, P, 40, 2);
    }
    let tank = w.damaged(TANK, P, 17, 21, 398);
    w.dock(tank, depot);
    w.wall(around_the_depot(), true);
    w.wait_for(Event::UnitRepaired {
        id: tank,
        building: depot,
    });
    w.step(&[]);
    assert_eq!(w.sim.docks.visits[&depot].stage, super::Stage::Waiting);
    (w, depot, tank)
}

#[test]
fn a_vehicle_waiting_for_a_way_out_is_still_looked_after() {
    let (mut w, depot, tank) = done_with_no_way_out(DEPOT);
    w.bomb(E, 20, 22, tank);
    w.run(2);
    assert_eq!(w.sim.bomb_on(tank), None);
    let drone = w.infest(tank);
    w.run(2);
    assert_eq!(w.sim.parasite_in(tank), None);
    assert!(w.sim.ground_unit(drone).is_none());
    // Not for another side.
    w.sim.units.iter_mut().find(|u| u.id == tank).unwrap().owner = E;
    w.bomb(P, 20, 22, tank);
    w.run(2);
    assert!(w.sim.bomb_on(tank).is_some());
    assert_eq!(w.sim.docked_at(tank), Some(depot));
}

#[test]
fn a_dock_without_power_leaves_a_waiting_vehicle_alone() {
    let (mut w, _, tank) = done_with_no_way_out(PLANT);
    let id = (w.sim.buildings().iter().find(|b| b.kind == GEN))
        .unwrap()
        .id;
    w.step(&[Command::Destroy { id }]);
    w.bomb(E, 20, 22, tank);
    w.run(2);
    assert!(w.sim.bomb_on(tank).is_some());
}

#[test]
fn a_crusher_leaves_its_dock_over_a_soldier_when_there_is_no_other_way() {
    for (kind, side, other_way, leaves, crushed) in [
        (TANK, E, false, true, true),
        // One free cell farther from the dock is better.
        (TANK, E, true, true, false),
        (TANK, P, false, false, false),
        (CHEAP, E, false, false, false),
    ] {
        let name = (KINDS[usize::from(kind)], side, other_way);
        let mut w = World::new();
        w.sim.configure_crushing(&kinds(), &w.rules);
        let depot = w.building(DEPOT, P, 20, 20);
        let unit = w.damaged(kind, P, 17, 21, 398);
        w.dock(unit, depot);
        w.sim.set_credits_of(P, 0);
        let free = |c: (u16, u16)| c == (19, 21) || (other_way && c == (19, 22));
        w.wall(around_the_depot().filter(|&c| !free(c)), true);
        let man = w.unit(MAN, side, 19, 21);
        w.sim.set_credits_of(P, 100);
        w.wait_for(Event::UnitRepaired {
            id: unit,
            building: depot,
        });
        w.run(60);
        assert_eq!(w.sim.docked_at(unit).is_none(), leaves, "{name:?}");
        assert_eq!(w.sim.ground_unit(man).is_none(), crushed, "{name:?}");
    }
}

#[test]
fn what_changes_on_the_way_out_does_not_spoil_a_save() {
    let mut w = World::new();
    w.sim.configure_crushing(&kinds(), &w.rules);
    w.sim.configure_walls(&kinds(), &w.rules);
    let depot = w.building(DEPOT, P, 20, 20);
    let tank = w.damaged(TANK, P, 17, 21, 398);
    w.dock(tank, depot);
    w.until_leaving(tank, depot);
    let (x, y) = w.get(tank).landing.unwrap();
    // A wall goes up beside the way out, and a soldier steps into it.
    w.sim.place_map_wall(x, y + 1, STONE, 0);
    w.unit(MAN, P, x, y);
    assert!(w.sim.save_bytes().is_ok());
    w.settle(tank);
    assert_eq!(w.sim.docked_at(tank), None);
}
