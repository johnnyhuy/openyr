use super::*;

mod air;
mod blast;
mod burst;
mod defence;
mod empty_rack;
mod first_step;
mod fog;
mod gattling;
mod grade;
mod height;
mod impact_audio;
mod moving_gun;
mod moving_hit;
mod pitch;
mod raised_trail;

const RULES: &str = "[AudioVisual]\nConditionYellow=50%\n[MTNK]\nDamageParticleSystems=Steam\n\
    Primary=Marker\n[Marker]\nDamage=5\nROF=90\nRange=10\nSpeed=17\n\
    Warhead=Chalk\nProjectile=Signal\n[Signal]\nImage=FLARE\n\
    [Chalk]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [Steam]\nBehavesLike=Smoke\nSpawns=yes\nSpawnFrames=16\nParticleCap=6\n\
    HoldsWhat=PUFF\n[PUFF]\nImage=PUFF\nBehavesLike=Smoke\nDeleteOnStateLimit=yes\n\
    EndStateAI=8\nStateAIAdvance=3\nTranslucency=30\n";
const ART: &str =
    "[FLARE]\nUseLineTrail=yes\nLineTrailColor=255,230,124\nLineTrailColorDecrement=12\n";

// Eight expanding steam clouds, with darker pixels below the centre.
fn steam() -> Vec<(String, Vec<u8>)> {
    let mut palette = vec![0; 768];
    palette[3..12].copy_from_slice(&[23, 30, 35, 46, 52, 54, 59, 62, 63]);
    let mut sheet = Vec::new();
    for n in [0u16, 18, 18, 8] {
        sheet.extend(n.to_le_bytes());
    }
    for i in 0..8 {
        for n in [0u16, 0, 18, 18] {
            sheet.extend(n.to_le_bytes());
        }
        for n in [1u32, 0, 0, 8 + 24 * 8 + 324 * i] {
            sheet.extend(n.to_le_bytes());
        }
    }
    for i in 0..8 {
        for y in -9..9 {
            for x in -9..9 {
                let r = 3 + i / 2;
                let inside = |dx: i32, dy: i32| (x - dx) * (x - dx) + (y - dy) * (y - dy) <= r * r;
                sheet.push(if inside(0, -2) || inside(-2, 1) || inside(2, 1) {
                    if y < -2 {
                        3
                    } else if y < 2 {
                        2
                    } else {
                        1
                    }
                } else {
                    0
                });
            }
        }
    }
    vec![("ANIM.PAL".into(), palette), ("PUFF.SHP".into(), sheet)]
}

fn match_scene() -> App {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    let mut files = steam();
    files.push(("ARTMD.INI".into(), ART.as_bytes().to_vec()));
    let mut session = session_with_files(RULES, RULES, files);
    session.sim.set_ai(None);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with(
        RULES,
        steam(),
    )));
    app.install_session(session);
    app.selected.clear();
    app.view.zoom = 2.0;
    app.center_world_at((18., 16.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    app
}

#[test]
fn particles_resume_on_the_same_pixels_and_expire_without_redraws() {
    let mut app = match_scene();
    let s = app.session.as_mut().unwrap();
    let rules = yr_rules::Rules::load(
        &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{RULES}")),
        &IniFile::parse(ART),
    );
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let source = s.sim.next_id_peek();
    let target = source + 1;
    let spawn = |y, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(18),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 200,
        armor: 3,
        weapon,
    };
    app.pending.extend([
        spawn(19, yr_sim::WeaponSpec::from_rules(&rules, "Marker")),
        Command::AssignOwner {
            id: source,
            owner: OWNER_PLAYER,
        },
        spawn(13, None),
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitHealth {
            id: target,
            health: 100,
        },
        Command::Attack { id: source, target },
    ]);
    for _ in 0..14 {
        app.tick_session();
    }
    let saved = app.session.as_ref().unwrap();
    assert!(!saved.particles.trails.is_empty() && !saved.particles.smoke.is_empty());
    let tick = saved.sim.tick();
    let bytes = snapshot::encode(saved).unwrap();
    let mut loaded = match_scene();
    snapshot::restore(loaded.session.as_mut().unwrap(), &bytes).unwrap();
    for i in 0..40 {
        let s = app.session.as_ref().unwrap();
        let r = loaded.session.as_ref().unwrap();
        assert_eq!(s.sim.state_hash(), r.sim.state_hash());
        assert_eq!(snapshot::encode(s).unwrap(), snapshot::encode(r).unwrap());
        if i <= 31 || i == 39 {
            let frame = appearance::paint(&loaded);
            assert!(
                frame == appearance::paint(&app),
                "difference at tick {}",
                tick + i
            );
            capture(&loaded, &format!("flight-{:02}", tick + i));
        }
        println!(
            "tick {} smoke {} trails {}",
            tick + i,
            r.particles.smoke.len(),
            r.particles.trails.len()
        );
        if i == 0 {
            capture(&app, "continuous");
            let reference = appearance::paint(&app);
            let mut p = std::mem::take(&mut loaded.session.as_mut().unwrap().particles);
            capture(&loaded, "no-history");
            std::mem::swap(
                &mut p.smoke,
                &mut loaded.session.as_mut().unwrap().particles.smoke,
            );
            assert!(
                appearance::paint(&loaded) != reference,
                "missing trail changes pixels"
            );
            std::mem::swap(&mut p, &mut loaded.session.as_mut().unwrap().particles);
            assert!(
                appearance::paint(&loaded) != reference,
                "missing smoke changes pixels"
            );
            loaded.session.as_mut().unwrap().particles.smoke = p.smoke;
        }
        for a in [&mut app, &mut loaded] {
            if i == 10 {
                a.pending.push(Command::SetMapUnitHealth {
                    id: target,
                    health: 256,
                });
            }
            a.tick_session();
        }
    }
    let end = loaded.session.as_ref().unwrap();
    assert!(end.particles.trails.is_empty() && end.particles.smoke.is_empty());
    assert_ne!(&snapshot::encode(end).unwrap()[8..12], &13u32.to_le_bytes());
}

pub(super) const ROCKET: &str = "[AudioVisual]\nDirectRockingCoefficient=1.5\n[MTNK]\nLocomotor={4A582741-9839-11d1-B709-00A024DDAFD1}\nWeight=1\nPrimary=Rocket\n[Rocket]\nDamage=80\nROF=240\nRange=10\nSpeed=18\nProjectile=Dart\nWarhead=Blast\n[Dart]\nImage=DART\n[Blast]\nRocker=yes\nCellSpread=1.5\nAnimList=PUFF\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
fn rocket_scene(line: bool) -> App {
    rocket_with_art(line, "", ROCKET)
}

