use super::*;

fn barracks() -> App {
    let mut app = pair();
    let s = app.session.as_mut().unwrap();
    // Reuse the authored tower to mark a three by two training site.
    let kind = s.sim.buildings()[0].kind;
    s.sim = yr_sim::Sim::new(4);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    grid.configure_land(&yr_rules::LandRules::default());
    grid.cell_mut(18, 14).unwrap().ground = yr_sim::terrain::Ground::Water;
    s.sim.set_terrain(grid);
    s.sim.set_field_timing(vec![0; s.kinds.len()]);
    s.sim.set_credits(500);
    let host = |x, owner| Command::PlaceBuilding {
        kind,
        x,
        y: 12,
        w: 3,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner,
        role: Role::Barracks,
    };
    s.step(&[host(11, OWNER_PLAYER), host(27, OWNER_ENEMY)]);
    app.center_world_at((15., 14.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app
}

fn capture(app: &App, name: &str) -> usize {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    if let Some(dir) = std::env::var_os("OPENYR_RALLY_PROOF").map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{name}.png")),
            yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
        )
        .unwrap();
    }
    let centre = (SIZE.0 - SIDEBAR_W) / 2;
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            (centre + 80..centre + 200).contains(&(*i as u32 % SIZE.0)) && **p == YELLOW
        })
        .count()
}

#[test]
fn rally_cursor_click_reselection_reload_and_stop() {
    let mut app = barracks();
    let x = f64::from(SIZE.0 - SIDEBAR_W) / 2.;
    let factory = (x - 45., 207.5);
    let ground = (x + 180., 365.);
    app.pointer_moved(factory);
    click(&mut app);
    assert_eq!(app.selected, [1].into());
    assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
    app.pointer_moved((x + 90., 320.));
    assert_eq!(app.window_to_cell(app.cursor), Some((18.5, 14.5)));
    assert_eq!(app.cursor_kind(SIZE), Kind::Blocked);
    app.pointer_moved(ground);
    assert_eq!(app.window_to_cell(ground), Some((21.5, 14.5)));
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    app.shift = true;
    assert!(app.world_action(ground).unwrap().commands.is_empty());
    app.shift = false;
    app.service_mode = sidebar::ServiceMode::Sell;
    assert_eq!(app.cursor_kind(SIZE), Kind::NoSell);
    app.service_mode = sidebar::ServiceMode::None;
    assert_eq!(capture(&app, "before"), 0);
    click(&mut app);
    assert_eq!(
        app.pending,
        [Command::SetRally {
            id: 1,
            cell: (21, 14)
        }]
    );
    app.tick_session();
    assert_eq!(app.selected, [1].into());
    assert!(app.order_feedback.message(Instant::now()).is_none());
    app.pointer_moved((100., 415.));
    let pixels = capture(&app, "set");
    assert!(pixels > 80);
    let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert_eq!(capture(&app, "away"), 0);
    assert_eq!(
        saved,
        snapshot::encode(app.session.as_ref().unwrap()).unwrap()
    );
    let mut other = barracks();
    snapshot::restore(other.session.as_mut().unwrap(), &saved).unwrap();
    other.pointer_moved(factory);
    click(&mut other);
    other.pointer_moved((100., 415.));
    assert_eq!(capture(&other, "back"), pixels);
    press_key(&mut other, KeyCode::KeyS);
    other.tick_session();
    assert_eq!(
        other.session.as_ref().unwrap().sim.buildings()[0].rally,
        None
    );
    assert_eq!(capture(&other, "clear"), 0);
}

