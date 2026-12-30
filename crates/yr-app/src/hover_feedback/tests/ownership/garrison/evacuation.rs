use super::*;

mod impact;

const SIZE: (u32, u32) = (800, 600);
const HOST: u32 = 1;

fn office() -> Session {
    let mut s = fixture("8");
    s.sim.set_ai(None);
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    s
}

fn office_scene() -> App {
    let (mut app, _, _) = scene(SIZE);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(house_with_courier()));
    app
}

fn full_office() -> (Session, [u32; 8]) {
    let mut s = office();
    let people = [
        (18, 17),
        (19, 17),
        (20, 17),
        (18, 18),
        (20, 18),
        (18, 19),
        (19, 19),
        (20, 19),
    ]
    .map(|(x, y)| spawn(&mut s, "E1", x, y, Loco::Foot));
    s.step(&people.map(|id| Command::EnterBuilding { id, building: HOST }));
    assert_eq!(s.sim.occupants(HOST).len(), 8);
    (s, people)
}

#[test]
fn evacuation_walk_keeps_the_group_selectable_and_matches_both_controls() {
    let (s, people) = full_office();
    let inside = snapshot::encode(&s).unwrap();
    let mut hashes = Vec::new();
    for keyboard in [false, true] {
        let mut app = office_scene();
        let mut loaded = office();
        snapshot::restore(&mut loaded, &inside).unwrap();
        app.session = Some(loaded);
        app.selected.clear();
        point_at(&mut app, HOST, SIZE);
        click(&mut app);
        assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
        if keyboard {
            press_key(&mut app, KeyCode::KeyD);
        } else {
            click(&mut app);
        }
        assert_eq!(app.pending, [Command::Evacuate { building: HOST }]);
        app.pointer.inside = false;
        app.order_feedback.clear();
        for n in 0..=32 {
            if n != 0 {
                app.tick_session();
            }
            if n == 1 {
                let sim = &app.session.as_ref().unwrap().sim;
                assert!(app.selected.is_empty());
                assert!(sim.occupants(HOST).is_empty());
                assert_eq!(
                    sim.units()
                        .iter()
                        .filter(|u| people.contains(&u.id) && u.target.is_some())
                        .count(),
                    8
                );
            }
            if keyboard && n == 3 {
                let before = roof::paint(&app);
                let mut restored = office();
                snapshot::restore(
                    &mut restored,
                    &snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                )
                .unwrap();
                app.session = Some(restored);
                assert!(before == roof::paint(&app));
            }
            let hash = app.session.as_ref().unwrap().sim.state_hash();
            if keyboard {
                assert_eq!(hash, hashes[n]);
            } else {
                hashes.push(hash);
                capture(&app, &format!("leave-{n:02}"));
            }
        }
        let sim = &app.session.as_ref().unwrap().sim;
        let mut positions = std::collections::BTreeSet::new();
        for id in people {
            let u = sim.units().iter().find(|u| u.id == id).unwrap();
            assert!(u.target.is_none() && positions.insert((u.x, u.y)));
        }
        app.select_box((103., 308.), (539., 527.), false);
        assert_eq!(app.selected, people.into_iter().collect());
        if !keyboard {
            capture(&app, "leave-selected");
        }
        for id in people {
            app.selected.clear();
            point_at(&mut app, id, SIZE);
            roof::paint(&app);
            assert_eq!(app.hover_target(SIZE).unwrap().id, id);
            click(&mut app);
            assert_eq!(app.selected, [id].into());
        }
    }
}

// One hit takes a standing office exactly to the red threshold.
fn red_health_hit(s: &Session, host: u32) -> [Command; 3] {
    let b = s.sim.buildings().iter().find(|b| b.id == host).unwrap();
    let kind = s.sim.occupants(host)[0].kind;
    let id = s.sim.next_id_peek();
    let [mut source, _] = armed_scout(kind, id);
    let Command::Spawn {
        x,
        y,
        weapon: Some(hit),
        ..
    } = &mut source
    else {
        unreachable!()
    };
    *x = Fix::from_int(i32::from(b.cell.0) - 3);
    *y = Fix::from_int(i32::from(b.cell.1));
    hit.damage = b.hp - s.sim.condition_red().mul_int(b.max_hp);
    hit.range = Fix::from_int(6);
    [
        source,
        Command::AssignOwner {
            id,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::Attack { id, target: host },
    ]
}

#[test]
fn red_health_exit_replaces_the_occupied_exterior_and_releases_the_group() {
    use yr_app::animation::building_animation;
    let (s, people) = full_office();
    let mut app = office_scene();
    let source = s.sim.next_id_peek();
    let hit = red_health_hit(&s, HOST);
    let body = |s: &Session| building_animation(&s.sim, &s.sim.buildings()[0]);
    assert_eq!(body(&s).garrison_owner, Some(OWNER_PLAYER));
    assert!(!body(&s).red_health);
    app.session = Some(s);
    app.selected.clear();
    point_at(&mut app, HOST, SIZE);
    click(&mut app);
    assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
    app.pending.extend(hit);
    app.pointer.inside = false;
    app.order_feedback.clear();
    for n in 0..=32 {
        if n != 0 {
            app.tick_session();
        }
        if n == 1 {
            let s = app.session.as_ref().unwrap();
            let office = &s.sim.buildings()[0];
            assert_eq!(office.hp, s.sim.condition_red().mul_int(office.max_hp));
            assert_eq!(body(s).garrison_owner, None);
            assert!(body(s).red_health && body(s).damaged);
            assert!(s.sim.occupants(HOST).is_empty());
            assert!(!s.sim.can_evacuate(office));
            for id in people {
                let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
                assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (20, 19));
                assert!(u.target.is_some() && !s.sim.can_enter(u, office));
            }
            point_at(&mut app, HOST, SIZE);
            assert_eq!(app.cursor_kind(SIZE), Kind::Pointer);
            app.pointer.inside = false;
            app.pending.push(Command::Remove { id: source });
        }
        if n == 4 {
            let before = roof::paint(&app);
            let mut copy = office();
            snapshot::restore(
                &mut copy,
                &snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            )
            .unwrap();
            app.session = Some(copy);
            assert!(before == roof::paint(&app));
        }
        capture(&app, &format!("red-{n:02}"));
    }
    app.select_box((103., 308.), (539., 527.), false);
    assert_eq!(app.selected, people.into_iter().collect());
    capture(&app, "red-selected");
}

