use super::*;
use yr_sim::{Event, WeaponSpec};

fn board(id: u32, carrier: u32) -> Command {
    Command::Board { id, carrier }
}

#[test]
fn carrier_loss_returns_the_numbered_team_to_the_field() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.sprites = Some(std::cell::RefCell::new(shuttle_bank()));
    let mut s = fixture("5");
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    let carrier = garrison::spawn(&mut s, "MTNK", 18, 16, Loco::Track);
    let group = [14, 15, 16, 17, 18].map(|y| garrison::spawn(&mut s, "E1", 14, y, Loco::Foot));
    s.step(&[Command::SetMapUnitHealth {
        id: group[0],
        health: 160,
    }]);
    let lead = s.sim.units().iter().find(|u| u.id == group[0]).unwrap();
    let before_hp = lead.hp;
    assert!(before_hp > 0 && before_hp < lead.max_hp);
    app.session = Some(s);
    app.selected = group.into();
    app.control = true;
    press_key(&mut app, KeyCode::Digit1);
    app.control = false;
    point_at(&mut app, carrier, SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
    capture(&app, "approach");
    click(&mut app);
    assert_eq!(app.pending, group.map(|id| board(id, carrier)));
    app.pointer_moved((532., 380.));
    for t in 0..80 {
        app.tick_session();
        capture(&app, &format!("walk-{t:02}"));
        if app.session.as_ref().unwrap().sim.passengers(carrier).len() == 5 {
            break;
        }
    }
    let loaded = app.session.as_ref().unwrap();
    assert_eq!(loaded.sim.passengers(carrier).len(), 5);
    println!("Five aboard at tick {}", loaded.sim.tick());
    press_key(&mut app, KeyCode::Digit1);
    assert!(app.selected.is_empty());
    app.selected.insert(carrier);
    capture(&app, "aboard");
    app.pending.push(Command::Destroy { id: carrier });
    app.tick_session();
    assert!(app.selected.is_empty());
    press_key(&mut app, KeyCode::Digit1);
    assert_eq!(app.selected, group.into());
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == group[0]).unwrap().hp,
        before_hp
    );
    println!("Team 1 recalled five at tick {}", s.sim.tick());
    capture(&app, "outside");
    app.pointer_moved((498., 330.));
    assert_eq!(app.cursor_kind(SIZE), Kind::Move);
    click(&mut app);
    assert_eq!(app.pending.len(), 5);
    let mut moved = BTreeSet::new();
    let before = group.map(|id| app.session.as_ref().unwrap().sim.target_pos(id).unwrap());
    for t in 0..28 {
        app.tick_session();
        capture(&app, &format!("away-{t:02}"));
        let s = app.session.as_ref().unwrap();
        for (id, old) in group.into_iter().zip(before) {
            if s.sim.target_pos(id).unwrap() != old {
                moved.insert(id);
            }
        }
    }
    assert_eq!(moved, group.into());
    assert_eq!(app.selected, group.into());
}

