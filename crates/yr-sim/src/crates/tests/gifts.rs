//! What a crate gives, and to whom.
use super::*;
use crate::exploration::CellKnowledge;
use crate::tally::Tally;

const MONEY: &str = "Money=1,M,yes,2000\n";
/// Most sides here have no base and would get a construction vehicle.
const NO_RESCUE: &str = "[MultiplayerDialogSettings]\nBases=no\n";

fn only(entry: &str) -> World {
    let powerups = format!("Money=0,M,yes,2000\n{entry}");
    World::new(&powerups, NO_RESCUE)
}

#[test]
fn money_is_the_listed_sum_and_up_to_nine_hundred_more() {
    let mut w = World::new(MONEY, NO_RESCUE);
    let id = w.unit(TANK, P, 5, 5);
    let sums: Vec<i64> = (0..60)
        .map(|_| {
            let before = w.sim.credits();
            assert_eq!(w.open(id), Powerup::Money);
            w.sim.credits() - before
        })
        .collect();
    assert!(sums.iter().all(|s| (2000..=2900).contains(s)), "{sums:?}");
    assert!(sums.iter().any(|s| *s < 2200) && sums.iter().any(|s| *s > 2700));
    assert_eq!(w.sim.credits_of(E), 0);
}

#[test]
fn shares_decide_how_often_each_kind_comes() {
    let powerups = "Money=3,M,yes,1\nReveal=1,R,yes\nSquad=0,<none>,no\n";
    let mut w = World::new(powerups, NO_RESCUE);
    let id = w.unit(TANK, P, 5, 5);
    let got: Vec<_> = (0..400).map(|_| w.open(id)).collect();
    let money = got.iter().filter(|p| **p == Powerup::Money).count();
    assert!((260..=340).contains(&money), "{money} of 400");
    assert!(!got.contains(&Powerup::Squad));
}

#[test]
fn a_second_bonus_of_the_same_kind_is_money() {
    for (entry, powerup) in [
        ("Armor=1,A,yes,5.0\n", Powerup::Armor),
        ("Firepower=1,F,yes,3.0\n", Powerup::Firepower),
        ("Speed=1,S,yes,1.5\n", Powerup::Speed),
    ] {
        let mut w = only(entry);
        let id = w.unit(TANK, P, 5, 5);
        let friend = w.unit(RIFLE, P, 30, 5);
        assert_eq!(w.open(id), powerup);
        assert_eq!(w.sim.credits(), 0);
        // Nobody beside it gains from the second one either.
        w.get_mut(friend).x = w.get(id).x + Fix::ONE;
        assert_eq!(w.open(id), Powerup::Money);
        assert!(w.sim.credits() >= 2000);
        assert_eq!(w.get(friend).boosts, 0);
        assert_eq!(w.open(friend), powerup, "another one can still have it");
    }
}

#[test]
fn a_rank_rises_by_the_listed_levels_and_an_elite_gets_money() {
    use crate::Rank::*;
    let mut w = only("Veteran=1,V,yes,1\n");
    let id = w.unit(TANK, P, 5, 5);
    let foe = w.unit(DUMMY, E, 7, 5);
    let far = w.unit(DUMMY, P, 9, 5);
    for (powerup, rank) in [
        (Powerup::Veteran, Veteran),
        (Powerup::Veteran, Elite),
        (Powerup::Money, Elite),
    ] {
        assert_eq!(w.open(id), powerup);
        assert_eq!(w.sim.rank(w.get(id)), rank);
        assert_eq!(w.sim.rank(w.get(foe)), rank);
        assert_eq!(w.sim.rank(w.get(far)), Rookie);
    }
    // Progress towards the next rank is kept.
    let id = w.unit(TANK, P, 20, 5);
    w.get_mut(id).experience = 390;
    w.open(id);
    assert_eq!((w.sim.rank(w.get(id)), w.get(id).experience), (Elite, 401));
    // A miner has no ranks.
    let miner = w.unit(HAULER, P, 30, 5);
    assert_eq!(w.open(miner), Powerup::Money);
    let mut two = only("Veteran=1,V,yes,2\n");
    let id = two.unit(TANK, P, 5, 5);
    two.open(id);
    assert_eq!(two.sim.rank(two.get(id)), Elite);
}

