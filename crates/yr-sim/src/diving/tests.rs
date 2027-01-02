use crate::{
    terrain::{Ground, Loco},
    Command, Event, Fix, Role, Sim, TerrainGrid, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

const LURKER: u16 = 0;
const PICKET: u16 = 1;
const SCOUT: u16 = 2;
const BRUTE: u16 = 3;
const SINGER: u16 = 4;
const LOBBER: u16 = 5;
const BOMBER: u16 = 6;
const HELMSMAN: u16 = 7;
const LEECH: u16 = 8;
const BUOY: u16 = 9;
const WADER: u16 = 10;
const HUT: u16 = 11;
const EAR: u16 = 12;
const DOCK: u16 = 13;
const TOWER: u16 = 14;
const KINDS: [&str; 15] = [
    "LURKER", "PICKET", "SCOUT", "BRUTE", "SINGER", "LOBBER", "BOMBER", "HELMSMAN", "LEECH",
    "BUOY", "WADER", "HUT", "EAR", "DOCK", "TOWER",
];

const P: u8 = OWNER_PLAYER;
const E: u8 = OWNER_ENEMY;
/// A second computer, which has no detector of its own.
const OTHER: u8 = 3;

/// Names and numbers of this test's own. The delay is `.01 * 900 = 9` ticks
/// and going down takes `4 * 2 = 8`.
const RULES: &str = "\
[General]\nCloakDelay=.01\nCloakingStages=4\nRepairStep=10\nURepairRate=.01\nRepairPercent=20%\n\
[VehicleTypes]\n0=LURKER\n1=PICKET\n2=SCOUT\n3=BRUTE\n4=SINGER\n5=LOBBER\n6=BOMBER\n7=HELMSMAN\n8=LEECH\n9=BUOY\n\
[InfantryTypes]\n0=WADER\n\
[BuildingTypes]\n0=HUT\n1=EAR\n2=DOCK\n3=TOWER\n[TOWER]\nPrimary=Shell\n[Shell]\nDamage=20\nROF=20\nRange=7\nProjectile=Slow\nSpeed=20\nWarhead=WH\n\
[LURKER]\nNaval=yes\nUnderwater=yes\nCloakable=yes\nCloakingSpeed=2\nSensors=yes\nSensorsSight=3\nPrimary=Fish\nNavalTargeting=5\nCost=500\n\
[PICKET]\nNaval=yes\nSensors=yes\nSensorsSight=5\nNavalTargeting=1\nPrimary=Gun\n\
[SCOUT]\nNaval=yes\nPrimary=Gun\n\
[BRUTE]\nNaval=yes\nPrimary=Gun\nNavalTargeting=5\n\
[SINGER]\nNaval=yes\nUnderwater=yes\nCloakable=yes\nCloakingSpeed=2\nSensors=yes\nSensorsSight=3\nNavalTargeting=5\nTypeImmune=yes\nPrimary=Song\n\
[LOBBER]\nNaval=yes\nUnderwater=yes\nCloakable=yes\nCloakingSpeed=2\nNavalTargeting=5\nPrimary=Lance\n\
[BOMBER]\nNaval=yes\nSensors=yes\nSensorsSight=6\nNavalTargeting=1\nPrimary=Charge\n\
[HELMSMAN]\nNaval=yes\nSensors=yes\nSensorsSight=6\nNavalTargeting=5\nPrimary=Lure\n\
[LEECH]\nNaval=yes\nPrimary=Jump\nSecondary=Nose\nNavalTargeting=5\nParasiteable=no\n\
[BUOY]\nNaval=yes\n\
[WADER]\nPrimary=Gun\n\
[HUT]\n[EAR]\nSensors=yes\nSensorsSight=15\nSensorArray=yes\n[DOCK]\nUnitRepair=yes\nNaval=yes\n\
[Fish]\nDamage=30\nROF=20\nRange=6\nProjectile=Slow\nSpeed=10\nWarhead=WH\nDecloakToFire=no\n\
[Gun]\nDamage=20\nROF=20\nRange=7\nProjectile=Inviso\nWarhead=WH\n\
[Lance]\nDamage=30\nROF=40\nRange=6\nProjectile=Inviso\nWarhead=WH\n\
[Song]\nDamage=1\nAmbientDamage=7\nROF=60\nRange=6\nProjectile=Inviso\nSpeed=100\nWarhead=Hum\nIsSonic=yes\nDecloakToFire=no\n\
[Charge]\nDamage=40\nROF=60\nRange=7\nProjectile=Slow\nSpeed=10\nWarhead=Splash\n\
[Lure]\nDamage=1\nROF=30\nRange=6\nProjectile=Inviso\nWarhead=Ctl\n\
[Jump]\nDamage=10\nROF=30\nRange=1.8\nLimboLaunch=yes\nProjectile=Hop\nSpeed=30\nWarhead=Worm\n\
[Nose]\nDamage=1\nRange=5\nNeverUse=yes\nProjectile=Inviso\nWarhead=WH\n\
[Inviso]\nInviso=yes\n[Slow]\n[Hop]\nROT=8\n\
[WH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Splash]\nCellSpread=1\nPercentAtMax=1\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Hum]\nSonic=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Ctl]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
[Worm]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

/// Ticks from a submarine's arrival until it is out of sight.
const DOWN: u64 = 1 + 9 + 8;

fn kinds() -> Vec<String> {
    KINDS.map(str::to_owned).to_vec()
}

fn centre(c: i32) -> Fix {
    Fix::from_int(c) + Fix::from_raw(128)
}

struct World {
    sim: Sim,
    rules: Rules,
    /// Every event with the tick whose step raised it.
    log: Vec<(u64, Event)>,
}

impl World {
    fn new() -> Self {
        Self::with(true, "")
    }

    /// Land is west of x=4 and water east of it.
    fn with(diving: bool, changes: &str) -> Self {
        let mut ini = IniFile::parse(RULES);
        ini.merge_from(&IniFile::parse(changes));
        let rules = Rules::load(&ini, &IniFile::default());
        let kinds = kinds();
        let mut sim = Sim::new(9);
        let mut grid = TerrainGrid::new(0, 0, 40, 14);
        for y in 0..14 {
            for x in 4..40 {
                grid.cell_mut(x, y).unwrap().ground = Ground::Water;
            }
        }
        sim.set_terrain(grid);
        sim.set_field_timing(vec![10; kinds.len()]);
        sim.enable_yard_turns([]);
        sim.enable_ground_fire();
        sim.configure_suicides(&kinds, &rules);
        sim.configure_bursts(&kinds, &rules);
        sim.configure_blasts(&kinds, &rules);
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_vehicle_aim(&rules);
        sim.configure_mind_control(&kinds, &rules);
        sim.configure_parasites(&kinds, &rules);
        sim.configure_naval(&kinds, &rules);
        sim.configure_depots(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        if diving {
            sim.configure_diving(&kinds, &rules);
        }
        Self {
            sim,
            rules,
            log: Vec::new(),
        }
    }

    /// Both copies of the match go on alike from a save on every tick.
    fn step(&mut self, commands: &[Command]) -> Vec<Event> {
        let at = self.sim.tick;
        let bytes = self.sim.save_bytes().expect("save");
        let mut copy = Sim::from_save_bytes(&bytes).expect("load");
        assert_eq!(copy.state_hash(), self.sim.state_hash(), "load at {at}");
        copy.drain_events();
        copy.step(commands);
        self.sim.step(commands);
        assert_eq!(copy.state_hash(), self.sim.state_hash(), "step {at}");
        assert_eq!(
            copy.save_bytes().unwrap(),
            self.sim.save_bytes().unwrap(),
            "save {at}"
        );
        let events = self.sim.drain_events();
        assert_eq!(copy.drain_events(), events, "events {at}");
        self.log.extend(events.iter().map(|e| (at, *e)));
        events
    }

    fn run(&mut self, ticks: u32) -> Vec<Event> {
        (0..ticks).flat_map(|_| self.step(&[])).collect()
    }

    fn run_to(&mut self, tick: u64) {
        while self.sim.tick < tick {
            self.step(&[]);
        }
    }

    /// A unit of `kind` with 1000 health. Returns its ID.
    fn put(&mut self, kind: u16, owner: u8, x: i32, y: i32) -> u32 {
        let id = self.sim.next_id_peek();
        let t = self.rules.techno(KINDS[usize::from(kind)]).unwrap();
        let loco = match t.kind {
            yr_rules::TechnoKind::Infantry => Loco::Foot,
            _ => Loco::Ship,
        };
        let weapon = (t.primary.as_ref()).and_then(|w| WeaponSpec::trigger(&self.rules, w));
        self.step(&[
            Command::Spawn {
                kind,
                x: centre(x),
                y: centre(y),
                loco,
                speed: Fix::from_raw(40),
                hp: 1000,
                armor: 0,
                weapon,
            },
            Command::AssignOwner { id, owner },
        ]);
        id
    }

    fn building(&mut self, kind: u16, owner: u8, x: u16, y: u16, w: u16) -> u32 {
        let id = self.sim.next_id_peek();
        self.step(&[Command::PlaceBuilding {
            kind,
            x,
            y,
            w,
            h: w,
            hp: 900,
            armor: 0,
            power: 0,
            owner,
            role: match kind {
                DOCK => Role::Shipyard,
                _ => Role::Combat,
            },
        }]);
        id
    }

    /// Point a unit east, so that it need not turn before it fires.
    fn face_east(&mut self, id: u32) {
        self.step(&[Command::SetMapUnitFacing { id, facing: 64 }]);
    }

    fn move_to(&mut self, id: u32, x: i32, y: i32) {
        self.step(&[Command::Move {
            id,
            x: centre(x),
            y: centre(y),
        }]);
    }

    fn unit(&self, id: u32) -> &crate::Unit {
        self.sim.units.iter().find(|u| u.id == id).unwrap()
    }

    fn hp(&self, id: u32) -> i64 {
        self.unit(id).hp
    }

    fn hidden(&self, house: u8, id: u32) -> bool {
        self.sim.conceals(house, self.unit(id))
    }

    fn shots(&self, id: u32) -> Vec<u64> {
        (self.log.iter())
            .filter(|(_, e)| matches!(e, Event::Fired { shooter, .. } if *shooter == id))
            .map(|&(t, _)| t)
            .collect()
    }

    fn surfacings(&self, id: u32) -> Vec<u64> {
        (self.log.iter())
            .filter(|(_, e)| matches!(e, Event::Surfacing { id: i, .. } if *i == id))
            .map(|&(t, _)| t)
            .collect()
    }

    fn submergings(&self, id: u32) -> Vec<u64> {
        (self.log.iter())
            .filter(|(_, e)| matches!(e, Event::Submerging { id: i, .. } if *i == id))
            .map(|&(t, _)| t)
            .collect()
    }

    /// Step until the submarine is fully down.
    fn sink(&mut self, id: u32) {
        for _ in 0..60 {
            if self.sim.submerged(id) {
                return;
            }
            self.step(&[]);
        }
        panic!("{id} never went down");
    }

    /// Step until the unit's health falls, and return the tick of that step.
    fn hurt(&mut self, id: u32) -> u64 {
        let before = self.hp(id);
        for _ in 0..200 {
            let at = self.sim.tick;
            self.step(&[]);
            if self.hp(id) < before {
                return at;
            }
        }
        panic!("{id} was never hurt");
    }

    /// Give the order and report whether it was taken.
    fn order(&mut self, id: u32, target: u32) -> bool {
        self.step(&[Command::Attack { id, target }]);
        self.unit(id).attack == Some(target)
    }
}

#[test]
fn a_boat_goes_down_after_the_delay_and_only_its_owner_and_a_detector_see_it() {
    let mut w = World::with(true, "[PICKET]\nCanPassiveAquire=no\n");
    let at = w.sim.tick;
    let sub = w.put(LURKER, P, 6, 5);
    let picket = w.put(PICKET, E, 30, 5);
    w.put(PICKET, P, 6, 8);
    w.building(EAR, E, 1, 4, 1);
    let detected = |w: &World| [P, E, OTHER].map(|side| w.sim.detected(side, w.unit(sub)));
    w.run_to(at + DOWN - 1);
    assert!(!w.sim.submerged(sub) && !w.hidden(E, sub));
    assert_eq!(detected(&w), [false; 3], "everybody sees it");
    w.step(&[]);
    assert!(w.sim.submerged(sub));
    assert_eq!(w.submergings(sub), [at + DOWN - 9]);
    assert!(w.hidden(E, sub), "a building detects nothing");
    assert!(w.sim.diving.spotted.is_empty(), "its own side is not told");
    assert!(w.hidden(OTHER, sub));
    assert!(!w.hidden(P, sub), "its owner keeps seeing it");
    // Four cells off is within the picket's five.
    w.move_to(picket, 10, 5);
    w.run(800);
    assert!(w.sim.submerged(sub));
    assert!(!w.hidden(E, sub));
    assert!(w.hidden(OTHER, sub), "what one side sees stays its own");
    assert_eq!(detected(&w), [false, true, false]);
    // And it is lost again when the picket leaves.
    w.move_to(picket, 30, 5);
    w.run(200);
    assert!(w.hidden(E, sub));
    assert!(w.surfacings(sub).is_empty());
}

#[test]
fn nobody_orders_or_shoots_at_what_they_do_not_see() {
    let mut w = World::new();
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    let brute = w.put(BRUTE, E, 14, 5);
    w.run(40);
    assert!(w.shots(brute).is_empty(), "no shot of its own accord");
    assert!(!w.order(brute, sub), "no order either");
    assert!(!w.sim.can_attack_target(w.unit(brute), sub));
    assert!(w.shots(brute).is_empty());
    // The torpedoes come from nowhere and it stays down.
    assert!(!w.shots(sub).is_empty());
    assert!(w.hidden(E, sub));
    assert!(w.surfacings(sub).is_empty());
}

#[test]
fn a_detected_boat_can_be_shot_only_by_those_who_reach_under_water() {
    // The sub's own torpedoes are no business of this test.
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    // A scout does not detect and does not reach under water.
    let scout = w.put(SCOUT, E, 14, 5);
    let picket = w.put(PICKET, E, 14, 7);
    let hp = w.hp(sub);
    assert!(!w.hidden(E, sub), "the picket sees it");
    assert!(!w.order(scout, sub));
    w.run(30);
    assert!(w.shots(scout).is_empty());
    assert_eq!(w.hp(sub), hp);
    assert!(w.order(picket, sub));
    w.run(30);
    assert!(w.hp(sub) < hp);
}

#[test]
fn an_order_on_a_boat_that_goes_down_is_dropped_where_the_hunter_stands() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let at = w.sim.tick;
    let sub = w.put(LURKER, P, 10, 5);
    let brute = w.put(BRUTE, E, 30, 5);
    assert!(w.order(brute, sub));
    w.run_to(at + DOWN + 2);
    assert_eq!(w.unit(brute).attack, None);
    let stopped = w.unit(brute).x;
    assert!(
        stopped > centre(12) && stopped < centre(30),
        "it had set off"
    );
    w.run(40);
    assert_eq!(w.unit(brute).x, stopped);
    assert!(w.shots(brute).is_empty());
}

#[test]
fn an_attack_move_passes_a_hidden_boat_and_a_surfaced_one_stops_it() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let sub = w.put(LURKER, P, 20, 8);
    w.sink(sub);
    let brute = w.put(BRUTE, E, 5, 5);
    let (x, y) = (centre(35), centre(5));
    w.step(&[Command::AttackMove { id: brute, x, y }]);
    w.run(1200);
    assert_eq!((w.unit(brute).x, w.unit(brute).y), (x, y));
    assert!(w.shots(brute).is_empty());
}

