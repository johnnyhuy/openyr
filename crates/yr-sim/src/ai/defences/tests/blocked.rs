//! What a computer does when a place, or the soldiers for it, never come.
use super::*;

/// Wall rows across the map, leaving bands of open rows between them.
fn wall(s: &mut Sim, open: u16, there: bool) {
    let mut g = s.terrain().unwrap().clone();
    for y in (0..64).step_by(usize::from(open) + 1) {
        for x in 0..120 {
            if !g.cell(x, y).unwrap().building {
                g.set_overlay(x, y, if there { Overlay::Wall } else { Overlay::None });
            }
        }
    }
    s.set_terrain(g);
}

fn order_of(s: &Sim, kinds: std::ops::RangeInclusive<u16>) -> Option<crate::BuildOrder> {
    let wanted = |o: &&crate::BuildOrder| kinds.contains(&o.kind);
    s.production_of(E).iter().find(wanted).copied()
}

/// Run until something in this range is on order.
fn until_ordered(s: &mut Sim, kinds: std::ops::RangeInclusive<u16>) {
    let end = s.tick() + 9000;
    while order_of(s, kinds.clone()).is_none() {
        s.step(&[]);
        assert!(s.tick() < end);
    }
}

/// No plant or radar is wanted, so only the guns spend anything.
fn guns_only() -> Sim {
    let extra = LIST.replace("Pill,Coil,Sam", "Pill");
    let mut s = based(&extra, &BASE);
    s.step(&[place(PLANT, 40, 30, E)]);
    s
}

#[test]
fn a_finished_defence_with_nowhere_to_go_is_given_up_and_paid_back() {
    let mut s = guns_only();
    until_ordered(&mut s, PILL..=PILL);
    wall(&mut s, 1, true);
    run(&mut s, 900);
    assert!(order_of(&s, PILL..=PILL).unwrap().done());
    assert_eq!(s.credits_of(E), 49_500);
    run(&mut s, 2100);
    assert!(s.production_of(E).is_empty());
    assert_eq!(s.credits_of(E), 50_000);
    // Nothing is paid for again while there is still no room.
    for _ in 0..15_000 {
        s.step(&[]);
        assert!(s.production_of(E).is_empty() && s.credits_of(E) == 50_000);
    }
    wall(&mut s, 1, false);
    run(&mut s, 12_000);
    assert_eq!(posts(&s, E).len(), 6, "the plan carries on");
}

#[test]
fn money_paid_back_stays_within_what_a_save_can_hold() {
    let mut s = guns_only();
    until_ordered(&mut s, PILL..=PILL);
    wall(&mut s, 1, true);
    run(&mut s, 900);
    s.set_credits_of(E, MAX_STAT - 100);
    run(&mut s, 2100);
    assert!(s.production_of(E).is_empty());
    assert_eq!(s.credits_of(E), MAX_STAT);
    s.save_bytes().unwrap();
}

#[test]
fn a_spot_lost_for_a_short_while_delays_the_same_defence() {
    let mut s = guns_only();
    until_ordered(&mut s, PILL..=PILL);
    wall(&mut s, 1, true);
    run(&mut s, 1200);
    assert!(posts(&s, E).is_empty());
    wall(&mut s, 1, false);
    while posts(&s, E).is_empty() {
        assert_eq!(s.credits_of(E), 49_500, "kept, not paid back");
        s.step(&[]);
        assert!(s.tick() < 3000);
    }
}

#[test]
fn a_spot_that_keeps_going_is_paid_for_less_and_less_often() {
    let mut s = guns_only();
    let (mut paid_back, mut walls) = (Vec::new(), false);
    while s.tick() < 60_000 {
        // Room to order one and never to place it.
        let finished = order_of(&s, PILL..=PILL).is_some();
        if finished != walls {
            wall(&mut s, 1, finished);
            walls = finished;
        }
        s.step(&[]);
        if walls && s.production_of(E).is_empty() {
            assert_eq!(s.credits_of(E), 50_000);
            paid_back.push(s.tick());
        }
    }
    assert!(posts(&s, E).is_empty());
    assert!((4..=8).contains(&paid_back.len()), "{paid_back:?}");
    let gaps: Vec<_> = paid_back.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps[1] > gaps[0] + 2000, "{gaps:?}");
}

