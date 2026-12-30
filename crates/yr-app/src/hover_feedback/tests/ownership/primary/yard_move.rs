use super::*;

fn scene_with_yard() -> App {
    let session = session_with_rules(
        "[Units]\n0=Neutral,AMCV,256,20,20,0,Guard,None,0,-1,0,-1,1,0\n",
        "[GACNST]\nUndeploysInto=AMCV\n[AMCV]\nDeploysInto=GACNST\nSpeed=8",
    );
    let mut app = yard_pair(128, session);
    let s = app.session.as_ref().unwrap();
    assert!(s.undeploy(1).is_some(), "{:?}", s.kinds);
    app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W) / 2. - 150., 260.));
    click(&mut app);
    assert_eq!(app.selected, [1].into());
    app
}

fn ground(app: &mut App) {
    app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W) / 2. - 30., 335.));
    assert_eq!(app.window_to_cell(app.cursor), Some((16.5, 17.5)));
}

fn capture(app: &App, label: &str) {
    let Some(dir) = std::env::var_os("OPENYR_YARD_PROOF").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    std::fs::write(
        dir.join(format!("{label}.png")),
        yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
    )
    .unwrap();
    println!(
        "{label} tick {} selection {:?}",
        app.session.as_ref().unwrap().sim.tick(),
        app.selected
    );
}

#[test]
fn yard_move_respects_the_switch_and_pointer_modes() {
    let mut app = scene_with_yard();
    assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
    let s = app.session.as_mut().unwrap();
    s.match_config.mcv_repacks = false;
    let bytes = snapshot::encode(s).unwrap();
    let mut other = scene_with_yard();
    let restored = other.session.as_mut().unwrap();
    snapshot::restore(restored, &bytes).unwrap();
    assert!(!restored.match_config.mcv_repacks);
    assert_eq!(snapshot::encode(restored).unwrap(), bytes);
    press_key(&mut other, KeyCode::KeyD);
    assert!(other.pending.is_empty());
    ground(&mut other);
    assert_eq!(other.cursor_kind(SIZE), Kind::Pointer);
    click(&mut other);
    assert!(other.pending.is_empty() && other.selected.is_empty());
    app.session.as_mut().unwrap().match_config.mcv_repacks = true;
    ground(&mut app);
    for mode in [ServiceMode::Sell, ServiceMode::Repair] {
        app.service_mode = mode;
        assert!(matches!(
            app.cursor_kind(SIZE),
            Kind::NoRepair | Kind::NoSell
        ));
        click(&mut app);
        assert!(app.pending.is_empty());
    }
    app.service_mode = ServiceMode::None;
    app.shift = true;
    assert_eq!(app.cursor_kind(SIZE), Kind::Pointer);
    app.shift = false;
    app.attack_move = true;
    assert_ne!(app.cursor_kind(SIZE), Kind::Move);
    app.attack_move = false;
    app.placing = Some(0);
    click(&mut app);
    assert!(app.pending.is_empty());
    app.placing = None;
    let sim = &mut app.session.as_mut().unwrap().sim;
    let mut grid = sim.terrain().unwrap().clone();
    grid.set_overlay(16, 17, yr_sim::terrain::Overlay::Wall);
    sim.set_terrain(grid);
    assert_eq!(app.cursor_kind(SIZE), Kind::Blocked);
    click(&mut app);
    assert!(app.pending.is_empty());
    assert_eq!(app.selected, [1].into());
}

#[test]
fn yard_move_follows_the_new_id_and_stops_before_or_after_packing() {
    let mut app = scene_with_yard();
    ground(&mut app);
    let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::Undeploy {
            id: 1,
            destination: Some((16, 17)),
            ..
        }]
    ));
    press_key(&mut app, KeyCode::KeyS);
    assert!(app.pending.is_empty());
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    click(&mut app);
    app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W) / 2., 350.));
    click(&mut app);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::Undeploy {
            id: 1,
            destination: Some((17, 17)),
            ..
        }]
    ));
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    let unit = &s.sim.units()[0];
    let id = unit.id;
    assert_eq!((unit.hp, unit.max_hp), (50, 100));
    assert!(unit.target.is_some());
    assert_eq!(app.selected, [id].into());
    press_key(&mut app, KeyCode::KeyS);
    app.tick_session();
    assert!(app.session.as_ref().unwrap().sim.units()[0]
        .target
        .is_none());
    assert_eq!(app.selected, [id].into());

    let mut app = scene_with_yard();
    ground(&mut app);
    click(&mut app);
    app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W) / 2. + 150., 260.));
    click(&mut app);
    app.tick_session();
    assert_eq!(app.selected, [2].into());
}

