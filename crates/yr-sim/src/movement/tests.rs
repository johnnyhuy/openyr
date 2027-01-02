use super::*;
use crate::{terrain::Ground, Command};

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn drive(x: i32, y: i32) -> Command {
    Command::Move {
        id: 1,
        x: centre(x),
        y: centre(y),
    }
}

fn spawn(loco: Loco, speed: i32) -> Command {
    Command::Spawn {
        kind: 1,
        x: centre(3),
        y: centre(5),
        loco,
        speed: Fix::from_raw(speed),
        hp: 100,
        armor: 0,
        weapon: None,
    }
}

fn setup(grid: bool, heading: u8, speed: i32) -> Sim {
    let mut sim = Sim::new(42);
    if grid {
        sim.set_terrain(TerrainGrid::new(0, 0, 14, 12));
    }
    sim.set_vehicle_turn_rates(Some(vec![0, 5]));
    sim.step(&[
        spawn(Loco::Track, speed),
        Command::SetMapUnitFacing {
            id: 1,
            facing: heading,
        },
    ]);
    sim
}

fn pose(sim: &Sim) -> (u8, i32, i32) {
    let u = &sim.units()[0];
    (u.facing, (u.x - centre(3)).raw(), (u.y - centre(5)).raw())
}

#[test]
fn reversal_takes_the_same_ticks_on_a_route_and_in_open_space() {
    let mut route = setup(true, 128, 179);
    let mut direct = setup(false, 128, 179);
    let mut previous = route.clone();
    previous.set_vehicle_turn_rates(None);
    let mut resumed = None::<Sim>;
    for tick in 0..=36 {
        if tick > 0 {
            let orders = [drive(3, 1)];
            let commands = if tick == 1 { &orders[..] } else { &[] };
            for sim in [&mut route, &mut direct, &mut previous] {
                sim.step(commands);
            }
            if let Some(copy) = &mut resumed {
                copy.step(commands);
                assert_eq!(copy.state_hash(), route.state_hash());
            }
        }
        if tick == 12 {
            resumed = Some(Sim::from_save_bytes(&route.save_bytes().unwrap()).unwrap());
        }
        let (old, _, old_y) = pose(&previous);
        let (heading, _, y) = pose(&route);
        println!("TURN {tick} {old} {old_y} {heading} {y}");
        assert_eq!(pose(&direct), pose(&route));
        if tick < 26 {
            assert_eq!(pose(&route), (128 + tick as u8 * 5, 0, 0));
        } else {
            assert_eq!(pose(&route), (0, 0, -((tick - 25) * 179).min(1024)));
        }
        if tick == 1 {
            assert_eq!(pose(&previous), (0, 0, -179));
        }
    }
    assert!(route.units()[0].target.is_none());
    assert_eq!(
        resumed.unwrap().save_bytes().unwrap(),
        route.save_bytes().unwrap()
    );
}

#[test]
fn turns_cross_zero_in_both_directions_and_stop_at_the_target() {
    for (start, dest, next) in [(254, drive(9, 5), 3), (2, drive(1, 5), 253)] {
        let mut sim = setup(true, start, 48);
        sim.step(&[dest]);
        assert_eq!(pose(&sim), (next, 0, 0));
        sim.step(&[drive(3, 1)]);
        assert_eq!(pose(&sim), (0, 0, -48));
    }
}

#[test]
fn redirect_replaces_old_waypoints_and_stop_holds_the_partial_turn() {
    let mut sim = setup(true, 128, 179);
    sim.step(&[drive(9, 5)]);
    assert_eq!(pose(&sim), (123, 0, 0));
    sim.step(&[drive(1, 5)]);
    assert_eq!(pose(&sim), (128, 0, 0));
    assert_eq!(sim.units()[0].path.front(), Some(&(2, 5)));
    sim.step(&[Command::Stop { id: 1 }]);
    sim.step(&[]);
    assert_eq!(pose(&sim), (128, 0, 0));
    assert!(sim.units()[0].path.is_empty());
    sim.step(&[drive(3, 9)]);
    sim.step(&[drive(3, 9)]);
    assert_eq!(pose(&sim), (128, 0, 358));
}

