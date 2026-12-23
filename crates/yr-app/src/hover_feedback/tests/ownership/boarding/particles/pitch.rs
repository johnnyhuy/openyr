use super::*;
use map_unit_lifetime::voxel_part;

// An asymmetric dart. The nose and tail use distinct colours.
pub(super) fn launcher(rules: &str) -> App {
    let mut app = rocket_with_art(false, "[MTNK]\nPrimaryFireFLH=0,0,80\n", rules);
    let body = voxel_part([32, 9, 9], [0., -4.5, -4.5], |x, y, z| {
        let (y, z) = (y.abs_diff(4), z.abs_diff(4));
        match x {
            0..=5 if y == 0 || z == 0 => 10,
            0..=2 if y + z <= 2 => 6,
            3..=24 if y + z <= 3 => {
                if x % 10 == 0 {
                    7
                } else {
                    14
                }
            }
            25.. if y + z <= (31 - x).div_ceil(2) => 12,
            _ => 0,
        }
    });
    let mut files = rocket_files();
    files.push(("BRIG.VXL".into(), body));
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank_with(
        rules, files,
    )));
    app
}

#[test]
fn missile_pitches_up_and_down_after_launcher_loss() {
    let flat = SPAWNED
        .replace("Image=DART", "Image=BRIG")
        .replace("TiltFrames=4", "TiltFrames=12")
        .replace("Altitude=256", "Altitude=512")
        .replace("Speed=18", "Speed=9");
    let rules = flat.replace(
        "ParcelType=Parcel",
        "ParcelType=Parcel\nParcelPitchInitial=0\nParcelPitchFinal=1",
    );
    let mut pitched = launcher(&rules);
    let mut level = launcher(&flat);
    let mut loaded = launcher(&rules);
    let target = fire(&mut pitched, &rules);
    assert_eq!(fire(&mut level, &flat), target);
    let proof = std::env::var_os("OPENYR_PITCH_PROOF");
    let mut differences = Vec::new();
    let mut hit = None;
    for index in 0..58 {
        for app in [&mut pitched, &mut level] {
            if index == 1 {
                app.pending.push(Command::Destroy { id: target - 1 });
            }
            app.tick_session();
        }
        let s = pitched.session.as_ref().unwrap();
        let control = level.session.as_ref().unwrap();
        assert_eq!(s.sim.state_hash(), control.sim.state_hash());
        let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
        if u.hp < 400 {
            assert_eq!(u.hp, 320);
            hit.get_or_insert(index);
        }
        let image = appearance::paint(&pitched);
        let reference = appearance::paint(&level);
        if image != reference {
            differences.push(index);
        }
        if let Some(dir) = &proof {
            if let Some(shot) = s.flight_layer().0.first() {
                let (x, y) = red_tip(&image);
                eprintln!("POSE {index} {} {x} {y}", shot.pitch);
            }
            let png = yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image);
            std::fs::write(PathBuf::from(dir).join(format!("{index:02}.png")), png).unwrap();
        }
        // The last authoritative sample is still short of the target.
        if index == 43 {
            let tip = red_tip(&image);
            assert!(tip.0 < 436 && tip.1 <= 300, "{tip:?}");
        }
        if matches!(index, 7 | 25 | 41) {
            let mut restore = launcher(&rules);
            let mut session = restore.session.take().unwrap();
            snapshot::restore(&mut session, &snapshot::encode(s).unwrap()).unwrap();
            restore.install_session(session);
            loaded = restore;
        } else if index > 7 {
            loaded.tick_session();
        }
        if index >= 7 {
            assert!(appearance::paint(&loaded) == image, "reload frame {index}");
            assert!(
                snapshot::encode(loaded.session.as_ref().unwrap()).unwrap()
                    == snapshot::encode(s).unwrap(),
                "reload state {index}"
            );
        }
    }
    eprintln!("PITCH hit={hit:?} changed frames={}", differences.len());
    assert_eq!(hit, Some(44));
    assert_eq!(differences, (2..44).collect::<Vec<_>>());
}

fn red_tip(image: &[u8]) -> (usize, usize) {
    let width = SIZE.0 as usize;
    image
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] > 80 && p[0] / 2 > p[1] && p[0] / 2 > p[2])
        .map(|(i, _)| (i % width, i / width))
        .filter(|(x, _)| *x < 600)
        .max()
        .expect("red nose on the map")
}

#[test]
fn the_last_display_sample_puts_the_nose_at_the_impact_point() {
    let rules = SPAWNED.replace("Image=DART", "Image=BRIG").replace(
        "ParcelType=Parcel",
        "ParcelType=Parcel\nParcelPitchInitial=0\nParcelPitchFinal=1",
    );
    let mut app = launcher(&rules);
    let target = fire(&mut app, &rules);
    for _ in 0..21 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    let before = snapshot::encode(s).unwrap();
    s.present_motion(1.);
    let shot = &s.flight_layer().0[0];
    assert_eq!(shot.nose_fraction, 1.);
    assert!(shot.pitch < 0);
    let u = s.sim.units().iter().find(|u| u.id == target).unwrap();
    assert_eq!((u.x, u.y), shot.position);
    assert_eq!(u.hp, 400);
    let tip = red_tip(&appearance::paint(&app));
    eprintln!("NOSE {tip:?}");
    assert!(
        tip.0.abs_diff(436) <= 3 && tip.1.abs_diff(300) <= 3,
        "{tip:?}"
    );
    assert!(before == snapshot::encode(app.session.as_ref().unwrap()).unwrap());
}

#[test]
fn pitch_uses_visible_endpoints_and_fractional_launch_time() {
    let rules = SPAWNED.replace("Image=DART", "Image=BRIG").replace(
        "ParcelType=Parcel",
        "ParcelType=Parcel\nParcelPitchInitial=0\nParcelPitchFinal=1",
    );
    let mut app = launcher(&rules);
    let target = fire(&mut app, &rules);
    app.pending.push(Command::AssignOwner {
        id: target,
        owner: yr_sim::OWNER_ENEMY,
    });
    app.tick_session();
    assert!(app.session.as_ref().unwrap().flight_layer().0.is_empty());
    app.tick_session();
    let s = app.session.as_mut().unwrap();
    let start = s.flight_layer().0[0].pitch;
    s.present_motion(0.5);
    let middle = s.flight_layer().0[0].pitch;
    s.present_motion(1.);
    assert!(start < middle && middle < s.flight_layer().0[0].pitch);
    for _ in 0..6 {
        app.tick_session();
    }
    let s = app.session.as_mut().unwrap();
    let visible = &s.flight_layer().0[0];
    assert!(visible.pitch < 90 && visible.nose_fraction > 0.);
    s.sim.enable_exploration(vec![1; s.kinds.len()]);
    s.explored_terrain_fog = true;
    assert!(s.sight().target_position(target).is_none());
    let hidden = &s.flight_layer().0[0];
    assert_eq!(hidden.pitch, 90);
    assert_eq!(hidden.nose_fraction, 0.);
}
