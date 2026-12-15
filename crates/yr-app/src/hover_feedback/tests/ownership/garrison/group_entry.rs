use super::*;

#[test]
fn mixed_selection_preserves_an_existing_approach_and_moves_the_vehicle() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    let mut s = fixture("2");
    s.sim.set_ai(None);
    let host = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_NEUTRAL)
        .unwrap()
        .id;
    let first = spawn(&mut s, "E1", 14, 17, Loco::Foot);
    let second = spawn(&mut s, "E1", 14, 19, Loco::Foot);
    let vehicle = spawn(&mut s, "MTNK", 16, 21, Loco::Track);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.session = Some(s);
    app.selected = [first].into();
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    click(&mut app);
    app.tick_session();
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut restored = fixture("2");
    snapshot::restore(&mut restored, &saved).unwrap();
    app.session = Some(restored);
    app.selected = [first, second, vehicle].into();
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    click(&mut app);
    assert!(matches!(app.pending.as_slice(), [
        Command::EnterBuilding { id, building },
        Command::Move { id: accompanying, .. }
    ] if (*id,*building,*accompanying)==(second,host,vehicle)));
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Approach building order sent (2 units)")
    );
    capture(&app, "group-order");
    app.tick_session();
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    capture(&app, "group-walking");
    for _ in 0..60 {
        app.tick_session();
    }
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(host).len(), 2);
    assert_eq!(app.selected, [vehicle].into());
    let truck = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|u| u.id == vehicle)
        .unwrap();
    assert!(truck.target.is_none());
    assert_ne!((truck.x.to_int_floor(), truck.y.to_int_floor()), (16, 21));
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    capture(&app, "group-inside");
}

#[test]
fn occupied_office_offers_selection_when_the_group_cannot_use_a_place() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    let mut s = fixture("2");
    s.sim.set_ai(None);
    let host = 1;
    let first = spawn(&mut s, "E1", 18, 18, Loco::Foot);
    let walker = spawn(&mut s, "E1", 14, 19, Loco::Foot);
    let spare = spawn(&mut s, "E1", 14, 21, Loco::Foot);
    let vehicle = spawn(&mut s, "MTNK", 16, 21, Loco::Track);
    s.sim.step(&[Command::EnterBuilding {
        id: first,
        building: host,
    }]);
    assert_eq!(s.sim.occupants(host).len(), 1);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.session = Some(s);
    app.selected = [vehicle].into();
    point_at(&mut app, host, size);
    capture(&app, "office-vehicle");
    assert_eq!(app.cursor_kind(size), Kind::Select);
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert!(app.pending.is_empty());

    app.selected = [vehicle, walker].into();
    assert_eq!(app.cursor_kind(size), Kind::Blocked);
    capture(&app, "office-enter");
    click(&mut app);
    assert!(matches!(app.pending.as_slice(), [
        Command::EnterBuilding { id, building },
        Command::Move { id: accompanying, .. }
    ] if (*id,*building,*accompanying)==(walker,host,vehicle)));
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Approach building order sent (2 units)")
    );
    app.selected = [spare].into();
    app.tick_session();
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    assert_eq!(app.session.as_ref().unwrap().sim.occupants(host).len(), 1);
    for _ in 0..30 {
        app.tick_session();
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.occupants(host).len(), 2);
    let saved = snapshot::encode(s).unwrap();
    let mut restored = fixture("2");
    snapshot::restore(&mut restored, &saved).unwrap();
    app.session = Some(restored);
    app.order_feedback.clear();
    app.attack_move = true;
    assert_ne!(app.cursor_kind(size), Kind::Select);
    app.attack_move = false;
    capture(&app, "office-full");
    assert_eq!(app.cursor_kind(size), Kind::Select);
    assert_eq!(app.hover_target(size).unwrap().id, host);
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert!(app.pending.is_empty());
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    capture(&app, "office-selected");
    click(&mut app);
    assert_eq!(app.pending, [Command::Evacuate { building: host }]);
    app.tick_session();
    assert!(app.session.as_ref().unwrap().sim.occupants(host).is_empty());
    app.selected = [spare].into();
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    capture(&app, "office-reenter");
}

