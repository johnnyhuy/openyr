use super::*;
use crate::path;
use yr_rules::{Decimal, LandRules};

fn course(ground: Ground, rules: &LandRules) -> Sim {
    let mut sim = setup(true, 64, 160);
    sim.set_field_timing(vec![0, 5]);
    let grid = sim.terrain.as_mut().unwrap();
    for y in 0..12 {
        for x in 0..14 {
            grid.cell_mut(x, y).unwrap().ground = ground;
        }
    }
    grid.configure_land(rules);
    sim
}

#[test]
fn flat_crossings_share_one_pace_and_resume_mid_route() {
    let cross = |mut sim: Sim| {
        sim.step(&[drive(10, 5)]);
        let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        let mut ticks = 1;
        while sim.units()[0].target.is_some() && ticks < 200 {
            sim.step(&[]);
            copy.step(&[]);
            ticks += 1;
            assert_eq!(sim.state_hash(), copy.state_hash());
        }
        assert_eq!(pose(&sim), (64, 7 * 256, 0));
        assert_eq!(sim.save_bytes().unwrap(), copy.save_bytes().unwrap());
        ticks
    };
    let mut rules = LandRules::default();
    for raw in [11, 12, 13, 14] {
        assert_eq!(cross(course(Ground::from_raw(raw), &rules)), 69);
    }
    rules.rough.track = Some(Decimal::HALF);
    assert_eq!(cross(course(Ground::Rough, &rules)), 138);
    rules.rough.track = Decimal::parse("0.001");
    let mut slow = course(Ground::Rough, &rules);
    slow.step(&[drive(10, 5)]);
    for _ in 1..256 {
        slow.step(&[]);
    }
    assert_eq!(pose(&slow), (64, 26, 0));
}

#[test]
fn diagonal_half_rate_keeps_fractional_steps_across_reload() {
    let mut rules = LandRules::default();
    rules.rough.track = Some(Decimal::HALF);
    let mut sim = course(Ground::Rough, &rules);
    sim.units[0].speed = Fix::from_raw(102);
    sim.units[0].facing = 32;
    sim.step(&[drive(7, 1)]);
    let first = pose(&sim);
    assert!(matches!(first, (32, 5, -5) | (32, 6, -6)));
    let mut copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for tick in 2..=200 {
        sim.step(&[]);
        copy.step(&[]);
        assert_eq!(sim.state_hash(), copy.state_hash());
        if tick == 2 {
            assert_eq!(pose(&sim), (32, 11, -11));
        }
        if sim.units()[0].target.is_none() {
            assert!((185..=189).contains(&tick), "arrival tick {tick}");
            break;
        }
    }
    assert_eq!(pose(&sim), (32, 1024, -1024));
}

#[test]
fn route_costs_detour_around_slow_roads_and_reject_zero_rates() {
    let mut rules = LandRules::default();
    let mut sim = course(Ground::Clear, &rules);
    let grid = sim.terrain.as_mut().unwrap();
    for x in 4..10 {
        grid.cell_mut(x, 5).unwrap().ground = if x % 2 == 0 {
            Ground::Paved
        } else {
            Ground::Road
        };
    }
    let route = |g: &TerrainGrid, loco| path::find_path(g, loco, (3, 5), (10, 5)).unwrap();
    let direct = route(grid, Loco::Track);
    assert!(direct.iter().all(|p| p.1 == 5));
    let hash = grid.hash();
    rules.road.track = Some(Decimal::HALF);
    grid.configure_land(&rules);
    assert_ne!(hash, grid.hash());
    assert!(route(grid, Loco::Track).iter().any(|p| p.1 != 5));
    assert_eq!(route(grid, Loco::Foot), direct);
    rules.road.track = Some(Decimal::ZERO);
    grid.configure_land(&rules);
    assert!(!grid.passable_ignoring_buildings(Loco::Track, 4, 5));
    assert!(!sim.can_move_to(1, centre(4), centre(5)));
    sim.step(&[drive(4, 5)]);
    assert_eq!(pose(&sim), (64, 0, 0));
    assert!(sim.units()[0].target.is_none());
}

