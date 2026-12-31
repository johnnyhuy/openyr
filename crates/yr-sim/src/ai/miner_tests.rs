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
#[ignore = "measurement harness, run by hand in a release build"]
fn measure_the_miner_look_on_a_large_map() {
    use std::time::Instant;
    // Ore in a walled corner, so every look pays the full scan and a failed
    // search for each miner. Eight miners stand in for eight computers,
    // whose looks are the same work one after another.
    let mut sim = Sim::new(7);
    let mut grid = TerrainGrid::new(0, 0, 200, 200);
    grid.set_resource(199, 199, Overlay::Ore, 40);
    for x in 198..=199 {
        for y in 198..=199 {
            if (x, y) != (199, 199) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.step(&[refinery(E, 10, 10)]);
    let mut ids = Vec::new();
    for n in 0..8u16 {
        ids.push(idle_miner(&mut sim, (20 + n * 10, 20), E));
    }
    let mut ai = flagged();
    let mut worst = 0u128;
    let began = Instant::now();
    for look in 0..20u64 {
        let one = Instant::now();
        look_fn(&mut sim, &mut ai, 150 * (look + 1));
        worst = worst.max(one.elapsed().as_micros());
    }
    println!(
        "MEASURE look unreachable ore, 8 miners, 200x200: total_us={} worst_us={worst}",
        began.elapsed().as_micros()
    );
    for id in ids {
        assert_eq!(harvest_of(&sim, id), Harvest::Idle);
    }
    // No ore at all is the other steady state: one scan, no searches.
    let mut sim = world();
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_resource(20, 5, Overlay::None, 0);
    sim.set_terrain(grid);
    let _ = idle_miner(&mut sim, (16, 5), E);
    let mut ai = flagged();
    let began = Instant::now();
    for look in 0..20u64 {
        look_fn(&mut sim, &mut ai, 150 * (look + 1));
    }
    println!(
        "MEASURE look no ore, 1 miner, 40x20: total_us={}",
        began.elapsed().as_micros()
    );
}

fn look_fn(sim: &mut Sim, ai: &mut SkirmishAi, tick: u64) {
    look(sim, ai, tick);
}
