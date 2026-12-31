use super::*;

#[test]
fn retail_missiles_draw_from_saved_motion_after_shooter_loss() {
    let Some((mut app, cx, cy, kind, weapon)) = missile_app() else {
        return;
    };
    let dir = app.gamedir.clone();
    let dir = dir.as_str();
    let grid = app.session.as_ref().unwrap().sim.terrain().unwrap().clone();
    let output = std::env::var_os("OPENYR_MISSILE_PROOF").map(PathBuf::from);
    if let Some(out) = &output {
        std::fs::create_dir_all(out).unwrap();
    }
    // Restore the entire match between directions. Rewinding just the
    // simulation leaves the preceding shot's effects on the old clock.
    let session = app.session.as_mut().unwrap();
    session.sim = yr_sim::Sim::new(42);
    session.sim.set_terrain(grid);
    session.outcome = Outcome::Ongoing;
    let initial = yr_app::snapshot::encode(session).unwrap();
    for (direction, (dx, dy)) in [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ]
    .into_iter()
    .enumerate()
    {
        let mut session = app.session.take().unwrap();
        yr_app::snapshot::restore(&mut session, &initial).unwrap();
        app.install_session(session);
        let spawn = |x, y, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::from_raw(32),
            hp: 2000,
            armor: 0,
            weapon,
        };
        app.pending.extend([
            spawn(i32::from(cx) - dx * 2, i32::from(cy) - dy * 2, Some(weapon)),
            Command::AssignOwner {
                id: 1,
                owner: yr_sim::OWNER_PLAYER,
            },
            spawn(i32::from(cx) + dx * 2, i32::from(cy) + dy * 2, None),
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        app.tick_session();
        assert_eq!(app.session.as_ref().unwrap().sim.projectiles().len(), 1);
        app.pending.push(Command::Destroy { id: 1 });
        app.tick_session();
        app.tick_session();
        let session = app.session.as_ref().unwrap();
        assert!(session.sim.units().iter().all(|u| u.id != 1));
        let p = session.sim.projectiles()[0];
        let motion = session.sim.projectile_motion(&p).unwrap();
        let (mx, my) = (motion.0.raw(), motion.1.raw());
        assert_eq!(mx.signum(), dx);
        assert_eq!(my.signum(), dy);
        let travelled = {
            let (a, b) = (i64::from(mx), i64::from(my));
            (a * a + b * b).isqrt()
        };
        if dx == 0 || dy == 0 {
            assert_eq!((mx, my), (dx * 160, dy * 160));
        } else {
            assert_eq!(mx.abs(), my.abs());
            assert!(
                (140..=160).contains(&travelled),
                "diagonal step {mx},{my} travelled {travelled}, speed is 160"
            );
        }
        let tick = session.sim.tick();
        let hash = session.sim.state_hash();
        let save = yr_app::snapshot::encode(session).unwrap();
        let (shots, lines) = session.flight_layer();
        let lift = shots[0].offset;
        assert_eq!(lines.last().unwrap().offsets[1], lift);
        assert_ne!(
            lift,
            (0., 0.),
            "missing retained launch point at direction {direction}"
        );
        println!("LAUNCH {direction} {:?} {:?}", lines[0].offsets[0], lift);
        let frame = compose(&app);
        assert_eq!(compose(&app), frame);
        // A fresh renderer must still draw the saved flight after missing
        // sources have churned beyond its bounded metadata history.
        app.sprites = load_sprites(dir, "EB1.MMX");
        {
            let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
            for source in 0..256 {
                assert!(bank.get_projectile(source).is_none());
            }
        }
        let churned = compose(&app);
        assert_eq!(
            churned, frame,
            "late valid missile art survives source churn"
        );
        assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            save
        );
        let mut missing_target = app.session.as_ref().unwrap().sim.clone();
        missing_target.step(&[Command::Destroy { id: 2 }]);
        assert!(missing_target.projectile_motion(&p).is_none());
        let original = app.session.as_ref().unwrap().sim.clone();
        let mut hidden = serde_json::to_value(&original).unwrap();
        for p in hidden["projectiles"].as_array_mut().unwrap() {
            p["origin"] = serde_json::Value::Null;
        }
        app.session.as_mut().unwrap().sim = serde_json::from_value(hidden).unwrap();
        assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
        let baseline = compose(&app);
        app.session.as_mut().unwrap().sim = original;
        let changed = frame
            .as_chunks::<4>()
            .0
            .iter()
            .zip(baseline.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed > 0,
            "missile must be visible, direction {direction}"
        );
        let mut resumed = app.session.take().unwrap();
        yr_app::snapshot::restore(&mut resumed, &save).unwrap();
        app.sprites = load_sprites(dir, "EB1.MMX");
        app.install_session(resumed);
        assert!(
            compose(&app) == frame,
            "saved direction {direction} reconstructs without shooter or draw history"
        );
        if let Some(out) = &output {
            for (label, pixels) in [("visible", &frame), ("hidden", &baseline)] {
                std::fs::write(
                    out.join(format!("direction-{direction}-{label}-t{tick:03}.png")),
                    yr_render::png::encode_rgba(WIN_W, WIN_H, pixels),
                )
                .unwrap();
            }
            std::fs::write(out.join(format!("direction-{direction}-t{tick:03}.json")),serde_json::to_vec_pretty(&serde_json::json!({"tick":tick,"direction":direction,"motion":[motion.0.raw(),motion.1.raw()],"state_hash":format!("{hash:016x}"),"changed_pixels":changed,"projectile":p})).unwrap()).unwrap();
            if direction == 0 {
                std::fs::write(out.join("missile-in-flight.oyrsave"), &save).unwrap();
            }
        }
        // A changed target changes the next flight step, independently of
        // the dead shooter's pose and any previous rendering calls.
        app.pending.push(Command::Move {
            id: 2,
            x: Fix::from_int(i32::from(cx) + 3),
            y: Fix::from_int(i32::from(cy) + 3),
        });
        let mut arrived = false;
        for _ in 0..40 {
            app.tick_session();
            let s = app.session.as_mut().unwrap();
            s.present_motion(0.5);
            let sim = &s.sim;
            if sim.projectiles().is_empty() {
                arrived = true;
                break;
            }
            let p = sim.projectiles()[0];
            let expected = sim.projectile_motion(&p).unwrap();
            // A moving target can change the heading every tick. Sample the
            // body and the line together, even after losing the launcher.
            let frame = s.projectile_frame(&p).unwrap();
            let line = frame.tip.unwrap();
            let (shown, trails) = s.flight_layer();
            let last = trails.last().unwrap();
            let end = if let Some(tip) = &shown[0].tip {
                assert_eq!((tip.from, tip.offsets[0]), (last.to, last.offsets[1]));
                tip
            } else {
                // The visible part of the recorded line ends at the
                // body until it crosses the simulation point.
                assert_eq!(last.born, sim.tick());
                last
            };
            assert_eq!(
                (end.to, end.offsets[1]),
                (shown[0].position, shown[0].offset)
            );
            assert_eq!(line.from, (p.x, p.y));
            assert_eq!(line.to, frame.position);
            let half = |d: Fix| Fix::from_raw((d.raw() + d.raw().signum()) / 2);
            assert_eq!(
                frame.position,
                (p.x + half(expected.0), p.y + half(expected.1))
            );
            let mut next = sim.clone();
            next.step(&[Command::Stop { id: 2 }]);
            if let Some(q) = next.projectiles().first() {
                assert_eq!((q.x - p.x, q.y - p.y), expected);
            }
        }
        assert!(arrived, "missile arrives after target movement");
        assert!(app.session.as_ref().unwrap().sim.units()[0].hp < 2000);
        println!("direction {direction}: tick {tick}, hash {hash:016x}, {changed} visible body pixels, unchanged after 256 missing sources and restored after shooter loss");
    }
}

