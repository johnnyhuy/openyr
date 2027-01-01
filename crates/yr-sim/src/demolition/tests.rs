use crate::{
    terrain::Loco, ChargeOrder, Command, Event, Fix, Role, Sim, TerrainGrid, UnitSpec, WeaponSpec,
    OWNER_ENEMY, OWNER_PLAYER,
};
use yr_formats::IniFile;

const KINDS: [&str; 12] = [
    "SEAL", "IVAN", "ENG", "GI", "TANK", "HUT", "STATUE", "BIO", "GRND", "LAB", "PLANT", "DECOY",
];
const SEAL: u16 = 0;
const IVAN: u16 = 1;
const ENG: u16 = 2;
const GI: u16 = 3;
const TANK: u16 = 4;
const HUT: u16 = 5;
const STATUE: u16 = 6;
const BIO: u16 = 7;
const GRND: u16 = 8;
const LAB: u16 = 9;
const PLANT: u16 = 10;
const DECOY: u16 = 11;

const ME: u8 = OWNER_PLAYER;
const FOE: u8 = OWNER_ENEMY;

fn rules_text(detonate: &str) -> String {
    let all = ["100%"; 11].join(",");
    format!(
        "[Warheads]\n0=Boom\n1=Blow\n\
         [InfantryTypes]\n0=SEAL\n1=IVAN\n2=ENG\n3=GI\n\
         [VehicleTypes]\n0=TANK\n1=DECOY\n\
         [BuildingTypes]\n0=HUT\n1=STATUE\n2=BIO\n3=GRND\n4=LAB\n5=PLANT\n\
         [SEAL]\nC4=yes\nPrimary=Gun\nStrength=125\n\
         [IVAN]\nIvan=yes\nPrimary=Bomber\nExplodes=yes\nStrength=125\nAttackCursorOnFriendlies=yes\n\
         [ENG]\nEngineer=yes\nPrimary=Defuse\nBombSight=4\nStrength=75\n\
         [GI]\nPrimary=Gun\nStrength=125\n\
         [TANK]\nStrength=1000\n\
         [DECOY]\nStrength=1000\nBombable=no\n\
         [HUT]\nStrength=1000\n\
         [STATUE]\nStrength=1000\nCanC4=no\n\
         [BIO]\nStrength=1000\nInfantryAbsorb=yes\nPassengers=5\nExtraPower=100\n\
         [GRND]\nStrength=1000\nGrinding=yes\nSuperWeapon=Ward\n\
         [SuperWeaponTypes]\n0=Ward\n\
         [Ward]\nType=IronCurtain\nRechargeTime=.005\nIsPowered=false\nRange=1.4\n\
         [LAB]\nStrength=400\nSuperWeapon=Shield\n\
         [PLANT]\nStrength=400\nPower=200\n\
         [Gun]\nDamage=20\nROF=20\nRange=5\nProjectile=Inviso\nWarhead=SA\n\
         [Bomber]\nDamage=400\nROF=50\nRange=1.5\nProjectile=Inviso\nWarhead=Stick\n\
         [Defuse]\nDamage=1\nROF=20\nRange=1.5\nProjectile=Inviso\nWarhead=Cut\n\
         [Inviso]\nInviso=yes\n\
         [SA]\nVerses=100%,0%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
         [Stick]\nIvanBomb=yes\nVerses={all}\n\
         [Cut]\nBombDisarm=yes\nVerses={all}\n\
         [Boom]\nCellSpread=1.5\nPercentAtMax=.25\nVerses={all}\n\
         [Blow]\nVerses={all}\n\
         [Shield]\nType=ForceShield\nRechargeTime=1\nIsPowered=true\n\
         [General]\nForceShieldRadius=2\nForceShieldDuration=500\nForceShieldBlackoutDuration=4\n\
         [CombatDamage]\nIronCurtainDuration=100\nC4Delay=.03\nC4Warhead=Blow\nIvanWarhead=Boom\nIvanDamage=450\n\
         IvanTimedDelay=450\nIvanIconFlickerRate=8\n{detonate}"
    )
}

fn rules_with(detonate: &str) -> yr_rules::Rules {
    yr_rules::Rules::load(&IniFile::parse(&rules_text(detonate)), &IniFile::parse(""))
}

fn kinds() -> Vec<String> {
    KINDS.map(String::from).to_vec()
}

struct Scene {
    sim: Sim,
    rules: yr_rules::Rules,
    events: Vec<Event>,
}

impl Scene {
    fn new() -> Scene {
        Scene::with("", true)
    }

