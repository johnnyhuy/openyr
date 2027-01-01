//! What a ridden vehicle may not do.
use super::*;

#[test]
fn a_ridden_vehicle_does_not_deploy() {
    let mut w = World::new();
    w.keep_sides();
    let van = w.unit_hp(VAN, P, 20, 20, 2000);
    let yard = crate::BuildingSpec {
        w: 2,
        h: 2,
        hp: 900,
        armor: 7,
        power: 0,
        role: Role::ConstructionYard,
        adjacent: 0,
        base_normal: true,
        free_unit: None,
        slaves: None,
        water_bound: false,
    };
    assert!(w.sim.can_deploy(van, VAN, &yard));
    let drone = w.unit(BOT, E, 21, 20);
    w.infest(drone, van);
    assert!(!w.sim.can_deploy(van, VAN, &yard));
    w.step(&[Command::Deploy {
        id: van,
        vehicle_kind: VAN,
        building_kind: YARD,
        building: yard,
    }]);
    w.run(30);
    assert!(w.there(van));
}

#[test]
fn a_hidden_rider_still_counts_as_its_owners_unit() {
    let mut w = World::new();
    w.keep_sides();
    let (_, drone) = w.infested_tank();
    let rider = w.sim.contained_units().find(|u| u.id == drone).unwrap();
    assert_eq!(rider.owner, E);
}