#[test]
fn final_offsets_respect_one_budget_even_in_the_current_cell() {
    for offset in [0, 100, 156, 356, 640] {
        let mut sim = setup(true, 64, 97);
        let target = centre(3) + Fix::from_raw(offset);
        sim.step(&[Command::Move {
            id: 1,
            x: target,
            y: centre(5),
        }]);
        for tick in 1..=8 {
            let travelled = (tick * 97).min(offset);
            assert_eq!(pose(&sim), (64, travelled, 0));
            assert_eq!(sim.units()[0].target.is_none(), travelled == offset);
            sim.step(&[]);
        }
    }
}

#[test]
fn straight_routes_preserve_speed_and_check_each_cell() {
    for speed in [153, 179, 512] {
        let mut sim = setup(true, 64, speed);
        sim.step(&[drive(12, 5)]);
        for tick in 1..=4 {
            assert_eq!(pose(&sim), (64, tick * speed, 0));
            sim.step(&[]);
        }
    }
    let mut sim = setup(true, 64, 512);
    sim.terrain.as_mut().unwrap().cell_mut(4, 5).unwrap().ground = Ground::Rough;
    sim.step(&[drive(5, 5)]);
    assert_eq!(pose(&sim), (64, 256 + 153, 0));

    let mut sim = setup(true, 64, 768);
    sim.step(&[spawn(Loco::Track, 0)]);
    sim.units[1].x = centre(5);
    sim.step(&[drive(8, 5)]);
    assert_eq!(pose(&sim), (64, 256, 0));
    assert_eq!(sim.units()[0].blocked, 1);
    sim.step(&[drive(8, 5)]);
    assert_eq!(sim.units()[0].blocked, 2);
    sim.step(&[drive(1, 5)]);
    assert_eq!(sim.units()[0].blocked, 0);
}

#[test]
fn a_bend_cannot_spend_a_second_turn_in_the_same_tick() {
    let mut sim = setup(true, 61, 512);
    sim.units[0].path = [(4, 5), (4, 4)].into();
    sim.units[0].target = Some((centre(4), centre(4)));
    sim.step(&[]);
    assert_eq!(pose(&sim), (64, 256, 0));
    sim.step(&[]);
    assert_eq!(pose(&sim), (59, 256, 0));
}

#[test]
fn instant_kinds_and_other_locomotors_keep_their_heading_behaviour() {
    for (loco, rates) in [
        (Loco::Foot, vec![0, 5]),
        (Loco::Fly, vec![0, 5]),
        (Loco::Track, vec![0, 0]),
        (Loco::Track, vec![]),
    ] {
        let mut sim = Sim::new(42);
        sim.set_vehicle_turn_rates(Some(rates));
        sim.step(&[spawn(loco, 48), drive(8, 5)]);
        assert_eq!(pose(&sim), (64, 48, 0));
    }
}

#[test]
fn rates_affect_hashes_and_malformed_tables_are_rejected() {
    let mut sim = setup(true, 64, 179);
    let original = sim.state_hash();
    let bytes = sim.save_bytes().unwrap();
    sim.set_vehicle_turn_rates(Some(vec![0, 6]));
    assert_ne!(sim.state_hash(), original);
    sim.set_vehicle_turn_rates(None);
    assert_ne!(sim.state_hash(), original);
    let mut json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
    json["vehicle_turn_rates"] = serde_json::json!(vec![1; usize::from(u16::MAX) + 2]);
    let mut hostile = bytes[..12].to_vec();
    hostile.extend(serde_json::to_vec(&json).unwrap());
    assert!(Sim::from_save_bytes(&hostile)
        .unwrap_err()
        .to_string()
        .contains("invalid vehicle turn rates"));
    json["vehicle_turn_rates"] = serde_json::json!({"rates": vec![1; usize::from(u16::MAX) + 2]});
    let mut oversized = bytes[..12].to_vec();
    oversized.extend(serde_json::to_vec(&json).unwrap());
    assert!(Sim::from_save_bytes(&oversized).is_err());
    let mut legacy = Sim::new_with_legacy_kernels(42);
    legacy.set_vehicle_turn_rates(Some(vec![5]));
    assert!(legacy.save_bytes().is_err());
}