    fn with(detonate: &str, configure: bool) -> Scene {
        let rules = rules_with(detonate);
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 30, 30));
        if configure {
            sim.configure_support(&kinds(), &rules);
            sim.configure_demolitions(&kinds(), &rules);
        }
        Scene {
            sim,
            rules,
            events: Vec::new(),
        }
    }

    fn unit(&mut self, kind: u16, cell: (u16, u16), owner: u8) -> u32 {
        let (loco, weapon) = match kind {
            SEAL | GI => (Loco::Foot, Some("Gun")),
            IVAN => (Loco::Foot, Some("Bomber")),
            ENG => (Loco::Foot, Some("Defuse")),
            _ => (Loco::Track, None),
        };
        let weapon = weapon.map(|w| WeaponSpec::from_rules(&self.rules, w).unwrap());
        let hp = match kind {
            TANK | DECOY => 1000,
            ENG => 75,
            _ => 125,
        };
        self.sim.spawn_owned(
            kind,
            &UnitSpec {
                loco,
                speed: Fix::from_raw(128),
                hp,
                armor: 0,
                weapon,
                role: Role::Combat,
            },
            cell,
            owner,
        )
    }

    fn building(&mut self, kind: u16, cell: (u16, u16), owner: u8) -> u32 {
        let id = self.sim.next_id_peek();
        let size = if matches!(kind, LAB | PLANT) { 1 } else { 2 };
        self.run(&[Command::PlaceBuilding {
            kind,
            x: cell.0,
            y: cell.1,
            w: size,
            h: size,
            hp: if matches!(kind, LAB | PLANT) {
                400
            } else {
                1000
            },
            // The gun cannot hurt armour 1, so only a charge harms a HUT.
            armor: u8::from(kind == HUT),
            power: match kind {
                PLANT => 200,
                LAB => -50,
                _ => 0,
            },
            owner,
            role: Role::Combat,
        }]);
        id
    }

    fn run(&mut self, commands: &[Command]) {
        self.sim.step(commands);
        self.events.extend(self.sim.drain_events());
    }

    fn wait(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.run(&[]);
        }
    }

    /// Steps until `found`, at most `limit` ticks.
    fn until(&mut self, limit: u32, found: impl Fn(&Sim, &[Event]) -> bool) -> bool {
        for _ in 0..limit {
            if found(&self.sim, &self.events) {
                return true;
            }
            self.run(&[]);
        }
        found(&self.sim, &self.events)
    }

    fn attack(&mut self, id: u32, target: u32) {
        self.run(&[Command::Attack { id, target }]);
    }

    fn unit_hp(&self, id: u32) -> Option<i64> {
        self.sim.units().iter().find(|u| u.id == id).map(|u| u.hp)
    }

    fn hp(&self, id: u32) -> Option<i64> {
        self.unit_hp(id).or_else(|| {
            self.sim
                .buildings()
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.hp)
        })
    }

    fn cell(&self, id: u32) -> (i32, i32) {
        let u = self.sim.units().iter().find(|u| u.id == id).unwrap();
        (u.x.raw() >> 8, u.y.raw() >> 8)
    }

    fn planted(&self) -> usize {
        (self.events.iter())
            .filter(|e| matches!(e, Event::ChargePlanted { .. }))
            .count()
    }

    fn exploded(&self) -> usize {
        (self.events.iter())
            .filter(|e| matches!(e, Event::BombExploded { .. }))
            .count()
    }

    /// An Ivan of `side` stands beside `target` and sticks a bomb on it.
    fn bomb(&mut self, side: u8, cell: (u16, u16), target: u32) -> u32 {
        let ivan = self.unit(IVAN, cell, side);
        self.attack(ivan, target);
        assert!(
            self.until(60, |s, _| s.bomb_on(target).is_some()),
            "the bomb was never stuck"
        );
        ivan
    }

    fn walk(&mut self, id: u32, cell: (u16, u16)) {
        self.run(&[Command::Move {
            id,
            x: Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
        }]);
    }
}

/// Cells between a unit and a 2x2 footprint, counting diagonals as one.
fn gap(cell: (i32, i32), corner: (i32, i32)) -> i32 {
    let past = |p: i32, lo: i32| (lo - p).max(p - (lo + 1)).max(0);
    past(cell.0, corner.0).max(past(cell.1, corner.1))
}

#[test]
fn a_seal_plants_a_charge_that_goes_off_after_the_delay() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let seal = s.unit(SEAL, (6, 4), ME);
    assert_eq!(s.sim.charge_order(seal, hut), Some(ChargeOrder::Plant));
    s.attack(seal, hut);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    // .03 minutes of 900 ticks.
    let at = s.sim.charge_on(hut).unwrap().at;
    assert_eq!(at, s.sim.tick() - 1 + 27);
    assert_eq!(s.planted(), 1);
    assert_eq!(s.hp(hut), Some(1000), "the charge is not a gun shot");
    s.wait(26);
    assert_eq!(s.hp(hut), Some(1000));
    assert!(
        gap(s.cell(seal), (10, 4)) >= 2,
        "the planter steps away, it stands at {:?}",
        s.cell(seal)
    );
    s.wait(1);
    assert_eq!(s.hp(hut), None, "the building is gone");
    assert!(s.events.contains(&Event::Died { id: hut }));
    assert_eq!(s.unit_hp(seal), Some(125), "the planter goes on living");
}

