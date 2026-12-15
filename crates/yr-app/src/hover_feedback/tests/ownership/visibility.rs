use super::*;
use yr_sim::{terrain::Loco, CellKnowledge, OWNER_ENEMY, OWNER_PLAYER};

#[test]
fn battlefield_contacts_follow_current_sight_through_scouting_and_restore() {
    let size = (640, 480);
    let (mut app, own, enemy) = scene(size);
    let background = [30, 40, 30, 255];
    let map = app.map.as_mut().unwrap();
    map.rgba = background.repeat((map.width * map.height) as usize);
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    let building = session.sim.next_id_peek();
    session.sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 8,
        y: 5,
        w: 2,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    }]);
    session.sim.enable_exploration(vec![2; session.kinds.len()]);
    let scout = session.sim.next_id_peek();

    for (phase, knowledge) in [
        ("00-unexplored", CellKnowledge::Unexplored),
        ("01-scouting", CellKnowledge::Visible),
        ("02-explored", CellKnowledge::Explored),
        ("03-restored", CellKnowledge::Explored),
        ("04-fog-enabled", CellKnowledge::Explored),
    ] {
        let session = app.session.as_mut().unwrap();
        match phase {
            "01-scouting" => session.sim.step(&[
                Command::Spawn {
                    kind: 0,
                    x: Fix::from_int(7),
                    y: Fix::from_int(4),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id: scout,
                    owner: OWNER_PLAYER,
                },
            ]),
            "02-explored" => session.sim.step(&[Command::Remove { id: scout }]),
            "03-restored" => {
                let saved = yr_app::snapshot::encode(session).unwrap();
                let mut restored =
                    super::session_with_rules("", "[MultiplayerDialogSettings]\nFogOfWar=no");
                yr_app::snapshot::restore(&mut restored, &saved).unwrap();
                assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), saved);
                *session = restored;
            }
            "04-fog-enabled" => session.explored_terrain_fog = true,
            _ => (),
        }
        let visible = matches!(phase, "01-scouting" | "03-restored");
        assert_eq!(session.explored_terrain_fog, phase != "03-restored");
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 8, 4),
            Some(knowledge)
        );
        assert_eq!(
            session.sim.cell_knowledge(OWNER_ENEMY, 8, 4),
            Some(CellKnowledge::Visible)
        );
        assert_eq!(
            session.sim.cell_knowledge(OWNER_PLAYER, 9, 5),
            Some(CellKnowledge::Unexplored)
        );
        assert_eq!(ServiceMode::Repair.target(session, (9, 5)), None);
        assert_eq!(
            ServiceMode::Repair.target(session, (8, 5)),
            visible.then_some(building),
        );
        let saved = yr_app::snapshot::encode(session).unwrap();
        let enemy_color = selected_owner_col(Some(session), OWNER_ENEMY);
        assert_eq!(app.selected, [own].into());
        point_at(&mut app, enemy, size);

        let mut world = vec![0; (size.0 * size.1 * 4) as usize];
        let without_marker = Instant::now() + Duration::from_secs(3);
        app.pointer.inside = false;
        app.compose_at(&mut world, size.0, size.1, without_marker);
        let center = ((size.1 / 2 * size.0 + (size.0 - SIDEBAR_W) / 2) * 4) as usize;
        assert_eq!(
            &world[center..center + 4],
            if visible { &enemy_color } else { &background }
        );

        app.pointer.inside = true;
        assert_eq!(app.cursor_kind(size) == Kind::Attack, visible);
        assert_eq!(
            app.hover_target(size).map(|target| target.id),
            visible.then_some(enemy)
        );
        let mut bracket = vec![0; world.len()];
        app.draw_target_status(
            &mut bracket,
            size,
            Target {
                id: enemy,
                color: ENEMY_COL,
            },
            false,
        );
        assert_eq!(bracket.iter().any(|&v| v != 0), visible);
        // Save the current feedback for checks after sight is lost. A hidden
        // contact may resolve to a ground order, which replaces the notice.
        let mut marker = vec![0; world.len()];
        if !visible {
            app.draw_order_marker(&mut marker, size, Instant::now());
            assert!(marker.iter().all(|&v| v == 0));
        }
        capture(&app, phase);
        let prior_feedback = std::mem::take(&mut app.order_feedback);
        click(&mut app);
        let attack = Command::Attack {
            id: own,
            target: enemy,
        };
        assert_eq!(app.pending.contains(&attack), visible);
        if visible {
            assert_eq!(app.pending, [attack]);
            app.draw_order_marker(&mut marker, size, Instant::now());
            assert!(marker.iter().any(|&v| v != 0));
        } else {
            app.order_feedback = prior_feedback;
        }
        app.pending.clear();

        point_cell(&mut app, (9.5, 5.5), size);
        assert!(app.hover_target(size).is_none());
        assert_ne!(app.cursor_kind(size), Kind::Attack);
        point_cell(&mut app, (8.5, 5.5), size);
        assert_eq!(
            app.hover_target(size).map(|target| target.id),
            visible.then_some(building)
        );
        assert_eq!(app.cursor_kind(size) == Kind::Attack, visible);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        eprintln!("{phase}: {knowledge:?}, contact/target marker visible = {visible}");
    }
}

#[test]
fn opening_sight_hides_contacts_and_orders_one_cell_past_the_edge() {
    let size = (800, 500);
    let (mut app, own, _) = scene(size);
    let s = app.session.as_mut().unwrap();
    s.sim.set_ai(None);
    let clear: Vec<_> = s
        .sim
        .buildings()
        .iter()
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    s.sim.step(&clear);
    let mut contacts = Vec::new();
    for y in [5, 6] {
        let id = s.sim.next_id_peek();
        s.sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(10),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            },
        ]);
        contacts.push(id);
    }
    s.sim.enable_exploration_with_geometry(
        vec![6; s.kinds.len()],
        yr_sim::exploration::SightGeometry::Octagonal,
    );
    let bytes = yr_app::snapshot::encode(s).unwrap();
    for restore in [false, true] {
        if restore {
            yr_app::snapshot::restore(app.session.as_mut().unwrap(), &bytes).unwrap();
        }
        for (i, &target) in contacts.iter().enumerate() {
            point_at(&mut app, target, size);
            let visible = i == 0;
            assert_eq!(
                app.hover_target(size).map(|t| t.id),
                visible.then_some(target)
            );
            let action = app.world_action(app.cursor).unwrap();
            assert_eq!(action.cursor == Kind::Attack, visible);
            assert_eq!(
                action
                    .commands
                    .contains(&Command::Attack { id: own, target }),
                visible
            );
        }
    }
}

mod routes;
