use super::*;
use yr_sim::{Event, OWNER_ENEMY};

fn crossing(mode: &str) -> (App, u32) {
    let (mut app, id, kind, weapon) = battery_scene(mode, true);
    let target = id + 1;
    // The target takes one deliberately large step to finish due east
    // on the tick it becomes hostile. Neither defender gets an order.
    for (unit, x, y, facing) in [(id, 17, 17, 64), (target, 20, 16, 128)] {
        app.pending.extend([
            Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: Loco::Track,
                speed: Fix::from_raw(1600),
                hp: 400,
                armor: 3,
                weapon: (unit == id).then_some(weapon),
            },
            Command::AssignOwner {
                id: unit,
                owner: OWNER_PLAYER,
            },
            Command::SetMapUnitFacing { id: unit, facing },
        ]);
    }
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    s.step(&[
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
        Command::Move {
            id: target,
            x: Fix::from_int(20),
            y: Fix::from_int(17),
        },
    ]);
    let events = s.sim.drain_events();
    let [Event::Fired {
        shooter,
        target: victim,
        ..
    }, Event::ProjectileMoved { from, to, .. }] = events.as_slice()
    else {
        panic!("expected a shot and first step, got {events:?}")
    };
    assert_eq!((*shooter, *victim), (id, target));
    assert_eq!(
        (to.0 - from.0, to.1 - from.1),
        (Fix::from_raw(72), Fix::ZERO)
    );
    let victim = s.sim.units().iter().find(|u| u.id == target).unwrap();
    assert_eq!((victim.x, victim.y), (Fix::from_int(20), Fix::from_int(17)));
    (app, id)
}

#[test]
fn defence_aims_at_the_crossing_target_on_the_release_tick() {
    let (mut fixed, id) = crossing("no");
    // The independently aimed gun sits on an east-facing hull and
    // follows the same moving target, including its approach history.
    let (mut turret, _) = crossing("yes");
    let mut discrepancies = vec![];
    let release = (0..=4).map(|n| (3, n as f32 / 4.));
    let flight = (4..=14).map(|tick| (tick, 1.));
    let mut muzzle = None;
    for (sample, (tick, phase)) in release.chain(flight).enumerate() {
        for scene in [&mut fixed, &mut turret] {
            let s = scene.session.as_mut().unwrap();
            if tick > 3 {
                s.step(&[]);
            }
            s.present_motion(phase);
            assert_eq!(s.sim.tick(), tick);
        }
        let s = fixed.session.as_ref().unwrap();
        let gun = s.sim.units().iter().find(|u| u.id == id).unwrap();
        let reference = turret.session.as_ref().unwrap();
        let other = reference.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(
            (other.facing, other.weapon_facing(), other.shots),
            (64, 64, 1)
        );
        let victim = s.sim.units().iter().find(|u| u.id == id + 1).unwrap();
        assert_eq!(victim.hp, if tick < 13 { 400 } else { 320 });
        if tick == 14 {
            assert_ne!(s.vehicle_tilt(id + 1), [0; 2]);
        }
        let image = appearance::paint(&fixed);
        let expected = appearance::paint(&turret);
        let hits = fixed.object_hits.borrow();
        assert!(hits.ids().contains(&id));
        let picks = hits
            .ids()
            .iter()
            .zip(turret.object_hits.borrow().ids())
            .filter(|(a, b)| a != b)
            .count();
        let pixels = image
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        let (shots, _) = s.flight_layer();
        if sample == 0 {
            assert_eq!(shots[0].position, (gun.x, gun.y));
            muzzle = Some(shots[0].offset);
        }
        println!(
            "tick {tick} phase {phase} gun {} pixels {pixels} picks {picks} offset {:?}",
            gun.weapon_facing(),
            shots.first().map(|s| s.offset)
        );
        if let Some(dir) = std::env::var_os("OPENYR_CROSSING_PROOF") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("sample-{sample:02}.png")),
                yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
            )
            .unwrap();
        }
        if (gun.weapon_facing(), gun.facing, pixels, picks) != (64, 64, 0, 0) {
            discrepancies.push((tick, phase, gun.weapon_facing(), pixels, picks));
        }
    }
    assert!(discrepancies.is_empty(), "{discrepancies:?}");
    assert_eq!(muzzle, Some(yr_render::firing_offset(64, [150, 0, 80])));
}
