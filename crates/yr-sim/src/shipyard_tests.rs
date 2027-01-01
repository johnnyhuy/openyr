use crate::{
    building::building_role,
    terrain::{Ground, Loco, Overlay},
    BuildingSpec, Command, Event, Factory, Fix, Product, Role, Sim, TerrainGrid, UnitSpec,
    OWNER_ENEMY, OWNER_NEUTRAL, OWNER_PLAYER,
};
use yr_formats::IniFile;
use yr_rules::Rules;

fn coast_grid() -> TerrainGrid {
    // 26x14 map: x < 8 is clear land, x >= 8 is flat water.
    let mut g = TerrainGrid::new(0, 0, 26, 14);
    for y in 0..14u16 {
        for x in 8..26u16 {
            g.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    g
}

fn yard_spec(adjacent: u8) -> BuildingSpec {
    BuildingSpec {
        w: 3,
        h: 3,
        hp: 1500,
        armor: 0,
        power: -25,
        role: Role::Shipyard,
        adjacent,
        base_normal: false,
        free_unit: None,
        slaves: None,
        water_bound: true,
    }
}

fn ship_spec() -> UnitSpec {
    UnitSpec {
        loco: Loco::Ship,
        speed: Fix::from_raw(128),
        hp: 600,
        armor: 5,
        weapon: None,
        role: Role::Combat,
    }
}

fn assert_save_round_trip(sim: &Sim) {
    let bytes = sim.save_bytes().expect("save");
    let loaded = Sim::from_save_bytes(&bytes).expect("load");
    assert_eq!(sim.state_hash(), loaded.state_hash());
    assert_eq!(bytes, loaded.save_bytes().expect("resave"));
}

#[test]
fn water_yard_placement_requires_all_water_within_adjacency() {
    let mut sim = Sim::new(7);
    sim.set_terrain(coast_grid());
    // Construction yard on land at (4, 4), size 2x2.
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 4,
        y: 4,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::ConstructionYard,
    }]);
    let yard = yard_spec(12);

    // Pure water within 12 cells of base (gap from x=6 to x=9 is 3 cells).
    assert!(sim.can_place(OWNER_PLAYER, &yard, 9, 4));
    // Mixed land and water (x=7 is land, x=8..10 is water) is rejected.
    assert!(!sim.can_place(OWNER_PLAYER, &yard, 7, 4));
    // Pure land is rejected.
    assert!(!sim.can_place(OWNER_PLAYER, &yard, 1, 4));
    // Beyond adjacency 12 (base ends at x=6, gap to x=19 is 13 cells) is rejected.
    assert!(!sim.can_place(OWNER_PLAYER, &yard, 19, 4));
    // Exact adjacency 12 (gap from x=6 to x=18 is 12 cells) is accepted.
    assert!(sim.can_place(OWNER_PLAYER, &yard, 18, 4));

    // Overlay, ramp, height mismatch or neutral ship blocks placement.
    let mut with_overlay = sim.clone();
    with_overlay
        .terrain
        .as_mut()
        .unwrap()
        .set_overlay(10, 5, Overlay::Other);
    assert!(!with_overlay.can_place(OWNER_PLAYER, &yard, 9, 4));

    let mut with_ramp = sim.clone();
    with_ramp
        .terrain
        .as_mut()
        .unwrap()
        .cell_mut(10, 5)
        .unwrap()
        .ramp = 1;
    assert!(!with_ramp.can_place(OWNER_PLAYER, &yard, 9, 4));

    let mut with_step = sim.clone();
    let cell = with_step.terrain.as_mut().unwrap().cell_mut(10, 5);
    cell.unwrap().height += 1;
    assert!(!with_step.can_place(OWNER_PLAYER, &yard, 9, 4));

    let mut with_ship = sim.clone();
    let ship_id = with_ship.next_id_peek();
    with_ship.step(&[
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(10) + Fix::from_raw(128),
            y: Fix::from_int(5) + Fix::from_raw(128),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: ship_id,
            owner: OWNER_NEUTRAL,
        },
    ]);
    assert!(!with_ship.can_place(OWNER_PLAYER, &yard, 9, 4));

    assert_save_round_trip(&sim);
}

