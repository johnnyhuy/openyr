use super::*;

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
    let key = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };

    for dismissal in ["escape", "no", "right-click"] {
        key(&mut app, KeyCode::F9);
        assert!(matches!(app.menu.page, Page::Confirm(_)));
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        proof(&app, &format!("f9-confirm-before-{dismissal}"));
        match dismissal {
            "escape" => key(&mut app, KeyCode::Escape),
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
    key(&mut app, KeyCode::F9);
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);

    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    key(&mut app, KeyCode::Home);
    click(&mut app, Button::Load);
    assert_eq!(
        app.menu.page,
        Page::Confirm(Intent::Load(app.save_path.clone()))
    );
    key(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(0));
    assert!(std::fs::read(&app.save_path).unwrap() == saved);
    println!(
        "Fresh F9 acceptance restored tick 1. Declining a named Load returned to the selected row."
    );
}
