use super::*;

#[test]
fn guns_use_the_clock_of_the_hull() {
    // By hand: four fifths of the rate to the nearest unit, and the measured
    // five at ROT 5. A half turn is 128 units.
    for (rate, step, half_turn) in [
        (1, 1, 128),
        (3, 2, 64),
        (5, 5, 26),
        (8, 6, 22),
        (10, 8, 16),
        (255, 128, 1),
    ] {
        assert_eq!(gun_step(rate), step, "ROT {rate}");
        let mut heading = 0;
        let mut ticks = 0;
        while heading != 128 {
            heading = heading_step(heading, 128, step);
            ticks += 1;
        }
        assert_eq!(ticks, half_turn, "ROT {rate}");
    }
    assert_eq!(gun_step(0), 0);
    assert_eq!(heading_step(17, 140, 0), 140);
    assert_eq!(turn_step(5, false), 4);
}

#[test]
fn the_shorter_arc_wins_and_ties_go_clockwise() {
    for (from, goal, next) in [
        (0, 64, 8),
        (64, 0, 56),
        (250, 10, 2),
        (10, 250, 2),
        (4, 250, 252),
        (0, 128, 8),
        (128, 0, 136),
        (200, 72, 208),
        (0, 129, 248),
        (30, 33, 33),
        (33, 30, 30),
        (7, 7, 7),
    ] {
        assert_eq!(heading_step(from, goal, 8), next, "{from} to {goal}");
    }
}

#[test]
fn a_gun_is_on_target_within_four_units() {
    for (heading, bearing, ready) in [
        (0, 0, true),
        (0, 4, true),
        (0, 5, false),
        (4, 0, true),
        (5, 0, false),
        (254, 2, true),
        (253, 2, false),
        (2, 254, true),
        (0, 128, false),
    ] {
        assert_eq!(on_target(heading, bearing), ready, "{heading} {bearing}");
    }
}
