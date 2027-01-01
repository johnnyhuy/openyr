use super::*;
use crate::{
    terrain::{Loco, Overlay},
    Command, Fix, TerrainGrid, OWNER_ENEMY as E, OWNER_PLAYER as P,
};
use yr_formats::IniFile;

mod blocked;

const KINDS: [&str; 15] = [
    "Yard", "Plant", "Mill", "Works", "Hut", "Dome", "Pill", "Coil", "Sam", "Bunker", "Dud",
    "Tank", "Man", "Jet", "Rocket",
];
const PLANT: u16 = 1;
const PILL: u16 = 6;
const COIL: u16 = 7;
const SAM: u16 = 8;
const BUNKER: u16 = 9;
const TANK: u16 = 11;
const MAN: u16 = 12;
const JET: u16 = 13;

const TYPES: &str = "[BuildingTypes]\n0=Yard\n1=Plant\n2=Mill\n3=Works\n4=Hut\n5=Dome\n6=Pill\n\
    7=Coil\n8=Sam\n9=Bunker\n10=Dud\n[VehicleTypes]\n0=Tank\n1=Rocket\n[InfantryTypes]\n0=Man\n1=Jet\n\
    [Tank]\nCost=700\nPrimary=Round\n[Man]\nCost=100\nPrimary=Round\nOccupier=yes\n\
    [Jet]\nCost=600\nPrimary=Round\nConsideredAircraft=yes\n[Rocket]\nCost=800\nPrimary=Lob\n\
    [Pill]\nPrimary=Round\nAntiInfantryValue=25\nAntiArmorValue=10\n\
    [Coil]\nPrimary=Round\nPowered=yes\nAntiInfantryValue=25\nAntiArmorValue=25\n\
    [Sam]\nPrimary=Flak\nPowered=yes\nAntiAirValue=25\n\
    [Bunker]\nCanBeOccupied=yes\nCanOccupyFire=yes\nMaxNumberOccupants=2\nAntiInfantryValue=25\n\
    [Dud]\nWeapon1=Round\nAntiInfantryValue=25\nAntiArmorValue=25\nAntiAirValue=25\n\
    [Round]\nDamage=20\nROF=15\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n\
    [Flak]\nDamage=20\nROF=15\nRange=8\nSpeed=60\nProjectile=Sky\nWarhead=AP\n\
    [Shell]\nAG=yes\n[Sky]\nAA=yes\nAG=no\n\
    [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
const LIST: &str = "[AI]\nAlliedBaseDefenses=Pill,Coil,Sam\nAIForcePredictionFudge=0,0,0\n\
    PowerSurplus=50\n[General]\nAlliedBaseDefenseCounts=12,6,2\n";

/// Width, height, power, cost, reach, what it needs and its part in the base.
fn structure(kind: u16) -> (u16, u16, i64, i64, u8, &'static [u16], Role) {
    match kind {
        0 => (3, 3, 0, 3000, 2, &[], Role::ConstructionYard),
        1 => (2, 2, 200, 800, 2, &[0], Role::Combat),
        2 => (4, 3, -50, 2000, 2, &[0, 1], Role::Refinery),
        3 => (5, 3, -25, 2000, 2, &[0, 2], Role::WarFactory),
        4 => (3, 2, -10, 500, 2, &[0, 1], Role::Barracks),
        5 => (2, 2, -50, 1000, 2, &[0, 2], Role::Combat),
        6 => (1, 1, 0, 500, 4, &[0, 4], Role::Combat),
        7 => (1, 1, -75, 1500, 2, &[0, 5], Role::Combat),
        8 => (1, 1, -50, 1000, 4, &[0, 4], Role::Combat),
        9 => (2, 2, 0, 500, 2, &[0], Role::Combat),
        _ => (1, 1, 0, 100, 4, &[0], Role::Combat),
    }
}

fn build(kind: u16) -> AiBuild {
    let (w, h, power, cost, adjacent, needs, role) = structure(kind);
    AiBuild {
        factory: if kind >= PILL {
            Factory::Defence
        } else {
            Factory::Building
        },
        kind,
        product: Product::Building(BuildingSpec {
            w,
            h,
            hp: 400,
            armor: 0,
            power,
            role,
            adjacent,
            base_normal: kind < PILL,
            free_unit: None,
            slaves: None,
            water_bound: false,
        }),
        cost,
        ticks: 60,
        prerequisites: needs.iter().map(|&n| vec![n]).collect(),
        unit_prerequisites: BTreeMap::new(),
    }
}

fn place(kind: u16, x: u16, y: u16, owner: u8) -> Command {
    let (w, h, power, _, _, _, role) = structure(kind);
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w,
        h,
        hp: 400,
        armor: 0,
        power,
        owner,
        role,
    }
}

fn names() -> Vec<String> {
    KINDS.map(str::to_owned).to_vec()
}

fn rules(extra: &str) -> Rules {
    Rules::load(
        &IniFile::parse(&format!("{TYPES}{extra}")),
        &IniFile::default(),
    )
}

fn configured(rules: &Rules, side: u16) -> Sim {
    let mut s = Sim::new(5);
    s.set_terrain(TerrainGrid::new(0, 0, side.into(), 64));
    s.configure_garrisons(
        KINDS
            .iter()
            .map(|&k| match k {
                "Man" => GarrisonType::Infantry,
                "Bunker" => GarrisonType::Bunker(2),
                _ => GarrisonType::Ineligible,
            })
            .collect(),
    );
    s.configure_target_rules(&names(), rules);
    s.configure_defences(&names(), rules);
    s.configure_garrison_fire(&names(), rules);
    s
}