#[test]
fn the_computers_hunters_do_not_make_for_a_hidden_boat() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let sub = w.put(LURKER, P, 30, 5);
    w.sink(sub);
    let brute = w.put(BRUTE, E, 10, 5);
    let idle = crate::ai::attack_quarry(&mut w.sim, &[brute], 1, &[], |o| o == P);
    assert!(idle);
    assert_eq!(w.unit(brute).attack, None);
}

#[test]
fn a_group_order_on_a_hidden_boat_is_refused_for_all_of_them() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    let one = w.put(BRUTE, E, 14, 5);
    let two = w.put(BRUTE, E, 14, 7);
    w.step(&[
        Command::Attack {
            id: one,
            target: sub,
        },
        Command::Attack {
            id: two,
            target: sub,
        },
    ]);
    assert_eq!((w.unit(one).attack, w.unit(two).attack), (None, None));
}

#[test]
fn a_blast_on_the_water_above_hurts_it_and_brings_it_up() {
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\n[BOMBER]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    // Far enough that the bomber's sensors do not reach.
    let bomber = w.put(BOMBER, E, 17, 5);
    assert!(w.hidden(E, sub));
    let (x, y) = (centre(10), centre(5));
    w.step(&[Command::AttackGround { id: bomber, x, y }]);
    let hit = w.hurt(sub);
    w.step(&[Command::Stop { id: bomber }]);
    assert_eq!(w.surfacings(sub), [hit]);
    assert!(!w.sim.submerged(sub) && !w.hidden(E, sub));
    // Up for the rise, the delay and the dive again.
    w.run_to(hit + 1 + 8 + 9 + 8 - 1);
    assert!(!w.hidden(E, sub));
    w.step(&[]);
    assert!(w.hidden(E, sub));
}

