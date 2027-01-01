use crate::{
    terrain::{Ground, Loco, Overlay},
    *,
};

fn refinery_cmd(x: u16, y: u16, w: u16, h: u16, owner: u8) -> Command {
    Command::PlaceBuilding {
        kind: 0,
        x,
        y,
        w,
        h,
        hp: 1000,
        armor: 0,
        power: 0,
        owner,
        role: Role::Refinery,
    }
}

fn spawn_harvester(sim: &mut Sim, cell: (u16, u16), owner: u8, full: bool) -> u32 {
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
        cell,
        owner,
    );
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    if full {
        u.bails = HARVESTER_CAPACITY;
        u.cargo = i64::from(HARVESTER_CAPACITY) * BAIL_ORE;
        u.harvest = Harvest::Idle;
    }
    id
}

fn reload(sim: &Sim) -> Sim {
    let bytes = sim.save_bytes().unwrap();
    let copy = Sim::from_save_bytes(&bytes).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.save_bytes().unwrap(), bytes);
    copy
}

fn two_refinery_sim(nearest: bool) -> (Sim, u32, u32, u32) {
    let mut sim = Sim::new(42);
    let mut grid = TerrainGrid::new(0, 0, 22, 12);
    grid.set_resource(11, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    if nearest {
        sim.enable_nearest_refinery();
    }
    sim.step(&[
        refinery_cmd(1, 4, 4, 3, OWNER_PLAYER),
        refinery_cmd(15, 4, 4, 3, OWNER_PLAYER),
    ]);
    let first = sim.buildings()[0].id;
    let second = sim.buildings()[1].id;
    let harvester = spawn_harvester(&mut sim, (11, 5), OWNER_PLAYER, false);
    sim.units
        .iter_mut()
        .find(|u| u.id == harvester)
        .unwrap()
        .bails = HARVESTER_CAPACITY - 1;
    sim.units
        .iter_mut()
        .find(|u| u.id == harvester)
        .unwrap()
        .cargo = i64::from(HARVESTER_CAPACITY - 1) * BAIL_ORE;
    (sim, first, second, harvester)
}

#[test]
fn loaded_harvester_picks_nearer_second_refinery_and_keeps_choice_while_driving() {
    let (mut sim, first, second, harvester) = two_refinery_sim(true);
    let mut resumed_drive: Option<Sim> = None;
    let mut resumed_unload: Option<Sim> = None;
    let mut third: Option<u32> = None;
    let mut unloaded = false;

    for _ in 0..400 {
        sim.step(&[]);
        if let Some(copy) = &mut resumed_drive {
            copy.step(&[]);
            assert_eq!(
                copy.state_hash(),
                sim.state_hash(),
                "drive tick {}",
                sim.tick()
            );
        }
        if let Some(copy) = &mut resumed_unload {
            copy.step(&[]);
            assert_eq!(
                copy.state_hash(),
                sim.state_hash(),
                "unload tick {}",
                sim.tick()
            );
        }
        let u = sim.units().iter().find(|u| u.id == harvester).unwrap();
        if matches!(u.harvest, Harvest::ToRefinery(..)) && resumed_drive.is_none() {
            assert_eq!(u.chosen_refinery(), Some(second));
            resumed_drive = Some(reload(&sim));
            // Place a third refinery right beside the harvester mid-trip.
            let add_third = refinery_cmd(10, 7, 2, 2, OWNER_PLAYER);
            sim.step(&[add_third]);
            resumed_drive.as_mut().unwrap().step(&[add_third]);
            third = Some(sim.buildings().last().unwrap().id);
            let u = sim.units().iter().find(|u| u.id == harvester).unwrap();
            assert_eq!(
                u.chosen_refinery(),
                Some(second),
                "must keep chosen refinery while driving"
            );
            continue;
        }
        if let Some(elapsed) = sim.refinery_unloading(second) {
            assert_eq!(sim.refinery_unloading(first), None);
            if let Some(third_id) = third {
                assert_eq!(sim.refinery_unloading(third_id), None);
            }
            assert_eq!(u.chosen_refinery(), Some(second));
            if elapsed == 10 && resumed_unload.is_none() {
                resumed_unload = Some(reload(&sim));
            }
        }
        if let Some(copy) = &mut resumed_drive {
            copy.drain_events();
        }
        if let Some(copy) = &mut resumed_unload {
            copy.drain_events();
        }
        if sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, Event::Unloaded { id, value: 500, .. } if *id == harvester))
        {
            unloaded = true;
            break;
        }
    }

    assert!(unloaded, "harvester unloaded at the nearer second refinery");
    assert!(resumed_drive.is_some() && resumed_unload.is_some());
    assert_eq!(sim.credits(), 500);
    assert_eq!(sim.refinery_unloading(second), None);
    let u = sim.units().iter().find(|u| u.id == harvester).unwrap();
    assert_eq!(u.chosen_refinery(), None);
    assert_eq!(u.cargo, 0);
    let saved = sim.save_bytes().unwrap();
    assert!(
        !saved
            .windows(b"\"refinery\"".len())
            .any(|w| w == b"\"refinery\""),
        "unset choice must be omitted from save"
    );
    assert_eq!(saved, resumed_drive.unwrap().save_bytes().unwrap());
    assert_eq!(saved, resumed_unload.unwrap().save_bytes().unwrap());
}

