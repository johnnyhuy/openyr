use super::*;

fn cells((x, y): (Fix, Fix)) -> (f32, f32) {
    (x.raw() as f32 / 256., y.raw() as f32 / 256.)
}

fn crossing(rules: &str, line: bool) -> (App, u32) {
    let mut app = rocket_with_art(line, "", rules);
    let target = fire_between(&mut app, rules, (15, 19), (17, 15));
    for _ in 0..11 {
        app.tick_session();
    }
    app.pending.push(Command::Move {
        id: target,
        x: Fix::from_int(23),
        y: Fix::from_int(21),
    });
    (app, target)
}

fn impact(app: &App, target: u32) -> &yr_app::effects::Effect {
    app.effects
        .active
        .iter()
        .find(|e| e.impact_target == Some(target))
        .unwrap()
}

#[test]
fn moving_hit_meets_the_vehicle_on_every_display_sample() {
    let (mut app, target) = crossing(ROCKET, true);
    let proof = std::env::var_os("OPENYR_MOVING_HIT_PROOF");
    let mut hit = None;
    let mut gaps = Vec::new();
    for index in 0..44 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        let site = (u.x, u.y);
        if u.hp < 400 && hit.is_none() {
            assert_eq!(u.hp, 320);
            hit = Some(index);
            assert_eq!(s.sim.tick(), 28);
            let effect = impact(&app, target);
            assert_eq!(effect.display_position(Some(s)), cells(site));
            assert_eq!(
                s.flight_layer().1.last().unwrap().display_end(Some(s)),
                cells(site)
            );
        }
        let tick = s.sim.tick();
        let saved = snapshot::encode(s).unwrap();
        for part in 0..8 {
            let s = app.session.as_mut().unwrap();
            s.present_motion(part as f32 / 8.);
            let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
            let ((x, y), _) = s.animations.pose(u);
            if hit == Some(index) {
                let (_, trails) = s.flight_layer();
                let t = trails.iter().find(|t| t.born == tick).unwrap();
                let end = t.display_end(Some(s));
                let gap = (end.0 - x, end.1 - y);
                let effect = app
                    .effects
                    .active
                    .iter()
                    .find(|e| e.impact_target == Some(target))
                    .unwrap();
                assert_eq!(effect.display_position(Some(s)), end);
                if part == 0 {
                    assert_eq!(gap, (0., 0.));
                    assert_ne!(end, cells(site));
                }
                if proof.is_some() {
                    eprintln!("GAP {part} {x} {y} {gap:?}");
                }
                gaps.push(gap);
                assert_eq!(s.particles.trails.last().unwrap().to, site);
            }
            if hit.is_some_and(|i| index == i + 1) {
                let e = app
                    .effects
                    .active
                    .iter()
                    .find(|e| e.impact_target == Some(target))
                    .unwrap();
                assert_ne!((e.x, e.y), site);
                assert_eq!(e.display_position(Some(s)), cells((e.x, e.y)));
            }
            if let Some(dir) = &proof {
                let frame = appearance::paint(&app);
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame);
                std::fs::write(
                    PathBuf::from(dir).join(format!("{:03}.png", index * 8 + part)),
                    png,
                )
                .unwrap();
            }
        }
        assert!(saved == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
        if hit.is_some_and(|i| index == i + 3) {
            break;
        }
    }
    assert_eq!(gaps.len(), 8);
    assert!(gaps.iter().all(|&gap| gap == (0., 0.)), "{gaps:?}");
}

#[test]
fn moving_hit_stays_at_contact_through_pause_and_resumes_at_the_world_site() {
    for (rules, line) in [(ROCKET, true), (ROCKET, false), (SPAWNED, true)] {
        let (mut live, target) = crossing(rules, line);
        for _ in 0..50 {
            live.tick_session();
            if live
                .effects
                .active
                .iter()
                .any(|e| e.impact_target == Some(target))
            {
                break;
            }
        }
        let exact = appearance::paint(&live);
        let effect = impact(&live, target).clone();
        let site = (effect.x, effect.y);
        let s = live.session.as_mut().unwrap();
        let saved = snapshot::encode(s).unwrap();
        s.present_motion(0.25);
        let displayed = effect.display_position(Some(s));
        assert_ne!(displayed, cells(site));
        if line {
            assert_eq!(
                s.flight_layer().1.last().unwrap().display_end(Some(s)),
                displayed
            );
        }
        s.animations.restart_interval();
        assert!(!s.present_motion(0.));
        assert_eq!(effect.display_position(Some(s)), displayed);
        assert!(snapshot::encode(s).unwrap() == saved);
        s.present_motion(1.);
        assert_eq!(effect.display_position(Some(s)), cells(site));

        let mut loaded = rocket_with_art(line, "", rules);
        let mut session = loaded.session.take().unwrap();
        snapshot::restore(&mut session, &saved).unwrap();
        loaded.install_session(session);
        assert_eq!(
            impact(&loaded, target).display_position(loaded.session.as_ref()),
            cells(site)
        );
        // Reload begins at the simulation pose. Compare matching fractions
        // as the vehicle also rocks between display samples.
        assert!(exact == appearance::paint(&loaded));
        loaded.session.as_mut().unwrap().present_motion(1.);
        assert!(appearance::paint(&live) == appearance::paint(&loaded));
        live.tick_session();
        loaded.tick_session();
        assert!(appearance::paint(&live) == appearance::paint(&loaded));
    }
}

