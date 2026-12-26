use super::*;

fn point(distance: i32) -> (Fix, Fix) {
    let d = Fix::from_raw(distance);
    (
        Fix::from_int(16) + Fix::from_raw(128) + d,
        Fix::from_int(18) + Fix::from_raw(128) - d,
    )
}

fn vehicle_on_diagonal() -> (App, u32) {
    let (mut app, id, kind, _) = battery_scene("no", false);
    let s = app.session.as_mut().unwrap();
    let (x, y) = point(0);
    s.step(&[
        Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::from_raw(153),
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing: 32 },
    ]);
    (app, id)
}

#[test]
fn diagonal_crossing_matches_equal_axis_steps_on_screen() {
    let (mut route, id) = vehicle_on_diagonal();
    let (mut control, _) = vehicle_on_diagonal();
    let order = |distance| {
        let (x, y) = point(distance);
        Command::Move { id, x, y }
    };
    let mut gaps = Vec::new();
    for step in 1..=24 {
        let s = route.session.as_mut().unwrap();
        if step == 1 {
            s.step(&[order(3 * 256)]);
        } else {
            s.step(&[]);
        }
        // The control travels between the same points, but each order
        // ends within one tick so it cannot carry a leftover distance.
        let expected = control.session.as_mut().unwrap();
        expected.step(&[order(16 * step)]);
        let reference = expected.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!((reference.x, reference.y), point(16 * step));
        assert_eq!(reference.facing, 32);
        if step < 14 {
            continue;
        }
        for phase in [0.5, 1.] {
            for scene in [&mut route, &mut control] {
                scene.session.as_mut().unwrap().present_motion(phase);
            }
            let image = appearance::paint(&route);
            let other = appearance::paint(&control);
            let hits = route.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            let picks = hits
                .ids()
                .iter()
                .zip(control.object_hits.borrow().ids())
                .filter(|(a, b)| a != b)
                .count();
            let pixels = image
                .as_chunks::<4>()
                .0
                .iter()
                .zip(other.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            let sim = &route.session.as_ref().unwrap().sim;
            let u = sim.units().iter().find(|u| u.id == id).unwrap();
            let (gx, gy) = point(16 * step);
            let (x, y) = ((u.x - gx).raw(), (u.y - gy).raw());
            println!(
                "tick {} phase {phase} heading {} offset {x} {y} pixels {pixels} picks {picks}",
                sim.tick(),
                u.facing
            );
            if let Some(dir) = std::env::var_os("OPENYR_DIAGONAL_PROOF") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    dir.join(format!("step-{step}-{phase}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
            if (x, y, u.facing, pixels, picks) != (0, 0, 32, 0, 0) {
                gaps.push((step, phase, x, y, u.facing, pixels, picks));
            }
        }
    }
    assert!(gaps.is_empty(), "{gaps:?}");
}