#[test]
fn field_reversal_separates_turn_time_from_straight_travel() {
    // Five diagonal grid steps project to 300 horizontal pixels.
    for calibrated in [false, true] {
        let mut sim = setup(true, 160, 179);
        if calibrated {
            sim.set_calibrated_vehicle_timing(vec![0, 5]);
        }
        let mut first = None;
        let mut arrival = None;
        let order = [drive(8, 0)];
        for tick in 1..=40 {
            sim.step(if tick == 1 { &order } else { &[] });
            let u = &sim.units()[0];
            if u.x != centre(3) {
                first.get_or_insert(tick);
            }
            println!(
                "DRIVE calibrated={calibrated} tick={tick} heading={} x={} y={}",
                u.facing,
                u.x.raw(),
                u.y.raw()
            );
            if u.target.is_none() {
                assert_eq!((u.x, u.y), (centre(8), centre(0)));
                arrival = Some(tick);
                break;
            }
            if tick == 4 {
                let saved = sim.save_bytes().unwrap();
                sim = Sim::from_save_bytes(&saved).unwrap();
                assert_eq!(sim.calibrated_vehicle_timing(), calibrated);
            }
        }
        let timings = (first.unwrap(), arrival.unwrap());
        println!(
            "FIELD calibrated={calibrated} first={} arrival={}",
            timings.0, timings.1
        );
        assert_eq!(timings, if calibrated { (8, 24) } else { (26, 36) });
    }
}

#[test]
fn field_speed_preserves_real_time_travel_across_a_mid_turn_save() {
    let mut sim = setup(true, 160, 179);
    let mut old = sim.clone();
    old.set_calibrated_vehicle_timing(vec![0, 5]);
    sim.set_field_timing(vec![0, 5]);
    assert_ne!(sim.state_hash(), old.state_hash());
    let order = [drive(8, 0)];
    let mut first = None;
    let mut resumed = None::<Sim>;
    for tick in 1..=100 {
        sim.step(if tick == 1 { &order } else { &[] });
        if let Some(copy) = &mut resumed {
            copy.step(&[]);
            assert_eq!(copy.state_hash(), sim.state_hash());
        }
        if tick == 14 {
            resumed = Some(Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap());
        }
        let u = &sim.units()[0];
        if u.x != centre(3) {
            first.get_or_insert(tick);
        }
        if u.target.is_none() {
            assert_eq!((u.x, u.y), (centre(8), centre(0)));
            println!("First movement at step {first:?}, arrival at step {tick}");
            assert_eq!(first, Some(32));
            // The first step already spends 20 units on each axis.
            assert_eq!(tick, 32 + 5 * 256 / 20 - 1);
            return;
        }
    }
    panic!("vehicle did not arrive");
}

#[test]
fn measured_steering_keeps_other_rates_and_exits_unchanged() {
    let mut sim = setup(true, 160, 179);
    for rate in 0..=u8::MAX {
        sim.set_field_timing(vec![5, rate]);
        let (turn, stride) = sim.drive_step(0);
        sim.enable_measured_steering();
        assert!(sim.uses_measured_steering());
        let expected = if rate == 5 { 5 } else { turn };
        assert_eq!(sim.drive_step(0), (expected, stride), "ROT {rate}");
        assert_eq!(sim.exit_motion(0), (turn, stride));
    }
}

#[test]
fn steering_keeps_the_turn_in_progress_across_a_save() {
    for (heading, ticks) in [(160, 26), (96, 13), (224, 13), (34, 1), (32, 1)] {
        let mut sim = setup(true, heading, 179);
        sim.set_field_timing(vec![0, 5]);
        let old = sim.save_bytes().unwrap();
        let old_hash = sim.state_hash();
        sim.enable_measured_steering();
        assert_ne!(old_hash, sim.state_hash());
        let legacy = Sim::from_save_bytes(&old).unwrap();
        assert_eq!(legacy.save_bytes().unwrap(), old);
        assert_eq!(legacy.state_hash(), old_hash);
        assert_eq!(legacy.drive_step(0).0, 4);
        sim.step(&[drive(8, 0)]);
        let mut resumed = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for tick in 1..=ticks + 63 {
            if tick > 1 {
                sim.step(&[]);
                resumed.step(&[]);
            }
            assert_eq!(sim.state_hash(), resumed.state_hash());
            let (facing, x, y) = pose(&sim);
            let distance = (tick + 1 - ticks).max(0) * 20;
            assert_eq!((x, y), (distance, -distance), "from {heading}, tick {tick}");
            assert_eq!(facing == 32, tick >= ticks);
        }
    }
}