#[test]
fn a_torpedo_already_on_its_way_strikes_a_boat_that_has_gone_down() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let at = w.sim.tick;
    let sub = w.put(LURKER, P, 10, 5);
    let other = w.put(LURKER, E, 16, 5);
    w.run_to(at + DOWN - 10);
    // It takes a few ticks to turn, and the torpedo a good many more.
    assert!(w.order(other, sub));
    w.run_to(at + DOWN + 1);
    assert!(w.sim.submerged(sub), "the torpedo is still on its way");
    assert_eq!(w.hp(sub), 1000);
    let hit = w.hurt(sub);
    assert_eq!(w.surfacings(sub), [hit]);
}

#[test]
fn a_weapon_that_needs_the_surface_brings_its_boat_up_before_it_fires() {
    let mut w = World::with(
        true,
        "[LOBBER]\nCanPassiveAquire=no\n[BRUTE]\nCanPassiveAquire=no\n",
    );
    let lobber = w.put(LOBBER, P, 10, 5);
    let buoy = w.put(BUOY, E, 14, 5);
    let watcher = w.put(BRUTE, E, 35, 12);
    w.face_east(lobber);
    w.sink(lobber);
    let at = w.sim.tick;
    assert!(w.order(lobber, buoy));
    assert_eq!(w.surfacings(lobber), [at]);
    assert!(w.shots(lobber).is_empty());
    // The first step in which an enemy may aim at it.
    assert!(!w.hidden(E, lobber));
    assert!(w.order(watcher, lobber));
    w.step(&[Command::Stop { id: watcher }]);
    w.run_to(at + 9);
    assert_eq!(w.shots(lobber), [at + 8]);
    w.step(&[Command::Stop { id: lobber }]);
    w.run_to(at + 24);
    assert!(!w.hidden(E, lobber));
    w.step(&[]);
    assert!(w.hidden(E, lobber), "lost on this tick");
    assert!(!w.order(watcher, lobber));
}