pub(in super::super) fn rocket_files() -> Vec<(String, Vec<u8>)> {
    let mut files = steam();
    let mut dart = Vec::new();
    for n in [0u16, 9, 3, 1, 0, 0, 9, 3] {
        dart.extend(n.to_le_bytes());
    }
    for n in [1u32, 0, 0, 32] {
        dart.extend(n.to_le_bytes());
    }
    dart.extend([
        4, 0, 0, 0, 0, 0, 6, 0, 0, 6, 4, 4, 14, 14, 14, 14, 6, 6, 4, 0, 0, 0, 0, 0, 6, 0, 0,
    ]);
    files.push(("DART.SHP".into(), dart));
    files
}

/// A match in which missiles follow their target, as before #1900. Most tests
/// here are about the turns of such a flight.
fn rocket_with_art(line: bool, art: &str, rules: &str) -> App {
    let mut app = new_rocket_match(line, art, rules);
    let nothing = yr_rules::Rules::load(&IniFile::default(), &IniFile::default());
    let sim = &mut app.session.as_mut().unwrap().sim;
    sim.configure_rocket_aim(&[], &nothing);
    assert!(!sim.aims_rockets_at_cells());
    app
}

fn new_rocket_match(line: bool, art: &str, rules: &str) -> App {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    let files = rocket_files();
    let mut assets = files.clone();
    let mut shown = "[MTNK]\nVoxel=yes\n".to_string();
    if line {
        shown.push_str(
            "[DART]\nUseLineTrail=yes\nLineTrailColor=15,100,140\nLineTrailColorDecrement=12\n",
        );
    }
    assets.push(("ARTMD.INI".into(), (shown + art).into_bytes()));
    let mut session = session_with_files(rules, rules, assets);
    session.sim.set_ai(None);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with(
        rules, files,
    )));
    app.install_session(session);
    app.selected.clear();
    app.view.zoom = 2.;
    app.center_world_at((17., 17.), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app.pointer.inside = false;
    app
}

/// Make this a match from before #1850. Its pairs leave as far apart as
/// `SpawnReloadRate` says, and a new match always takes 20 ticks.
fn as_an_older_match(app: &mut App) {
    let nothing = yr_rules::Rules::load(&IniFile::default(), &IniFile::default());
    let sim = &mut app.session.as_mut().unwrap().sim;
    sim.configure_fleet(&[], &nothing);
    assert!(!sim.uses_fleet_rules());
}

fn launch_rocket(app: &mut App) -> u32 {
    fire(app, ROCKET)
}

fn spot(app: &mut App, x: i32, y: i32) {
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|u| u == "MTNK").unwrap() as u16;
    app.pending.push(Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 300,
        armor: 3,
        weapon: None,
    });
}

fn fire(app: &mut App, weapon_rules: &str) -> u32 {
    fire_between(app, weapon_rules, (15, 19), (18, 16))
}

fn fire_between(app: &mut App, weapon_rules: &str, from: (i32, i32), to: (i32, i32)) -> u32 {
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let source = s.sim.next_id_peek();
    let target = source + 1;
    let rules = yr_rules::Rules::load(
        &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{weapon_rules}")),
        &IniFile::default(),
    );
    let weapon = yr_sim::WeaponSpec::trigger(&rules, "Rocket").unwrap();
    let spawn = |x, y, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: Loco::Track,
        speed: Fix::ONE,
        hp: 400,
        armor: 3,
        weapon,
    };
    app.pending.extend([
        spawn(from.0, from.1, Some(weapon)),
        Command::AssignOwner {
            id: source,
            owner: OWNER_PLAYER,
        },
        spawn(to.0, to.1, None),
        Command::AssignOwner {
            id: target,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing {
            id: target,
            facing: 32,
        },
        Command::Attack { id: source, target },
    ]);
    target
}

#[test]
fn same_launcher_arrivals_use_each_final_approach() {
    let rules = ROCKET
        .replace("Speed=18", "Speed=4")
        .replace("ROF=240", "ROF=64");
    let scene = || rocket_with_art(true, "", &rules);
    let launch = || {
        let mut app = scene();
        let target = fire_between(&mut app, &rules, (11, 17), (17, 17));
        (app, target)
    };
    let (mut pair, target) = launch();
    let source = target - 1;
    let mut loaded = scene();
    let mut single = launch().0;
    let proof = std::env::var_os("OPENYR_ARRIVAL_PROOF");
    // At 16 leptons per tick the six-cell shot and the two-cell
    // shot released 64 ticks later both arrive on tick 97.
    let mut hits = Vec::new();
    let mut hp = 400;
    for index in 0..116 {
        for app in [&mut pair, &mut single] {
            if index == 1 {
                app.pending.push(Command::Move {
                    id: source,
                    x: Fix::from_int(19),
                    y: Fix::from_int(17),
                });
            }
            if index == 65 {
                app.pending.push(Command::Destroy { id: source });
            }
        }
        if index == 64 {
            pair.pending.push(Command::Attack { id: source, target });
        }
        pair.tick_session();
        single.tick_session();
        let s = pair.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        assert_eq!((u.x, u.y), (Fix::from_int(17), Fix::from_int(17)));
        if u.hp != hp {
            hits.push((tick, hp - u.hp));
            hp = u.hp;
        }
        let lean = s.vehicle_tilt(target);
        let control = single.session.as_ref().unwrap().vehicle_tilt(target);
        assert_eq!(lean, [0; 2], "opposing hits on tick {tick}");
        if tick == 99 {
            assert_eq!(control, [44, 0]);
        }
        if tick == 96 {
            assert!(s.sim.units().iter().all(|u| u.id != source));
            let shots = s.sim.projectiles();
            assert_eq!(shots.len(), 2);
            assert_eq!(shots[0].origin, shots[1].origin);
            for (p, dx) in shots.iter().zip([-16, 16]) {
                assert_eq!((p.x, p.y), (u.x + Fix::from_raw(dx), u.y));
            }
        }
        if let Some(dir) = &proof {
            if tick >= 72 {
                for (name, app) in [("", &pair), ("single-", &single)] {
                    let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(app));
                    std::fs::write(
                        PathBuf::from(dir).join(format!("{name}{:02}.png", tick - 72)),
                        png,
                    )
                    .unwrap();
                }
            }
            println!(
                "ARRIVAL {index} {tick} {hp} {} {} {} {} {:016x}",
                lean[0],
                lean[1],
                control[0],
                control[1],
                s.sim.state_hash()
            );
        }
        if tick >= 96 {
            if tick == 96 {
                let mut other = loaded.session.take().unwrap();
                snapshot::restore(&mut other, &snapshot::encode(s).unwrap()).unwrap();
                loaded.install_session(other);
            } else {
                loaded.tick_session();
            }
            let other = loaded.session.as_ref().unwrap();
            assert_eq!(other.sim.state_hash(), s.sim.state_hash());
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                appearance::paint(&pair) == appearance::paint(&loaded),
                "tick {tick}"
            );
        }
    }
    assert_eq!(hits, [(97, 160)]);
}

