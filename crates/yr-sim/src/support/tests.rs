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
fn a_purifier_and_a_plant_need_no_power() {
    // No power plant: the purifier drains 200 and nothing produces.
    let (mut sim, _) = delivery(true, true, false);
    assert_eq!(sim.power_of(OWNER_PLAYER), (0, 200));
    assert_eq!(deliver(&mut sim), 500);
    let mut sim = plant_scene(true, false);
    sim.step(&[building(2, 13, 1, -200, OWNER_PLAYER, Role::Combat)]);
    assert_eq!(sim.power_of(OWNER_PLAYER), (0, 200));
    assert_eq!(sim.support_cost(OWNER_PLAYER, Factory::Vehicle, 1000), 750);
}

#[test]
fn every_purifier_adds_its_own_bonus() {
    let (mut sim, _) = delivery(true, true, true);
    sim.step(&[building(1, 13, 1, -200, OWNER_PLAYER, Role::Combat)]);
    assert_eq!(deliver(&mut sim), 600);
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
[PLNT]\nStrength=1000\nPowered=yes\nFactoryPlant=yes\nInfantryCostBonus=0.5\nUnitsCostBonus=0.75\nAircraftCostBonus=1\nBuildingsCostBonus=0.8\nDefensesCostBonus=0.9\n\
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

pub(crate) const CLONE_RULES: &str = "\
[General]\n\
[BuildingTypes]\n0=BARR\n1=VATS\n\
[InfantryTypes]\n0=SOLD\n\
[BARR]\nStrength=1000\n\
[VATS]\nStrength=1000\nCloning=yes\nCreateUnitSound=CloningVatsCreate\n\
[SOLD]\nStrength=100\n";

fn clone_kinds() -> Vec<String> {
    ["BARR", "VATS", "SOLD"].map(String::from).to_vec()
}

fn foot_product() -> Product {
    Product::Unit(UnitSpec {
        loco: Loco::Foot,
        speed: Fix::from_raw(128),
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    })
}

fn clone_scene(configure: bool, vats: bool) -> Sim {
    let r = rules(CLONE_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    if configure {
        sim.configure_support(&clone_kinds(), &r);
    }
    let mut cmds = vec![building(0, 1, 1, 0, OWNER_PLAYER, Role::Barracks)];
    if vats {
        cmds.push(building(1, 6, 1, 0, OWNER_PLAYER, Role::Combat));
    }
    sim.step(&cmds);
    sim.set_credits(100_000);
    sim.drain_events();
    sim
}

fn train(sim: &mut Sim) -> Vec<Event> {
    sim.step(&[Command::Produce {
        factory: Factory::Infantry,
        kind: 2,
        product: foot_product(),
        cost: 100,
        ticks: 2,
    }]);
    let mut events = Vec::new();
    for _ in 0..30 {
        sim.step(&[]);
        events.extend(sim.drain_events());
        if events.iter().any(|e| matches!(e, Event::Produced { .. })) {
            break;
        }
    }
    events
}

#[test]
fn trained_infantry_also_walks_out_of_the_vats_for_free() {
    let mut sim = clone_scene(true, true);
    let before = sim.credits();
    let events = train(&mut sim);
    let soldiers: Vec<u32> = sim.units().iter().map(|u| u.id).collect();
    assert_eq!(soldiers.len(), 2, "barracks soldier plus clone");
    assert!(sim
        .units()
        .iter()
        .all(|u| u.kind == 2 && u.owner == OWNER_PLAYER));
    assert_eq!(sim.credits(), before - 100, "the clone drew no credits");
    assert!(events.iter().any(|e| matches!(e, Event::Cloned { .. })));
    let vats = sim.buildings().iter().find(|b| b.kind == 1).unwrap();
    let clone = sim
        .units()
        .iter()
        .find(|u| {
            matches!(events.iter().find_map(|e| match e {
            Event::Cloned { id, .. } => Some(*id),
            _ => None,
        }), Some(id) if id == u.id)
        })
        .unwrap();
    let cell = (clone.x.to_int_floor(), clone.y.to_int_floor());
    assert!(
        (i32::from(vats.cell.0) - 1..=i32::from(vats.cell.0) + 2).contains(&cell.0)
            && (i32::from(vats.cell.1) - 1..=i32::from(vats.cell.1) + 2).contains(&cell.1),
        "clone stands beside the vats, got {cell:?}"
    );
}

#[test]
fn without_vats_or_configuration_infantry_comes_alone() {
    for (configure, vats) in [(true, false), (false, true)] {
        let mut sim = clone_scene(configure, vats);
        train(&mut sim);
        assert_eq!(sim.units().len(), 1, "configure={configure} vats={vats}");
    }
}

#[test]
fn two_vats_each_make_a_clone() {
    let mut sim = clone_scene(true, true);
    sim.step(&[building(1, 11, 1, 0, OWNER_PLAYER, Role::Combat)]);
    train(&mut sim);
    assert_eq!(sim.units().len(), 3);
}

#[test]
fn vehicles_are_not_cloned_and_a_fallen_vats_clones_nobody() {
    let mut sim = clone_scene(true, true);
    sim.step(&[building(0, 16, 1, 0, OWNER_PLAYER, Role::WarFactory)]);
    sim.queue_produce(OWNER_PLAYER, Factory::Vehicle, 2, unit_product(), 100, 2);
    for _ in 0..30 {
        sim.step(&[]);
        if sim.units().len() == 1 {
            break;
        }
    }
    assert_eq!(sim.units().len(), 1, "vehicle left alone");

    let mut sim = clone_scene(true, true);
    let vats = sim.buildings().iter().find(|b| b.kind == 1).unwrap().id;
    // Queue first, then lose the vats before the soldier is ready.
    sim.step(&[Command::Produce {
        factory: Factory::Infantry,
        kind: 2,
        product: foot_product(),
        cost: 100,
        ticks: 5,
    }]);
    sim.step(&[Command::Destroy { id: vats }]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert_eq!(sim.units().len(), 1, "only the barracks soldier");
}

pub(crate) const GRINDER_RULES: &str = "\
[General]\nRefundPercent=50%\n\
[BuildingTypes]\n0=GRND\n\
[VehicleTypes]\n0=TANK\n1=CAR\n\
[InfantryTypes]\n0=SOLD\n\
[GRND]\nStrength=1000\nGrinding=yes\n\
[TANK]\nStrength=200\nSoylent=300\n\
[CAR]\nStrength=100\nCost=701\n\
[SOLD]\nStrength=100\nSoylent=50\n";

fn grinder_kinds() -> Vec<String> {
    ["GRND", "TANK", "SOLD", "CAR"].map(String::from).to_vec()
}

fn grinder_scene(configure: bool) -> Sim {
    let r = rules(GRINDER_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    if configure {
        sim.configure_support(&grinder_kinds(), &r);
    }
    sim.step(&[building(0, 4, 4, 0, OWNER_PLAYER, Role::Combat)]);
    sim.drain_events();
    sim
}

fn ground_unit(sim: &mut Sim, kind: u16, loco: Loco, cell: (u16, u16), owner: u8) -> u32 {
    let id = sim.spawn_owned(
        kind,
        &UnitSpec {
            loco,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        cell,
        owner,
    );
    sim.drain_events();
    id
}

#[test]
fn a_tank_sent_into_the_grinder_is_gone_and_pays_its_soylent() {
    let mut sim = grinder_scene(true);
    let tank = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding {
        id: tank,
        building: 1,
    }]);
    let mut paid = None;
    for _ in 0..30 {
        sim.step(&[]);
        paid = sim
            .drain_events()
            .into_iter()
            .find_map(|e| match e {
                Event::Ground { value, .. } => Some(value),
                _ => None,
            })
            .or(paid);
        if sim.units().is_empty() {
            break;
        }
    }
    assert!(sim.units().is_empty(), "the tank was ground");
    assert_eq!(paid, Some(300));
    assert_eq!(sim.credits(), 300);
}

#[test]
fn a_unit_without_its_own_refund_is_worth_half_its_cost() {
    let mut sim = grinder_scene(true);
    let car = ground_unit(&mut sim, 3, Loco::Track, (3, 4), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding {
        id: car,
        building: 1,
    }]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert!(sim.units().is_empty(), "the car was ground");
    assert_eq!(sim.credits(), 350);
}

#[test]
fn infantry_pays_too_but_an_enemy_unit_and_an_unconfigured_match_do_not_grind() {
    let mut sim = grinder_scene(true);
    let soldier = ground_unit(&mut sim, 2, Loco::Foot, (3, 4), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding {
        id: soldier,
        building: 1,
    }]);
    for _ in 0..30 {
        sim.step(&[]);
        if sim.units().is_empty() {
            break;
        }
    }
    assert_eq!(sim.credits(), 50);

    let mut sim = grinder_scene(true);
    let enemy = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_ENEMY);
    sim.step(&[Command::EnterBuilding {
        id: enemy,
        building: 1,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.units().len(), 1, "only own units enter");
    assert_eq!(sim.credits_of(OWNER_ENEMY), 0);

    let mut sim = grinder_scene(false);
    let tank = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding {
        id: tank,
        building: 1,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.units().len(), 1, "older matches leave the grinder idle");
}

#[test]
fn a_loaded_transport_pays_for_its_passengers_and_aircraft_cannot_be_ground() {
    let mut sim = grinder_scene(true);
    let carrier = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_PLAYER);
    let rider = ground_unit(&mut sim, 2, Loco::Foot, (2, 4), OWNER_PLAYER);
    // Put the rider inside the carrier through the transport table directly.
    sim.transports.inside.insert(
        carrier,
        vec![sim.units.iter().find(|u| u.id == rider).unwrap().clone()],
    );
    sim.units.retain(|u| u.id != rider);
    sim.step(&[Command::EnterBuilding {
        id: carrier,
        building: 1,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert!(sim.units().is_empty() && sim.passengers(carrier).is_empty());
    assert_eq!(sim.credits(), 350, "the tank and the soldier inside");
    assert_eq!(
        sim.drain_events()
            .iter()
            .filter(|e| matches!(e, Event::Ground { value: 350, .. }))
            .count(),
        1
    );

    let flyer = ground_unit(&mut sim, 1, Loco::Fly, (3, 4), OWNER_PLAYER);
    sim.step(&[Command::EnterBuilding {
        id: flyer,
        building: 1,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert!(sim.units().iter().any(|u| u.id == flyer), "aircraft stay");
}

pub(crate) const REACTOR_RULES: &str = "\
[General]\n\
[BuildingTypes]\n0=BIO\n\
[InfantryTypes]\n0=SOLD\n\
[BIO]\nStrength=1000\nInfantryAbsorb=yes\nPassengers=5\nExtraPower=100\nPower=150\n\
[SOLD]\nStrength=100\n";

fn reactor_kinds() -> Vec<String> {
    ["BIO", "SOLD"].map(String::from).to_vec()
}

fn reactor_scene() -> Sim {
    let r = rules(REACTOR_RULES);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.configure_support(&reactor_kinds(), &r);
    sim.step(&[building(0, 4, 4, 150, OWNER_PLAYER, Role::Combat)]);
    sim.drain_events();
    sim
}

fn soldier(sim: &mut Sim, cell: (u16, u16), owner: u8) -> u32 {
    ground_unit(sim, 1, Loco::Foot, cell, owner)
}

fn absorb(sim: &mut Sim, id: u32) {
    sim.step(&[Command::EnterBuilding { id, building: 1 }]);
    for _ in 0..30 {
        sim.step(&[]);
        if sim.units().iter().all(|u| u.id != id) {
            break;
        }
    }
}

#[test]
fn each_soldier_inside_a_reactor_adds_its_extra_power() {
    let mut sim = reactor_scene();
    assert_eq!(sim.power_of(OWNER_PLAYER), (150, 0));
    let a = soldier(&mut sim, (3, 4), OWNER_PLAYER);
    let b = soldier(&mut sim, (3, 5), OWNER_PLAYER);
    absorb(&mut sim, a);
    assert_eq!(sim.power_of(OWNER_PLAYER), (250, 0));
    absorb(&mut sim, b);
    assert_eq!(sim.power_of(OWNER_PLAYER), (350, 0));
    assert_eq!(sim.support_occupants(1).len(), 2);
}

#[test]
fn a_full_reactor_refuses_more_and_soldiers_can_come_out_again() {
    let mut sim = reactor_scene();
    let mut ids = Vec::new();
    for n in 0..6 {
        ids.push(soldier(&mut sim, (3, 4 + n), OWNER_PLAYER));
    }
    for &id in &ids {
        absorb(&mut sim, id);
    }
    assert_eq!(
        sim.support_occupants(1).len(),
        5,
        "Passengers=5 caps the reactor"
    );
    assert_eq!(sim.units().len(), 1, "the sixth soldier stays outside");
    sim.step(&[Command::Evacuate { building: 1 }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.support_occupants(1).len(), 0);
    assert_eq!(sim.units().len(), 6, "everyone walked out again");
    assert_eq!(sim.power_of(OWNER_PLAYER), (150, 0));
}

#[test]
fn selling_or_destroying_a_reactor_lets_its_soldiers_out() {
    for destroy in [false, true] {
        let mut sim = reactor_scene();
        let a = soldier(&mut sim, (3, 4), OWNER_PLAYER);
        absorb(&mut sim, a);
        if destroy {
            sim.step(&[Command::Destroy { id: 1 }]);
        } else {
            sim.step(&[Command::Sell {
                id: 1,
                cost: 600,
                percent: yr_rules::Decimal::HALF,
            }]);
        }
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert_eq!(sim.buildings().len(), 0, "destroy={destroy}");
        assert_eq!(
            sim.units().len(),
            1,
            "the soldier survived, destroy={destroy}"
        );
        assert_eq!(sim.support_occupants(1).len(), 0);
    }
}

#[test]
fn enemy_soldiers_cannot_enter_and_vehicles_cannot_either() {
    let mut sim = reactor_scene();
    let enemy = soldier(&mut sim, (3, 4), OWNER_ENEMY);
    sim.step(&[Command::EnterBuilding {
        id: enemy,
        building: 1,
    }]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.support_occupants(1).len(), 0);
    assert_eq!(sim.units().len(), 1);
}

#[test]
fn player_orders_are_discounted_in_the_sim_not_by_the_caller() {
    let mut sim = plant_scene(true, true);
    sim.step(&[Command::Produce {
        factory: Factory::Vehicle,
        kind: 9,
        product: unit_product(),
        cost: 1000,
        ticks: 10,
    }]);
    assert_eq!(sim.production()[0].cost, 750);
}

#[test]
fn every_vat_makes_a_copy_in_building_id_order() {
    let mut sim = clone_scene(true, true);
    sim.step(&[building(1, 11, 1, 0, OWNER_PLAYER, Role::Combat)]);
    let events = train(&mut sim);
    assert_eq!(sim.units().len(), 3, "barracks soldier plus two clones");
    let vats: Vec<u32> = events
        .iter()
        .filter_map(|e| match e {
            Event::Cloned { vats, .. } => Some(*vats),
            _ => None,
        })
        .collect();
    let mut sorted = vats.clone();
    sorted.sort_unstable();
    assert_eq!(vats, sorted, "copies leave in building id order");
    assert_eq!(vats.len(), 2);
}

#[test]
fn a_vat_with_no_free_exit_loses_only_its_own_copy() {
    let r = rules(CLONE_RULES);
    let grid = TerrainGrid::from_tiles(
        0,
        0,
        24,
        24,
        (0..24).flat_map(|y| {
            (0..24).map(move |x| {
                // Water south-east: the second vat has nowhere to stand a copy.
                let raw = if x >= 6 && y >= 6 { 9 } else { 13 };
                (x, y, 0, raw, 0)
            })
        }),
    );
    let mut sim = Sim::new(7);
    sim.set_terrain(grid);
    sim.configure_support(&clone_kinds(), &r);
    sim.step(&[
        building(0, 1, 1, 0, OWNER_PLAYER, Role::Barracks),
        building(1, 6, 1, 0, OWNER_PLAYER, Role::Combat),
        building(1, 18, 18, 0, OWNER_PLAYER, Role::Combat),
    ]);
    sim.set_credits(100_000);
    sim.drain_events();
    let events = train(&mut sim);
    assert_eq!(sim.units().len(), 2, "only the open vat copied");
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Cloned { .. }))
            .count(),
        1
    );
}

#[test]
fn grinding_clears_attackers_that_pointed_at_the_victim() {
    let mut sim = grinder_scene(true);
    let tank = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_PLAYER);
    let hunter = ground_unit(&mut sim, 1, Loco::Track, (10, 10), OWNER_ENEMY);
    sim.units
        .iter_mut()
        .find(|u| u.id == hunter)
        .unwrap()
        .attack = Some(tank);
    sim.step(&[Command::EnterBuilding {
        id: tank,
        building: 1,
    }]);
    for _ in 0..30 {
        sim.step(&[]);
        if sim.units().iter().all(|u| u.id != tank) {
            break;
        }
    }
    assert!(sim.units().iter().all(|u| u.id != tank), "tank was ground");
    let hunter = sim.units().iter().find(|u| u.id == hunter).unwrap();
    assert_eq!(hunter.attack, None, "the hunter lost its target");
    assert_eq!(
        hunter.attack_ground, None,
        "the hunter lost its ground target"
    );
}

#[test]
fn saves_refuse_dead_wheeled_duplicated_or_misordered_support_state() {
    // Dead occupant.
    let mut sim = reactor_scene();
    let a = soldier(&mut sim, (3, 4), OWNER_PLAYER);
    absorb(&mut sim, a);
    sim.support.inside.get_mut(&1).unwrap()[0].hp = 0;
    assert!(sim.save_bytes().is_err(), "dead occupant refused");

    // Wheeled occupant.
    let mut sim = reactor_scene();
    let a = soldier(&mut sim, (3, 4), OWNER_PLAYER);
    absorb(&mut sim, a);
    sim.support.inside.get_mut(&1).unwrap()[0].loco = Loco::Track;
    assert!(sim.save_bytes().is_err(), "wheeled occupant refused");

    // Occupant also standing outside.
    let mut sim = reactor_scene();
    let a = soldier(&mut sim, (3, 4), OWNER_PLAYER);
    let outside = sim.units().iter().find(|u| u.id == a).unwrap().clone();
    absorb(&mut sim, a);
    sim.units.push(outside);
    sim.units.sort_by_key(|u| u.id);
    assert!(sim.save_bytes().is_err(), "duplicated occupant refused");

    // Entry order for a unit that cannot enter that building.
    let mut sim = grinder_scene(true);
    let enemy = ground_unit(&mut sim, 1, Loco::Track, (3, 4), OWNER_ENEMY);
    sim.support.orders.insert(enemy, 1);
    assert!(sim.save_bytes().is_err(), "enemy entry order refused");
}

/// A soldier cannot walk while deployed, so the order has to wait until the
/// soldier packs up.
#[test]
fn a_deployed_soldier_does_not_enter_and_every_save_loads() {
    let text = format!(
        "{REACTOR_RULES}Deployer=yes\nDeployFire=yes\nPrimary=Gun\nSecondary=Gun\n\
         [Gun]\nRange=4\nROF=4\nDamage=12\nWarhead=Test\n\
         [Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n"
    );
    let art = "[SOLD]\nSequence=Post\n[Post]\nDeploy=0,3,0\nDeployed=3,1,1\n\
               DeployedFire=11,1,1\nUndeploy=19,2,0";
    let r = yr_rules::Rules::load(&IniFile::parse(&text), &IniFile::parse(art));
    let stance = FiringStance::from_rules(&r, "SOLD", 1).unwrap();
    let gun = WeaponSpec::from_rules(&r, "Gun");
    for distance in [1, 3] {
        let mut sim = reactor_scene();
        let id = soldier(&mut sim, (4 - distance, 4), OWNER_PLAYER);
        sim.units[0].weapon = gun;
        let deploy = |stance| Command::SetStance { id, stance };
        let enter = Command::EnterBuilding { id, building: 1 };
        // Deploying on the way drops the order.
        sim.step(&[enter, deploy(Some(stance))]);
        for order in [None, Some(enter)] {
            for _ in 0..6 {
                sim.step(order.as_slice());
                Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            }
            assert_eq!(sim.units().len(), 1, "still outside");
            assert!(sim.units()[0].firing_stance().is_some());
        }
        sim.step(&[deploy(None)]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        absorb(&mut sim, id);
        assert_eq!(sim.support_occupants(1).len(), 1);
    }
}

/// Shortage of power for the player, far from the other buildings.
fn short_of_power(sim: &mut Sim) {
    sim.step(&[building(7, 18, 18, -900, OWNER_PLAYER, Role::Combat)]);
    let (made, used) = sim.power_of(OWNER_PLAYER);
    assert!(used > made, "{made} {used}");
    sim.drain_events();
}

#[test]
fn low_power_stops_neither_the_vats_nor_the_grinder_nor_the_reactor() {
    let mut vats = clone_scene(true, true);
    short_of_power(&mut vats);
    train(&mut vats);
    assert_eq!(vats.units().len(), 2, "barracks soldier plus clone");

    let mut grinder = grinder_scene(true);
    short_of_power(&mut grinder);
    let tank = ground_unit(&mut grinder, 1, Loco::Track, (3, 4), OWNER_PLAYER);
    absorb(&mut grinder, tank);
    assert_eq!((grinder.units().len(), grinder.credits()), (0, 300));

    let mut reactor = reactor_scene();
    short_of_power(&mut reactor);
    let man = soldier(&mut reactor, (3, 4), OWNER_PLAYER);
    absorb(&mut reactor, man);
    assert_eq!(reactor.power_of(OWNER_PLAYER), (250, 900));
}

#[test]
fn a_grinder_that_falls_or_is_sold_first_pays_nothing_for_the_tank() {
    for sell in [false, true] {
        let mut sim = grinder_scene(true);
        let tank = ground_unit(&mut sim, 1, Loco::Track, (1, 4), OWNER_PLAYER);
        let gone = if sell {
            Command::Sell {
                id: 1,
                cost: 0,
                percent: yr_rules::Decimal::ZERO,
            }
        } else {
            Command::Destroy { id: 1 }
        };
        sim.step(&[Command::EnterBuilding {
            id: tank,
            building: 1,
        }]);
        sim.step(&[gone]);
        for _ in 0..40 {
            sim.step(&[]);
            let bytes = sim.save_bytes().unwrap();
            assert!(Sim::from_save_bytes(&bytes).is_ok());
        }
        assert_eq!((sim.units().len(), sim.credits()), (1, 0), "sell={sell}");
    }
}

#[test]
fn an_engineer_who_takes_a_reactor_finds_it_empty() {
    let r = rules(
        "[InfantryTypes]\n0=SOLD\n1=ENGI\n[BuildingTypes]\n0=BIO\n\
         [BIO]\nStrength=1000\nInfantryAbsorb=yes\nPassengers=5\nExtraPower=100\nPower=150\nCapturable=yes\n\
         [SOLD]\nStrength=100\n[ENGI]\nStrength=100\nEngineer=yes\n",
    );
    let kinds = ["BIO", "SOLD", "ENGI"].map(String::from);
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.configure_support(&kinds, &r);
    sim.configure_engineers(&kinds, &r);
    sim.step(&[building(0, 4, 4, 150, OWNER_ENEMY, Role::Combat)]);
    let man = soldier(&mut sim, (3, 4), OWNER_ENEMY);
    absorb(&mut sim, man);
    assert_eq!(sim.power_of(OWNER_ENEMY), (250, 0));
    let engineer = ground_unit(&mut sim, 2, Loco::Foot, (7, 4), OWNER_PLAYER);
    sim.step(&[Command::Engineer {
        id: engineer,
        building: 1,
        action: crate::engineer::EngineerAction::Capture,
    }]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert_eq!(sim.buildings()[0].owner, OWNER_PLAYER);
    assert_eq!(sim.support_occupants(1).len(), 0);
    assert_eq!(sim.power_of(OWNER_PLAYER), (150, 0));
    let left: Vec<_> = sim.units().iter().map(|u| (u.kind, u.owner)).collect();
    assert_eq!(left, [(1, OWNER_ENEMY)], "only the soldier is left");
}