#[test]
fn a_seal_can_plant_on_its_own_building_when_told_to_attack_it() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), ME);
    let seal = s.unit(SEAL, (6, 4), ME);
    s.attack(seal, hut);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    s.wait(27);
    assert_eq!(s.hp(hut), None);
}

#[test]
fn a_building_that_refuses_c4_is_only_shot() {
    let mut s = Scene::new();
    let statue = s.building(STATUE, (10, 4), FOE);
    let seal = s.unit(SEAL, (6, 4), ME);
    assert_eq!(s.sim.charge_order(seal, statue), None);
    s.attack(seal, statue);
    s.wait(100);
    assert_eq!(s.planted(), 0);
    assert!(s.hp(statue).unwrap() < 1000, "ordinary fire still hurts it");
}

#[test]
fn a_seal_does_not_plant_without_being_told() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (8, 4), FOE);
    let seal = s.unit(SEAL, (7, 4), ME);
    s.wait(100);
    assert_eq!(s.planted(), 0);
    assert_eq!(s.hp(hut), Some(1000));
    assert_eq!(s.unit_hp(seal), Some(125));
}

#[test]
fn a_building_takes_one_charge_at_a_time() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let a = s.unit(SEAL, (7, 4), ME);
    let b = s.unit(SEAL, (7, 5), ME);
    s.run(&[
        Command::Attack { id: a, target: hut },
        Command::Attack { id: b, target: hut },
    ]);
    s.wait(100);
    assert_eq!(s.planted(), 1);
    assert_eq!(s.hp(hut), None);
    assert!(s.unit_hp(a).is_some() && s.unit_hp(b).is_some());
}

#[test]
fn a_charge_goes_with_a_building_that_is_removed_first() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), ME);
    let seal = s.unit(SEAL, (7, 4), ME);
    s.attack(seal, hut);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    s.run(&[Command::Sell {
        id: hut,
        cost: 0,
        percent: yr_rules::Decimal::ONE,
    }]);
    assert!(s.sim.charge_on(hut).is_none());
    let bytes = s.sim.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&bytes).is_ok());
}

#[test]
fn a_force_shield_stops_the_charge() {
    let mut s = Scene::new();
    s.sim.configure_force_shield(&kinds(), &s.rules);
    s.building(PLANT, (1, 1), FOE);
    s.building(LAB, (1, 4), FOE);
    let hut = s.building(HUT, (10, 4), FOE);
    let seal = s.unit(SEAL, (7, 4), ME);
    assert!(s.until(1000, |sim, _| sim.force_shield_ready(FOE)));
    s.attack(seal, hut);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    s.run(&[Command::FireForceShield {
        owner: FOE,
        x: 10,
        y: 4,
    }]);
    s.wait(40);
    assert_eq!(s.hp(hut), Some(1000));
    assert!(s.sim.charge_on(hut).is_none(), "the charge is spent");
}

#[test]
fn a_planter_given_another_order_plants_nothing() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (20, 4), FOE);
    let seal = s.unit(SEAL, (4, 4), ME);
    s.attack(seal, hut);
    // Sent beside that same building, it only walks there.
    s.walk(seal, (19, 4));
    s.wait(100);
    assert_eq!(s.planted(), 0);
}

#[test]
fn ivan_sticks_a_bomb_instead_of_hurting() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let ivan = s.unit(IVAN, (7, 4), ME);
    assert_eq!(s.sim.charge_order(ivan, tank), Some(ChargeOrder::Stick));
    s.attack(ivan, tank);
    assert!(s.until(60, |sim, _| sim.bomb_on(tank).is_some()));
    let stuck = s.sim.tick();
    assert_eq!(s.hp(tank), Some(1000));
    assert!(s.events.contains(&Event::BombAttached {
        planter: ivan,
        carrier: tank
    }));
    let bomb = s.sim.bomb_on(tank).unwrap();
    assert_eq!((bomb.side, bomb.planter), (ME, ivan));
    assert_eq!(bomb.at, stuck - 1 + 450);
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == ivan).unwrap().attack,
        None,
        "one bomb per order"
    );
}

#[test]
fn the_bomb_goes_off_after_its_fuse_and_hurts_every_side() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let friend = s.unit(TANK, (8, 5), ME);
    let ivan = s.bomb(ME, (7, 4), tank);
    s.walk(ivan, (2, 20));
    let at = s.sim.bomb_on(tank).unwrap().at;
    s.wait((at - s.sim.tick()) as u32);
    assert_eq!((s.exploded(), s.hp(tank)), (0, Some(1000)));
    s.wait(1);
    assert_eq!(s.exploded(), 1);
    assert_eq!(s.hp(tank), Some(550), "the carrier takes IvanDamage once");
    let hurt = s.hp(friend).unwrap();
    assert!(
        (550..1000).contains(&hurt),
        "the planter's side too: {hurt}"
    );
    assert_eq!(s.sim.bomb_on(tank), None);
}

