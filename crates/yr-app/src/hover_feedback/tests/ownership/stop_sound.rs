use super::*;
use std::path::Path;

fn check_stop_sound(
    mut app: App,
    install: &Path,
    map: &str,
    out: &Path,
    expected: Option<(&str, &str)>,
) {
    let session = app.session.as_ref().unwrap();
    let group = app.selected.clone();
    assert_eq!(group.len(), 2);
    app.audio = Some(
        yr_app::audio::AudioScene::capture(
            install.to_str().unwrap(),
            map,
            session,
            out.to_str().unwrap(),
        )
        .unwrap(),
    );

    app.selected.clear();
    press_key(&mut app, KeyCode::KeyS);
    assert!(app.pending.is_empty());

    app.tick_session();
    let tick = app.session.as_ref().unwrap().sim.tick();
    app.selected = group;
    key(&mut app, KeyCode::KeyS, ElementState::Pressed);
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::KeyS),
        ElementState::Pressed,
        None,
        true,
        false,
    );
    assert_eq!(app.pending.len(), 2);
    key(&mut app, KeyCode::KeyS, ElementState::Released);
    app.tick_session();
    app.menu.muted = true;
    press_key(&mut app, KeyCode::KeyS);
    assert_eq!(app.pending.len(), 2);
    assert!(app
        .pending
        .iter()
        .all(|c| matches!(c, Command::Stop { id } if app.selected.contains(id))));

    for _ in 0..15 {
        app.tick_session();
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let effects: Vec<_> = log
        .lines()
        .filter(|line| {
            matches!(
                line.split('\t').nth(2),
                Some("CommandBar" | "CustomStop" | "DefaultStop")
            )
        })
        .collect();
    let expected: Vec<_> = expected
        .into_iter()
        .map(|(event, sample)| format!("{tick}\tEffect\t{event}\t{sample}"))
        .collect();
    assert_eq!(effects, expected);
    println!("Stop orders at tick {tick}, submitted effects {effects:?}");
}

#[test]
fn stop_key_uses_the_map_sound_once_per_group() {
    let dir = PreferenceDirectory::new();
    let out = dir.0.join("capture");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(
        dir.0.join("RULESMD.INI"),
        b"[AudioVisual]\nStopSound=DefaultStop\n",
    )
    .unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        b"[DefaultStop]\nSounds=tone\n[CustomStop]\nSounds=tone\n",
    )
    .unwrap();
    let wav = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![16000; 10],
    })
    .unwrap();
    std::fs::write(dir.0.join("tone.wav"), wav).unwrap();
    for (name, expected) in [("CustomStop", Some(("CustomStop", "tone"))), ("", None)] {
        std::fs::write(
            dir.0.join("override.map"),
            format!("[AudioVisual]\nStopSound={name}\n"),
        )
        .unwrap();
        check_stop_sound(radar_order_scene(), &dir.0, "override.map", &out, expected);
        let wav = std::fs::read(out.join("audio.wav")).unwrap();
        let pcm = yr_formats::audio::decode_wav(&wav).unwrap();
        assert_eq!(pcm.samples.iter().any(|&s| s != 0), expected.is_some());
    }
}

#[test]
fn retail_stop_key_plays_command_bar_for_the_group() {
    let Some(install) = retail_directory() else {
        return;
    };
    let scratch = PreferenceDirectory::new();
    let out = if let Some(parent) = std::env::var_os("OPENYR_ORDER_PROOF") {
        std::fs::create_dir_all(&parent).unwrap();
        let path = PathBuf::from(parent).join("stop-sound");
        std::fs::create_dir(&path).unwrap();
        path
    } else {
        scratch.0.clone()
    };
    let mut app = new_app(install.to_string_lossy().into(), "EB1.MMX".into(), 1);
    let session = app.load_session().unwrap();
    app.selected = session
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == yr_sim::OWNER_PLAYER)
        .take(2)
        .map(|u| u.id)
        .collect();
    app.session = Some(session);
    check_stop_sound(
        app,
        &install,
        "EB1.MMX",
        &out,
        Some(("CommandBar", "ucommand")),
    );
}