#[test]
fn unloaded_credits_respect_save_limit() {
    for (starting, expected) in [(1_000, 1_500), (save::MAX_STAT - 100, save::MAX_STAT)] {
        let (mut sim, _, _, harvester) = two_refinery_sim(true);
        sim.set_credits(starting);

        for _ in 0..400 {
            sim.step(&[]);
            if sim
                .events
                .iter()
                .any(|event| matches!(event, Event::Unloaded { id, .. } if *id == harvester))
            {
                break;
            }
        }
        let saved = sim.save_bytes();
        println!(
            "Harvester delivery at tick {}: {} credits, {}",
            sim.tick(),
            sim.credits(),
            saved
                .as_ref()
                .map_or_else(ToString::to_string, |_| "saved".into()),
        );
        assert_eq!(sim.credits(), expected);
        assert!(sim.events.iter().any(|event| {
            matches!(event, Event::Unloaded { id, value: 500, total }
                if *id == harvester && *total == expected)
        }));
        let mut restored = reload(&sim);
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
    }
}

#[test]
fn equal_distance_refineries_tie_break_to_lower_building_id() {
    for left_first in [true, false] {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 12));
        sim.set_field_timing(vec![5]);
        sim.enable_nearest_refinery();
        let left = refinery_cmd(2, 4, 2, 2, OWNER_PLAYER);
        let right = refinery_cmd(10, 4, 2, 2, OWNER_PLAYER);
        let order = if left_first {
            [left, right]
        } else {
            [right, left]
        };
        sim.step(&order);
        let lower_id = sim.buildings()[0].id;
        let higher_id = sim.buildings()[1].id;
        assert!(lower_id < higher_id);
        // Midpoint of centres (3.0, 5.0) and (11.0, 5.0) is exact (7.0, 5.0).
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(7),
                y: Fix::from_int(5),
                loco: Loco::Track,
                speed: Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 3,
                owner: OWNER_PLAYER,
            },
            Command::AssignRole {
                id: 3,
                role: Role::Harvester,
            },
        ]);
        let u = sim.units.iter_mut().find(|u| u.id == 3).unwrap();
        u.bails = HARVESTER_CAPACITY;
        u.cargo = 500;
        sim.step(&[Command::Harvest { id: 3 }]);
        assert_eq!(
            sim.units[0].chosen_refinery(),
            Some(lower_id),
            "left_first={left_first}"
        );
        for _ in 0..300 {
            sim.step(&[]);
            assert_eq!(sim.refinery_unloading(higher_id), None);
            if sim.credits() == 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), 500, "left_first={left_first}");
    }
}

