use super::*;
use crate::movement::infantry_positions;
use std::collections::BTreeSet;

fn full_office(n: u8) -> Sim {
    let mut sim = house(n, OWNER_NEUTRAL);
    for _ in 0..n {
        let id = spawn(&mut sim, (7, 8), 1, OWNER_PLAYER);
        sim.step(&[enter(id)]);
    }
    assert_eq!(sim.occupants(1).len(), n as usize);
    for u in sim.garrisons.inside.get_mut(&1).unwrap() {
        u.speed = Fix::from_raw(17);
    }
    sim
}

fn finish_walk(sim: &mut Sim) {
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    for _ in 0..720 {
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(sim.state_hash(), restored.state_hash());
    }
    assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
    assert!(sim.units.iter().all(|u| u.target.is_none()));
}

#[test]
fn an_open_office_empties_at_the_front_before_walkers_spread_out() {
    for count in [1, 3, 8] {
        let mut sim = full_office(count);
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        sim.step(&[LEAVE]);
        restored.step(&[LEAVE, LEAVE]);
        assert_eq!(sim.state_hash(), restored.state_hash());
        assert_eq!(sim.occupants(1).len(), 0);
        assert_eq!(sim.units.len(), count as usize);
        let door = (10, 10);
        assert_eq!(
            sim.units.iter().map(cell).collect::<Vec<_>>(),
            vec![door; count as usize]
        );
        assert!(sim.units.iter().any(|u| u.target.is_some()));
        finish_walk(&mut sim);
        let mut stops = BTreeSet::new();
        let mut cells = BTreeSet::new();
        for u in &sim.units {
            let p = cell(u);
            assert!(p.0.abs_diff(door.0) <= 1 && p.1.abs_diff(door.1) <= 1);
            assert!(p.0 > door.0 || p.1 > door.1);
            assert!(infantry_positions(p).contains(&(u.x, u.y)));
            assert!(stops.insert((u.x, u.y)));
            cells.insert(p);
        }
        if count == 8 {
            assert!((3..=5).contains(&cells.len()));
        }
    }
}

fn single_opening(n: u8) -> Sim {
    let mut sim = full_office(n);
    let grid = sim.terrain.as_mut().unwrap();
    grid.set_building(7, 7, 4, 4, true);
    grid.set_building(7, 8, 1, 1, false);
    sim
}

#[test]
fn eight_people_can_wait_in_one_open_cell_and_leave_after_traffic_clears() {
    let mut sim = single_opening(8);
    let ids = sim.occupants(1).iter().map(|u| u.id).collect::<Vec<_>>();
    let vehicles = [7, 8, 9].map(|y| {
        let id = spawn(&mut sim, (6, y), 2, OWNER_PLAYER);
        sim.units.last_mut().unwrap().loco = Loco::Track;
        id
    });
    step_across_save(&mut sim, &[LEAVE]);
    assert!(sim.occupants(1).is_empty());
    assert_eq!(sim.units.len(), 11);
    assert!(sim.units[..8]
        .iter()
        .all(|u| cell(u) == (7, 8) && u.target.is_none()));
    let remove = vehicles.map(|id| Command::Destroy { id });
    step_across_save(&mut sim, &remove);
    let (x, y) = centre((4, 8));
    for u in &mut sim.units {
        u.speed = Fix::from_raw(80);
    }
    step_across_save(
        &mut sim,
        &ids.iter()
            .map(|&id| Command::Move { id, x, y })
            .collect::<Vec<_>>(),
    );
    finish_walk(&mut sim);
    assert_eq!(sim.units.len(), 8);
    assert!(sim.units.iter().all(|u| cell(u) != (7, 8)));
    assert_eq!(
        sim.units
            .iter()
            .map(|u| (u.x, u.y))
            .collect::<BTreeSet<_>>()
            .len(),
        8
    );
}

#[test]
fn a_single_opening_uses_the_cells_beyond_it_without_crossing_walls() {
    for speed in [17, 80, 256] {
        let mut sim = single_opening(8);
        for (i, u) in sim
            .garrisons
            .inside
            .get_mut(&1)
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            u.speed = Fix::from_raw(if i % 2 == 0 { speed } else { 80 });
        }

        sim.step(&[LEAVE]);
        for _ in 0..720 {
            for u in &sim.units {
                assert!(matches!(cell(u), (7, 8) | (6, 7..=9)));
            }
            sim.step(&[]);
        }
        assert_eq!(sim.units.len(), 8);
        let mut places = BTreeSet::new();
        for u in &sim.units {
            assert!(u.target.is_none());
            assert!(places.insert((u.x, u.y)));
        }
        assert!(sim.units.iter().all(|u| cell(u).0 == 6));
    }
}

