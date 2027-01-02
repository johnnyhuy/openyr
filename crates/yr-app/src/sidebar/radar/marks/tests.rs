use super::*;
use yr_rules::Decimal;
use yr_sim::{terrain::Loco, Command, TerrainGrid, OWNER_ENEMY};

const TANK: u32 = 1;
const MINER: u32 = 2;
const FOE: u32 = 3;
const PLANT: u32 = 4;
const LAB: u32 = 5;

fn rules() -> RadarEvents {
    let n = |text| Decimal::parse(text);
    RadarEvents {
        suppression: vec![8, 8, 8, 8, 8, 6],
        visible: vec![20; 6],
        lasts: vec![40; 6],
        min_radius: n("8"),
        speed: n("2"),
        rotation: n(".05"),
        color: n(".1"),
        flash_frame: Some(7),
        combat_flash: Some(21),
    }
}

/// Two of the player's units, one enemy, and a building of each.
fn field() -> (Sim, Marks) {
    let mut sim = Sim::new(3);
    sim.set_terrain(TerrainGrid::new(0, 0, 60, 60));
    let spawn = |x: i32| Command::Spawn {
        kind: 0,
        x: Fix::from_int(x),
        y: Fix::from_int(10),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    };
    let owner = |id, owner| Command::AssignOwner { id, owner };
    let build = |x, owner| Command::PlaceBuilding {
        kind: 0,
        x,
        y: 30,
        w: 2,
        h: 2,
        hp: 100,
        armor: 0,
        power: 0,
        owner,
        role: Role::Combat,
    };
    sim.step(&[
        spawn(5),
        spawn(25),
        spawn(45),
        owner(TANK, OWNER_PLAYER),
        owner(MINER, OWNER_PLAYER),
        owner(FOE, OWNER_ENEMY),
        Command::AssignRole {
            id: MINER,
            role: Role::Harvester,
        },
        build(5, OWNER_PLAYER),
        build(45, OWNER_ENEMY),
    ]);
    sim.drain_events();
    (sim, Marks::new(&rules()))
}

fn hit(target: u32, building_owner: Option<u8>) -> Event {
    Event::Hit {
        target,
        damage: 5,
        building_owner,
    }
}

fn places(marks: &Marks) -> Vec<(Kind, (f32, f32))> {
    marks.recent.iter().map(|m| (m.kind, m.at)).collect()
}

#[test]
fn attacks_and_news_of_the_player_leave_marks_of_their_kind() {
    let (sim, mut marks) = field();
    let before = sim.save_bytes().unwrap();
    marks.update(
        &sim,
        &[
            hit(TANK, None),
            hit(MINER, None),
            hit(PLANT, Some(OWNER_PLAYER)),
            hit(FOE, None),
            hit(LAB, Some(OWNER_ENEMY)),
            Event::Hit {
                target: MINER,
                damage: -5,
                building_owner: None,
            },
            Event::Produced { id: FOE, kind: 0 },
        ],
    );
    assert_eq!(
        places(&marks),
        [
            (Kind::Base, (6.0, 31.0)),
            (Kind::Harvester, (25.0, 10.0)),
            (Kind::Combat, (5.0, 10.0)),
        ]
    );
    for id in [TANK, MINER, PLANT] {
        assert!(marks.flash(id).is_some());
    }
    assert!(marks.flash(FOE).is_none() && marks.flash(LAB).is_none());
    marks.clear();
    marks.update(
        &sim,
        &[
            Event::Produced { id: TANK, kind: 0 },
            Event::BuildingCaptured { id: PLANT, kind: 0 },
        ],
    );
    assert_eq!(
        places(&marks),
        [
            (Kind::Noncombat, (6.0, 31.0)),
            (Kind::Noncombat, (5.0, 10.0)),
        ]
    );
    assert_eq!(sim.save_bytes().unwrap(), before);
}

/// The shot that kills leaves only its report behind.
#[test]
fn the_last_hit_is_marked_where_the_unit_or_building_stood() {
    let (sim, mut marks) = field();
    let fatal = |target, owner, x| Event::FatalHit {
        target,
        kind: 0,
        owner,
        facing: 0,
        x: Fix::from_int(x),
        y: Fix::from_int(3),
        origin: None,
    };
    marks.update(
        &sim,
        &[
            hit(90, None),
            fatal(90, OWNER_PLAYER, 12),
            hit(91, None),
            fatal(91, OWNER_ENEMY, 30),
            hit(92, Some(OWNER_PLAYER)),
            fatal(92, OWNER_PLAYER, 50),
        ],
    );
    assert_eq!(
        places(&marks),
        [(Kind::Base, (50.0, 3.0)), (Kind::Combat, (12.0, 3.0))]
    );
}