/// A standing base with room around it, a computer that builds structures
/// but no units, and an enemy yard far to the east.
fn based(extra: &str, base: &[(u16, u16, u16)]) -> Sim {
    let rules = rules(extra);
    let mut s = configured(&rules, 120);
    let mut start: Vec<_> = base.iter().map(|&(k, x, y)| place(k, x, y, E)).collect();
    start.push(place(0, 100, 30, P));
    // A miner of its own, so no stand-in income moves the credits.
    let id = s.next_id_peek() + start.len() as u32;
    start.extend([
        Command::Spawn {
            kind: 14,
            x: Fix::from_int(1),
            y: Fix::from_int(1),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner { id, owner: E },
        Command::AssignRole {
            id,
            role: Role::Harvester,
        },
    ]);
    s.step(&start);
    s.set_credits_of(E, 50_000);
    s.set_ai(Some(controller(&s, &rules, E)));
    s
}

fn controller(s: &Sim, rules: &Rules, owner: u8) -> SkirmishAi {
    let mut ai = SkirmishAi::new(owner, P, (1..=10).map(build).collect());
    let side = &rules.globals.base_defences.allied;
    ai.set_base_plan(BasePlan::load(s, &ai, &names(), rules, side, 1));
    ai
}

const BASE: [(u16, u16, u16); 6] = [
    (0, 30, 30),
    (1, 34, 30),
    (2, 29, 25),
    (3, 24, 34),
    (4, 36, 34),
    (5, 26, 30),
];

fn run(s: &mut Sim, ticks: u64) {
    for _ in 0..ticks {
        s.step(&[]);
    }
}

fn posts(s: &Sim, owner: u8) -> Vec<(u16, (u16, u16))> {
    let defends = |b: &&crate::Building| b.owner == owner && b.kind >= PILL;
    (s.buildings.iter().filter(defends))
        .map(|b| (b.kind, b.cell))
        .collect()
}

fn loss(cell: (u16, u16), until: u64) -> Loss {
    Loss { cell, until }
}

fn post(cell: (u16, u16)) -> Post {
    let (crew, since) = (0, 1);
    Post { cell, crew, since }
}

fn plan(s: &Sim) -> &BasePlan {
    s.ai().unwrap().base_plan().unwrap()
}

/// Paid for and finished, but not placed yet.
fn finished(s: &mut Sim, kind: u16) {
    let done = build(kind);
    order(s, E, &done);
    let queue = &mut s.economies.get_mut(&E).unwrap().production;
    let o = queue.iter_mut().find(|o| o.kind == kind).unwrap();
    (o.progress, o.paid) = (o.total(), o.cost);
}

/// Ground units far from the base and out of the fight.
fn army(s: &mut Sim, kind: u16, count: i32) {
    for i in 0..count {
        let id = s.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(100 + i % 8),
                y: Fix::from_int(50 + i / 8),
                loco: if kind == JET { Loco::Fly } else { Loco::Track },
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner: P },
        ]);
    }
}

fn gap(a: (u16, u16), b: (u16, u16)) -> u16 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}

#[test]
fn a_base_gains_defences_up_to_the_count_for_its_level_and_keeps_its_power_on() {
    let mut s = based(LIST, &BASE);
    army(&mut s, TANK, 4);
    let mut seen = 0;
    for _ in 0..12_000 {
        s.step(&[]);
        let n = posts(&s, E).len();
        assert!(n <= 6, "{n}");
        assert!(n == seen || n == seen + 1);
        seen = n;
    }
    assert_eq!(seen, 6);
    assert!(posts(&s, E).iter().any(|p| p.0 == COIL));
    let (supply, load) = s.power_of(E);
    assert!(supply >= load + 50, "{supply}/{load}");
    assert_eq!(plan(&s).count(), 6);
}

#[test]
fn a_small_base_plans_fewer_than_the_count() {
    let extra = LIST.replace("12,6,2", "90,90,90");
    let mut s = based(&extra, &BASE);
    s.set_credits_of(E, 500_000);
    run(&mut s, 30_000);
    let (guns, rest): (Vec<_>, Vec<_>) =
        (s.buildings.iter().filter(|b| b.owner == E)).partition(|b| b.kind >= PILL);
    assert!(rest.len() >= BASE.len());
    assert_eq!(guns.len(), PER_BUILDING * rest.len());
}

#[test]
fn the_economy_comes_before_the_first_defence() {
    let mut s = based(LIST, &[(0, 30, 30)]);
    let mut first = None;
    for _ in 0..4000 {
        s.step(&[]);
        let defended = s
            .production_of(E)
            .iter()
            .any(|o| o.factory == Factory::Defence);
        if defended && first.is_none() {
            first = Some(s.tick());
            for role in [Role::Refinery, Role::WarFactory, Role::Barracks] {
                assert!(s.buildings.iter().any(|b| b.owner == E && b.role == role));
            }
        }
    }
    assert!(first.is_some());
}

#[test]
fn a_lost_refinery_is_paid_for_before_another_defence() {
    let mut s = based(LIST, &BASE);
    run(&mut s, 31);
    let id = s.buildings.iter().find(|b| b.kind == 2).unwrap().id;
    let started = s.production_of(E).len();
    s.step(&[Command::Destroy { id }]);
    let mut rebuilt = None;
    for _ in 0..600 {
        s.step(&[]);
        if rebuilt.is_none() && s.buildings.iter().any(|b| b.owner == E && b.kind == 2) {
            rebuilt = Some(s.tick());
        }
        if rebuilt.is_none() {
            assert!(posts(&s, E).len() <= started);
        }
    }
    assert!(rebuilt.is_some());
}

/// What a plan picks against one army, over many draws.
fn picks(extra: &str, forces: &[(u16, i32)], draws: usize) -> BTreeMap<u16, usize> {
    let mut s = based(extra, &BASE);
    let mut ai = s.ai().unwrap().clone();
    s.set_ai(None);
    s.step(&[place(PLANT, 40, 30, E)]);
    for &(kind, count) in forces {
        army(&mut s, kind, count);
    }
    let plan = ai.base_plan.take().unwrap();
    let mut found = BTreeMap::new();
    for _ in 0..draws {
        if let Some(kind) = plan.pick(&mut s, &ai, &|o| o == P) {
            *found.entry(kind).or_default() += 1;
        }
    }
    found
}

#[test]
fn the_choice_follows_what_the_enemy_has_spent_most_on() {
    // Seven hundred credits of tank against six hundred of soldiers.
    let armour = picks(LIST, &[(TANK, 1), (MAN, 6)], 3500);
    assert_eq!(armour.keys().copied().collect::<Vec<_>>(), [PILL, COIL]);
    // Ten against twenty five.
    assert!((850..1150).contains(&armour[&PILL]), "{armour:?}");
    let infantry = picks(LIST, &[(TANK, 1), (MAN, 8)], 2000);
    assert_eq!(infantry.keys().copied().collect::<Vec<_>>(), [PILL, COIL]);
    assert!((850..1150).contains(&infantry[&PILL]), "{infantry:?}");
    // A soldier with a jet pack is an aircraft here.
    let air = picks(LIST, &[(TANK, 1), (JET, 2)], 200);
    assert_eq!(air.into_iter().collect::<Vec<_>>(), [(SAM, 200)]);
    // Nothing in the field is answered as armour.
    assert!(!picks(LIST, &[], 200).contains_key(&SAM));
}