#[test]
fn what_cannot_carry_a_bomb_is_refused() {
    let mut s = Scene::new();
    let decoy = s.unit(DECOY, (8, 4), FOE);
    let tank = s.unit(TANK, (8, 8), FOE);
    let ivan = s.unit(IVAN, (7, 4), ME);
    assert_eq!(s.sim.charge_order(ivan, decoy), Some(ChargeOrder::Refused));
    s.attack(ivan, decoy);
    s.wait(60);
    assert_eq!(s.sim.bomb_on(decoy), None);
    assert_eq!(s.hp(decoy), Some(1000));
    s.bomb(ME, (7, 8), tank);
    let first = s.sim.bomb_on(tank).unwrap();
    let second = s.unit(IVAN, (9, 8), ME);
    assert_eq!(s.sim.charge_order(second, tank), Some(ChargeOrder::Refused));
    s.attack(second, tank);
    s.wait(60);
    assert_eq!(s.sim.bomb_on(tank), Some(first), "one bomb at a time");
}

#[test]
fn an_ivan_picks_its_own_targets_like_any_soldier() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    s.unit(IVAN, (7, 4), ME);
    assert!(s.until(60, |sim, _| sim.bomb_on(tank).is_some()));
}

#[test]
fn nobody_sticks_a_bomb_on_bare_ground() {
    let mut s = Scene::new();
    s.sim.enable_ground_fire();
    let ground = crate::garrison::centre((8, 4));
    let [seal, ivan, engineer] =
        [(SEAL, 4), (IVAN, 6), (ENG, 8)].map(|(kind, y)| s.unit(kind, (7, y), ME));
    let order = |id| Command::AttackGround {
        id,
        x: ground.0,
        y: ground.1,
    };
    s.run(&[seal, ivan, engineer].map(order));
    s.wait(30);
    let fired =
        |id| (s.events.iter()).any(|e| matches!(e, Event::Fired { shooter, .. } if *shooter == id));
    assert!(fired(seal), "a gun does shoot at the ground");
    assert!(!fired(ivan) && !fired(engineer));
    assert_eq!((s.cell(ivan), s.cell(engineer)), ((7, 6), (7, 8)));
}

#[test]
fn an_ivan_can_bomb_a_building_and_its_own_side() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let own = s.unit(TANK, (4, 8), ME);
    let ivan = s.bomb(ME, (7, 4), hut);
    assert_eq!(s.hp(hut), Some(1000));
    s.attack(ivan, own);
    assert!(s.until(200, |sim, _| sim.bomb_on(own).is_some()));
}

#[test]
fn a_destroyed_carrier_goes_off_at_once() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let near = s.unit(TANK, (8, 5), FOE);
    let ivan = s.bomb(ME, (7, 4), tank);
    s.walk(ivan, (2, 20));
    s.sim.units.iter_mut().find(|u| u.id == tank).unwrap().hp = 0;
    s.wait(2);
    assert_eq!(s.exploded(), 1);
    assert!(s.hp(near).unwrap() < 1000);
}

#[test]
fn a_bomb_carried_into_a_building_waits_for_the_door() {
    let mut s = Scene::new();
    let bio = s.building(BIO, (10, 4), ME);
    let gi = s.unit(GI, (7, 4), ME);
    let ivan = s.bomb(ME, (6, 4), gi);
    s.walk(ivan, (2, 20));
    s.run(&[Command::EnterBuilding {
        id: gi,
        building: bio,
    }]);
    assert!(s.until(60, |sim, _| sim.units().iter().all(|u| u.id != gi)));
    s.wait(500);
    assert_eq!(s.exploded(), 0);
    assert!(s.sim.bomb_on(gi).is_some(), "still carried");
    assert_eq!(s.hp(bio), Some(1000));
    let bytes = s.sim.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&bytes).is_ok());
    s.run(&[Command::Sell {
        id: bio,
        cost: 0,
        percent: yr_rules::Decimal::ONE,
    }]);
    assert!(s.until(60, |sim, _| sim.bomb_on(gi).is_none()));
    assert_eq!(s.exploded(), 1);
}

