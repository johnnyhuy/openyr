use super::*;

/// The target is due west at 192 and the vehicle points at 32. The short way
/// is 96 back, so the gun is at 193 after 19 steps of 5 and fires there.
#[test]
fn a_gun_sweeps_the_short_way_and_the_shot_leaves_from_its_mount() {
    for mode in ["yes", "no"] {
        let (mut app, id) = battery(mode, true);
        app.tick_session();
        app.pending.push(Command::Attack { id, target: id + 3 });
        let mut other = battery(mode, true).0;
        other.pending.clear();
        let mut frames = Vec::new();
        let mut before = 32_u8;
        for step in 1..=60_u8 {
            if step == 30 {
                app.pending.push(Command::Stop { id });
            }
            if step > 7 {
                other.pending.clone_from(&app.pending);
                other.tick_session();
            }
            app.tick_session();
            let s = app.session.as_mut().unwrap();
            let gun = match step {
                1..=19 => 32_u8.wrapping_sub(5 * step),
                // The last step of the way to 192 is a short one.
                20..=29 => 192,
                _ if mode == "no" => 192,
                // The order has gone, so the turret returns to the front.
                _ => 192_u8
                    .wrapping_add(5 * (step - 29).min(19))
                    .wrapping_add(u8::from(step > 48)),
            };
            let u = s.sim.units().iter().find(|u| u.id == id).unwrap().clone();
            let hull = if mode == "yes" { 32 } else { gun };
            assert_eq!((u.facing, u.weapon_facing()), (hull, gun), "step {step}");
            assert_eq!(u.shots, u32::from(step >= 19));
            let middle = before.wrapping_add((gun.wrapping_sub(before) as i8 / 2) as u8);
            for (phase, shown) in [(0., before), (0.5, middle), (1., gun)] {
                s.present_motion(phase);
                let hull = s.animations.pose(&u).1;
                let seen = s.animations.turret_pose(&u).unwrap_or(hull);
                // The barrel meets its shot at once on the tick it fires.
                let shown = if step == 19 { gun } else { shown };
                // A moving turret is drawn at 64 headings and a hull at 256.
                let off = seen.wrapping_sub(shown);
                let near = if mode == "yes" && before != gun { 3 } else { 1 };
                assert!(
                    off.min(off.wrapping_neg()) <= near,
                    "{mode} step {step} phase {phase} {seen} not {shown}"
                );
                if mode == "yes" && step != 19 && before != gun {
                    assert_eq!(seen % 4, 0);
                }
                if step == 19 && phase == 0. {
                    let (shots, _) = s.flight_layer();
                    assert_eq!(shots[0].offset, yr_render::firing_offset(193, [150, 0, 80]));
                }
            }
            if step == 7 {
                let save = snapshot::encode(s).unwrap();
                snapshot::restore(other.session.as_mut().unwrap(), &save).unwrap();
            }
            if step > 7 {
                let copy = other.session.as_mut().unwrap();
                copy.present_motion(1.);
                assert_eq!(
                    app.session.as_ref().unwrap().sim.state_hash(),
                    copy.sim.state_hash()
                );
                assert!(
                    appearance::paint(&app) == appearance::paint(&other),
                    "step {step}"
                );
            }
            if step < 19 {
                frames.push(appearance::paint(&app));
            }
            before = gun;
        }
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]));
    }
}

#[test]
fn a_hull_that_turns_under_its_gun_is_drawn_in_steps() {
    let (mut app, id) = battery("yes", false);
    app.tick_session();
    app.pending.push(Command::Attack { id, target: id + 3 });
    for _ in 0..25 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    let unit = |s: &Session| s.sim.units().iter().find(|u| u.id == id).unwrap().clone();
    assert_eq!((unit(s).facing, unit(s).weapon_facing()), (32, 192));
    // At rest both are exact.
    s.step(&[Command::SetMapUnitFacing { id, facing: 33 }]);
    s.step(&[]);
    s.present_motion(0.5);
    assert_eq!(s.animations.drawn_headings(&unit(s)).0, 33);
    // This one is out of range in the south, so the vehicle drives.
    let far = s.sim.next_id_peek();
    let mut steps = 0;
    for tick in 0..8 {
        let spawn = Command::Spawn {
            kind: unit(s).kind,
            x: Fix::from_int(17),
            y: Fix::from_int(30),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 400,
            armor: 3,
            weapon: None,
        };
        s.step(&match tick {
            0 => vec![spawn],
            1 => vec![Command::Attack { id, target: far }],
            _ => vec![],
        });
        s.present_motion(0.25);
        let u = unit(s);
        let (hull, exact) = (s.animations.drawn_headings(&u), s.animations.pose(&u).1);
        assert!(hull.0.abs_diff(exact) <= 2 && hull.1.is_some());
        if exact != u.facing {
            assert_eq!(hull.0 % 4, 0);
            steps += 1;
        }
    }
    assert!(steps >= 5);
}