#[test]
fn a_blurred_estimate_can_answer_the_smaller_force() {
    let forces = [(TANK, 7), (JET, 7)];
    let blur = |percent: &str| {
        let extra = LIST.replace("Fudge=0,0,0", &format!("Fudge=0,{percent},0"));
        picks(&extra, &forces, 1000).get(&SAM).copied().unwrap_or(0)
    };
    assert_eq!(blur("0"), 0);
    // Seven hundred less five percent still beats six hundred and five more.
    assert_eq!(blur("5"), 0);
    let quarter = blur("25");
    let wide = blur("80");
    assert!((150..450).contains(&quarter), "{quarter}");
    assert!(wide > quarter && wide < 500, "{wide}");
}

#[test]
fn only_a_decision_draws_from_the_match() {
    let quiet = |s: &mut Sim, ticks| {
        let before = s.clone().next_random();
        run(s, ticks);
        s.clone().next_random() == before
    };
    // Nothing that can be afforded, then a full set.
    let mut poor = based(LIST, &BASE);
    poor.set_credits_of(E, RESERVE + 499);
    assert!(quiet(&mut poor, 900));
    assert!(poor.production_of(E).is_empty() && posts(&poor, E).is_empty());
    let mut s = based(LIST, &BASE);
    run(&mut s, 12_000);
    assert_eq!(posts(&s, E).len(), 6);
    assert!(quiet(&mut s, 900));
    // A controller without a plan never draws or defends.
    let mut old = based(LIST, &BASE);
    let mut ai = old.ai().unwrap().clone();
    ai.set_base_plan(None);
    ai.builds.retain(|b| b.kind < PILL);
    old.set_ai(Some(ai));
    assert!(quiet(&mut old, 3000));
    assert!(posts(&old, E).is_empty() && !old.plans_base_defences());
    let saved = String::from_utf8(old.save_bytes().unwrap()[12..].to_vec()).unwrap();
    assert!(!saved.contains("base_plan"));
}

#[test]
fn a_shortage_of_power_is_answered_with_a_plant_before_anything_that_drains() {
    let mut s = based(LIST, &BASE);
    army(&mut s, MAN, 4);
    run(&mut s, 12_000);
    let before = posts(&s, E);
    assert!(before.iter().any(|p| p.0 == COIL));
    let plants: Vec<_> = (s.buildings.iter())
        .filter(|b| b.owner == E && b.kind == PLANT)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    assert!(plants.len() > 1, "one plant cannot feed them");
    s.step(&plants);
    let coil = s.buildings.iter().find(|b| b.kind == COIL).unwrap().id;
    let online = |s: &Sim| s.power_of(E).0 >= s.power_of(E).1;
    assert!(!online(&s));
    // Room for another, which must wait for the power.
    s.step(&[Command::Destroy { id: coil }]);
    let mut ticks = 0;
    while !online(&s) {
        s.step(&[]);
        ticks += 1;
        assert!(ticks < 2000, "{:?}", s.power_of(E));
        for o in s.production_of(E) {
            assert!([PLANT, PILL].contains(&o.kind), "{o:?}");
        }
    }
    run(&mut s, 3000);
    assert_eq!(posts(&s, E).len(), before.len());
    let (supply, load) = s.power_of(E);
    assert!(supply >= load + 50, "{supply}/{load}");
}

#[test]
fn a_shortage_of_power_is_paid_for_at_once_out_of_the_reserve() {
    for (domes, credits, orders) in [
        (1, RESERVE, vec![]),
        (2, RESERVE, vec![PLANT]),
        (2, 800, vec![PLANT]),
        // It would take the income of the army.
        (2, 799, vec![]),
    ] {
        let mut s = based(LIST, &BASE);
        let more: Vec<_> = (0..domes).map(|i| place(5, 40, 26 + 4 * i, E)).collect();
        s.step(&more);
        s.set_credits_of(E, credits);
        run(&mut s, 31);
        let queued: Vec<_> = s.production_of(E).iter().map(|o| o.kind).collect();
        assert_eq!(queued, orders, "{credits} {:?}", s.power_of(E));
    }
}

#[test]
fn a_poor_computer_leaves_its_last_credits_to_the_army() {
    for (credits, orders) in [(0, 0), (RESERVE, 0), (RESERVE + 499, 0), (RESERVE + 500, 1)] {
        let mut s = based(LIST, &BASE);
        s.set_credits_of(E, credits);
        run(&mut s, 31);
        assert_eq!(s.production_of(E).len(), orders, "{credits}");
    }
}

#[test]
fn an_order_already_queued_is_paid_for_out_of_the_same_credits() {
    // Both would fit in the credits on their own.
    for (credits, orders) in [(RESERVE + 1299, 1), (RESERVE + 1300, 2)] {
        let mut s = based(LIST, &BASE);
        let plant = build(PLANT);
        order(&mut s, E, &plant);
        s.set_credits_of(E, credits);
        run(&mut s, 31);
        let owed: i64 = s.production_of(E).iter().map(|o| o.cost - o.paid).sum();
        assert_eq!(s.production_of(E).len(), orders, "{credits}");
        assert!(s.credits_of(E) - owed >= RESERVE - 1);
    }
}

/// Have the computer train these units and keep them at home. Each gives a
/// kind, its factory, the building that is and its cost.
fn train(s: &mut Sim, units: &[(u16, Factory, u16, i64)]) {
    let mut ai = s.ai().unwrap().clone();
    let trained = units.iter().map(|&(kind, factory, needs, cost)| AiBuild {
        factory,
        kind,
        product: Product::Unit(crate::UnitSpec {
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 50,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        }),
        cost,
        ticks: 60,
        prerequisites: vec![vec![needs]],
        unit_prerequisites: BTreeMap::new(),
    });
    ai.builds.extend(trained);
    ai.next_attack = u64::MAX / 2;
    s.set_ai(Some(ai));
}

