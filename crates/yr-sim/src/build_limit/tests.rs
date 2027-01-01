use crate::{
    ai::{AiBuild, SkirmishAi},
    terrain::Loco,
    BuildingSpec, Command, EngineerAction, Event, Factory, FiringStance, Fix, GarrisonType,
    Product, Role, Sim, TerrainGrid, UnitSpec, OWNER_ENEMY, OWNER_PLAYER,
};
use std::collections::BTreeMap;
use yr_formats::IniFile;
use yr_rules::{Decimal, Rules};

const YARD: u16 = 0;
const BARRACKS: u16 = 1;
const FACTORY: u16 = 2;
const HERO: u16 = 3;
const SOLDIER: u16 = 4;
const SUPER: u16 = 5;
const PAIR: u16 = 6;
const ONCE_UNIT: u16 = 7;
const TWICE_SITE: u16 = 8;
const ZERO_UNIT: u16 = 9;
const CARRIER: u16 = 10;
const BUNKER: u16 = 11;
const ENGINEER: u16 = 12;
const MCV: u16 = 13;

fn kinds() -> Vec<String> {
    [
        "YARD",
        "BARRACKS",
        "FACTORY",
        "HERO",
        "SOLDIER",
        "SUPER",
        "PAIR",
        "ONCE_UNIT",
        "TWICE_SITE",
        "ZERO_UNIT",
        "CARRIER",
        "BUNKER",
        "ENGINEER",
        "MCV",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn rules() -> Rules {
    Rules::load(
        &IniFile::parse(
            "[BuildingTypes]
0=YARD
1=BARRACKS
2=FACTORY
3=SUPER
4=TWICE_SITE
5=BUNKER
[InfantryTypes]
0=HERO
1=SOLDIER
2=PAIR
3=ONCE_UNIT
4=ZERO_UNIT
5=ENGINEER
[VehicleTypes]
0=CARRIER
1=MCV
[YARD]
Strength=1000
ConstructionYard=yes
BuildLimit=1
UndeploysInto=MCV
[BARRACKS]
Strength=500
Factory=InfantryType
[FACTORY]
Strength=1000
Factory=UnitType
[SUPER]
Strength=800
BuildLimit=1
Capturable=yes
[TWICE_SITE]
Strength=800
BuildLimit=-2
[BUNKER]
Strength=600
CanBeOccupied=yes
MaxNumberOccupants=2
[HERO]
Strength=100
BuildLimit=1
Occupier=yes
Size=1
Deployer=yes
DeployFire=yes
Secondary=HeroGun
[HeroGun]
Damage=25
ROF=20
Range=5
Warhead=HeroWH
[HeroWH]
[SOLDIER]
Strength=100
Occupier=yes
Size=1
[PAIR]
Strength=100
BuildLimit=2
[ONCE_UNIT]
Strength=100
BuildLimit=-1
[ZERO_UNIT]
Strength=100
BuildLimit=0
[ENGINEER]
Strength=100
Engineer=yes
[CARRIER]
Strength=300
Passengers=2
SizeLimit=2
[MCV]
Strength=1000
BuildLimit=1
DeploysInto=YARD
",
        ),
        &IniFile::parse(
            "[HERO]
Sequence=HeroSeq
[HeroSeq]
Deploy=0,2,0
Undeploy=2,2,0
Deployed=4,1,1
DeployedFire=12,1,1
",
        ),
    )
}

fn infantry_spec() -> UnitSpec {
    UnitSpec {
        loco: Loco::Foot,
        speed: Fix::from_raw(64),
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    }
}

fn vehicle_spec() -> UnitSpec {
    UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(64),
        hp: 300,
        armor: 0,
        weapon: None,
        role: Role::Combat,
    }
}

fn building_spec(role: Role) -> BuildingSpec {
    BuildingSpec {
        w: 2,
        h: 2,
        hp: 800,
        armor: 0,
        power: 0,
        role,
        adjacent: 4,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    }
}

fn produce_unit(kind: u16, ticks: u32) -> Command {
    Command::Produce {
        factory: Factory::Infantry,
        kind,
        product: Product::Unit(infantry_spec()),
        cost: 100,
        ticks,
    }
}

fn produce_vehicle(kind: u16, ticks: u32) -> Command {
    Command::Produce {
        factory: Factory::Vehicle,
        kind,
        product: Product::Unit(vehicle_spec()),
        cost: 100,
        ticks,
    }
}

fn produce_building(kind: u16, ticks: u32) -> Command {
    Command::Produce {
        factory: Factory::Building,
        kind,
        product: Product::Building(building_spec(Role::Combat)),
        cost: 100,
        ticks,
    }
}

fn base_sim() -> Sim {
    let mut sim = Sim::new(7);
    sim.set_terrain(TerrainGrid::new(0, 0, 32, 32));
    sim.set_credits(50_000);
    sim.configure_build_limits(&kinds(), &rules());
    sim.step(&[
        Command::PlaceBuilding {
            kind: YARD,
            x: 2,
            y: 2,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 500,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        },
        Command::PlaceBuilding {
            kind: BARRACKS,
            x: 6,
            y: 2,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Barracks,
        },
        Command::PlaceBuilding {
            kind: FACTORY,
            x: 11,
            y: 2,
            w: 5,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::WarFactory,
        },
    ]);
    sim
}

#[test]
fn positive_unit_limit_blocks_queued_building_held_and_standing_then_reopens() {
    let mut sim = base_sim();
    let soldier = produce_unit(SOLDIER, 4);
    let hero = produce_unit(HERO, 4);

    // Queued behind another unit in the same barracks.
    sim.step(&[soldier, hero, hero]);
    assert_eq!(
        sim.production().iter().filter(|o| o.kind == HERO).count(),
        1,
        "second order refused while queued behind another unit"
    );
    assert!(!sim.within_build_limit(OWNER_PLAYER, HERO));
    assert_eq!(
        sim.production_with_pending(&[hero])
            .iter()
            .filter(|o| o.kind == HERO)
            .count(),
        1
    );

    // Cancelling the queued hero opens the limit again in the same tick.
    sim.step(&[
        Command::CancelProduce {
            factory: Factory::Infantry,
            kind: HERO,
        },
        Command::CancelProduce {
            factory: Factory::Infantry,
            kind: SOLDIER,
        },
        hero,
    ]);
    assert_eq!(sim.production().len(), 1);
    assert_eq!(sim.production()[0].kind, HERO);

    // Refused while actively building.
    sim.step(&[hero]);
    assert_eq!(sim.production().len(), 1);

    // Refused while on hold.
    sim.step(&[Command::HoldProduce {
        factory: Factory::Infantry,
        kind: HERO,
        held: true,
    }]);
    assert!(sim.production()[0].held);
    sim.step(&[hero]);
    assert_eq!(sim.production().len(), 1);

    // Resume and finish so the hero stands on the map.
    sim.step(&[Command::HoldProduce {
        factory: Factory::Infantry,
        kind: HERO,
        held: false,
    }]);
    for _ in 0..8 {
        sim.step(&[]);
    }
    let hero_id = sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER && u.kind == HERO)
        .expect("hero spawned")
        .id;
    assert!(sim.production().is_empty());
    assert!(!sim.within_build_limit(OWNER_PLAYER, HERO));

    // Refused while standing.
    sim.step(&[hero]);
    assert!(sim.production().is_empty());

    // Deployed infantry firing stance still counts as the same kind.
    let stance = FiringStance::from_rules(&rules(), "HERO", HERO).unwrap();
    sim.step(&[Command::SetStance {
        id: hero_id,
        stance: Some(stance),
    }]);
    sim.step(&[hero]);
    assert!(sim.production().is_empty());

    // Losing the hero opens the limit again.
    sim.step(&[Command::Destroy { id: hero_id }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, HERO));
    sim.step(&[hero]);
    assert_eq!(sim.production().len(), 1);
}

