use super::*;
use std::hash::{DefaultHasher, Hasher};
use yr_app::match_config::GameSpeed;

#[test]
#[ignore = "manual CPU frame sampling with local game data"]
fn battlefield_frame_pacing() {
    let dir = retail_directory().expect("set OPENYR_GAMEDIR");
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let mut app = new_app(root.into(), map.into(), 1);
    let size = (1280, 800);
    app.frame_size = size;
    app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
    app.sprites = load_sprites(root, map);
    app.boundary_masks = yr_render::load_boundary_masks(root);
    let session = mobile_opening::match_on_map(root, map, Country::America, 10);
    let u = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER && session.kinds[usize::from(u.kind)] == "MTNK")
        .unwrap();
    let id = u.id;
    let x = u.x;
    let y = u.y;
    app.view.zoom = 1.;
    app.view.center_on_ground(
        app.map.as_ref().unwrap(),
        session.sim.terrain(),
        (x.raw() as f32 / 256., y.raw() as f32 / 256.),
        (size.0 - SIDEBAR_W, size.1),
    );
    app.install_session(session);
    app.selected = [id].into();
    let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let initial = (app.view.cam_x, app.view.cam_y);
    let epoch = Instant::now();
    // A 120 Hz camera pans by five screen pixels per frame. Tracking and
    // diagonal scrolling also exercise fractions of a map pixel.
    let diagonal = 5.0 / 2f32.sqrt();
    for (stage, zoom, dx, dy) in [
        ("warmup", 1., 0., 0.),
        ("fixed", 1., 0., 0.),
        ("pan", 1., 5., 0.),
        ("follow", 1., 2.34375, 0.),
        ("wheel", 1.1, 5., 0.),
        ("keyboard", 1.2, 5., 0.),
        ("zoom-out", 1. / 1.2, 5., 0.),
        ("diagonal", 1.1, diagonal, diagonal),
    ] {
        app.view.zoom = zoom;
        app.view.cam_x = initial.0 + 20. * dx / zoom;
        app.view.cam_y = initial.1 + 20. * dy / zoom;
        let mut positions = std::collections::BTreeSet::new();
        for i in 0i32..120 {
            if i % 60 == 0 {
                let delta = if i == 0 { Fix::from_int(5) } else { Fix::ZERO };
                app.pending.push(Command::Move {
                    id,
                    x: x - delta,
                    y: y + delta,
                });
            }
            let sign = if (i / 40) % 2 == 0 { -1. } else { 1. };
            app.view.cam_x += sign * dx / zoom;
            app.view.cam_y += sign * dy / zoom;
            let start = Instant::now();
            app.tick_session();
            let s = app.session.as_mut().unwrap();
            s.animations.present(0.);
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            positions.insert((u.x.raw(), u.y.raw()));
            let pos = (u.x.raw(), u.y.raw(), u.facing);
            let now = epoch + std::time::Duration::from_nanos(i as u64 * 16_666_667);
            let draw = Instant::now();
            app.draw_frame(&mut frame, size.0, size.1, now, &mut terrain);
            let end = Instant::now();
            let mut hasher = DefaultHasher::new();
            hasher.write(&frame);
            println!("PIXEL {stage} {i} {} {pos:?}", hasher.finish());
            println!(
                "PACING {stage} {i} {} {}",
                (draw - start).as_micros(),
                (end - draw).as_micros()
            );
        }
        println!("positions {stage} {}", positions.len());
        assert!(positions.len() > 10);
    }
}

fn timed_route(hz: u32) -> (App, u32) {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank()));
    let mut s = fixture("1");
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    s.match_config.speed = GameSpeed::VeryFast;
    let id = s.sim.next_id_peek();
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let center = |x| Fix::from_int(x) + Fix::from_raw(128);
    s.step(&[
        Command::Spawn {
            kind,
            x: center(14),
            y: center(19),
            loco: Loco::Track,
            speed: Fix::from_raw(179),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing: 160 },
    ]);
    app.install_session(s);
    app.selected = [id].into();
    app.pending.push(Command::Move {
        id,
        x: center(19),
        y: center(14),
    });
    app.view.center_on_cell(
        app.map.as_ref().unwrap(),
        (17., 17.),
        (SIZE.0 - SIDEBAR_W, SIZE.1),
    );
    app.display_period = crate::frame_clock::display_period(Some(hz * 1000));
    app.next_frame = app.last_tick;
    (app, id)
}