/// A base short of power that trains tanks and soldiers.
fn short_of_power() -> Sim {
    let mut s = based(LIST, &BASE);
    s.step(&[place(5, 40, 26, E), place(5, 40, 30, E)]);
    train(
        &mut s,
        &[
            (TANK, Factory::Vehicle, 3, 700),
            (MAN, Factory::Infantry, 4, 100),
        ],
    );
    s.set_credits_of(E, 0);
    assert_eq!(s.power_of(E), (200, 235));
    s
}

/// One decision or more, in which it loses a unit every 300 ticks.
fn fight(s: &mut Sim, ticks: u64) {
    for _ in 0..ticks {
        let fights = |u: &&crate::Unit| u.owner == E && u.role == Role::Combat;
        let lost = (s.units.iter().find(fights)).filter(|_| s.tick().is_multiple_of(300));
        let lost: Vec<_> = lost
            .map(|u| Command::Destroy { id: u.id })
            .into_iter()
            .collect();
        s.step(&lost);
    }
}

#[test]
fn a_poor_base_that_keeps_losing_units_still_gets_its_plant() {
    let mut s = short_of_power();
    let mut trained = 0;
    while s.power_of(E).0 < s.power_of(E).1 {
        s.set_credits_of(E, s.credits_of(E) + 500);
        let before = s.next_id;
        fight(&mut s, 450);
        trained += s.next_id - before;
        // The units come first for a while.
        assert!(s.tick() < SHORT + 2700, "{:?}", s.production_of(E));
    }
    assert!(s.tick() > SHORT && trained > 4, "{} {trained}", s.tick());
    assert_eq!(plan(&s).short, None);
}

#[test]
fn a_base_with_no_income_does_not_save_for_a_plant_for_good() {
    let mut s = short_of_power();
    s.set_credits_of(E, 700);
    run(&mut s, 31);
    let end = plan(&s).short.unwrap() + SHORT;
    // Nothing left to train with, then not enough for a plant.
    let army = |s: &Sim| {
        let fights = |u: &&crate::Unit| u.owner == E && u.role == Role::Combat;
        s.units.iter().filter(fights).count() + s.production_of(E).len()
    };
    while s.tick() < end {
        s.step(&[]);
    }
    assert!(s.production_of(E).iter().all(|o| o.paid < o.cost));
    s.economies.get_mut(&E).unwrap().production.clear();
    let before = army(&s);
    s.set_credits_of(E, 700);
    run(&mut s, PATIENCE - 60);
    assert_eq!((army(&s), s.credits_of(E)), (before, 700), "saving");
    run(&mut s, 120);
    assert!(army(&s) > before, "given up");
}

#[test]
fn the_army_is_filled_before_a_defence_is_ordered() {
    let mut s = based(LIST, &BASE);
    train(&mut s, &[(MAN, Factory::Infantry, 4, 100)]);
    let army = |s: &Sim| {
        s.units
            .iter()
            .filter(|u| u.owner == E && u.kind == MAN)
            .count()
    };
    while s
        .production_of(E)
        .iter()
        .all(|o| o.factory != Factory::Defence)
    {
        s.step(&[]);
        assert!(s.tick() < 3000);
    }
    assert!(army(&s) + 1 >= MOST_ARMY, "{}", army(&s));
    run(&mut s, 3000);
    let standing = posts(&s, E).len();
    assert!(standing > 0);
    // Losing it puts the next defence off again.
    let lost: Vec<_> = (s.units.iter())
        .filter(|u| u.owner == E && u.kind == MAN)
        .map(|u| Command::Destroy { id: u.id })
        .collect();
    s.step(&lost);
    while army(&s) + 2 < MOST_ARMY {
        s.step(&[]);
        assert!(posts(&s, E).len() <= standing + 1);
    }
}

#[test]
fn a_dear_choice_is_saved_for_and_weighed_again_in_time() {
    // The cheap one is worth next to nothing against armour here.
    let extra = LIST.to_owned() + "[Pill]\nAntiArmorValue=1\n[Coil]\nAntiArmorValue=100000\n";
    let mut s = based(&extra, &BASE);
    s.step(&[place(PLANT, 40, 30, E)]);
    army(&mut s, TANK, 4);
    s.set_credits_of(E, RESERVE + 600);
    run(&mut s, 900);
    assert!(s.production_of(E).is_empty());
    let first = plan(&s).wanted.unwrap();
    assert_eq!(first.kind, COIL);
    run(&mut s, 600);
    assert_eq!(plan(&s).wanted, Some(first), "one weighing for each choice");
    // It does not wait for ever on the same estimate.
    run(&mut s, PATIENCE);
    let second = plan(&s).wanted.unwrap();
    assert!(second.until > first.until + 1);
    s.set_credits_of(E, RESERVE + 1500);
    run(&mut s, 31);
    let queued: Vec<_> = s.production_of(E).iter().map(|o| o.kind).collect();
    assert_eq!(queued, [COIL]);
    assert_eq!(plan(&s).wanted, None);
}

#[test]
fn saving_for_a_radar_slows_the_defences_but_does_not_stop_them() {
    let few: Vec<_> = BASE.iter().copied().filter(|b| b.0 != 5).collect();
    let mut s = based(LIST, &few);
    let mut ai = s.ai().unwrap().clone();
    let plan = *ai.base_plan.take().unwrap();
    ai.set_base_plan(Some(plan.unlock_with([5])));
    s.set_ai(Some(ai));
    s.step(&[place(PLANT, 40, 30, E)]);
    army(&mut s, TANK, 1);
    // Enough for one more gun at a time and never for the radar.
    let mut third = None;
    while posts(&s, E).len() <= FIRST {
        s.set_credits_of(E, RESERVE + 999);
        s.step(&[]);
        if posts(&s, E).len() == FIRST {
            third.get_or_insert(s.tick());
        }
        assert!(s.tick() < 12_000, "{:?}", posts(&s, E));
    }
    assert!(s.tick() - third.unwrap() >= PATIENCE);
}

