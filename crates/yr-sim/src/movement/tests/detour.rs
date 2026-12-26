use super::*;
use crate::{garrison::cell, Role, BLOCKED_REPLAN_TICKS, OWNER_ENEMY, OWNER_PLAYER};

fn obstacle(x: i32, y: i32) -> Command {
    Command::Spawn {
        kind: 0,
        x: centre(x),
        y: centre(y),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    }
}

fn waiting() -> Sim {
    let mut s = setup(true, 64, 102);
    s.set_field_timing(vec![0, 5]);
    s.units[0].owner = OWNER_PLAYER;
    s.step(&[
        obstacle(4, 5),
        Command::AssignOwner {
            id: 2,
            owner: OWNER_PLAYER,
        },
    ]);
    s
}

fn detour() -> Sim {
    let mut s = waiting();
    s.step(&[advance(7, 5)]);
    for _ in 1..BLOCKED_REPLAN_TICKS {
        s.step(&[]);
    }
    assert_eq!(s.tick(), 12);
    assert_eq!(s.units[0].path.front(), Some(&(4, 4)));
    s
}

#[test]
fn attack_move_wait_belongs_to_the_current_route() {
    let mut s = waiting();
    for _ in 1..BLOCKED_REPLAN_TICKS {
        s.step(&[advance(7, 5)]);
    }
    let mut changed = s.clone();
    changed.step(&[advance(8, 5)]);
    assert_eq!(changed.units[0].blocked, 1);
    assert_eq!(changed.units[0].path.back(), Some(&(8, 5)));
    s.step(&[advance(7, 5)]);
    assert_eq!(s.units[0].path.front(), Some(&(4, 4)));
    s.step(&[advance(7, 5)]);
    assert_eq!(pose(&s), (60, 0, 0));

    // Older timing modes planned again on every attack-move click.
    let mut older = waiting();
    older.set_vehicle_turn_rates(Some(vec![0, 5]));
    older.step(&[advance(7, 5)]);
    for _ in 1..BLOCKED_REPLAN_TICKS {
        older.step(&[]);
    }
    assert_eq!(older.units[0].path.front(), Some(&(4, 4)));
    older.step(&[advance(7, 5)]);
    assert_eq!(older.units[0].path.front(), Some(&(4, 5)));
}

#[test]
fn repeated_attack_move_follows_the_same_detour_after_a_reload() {
    let mut control = detour();
    let mut once = control.clone();
    let mut repeated = Sim::from_save_bytes(&control.save_bytes().unwrap()).unwrap();
    let mut gap = None;
    let mut arrivals = [None; 3];
    let orders = [advance(7, 5)];
    for tick in 13..=121 {
        control.step(&[]);
        once.step(if tick == 13 { &orders } else { &[] });
        repeated.step(if tick % 10 == 3 { &orders } else { &[] });
        for (i, s) in [&control, &once, &repeated].into_iter().enumerate() {
            assert_ne!(cell(&s.units[0]), (4, 5));
            if s.units[0].target.is_none() {
                arrivals[i].get_or_insert(tick);
            }
            if s.state_hash() != control.state_hash() {
                gap.get_or_insert((
                    tick,
                    pose(&control),
                    pose(s),
                    s.units[0].path.front().copied(),
                ));
            }
        }
    }
    assert_eq!((gap, arrivals), (None, [Some(121); 3]));
    assert_eq!(pose(&control), (64, 1024, 0));
    for s in [once, repeated] {
        assert_eq!(s.save_bytes().unwrap(), control.save_bytes().unwrap());
    }
}