#[test]
fn destroying_selling_or_capturing_chosen_refinery_switches_to_survivor() {
    // 1. Destroy on the way home.
    {
        let (mut sim, first, second, harvester) = two_refinery_sim(true);
        for _ in 0..100 {
            sim.step(&[]);
            if sim.units[0].chosen_refinery() == Some(second) {
                break;
            }
        }
        assert_eq!(sim.units[0].chosen_refinery(), Some(second));
        sim.step(&[Command::Destroy { id: second }]);
        assert_eq!(sim.units[0].chosen_refinery(), Some(first));
        let mut copy = reload(&sim);
        for _ in 0..400 {
            sim.step(&[]);
            copy.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
            if sim.credits() == 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), 500);
        assert_eq!(
            sim.units()
                .iter()
                .find(|u| u.id == harvester)
                .unwrap()
                .cargo,
            0
        );
    }

    // 2. Sell on the way home.
    {
        let (mut sim, first, second, _) = two_refinery_sim(true);
        for _ in 0..100 {
            sim.step(&[]);
            if sim.units[0].chosen_refinery() == Some(second) {
                break;
            }
        }
        sim.step(&[Command::Sell {
            id: second,
            cost: 2000,
            percent: yr_rules::Decimal::HALF,
        }]);
        assert_eq!(sim.units[0].chosen_refinery(), Some(first));
        let after_sale = sim.credits();
        for _ in 0..400 {
            sim.step(&[]);
            if sim.credits() == after_sale + 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), after_sale + 500);
    }

    // 3. Destroy during unloading (distant survivor).
    {
        let (mut sim, first, second, _) = two_refinery_sim(true);
        for _ in 0..300 {
            sim.step(&[]);
            if sim.refinery_unloading(second) == Some(15) {
                break;
            }
        }
        assert_eq!(sim.refinery_unloading(second), Some(15));
        sim.step(&[Command::Destroy { id: second }]);
        assert_eq!(sim.credits(), 0);
        assert_eq!(sim.units[0].cargo, 500);
        assert_eq!(sim.refinery_unloading(second), None);
        sim.step(&[]);
        assert_eq!(sim.units[0].chosen_refinery(), Some(first));
        let mut copy = reload(&sim);
        for _ in 0..400 {
            sim.step(&[]);
            copy.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
            if sim.credits() == 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), 500);
    }

    // 4. Destroy during unloading while already beside another owned refinery.
    {
        let mut sim = Sim::new(9);
        sim.set_terrain(TerrainGrid::new(0, 0, 14, 10));
        sim.set_field_timing(vec![5]);
        sim.enable_nearest_refinery();
        sim.step(&[
            refinery_cmd(1, 3, 4, 3, OWNER_PLAYER),
            refinery_cmd(6, 3, 4, 3, OWNER_PLAYER),
        ]);
        let first = sim.buildings()[0].id;
        let second = sim.buildings()[1].id;
        // Cell (5, 4) is beside both refineries, closer to second when shifted slightly right.
        let id = spawn_harvester(&mut sim, (5, 4), OWNER_PLAYER, true);
        sim.units.iter_mut().find(|u| u.id == id).unwrap().x =
            Fix::from_int(5) + Fix::from_raw(200);
        sim.step(&[Command::Harvest { id }]);
        assert_eq!(sim.units[0].chosen_refinery(), Some(second));
        assert_eq!(sim.refinery_unloading(second), Some(0));
        assert_eq!(sim.refinery_unloading(first), None);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert_eq!(sim.refinery_unloading(second), Some(10));
        sim.step(&[Command::Destroy { id: second }]);
        assert_eq!(sim.credits(), 0);
        assert_eq!(sim.units[0].cargo, 500);
        for _ in 0..UNLOAD_TICKS + 5 {
            sim.step(&[]);
            if sim.credits() == 500 {
                break;
            }
        }
        assert_eq!(
            sim.credits(),
            500,
            "must not strand beside surviving owned refinery"
        );
    }

    // 5. Chosen refinery captured (no longer owned) on the way and during unloading.
    for during_unloading in [false, true] {
        let mut sim = Sim::new(11);
        sim.set_terrain(TerrainGrid::new(0, 0, 22, 12));
        sim.set_field_timing(vec![5, 0]);
        sim.enable_nearest_refinery();
        let rules_ini = yr_formats::IniFile::parse(
            "[InfantryTypes]\n0=E6\n[BuildingTypes]\n0=NAREFN\n[E6]\nEngineer=yes\nSpeed=4\nStrength=75\n[NAREFN]\nRefinery=yes\nCapturable=yes\nStrength=1000\n",
        );
        let art_ini = yr_formats::IniFile::parse("[NAREFN]\nFoundation=4x3\n");
        let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
        let kinds = vec!["NAREFN".to_string(), "E6".to_string()];
        sim.configure_engineers(&kinds, &rules);
        sim.step(&[
            refinery_cmd(1, 4, 4, 3, OWNER_ENEMY),
            refinery_cmd(15, 4, 4, 3, OWNER_ENEMY),
        ]);
        let e1 = sim.buildings()[0].id;
        let e2 = sim.buildings()[1].id;
        let start = if during_unloading { (14, 5) } else { (11, 5) };
        let harv = spawn_harvester(&mut sim, start, OWNER_ENEMY, true);
        let eng = sim.spawn_owned(
            1,
            &UnitSpec {
                loco: Loco::Foot,
                speed: Fix::from_int(1),
                hp: 75,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            },
            (15, 3),
            OWNER_PLAYER,
        );
        sim.step(&[Command::Harvest { id: harv }]);
        assert_eq!(
            sim.units()
                .iter()
                .find(|u| u.id == harv)
                .unwrap()
                .chosen_refinery(),
            Some(e2)
        );
        if during_unloading {
            assert_eq!(sim.refinery_unloading(e2), Some(0));
            for _ in 0..10 {
                sim.step(&[]);
            }
        }
        sim.step(&[Command::Engineer {
            id: eng,
            building: e2,
            action: EngineerAction::Capture,
        }]);
        assert_eq!(
            sim.buildings().iter().find(|b| b.id == e2).unwrap().owner,
            OWNER_PLAYER
        );
        assert_eq!(sim.credits_of(OWNER_ENEMY), 0);
        assert_eq!(sim.credits(), 0);
        for _ in 0..500 {
            sim.step(&[]);
            if sim.credits_of(OWNER_ENEMY) == 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), 0, "player never receives enemy cargo");
        assert_eq!(
            sim.credits_of(OWNER_ENEMY),
            500,
            "during_unloading={during_unloading}"
        );
        assert_eq!(
            sim.buildings().iter().find(|b| b.id == e1).unwrap().owner,
            OWNER_ENEMY
        );
    }
}

