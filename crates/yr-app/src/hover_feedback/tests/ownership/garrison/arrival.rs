use super::*;
use std::collections::BTreeSet;

#[test]
fn office_group_arrival_keeps_six_selected_outside_after_reload() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    let mut s = fixture("2");
    s.sim.set_ai(None);
    let host = 1;
    let ids = [
        (13, 15),
        (13, 17),
        (13, 19),
        (13, 21),
        (15, 15),
        (15, 17),
        (15, 19),
        (15, 21),
    ]
    .map(|(x, y)| spawn(&mut s, "E1", x, y, Loco::Foot));
    app.session = Some(s);
    app.sprites = Some(std::cell::RefCell::new(house_with_courier()));
    app.selected = ids.into();
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    click(&mut app);
    assert_eq!(
        app.pending,
        ids.map(|id| Command::EnterBuilding { id, building: host })
    );
    app.order_feedback.clear();
    app.center_world_at((16.5, 18.5), (size.0 - SIDEBAR_W, size.1));
    app.pointer.inside = false;
    for n in 0..=56 {
        if n != 0 {
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        let inside = s.sim.occupants(host);
        assert!(inside.len() <= 2);
        assert_eq!(
            app.selected,
            ids.into_iter()
                .filter(|id| !inside.iter().any(|u| u.id == *id))
                .collect()
        );
        if n == 4 {
            assert!(inside.is_empty());
            assert_eq!(
                s.sim
                    .units()
                    .iter()
                    .filter(|u| ids.contains(&u.id) && u.target.is_some())
                    .count(),
                8
            );
            let mut copy = fixture("2");
            snapshot::restore(&mut copy, &snapshot::encode(s).unwrap()).unwrap();
            let before = roof::paint(&app);
            app.session = Some(copy);
            assert!(before == roof::paint(&app));
        }
        capture(&app, &format!("arrive-{n:02}"));
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.occupants(host).len(), 2);
    assert_eq!(app.selected.len(), 6);
    let mut positions = BTreeSet::new();
    for u in s
        .sim
        .units()
        .iter()
        .filter(|u| app.selected.contains(&u.id))
    {
        assert!(
            u.x.to_int_floor() >= 17 && u.target.is_none(),
            "outside {:?}",
            (u.id, u.x, u.y, u.target)
        );
        assert!(positions.insert((u.x, u.y)));
    }
    assert_eq!(positions.len(), 6);
    point_at(&mut app, host, size);
    assert_eq!(app.cursor_kind(size), Kind::Select);
    let group = app.selected.clone();
    point_cell(&mut app, (13.5, 18.5), size);
    click(&mut app);
    assert_eq!(app.pending.len(), 6);
    assert!(app
        .pending
        .iter()
        .all(|cmd| matches!(cmd,Command::Move{id,..} if group.contains(id))));
    app.center_world_at((16.5, 18.5), (size.0 - SIDEBAR_W, size.1));
    app.pointer.inside = false;
    app.order_feedback.clear();
    for n in 1..=64 {
        app.tick_session();
        capture(&app, &format!("away-{n:02}"));
    }
    assert_eq!(app.selected, group);
    let sim = &app.session.as_ref().unwrap().sim;
    assert_eq!(sim.occupants(host).len(), 2);
    for u in sim.units().iter().filter(|u| group.contains(&u.id)) {
        assert!(u.target.is_none() && u.x.to_int_floor() < 16);
    }
}

#[test]
fn retail_office_group_arrival_takes_the_last_places_in_walking_order() {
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
    let b = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (70, 37))
        .unwrap();
    let cap = s.sim.garrison_capacity(b).unwrap();
    let host = b.id;
    assert!(cap >= 2);
    for _ in 0..cap - 2 {
        let id = spawn(&mut s, "E1", 70, 36, Loco::Foot);
        s.step(&[Command::EnterBuilding { id, building: host }]);
    }
    let far = [(69, 31), (70, 31), (71, 31), (72, 31)]
        .map(|(x, y)| spawn(&mut s, "E1", x, y, Loco::Foot));
    let near = [(70, 35), (72, 35)].map(|(x, y)| spawn(&mut s, "E1", x, y, Loco::Foot));
    for group in [far.as_slice(), near.as_slice()] {
        let ids = group.iter().copied().collect();
        let action =
            yr_app::interaction::at(&s, &ids, (70, 37), false, false, sidebar::ServiceMode::None);
        assert_eq!(action.cursor, Kind::Enter);
        assert_eq!(action.commands.len(), group.len());
        s.step(&action.commands);
        s.sim.drain_events();
    }
    assert_eq!(s.sim.occupants(host).len(), cap - 2);
    let save = |s: &Session, name: &str| {
        if let Some(dir) = std::env::var_os("OPENYR_ARRIVAL_PRIVATE").map(PathBuf::from) {
            std::fs::create_dir_all(&dir).unwrap();
            snapshot::save(s, &dir.join(format!("{name}.oyrsave"))).unwrap();
        }
    };
    save(&s, "walking");
    let first = s.sim.tick();
    let mut copy = start();
    snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
    let mut full = None;
    let mut settled = None;
    for _ in 0..96 {
        for state in [&mut s, &mut copy] {
            state.step(&[]);
            state.sim.drain_events();
        }
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        let inside = s.sim.occupants(host);
        assert!(inside.len() <= cap);
        if inside.len() == cap {
            full.get_or_insert(s.sim.tick());
            assert!(near.iter().all(|id| inside.iter().any(|u| u.id == *id)));
        }
        if far.iter().all(|id| {
            s.sim
                .units()
                .iter()
                .any(|u| u.id == *id && u.target.is_none())
        }) {
            settled.get_or_insert(s.sim.tick());
        }
    }
    let mut positions = BTreeSet::new();
    for id in far {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert!(
            u.y.to_int_floor() >= 35 && u.target.is_none(),
            "walk {:?}",
            (id, u.x, u.y, u.target)
        );
        assert!(positions.insert((u.x, u.y)));
    }
    assert_eq!(
        snapshot::encode(&s).unwrap(),
        snapshot::encode(&copy).unwrap()
    );
    save(&s, "arrived");
    println!(
        "Group at tick {first}, near pair inside at {}, four outside at {}, end tick {}",
        full.unwrap(),
        settled.unwrap(),
        s.sim.tick()
    );
}