#[test]
fn healing_reaches_everything_the_finder_owns_wherever_it_is() {
    let mut w = only("HealBase=1,H,yes\n");
    let id = w.unit(TANK, P, 5, 5);
    let far = w.unit(RIFLE, P, 30, 15);
    let inside = w.unit(RIFLE, P, 9, 10);
    let rider = w.unit(RIFLE, P, 14, 10);
    let fort = w.unit(FORT, P, 15, 10);
    let foe = w.unit(TANK, E, 6, 5);
    w.get_mut(foe).weapon = None;
    w.get_mut(id).weapon = None;
    let office = w.building(OFFICE, P, 10, 10);
    let other = w.building(OFFICE, E, 30, 2);
    w.step(&[
        Command::EnterBuilding {
            id: inside,
            building: office,
        },
        Command::Board {
            id: rider,
            carrier: fort,
        },
    ]);
    w.run(40);
    assert_eq!(w.sim.occupants(office).len(), 1);
    assert_eq!(w.sim.transports.inside[&fort].len(), 1);
    for id in [id, far, inside, rider, fort, foe] {
        w.get_mut(id).hp = 300;
    }
    for b in &mut w.sim.buildings {
        b.hp = 700;
    }
    // The structure was being repaired, which now has nothing left to do.
    let spec = crate::RepairSpec {
        cost: 100,
        percent: Decimal::from_int(1),
        step: 1,
        interval: 5,
    };
    w.sim.set_credits(1000);
    w.step(&[Command::Repair {
        id: office,
        spec: Some(spec),
    }]);
    assert!(w.sim.repairs.contains_key(&office));
    assert_eq!(w.open(id), Powerup::HealBase);
    for id in [id, far, inside, rider, fort] {
        assert_eq!(w.get(id).hp, 1000, "{id}");
    }
    assert_eq!(w.get(foe).hp, 300);
    let hp = |w: &World, id| w.sim.buildings.iter().find(|b| b.id == id).unwrap().hp;
    assert_eq!((hp(&w, office), hp(&w, other)), (1000, 700));
    assert!(w.sim.repairs.is_empty());
}

#[test]
fn healing_throws_a_parasite_off_and_ends_a_visit_to_the_depot() {
    let mut w = only("HealBase=1,H,yes\n");
    let host = w.unit(DUMMY, P, 20, 10);
    let pup = w.unit(PUP, E, 21, 10);
    w.step(&[Command::Attack {
        id: pup,
        target: host,
    }]);
    w.run(40);
    assert_eq!(w.sim.parasite_in(host), Some(pup));
    let depot = w.building(DEPOT, P, 10, 10);
    w.sim.set_credits(10_000);
    let broken = w.unit(TANK, P, 9, 10);
    w.get_mut(broken).hp = 100;
    w.step(&[Command::EnterBuilding {
        id: broken,
        building: depot,
    }]);
    for _ in 0..200 {
        if w.sim.repair_time(depot).is_some() {
            break;
        }
        w.step(&[]);
    }
    assert!(w.sim.repair_time(depot).is_some(), "it is on the dock");
    let id = w.unit(TANK, P, 5, 5);
    assert_eq!(w.open(id), Powerup::HealBase);
    assert_eq!(w.sim.parasite_in(host), None);
    assert_eq!(w.get(host).hp, 1000);
    assert_eq!(w.get(broken).hp, 1000);
    w.run(100);
    assert_eq!(w.sim.docked_at(broken), None);
}

#[test]
fn a_map_crate_shows_the_ground_to_its_finder_alone() {
    let mut w = only("Reveal=1,R,yes\n");
    computer(&mut w.sim);
    let id = w.unit(TANK, P, 5, 5);
    let knows = |w: &World, owner, x, y| w.sim.cell_knowledge(owner, x, y).unwrap();
    assert_eq!(knows(&w, P, 35, 28), CellKnowledge::Unexplored);
    assert_eq!(w.open(id), Powerup::Reveal);
    for (x, y) in [(0, 20), (39, 0), (20, 15), (39, 29)] {
        assert_eq!(knows(&w, P, x, y), CellKnowledge::Explored);
        assert_eq!(knows(&w, E, x, y), CellKnowledge::Unexplored);
    }
    assert_eq!(knows(&w, P, 5, 5), CellKnowledge::Visible);
    let id = w.unit(TANK, E, 15, 5);
    w.open(id);
    assert_eq!(knows(&w, E, 39, 29), CellKnowledge::Explored);
}

/// The vehicle that came out, if any, and where it stands.
fn vehicle(w: &mut World, id: u32) -> Option<u16> {
    let (next, sum) = (w.sim.next_id_peek(), w.sim.credits_of(w.get(id).owner));
    let (owner, from) = (w.get(id).owner, (w.get(id).x, w.get(id).y));
    match w.open(id) {
        Powerup::Unit => {
            let u = w.get(next);
            assert_eq!((u.owner, u.hp), (owner, 1000));
            assert!(crate::dist2(u.x - from.0, u.y - from.1) <= 1024 * 1024);
            assert_eq!(w.sim.credits_of(owner), sum);
            Some(u.kind)
        }
        powerup => {
            assert_eq!(powerup, Powerup::Money);
            assert_eq!(w.sim.next_id_peek(), next);
            assert!(w.sim.credits_of(owner) > sum);
            None
        }
    }
}