#[test]
fn a_depot_takes_a_rally_point_only_where_depots_repair() {
    for depots in [true, false] {
        let mut app = barracks();
        let s = app.session.as_mut().unwrap();
        // The barracks site again, as a plain building that repairs.
        let grid = s.sim.terrain().unwrap().clone();
        let kind = s.sim.buildings()[0].kind;
        s.sim = yr_sim::Sim::new(4);
        s.sim.set_terrain(grid);
        s.sim.set_field_timing(vec![0; s.kinds.len()]);
        if depots {
            let text = format!(
                "[General]\nRepairStep=8\nURepairRate=.016\nRepairPercent=15%\n\
                 [BuildingTypes]\n0={0}\n[{0}]\nUnitRepair=yes\n",
                s.kinds[usize::from(kind)]
            );
            let rules =
                yr_rules::Rules::load(&yr_formats::IniFile::parse(&text), &Default::default());
            s.sim.configure_depots(&s.kinds, &rules);
        }
        s.step(&[Command::PlaceBuilding {
            kind,
            x: 11,
            y: 12,
            w: 3,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        }]);
        let depot = s.sim.buildings()[0].id;
        app.selected = [depot].into();
        let x = f64::from(SIZE.0 - SIDEBAR_W) / 2.;
        let (water, ground) = ((x + 90., 320.), (x + 180., 365.));
        app.pointer_moved(water);
        let expect = |kind| if depots { kind } else { Kind::Pointer };
        assert_eq!(app.cursor_kind(SIZE), expect(Kind::Blocked), "{depots}");
        app.pointer_moved(ground);
        assert_eq!(app.cursor_kind(SIZE), expect(Kind::Move), "{depots}");
        assert_eq!(capture(&app, "depot-before"), 0);
        click(&mut app);
        app.tick_session();
        let rally = app.session.as_ref().unwrap().sim.buildings()[0].rally;
        assert_eq!(rally, depots.then_some((21, 14)), "{depots}");
        app.pointer_moved((100., 415.));
        if depots {
            app.selected = [depot].into();
            assert!(capture(&app, "depot-set") > 80);
        }
    }
}

#[test]
fn retail_rally_to_the_road_survives_a_save_at_the_door() {
    use yr_app::match_config::Country;
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let start = || {
        super::super::mobile_opening::match_on_map_with_seed(
            root,
            "XMP29U2.MAP",
            Country::America,
            0,
            3,
        )
    };
    let mut s = start();
    let mcv = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    let deploy = s.deploy(mcv).unwrap();
    super::super::mobile_opening::deploy_yard(&mut s, deploy);
    let kind = |name| s.kinds.iter().position(|k| k == name).unwrap() as u16;
    let (barracks, gi) = (kind("GAPILE"), kind("E1"));
    let id = s.sim.next_id_peek();
    s.sim.step(&[Command::PlaceBuilding {
        kind: barracks,
        x: 62,
        y: 23,
        w: 3,
        h: 2,
        hp: 500,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Barracks,
    }]);
    let action = yr_app::interaction::at(
        &s,
        &[id].into(),
        (71, 25),
        false,
        false,
        sidebar::ServiceMode::None,
    );
    assert_eq!(action.cursor, Kind::Move);
    assert_eq!(action.commands, [Command::SetRally { id, cell: (71, 25) }]);
    let unit = s.sim.next_id_peek();
    let order = s.produce(gi.into()).unwrap();
    s.step(&[action.commands[0], order]);
    let save = |s: &Session, stage: &str| {
        if let Some(out) = std::env::var_os("OPENYR_RALLY_PRIVATE").map(PathBuf::from) {
            std::fs::create_dir_all(&out).unwrap();
            snapshot::save(s, &out.join(format!("{stage}.oyrsave"))).unwrap();
        }
        println!("Rally {stage} tick {}", s.sim.tick());
    };
    s.sim.drain_events();
    save(&s, "training");
    // Keep installed artwork separate from the authored cursor captures.
    let mut camera = std::env::var_os("OPENYR_RALLY_PRIVATE").map(|out| {
        let map = "XMP29U2.MAP";
        let mut app = new_app(root.into(), map.into(), 1);
        app.frame_size = SIZE;
        app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
        app.sprites = load_sprites(root, map);
        app.boundary_masks = yr_render::load_boundary_masks(root);
        let mut copy = start();
        snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
        app.session = Some(copy);
        point_at(&mut app, id, SIZE);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
        app.center_world_at((66.5, 25.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
        app.pointer_moved((100., 415.));
        (app, PathBuf::from(out))
    });
    for _ in 0..512 {
        if s.sim.units().iter().any(|u| u.id == unit) {
            break;
        }
        s.step(&[]);
        s.sim.drain_events();
    }
    let recruit = s.sim.units().iter().find(|u| u.id == unit).unwrap();
    assert!(recruit.leaving_barracks());
    assert_eq!(
        (recruit.x.to_int_floor(), recruit.y.to_int_floor()),
        (63, 24)
    );
    save(&s, "door");
    let mut resumed = start();
    snapshot::restore(&mut resumed, &snapshot::encode(&s).unwrap()).unwrap();
    let mut outside = false;
    for _ in 0..256 {
        for game in [&mut s, &mut resumed] {
            game.step(&[]);
            game.sim.drain_events();
        }
        assert_eq!(s.sim.state_hash(), resumed.sim.state_hash());
        let u = s.sim.units().iter().find(|u| u.id == unit).unwrap();
        if !outside && !u.leaving_barracks() {
            assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (63, 25));
            save(&s, "outside");
            outside = true;
        }
        if outside && u.target.is_none() {
            assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (71, 25));
            assert_eq!(
                snapshot::encode(&s).unwrap(),
                snapshot::encode(&resumed).unwrap()
            );
            save(&s, "arrived");
            if let Some((app, out)) = camera.as_mut() {
                let mut pixels = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                let first = app.session.as_ref().unwrap().sim.tick() + 1;
                for tick in first..=s.sim.tick() {
                    app.tick_session();
                    let frame = app.session.as_ref().unwrap();
                    assert_eq!(frame.sim.tick(), tick);
                    assert!(frame.outcome == Outcome::Ongoing && app.selected.contains(&id));
                    app.compose(&mut pixels, SIZE.0, SIZE.1);
                    std::fs::write(
                        out.join(format!("rally-{tick:03}.png")),
                        yr_render::png::encode_rgba(SIZE.0, SIZE.1, &pixels),
                    )
                    .unwrap();
                }
                assert_eq!(
                    app.session.as_ref().unwrap().sim.state_hash(),
                    s.sim.state_hash()
                );
            }
            return;
        }
    }
    panic!("recruit did not reach the road");
}

