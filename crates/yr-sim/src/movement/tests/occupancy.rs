use super::*;
use crate::garrison::cell;

fn crossing(speed: i32, facing: u8, offset: (i32, i32), parked: (i32, i32)) -> Sim {
    let mut s = setup(true, facing, speed);
    s.set_field_timing(vec![0, 5]);
    s.step(&[spawn(Loco::Track, 0)]);
    s.units[0].x += Fix::from_raw(offset.0);
    s.units[0].y += Fix::from_raw(offset.1);
    s.units[1].x = centre(parked.0);
    s.units[1].y = centre(parked.1);
    s
}

#[test]
fn straight_diagonal_clears_a_parked_unit_without_an_extra_turn() {
    for (dx, dy, heading) in [(1i32, -1i32, 32), (-1, 1, 160)] {
        let parked = (3 + dx.max(0), 5 + dy.max(0));
        let mut s = crossing(153, heading, (0, 0), parked);
        let order = [drive(3 + 2 * dx, 5 + 2 * dy)];
        let mut copy = None::<Sim>;
        for tick in 3..=34 {
            let commands = if tick == 3 { &order[..] } else { &[] };
            s.step(commands);
            let u = &s.units[0];
            assert_ne!(
                cell(u),
                cell(&s.units[1]),
                "tick {tick} pose {:?}",
                pose(&s)
            );
            assert_eq!(u.facing, heading);
            assert_eq!(u.target.is_none(), tick == 34);
            if let Some(saved) = &mut copy {
                saved.step(commands);
                assert_eq!(saved.state_hash(), s.state_hash());
            }
            if matches!(tick, 9 | 10) {
                copy = Some(Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap());
            }
        }
        assert_eq!(pose(&s), (heading, 512 * dx, 512 * dy));
    }
}

#[test]
fn off_centre_turns_keep_both_sides_of_a_diagonal_clear() {
    for (dx, dy) in [(1, 1), (-1, 1), (-1, -1), (1, -1)] {
        let dest = (3 + dx, 5 + dy);
        for (offset, parked) in [((112 * dx, 0), (dest.0, 5)), ((0, 112 * dy), (3, dest.1))] {
            for loco in [Loco::Track, Loco::Foot] {
                for order in [drive(dest.0, dest.1), advance(dest.0, dest.1)] {
                    let mut s = crossing(102, 64, offset, parked);
                    s.units[0].loco = loco;
                    s.step(&[order]);
                    let mut saved = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
                    for _ in 0..80 {
                        let u = &s.units[0];
                        assert_ne!(
                            cell(u),
                            cell(&s.units[1]),
                            "tick {} pose {:?}",
                            s.tick(),
                            pose(&s)
                        );
                        assert_eq!(saved.state_hash(), s.state_hash());
                        if u.target.is_none() {
                            break;
                        }
                        s.step(&[]);
                        saved.step(&[]);
                    }
                    let u = &s.units[0];
                    assert_eq!((u.x, u.y), (centre(dest.0), centre(dest.1)));
                    assert!(u.target.is_none());
                }
            }
        }
    }
}

#[test]
fn a_flyer_or_an_older_match_keeps_the_unobstructed_route() {
    for (mover, holder, field) in [
        (Loco::Track, Loco::Fly, true),
        (Loco::Fly, Loco::Track, true),
        (Loco::Track, Loco::Track, false),
    ] {
        let mut s = crossing(102, 64, (112, 0), (4, 5));
        s.units[0].loco = mover;
        s.units[1].loco = holder;
        if !field {
            s.set_vehicle_turn_rates(Some(vec![0, 5]));
        }
        let mut clear = s.clone();
        clear.units[1].x = centre(9);
        let order = [drive(4, 6)];
        for tick in 3..=48 {
            let commands = if tick == 3 { &order[..] } else { &[] };
            s.step(commands);
            clear.step(commands);
            assert_eq!(pose(&s), pose(&clear));
        }
        assert_eq!((s.units[0].x, s.units[0].y), (centre(4), centre(6)));
    }
}

#[test]
fn a_single_lepton_step_can_cross_a_busy_corner_on_slow_ground() {
    let mut s = crossing(1, 32, (127, -128), (4, 5));
    let mut rules = yr_rules::LandRules::default();
    rules.rough.track = Some(yr_rules::Decimal::HALF);
    let grid = s.terrain.as_mut().unwrap();
    grid.cell_mut(3, 5).unwrap().ground = Ground::Rough;
    grid.configure_land(&rules);
    s.step(&[drive(4, 4)]);
    assert_eq!(pose(&s), (32, 127, -128));
    let mut saved = Sim::from_save_bytes(&s.save_bytes().unwrap()).unwrap();
    s.step(&[]);
    saved.step(&[]);
    assert_eq!(cell(&s.units[0]), (4, 4));
    assert_eq!(saved.state_hash(), s.state_hash());
}