#[test]
fn moving_hit_does_not_follow_a_lost_or_destroyed_target() {
    for fatal in [true, false] {
        let (mut app, target) = crossing(ROCKET, true);
        if fatal {
            app.pending.push(Command::SetMapUnitHealth {
                id: target,
                health: 40,
            });
        } else {
            app.pending.push(Command::AssignOwner {
                id: target,
                owner: yr_sim::OWNER_ENEMY,
            });
        }
        for _ in 0..16 {
            app.tick_session();
        }
        let effect = impact(&app, target).clone();
        let site = (effect.x, effect.y);
        let s = app.session.as_mut().unwrap();
        s.present_motion(0.);
        if !fatal {
            assert_ne!(effect.display_position(Some(s)), cells(site));
            s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
            s.sim.enable_exploration(vec![0; s.kinds.len()]);
            s.explored_terrain_fog = true;
            assert!(!s.sight().point(site.0, site.1));
        }
        assert!(s.sight().contact(target).is_none());
        assert_eq!(effect.display_position(Some(s)), cells(site));
        assert_eq!(
            s.flight_layer().1.last().unwrap().display_end(Some(s)),
            cells(site)
        );
    }
}

// Compare the same pose with only the impact removed. A coordinate
// check alone misses the blast disappearing behind the vehicle.
fn blast_control(app: &mut App, target: u32) -> (Vec<u8>, Vec<u8>) {
    let i = app
        .effects
        .active
        .iter()
        .position(|e| e.impact_target == Some(target))
        .unwrap();
    let frame = appearance::paint(app);
    let effect = app.effects.active.remove(i);
    let plain = appearance::paint(app);
    app.effects.active.insert(i, effect);
    (frame, plain)
}

#[test]
fn moving_hit_keeps_the_whole_blast_in_front_of_its_vehicle() {
    let (mut app, target) = crossing(ROCKET, true);
    for _ in 0..16 {
        app.tick_session();
    }
    let mut counts = Vec::new();
    for sample in 0..8 {
        app.session
            .as_mut()
            .unwrap()
            .present_motion(sample as f32 / 8.);
        let (frame, plain) = blast_control(&mut app, target);
        counts.push(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .zip(plain.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count(),
        );
    }
    eprintln!("BLAST_PIXELS {counts:?}");
    assert!(
        counts[0] > 0 && counts.iter().all(|&n| n == counts[0]),
        "{counts:?}"
    );
}

#[test]
fn moving_hit_stays_on_one_pixel_relative_to_the_unit_during_a_pan() {
    let (mut app, target) = crossing(ROCKET, false);
    for _ in 0..16 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    s.present_motion(0.375);
    let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
    let centre = s.animations.pose(u).0;
    let (x, y) =
        yr_app::interaction::ground_point(app.map.as_ref().unwrap(), s.sim.terrain(), centre);
    let mut slips = 0;
    for zoom in [1., 1.1, 1.2, 1.5, 2., 1. / 1.2] {
        let mut reference = None;
        app.view.zoom = zoom;
        for offset in [0., 0.25, 0.5, 0.75, 1., 2.34375, -0.25, -0.5, -0.75, 0.] {
            app.view.cam_x = x - (300. + offset) / zoom;
            app.view.cam_y = y - (300. - offset) / zoom;
            let (frame, plain) = blast_control(&mut app, target);
            let hits = app.object_hits.borrow();
            let first = |is_body: bool| {
                (240..360)
                    .find_map(|py| {
                        (240..360)
                            .find(|&px| {
                                let idx = (py * SIZE.0 as i32 + px) as usize * 4;
                                if is_body {
                                    hits.at(&app, (px as f64, py as f64)) == Some(target)
                                } else {
                                    frame[idx..idx + 4] != plain[idx..idx + 4]
                                }
                            })
                            .map(|px| (px, py))
                    })
                    .unwrap()
            };
            let body = first(true);
            let hit = first(false);
            let relative = (hit.0 - body.0, hit.1 - body.1);
            slips += usize::from(*reference.get_or_insert(relative) != relative);
        }
    }
    eprintln!("PAN_SLIPS {slips}/60");
    assert_eq!(slips, 0);
}