#[test]
fn shipyard_building_role_distinguishes_naval_factory_from_war_factory() {
    let rules = Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=YARD\n1=WEAP\n\
             [YARD]\nFactory=UnitType\nNaval=yes\nWaterBound=yes\n\
             [WEAP]\nFactory=UnitType\n",
        ),
        &IniFile::default(),
    );
    assert_eq!(building_role(rules.techno("YARD").unwrap()), Role::Shipyard);
    assert_eq!(
        building_role(rules.techno("WEAP").unwrap()),
        Role::WarFactory
    );
    assert_eq!(Factory::Naval.role(), Role::Shipyard);
    assert!(!Factory::Naval.uses_yard());
    assert_eq!(Factory::Naval.setup_host(), Factory::Naval);
}

#[test]
fn shipyard_produces_ship_into_water_rallies_and_saves_every_tick() {
    let mut sim = Sim::new(42);
    sim.set_terrain(coast_grid());
    sim.set_credits(5000);
    sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 4,
        y: 4,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 100,
        owner: OWNER_PLAYER,
        role: Role::ConstructionYard,
    }]);

    // Queue and place the water-bound shipyard.
    let yard = yard_spec(12);
    sim.step(&[Command::Produce {
        factory: Factory::Building,
        kind: 1,
        product: Product::Building(yard),
        cost: 1000,
        ticks: 4,
    }]);
    for _ in 0..4 {
        sim.step(&[]);
        assert_save_round_trip(&sim);
    }
    // Refuses land placement, accepts water placement.
    sim.step(&[Command::PlaceProduced {
        kind: 1,
        x: 1,
        y: 4,
    }]);
    assert_eq!(sim.buildings().len(), 1);
    sim.step(&[Command::PlaceProduced {
        kind: 1,
        x: 9,
        y: 4,
    }]);
    assert_eq!(sim.buildings().len(), 2);
    let shipyard = sim
        .buildings()
        .iter()
        .find(|b| b.role == Role::Shipyard)
        .expect("shipyard placed")
        .clone();
    assert!(!shipyard.base_normal);
    assert!(shipyard.accepts_rally());
    // Shipyard with BaseNormal=no does not extend land placement range.
    let land_plant = BuildingSpec {
        w: 2,
        h: 2,
        hp: 500,
        armor: 0,
        power: 100,
        role: Role::Combat,
        adjacent: 2,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    assert!(!sim.can_place(OWNER_PLAYER, &land_plant, 1, 9));

    // Water rally accepted; land rally and own-footprint rally rejected.
    assert!(sim.can_rally_to(&shipyard, (16, 8)));
    assert!(!sim.can_rally_to(&shipyard, (3, 4)));
    assert!(!sim.can_rally_to(&shipyard, (10, 5)));
    sim.step(&[Command::SetRally {
        id: shipyard.id,
        cell: (16, 8),
    }]);
    assert_save_round_trip(&sim);

    // Build a ship at the naval factory queue and save/load on every tick.
    sim.step(&[Command::Produce {
        factory: Factory::Naval,
        kind: 2,
        product: Product::Unit(ship_spec()),
        cost: 1000,
        ticks: 4,
    }]);
    let mut produced_id = None;
    for _ in 0..25 {
        sim.step(&[]);
        assert_save_round_trip(&sim);
        for event in sim.drain_events() {
            if let Event::Produced { id, kind: 2 } = event {
                produced_id = Some(id);
            }
        }
    }
    let ship_id = produced_id.expect("ship produced");
    let ship = sim.units().iter().find(|u| u.id == ship_id).unwrap();
    assert_eq!(ship.loco, Loco::Ship);
    let (cx, cy) = (ship.x.to_int_floor() as u16, ship.y.to_int_floor() as u16);
    assert_eq!(
        sim.terrain().unwrap().cell(cx, cy).unwrap().ground,
        Ground::Water
    );
    // Ship moved toward the water rally point at (16, 8).
    assert!(
        cx > 12,
        "expected ship to rally east on water, got ({cx}, {cy})"
    );
    // Ship stays on water even when ordered to land.
    sim.step(&[Command::Move {
        id: ship_id,
        x: Fix::from_int(2),
        y: Fix::from_int(2),
    }]);
    for _ in 0..20 {
        sim.step(&[]);
        assert_save_round_trip(&sim);
        let u = sim.units().iter().find(|u| u.id == ship_id).unwrap();
        let (ux, uy) = (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16);
        assert_eq!(
            sim.terrain().unwrap().cell(ux, uy).unwrap().ground,
            Ground::Water
        );
    }
}