#[test]
fn retail_evacuation_walk_on_the_alamo_resumes_at_the_office_door() {
    office_walk_on_the_alamo(Exit::Clear);
}

#[test]
fn retail_red_health_exit_resumes_at_the_office_door() {
    office_walk_on_the_alamo(Exit::Damage);
}

#[test]
fn retail_office_exit_keeps_the_approaching_vehicle_on_course() {
    office_walk_on_the_alamo(Exit::Traffic);
}

enum Exit {
    Clear,
    Damage,
    Traffic,
}

fn office_walk_on_the_alamo(exit: Exit) {
    let damaged = matches!(exit, Exit::Damage);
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
    let office = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (70, 37))
        .unwrap();
    let host = office.id;
    let door = (
        i32::from(office.cell.0 + office.size.0),
        i32::from(office.cell.1 + office.size.1),
    );
    let count = s.sim.garrison_capacity(office).unwrap();
    assert!(count >= 3);
    let mut ids = Vec::new();
    // Stage the group at the same open entrance, one arrival at a time.
    for _ in 0..count {
        let id = spawn(&mut s, "E1", 70, 36, Loco::Foot);
        s.step(&[Command::EnterBuilding { id, building: host }]);
        ids.push(id);
        assert_eq!(s.sim.occupants(host).len(), ids.len());
    }
    let traffic = if matches!(exit, Exit::Traffic) {
        let id = spawn(&mut s, "MTNK", door.0 + 5, door.1, Loco::Track);
        let (x, y) = App::cell_leptons((door.0 as f32 + 1.5, door.1 as f32 + 0.5));
        s.step(&[Command::Move { id, x, y }]);
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(u.target, Some((x, y)));
        Some((id, x, y))
    } else {
        None
    };
    s.sim.drain_events();
    let source = s.sim.next_id_peek();
    if damaged {
        s.step(&red_health_hit(&s, host));
        let office = s.sim.buildings().iter().find(|b| b.id == host).unwrap();
        assert!(s.sim.red_health(office));
        assert_eq!(s.sim.building_controller(office), OWNER_NEUTRAL);
    } else {
        s.step(&[Command::Evacuate { building: host }]);
    }
    s.sim.drain_events();
    assert!(s.sim.occupants(host).is_empty());
    for id in &ids {
        let u = s.sim.units().iter().find(|u| u.id == *id).unwrap();
        assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), door);
        assert!(u.target.is_some());
    }
    if damaged {
        s.step(&[Command::Remove { id: source }]);
        s.sim.drain_events();
    }
    let folder = match exit {
        Exit::Damage => "OPENYR_RED_PRIVATE",
        Exit::Clear => "OPENYR_EXIT_PRIVATE",
        Exit::Traffic => "OPENYR_TRAFFIC_PRIVATE",
    };
    let keep = |s: &Session, label: &str| {
        if let Some(folder) = std::env::var_os(folder).map(PathBuf::from) {
            std::fs::create_dir_all(&folder).unwrap();
            snapshot::save(s, &folder.join(format!("{label}.oyrsave"))).unwrap();
        }
    };
    let first = s.sim.tick();
    keep(&s, "walking");
    let mut copy = start();
    snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
    let mut arrived = None;
    for _ in 0..96 {
        for state in [&mut s, &mut copy] {
            state.step(&[]);
            state.sim.drain_events();
        }
        assert_eq!(copy.sim.state_hash(), s.sim.state_hash());
        if s.sim
            .units()
            .iter()
            .filter(|u| ids.contains(&u.id))
            .all(|u| u.target.is_none())
        {
            arrived.get_or_insert(s.sim.tick());
        }
    }
    let positions = s
        .sim
        .units()
        .iter()
        .filter(|u| ids.contains(&u.id))
        .map(|u| (u.x, u.y))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(positions.len(), count);
    if let Some((id, x, y)) = traffic {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((u.x, u.y), (x, y));
        assert!(u.target.is_none());
        assert!(positions
            .iter()
            .all(|(a, b)| (a.to_int_floor(), b.to_int_floor()) != (door.0 + 1, door.1)));
    }
    assert_eq!(
        snapshot::encode(&s).unwrap(),
        snapshot::encode(&copy).unwrap()
    );
    keep(&s, "arrived");
    println!(
        "Office walk at {door:?} saved on tick {first}, {count} separate stops by tick {}, end tick {}",
        arrived.unwrap(),
        s.sim.tick()
    );
}

