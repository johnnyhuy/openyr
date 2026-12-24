use super::*;
use crate::menu_flow::{LoadJob, Prepared};
use yr_app::menu::Intent;

fn prepared(fresh: Session, path: Option<PathBuf>) -> Prepared {
    Prepared::Match {
        session: Box::new(fresh),
        map: yr_render::RenderedMap {
            width: 1600,
            height: 1200,
            rgba: Vec::new(),
            origin_x: -600,
            origin_y: -200,
            scale: 1,
            terrain_coverage: None,
            lighting: None,
            summary: "Authored save-target canvas".into(),
        },
        map_name: "NEW.MAP".into(),
        save_path: path,
        boundary_masks: None,
        sprites: None,
        audio: Ok(None),
    }
}

fn queued(app: &mut App, back: Page) -> std::sync::mpsc::Sender<Result<Prepared, String>> {
    let (job, sender, _) = LoadJob::channel(back);
    app.load_job = Some(job);
    app.open_menu(Page::Loading);
    sender
}

fn complete(app: &mut App, result: Result<Prepared, String>) {
    queued(app, Page::Skirmish).send(result).ok().unwrap();
    app.poll_menu_load();
}

#[test]
fn sound_history_follows_quicksaves_and_named_saves_between_ticks() {
    use yr_app::{audio::AudioScene, snapshot};
    use yr_formats::audio::{encode_wav, Pcm};
    let dir = PreferenceDirectory::new();
    let root = dir.0.to_str().unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        "[MenuClick]\nSounds=one two three\n",
    )
    .unwrap();
    for sample in ["one", "two", "three"] {
        let bytes = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![200; 24],
        })
        .unwrap();
        std::fs::write(dir.0.join(format!("{sample}.WAV")), bytes).unwrap();
    }
    let (mut app, _, _) = scene((640, 480));
    let session = app.session.as_ref().unwrap();
    let tick = session.sim.tick();
    let before = snapshot::encode(session).unwrap();
    let quick = dir.0.join("quicksave.oyrsave");
    app.save_path = quick.clone();
    app.audio = Some(AudioScene::capture(root, "", session, root).unwrap());
    app.audio.as_mut().unwrap().menu_click(tick);
    press_key(&mut app, KeyCode::F5);
    app.audio.as_mut().unwrap().menu_click(tick);
    app.open_menu(Page::Save);
    app.menu.name = "Named".into();
    app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
    app.audio.take().unwrap().finish().unwrap();
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        before
    );

    for (save, next) in [(quick, "two"), (dir.0.join("Named.oyrsave"), "three")] {
        let mut restored = scene((640, 480)).0.session.take().unwrap();
        let bytes = std::fs::read(save).unwrap();
        snapshot::restore(&mut restored, &bytes).unwrap();
        assert_eq!(snapshot::encode(&restored).unwrap(), bytes);
        let mut audio = AudioScene::capture(root, "", &restored, root).unwrap();
        audio.menu_click(tick);
        audio.finish().unwrap();
        let log = std::fs::read_to_string(dir.0.join("audio-cues.tsv")).unwrap();
        assert_eq!(log.lines().count(), 2);
        assert!(log.ends_with(&format!("\tMenuClick\t{next}\n")), "{log}");
    }
}

#[cfg(unix)]
#[test]
fn named_save_requires_a_free_path_or_overwrite_confirmation() {
    let (mut app, _, _) = scene((640, 480));
    let directory = PreferenceDirectory::new();
    let quick = directory.0.join("quicksave.oyrsave");
    let named = directory.0.join("Checkpoint.oyrsave");
    let missing = directory.0.join("missing");
    std::fs::write(&quick, b"keep quicksave").unwrap();
    std::os::unix::fs::symlink(&missing, &named).unwrap();
    app.save_path = quick.clone();
    app.open_menu(Page::Save);
    app.menu.name = "Checkpoint".into();

    app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
    assert_eq!(std::fs::read_link(&named).unwrap(), missing);
    assert!(!missing.exists());
    assert_eq!(app.save_path, quick);
    assert_eq!(std::fs::read(&quick).unwrap(), b"keep quicksave");
    assert!(matches!(
        app.menu.page,
        Page::Message { ref text, .. } if text.contains("\"Checkpoint.oyrsave\" is already in use")
    ));
    let _ = compose_proof(&mut app, "named-save-occupied");
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Save);
    assert_eq!(app.menu.name, "Checkpoint");

    std::fs::remove_file(&named).unwrap();
    std::fs::write(&named, b"keep until confirmed").unwrap();
    app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Save(named.clone())));
    assert_eq!(std::fs::read(&named).unwrap(), b"keep until confirmed");
    let _ = compose_proof(&mut app, "named-save-confirmation");
    let effect = app.menu.activate(yr_app::menu::Button::Accept);
    app.apply_menu_effect(effect);
    let expected = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    assert_eq!(std::fs::read(&named).unwrap(), expected);
    assert_eq!(app.save_path, named);

    app.open_menu(Page::Save);
    app.menu.name = "New checkpoint".into();
    app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
    assert_eq!(app.save_path, directory.0.join("New checkpoint.oyrsave"));
    assert_eq!(std::fs::read(&app.save_path).unwrap(), expected);
    assert_eq!(std::fs::read(&quick).unwrap(), b"keep quicksave");
    assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 3);
    println!("An occupied name preserves the link and quicksave. An ordinary file requires confirmation, and a free name publishes the complete snapshot.");
}