#[test]
fn shoreline_separates_land_routes_and_keeps_placement_independent() {
    let mut rules = LandRules::default();
    let mut grid = TerrainGrid::new(0, 0, 7, 7);
    for y in 0..7 {
        grid.cell_mut(3, y).unwrap().ground = Ground::Beach;
    }
    let legacy = grid.clone();
    grid.configure_land(&rules);
    for loco in [Loco::Foot, Loco::Track] {
        assert!(legacy.passable(loco, 3, 3));
        assert!(!grid.passable(loco, 3, 3));
        assert!(path::find_path(&grid, loco, (1, 3), (5, 3)).is_none());
    }
    assert!(!grid.passable(Loco::Ship, 3, 3));
    assert!(grid.passable(Loco::Fly, 3, 3));
    assert!(!grid.supports_foundation(2, 2, 2, 2));
    for y in 0..7 {
        grid.cell_mut(3, y).unwrap().ground = Ground::Rough;
    }
    rules.rough.buildable = Some(false);
    grid.configure_land(&rules);
    assert!(grid.passable(Loco::Track, 3, 3));
    assert!(!grid.supports_foundation(2, 2, 2, 2));
    rules.rough.buildable = Some(true);
    grid.configure_land(&rules);
    assert!(grid.supports_foundation(2, 2, 2, 2));
}

#[test]
fn land_profile_rejects_invalid_rates_and_conflicting_save_fields() {
    let sim = course(Ground::Rough, &LandRules::default());
    let mut value = serde_json::to_value(sim.terrain().unwrap()).unwrap();
    for raw in [-1, 257] {
        value["land"]["rough"]["track"] = raw.into();
        let grid: TerrainGrid = serde_json::from_value(value.clone()).unwrap();
        assert!(grid.validate_save().is_err());
    }
    value["land"]["rough"]["track"] = 256.into();
    value["infantry"] = serde_json::json!({"rough": 256});
    let grid: TerrainGrid = serde_json::from_value(value).unwrap();
    assert!(grid.validate_save().is_err());
}

#[test]
fn diagonal_carry_stays_on_the_direct_line_across_centres() {
    for (speed, axis) in [(153, 16), (179, 20), (358, 40)] {
        for (sx, sy, heading) in [(1, -1, 32), (1, 1, 96), (-1, 1, 160), (-1, -1, 224)] {
            let mut grid = setup(true, heading, speed);
            let mut open = setup(false, heading, speed);
            for sim in [&mut grid, &mut open] {
                sim.set_field_timing(vec![0, 5]);
            }
            let order = [drive(3 + 3 * sx, 5 + 3 * sy)];
            let mut copy = None::<Sim>;
            for step in 1..=(3 * 256 + axis - 1) / axis {
                let commands = if step == 1 { &order[..] } else { &[] };
                grid.step(commands);
                open.step(commands);
                let distance = (step * axis).min(3 * 256);
                let expected = (heading, sx * distance, sy * distance);
                assert_eq!(pose(&open), expected, "direct step {step}");
                assert_eq!(pose(&grid), expected, "routed step {step}");
                if let Some(saved) = &mut copy {
                    saved.step(commands);
                    assert_eq!(saved.state_hash(), grid.state_hash());
                }
                if step == 256 / axis - 1 || step == 256 / axis {
                    copy = Some(Sim::from_save_bytes(&grid.save_bytes().unwrap()).unwrap());
                }
            }
            assert!(grid.units()[0].target.is_none());
        }
    }
}

#[test]
fn diagonal_carry_only_suppresses_a_spare_unusable_lepton() {
    let mut slow = setup(true, 32, 1);
    slow.set_field_timing(vec![0, 5]);
    slow.step(&[drive(4, 4)]);
    assert_eq!(pose(&slow), (32, 1, 0));

    // On a straight cardinal route one lepton is enough to continue.
    let mut east = setup(true, 64, 1606);
    east.set_field_timing(vec![0, 5]);
    east.step(&[drive(5, 5)]);
    assert_eq!(pose(&east), (64, 257, 0));

    // Two leptons after a diagonal crossing can advance both axes.
    for (budget, distance) in [(364, 256), (365, 257)] {
        let mut sim = setup(true, 32, budget * 25 / 4);
        sim.set_field_timing(vec![0, 5]);
        sim.step(&[drive(6, 2)]);
        assert_eq!(pose(&sim), (32, distance, -distance));
    }

    // Reaching the centre still checks whether the next cell is held.
    let mut blocked = setup(true, 32, 2275);
    blocked.set_field_timing(vec![0, 5]);
    blocked.step(&[spawn(Loco::Track, 0)]);
    (blocked.units[1].x, blocked.units[1].y) = (centre(5), centre(3));
    blocked.step(&[drive(5, 3)]);
    assert_eq!(pose(&blocked), (32, 256, -256));
    assert!(blocked.units[0].target.is_none());

    let mut unscaled = setup(true, 32, 364);
    unscaled.step(&[drive(6, 2)]);
    assert_eq!(pose(&unscaled), (32, 257, -256));
}