#[test]
fn two_harvesters_pick_different_refineries_and_credit_their_owners() {
    let mut sim = Sim::new(13);
    sim.set_terrain(TerrainGrid::new(0, 0, 24, 16));
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.step(&[
        refinery_cmd(1, 2, 4, 3, OWNER_PLAYER),
        refinery_cmd(17, 2, 4, 3, OWNER_PLAYER),
        refinery_cmd(1, 10, 4, 3, OWNER_ENEMY),
        refinery_cmd(17, 10, 4, 3, OWNER_ENEMY),
    ]);
    let p1 = sim.buildings()[0].id;
    let p2 = sim.buildings()[1].id;
    let e2 = sim.buildings()[3].id;
    let ph1 = spawn_harvester(&mut sim, (5, 3), OWNER_PLAYER, true);
    let ph2 = spawn_harvester(&mut sim, (16, 3), OWNER_PLAYER, true);
    // Place enemy harvester near e2, even closer to p2 than e1.
    let eh = spawn_harvester(&mut sim, (16, 9), OWNER_ENEMY, true);
    sim.step(&[
        Command::Harvest { id: ph1 },
        Command::Harvest { id: ph2 },
        Command::Harvest { id: eh },
    ]);
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == ph1)
            .unwrap()
            .chosen_refinery(),
        Some(p1)
    );
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == ph2)
            .unwrap()
            .chosen_refinery(),
        Some(p2)
    );
    assert_eq!(
        sim.units()
            .iter()
            .find(|u| u.id == eh)
            .unwrap()
            .chosen_refinery(),
        Some(e2)
    );
    assert_eq!(sim.refinery_unloading(p1), Some(0));
    assert_eq!(sim.refinery_unloading(p2), Some(0));
    assert_eq!(sim.refinery_unloading(e2), Some(0));
    for _ in 0..UNLOAD_TICKS + 5 {
        sim.step(&[]);
    }
    assert_eq!(sim.credits(), 1000);
    assert_eq!(sim.credits_of(OWNER_ENEMY), 500);
}