#[test]
fn new_match_save_target_preserves_named_file_and_writes_fresh_quicksave() {
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (mut app, _, _) = scene(size);
        let directory = PreferenceDirectory::new();
        let named = directory.0.join("Earlier campaign.oyrsave");
        let quick = directory.0.join("quicksave.oyrsave");
        yr_app::snapshot::save(app.session.as_ref().unwrap(), &named).unwrap();
        let original = std::fs::read(&named).unwrap();
        std::fs::write(&quick, b"previous quicksave fixture").unwrap();
        app.save_path = named.clone();
        let capture = size == (640, 480);
        if capture {
            proof(&mut app, "00-earlier-named-match", &named, &original);
        }
        app.apply_menu_effect(yr_app::menu::Effect::MainMenu);
        assert!(app.session.is_none() && app.menu.front);
        assert_eq!(
            app.save_path, named,
            "returning to Main alone keeps the target"
        );
        let fresh = session();
        let saved = yr_app::snapshot::encode(&fresh).unwrap();
        assert_ne!(saved, original);
        // Exercise the ordinary commit handler with a controlled worker result.
        // No retail loader or save reconstruction is claimed by this fixture.
        complete(&mut app, Ok(prepared(fresh, None)));
        assert_eq!(app.menu.page, Page::Closed);
        assert!(!app.menu.front);
        assert_eq!(app.save_path, quick);
        assert_eq!(std::fs::read(&named).unwrap(), original);
        assert_eq!(
            std::fs::read(&quick).unwrap(),
            b"previous quicksave fixture"
        );
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        if capture {
            proof(&mut app, "01-fresh-match-committed", &named, &original);
        }
        press_key(&mut app, KeyCode::F5);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        assert_eq!(std::fs::read(&named).unwrap(), original);
        assert_eq!(std::fs::read(&quick).unwrap(), saved);
        assert_eq!(app.save_path, quick);
        if capture {
            proof(&mut app, "02-f5-fresh-save", &named, &original);
        }
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Pause);
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Closed);
        press_key(&mut app, KeyCode::F9);
        assert_eq!(app.menu.page, Page::Confirm(Intent::QuickLoad(quick)));
        if capture {
            proof(&mut app, "03-f9-quicksave-target", &named, &original);
        }
        press_key(&mut app, KeyCode::Escape);
        assert_eq!(app.menu.page, Page::Closed);
        assert_eq!(std::fs::read(&named).unwrap(), original);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        assert!(app.pending.is_empty());
    }
    println!("Three layouts: successful fresh front commit selects the current folder's quicksave; real F5 preserves the earlier named file and writes exact fresh bytes; real F9 confirms only quicksave.");
}

