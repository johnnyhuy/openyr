use super::*;
use crate::{
    terrain::{Loco, Overlay},
    BuildingSpec, Command, Fix, TerrainGrid, UnitSpec, OWNER_ENEMY as E, OWNER_PLAYER as P,
};

fn refinery(owner: u8, x: u16, y: u16) -> Command {
    Command::PlaceBuilding {
        kind: 13,
        x,
        y,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner,
        role: Role::Refinery,
    }
}

fn world() -> Sim {
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    grid.set_resource(20, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(E, 1000);
    sim.set_credits_of(P, 1000);
    sim.step(&[
        refinery(E, 26, 4),
        Command::PlaceBuilding {
            kind: 14,
            x: 2,
            y: 2,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: P,
            role: Role::ConstructionYard,
        },
    ]);
    sim
}

fn miner_spec() -> UnitSpec {
    UnitSpec {
        loco: Loco::Track,
        speed: Fix::from_raw(128),
        hp: 100,
        armor: 0,
        weapon: None,
        role: Role::Harvester,
    }
}

fn idle_miner(sim: &mut Sim, cell: (u16, u16), owner: u8) -> u32 {
    let id = sim.spawn_owned(0, &miner_spec(), cell, owner);
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.harvest = Harvest::Idle;
    u.target = None;
    u.path.clear();
    id
}

fn flagged() -> SkirmishAi {
    let mut ai = SkirmishAi::new(E, P, Vec::new());
    ai.set_idle_miners(true);
    ai
}

fn look(sim: &mut Sim, ai: &mut SkirmishAi, tick: u64) {
    sim.tick = tick;
    ai.step(sim, None);
}

fn harvest_of(sim: &Sim, id: u32) -> Harvest {
    sim.units.iter().find(|u| u.id == id).unwrap().harvest
}

#[test]
fn idle_miner_is_sent_at_the_look_and_not_before_it() {
    let mut sim = world();
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 30);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    look(&mut sim, &mut ai, 149);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    look(&mut sim, &mut ai, 150);
    assert_ne!(harvest_of(&sim, id), Harvest::Idle);
}

#[test]
fn unflagged_and_player_miners_are_never_sent() {
    let mut sim = world();
    let enemy = idle_miner(&mut sim, (16, 5), E);
    let player = idle_miner(&mut sim, (10, 5), P);
    let mut ai = SkirmishAi::new(E, P, Vec::new());
    assert!(!ai.idle_miners());
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, enemy), Harvest::Idle);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 300);
    assert_ne!(harvest_of(&sim, enemy), Harvest::Idle);
    assert_eq!(harvest_of(&sim, player), Harvest::Idle);
}