#[test]
fn a_passenger_who_dies_inside_sets_off_the_bomb_he_carries() {
    let text = (rules_text("").replace("[GI]\n", "[GI]\nSize=1\n"))
        .replace("[TANK]\n", "[TANK]\nPassengers=5\nSizeLimit=1\n");
    for sealed in [false, true] {
        let mut s = Scene::new();
        s.rules = yr_rules::Rules::load(&IniFile::parse(&text), &IniFile::parse(""));
        s.sim.configure_transports(&kinds(), &s.rules);
        let tank = s.unit(TANK, (15, 15), ME);
        let near = s.unit(TANK, (17, 15), ME);
        let gi = s.unit(GI, (14, 15), ME);
        let ivan = s.bomb(ME, (13, 15), gi);
        s.walk(ivan, (2, 25));
        s.run(&[Command::Board {
            id: gi,
            carrier: tank,
        }]);
        assert!(s.until(80, |sim, _| sim.passengers(tank).len() == 1));
        if sealed {
            let mut grid = TerrainGrid::new(0, 0, 30, 30);
            for (x, y) in (14..17).flat_map(|x| (14..17).map(move |y| (x, y))) {
                if (x, y) != (15, 15) {
                    grid.cell_mut(x, y).unwrap().ground = crate::terrain::Ground::Water;
                }
            }
            s.sim.set_terrain(grid);
        }
        s.run(&[Command::Destroy { id: tank }]);
        // With room outside he gets out, and the fuse goes on burning.
        assert_eq!(s.unit_hp(gi).is_none(), sealed);
        assert_eq!(s.exploded(), usize::from(sealed));
        assert_eq!(s.sim.bomb_on(gi).is_none(), sealed);
        assert_eq!(s.hp(near), Some(1000), "two cells away");
    }
}

#[test]
fn a_planter_sent_inside_instead_plants_nothing() {
    let mut s = Scene::new();
    let bio = s.building(BIO, (4, 4), ME);
    let hut = s.building(HUT, (10, 4), FOE);
    let seal = s.unit(SEAL, (9, 4), ME);
    s.run(&[
        Command::Attack {
            id: seal,
            target: hut,
        },
        Command::EnterBuilding {
            id: seal,
            building: bio,
        },
    ]);
    s.wait(30);
    assert_eq!(s.planted(), 0);
}

#[test]
fn infantry_marked_ivan_never_aims_at_what_refuses_bombs() {
    let text = rules_text("").replace("[GI]\n", "[GI]\nIvan=yes\n");
    let rules = yr_rules::Rules::load(&IniFile::parse(&text), &IniFile::parse(""));
    for marked in [false, true] {
        let mut s = Scene::new();
        if marked {
            s.sim.configure_demolitions(&kinds(), &rules);
        }
        let decoy = s.unit(DECOY, (8, 4), FOE);
        let tank = s.unit(TANK, (8, 6), FOE);
        let gi = s.unit(GI, (6, 5), ME);
        let can = |s: &Scene, target| {
            let u = s.sim.units().iter().find(|u| u.id == gi).unwrap();
            s.sim.can_attack_target(u, target)
        };
        assert!(can(&s, tank));
        assert_eq!(can(&s, decoy), !marked);
    }
}

#[test]
fn a_ground_carrier_takes_its_bomb_with_it() {
    let mut s = Scene::new();
    let grinder = s.building(GRND, (10, 4), ME);
    let tank = s.unit(TANK, (7, 4), ME);
    let ivan = s.bomb(ME, (6, 4), tank);
    s.walk(ivan, (2, 20));
    s.run(&[Command::EnterBuilding {
        id: tank,
        building: grinder,
    }]);
    assert!(s.until(60, |sim, _| sim.units().iter().all(|u| u.id != tank)));
    assert_eq!(s.sim.bomb_on(tank), None);
    s.wait(500);
    assert_eq!(s.exploded(), 0);
    assert_eq!(s.hp(grinder), Some(1000));
}

#[test]
fn a_bomb_stays_with_its_side_when_the_carrier_changes_hands() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let ivan = s.bomb(ME, (7, 4), tank);
    s.walk(ivan, (2, 20));
    let before = s.sim.bomb_on(tank);
    s.sim.change_sides(tank, ME);
    s.wait(5);
    assert_eq!(s.sim.bomb_on(tank), before);
    assert!(s.sim.bombs_seen_by(ME).iter().any(|b| b.carrier == tank));
}

#[test]
fn a_dying_ivan_explodes() {
    let mut s = Scene::new();
    let ivan = s.unit(IVAN, (8, 4), FOE);
    let near = s.unit(TANK, (8, 5), FOE);
    s.sim.units.iter_mut().find(|u| u.id == ivan).unwrap().hp = 0;
    s.wait(2);
    assert_eq!(s.exploded(), 1);
    assert!(s.hp(near).unwrap() < 1000);
}

#[test]
fn an_engineer_removes_a_bomb_when_told_to() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), ME);
    let ivan = s.unit(IVAN, (9, 4), ME);
    s.attack(ivan, tank);
    assert!(s.until(60, |sim, _| sim.bomb_on(tank).is_some()));
    s.walk(ivan, (25, 25));
    let engineer = s.unit(ENG, (3, 4), ME);
    assert_eq!(
        s.sim.charge_order(engineer, tank),
        Some(ChargeOrder::Disarm)
    );
    s.attack(engineer, tank);
    assert!(s.until(100, |sim, _| sim.bomb_on(tank).is_none()));
    assert!(s.events.contains(&Event::BombDisarmed {
        engineer,
        carrier: tank
    }));
    assert_eq!(s.hp(tank), Some(1000));
    assert_eq!(s.unit_hp(engineer), Some(75));
    s.wait(500);
    assert_eq!(s.exploded(), 0);
}