fn compose(app: &App) -> Vec<u8> {
    let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
    app.compose(&mut frame, WIN_W, WIN_H);
    frame
}

fn missile_app() -> Option<(App, u16, u16, u16, yr_sim::WeaponSpec)> {
    let dir = crate::menu_flow::retail_directory();
    if !dir.is_dir() {
        return None;
    }
    let dir = dir.to_str().unwrap();
    let fs = yr_assets::AssetFs::open(std::path::Path::new(dir)).unwrap();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap())),
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let weapon = yr_sim::WeaponSpec::from_rules(&rules, "HoverMissile").unwrap();
    assert_eq!(weapon.projectile_speed.raw(), 160);
    let mut app = new_app(dir.into(), "EB1.MMX".into(), 1);
    app.map = Some(yr_render::render_map_background(dir, "EB1.MMX", 1).unwrap());
    app.sprites = load_sprites(dir, "EB1.MMX");
    let session = app.load_session().unwrap();
    let grid = session.sim.terrain().unwrap().clone();
    let (cx, cy) = (6..grid.height().saturating_sub(6))
        .find_map(|ly| {
            (6..grid.width().saturating_sub(6))
                .map(|lx| grid.cell_at_local(lx, ly))
                .find(|&(x, y)| {
                    (-5..=5).all(|dy| {
                        (-5..=5).all(|dx| {
                            let (x2, y2) = ((i32::from(x) + dx) as u16, (i32::from(y) + dy) as u16);
                            grid.passable(yr_sim::terrain::Loco::Track, x2, y2)
                                && grid.cell(x2, y2).unwrap().height
                                    == grid.cell(x, y).unwrap().height
                        })
                    })
                })
        })
        .unwrap();
    let kind = session.kinds.iter().position(|k| k == "FV").unwrap() as u16;
    app.session = Some(session);
    app.view.zoom = 4.0;
    app.center_world_at((f32::from(cx), f32::from(cy)), (WIN_W - SIDEBAR_W, WIN_H));
    Some((app, cx, cy, kind, weapon))
}