#[test]
fn an_enemy_in_the_next_cell_who_can_sense_forces_it_up() {
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\n[WADER]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 4, 5);
    w.put(WADER, P, 3, 4);
    w.sink(sub);
    w.run(5);
    assert!(w.sim.submerged(sub), "a friend does not force it up");
    w.put(WADER, E, 3, 5);
    assert!(!w.sim.submerged(sub));
    assert!(!w.hidden(E, sub) && !w.hidden(OTHER, sub));
    w.run(60);
    assert!(!w.sim.submerged(sub), "it stays up while he stands there");
}

#[test]
fn a_boat_is_repaired_at_the_yard_and_is_out_of_sight_there() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    w.sim.set_credits_of(P, 10_000);
    let dock = w.building(DOCK, P, 20, 4, 3);
    let sub = w.put(LURKER, P, 12, 5);
    w.sim.units.iter_mut().find(|u| u.id == sub).unwrap().hp = 400;
    w.step(&[Command::EnterBuilding {
        id: sub,
        building: dock,
    }]);
    let mut seen_hidden_at_dock = false;
    for _ in 0..2000 {
        w.step(&[]);
        seen_hidden_at_dock |= w.sim.docked_at(sub).is_some() && w.hidden(E, sub);
        if w.hp(sub) == 1000 {
            break;
        }
    }
    assert_eq!(w.hp(sub), 1000);
    assert!(seen_hidden_at_dock);
}