#[test]
fn a_radar_with_nowhere_to_go_does_not_hold_the_yard() {
    let few: Vec<_> = BASE.iter().copied().filter(|b| b.0 != 5).collect();
    let mut s = based(LIST, &few);
    let mut ai = s.ai().unwrap().clone();
    let plan = *ai.base_plan.take().unwrap();
    ai.set_base_plan(Some(plan.unlock_with([5])));
    s.set_ai(Some(ai));
    until_ordered(&mut s, 5..=5);
    let spent = |s: &Sim| 50_000 - s.credits_of(E);
    // Whatever was finished before the walls went up stays paid for.
    let owned = |s: &Sim| -> i64 {
        let mine = |b: &&crate::Building| b.owner == E;
        let all: i64 = (s.buildings.iter().filter(mine))
            .map(|b| structure(b.kind).3)
            .sum();
        all - few.iter().map(|b| structure(b.0).3).sum::<i64>()
    };
    wall(&mut s, 1, true);
    run(&mut s, 3000);
    assert_eq!(order_of(&s, 1..=5), None);
    assert_eq!(spent(&s), owned(&s));
    // A lost hut can be built again as soon as there is room.
    let id = s.buildings.iter().find(|b| b.kind == 4).unwrap().id;
    s.step(&[Command::Destroy { id }]);
    wall(&mut s, 1, false);
    run(&mut s, 600);
    assert!(s.buildings.iter().any(|b| b.owner == E && b.kind == 4));
}

#[test]
fn an_extra_plant_with_nowhere_to_go_does_not_hold_the_yard() {
    for walled_first in [true, false] {
        let mut s = based(LIST, &BASE);
        s.step(&[place(5, 40, 26, E), place(5, 40, 30, E)]);
        // A shortage, with nothing to spare for a defence.
        s.set_credits_of(E, RESERVE);
        if !walled_first {
            until_ordered(&mut s, PLANT..=PLANT);
        }
        wall(&mut s, 1, true);
        for _ in 0..3000 {
            s.step(&[]);
            // Nothing is paid for without room.
            assert!(!walled_first || s.production_of(E).is_empty());
        }
        assert!(s.production_of(E).is_empty(), "{walled_first}");
        assert_eq!(s.credits_of(E), RESERVE);
        wall(&mut s, 1, false);
        run(&mut s, 6000);
        let (supply, load) = s.power_of(E);
        assert!(supply >= load, "{supply}/{load}");
    }
}

#[test]
fn a_plant_without_room_is_looked_for_again_after_the_wait() {
    // Three open rows hold a gun and the ring round it, but not a plant.
    let mut s = based(LIST, &BASE);
    wall(&mut s, 3, true);
    while plan(&s).support.next == 0 {
        s.step(&[]);
        assert!(s.tick() < 600);
    }
    let again = plan(&s).support.next;
    assert_eq!(again, s.tick() - 1 + RETRY);
    // A gun that needs no power is ordered meanwhile and does not end the wait.
    until_ordered(&mut s, PILL..=SAM);
    assert!(s.tick() < again);
    while s.tick() < again {
        assert_eq!(plan(&s).support.next, again);
        s.step(&[]);
    }
}

/// Bunkers only, with a hut, and no soldiers unless a test sends them.
fn bunkers(count: &str) -> Sim {
    let extra = (LIST.replace("Pill,Coil,Sam", "Bunker,Pill")).replace("12,6,2", count);
    let mut s = based(
        &(extra + "[Pill]\nAntiInfantryValue=0\nAntiArmorValue=25\n"),
        &BASE,
    );
    army(&mut s, MAN, 2);
    s
}

fn standing(s: &Sim, kind: u16) -> usize {
    posts(s, E).iter().filter(|p| p.0 == kind).count()
}

#[test]
fn a_bunker_that_never_fills_lets_one_more_be_tried_elsewhere() {
    let mut s = bunkers("9,9,9");
    run(&mut s, 2400);
    assert_eq!(standing(&s, BUNKER), 1);
    run(&mut s, CREW + 600);
    assert_eq!(standing(&s, BUNKER), 2);
    run(&mut s, 3 * CREW);
    assert_eq!(standing(&s, BUNKER), 2, "soldiers are not coming");
    let sites = posts(&s, E);
    assert!(gap(sites[0].1, sites[1].1) >= 3, "{sites:?}");
}

#[test]
fn empty_bunkers_do_not_use_up_the_count() {
    let mut s = bunkers("2,2,2");
    run(&mut s, 3 * CREW + 1200);
    assert_eq!(standing(&s, BUNKER), 2);
    assert_eq!(standing(&s, PILL), 0);
    // Tanks are answered with a gun, for which there is still room.
    army(&mut s, TANK, 9);
    run(&mut s, 6000);
    assert_eq!((standing(&s, BUNKER), standing(&s, PILL)), (2, 2));
}