#[test]
fn the_first_plant_goes_where_it_always_did() {
    let few: Vec<_> = BASE.iter().copied().filter(|b| b.0 == 0).collect();
    let first = |plans: bool| {
        let mut s = based(LIST, &few);
        if !plans {
            let mut ai = s.ai().unwrap().clone();
            ai.set_base_plan(None);
            s.set_ai(Some(ai));
        }
        while !s.buildings.iter().any(|b| b.owner == E && b.kind == PLANT) {
            s.step(&[]);
            assert!(s.tick() < 600);
        }
        s.buildings.iter().find(|b| b.kind == PLANT).unwrap().cell
    };
    assert_eq!(first(true), first(false));
}

#[test]
fn an_extra_plant_finished_with_a_defence_still_keeps_the_lanes_clear() {
    // The refinery stands where the ordinary search looks first.
    let base = [
        (0, 30, 30),
        (1, 34, 30),
        (2, 24, 27),
        (3, 30, 36),
        (4, 36, 34),
    ];
    let mut s = based(LIST, &base);
    s.set_credits_of(E, 0);
    let plants = |s: &Sim| -> Vec<_> {
        (s.buildings
            .iter()
            .filter(|b| b.owner == E && b.kind == PLANT))
        .map(|b| b.cell)
        .collect()
    };
    let old = plants(&s);
    finished(&mut s, PLANT);
    let mut usual = s.clone();
    let mut ai = usual.ai().unwrap().clone();
    ai.set_base_plan(None);
    usual.set_ai(Some(ai));
    finished(&mut s, PILL);
    let added = |s: &mut Sim, ticks| {
        run(s, ticks);
        let new = plants(s).into_iter().find(|p| !old.contains(p));
        new.expect("a second plant")
    };
    // Four cells wide and three high, with two kept clear all round.
    let beside = |(x, y)| x + 2 > 22 && x < 30 && y + 2 > 25 && y < 32;
    assert!(beside(added(&mut usual, 60)));
    let at = added(&mut s, 90);
    assert!(!beside(at), "{at:?}");
    assert_eq!(posts(&s, E).len(), 1, "the defence follows");
}

#[test]
fn one_decision_looks_for_one_place_at_most() {
    let mut s = based(LIST, &BASE);
    army(&mut s, TANK, 4);
    // Money for a gun on the decision that also places a plant.
    finished(&mut s, PLANT);
    let mut most = 0;
    for _ in 0..12_000 {
        sites::SEARCHES.set(0);
        s.step(&[]);
        most = most.max(sites::SEARCHES.get());
    }
    assert_eq!(most, 1);
}

#[test]
fn weighing_the_enemy_draws_three_numbers_and_a_choice_one_more() {
    let draws = |fudge: &str, list: &str| {
        let extra = (LIST.replace("Pill,Coil,Sam", list))
            .replace("Fudge=0,0,0", &format!("Fudge=0,{fudge},0"));
        let mut s = based(&extra, &BASE);
        s.step(&[place(PLANT, 40, 30, E)]);
        army(&mut s, TANK, 4);
        let mut ai = s.ai().unwrap().clone();
        let plan = ai.base_plan.take().unwrap();
        let mut after = s.clone();
        let picked = plan.pick(&mut after, &ai, &|o| o == P);
        let next = after.next_random();
        let mut n = 0;
        while s.next_random() != next {
            n += 1;
            assert!(n < 9);
        }
        (picked, n)
    };
    assert_eq!(draws("25", "Pill"), (Some(PILL), 4));
    assert_eq!(draws("0", "Pill"), (Some(PILL), 1));
    // Nothing on the list does anything to a tank.
    assert_eq!(draws("25", "Sam"), (None, 3));
    assert_eq!(draws("0", "Sam"), (None, 0));
}

#[test]
fn a_radar_bought_for_a_defence_waits_for_spare_money_and_power() {
    let few: Vec<_> = BASE.iter().copied().filter(|b| b.0 != 5).collect();
    let with_dome = |credits| {
        let mut s = based(LIST, &few);
        let mut ai = s.ai().unwrap().clone();
        let plan = *ai.base_plan.take().unwrap();
        ai.set_base_plan(Some(plan.unlock_with([5])));
        s.set_ai(Some(ai));
        s.set_credits_of(E, credits);
        for _ in 0..3000 {
            s.step(&[]);
            let dome = |k: u16| k == 5;
            if s.buildings.iter().any(|b| b.owner == E && dome(b.kind)) {
                return true;
            }
        }
        false
    };
    assert!(with_dome(50_000));
    assert!(!with_dome(RESERVE + 999));
}

#[test]
fn defences_are_spread_out_and_leave_room_to_drive_round_them() {
    let extra = LIST.replace("12,6,2", "9,9,9");
    let mut s = based(&extra, &BASE);
    let ore = [(40, 20), (41, 20), (40, 21)];
    let mut g = s.terrain().unwrap().clone();
    for (x, y) in ore {
        g.set_resource(x, y, Overlay::Ore, 9);
    }
    s.set_terrain(g);
    run(&mut s, 15_000);
    let guns = posts(&s, E);
    assert_eq!(guns.len(), 9);
    let grid = s.terrain().unwrap();
    for (i, &(kind, at)) in guns.iter().enumerate() {
        for dy in -1..=1i32 {
            for dx in -1..=1i32 {
                let cell = ((i32::from(at.0) + dx) as u16, (i32::from(at.1) + dy) as u16);
                assert!(cell == at || grid.passable(Loco::Track, cell.0, cell.1));
                assert!(!ore.contains(&cell));
            }
        }
        for &(_, other) in &guns[i + 1..] {
            assert!(gap(at, other) >= 3, "{kind} at {at:?} beside {other:?}");
        }
        // The lanes from the works and the hut.
        assert!(
            !((29..32).contains(&at.0) && (33..38).contains(&at.1)),
            "{at:?}"
        );
        assert!(
            !((35..40).contains(&at.0) && (36..39).contains(&at.1)),
            "{at:?}"
        );
    }
    // The enemy is to the east.
    assert!(guns[0].1 .0 > 36, "{guns:?}");
    assert!(guns.iter().any(|g| g.1 .0 < 30), "{guns:?}");
}