#[test]
fn field_timing_keeps_unmeasured_speeds_moving_without_adding_a_turn() {
    for (speed, expected) in [(0, 0), (1, 1), (102, 26), (179, 45)] {
        for (loco, rate) in [(Loco::Foot, 5), (Loco::Track, 0)] {
            let mut sim = Sim::new(42);
            sim.set_field_timing(vec![0, rate]);
            sim.step(&[spawn(loco, speed)]);
            assert_eq!(sim.drive_step(0), (0, Fix::from_raw(expected)));
        }
    }
}

mod land;
mod occupancy;

#[test]
fn enclosed_ground_accepts_moves_and_stops_at_the_outer_edge_across_reload() {
    use crate::{PlayerSight, Role, OWNER_NEUTRAL, OWNER_PLAYER};
    for gap in [false, true] {
        for attack in [false, true] {
            let mut sim = setup(true, 64, 133);
            sim.step(&[Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            }]);
            // Leave the direct path blocked in both layouts. The open layout
            // has a detour around the corner to the top side of the enclosure.
            for x in [6, 8, 10, 12] {
                for y in [2, 4, 6, 8] {
                    if (x != 6 && x != 12 && y != 2 && y != 8) || (gap && (x, y) == (8, 2)) {
                        continue;
                    }
                    sim.step(&[Command::PlaceBuilding {
                        kind: 0,
                        x,
                        y,
                        w: 2,
                        h: 2,
                        hp: 100,
                        armor: 0,
                        power: 0,
                        owner: OWNER_NEUTRAL,
                        role: Role::Combat,
                    }]);
                }
            }
            let goal = (10, 5);
            let order = if attack {
                Command::AttackMove {
                    id: 1,
                    x: centre(10),
                    y: centre(5),
                }
            } else {
                drive(10, 5)
            };
            for sight in [1, 20] {
                sim.enable_exploration(vec![sight; 2]);
                assert!(sim.player_routes(PlayerSight::Current).can_move_to(
                    1,
                    centre(10),
                    centre(5)
                ));
            }
            sim.step(&[order]);
            let stop = if gap { goal } else { (5, 5) };
            assert_eq!(sim.units[0].path.back(), Some(&stop));
            let mut resumed = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            for _ in 0..240 {
                sim.step(&[]);
                resumed.step(&[]);
                assert_eq!(sim.state_hash(), resumed.state_hash());
                let (x, y) = crate::garrison::cell(&sim.units[0]);
                assert!(sim.terrain().unwrap().passable(Loco::Track, x, y));
            }
            let u = &sim.units[0];
            assert_eq!(crate::garrison::cell(u), stop);
            assert!(u.path.is_empty() && u.target.is_none() && u.guard.is_none());
            assert_eq!(sim.save_bytes().unwrap(), resumed.save_bytes().unwrap());
        }
    }
}

#[test]
fn a_diagonal_approach_cannot_clip_a_building_corner() {
    let mut sim = setup(true, 64, 133);
    sim.units[0].owner = crate::OWNER_PLAYER;
    let grid = sim.terrain.as_mut().unwrap();
    grid.set_building(4, 5, 1, 1, true);
    let unit = &mut sim.units[0];
    assert_eq!(
        unit.approach_obstruction(grid, unit.loco.into(), (3, 5), (5, 7)),
        None
    );
    assert!(unit.path.is_empty());
}

#[test]
fn field_stop_finishes_the_turn_but_never_travels() {
    for grid in [true, false] {
        let mut sim = setup(grid, 192, 179);
        sim.set_field_timing(vec![0, 5]);
        sim.step(&[drive(9, 5)]);
        for n in 2..=37 {
            let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            let stop = [Command::Stop { id: 1 }];
            let commands = if matches!(n, 7 | 14) { &stop[..] } else { &[] };
            sim.step(commands);
            copy.step(commands);
            assert_eq!(pose(&sim), ((192 + 4 * n.min(32)) as u8, 0, 0));
            assert_eq!(sim.state_hash(), copy.state_hash());
            if n >= 7 {
                assert!(sim.units[0].target.is_none() && sim.units[0].path.is_empty());
            }
        }
    }
}

#[test]
fn field_redirect_waits_for_the_first_heading_before_turning_back() {
    for grid in [false, true] {
        let mut sim = setup(grid, 192, 179);
        sim.set_field_timing(vec![0, 5]);
        for n in 1..=64 {
            let orders = match n {
                1 => vec![drive(9, 5)],
                8 => vec![drive(1, 5)],
                _ => vec![],
            };
            sim.step(&orders);
            if n == 15 {
                sim = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
            }
            assert_eq!(
                pose(&sim),
                ((192 + n * 4) as u8, if n == 64 { -29 } else { 0 }, 0)
            );
        }
    }
}