#[test]
fn a_mark_near_one_of_its_kind_is_left_out_while_that_one_lasts() {
    let (mut sim, mut marks) = field();
    let start = sim.tick();
    marks.add(Kind::Combat, (10.0, 10.0), start);
    marks.add(Kind::Combat, (18.0, 10.0), start);
    assert_eq!(marks.recent.len(), 1, "eight cells are too close");
    marks.add(Kind::Base, (10.0, 10.0), start);
    assert_eq!(marks.recent.len(), 2, "another kind has room");
    for age in 1..=40 {
        marks.add(Kind::Combat, (4.0, 10.0), sim.tick());
        assert_eq!(marks.recent.len(), 2, "{age}");
        sim.step(&[]);
        marks.update(&sim, &[]);
    }
    assert!(marks.recent.is_empty(), "both are over");
    marks.add(Kind::Combat, (4.0, 10.0), sim.tick());
    assert_eq!(marks.recent.len(), 1);
    let mut none = Marks::new(&RadarEvents {
        lasts: vec![0, 40],
        ..rules()
    });
    none.update(&sim, &[hit(TANK, None), hit(PLANT, Some(OWNER_PLAYER))]);
    assert_eq!(none.next(), None, "the rules give these no time");
}

/// What Space has shown already is not shown again when other marks end.
#[test]
fn space_keeps_its_place_when_a_mark_ends() {
    let (mut sim, _) = field();
    let mut lasts = vec![40; 6];
    lasts[Kind::Base as usize] = 1;
    let mut marks = Marks::new(&RadarEvents { lasts, ..rules() });
    for (n, kind) in [Kind::Combat, Kind::Harvester, Kind::Base]
        .into_iter()
        .enumerate()
    {
        marks.add(kind, (n as f32, 0.0), sim.tick());
    }
    assert_eq!(
        (marks.next(), marks.next()),
        (Some((2.0, 0.0)), Some((1.0, 0.0)))
    );
    sim.step(&[]);
    marks.update(&sim, &[]);
    assert_eq!(
        (marks.next(), marks.next()),
        (Some((0.0, 0.0)), Some((1.0, 0.0)))
    );
}

#[test]
fn space_starts_at_the_newest_mark_and_goes_back() {
    let (_, mut marks) = field();
    assert_eq!(marks.next(), None);
    for n in 0..10 {
        marks.add(Kind::Combat, (n as f32 * 20.0, 0.0), 1);
    }
    let seen: Vec<_> = (0..9).map(|_| marks.next().unwrap().0 / 20.0).collect();
    assert_eq!(seen, [9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 9.0]);
    marks.add(Kind::Base, (7.0, 7.0), 2);
    assert_eq!(marks.next(), Some((7.0, 7.0)));
}

#[test]
fn a_rectangle_closes_in_turns_and_goes_at_its_time() {
    let (mut sim, mut marks) = field();
    marks.update(&sim, &[hit(TANK, None)]);
    let radius = |marks: &Marks| {
        let shapes = marks.shapes(|_| (100, 100));
        shapes.first().map(|(corners, color)| {
            let (x, y) = corners[0];
            ((x - 100.0).hypot(y - 100.0).round(), *corners, *color)
        })
    };
    let (first, corners, color) = radius(&marks).unwrap();
    assert_eq!((first, color), (70.0, [255, 0, 0, 255]));
    let mut last = (first, corners);
    for age in 1..20 {
        sim.step(&[]);
        marks.update(&sim, &[]);
        let (size, corners, color) = radius(&marks).unwrap();
        assert_eq!(size, (70.0 - 2.0 * age as f32).max(8.0));
        assert_ne!(corners, last.1);
        assert!((127..=255).contains(&color[0]) && color[1..3] == [0, 0]);
        last = (size, corners);
    }
    sim.step(&[]);
    marks.update(&sim, &[]);
    assert!(radius(&marks).is_none(), "twenty ticks are over");
    assert_eq!(marks.next(), Some((5.0, 10.0)), "Space still knows it");
}

/// A map can set any number, and the radar has only so many pixels.
#[test]
fn a_huge_radius_stays_as_large_as_the_radar() {
    let (sim, _) = field();
    let min_radius = Decimal::parse("1000000");
    let mut marks = Marks::new(&RadarEvents {
        min_radius,
        ..rules()
    });
    marks.update(&sim, &[hit(TANK, None)]);
    let corner = marks.shapes(|_| (0, 0))[0].0[0];
    assert!(corner.0.hypot(corner.1) < 71.0, "{corner:?}");
}

#[test]
fn an_attacked_object_flashes_and_a_loaded_match_starts_clean() {
    let (mut sim, mut marks) = field();
    marks.update(&sim, &[hit(TANK, None)]);
    let mut lit = vec![];
    for _ in 0..25 {
        lit.push(marks.flash(TANK).is_some());
        sim.step(&[]);
        // A second hit does not start the flash again.
        let again = (lit.len() == 8).then(|| hit(TANK, None));
        marks.update(&sim, again.as_slice());
    }
    let on = |from: usize, to: usize, state| lit[from..to].iter().all(|&l| l == state);
    assert!(on(0, 7, true) && on(7, 14, false) && on(14, 21, true) && on(21, 25, false));
    // A gap in the ticks is another match or another save.
    sim.step(&[]);
    sim.step(&[]);
    marks.update(&sim, &[]);
    assert_eq!(marks.next(), None);
}
