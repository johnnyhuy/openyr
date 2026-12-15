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
    capture(&app, "passengers-before");
    app.selected = [guest].into();
    point_at(&mut app, carrier, SIZE);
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