#[test]
fn evacuation_walk_recovers_every_id_after_a_one_tile_pocket_is_cleared() {
    recover_after_traffic(false);
}

#[test]
fn red_health_exit_keeps_everyone_selectable_in_a_one_tile_pocket() {
    recover_after_traffic(true);
}

fn recover_after_traffic(damaged: bool) {
    let (mut s, people) = full_office();
    let mut blockers = Vec::new();
    for x in 18..=21 {
        for y in 17..=19 {
            if (x, y) != (19, 18) && (x, y) != (20, 18) {
                blockers.push(spawn(&mut s, "MTNK", x, y, Loco::Track));
            }
        }
    }
    let label = if damaged {
        blockers.push(s.sim.next_id_peek());
        s.step(&red_health_hit(&s, HOST));
        assert!(s.sim.red_health(&s.sim.buildings()[0]));
        "red-recover"
    } else {
        s.step(&[Command::Evacuate { building: HOST }]);
        "recover"
    };
    assert!(s.sim.occupants(HOST).is_empty());
    for id in people {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (20, 18));
        assert!(u.target.is_none());
    }
    let mut loaded = office();
    snapshot::restore(&mut loaded, &snapshot::encode(&s).unwrap()).unwrap();
    loaded.step(
        &blockers
            .into_iter()
            .map(|id| Command::Destroy { id })
            .collect::<Vec<_>>(),
    );
    let mut app = office_scene();
    app.session = Some(loaded);
    point_cell(&mut app, (20.5, 18.5), SIZE);
    app.select_box((280., 260.), (352., 335.), false);
    assert_eq!(app.selected, people.into_iter().collect());
    point_cell(&mut app, (24.5, 18.5), SIZE);
    click(&mut app);
    assert_eq!(app.pending.len(), 8);
    assert!(app
        .pending
        .iter()
        .all(|cmd| matches!(cmd,Command::Move{id,..} if people.contains(id))));
    app.center_world_at((22.5, 18.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    app.order_feedback.clear();
    for n in 0..=64 {
        if n != 0 {
            app.tick_session();
        }
        capture(&app, &format!("{label}-{n:02}"));
    }
    let sim = &app.session.as_ref().unwrap().sim;
    let mut stops = std::collections::BTreeSet::new();
    for id in people {
        let u = sim.units().iter().find(|u| u.id == id).unwrap();
        assert!(u.target.is_none() && u.x.to_int_floor() > 20);
        assert!(stops.insert((u.x, u.y)));
    }
}

#[test]
fn office_collapse_recall_finds_only_people_who_could_leave() {
    for sealed in [false, true] {
        let mut app = office_scene();
        let mut s = office();
        let team = [17, 18, 19].map(|y| spawn(&mut s, "E1", 18, y, Loco::Foot));
        app.session = Some(s);
        app.selected = team.into();
        app.control = true;
        press_key(&mut app, KeyCode::Digit2);
        app.control = false;
        point_at(&mut app, HOST, SIZE);
        click(&mut app);
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        assert_eq!(s.sim.occupants(HOST).len(), 3);
        if sealed {
            for x in 18..=20 {
                for y in 17..=19 {
                    if (x, y) != (19, 18) {
                        spawn(s, "MTNK", x, y, Loco::Track);
                    }
                }
            }
        }
        let mut shot = red_health_hit(s, HOST);
        let Command::Spawn {
            weapon: Some(hit), ..
        } = &mut shot[0]
        else {
            unreachable!()
        };
        hit.damage = s.sim.buildings()[0].hp;
        // Isolate the collapse from follow-up shots at the people leaving it.
        hit.rof_ticks = 100;
        app.pending.extend(shot);
        app.tick_session();
        assert!(app.session.as_ref().unwrap().sim.target_pos(HOST).is_none());
        app.selected.clear();
        press_key(&mut app, KeyCode::Digit2);
        if sealed {
            assert!(app.selected.is_empty());
            continue;
        }
        assert_eq!(app.selected, team.into());
        point_cell(&mut app, (23.5, 18.5), SIZE);
        click(&mut app);
        assert_eq!(app.pending.len(), 3);
        assert!(app
            .pending
            .iter()
            .all(|cmd| matches!(cmd,Command::Move{id,..} if team.contains(id))));
        for _ in 0..64 {
            app.tick_session();
        }
        let sim = &app.session.as_ref().unwrap().sim;
        assert!(team
            .into_iter()
            .all(|id| sim.target_pos(id).unwrap().0.to_int_floor() > 20));
    }
}