#[test]
fn positive_structure_limit_blocks_building_held_ready_and_standing_then_reopens_on_cancel_sell_and_loss(
) {
    let mut sim = base_sim();
    let super_cmd = produce_building(SUPER, 3);

    // Two orders in one tick make one.
    sim.step(&[super_cmd, super_cmd]);
    assert_eq!(sim.production().len(), 1);
    assert!(!sim.within_build_limit(OWNER_PLAYER, SUPER));

    // Hold, then cancel opens the limit.
    sim.step(&[Command::HoldProduce {
        factory: Factory::Building,
        kind: SUPER,
        held: true,
    }]);
    sim.step(&[super_cmd]);
    assert_eq!(sim.production().len(), 1);
    sim.step(&[Command::CancelProduce {
        factory: Factory::Building,
        kind: SUPER,
    }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, SUPER));

    // Build to Ready (waiting to be placed).
    sim.step(&[super_cmd]);
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert!(sim.production()[0].done());
    assert!(!sim.within_build_limit(OWNER_PLAYER, SUPER));
    sim.step(&[super_cmd]);
    assert_eq!(sim.production().len(), 1);

    // Place the structure: still blocked while standing.
    sim.step(&[Command::PlaceProduced {
        kind: SUPER,
        x: 2,
        y: 6,
    }]);
    assert!(sim.production().is_empty());
    let first_id = sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.kind == SUPER)
        .expect("placed super structure")
        .id;
    assert!(!sim.within_build_limit(OWNER_PLAYER, SUPER));
    sim.step(&[super_cmd]);
    assert!(sim.production().is_empty());

    // Selling reopens immediately, even in the same tick.
    sim.step(&[
        Command::Sell {
            id: first_id,
            cost: 100,
            percent: Decimal::HALF,
        },
        super_cmd,
    ]);
    assert_eq!(sim.production().len(), 1);

    // Finish, place, then destroy to verify loss reopens.
    for _ in 0..4 {
        sim.step(&[]);
    }
    sim.step(&[Command::PlaceProduced {
        kind: SUPER,
        x: 2,
        y: 6,
    }]);
    let second_id = sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.kind == SUPER)
        .unwrap()
        .id;
    sim.step(&[Command::Destroy { id: second_id }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, SUPER));
    sim.step(&[super_cmd]);
    assert_eq!(sim.production().len(), 1);
}