#[test]
fn busy_chosen_refinery_keeps_queueing_without_switching() {
    let mut sim = Sim::new(15);
    sim.set_terrain(TerrainGrid::new(0, 0, 18, 12));
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.step(&[
        refinery_cmd(1, 4, 2, 2, OWNER_PLAYER),
        refinery_cmd(12, 4, 2, 2, OWNER_PLAYER),
    ]);
    let far = sim.buildings()[0].id;
    let near = sim.buildings()[1].id;
    let mut blockers = Vec::new();
    for (bx, by) in crate::footprint_perimeter((12, 4), (2, 2)) {
        let id = sim.spawn_owned(
            0,
            &UnitSpec {
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            },
            (bx, by),
            OWNER_PLAYER,
        );
        blockers.push((id, (bx, by)));
    }
    let harv = spawn_harvester(&mut sim, (9, 4), OWNER_PLAYER, true);
    sim.step(&[Command::Harvest { id: harv }]);
    for _ in 0..40 {
        sim.step(&[]);
        assert_eq!(
            sim.units()
                .iter()
                .find(|u| u.id == harv)
                .unwrap()
                .chosen_refinery(),
            Some(near),
            "must keep waiting for busy chosen refinery, not switch to {far}"
        );
        assert_eq!(sim.refinery_unloading(far), None);
    }
    assert_eq!(sim.credits(), 0);
    let opening = blockers.iter().find(|(_, c)| *c == (11, 4)).unwrap().0;
    sim.step(&[Command::Remove { id: opening }]);
    for _ in 0..200 {
        sim.step(&[]);
        assert_eq!(sim.refinery_unloading(far), None);
        if sim.credits() == 500 {
            break;
        }
    }
    assert_eq!(sim.credits(), 500);
}

fn cliff(sim: &mut Sim, x: u16, ground: Ground) {
    for y in 0..12 {
        let grid = sim.terrain.as_mut().unwrap();
        grid.cell_mut(x, y).unwrap().ground = ground;
    }
}

#[test]
fn a_refinery_that_cannot_be_reached_gives_way_to_one_that_can() {
    // The nearer refinery is cut off from the start, or only on the way.
    for late in [false, true] {
        let (mut sim, first, second, _) = two_refinery_sim(true);
        if !late {
            cliff(&mut sim, 13, Ground::Cliff);
        }
        let mut chosen = Vec::new();
        for _ in 0..400 {
            sim.step(&[]);
            sim = reload(&sim);
            assert_eq!(sim.refinery_unloading(second), None);
            let choice = sim.units[0].chosen_refinery();
            if chosen.last() != Some(&choice) {
                chosen.push(choice);
            }
            if late && choice == Some(second) {
                cliff(&mut sim, 13, Ground::Cliff);
            }
            if sim.credits() == 500 {
                break;
            }
        }
        assert_eq!(sim.credits(), 500);
        assert_eq!(chosen, [None, Some(second), Some(first), None]);
    }
}

#[test]
fn a_harvester_with_no_way_home_waits_for_its_choice() {
    let (mut sim, _, second, _) = two_refinery_sim(true);
    cliff(&mut sim, 7, Ground::Cliff);
    cliff(&mut sim, 13, Ground::Cliff);
    for _ in 0..60 {
        sim.step(&[]);
    }
    let mut sim = reload(&sim);
    for _ in 0..60 {
        sim.step(&[]);
        assert_eq!(sim.units[0].chosen_refinery(), Some(second));
        assert_eq!(sim.credits(), 0);
    }
    cliff(&mut sim, 13, Ground::Clear);
    for _ in 0..200 {
        sim.step(&[]);
        if sim.credits() == 500 {
            return;
        }
    }
    panic!("the harvester never delivered");
}

#[test]
fn orders_and_packing_up_leave_a_match_that_can_be_saved() {
    let vehicle = UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(64),
        hp: 1000,
        armor: 0,
        weapon: None,
        role: Role::Harvester,
    };
    for unloading in [false, true] {
        let (mut start, _, second, id) = two_refinery_sim(true);
        for _ in 0..300 {
            start.step(&[]);
            let u = &start.units[0];
            if u.chosen_refinery().is_some()
                && (start.refinery_unloading(second).is_some()) == unloading
            {
                break;
            }
        }
        assert_eq!(start.units[0].chosen_refinery(), Some(second));
        assert_eq!(start.refinery_unloading(second).is_some(), unloading);
        let (x, y) = crate::garrison::centre((11, 9));
        let pack = |packing_ticks| Command::Undeploy {
            id: second,
            building_kind: 0,
            vehicle_kind: 0,
            vehicle,
            packing_ticks,
            destination: None,
        };
        for (order, keeps) in [
            (Command::Stop { id }, false),
            (Command::Move { id, x, y }, false),
            (Command::Harvest { id }, true),
            (Command::HarvestAt { id, cell: (11, 5) }, true),
            (pack(0), true),
            (pack(6), true),
        ] {
            let mut sim = start.clone();
            sim.step(&[order]);
            let gone = matches!(
                order,
                Command::Undeploy {
                    packing_ticks: 0,
                    ..
                }
            );
            assert!(
                !gone || sim.buildings().iter().all(|b| b.id != second),
                "{order:?}"
            );
            for tick in 0..60 {
                sim = reload(&sim);
                let chosen = sim.units.iter().find(|u| u.id == id).unwrap().refinery;
                assert!(keeps || chosen.is_none(), "{order:?} tick {tick}");
                assert!(!gone || chosen != Some(second), "{order:?} tick {tick}");
                sim.step(&[]);
            }
        }
    }
}