#[test]
fn detouring_attack_move_still_obeys_contact_stop_and_a_new_destination() {
    let mut s = detour();
    let mut redirected = s.clone();
    redirected.step(&[advance(3, 9)]);
    assert_eq!(redirected.units[0].path.front(), Some(&(3, 6)));
    assert_eq!(pose(&redirected), (68, 0, 0));
    let mut stopped = s.clone();
    stopped.step(&[advance(7, 5), Command::Stop { id: 1 }]);
    assert_eq!(pose(&stopped), (64, 0, 0));
    assert!(stopped.units[0].path.is_empty());
    assert!(stopped.units[0].guard.is_none());

    let mut crowded = s.clone();
    crowded.step(&[obstacle(4, 4), advance(7, 5)]);
    assert_eq!(pose(&crowded), (64, 0, 0));
    assert_eq!(crowded.units[0].blocked, 1);
    for _ in 1..BLOCKED_REPLAN_TICKS {
        crowded.step(&[]);
    }
    assert_eq!(crowded.units[0].path.front(), Some(&(4, 6)));

    s.units[0].weapon = Some(crate::WeaponSpec {
        source: None,
        damage: 5,
        rof_ticks: 10,
        range: Fix::from_int(4),
        projectile_speed: Fix::ZERO,
        verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
    });
    s.step(&[
        obstacle(3, 7),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
        advance(7, 5),
    ]);
    assert_eq!(
        (s.units[0].attack, s.units[0].shots, s.units[2].hp),
        (Some(3), 1, 95)
    );
    assert!(s.units[0].path.is_empty());
    s.step(&[Command::Remove { id: 3 }]);
    assert_eq!(s.units[0].target, Some((centre(7), centre(5))));
}

fn foundation(x: u16, y: u16, h: u16) -> Command {
    Command::PlaceBuilding {
        kind: 0,
        x,
        y,
        w: 1,
        h,
        hp: 100,
        armor: 0,
        power: 0,
        owner: crate::OWNER_NEUTRAL,
        role: Role::Combat,
    }
}

#[test]
fn fresh_foundations_interrupt_cached_routes_and_still_allow_a_detour() {
    for (loco, order) in [
        (Loco::Track, drive(7, 5)),
        (Loco::Track, advance(7, 5)),
        (Loco::Foot, drive(7, 5)),
    ] {
        for sealed in [false, true] {
            let mut s = setup(true, 64, 102);
            s.set_field_timing(vec![0, 5]);
            s.units[0].owner = OWNER_PLAYER;
            s.units[0].loco = loco;
            s.step(&[order]);
            s.step(&[if sealed {
                foundation(5, 0, 12)
            } else {
                foundation(5, 5, 1)
            }]);
            let mut resumed = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
            for tick in 4..=190 {
                s.step(&[]);
                resumed.step(&[]);
                assert_eq!(s.state_hash(), resumed.state_hash());
                let (x, y) = cell(&s.units[0]);
                assert!(
                    s.terrain().unwrap().passable(loco, x, y),
                    "tick {tick} at ({x},{y})"
                );
            }
            assert_eq!(pose(&s).1, if sealed { 256 } else { 1024 });
            assert_eq!(pose(&s).2, 0);
            assert!(s.units[0].target.is_none());
        }
    }
}

#[test]
fn stored_route_checks_diagonal_corners_and_spare_distance() {
    let mut s = setup(true, 96, 102);
    s.set_field_timing(vec![0, 5]);
    s.step(&[drive(5, 7)]);
    let here = pose(&s);
    assert_eq!(s.units[0].path.front(), Some(&(4, 6)));
    s.step(&[foundation(4, 5, 1)]);
    assert_eq!((pose(&s).1, pose(&s).2), (here.1, here.2));
    assert_ne!(s.units[0].path.front(), Some(&(4, 6)));

    // A 160-lepton step has 64 left after reaching the first centre.
    let mut s = setup(true, 64, 1000);
    s.set_field_timing(vec![0, 5]);
    s.step(&[drive(7, 5)]);
    assert_eq!(pose(&s), (64, 160, 0));
    s.step(&[foundation(5, 5, 1)]);
    assert_eq!(pose(&s), (64, 256, 0));
    assert!(s.units[0].path.is_empty());
    assert!(s.units[0].target.is_some());
}