#[test]
fn field_stop_keeps_the_waypoint_heading_and_validates_saved_steering() {
    let mut sim = setup(true, 0, 179);
    sim.set_field_timing(vec![0, 5]);
    sim.units[0].path = [(4, 5), (4, 4)].into();
    sim.units[0].target = Some((centre(4), centre(4)));
    sim.step(&[]);
    sim.step(&[Command::Stop { id: 1 }]);
    assert_eq!(pose(&sim), (8, 0, 0));
    let mut idle = sim.clone();
    idle.units[0].drive_turn = None;
    assert_ne!(idle.state_hash(), sim.state_hash());
    let old = idle.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&old).contains("drive_turn"));
    let mut restored = Sim::from_save_bytes(&old).unwrap();
    restored.step(&[]);
    assert_eq!(pose(&restored), (8, 0, 0));

    for heading in [0, 8, 64] {
        let mut invalid = sim.clone();
        invalid.units[0].drive_turn = Some(heading);
        match heading {
            0 => invalid.units[0].loco = Loco::Foot,
            64 => invalid.set_field_timing(vec![0, 0]),
            _ => {}
        }
        assert!(invalid.save_bytes().is_err());
    }
    for _ in 0..18 {
        sim.step(&[]);
    }
    assert_eq!(pose(&sim), (64, 0, 0));
    assert!(!sim.units[0].steering());
    sim.step(&[drive(4, 4), Command::Stop { id: 1 }]);
    assert_eq!(pose(&sim), (64, 0, 0));
}

#[test]
fn turret_profile_and_bearing_are_validated_and_follow_the_save() {
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(
            "[VehicleTypes]\n0=MOUNT\n1=SPINNER\n[InfantryTypes]\n0=WALKER\n\
         [MOUNT]\nTurret=yes\n[SPINNER]\nTurret=yes\nTurretSpins=yes\n[WALKER]\nTurret=yes\n",
        ),
        &Default::default(),
    );
    let mut sim = setup(false, 0, 120);
    sim.set_field_timing(vec![5; 3]);
    let plain = sim.save_bytes().unwrap();
    let old = Sim::from_save_bytes(&plain).unwrap();
    assert_eq!(old.save_bytes().unwrap(), plain);
    assert!(!old.has_turret(&old.units[0]));
    sim.configure_turrets(&["SPINNER".into(), "MOUNT".into(), "WALKER".into()], &rules);
    assert_eq!(sim.turret_kinds(), Some(&BTreeSet::from([1])));
    assert_ne!(old.state_hash(), sim.state_hash());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        sim.setup_fingerprint_bytes().unwrap()
    );
    let idle = sim.state_hash();
    sim.units[0].aim_turret(Fix::ONE, Fix::ZERO);
    assert_ne!(sim.state_hash(), idle);
    let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    assert_eq!(copy.state_hash(), sim.state_hash());
    assert_eq!(copy.units[0].weapon_facing(), 64);
    copy.step(&[drive(3, 2)]);
    assert_eq!(copy.units[0].weapon_facing(), 0);
    assert!(copy.units[0].y < centre(5));
    sim.units[0].loco = Loco::Foot;
    assert!(sim.save_bytes().is_err());
    sim.units[0].loco = Loco::Track;
    sim.units[0].turret_aim = Some(0);
    assert!(sim.save_bytes().is_err());
    sim.units[0].turret_aim = None;
    if let Some(VehicleTiming::Field { turret_kinds, .. }) = &mut sim.vehicle_turn_rates {
        turret_kinds.insert(3);
    }
    assert!(sim.save_bytes().is_err());
}

fn approaching_centre(grid: bool, destination: i32) -> Sim {
    let mut sim = setup(grid, 64, 102);
    sim.set_field_timing(vec![0, 5]);
    sim.step(&[drive(9, 5)]);
    assert_eq!(pose(&sim), (64, 16, 0));
    sim.step(&[drive(3, destination)]);
    while sim.tick() < 35 {
        sim.step(&[]);
    }
    assert_eq!(pose(&sim), (131, 1, 255));
    sim
}

