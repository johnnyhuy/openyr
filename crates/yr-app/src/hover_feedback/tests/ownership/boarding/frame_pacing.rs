use super::*;
use std::hash::{DefaultHasher, Hasher};
use yr_app::match_config::GameSpeed;

mod late_input;
mod late_orders;
mod launch;
mod presentation;
mod viewport;

#[derive(Clone, Copy)]
struct FrameTimestamp {
    wall: Instant,
    thread_cpu: Option<Duration>,
}

impl FrameTimestamp {
    fn now() -> Self {
        Self {
            wall: Instant::now(),
            thread_cpu: thread_cpu_time(),
        }
    }

    fn elapsed_since(&self, start: &Self) -> FrameTiming {
        FrameTiming {
            wall: self.wall.duration_since(start.wall),
            thread_cpu: self
                .thread_cpu
                .zip(start.thread_cpu)
                .and_then(|(end, start)| end.checked_sub(start)),
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn thread_cpu_time() -> Option<Duration> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: The clock writes only to this initialized timespec during the call.
    let result = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
    (result == 0).then(|| Duration::new(time.tv_sec as u64, time.tv_nsec as u32))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn thread_cpu_time() -> Option<Duration> {
    None
}

struct FrameTiming {
    wall: Duration,
    thread_cpu: Option<Duration>,
}

type DrawStageTiming = (&'static str, FrameTiming);

fn time_battlefield_frame(
    app: &mut App,
    frame: &mut [u8],
    size: (u32, u32),
    now: Instant,
    terrain: &mut crate::terrain_frame::TerrainFrame,
    stages: Option<&mut Vec<DrawStageTiming>>,
) -> (FrameTiming, FrameTiming) {
    let start = FrameTimestamp::now();
    app.tick_session();
    app.session.as_mut().unwrap().animations.present(0.);
    let draw = FrameTimestamp::now();
    if let Some(stages) = stages {
        stages.clear();
        let mut previous = draw;
        app.draw_frame_observed(frame, size, now, terrain, |stage| {
            let boundary = FrameTimestamp::now();
            stages.push((stage, boundary.elapsed_since(&previous)));
            previous = boundary;
        });
    } else {
        app.draw_frame(frame, size.0, size.1, now, terrain);
    }
    let end = FrameTimestamp::now();
    (draw.elapsed_since(&start), end.elapsed_since(&draw))
}

fn cpu_micros(time: Option<Duration>) -> String {
    time.map_or_else(|| "unavailable".into(), |cpu| cpu.as_micros().to_string())
}

fn report_frame_timing(stage: &str, index: i32, simulation: &FrameTiming, draw: &FrameTiming) {
    println!(
        "PACING {stage} {index} {} {}",
        simulation.wall.as_micros(),
        draw.wall.as_micros()
    );
    println!(
        "PACING_CPU {stage} {index} {} {}",
        cpu_micros(simulation.thread_cpu),
        cpu_micros(draw.thread_cpu)
    );
}

fn report_draw_stages(stage: &str, index: i32, timings: &[DrawStageTiming]) {
    for (name, timing) in timings {
        println!(
            "PACING_DRAW {stage} {index} {name} {} {}",
            timing.wall.as_micros(),
            cpu_micros(timing.thread_cpu)
        );
    }
}

#[test]
#[ignore = "manual CPU frame sampling with local game data"]
fn battlefield_frame_pacing() {
    // A 120 Hz camera pans by five screen pixels per frame. Tracking and
    // diagonal scrolling also exercise fractions of a map pixel.
    let diagonal = 5.0 / 2f32.sqrt();
    measure_pan_stages(&[
        ("warmup", 1., 0., 0.),
        ("fixed", 1., 0., 0.),
        ("pan", 1., 5., 0.),
        ("follow", 1., 2.34375, 0.),
        ("wheel", 1.1, 5., 0.),
        ("keyboard", 1.2, 5., 0.),
        ("zoom-out", 1. / 1.2, 5., 0.),
        ("diagonal", 1.1, diagonal, diagonal),
    ]);
}

#[test]
#[ignore = "manual CPU frame sampling with local game data"]
fn zoomed_out_pan_frame_pacing() {
    let diagonal = 5.0 / 2f32.sqrt();
    measure_pan_stages(&[
        ("warmup", 1., 0., 0.),
        ("fixed", 1., 0., 0.),
        ("diag-wheel", 1. / 1.1, diagonal, diagonal),
        ("diag-key", 1. / 1.2, diagonal, diagonal),
        ("diag-twice", 1. / 1.2 / 1.2, diagonal, diagonal),
        ("diag-half", 0.5, diagonal, diagonal),
        ("follow-out", 1. / 1.2, 2.34375, 0.),
        ("follow-twice", 1. / 1.2 / 1.2, 2.34375, 0.),
    ]);
}

#[test]
#[ignore = "manual CPU frame sampling with local game data"]
fn scouting_frame_pacing() {
    // A longer drive takes the scout beyond the starting group's sight.
    measure_drive(&[("scout", 1., 0., 0.)], 180, 14);
    measure_drive(&[("scout-pan", 1.1, 3.5, 3.5)], 180, 14);
}

fn measure_pan_stages(schedule: &[(&str, f32, f32, f32)]) {
    measure_drive(schedule, 60, 5);
}

fn measure_drive(schedule: &[(&str, f32, f32, f32)], leg: i32, distance: i32) {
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
    let mut stages = std::env::var_os("OPENYR_DRAW_STAGE_TIMING").map(|_| Vec::with_capacity(4));
    let initial = (app.view.cam_x, app.view.cam_y);
    let epoch = Instant::now();
    for &(stage, zoom, dx, dy) in schedule {
        app.view.zoom = zoom;
        app.view.cam_x = initial.0 + 20. * dx / zoom;
        app.view.cam_y = initial.1 + 20. * dy / zoom;
        let mut positions = std::collections::BTreeSet::new();
        for i in 0i32..leg * 2 {
            if i % leg == 0 {
                let delta = if i == 0 {
                    Fix::from_int(distance)
                } else {
                    Fix::ZERO
                };
                app.pending.push(Command::Move {
                    id,
                    x: x - delta,
                    y: y + delta,
                });
            }
            let sign = if (i / 40) % 2 == 0 { -1. } else { 1. };
            app.view.cam_x += sign * dx / zoom;
            app.view.cam_y += sign * dy / zoom;
            let now = epoch + Duration::from_nanos(i as u64 * 16_666_667);
            let (simulation, draw) = time_battlefield_frame(
                &mut app,
                &mut frame,
                size,
                now,
                &mut terrain,
                stages.as_mut(),
            );
            let s = app.session.as_ref().unwrap();
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
            positions.insert((u.x.raw(), u.y.raw()));
            let pos = (u.x.raw(), u.y.raw(), u.facing);
            let mut hasher = DefaultHasher::new();
            hasher.write(&frame);
            println!("PIXEL {stage} {i} {} {pos:?}", hasher.finish());
            let mut picks = DefaultHasher::new();
            std::hash::Hash::hash(app.object_hits.borrow().ids(), &mut picks);
            println!("PICK {stage} {i} {}", picks.finish());
            if stages.is_some() {
                println!("RESAMPLED {stage} {i} {}", terrain.resampled);
            }
            report_frame_timing(stage, i, &simulation, &draw);
            if let Some(timings) = &stages {
                report_draw_stages(stage, i, timings);
            }
        }
        println!("positions {stage} {}", positions.len());
        assert!(positions.len() > 10);
    }
}

#[test]
fn frame_pacing_reports_wall_and_thread_cpu() {
    let (mut app, _) = timed_route(120);
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let start = app.last_tick;
    for (index, (stage, pan)) in [("authored-fixed", 0.), ("authored-diagonal", 3.5)]
        .into_iter()
        .enumerate()
    {
        app.view.cam_x += pan;
        app.view.cam_y += pan;
        let now = start + Duration::from_millis(16 * index as u64);
        let (simulation, draw) =
            time_battlefield_frame(&mut app, &mut frame, SIZE, now, &mut terrain, None);
        report_frame_timing(stage, index as i32, &simulation, &draw);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            assert!(simulation.thread_cpu.is_some());
            assert!(draw.thread_cpu.is_some());
        }
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let start = FrameTimestamp::now();
        std::thread::sleep(Duration::from_millis(25));
        let delay = FrameTimestamp::now().elapsed_since(&start);
        let cpu = delay.thread_cpu.unwrap();
        println!(
            "WAIT wall_us={} thread_cpu_us={}",
            delay.wall.as_micros(),
            cpu.as_micros()
        );
        assert!(delay.wall >= Duration::from_millis(25));
        assert!(cpu < delay.wall);
    }
}

#[test]
fn pan_draw_probe_reports_stages_without_changing_frame_or_pick_pixels() {
    let (mut plain, id) = timed_route(120);
    let (mut observed, _) = timed_route(120);
    let mut plain_frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut observed_frame = plain_frame.clone();
    let mut plain_terrain = crate::terrain_frame::TerrainFrame::default();
    let mut observed_terrain = crate::terrain_frame::TerrainFrame::default();
    let mut stages = Vec::with_capacity(4);
    let start = plain.last_tick;
    for (index, pan) in [(0, 0.), (1, 3.5)] {
        for app in [&mut plain, &mut observed] {
            app.view.cam_x += pan;
            app.view.cam_y += pan;
        }
        let now = start + Duration::from_millis(8 * index as u64);
        time_battlefield_frame(
            &mut plain,
            &mut plain_frame,
            SIZE,
            now,
            &mut plain_terrain,
            None,
        );
        let (simulation, draw) = time_battlefield_frame(
            &mut observed,
            &mut observed_frame,
            SIZE,
            now,
            &mut observed_terrain,
            Some(&mut stages),
        );
        assert_eq!(
            stages.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["terrain", "objects", "shroud", "overlays"]
        );
        let staged_wall: Duration = stages.iter().map(|(_, timing)| timing.wall).sum();
        assert!(staged_wall <= draw.wall);
        if let Some(total_cpu) = draw.thread_cpu {
            let staged_cpu: Duration = stages
                .iter()
                .map(|(_, timing)| timing.thread_cpu.unwrap())
                .sum();
            assert!(staged_cpu <= total_cpu);
        }
        assert!(plain_frame == observed_frame, "frame {index}");
        assert_eq!(
            plain.session.as_ref().unwrap().sim.state_hash(),
            observed.session.as_ref().unwrap().sim.state_hash(),
        );
        let plain_hits = plain.object_hits.borrow();
        let observed_hits = observed.object_hits.borrow();
        let mut unit_pixels = 0;
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                let point = (f64::from(x), f64::from(y));
                let hit = plain_hits.at(&plain, point);
                assert_eq!(hit, observed_hits.at(&observed, point), "pick at {x},{y}");
                unit_pixels += usize::from(hit == Some(id));
            }
        }
        assert!(unit_pixels > 0, "frame must include visible unit pixels");
        report_frame_timing("authored", index, &simulation, &draw);
        report_draw_stages("authored", index, &stages);
        println!("MATCH authored {index} rgba=exact picking=exact unit_pixels={unit_pixels}");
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
    check_reversal(false, 32);
    check_reversal(true, 26);
}

fn check_reversal(current: bool, first_step: u64) {
    let mut result = None;
    for hz in [60, 100, 120, 144] {
        let (mut app, id) = timed_route(hz);
        if current {
            app.session.as_mut().unwrap().sim.enable_measured_steering();
        }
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
            if current
                && matches!(hz, 60 | 120)
                && std::env::var_os("OPENYR_PACING_PROOF").is_some()
            {
                capture(&app, &format!("motion-{hz}-{i:03}"));
            }
        }
        let s = app.session.as_ref().unwrap();
        println!("DISPLAY {hz} Hz first={first:?} arrival={arrival:?} samples={samples} max_step={stride:.3} tick={} hash={:016x}",s.sim.tick()-tick,s.sim.state_hash());
        assert_eq!((first, arrival), (Some(first_step), Some(first_step + 63)));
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
fn steering_preserves_drawn_travel_and_picks_after_alignment() {
    let (mut previous, id) = timed_route(100);
    let (mut current, _) = timed_route(100);
    current
        .session
        .as_mut()
        .unwrap()
        .sim
        .enable_measured_steering();
    let body = |app: &App| {
        let rgba = appearance::paint(app);
        let hits = app.object_hits.borrow();
        let pixels = rgba.as_chunks::<4>().0;
        let body: Vec<_> = hits
            .ids()
            .iter()
            .enumerate()
            .filter(|&(_, &unit)| unit == id)
            .map(|(i, _)| (i, pixels[i]))
            .collect();
        assert!(!body.is_empty());
        body
    };
    for app in [&mut previous, &mut current] {
        app.pointer.inside = false;
        app.view.zoom = 1.;
        app.view.center_on_cell(
            app.map.as_ref().unwrap(),
            (17., 17.),
            (SIZE.0 - SIDEBAR_W, SIZE.1),
        );
        // The first 10 ms sample takes the order at a whole tick.
        app.accum = Duration::from_millis(400);
    }
    let mut prior = std::collections::VecDeque::new();
    for frame in 1..=160 {
        for app in [&mut previous, &mut current] {
            app.present_match_frame(app.last_tick + Duration::from_millis(10));
        }
        if matches!(frame, 21 | 43 | 53 | 70 | 80 | 150 | 160) {
            capture(&previous, &format!("previous-{frame}"));
            capture(&current, &format!("current-{frame}"));
        }
        // Six ticks separate the two turns. The last turn step spans
        // three heading units instead of four at the start of travel.
        if matches!(frame, 43 | 44 | 70 | 150) {
            prior.push_back(body(&current));
        }
        if matches!(frame, 53 | 54 | 80 | 160) {
            let before = body(&previous);
            let after = prior.pop_front().unwrap();
            if frame == 53 {
                assert_eq!((before.len(), after.len()), (473, 472));
            } else {
                assert!(before == after, "body and picks at frame {frame}");
            }
        }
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
fn long_pans_at_the_viewport_edge_keep_their_speed_across_zooms() {
    let (mut app, _) = timed_route(120);
    app.pending.clear();
    app.menu.edge_scroll = true;
    app.pointer.inside = true;
    app.cursor = (f64::from(SIZE.0 - SIDEBAR_W - 1), 300.);
    app.menu.settings.scroll = 3;
    // Moving the viewport exercises input and bounds without allocating
    // an entire large battlefield.
    let map = app.map.as_mut().unwrap();
    map.width = 16384;
    map.height = 16384;

    for hz in [60, 100, 120, 144, 240] {
        let period = crate::frame_clock::display_period(Some(hz * 1000));
        for zoom in [1., 1.1, 1.2, 1.5, 2., 4.] {
            app.view.zoom = zoom;
            app.view.cam_x = 8192.;
            app.camera = Default::default();
            app.camera.edge_armed = true;
            let mut peak = 0.0_f64;
            for i in 0..=hz * 10 {
                let elapsed = period * i;
                app.update_camera(app.last_tick + elapsed, SIZE);
                let distance = f64::from(app.view.cam_x - 8192.) * f64::from(zoom);
                peak = peak.max((distance - 600. * elapsed.as_secs_f64()).abs());
            }
            assert!(peak < 0.01, "{hz} Hz at {zoom}x drifted {peak} pixels");
        }
    }
}

#[test]
fn long_pan_renders_five_pixel_steps_at_fractional_zoom() {
    let (mut app, id) = timed_route(120);
    app.selected.clear();
    app.pointer.inside = false;
    app.pending.clear();
    app.keys.insert(KeyCode::ArrowRight);
    app.menu.settings.scroll = 3;
    app.view.cam_x = 8192.;
    app.view.cam_y = 320.;
    app.view.zoom = 1.5;
    let map = app.map.as_mut().unwrap();
    map.width = 14000;
    map.height = 820;
    map.origin_x = -11850;
    map.rgba = [32, 60, 58, 255].repeat((map.width * map.height) as usize);
    let (x, _) = map.cell_to_px(14.5, 19.5);
    const LINE: [u8; 4] = [240, 212, 103, 255];
    for row in 0..map.height as usize {
        for col in x as usize..x as usize + 4 {
            let at = (row * map.width as usize + col) * 4;
            map.rgba[at..at + 4].copy_from_slice(&LINE);
        }
    }
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut last = None;
    let proof = std::env::var_os("OPENYR_LONG_PAN_PROOF");
    // At 120 Hz, the stripe and the clickable body should move five pixels
    // together. Rounding each frame's camera position lost a pixel at 1024.
    for i in 0..=1032 {
        let at = app.last_tick + app.display_period * i;
        app.update_camera(at, SIZE);
        if i < 1016 {
            continue;
        }
        app.draw_frame(&mut frame, SIZE.0, SIZE.1, at, &mut terrain);
        let col = frame.as_chunks::<4>().0[..SIZE.0 as usize]
            .iter()
            .position(|&p| p == LINE)
            .unwrap() as i32;
        let hits = app.object_hits.borrow();
        let left = (500..600)
            .find_map(|py| {
                (40..260).find(|&px| hits.at(&app, (f64::from(px), f64::from(py))) == Some(id))
            })
            .unwrap();
        if let Some((old, body)) = last {
            assert_eq!((old - col, body - left), (5, 5), "frame {i}");
        }
        last = Some((col, left));
        if let Some(dir) = &proof {
            println!("PANSTEP {i} {col} {left}");
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{i}.png")), png).unwrap();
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

#[test]
fn stationary_vehicle_does_not_slip_against_the_ground_during_a_pan() {
    let (mut app, id) = timed_route(120);
    app.selected.clear();
    app.pending.clear();
    app.pointer.inside = false;
    let map = app.map.as_mut().unwrap();
    let (x, y) = map.cell_to_px(14.5, 19.5);
    // A painted cross under the van gives a fixed reference for both axes.
    const PAINT: [u8; 4] = [255, 221, 115, 255];
    for row in y as usize - 110..y as usize + 110 {
        for col in x as usize - 110..x as usize + 110 {
            if (x as usize..x as usize + 4).contains(&col)
                || (y as usize..y as usize + 4).contains(&row)
            {
                let at = (row * map.width as usize + col) * 4;
                map.rgba[at..at + 4].copy_from_slice(&PAINT);
            }
        }
    }
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut drift = 0;
    for zoom in [1., 1.1, 1.2, 1.5, 2., 1. / 1.2] {
        app.view.zoom = zoom;
        let mut reference = None;
        for (step, offset) in [0., 0.25, 0.5, 0.75, 1., 2.34375, -0.25, -0.5, -0.75, 0.]
            .into_iter()
            .enumerate()
        {
            app.view.cam_x = x - (300. + offset) / zoom;
            app.view.cam_y = y - (300. - offset) / zoom;
            app.draw_frame(&mut frame, SIZE.0, SIZE.1, app.last_tick, &mut terrain);
            let pixels = frame.as_chunks::<4>().0;
            let col = (280..320)
                .find(|&i| pixels[240 * SIZE.0 as usize + i] == PAINT)
                .unwrap();
            let row = (280..320)
                .find(|&i| pixels[i * SIZE.0 as usize + 240] == PAINT)
                .unwrap();
            let hits = app.object_hits.borrow();
            let (left, top) = (240..360)
                .find_map(|py| {
                    (240..360)
                        .find(|&px| hits.at(&app, (px as f64, py as f64)) == Some(id))
                        .map(|px| (px, py))
                })
                .unwrap();
            let delta = (left - col as i32, top - row as i32);
            drift += usize::from(*reference.get_or_insert(delta) != delta);
            println!("ANCHOR {zoom} {step} {col} {row} {left} {top}");
            if let Some(dir) = std::env::var_os("OPENYR_ANCHOR_PROOF") {
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                std::fs::write(PathBuf::from(dir).join(format!("{zoom}-{step}.png")), png).unwrap();
            }
        }
    }
    assert_eq!(drift, 0);
}

#[test]
fn follow_keeps_the_moving_body_on_one_pixel_in_an_odd_viewport() {
    let (mut app, id) = timed_route(144);
    let (w, h) = (805, 601);
    app.frame_size = (w, h);
    app.camera.follow = Some(id);
    app.pointer.inside = false;
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut frame = vec![0; (w * h * 4) as usize];
    let mut previous = None;
    let mut shifts = 0;
    let mut last_x = 0.;
    let proof = std::env::var_os("OPENYR_FOLLOW_PROOF");
    for i in 0..=220 {
        let sample = app.frame_sample(app.next_frame).unwrap();
        app.present_match_frame(sample);
        // Sample the straight leg after the turn, including the rounding
        // boundary at frames 86 and 87. Proof runs capture the whole leg.
        if i < 84 || (proof.is_none() && ![86, 87, 88, 220].contains(&i)) {
            continue;
        }
        let s = app.session.as_ref().unwrap();
        let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let ((x, _), _) = s.animations.pose(unit);
        assert!(x > last_x);
        last_x = x;

        app.draw_frame(&mut frame, w, h, sample, &mut terrain);
        let hits = app.object_hits.borrow();
        let mut body = Vec::new();
        for y in 230..360 {
            for x in 245..390 {
                if hits.at(&app, (f64::from(x), f64::from(y))) == Some(id) {
                    body.push((x, y));
                }
            }
        }
        assert!(!body.is_empty());
        if let Some(dir) = &proof {
            println!("FOLLOW {i} {x} {:?} {}", body[0], body.len());
            let png = yr_render::png::encode_rgba(w, h, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{i:03}.png")), png).unwrap();
        }
        shifts += usize::from(previous.as_ref().is_some_and(|prior| prior != &body));
        previous = Some(body);
    }
    assert_eq!(shifts, 0);
}

#[test]
fn resuming_a_move_keeps_the_drawn_body_and_clickable_pixels_on_course() {
    let (mut app, id) = timed_route(120);
    app.session.as_mut().unwrap().match_config.speed = GameSpeed::Fast;
    app.selected.clear();
    app.pointer.inside = false;
    let start = app.last_tick;
    let period = app.display_period;
    let proof = std::env::var_os("OPENYR_RESUME_PROOF");
    let draw = |app: &App, index: i32| {
        let rgba = appearance::paint(app);
        let hits = app.object_hits.borrow();
        let mut pixels = Vec::new();
        for y in 235..355 {
            for x in 80..370 {
                if hits.at(app, (f64::from(x), f64::from(y))) == Some(id) {
                    pixels.push((x, y));
                }
            }
        }
        assert!(!pixels.is_empty());
        if let Some(dir) = &proof {
            println!("RESUME {index} {} {}", pixels[0].0, pixels.len());
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
            std::fs::write(PathBuf::from(dir).join(format!("{index}.png")), png).unwrap();
        }
        (rgba, pixels)
    };
    // Four redraws per step. Pause three quarters through a straight stride.
    for i in 0..=195 {
        app.present_match_frame(start + period * i);
        if proof.is_some() && (192..195).contains(&i) {
            draw(&app, i as i32 - 195);
        }
    }
    let (image, body) = draw(&app, 0);
    let state = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::Pause);
    app.present_match_frame(app.last_tick + Duration::from_secs(60));
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::Closed);
    let resume = app.last_tick;
    app.present_match_frame(resume);
    let (after, resumed) = draw(&app, 1);
    assert_eq!(body[0], resumed[0]);
    assert!(body == resumed && image == after);
    assert!(state == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    let mut x = body[0].0;
    for i in 1..=8 {
        app.present_match_frame(resume + period * i);
        let (_, pixels) = draw(&app, i as i32 + 1);
        assert!((0..=2).contains(&(pixels[0].0 - x)));
        x = pixels[0].0;
    }
    assert!(x > body[0].0);
}

#[test]
fn repeated_pauses_keep_the_turn_and_restart_the_simulation_interval() {
    for speed in GameSpeed::ALL {
        let (mut app, id) = timed_route(120);
        app.session.as_mut().unwrap().match_config.speed = speed;
        let tick = speed.tick();
        let pose = |app: &App| {
            let s = app.session.as_ref().unwrap();
            let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
            (s.sim.tick(), s.animations.pose(unit).1, unit.facing)
        };
        for _ in 0..8 {
            app.present_match_frame(app.last_tick + tick);
        }
        let (step, start, goal) = pose(&app);
        assert_ne!(start, goal);
        app.present_match_frame(app.last_tick + tick / 2);
        let mut turned = pose(&app);
        assert_ne!(turned.1, start);
        app.pending.push(Command::Stop { id });
        for _ in 0..2 {
            press_key(&mut app, KeyCode::Escape);
            app.present_match_frame(app.last_tick + Duration::from_secs(60));
            press_key(&mut app, KeyCode::Escape);
            assert_eq!(app.accum, Duration::ZERO);
            app.present_match_frame(app.last_tick);
            assert_eq!(pose(&app), turned);
            assert_eq!(app.pending, [Command::Stop { id }]);
            app.present_match_frame(app.last_tick + tick / 2);
            turned = pose(&app);
            assert_eq!(turned.0, step);
        }
        app.present_match_frame(app.last_tick + (tick - tick / 2));
        let (next, heading, _) = pose(&app);
        assert_eq!((next, heading), (step + 1, goal));
        assert!(app.pending.is_empty());
    }
}

#[test]
fn authored_route_matches_each_tick_with_uneven_refresh_and_sim_reload() {
    let (mut reference, id) = timed_route(60);
    let (mut replay, other) = timed_route(144);
    assert_eq!(id, other);
    let start = reference.last_tick;
    let alternate = replay.last_tick;
    let initial = reference.session.as_ref().unwrap().sim.tick();
    let interval = GameSpeed::VeryFast.tick();
    for tick in 1..=100 {
        let elapsed = interval * tick;
        reference.present_match_frame(start + elapsed);
        // Extra uneven wakes, with a common observation at each tick boundary.
        replay.present_match_frame(alternate + elapsed - interval / (2 + tick % 5));
        replay.present_match_frame(alternate + elapsed);
        let a = reference.session.as_ref().unwrap();
        let b = replay.session.as_mut().unwrap();
        if tick == 51 {
            b.sim = yr_sim::Sim::from_save_bytes(&b.sim.save_bytes().unwrap()).unwrap();
        }
        for s in [a, &*b] {
            assert_eq!(s.sim.tick(), initial + u64::from(tick), "tick {tick} clock");
        }
        let u = a.sim.units().iter().find(|u| u.id == id).unwrap();
        let v = b.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(u.x, v.x, "tick {tick} x");
        assert_eq!(u.y, v.y, "tick {tick} y");
        assert_eq!(
            a.animations.pose(u),
            b.animations.pose(v),
            "tick {tick} pose"
        );
        assert_eq!(
            a.sim.state_hash(),
            b.sim.state_hash(),
            "tick {tick} simulation"
        );
        if matches!(tick, 32 | 51 | 52 | 80 | 96) {
            let observe = |app: &App| {
                let frame = appearance::paint(app);
                let hits = app.object_hits.borrow();
                let mut pixels = Vec::new();
                for y in 235..355 {
                    for x in 0..(SIZE.0 - SIDEBAR_W) {
                        if hits.at(app, (f64::from(x), f64::from(y))) == Some(id) {
                            pixels.push((x, y));
                        }
                    }
                }
                assert!(!pixels.is_empty(), "tick {tick} missing body");
                (frame, pixels)
            };
            let (frame, pixels) = observe(&reference);
            let (other_frame, other_pixels) = observe(&replay);
            assert!(frame == other_frame, "tick {tick} RGBA");
            assert!(pixels == other_pixels, "tick {tick} pick mask");
        }
    }
}

#[test]
fn right_drag_keeps_the_ground_and_clickable_body_under_the_pointer() {
    let (mut app, id) = timed_route(120);
    app.view.cam_x = 8192.;
    app.view.cam_y = 300.;
    app.view.zoom = 1.5;
    let map = app.map.as_mut().unwrap();
    map.width = 9000;
    map.height = 850;
    map.origin_x = -8551;
    map.origin_y = 1;
    let (x, y) = map.cell_to_px(14.5, 19.5);
    assert_eq!((x, y), (8401., 509.));
    const LINE: [u8; 4] = [240, 212, 103, 255];
    map.rgba = [32, 60, 58, 255].repeat((map.width * map.height) as usize);
    for row in map
        .rgba
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(map.width as usize)
    {
        row[x as usize..x as usize + 4].fill(LINE);
    }
    let pending = app.pending.clone();
    let state = app.session.as_ref().unwrap().sim.state_hash();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut reference_hits = Vec::new();
    app.pointer_moved((520., 450.));
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    for (i, dx) in (0..=10).chain((0..10).rev()).chain([10]).enumerate() {
        app.pointer_moved((520. - f64::from(dx), 450.));
        app.draw_frame(&mut frame, SIZE.0, SIZE.1, app.last_tick, &mut terrain);
        let line = frame.as_chunks::<4>().0[..SIZE.0 as usize]
            .iter()
            .position(|&p| p == LINE)
            .unwrap() as i32;
        let hits = app.object_hits.borrow();
        let shift = if i < 3 { 0 } else { dx };
        let mut pixels = Vec::new();
        for py in 240..360 {
            for px in 240..360 {
                if hits.at(&app, (f64::from(px), f64::from(py))) == Some(id) {
                    pixels.push((px + shift, py));
                }
            }
        }
        let body = pixels.first().unwrap().0 - shift;
        // The marker starts at (8401 - 8192) * 1.5, rounded to 314.
        println!("DRAG {i} {dx} {shift} {line} {body}");
        assert_eq!(line, 314 - shift, "ground at event {i}");
        if i == 0 {
            reference_hits = pixels.clone();
        }
        assert!(pixels == reference_hits, "clickable body at event {i}");
        let anchor = 313.5 - f64::from(shift);
        let bounds = selection_box::Bounds::new((anchor, 300.), (anchor, 325.), SIZE).unwrap();
        let s = app.session.as_ref().unwrap();
        assert_eq!(
            bounds
                .ids(
                    app.map.as_ref().unwrap(),
                    &s.sim,
                    app.camera.projection(&app.view),
                    &s.animations
                )
                .next(),
            Some(id)
        );
        assert_eq!(app.window_to_map((anchor, 313.5)), (x, y));
        if let Some(dir) = std::env::var_os("OPENYR_DRAG_PROOF") {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{i:02}.png")), png).unwrap();
        }
    }
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert!(app.selected.contains(&id));
    assert_eq!(app.pending, pending);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), state);
}

#[test]
fn delayed_redraws_keep_the_pan_pose_and_pick_map_in_step() {
    // Wake phases in microseconds from the buffered Metal trace in #1342.
    // Keep the odd/even phase when moving each gap to the authored route.
    for wakes in [
        [(17, 688), (23, 7308), (25, 746)],
        [(88, 1122), (93, 7733), (95, 662)],
    ] {
        let first = wakes[0].0;
        let (mut steady, id) = timed_route(120);
        let (mut delayed, _) = timed_route(120);
        let mut steady_terrain = crate::terrain_frame::TerrainFrame::default();
        let mut delayed_terrain = crate::terrain_frame::TerrainFrame::default();
        let mut image = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        let mut recovered = image.clone();
        let period = steady.display_period;
        let start = steady.last_tick;
        let delayed_start = delayed.last_tick;
        for app in [&mut steady, &mut delayed] {
            app.selected.clear();
            app.pointer.inside = false;
            app.view.zoom = 1. / 1.1;
            app.view.center_on_cell(
                app.map.as_ref().unwrap(),
                (17., 17.),
                (SIZE.0 - SIDEBAR_W, SIZE.1),
            );
            app.menu.settings.scroll = 3;
            for _ in 0..first {
                let sample = app.frame_sample(app.next_frame).unwrap();
                app.present_match_frame(sample);
            }
            app.keys.insert(KeyCode::ArrowRight);
        }
        let origin = steady.view.cam_x;
        let observe = |app: &App| {
            let session = app.session.as_ref().unwrap();
            let unit = session.sim.units().iter().find(|u| u.id == id).unwrap();
            (
                session.sim.tick(),
                session.animations.pose(unit),
                session.sim.state_hash(),
            )
        };
        let mut previous = None;
        let mut next = first;
        for (i, phase) in wakes {
            for frame in next..=i {
                let at = steady.frame_sample(start + period * frame).unwrap();
                steady.present_match_frame(at);
                steady.draw_frame(&mut image, SIZE.0, SIZE.1, at, &mut steady_terrain);
            }
            next = i + 1;
            let due = period * i;
            let now = delayed_start + due + Duration::from_micros(phase);
            let sample = delayed.frame_sample(now).unwrap();
            assert_eq!(sample - delayed_start, due, "display step {i}");
            delayed.present_match_frame(sample);
            delayed.draw_frame(&mut recovered, SIZE.0, SIZE.1, now, &mut delayed_terrain);
            let state = observe(&delayed);
            assert_eq!(state, observe(&steady), "display step {i}");
            assert_eq!(delayed.view.cam_x, steady.view.cam_x);
            let distance = (delayed.view.cam_x - origin) * delayed.view.zoom;
            // The key is down for the first sample as well as the recovery.
            let expected = (i - first + 1) as f32 * 5.;
            assert!(
                (distance - expected).abs() < 0.01,
                "display step {i} pan {distance}"
            );
            assert!(image == recovered, "display step {i} RGBA");
            let hits = delayed.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            assert!(
                hits.ids() == steady.object_hits.borrow().ids(),
                "display step {i} picks"
            );
            if let Some((pose, old_hits)) = &previous {
                assert_ne!(*pose, state.1);
                assert!(hits.ids() != old_hits, "stale pick map at display step {i}");
            }
            println!(
                "step {i} tick {} pose {:?} pan {distance:.0} px matched",
                state.0, state.1
            );
            previous = Some((state.1, hits.ids().to_vec()));
        }
    }
}

#[test]
fn uncovered_window_redraws_the_current_vehicle_and_pick_map() {
    let (mut visible, id) = timed_route(100);
    let (mut covered, _) = timed_route(100);
    let mut expected = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut actual = expected.clone();
    let mut baseline = crate::terrain_frame::TerrainFrame::default();
    let mut cache = crate::terrain_frame::TerrainFrame::default();
    let mut old_hits = Vec::new();
    for app in [&mut visible, &mut covered] {
        app.pointer.inside = false;
        app.selected.clear();
        app.view.zoom = 1. / 1.2;
        app.view.center_on_cell(
            app.map.as_ref().unwrap(),
            (17., 17.),
            (SIZE.0 - SIDEBAR_W, SIZE.1),
        );
    }
    let observe = |app: &App| {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        (s.sim.tick(), s.animations.pose(u), s.sim.state_hash())
    };
    for step in 0..=32 {
        for app in [&mut visible, &mut covered] {
            if step == 14 {
                app.keys.insert(KeyCode::ArrowRight);
            }
            if step == 22 {
                app.keys.clear();
            }
            let at = app.frame_sample(app.next_frame).unwrap();
            app.present_match_frame(at);
        }
        let state = observe(&visible);
        let tick = state.0;
        assert_eq!(observe(&covered), state, "step {step}");
        assert_eq!(covered.view.cam_x, visible.view.cam_x);
        visible.draw_frame(
            &mut expected,
            SIZE.0,
            SIZE.1,
            visible.last_tick,
            &mut baseline,
        );
        if step == 8 {
            covered.set_occluded(true);
        }
        if step == 31 {
            covered.set_occluded(false);
            assert!(covered.view.dirty);
        }
        let hidden = (8..31).contains(&step);
        assert_eq!(covered.can_redraw(), !hidden, "step {step} tick {tick}");
        if hidden {
            continue;
        }
        covered.draw_frame(&mut actual, SIZE.0, SIZE.1, covered.last_tick, &mut cache);
        covered.view.dirty = false;
        assert!(actual == expected, "RGBA at step {step}");
        let hits = covered.object_hits.borrow();
        assert!(
            hits.ids() == visible.object_hits.borrow().ids(),
            "picks at step {step}"
        );
        assert!(hits.ids().contains(&id), "vehicle at step {step}");
        if step == 7 {
            old_hits = hits.ids().to_vec();
        } else if step >= 31 {
            assert!(hits.ids() != old_hits, "stale vehicle at step {step}");
        }
    }
}