#[test]
fn rally_over_a_hidden_foundation_does_not_disclose_it() {
    let mut app = barracks();
    app.selected = [1].into();
    let s = app.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 21,
        y: 14,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    assert!(!s.sight().cell(21, 14));
    point_cell(&mut app, (21.5, 14.5), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    press_key(&mut app, KeyCode::KeyS);
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.buildings()[0].rally, None);
    click(&mut app);
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.sim.buildings()[0].rally, Some((21, 14)));
    assert!(!s.sight().cell(21, 14));
    s.sim.enable_exploration(vec![14; s.kinds.len()]);
    assert!(s.sight().cell(21, 14));
    assert_eq!(app.cursor_kind(SIZE), Kind::Select);
}

#[test]
fn rally_line_stays_on_the_host_while_the_recruit_walks() {
    let mut app = barracks();
    app.selected = [1].into();
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|k| k == "E1").unwrap() as u16;
    app.pending.extend([
        Command::SetRally {
            id: 1,
            cell: (21, 14),
        },
        Command::Produce {
            factory: Factory::Infantry,
            kind,
            product: yr_sim::Product::Unit(yr_sim::UnitSpec {
                loco: yr_sim::terrain::Loco::Foot,
                speed: Fix::from_raw(102),
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            }),
            cost: 30,
            ticks: 1,
        },
    ]);
    app.pointer_moved((100., 415.));
    let film = std::env::var_os("OPENYR_RALLY_PROOF").is_some();
    for _ in 0..180 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = &s.sim.units()[0];
        assert_eq!(s.sim.buildings()[0].rally, Some((21, 14)));
        if film || u.target.is_none() {
            let tick = s.sim.tick();
            assert!(capture(&app, &format!("walk-{tick:03}")) > 80);
            println!(
                "Sample tick {tick} position {} {} exit {}",
                u.x.raw(),
                u.y.raw(),
                u.leaving_barracks()
            );
        }
        if u.target.is_none() {
            assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (21, 14));
            return;
        }
    }
    panic!("recruit never reached the rally point");
}
