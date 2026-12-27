use super::*;

fn check_parked(s: &Sim, goal: Tile) {
    let live = s.units.iter().filter(|u| u.target.is_some()).count();
    assert_eq!(live, 0, "active targets at tick {}", s.tick());
    let mut taken = BTreeSet::new();
    for u in &s.units {
        assert!(u.path.is_empty() && u.blocked == 0 && !u.steering());
        let (x, y) = cell(u);
        assert!(taken.insert((x, y)));
        assert!(
            x.abs_diff(goal.0).max(y.abs_diff(goal.1)) <= 3,
            "vehicle {} at ({x},{y})",
            u.id
        );
    }
}

#[test]
fn a_convoy_clears_the_passage_and_parks_around_a_full_destination() {
    let (mut s, orders) = convoy(true);
    s.step(&orders);
    while s.tick() < 1600 {
        s.step(&[]);
        if s.tick() == 1000 {
            assert_eq!(s.units.iter().filter(|u| cell(u).0 > 64).count(), 12);
            assert!(s.units.iter().all(|u| u.target.is_some()));
        }
    }
    assert!(s.units.iter().all(|u| cell(u).0 > 64));
    let mut loaded = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    while s.tick() < 3201 {
        s.step(&[]);
        loaded.step(&[]);
        assert_eq!(s.state_hash(), loaded.state_hash(), "tick {}", s.tick());
        assert_eq!(s.units.iter().map(cell).collect::<BTreeSet<_>>().len(), 32);
    }
    check_parked(&s, (68, 64));
}

#[test]
fn vehicles_finish_a_shared_ground_order_on_an_open_field() {
    let mut s = party(&[]);
    let orders: Vec<_> = (0..16)
        .map(|i| {
            let id = unit(&mut s, Loco::Track, centre((5 + i % 4, 10 + i / 4)));
            order(id, (16, 12))
        })
        .collect();
    s.step(&orders);
    for _ in 0..300 {
        s.step(&[]);
    }
    check_parked(&s, (16, 12));
}

#[test]
fn parking_detours_keep_the_click_when_another_vehicle_fills_a_gap() {
    let mut s = party(&[]);
    let goal = (16, 12);
    let mut orders = Vec::new();
    for i in 0..40 {
        let id = unit(&mut s, Loco::Track, centre((2 + i % 4, 7 + i / 4)));
        s.units.last_mut().unwrap().speed = Fix::from_raw(179);
        orders.push(order(id, goal));
    }
    s.set_field_timing(vec![5]);
    s.step(&orders);
    for _ in 0..900 {
        for u in &s.units {
            if let Some(target) = u.target {
                assert_eq!(target, centre(goal));
                assert_eq!(u.path.back(), Some(&goal));
            }
        }
        s.step(&[]);
    }
    check_parked(&s, goal);
}

fn crowded() -> Sim {
    let mut s = party(&[]);
    for y in 11..=13 {
        for x in 11..=13 {
            unit(&mut s, Loco::Track, centre((x, y)));
        }
    }
    unit(&mut s, Loco::Track, centre((10, 12)));
    s
}

#[test]
fn a_departing_vehicle_keeps_the_queue_alive_until_the_gap_opens() {
    let mut s = crowded();
    // The north vehicle needs longer than one replan to clear its cell.
    s.units[1].speed = Fix::from_raw(32);
    s.step(&[order(2, (12, 9)), order(10, (12, 12))]);
    for _ in 1..crate::BLOCKED_REPLAN_TICKS {
        s.step(&[]);
    }
    assert_eq!(cell(&s.units[1]), (12, 11));
    assert_eq!(s.units[9].target, Some(centre((12, 12))));
    for _ in 0..240 {
        s.step(&[]);
    }
    assert_eq!(cell(&s.units[9]), (12, 11));
    check_parked(&s, (12, 12));
}

#[test]
fn a_parked_group_does_not_cancel_an_attack_move_or_a_new_order() {
    let mut s = crowded();
    let (x, y) = centre((12, 12));
    s.step(&[Command::AttackMove { id: 10, x, y }]);
    for _ in 0..crate::BLOCKED_REPLAN_TICKS {
        s.step(&[]);
    }
    assert_eq!(s.units[9].guard, Some((x, y)));
    assert_eq!(s.units[9].target, Some((x, y)));
    s.step(&[order(10, (9, 12))]);
    for _ in 0..20 {
        s.step(&[]);
    }
    assert_eq!(cell(&s.units[9]), (9, 12));
    assert!(s.units[9].guard.is_none());
    check_parked(&s, (12, 12));
}

#[test]
fn two_vehicles_facing_each_other_can_rejoin_the_parked_group() {
    let (mut s, orders) = convoy(false);
    s.step(&orders);
    while s.tick() < 1000 {
        s.step(&[]);
        assert_eq!(s.units.iter().map(cell).collect::<BTreeSet<_>>().len(), 32);
    }
    check_parked(&s, (68, 64));
}