#[test]
fn one_refinery_and_slave_miners_behave_unchanged_with_nearest_refinery() {
    // 1. One refinery gives the exact same motion, unloading ticks and credits.
    let setup_one = |nearest: bool| {
        let mut sim = Sim::new(17);
        let mut grid = TerrainGrid::new(0, 0, 16, 12);
        grid.set_resource(11, 5, Overlay::Ore, 40);
        sim.set_terrain(grid);
        sim.set_field_timing(vec![5]);
        if nearest {
            sim.enable_nearest_refinery();
        }
        sim.step(&[refinery_cmd(2, 4, 4, 3, OWNER_PLAYER)]);
        let id = spawn_harvester(&mut sim, (8, 5), OWNER_PLAYER, false);
        sim.units.iter_mut().find(|u| u.id == id).unwrap().bails = HARVESTER_CAPACITY - 1;
        sim.units.iter_mut().find(|u| u.id == id).unwrap().cargo =
            i64::from(HARVESTER_CAPACITY - 1) * BAIL_ORE;
        (sim, id)
    };
    let (mut old_sim, id) = setup_one(false);
    let (mut new_sim, _) = setup_one(true);
    for _ in 0..400 {
        old_sim.step(&[]);
        new_sim.step(&[]);
        let a = old_sim.units().iter().find(|u| u.id == id).unwrap();
        let b = new_sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(
            (
                a.x,
                a.y,
                a.facing,
                a.cargo,
                a.bails,
                old_sim.refinery_unloading(1),
                old_sim.credits()
            ),
            (
                b.x,
                b.y,
                b.facing,
                b.cargo,
                b.bails,
                new_sim.refinery_unloading(1),
                new_sim.credits()
            ),
            "tick {}",
            old_sim.tick()
        );
        if old_sim.credits() == 500 {
            break;
        }
    }
    assert_eq!(old_sim.credits(), 500);

    // 2. Slave miners ignore closer ordinary refineries and never set chosen_refinery.
    let mut sim = Sim::new(19);
    let mut grid = TerrainGrid::new(0, 0, 18, 12);
    grid.set_resource(11, 5, Overlay::Ore, 10);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5, 0]);
    sim.enable_nearest_refinery();
    sim.step(&[
        refinery_cmd(2, 4, 2, 2, OWNER_PLAYER),
        refinery_cmd(13, 4, 2, 2, OWNER_PLAYER),
    ]);
    let miner = sim.buildings()[0].id;
    let decoy = sim.buildings()[1].id;
    sim.step(&[Command::ArmSlaves {
        id: miner,
        slaves: SlaveSpec {
            kind: 1,
            unit: UnitSpec {
                loco: Loco::Foot,
                speed: Fix::from_int(2),
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Harvester,
            },
            count: 1,
            reload: 10,
            regen: 50,
            capacity: 1,
            gather_ticks: 1,
        },
    }]);
    for _ in 0..400 {
        sim.step(&[]);
        for u in sim.units() {
            assert_eq!(u.chosen_refinery(), None);
        }
        assert_eq!(sim.refinery_unloading(decoy), None);
        if sim.credits() >= 25 {
            break;
        }
    }
    assert_eq!(sim.credits(), 25);
}