#[test]
fn rocket_impact_rocks_the_visible_vehicle_then_settles_on_its_anchor() {
    let mut app = rocket_scene(false);
    let target = launch_rocket(&mut app);
    let mask = |app: &App| {
        let hits = app.object_hits.borrow();
        let mut result = Vec::new();
        for y in 220..370 {
            for x in 348..540 {
                if hits.at(app, (f64::from(x), f64::from(y))) == Some(target) {
                    result.push((x, y));
                }
            }
        }
        assert!(!result.is_empty());
        result
    };
    let proof = std::env::var_os("OPENYR_IMPACT_PROOF");
    let mut initial = None;
    let mut arrival = None;
    let mut moved = 0;
    let mut restored = rocket_scene(false);
    for i in 0..64 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        assert_eq!((u.x, u.y), (Fix::from_int(18), Fix::from_int(16)));
        let image = appearance::paint(&app);
        let body = mask(&app);
        if i == 0 {
            assert_eq!(s.sim.projectiles().len(), 1);
            initial = Some(body.clone());
        }
        let changed = initial.as_ref().unwrap() != &body;
        if u.hp < 400 {
            arrival.get_or_insert(i);
        }
        if let Some(dir) = &proof {
            println!(
                "ROCKET {i} {} {} {} {} {}",
                s.sim.tick(),
                u.hp,
                body.len(),
                body[0].0,
                body[0].1
            );
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image);
            std::fs::write(PathBuf::from(dir).join(format!("{i:02}.png")), png).unwrap();
        }
        let Some(hit) = arrival else {
            assert!(!changed);
            continue;
        };
        let age = i - hit;
        if age == 2 {
            let bytes = snapshot::encode(s).unwrap();
            let mut loaded = restored.session.take().unwrap();
            snapshot::restore(&mut loaded, &bytes).unwrap();
            restored.install_session(loaded);
        }
        if age >= 2 {
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(
                image == appearance::paint(&restored),
                "restored frame {age}"
            );
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            restored.tick_session();
        }
        if age == 0 {
            let hash = s.sim.state_hash();
            let s = app.session.as_mut().unwrap();
            assert_eq!(s.vehicle_tilt(target), [0; 2]);
            assert!(s.present_motion(0.5));
            let lean = s.vehicle_tilt(target);
            assert_ne!(lean, [0; 2]);
            s.animations.restart_interval();
            assert!(!s.present_motion(0.));
            assert_eq!(s.vehicle_tilt(target), lean);
            assert_eq!(s.sim.state_hash(), hash);
            appearance::paint(&app);
            assert_ne!(mask(&app), body);
        }
        moved += usize::from(changed);
        if age == 20 {
            assert!(!changed);
            break;
        }
    }
    assert!(arrival.is_some());
    assert!(moved >= 6, "only {moved} frames changed the body");
}

#[test]
fn rocket_and_line_advance_on_display_frames_without_changing_impact_time() {
    use yr_app::match_config::GameSpeed;
    let mut app = rocket_scene(true);
    let target = launch_rocket(&mut app);
    app.session.as_mut().unwrap().match_config.speed = GameSpeed::Fast;
    app.tick_session();
    let start = app.last_tick;
    let period = crate::frame_clock::display_period(Some(120_000));
    let proof = std::env::var_os("OPENYR_FLIGHT_PROOF");
    let mut samples = Vec::new();
    let mut redraws = 0;
    let mut impact = None;
    for frame in 0..=60 {
        app.view.dirty = false;
        app.present_match_frame(start + period * frame);
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
        if hp < 400 {
            impact.get_or_insert((frame, tick, hp));
        }
        let rgba = appearance::paint(&app);
        let start = 300 * SIZE.0 as usize;
        let row = &rgba.as_chunks::<4>().0[start..start + SIZE.0 as usize];
        // The cream centre and blue line are unique to the authored rocket.
        let body = row.iter().position(|pixel| *pixel == [255, 251, 195, 255]);
        let line = row
            .iter()
            .rposition(|pixel| pixel[2] > 170 && pixel[0] < 110);
        if let Some(dir) = &proof {
            println!(
                "FLIGHT {frame} {tick} {hp} {body:?} {line:?} {}",
                app.view.dirty
            );
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
            std::fs::write(PathBuf::from(dir).join(format!("{frame:02}.png")), png).unwrap();
        }
        // A 360-pixel shot has 60 live redraws, including the
        // interval where the first recorded line expires. The first
        // cream pixel is two pixels left of the centre at this zoom.
        if (1..60).contains(&frame) {
            assert!(
                body.unwrap().abs_diff(74 + 6 * frame as usize) <= 1,
                "frame {frame}: {body:?}"
            );
        }
        if frame == 60 {
            assert!(body.is_none());
        }
        if (8..=48).contains(&frame) {
            samples.push((body.unwrap(), line.unwrap()));
            if frame % 4 != 0 && app.view.dirty {
                redraws += 1;
            }
        }
    }
    assert_eq!(impact, Some((60, 17, 320)));
    assert_eq!(redraws, 30);
    for pair in samples.windows(2) {
        let (x, tail) = pair[0];
        let (next, end) = pair[1];
        assert!((5..=7).contains(&(next - x)), "{pair:?}");
        assert!((5..=7).contains(&(end - tail)), "{pair:?}");
    }
}

#[test]
fn line_trail_uses_the_fractional_pan_origin() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 1.0;
    app.selected.clear();
    let (mx, my) = app.map.as_ref().unwrap().cell_to_px(14.0, 16.0);
    app.view.cam_x = mx - 160.0;
    app.view.cam_y = my - 320.0;
    let now = Instant::now();
    app.update_camera(now, SIZE);
    let still = appearance::paint(&app);
    let session = app.session.as_mut().unwrap();
    let tick = session.sim.tick();
    session.particles.trails.push(yr_app::effects::Trail {
        impact_target: None,
        end_altitude: 0,
        launch: None,
        shooter: None,
        offsets: Default::default(),
        source: 0,
        from: (Fix::from_int(14), Fix::from_int(16)),
        to: (Fix::from_int(17), Fix::from_int(13)),
        born: tick,
        style: yr_render::LineTrail {
            color: [120, 40, 15],
            decrement: 12,
        },
    });
    let saved = snapshot::encode(session).unwrap();
    let original = appearance::paint(&app);
    let pixel =
        |frame: &[u8], x: usize, y: usize| frame.as_chunks::<4>().0[y * SIZE.0 as usize + x];
    let lit_columns = |frame: &[u8], background: &[u8], y| {
        (160..340)
            .filter(|&x| pixel(frame, x, y)[0] == pixel(background, x, y)[0].saturating_add(120))
            .count()
    };
    assert_eq!(lit_columns(&original, &still, 319), 180);
    assert_eq!(lit_columns(&original, &still, 320), 180);

    let rounded_y = app.view.cam_y;
    let arrow = PhysicalKey::Code(KeyCode::ArrowDown);
    app.keyboard_input(arrow, ElementState::Pressed, None, false, false);
    app.update_camera(now + Duration::from_nanos(1), SIZE);
    app.keyboard_input(arrow, ElementState::Released, None, false, false);
    let pan_y = app.camera.origin(&app.view).1;
    assert_eq!(app.view.cam_y, rounded_y);
    assert!(pan_y > f64::from(rounded_y));
    let panned = appearance::paint(&app);
    assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
    app.session.as_mut().unwrap().particles.trails.clear();
    let background = appearance::paint(&app);
    let upper = lit_columns(&panned, &background, 319);
    let lower = lit_columns(&panned, &background, 320);
    if let Some(dir) = std::env::var_os("OPENYR_TRAIL_PAN_PROOF") {
        std::fs::write(
            PathBuf::from(dir).join("trail-pan.png"),
            yr_render::png::encode_rgba(SIZE.0, SIZE.1, &panned),
        )
        .unwrap();
    }
    println!(
        "tick {tick}: camera y={rounded_y:.9} to {pan_y:.9}; trail pixels in rows 319 and 320: {upper}, {lower}"
    );
    assert_eq!(upper, 180);
    assert_eq!(lower, 0, "the lower trail row ignored the fractional pan");
}

