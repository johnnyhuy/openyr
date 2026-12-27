use super::*;
use crate::path::{find_path, INITIALISED_CELLS};
use crate::terrain::Ground;

fn detour_grid(surface: Ground) -> TerrainGrid {
    let mut grid = TerrainGrid::new(0, 0, 128, 128);
    for y in 0..128 {
        for x in 0..128 {
            if (x + 3 * y) % 9 == 0 {
                grid.cell_mut(x, y).unwrap().ground = surface;
            }
        }
        if y != 127 {
            grid.cell_mut(64, y).unwrap().ground = Ground::Cliff;
        }
    }
    grid
}

pub(super) fn formation(mixed: bool) -> (Sim, Vec<Command>) {
    ground_order(detour_grid(Ground::Rough), |i| {
        if mixed && i % 4 == 0 {
            Loco::Track
        } else {
            Loco::Foot
        }
    })
}

#[test]
fn a_formation_keeps_the_individual_routes_to_all_its_stops() {
    for mixed in [false, true] {
        let (s, orders) = formation(mixed);
        let places = s.group_moves(&orders, PlayerSight::Current);
        assert_eq!(places.values().copied().collect::<BTreeSet<_>>().len(), 32);
        check_routes(s, orders, |id| places[&(id, centre((68, 64)))]);
    }
}

#[test]
fn road_detours_share_work_without_changing_vehicle_routes() {
    for configured in [false, true] {
        let mut grid = detour_grid(Ground::Road);
        if configured {
            let mut land = yr_rules::LandRules::default();
            land.clear.track = Some(yr_rules::Decimal::HALF);
            land.road.track = Some(yr_rules::Decimal::ONE);
            grid.configure_land(&land);
        }
        let (s, orders) = ground_order(grid, |_| Loco::Track);
        check_routes(s, orders, |_| centre((68, 64)));
    }
}

#[test]
fn a_fast_approach_ending_at_the_cliff_keeps_sharing_the_detour() {
    for surface in [Ground::Road, Ground::Paved] {
        let mut grid = detour_grid(Ground::Clear);
        for y in 62..=66 {
            for x in 0..64 {
                grid.cell_mut(x, y).unwrap().ground = surface;
            }
        }
        let (s, orders) = ground_order(grid, |_| Loco::Track);
        check_routes(s, orders, |_| centre((68, 64)));
    }
}

fn check_routes(mut s: Sim, mut orders: Vec<Command>, stop: impl Fn(u32) -> (Fix, Fix)) {
    let before = INITIALISED_CELLS.get();
    let expected: Vec<_> = s
        .units
        .iter()
        .map(|u| {
            let target = stop(u.id);
            let dest = (
                target.0.to_int_floor() as u16,
                target.1.to_int_floor() as u16,
            );
            let path = find_path(s.terrain().unwrap(), u.loco, cell(u), dest).unwrap();
            assert!(path.contains(&(64, 127)));
            (target, path)
        })
        .collect();
    let separate = INITIALISED_CELLS.get() - before;
    let mut loaded = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    let before = INITIALISED_CELLS.get();
    s.step(&orders);
    let records = INITIALISED_CELLS.get() - before;
    assert_eq!(s.tick(), 2);
    for (u, (target, path)) in s.units.iter().zip(expected) {
        assert_eq!(u.target, Some(target));
        assert_eq!(u.path, path, "route for unit {}", u.id);
    }
    orders.reverse();
    loaded.step(&orders);
    assert_eq!(s.save_bytes().unwrap(), loaded.save_bytes().unwrap());
    assert!(
        records < separate / 2,
        "tick 2 initialised {records} records against {separate} for independent searches"
    );
}