#[test]
fn landlocked_shipyard_refuses_to_exit_ship_onto_land() {
    let mut sim = Sim::new(9);
    // Only a 3x3 pocket of water surrounded entirely by land.
    let mut g = TerrainGrid::new(0, 0, 12, 12);
    for y in 4..7u16 {
        for x in 4..7u16 {
            g.cell_mut(x, y).unwrap().ground = Ground::Water;
        }
    }
    sim.set_terrain(g);
    sim.set_credits(5000);
    sim.step(&[Command::PlaceBuilding {
        kind: 1,
        x: 4,
        y: 4,
        w: 3,
        h: 3,
        hp: 1500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Shipyard,
    }]);
    sim.step(&[Command::Produce {
        factory: Factory::Naval,
        kind: 2,
        product: Product::Unit(ship_spec()),
        cost: 100,
        ticks: 2,
    }]);
    for _ in 0..8 {
        sim.step(&[]);
        assert_save_round_trip(&sim);
    }
    assert!(sim.units().is_empty(), "ship must not exit onto land");
    assert_eq!(sim.production().len(), 1);
    assert!(sim.production()[0].done());
}

#[test]
fn losing_or_neutral_shipyard_handles_primary_and_rally_cleanly() {
    let mut sim = Sim::new(11);
    sim.set_terrain(coast_grid());
    sim.set_credits(5000);
    // Two player shipyards and one neutral shipyard on water.
    sim.step(&[
        Command::PlaceBuilding {
            kind: 1,
            x: 9,
            y: 2,
            w: 3,
            h: 3,
            hp: 1500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Shipyard,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 15,
            y: 2,
            w: 3,
            h: 3,
            hp: 1500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Shipyard,
        },
        Command::PlaceBuilding {
            kind: 1,
            x: 20,
            y: 2,
            w: 3,
            h: 3,
            hp: 1500,
            armor: 0,
            power: 0,
            owner: OWNER_NEUTRAL,
            role: Role::Shipyard,
        },
    ]);
    let first = sim.buildings()[0].id;
    let second = sim.buildings()[1].id;
    let neutral = sim.buildings()[2].id;
    assert!(!sim.buildings()[2].accepts_rally());
    assert_eq!(
        sim.production_host(OWNER_PLAYER, Role::Shipyard)
            .unwrap()
            .id,
        first
    );
    assert!(sim.production_host(OWNER_ENEMY, Role::Shipyard).is_none());

    sim.step(&[
        Command::SetPrimary { id: second },
        Command::SetRally {
            id: second,
            cell: (16, 10),
        },
        Command::SetPrimary { id: neutral },
    ]);
    assert_eq!(
        sim.production_host(OWNER_PLAYER, Role::Shipyard)
            .unwrap()
            .id,
        second
    );
    assert_save_round_trip(&sim);

    // Destroying the primary shipyard falls back to the first shipyard cleanly.
    sim.step(&[Command::Destroy { id: second }]);
    assert_eq!(
        sim.production_host(OWNER_PLAYER, Role::Shipyard)
            .unwrap()
            .id,
        first
    );
    assert_save_round_trip(&sim);

    // Selling the last one leaves its order without a host, and saves stay good.
    sim.step(&[
        Command::Produce {
            factory: Factory::Naval,
            kind: 2,
            product: Product::Unit(ship_spec()),
            cost: 100,
            ticks: 50,
        },
        Command::Sell {
            id: first,
            cost: 1000,
            percent: yr_rules::Decimal::HALF,
        },
    ]);
    for _ in 0..60 {
        sim.step(&[]);
        assert_save_round_trip(&sim);
    }
    assert!(sim.production_host(OWNER_PLAYER, Role::Shipyard).is_none());
    assert!(sim.units().iter().all(|u| u.loco != Loco::Ship));
}