#[test]
fn an_engineer_never_hurts_what_carries_no_bomb() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let engineer = s.unit(ENG, (7, 4), ME);
    assert_eq!(
        s.sim.charge_order(engineer, tank),
        Some(ChargeOrder::Refused)
    );
    s.attack(engineer, tank);
    s.wait(100);
    assert_eq!(s.hp(tank), Some(1000));
}

#[test]
fn an_engineer_defuses_only_on_an_order_and_only_a_bomb_its_side_can_see() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), ME);
    let ivan = s.bomb(FOE, (9, 4), tank);
    s.walk(ivan, (25, 2));
    let far = s.unit(ENG, (20, 20), ME);
    assert_eq!(s.sim.charge_order(far, tank), Some(ChargeOrder::Refused));
    let near = s.unit(ENG, (5, 4), ME);
    s.wait(100);
    assert!(s.sim.bomb_on(tank).is_some(), "nobody told it to");
    // One Engineer beside it shows the bomb to the whole side.
    for engineer in [far, near] {
        let order = s.sim.charge_order(engineer, tank);
        assert_eq!(order, Some(ChargeOrder::Disarm));
    }
    s.attack(near, tank);
    assert!(s.until(100, |sim, _| sim.bomb_on(tank).is_none()));
    assert_eq!(s.exploded(), 0);
}

#[test]
fn a_bomb_stays_on_a_vehicle_that_deploys_and_packs_up() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), ME);
    let ivan = s.bomb(ME, (7, 4), tank);
    s.walk(ivan, (25, 25));
    s.wait(40);
    let yard = s.sim.next_id_peek();
    s.run(&[Command::Deploy {
        id: tank,
        vehicle_kind: TANK,
        building_kind: HUT,
        building: crate::BuildingSpec {
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            role: Role::ConstructionYard,
            adjacent: 2,
            base_normal: true,
            water_bound: false,
            free_unit: None,
            slaves: None,
        },
    }]);
    assert!(s.sim.bomb_on(yard).is_some(), "on the building");
    let packed = s.sim.next_id_peek();
    s.run(&[Command::Undeploy {
        id: yard,
        building_kind: HUT,
        vehicle_kind: TANK,
        vehicle: UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 1000,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        packing_ticks: 0,
        destination: None,
    }]);
    assert!(s.sim.bomb_on(packed).is_some(), "on the vehicle again");
}

#[test]
fn a_bomb_is_seen_by_its_own_side_and_by_bomb_sight() {
    let mut s = Scene::new();
    let tank = s.unit(TANK, (8, 4), FOE);
    let ivan = s.bomb(ME, (7, 4), tank);
    s.walk(ivan, (25, 25));
    s.wait(4);
    let seen = |s: &Scene, side| {
        (s.sim.bombs_seen_by(side).iter())
            .map(|b| b.carrier)
            .collect::<Vec<_>>()
    };
    assert_eq!(seen(&s, ME), [tank]);
    assert!(seen(&s, FOE).is_empty());
    s.unit(ENG, (13, 4), FOE);
    assert!(seen(&s, FOE).is_empty(), "five cells is past BombSight=4");
    let mut s2 = Scene::new();
    let tank = s2.unit(TANK, (8, 4), FOE);
    s2.unit(ENG, (12, 4), FOE);
    let mark = s2.unit(IVAN, (7, 4), ME);
    s2.attack(mark, tank);
    assert!(s2.until(60, |sim, _| sim.bomb_on(tank).is_some()));
    assert_eq!(seen(&s2, FOE), [tank]);
}

#[test]
fn the_installed_flags_allow_no_detonation_by_hand() {
    for (flags, side, goes_off) in [
        (
            "CanDetonateTimeBomb=no\nCanDetonateDeathBomb=no\n",
            ME,
            false,
        ),
        ("CanDetonateTimeBomb=yes\n", FOE, true),
        ("CanDetonateDeathBomb=yes\n", FOE, false),
        ("CanDetonateDeathBomb=yes\n", ME, true),
    ] {
        let mut s = Scene::with(flags, true);
        let tank = s.unit(TANK, (8, 4), side);
        s.bomb(ME, (7, 4), tank);
        s.run(&[Command::DetonateBomb { id: tank }]);
        s.wait(2);
        // The Ivan beside it may die in the blast and go off too.
        assert_eq!(s.exploded() > 0, goes_off, "{flags} {side}");
    }
}

