use super::*;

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

#[test]
fn rocket_impact_rocks_the_visible_vehicle_then_settles_on_its_anchor() {
    const ROCKET: &str = "[AudioVisual]\nDirectRockingCoefficient=1.5\n[MTNK]\nIsTilter=yes\nWeight=1\nPrimary=Rocket\n[Rocket]\nDamage=80\nROF=240\nRange=10\nSpeed=18\nProjectile=Dart\nWarhead=Blast\n[Dart]\nImage=DART\n[Blast]\nRocker=yes\nCellSpread=1.5\nAnimList=PUFF\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";
    let scene_with_rocket = || {
        let (mut app, _, _) = scene(SIZE);
        prepare_scene(&mut app);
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
        let mut session = session_with_files(ROCKET, ROCKET, files.clone());
        session.sim.set_ai(None);
        app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with(
            ROCKET, files,
        )));
        app.install_session(session);
        app.selected.clear();
        app.view.zoom = 2.;
        app.center_world_at((17., 17.), (SIZE.0 - SIDEBAR_W, SIZE.1));
        app.pointer.inside = false;
        app
    };
    let mut app = scene_with_rocket();
    let s = app.session.as_ref().unwrap();
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let source = s.sim.next_id_peek();
    let target = source + 1;
    let rules = yr_rules::Rules::load(
        &IniFile::parse(&format!("[VehicleTypes]\n0=MTNK\n{ROCKET}")),
        &IniFile::default(),
    );
    let weapon = yr_sim::WeaponSpec::from_rules(&rules, "Rocket").unwrap();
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
        spawn(15, 19, Some(weapon)),
        Command::AssignOwner {
            id: source,
            owner: OWNER_PLAYER,
        },
        spawn(18, 16, None),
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
    let mut restored = scene_with_rocket();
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