fn start_construction(s: &mut Session) {
    let power = s.buildables.iter().position(|b| b.id == "GAPOWR").unwrap();
    let mut order = s.produce(power).unwrap();
    let Command::Produce { ticks, .. } = &mut order else {
        unreachable!()
    };
    *ticks = 60;
    s.step(&[order]);
}

#[test]
fn yard_move_keeps_paid_work_and_resumes_after_a_save() {
    let mut app = scene_with_yard();
    let s = app.session.as_mut().unwrap();
    s.sim.step(&[Command::Destroy { id: 2 }]);
    start_construction(s);
    let queued = s.sim.production()[0];
    assert!(queued.paid > 0);
    ground(&mut app);
    capture(&app, "ready");
    click(&mut app);
    app.tick_session();
    capture(&app, "moving");
    let s = app.session.as_mut().unwrap();
    assert_eq!(s.sim.production(), &[queued]);
    let running = snapshot::encode(s).unwrap();
    let mut restored = scene_with_yard().session.take().unwrap();
    snapshot::restore(&mut restored, &running).unwrap();
    for _ in 0..180 {
        if s.sim.units()[0].target.is_none() {
            break;
        }
        s.step(&[]);
        restored.step(&[]);
    }
    let unit = &s.sim.units()[0];
    assert_eq!((unit.x.to_int_floor(), unit.y.to_int_floor()), (16, 17));
    assert_eq!(unit.target, None);
    assert_eq!(s.sim.production(), &[queued]);
    assert_eq!(
        snapshot::encode(s).unwrap(),
        snapshot::encode(&restored).unwrap()
    );
    capture(&app, "arrived");
    press_key(&mut app, KeyCode::KeyD);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.production()[0].progress > queued.progress);
    assert!(s.sim.units().is_empty());
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER)
        .unwrap();
    assert_eq!(app.selected, [yard.id].into());
    capture(&app, "placed");
}