#[test]
fn a_match_saved_with_a_charge_and_a_bomb_goes_on_the_same() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let seal = s.unit(SEAL, (6, 4), ME);
    let tank = s.unit(TANK, (8, 14), FOE);
    let walker = s.unit(SEAL, (2, 20), ME);
    let other = s.building(HUT, (24, 20), FOE);
    s.bomb(ME, (7, 14), tank);
    s.run(&[
        Command::Attack {
            id: seal,
            target: hut,
        },
        Command::Attack {
            id: walker,
            target: other,
        },
    ]);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    assert!(s.sim.has_demolitions());
    let bytes = s.sim.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), s.sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    for _ in 0..600 {
        s.sim.step(&[]);
        copy.step(&[]);
        assert_eq!(
            copy.state_hash(),
            s.sim.state_hash(),
            "tick {}",
            copy.tick()
        );
    }
}

#[test]
fn rules_without_charges_or_bombs_change_nothing_in_a_save() {
    let r = yr_rules::Rules::load(
        &IniFile::parse("[InfantryTypes]\n0=GI\n[GI]\nStrength=1\n"),
        &IniFile::parse(""),
    );
    let mut plain = Sim::new(7);
    let mut configured = Sim::new(7);
    configured.configure_demolitions(&["GI".to_string()], &r);
    assert!(!configured.has_demolitions());
    plain.step(&[]);
    configured.step(&[]);
    assert_eq!(plain.state_hash(), configured.state_hash());
    assert_eq!(
        plain.save_bytes().unwrap(),
        configured.save_bytes().unwrap()
    );
}

#[test]
fn an_older_match_only_shoots() {
    let mut s = Scene::with("", false);
    let hut = s.building(STATUE, (10, 4), FOE);
    let seal = s.unit(SEAL, (7, 4), ME);
    assert_eq!(s.sim.charge_order(seal, hut), None);
    s.attack(seal, hut);
    s.wait(60);
    assert_eq!(s.planted(), 0);
    assert!(s.hp(hut).unwrap() < 1000);
}

/// A save taken after every tick loads as the same match.
fn saves_through(s: &mut Scene, ticks: u32) {
    for _ in 0..ticks {
        let bytes = s.sim.save_bytes().unwrap();
        let tick = s.sim.tick();
        let copy = Sim::from_save_bytes(&bytes).unwrap_or_else(|e| panic!("tick {tick}: {e}"));
        assert_eq!(copy.state_hash(), s.sim.state_hash(), "tick {tick}");
        s.wait(1);
    }
}

#[test]
fn a_planter_that_dies_on_the_way_leaves_a_save_that_loads() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (20, 4), FOE);
    let seal = s.unit(SEAL, (4, 4), ME);
    for x in [8, 9, 10, 11] {
        s.unit(GI, (x, 6), FOE);
    }
    s.attack(seal, hut);
    saves_through(&mut s, 200);
    assert_eq!(s.unit_hp(seal), None);
}

#[test]
fn a_second_planter_outlives_its_building_and_the_save_still_loads() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let first = s.unit(SEAL, (8, 4), ME);
    let second = s.unit(SEAL, (2, 28), ME);
    s.run(&[
        Command::Attack {
            id: first,
            target: hut,
        },
        Command::Attack {
            id: second,
            target: hut,
        },
    ]);
    saves_through(&mut s, 120);
    assert_eq!(s.hp(hut), None);
}

#[test]
fn a_planter_blown_up_on_the_way_leaves_a_save_that_loads() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (26, 4), FOE);
    let seal = s.unit(SEAL, (4, 4), ME);
    let ivan = s.bomb(FOE, (3, 4), seal);
    s.run(&[Command::Remove { id: ivan }]);
    s.wait(430);
    assert_eq!(s.unit_hp(seal), Some(125));
    s.attack(seal, hut);
    saves_through(&mut s, 60);
    assert_eq!(s.unit_hp(seal), None);
}

