use super::*;

fn centre(cell: i32) -> Fix {
    Fix::from_int(cell) + Fix::from_raw(128)
}

fn vehicle(y: i32, facing: u8) -> (App, u32) {
    let (mut app, id, kind, _) = battery_scene("no", false);
    let s = app.session.as_mut().unwrap();
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    s.step(&[
        Command::Spawn {
            kind,
            x: centre(17),
            y: centre(y),
            loco: Loco::Track,
            speed: Fix::from_raw(102),
            hp: 400,
            armor: 3,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing },
    ]);
    (app, id)
}

#[test]
fn redirected_vehicle_settles_on_the_parked_pose_and_pick_mask() {
    let (mut moving, id) = vehicle(17, 64);
    let (mut parked, _) = vehicle(18, 131);
    let mut gaps = Vec::new();
    for tick in 3..=45 {
        let s = moving.session.as_mut().unwrap();
        let order = |x, y| Command::Move {
            id,
            x: centre(x),
            y: centre(y),
        };
        match tick {
            3 => s.step(&[order(22, 17)]),
            4 => s.step(&[order(17, 18)]),
            _ => s.step(&[]),
        }
        parked.session.as_mut().unwrap().step(&[]);
        assert_eq!(s.sim.tick(), tick);
        if tick < 30 {
            continue;
        }
        for phase in [0.5, 1.] {
            for app in [&mut moving, &mut parked] {
                app.session.as_mut().unwrap().present_motion(phase);
            }
            let image = appearance::paint(&moving);
            let reference = appearance::paint(&parked);
            let hits = moving.object_hits.borrow();
            assert!(hits.ids().contains(&id));
            let picks = hits
                .ids()
                .iter()
                .zip(parked.object_hits.borrow().ids())
                .filter(|(a, b)| a != b)
                .count();
            let pixels = image
                .as_chunks::<4>()
                .0
                .iter()
                .zip(reference.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            let sim = &moving.session.as_ref().unwrap().sim;
            let u = sim.units().iter().find(|u| u.id == id).unwrap();
            let (x, y) = ((u.x - centre(17)).raw(), (u.y - centre(18)).raw());
            println!(
                "tick {tick} phase {phase} heading {} offset {x} {y} pixels {pixels} picks {picks}",
                u.facing
            );
            if let Some(dir) = std::env::var_os("OPENYR_STRIDE_PROOF") {
                let dir = PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    dir.join(format!("step-{tick}-{phase}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
            if tick < 36 {
                assert!(pixels > 0 && picks > 0);
            }
            if tick >= 37 && (x, y, u.facing, pixels, picks) != (0, 0, 131, 0, 0) {
                gaps.push((tick, phase, x, y, u.facing, pixels, picks));
            }
        }
    }
    assert!(gaps.is_empty(), "{gaps:?}");
}