#[test]
fn contained_in_transport_garrison_and_packing_or_deploying_counts_correctly() {
    let mut sim = base_sim();
    let k = kinds();
    let r = rules();
    sim.configure_transports(&k, &r);
    sim.configure_garrisons(
        k.iter()
            .map(|id| match id.as_str() {
                "HERO" | "SOLDIER" => GarrisonType::Infantry,
                "BUNKER" => GarrisonType::Building(2),
                _ => GarrisonType::Ineligible,
            })
            .collect(),
    );

    // Spawn a hero and a transport beside each other and board the hero.
    let hero_id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: HERO,
            x: Fix::from_int(15),
            y: Fix::from_int(15),
            loco: Loco::Foot,
            speed: Fix::from_raw(64),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: hero_id,
            owner: OWNER_PLAYER,
        },
    ]);
    let carrier_id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: CARRIER,
            x: Fix::from_int(16),
            y: Fix::from_int(15),
            loco: Loco::Track,
            speed: Fix::from_raw(64),
            hp: 300,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: carrier_id,
            owner: OWNER_PLAYER,
        },
    ]);
    sim.step(&[Command::Board {
        id: hero_id,
        carrier: carrier_id,
    }]);
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert_eq!(sim.passengers(carrier_id).len(), 1);
    assert!(sim.units().iter().all(|u| u.id != hero_id));
    assert!(!sim.within_build_limit(OWNER_PLAYER, HERO));
    sim.step(&[produce_unit(HERO, 2)]);
    assert!(sim.production().is_empty());

    // Unload hero, then enter a neutral garrison building.
    sim.step(&[
        Command::Unload { id: carrier_id },
        Command::PlaceBuilding {
            kind: BUNKER,
            x: 18,
            y: 15,
            w: 2,
            h: 2,
            hp: 600,
            armor: 0,
            power: 0,
            owner: crate::OWNER_NEUTRAL,
            role: Role::Combat,
        },
    ]);
    let bunker_id = sim.buildings().last().unwrap().id;
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert!(sim.units().iter().any(|u| u.id == hero_id));
    sim.step(&[Command::EnterBuilding {
        id: hero_id,
        building: bunker_id,
    }]);
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(sim.occupants(bunker_id).len(), 1);
    assert!(sim.units().iter().all(|u| u.id != hero_id));
    assert!(!sim.within_build_limit(OWNER_PLAYER, HERO));
    sim.step(&[produce_unit(HERO, 2)]);
    assert!(sim.production().is_empty());

    // Packing a construction yard keeps counting as YARD until it becomes MCV.
    let yard_id = sim
        .buildings()
        .iter()
        .find(|b| b.kind == YARD && b.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    assert!(!sim.within_build_limit(OWNER_PLAYER, YARD));
    assert!(sim.within_build_limit(OWNER_PLAYER, MCV));
    sim.step(&[Command::Undeploy {
        id: yard_id,
        building_kind: YARD,
        vehicle_kind: MCV,
        vehicle: vehicle_spec(),
        destination: None,
        packing_ticks: 3,
    }]);
    assert!(!sim.within_build_limit(OWNER_PLAYER, YARD));
    assert!(sim.within_build_limit(OWNER_PLAYER, MCV));
    for _ in 0..4 {
        sim.step(&[]);
    }
    // Now it is an MCV (another kind): YARD limit is open, MCV limit is full.
    let mcv_id = sim
        .units()
        .iter()
        .find(|u| u.kind == MCV && u.owner == OWNER_PLAYER)
        .expect("packed into MCV")
        .id;
    assert!(sim.within_build_limit(OWNER_PLAYER, YARD));
    assert!(!sim.within_build_limit(OWNER_PLAYER, MCV));
    sim.step(&[produce_vehicle(MCV, 2)]);
    assert!(sim.production().is_empty());

    // Deploying the MCV back into a YARD reverses the kinds.
    sim.step(&[Command::Deploy {
        id: mcv_id,
        vehicle_kind: MCV,
        building_kind: YARD,
        building: building_spec(Role::ConstructionYard),
    }]);
    assert!(!sim.within_build_limit(OWNER_PLAYER, YARD));
    assert!(sim.within_build_limit(OWNER_PLAYER, MCV));
}

