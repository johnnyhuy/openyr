use super::*;
use yr_app::{audio::AudioScene, match_config::Country, snapshot};
use yr_sim::{terrain::Loco, InfantryPhase::*, Product, Role, OWNER_ENEMY, OWNER_PLAYER};

const SIZE: (u32, u32) = (960, 520);
const MAP: &str = "XMP29U2.MAP";

fn unit(s: &Session, id: u32) -> &yr_sim::Unit {
    s.sim.units().iter().find(|u| u.id == id).unwrap()
}

#[test]
fn retail_stance_cursor_weapon_sound_and_reload() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let start = || mobile_opening::match_on_map_with_seed(root, MAP, Country::America, 0, 3);
    let mut s = start();
    let mcv = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    let deploy = s.deploy(mcv).unwrap();
    mobile_opening::deploy_yard(&mut s, deploy);
    let kind = |name| s.kinds.iter().position(|k| k == name).unwrap() as u16;
    let barracks = kind("GAPILE");
    let tank = kind("MTNK");
    s.step(&[Command::PlaceBuilding {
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
    s.sim.drain_events();
    let initial = snapshot::encode(&s).unwrap();
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.frame_size = SIZE;
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.sprites = load_sprites(root, MAP);
    for (name, range, damage, rof, setup, shot) in [
        ("E1", 5, 25, 15, "GIDeploy", "GIAttackDeployed"),
        (
            "GGI",
            8,
            40,
            40,
            "GuardianGIDeploy",
            "GuardianGIDeployedAttack",
        ),
    ] {
        let mut s = start();
        snapshot::restore(&mut s, &initial).unwrap();
        let slot = s.kinds.iter().position(|k| k == name).unwrap();
        let Some(Command::Produce {
            product: Product::Unit(spec),
            ..
        }) = s.produce(slot)
        else {
            panic!("missing {name} production")
        };
        let id = s.sim.next_id_peek();
        let target = id + 1;
        let mid = |n| Fix::from_int(n) + Fix::from_raw(128);
        s.step(&[
            Command::Spawn {
                kind: slot as u16,
                x: mid(64),
                y: mid(25),
                loco: spec.loco,
                speed: spec.speed,
                hp: spec.hp,
                armor: spec.armor,
                weapon: spec.weapon,
            },
            Command::AssignOwner {
                id,
                owner: OWNER_PLAYER,
            },
            Command::Spawn {
                kind: tank,
                x: mid(64 + range),
                y: mid(25),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 500,
                armor: 3,
                weapon: None,
            },
            Command::AssignOwner {
                id: target,
                owner: OWNER_ENEMY,
            },
        ]);
        s.sim.drain_events();
        let primary = s.sim.unit_weapon(unit(&s, id)).unwrap();
        assert_eq!((primary.damage, primary.range), (15, Fix::from_int(4)));
        let scratch = PreferenceDirectory::new();
        let out = std::env::var_os("OPENYR_STANCE_PRIVATE")
            .map(PathBuf::from)
            .map(|p| p.join(name));
        let capture = |app: &App| {
            if let Some(dir) = &out {
                let tick = app.session.as_ref().unwrap().sim.tick();
                std::fs::create_dir_all(dir).unwrap();
                let mut image = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                app.compose(&mut image, SIZE.0, SIZE.1);
                std::fs::write(
                    dir.join(format!("view-{tick:03}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
        };
        let save = |s: &Session, label: &str| {
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
                snapshot::save(s, &dir.join(format!("{label}.oyrsave"))).unwrap();
            }
            println!("{name} {label} tick {}", s.sim.tick());
        };
        app.audio = Some(AudioScene::capture(root, MAP, &s, scratch.0.to_str().unwrap()).unwrap());
        app.session = Some(s);
        app.selected.clear();
        point_at(&mut app, id, SIZE);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
        assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
        if name == "E1" {
            click(&mut app);
        } else {
            press_key(&mut app, KeyCode::KeyD);
        }
        assert!(matches!(app.pending.as_slice(),
            [Command::SetStance { id: i, stance: Some(_) }] if *i == id));
        app.tick_session();
        assert_eq!(app.cursor_kind(SIZE), Kind::NoDeploy);
        assert_eq!(app.order_feedback.message(Instant::now()), None);
        app.pointer_moved((600., 270.));
        let mut restored = start();
        let reload = |s: &Session, restored: &mut Session| {
            snapshot::restore(restored, &snapshot::encode(s).unwrap()).unwrap();
            assert_eq!(restored.sim.state_hash(), s.sim.state_hash());
            assert_eq!(restored.animations.get(id), s.animations.get(id));
        };
        let s = app.session.as_ref().unwrap();
        capture(&app);
        save(s, "start");
        reload(s, &mut restored);
        for t in 1..=15 {
            app.tick_session();
            capture(&app);
            restored.step(&[]);
            restored.sim.drain_events();
            let s = app.session.as_ref().unwrap();
            assert_eq!(restored.sim.state_hash(), s.sim.state_hash());
            assert_eq!(restored.animations.get(id), s.animations.get(id));
            let u = unit(s, id);
            assert_eq!((u.x, u.y), (mid(64), mid(25)));
            if t < 15 {
                assert_eq!(u.infantry_phase(), Some(Deploying(t)));
                assert_eq!(s.sim.unit_weapon(u), None);
            } else {
                let w = s.sim.unit_weapon(u).unwrap();
                assert_eq!(
                    (w.range, w.damage, w.rof_ticks),
                    (Fix::from_int(range), damage, rof)
                );
                assert_eq!(u.shots, 1);
                assert_eq!(u.infantry_phase(), Some(Deployed));
                save(s, "shot");
            }
        }
        point_cell(&mut app, (67.5, 26.5), SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Blocked);
        click(&mut app);
        assert!(app.pending.is_empty());
        assert_eq!(app.selected, [id].into());
        point_at(&mut app, id, SIZE);
        app.pointer_moved((600., 270.));
        if name == "GGI" {
            // The target is beyond the infantry's sight. Use the second
            // session to track the same launch with the whole path lit.
            restored
                .sim
                .enable_exploration(vec![12; restored.kinds.len()]);
            for _ in 0..16 {
                restored.step(&[]);
            }
            let (shots, lines) = restored.flight_layer();
            assert_eq!(lines.len(), 16);
            assert_eq!(shots.len(), 1);
            assert_eq!(shots[0].offset, lines.last().unwrap().offsets[1]);
            assert_ne!(shots[0].offset, (0., 0.));
            println!("GGI at step 17 {:?}", shots[0].offset);
        }
        for elapsed in 1..=rof {
            app.tick_session();
            capture(&app);
            if name == "GGI" && elapsed == 16 {
                let live = app.session.as_ref().unwrap();
                assert_eq!(live.sim.projectiles().len(), 1);
                let (shots, lines) = live.flight_layer();
                assert!(shots.is_empty());
                assert!(lines.iter().all(|l| live.sight().point(l.to.0, l.to.1)));
            }
        }
        let s = app.session.as_ref().unwrap();
        assert_eq!(unit(s, id).shots, 2);
        assert!(unit(s, target).hp < 500);
        save(s, "second");
        point_at(&mut app, id, SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
        if name == "E1" {
            press_key(&mut app, KeyCode::KeyD);
        } else {
            click(&mut app);
        }
        app.tick_session();
        assert_eq!(app.order_feedback.message(Instant::now()), None);
        app.pointer_moved((600., 270.));
        capture(&app);
        let s = app.session.as_ref().unwrap();
        assert_eq!(unit(s, id).infantry_phase(), Some(Packing(0)));
        save(s, "packing");
        reload(s, &mut restored);
        for _ in 0..2 {
            app.tick_session();
            capture(&app);
            restored.step(&[]);
            restored.sim.drain_events();
            let s = app.session.as_ref().unwrap();
            assert_eq!(restored.sim.state_hash(), s.sim.state_hash());
            assert_eq!(restored.animations.get(id), s.animations.get(id));
        }
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.unit_weapon(unit(s, id)), Some(primary));
        save(s, "packed");
        point_cell(&mut app, (67.5, 26.5), SIZE);
        assert_eq!(app.cursor_kind(SIZE), Kind::Move);
        click(&mut app);
        assert!(matches!(app.pending.as_slice(),[Command::Move{id:i,..}] if *i==id));
        app.tick_session();
        app.audio.take().unwrap().finish().unwrap();
        let cues = std::fs::read_to_string(scratch.0.join("audio-cues.tsv")).unwrap();
        for cue in [setup, shot, "GIUndeploy"] {
            assert!(
                cues.lines()
                    .any(|line| line.split('\t').nth(2) == Some(cue)),
                "missing {cue}: {cues}"
            );
        }
        assert!(!cues.contains("\tGIAttack\t"));
    }
}

#[test]
fn stance_filters_entry_and_boarding_without_blocking_other_walkers() {
    let mut s = session_with_rules(
        "[Structures]\n0=Neutral,GAPOWR,256,19,18,0,None,1,0,1,0,0,None,None,None,0,0\n",
        "[GAPOWR]\nTechLevel=-1\nCanBeOccupied=yes\nMaxNumberOccupants=3\n[MTNK]\nPassengers=2\nSizeLimit=1\n[E1]\nSize=1\nOccupier=yes\n",
    );
    s.sim.set_ai(None);
    let rules = yr_rules::Rules::load(&IniFile::parse(
        "[InfantryTypes]\n0=Scout\n[Scout]\nDeployer=yes\nDeployFire=yes\nPrimary=Carbine\nSecondary=Rifle\n\
         [Carbine]\nRange=2\nROF=5\nDamage=8\nWarhead=Test\n[Rifle]\nRange=6\nROF=4\nDamage=12\nWarhead=Test\n\
         [Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%"),
         &IniFile::parse("[Scout]\nSequence=Post\n[Post]\nDeploy=0,3,0\nDeployed=3,1,1\nDeployedFire=11,1,1\nUndeploy=19,2,0"));
    let host = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == yr_sim::OWNER_NEUTRAL)
        .unwrap()
        .id;
    let carrier = garrison::spawn(&mut s, "MTNK", 18, 15, Loco::Track);
    let walker = garrison::spawn(&mut s, "E1", 16, 16, Loco::Foot);
    let id = s.sim.next_id_peek();
    let kind = unit(&s, walker).kind;
    let (x, y) = (Fix::from_int(16), Fix::from_int(18));
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: yr_sim::WeaponSpec::from_rules(&rules, "Carbine"),
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    let spec = yr_sim::FiringStance::from_rules(&rules, "Scout", kind).unwrap();
    let deploy = unit(&s, id).stance_order(spec).unwrap();
    let enter = |id| Command::EnterBuilding { id, building: host };
    let board = |id| Command::Board { id, carrier };
    let action = |s: &Session, selected, cell| {
        yr_app::interaction::at(s, &selected, cell, false, false, sidebar::ServiceMode::None)
    };
    assert_eq!(action(&s, [id].into(), (19, 18)).commands, [enter(id)]);
    assert_eq!(action(&s, [id].into(), (18, 15)).commands, [board(id)]);
    for order in [enter(id), board(id)] {
        let mut trial = s.sim.clone();
        trial.step(&[order, deploy, deploy]);
        assert_eq!(trial.units().last().unwrap().target, None);
        assert_eq!(
            trial
                .drain_events()
                .iter()
                .filter(|event| matches!(event, yr_sim::Event::StanceChanged { .. }))
                .count(),
            1
        );
        trial.save_bytes().unwrap();
    }
    s.step(&[deploy]);
    // This injected test recipe is absent from the session's own catalogue.
    let bytes = snapshot::encode(&s).unwrap();
    let hash = s.sim.state_hash();
    assert!(snapshot::restore(&mut s, &bytes)
        .unwrap_err()
        .contains("infantry stance"));
    assert_eq!(hash, s.sim.state_hash());
    let dest = Fix::from_int(22);
    for _ in 0..6 {
        s.step(&[
            enter(id),
            board(id),
            Command::Move { id, x: dest, y },
            Command::AttackMove { id, x: dest, y },
        ]);
        assert_eq!((unit(&s, id).x, unit(&s, id).y), (x, y));
        assert!(!s.sim.can_move_to(id, dest, y));
    }
    assert_eq!(action(&s, [id].into(), (19, 18)).cursor, Kind::Blocked);
    assert_eq!(action(&s, [id].into(), (18, 15)).cursor, Kind::NoEnter);
    assert_eq!(
        action(&s, [id, walker].into(), (19, 18)).commands,
        [enter(walker)]
    );
    assert_eq!(
        action(&s, [id, walker].into(), (18, 15)).commands,
        [board(walker)]
    );
    let pack = unit(&s, id).stance_order(spec).unwrap();
    s.step(&[pack]);
    assert!(!s.sim.can_move_to(id, dest, y));
    s.step(&[]);
    s.step(&[]);
    assert_eq!(action(&s, [id].into(), (19, 18)).commands, [enter(id)]);
    assert_eq!(action(&s, [id].into(), (18, 15)).commands, [board(id)]);
}