#[test]
fn retail_yard_move_clears_the_sidebar_and_keeps_the_vehicle_selected() {
    use yr_app::{match_config::Country, sidebar};
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    for (country, ticks) in [
        (Country::America, 29),
        (Country::Russia, 31),
        (Country::Yuri, 27),
    ] {
        let vehicle = country.side().force()[0];
        let proof = std::env::var_os("OPENYR_YARD_PRIVATE").map(|d| PathBuf::from(d).join(vehicle));
        let mut app = new_app(root.into(), map.into(), 1);
        app.frame_size = SIZE;
        app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
        app.sprites = load_sprites(root, map);
        app.boundary_masks = yr_render::load_boundary_masks(root);
        let start = super::super::mobile_opening::match_on(root, country, 0);
        let id = start
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER)
            .unwrap()
            .id;
        app.session = Some(start);
        app.selected = [id].into();
        point_at(&mut app, id, SIZE);
        click(&mut app);
        for _ in 1..=59 {
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        let yard = s
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
            .unwrap();
        let yard_id = yard.id;
        assert_eq!(s.construction_frame(yard), None);
        assert_eq!(app.selected, [yard_id].into());
        assert!(sidebar::slots(s, sidebar::Category::Structures)
            .next()
            .is_some());
        point_cell(&mut app, (63.5, 22.5), SIZE);
        app.pointer_moved((f64::from(SIZE.0 - SIDEBAR_W) / 2. - 120., 260.));
        assert_eq!(app.window_to_cell(app.cursor), Some((61.5, 24.5)));
        assert_eq!(app.cursor_kind(SIZE), Kind::Move, "{vehicle}");
        let scratch = PreferenceDirectory::new();
        let out = proof.as_ref().unwrap_or(&scratch.0);
        std::fs::create_dir_all(out).unwrap();
        app.audio = Some(
            yr_app::audio::AudioScene::capture(
                root,
                map,
                app.session.as_ref().unwrap(),
                out.to_str().unwrap(),
            )
            .unwrap(),
        );
        let mut steering = None;
        let mut departure = None;
        let mut packed = None;
        for step in 0..=180 {
            if step == 1 {
                click(&mut app);
            }
            if step > 0 {
                app.tick_session();
            }
            let s = app.session.as_ref().unwrap();
            let mut arrived = false;
            if step > 0 {
                assert!(sidebar::slots(s, sidebar::Category::Structures)
                    .next()
                    .is_none());
            }
            if (1..=ticks).contains(&step) {
                let yard = s.sim.buildings().iter().find(|b| b.id == yard_id).unwrap();
                assert_eq!(app.selected, [yard_id].into());
                assert_eq!(s.construction_frame(yard), Some(ticks - step));
                assert!(s.sim.units().iter().all(|u| u.owner != OWNER_PLAYER));
            } else if step > ticks {
                assert!(s.sim.buildings().iter().all(|b| b.owner != OWNER_PLAYER));
                let u = s
                    .sim
                    .units()
                    .iter()
                    .find(|u| u.owner == OWNER_PLAYER)
                    .unwrap();
                assert_eq!(s.kinds[usize::from(u.kind)], vehicle);
                assert_eq!(app.selected, [u.id].into());
                assert_eq!(u.id, *packed.get_or_insert(u.id));
                let centre = |cell| Fix::from_int(cell) + Fix::from_raw(128);
                if u.steering() {
                    steering.get_or_insert(s.sim.tick());
                }
                if (u.x, u.y) != (centre(65), centre(20)) {
                    departure.get_or_insert(s.sim.tick());
                }
                arrived = u.target.is_none();
                if arrived {
                    assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (61, 24));
                }
            }
            if let Some(out) = &proof {
                let stem = out.join(format!("tick-{:03}", s.sim.tick()));
                let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                app.compose(&mut frame, SIZE.0, SIZE.1);
                std::fs::write(
                    stem.with_extension("png"),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                )
                .unwrap();
                if matches!(step, 0 | 1 | 12) || arrived {
                    snapshot::save(s, &stem.with_extension("oyrsave")).unwrap();
                }
            }
            if arrived {
                println!(
                    "{vehicle} tick {} selection {:?} arrived",
                    s.sim.tick(),
                    app.selected
                );
                break;
            }
            assert!(step < 180, "{vehicle}");
        }
        app.audio.take().unwrap().finish().unwrap();
        let cues = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
        assert_eq!(
            cues.lines()
                .filter(|c| c.starts_with("61\tResponse\t"))
                .count(),
            1,
            "{vehicle} {cues}"
        );
        let starts: Vec<_> = cues
            .lines()
            .filter_map(|c| {
                c.split_once("\tEffect\tMCVMoveStart\t")
                    .map(|(tick, _)| tick.parse::<u64>().unwrap())
            })
            .collect();
        assert_eq!(cues.matches("\tResponse\t").count(), 1, "{vehicle} {cues}");
        println!("{vehicle} response 61, reverse frames {ticks}, steering {steering:?}, engine {starts:?}, departure {departure:?}");
        assert_eq!(steering, Some(61 + ticks as u64), "{vehicle}");
        assert!(steering.unwrap() < departure.unwrap(), "{vehicle}");
        assert_eq!(starts, [steering.unwrap()], "{vehicle} {cues}");
    }
}

#[test]
fn yard_move_keeps_a_hidden_blocker_out_of_the_cursor() {
    let mut app = scene_with_yard();
    ground(&mut app);
    let s = app.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 16,
        y: 17,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Combat,
    }]);
    assert!(!s.sight().cell(16, 17));
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    app.tick_session();
    assert_eq!(app.selected, [1].into());
    let s = app.session.as_mut().unwrap();
    assert!(s.sim.units().is_empty());
    s.sim.enable_exploration(vec![10; s.kinds.len()]);
    assert!(s.sight().cell(16, 17));
    assert_ne!(app.cursor_kind(SIZE), Kind::Move);
}

#[test]
fn yard_move_transfers_a_live_queue_to_the_remaining_host() {
    let mut app = scene_with_yard();
    let s = app.session.as_mut().unwrap();
    start_construction(s);
    let queued = s.sim.production()[0];
    ground(&mut app);
    click(&mut app);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.sim
            .production_host(OWNER_PLAYER, Role::ConstructionYard)
            .unwrap()
            .id,
        2
    );
    assert!(s.sim.production()[0].progress > queued.progress);
}