#[test]
fn a_boat_taken_by_mind_control_hides_from_its_old_owner() {
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\nSensors=no\n[HELMSMAN]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    // Somebody has to stay in the game when the boat changes sides.
    w.building(HUT, P, 0, 0, 1);
    let helm = w.put(HELMSMAN, E, 14, 5);
    assert!(w.order(helm, sub));
    for _ in 0..90 {
        if w.unit(sub).owner == E {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.unit(sub).owner, E);
    assert!(w.hidden(P, sub), "the old owner has no detector");
    assert!(!w.hidden(E, sub));
    w.step(&[Command::Destroy { id: helm }]);
    w.run(2);
    assert_eq!(w.unit(sub).owner, P);
    assert!(w.hidden(E, sub) && !w.hidden(P, sub));
}

#[test]
fn a_sonic_wave_hurts_everything_it_passes_and_leaves_its_boat_hidden() {
    let mut w = World::with(
        true,
        "[SINGER]\nCanPassiveAquire=no\nSensors=no\nSensorsSight=0\n",
    );
    let singer = w.put(SINGER, P, 10, 5);
    let friend = w.put(BUOY, P, 12, 5);
    let kin = w.put(SINGER, P, 11, 5);
    let cousin = w.put(SINGER, E, 13, 5);
    let end = w.put(BUOY, E, 15, 5);
    let beside = w.put(BUOY, E, 13, 7);
    let hut = w.building(HUT, E, 14, 5, 1);
    w.face_east(singer);
    w.sink(singer);
    w.sink(cousin);
    assert!(w.order(singer, end));
    let at = w.sim.tick - 1;
    assert_eq!(w.shots(singer), [at]);
    w.step(&[Command::Stop { id: singer }]);
    w.run(40);
    let hut_hp = w.sim.buildings.iter().find(|b| b.id == hut).unwrap().hp;
    // A wave lasts 20 ticks and covers 8 cells in them, so a thing `d` cells
    // off is struck on each tick after the front has passed it.
    assert_eq!(1000 - w.hp(friend), 15 * 7);
    assert_eq!(1000 - w.hp(cousin), 13 * 7);
    assert_eq!(900 - hut_hp, 10 * 7);
    assert_eq!(1000 - w.hp(end), 8 * 7);
    assert_eq!(w.hp(kin), 1000, "its own kind is immune");
    assert_eq!(w.hp(beside), 1000);
    assert_eq!(w.hp(singer), 1000);
    assert!(w.surfacings(singer).is_empty());
    assert!(w.hidden(E, singer));
    assert!(!w.surfacings(cousin).is_empty());
}

#[test]
fn a_sonic_wave_shakes_a_parasite_off() {
    let mut w = World::with(
        true,
        "[SINGER]\nCanPassiveAquire=no\n[LEECH]\nCanPassiveAquire=no\n",
    );
    let singer = w.put(SINGER, P, 10, 5);
    let friend = w.put(BUOY, P, 12, 5);
    let leech = w.put(LEECH, E, 13, 5);
    let end_of_line = w.put(BUOY, E, 15, 5);
    assert!(w.order(leech, friend));
    for _ in 0..90 {
        if w.sim.parasite_in(friend).is_some() {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.sim.parasite_in(friend), Some(leech));
    assert!(w.order(singer, end_of_line));
    w.run(30);
    assert_eq!(w.sim.parasite_in(friend), None);
}

#[test]
fn a_boat_that_is_raised_stops_an_attack_mover_until_it_goes_down_again() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n[Gun]\nROF=500\n");
    let brute = w.put(BRUTE, E, 14, 8);
    w.face_east(brute);
    let sub = w.put(LURKER, P, 20, 8);
    let (x, y) = (centre(35), centre(8));
    w.step(&[Command::AttackMove { id: brute, x, y }]);
    assert_eq!(w.unit(brute).attack, Some(sub));
    let hit = (w.log.iter())
        .find(|(_, e)| matches!(e, Event::Hit { target, .. } if *target == sub))
        .unwrap()
        .0;
    w.run_to(hit + 40);
    assert!(w.hidden(E, sub));
    assert_eq!(w.unit(brute).attack, None);
    w.run(1200);
    assert_eq!((w.unit(brute).x, w.unit(brute).y), (x, y));
    assert_eq!(w.shots(brute).len(), 1);
}

#[test]
fn a_gun_on_the_shore_leaves_what_is_under_water_alone() {
    let changes = "[LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n";
    let mut w = World::with(true, changes);
    let sub = w.put(LURKER, P, 6, 5);
    w.sink(sub);
    w.building(TOWER, E, 2, 5, 1);
    w.run(60);
    assert_eq!(w.hp(sub), 1000, "not seen");
    w.put(PICKET, E, 8, 7);
    w.run(60);
    assert!(!w.hidden(E, sub));
    assert_eq!(w.hp(sub), 1000, "seen, but out of the gun's reach");
    // The gun does shoot a boat that cannot dive.
    let mut old = World::with(false, changes);
    let sub = old.put(LURKER, P, 6, 5);
    old.building(TOWER, E, 2, 5, 1);
    old.run(60);
    assert!(old.hp(sub) < 1000);
}

#[test]
fn a_match_without_the_rules_keeps_everybody_in_sight() {
    let mut w = World::with(false, "");
    let sub = w.put(LURKER, P, 10, 5);
    w.run(60);
    assert!(!w.sim.uses_diving() && !w.sim.submerged(sub) && !w.hidden(E, sub));
    assert!(w.submergings(sub).is_empty());
    let bytes = w.sim.save_bytes().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("\"dive\"") && !text.contains("\"diving\""));
    assert!(!text.contains("\"sonic\""));
}