#[test]
fn retail_carrier_loss_after_a_saved_projectile_hit() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    for (country, vehicle, person, n) in [
        (Country::America, "FV", "E1", 1),
        (Country::Russia, "HTK", "E2", 5),
    ] {
        let start = || mobile_opening::match_on_map(root, map, country, 10);
        let mut s = start();
        let (x, y) = clear_boarding_area(&s);
        let carrier = garrison::spawn(&mut s, vehicle, x, y, Loco::Track);
        let group: Vec<_> = (0..n)
            .map(|i| garrison::spawn(&mut s, person, x - 4, y + i - 2, Loco::Foot))
            .collect();
        let hurt = group[0];
        s.step(&[Command::SetMapUnitHealth {
            id: hurt,
            health: 160,
        }]);
        s.step(
            &group
                .iter()
                .map(|&id| board(id, carrier))
                .collect::<Vec<_>>(),
        );
        for _ in 0..96 {
            if s.sim.passengers(carrier).len() == group.len() {
                break;
            }
            s.step(&[]);
        }
        let passengers = s.sim.passengers(carrier).to_vec();
        assert_eq!(passengers.len(), group.len());
        let damaged = passengers.iter().find(|u| u.id == hurt).unwrap();
        assert!(damaged.hp > 0 && damaged.hp < damaged.max_hp);
        // A controlled shot gives a repeatable interval between launch and impact.
        let shooter = s.sim.next_id_peek();
        let kind = s.kinds.iter().position(|k| k == vehicle).unwrap() as u16;
        s.step(&[
            Command::Spawn {
                kind,
                x: Fix::from_int(x + 3),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: Some(WeaponSpec {
                    source: None,
                    damage: 100,
                    rof_ticks: 200,
                    range: Fix::from_int(5),
                    projectile_speed: Fix::from_raw(32),
                    verses: [yr_rules::Decimal::ONE; 11],
                }),
            },
            // The gun already points at the carrier.
            Command::SetMapUnitFacing {
                id: shooter,
                facing: 192,
            },
            Command::Attack {
                id: shooter,
                target: carrier,
            },
        ]);
        assert_eq!(s.sim.projectiles().len(), 1);
        s.sim.drain_events();
        let save = |s: &Session, stage: &str| {
            println!("{vehicle} {stage} tick {}", s.sim.tick());
            if let Some(out) = std::env::var_os("OPENYR_LOSS_PRIVATE").map(PathBuf::from) {
                std::fs::create_dir_all(&out).unwrap();
                snapshot::save(s, &out.join(format!("{vehicle}-{stage}.oyrsave"))).unwrap();
            }
        };
        save(&s, "flight");
        let mut copy = start();
        snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
        // Private views can contain artwork from the local installation.
        let mut camera = std::env::var_os("OPENYR_LOSS_PRIVATE").map(|out| {
            let mut app = new_app(root.into(), map.into(), 1);
            app.frame_size = SIZE;
            app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
            app.sprites = load_sprites(root, map);
            app.boundary_masks = yr_render::load_boundary_masks(root);
            let mut session = start();
            snapshot::restore(&mut session, &snapshot::encode(&s).unwrap()).unwrap();
            app.session = Some(session);
            point_at(&mut app, carrier, SIZE);
            click(&mut app);
            assert_eq!(app.selected, [carrier].into());
            app.pointer_moved((100., 415.));
            (app, PathBuf::from(out))
        });
        let mut hit = false;
        for t in 1..=40 {
            s.step(&[]);
            copy.step(&[]);
            let events = s.sim.drain_events();
            assert_eq!(events, copy.sim.drain_events());
            assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
            if let Some((app, out)) = camera.as_mut() {
                app.tick_session();
                let current = &app.session.as_ref().unwrap().sim;
                assert_eq!(current.state_hash(), s.sim.state_hash());
                let mut pixels = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                app.compose(&mut pixels, SIZE.0, SIZE.1);
                std::fs::write(
                    out.join(format!("{vehicle}-view-{t:02}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &pixels),
                )
                .unwrap();
            }
            if t == 10 {
                save(&s, "mid");
            }
            if events.contains(&Event::Died { id: carrier }) {
                assert!(!hit);
                hit = true;
                assert!(s.sim.passengers(carrier).is_empty());
                assert!(events
                    .iter()
                    .all(|e| !matches!(e, Event::Died { id } if group.contains(id))));
                for p in &passengers {
                    let u = s.sim.units().iter().find(|u| u.id == p.id).unwrap();
                    assert_eq!((u.hp, u.kind, u.owner), (p.hp, p.kind, p.owner));
                    assert!(s.sight().contact(p.id).is_some());
                    assert_eq!(
                        u.x.to_int_floor()
                            .abs_diff(x)
                            .max(u.y.to_int_floor().abs_diff(y)),
                        1
                    );
                }
                save(&s, "hit");
                snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
            }
        }
        assert!(hit);
        assert!(snapshot::encode(&s).unwrap() == snapshot::encode(&copy).unwrap());
        save(&s, "end");
    }
}
