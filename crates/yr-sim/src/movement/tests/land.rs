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