const UNIT: &str = "Money=0,M,yes,2000\nUnit=1,<none>,no\n";

#[test]
fn a_free_vehicle_is_one_of_the_goodies() {
    let mut w = World::new(UNIT, "");
    let id = w.unit(TANK, P, 5, 5);
    let mut seen = BTreeSet::new();
    for _ in 0..40 {
        seen.extend(vehicle(&mut w, id));
        w.sim.units.truncate(1);
    }
    assert_eq!(seen, [TANK, ROCKET, HAULER, HOME].into());
    // The computer is not given a construction vehicle this way.
    let mut w = World::new(UNIT, "");
    computer(&mut w.sim);
    let id = w.unit(TANK, E, 5, 5);
    let mut seen = BTreeSet::new();
    for _ in 0..40 {
        seen.extend(vehicle(&mut w, id));
        w.sim.units.truncate(1);
    }
    assert_eq!(seen, [TANK, ROCKET, HAULER].into());
}

#[test]
fn money_from_a_crate_is_income_and_its_vehicle_counts_as_nothing() {
    for (powerups, vehicles) in [(MONEY, 0), (UNIT, 1)] {
        let mut w = World::new(powerups, NO_RESCUE);
        w.sim.configure_scores(&names(), &w.rules);
        let id = w.unit(TANK, P, 5, 5);
        let units = w.sim.units().len();
        w.open(id);
        assert_eq!(w.sim.units().len(), units + vehicles);
        let mine = w.sim.tally(P).unwrap();
        assert_eq!(mine.earned, w.sim.credits());
        assert_eq!(mine.earned == 0, vehicles == 1);
        assert_eq!((mine.built.total(), mine.spent, mine.points), (0, 0, 0));
        assert_eq!(w.sim.tally(E), Some(Tally::default()));
        w.step(&[]);
    }
}

#[test]
fn a_side_without_a_base_gets_a_construction_vehicle() {
    // Even from a crate that would have been money.
    let rescue = |money: i64, changes: &str, prepare: fn(&mut World)| {
        let mut w = World::new("Money=1,M,yes,2000\nUnit=0,<none>,no\n", changes);
        let id = w.unit(TANK, P, 5, 5);
        w.sim.set_credits(money);
        prepare(&mut w);
        vehicle(&mut w, id)
    };
    assert_eq!(rescue(1501, "", |_| {}), Some(HOME));
    assert_eq!(rescue(1500, "", |_| {}), None);
    // ModEnc FreeMCV: the key does nothing in vanilla, the bailout is always on.
    assert_eq!(
        rescue(9000, "[CrateRules]\nFreeMCV=no\n", |_| {}),
        Some(HOME)
    );
    let no_bases = "[MultiplayerDialogSettings]\nBases=no\n";
    assert_eq!(rescue(9000, no_bases, |_| {}), None);
    let base = |w: &mut World| {
        w.building(OFFICE, P, 20, 5);
    };
    assert_eq!(rescue(9000, "", base), None);
    let spare = |w: &mut World| {
        w.unit(HOME, P, 20, 5);
    };
    assert_eq!(rescue(9000, "", spare), None);
    // What others have does not count.
    let theirs = |w: &mut World| {
        w.building(OFFICE, E, 20, 5);
        w.unit(HOME, E, 30, 5);
    };
    assert_eq!(rescue(9000, "", theirs), Some(HOME));
    // A computer without a base is helped as well.
    let mut w = World::new("Money=1,M,yes,2000\nUnit=0,<none>,no\n", "");
    computer(&mut w.sim);
    let id = w.unit(TANK, E, 5, 5);
    w.sim.set_credits_of(E, 5000);
    assert_eq!(vehicle(&mut w, id), Some(HOME));
}

#[test]
fn a_map_crate_does_not_reveal_inside_an_enemy_gap_generator() {
    let mut w = World::new(
        "Reveal=1,R,yes\n",
        "[Office]\nGapGenerator=yes\nGapRadiusInCells=3\n",
    );
    computer(&mut w.sim);
    w.sim.configure_vision(&names(), &w.rules);
    w.building(OFFICE, E, 20, 20);
    let id = w.unit(TANK, P, 5, 5);
    let knows = |w: &World, x, y| w.sim.cell_knowledge(P, x, y).unwrap();
    assert_eq!(knows(&w, 20, 20), CellKnowledge::Unexplored);
    assert_eq!(w.open(id), Powerup::Reveal);
    assert_eq!(knows(&w, 20, 20), CellKnowledge::Unexplored);
    assert_eq!(knows(&w, 30, 10), CellKnowledge::Explored);
}