#[test]
fn retail_line_trails_follow_actual_flight_and_resume_after_load() {
    let Some((mut app, cx, cy, kind, weapon)) = missile_app() else {
        return;
    };
    let output = std::env::var_os("OPENYR_TRAIL_PROOF").map(PathBuf::from);
    if let Some(out) = &output {
        std::fs::create_dir_all(out).unwrap();
    }
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    let shooter = session.sim.next_id_peek();
    let target = shooter + 1;
    app.pending.extend(
        session
            .sim
            .units()
            .iter()
            .map(|u| Command::Remove { id: u.id }),
    );
    let spawn = |x, y, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::from_raw(200),
        hp: 2000,
        armor: 0,
        weapon,
    };
    app.pending.extend([
        spawn(i32::from(cx) - 2, i32::from(cy) - 2, Some(weapon)),
        Command::AssignOwner {
            id: shooter,
            owner: yr_sim::OWNER_PLAYER,
        },
        // It points at the target, so it launches on the tick of the order.
        Command::SetMapUnitFacing {
            id: shooter,
            facing: 96,
        },
        spawn(i32::from(cx) + 2, i32::from(cy) + 2, None),
        Command::AssignOwner {
            id: target,
            owner: yr_sim::OWNER_ENEMY,
        },
        // Keep a friendly observer after the launcher dies.
        spawn(i32::from(cx), i32::from(cy) - 3, None),
        Command::AssignOwner {
            id: target + 1,
            owner: yr_sim::OWNER_PLAYER,
        },
        Command::Attack {
            id: shooter,
            target,
        },
    ]);
    app.tick_session();
    app.pending.push(Command::Destroy { id: shooter });
    app.tick_session();
    let checkpoint = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let mut expected = Vec::new();
    let before = app.session.as_ref().unwrap().particles.trails.len();
    assert!(before > 0);
    assert_eq!(&checkpoint[8..12], &13u32.to_le_bytes());
    for pass in 0..2 {
        if pass == 1 {
            let mut loaded = app.load_session().unwrap();
            yr_app::snapshot::restore(&mut loaded, &checkpoint).unwrap();
            app.sprites = load_sprites(&app.gamedir, &app.map_name);
            app.install_session(loaded);
            assert_eq!(app.session.as_ref().unwrap().particles.trails.len(), before);
        }
        let mut found_turn = false;
        let mut initial_direction = None;
        let mut arrived = false;
        for age in 1..=32 {
            if age == 1 {
                app.pending.push(Command::Move {
                    id: target,
                    x: Fix::from_int(i32::from(cx) - 3),
                    y: Fix::from_int(i32::from(cy) + 3),
                });
            }
            app.tick_session();
            let session = app.session.as_ref().unwrap();
            let tick = session.sim.tick();
            let hash = session.sim.state_hash();
            let save = yr_app::snapshot::encode(session).unwrap();
            if let Some(trail) = session.particles.trails.last().filter(|t| t.born == tick) {
                assert_eq!(trail.style.color, [216, 216, 255]);
                assert_eq!(trail.style.decrement, 16);
                let delta = (
                    (trail.to.0 - trail.from.0).raw(),
                    (trail.to.1 - trail.from.1).raw(),
                );
                assert!(delta.0.abs() <= 160 && delta.1.abs() <= 160);
                // A curved trail can stay in one quadrant. Require a lateral
                // change of at least a tenth of a full step, above rounding noise.
                let &mut (dx, dy) = initial_direction.get_or_insert(delta);
                let cross = dx * delta.1 - dy * delta.0;
                found_turn |= cross.abs() >= 160 * 16;
            }
            if session.sim.projectiles().is_empty() && !arrived {
                arrived = true;
                assert!(
                    session.particles.trails.iter().any(|t| t.born == tick),
                    "arrival keeps the last segment"
                );
            }
            let visible = compose(&app);
            assert_eq!(compose(&app), visible, "redraws never advance trails");
            assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                save
            );
            let trails = std::mem::take(&mut app.session.as_mut().unwrap().particles.trails);
            let hidden = compose(&app);
            app.session.as_mut().unwrap().particles.trails = trails;
            let changed = visible
                .as_chunks::<4>()
                .0
                .iter()
                .zip(hidden.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            if age == 4 {
                assert!(changed > 0, "actual flight leaves visible trail pixels");
            }
            if pass == 0 {
                expected.push((hash, save, visible.clone()));
                if let Some(out) = &output {
                    if age <= 32 {
                        for (label, pixels) in [("trail", &visible), ("hidden", &hidden)] {
                            std::fs::write(
                                out.join(format!("{label}-t{tick:03}.png")),
                                yr_render::png::encode_rgba(WIN_W, WIN_H, pixels),
                            )
                            .unwrap();
                        }
                        std::fs::write(out.join(format!("state-t{tick:03}.json")),serde_json::to_vec_pretty(&serde_json::json!({"tick":tick,"hash":format!("{hash:016x}"),"changed_pixels":changed,"segments":app.session.as_ref().unwrap().particles.trails.iter().map(|t| serde_json::json!({"from":[t.from.0.raw(),t.from.1.raw()],"to":[t.to.0.raw(),t.to.1.raw()],"born":t.born,"color":t.color(tick)})).collect::<Vec<_>>()})).unwrap()).unwrap();
                    }
                }
            } else {
                let (old_hash, old_save, old_frame) = &expected[age - 1];
                assert_eq!(*old_hash, hash);
                assert!(*old_save == save, "saved flight differs at tick {tick}");
                if *old_frame != visible {
                    if let Some(out) = &output {
                        std::fs::write(
                            out.join(format!("reloaded-t{tick:03}.png")),
                            yr_render::png::encode_rgba(WIN_W, WIN_H, &visible),
                        )
                        .unwrap();
                    }
                    panic!("fresh-cache saved flight differs at tick {tick}");
                }
            }
            println!("pass {pass}, tick {tick}, {} segments, {changed} changed trail pixels, hash {hash:016x}",app.session.as_ref().unwrap().particles.trails.len());
        }
        assert!(found_turn, "moving target bends the observed trail");
        assert!(arrived);
        assert!(
            app.session.as_ref().unwrap().particles.trails.is_empty(),
            "past segments expire after arrival without redraw dependence"
        );
    }
    if let Some(out) = output {
        std::fs::write(out.join("saved-flight.oyrsave"), checkpoint).unwrap();
    }
}