#[test]
fn display_cadence_interpolates_a_reversal_without_changing_travel_time() {
    let mut result = None;
    for hz in [60, 120, 144] {
        let (mut app, id) = timed_route(hz);
        let start = app.last_tick;
        let tick = app.session.as_ref().unwrap().sim.tick();
        let mut first = None;
        let mut arrival = None;
        let mut prior = 14.5;
        let mut stride = 0f32;
        let mut samples = 0;
        for i in 0..=hz * 2 {
            let period = app.display_period;
            let jitter = if i % 2 == 0 {
                period * 3 / 4
            } else {
                period / 10
            };
            let sample = app.frame_sample(start + period * i + jitter).unwrap();
            app.present_match_frame(sample);
            let s = app.session.as_ref().unwrap();
            let step = s.sim.tick() - tick;
            let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
            if unit.x.raw() > 14 * 256 + 128 {
                first.get_or_insert(step);
            }
            if step > 0 && unit.target.is_none() {
                arrival.get_or_insert(step);
            }
            let ((x, y), _) = s.animations.pose(unit);
            assert!((x + y - 34.).abs() < 0.001);
            assert!(x >= prior);
            if x > prior {
                samples += 1;
                stride = stride.max((x - prior) * 60.);
            }
            prior = x;
            if hz != 144 && std::env::var_os("OPENYR_PACING_PROOF").is_some() {
                capture(&app, &format!("motion-{hz}-{i:03}"));
            }
        }
        let s = app.session.as_ref().unwrap();
        println!("DISPLAY {hz} Hz first={first:?} arrival={arrival:?} samples={samples} max_step={stride:.3} tick={} hash={:016x}",s.sim.tick()-tick,s.sim.state_hash());
        assert_eq!((first, arrival), (Some(32), Some(96)));
        assert_eq!(s.sim.tick() - tick, 120);
        assert_eq!(prior, 19.5);
        assert!(samples >= hz);
        assert!(stride <= 5. * 60. / hz as f32);
        assert_eq!(
            *result.get_or_insert(s.sim.state_hash()),
            s.sim.state_hash()
        );
    }
}

#[test]
fn camera_scrolling_and_units_share_scheduled_time_after_uneven_wakes() {
    for hz in [60, 120, 144] {
        for speed in GameSpeed::ALL {
            let (mut app, _) = timed_route(hz);
            app.session.as_mut().unwrap().match_config.speed = speed;
            app.keys.insert(KeyCode::ArrowRight);
            app.menu.settings.scroll = 3;
            app.view.cam_x = 100.;
            let start = app.last_tick;
            let tick = app.session.as_ref().unwrap().sim.tick();
            for i in (0..=hz).filter(|&i| i != 15) {
                let period = app.display_period;
                let jitter = if i % 2 == 0 {
                    period * 3 / 4
                } else {
                    period / 10
                };
                let sample = app.frame_sample(start + period * i + jitter).unwrap();
                app.present_match_frame(sample);
                let distance = (app.view.cam_x - 100.) * app.view.zoom;
                assert!(
                    (distance - 600. * i as f32 / hz as f32).abs() < 0.02,
                    "{hz} Hz frame {i}: {distance}"
                );
            }
            assert_eq!(
                app.session.as_ref().unwrap().sim.tick() - tick,
                u64::from(speed.ticks_per_second())
            );
        }
    }
}

#[test]
fn tracking_a_vehicle_up_a_ramp_keeps_the_camera_on_its_drawn_body() {
    let (mut app, id) = timed_route(120);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    for y in 0..32 {
        grid.cell_mut(17, y).unwrap().ramp = 1;
        for x in 18..32 {
            grid.cell_mut(x, y).unwrap().height = 1;
        }
    }
    app.session.as_mut().unwrap().sim.set_terrain(grid);
    app.camera.follow = Some(id);
    let initial = app.view.cam_y;
    let mut last = initial;
    for _ in 0..=240 {
        let sample = app.frame_sample(app.next_frame).unwrap();
        app.present_match_frame(sample);
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let at = s.animations.pose(u).0;
        let map = app.map.as_ref().unwrap();
        let pixel = yr_app::interaction::ground_point(map, s.sim.terrain(), at);
        assert!((pixel.1 - app.view.cam_y - SIZE.1 as f32 / (2. * app.view.zoom)).abs() < 0.001);
        assert!((last - app.view.cam_y).abs() < 0.7);
        last = app.view.cam_y;
    }
    assert_eq!(initial - last, 15.);
}

#[test]
fn window_title_batches_counters_but_shows_selection_mode_and_results_immediately() {
    let (mut app, _) = timed_route(120);
    let start = app.last_tick;
    let initial = app.session.as_ref().unwrap().sim.tick();
    let mut titles = Vec::new();
    for i in 0..=120 {
        let now = start + app.display_period * i;
        let sample = app.frame_sample(now).unwrap();
        app.present_match_frame(sample);
        if let Some(text) = app.next_match_title(now) {
            let tick = app.session.as_ref().unwrap().sim.tick();
            assert!(text.contains(&format!("tick {tick} |")));
            titles.push(tick - initial);
        }
    }
    assert_eq!(titles, [0, 15, 30, 45, 60]);
    let now = app.last_tick;
    app.selected.clear();
    assert!(app.next_match_title(now).unwrap().contains("0 selected"));
    app.attack_move = true;
    assert!(app.next_match_title(now).unwrap().contains("ATTACK-MOVE"));
    app.placing = Some(0);
    assert!(app.next_match_title(now).unwrap().contains("PLACING"));
    app.session.as_mut().unwrap().outcome = Outcome::Won;
    assert!(app.next_match_title(now).unwrap().ends_with("Won"));
    assert!(app.next_match_title(now + Duration::from_secs(1)).is_none());
    app.install_session(fixture("1"));
    assert!(app.next_match_title(now).unwrap().ends_with("Ongoing"));
}