#[test]
fn old_save_keeps_first_built_choice_and_rejects_hostile_refinery_choices() {
    let (sim, first, second, harvester) = two_refinery_sim(false);
    let old_bytes = sim.save_bytes().unwrap();
    let old_hash = sim.state_hash();
    assert!(!old_bytes
        .windows(b"nearest_refinery".len())
        .any(|w| w == b"nearest_refinery"));
    assert!(!old_bytes
        .windows(b"\"refinery\"".len())
        .any(|w| w == b"\"refinery\""));

    let mut restored = Sim::from_save_bytes(&old_bytes).unwrap();
    assert!(!restored.uses_nearest_refinery());
    assert_eq!(restored.state_hash(), old_hash);
    assert_eq!(restored.save_bytes().unwrap(), old_bytes);

    let mut enabled = sim.clone();
    enabled.enable_nearest_refinery();
    assert!(enabled.uses_nearest_refinery());
    assert_ne!(enabled.state_hash(), old_hash);

    let mut saw_first = false;
    for _ in 0..500 {
        restored.step(&[]);
        assert_eq!(restored.refinery_unloading(second), None);
        if restored.refinery_unloading(first).is_some() {
            saw_first = true;
        }
        assert_eq!(
            restored
                .units()
                .iter()
                .find(|u| u.id == harvester)
                .unwrap()
                .chosen_refinery(),
            None
        );
        if restored.credits() == 500 {
            break;
        }
    }
    assert!(saw_first && restored.credits() == 500);

    // Hostile save checks for the per-harvester refinery field.
    let (mut valid, first_id, second_id, _) = two_refinery_sim(true);
    valid.step(&[
        Command::PlaceBuilding {
            kind: 0,
            x: 1,
            y: 9,
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        },
        refinery_cmd(6, 9, 2, 2, OWNER_ENEMY),
    ]);
    let combat_building = valid.buildings()[2].id;
    let enemy_refinery = valid.buildings()[3].id;
    for _ in 0..50 {
        valid.step(&[]);
        if valid.units[0].chosen_refinery() == Some(second_id) {
            break;
        }
    }
    assert_eq!(valid.units[0].chosen_refinery(), Some(second_id));
    let base = valid.save_bytes().unwrap();

    let reject = |label: &str, mutate: &dyn Fn(&mut serde_json::Value)| {
        let mut json: serde_json::Value = serde_json::from_slice(&base[12..]).unwrap();
        mutate(&mut json);
        let mut bytes = base[..12].to_vec();
        bytes.extend(serde_json::to_vec(&json).unwrap());
        assert!(
            Sim::from_save_bytes(&bytes).is_err(),
            "accepted hostile save: {label}"
        );
    };

    reject("nearest_refinery disabled", &|j| {
        j["vehicle_turn_rates"]
            .as_object_mut()
            .unwrap()
            .remove("nearest_refinery");
    });
    reject("non-harvester role", &|j| {
        j["units"][0]["role"] = serde_json::json!("Combat");
    });
    reject("zero bails", &|j| {
        j["units"][0]["bails"] = serde_json::json!(0);
    });
    reject("idle harvest state", &|j| {
        j["units"][0]["harvest"] = serde_json::json!("Idle");
    });
    reject("to-ore harvest state", &|j| {
        j["units"][0]["harvest"] = serde_json::json!({"ToOre": [11, 5]});
    });
    reject("loading harvest state", &|j| {
        j["units"][0]["harvest"] = serde_json::json!({"Loading": 5});
    });
    reject("zero refinery id", &|j| {
        j["units"][0]["refinery"] = serde_json::json!(0);
    });
    reject("missing refinery id", &|j| {
        j["units"][0]["refinery"] = serde_json::json!(999);
    });
    reject("non-refinery building", &|j| {
        j["units"][0]["refinery"] = serde_json::json!(combat_building);
    });
    reject("enemy refinery", &|j| {
        j["units"][0]["refinery"] = serde_json::json!(enemy_refinery);
    });
    reject("unloading far from chosen refinery", &|j| {
        j["units"][0]["harvest"] = serde_json::json!({"Unloading": 10});
        j["units"][0]["refinery"] = serde_json::json!(first_id);
    });

    // Changing the chosen refinery id changes the state hash.
    let mut alt = valid.clone();
    alt.units[0].refinery = Some(first_id);
    assert_ne!(valid.state_hash(), alt.state_hash());
}

#[test]
fn the_nearer_refinery_pays_sooner() {
    // Prints every position, which draws the map in the pull request.
    let paid = |label: &str, nearest: bool, cut_off: bool| {
        let (mut sim, ..) = two_refinery_sim(nearest);
        if cut_off {
            cliff(&mut sim, 13, Ground::Cliff);
        }
        for _ in 0..400 {
            sim.step(&[]);
            let (u, tick) = (&sim.units[0], sim.tick());
            println!("{label},{tick},{},{}", u.x.raw(), u.y.raw());
            if sim.credits() == 500 {
                return tick;
            }
        }
        panic!("{label} never delivered");
    };
    let before = paid("first built", false, false);
    let after = paid("nearest", true, false);
    let cut_off = paid("nearest is cut off", true, true);
    println!("paid on ticks {before}, {after} and {cut_off}");
    assert!(after < before);
    // Finding out that there is no way costs a tick or two.
    assert!((before..=before + 2).contains(&cut_off));
}

