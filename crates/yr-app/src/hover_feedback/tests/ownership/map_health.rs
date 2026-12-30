use super::*;

#[test]
fn map_health_setup_roundtrip_animation_and_native_feedback() {
    for (health, hp, damaged, color) in [
        (256, 100, false, [0, 255, 0, 255]),
        (128, 50, true, [255, 238, 74, 255]),
        (1, 1, true, [255, 60, 24, 255]),
        (0, 1, true, [255, 60, 24, 255]),
        (u16::MAX, 100, false, [0, 255, 0, 255]),
    ] {
        let structures = format!("0=Neutral,GAPOWR,{health},20,20,0\n");
        let session = session_with_map_structures(&structures);
        let b = &session.sim.buildings()[0];
        assert_eq!(
            (b.id, b.hp, b.max_hp, b.owner),
            (1, hp, 100, yr_sim::OWNER_NEUTRAL)
        );
        assert_eq!(
            yr_app::animation::building_animation(&session.sim, b).damaged,
            damaged
        );
        let saved = yr_app::snapshot::encode(&session).unwrap();
        let mut restored = session_with_map_structures(&structures);
        yr_app::snapshot::restore(&mut restored, &saved).unwrap();
        assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), saved);
        assert_eq!(restored.sim.state_hash(), session.sim.state_hash());
        println!("Authored map health={health}: current={hp}, maximum=100, damaged={damaged}; setup/save roundtrip passed.");

        // An armed owned unit exposes the ordinary Attack hover health preview
        // on this neutral map structure through the native world resolver.
        for size in [(640, 480), (1280, 800)] {
            let (mut app, _, _) = scene(size);
            app.map.as_mut().unwrap().rgba = [30, 40, 30, 255]
                .into_iter()
                .cycle()
                .take(1600 * 1200 * 4)
                .collect();
            app.session = Some(session_with_map_structures(&structures));
            let sim = &mut app.session.as_mut().unwrap().sim;
            let own = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind: 0,
                    x: Fix::from_int(2),
                    y: Fix::from_int(2),
                    loco: yr_sim::terrain::Loco::Track,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon: Some(yr_sim::WeaponSpec {
                        source: None,
                        damage: 10,
                        rof_ticks: 10,
                        range: Fix::ONE,
                        projectile_speed: Fix::ZERO,
                        verses: [yr_rules::Decimal::ONE; 11],
                    }),
                },
                Command::AssignOwner {
                    id: own,
                    owner: yr_sim::OWNER_PLAYER,
                },
            ]);
            app.selected = [own].into();
            point_at(&mut app, 1, size);
            assert_eq!(app.cursor_kind(size), Kind::Attack);
            assert_eq!(app.hover_target(size).unwrap().id, 1);
            let before = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            let map = app.map.as_ref().unwrap();
            let (mx, my) = yr_app::interaction::ground_point(
                map,
                app.session.as_ref().unwrap().sim.terrain(),
                (20.5, 20.5),
            );
            let center = (
                (mx - app.view.cam_x) * app.view.zoom,
                (my - app.view.cam_y) * app.view.zoom,
            );
            // The 1x1 fixture has one height level. Trace the rising roof
            // edge independently of the renderer, including the dark remainder.
            let left = center.0.round() as u32 - 30;
            let top = center.1.round() as u32 - 15;
            let fill = match hp {
                100 => 7,
                50 => 3,
                _ => 1,
            };
            for i in 0..7 {
                let at = (((top - 2 * i + 2) * size.0 + left + 4 * i + 2) * 4) as usize;
                assert_eq!(
                    frame[at..at + 4],
                    if i >= 7 - fill {
                        color
                    } else {
                        [52, 60, 68, 255]
                    },
                    "health {health}, slot {i}"
                );
            }
            capture(&app, &format!("map-health-{health}-{}", size.0));
            app.pointer_moved((90., 100.));
            assert!(app.hover_target(size).is_none());
            app.compose(&mut frame, size.0, size.1);
            for i in 0..7 {
                let at = (((top - 2 * i + 2) * size.0 + left + 4 * i + 2) * 4) as usize;
                assert_eq!(frame[at..at + 4], [30, 40, 30, 255]);
            }
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                before
            );
            assert!(app.pending.is_empty());
        }
    }
    println!("Two native layouts: full/half/low/zero/overfull map health selects green/yellow/red sloped health bars without mutating Session bytes or queuing orders. Authored fixture only, no retail art or window capture.");
}