#[test]
fn a_save_is_refused_when_a_thing_that_cannot_dive_is_down() {
    let mut w = World::new();
    let sub = w.put(LURKER, P, 10, 5);
    let buoy = w.put(BUOY, E, 14, 5);
    w.sink(sub);
    let dive = w.unit(sub).dive;
    w.sim.units.iter_mut().find(|u| u.id == buoy).unwrap().dive = dive;
    assert!(w.sim.save_bytes().is_err());
}

#[test]
fn two_sides_with_different_detectors_each_learn_only_what_their_own_finds() {
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n[BRUTE]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    // Five cells off is within the picket's five. The second computer's
    // bomber sees six, and stands eight off.
    w.put(PICKET, E, 15, 5);
    w.put(BOMBER, OTHER, 18, 5);
    let near = w.put(BRUTE, E, 13, 7);
    let far = w.put(BRUTE, OTHER, 13, 3);
    assert!(!w.hidden(E, sub) && w.hidden(OTHER, sub));
    assert!(!w.order(far, sub), "its order is refused");
    assert!(w.order(near, sub));
    assert_eq!(w.unit(far).attack, None, "an ally's order tells it nothing");
    let hp = w.hp(sub);
    w.run(25);
    assert!(w.hp(sub) < hp);
    assert!(!w.shots(near).is_empty());
    assert!(w.shots(far).is_empty());
}