#[test]
fn redirected_drive_finishes_the_same_stride_after_reload() {
    for grid in [false, true] {
        let mut sim = approaching_centre(grid, 6);
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for tick in 36..=44 {
            sim.step(&[]);
            copy.step(&[]);
            assert_eq!(sim.state_hash(), copy.state_hash());
            assert_eq!(pose(&sim), (131, 0, 256), "grid={grid} tick={tick}");
            assert!(sim.units()[0].target.is_none());
            assert!(sim.units()[0].drive_leg.is_none());
            assert!(!sim.units()[0].steering());
        }
    }
}

#[test]
fn only_an_uninterrupted_approach_keeps_its_heading() {
    for grid in [false, true] {
        let mut sim = approaching_centre(grid, 6);
        let mut repeated = sim.clone();
        repeated.step(&[drive(3, 6)]);
        assert_eq!(pose(&repeated), (131, 0, 256));
        let mut changed = sim.clone();
        changed.step(&[drive(4, 6)]);
        assert_eq!(pose(&changed), (127, 1, 255));
        assert!(changed.units()[0].steering());

        // The same tiny displacement needs a real turn from a fresh start.
        sim.step(&[Command::Stop { id: 1 }]);
        assert_eq!(pose(&sim), (131, 1, 255));
        sim.step(&[drive(3, 6)]);
        assert_eq!(pose(&sim), (135, 1, 255));
        assert!(sim.units()[0].steering());
    }

    let mut next = approaching_centre(true, 7);
    next.step(&[]);
    assert_eq!(pose(&next), (131, 0, 256));
    next.step(&[]);
    assert_eq!(pose(&next), (128, 0, 272));
}

#[test]
fn saved_course_is_bound_to_the_active_waypoint() {
    let sim = approaching_centre(true, 7);
    let mut old = sim.clone();
    old.units[0].drive_leg = None;
    assert_ne!(old.state_hash(), sim.state_hash());
    assert_eq!(
        old.setup_fingerprint_bytes().unwrap(),
        sim.setup_fingerprint_bytes().unwrap()
    );
    for valid in [sim.clone(), old] {
        let bytes = valid.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().state_hash(),
            valid.state_hash()
        );
    }
    for bad in 0..7 {
        let mut invalid = sim.clone();
        match bad {
            0 => invalid.units[0].drive_leg = Some((centre(6), centre(8))),
            1 => invalid.units[0].drive_turn = Some(160),
            2 => invalid.units[0].target = None,
            3 => invalid.units[0].facing = 32,
            4 => invalid.units[0].guard = Some((centre(4), centre(6))),
            5 => invalid.units[0].attack = Some(2),
            _ => invalid.set_field_timing(vec![0, 0]),
        }
        assert!(invalid.save_bytes().is_err());
    }
}

#[test]
fn off_axis_steps_keep_the_approach_heading_in_each_quadrant() {
    for grid in [false, true] {
        for (speed, offset, heading, steps) in [(102, 16, 131u8, 18), (179, 5, 129u8, 10)] {
            let (mut dx, mut dy) = (-offset, 256);
            for quadrant in 0..4 {
                let facing = heading.wrapping_add(quadrant * 64);
                let mut sim = setup(grid, facing, speed);
                sim.set_field_timing(vec![0, 5]);
                let order = Command::Move {
                    id: 1,
                    x: centre(3) + Fix::from_raw(dx),
                    y: centre(5) + Fix::from_raw(dy),
                };
                for step in 1..=steps {
                    let before = pose(&sim);
                    sim.step(if step == 1 {
                        std::slice::from_ref(&order)
                    } else {
                        &[]
                    });
                    assert_ne!(pose(&sim), before);
                    assert_eq!(pose(&sim).0, facing);
                    assert_eq!(sim.units[0].target.is_none(), step == steps);
                }
                assert_eq!(pose(&sim), (facing, dx, dy));
                (dx, dy) = (-dy, dx);
            }
        }
    }
}

fn advance(x: i32, y: i32) -> Command {
    Command::AttackMove {
        id: 1,
        x: centre(x),
        y: centre(y),
    }
}