#[test]
fn a_computer_sets_its_free_construction_vehicle_up() {
    // In the open it stays where it is, beside a wall of water it moves.
    for (x, y) in [(10, 10), (10, 19), (0, 0)] {
        let mut w = World::new(MONEY, "");
        computer(&mut w.sim);
        w.unit(DUMMY, P, 35, 2);
        w.unit(HOME, E, x, y);
        w.run(60);
        w.quiet(840);
        let [yard] = w.sim.buildings() else {
            panic!("a yard from {x},{y}");
        };
        assert_eq!((yard.kind, yard.owner), (YARD, E));
        assert_eq!(w.sim.units().len(), 1);
    }
    // With a base it is left to the plan, as before.
    let mut w = World::new(MONEY, "");
    computer(&mut w.sim);
    w.building(OFFICE, E, 20, 5);
    w.unit(DUMMY, P, 35, 2);
    w.unit(HOME, E, 10, 10);
    w.quiet(200);
    assert_eq!(w.sim.units().len(), 2);
}

#[test]
fn a_refinery_without_a_miner_gets_one() {
    let mut w = World::new(UNIT, "");
    let id = w.unit(TANK, P, 5, 5);
    w.building(MILL, P, 20, 5);
    for _ in 0..6 {
        assert_eq!(vehicle(&mut w, id), Some(HAULER));
        w.sim.units.truncate(1);
    }
    w.unit(HAULER, P, 25, 10);
    let mut seen = BTreeSet::new();
    for _ in 0..30 {
        seen.extend(vehicle(&mut w, id));
        w.sim.units.truncate(2);
    }
    assert!(seen.len() > 1, "{seen:?}");
}

#[test]
fn the_rules_can_name_the_only_vehicle() {
    let mut w = World::new(UNIT, "[CrateRules]\nUnitCrateType=Rocket\n");
    let id = w.unit(TANK, P, 5, 5);
    // It comes before the construction vehicle and the miner.
    w.sim.set_credits(9000);
    assert_eq!(vehicle(&mut w, id), Some(ROCKET));
    w.building(MILL, P, 20, 5);
    assert_eq!(vehicle(&mut w, id), Some(ROCKET));
}

#[test]
fn a_vehicle_that_cannot_come_is_money() {
    let mut w = World::new(UNIT, NO_RESCUE);
    let id = w.unit(TANK, P, 5, 5);
    for n in 0..48 {
        w.unit(DUMMY, P, 10 + n % 24, 8 + n / 24);
    }
    // Soldiers and the vehicles of others do not count.
    w.unit(RIFLE, P, 1, 1);
    w.unit(DUMMY, E, 2, 1);
    assert!(vehicle(&mut w, id).is_some());
    assert_eq!(vehicle(&mut w, id), None);

    let none = "[Tank]\nCrateGoodie=no\n[Rocket]\nCrateGoodie=no\n[Hauler]\nCrateGoodie=no\n\
                [Home]\nCrateGoodie=no\n";
    let mut w = World::new(UNIT, none);
    let id = w.unit(TANK, P, 5, 5);
    assert_eq!(vehicle(&mut w, id), None);

    // `no` in the table keeps vehicles off the water.
    let mut w = World::new(UNIT, "");
    let id = w.unit(BOAT, P, 10, 25);
    assert_eq!(vehicle(&mut w, id), None);
    w.sim.set_credits(9000);
    assert_eq!(vehicle(&mut w, id), None, "a construction vehicle neither");
}

#[test]
fn entries_that_a_mod_turns_on_have_a_stated_outcome() {
    let shown = [Powerup::Invulnerability, Powerup::IonStorm, Powerup::Pod];
    for powerup in Powerup::ALL.into_iter().skip(8) {
        let mut w = only(&format!("{}=1,X,yes,100\n", powerup.name()));
        let id = w.unit(TANK, P, 5, 5);
        let got = w.open(id);
        if shown.contains(&powerup) {
            assert_eq!((got, w.sim.credits()), (powerup, 0));
        } else {
            assert_eq!(got, Powerup::Money, "{powerup:?}");
            assert!(w.sim.credits() >= 2000);
        }
        assert_eq!((w.get(id).hp, w.get(id).boosts), (1000, 0));
    }
}