#[test]
fn limit_of_two_negative_limits_and_zero_limit_behave_as_specified() {
    let mut sim = base_sim();

    // Limit of two: can queue two in a row; third is refused.
    let pair = produce_unit(PAIR, 2);
    sim.step(&[pair, pair, pair]);
    assert_eq!(sim.production().len(), 2);
    assert!(!sim.within_build_limit(OWNER_PLAYER, PAIR));
    assert!(!sim.build_limit_hides(OWNER_PLAYER, PAIR));
    for _ in 0..10 {
        sim.step(&[]);
    }
    let pairs: Vec<u32> = sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && u.kind == PAIR)
        .map(|u| u.id)
        .collect();
    assert_eq!(pairs.len(), 2);
    sim.step(&[pair]);
    assert!(sim.production().is_empty());
    sim.step(&[Command::Destroy { id: pairs[0] }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, PAIR));
    sim.step(&[pair, pair]);
    assert_eq!(sim.production().len(), 1);
    sim.step(&[Command::CancelProduce {
        factory: Factory::Infantry,
        kind: PAIR,
    }]);

    // Zero limit: always refused and always hidden.
    assert!(!sim.within_build_limit(OWNER_PLAYER, ZERO_UNIT));
    assert!(sim.build_limit_hides(OWNER_PLAYER, ZERO_UNIT));
    sim.step(&[produce_unit(ZERO_UNIT, 2)]);
    assert!(sim.production().is_empty());

    // Negative limit (-1) on a unit: cancel before completion reopens; once built,
    // dying never reopens and icon disappears.
    let once = produce_unit(ONCE_UNIT, 2);
    assert!(sim.within_build_limit(OWNER_PLAYER, ONCE_UNIT));
    assert!(!sim.build_limit_hides(OWNER_PLAYER, ONCE_UNIT));
    sim.step(&[once, once]);
    assert_eq!(sim.production().len(), 1);
    assert!(!sim.within_build_limit(OWNER_PLAYER, ONCE_UNIT));
    assert!(
        !sim.build_limit_hides(OWNER_PLAYER, ONCE_UNIT),
        "icon stays visible while building so it can be held or cancelled"
    );
    sim.step(&[Command::CancelProduce {
        factory: Factory::Infantry,
        kind: ONCE_UNIT,
    }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, ONCE_UNIT));
    assert!(!sim.build_limit_hides(OWNER_PLAYER, ONCE_UNIT));

    sim.step(&[once]);
    for _ in 0..5 {
        sim.step(&[]);
    }
    let built_id = sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER && u.kind == ONCE_UNIT)
        .expect("negative-limit unit finished")
        .id;
    assert!(!sim.within_build_limit(OWNER_PLAYER, ONCE_UNIT));
    assert!(sim.build_limit_hides(OWNER_PLAYER, ONCE_UNIT));

    // Losing the unit does not reset a negative match limit.
    sim.step(&[Command::Destroy { id: built_id }]);
    assert!(!sim.within_build_limit(OWNER_PLAYER, ONCE_UNIT));
    assert!(sim.build_limit_hides(OWNER_PLAYER, ONCE_UNIT));
    sim.step(&[once]);
    assert!(sim.production().is_empty());

    // Negative limit (-2) on a structure: placing twice hides it permanently,
    // even if both are sold.
    let site = produce_building(TWICE_SITE, 2);
    for (x, y) in [(2, 6), (6, 6)] {
        assert!(sim.within_build_limit(OWNER_PLAYER, TWICE_SITE));
        assert!(!sim.build_limit_hides(OWNER_PLAYER, TWICE_SITE));
        sim.step(&[site]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        assert!(sim.production()[0].done());
        assert!(!sim.build_limit_hides(OWNER_PLAYER, TWICE_SITE));
        sim.step(&[Command::PlaceProduced {
            kind: TWICE_SITE,
            x,
            y,
        }]);
    }
    assert!(!sim.within_build_limit(OWNER_PLAYER, TWICE_SITE));
    assert!(sim.build_limit_hides(OWNER_PLAYER, TWICE_SITE));
    let ids: Vec<u32> = sim
        .buildings()
        .iter()
        .filter(|b| b.kind == TWICE_SITE && b.owner == OWNER_PLAYER)
        .map(|b| b.id)
        .collect();
    assert_eq!(ids.len(), 2);
    for id in ids {
        sim.step(&[Command::Sell {
            id,
            cost: 100,
            percent: Decimal::HALF,
        }]);
    }
    assert!(!sim.within_build_limit(OWNER_PLAYER, TWICE_SITE));
    assert!(sim.build_limit_hides(OWNER_PLAYER, TWICE_SITE));
    sim.step(&[site]);
    assert!(sim.production().is_empty());
}

