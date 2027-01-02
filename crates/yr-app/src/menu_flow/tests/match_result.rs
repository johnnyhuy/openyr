use super::*;

#[test]
fn retail_cancelled_or_failed_restart_returns_to_its_match_dialog() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let assets = yr_assets::AssetFs::open(&dir).unwrap();
    for (page, outcome, label) in [
        (Page::Result(true), Outcome::Won, "won"),
        (Page::Result(false), Outcome::Lost, "lost"),
        (Page::Score, Outcome::Won, "score"),
        (Page::Abort, Outcome::Ongoing, "abort"),
    ] {
        let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
        let mut session = app.load_session().unwrap();
        session.outcome = outcome;
        app.save_path = scratch.0.join(format!("{label}.oyrsave"));
        let saved = yr_app::snapshot::encode(&session).unwrap();
        std::fs::write(&app.save_path, &saved).unwrap();
        app.session = Some(session);
        app.menu_art = yr_app::menu::Art::load(&assets);
        app.loading_art = yr_app::loading::Art::load(&assets);
        app.open_menu(page.clone());
        click(&mut app, Button::Restart);
        assert_eq!(app.menu.page, Page::Loading);
        proof(&app, &format!("{label}-loading"));
        app.menu_key_code(KeyCode::Escape, None, false);
        println!("{label}: cancelled Restart opened {:?}", app.menu.page);
        assert_eq!(app.menu.page, page);
        finish_load(&mut app);
        assert_eq!(app.menu.page, page);
        proof(&app, &format!("{label}-cancelled"));
        assert!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved,
            "cancelling Restart must preserve the match"
        );

        app.gamedir = scratch.0.join("missing-install").to_string_lossy().into();
        click(&mut app, Button::Restart);
        finish_load(&mut app);
        assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == page));
        proof(&app, &format!("{label}-failed"));
        click(&mut app, Button::Back);
        assert_eq!(app.menu.page, page);
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        assert!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved,
            "a failed Restart must preserve the match"
        );
        assert!(std::fs::read(&app.save_path).unwrap() == saved);
        assert!(app.pending.is_empty());
        println!("{label}: failed Restart returned to {page:?} with exact match and file bytes");
    }
}

#[test]
fn retail_result_stops_the_window_clock_on_the_decisive_tick() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let assets = yr_assets::AssetFs::open(&dir).unwrap();
    for (defeated_owner, outcome, label) in [
        (yr_sim::OWNER_ENEMY, Outcome::Won, "won"),
        (yr_sim::OWNER_PLAYER, Outcome::Lost, "lost"),
    ] {
        let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
        app.session = Some(app.load_session().unwrap());
        app.menu_art = yr_app::menu::Art::load(&assets);
        let mut reference = app.load_session().unwrap();
        let tick = reference.match_config.speed.tick();
        let now = app.last_tick;
        reference.step(&[]);
        reference.sim.drain_events();
        reference.step(&[]);
        reference.sim.drain_events();
        assert!(app.advance_clock(now + tick * 2));
        assert_eq!(app.menu.page, Page::Closed);
        assert!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap()
                == yr_app::snapshot::encode(&reference).unwrap(),
            "ongoing catch-up must match two ordinary ticks"
        );

        let decisive: Vec<_> = reference
            .sim
            .buildings()
            .iter()
            .filter(|b| b.owner == defeated_owner)
            .map(|b| Command::Destroy { id: b.id })
            .chain(
                reference
                    .sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == defeated_owner)
                    .map(|u| Command::Destroy { id: u.id }),
            )
            .collect();
        assert!(!decisive.is_empty());
        reference.step(&decisive);
        reference.sim.drain_events();
        assert_eq!(reference.outcome, outcome);
        let expected = yr_app::snapshot::encode(&reference).unwrap();
        app.pending = decisive;
        assert!(app.advance_clock(now + tick * 10));
        let actual = app.session.as_ref().unwrap();
        println!(
            "{label}: delayed frame ended at tick {} ({:016x}), decisive tick {} ({:016x})",
            actual.sim.tick(),
            actual.sim.state_hash(),
            reference.sim.tick(),
            reference.sim.state_hash()
        );
        assert_eq!(actual.sim.tick(), reference.sim.tick());
        assert!(
            yr_app::snapshot::encode(actual).unwrap() == expected,
            "{label}: the window must preserve the decisive snapshot"
        );
        assert_eq!(app.menu.page, Page::Score);
        assert_eq!(app.menu.score.won, outcome == Outcome::Won);
        assert_eq!(app.accum, Duration::ZERO);
        assert!(app.pending.is_empty());
        proof(&app, &format!("{label}-decisive-tick"));
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        assert!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == expected,
            "{label}: the result page must keep the match frozen"
        );

        let path = scratch.0.join(format!("{label}.oyrsave"));
        yr_app::snapshot::save(&reference, &path).unwrap();
        app.session = Some(yr_app::snapshot::load(&app.gamedir, &app.map_name, &path).unwrap());
        app.menu.set(Page::Closed);
        assert!(!app.advance_clock(app.last_tick + tick * 8));
        assert_eq!(app.menu.page, Page::Score);
        assert_eq!(app.menu.score.won, outcome == Outcome::Won);
        assert_eq!(app.accum, Duration::ZERO);
        assert!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == expected,
            "{label}: opening a restored result must preserve the saved bytes"
        );
        if let Some(directory) = std::env::var_os("OPENYR_RESULT_FIXTURE_DIR") {
            let directory = PathBuf::from(directory);
            std::fs::create_dir_all(&directory).unwrap();
            yr_app::snapshot::save(&reference, &directory.join(format!("{label}.oyrsave")))
                .unwrap();
        }
    }
}