#[test]
fn ore_purifiers_follow_ownership_and_available_buildings_at_unload() {
    let mut sim = Sim::new(42);
    sim.set_terrain(TerrainGrid::new(0, 0, 20, 12));
    let kinds = ["REFINERY".into(), "PURIFIER".into(), "ENGINEER".into()];
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[General]\nPurifierBonus=25%\n[BuildingTypes]\n0=REFINERY\n1=PURIFIER\n\
             [REFINERY]\nRefinery=yes\n[PURIFIER]\nOrePurifier=yes\nCapturable=yes\n\
             [InfantryTypes]\n0=ENGINEER\n[ENGINEER]\nEngineer=yes",
        ),
        &Default::default(),
    );
    let without_purifiers = sim.state_hash();
    let setup = sim.setup_fingerprint_bytes().unwrap();
    sim.configure_ore_purifiers(&kinds, &rules);
    assert_ne!(sim.state_hash(), without_purifiers);
    assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
    sim.configure_engineers(&kinds, &rules);
    let purifier = |x, owner| Command::PlaceBuilding {
        kind: 1,
        x,
        y: 8,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: -50,
        owner,
        role: Role::Combat,
    };
    sim.step(&[
        refinery_cmd(1, 2, 2, 2, OWNER_PLAYER),
        refinery_cmd(10, 2, 2, 2, OWNER_ENEMY),
        purifier(3, OWNER_PLAYER),
        purifier(5, OWNER_PLAYER),
        purifier(7, OWNER_ENEMY),
        purifier(9, OWNER_NEUTRAL),
    ]);
    assert!(sim.low_power());
    let first = sim.buildings()[2].id;
    let second = sim.buildings()[3].id;
    let enemy = sim.buildings()[4].id;
    let player_miner = spawn_harvester(&mut sim, (3, 2), OWNER_PLAYER, false);
    let enemy_miner = spawn_harvester(&mut sim, (12, 2), OWNER_ENEMY, false);
    let deliver = |sim: &mut Sim, id, commands: &[Command], expected| {
        sim.drain_events();
        let miner = sim.units.iter_mut().find(|u| u.id == id).unwrap();
        miner.cargo = 500;
        miner.bails = HARVESTER_CAPACITY;
        miner.harvest = Harvest::Unloading(0);
        let owner = miner.owner;
        let before = sim.credits_of(owner);
        let mut restored = reload(sim);
        sim.step(commands);
        restored.step(commands);
        assert_eq!(restored.state_hash(), sim.state_hash());
        let events = sim.drain_events();
        assert_eq!(restored.drain_events(), events);
        assert!(
            events.contains(&Event::Unloaded {
                id,
                value: expected,
                total: before + expected,
            }),
            "expected {expected} credits for owner {owner}, got {events:?}"
        );
        assert_eq!(sim.credits_of(owner), before + expected);
        let miner = sim.units.iter().find(|u| u.id == id).unwrap();
        assert_eq!((miner.cargo, miner.bails), (0, 0));
        eprintln!("owner {owner} received {expected} credits for 500 cargo");
    };
    deliver(&mut sim, player_miner, &[], 750);
    deliver(&mut sim, enemy_miner, &[], 625);

    let engineer = sim.spawn_owned(
        2,
        &UnitSpec {
            loco: Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        },
        (7, 7),
        OWNER_PLAYER,
    );
    sim.step(&[Command::Engineer {
        id: engineer,
        building: enemy,
        action: crate::engineer::EngineerAction::Capture,
    }]);
    assert_eq!(sim.buildings()[4].owner, OWNER_PLAYER);
    eprintln!("engineer captured the enemy purifier");
    deliver(&mut sim, player_miner, &[], 875);
    deliver(&mut sim, enemy_miner, &[], 500);

    eprintln!("destroyed a player purifier on the payout tick");
    deliver(
        &mut sim,
        player_miner,
        &[Command::Destroy { id: first }],
        750,
    );
    eprintln!("sold a player purifier on the payout tick");
    deliver(
        &mut sim,
        player_miner,
        &[Command::Sell {
            id: second,
            cost: 0,
            percent: yr_rules::Decimal::ZERO,
        }],
        625,
    );
    deliver(
        &mut sim,
        player_miner,
        &[Command::Destroy { id: enemy }],
        500,
    );
}
