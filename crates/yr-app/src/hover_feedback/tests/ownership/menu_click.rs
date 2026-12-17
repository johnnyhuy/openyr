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
    app.pointer_button(ElementState::Pressed, MouseButton::Left);
    app.pointer_moved((0., 0.));
    position(&mut app, Button::SinglePlayer);
    app.pointer_button(ElementState::Released, MouseButton::Left);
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

    app.menu.set(Page::Options);
    for _ in 0..6 {
        key(&mut app, KeyCode::Tab, ElementState::Pressed);
        key(&mut app, KeyCode::Tab, ElementState::Released);
    }
    let sound = Button::Slider(yr_app::menu::options::Slider::Sound);
    assert_eq!(app.menu.buttons()[app.menu.focus].0, sound);
    let volumes = app.menu.settings.volume;
    for (code, phase) in [(KeyCode::Enter, 20), (KeyCode::NumpadEnter, 21)] {
        app.front_phase = phase;
        key(&mut app, code, ElementState::Pressed);
        key(&mut app, code, ElementState::Released);
        assert_eq!(app.menu.page, Page::Options);
        assert_eq!(app.menu.buttons()[app.menu.focus].0, sound);
        assert_eq!(app.menu.settings.volume, volumes);
    }
    let slider_activation = app.menu.activation;
    for (code, expected) in [
        (KeyCode::ArrowLeft, volumes[1].saturating_sub(1)),
        (KeyCode::ArrowRight, volumes[1]),
    ] {
        key(&mut app, code, ElementState::Pressed);
        key(&mut app, code, ElementState::Released);
        assert_eq!(app.menu.settings.volume[1], expected);
    }
    app.menu.set(Page::Main);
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
    assert!(slider_activation.is_none());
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
    println!("Mouse and keyboard buttons each queued ButtonPress. Enter and keypad Enter on the focused Sound slider left volume unchanged and queued no cue. A missing setting selected MenuClick. Empty and unavailable events stayed silent.");
}

fn write_soundtrack(install: &std::path::Path, warm_frames: usize, cool_frames: usize) {
    use yr_formats::audio::{encode_wav, Pcm};
    std::fs::write(
        install.join("THEMEMD.INI"),
        b"[Themes]\n0=Intro\n1=Loading\n2=Missing\n3=Amber\n4=Hidden\n5=Broken\n6=Blue\n[Intro]\nSound=Special\n[Loading]\nSound=Special\n[Missing]\nSound=Missing\n[Amber]\nSound=Warm\n[Hidden]\nSound=Special\nNormal=no\n[Broken]\nSound=Broken\n[Blue]\nSound=Cool\n",
    )
    .unwrap();
    for (name, sample, frames) in [
        ("Warm", 6000, warm_frames),
        ("Cool", -6000, cool_frames),
        ("Special", 14000, 128),
    ] {
        let bytes = encode_wav(&Pcm {
            sample_rate: 44100,
            channels: 1,
            samples: vec![sample; frames],
        })
        .unwrap();
        std::fs::write(install.join(format!("{name}.wav")), bytes).unwrap();
    }
    std::fs::write(install.join("Broken.wav"), b"RIFFbad").unwrap();
}

