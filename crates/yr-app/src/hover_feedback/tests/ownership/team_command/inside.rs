use super::*;
use yr_sim::terrain::Loco;

const SIZE: (u32, u32) = (800, 600);

#[test]
fn recalling_another_team_during_an_office_visit_keeps_the_walkers() {
    for check_other_team in [false, true] {
        let (mut app, _, _) = scene(SIZE);
        boarding::prepare_scene(&mut app);
        app.sprites = Some(std::cell::RefCell::new(garrison::house_with_courier()));
        app.view.zoom = 2.;
        let mut s = garrison::fixture("2");
        s.sim.set_ai(None);
        s.sim.set_field_timing(vec![5; s.kinds.len()]);
        let people =
            [(16, 18), (16, 19)].map(|(x, y)| garrison::spawn(&mut s, "E1", x, y, Loco::Foot));
        let other = garrison::spawn(&mut s, "E1", 18, 15, Loco::Foot);
        app.session = Some(s);
        app.selected = [other].into();
        assign(&mut app, KeyCode::Digit2);
        app.selected = people.into();
        assign(&mut app, KeyCode::Digit1);
        point_at(&mut app, 1, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
        click(&mut app);
        app.order_feedback.clear();
        app.pointer.inside = false;
        for n in 0..=28 {
            if n > 0 {
                app.tick_session();
            }
            if check_other_team {
                capture(&app, &format!("office-in-{n:02}"));
            }
        }
        assert_eq!(app.session.as_ref().unwrap().sim.occupants(1).len(), 2);
        assert!(app.selected.is_empty());
        if check_other_team {
            let before = saved(&app);
            tap(&mut app, KeyCode::Digit2);
            assert_eq!(app.selected, [other].into());
            assert!(saved(&app) == before);
            capture(&app, "office-other");
            let camera = (app.view.cam_x, app.view.cam_y);
            for _ in 0..2 {
                tap(&mut app, KeyCode::Digit1);
                assert!(app.selected.is_empty() && app.pending.is_empty());
                assert_eq!((app.view.cam_x, app.view.cam_y), camera);
            }
            assert_eq!(
                app.groups.message(Instant::now()),
                Some("Team 1 has no units on the field")
            );
            assert!(saved(&app) == before);
            capture(&app, "office-inside");
        }
        app.selected.clear();
        point_at(&mut app, 1, SIZE);
        click(&mut app);
        assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
        click(&mut app);
        app.order_feedback.clear();
        app.pointer.inside = false;
        for n in 0..=20 {
            if n > 0 {
                app.tick_session();
            }
            if check_other_team {
                capture(&app, &format!("office-out-{n:02}"));
            }
        }
        let before = saved(&app);
        tap(&mut app, KeyCode::Digit1);
        if check_other_team {
            capture(&app, "office-recall");
        }
        assert_eq!(
            app.selected,
            people.into(),
            "used the second key: {check_other_team}"
        );
        assert!(app.pending.is_empty());
        assert!(saved(&app) == before);
        point_cell(&mut app, (15.5, 17.5), SIZE);
        click(&mut app);
        assert_eq!(app.pending.len(), 2);
        assert!(app
            .pending
            .iter()
            .all(|cmd| matches!(cmd,Command::Move{id,..} if people.contains(id))));
    }
}

#[test]
fn a_passenger_returns_to_the_team_after_a_partial_recall() {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    let mut s = session_with_rules("", "[MTNK]\nPassengers=1\nSizeLimit=1\n[E1]\nSize=1\n");
    s.sim.set_ai(None);
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    let carrier = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let guest = garrison::spawn(&mut s, "E1", 17, 16, Loco::Foot);
    let other = garrison::spawn(&mut s, "E1", 14, 16, Loco::Foot);
    app.session = Some(s);
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map("")));
    app.selected = [carrier].into();
    assign(&mut app, KeyCode::Digit2);
    app.selected = [guest, other].into();
    assign(&mut app, KeyCode::Digit5);
    point_at(&mut app, carrier, SIZE);
    capture(&app, "passengers-before");
    app.selected = [guest].into();
    click(&mut app);
    assert_eq!(app.pending, [Command::Board { id: guest, carrier }]);
    app.tick_session();
    assert_eq!(
        app.session.as_ref().unwrap().sim.passengers(carrier).len(),
        1
    );
    let before = saved(&app);
    tap(&mut app, KeyCode::Digit2);
    assert_eq!(app.selected, [carrier].into());
    assert_eq!(app.groups.number(guest), Some(5));
    tap(&mut app, KeyCode::Digit5);
    assert_eq!(app.selected, [other].into());
    capture(&app, "passengers-split");
    let action = app.world_action(app.cursor).unwrap();
    assert!(action.commands.is_empty());
    tap(&mut app, KeyCode::Digit2);
    assert_eq!(app.selected, [carrier].into());
    assert!(app.pending.is_empty());
    assert!(saved(&app) == before);
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Unload { id: carrier }]);
    for _ in 0..40 {
        app.tick_session();
    }
    assert!(app
        .session
        .as_ref()
        .unwrap()
        .sim
        .passengers(carrier)
        .is_empty());
    tap(&mut app, KeyCode::Digit5);
    assert_eq!(app.selected, [guest, other].into());
    capture(&app, "passengers-recalled");
}