#[test]
fn new_match_save_target_keeps_loaded_and_in_match_restart_policies() {
    for front in [false, true] {
        let (mut app, _, _) = scene((640, 480));
        let directory = PreferenceDirectory::new();
        let named = directory.0.join("Restored checkpoint.oyrsave");
        let restore = session();
        let bytes = yr_app::snapshot::encode(&restore).unwrap();
        std::fs::write(&named, &bytes).unwrap();
        app.save_path = directory.0.join("quicksave.oyrsave");
        app.menu.front = front;
        complete(&mut app, Ok(prepared(restore, Some(named.clone()))));
        assert_eq!(
            app.save_path, named,
            "saved-result commits choose the supplied slot"
        );
        assert_eq!(std::fs::read(&named).unwrap(), bytes);
        assert!(!app.menu.front);
        let restarted = session();
        let restarted_bytes = yr_app::snapshot::encode(&restarted).unwrap();
        complete(&mut app, Ok(prepared(restarted, None)));
        assert_eq!(
            app.save_path, named,
            "in-match restart keeps its active target"
        );
        assert_eq!(
            std::fs::read(&named).unwrap(),
            bytes,
            "commit does not save implicitly"
        );
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            restarted_bytes
        );
        press_key(&mut app, KeyCode::F9);
        assert_eq!(app.menu.page, Page::Confirm(Intent::QuickLoad(named)));
    }
    println!("Front/in-match controlled saved-result commits still choose the named target; in-match restart retains it and does not write files.");
}

#[test]
fn new_match_save_target_waits_for_success_not_preview_failure_or_cancellation() {
    let (mut app, _, _) = scene((640, 480));
    let directory = PreferenceDirectory::new();
    let named = directory.0.join("Protected.oyrsave");
    yr_app::snapshot::save(app.session.as_ref().unwrap(), &named).unwrap();
    let original = std::fs::read(&named).unwrap();
    app.save_path = named.clone();
    app.apply_menu_effect(yr_app::menu::Effect::MainMenu);
    assert_eq!(app.save_path, named);
    complete(
        &mut app,
        Ok(Prepared::Preview(yr_app::frontend::Preview {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 255],
            authored: false,
            setup: Default::default(),
            starts: [None; 8],
            free_for_all_starts: [false; 8],
            map_rect: (0, 0, 1, 1),
            local_rect: (0, 0, 1, 1),
            generated_start_pixels: [None; 8],
        })),
    );
    assert_eq!(app.menu.page, Page::Skirmish);
    assert_eq!(app.save_path, named);
    complete(&mut app, Err("controlled preparation failure".into()));
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(app.save_path, named);
    let sender = queued(&mut app, Page::Skirmish);
    app.apply_menu_effect(yr_app::menu::Effect::CancelLoad);
    sender.send(Ok(prepared(session(), None))).ok().unwrap();
    app.poll_menu_load();
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.session.is_none() && app.menu.front);
    assert_eq!(app.save_path, named);
    assert_eq!(std::fs::read(&named).unwrap(), original);
    assert!(!directory.0.join("quicksave.oyrsave").exists());
    assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 1);
    println!("Returning to Main, preview success, preparation failure and late cancelled match success preserve target and named-file bytes; no quicksave is created.");
}

fn compose_proof(app: &mut App, name: &str) -> Option<PathBuf> {
    let directory = PathBuf::from(std::env::var_os("OPENYR_NEW_MATCH_SAVE_PROOF")?);
    std::fs::create_dir_all(&directory).unwrap();
    if app.map.as_ref().is_some_and(|m| m.rgba.is_empty()) {
        app.map.as_mut().unwrap().rgba = [30, 40, 30, 255]
            .into_iter()
            .cycle()
            .take(1600 * 1200 * 4)
            .collect();
    }
    let mut frame = vec![0; 640 * 480 * 4];
    app.compose(&mut frame, 640, 480);
    std::fs::write(
        directory.join(format!("{name}.png")),
        yr_render::png::encode_rgba(640, 480, &frame),
    )
    .unwrap();
    Some(directory)
}

fn proof(app: &mut App, name: &str, named: &std::path::Path, original: &[u8]) {
    let Some(directory) = compose_proof(app, name) else {
        return;
    };
    let session = app.session.as_ref().unwrap();
    let preserved = std::fs::read(named).unwrap() == original;
    assert!(preserved);
    std::fs::write(directory.join(format!("{name}.json")), serde_json::to_vec_pretty(&serde_json::json!({
        "page":format!("{:?}", app.menu.page), "target":app.save_path.file_name().unwrap().to_string_lossy(),
        "named_file_preserved":preserved, "named_bytes":original.len(),
        "tick":session.sim.tick(), "sim_hash":format!("{:016x}", session.sim.state_hash()),
        "snapshot_bytes":yr_app::snapshot::encode(session).unwrap().len(),
        "retail_art":false, "controlled_worker_result":true,
    })).unwrap()).unwrap();
}
