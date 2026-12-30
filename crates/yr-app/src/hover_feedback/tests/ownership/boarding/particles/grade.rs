use super::*;

fn rules() -> String {
    SPAWNED
        .replace("Image=DART", "Image=BRIG")
        .replace(
            "ParcelType=Parcel",
            "ParcelType=Parcel\nParcelPitchInitial=0\nParcelPitchFinal=1",
        )
        .replace("Altitude=256", "Altitude=192")
        .replace("Speed=18", "Speed=9")
}

fn scene(rules: &str, from: u8, to: u8, middle: u8) -> App {
    let mut app = pitch::launcher(rules);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 32, 32);
    for x in 15..=18 {
        for y in 16..=19 {
            grid.cell_mut(x, y).unwrap().height = match (x, y) {
                (15, 19) => from,
                (18, 16) => to,
                _ => middle,
            };
        }
    }
    app.session.as_mut().unwrap().sim.set_terrain(grid);
    app
}

// The flight runs horizontally across the screen. Measure its slope from
// neighbouring projected anchors, independently of the pitch calculation.
fn sample(app: &mut App, phase: f32) -> (f32, f32, i8) {
    let s = app.session.as_mut().unwrap();
    s.present_motion(phase);
    let shot = &s.flight_layer().0[0];
    let (x, y) = shot.position;
    let point = yr_app::interaction::ground_point(
        app.map.as_ref().unwrap(),
        s.sim.terrain(),
        (x.raw() as f32 / 256., y.raw() as f32 / 256.),
    );
    (point.0 + shot.offset.0, point.1 + shot.offset.1, shot.pitch)
}

#[test]
fn missile_pitch_follows_the_projected_path_between_different_elevations() {
    let rules = rules();
    let proof = std::env::var_os("OPENYR_GRADE_PROOF");
    let mut failures = Vec::new();
    for (name, from, to) in [("level", 0, 0), ("up", 0, 4), ("down", 4, 0)] {
        let mut app = scene(&rules, from, to, 0);
        let mut ridge = scene(&rules, from, to, 6);
        let target = fire(&mut app, &rules);
        assert_eq!(target, fire(&mut ridge, &rules));
        let mut misses = 0;
        let mut count = 0;
        let mut worst = 0_f32;
        let mut hit = None;
        for index in 0..45 {
            for game in [&mut app, &mut ridge] {
                if index == 1 {
                    game.pending.push(Command::Remove { id: target - 1 });
                }
                game.tick_session();
            }
            let s = app.session.as_ref().unwrap();
            let hp = s.sim.units().iter().find(|u| u.id == target).unwrap().hp;
            if hp < 400 {
                assert_eq!(hp, 320);
                hit.get_or_insert(index);
            }
            if let Some(dir) = &proof {
                let image = appearance::paint(&app);
                let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image);
                std::fs::write(
                    PathBuf::from(dir).join(format!("{name}-{index:02}.png")),
                    png,
                )
                .unwrap();
                if let Some(shot) = s.flight_layer().0.first() {
                    eprintln!("ANGLE {name} {index} {} {}", shot.pitch, s.sim.state_hash());
                }
            }
            if index == 22 {
                let saved = snapshot::encode(s).unwrap();
                let mut other = scene(&rules, from, to, 0);
                let mut session = other.session.take().unwrap();
                snapshot::restore(&mut session, &saved).unwrap();
                other.install_session(session);
                for phase in [0., 0.25, 0.5, 0.75, 1.] {
                    assert_eq!(sample(&mut app, phase), sample(&mut other, phase));
                    assert!(appearance::paint(&app) == appearance::paint(&other));
                }
            }
            if app.session.as_ref().unwrap().flight_layer().0.is_empty() {
                continue;
            }
            if index == 5 {
                assert_eq!(sample(&mut app, 0.).2, 90);
            }
            if index < 13 {
                continue;
            }
            let before = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
            for phase in [0.25, 0.5, 0.75] {
                let (x0, y0, _) = sample(&mut app, phase - 0.25);
                let (x1, y1, _) = sample(&mut app, phase + 0.25);
                let (x, y, pitch) = sample(&mut app, phase);
                let other = sample(&mut ridge, phase);
                assert!((x - other.0).abs() < 0.001 && (y - other.1).abs() < 0.001);
                assert_eq!(pitch, other.2);
                assert!(x1 > x0);
                // Undo the camera's vertical foreshortening on this side view.
                let angle = ((y0 - y1) / (x1 - x0) / (3_f32.sqrt() / 2.))
                    .atan()
                    .to_degrees();
                let error = (f32::from(pitch) - angle).abs();
                if proof.is_some() && phase == 0.5 {
                    eprintln!("TANGENT {name} {index} {angle} {pitch} {error}");
                }
                worst = worst.max(error);
                misses += usize::from(error > 0.6);
                count += 1;
            }
            assert!(before == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
        }
        eprintln!("GRADE {name} {misses}/{count} max={worst} hit={hit:?}");
        assert_eq!(count, 69);
        assert_eq!(hit, Some(36));
        if misses > 0 {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