#[test]
fn fractional_flight_is_repeatable_across_pause_and_reload() {
    let mut app = rocket_scene(true);
    launch_rocket(&mut app);
    for _ in 0..7 {
        app.tick_session();
    }
    let s = app.session.as_ref().unwrap();
    let save = snapshot::encode(s).unwrap();
    let hash = s.sim.state_hash();
    let exact = appearance::paint(&app);
    let s = app.session.as_mut().unwrap();
    assert!(s.present_motion(0.75));
    let sample = appearance::paint(&app);
    assert!(sample != exact);
    assert!(sample == appearance::paint(&app));
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.state_hash(), hash);
    assert!(save == snapshot::encode(s).unwrap());
    press_key(&mut app, KeyCode::Escape);
    app.present_match_frame(app.last_tick + Duration::from_secs(60));
    press_key(&mut app, KeyCode::Escape);
    app.present_match_frame(app.last_tick);
    assert!(sample == appearance::paint(&app));

    let mut loaded = rocket_scene(true);
    let mut session = loaded.session.take().unwrap();
    snapshot::restore(&mut session, &save).unwrap();
    loaded.install_session(session);
    assert!(exact == appearance::paint(&loaded));
    assert!(loaded.session.as_mut().unwrap().present_motion(0.75));
    assert!(sample == appearance::paint(&loaded));
}

#[test]
fn a_flight_sample_never_extends_the_line_into_fog() {
    let mut app = rocket_scene(true);
    launch_rocket(&mut app);
    for _ in 0..5 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.explored_terrain_fog = true;
    let p = s.sim.projectiles()[0];
    let (dx, dy) = s.sim.projectile_motion(&p).unwrap();
    assert!(s.sight().point(p.x, p.y));
    assert!(!s.sight().point(p.x + dx, p.y + dy));
    s.present_motion(0.75);
    let frame = s.projectile_frame(&p).unwrap();
    assert_eq!(frame.position, (p.x, p.y));
    assert!(frame.tip.is_none());
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.present_motion(0.75);
    assert!(s.projectile_frame(&s.sim.projectiles()[0]).is_none());
}

#[test]
fn crossing_rockets_follow_the_same_paths_as_two_separate_flights() {
    check_crossing(ROCKET, 0, "OPENYR_CROSS_PROOF");
}

#[test]
fn crossing_raised_trails_retain_separate_heights_after_reload() {
    check_crossing(SPAWNED, 6, "OPENYR_RAISED_CROSS_PROOF");
}

fn check_crossing(profile: &str, delay: u64, output: &str) {
    let rules = profile.replace("Speed=18", "Speed=8");
    let scene = || {
        let mut app = rocket_with_art(true, "[MTNK]\nPrimaryFireFLH=150,0,130\n", &rules);
        if delay > 0 {
            let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
            grid.cell_mut(15, 17).unwrap().height = 2;
            app.session.as_mut().unwrap().sim.set_terrain(grid);
        }
        app
    };
    let weapon = yr_sim::WeaponSpec::trigger(
        &yr_rules::Rules::load(
            &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{rules}")),
            &IniFile::default(),
        ),
        "Rocket",
    )
    .unwrap();
    let setup = |fire: [bool; 2]| {
        let mut app = scene();
        let s = app.session.as_ref().unwrap();
        let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
        let first = s.sim.next_id_peek();
        for (n, (x, y)) in [(15, 17), (17, 15), (19, 17), (17, 19)]
            .into_iter()
            .enumerate()
        {
            let id = first + n as u32;
            app.pending.extend([
                Command::Spawn {
                    kind,
                    x: Fix::from_int(x),
                    y: Fix::from_int(y),
                    loco: Loco::Track,
                    speed: Fix::ZERO,
                    hp: 400,
                    armor: 3,
                    weapon: (n < 2).then_some(weapon),
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]);
        }
        for (id, enabled) in [first, first + 1].into_iter().zip(fire) {
            if enabled {
                app.pending.push(Command::Attack { id, target: id + 2 });
            }
        }
        (app, first)
    };
    let (mut pair, first) = setup([true, true]);
    let mut solo = [setup([true, false]).0, setup([false, true]).0];
    let mut loaded = scene();
    let proof = std::env::var_os(output);
    let mut different = Vec::new();
    for index in 0..50 {
        for app in std::iter::once(&mut pair).chain(&mut solo) {
            if index == 1 {
                app.pending.extend([
                    Command::Destroy { id: first },
                    Command::Destroy { id: first + 1 },
                ]);
            }
            app.tick_session();
        }
        let s = pair.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let (bodies, lines) = s.flight_layer();
        let mut offsets = [0.; 2];
        let mut hp = [0; 2];
        for (i, app) in solo.iter().enumerate() {
            let (single, trail) = app.session.as_ref().unwrap().flight_layer();
            assert_eq!(bodies.len(), 2 * single.len());
            assert_eq!(lines.len(), 2 * trail.len());
            let mut matches = lines
                .iter()
                .skip(i)
                .step_by(2)
                .zip(&trail)
                .all(|(a, b)| a.offsets == b.offsets);
            if let Some(shot) = single.first() {
                assert_eq!(shot.position, bodies[i].position);
                matches &= shot.offset == bodies[i].offset;
                offsets[i] = bodies[i].offset.0;
            }
            if !matches {
                different.push((tick, i));
            }
            let id = first + 2 + i as u32;
            hp[i] = s.sim.units().iter().find(|u| u.id == id).unwrap().hp;
            assert_eq!(hp[i], if tick < 33 + delay { 400 } else { 320 });
        }
        let frame = appearance::paint(&pair);
        if tick >= 17 + delay {
            if tick == 17 + delay {
                assert_eq!(bodies[0].position, bodies[1].position);
                if delay > 0 {
                    assert_ne!(bodies[0].offset.1, bodies[1].offset.1);
                }
                let mut other = loaded.session.take().unwrap();
                snapshot::restore(&mut other, &snapshot::encode(s).unwrap()).unwrap();
                loaded.install_session(other);
            } else {
                loaded.tick_session();
            }
            let other = loaded.session.as_ref().unwrap();
            assert!(frame == appearance::paint(&loaded), "tick {tick}");
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
        }
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!(
                "CROSS {index} {tick} {} {} {} {} {} {:016x}",
                hp[0],
                hp[1],
                offsets[0],
                offsets[1],
                lines.len(),
                s.sim.state_hash()
            );
        }
        if tick == 17 + delay {
            for app in [&mut pair, &mut loaded].into_iter().chain(&mut solo) {
                app.session.as_mut().unwrap().present_motion(0.5);
            }
            let (sample, _) = pair.session.as_ref().unwrap().flight_layer();
            assert!(appearance::paint(&pair) == appearance::paint(&loaded));
            for (i, app) in solo.iter().enumerate() {
                let (single, _) = app.session.as_ref().unwrap().flight_layer();
                assert_eq!(single[0].offset, sample[i].offset);
                let tip = sample[i].tip.unwrap();
                assert_eq!(tip.offsets, single[0].tip.unwrap().offsets);
                assert_eq!(tip.shooter, Some(first + i as u32));
            }
        }
    }
    assert!(
        different.is_empty(),
        "crossed flights diverged at {different:?}"
    );
}

