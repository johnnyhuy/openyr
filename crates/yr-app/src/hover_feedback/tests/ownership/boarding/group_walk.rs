use super::appearance::{paint, van_bank};
use super::*;
use yr_sim::{Fix, INFANTRY_OFFSETS};

fn walkers() -> Session {
    let mut s = fixture("5");
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    s
}

fn add_walkers(s: &mut Session, columns: &[(i32, &[(i32, i32)])]) -> Vec<u32> {
    let kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    let mut people = Vec::new();
    for &(column, slots) in columns {
        for &(dx, dy) in slots {
            let id = s.sim.next_id_peek();
            let x = Fix::from_int(column) + Fix::from_raw(128 + dx);
            let y = Fix::from_int(16) + Fix::from_raw(128 + dy);
            s.step(&[
                Command::Spawn {
                    kind,
                    x,
                    y,
                    loco: Loco::Foot,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]);
            people.push(id);
        }
    }
    people
}

#[test]
fn field_click_and_radar_keep_a_pair_beside_the_trio() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(van_bank()));
    let mut s = walkers();
    let people = add_walkers(
        &mut s,
        &[(14, &INFANTRY_OFFSETS[1..]), (16, &INFANTRY_OFFSETS)],
    );
    app.session = Some(s);
    app.selected = people.iter().copied().collect();
    for (name, dest) in [("field", (18, 13)), ("radar", (16, 16))] {
        let goal = (dest.0 as f32 + 0.5, dest.1 as f32 + 0.5);
        if name == "field" {
            point_cell(&mut app, goal, SIZE);
            assert_eq!(app.cursor_kind(SIZE), Kind::Move);
            click(&mut app);
        } else {
            app.radar_click(goal);
        }
        let (x, y) = App::cell_leptons(goal);
        assert_eq!(
            app.pending,
            people
                .iter()
                .map(|&id| Command::Move { id, x, y })
                .collect::<Vec<_>>()
        );
        app.center_world_at((16., 15.), (SIZE.0 - SIDEBAR_W, SIZE.1));
        app.pointer.inside = false;
        app.order_feedback.clear();
        for n in 0..=56 {
            if n != 0 {
                app.tick_session();
            }
            if n == 12 {
                let frame = paint(&app);
                let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
                let mut restored = walkers();
                snapshot::restore(&mut restored, &bytes).unwrap();
                app.session = Some(restored);
                assert!(paint(&app) == frame);
            }
            capture(&app, &format!("walk-{name}-{n:02}"));
        }
        let s = app.session.as_ref().unwrap();
        let mut stops = std::collections::BTreeSet::new();
        for (i, &id) in people.iter().enumerate() {
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            let expected = if i < 2 { (dest.0 - 1, dest.1) } else { dest };
            assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), expected);
            assert!(u.target.is_none() && stops.insert((u.x, u.y)));
        }
        assert_eq!(app.selected.len(), 5);
        eprintln!("{name} five distinct stops at tick {}", s.sim.tick());
    }
    for &id in &people {
        app.selected.clear();
        point_at(&mut app, id, SIZE);
        paint(&app);
        assert_eq!(app.hover_target(SIZE).unwrap().id, id);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
    }
    let last = *people.last().unwrap();
    point_cell(&mut app, (17.5, 18.5), SIZE);
    click(&mut app);
    assert!(matches!(&app.pending[..],[Command::Move{id,..}] if *id==last));
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    for u in s.sim.units().iter().filter(|u| people.contains(&u.id)) {
        assert_eq!(u.target.is_some(), u.id == last);
    }
}

#[test]
fn a_second_group_click_keeps_the_vans_stop_clear() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(van_bank()));
    let mut s = walkers();
    let people = add_walkers(&mut s, &[(15, &INFANTRY_OFFSETS)]);
    let van = garrison::spawn(&mut s, "MTNK", 22, 16, Loco::Track);
    app.session = Some(s);
    let goal = (18.5, 16.5);
    let (x, y) = App::cell_leptons(goal);
    app.selected = [van].into();
    point_cell(&mut app, goal, SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    assert_eq!(app.pending, [Command::Move { id: van, x, y }]);
    app.tick_session();
    app.selected = people.iter().copied().collect();
    point_cell(&mut app, goal, SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    assert_eq!(
        app.pending,
        people
            .iter()
            .map(|&id| Command::Move { id, x, y })
            .collect::<Vec<_>>()
    );
    app.pointer.inside = false;
    app.order_feedback.clear();
    for n in 0..=64 {
        if n != 0 {
            app.tick_session();
        }
        if n == 9 {
            let frame = paint(&app);
            let mut restored = walkers();
            snapshot::restore(
                &mut restored,
                &snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            )
            .unwrap();
            app.session = Some(restored);
            assert!(paint(&app) == frame);
        }
        capture(&app, &format!("traffic-{n:02}"));
    }
    let s = app.session.as_ref().unwrap();
    let at = |id| {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert!(u.target.is_none());
        (u.x, u.y)
    };
    assert_eq!(at(van), (x, y));
    let stops = people
        .iter()
        .copied()
        .map(at)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(stops.len(), 3);
    assert!(stops
        .iter()
        .all(|(a, b)| (a.to_int_floor(), b.to_int_floor()) != (18, 16)));
    assert_eq!(app.selected, people.into_iter().collect());
}

#[test]
fn field_and_radar_only_order_the_group_on_the_reachable_bank() {
    check_bank_orders(false);
    check_bank_orders(true);
}

fn check_bank_orders(gap: bool) {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    let mut s = walkers();
    let left = add_walkers(&mut s, &[(13, &INFANTRY_OFFSETS), (14, &INFANTRY_OFFSETS)]);
    let right = add_walkers(&mut s, &[(18, &INFANTRY_OFFSETS)]);
    let mut grid = s.sim.terrain().unwrap().clone();
    let wall_height = if gap { 31 } else { 32 };
    for y in 0..wall_height {
        grid.cell_mut(16, y).unwrap().ground = yr_sim::terrain::Ground::Cliff;
    }
    s.sim.set_terrain(grid);
    let saved = snapshot::encode(&s).unwrap();
    let mut restored = walkers();
    snapshot::restore(&mut restored, &saved).unwrap();
    let goal = (20.5, 14.5);
    let (x, y) = App::cell_leptons(goal);
    for session in [s, restored] {
        app.session = Some(session);
        for mixed in [false, true] {
            app.selected = left.iter().copied().collect();
            if mixed {
                app.selected.extend(right.iter().copied());
            }
            let expected: Vec<_> = app
                .selected
                .iter()
                .copied()
                .filter(|id| gap || right.contains(id))
                .map(|id| Command::Move { id, x, y })
                .collect();
            for &id in &app.selected {
                assert_eq!(
                    app.session.as_ref().unwrap().sim.can_move_to(id, x, y),
                    gap || right.contains(&id)
                );
            }
            point_cell(&mut app, goal, SIZE);
            assert_eq!(
                app.cursor_kind(SIZE),
                if expected.is_empty() {
                    Kind::Blocked
                } else {
                    Kind::Move
                }
            );
            click(&mut app);
            assert_eq!(std::mem::take(&mut app.pending), expected);
            app.radar_click(goal);
            assert_eq!(std::mem::take(&mut app.pending), expected);
        }
    }
}