#[test]
fn a_mod_without_a_wait_does_not_raise_a_watched_boat_on_every_tick() {
    let mut w = World::with(
        true,
        "[General]\nCloakDelay=0\nCloakingStages=1\n[LURKER]\nCanPassiveAquire=no\nCloakingSpeed=1\n[PICKET]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    w.put(PICKET, E, 11, 5);
    w.run(30);
    assert_eq!(w.surfacings(sub).len(), 1);
    assert!(!w.sim.submerged(sub));
}

#[test]
fn a_chase_ends_where_the_hunters_side_loses_the_boat() {
    let mut w = World::with(
        true,
        "[LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n",
    );
    let sub = w.put(LURKER, P, 10, 5);
    w.sink(sub);
    let picket = w.put(PICKET, E, 14, 5);
    let brute = w.put(BRUTE, E, 35, 5);
    assert!(w.order(brute, sub));
    w.run(20);
    assert_eq!(w.unit(brute).attack, Some(sub));
    w.move_to(picket, 30, 12);
    w.run(900);
    assert!(w.hidden(E, sub));
    assert_eq!(w.unit(brute).attack, None);
    assert!(w.unit(brute).x > centre(17), "it stopped short");
    assert!(w.shots(brute).is_empty());
}

#[test]
fn a_leaper_does_not_follow_a_boat_down_but_a_leap_in_the_air_lands() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n[Jump]\nSpeed=2\n");
    let at = w.sim.tick;
    let sub = w.put(LURKER, P, 10, 5);
    let far = w.put(LEECH, E, 30, 5);
    assert!(w.order(far, sub));
    w.run_to(at + DOWN + 2);
    assert_eq!(w.unit(far).attack, None);
    assert!(w.unit(far).x > centre(12));

    let at = w.sim.tick;
    let sub = w.put(LURKER, P, 10, 10);
    let near = w.put(LEECH, E, 11, 10);
    w.run_to(at + DOWN - 3);
    w.step(&[Command::Attack {
        id: near,
        target: sub,
    }]);
    assert!(w.sim.leaper(near).is_some(), "it is in the air");
    assert!(!w.sim.submerged(sub));
    w.run(5);
    assert!(w.sim.submerged(sub) && w.sim.leaper(near).is_some());
    let hp = w.hp(sub);
    w.run(200);
    assert_eq!(w.sim.parasite_in(sub), Some(near), "it landed");
    assert!(w.hp(sub) < hp);
}

/// A dolphin of the player whose wave is on its way to `end`.
fn sung(w: &mut World, end: u32) -> u32 {
    let singer = w.put(SINGER, P, 10, 5);
    w.face_east(singer);
    w.sink(singer);
    assert!(w.order(singer, end));
    for _ in 0..20 {
        if w.sim.sonic_waves().next().is_some() {
            return singer;
        }
        w.step(&[]);
    }
    panic!("no wave");
}

#[test]
fn a_wave_spares_the_kin_of_whoever_holds_its_singer_now() {
    for taken in [false, true] {
        let mut w = World::with(
            true,
            "[SINGER]\nCanPassiveAquire=no\n[HELMSMAN]\nCanPassiveAquire=no\n",
        );
        w.building(HUT, P, 0, 0, 1);
        let kin = w.put(SINGER, P, 14, 5);
        let end = w.put(BUOY, E, 16, 5);
        let helm = w.put(HELMSMAN, E, 8, 5);
        w.face_east(helm);
        let singer = sung(&mut w, end);
        if taken {
            w.step(&[Command::Attack {
                id: helm,
                target: singer,
            }]);
            for _ in 0..10 {
                w.step(&[]);
            }
        }
        assert_eq!(w.unit(singer).owner, if taken { E } else { P });
        w.run(20);
        assert_eq!(w.hp(kin) < 1000, taken);
        assert!(w.hp(end) < 1000);
    }
}

#[test]
fn a_save_with_an_impossible_wave_or_boat_is_refused() {
    let mut w = World::with(true, "[SINGER]\nCanPassiveAquire=no\n");
    let end = w.put(BUOY, E, 14, 5);
    let singer = sung(&mut w, end);
    assert!(w.sim.save_bytes().is_ok());
    let refused = |change: &dyn Fn(&mut Sim)| {
        let mut sim = w.sim.clone();
        change(&mut sim);
        assert!(sim.save_bytes().is_err());
    };
    let next = w.sim.next_id_peek();
    fn wave(s: &mut Sim) -> &mut crate::sonic::Wave {
        &mut s.sonic.waves[0]
    }
    refused(&|s| wave(s).weapon ^= 1);
    refused(&|s| wave(s).age = crate::WAVE_TICKS);
    refused(&|s| wave(s).shooter = next);
    refused(&|s| wave(s).target = next);
    refused(&|s| wave(s).damage = -1);
    refused(&|s| wave(s).damage = (1 << 24) + 1);
    refused(&|s| wave(s).from.0 = Fix::from_raw(i32::MIN));
    refused(&|s| wave(s).to.1 = Fix::from_raw(i32::MAX));
    fn song(s: &mut Sim) -> &mut crate::sonic::Song {
        s.sonic.weapons.values_mut().next().unwrap()
    }
    refused(&|s| song(s).ambient = -1);
    refused(&|s| song(s).ambient = (1 << 20) + 1);
    refused(&|s| song(s).verses[3] = yr_rules::Decimal::from_int(1001));

    refused(&|s| s.diving.delay = 1 << 21);
    refused(&|s| *s.diving.boats.get_mut(&SINGER).unwrap() = 0);
    refused(&|s| *s.diving.boats.get_mut(&SINGER).unwrap() = 255 * 255 + 1);
    refused(&|s| *s.diving.sights.get_mut(&SINGER).unwrap() = 0);
    let t = w.sim.tick;
    let dive = |change: fn(&mut super::Dive, u64)| {
        refused(&|s| {
            let u = s.units.iter_mut().find(|u| u.id == singer).unwrap();
            change(u.dive.as_mut().unwrap(), t);
        });
    };
    dive(|d, t| (d.up, d.down) = (t + 9, t + 9));
    dive(|d, _| d.up = d.down + 1);
    dive(|d, t| d.down = t + 8 + 9 + 8 + 1);
}