#[test]
fn long_flight_preserves_the_launch_point_after_the_line_fades() {
    let rules = ROCKET.replace("Speed=18", "Speed=8\nAnim=PUFF");
    let scene = || rocket_with_art(true, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
    let mut app = scene();
    let target = fire(&mut app, &rules);
    let mut restored = scene();
    let proof = std::env::var_os("OPENYR_TRAIL_PROOF");
    let mut previous = None;
    let mut hit = None;
    for index in 0..55 {
        if index == 1 {
            app.pending.push(Command::Destroy { id: target - 1 });
        }
        if index == 8 {
            app.pending.push(Command::Move {
                id: target,
                x: Fix::from_int(19),
                y: Fix::from_int(16),
            });
        }
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let frame = appearance::paint(&app);
        let victim = s.sim.units().iter().find(|u| u.id == target).unwrap();
        let (shots, lines) = s.flight_layer();
        assert!(lines.windows(2).all(|p| p[0].offsets[1] == p[1].offsets[0]));
        let offset = lines.last().map_or((0., 0.), |t| t.offsets[1]);
        if let Some(shot) = shots.first() {
            assert_eq!(shot.offset, offset);
            assert!(
                offset.0 > 0. && offset.1 < 0.,
                "lost firing point at tick {tick}"
            );
            if let Some((x, y)) = previous {
                assert!(
                    f32::abs(offset.0 - x) < 1. && f32::abs(offset.1 - y) < 1.,
                    "jump at tick {tick}"
                );
            }
            previous = Some(offset);
            assert_eq!(victim.hp, 400);
        } else {
            hit.get_or_insert(tick);
            assert_eq!(offset, (0., 0.));
            assert_eq!(victim.hp, 320);
        }
        if index >= 15 {
            if index == 15 {
                assert!(lines[0].born > 2);
                let bytes = snapshot::encode(s).unwrap();
                let mut other = restored.session.take().unwrap();
                snapshot::restore(&mut other, &bytes).unwrap();
                restored.install_session(other);
            } else {
                restored.tick_session();
            }
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(frame == appearance::paint(&restored), "tick {tick}");
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
        }
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!(
                "TRAIL {index} {tick} {} {} {} {} {:016x}",
                victim.hp,
                offset.0,
                offset.1,
                lines.len(),
                s.sim.state_hash()
            );
        }
        if tick == 17 {
            for app in [&mut app, &mut restored] {
                let session = app.session.as_mut().unwrap();
                session.present_motion(0.5);
                let (sample, trail) = session.flight_layer();
                let tip = sample[0].tip.unwrap();
                assert_eq!(
                    tip.offsets,
                    [trail.last().unwrap().offsets[1], sample[0].offset]
                );
                assert!(sample[0].offset.0 > 0. && sample[0].offset.0 < offset.0);
            }
        }
    }
    assert_eq!(hit, Some(42));
    assert!(app.session.as_ref().unwrap().particles.trails.is_empty());
}

#[test]
fn a_shell_cannot_recover_its_launch_after_crossing_fog() {
    let mut app = rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=150,0,100\n", ROCKET);
    launch_rocket(&mut app);
    for _ in 0..5 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    assert_ne!(s.flight_layer().0[0].offset, (0., 0.));
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.explored_terrain_fog = true;
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    assert!(s.flight_layer().0.is_empty());
    s.sim.enable_exploration(vec![8; s.kinds.len()]);
    assert_eq!(s.flight_layer().0[0].offset, (0., 0.));
}

#[test]
fn shells_from_one_gun_keep_separate_distances_after_the_first_hit() {
    let rules = ROCKET.replace("ROF=240", "ROF=5");
    let scene = || rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
    let mut app = scene();
    let target = fire(&mut app, &rules);
    for _ in 0..7 {
        app.tick_session();
    }
    let mut restored = scene();
    let mut session = restored.session.take().unwrap();
    snapshot::restore(
        &mut session,
        &snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
    )
    .unwrap();
    restored.install_session(session);
    let mut counts = Vec::new();
    for i in 0..17 {
        let current = app.session.as_ref().unwrap().flight_layer().0;
        if counts.last() != Some(&current.len()) {
            counts.push(current.len());
        }
        assert!(current.iter().all(|s| s.offset.0 > 0.));
        if let [first, second] = current.as_slice() {
            assert!(first.offset.0 < second.offset.0);
        }
        assert!(appearance::paint(&app) == appearance::paint(&restored));
        for game in [&mut app, &mut restored] {
            if i == 0 {
                game.pending.push(Command::Destroy { id: target - 1 });
            }
            game.tick_session();
        }
    }
    assert_eq!(counts, [2, 1, 0]);
}