#[test]
fn the_last_passenger_returns_to_their_team_first() {
    // The first two sequences match the numbered trials in docs/formats/rules.md.
    check_exit_order("turn", 0, [0, 1, 2]);
    check_exit_order("straight", 32, [2, 0, 1]);
    check_exit_order("recall", 32, [1, 2, 0]);
}

fn check_exit_order(label: &str, facing: u8, arrivals: [usize; 3]) {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map("")));
    let mut s = session_with_rules("", "[MTNK]\nPassengers=3\nSizeLimit=1\n[E1]\nSize=1\n");
    s.sim.set_ai(None);
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    let carrier = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let people = [(18, 15), (19, 16), (17, 16)]
        .map(|(x, y)| garrison::spawn(&mut s, "E1", x, y, Loco::Foot));
    s.step(&[Command::SetMapUnitFacing {
        id: carrier,
        facing,
    }]);
    app.session = Some(s);
    for (i, id) in people.into_iter().enumerate() {
        app.selected = [id].into();
        assign(&mut app, DIGITS[i]);
    }
    for i in arrivals {
        tap(&mut app, DIGITS[i]);
        assert_eq!(app.selected, [people[i]].into());
        point_at(&mut app, carrier, SIZE);
        click(&mut app);
        assert_eq!(
            app.pending,
            [Command::Board {
                id: people[i],
                carrier
            }]
        );
        app.tick_session();
        assert!(app.selected.is_empty());
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.sim
            .passengers(carrier)
            .iter()
            .map(|u| u.id)
            .collect::<Vec<_>>(),
        arrivals.map(|i| people[i])
    );
    app.selected = [carrier].into();
    app.pointer.inside = false;
    press_key(&mut app, KeyCode::KeyD);
    assert_eq!(app.pending, [Command::Unload { id: carrier }]);
    let mut remaining = people.len();
    for step in 0..=52 {
        if step > 0 {
            app.tick_session();
        }
        let aboard = app.session.as_ref().unwrap().sim.passengers(carrier);
        if aboard.len() != remaining {
            remaining -= 1;
            assert_eq!(aboard.len(), remaining);
            let before = saved(&app);
            for (offset, i) in arrivals.into_iter().enumerate() {
                tap(&mut app, DIGITS[i]);
                assert_eq!(app.selected.contains(&people[i]), offset >= remaining);
            }
            let i = arrivals[remaining];
            tap(&mut app, DIGITS[i]);
            assert_eq!(app.selected, [people[i]].into());
            assert!(app.pending.is_empty() && saved(&app) == before);
            // Repeated team keys can centre the camera on a walker.
            app.center_world_at((18., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
        }
        capture(&app, &format!("exit-{label}-{step:02}"));
    }
    assert_eq!(remaining, 0);
    let s = app.session.as_ref().unwrap();
    for (n, i) in arrivals.into_iter().rev().enumerate() {
        let u = s.sim.units().iter().find(|u| u.id == people[i]).unwrap();
        let expected = if facing == 0 && n == 0 {
            (18, 18)
        } else {
            (16, 18)
        };
        assert_eq!(
            (u.x.to_int_floor(), u.y.to_int_floor()),
            expected,
            "{label} team {}",
            i + 1
        );
    }
}

#[test]
fn the_last_added_team_gets_the_seat_and_both_people_start_walking() {
    let make = || {
        let mut s = session_with_rules("", "[MTNK]\nPassengers=1\nSizeLimit=1\n[E1]\nSize=1\n");
        s.sim.set_ai(None);
        s.sim.set_field_timing(vec![5; s.kinds.len()]);
        s
    };
    for (label, far_first, cancel) in [
        ("far", true, false),
        ("near", false, false),
        ("stop", true, true),
    ] {
        let (mut app, _, _) = scene(SIZE);
        boarding::prepare_scene(&mut app);
        app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map("")));
        let mut s = make();
        let carrier = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        let near = garrison::spawn(&mut s, "E1", 18, 19, Loco::Foot);
        let far = garrison::spawn(&mut s, "E1", 12, 16, Loco::Foot);
        app.session = Some(s);
        for (id, key) in [(far, KeyCode::Digit1), (near, KeyCode::Digit2)] {
            app.selected = [id].into();
            assign(&mut app, key);
        }
        let (first, second, reserved, waiting) = if far_first {
            (KeyCode::Digit2, KeyCode::Digit1, far, near)
        } else {
            (KeyCode::Digit1, KeyCode::Digit2, near, far)
        };
        let before = saved(&app);
        tap(&mut app, first);
        app.shift = true;
        tap(&mut app, second);
        app.shift = false;
        point_at(&mut app, carrier, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
        capture(&app, &format!("race-{label}-00"));
        click(&mut app);
        assert_eq!(
            app.pending,
            [reserved, waiting].map(|id| Command::Board { id, carrier })
        );
        assert!(saved(&app) == before);
        app.order_feedback.clear();
        let (traveller, outside) = if cancel {
            (waiting, reserved)
        } else {
            (reserved, waiting)
        };
        let mut copy = make();
        let mut boarded = false;
        for n in 1..=32 {
            if cancel && n == 15 {
                tap(&mut app, second);
                tap(&mut app, KeyCode::KeyS);
                assert_eq!(app.pending, [Command::Stop { id: reserved }]);
            }
            let commands = app.pending.clone();
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            if n == 1 {
                assert!(s
                    .sim
                    .units()
                    .iter()
                    .filter(|u| [near, far].contains(&u.id))
                    .all(|u| u.target.is_some()));
                yr_app::snapshot::restore(&mut copy, &saved(&app)).unwrap();
            } else {
                copy.step(&commands);
                // The app drains events for effects and audio at the end of each tick.
                let entries = copy.sim.drain_events().into_iter().filter(|e| {
                    matches!(e, yr_sim::Event::Passenger { carrier: id, entered: true, .. } if *id == carrier)
                }).count();
                assert_eq!(
                    entries,
                    usize::from(!boarded && !s.sim.passengers(carrier).is_empty())
                );
                assert!(yr_app::snapshot::encode(&copy).unwrap() == saved(&app));
            }
            capture(&app, &format!("race-{label}-{n:02}"));
            if s.sim.passengers(carrier).is_empty() {
                assert_eq!(app.selected, [near, far].into());
                assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
            } else {
                assert_eq!(s.sim.passengers(carrier)[0].id, traveller);
                assert_eq!(app.selected, [outside].into());
                assert_eq!(app.cursor_kind(SIZE), Kind::NoEnter);
                if !boarded {
                    eprintln!("{label} boarded on tick {}", s.sim.tick());
                    boarded = true;
                }
            }
        }
        assert!(boarded);
        click(&mut app);
        assert!(app.pending.is_empty());
        assert_eq!(app.selected, [outside].into());
        point_cell(&mut app, (14.5, 17.5), SIZE);
        click(&mut app);
        assert!(matches!(app.pending.as_slice(), [Command::Move { id, .. }] if *id == outside));
    }
}