#[test]
fn water_bound_building_spec_omits_false_and_hashes_true() {
    let mut plain = Sim::new(5);
    let mut water = Sim::new(5);
    let mut spec = yard_spec(12);
    spec.water_bound = false;
    plain.step(&[Command::Produce {
        factory: Factory::Building,
        kind: 1,
        product: Product::Building(spec),
        cost: 1000,
        ticks: 10,
    }]);
    spec.water_bound = true;
    water.step(&[Command::Produce {
        factory: Factory::Building,
        kind: 1,
        product: Product::Building(spec),
        cost: 1000,
        ticks: 10,
    }]);
    let plain_bytes = plain.save_bytes().unwrap();
    let water_bytes = water.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&plain_bytes).contains("water_bound"));
    assert!(String::from_utf8_lossy(&water_bytes).contains("\"water_bound\":true"));
    assert_ne!(plain.state_hash(), water.state_hash());
    assert_save_round_trip(&plain);
    assert_save_round_trip(&water);

    // Reject a building order placed in the naval queue.
    let mut bad = water.clone();
    bad.queue_produce(
        OWNER_PLAYER,
        Factory::Naval,
        1,
        Product::Building(spec),
        1000,
        10,
    );
    assert!(bad.save_bytes().is_err());
}

#[test]
fn a_torpedo_stays_off_land_and_a_destroyer_fires_at_a_surfaced_submarine() {
    let rules = Rules::load(
        &IniFile::parse(
            "[VehicleTypes]\n0=SUB\n1=DEST\n2=MTNK\n\
             [SUB]\nPrimary=SubTorpedo\nNaval=yes\nUnderwater=yes\nNavalTargeting=5\nLandTargeting=1\nSpeedType=Float\n\
             [DEST]\nPrimary=155mm\nSecondary=ASWLauncher\nNaval=yes\nNavalTargeting=1\nSpeedType=Float\n\
             [MTNK]\nPrimary=105mm\n\
             [SubTorpedo]\nDamage=100\nROF=60\nRange=7\nProjectile=Torpedo\nSpeed=25\nWarhead=WH\n\
             [155mm]\nDamage=60\nROF=60\nRange=8\nProjectile=Shell\nSpeed=10\nWarhead=WH\n\
             [ASWLauncher]\nDamage=1\nROF=150\nRange=-2\nSpawner=yes\nProjectile=ASWVirt\nSpeed=10\nWarhead=WH\n\
             [105mm]\nDamage=50\nROF=60\nRange=6\nProjectile=Shell\nSpeed=20\nWarhead=WH\n\
             [Torpedo]\nAA=no\nAG=yes\n\
             [Shell]\nAA=no\nAG=yes\n\
             [ASWVirt]\nAA=no\nAG=no\n\
             [WH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
        ),
        &IniFile::default(),
    );
    let kinds = vec!["SUB".into(), "DEST".into(), "MTNK".into()];
    let mut sim = Sim::new(13);
    sim.set_terrain(coast_grid());
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_naval(&kinds, &rules);
    let sub_w = crate::WeaponSpec::trigger(&rules, "SubTorpedo");
    let dest_w = crate::WeaponSpec::trigger(&rules, "155mm");
    sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(10),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: sub_w,
        },
        Command::AssignOwner {
            id: 1,
            owner: OWNER_PLAYER,
        },
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(12),
            y: Fix::from_int(5),
            loco: Loco::Ship,
            speed: Fix::ZERO,
            hp: 600,
            armor: 5,
            weapon: dest_w,
        },
        Command::AssignOwner {
            id: 2,
            owner: OWNER_ENEMY,
        },
        Command::Spawn {
            kind: 2,
            x: Fix::from_int(6),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 5,
            weapon: None,
        },
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
    ]);
    assert!(
        !sim.can_attack_target(&sim.units()[0], 3),
        "SUB must not fire torpedoes at land tank"
    );
    assert!(
        sim.can_attack_target(&sim.units()[1], 1),
        "nothing dives yet, so DEST fires its 155mm gun"
    );
}
