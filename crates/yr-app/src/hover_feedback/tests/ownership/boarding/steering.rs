use super::*;
use std::fs;

#[test]
fn steering_survives_stop_without_a_second_engine_start() {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank()));
    let mut session = fixture("1");
    session.sim.set_field_timing(vec![5; session.kinds.len()]);
    session.match_config.speed = yr_app::match_config::GameSpeed::Normal;
    let dir = PreferenceDirectory::new();
    let host = garrison::spawn(&mut session, "MTNK", 18, 16, Loco::Track);
    session.step(&[Command::SetMapUnitFacing {
        id: host,
        facing: 224,
    }]);
    app.audio = Some(garrison::record_with_rules(
        &session,
        &dir,
        "[MTNK]\nVoiceMove=Walk\nMoveSound=Motor\n",
    ));
    app.session = Some(session);
    check_turn(&mut app, host, (18, 16), &dir.0, "Motor", false);
    if let Some(path) = std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").map(PathBuf::from) {
        for file in ["audio.wav", "audio-cues.tsv"] {
            fs::copy(dir.0.join(file), path.join(format!("turn-{file}"))).unwrap();
        }
    }
}

#[test]
fn retail_steering_survives_stop_without_a_second_engine_start() {
    let Some(install) = retail_directory() else {
        return;
    };
    let root = install.to_str().unwrap();
    let map = "XMP29U2.MAP";
    let mut app = new_app(root.into(), map.into(), 1);
    app.frame_size = SIZE;
    let mut session = mobile_opening::match_on_map(root, map, Country::Russia, 10);
    let cell = clear_boarding_area(&session);
    let host = garrison::spawn(&mut session, "HTK", cell.0, cell.1, Loco::Track);
    session.step(&[Command::SetMapUnitFacing {
        id: host,
        facing: 224,
    }]);
    let temp = PreferenceDirectory::new();
    let proof = std::env::var_os("OPENYR_STEERING_PRIVATE").map(PathBuf::from);
    let out = proof.as_ref().unwrap_or(&temp.0);
    if proof.is_some() {
        fs::create_dir_all(out).unwrap();
        app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
        app.sprites = load_sprites(root, map);
        app.boundary_masks = yr_render::load_boundary_masks(root);
    }
    app.audio = Some(
        yr_app::audio::AudioScene::capture(root, map, &session, out.to_str().unwrap()).unwrap(),
    );
    app.session = Some(session);
    check_turn(&mut app, host, cell, out, "FlakTrackMoveStart", true);
}

fn check_turn(
    app: &mut App,
    host: u32,
    (x, y): (i32, i32),
    out: &std::path::Path,
    motor: &str,
    retail: bool,
) {
    app.audio.as_mut().unwrap().set_volumes([0, 10, 0]);
    app.selected = [host].into();
    if app.map.is_some() {
        point_at(app, host, SIZE);
        app.pointer.inside = false;
    }
    let start = app.session.as_ref().unwrap().sim.tick();
    let private = retail && app.map.is_some();
    for step in 0..if private { 180 } else { 52 } {
        if step == 6 {
            app.pending.push(Command::Move {
                id: host,
                x: Fix::from_int(x + 2),
                y: Fix::from_int(y + 2),
            });
        }
        if step == 14 {
            press_key(app, KeyCode::KeyS);
            assert_eq!(app.pending, [Command::Stop { id: host }]);
        }
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == host).unwrap();
        assert_eq!((u.x, u.y), (Fix::from_int(x), Fix::from_int(y)));
        // New matches turn the tracked hull at the measured ROT 5 rate.
        // Direct field-timing fixtures keep the earlier four units a tick.
        let rate = if retail { 5 } else { 4 };
        let turned = (rate * (step - 6i32).clamp(0, 32)).min(128);
        let expected = (224 + turned) as u8;
        assert_eq!(u.facing, expected, "step {step}");
        assert_eq!(u.target.is_some(), (7..=14).contains(&step));
        if private {
            if matches!(step, 12 | 15 | 24 | 38) {
                snapshot::save(s, &out.join(format!("step-{step}.oyrsave"))).unwrap();
            }
            let (w, h) = SIZE;
            let mut rgba = vec![0; (w * h * 4) as usize];
            app.compose(&mut rgba, w, h);
            fs::write(
                out.join(format!("step-{step:03}.png")),
                yr_render::png::encode_rgba(w, h, &rgba),
            )
            .unwrap();
        } else if !retail {
            capture(app, &format!("turn-{step:02}"));
        }
        app.tick_session();
    }
    app.audio.take().unwrap().finish().unwrap();
    let cues = fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        cues.matches(&format!("\tEffect\t{motor}\t")).count(),
        1,
        "{cues}"
    );
    assert!(
        cues.contains(&format!("{}\tEffect\t{motor}\t", start + 7)),
        "{cues}"
    );
    println!(
        "{motor} order {}, start {}, stop {}, final heading {} at {}",
        start + 6,
        start + 7,
        start + 14,
        96,
        start + 38
    );
}