#[test]
fn defences_stay_off_the_way_to_the_ore_a_miner_is_working() {
    let extra = LIST.replace("12,6,2", "12,12,12");
    let mut s = based(&extra, &BASE);
    // One patch is nearer the refinery and the other nearer the miner.
    let mut g = s.terrain().unwrap().clone();
    for (x, y) in [(45, 27), (10, 20)] {
        g.set_resource(x, y, Overlay::Ore, 9);
    }
    s.set_terrain(g);
    let miner = |u: &crate::Unit| u.role == Role::Harvester;
    let i = s.units.iter().position(miner).unwrap();
    s.units[i].harvest = crate::Harvest::ToOre(10, 20);
    run(&mut s, 20_000);
    assert_eq!(s.units[i].harvest, crate::Harvest::ToOre(10, 20));
    let guns = posts(&s, E);
    assert_eq!(guns.len(), 12);
    for to in [(45, 27), (10, 20)] {
        for at in sites::line((31, 26), to) {
            for &(_, gun) in &guns {
                assert!(gap(at, gun) > 1, "{gun:?} beside {at:?}");
            }
        }
    }
}

#[test]
fn a_miner_far_off_the_map_does_not_stretch_the_search() {
    let mut s = based(LIST, &BASE);
    let miner = |u: &crate::Unit| u.role == Role::Harvester;
    let i = s.units.iter().position(miner).unwrap();
    let lanes = |s: &Sim| {
        let mut n = 0;
        sites::kept_clear(s, s.terrain().unwrap(), E, |_| n += 1);
        n
    };
    let before = lanes(&s);
    s.units[i].cargo = 100;
    for harvest in [
        crate::Harvest::ToRefinery(1, 1),
        crate::Harvest::ToOre(u16::MAX, 9),
    ] {
        s.units[i].harvest = harvest;
        s.units[i].x = Fix::from_int(65_000);
        assert_eq!(lanes(&s), before);
    }
}

#[test]
fn a_defence_never_closes_the_gap_between_two_buildings() {
    // The hut and another stand one cell apart, with more room everywhere else.
    let mut s = based(LIST, &BASE);
    s.step(&[place(4, 40, 34, E)]);
    let grid = s.terrain().unwrap();
    let free = |x| grid.cell(x, 34).is_some_and(|c| !c.building);
    assert!(!free(38) && free(39) && !free(40));
    let plan = plan(&s);
    let spec = structure_spec(PILL);
    assert!(s.can_place(E, &spec, 39, 34), "the rules allow it");
    let sites: Vec<_> = (plan.candidates(&s, E, &spec).into_iter())
        .filter(|&at| sites::open_all_round(grid, at, (1, 1)))
        .collect();
    assert!(!sites.is_empty());
    for (x, y) in sites {
        for (dx, dy) in [(0, 0), (0, 2), (1, 1), (2, 0), (2, 2)] {
            assert!(!grid.cell(x + dx - 1, y + dy - 1).unwrap().building);
        }
    }
}

