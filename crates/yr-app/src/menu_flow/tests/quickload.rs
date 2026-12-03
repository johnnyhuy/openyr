use super::*;

fn press_key(app: &mut App, code: KeyCode) {
    for state in [ElementState::Pressed, ElementState::Released] {
        app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
    }
}

#[cfg(unix)]
#[test]
fn retail_nonregular_f9_load_releases_the_worker_for_named_retry() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let assets = yr_assets::AssetFs::open(&dir).unwrap();
    app.menu_art = yr_app::menu::Art::load(&assets);
    app.pointer.focused = true;

    let checkpoint = scratch.0.join("Checkpoint.oyrsave");
    let session = app.session.as_ref().unwrap();
    let saved = yr_app::snapshot::encode(session).unwrap();
    std::fs::write(&checkpoint, &saved).unwrap();
    let step = session.match_config.speed.tick();
    assert!(app.advance_clock(app.last_tick + step));
    let active = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    assert!(active != saved);

    let fifo = scratch.0.join("Unavailable.oyrsave");
    assert!(std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    app.save_path = fifo.clone();
    press_key(&mut app, KeyCode::F9);
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains("regular file") && **back == Page::Closed));
    assert_eq!(app.save_path, fifo);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == active);
    assert!(std::fs::read(&checkpoint).unwrap() == saved);
    proof(&app, "nonregular-f9-error");

    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Closed);
    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    press_key(&mut app, KeyCode::Home);
    click(&mut app, Button::Load);
    assert_eq!(
        app.menu.page,
        Page::Confirm(Intent::Load(checkpoint.clone()))
    );
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert_eq!(app.save_path, checkpoint);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
    assert!(std::fs::read(&checkpoint).unwrap() == saved);
    proof(&app, "nonregular-f9-retry");
}

#[test]
fn retail_cancelled_or_failed_f9_load_resumes_the_running_match() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let assets = yr_assets::AssetFs::open(&dir).unwrap();
    app.menu_art = yr_app::menu::Art::load(&assets);
    app.loading_art = yr_app::loading::Art::load(&assets);
    app.pointer.focused = true;
    let checkpoint = scratch.0.join("Checkpoint.oyrsave");
    app.save_path = checkpoint.clone();
    let session = app.session.as_ref().unwrap();
    let saved = yr_app::snapshot::encode(session).unwrap();
    std::fs::write(&checkpoint, &saved).unwrap();
    let id = session
        .sim
        .units()
        .iter()
        .find(|unit| unit.owner == yr_sim::OWNER_PLAYER)
        .unwrap()
        .id;
    let tick = session.match_config.speed.tick();
    assert!(app.advance_clock(app.last_tick + tick));
    let active = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    assert!(active != saved);
    let order = Command::Stop { id };
    app.pending.push(order);
    app.selected.insert(id);

    press_key(&mut app, KeyCode::F9);
    click(&mut app, Button::Accept);
    assert_eq!(app.menu.page, Page::Loading);
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
    proof(&app, "f9-before-cancel");
    press_key(&mut app, KeyCode::Escape);
    println!("Cancelled F9 load opened {:?}", app.menu.page);
    assert_eq!(app.menu.page, Page::Closed);

    // The next F9 request can fail after the previous cancellation. Neither
    // the previous worker result nor the failure can replace the active match.
    let missing = scratch.0.join("Missing.oyrsave");
    app.save_path = missing.clone();
    press_key(&mut app, KeyCode::F9);
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::Closed));
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
    proof(&app, "f9-load-error");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Closed);
    assert_eq!(app.accum, Duration::ZERO);
    assert!(app.selected.contains(&id));
    assert_eq!(app.pending, [order]);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == active);
    assert!(std::fs::read(&checkpoint).unwrap() == saved);
    assert_eq!(app.save_path, missing);

    assert!(app.advance_clock(app.last_tick + tick));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 3);
    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    press_key(&mut app, KeyCode::Home);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    click(&mut app, Button::Back);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(0));
    assert_eq!(app.menu.slots[0].path, checkpoint);
    assert!(std::fs::read(checkpoint).unwrap() == saved);
    println!("F9 error Back resumed tick 2 with exact match and file bytes. Named Load cancellation retained its selected row.");
}

#[test]
fn retail_declining_f9_returns_to_the_match_and_preserves_input_state() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    app.pointer.focused = true;
    app.save_path = scratch.0.join("Named checkpoint.oyrsave");
    let session = app.session.as_ref().unwrap();
    let saved = yr_app::snapshot::encode(session).unwrap();
    std::fs::write(&app.save_path, &saved).unwrap();
    let id = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER)
        .unwrap()
        .id;
    app.selected.insert(id);
    let queued = Command::Stop { id };
    app.pending.push(queued);
    for dismissal in ["escape", "no", "right-click"] {
        press_key(&mut app, KeyCode::F9);
        assert!(matches!(app.menu.page, Page::Confirm(_)));
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        proof(&app, &format!("f9-confirm-before-{dismissal}"));
        match dismissal {
            "escape" => press_key(&mut app, KeyCode::Escape),
            "no" => click(&mut app, Button::Decline),
            _ => app.menu_mouse(ElementState::Pressed, MouseButton::Right),
        }
        println!("F9 {dismissal} returned to {:?}", app.menu.page);
        assert_eq!(app.menu.page, Page::Closed);
        assert_eq!(app.accum, Duration::ZERO);
        assert!(app.load_job.is_none());
        assert_eq!(app.pending, [queued]);
        assert!(app.selected.contains(&id));
        assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
        assert!(std::fs::read(&app.save_path).unwrap() == saved);
    }

    let tick = app.session.as_ref().unwrap().match_config.speed.tick();
    assert!(app.advance_clock(app.last_tick + tick));
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), 2);
    press_key(&mut app, KeyCode::F9);
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);

    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    press_key(&mut app, KeyCode::Home);
    click(&mut app, Button::Load);
    assert_eq!(
        app.menu.page,
        Page::Confirm(Intent::Load(app.save_path.clone()))
    );
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(0));
    assert!(std::fs::read(&app.save_path).unwrap() == saved);
    println!(
        "Fresh F9 acceptance restored tick 1. Declining a named Load returned to the selected row."
    );
}