#[test]
fn neutral_bunker_accepts_a_second_side_but_never_offers_evacuation() {
    let size = (800, 600);
    let host = 1;
    let make = || {
        session_with_rules(
            "[Structures]\n0=Neutral,GAPOWR,256,19,18,0\n",
            "[E1]\nOccupier=yes\n[GAPOWR]\nTechLevel=1\nCanBeOccupied=yes\nMaxNumberOccupants=2\n",
        )
    };
    let mut s = make();
    s.sim.set_ai(None);
    let rival = spawn(&mut s, "E1", 18, 18, Loco::Foot);
    let walker = spawn(&mut s, "E1", 14, 20, Loco::Foot);
    s.sim.step(&[
        Command::AssignOwner {
            id: rival,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::EnterBuilding {
            id: rival,
            building: host,
        },
    ]);
    let spare = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    s.sim.step(&armed_scout(kind, spare));
    assert_eq!(s.sim.occupants(host).len(), 1);

    let (mut app, _, _) = scene(size);
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.session = Some(s);
    app.selected = [walker].into();
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    capture(&app, "bunker-entry");
    click(&mut app);
    for _ in 0..30 {
        app.tick_session();
    }
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut restored = make();
    snapshot::restore(&mut restored, &saved).unwrap();
    assert_eq!(restored.sim.occupants(host).len(), 2);
    assert_eq!(
        yr_app::animation::garrison_owner(&restored.sim, &restored.sim.buildings()[0]),
        Some(OWNER_NEUTRAL)
    );
    app.session = Some(restored);
    app.order_feedback.clear();
    app.selected = [spare].into();
    assert_eq!(app.cursor_kind(size), Kind::Attack);
    capture(&app, "bunker-full");
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::Attack {
            id: spare,
            target: host
        }]
    );
    app.pending.clear();
    app.selected.clear();
    click(&mut app);
    assert_eq!(app.selected, [host].into());
    assert_eq!(app.cursor_kind(size), Kind::Pointer);
    capture(&app, "bunker-inspect");
    click(&mut app);
    press_key(&mut app, KeyCode::KeyD);
    assert!(app.pending.is_empty());
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Cannot evacuate this building")
    );
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
}

#[test]
fn retail_office_preserves_the_second_place_at_the_office_door() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let start = || {
        super::super::mobile_opening::match_on_map_with_seed(
            dir.to_str().unwrap(),
            "XMP29U2.MAP",
            Country::America,
            0,
            42,
        )
    };
    let mut s = start();
    let host = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (70, 37))
        .unwrap()
        .id;
    let kind = s.kinds.iter().position(|id| id == "E1").unwrap() as u16;
    // Isolate the shared approach on the installed map. The follower
    // walks four times as fast to catch the leader on the last step.
    for u in s.sim.units() {
        let pos = (u.x.to_int_floor(), u.y.to_int_floor());
        assert!(![(70, 34), (70, 35), (70, 36), (71, 36)].contains(&pos));
    }
    let first = s.sim.next_id_peek();
    let second = first + 1;
    let mut commands = Vec::new();
    for (id, y, speed) in [(first, 35, 64), (second, 34, 256)] {
        commands.push(Command::Spawn {
            kind,
            x: Fix::from_int(70) + Fix::from_raw(128),
            y: Fix::from_int(y) + Fix::from_raw(128),
            loco: Loco::Foot,
            speed: Fix::from_raw(speed),
            hp: 100,
            armor: 0,
            weapon: None,
        });
        commands.push(Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        });
    }
    // Leave the adjacent entrance occupied so both routes finish at (70, 36).
    commands.push(Command::Spawn {
        kind,
        x: Fix::from_int(71) + Fix::from_raw(128),
        y: Fix::from_int(36) + Fix::from_raw(128),
        loco: Loco::Foot,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    });
    s.step(&commands);
    let action = yr_app::interaction::at(
        &s,
        &[first, second].into(),
        (70, 37),
        false,
        false,
        sidebar::ServiceMode::None,
    );
    assert_eq!(action.cursor, Kind::Enter);
    assert_eq!(
        action.commands,
        [first, second].map(|id| Command::EnterBuilding { id, building: host })
    );
    let private = std::env::var_os("OPENYR_GROUP_PRIVATE").map(PathBuf::from);
    let capture = |s: &Session, stage: &str| {
        if let Some(path) = &private {
            std::fs::create_dir_all(path).unwrap();
            snapshot::save(s, &path.join(format!("{stage}.oyrsave"))).unwrap();
        }
    };
    for step in 1..=20 {
        s.step(if step == 1 { &action.commands } else { &[] });
        s.sim.drain_events();
        if private.is_some() {
            let positions = [first, second].map(|id| {
                s.sim
                    .units()
                    .iter()
                    .find(|u| u.id == id)
                    .map_or(-1, |u| u.y.raw())
            });
            println!(
                "office {} {} {} {} {}",
                step,
                s.sim.tick(),
                positions[0],
                positions[1],
                s.sim.occupants(host).len()
            );
        }
        match step {
            1 => {
                for id in [first, second] {
                    let walker = s.sim.units().iter().find(|u| u.id == id).unwrap();
                    assert_eq!(walker.path.back(), Some(&(70, 36)));
                }
                capture(&s, "approach")
            }
            12 => {
                let follower = s.sim.units().iter().find(|u| u.id == second).unwrap();
                assert_eq!(follower.path.back(), Some(&(70, 36)));
                assert!(s.sim.occupants(host).is_empty());
                capture(&s, "waiting");
                let bytes = snapshot::encode(&s).unwrap();
                s = start();
                snapshot::restore(&mut s, &bytes).unwrap();
                assert_eq!(snapshot::encode(&s).unwrap(), bytes);
            }
            16 => {
                assert_eq!(s.sim.occupants(host).len(), 1);
                assert_eq!(s.sim.occupants(host)[0].id, first);
                capture(&s, "first");
            }
            20 => capture(&s, "both"),
            _ => {}
        }
    }
    assert_eq!(
        s.sim
            .occupants(host)
            .iter()
            .map(|u| u.id)
            .collect::<Vec<_>>(),
        [first, second]
    );
}