#[test]
fn computer_players_ignore_every_limit_and_do_not_spend_the_players() {
    let start = |seed: u64, kind: u16, with_limits: bool| {
        let mut sim = Sim::new(seed);
        sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
        sim.set_credits_of(OWNER_ENEMY, 50_000);
        if with_limits {
            sim.configure_build_limits(&kinds(), &rules());
        }
        let site = |kind, x, y, owner, role| Command::PlaceBuilding {
            kind,
            x,
            y,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 500,
            owner,
            role,
        };
        sim.step(&[
            site(YARD, 2, 2, OWNER_PLAYER, Role::ConstructionYard),
            site(BARRACKS, 12, 12, OWNER_ENEMY, Role::Barracks),
        ]);
        // It always takes the first build a factory allows, so give it one.
        let build = AiBuild {
            factory: Factory::Infantry,
            kind,
            product: Product::Unit(infantry_spec()),
            cost: 100,
            ticks: 2,
            prerequisites: Vec::new(),
            unit_prerequisites: Default::default(),
        };
        sim.set_ai(Some(SkirmishAi::new(
            OWNER_ENEMY,
            OWNER_PLAYER,
            vec![build],
        )));
        sim
    };
    // Everything a save holds apart from the limits, so money, orders, random
    // numbers and positions are all compared.
    let state = |sim: &Sim| {
        let bytes = sim.save_bytes().unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        json.as_object_mut().unwrap().remove("build_limits");
        json
    };
    for (seed, kind) in (19..24).flat_map(|s| [HERO, ZERO_UNIT, ONCE_UNIT].map(|k| (s, k))) {
        let at = format!("seed {seed} kind {kind}");
        let [mut without, mut with] = [false, true].map(|limits| start(seed, kind, limits));
        for _ in 0..12 {
            for _ in 0..10 {
                without.step(&[]);
                with.step(&[]);
            }
            assert_eq!(state(&with), state(&without), "{at}");
        }
        let units = with.units().iter();
        let owned = units.filter(|u| u.owner == OWNER_ENEMY && u.kind == kind);
        assert!(owned.count() >= 3, "{at}");
        assert!(with.build_limits.built.is_empty(), "{at}");
        assert_eq!(
            with.within_build_limit(OWNER_PLAYER, kind),
            kind != ZERO_UNIT,
            "{at}"
        );
    }
}

