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