#[test]
fn shell_path_is_independent_of_its_line_trail() {
    let rules = ROCKET.replace("Speed=18", "Speed=8\nAnim=PUFF");
    let scene = |line| rocket_with_art(line, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
    let mut plain = scene(false);
    let target = fire(&mut plain, &rules);
    let mut lined = scene(true);
    assert_eq!(fire(&mut lined, &rules), target);
    let mut restored = scene(false);
    let proof = std::env::var_os("OPENYR_SHELL_PROOF");
    let mut errors = Vec::new();
    let mut hit = None;
    for index in 0..49 {
        for app in [&mut plain, &mut lined] {
            if index == 1 {
                app.pending.push(Command::Destroy { id: target - 1 });
            }
            if index == 8 {
                app.pending.push(Command::Move {
                    id: target,
                    x: Fix::from_int(19),
                    y: Fix::from_int(16),
                });
            }
            app.tick_session();
        }
        let s = plain.session.as_ref().unwrap();
        let control = lined.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
        assert_eq!(s.sim.state_hash(), control.sim.state_hash());
        let (shots, lines) = s.flight_layer();
        assert!(lines.is_empty() && s.particles.trails.is_empty());
        let expected = control.flight_layer().0;
        assert_eq!(shots.len(), expected.len());
        let offset = shots.first().map_or((0., 0.), |p| p.offset);
        let reference = expected.first().map_or((0., 0.), |p| p.offset);
        if shots.is_empty() {
            hit.get_or_insert(tick);
            assert_eq!(hp, 320);
        } else {
            assert_eq!(hp, 400);
            assert!(reference.0 > 0. && reference.1 < 0.);
        }
        if let Some(dir) = &proof {
            for (name, app) in [("", &plain), ("lined-", &lined)] {
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(app));
                std::fs::write(
                    PathBuf::from(dir).join(format!("{name}{index:02}.png")),
                    png,
                )
                .unwrap();
            }
            println!(
                "SHELL {index} {tick} {hp} {} {} {} {} {:016x}",
                offset.0,
                offset.1,
                reference.0,
                reference.1,
                s.sim.state_hash()
            );
        }
        if index >= 13 {
            if index == 13 {
                let mut other = restored.session.take().unwrap();
                snapshot::restore(&mut other, &snapshot::encode(s).unwrap()).unwrap();
                restored.install_session(other);
            } else {
                restored.tick_session();
            }
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                appearance::paint(&plain) == appearance::paint(&restored),
                "restored at {tick}"
            );
        }
        for phase in [0., 0.25, 0.5, 0.75, 1.] {
            for app in [&mut plain, &mut lined] {
                app.session.as_mut().unwrap().present_motion(phase);
            }
            let a = plain.session.as_ref().unwrap().flight_layer().0;
            let b = lined.session.as_ref().unwrap().flight_layer().0;
            for (a, b) in a.iter().zip(&b) {
                assert!(a.tip.is_none());
                assert_eq!(a.position, b.position);
                if (a.offset.0 - b.offset.0).abs() > 0.0001
                    || (a.offset.1 - b.offset.1).abs() > 0.0001
                {
                    errors.push((tick, phase, a.offset, b.offset));
                }
            }
        }
    }
    assert_eq!(hit, Some(42));
    assert!(
        errors.is_empty(),
        "{} samples off path, first {:?}",
        errors.len(),
        errors.first()
    );
}

#[test]
fn firing_point_moves_the_flash_and_line_together_and_survives_reload() {
    let rules = ROCKET.replace("Speed=18", "Speed=64\nAnim=PUFF");
    let scene = || rocket_with_art(true, "[MTNK]\nPrimaryFireFLH=150,0,100\n", &rules);
    let mut app = scene();
    let target = fire(&mut app, &rules);
    let proof = std::env::var_os("OPENYR_MUZZLE_PROOF");
    let mut measured = None;
    for i in 0..5 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let frame = appearance::paint(&app);
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{i:02}.png")), png).unwrap();
        }
        if i == 0 {
            let u = s.sim.units().iter().find(|u| u.id == target - 1).unwrap();
            let p = s.sim.projectiles()[0];
            let a = app
                .effects
                .active
                .iter()
                .find(|e| e.name == "PUFF")
                .unwrap();
            println!("FIRE facing={} pos=({}, {}) flash=({}, {}) projectile=({}, {}) tick={} hash={:016x}",u.facing,u.x.raw(),u.y.raw(),a.x.raw(),a.y.raw(),p.x.raw(),p.y.raw(),s.sim.tick(),s.sim.state_hash());
            let mut white = Vec::new();
            let mut blue = Vec::new();
            for y in 230..340 {
                for x in 20..200 {
                    let [r, g, b, _] = frame.as_chunks::<4>().0[y * 800 + x];
                    if r >= 230 && g >= 233 && b >= 242 {
                        white.push((x, y));
                    }
                    if b >= 175 && g >= 145 && r < 100 {
                        blue.push((x, y));
                    }
                }
            }
            let bounds =
                |pts: &Vec<(usize, usize)>| (pts.iter().min().copied(), pts.iter().max().copied());
            println!("FLASH {:?}", bounds(&white));
            measured = Some((white, blue));
        }
        let (shots, lines) = s.flight_layer();
        assert!(lines.windows(2).all(|p| p[0].offsets[1] == p[1].offsets[0]));
        let end = lines.last().unwrap().offsets[1];
        if i < 4 {
            assert_eq!(shots[0].offset, end);
            assert!(end.0 > 0. && end.1 < 0.);
        } else {
            assert!(shots.is_empty());
            assert_eq!(end, (0., 0.));
        }
        if i == 1 {
            let save = snapshot::encode(s).unwrap();
            let mut other = scene();
            let mut session = other.session.take().unwrap();
            snapshot::restore(&mut session, &save).unwrap();
            other.install_session(session);
            assert!(frame == appearance::paint(&other));
        }
    }
    let (white, blue) = measured.unwrap();
    assert!(white
        .iter()
        .any(|&(x, y)| x.abs_diff(126) < 8 && y.abs_diff(271) < 8));
    assert!(blue
        .iter()
        .any(|&(x, y)| x.abs_diff(153) < 3 && y.abs_diff(274) < 3));
}

const SPAWNED: &str = "[AircraftTypes]\n1=Parcel\n[General]\nParcelType=Parcel\nParcelDamage=80\nParcelPauseFrames=2\nParcelTiltFrames=4\nParcelAltitude=256\n[CombatDamage]\nParcelWarhead=Blast\n[MTNK]\nLocomotor={4A582741-9839-11d1-B709-00A024DDAFD1}\nWeight=1\nPrimary=Rocket\nSpawns=Parcel\n[Rocket]\nSpawner=yes\nDamage=1\nROF=240\nRange=10\nProjectile=Order\nWarhead=Trigger\n[Order]\nInviso=yes\n[Trigger]\nRocker=no\n[Parcel]\nMissileSpawn=yes\nSpeed=18\nImage=DART\n[Blast]\nRocker=yes\nCellSpread=1.5\nAnimList=PUFF\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