#[test]
fn nothing_is_ordered_when_no_site_is_free() {
    let mut s = based(LIST, &BASE);
    // One open cell at a time, so nothing can be driven round.
    let mut g = s.terrain().unwrap().clone();
    for y in (0..64).step_by(2) {
        for x in 0..120 {
            if !g.cell(x, y).unwrap().building {
                g.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    s.set_terrain(g);
    run(&mut s, 2000);
    assert!(s.production_of(E).is_empty());
    assert_eq!(s.credits_of(E), 50_000);
}

#[test]
fn a_lost_defence_is_built_again_somewhere_else_first() {
    let extra = LIST.replace("12,6,2", "3,3,3");
    let mut s = based(&extra, &BASE);
    run(&mut s, 5000);
    let before = posts(&s, E);
    assert_eq!(before.len(), 3);
    let lost = before[0].1;
    let id = s.buildings.iter().find(|b| b.cell == lost).unwrap().id;
    s.step(&[Command::Destroy { id }]);
    let since = s.tick();
    run(&mut s, 1500);
    let after = posts(&s, E);
    assert_eq!(after.len(), 3);
    let new = after.iter().find(|p| !before.contains(p)).unwrap().1;
    assert!(gap(new, lost) > sites::DEAD, "{new:?} beside {lost:?}");
    // The spot is only out of use for a while.
    assert_eq!(plan(&s).losses.len(), 1);
    assert!(plan(&s).losses[0].until <= since + AVOID + 30);
    run(&mut s, AVOID);
    assert!(plan(&s).losses.is_empty());
}

#[test]
fn many_losses_do_not_pile_up() {
    let mut s = based(LIST, &BASE);
    let mut ai = s.ai().unwrap().clone();
    s.set_ai(None);
    let mut plan = ai.base_plan.take().unwrap();
    for n in 0..60 {
        plan.posts.insert(9000 + n, post((n as u16, 7)));
    }
    plan.observe(&s, E);
    assert_eq!(plan.losses.len(), MOST_LOSSES);
    assert_eq!(plan.losses.last().unwrap().cell, (59, 7));
    assert!(plan.posts.is_empty());
}

#[test]
fn a_computer_without_a_yard_plans_nothing() {
    let mut s = based(LIST, &BASE);
    run(&mut s, 31);
    assert!(!s.production_of(E).is_empty());
    let id = s.buildings.iter().find(|b| b.kind == 0).unwrap().id;
    s.step(&[Command::Destroy { id }]);
    let queue = s.production_of(E).to_vec();
    run(&mut s, 3000);
    assert_eq!(s.production_of(E), queue);
    assert!(posts(&s, E).is_empty());
}

#[test]
fn a_bunker_waits_for_soldiers_before_the_next_one() {
    let extra = LIST.replace("Pill,Coil,Sam", "Bunker");
    let mut s = based(&extra, &BASE);
    army(&mut s, MAN, 2);
    assert_eq!(s.defence_needs_crew(BUNKER), Some(true));
    run(&mut s, 3000);
    assert_eq!(posts(&s, E).len(), 1);
    let (_, (x, y)) = posts(&s, E)[0];
    for dx in 0..2 {
        let id = s.next_id_peek();
        s.step(&[
            Command::Spawn {
                kind: MAN,
                x: Fix::from_int(i32::from(x + dx)) + Fix::from_raw(128),
                y: Fix::from_int(i32::from(y) + 3) + Fix::from_raw(128),
                loco: Loco::Foot,
                speed: Fix::from_raw(32),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner: E },
        ]);
    }
    let bunker = s
        .buildings
        .iter()
        .find(|b| b.kind == BUNKER)
        .unwrap()
        .clone();
    let host = bunker.id;
    for i in 0..s.units.len() {
        if s.units[i].owner == E && s.units[i].kind == MAN {
            let path = s.entry_path(&s.units[i], &bunker).unwrap();
            s.start_entry(i, host, path);
        }
    }
    run(&mut s, 1500);
    assert_eq!(s.occupants(host).len(), 2);
    assert_eq!(posts(&s, E).len(), 2);
}

#[test]
fn two_computers_plan_their_own_bases() {
    const X: u8 = 3;
    let rules = rules(LIST);
    let mut s = configured(&rules, 120);
    let mut start: Vec<_> = BASE.iter().map(|&(k, x, y)| place(k, x, y, E)).collect();
    start.extend(BASE.iter().map(|&(k, x, y)| place(k, x + 40, y, X)));
    start.push(place(0, 110, 5, P));
    s.step(&start);
    for owner in [E, X] {
        s.set_credits_of(owner, 50_000);
    }
    s.set_free_for_all_ai([controller(&s, &rules, X), controller(&s, &rules, E)])
        .unwrap();
    let mut twin = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    for _ in 0..12_000 {
        s.step(&[]);
        twin.step(&[]);
    }
    assert_eq!(s.state_hash(), twin.state_hash());
    assert_eq!((posts(&s, E).len(), posts(&s, X).len()), (6, 6));
    let near = |x: u16| move |p: &(u16, (u16, u16))| p.1 .0.abs_diff(x) < 25;
    assert!(posts(&s, E).iter().all(near(32)) && posts(&s, X).iter().all(near(72)));
}

#[test]
fn a_plan_carries_on_from_a_save_and_changes_the_hash() {
    let mut s = based(&LIST.replace("Fudge=0,0,0", "Fudge=0,25,0"), &BASE);
    army(&mut s, TANK, 3);
    for ticks in [40, 700, 2500] {
        run(&mut s, ticks);
        let saved = s.save_bytes().unwrap();
        let mut back = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(back.save_bytes().unwrap(), saved);
        assert_eq!(back.state_hash(), s.state_hash());
        assert!(back.plans_base_defences());
        run(&mut back, 900);
        run(&mut s, 900);
        assert_eq!(back.save_bytes().unwrap(), s.save_bytes().unwrap());
    }
    let ai = s.ai().unwrap().clone();
    let hash = s.state_hash();
    let changes: [fn(&mut BasePlan); 18] = [
        |p| p.short = Some(1),
        |p| p.plant = None,
        |p| p.unlocks.push(5),
        |p| {
            p.wanted = Some(Wanted {
                kind: PILL,
                until: 9_000,
            })
        },
        |p| p.choices[0].values[0] += 1,
        |p| p.choices[0].crewed = true,
        |p| p.count += 1,
        |p| p.fudge += 1,
        |p| p.surplus += 1,
        |p| p.worth.get_mut(&TANK).unwrap().cost += 1,
        |p| p.posts.values_mut().next().unwrap().cell = (1, 1),
        |p| p.posts.values_mut().next().unwrap().crew += 1,
        |p| p.posts.values_mut().next().unwrap().since += 1,
        |p| p.guns.next += 1,
        |p| p.guns.stuck = Some(1),
        |p| p.guns.given_up += 1,
        |p| p.support.next += 1,
        |p| {
            p.losses.push(Loss {
                cell: (1, 1),
                until: 1,
            })
        },
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut other = ai.clone();
        change(other.base_plan.as_mut().unwrap());
        s.set_ai(Some(other));
        assert_ne!(s.state_hash(), hash, "{i}");
    }
}

#[test]
fn a_hostile_save_is_refused() {
    let mut s = based(LIST, &BASE);
    run(&mut s, 700);
    let ai = s.ai().unwrap().clone();
    // Enough numbers used that only their count can be wrong below.
    s.next_id = 10_000;
    s.save_bytes().unwrap();
    let tick = s.tick();
    type Change = Box<dyn Fn(&mut BasePlan)>;
    let changes: Vec<Change> = vec![
        Box::new(|p| p.choices.clear()),
        Box::new(|p| p.choices = vec![p.choices[0].clone(); 2]),
        Box::new(|p| p.choices[0].kind = 900),
        // The yard builds this one, but not as a defence.
        Box::new(|p| p.choices[0].kind = 5),
        Box::new(|p| p.choices[0].values = [0; 3]),
        Box::new(|p| p.choices[0].values[1] = MOST_VALUE as u32 + 1),
        Box::new(|p| p.count = 0),
        Box::new(|p| p.count = MOST_DEFENCES as u16 + 1),
        Box::new(|p| p.fudge = 101),
        Box::new(|p| p.surplus = -1),
        // Only something the yard builds beside the defences.
        Box::new(|p| p.plant = Some(900)),
        Box::new(|p| p.plant = Some(PILL)),
        Box::new(|p| p.unlocks = vec![900]),
        Box::new(|p| p.unlocks = vec![5, 5]),
        Box::new(|p| p.worth.get_mut(&TANK).unwrap().cost = -1),
        Box::new(|p| {
            let w = p.worth[&TANK];
            p.worth = (0..=MOST_WORTHS as u16).map(|kind| (kind, w)).collect();
        }),
        // One tick longer than the plan ever sets.
        Box::new(move |p| p.guns.next = tick + REST * u64::from(MOST_RESTS) + 1),
        Box::new(move |p| p.support.next = tick + REST * u64::from(MOST_RESTS) + 1),
        Box::new(|p| p.guns.next = u64::MAX),
        Box::new(move |p| p.guns.stuck = Some(tick + 1)),
        Box::new(|p| p.support.given_up = MOST_RESTS + 1),
        Box::new(move |p| p.short = Some(tick + 1)),
        Box::new(|p| {
            p.wanted = Some(Wanted {
                kind: TANK,
                until: 1,
            })
        }),
        Box::new(move |p| {
            let until = tick + PATIENCE + 1;
            p.wanted = Some(Wanted { kind: PILL, until });
        }),
        Box::new(|p| {
            p.posts = (0..=MOST_POSTS as u32)
                .map(|id| (id, post((1, 1))))
                .collect()
        }),
        Box::new(|p| p.posts = BTreeMap::from([(1, post((60_000, 60_000)))])),
        Box::new(|p| p.posts = BTreeMap::from([(u32::MAX, post((1, 1)))])),
        Box::new(|p| p.posts = BTreeMap::from([(0, post((1, 1)))])),
        Box::new(move |p| {
            let since = tick + 1;
            p.posts = BTreeMap::from([(
                1,
                Post {
                    since,
                    ..post((1, 1))
                },
            )]);
        }),
        Box::new(|p| p.losses = vec![loss((1, 1), 1); MOST_LOSSES + 1]),
        Box::new(|p| p.losses = vec![loss((u16::MAX, u16::MAX), 1)]),
        Box::new(move |p| p.losses = vec![loss((1, 1), tick + AVOID + 1)]),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut other = ai.clone();
        change(other.base_plan.as_mut().unwrap());
        s.set_ai(Some(other));
        assert!(s.save_bytes().is_err(), "{i}");
    }
    let mut plan = *ai.base_plan.clone().unwrap();
    plan.guns.next = tick + REST * u64::from(MOST_RESTS);
    plan.losses = vec![loss((1, 1), tick + AVOID); MOST_LOSSES];
    plan.posts = (1..=MOST_POSTS as u32)
        .map(|id| (id, post((1, 1))))
        .collect();
    let mut most = ai.clone();
    most.set_base_plan(Some(plan));
    s.set_ai(Some(most));
    s.save_bytes().unwrap();
}

#[test]
fn hostile_rules_leave_a_bounded_plan_or_none() {
    let load = |extra: &str| {
        let rules = rules(extra);
        let s = configured(&rules, 64);
        controller(&s, &rules, E).base_plan.map(|p| *p)
    };
    let kinds = |p: &BasePlan| p.kinds().collect::<Vec<_>>();
    let usual = load(LIST).unwrap();
    assert_eq!(kinds(&usual), [PILL, COIL, SAM]);
    // Unknown, repeated and unarmed names, and one the yard cannot make.
    let mixed = LIST.replace("Pill,Coil,Sam", "Nope,sam,SAM,Tank,Dud,Yard,Pill,Pill");
    assert_eq!(kinds(&load(&mixed).unwrap()), [SAM, PILL]);
    // One that could fire, but that the yard does not build as a defence.
    let dome = LIST.replace("Pill,Coil,Sam", "Dome,Pill");
    let dome = load(&(dome + "[Dome]\nPrimary=Round\nAntiArmorValue=9\n"));
    assert_eq!(kinds(&dome.unwrap()), [PILL]);
    let many = format!("{}Pill", "Nope,Pill,".repeat(700));
    assert_eq!(
        kinds(&load(&LIST.replace("Pill,Coil,Sam", &many)).unwrap()),
        [PILL]
    );
    for none in [
        String::new(),
        LIST.replace("Pill,Coil,Sam", "Dud"),
        LIST.replace("12,6,2", "12,-6,2"),
        LIST.replace("12,6,2", "12,0,2"),
        LIST.replace("12,6,2", "12"),
        format!("{LIST}[Pill]\nAntiInfantryValue=-5\nAntiArmorValue=0\n")
            .replace("Pill,Coil,Sam", "Pill"),
    ] {
        assert_eq!(load(&none), None, "{none}");
    }
    let huge = LIST
        .replace("12,6,2", "1,9223372036854775807,1")
        .replace("Fudge=0,0,0", "Fudge=0,9223372036854775807,0")
        .replace("PowerSurplus=50", "PowerSurplus=9223372036854775807");
    let huge = load(&format!(
        "{huge}[Coil]\nAntiArmorValue=9223372036854775807\n"
    ))
    .unwrap();
    assert_eq!(i64::from(huge.count), MOST_DEFENCES);
    assert_eq!((huge.fudge, huge.surplus), (100, MOST_SURPLUS));
    assert_eq!(i64::from(huge.choices[1].values[0]), MOST_VALUE);
    let low = LIST
        .replace("Fudge=0,0,0", "Fudge=0,-9,0")
        .replace("PowerSurplus=50", "PowerSurplus=-50");
    let low = load(&low).unwrap();
    assert_eq!((low.fudge, low.surplus), (0, 0));
}

#[test]
fn an_enormous_reach_does_not_widen_the_search() {
    let mut s = based(LIST, &BASE);
    let mut spec = structure_spec(PILL);
    spec.adjacent = u8::MAX;
    let mut more = Vec::new();
    for i in 0..60u16 {
        more.push(place(PLANT, 2 + (i % 20) * 3, 45 + (i / 20) * 4, E));
    }
    s.step(&more);
    let plan = plan(&s).clone();
    let searched = plan.candidates(&s, E, &spec);
    assert!(searched.len() <= sites::MOST_SITES, "{}", searched.len());
    assert!(!searched.is_empty());
}

fn structure_spec(kind: u16) -> BuildingSpec {
    match build(kind).product {
        Product::Building(spec) => spec,
        Product::Unit(_) => unreachable!(),
    }
}

#[test]
fn a_missile_launcher_counts_as_an_aircraft() {
    // The comment beside the installed fudge names the V3 with the blimps.
    let extra = format!(
        "{LIST}[Lob]\nSpawner=yes\nWarhead=AP\n[Rocket]\nSpawns=Pod\n[AircraftTypes]\n\
         0=Pod\n[Pod]\nMissileSpawn=yes\nSpeed=17\n[General]\nPodRocketType=Pod\n\
         PodRocketDamage=120\nPodRocketTiltFrames=15\n[CombatDamage]\nPodWarhead=AP\n"
    );
    let table = worths(&names(), &rules(&extra));
    assert_eq!(table[&14].force, Force::Air);
    assert_eq!(table[&TANK].force, Force::Armour);
    assert_eq!(table[&MAN].force, Force::Infantry);
    assert_eq!(table[&JET].force, Force::Air);
    assert_eq!((table[&TANK].cost, table[&JET].cost), (700, 600));
    assert!(!table.contains_key(&PILL));
}
