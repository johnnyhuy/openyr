use super::*;

#[test]
fn retail_named_load_failures_and_cancellation_return_to_selected_row() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let scratch = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    app.menu_art = yr_app::menu::Art::load(&fs);
    app.loading_art = yr_app::loading::Art::load(&fs);
    let session = app.session.as_ref().unwrap();
    let good = scratch.0.join("Checkpoint.oyrsave");
    let damaged = scratch.0.join("Broken.oyrsave");
    let saved = yr_app::snapshot::encode(session).unwrap();
    std::fs::write(&good, &saved).unwrap();
    std::fs::write(&damaged, b"damaged save").unwrap();
    app.save_path = good.clone();
    let own = session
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
    let order = Command::Stop { id: own };
    app.pending.push(order);
    app.selected.insert(own);

    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    app.menu_key_code(KeyCode::Home, None, false);
    click(&mut app, Button::Load);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Load(damaged.clone())));
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
    proof(&app, "named-load-diagnostic");
    click(&mut app, Button::Back);
    proof(&app, "named-load-after-error");
    println!("Dismissed the named-load error to {:?}", app.menu.page);
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(0));
    assert_eq!(app.menu.slots[0].path, damaged);

    app.menu_key_code(KeyCode::End, None, false);
    click(&mut app, Button::Load);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Load(good.clone())));
    click(&mut app, Button::Accept);
    proof(&app, "named-load-before-cancel");
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(app.menu.page, Page::Load);
    finish_load(&mut app);
    proof(&app, "named-load-after-cancel");
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.selected, Some(1));
    assert_eq!(app.menu.slots[1].path, good);
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
    assert_eq!(app.selected, [own].into());
    assert_eq!(app.pending, [order]);
    assert_eq!(app.save_path, good);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == active);

    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    assert!(yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap() == saved);
    assert_eq!(std::fs::read(&good).unwrap(), saved);
    assert_eq!(std::fs::read(damaged).unwrap(), b"damaged save");
    println!("Cancel retained the selected row and paused match. Retrying restored the exact checkpoint.");
}

#[test]
fn named_load_recovery_retains_scrolled_row_without_retail_data() {
    for front in [false, true] {
        let scratch = Scratch::new();
        for i in 0..12 {
            std::fs::write(
                scratch.0.join(format!("Slot {i:02}.oyrsave")),
                b"invalid save",
            )
            .unwrap();
        }
        let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
        app.menu.front = front;
        app.save_path = scratch.0.join("quicksave.oyrsave");
        app.open_menu(Page::Load);
        app.menu_key_code(KeyCode::End, None, false);
        let last = scratch.0.join("Slot 11.oyrsave");
        assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
        for cancel in [true, false] {
            click(&mut app, Button::Load);
            assert_eq!(app.menu.page, Page::Confirm(Intent::Load(last.clone())));
            click(&mut app, Button::Accept);
            assert_eq!(app.menu.page, Page::Loading);
            if cancel {
                click(&mut app, Button::Back);
                assert_eq!(app.menu.page, Page::Load);
            }
            finish_load(&mut app);
            if !cancel {
                assert!(matches!(app.menu.page, Page::Message { .. }));
                click(&mut app, Button::Back);
            }
            assert_eq!(app.menu.page, Page::Load);
            assert_eq!((app.menu.selected, app.menu.scroll), (Some(11), 2));
            assert_eq!(app.menu.slots[11].path, last);
        }
    }
}