#[test]
fn overlapping_missiles_preserve_the_lean_at_contact_and_across_reload() {
    let pair = SPAWNED
        .replace(
            "Spawns=Parcel",
            "Spawns=Parcel\nSpawnsNumber=2\nSpawnRegenRate=90\nSpawnReloadRate=3",
        )
        .replace("ROF=240", "ROF=240\nBurst=2");
    let scene = |rules: &str| rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=80,0,95\n", rules);
    let mut app = scene(&pair);
    // The two overlap only where they leave soon after each other.
    as_an_older_match(&mut app);
    let target = fire(&mut app, &pair);
    let mut single = scene(SPAWNED);
    assert_eq!(fire(&mut single, SPAWNED), target);
    let mut restored = scene(&pair);
    let proof = std::env::var_os("OPENYR_OVERLAP_PROOF");
    let mut samples = Vec::new();
    let mut hits = Vec::new();
    let mut hp = 400;
    for index in 0..44 {
        app.tick_session();
        single.tick_session();
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        assert_eq!((u.x, u.y), (Fix::from_int(18), Fix::from_int(16)));
        if u.hp != hp {
            assert_eq!(hp - u.hp, 80);
            hp = u.hp;
            hits.push(tick);
        }
        let lean = s.vehicle_tilt(target);
        let reference = single.session.as_ref().unwrap().vehicle_tilt(target);
        samples.push((lean, reference));
        let frame = appearance::paint(&app);
        if hits.len() == 2 {
            if hits[1] == tick {
                let bytes = snapshot::encode(s).unwrap();
                let mut other = restored.session.take().unwrap();
                snapshot::restore(&mut other, &bytes).unwrap();
                restored.install_session(other);
            } else {
                restored.tick_session();
            }
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert_eq!(lean, other.vehicle_tilt(target));
            assert!(frame == appearance::paint(&restored), "tick {tick}");
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
        }
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!(
                "OVERLAP {index} {tick} {hp} {} {} {} {} {:016x}",
                lean[0],
                lean[1],
                reference[0],
                reference[1],
                s.sim.state_hash()
            );
        }
    }
    assert_eq!(hits, [23, 26]);
    let (at_contact, untouched) = samples[24];
    assert_ne!(untouched, [0; 2]);
    assert_eq!(
        at_contact, untouched,
        "the second impact cannot teleport the body back to level"
    );
    assert_ne!(samples[25].0, samples[25].1);
    assert_eq!(samples[42].0, [0; 2]);
}

#[test]
fn spawned_payload_waits_flies_and_rocks_the_target_once() {
    let scene = || rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=80,0,95\n", SPAWNED);
    let mut app = scene();
    let target = fire(&mut app, SPAWNED);
    let proof = std::env::var_os("OPENYR_PAYLOAD_PROOF");
    let mut results = Vec::new();
    let mut restored = scene();
    for i in 0..44 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        let frame = appearance::paint(&app);
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{i:02}.png")), png).unwrap();
        }
        if i == 2 || i == 12 {
            let save = snapshot::encode(s).unwrap();
            let mut other = restored.session.take().unwrap();
            snapshot::restore(&mut other, &save).unwrap();
            restored.install_session(other);
        } else if i > 2 {
            restored.tick_session();
        }
        if i >= 2 {
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                frame == appearance::paint(&restored),
                "restored at frame {i}"
            );
        }
        let flights = s.sim.projectiles();
        let shot = s.flight_layer().0.into_iter().next();
        let lift = shot.as_ref().map_or(0., |f| f.offset.1);
        println!(
            "PAYLOAD {} {} {} {} {:.2} {:?}",
            s.sim.tick(),
            u.hp,
            flights.len(),
            flights.first().map_or(0, |p| p.x.raw()),
            lift,
            s.vehicle_tilt(target)
        );
        results.push((u.hp, flights.len(), lift, s.vehicle_tilt(target)));
    }
    assert_eq!(
        results[0].0, 400,
        "the launch command must not damage the target"
    );
    assert_eq!(results[0].1, 1);
    assert!(results[5].2 < -30.);
    let hit = results.iter().position(|r| r.0 < 400).unwrap();
    assert_eq!(hit, 21);
    assert!(results[..hit].iter().all(|r| r.1 == 1 && r.3 == [0; 2]));
    assert!(results[hit..].iter().all(|r| r.0 == 320 && r.1 == 0));
    assert_ne!(results[hit + 2].3, [0; 2]);
    assert_eq!(results.last().unwrap().3, [0; 2]);
}

/// In a new match the missile is drawn all the way to the cell in which its
/// target stood, and bursts there after the target has driven off.
#[test]
fn a_missile_is_drawn_to_the_cell_its_target_has_left() {
    let scene = || new_rocket_match(true, "", SPAWNED);
    let mut app = scene();
    let target = fire(&mut app, SPAWNED);
    app.tick_session();
    let sim = &app.session.as_ref().unwrap().sim;
    let half = |cell| Fix::from_int(cell) + Fix::from_raw(128);
    let place = (half(18), half(16));
    assert_eq!(sim.projectiles()[0].ground_target(), Some(place));
    app.pending.push(Command::Move {
        id: target,
        x: half(24),
        y: half(20),
    });
    let mut restored = scene();
    let mut drawn = 0;
    for i in 0..40 {
        if i == 9 {
            let save = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let mut other = restored.session.take().unwrap();
            snapshot::restore(&mut other, &save).unwrap();
            restored.install_session(other);
        }
        let s = app.session.as_mut().unwrap();
        let shot = s.sim.projectiles().first().copied();
        s.present_motion(1.);
        let last = s.flight_layer().0.first().map(|f| f.position);
        s.present_motion(0.);
        app.tick_session();
        if i >= 9 {
            restored.tick_session();
            assert!(appearance::paint(&app) == appearance::paint(&restored));
        }
        let s = app.session.as_ref().unwrap();
        let mark = s.sim.units().iter().find(|u| u.id == target).unwrap();
        assert_eq!(mark.hp, 400);
        drawn += usize::from(last.is_some());
        if !s.sim.projectiles().is_empty() {
            continue;
        }
        // Its last step ends there, and the explosion is there.
        assert!(shot.is_some());
        assert_eq!(last, Some(place));
        let burst = app.effects.active.iter().find(|e| e.name == "PUFF");
        let burst = burst.unwrap();
        assert_eq!(
            (burst.x, burst.y, burst.impact_target),
            (place.0, place.1, None)
        );
        assert!((mark.x - place.0).to_int_floor() > 2);
        assert!(drawn > 10, "{drawn}");
        return;
    }
    panic!("the missile never came down");
}

#[test]
fn spawned_payload_is_hidden_during_pause_and_outside_sight() {
    let mut app = rocket_with_art(false, "", SPAWNED);
    fire(&mut app, SPAWNED);
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.projectiles().len(), 1);
    assert!(s.flight_layer().0.is_empty());
    for _ in 0..10 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.explored_terrain_fog = true;
    let p = s.sim.projectiles()[0];
    assert!(s.sight().point(p.x, p.y));
    let (dx, dy) = s.sim.projectile_motion(&p).unwrap();
    assert!(!s.sight().point(p.x + dx, p.y + dy));
    s.present_motion(0.8);
    assert_eq!(s.flight_layer().0[0].position, (p.x, p.y));
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert_eq!(s.sim.projectiles().len(), 1);
    assert!(s.flight_layer().0.is_empty());
}

