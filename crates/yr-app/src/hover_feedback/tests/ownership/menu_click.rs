use super::*;
use yr_app::menu::{Button, Layout};

fn position(app: &mut App, button: Button) {
    let index = app
        .menu
        .buttons()
        .iter()
        .position(|&(id, _)| id == button)
        .unwrap();
    let l = Layout::for_state(&app.menu, 800, 600);
    let (x, y, _, _) = l.button(index, button);
    app.pointer_moved((
        l.origin.0 + f64::from(x + 10) * l.scale,
        l.origin.1 + f64::from(y + 10) * l.scale,
    ));
}
#[test]
fn menu_click_audio_follows_accepted_native_mouse_keyboard_and_mute_routing() {
    let dir = std::env::temp_dir().join(format!(
        "openyr-menu-click-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let out = dir.join("capture");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(
        dir.join("RULESMD.INI"),
        b"[AudioVisual]\nGUIMainButtonSound=ButtonPress\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("SOUNDMD.INI"),
        b"[MenuClick]\nSounds=click\n[ButtonPress]\nSounds=press\nVolume=60\n",
    )
    .unwrap();
    let wave = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: (0..2048)
            .map(|i| if i % 32 < 16 { 8000 } else { -8000 })
            .collect(),
    })
    .unwrap();
    std::fs::write(dir.join("press.wav"), wave).unwrap();
    let silent = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![0; 64],
    })
    .unwrap();
    std::fs::write(dir.join("click.wav"), silent).unwrap();
    let (mut app, _, _) = scene((800, 600));
    app.menu.front = true;
    app.menu.set(Page::Main);
    app.audio = Some(
        yr_app::audio::AudioScene::capture(
            dir.to_str().unwrap(),
            "",
            app.session.as_ref().unwrap(),
            out.to_str().unwrap(),
        )
        .unwrap(),
    );
    let before = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Enter),
        ElementState::Pressed,
        None,
        false,
        true,
    );
    assert_eq!(
        app.menu.page,
        Page::Main,
        "synthetic synchronization is not an activation"
    );
    position(&mut app, Button::Internet);
    click(&mut app);
    assert_eq!(app.menu.page, Page::Main);
    position(&mut app, Button::SinglePlayer);
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.pointer_moved((0., 0.));
    app.pointer_button(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Main);
    position(&mut app, Button::SinglePlayer);
    click(&mut app);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    app.menu.focus = app
        .menu
        .buttons()
        .iter()
        .position(|&(id, _)| id == Button::MainMenu)
        .unwrap();
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Enter),
        ElementState::Pressed,
        None,
        false,
        false,
    );
    assert_eq!(app.menu.page, Page::Main);
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Enter),
        ElementState::Pressed,
        None,
        true,
        false,
    );
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Enter),
        ElementState::Released,
        None,
        false,
        false,
    );
    app.menu.muted = true;
    position(&mut app, Button::SinglePlayer);
    click(&mut app);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    let mut audio = app.audio.take().unwrap();
    audio.update(app.session.as_ref().unwrap(), &[]);
    audio.finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log.lines()
            .skip(1)
            .map(|line| line.split_once('\t').unwrap().1)
            .collect::<Vec<_>>(),
        ["Effect\tButtonPress\tpress"; 2],
        "{log}"
    );
    let pcm =
        yr_formats::audio::decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
    assert!(pcm.samples.iter().any(|s| *s != 0));
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        before
    );
    app.menu.muted = false;
    app.menu.focus = app
        .menu
        .buttons()
        .iter()
        .position(|&(id, _)| id == Button::MainMenu)
        .unwrap();
    key(&mut app, KeyCode::Enter, ElementState::Pressed);
    assert_eq!(app.menu.page, Page::Main, "missing output remains usable");
    let fallback = dir.join("fallback");
    std::fs::create_dir(&fallback).unwrap();
    for (rules, expected) in [
        ("[AudioVisual]", Some("MenuClick\tclick")),
        ("[AudioVisual]\nGUIMainButtonSound=", None),
        ("[AudioVisual]\nGUIMainButtonSound=Unavailable", None),
    ] {
        std::fs::write(dir.join("RULESMD.INI"), rules).unwrap();
        let mut scene = yr_app::audio::AudioScene::capture(
            dir.to_str().unwrap(),
            "",
            app.session.as_ref().unwrap(),
            fallback.to_str().unwrap(),
        )
        .unwrap();
        scene.menu_click(10);
        scene.finish().unwrap();
        let log = std::fs::read_to_string(fallback.join("audio-cues.tsv")).unwrap();
        let cues: Vec<_> = log.lines().skip(1).collect();
        assert_eq!(
            cues,
            expected.map(|cue| format!("10\tEffect\t{cue}")).as_slice(),
            "{rules}"
        );
    }
    std::fs::remove_file(dir.join("SOUNDMD.INI")).unwrap();
    std::fs::remove_file(dir.join("RULESMD.INI")).unwrap();
    let missing = dir.join("missing");
    std::fs::create_dir(&missing).unwrap();
    app.audio = Some(
        yr_app::audio::AudioScene::capture(
            dir.to_str().unwrap(),
            "",
            app.session.as_ref().unwrap(),
            missing.to_str().unwrap(),
        )
        .unwrap(),
    );
    position(&mut app, Button::SinglePlayer);
    click(&mut app);
    assert_eq!(
        app.menu.page,
        Page::SinglePlayer,
        "missing optional event stays usable"
    );
    app.audio.take().unwrap().finish().unwrap();
    assert_eq!(
        std::fs::read_to_string(missing.join("audio-cues.tsv"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    if let Some(path) = std::env::var_os("OPENYR_MENU_CLICK_PROOF") {
        let path = PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        for name in ["audio.wav", "audio-cues.tsv"] {
            std::fs::copy(out.join(name), path.join(name)).unwrap();
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    println!("Mouse and keyboard each played ButtonPress (press.wav). A missing setting played MenuClick. Empty and unavailable events stayed silent.");
}

#[test]
fn skirmish_controls_cycle_playable_themes_without_advancing_the_match() {
    use crate::menu_flow::Scratch;
    use yr_app::audio::AudioScene;
    use yr_formats::audio::{decode_wav, encode_wav, Pcm};

    let scratch = Scratch::new();
    let install = &scratch.0;
    let out = install.join("capture");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(
        install.join("THEMEMD.INI"),
        b"[Themes]\n0=Intro\n1=Loading\n2=Missing\n3=Amber\n4=Hidden\n5=Broken\n6=Blue\n[Intro]\nSound=Special\n[Loading]\nSound=Special\n[Missing]\nSound=Missing\n[Amber]\nSound=Warm\n[Hidden]\nSound=Special\nNormal=no\n[Broken]\nSound=Broken\n[Blue]\nSound=Cool\n",
    )
    .unwrap();
    for (name, sample) in [("Warm", 6000), ("Cool", -6000), ("Special", 14000)] {
        let bytes = encode_wav(&Pcm {
            sample_rate: 44100,
            channels: 1,
            samples: vec![sample; 128],
        })
        .unwrap();
        std::fs::write(install.join(format!("{name}.wav")), bytes).unwrap();
    }
    std::fs::write(install.join("Broken.wav"), b"RIFFbad").unwrap();
    let (mut app, _, _) = scene((800, 600));
    let capture = |app: &App| {
        AudioScene::capture(
            install.to_str().unwrap(),
            "",
            app.session.as_ref().unwrap(),
            out.to_str().unwrap(),
        )
        .unwrap()
    };
    app.set_match_audio(Some(capture(&app)));
    let before = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.open_menu(Page::Pause);
    position(&mut app, Button::Controls);
    click(&mut app);
    assert_eq!(app.menu.page, Page::Controls);

    let proof = std::env::var_os("OPENYR_SOUNDTRACK_PROOF").map(PathBuf::from);
    for (index, track) in ["Amber", "Blue", "Amber"].into_iter().enumerate() {
        assert_eq!(app.menu.music_track.as_deref(), Some(track));
        if let Some(proof) = &proof {
            std::fs::create_dir_all(proof).unwrap();
            let mut frame = vec![0; 800 * 600 * 4];
            app.compose(&mut frame, 800, 600);
            std::fs::write(
                proof.join(format!("{index}-{track}.png")),
                yr_render::png::encode_rgba(800, 600, &frame),
            )
            .unwrap();
        }
        assert!(!app.advance_clock(Instant::now() + Duration::from_secs(2)));
        app.audio
            .as_mut()
            .unwrap()
            .update(app.session.as_ref().unwrap(), &[]);
        if index < 2 {
            position(&mut app, Button::NextTrack);
            click(&mut app);
            assert_eq!(app.menu.page, Page::Controls);
        }
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let cues: Vec<_> = log
        .lines()
        .skip(1)
        .map(|line| line.split_once('\t').unwrap().1)
        .collect();
    assert_eq!(
        cues,
        [
            "Music\tTheme\tWarm",
            "Music\tTheme\tCool",
            "Music\tTheme\tWarm"
        ]
    );
    let pcm = decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
    let frames_per_tick = 44100 / yr_app::session::TICKS_PER_SEC as usize;
    assert_eq!(pcm.samples.len(), frames_per_tick * 2 * 3);
    for (block, sign) in pcm
        .samples
        .chunks_exact(frames_per_tick * 2)
        .zip([1, -1, 1])
    {
        assert!(block.iter().all(|&sample| sample.signum() == sign));
    }
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        before
    );
    println!("{log}Three shared-mixer captures have the expected PCM signs and exact match bytes.");
    if let Some(proof) = proof {
        for file in ["audio.wav", "audio-cues.tsv"] {
            std::fs::copy(out.join(file), proof.join(file)).unwrap();
        }
    }

    // Removing the alternate leaves the only song playing. Removing both
    // hides theme selection on the next match.
    std::fs::remove_file(install.join("Cool.wav")).unwrap();
    app.set_match_audio(Some(capture(&app)));
    position(&mut app, Button::NextTrack);
    click(&mut app);
    assert_eq!(app.menu.music_track.as_deref(), Some("Amber"));
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(log.lines().count(), 2);
    std::fs::remove_file(install.join("Warm.wav")).unwrap();
    app.set_match_audio(Some(capture(&app)));
    assert!(app.menu.music_track.is_none());
    assert!(app
        .menu
        .buttons()
        .iter()
        .all(|&(button, _)| button != Button::NextTrack));
    println!("A single playable song keeps looping and an empty playlist hides Next track.");
}