#[test]
fn attack_move_keeps_course_until_a_redirect_or_contact() {
    for grid in [false, true] {
        let mut sim = setup(grid, 64, 102);
        sim.set_field_timing(vec![0, 5]);
        sim.units[0].owner = crate::OWNER_PLAYER;
        sim.units[0].weapon = Some(crate::WeaponSpec {
            source: None,
            damage: 5,
            rof_ticks: 10,
            range: Fix::from_int(4),
            projectile_speed: Fix::ZERO,
            verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
        });
        sim.step(&[drive(9, 5)]);
        let mut control = sim.clone();
        sim.step(&[advance(3, 6)]);
        control.step(&[drive(3, 6)]);
        let mut stopped = sim.clone();
        stopped.step(&[Command::Stop { id: 1 }]);
        assert_eq!(pose(&stopped), pose(&sim));
        assert!(stopped.units[0].target.is_none());
        while sim.tick() < 35 {
            assert_eq!(pose(&sim), pose(&control), "tick {}", sim.tick());
            sim.step(&[]);
            control.step(&[]);
        }
        assert_eq!(pose(&sim), (131, 1, 255));
        let bytes = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&bytes).unwrap();
        let mut repeated = sim.clone();
        let mut changed = sim.clone();
        let mut contact = sim.clone();
        let repeat = [advance(3, 6)];

        for tick in 36..=44 {
            sim.step(&[]);
            restored.step(&[]);
            repeated.step(if tick == 36 { &repeat } else { &[] });
            control.step(&[]);
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(pose(&sim), pose(&control), "grid={grid} tick={tick}");
            assert_eq!(pose(&repeated), pose(&control), "reissued at tick 36");
            assert!(sim.units[0].target.is_none());
        }

        changed.step(&[advance(4, 6)]);
        assert_eq!(pose(&changed), (127, 1, 255));
        assert!(changed.units[0].drive_leg.is_none());

        // Acquiring a target on the last step must still stop the hull.
        contact.step(&[
            Command::Spawn {
                kind: 0,
                x: centre(5),
                y: centre(6),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: 2,
                owner: crate::OWNER_ENEMY,
            },
        ]);
        let u = &contact.units[0];
        assert_eq!(
            (u.attack, u.shots, u.target, u.drive_leg),
            (Some(2), 1, None, None)
        );
        assert_eq!(
            (u.x, u.y),
            (centre(3) + Fix::from_raw(1), centre(6) - Fix::from_raw(1))
        );
        assert_eq!(contact.units[1].hp, 95);
        contact.save_bytes().unwrap();
    }
}

fn chase() -> Sim {
    let mut sim = setup(true, 64, 102);
    sim.set_field_timing(vec![0, 5]);
    sim.units[0].owner = crate::OWNER_PLAYER;
    sim.units[0].weapon = Some(crate::WeaponSpec {
        source: None,
        damage: 5,
        rof_ticks: 240,
        range: Fix::from_int(2),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
    });
    sim.step(&[
        drive(9, 5),
        Command::Spawn {
            kind: 0,
            x: centre(3),
            y: centre(9),
            loco: Loco::Track,
            speed: Fix::from_raw(1024),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 2,
            owner: crate::OWNER_PLAYER,
        },
    ]);
    sim
}

const ATTACK: Command = Command::Attack { id: 1, target: 2 };

#[test]
fn pursuit_crosses_the_same_waypoint_as_move_until_we_reach_range() {
    let mut sim = chase();
    let mut control = sim.clone();
    let orders = [drive(3, 7)];
    let mut first_gap = None;
    let mut fired = None;
    for tick in 3..=72 {
        sim.step(if tick == 3 { &[ATTACK] } else { &[] });
        control.step(if tick == 3 { &orders } else { &[] });
        if sim.units[0].shots > 0 {
            fired.get_or_insert(tick);
        }
        if pose(&sim) != pose(&control) {
            first_gap.get_or_insert((tick, pose(&sim), pose(&control)));
        }
        if (33..=54).contains(&tick) || fired == Some(tick) {
            println!(
                "tick {tick} pursuit {:?} move {:?} hp {}",
                pose(&sim),
                pose(&control),
                sim.units[1].hp
            );
        }
    }
    assert_eq!((first_gap, fired), (None, Some(52)));
    assert_eq!(sim.units[1].hp, 95);
}

fn approaching_on_attack() -> Sim {
    let mut sim = chase();
    sim.step(&[ATTACK]);
    while sim.tick() < 35 {
        sim.step(&[]);
    }
    assert_eq!(pose(&sim), (131, 1, 255));
    sim
}

