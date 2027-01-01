use crate::{terrain::Loco, *};
use yr_formats::IniFile;

pub(crate) fn rules(text: &str) -> yr_rules::Rules {
    let ini = IniFile::parse(text);
    let empty = IniFile::parse("");
    yr_rules::Rules::load(&ini, &empty)
}

pub(crate) const PURIFIER_RULES: &str = "\
[General]\nPurifierBonus=.25\n\
[BuildingTypes]\n0=REFN\n1=PURE\n2=PLANT\n\
[REFN]\nStrength=1000\n\
[PURE]\nStrength=900\nOrePurifier=yes\nPowered=yes\nPower=-200\n\
[PLANT]\nStrength=1000\nPower=1000\n";

pub(crate) fn kinds() -> Vec<String> {
    ["REFN", "PURE", "PLANT"].map(String::from).to_vec()
}

fn building(kind: u16, x: u16, y: u16, power: i64, owner: u8, role: Role) -> Command {
    Command::PlaceBuilding {
        kind,
        x,
        y,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power,
        owner,
        role,
    }
}

/// Refinery at (1,1), optional purifier and plant, and a loaded harvester
/// already unloading at the dock. Returns (sim, harvester id).
fn delivery(configure: bool, purifier: bool, plant: bool) -> (Sim, u32) {
    let r = rules(PURIFIER_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
    if configure {
        sim.configure_support(&kinds(), &r);
    }
    let mut cmds = vec![building(0, 1, 1, 0, OWNER_PLAYER, Role::Refinery)];
    if purifier {
        cmds.push(building(1, 5, 1, -200, OWNER_PLAYER, Role::Combat));
    }
    if plant {
        cmds.push(building(2, 9, 1, 1000, OWNER_PLAYER, Role::Combat));
    }
    sim.step(&cmds);
    let id = sim.spawn_owned(
        0,
        &UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Harvester,
        },
        (1, 3),
        OWNER_PLAYER,
    );
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.cargo = 400;
    u.bails = 16;
    u.harvest = Harvest::Unloading(1);
    sim.drain_events();
    (sim, id)
}

fn deliver(sim: &mut Sim) -> i64 {
    for _ in 0..10 {
        sim.step(&[]);
        if let Some(Event::Unloaded { value, .. }) = sim
            .drain_events()
            .into_iter()
            .find(|e| matches!(e, Event::Unloaded { .. }))
        {
            return value;
        }
    }
    panic!("harvester never unloaded");
}

#[test]
fn purifier_adds_a_quarter_to_every_delivery() {
    let (mut sim, _) = delivery(true, true, true);
    assert_eq!(deliver(&mut sim), 500);
    assert_eq!(sim.credits(), 500);
}

#[test]
fn without_configuration_a_purifier_pays_the_plain_value() {
    let (mut sim, _) = delivery(false, true, true);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn an_unpowered_purifier_adds_nothing() {
    // No plant: the purifier drains 200 and nothing produces.
    let (mut sim, _) = delivery(true, true, false);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn two_purifiers_do_not_stack() {
    let (mut sim, _) = delivery(true, true, true);
    sim.step(&[building(1, 13, 1, -200, OWNER_PLAYER, Role::Combat)]);
    assert_eq!(deliver(&mut sim), 500);
}

#[test]
fn an_enemy_purifier_does_not_help_the_player() {
    let (mut sim, _) = delivery(true, false, true);
    sim.step(&[building(1, 5, 1, -200, OWNER_ENEMY, Role::Combat)]);
    // Give the enemy a grid too, so only ownership can explain the result.
    sim.step(&[building(2, 13, 1, 1000, OWNER_ENEMY, Role::Combat)]);
    assert_eq!(deliver(&mut sim), 400);
}

#[test]
fn purifier_state_survives_a_save_reload() {
    let (sim, _) = delivery(true, true, true);
    let bytes = sim.save_bytes().unwrap();
    let mut copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    assert_eq!(deliver(&mut copy), 500);
}

pub(crate) const PLANT_RULES: &str = "\
[General]\n\
[BuildingTypes]\n0=WARF\n1=BARR\n2=PLNT\n3=YARD\n\
[WARF]\nStrength=1000\n\
[BARR]\nStrength=1000\n\
[PLNT]\nStrength=1000\nFactoryPlant=yes\nInfantryCostBonus=0.5\nUnitsCostBonus=0.75\nAircraftCostBonus=1\nBuildingsCostBonus=0.8\nDefensesCostBonus=0.9\n\
[YARD]\nStrength=1000\n";

fn plant_kinds() -> Vec<String> {
    ["WARF", "BARR", "PLNT", "YARD"].map(String::from).to_vec()
}

fn unit_product() -> Product {
    Product::Unit(UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(128),
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    })
}

fn plant_scene(configure: bool, plant: bool) -> Sim {
    let r = rules(PLANT_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    if configure {
        sim.configure_support(&plant_kinds(), &r);
    }
    let mut cmds = vec![
        building(0, 1, 1, 0, OWNER_PLAYER, Role::WarFactory),
        building(1, 5, 1, 0, OWNER_PLAYER, Role::Barracks),
        building(3, 9, 1, 0, OWNER_PLAYER, Role::ConstructionYard),
    ];
    if plant {
        cmds.push(building(2, 13, 1, 0, OWNER_PLAYER, Role::Combat));
    }
    sim.step(&cmds);
    sim.set_credits(100_000);
    sim.drain_events();
    sim
}

#[test]
fn plant_discounts_each_category_by_its_own_bonus() {
    let sim = plant_scene(true, true);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Vehicle, 1000), 750);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Infantry, 1000), 500);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Building, 1000), 800);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Defence, 1000), 900);
}

#[test]
fn without_a_plant_or_configuration_costs_stay_full() {
    assert_eq!(
        plant_scene(true, false).support_cost(OWNER_PLAYER, Factory::Vehicle, 1000),
        1000
    );
    assert_eq!(
        plant_scene(false, true).support_cost(OWNER_PLAYER, Factory::Vehicle, 1000),
        1000
    );
}

#[test]
fn two_plants_do_not_multiply_the_discount() {
    let mut sim = plant_scene(true, true);
    sim.step(&[building(2, 17, 1, 0, OWNER_PLAYER, Role::Combat)]);
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Vehicle, 1000), 750);
}

#[test]
fn a_queued_order_keeps_its_price_when_the_plant_falls() {
    let mut sim = plant_scene(true, true);
    sim.queue_produce(OWNER_PLAYER, Factory::Vehicle, 9, unit_product(), 1000, 10);
    assert_eq!(sim.production()[0].cost, 750);
    let plant = sim.buildings().iter().find(|b| b.kind == 2).unwrap().id;
    sim.step(&[Command::Destroy { id: plant }]);
    assert_eq!(sim.production()[0].cost, 750);
}

#[test]
fn cancelling_a_discounted_order_never_refunds_more_than_it_drew() {
    let mut sim = plant_scene(true, true);
    sim.set_credits(750);
    sim.queue_produce(OWNER_PLAYER, Factory::Vehicle, 9, unit_product(), 1000, 10);
    for _ in 0..5 {
        sim.step(&[]);
    }
    let paid = sim.production()[0].paid;
    assert!(paid > 0 && paid <= 750);
    let before = sim.credits();
    sim.step(&[Command::CancelProduce {
        factory: Factory::Vehicle,
        kind: 9,
    }]);
    assert_eq!(sim.credits(), before + paid);
    assert!(sim.credits() <= 750);
}