#[test]
fn skirmish_controls_cycle_playable_themes_without_advancing_the_match() {
    use crate::menu_flow::Scratch;
    use yr_app::audio::AudioScene;
    use yr_formats::audio::decode_wav;

    let scratch = Scratch::new();
    let install = &scratch.0;
    let out = install.join("capture");
    std::fs::create_dir(&out).unwrap();
    write_soundtrack(install, 4096, 4096);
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
    let speed = app.session.as_ref().unwrap().match_config.speed;
    let frames_per_tick = 44100 / speed.ticks_per_second() as usize;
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
    for _ in 0..2 {
        app.audio
            .as_mut()
            .unwrap()
            .update(app.session.as_ref().unwrap(), &[]);
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(log.lines().count(), 2);
    let pcm = decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
    assert_eq!(pcm.samples.len(), frames_per_tick * 2 * 2);
    assert!(pcm.samples.iter().all(|&sample| sample > 0));
    std::fs::remove_file(install.join("Warm.wav")).unwrap();
    app.set_match_audio(Some(capture(&app)));
    assert!(app.menu.music_track.is_none());
    assert!(app
        .menu
        .buttons()
        .iter()
        .all(|&(button, _)| button != Button::NextTrack));
    app.audio
        .as_mut()
        .unwrap()
        .update(app.session.as_ref().unwrap(), &[]);
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(log.lines().count(), 1);
    let pcm = decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
    assert_eq!(pcm.samples.len(), frames_per_tick * 2);
    assert!(pcm.samples.iter().all(|&sample| sample == 0));
    println!("A single playable song keeps looping and an empty playlist hides Next track.");
}

#[test]
fn skirmish_music_advances_at_track_end_without_advancing_the_match() {
    use crate::menu_flow::Scratch;
    use yr_app::audio::AudioScene;
    use yr_formats::audio::decode_wav;

    let scratch = Scratch::new();
    let out = scratch.0.join("capture");
    std::fs::create_dir(&out).unwrap();
    let (mut app, _, _) = scene((800, 600));
    // Use a tick divisible into two equal quarters and one half.
    app.session.as_mut().unwrap().match_config.speed = yr_app::match_config::GameSpeed::Normal;
    let frames_per_tick = 44100 / yr_app::session::TICKS_PER_SEC as usize;
    let warm_frames = frames_per_tick / 4;
    let cool_frames = frames_per_tick / 2;
    write_soundtrack(&scratch.0, warm_frames, cool_frames);
    let session = app.session.as_ref().unwrap();
    let tick = session.sim.tick();
    let before = yr_app::snapshot::encode(session).unwrap();
    app.set_match_audio(Some(
        AudioScene::capture(
            scratch.0.to_str().unwrap(),
            "",
            session,
            out.to_str().unwrap(),
        )
        .unwrap(),
    ));
    app.open_menu(Page::Pause);
    position(&mut app, Button::Controls);
    click(&mut app);
    assert_eq!(app.menu.page, Page::Controls);
    assert_eq!(app.menu.music_track.as_deref(), Some("Amber"));
    assert!(!app.advance_clock(Instant::now() + Duration::from_secs(2)));
    app.audio
        .as_mut()
        .unwrap()
        .update(app.session.as_ref().unwrap(), &[]);
    app.poll_match_music();
    // Warm, Cool and Warm end in one render tick. Cool is queued at the
    // boundary so Controls already shows it before its first output frame.
    assert_eq!(app.menu.music_track.as_deref(), Some("Blue"));
    app.audio.take().unwrap().finish().unwrap();

    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    assert_eq!(
        log,
        format!(
            "tick\tbus\tevent\tsample\n{tick}\tMusic\tTheme\tWarm\n{tick}\tMusic\tTheme\tCool\n{tick}\tMusic\tTheme\tWarm\n{tick}\tMusic\tTheme\tCool\n"
        )
    );
    let pcm = decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
    assert_eq!((pcm.sample_rate, pcm.channels), (44100, 2));
    assert_eq!(pcm.samples.len(), frames_per_tick * 2);
    let (warm, rest) = pcm.samples.split_at(warm_frames * 2);
    let (cool, wrap) = rest.split_at(cool_frames * 2);
    assert!(warm.iter().chain(wrap).all(|&sample| sample > 0));
    assert!(cool.iter().all(|&sample| sample < 0));
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        before
    );
    println!("{log}Warm, Cool and Warm played for {warm_frames}, {cool_frames} and {warm_frames} frames without gaps. Controls shows Blue and the match bytes are unchanged.");
    if let Some(proof) = std::env::var_os("OPENYR_THEME_ADVANCE_PROOF").map(PathBuf::from) {
        std::fs::create_dir_all(&proof).unwrap();
        let mut frame = vec![0; 800 * 600 * 4];
        app.compose(&mut frame, 800, 600);
        std::fs::write(
            proof.join("controls-after-advance.png"),
            yr_render::png::encode_rgba(800, 600, &frame),
        )
        .unwrap();
        for file in ["audio.wav", "audio-cues.tsv"] {
            std::fs::copy(out.join(file), proof.join(file)).unwrap();
        }
    }
}