#[test]
fn retail_projectile_trailers_follow_flight_and_rebuild_after_load() {
    let Some((mut app, cx, cy, kind, _)) = missile_app() else {
        return;
    };
    let output = std::env::var_os("OPENYR_PARTICLE_PROOF").map(PathBuf::from);
    let root = output.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("openyr-particle-flight-{}", std::process::id()))
    });
    std::fs::create_dir_all(&root).unwrap();
    let fs = yr_assets::AssetFs::open(std::path::Path::new(&app.gamedir)).unwrap();
    // These legacy smoke weapons are not referenced by installed technos.
    // Use supported map overrides to register their unchanged retail chains.
    let overrides = "\n[FV]\nPrimary=ChemLauncher\n[SHAD]\nPrimary=DredCollision\n";
    let mut map = fs.read("EB1.MMX").unwrap().to_vec();
    map.extend(overrides.as_bytes());
    let map_path = root.join("trailer-fixture.mmx");
    std::fs::write(&map_path, map).unwrap();
    app.map_name = map_path.to_str().unwrap().into();
    app.session = Some(app.load_session().unwrap());
    let mut rules_ini =
        yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    rules_ini.merge_from(&yr_formats::IniFile::parse(overrides));
    let rules = yr_rules::Rules::load(
        &rules_ini,
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let grid = app.session.as_ref().unwrap().sim.terrain().unwrap().clone();
    for (weapon_name, name, interval, distance, lifetime) in [
        ("ChemLauncher", "SMOKEY2", 3, 2, 20),
        ("DredCollision", "DURASMOKE", 2, 0, 40),
        ("SubTorpedo", "BBBLELRG", 3, 2, 30),
    ] {
        let weapon = yr_sim::WeaponSpec::from_rules(&rules, weapon_name).unwrap();
        app.session.as_mut().unwrap().sim = yr_sim::Sim::new(42);
        app.session.as_mut().unwrap().sim.set_terrain(grid.clone());
        app.session.as_mut().unwrap().outcome = Outcome::Ongoing;
        app.effects = Default::default();
        app.sprites = load_sprites(&app.gamedir, &app.map_name);
        let spawn = |x, y, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::from_raw(32),
            hp: 2000,
            armor: 0,
            weapon,
        };
        app.pending.extend([
            spawn(
                i32::from(cx) - distance,
                i32::from(cy) - distance,
                Some(weapon),
            ),
            Command::AssignOwner {
                id: 1,
                owner: yr_sim::OWNER_PLAYER,
            },
            spawn(
                i32::from(cx) + distance.max(1),
                i32::from(cy) + distance.max(1),
                None,
            ),
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_ENEMY,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        app.tick_session();
        assert_eq!(app.session.as_ref().unwrap().sim.projectiles().len(), 1);
        let checkpoint = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        if output.is_some() {
            std::fs::write(root.join(format!("{name}-flight.oyrsave")), &checkpoint).unwrap();
        }
        let mut expected = Vec::new();
        for pass in 0..2 {
            yr_app::snapshot::restore(app.session.as_mut().unwrap(), &checkpoint).unwrap();
            app.effects = Default::default();
            app.sprites = load_sprites(&app.gamedir, &app.map_name);
            assert!(app.effects.active.is_empty());
            let mut visible_ticks = 0;
            let mut arrived = false;
            let mut steps = Vec::new();
            let mut active_births = Vec::new();
            // Allow up to 40 ticks of flight, then check the full trailer tail.
            for (index, age) in (1..=40 + lifetime).enumerate() {
                if age == 1 {
                    app.pending.push(Command::Destroy { id: 1 });
                }
                if age == 1 {
                    app.pending.push(Command::Move {
                        id: 2,
                        x: Fix::from_int(i32::from(cx) - 3),
                        y: Fix::from_int(i32::from(cy) + 3),
                    });
                }
                let previous = app
                    .session
                    .as_ref()
                    .unwrap()
                    .sim
                    .projectiles()
                    .first()
                    .copied();
                app.tick_session();
                let session = app.session.as_ref().unwrap();
                let tick = session.sim.tick();
                let hash = session.sim.state_hash();
                let save = yr_app::snapshot::encode(session).unwrap();
                arrived |= session.sim.projectiles().is_empty();
                active_births.retain(|born| tick - born < lifetime);
                let spawns = previous.is_some() && tick % interval == 0;
                if spawns {
                    active_births.push(tick);
                }
                assert!(
                    app.effects
                        .active
                        .iter()
                        .filter(|e| e.name == name)
                        .map(|e| e.born)
                        .eq(active_births.iter().copied()),
                    "{name} lifetime at tick {tick}, expected births {active_births:?}"
                );
                for e in app
                    .effects
                    .active
                    .iter()
                    .filter(|e| e.name == name && e.born == tick)
                {
                    let p = previous.unwrap();
                    assert_eq!(
                        (e.x, e.y),
                        (p.x, p.y),
                        "particle stays at vacated flight position"
                    );
                    assert!(e.foundation.is_none());
                }
                if let (Some(p), Some(q)) = (previous, session.sim.projectiles().first()) {
                    steps.push(((q.x - p.x).raw(), (q.y - p.y).raw()));
                }
                let visible = compose(&app);
                if age == 4 {
                    assert_eq!(compose(&app), visible, "redraws do not advance particles");
                }
                let active = std::mem::take(&mut app.effects.active);
                app.effects.active = active.iter().filter(|e| e.name != name).cloned().collect();
                let hidden = compose(&app);
                app.effects.active = active;
                let changed = visible
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(hidden.as_chunks::<4>().0)
                    .filter(|(a, b)| a != b)
                    .count();
                visible_ticks += usize::from(changed > 0);
                assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
                assert_eq!(
                    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                    save
                );
                if pass == 0 {
                    expected.push((hash, save, visible.clone()));
                    if output.is_some() {
                        std::fs::write(root.join(format!("{name}-state-t{tick:03}.json")),
                            serde_json::to_vec_pretty(&serde_json::json!({"tick":tick,"hash":format!("{hash:016x}"),"particle_pixels":changed,
                            "particles":app.effects.active.iter().filter(|e| e.name == name).map(|e| serde_json::json!({"born":e.born,"x":e.x.raw(),"y":e.y.raw()})).collect::<Vec<_>>()})).unwrap()).unwrap();
                        for (label, pixels) in [("visible", &visible), ("hidden", &hidden)] {
                            std::fs::write(
                                root.join(format!("{name}-{label}-t{tick:03}.png")),
                                yr_render::png::encode_rgba(WIN_W, WIN_H, pixels),
                            )
                            .unwrap();
                        }
                    }
                } else {
                    assert_eq!(
                        expected[index],
                        (hash, save, visible),
                        "fresh-cache continuation tick {tick}"
                    );
                }
                println!(
                    "{name} pass {pass}, tick {tick}, {changed} particle pixels, hash {hash:016x}"
                );
                if arrived && active_births.is_empty() {
                    break;
                }
            }
            assert!(arrived);
            if distance > 0 {
                // Straight-line homing stays in one quadrant while the aim
                // steepens. The old per-axis clamp reversed a sign by
                // overshooting. The cross product is the turn.
                let first = steps[0];
                let last = steps[steps.len() - 1];
                let cross =
                    i64::from(first.0) * i64::from(last.1) - i64::from(first.1) * i64::from(last.0);
                assert!(
                    steps.len() > 1
                        && cross != 0
                        && last.0.abs() < first.0.abs()
                        && last.1.abs() > first.1.abs(),
                    "{name} target movement turns the flight from {first:?} toward {last:?}"
                );
            }
            assert!(visible_ticks > 0);
            assert!(active_births.is_empty(), "{name} expired after arrival");
        }
    }
    if output.is_none() {
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn retail_animated_projectile_cycles_and_rebuilds_after_load() {
    let Some((mut app, cx, cy, _kind, _)) = missile_app() else {
        return;
    };
    let output = std::env::var_os("OPENYR_ANIMATED_PROJECTILE_PROOF").map(PathBuf::from);
    if let Some(out) = &output {
        std::fs::create_dir_all(out).unwrap();
    }
    let fs = yr_assets::AssetFs::open(std::path::Path::new(&app.gamedir)).unwrap();
    // Grenade is not referenced by an installed techno. Register its
    // unchanged retail chain through a map override, as in the trailer proof.
    let overrides = "\n[FV]\nPrimary=Grenade\n";
    let root = std::env::temp_dir().join(format!("openyr-animated-flight-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut map = fs.read("EB1.MMX").unwrap().to_vec();
    map.extend(overrides.as_bytes());
    let map_path = root.join("animated-fixture.mmx");
    std::fs::write(&map_path, map).unwrap();
    app.map_name = map_path.to_str().unwrap().into();
    app.session = Some(app.load_session().unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    let kind = app
        .session
        .as_ref()
        .unwrap()
        .kinds
        .iter()
        .position(|k| k == "FV")
        .unwrap() as u16;
    let mut rules_ini =
        yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    rules_ini.merge_from(&yr_formats::IniFile::parse(overrides));
    let rules = yr_rules::Rules::load(
        &rules_ini,
        &yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap())),
    );
    let weapon = yr_sim::WeaponSpec::from_rules(&rules, "Grenade").unwrap();
    let source = weapon.source.unwrap();
    // The DISCUS sheet cycles seven body frames; consecutive ticks differ.
    {
        let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
        let first = bank
            .get_projectile_directed_at(source, None, 0)
            .unwrap()
            .rgba
            .clone();
        let mut distinct = 1;
        for tick in 1..7u64 {
            let frame = bank
                .get_projectile_directed_at(source, None, tick)
                .unwrap()
                .rgba
                .clone();
            distinct += usize::from(frame != first);
        }
        assert!(distinct > 1, "animated frames cycle over ticks");
        assert_eq!(
            bank.get_projectile_directed_at(source, None, 7)
                .unwrap()
                .rgba,
            first,
            "frame wraps after the body count"
        );
    }
    let grid = app.session.as_ref().unwrap().sim.terrain().unwrap().clone();
    app.session.as_mut().unwrap().sim = yr_sim::Sim::new(42);
    app.session.as_mut().unwrap().sim.set_terrain(grid);
    app.session.as_mut().unwrap().outcome = Outcome::Ongoing;
    app.effects = Default::default();
    let spawn = |x, y, weapon| Command::Spawn {
        kind,
        x: Fix::from_int(x),
        y: Fix::from_int(y),
        loco: yr_sim::terrain::Loco::Track,
        speed: Fix::from_raw(32),
        hp: 2000,
        armor: 0,
        weapon,
    };
    app.pending.extend([
        spawn(i32::from(cx) - 2, i32::from(cy), Some(weapon)),
        Command::AssignOwner {
            id: 1,
            owner: yr_sim::OWNER_PLAYER,
        },
        spawn(i32::from(cx) + 1, i32::from(cy), None),
        Command::AssignOwner {
            id: 2,
            owner: yr_sim::OWNER_ENEMY,
        },
        Command::Attack { id: 1, target: 2 },
    ]);
    app.tick_session();
    assert_eq!(app.session.as_ref().unwrap().sim.projectiles().len(), 1);
    app.pending.push(Command::Destroy { id: 1 });
    let mut frames = Vec::new();
    for step in 0..12 {
        app.tick_session();
        let session = app.session.as_ref().unwrap();
        if session.sim.projectiles().is_empty() {
            break;
        }
        let tick = session.sim.tick();
        let hash = session.sim.state_hash();
        let save = yr_app::snapshot::encode(session).unwrap();
        let visible = compose(&app);
        assert_eq!(compose(&app), visible, "redraws do not advance the cycle");
        let original = app.session.as_ref().unwrap().sim.clone();
        let mut hidden = serde_json::to_value(&original).unwrap();
        for p in hidden["projectiles"].as_array_mut().unwrap() {
            p["origin"] = serde_json::Value::Null;
        }
        app.session.as_mut().unwrap().sim = serde_json::from_value(hidden).unwrap();
        let baseline = compose(&app);
        app.session.as_mut().unwrap().sim = original;
        let changed = visible
            .as_chunks::<4>()
            .0
            .iter()
            .zip(baseline.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 0, "animated body is visible at tick {tick}");
        assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            save
        );
        yr_app::snapshot::restore(app.session.as_mut().unwrap(), &save).unwrap();
        app.sprites = load_sprites(&app.gamedir, &app.map_name);
        assert_eq!(
            compose(&app),
            visible,
            "saved flight reconstructs the frame at tick {tick}"
        );
        if let Some(out) = &output {
            for (label, pixels) in [("visible", &visible), ("hidden", &baseline)] {
                std::fs::write(
                    out.join(format!("discus-{label}-t{tick:03}.png")),
                    yr_render::png::encode_rgba(WIN_W, WIN_H, pixels),
                )
                .unwrap();
            }
            std::fs::write(out.join(format!("state-t{tick:03}.json")), serde_json::to_vec_pretty(&serde_json::json!({"tick":tick,"hash":format!("{hash:016x}"),"changed_pixels":changed,"step":step})).unwrap()).unwrap();
        }
        frames.push(visible);
        println!("step {step}: tick {tick}, {changed} animated body pixels, hash {hash:016x}");
    }
    assert!(frames.len() >= 7, "flight spans a full DISCUS cycle");
}

#[test]
fn retail_rocket_uses_the_fired_warhead_to_rock_a_surviving_tank() {
    let Some((mut app, cx, cy, _, disabled)) = missile_app() else {
        return;
    };
    let fs = yr_assets::AssetFs::open(std::path::Path::new(&app.gamedir)).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let enabled = yr_sim::WeaponSpec::from_rules(&rules, "ParaDropWeapon").unwrap();
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let grid = s.sim.terrain().unwrap().clone();
    for (weapon, rocks) in [(enabled, true), (disabled, false)] {
        let s = app.session.as_mut().unwrap();
        s.sim = yr_sim::Sim::new(42);
        s.sim.set_terrain(grid.clone());
        s.outcome = Outcome::Ongoing;
        s.animations = Default::default();
        s.particles = Default::default();
        app.effects = Default::default();
        let spawn = |x, weapon| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(i32::from(cy)),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 2000,
            armor: 5,
            weapon,
        };
        app.pending.extend([
            spawn(i32::from(cx) - 3, Some(weapon)),
            Command::AssignOwner {
                id: 1,
                owner: yr_sim::OWNER_PLAYER,
            },
            spawn(i32::from(cx), None),
            Command::AssignOwner {
                id: 2,
                owner: yr_sim::OWNER_PLAYER,
            },
            Command::Attack { id: 1, target: 2 },
        ]);
        app.tick_session();
        assert_eq!(app.session.as_ref().unwrap().sim.projectiles().len(), 1);
        app.pending.push(Command::Destroy { id: 1 });
        let mut arrival = None;
        for _ in 0..20 {
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            let tick = s.sim.tick();
            if s.sim.projectiles().is_empty() {
                arrival = Some(tick);
                break;
            }
            assert_eq!(s.vehicle_tilt(2), [0; 2]);
        }
        let hit = arrival.unwrap();
        let mut mask = Vec::new();
        for age in 0..=18 {
            let s = app.session.as_ref().unwrap();
            let u = s.sim.units().iter().find(|u| u.id == 2).unwrap();
            assert!(u.hp < 2000 && u.hp > 0);
            assert_eq!(
                (u.x, u.y),
                (Fix::from_int(i32::from(cx)), Fix::from_int(i32::from(cy)))
            );
            let tilt = s.vehicle_tilt(2);
            if [0, 3, 9, 18].contains(&age) {
                compose(&app);
                let hits = app.object_hits.borrow();
                let mut pixels = Vec::new();
                for y in 240..540 {
                    for x in 390..730 {
                        if hits.at(&app, (f64::from(x), f64::from(y))) == Some(2) {
                            pixels.push((x, y));
                        }
                    }
                }
                assert!(!pixels.is_empty());
                if age == 0 {
                    mask = pixels.clone();
                }
                assert_eq!(mask != pixels, rocks && matches!(age, 3 | 9));
                assert_eq!(tilt[1], 0);
                assert_eq!(
                    tilt[0].signum(),
                    match (rocks, age) {
                        (true, 3) => 1,
                        (true, 9) => -1,
                        _ => 0,
                    }
                );
                println!(
                    "IMPACT enabled={rocks} tick={hit}+{age} tilt={tilt:?} pixels={}",
                    pixels.len()
                );
            }
            app.tick_session();
        }
    }
}