#[test]
fn diagonal_centres_stay_aligned_at_full_and_half_terrain_rates() {
    let mut rules = LandRules::default();
    rules.rough.track = Some(Decimal::HALF);
    // Whole-axis lengths of the equal steps that fit the configured
    // budgets. For example 20^2 + 20^2 <= 29^2, but 21^2 + 21^2 > 29^2.
    for (speed, axis) in [
        (179, 20),
        (25, 2),
        (77, 8),
        (102, 11),
        (128, 14),
        (153, 16),
        (205, 23),
        (230, 26),
        (256, 28),
        (307, 34),
        (358, 40),
    ] {
        for (ground, divisor) in [(Ground::Clear, 1), (Ground::Rough, 2)] {
            let mut sim = course(ground, &rules);
            sim.units[0].speed = Fix::from_raw(speed);
            sim.units[0].facing = 32;
            let order = [drive(8, 0)];
            let mut saved = None::<Sim>;
            let length = 5 * 256;
            let mut distance = 0;
            for step in 1..=1280 {
                let commands = if step == 1 { &order[..] } else { &[] };
                sim.step(commands);
                // The first step consumes phase 1, after spawning.
                distance = ((step + 1) * axis / divisor - axis / divisor).min(length);
                assert_eq!(
                    pose(&sim),
                    (32, distance, -distance),
                    "{ground:?} speed {speed} step {step}"
                );
                assert_eq!(sim.units[0].target.is_none(), distance == length);
                if let Some(copy) = &mut saved {
                    copy.step(commands);
                    assert_eq!(copy.state_hash(), sim.state_hash());
                }
                if speed == 179 && (distance == 760 || distance == 780) {
                    saved = Some(Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap());
                }
                if distance == length {
                    break;
                }
            }
            assert_eq!(distance, length);
        }
    }
}

#[test]
fn a_diagonal_stride_still_checks_the_next_occupant_and_bend() {
    let mut moving = setup(true, 32, 179);
    moving.set_field_timing(vec![0, 5]);
    moving.step(&[drive(8, 0)]);
    for _ in 1..38 {
        moving.step(&[]);
    }
    assert_eq!(pose(&moving), (32, 760, -760));
    assert_eq!(moving.units[0].path.front(), Some(&(6, 2)));

    // Eight units on each axis reach the centre. The other twelve
    // cannot be spent inside the next unit or around a corner.
    let mut blocked = moving.clone();
    let mut parked = spawn(Loco::Track, 0);
    if let Command::Spawn { x, y, .. } = &mut parked {
        (*x, *y) = (centre(7), centre(1));
    }
    blocked.step(&[parked]);
    assert_eq!(pose(&blocked), (32, 768, -768));
    assert_eq!(blocked.units[0].blocked, 1);

    let mut bend = moving.clone();
    bend.units[0].path = std::collections::VecDeque::from([(6, 2), (7, 2), (8, 1), (8, 0)]);
    bend.step(&[]);
    assert_eq!(pose(&bend), (32, 768, -768));
    bend.step(&[]);
    assert_eq!(pose(&bend), (36, 768, -768));

    moving.step(&[]);
    assert_eq!(pose(&moving), (32, 780, -780));
}

#[test]
fn a_diagonal_stride_rescales_at_a_change_of_ground() {
    let mut rules = LandRules::default();
    rules.rough.track = Some(Decimal::HALF);
    let mut sim = course(Ground::Rough, &rules);
    sim.terrain.as_mut().unwrap().cell_mut(3, 5).unwrap().ground = Ground::Clear;
    let u = &mut sim.units[0];
    u.facing = 32;
    u.speed = Fix::from_raw(1250);
    u.x += Fix::from_raw(120);
    u.y = u.y - Fix::from_raw(120);
    // Of the 200 available, the first centre costs ceil(sqrt(2*136^2))
    // or 193. Halving the remaining seven leaves three, two per axis.
    sim.step(&[drive(5, 3)]);
    assert_eq!(pose(&sim), (32, 258, -258));
}

#[test]
fn a_fractional_diagonal_spends_the_whole_projected_step() {
    let mut rules = LandRules::default();
    rules.rough.track = Some(Decimal::HALF);
    let mut sim = course(Ground::Rough, &rules);
    sim.units[0].speed = Fix::from_raw(102);
    sim.units[0].facing = 32;
    // Start nine units along the line to put the next six-unit step
    // five short of a centre after 22 pairs of steps.
    sim.units[0].x += Fix::from_raw(9);
    sim.units[0].y = sim.units[0].y - Fix::from_raw(9);
    sim.step(&[drive(8, 0)]);
    for _ in 1..44 {
        sim.step(&[]);
    }
    assert_eq!(pose(&sim), (32, 251, -251));
    sim.step(&[]);
    assert_eq!(pose(&sim), (32, 257, -257));
}