#[test]
fn hostile_charge_and_bomb_saves_are_refused() {
    let mut s = Scene::new();
    let hut = s.building(HUT, (10, 4), FOE);
    let seal = s.unit(SEAL, (8, 4), ME);
    let walker = s.unit(SEAL, (2, 28), ME);
    let tank = s.unit(TANK, (8, 14), FOE);
    let gi = s.unit(GI, (28, 28), ME);
    let ivan = s.bomb(ME, (7, 14), tank);
    s.run(&[
        Command::Attack {
            id: seal,
            target: hut,
        },
        Command::Attack {
            id: walker,
            target: hut,
        },
    ]);
    assert!(s.until(100, |sim, _| sim.charge_on(hut).is_some()));
    let bytes = s.sim.save_bytes().unwrap();
    let base: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    let loads = |json: &serde_json::Value| {
        let mut raw = bytes[..12].to_vec();
        raw.extend(serde_json::to_vec(json).unwrap());
        Sim::from_save_bytes(&raw).is_ok()
    };
    assert!(loads(&base));
    let hash = |json: &serde_json::Value| {
        let mut raw = bytes[..12].to_vec();
        raw.extend(serde_json::to_vec(json).unwrap());
        Sim::from_save_bytes(&raw).unwrap().state_hash()
    };
    assert_eq!(hash(&base), s.sim.state_hash());
    let table = &base["demolitions"];
    let (hut, walker, tank) = (hut.to_string(), walker.to_string(), tank.to_string());
    let charge = &table["charges"][&hut];
    let bomb = &table["bombs"][&tank];
    let edits = [
        ("charges", "999", charge.clone()),
        ("charges", &tank, charge.clone()),
        ("bombs", "999", bomb.clone()),
        ("orders", "999", table["orders"][&walker].clone()),
        ("orders", &tank, table["orders"][&walker].clone()),
    ];
    for (name, key, value) in edits {
        let mut json = base.clone();
        json["demolitions"][name][key] = value;
        assert!(!loads(&json), "accepted {name}.{key}");
    }
    for (name, key, field) in [("charges", &hut, "at"), ("bombs", &tank, "at")] {
        let mut json = base.clone();
        json["demolitions"][name][key][field] = u64::MAX.into();
        assert!(!loads(&json), "accepted a late {name}");
        json["demolitions"][name][key][field] = 2_000_000.into();
        assert!(!loads(&json), "accepted a fuse longer than the rules give");
    }
    for (name, key) in [("charges", &hut), ("bombs", &tank)] {
        for planter in [999_999, gi, tank.parse().unwrap()] {
            let mut json = base.clone();
            json["demolitions"][name][key]["planter"] = planter.into();
            assert!(!loads(&json), "accepted {planter} as planter of {name}");
        }
    }
    let mut json = base.clone();
    json["demolitions"]["bombs"][ivan.to_string()] = bomb.clone();
    assert!(!loads(&json), "accepted a bomb he stuck on himself");
    let mut json = base.clone();
    json["demolitions"]["blasts"] = serde_json::json!([{
        "source": gi, "x": i32::MAX, "y": 0, "planter": gi, "death": null, "direct": false
    }]);
    assert!(!loads(&json), "accepted an explosion off the map");
    json["demolitions"]["blasts"][0]["x"] = 0.into();
    assert!(loads(&json));
    let mut json = base.clone();
    (json["demolitions"].as_object_mut().unwrap()).remove("rules");
    assert!(!loads(&json), "accepted bombs without rules");
    // Every part of the table is in the state hash.
    for (name, key, field, value) in [
        ("charges", &hut, "planter", walker.parse().unwrap()),
        ("bombs", &tank, "side", 1u32),
    ] {
        let mut json = base.clone();
        json["demolitions"][name][key][field] = value.into();
        assert_ne!(hash(&json), s.sim.state_hash(), "{name} is not hashed");
    }
    let mut json = base.clone();
    (json["demolitions"].as_object_mut().unwrap()).remove("orders");
    assert_ne!(hash(&json), s.sim.state_hash(), "orders are not hashed");
}

#[test]
fn a_force_shield_keeps_a_bomb_off_a_building() {
    let mut s = Scene::new();
    s.sim.configure_force_shield(&kinds(), &s.rules);
    s.building(PLANT, (1, 1), FOE);
    s.building(LAB, (1, 4), FOE);
    let hut = s.building(HUT, (10, 4), FOE);
    // The shield takes longer to charge than the fuse burns.
    assert!(s.until(1000, |sim, _| sim.force_shield_ready(FOE)));
    let ivan = s.bomb(ME, (9, 4), hut);
    s.run(&[Command::Remove { id: ivan }]);
    let at = s.sim.bomb_on(hut).unwrap().at;
    while s.sim.tick() + 20 < at {
        s.wait(1);
    }
    s.run(&[Command::FireForceShield {
        owner: FOE,
        x: 10,
        y: 4,
    }]);
    s.wait(40);
    assert_eq!((s.exploded(), s.hp(hut)), (1, Some(1000)));
    assert!(s.sim.bomb_on(hut).is_none(), "the bomb is spent");
}

#[test]
fn the_iron_curtain_keeps_a_bomb_off_a_tank() {
    let mut s = Scene::new();
    s.sim.configure_powers(&kinds(), &s.rules, true);
    s.building(GRND, (1, 1), FOE);
    let tank = s.unit(TANK, (10, 10), FOE);
    let ivan = s.bomb(ME, (9, 10), tank);
    s.run(&[Command::Remove { id: ivan }]);
    assert!(s.until(1000, |sim, _| sim.power_ready(FOE, crate::Power::Curtain)));
    let at = s.sim.bomb_on(tank).unwrap().at;
    while s.sim.tick() + 20 < at {
        s.wait(1);
    }
    s.run(&[Command::FirePower {
        owner: FOE,
        power: crate::Power::Curtain,
        x: 10,
        y: 10,
    }]);
    s.wait(40);
    assert_eq!((s.exploded(), s.hp(tank)), (1, Some(1000)));
    assert!(s.sim.bomb_on(tank).is_none(), "the bomb is spent");
}