/// Owned counts are cached between ticks, so each case reads them first, as
/// drawing the sidebar does.
#[test]
fn an_order_after_a_change_of_ownership_sees_the_new_count() {
    let stand = |sim: &mut Sim, kind, x, owner| {
        sim.step(&[Command::PlaceBuilding {
            kind,
            x,
            y: 8,
            w: 2,
            h: 2,
            hp: 800,
            armor: 0,
            power: 0,
            owner,
            role: Role::Combat,
        }]);
        sim.buildings().last().unwrap().id
    };
    let sell = |id, cost| Command::Sell {
        id,
        cost,
        percent: Decimal::HALF,
    };
    let order = produce_building(SUPER, 900);
    let mut base = base_sim();
    let mine = stand(&mut base, SUPER, 2, OWNER_PLAYER);
    let theirs = stand(&mut base, SUPER, 8, OWNER_ENEMY);
    let place = Command::PlaceProduced {
        kind: SUPER,
        x: 2,
        y: 12,
    };
    // Capturing can leave two, and then one sale is not enough.
    let mut pair = base.clone();
    let second = stand(&mut pair, SUPER, 14, OWNER_PLAYER);
    let twice = [sell(mine, 100), sell(mine, 100), order];
    let both = [sell(mine, 100), sell(second, 100), order];
    let one = [
        ("at the limit", vec![order], 0),
        ("sold first", vec![sell(mine, 100), order], 1),
        ("sold after", vec![order, sell(mine, 100)], 0),
        (
            "sold twice",
            vec![sell(mine, 100), sell(mine, 100), order],
            1,
        ),
        ("two orders", vec![sell(mine, 100), order, order], 1),
        ("refused sale", vec![sell(mine, -1), order], 0),
        ("someone else's", vec![sell(theirs, 100), order], 0),
        ("no such place", vec![sell(9999, 100), order], 0),
        ("nothing to place", vec![place, order], 0),
        (
            "cancelled and ordered again",
            vec![
                sell(mine, 100),
                order,
                Command::CancelProduce {
                    factory: Factory::Building,
                    kind: SUPER,
                },
                order,
            ],
            1,
        ),
    ];
    let two = [
        ("one of two sold twice", twice.to_vec(), 0),
        ("two of two sold", both.to_vec(), 1),
    ];
    let cases = one.map(|case| (&base, case)).into_iter();
    for (start, (name, commands, queued)) in cases.chain(two.map(|case| (&pair, case))) {
        let mut sim = start.clone();
        assert!(!sim.within_build_limit(OWNER_PLAYER, SUPER), "{name}");
        let preview: Vec<_> = sim.production_with_pending(&commands);
        sim.step(&commands);
        assert_eq!(sim.production().len(), queued, "{name}");
        let kinds = |orders: &[crate::BuildOrder]| -> Vec<_> {
            orders.iter().map(|o| (o.factory, o.kind)).collect()
        };
        assert_eq!(kinds(&preview), kinds(sim.production()), "{name}");
    }

    // Losses, arrivals and changes of owner have no preview, but the
    // simulation must still count them before the order that follows.
    let mut sim = base_sim();
    for kind in [HERO, PAIR] {
        sim.step(&[Command::Spawn {
            kind,
            x: Fix::from_int(20),
            y: Fix::from_int(20),
            loco: Loco::Foot,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
    }
    let id = |kind| sim.units().iter().find(|u| u.kind == kind).unwrap().id;
    let (hero, pair) = (id(HERO), id(PAIR));
    sim.step(&[
        Command::AssignOwner {
            id: hero,
            owner: OWNER_ENEMY,
        },
        Command::AssignOwner {
            id: pair,
            owner: OWNER_PLAYER,
        },
    ]);
    let queued = |commands: &[Command]| {
        let mut sim = sim.clone();
        assert!(sim.within_build_limit(OWNER_PLAYER, HERO));
        sim.step(commands);
        sim.production().len()
    };
    let (hero_order, pair_order) = (produce_unit(HERO, 900), produce_unit(PAIR, 900));
    let take = Command::AssignOwner {
        id: hero,
        owner: OWNER_PLAYER,
    };
    assert_eq!(queued(&[hero_order]), 1);
    assert_eq!(queued(&[take, hero_order]), 0);
    assert_eq!(queued(&[pair_order, pair_order]), 1);
    let lose = Command::Destroy { id: pair };
    assert_eq!(queued(&[lose, pair_order, pair_order]), 2);
    assert_eq!(queued(&[pair_order, lose, pair_order]), 2);
}

#[test]
fn capture_goes_past_the_limit_and_keeps_an_already_queued_order() {
    let mut sim = base_sim();
    sim.configure_engineers(&kinds(), &rules());
    let super_cmd = produce_building(SUPER, 6);

    // Enemy super structure and a nearby player engineer.
    sim.step(&[Command::PlaceBuilding {
        kind: SUPER,
        x: 18,
        y: 10,
        w: 2,
        h: 2,
        hp: 800,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    let enemy_super = sim.buildings().last().unwrap().id;
    let eng_id = sim.next_id_peek();
    sim.step(&[
        Command::Spawn {
            kind: ENGINEER,
            x: Fix::from_int(17),
            y: Fix::from_int(10),
            loco: Loco::Foot,
            speed: Fix::from_raw(64),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: eng_id,
            owner: OWNER_PLAYER,
        },
    ]);

    // Queue our own SUPER, then capture the enemy's while ours is building.
    sim.step(&[
        super_cmd,
        Command::Engineer {
            id: eng_id,
            building: enemy_super,
            action: EngineerAction::Capture,
        },
    ]);
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim
        .events()
        .iter()
        .any(|e| matches!(e, Event::BuildingCaptured { id, .. } if *id == enemy_super)));
    assert_eq!(
        sim.buildings()
            .iter()
            .filter(|b| b.owner == OWNER_PLAYER && b.kind == SUPER)
            .count(),
        1
    );
    // The already-queued order finished and can still be placed.
    assert_eq!(sim.production().len(), 1);
    assert!(sim.production()[0].done());
    sim.step(&[Command::PlaceProduced {
        kind: SUPER,
        x: 2,
        y: 6,
    }]);
    let owned: Vec<u32> = sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && b.kind == SUPER)
        .map(|b| b.id)
        .collect();
    assert_eq!(owned.len(), 2, "player keeps both captured and built sites");

    // Still blocked with 2 or 1; opens only when both are gone.
    sim.step(&[super_cmd]);
    assert!(sim.production().is_empty());
    sim.step(&[Command::Destroy { id: owned[0] }]);
    assert!(!sim.within_build_limit(OWNER_PLAYER, SUPER));
    sim.step(&[super_cmd]);
    assert!(sim.production().is_empty());
    sim.step(&[Command::Destroy { id: owned[1] }]);
    assert!(sim.within_build_limit(OWNER_PLAYER, SUPER));
    sim.step(&[super_cmd]);
    assert_eq!(sim.production().len(), 1);
}

#[test]
fn save_and_reload_on_every_tick_matches_exactly() {
    let mut spent = BTreeMap::new();
    for seed in 1..=4 {
        let mut rng = crate::Rng::new(seed);
        let mut continuous = base_sim();
        let mut reloaded = continuous.clone();
        let mut refused = 0;
        for tick in 0..120u64 {
            // Order, cancel, place, sell and lose limited types in a random order.
            let site = [SUPER, TWICE_SITE][rng.below(2) as usize];
            let (x, y) = (2 + 3 * rng.below(8) as u16, 8 + 3 * rng.below(6) as u16);
            let limited = |kind: u16| [HERO, SUPER, PAIR, ONCE_UNIT, TWICE_SITE].contains(&kind);
            let ready = continuous.production().iter().find(|o| {
                let building = matches!(o.product, Product::Building(_));
                building && o.done()
            });
            let stood = continuous.buildings().iter().find(|b| limited(b.kind));
            let alive = continuous.units().iter().find(|u| limited(u.kind));
            let command = match rng.below(9) {
                0..=2 => Some(produce_unit(
                    [HERO, PAIR, ONCE_UNIT, ZERO_UNIT][rng.below(4) as usize],
                    3,
                )),
                3 => Some(produce_building(site, 3)),
                4 | 5 => ready.map(|o| Command::PlaceProduced { kind: o.kind, x, y }),
                6 => stood.map(|b| Command::Sell {
                    id: b.id,
                    cost: 100,
                    percent: Decimal::HALF,
                }),
                7 => alive.map(|u| Command::Destroy { id: u.id }),
                _ => Some(Command::CancelProduce {
                    factory: Factory::Infantry,
                    kind: PAIR,
                }),
            };
            let queued = continuous.production().len();
            if let Some(Command::Produce { kind, .. }) = command {
                refused += u32::from(!continuous.within_build_limit(OWNER_PLAYER, kind));
            }
            continuous.step(command.as_slice());
            reloaded.step(command.as_slice());
            assert!(continuous.production().len() <= queued + 1);
            let at = format!("seed {seed} tick {tick}");
            assert_eq!(continuous.drain_events(), reloaded.drain_events(), "{at}");
            let bytes = continuous.save_bytes().unwrap();
            assert_eq!(reloaded.save_bytes().unwrap(), bytes, "{at}");
            reloaded = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(reloaded.state_hash(), continuous.state_hash(), "{at}");
            assert_eq!(reloaded.save_bytes().unwrap(), bytes, "{at}");
            for (kind, limit) in [(HERO, 1), (SUPER, 1), (PAIR, 2)] {
                assert!(continuous.limited_owned_count(kind) <= limit, "{at}");
            }
        }
        assert!(refused > 10, "seed {seed} refused {refused}");
        for (kind, count) in continuous.build_limits.built {
            let most = spent.entry(kind).or_insert(0);
            *most = count.max(*most);
        }
    }
    // Both match caps were used up in at least one of the matches.
    assert_eq!(spent, [(ONCE_UNIT, 1), (TWICE_SITE, 2)].into());
}

#[test]
fn a_match_without_limits_keeps_its_bytes_and_two_of_the_same_structure() {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 24));
    sim.set_credits(50_000);
    // No configure_build_limits: older match already has two SUPER structures.
    sim.step(&[
        Command::PlaceBuilding {
            kind: YARD,
            x: 2,
            y: 2,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 500,
            owner: OWNER_PLAYER,
            role: Role::ConstructionYard,
        },
        Command::PlaceBuilding {
            kind: SUPER,
            x: 2,
            y: 6,
            w: 2,
            h: 2,
            hp: 800,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        Command::PlaceBuilding {
            kind: SUPER,
            x: 6,
            y: 6,
            w: 2,
            h: 2,
            hp: 800,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
    ]);
    assert!(!sim.enforces_build_limits());
    let bytes = sim.save_bytes().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    assert!(json.get("build_limits").is_none());
    let hash = sim.state_hash();

    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(restored.state_hash(), hash);
    assert_eq!(restored.save_bytes().unwrap(), bytes);
    assert!(!restored.enforces_build_limits());
    assert_eq!(
        restored
            .buildings()
            .iter()
            .filter(|b| b.kind == SUPER && b.owner == OWNER_PLAYER)
            .count(),
        2
    );
    // Older match still has no build limit.
    restored.step(&[produce_building(SUPER, 2)]);
    assert_eq!(restored.production().len(), 1);
}

#[test]
fn hostile_rule_values_clamp_and_hostile_saves_are_rejected() {
    let hostile_rules = Rules::load(
        &IniFile::parse(
            "[InfantryTypes]
0=BIG
1=SMALL
2=UNSET
[BIG]
BuildLimit=9223372036854775807
[SMALL]
BuildLimit=-9223372036854775808
[UNSET]
BuildLimit=notanumber
",
        ),
        &IniFile::default(),
    );
    let mut sim = Sim::new(1);
    sim.configure_build_limits(
        &["BIG".into(), "SMALL".into(), "UNSET".into()],
        &hostile_rules,
    );
    assert_eq!(sim.build_limit(0), Some(i32::MAX));
    assert_eq!(sim.build_limit(1), Some(-i32::MAX));
    assert_eq!(sim.build_limit(2), None);
    assert!(sim.within_build_limit(OWNER_PLAYER, 0));
    assert!(sim.within_build_limit(OWNER_PLAYER, 1));
    assert!(sim.within_build_limit(OWNER_PLAYER, 2));
    let saved = sim.save_bytes().unwrap();
    assert!(Sim::from_save_bytes(&saved).is_ok());

    // Hash changes when limits or built counts change.
    let mut sim2 = base_sim();
    let base_hash = sim2.state_hash();
    sim2.build_limits.limits.insert(SOLDIER, 3);
    assert_ne!(sim2.state_hash(), base_hash);
    sim2.build_limits.limits.remove(&SOLDIER);
    assert_eq!(sim2.state_hash(), base_hash);
    sim2.build_limits.built.insert(ONCE_UNIT, 1);
    assert_ne!(sim2.state_hash(), base_hash);

    // Hostile save mutations must be rejected.
    let valid_bytes = base_sim().save_bytes().unwrap();
    let mutate = |edit: &dyn Fn(&mut serde_json::Value)| -> Result<Sim, _> {
        let mut json: serde_json::Value = serde_json::from_slice(&valid_bytes[12..]).unwrap();
        edit(&mut json);
        let mut bad = valid_bytes[..12].to_vec();
        bad.extend(serde_json::to_vec(&json).unwrap());
        Sim::from_save_bytes(&bad)
    };
    assert!(mutate(&|j| {
        j["build_limits"]["limits"]["3"] = serde_json::json!(i32::MIN);
    })
    .is_err());
    assert!(mutate(&|j| {
        j["build_limits"]["built"] = serde_json::json!({"7": 0});
    })
    .is_err());
    assert!(mutate(&|j| {
        j["build_limits"]["built"] = serde_json::json!({"3": 1});
    })
    .is_err());
    assert!(mutate(&|j| {
        j["build_limits"]["built"] = serde_json::json!({"7": 2});
    })
    .is_err());
    assert!(mutate(&|j| {
        j["build_limits"] = serde_json::json!({"built": {"7": 1}});
    })
    .is_err());
    assert!(mutate(&|j| {
        j["build_limits"]["limits"]["3"] = serde_json::json!(i64::MAX);
    })
    .is_err());
    assert!(mutate(&|j| {
        j["rng"] = serde_json::json!({"state": 7});
    })
    .is_err());

    // Tampered save with a queued order for a zero-limit kind is rejected.
    let mut with_order = base_sim();
    with_order.step(&[produce_unit(SOLDIER, 4)]);
    let order_bytes = with_order.save_bytes().unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&order_bytes[12..]).unwrap();
    json["economies"]["0"]["production"][0]["kind"] = serde_json::json!(ZERO_UNIT);
    let mut bad_zero = order_bytes[..12].to_vec();
    bad_zero.extend(serde_json::to_vec(&json).unwrap());
    assert!(Sim::from_save_bytes(&bad_zero).is_err());

    // Tampered save where built + queued exceeds a negative limit is rejected.
    let mut json: serde_json::Value = serde_json::from_slice(&order_bytes[12..]).unwrap();
    json["economies"]["0"]["production"][0]["kind"] = serde_json::json!(ONCE_UNIT);
    json["build_limits"]["built"] = serde_json::json!({"7": 1});
    let mut bad_neg = order_bytes[..12].to_vec();
    bad_neg.extend(serde_json::to_vec(&json).unwrap());
    assert!(Sim::from_save_bytes(&bad_neg).is_err());
}

#[test]
fn owned_cache_populates_once_per_tick_and_resets_after_step() {
    let mut sim = base_sim();
    assert!(sim.build_limits.owned.get().is_none());
    assert!(sim.within_build_limit(OWNER_PLAYER, HERO));
    assert!(sim.build_limits.owned.get().is_some());
    assert!(!sim.within_build_limit(OWNER_PLAYER, YARD));
    assert!(sim.within_build_limit(OWNER_PLAYER, SUPER));
    // Advancing a tick invalidates the cache so changes are observed.
    sim.step(&[]);
    assert!(sim.build_limits.owned.get().is_none());
}

#[test]
fn unit_exiting_barracks_or_war_factory_still_counts_towards_limit() {
    let mut sim = Sim::new(29);
    let mut grid = TerrainGrid::new(0, 0, 32, 32);
    grid.configure_land_with_exits(&yr_rules::LandRules::default(), true, true);
    sim.set_terrain(grid);
    sim.set_credits(50_000);
    sim.configure_build_limits(&kinds(), &rules());
    sim.step(&[
        Command::PlaceBuilding {
            kind: BARRACKS,
            x: 6,
            y: 6,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 500,
            owner: OWNER_PLAYER,
            role: Role::Barracks,
        },
        Command::PlaceBuilding {
            kind: FACTORY,
            x: 12,
            y: 6,
            w: 5,
            h: 3,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::WarFactory,
        },
    ]);

    let hero = produce_unit(HERO, 2);
    let mcv = produce_vehicle(MCV, 2);
    sim.step(&[hero, mcv]);
    // Step until both units spawn onto their factory exit paths.
    for _ in 0..3 {
        sim.step(&[]);
    }
    let exiting_hero = sim
        .units()
        .iter()
        .find(|u| u.kind == HERO && u.owner == OWNER_PLAYER)
        .expect("hero walking out");
    assert!(exiting_hero.walking_out(), "hero still walking out of door");
    let exiting_mcv = sim
        .units()
        .iter()
        .find(|u| u.kind == MCV && u.owner == OWNER_PLAYER)
        .expect("mcv rolling out");
    assert!(
        exiting_mcv.rolling_out_of().is_some(),
        "mcv still rolling out of war factory"
    );
    assert!(sim.production().is_empty());
    assert!(!sim.within_build_limit(OWNER_PLAYER, HERO));
    assert!(!sim.within_build_limit(OWNER_PLAYER, MCV));
    sim.step(&[hero, mcv]);
    assert!(sim.production().is_empty());
}