#[test]
fn a_parked_vehicle_moves_the_opening_and_a_neighbour_keeps_its_place() {
    let mut sim = full_office(8);
    let parked = spawn(&mut sim, (10, 10), 2, OWNER_PLAYER);
    sim.units.last_mut().unwrap().loco = Loco::Track;
    let neighbour = spawn(&mut sim, (9, 11), 1, OWNER_PLAYER);
    let pos = infantry_positions((9, 11))[0];
    let u = sim.units.last_mut().unwrap();
    (u.x, u.y) = pos;
    sim.step(&[LEAVE]);
    assert!(sim.units[..8].iter().all(|u| cell(u) == (9, 10)));
    finish_walk(&mut sim);
    let mut positions = BTreeSet::new();
    for u in &sim.units {
        assert!(positions.insert((u.x, u.y)));
        if u.id == parked {
            assert_eq!(cell(u), (10, 10));
        }
        if u.id == neighbour {
            assert_eq!((u.x, u.y), pos);
        }
        if u.id < parked {
            assert_ne!(cell(u), (10, 10));
        }
    }
}

#[test]
fn a_new_order_can_replace_one_outward_walk() {
    let mut sim = full_office(3);
    sim.step(&[LEAVE]);
    let id = sim.units[0].id;
    let (x, y) = centre((13, 10));
    step_across_save(&mut sim, &[Command::Move { id, x, y }]);
    assert_eq!(sim.units[0].target, Some((x, y)));
    finish_walk(&mut sim);
    assert_eq!((sim.units[0].x, sim.units[0].y), (x, y));
    assert!(sim.units[1..].iter().all(|u| cell(u).0 <= 11));
}

#[test]
fn an_earlier_match_keeps_the_instant_perimeter_exit() {
    let mut sim = single_opening(3);
    sim.set_vehicle_turn_rates(None);
    step_across_save(&mut sim, &[LEAVE]);
    assert!(sim.units.iter().all(|u| u.target.is_none()));
    assert_eq!(
        sim.units.iter().map(cell).collect::<Vec<_>>(),
        [(7, 8), (6, 8), (6, 9)]
    );
}

#[test]
fn a_cancelled_turn_releases_the_opening() {
    let mut sim = single_opening(3);
    sim.step(&[LEAVE]);
    let mut stop = Vec::new();
    let mut straight = None;
    for u in &sim.units {
        match u.path.len() {
            1 => straight = Some(u.id),
            2 => stop.push(Command::Stop { id: u.id }),
            _ => panic!("unexpected route"),
        }
    }
    assert_eq!(stop.len(), 2);
    step_across_save(&mut sim, &stop);
    finish_walk(&mut sim);
    for u in &sim.units {
        assert_eq!(
            cell(u),
            if Some(u.id) == straight {
                (6, 8)
            } else {
                (7, 8)
            }
        );
    }
}

#[test]
fn red_health_leaves_the_group_at_the_opening_when_the_next_step_is_blocked() {
    use crate::exploration::{CellKnowledge::*, SightGeometry::BuildingOrigin};
    for owner in [OWNER_PLAYER, OWNER_ENEMY] {
        let mut s = single_opening(5);
        let ids = s.occupants(1).iter().map(|u| u.id).collect::<Vec<_>>();
        for u in s.garrisons.inside.get_mut(&1).unwrap() {
            u.owner = owner;
        }
        for y in 7..=9 {
            spawn(&mut s, (6, y), 2, owner);
            s.units.last_mut().unwrap().loco = Loco::Track;
        }
        s.enable_exploration_with_geometry(vec![6, 2, 0], BuildingOrigin);
        next_hit(&mut s, 74);
        step_across_save(&mut s, &[]);
        assert_eq!(s.buildings()[0].hp, 26);
        assert_eq!(s.occupants(1).len(), 5);
        assert_eq!(s.cell_knowledge(owner, 14, 9), Some(Visible));
        let mut sealed = s.clone();
        spawn(&mut sealed, (7, 8), 2, owner);
        sealed.units.last_mut().unwrap().loco = Loco::Track;
        for state in [&mut s, &mut sealed] {
            next_hit(state, 1);
            step_across_save(state, &[]);
            let office = &state.buildings()[0];
            assert!(state.occupants(1).is_empty());
            assert_eq!(state.building_controller(office), OWNER_NEUTRAL);
            assert_eq!(office.hp, 25);
            assert_eq!(state.cell_knowledge(owner, 14, 9), Some(Explored));
            assert_eq!(state.free_garrison_slots(office), 0);
        }
        assert_eq!(sealed.units.len(), 4);
        assert_eq!(s.units.len(), 8);
        for id in ids {
            assert!(!sealed.units.iter().any(|u| u.id == id));
            let u = s.units.iter().find(|u| u.id == id).unwrap();
            assert_eq!(
                (cell(u), u.owner, u.hp, u.target),
                ((7, 8), owner, 40, None)
            );
        }
        step_across_save(&mut s, &[]);
    }
}

