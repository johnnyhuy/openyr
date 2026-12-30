use super::*;
use yr_sim::SiteBenefit;

fn health(s: &Session, id: u32) -> i64 {
    s.sim.units().iter().find(|u| u.id == id).unwrap().hp
}

#[test]
fn site_recovery_follows_capture_hover_and_selection() {
    let size = (800, 600);
    for (name, grant, colour) in [
        ("clinic", "InfantryGainSelfHeal", [245, 88, 75, 255]),
        ("shop", "UnitsGainSelfHeal", [211, 232, 250, 255]),
    ] {
        let mut s = session_with_rules(
            "[Structures]\n0=Neutral,SERVICE,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
            &format!("[General]\nSelfHealInfantryFrames=12\nSelfHealUnitFrames=18\nSelfHealInfantryAmount=25\nSelfHealUnitAmount=25\n[E1]\nEngineer=yes\nSight=8\n[BuildingTypes]\n5=SERVICE\n[SERVICE]\nStrength=100\nCapturable=yes\nTechLevel=-1\n{grant}=1\n")
        );
        s.sim.set_ai(None);
        let worker = garrison::spawn(&mut s, "E1", 18, 18, Loco::Foot);
        let person = garrison::spawn(&mut s, "E1", 16, 18, Loco::Foot);
        let bus = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
        s.step(&[person, bus].map(|id| Command::SetMapUnitHealth { id, health: 64 }));
        let mut app = scene(size).0;
        boarding::prepare_scene(&mut app);
        app.menu.settings.tooltips = false;
        app.sprites = Some(std::cell::RefCell::new(boarding::shuttle_map("")));
        app.session = Some(s);
        app.selected = [person, bus].into();
        point_at(&mut app, 1, size);
        app.pointer.inside = false;
        let shows = |app: &App| {
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            frame.chunks_exact(size.0 as usize * 4).any(|row| {
                row[..(size.0 - SIDEBAR_W) as usize * 4]
                    .as_chunks::<4>()
                    .0
                    .contains(&colour)
            })
        };
        capture(&app, &format!("{name}-before"));
        let initial = &app.session.as_ref().unwrap().sim;
        assert!(initial
            .units()
            .iter()
            .all(|u| initial.site_benefit(u).is_none()));
        assert!(!shows(&app), "{name}");
        app.selected = [worker].into();
        point_at(&mut app, 1, size);
        assert_eq!(app.cursor_kind(size), Kind::Enter);
        click(&mut app);
        app.tick_session();
        assert_eq!(
            app.session.as_ref().unwrap().sim.buildings()[0].owner,
            OWNER_PLAYER
        );
        app.order_feedback.clear();
        app.pointer.inside = false;
        app.selected = [person, bus].into();
        assert!(shows(&app));
        let (recipient, other, period) = if name == "clinic" {
            (person, bus, 12)
        } else {
            (bus, person, 18)
        };
        loop {
            let s = app.session.as_ref().unwrap();
            let tick = s.sim.tick();
            assert_eq!(
                health(s, recipient),
                (25 + 25 * (tick / period) as i64).min(100)
            );
            assert_eq!(health(s, other), 25);
            if tick.is_multiple_of(3) {
                capture(&app, &format!("{name}-{tick:02}"));
            }
            if tick == 54 {
                break;
            }
            app.tick_session();
        }
        assert!(shows(&app));
        let sim = &app.session.as_ref().unwrap().sim;
        let unit = sim.units().iter().find(|u| u.id == recipient).unwrap();
        let edge = size.0 - SIDEBAR_W;
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.draw_mobile_status(&mut frame, size, unit, (edge as f32 - 2.0, 50.0));
        assert!(frame.iter().any(|&v| v != 0));
        assert!(frame
            .chunks_exact(size.0 as usize * 4)
            .all(|row| row[edge as usize * 4..].iter().all(|&v| v == 0)));
        app.selected.clear();
        assert!(!shows(&app));
        point_at(&mut app, recipient, size);
        assert!(shows(&app));
        app.pointer.inside = false;
        assert!(!shows(&app));
    }
}

#[test]
fn retail_site_recovery_survives_an_interrupted_interval() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let map = "HidVally.MAP";
    let load = || {
        yr_app::session::load_with_config(
            dir.to_str().unwrap(),
            map,
            42,
            Default::default(),
            MatchConfig::default(),
        )
        .unwrap()
    };
    let mut s = load();
    let mut workers = Vec::new();
    for kind in ["CATHOSP", "CAMACH"] {
        let b = s
            .sim
            .buildings()
            .iter()
            .find(|b| s.kinds[usize::from(b.kind)] == kind)
            .unwrap()
            .clone();
        let (x, y) = b.cell;
        let (x, y) = [(x - 1, y), (x, y - 1), (x + b.size.0, y), (x, y + b.size.1)]
            .into_iter()
            .find(|&(x, y)| s.sim.terrain().unwrap().passable(Loco::Foot, x, y))
            .unwrap();
        let id = garrison::spawn(&mut s, "ENGINEER", x.into(), y.into(), Loco::Foot);
        workers.push(Command::Engineer {
            id,
            building: b.id,
            action: EngineerAction::Capture,
        });
    }
    let mut patients = Vec::new();
    for (name, loco) in [("E1", Loco::Foot), ("MTNK", Loco::Track)] {
        let (x, y) = (20..70)
            .flat_map(|x| (45..64).map(move |y| (x, y)))
            .find(|&(x, y)| {
                s.sim.terrain().unwrap().passable(loco, x, y)
                    && !s.sim.units().iter().any(|u| {
                        u.x.to_int_floor() == i32::from(x) && u.y.to_int_floor() == i32::from(y)
                    })
            })
            .unwrap();
        patients.push(garrison::spawn(&mut s, name, x.into(), y.into(), loco));
    }
    let person = patients[0];
    let vehicle = patients[1];
    s.step(&[person, vehicle].map(|id| Command::SetMapUnitHealth { id, health: 64 }));
    s.step(&workers);
    for (id, expected) in [
        (person, SiteBenefit::Hospital),
        (vehicle, SiteBenefit::MachineShop),
    ] {
        let unit = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(s.sim.site_benefit(unit), Some(expected));
    }
    assert!(s.sim.tick() < 49);
    while s.sim.tick() < 49 {
        s.step(&[]);
    }
    if let Some(out) = std::env::var_os("OPENYR_RECOVERY_PRIVATE").map(PathBuf::from) {
        std::fs::create_dir_all(&out).unwrap();
        snapshot::save(&s, &out.join("active.oyrsave")).unwrap();
    }
    let bytes = snapshot::encode(&s).unwrap();
    let mut resumed = load();
    snapshot::restore(&mut resumed, &bytes).unwrap();
    assert_eq!(snapshot::encode(&resumed).unwrap(), bytes);
    for t in 50..=150 {
        s.step(&[]);
        resumed.step(&[]);
        assert_eq!(health(&s, person), 25 + 20 * (t / 50));
        assert_eq!(health(&s, vehicle), 25 + 5 * (t / 75));
        assert_eq!(s.sim.state_hash(), resumed.sim.state_hash());
    }
    assert_eq!(
        snapshot::encode(&s).unwrap(),
        snapshot::encode(&resumed).unwrap()
    );
}