#[test]
fn busy_miners_are_not_disturbed() {
    let mut sim = world();
    let working = idle_miner(&mut sim, (16, 5), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == working)
        .unwrap()
        .harvest = Harvest::Loading(5);
    let fighting = idle_miner(&mut sim, (16, 7), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == fighting)
        .unwrap()
        .attack = Some(1);
    let guarding = idle_miner(&mut sim, (16, 9), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == guarding)
        .unwrap()
        .guard = Some((Fix::from_int(1), Fix::from_int(1)));
    let moving = idle_miner(&mut sim, (16, 11), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == moving)
        .unwrap()
        .target = Some((Fix::from_int(1), Fix::from_int(1)));
    let leaving = idle_miner(&mut sim, (18, 5), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == leaving)
        .unwrap()
        .landing = Some((18, 6));
    let deploying = idle_miner(&mut sim, (18, 7), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == deploying)
        .unwrap()
        .pending_yard = Some(Box::new(crate::YardOrder {
        vehicle: 0,
        yard: 1,
        building: BuildingSpec {
            w: 2,
            h: 2,
            hp: 100,
            armor: 0,
            power: 0,
            role: Role::Refinery,
            adjacent: 0,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    }));
    let enslaved = idle_miner(&mut sim, (18, 9), E);
    sim.units
        .iter_mut()
        .find(|u| u.id == enslaved)
        .unwrap()
        .enslaver = Some(1);
    // A vehicle that must deploy before it can gather, as Yuri's miner does,
    // carries no harvester role in a match and is left alone.
    let deploy_first = sim.spawn_owned(
        0,
        &UnitSpec {
            role: Role::Combat,
            ..miner_spec()
        },
        (18, 11),
        E,
    );
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    for (id, want) in [
        (working, Harvest::Loading(5)),
        (fighting, Harvest::Idle),
        (guarding, Harvest::Idle),
        (moving, Harvest::Idle),
        (leaving, Harvest::Idle),
        (deploying, Harvest::Idle),
        (enslaved, Harvest::Idle),
        (deploy_first, Harvest::Idle),
    ] {
        assert_eq!(harvest_of(&sim, id), want, "unit {id}");
    }
    let u = sim.units.iter().find(|u| u.id == fighting).unwrap();
    assert_eq!(u.attack, Some(1));
    let u = sim.units.iter().find(|u| u.id == guarding).unwrap();
    assert!(u.guard.is_some());
}

#[test]
fn no_refinery_no_dispatch_then_rebuilt_refinery_sends_the_miner() {
    let mut sim = world();
    let refinery_id = sim
        .buildings
        .iter()
        .find(|b| b.role == Role::Refinery)
        .unwrap()
        .id;
    sim.step(&[Command::Destroy { id: refinery_id }]);
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    sim.step(&[refinery(E, 26, 4)]);
    look(&mut sim, &mut ai, 300);
    assert_ne!(harvest_of(&sim, id), Harvest::Idle);
}

#[test]
fn unreachable_ore_is_not_sent_to_again_and_again() {
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    grid.set_resource(20, 5, Overlay::Ore, 40);
    for x in 19..=21 {
        for y in 4..=6 {
            if (x, y) != (20, 5) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(E, 1000);
    sim.step(&[refinery(E, 26, 4)]);
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    for tick in [150, 300, 450] {
        look(&mut sim, &mut ai, tick);
        assert_eq!(harvest_of(&sim, id), Harvest::Idle, "tick {tick}");
    }
}

/// Ore at (20, 5) with a wall on all eight sides, the computer's refinery
/// at (26, 4) and room for open ore at (10, 5).
fn walled_world(open_ore: bool) -> Sim {
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    grid.set_resource(20, 5, Overlay::Ore, 40);
    for x in 19..=21 {
        for y in 4..=6 {
            if (x, y) != (20, 5) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    if open_ore {
        grid.set_resource(10, 5, Overlay::Ore, 40);
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(E, 1000);
    sim.step(&[refinery(E, 26, 4)]);
    sim
}

#[test]
fn walled_nearest_ore_sends_the_miner_to_open_ore_further_away() {
    let mut sim = walled_world(true);
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::ToOre(10, 5));
    // The miner keeps working that patch and delivers, over later looks.
    // After the first delivery it heads back to the same open patch, not
    // to the walled one the nearest choice would name.
    sim.set_ai(Some(ai));
    let mut delivered = 0;
    let mut back_to_open = false;
    for _ in 0..12000 {
        sim.step(&[]);
        delivered += sim
            .drain_events()
            .iter()
            .filter(|e| matches!(e, crate::Event::Unloaded { id: uid, .. } if *uid == id))
            .count();
        if delivered > 0 && harvest_of(&sim, id) == Harvest::ToOre(10, 5) {
            back_to_open = true;
        }
        if delivered >= 2 && back_to_open {
            break;
        }
    }
    assert!(
        delivered >= 2,
        "the miner delivered twice from the open patch"
    );
    assert!(
        back_to_open,
        "after unloading it returned to the open patch"
    );
    assert!(sim.credits_of(E) > 1000);
}

fn miner_sent_past_walled_ore() -> (Sim, u32) {
    let mut sim = walled_world(true);
    let id = idle_miner(&mut sim, (16, 5), E);
    sim.set_ai(Some(flagged()));
    sim.tick = 150;
    sim.step(&[]);
    assert_eq!(harvest_of(&sim, id), Harvest::ToOre(10, 5));
    assert_eq!(sim.units[0].resume_ore, Some((10, 5)));
    (sim, id)
}

fn save_ordered_miner(sim: &Sim, id: u32) -> Vec<u8> {
    sim.save_bytes().unwrap_or_else(|error| {
        panic!("tick {}, {:?}: {error}", sim.tick(), harvest_of(sim, id));
    })
}

#[test]
fn ordered_miner_save_round_trips_every_tick_through_delivery() {
    let (mut sim, id) = miner_sent_past_walled_ore();
    let initial = save_ordered_miner(&sim, id);
    let mut restored = Sim::from_save_bytes(&initial).unwrap();
    let (mut loading, mut returning, mut unloading) = (false, false, false);

    for _ in 0..1_000 {
        assert_eq!(
            save_ordered_miner(&sim, id),
            save_ordered_miner(&restored, id)
        );
        assert_eq!(sim.state_hash(), restored.state_hash());
        let phase = harvest_of(&sim, id);
        loading |= matches!(phase, Harvest::Loading(_));
        returning |= matches!(phase, Harvest::ToRefinery(..));
        unloading |= matches!(phase, Harvest::Unloading(_));
        if sim.credits_of(E) == 1_500 {
            assert!(loading && returning && unloading);
            assert_eq!(phase, Harvest::ToOre(10, 5));
            assert_eq!(sim.units[0].resume_ore, None);
            println!(
                "Saved each tick from 151 through delivery and return to ore on tick {}.",
                sim.tick()
            );
            return;
        }
        sim.step(&[]);
        restored.step(&[]);
    }
    panic!("the harvester did not deliver within 1,000 ticks");
}

#[test]
fn ordered_miner_save_after_all_ore_is_gone() {
    let (mut sim, id) = miner_sent_past_walled_ore();
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(10, 5, Overlay::None, 0);
    grid.set_resource(20, 5, Overlay::None, 0);
    sim.set_terrain(grid);
    sim.step(&[]);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);

    let bytes = save_ordered_miner(&sim, id);
    assert_eq!(sim.units[0].resume_ore, None);
    let mut invalid = Sim::from_save_bytes(&bytes).unwrap();
    invalid.units[0].resume_ore = Some((10, 5));
    assert_eq!(
        invalid.save_bytes().unwrap_err().to_string(),
        "invalid save: invalid deposit after delivery",
    );
    println!(
        "Saved on tick {} after exhaustion. An idle miner with a note still fails.",
        sim.tick()
    );
}

#[test]
fn ordered_miner_save_after_refinery_is_lost_during_loading() {
    let (mut sim, id) = miner_sent_past_walled_ore();
    for _ in 0..100 {
        if matches!(harvest_of(&sim, id), Harvest::Loading(_)) {
            break;
        }
        sim.step(&[]);
    }
    assert!(matches!(harvest_of(&sim, id), Harvest::Loading(_)));
    let dock = sim.buildings()[0].id;
    sim.step(&[Command::Destroy { id: dock }]);
    for _ in 0..1_000 {
        if harvest_of(&sim, id) == Harvest::Idle {
            let bytes = save_ordered_miner(&sim, id);
            let restored = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(restored.save_bytes().unwrap(), bytes);
            assert_eq!(restored.state_hash(), sim.state_hash());
            assert_eq!(sim.units[0].resume_ore, None);
            assert_eq!(sim.units[0].cargo, 500);
            println!(
                "Saved on tick {} after refinery loss with 500 credits in cargo.",
                sim.tick()
            );
            return;
        }
        sim.step(&[]);
    }
    panic!("the harvester did not go idle after losing its refinery");
}

#[test]
fn a_part_load_goes_to_open_ore_or_home_when_none_can_be_reached() {
    // Open ore further away: the miner tops up there first.
    let mut sim = walled_world(true);
    let id = idle_miner(&mut sim, (16, 5), E);
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.bails = 5;
    u.cargo = 5 * crate::BAIL_ORE;
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::ToOre(10, 5));

    // No ore it can reach: it goes home with what it carries.
    let mut sim = walled_world(false);
    let id = idle_miner(&mut sim, (16, 5), E);
    let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
    u.bails = 5;
    u.cargo = 5 * crate::BAIL_ORE;
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert!(matches!(harvest_of(&sim, id), Harvest::ToRefinery(..)));
    sim.set_ai(Some(ai));
    for _ in 0..3000 {
        sim.step(&[]);
        sim.drain_events();
        if sim.credits_of(E) == 1125 {
            break;
        }
    }
    assert_eq!(sim.credits_of(E), 1125, "the part load was delivered");
}

#[test]
fn one_closed_in_miner_stays_while_the_other_goes_out() {
    let mut sim = walled_world(false);
    // Open ore this time, on the far side of the walled patch.
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(30, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    let free = idle_miner(&mut sim, (16, 5), E);
    let closed = idle_miner(&mut sim, (35, 10), E);
    // Wall the second miner in on all eight sides.
    let mut grid = sim.terrain().unwrap().clone();
    for x in 34..=36 {
        for y in 9..=11 {
            if (x, y) != (35, 10) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    sim.set_terrain(grid);
    let mut ai = flagged();
    for tick in [150, 300] {
        look(&mut sim, &mut ai, tick);
        assert_eq!(harvest_of(&sim, closed), Harvest::Idle, "tick {tick}");
        assert_ne!(harvest_of(&sim, free), Harvest::Idle, "tick {tick}");
    }
}

#[test]
fn ore_behind_a_wall_that_falls_is_used_at_the_next_look() {
    let mut sim = walled_world(false);
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    let mut grid = sim.terrain().unwrap().clone();
    for x in 19..=21 {
        for y in 4..=6 {
            if (x, y) != (20, 5) {
                grid.set_overlay(x, y, Overlay::None);
            }
        }
    }
    sim.set_terrain(grid);
    look(&mut sim, &mut ai, 300);
    assert_ne!(harvest_of(&sim, id), Harvest::Idle);
}

#[test]
fn no_reachable_ore_costs_one_shared_search_per_miner_group_and_look() {
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    grid.set_resource(30, 5, Overlay::Ore, 40);
    for y in 0..20 {
        grid.set_overlay(24, y, Overlay::Wall);
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(E, 1000);
    sim.step(&[refinery(E, 10, 4)]);
    // Four miners west of the wall share one enclosed side.
    let mut ids = Vec::new();
    for cell in [(16, 5), (18, 7), (16, 9), (18, 11)] {
        ids.push(idle_miner(&mut sim, cell, E));
    }
    let mut ai = flagged();
    for tick in [150, 300, 450] {
        let before = crate::path::SEARCHES.get();
        look(&mut sim, &mut ai, tick);
        assert_eq!(
            crate::path::SEARCHES.get() - before,
            1,
            "tick {tick}: one outward search shared by all four, and no reach check"
        );
        for id in &ids {
            assert_eq!(harvest_of(&sim, *id), Harvest::Idle, "tick {tick}");
        }
    }
}

#[test]
fn ore_that_appears_after_an_empty_look_sends_the_miner() {
    let mut sim = world();
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(20, 5, Overlay::None, 0);
    sim.set_terrain(grid);
    let id = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(20, 5, Overlay::Ore, 10);
    sim.set_terrain(grid);
    look(&mut sim, &mut ai, 300);
    assert_ne!(harvest_of(&sim, id), Harvest::Idle);
}

#[test]
fn a_captured_miner_follows_its_new_owner() {
    let mut sim = world();
    let id = idle_miner(&mut sim, (16, 5), E);
    sim.step(&[Command::AssignOwner { id, owner: P }]);
    let mut ai = flagged();
    look(&mut sim, &mut ai, 150);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    sim.step(&[Command::AssignOwner { id, owner: E }]);
    look(&mut sim, &mut ai, 300);
    assert_ne!(harvest_of(&sim, id), Harvest::Idle);
}

#[test]
fn two_computers_each_send_only_their_own_miner() {
    const SECOND: u8 = 3;
    let mut sim = world();
    sim.step(&[refinery(SECOND, 26, 10)]);
    let first = idle_miner(&mut sim, (16, 5), E);
    let second = idle_miner(&mut sim, (16, 10), SECOND);
    let player = idle_miner(&mut sim, (10, 5), P);
    let mut one = flagged();
    let mut two = SkirmishAi::new(SECOND, P, Vec::new());
    two.set_idle_miners(true);
    sim.set_free_for_all_ai([one.clone(), two.clone()]).unwrap();
    while sim.tick() < 150 {
        sim.step(&[]);
    }
    sim.step(&[]);
    assert_ne!(harvest_of(&sim, first), Harvest::Idle);
    assert_ne!(harvest_of(&sim, second), Harvest::Idle);
    assert_eq!(harvest_of(&sim, player), Harvest::Idle);
    let _ = (&mut one, &mut two);
}

#[test]
fn flag_is_left_out_of_saves_and_hash_until_set() {
    let mut sim = world();
    let _ = idle_miner(&mut sim, (16, 5), E);
    sim.set_ai(Some(SkirmishAi::new(E, P, Vec::new())));
    assert!(!sim.sends_idle_miners());
    let bytes = sim.save_bytes().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("idle_miners"));
    let before = sim.state_hash();
    let mut restored = Sim::from_save_bytes(&bytes).unwrap();
    let mut ai = restored.ai().unwrap().clone();
    look(&mut restored, &mut ai, 150);
    assert!(restored
        .units
        .iter()
        .all(|u| u.harvest == Harvest::Idle || u.owner != E));
    let mut flagged_sim = sim.clone();
    let mut ai = flagged_sim.ai().unwrap().clone();
    ai.set_idle_miners(true);
    flagged_sim.set_ai(Some(ai));
    assert!(flagged_sim.sends_idle_miners());
    assert_ne!(flagged_sim.state_hash(), before);
    assert!(String::from_utf8_lossy(&flagged_sim.save_bytes().unwrap()).contains("idle_miners"));
}

#[test]
fn built_start_miner_earns_credits_end_to_end() {
    let mut sim = world();
    let id = idle_miner(&mut sim, (16, 5), E);
    sim.set_ai(Some(flagged()));
    let mut unloaded = false;
    for _ in 0..6000 {
        sim.step(&[]);
        if sim
            .drain_events()
            .iter()
            .any(|e| matches!(e, crate::Event::Unloaded { id: uid, .. } if *uid == id))
        {
            unloaded = true;
            break;
        }
    }
    assert!(unloaded, "the sent miner delivered a load");
    assert!(sim.credits_of(E) > 1000);
    assert_eq!(sim.credits_of(P), 1000);
}

#[test]
fn ore_runs_out_delivers_the_partial_load_then_waits_for_more() {
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 40, 20);
    grid.set_resource(20, 5, Overlay::Ore, 2);
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(E, 1000);
    sim.step(&[refinery(E, 26, 4)]);
    let id = idle_miner(&mut sim, (16, 5), E);
    sim.set_ai(Some(flagged()));
    for _ in 0..6000 {
        sim.step(&[]);
        sim.drain_events();
        if sim.credits_of(E) > 1000 && harvest_of(&sim, id) == Harvest::Idle {
            break;
        }
    }
    assert_eq!(sim.credits_of(E), 1050, "two bails delivered, then idle");
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    let settled = sim.credits_of(E);
    for _ in 0..600 {
        sim.step(&[]);
        sim.drain_events();
    }
    assert_eq!(sim.credits_of(E), settled);
    assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(20, 5, Overlay::Ore, 40);
    sim.set_terrain(grid);
    for _ in 0..6000 {
        sim.step(&[]);
        sim.drain_events();
        if sim.credits_of(E) > settled {
            break;
        }
    }
    assert!(sim.credits_of(E) > settled, "regrown ore is harvested");
}

#[test]
fn with_reachable_ore_a_computer_names_no_patch() {
    for reachable in [false, true] {
        let mut sim = walled_world(true);
        if reachable {
            sim.enable_reachable_ore();
        }
        let id = idle_miner(&mut sim, (16, 5), E);
        sim.tick = 150;
        sim.set_ai(Some(flagged()));
        sim.step(&[]);
        assert_eq!(harvest_of(&sim, id), Harvest::ToOre(10, 5));
        let noted = sim.units.iter().find(|u| u.id == id).unwrap().resume_ore;
        assert_eq!(noted, (!reachable).then_some((10, 5)));
    }
}

#[test]
fn a_match_with_reachable_ore_saves_through_every_trip_of_a_sent_miner() {
    for ore_goes in [true, false] {
        let case = format!("ore goes {ore_goes}");
        let mut sim = walled_world(true);
        sim.enable_reachable_ore();
        let id = idle_miner(&mut sim, (16, 5), E);
        let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
        // With a load it would go home first when the ore goes.
        u.bails = if ore_goes { 0 } else { 15 };
        u.cargo = i64::from(u.bails) * crate::BAIL_ORE;
        sim.tick = 148;
        sim.set_ai(Some(flagged()));
        let (mut lost, mut done) = (false, false);
        for tick in 0..1_000 {
            sim.step(&[]);
            let saved = sim.save_bytes();
            assert!(saved.is_ok(), "{case}, tick {tick}: {}", saved.unwrap_err());
            match harvest_of(&sim, id) {
                Harvest::Loading(_) if !lost => {
                    lost = true;
                    if ore_goes {
                        let mut grid = sim.terrain().unwrap().clone();
                        for x in [10, 20] {
                            grid.set_resource(x, 5, Overlay::None, 0);
                        }
                        sim.set_terrain(grid);
                    } else {
                        sim.buildings.retain(|b| b.role != Role::Refinery);
                    }
                }
                Harvest::Idle | Harvest::Waiting(_) if lost => {
                    done = true;
                    break;
                }
                _ => {}
            }
        }
        assert!(done, "{case}: {:?}", harvest_of(&sim, id));
        let copy = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        assert_eq!(copy.state_hash(), sim.state_hash());
    }
}