#[test]
fn a_collapse_passes_through_the_only_opening_and_preserves_the_group() {
    let mut sim = single_opening(3);
    let people: Vec<_> = sim.occupants(1).iter().map(|u| (u.id, u.hp)).collect();
    next_hit(&mut sim, 100);
    step_across_save(&mut sim, &[]);
    assert!(sim.buildings().is_empty() && sim.occupants(1).is_empty());
    assert_eq!(
        people,
        sim.units.iter().map(|u| (u.id, u.hp)).collect::<Vec<_>>()
    );
    assert!(sim
        .units
        .iter()
        .all(|u| cell(u) == (7, 8) && u.target.is_some()));
    finish_walk(&mut sim);
    assert_eq!(
        sim.units.iter().map(cell).collect::<BTreeSet<_>>(),
        [(6, 7), (6, 8), (6, 9)].into()
    );
}

#[test]
fn a_parked_vehicle_seals_the_only_opening_during_a_lethal_hit() {
    let mut sim = single_opening(3);
    let ids: Vec<_> = sim.occupants(1).iter().map(|u| u.id).collect();
    let truck = spawn(&mut sim, (7, 8), 2, OWNER_PLAYER);
    sim.units.last_mut().unwrap().loco = Loco::Track;
    next_hit(&mut sim, 100);
    sim.drain_events();
    let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
    sim.step(&[]);
    restored.step(&[]);
    let events = sim.drain_events();
    assert_eq!(restored.drain_events(), events);
    assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
    assert!(sim.buildings().is_empty() && sim.occupants(1).is_empty());
    for id in ids {
        assert_eq!(
            events.iter().filter(|e| **e == Event::Died { id }).count(),
            1
        );
    }
    assert_eq!(sim.units.len(), 1);
    assert_eq!(sim.units[0].id, truck);
    step_across_save(&mut sim, &[Command::Remove { id: truck }]);
    assert!(sim.units.is_empty());
}

#[test]
fn legacy_damage_and_destruction_still_place_survivors_immediately() {
    for damage in [75, 100] {
        let mut sim = single_opening(3);
        sim.vehicle_turn_rates = None;
        next_hit(&mut sim, damage);
        step_across_save(&mut sim, &[]);
        assert!(sim.occupants(1).is_empty());
        assert_eq!(sim.buildings().is_empty(), damage == 100);
        assert!(sim
            .units
            .iter()
            .all(|u| u.target.is_none() && u.path.is_empty()));
        assert_eq!(sim.units.iter().map(cell).collect::<BTreeSet<_>>().len(), 3);
    }
}

#[test]
fn office_walkers_leave_room_for_an_incoming_vehicle() {
    for speed in [20, 256] {
        let mut sim = single_opening(8);
        let id = spawn(&mut sim, (1, 8), 2, OWNER_PLAYER);
        let truck = sim.units.last_mut().unwrap();
        truck.loco = Loco::Track;
        truck.speed = Fix::from_raw(speed);
        let goal = (6, 8);
        let (x, y) = centre(goal);
        sim.step(&[Command::Move { id, x, y }]);
        assert_eq!(sim.units[0].target, Some((x, y)));
        sim.step(&[LEAVE]);
        // Six walkers must pass through the destination on their way out.
        // The last two wait at the door.
        assert_eq!(
            sim.units[..8].iter().filter(|u| u.path.len() == 2).count(),
            6
        );
        finish_walk(&mut sim);
        assert_eq!(cell(sim.units.last().unwrap()), goal);
        for p in [(6, 7), (6, 9)] {
            assert_eq!(sim.units[..8].iter().filter(|u| cell(u) == p).count(), 3);
        }
        assert_eq!(
            sim.units[..8].iter().filter(|u| cell(u) == (7, 8)).count(),
            2
        );
    }
}