#[test]
fn a_boat_on_land_stays_up() {
    let mut w = World::with(true, "[LURKER]\nCanPassiveAquire=no\n");
    let beached = w.put(LURKER, P, 2, 5);
    let afloat = w.put(LURKER, P, 9, 5);
    w.run(60);
    assert!(w.sim.submerged(afloat) && !w.sim.submerged(beached));
    assert!(w.surfacings(beached).is_empty());
    // One that is put ashore comes up.
    let u = w.sim.units.iter_mut().find(|u| u.id == afloat).unwrap();
    u.x = centre(2);
    w.run(10);
    assert!(!w.sim.submerged(afloat));
    assert_eq!(w.surfacings(afloat).len(), 1);
}

#[test]
fn fragments_do_not_go_after_what_is_under_water() {
    let mut w = World::with(
        true,
        "[SCOUT]\nPrimary=Comet\n[LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n\
         [Comet]\nDamage=20\nROF=20\nRange=7\nProjectile=Beam\nWarhead=WH\n\
         [Beam]\nInviso=yes\nShrapnelWeapon=Bit\nShrapnelCount=3\n\
         [Bit]\nDamage=9\nRange=3\nProjectile=Inviso\nWarhead=WH\n",
    );
    w.sim.configure_split_shots(&kinds(), &w.rules);
    let sub = w.put(LURKER, E, 15, 6);
    w.sink(sub);
    w.put(PICKET, P, 12, 8);
    let first = w.put(BUOY, E, 14, 5);
    let other = w.put(BUOY, E, 14, 7);
    let scout = w.put(SCOUT, P, 9, 5);
    assert!(!w.hidden(P, sub), "found");
    assert!(w.order(scout, first));
    w.hurt(first);
    assert!(w.hp(other) < 1000);
    assert!(w.sim.submerged(sub));
    assert_eq!(w.hp(sub), 1000);
}

#[test]
fn passengers_fire_only_at_a_boat_their_carrier_s_side_has_found() {
    for (reaches, found) in [(true, true), (true, false), (false, true)] {
        let mut w = World::with(
            true,
            &format!(
                "[SCOUT]\nNaval=no\nOpenTopped=yes\nPassengers=2\nSizeLimit=2\nPrimary=\n\
                 NavalTargeting=5\n\
                 [LURKER]\nCanPassiveAquire=no\n[PICKET]\nCanPassiveAquire=no\n\
                 [WADER]\nSize=1\nNavalTargeting={}\n",
                if reaches { 5 } else { 0 }
            ),
        );
        w.sim.configure_transports(&kinds(), &w.rules);
        w.sim.configure_open_topped(&kinds(), &w.rules);
        let sub = w.put(LURKER, E, 8, 5);
        w.sink(sub);
        // It stays on the shore.
        let ferry = w.put(SCOUT, P, 3, 5);
        w.sim.units.iter_mut().find(|u| u.id == ferry).unwrap().loco = Loco::Track;
        let wader = w.put(WADER, P, 2, 5);
        w.step(&[Command::Board {
            id: wader,
            carrier: ferry,
        }]);
        for _ in 0..30 {
            if !w.sim.passengers(ferry).is_empty() {
                break;
            }
            w.step(&[]);
        }
        assert_eq!(w.sim.passengers(ferry).len(), 1);
        if found {
            w.put(PICKET, P, 7, 8);
        }
        w.run(60);
        let name = (reaches, found);
        assert_eq!(w.hidden(P, sub), !found, "{name:?}");
        assert_eq!(w.hp(sub) < 1000, reaches && found, "{name:?}");
        // An order to the carrier does not help them either.
        assert_eq!(w.order(ferry, sub), found, "{name:?}");
        w.run(20);
        assert_eq!(w.hp(sub) < 1000, reaches && found, "{name:?}");
        w.step(&[Command::Stop { id: ferry }]);
        // On the surface anybody fires at it.
        w.sim.units.iter_mut().find(|u| u.id == sub).unwrap().dive = None;
        w.run(5);
        assert!(w.hp(sub) < 1000, "{name:?}");
    }
}