#[test]
fn accelerating_missile_samples_the_next_step_and_resumes_during_flight() {
    let rules = SPAWNED.replace(
        "ParcelType=Parcel",
        "ParcelType=Parcel\nParcelAcceleration=0.4",
    );
    let scene = || rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=80,0,95\n", &rules);
    let mut app = scene();
    let target = fire(&mut app, &rules);
    let proof = std::env::var_os("OPENYR_RAMP_PROOF");
    let mut steps = Vec::new();
    let mut hit = None;
    let mut restored = scene();
    for index in 0..48 {
        app.tick_session();
        let s = app.session.as_mut().unwrap();
        let tick = s.sim.tick();
        let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
        if hp < 400 {
            assert_eq!(hp, 320);
            hit.get_or_insert(tick);
        } else {
            assert_eq!(s.vehicle_tilt(target), [0; 2]);
        }
        if tick == 46 {
            assert_ne!(s.vehicle_tilt(target), [0; 2]);
        }
        if index == 14 {
            let save = snapshot::encode(s).unwrap();
            let mut other = restored.session.take().unwrap();
            snapshot::restore(&mut other, &save).unwrap();
            restored.install_session(other);
        } else if index > 14 {
            restored.tick_session();
        }
        let mut dx = 0;
        if let Some(p) = s.sim.projectiles().first().copied() {
            let (x, y) = s.sim.projectile_motion(&p).unwrap();
            dx = x.raw();
            assert_eq!(x, -y);
            if tick >= 7 {
                steps.push(dx);
                let mut next = s.sim.clone();
                next.step(&[]);
                if let Some(q) = next.projectiles().first() {
                    assert_eq!((p.x + x, p.y + y), (q.x, q.y));
                }
                let hash = s.sim.state_hash();
                s.present_motion(0.5);
                let shot = s.projectile_frame(&p).unwrap();
                let half = (dx + 1) / 2;
                assert_eq!(
                    shot.position,
                    (p.x + Fix::from_raw(half), p.y - Fix::from_raw(half))
                );
                s.present_motion(0.);
                assert_eq!(s.sim.state_hash(), hash);
            }
        }
        if index >= 14 {
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                appearance::paint(&app) == appearance::paint(&restored),
                "tick {tick}"
            );
        }
        if let Some(dir) = &proof {
            let frame = appearance::paint(&app);
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!("RAMP {index} {tick} {hp} {dx}");
        }
    }
    assert_eq!(&steps[..4], &[1, 2, 3, 5]);
    assert_eq!(steps.last(), Some(&15));
    assert_eq!(steps.iter().sum::<i32>(), 3 * Fix::ONE.raw());
    assert_eq!(hit, Some(44));
}

#[test]
fn tiny_missile_step_keeps_the_flight_heading() {
    let rules = SPAWNED.replace(
        "ParcelType=Parcel",
        "ParcelType=Parcel\nParcelAcceleration=0.01",
    );
    let mut app = rocket_with_art(false, "", &rules);
    fire(&mut app, &rules);
    for _ in 0..6 {
        app.tick_session();
    }
    let s = app.session.as_ref().unwrap();
    let p = &s.sim.projectiles()[0];
    assert_eq!(p.launch.unwrap().remaining, 0);
    assert_eq!(s.sim.projectile_motion(p), Some((Fix::ZERO, Fix::ZERO)));
    let (x, y) = s.projectile_frame(p).unwrap().motion.unwrap();
    assert!(x > 0);
    assert_eq!(x, -y);
}

#[test]
fn paired_launches_have_separate_arrivals_and_resume_between_shots() {
    let rules = SPAWNED
        .replace(
            "Spawns=Parcel",
            "Spawns=Parcel\nSpawnsNumber=2\nSpawnRegenRate=56\nSpawnReloadRate=7",
        )
        .replace("ROF=240", "ROF=20\nBurst=2")
        .replace(
            "ParcelType=Parcel",
            "ParcelType=Parcel\nParcelAcceleration=0.4",
        );
    let scene = || {
        rocket_with_art(
            false,
            "[MTNK]\nPrimaryFireFLH=80,0,95\nSecondSpawnOffset=-80,0,0\n",
            &rules,
        )
    };
    let mut app = scene();
    let target = fire(&mut app, &rules);
    let mut restored = scene();
    let proof = std::env::var_os("OPENYR_SALVO_PROOF");
    let mut launches = Vec::new();
    let mut hits = Vec::new();
    let (mut shots, mut hp) = (0, 400);
    for index in 0..84 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let tick = s.sim.tick();
        let shooter = s.sim.units().iter().find(|u| u.id == target - 1).unwrap();
        let victim = s.sim.units().iter().find(|u| u.id == target).unwrap();
        if shooter.shots != shots {
            shots = shooter.shots;
            launches.push(tick);
        }
        if victim.hp != hp {
            assert_eq!(hp - victim.hp, 80);
            hp = victim.hp;
            hits.push(tick);
        }
        if index == 3 || index == 19 || index == 51 {
            let save = snapshot::encode(s).unwrap();
            let mut other = restored.session.take().unwrap();
            snapshot::restore(&mut other, &save).unwrap();
            restored.install_session(other);
        } else if index > 3 {
            restored.tick_session();
        }
        if index >= 3 {
            let other = restored.session.as_ref().unwrap();
            assert_eq!(s.sim.state_hash(), other.sim.state_hash());
            assert!(snapshot::encode(s).unwrap() == snapshot::encode(other).unwrap());
            assert!(
                appearance::paint(&app) == appearance::paint(&restored),
                "tick {tick}"
            );
        }
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(&app));
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!(
                "SALVO {index} {tick} {shots} {hp} {}",
                s.sim.projectiles().len()
            );
        }
    }
    println!("ORDER launches {launches:?} hits {hits:?}");
    // Twenty ticks apart, whatever `SpawnReloadRate` says.
    assert_eq!(launches, [2, 22, 58, 78]);
    assert_eq!(hits, [44, 64]);
}

#[test]
fn launcher_ignores_a_close_order_until_the_target_clears_the_minimum() {
    let rules = SPAWNED.replace("Range=10", "Range=10\nMinimumRange=5");
    let scene = || rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=80,0,95\n", &rules);
    let mut app = scene();
    let target = fire(&mut app, &rules);
    let source = target - 1;
    let proof = std::env::var_os("OPENYR_RANGE_PROOF");
    let mut timeline = Vec::new();
    for index in 0..42 {
        if index == 8 {
            app.pending.push(Command::Move {
                id: target,
                x: Fix::from_int(19),
                y: Fix::from_int(15),
            });
        }
        if index == 13 {
            app.pending.push(Command::Attack { id: source, target });
        }
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let shooter = s.sim.units().iter().find(|u| u.id == source).unwrap();
        let victim = s.sim.units().iter().find(|u| u.id == target).unwrap();
        let eligible = s.sim.can_attack_target(shooter, target);
        let tick = s.sim.tick();
        timeline.push((eligible, shooter.shots, victim.hp));
        if let Some(dir) = &proof {
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &appearance::paint(&app));
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
            println!(
                "LIMIT {index} {tick} {eligible} {} {} {} {}",
                shooter.shots,
                victim.hp,
                victim.x.raw(),
                victim.y.raw()
            );
        }
    }
    assert!(timeline[..8].iter().all(|row| *row == (false, 0, 400)));
    assert_eq!(timeline[13], (true, 1, 400));
    assert_eq!(timeline.last(), Some(&(true, 1, 320)));
}