#[test]
fn losing_the_attack_target_releases_the_pursuit_waypoint() {
    let mut sim = approaching_on_attack();
    let mut destroyed = sim.clone();
    sim.step(&[Command::Remove { id: 2 }]);
    let gun = &sim.units[0];
    assert_eq!((gun.attack, gun.target, gun.drive_leg), (None, None, None));
    assert_eq!(pose(&sim), (131, 1, 255));
    assert!(gun.path.is_empty());
    sim.save_bytes().unwrap();

    destroyed.units[1].hp = 0;
    destroyed.reap_dead();
    assert!(destroyed.units[0].drive_leg.is_none());
    destroyed.save_bytes().unwrap();
}

#[test]
fn pursuit_holds_only_the_current_waypoint_across_reload_and_repeated_orders() {
    let mut sim = approaching_on_attack();
    let bytes = sim.save_bytes().unwrap();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    let mut repeated = sim.clone();
    let mut redirected = sim.clone();
    let mut stopped = sim.clone();
    let mut blocked = sim.clone();
    let mut moving = sim.clone();
    let mut contact = sim.clone();
    for tick in 36..=54 {
        sim.step(&[]);
        repeated.step(&[ATTACK]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        assert_eq!(sim.state_hash(), repeated.state_hash());
        assert_eq!(sim.units[1].hp, if tick < 52 { 100 } else { 95 });
    }

    stopped.step(&[Command::Stop { id: 1 }]);
    assert_eq!(pose(&stopped), (131, 1, 255));
    assert!(stopped.units[0].target.is_none());
    assert!(stopped.units[0].drive_leg.is_none());
    redirected.step(&[drive(8, 6)]);
    assert_eq!(pose(&redirected), (127, 1, 255));

    // A waiting vehicle cannot carry the leg through an occupied cell.
    blocked.step(&[Command::Spawn {
        kind: 0,
        x: centre(3),
        y: centre(6),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    assert_eq!(pose(&blocked), (131, 1, 255));
    assert_eq!(blocked.units[0].blocked, 1);
    assert!(blocked.units[0].drive_leg.is_none());

    // The target crossed into a new column since the last acquisition.
    moving.units[1].x = centre(10);
    moving.step(&[]);
    assert_eq!(pose(&moving), (127, 1, 255));
    assert_ne!(moving.units[0].path.front(), Some(&(3, 6)));

    contact.units[1].y = centre(7);
    contact.step(&[]);
    assert_eq!(pose(&contact), (128, 1, 255));
    assert_eq!(contact.units[0].shots, 1);
    assert!(contact.units[0].drive_leg.is_none());
    contact.save_bytes().unwrap();
}

#[test]
fn a_guard_can_resume_or_reacquire_when_a_target_leaves_the_field() {
    let mut guard = approaching_on_attack();
    let dest = (centre(8), centre(6));
    guard.units[0].guard = Some(dest);
    let mut replacement = guard.clone();
    guard.step(&[Command::Remove { id: 2 }]);
    assert_eq!(
        (guard.units[0].target, guard.units[0].attack),
        (Some(dest), None)
    );
    assert_eq!(pose(&guard), (127, 1, 255));
    guard.save_bytes().unwrap();
    replacement.step(&[
        Command::Remove { id: 2 },
        Command::Spawn {
            kind: 0,
            x: centre(4),
            y: centre(6),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: 3,
            owner: crate::OWNER_ENEMY,
        },
    ]);
    assert_eq!(
        (replacement.units[0].attack, replacement.units[0].shots),
        (Some(3), 1)
    );
    assert_eq!(replacement.units[1].hp, 95);
    assert!(replacement.units[0].drive_leg.is_none());
    replacement.save_bytes().unwrap();
}

#[test]
fn a_target_moving_into_range_during_the_step_releases_the_course_at_fire() {
    let mut sim = chase();
    sim.step(&[ATTACK]);
    while sim.tick() < 34 {
        sim.step(&[]);
    }
    // Both vehicles move. The target arrives just inside the two-cell range.
    sim.units[1].speed = Fix::from_raw(1032);
    sim.step(&[Command::Move {
        id: 2,
        x: centre(3),
        y: centre(7),
    }]);
    let gun = &sim.units[0];
    assert_eq!(pose(&sim), (128, 1, 255));
    assert_eq!((sim.units[1].y - gun.y).raw(), 511);
    assert_eq!((gun.shots, gun.drive_leg, sim.units[1].hp), (1, None, 95));
    sim.save_bytes().unwrap();
}

mod detour;
