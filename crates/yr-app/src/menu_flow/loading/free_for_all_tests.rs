use super::*;

#[test]
fn skirmish_selects_starts_reloads_and_finishes_three_player_free_for_all() {
    use yr_app::{
        match_config::{Country, SECOND_COMPUTER},
        menu::{setup::Field, Button, Layout},
        session::Outcome,
    };
    use yr_sim::{Command, Role, OWNER_ENEMY, OWNER_PLAYER};

    let fixture = super::render_cancel_tests::install();
    let two = fixture.0.join("FIXTURE.MAP");
    let map = std::fs::read_to_string(&two).unwrap();
    std::fs::write(
        &two,
        format!("{map}\n[Waypoints]\n0=9010\n1=12009\n2=9010\n3=26026\n"),
    )
    .unwrap();
    std::fs::write(
        fixture.0.join("THREE.MAP"),
        format!("{map}\n[Waypoints]\n0=9010\n1=12009\n2=11011\n3=9010\n4=10012\n6=26026\n"),
    )
    .unwrap();
    std::fs::write(
        fixture.0.join("MISSIONSMD.PKT"),
        "[MultiMaps]\n0=FIXTURE\n1=THREE\n[FIXTURE]\nGameMode=standard\n[THREE]\nGameMode=standard\n",
    ).unwrap();
    let rules = fixture.0.join("RULESMD.INI");
    let text = std::fs::read_to_string(&rules)
        .unwrap()
        .replace("[GACNST]\n", "[GACNST]\nFactory=BuildingType\nSight=1\n")
        .replace("[GAWEAP]\n", "[GAWEAP]\nFactory=UnitType\n")
        .replace("[MTNK]\n", "[MTNK]\nCost=100\nPrerequisite=GAWEAP\n");
    std::fs::write(rules, text).unwrap();
    std::fs::write(
        fixture.0.join("ARTMD.INI"),
        "[GACNST]\nFoundation=1x1\n[GAPOWR]\nFoundation=1x1\n[GAREFN]\nFoundation=1x1\n[GAWEAP]\nFoundation=1x1\n[GAPILE]\nFoundation=1x1\n",
    ).unwrap();

    let wait = |app: &mut App| {
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        while app.load_job.is_some() {
            app.poll_menu_load();
            assert!(Instant::now() < deadline, "loading failed to settle");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let click_at = |app: &mut App, x: i32, y: i32| {
        let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
        app.cursor = (
            layout.origin.0 + f64::from(x) * layout.scale,
            layout.origin.1 + f64::from(y) * layout.scale,
        );
        app.menu_mouse(ElementState::Pressed, MouseButton::Left);
        app.menu_mouse(ElementState::Released, MouseButton::Left);
    };
    let button = |app: &mut App, target| {
        let index = app
            .menu
            .buttons()
            .iter()
            .position(|&(b, on)| b == target && on)
            .unwrap();
        let (x, y, _, _) = Layout::for_state(&app.menu, WIN_W, WIN_H).button(index, target);
        click_at(app, x + 8, y + 8);
    };
    let field = |app: &mut App, target: Field| {
        let (x, y, _, _) = target.rect();
        click_at(app, x + 8, y + 8);
    };
    let choose = |app: &mut App, key| {
        button(app, Button::ChooseMap);
        app.menu_key_code(key, None, false);
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        while app.menu.maps.ready != Some(app.menu.maps.selected) {
            app.poll_map_chooser();
            assert!(app.menu.maps.error.is_none(), "{:?}", app.menu.maps.error);
            assert!(Instant::now() < deadline, "chooser did not settle");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        button(app, Button::UseMap);
    };

    let dir = fixture.0.to_str().unwrap();
    let mut app = new_app(dir.into(), "FIXTURE.MAP".into(), 1);
    app.menu.front = true;
    app.menu.maps.entries =
        yr_app::menu::maps::catalog(&yr_assets::AssetFs::open(&fixture.0).unwrap()).unwrap();
    app.open_menu(Page::SinglePlayer);
    button(&mut app, Button::Skirmish);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Skirmish);
    field(&mut app, Field::FreeForAll);
    assert!(!app.menu.setup.can_free_for_all());
    assert!(app.menu.setup.config.second_computer.is_none());
    let baseline = yr_app::session::load(dir, "FIXTURE.MAP", 42).unwrap();
    let old_save = yr_app::snapshot::encode(&baseline).unwrap();
    println!("Duplicate and missing waypoint cells do not enable Free For All.");

    field(&mut app, Field::Start(0));
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.participant(0).unwrap().start, Some(0));
    assert!(!app.menu.setup.available(Field::Start(1), 3));
    field(&mut app, Field::Start(1));
    let (x, y, _, _) = app.menu.setup.popup_rect().unwrap();
    click_at(&mut app, x + 4, y + 3 * 22 + 8);
    assert!(app.menu.setup.participant(1).unwrap().start.is_none());
    assert!(app.menu.setup.popup.is_some());
    app.menu_key_code(KeyCode::Escape, None, false);
    assert!(app.menu.setup.popup.is_none());

    choose(&mut app, KeyCode::End);
    assert_eq!(app.map_name, "THREE.MAP");
    field(&mut app, Field::Start(1));
    for key in [KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::Enter] {
        app.menu_key_code(key, None, false);
    }
    assert_eq!(app.menu.setup.participant(1).unwrap().start, Some(2));
    choose(&mut app, KeyCode::Home);
    assert_eq!(app.menu.setup.participant(0).unwrap().start, Some(0));
    assert!(app.menu.setup.participant(1).unwrap().start.is_none());
    field(&mut app, Field::Start(1));
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    assert_eq!(app.menu.setup.popup.unwrap().selected, 2);
    app.menu_key_code(KeyCode::Escape, None, false);
    field(&mut app, Field::Start(0));
    app.menu_key_code(KeyCode::Home, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    println!("Two-player setup reserves cells across waypoint aliases and clears the later conflicting start on map change.");

    let teams = |app: &App| {
        app.menu
            .setup
            .config
            .players
            .each_ref()
            .map(|player| player.team)
    };
    let capture = |app: &App, name| {
        let Some(out) = std::env::var_os("OPENYR_BATTLE_TEAMS_PROOF") else {
            return;
        };
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        std::fs::write(
            out.join(name),
            yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
        )
        .unwrap();
    };
    choose(&mut app, KeyCode::End);
    for row in 0..2 {
        field(&mut app, Field::Team(row));
        app.menu_key_code(KeyCode::End, None, false);
        app.menu_key_code(KeyCode::Enter, None, false);
    }
    assert_eq!(teams(&app), [4, 3]);
    field(&mut app, Field::FreeForAll);
    assert!(app.menu.setup.config.second_computer.is_some());
    assert_eq!(teams(&app), [0, 0]);
    choose(&mut app, KeyCode::Home);
    assert!(app.menu.setup.config.second_computer.is_none());
    capture(&app, "after-map-change.png");
    assert_eq!(
        teams(&app),
        [4, 3],
        "two-start map restores the Battle teams"
    );
    choose(&mut app, KeyCode::End);
    field(&mut app, Field::FreeForAll);
    app.menu_key_code(KeyCode::Space, None, false);
    assert!(app.menu.setup.config.second_computer.is_none());
    capture(&app, "after-toggle.png");
    assert_eq!(
        teams(&app),
        [4, 3],
        "turning off Free For All restores the Battle teams"
    );
    field(&mut app, Field::Start(0));
    let (x, y, _, _) = app.menu.setup.popup_rect().unwrap();
    click_at(&mut app, x + 4, y + 4 * 22 + 8);
    assert_eq!(app.menu.setup.participant(0).unwrap().start, Some(3));
    field(&mut app, Field::FreeForAll);
    assert!(app.menu.setup.config.second_computer.is_some());
    assert_eq!(
        app.menu.setup.participant(0).unwrap().start,
        Some(3),
        "switching modes must retain the selected passable waypoint number"
    );
    for row in 1..=2 {
        assert!(!app.menu.setup.available(Field::Start(row), 1));
        assert!(!app.menu.setup.available(Field::Start(row), 4));
    }
    println!("Enabling Free For All kept start 4 and reserved both 1 and 4 for the human.");

    field(&mut app, Field::Country(2));
    app.menu_key_code(KeyCode::Home, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(
        app.menu.setup.participant(2).unwrap().country,
        Country::America
    );
    field(&mut app, Field::Start(0));
    app.menu_key_code(KeyCode::Home, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert!(app.menu.setup.available(Field::Start(2), 1));
    assert!(app.menu.setup.available(Field::Start(2), 4));
    field(&mut app, Field::Start(0));
    for _ in 0..4 {
        app.menu_key_code(KeyCode::ArrowDown, None, false);
    }
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.participant(0).unwrap().start, Some(3));
    field(&mut app, Field::Start(2));
    app.menu_key_code(KeyCode::End, None, false);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.menu.setup.participant(2).unwrap().start, Some(4));
    assert!(!app.menu.setup.available(Field::Start(1), 1));
    assert!(!app.menu.setup.available(Field::Start(1), 5));
    assert!(!app.menu.setup.available(Field::Start(2), 7));
    assert!(!app.menu.setup.available(Field::Color(1), 2));

    field(&mut app, Field::Name(2));
    app.menu_key_code(KeyCode::KeyS, Some("Scout"), false);
    assert_eq!(app.menu.setup.participant(2).unwrap().name, "Scout");
    let third = app.menu.setup.participant(2).unwrap().clone();

    field(&mut app, Field::FreeForAll);
    assert!(app.menu.setup.participant(2).is_none());
    field(&mut app, Field::FreeForAll);
    if let Some(out) = std::env::var_os("OPENYR_THIRD_OPPONENT_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        std::fs::write(
            out.join("after-toggle.png"),
            yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
        )
        .unwrap();
    }
    assert_eq!(app.menu.setup.participant(2), Some(&third));

    choose(&mut app, KeyCode::Home);
    assert!(app.menu.setup.participant(2).is_none());
    choose(&mut app, KeyCode::End);
    field(&mut app, Field::FreeForAll);
    assert_eq!(app.menu.setup.participant(2), Some(&third));
    let config = app.menu.setup.config.clone();
    button(&mut app, Button::Start);
    assert_eq!(app.menu.loading.config, config);
    wait(&mut app);
    assert_eq!(app.menu.page, Page::Closed);
    let session = app.session.as_mut().unwrap();
    assert_eq!(session.match_config, config);
    assert_eq!(session.sim.ai_players().len(), 2);
    for owner in [OWNER_PLAYER, OWNER_ENEMY, SECOND_COMPUTER] {
        assert!(session.sim.buildings().iter().any(|building| {
            building.owner == owner && building.role == Role::ConstructionYard
        }));
    }
    let opening_credits = session.sim.credits();
    while session.sim.tick() < 32 {
        session.step(&[]);
    }
    assert_eq!(session.sim.credits(), opening_credits);
    for owner in [OWNER_ENEMY, SECOND_COMPUTER] {
        assert!(session.sim.credits_of(owner) < opening_credits);
    }
    println!("Both computers paid for production from separate accounts.");
    let file = fixture.0.join("three.oyrsave");
    let bytes = yr_app::snapshot::encode(session).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    app.start_menu_load(Some(file));
    wait(&mut app);
    app.menu.setup.set(Field::FreeForAll, 0);
    assert_eq!(
        teams(&app),
        [0, 0],
        "a saved match replaces prior form choices"
    );
    let session = app.session.as_mut().unwrap();
    assert_eq!(yr_app::snapshot::encode(session).unwrap(), bytes);
    for (owner, outcome) in [
        (OWNER_ENEMY, Outcome::Ongoing),
        (SECOND_COMPUTER, Outcome::Won),
    ] {
        let destroy: Vec<_> = session
            .sim
            .buildings()
            .iter()
            .filter(|b| b.owner == owner)
            .map(|b| Command::Destroy { id: b.id })
            .chain(
                session
                    .sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == owner)
                    .map(|u| Command::Destroy { id: u.id }),
            )
            .collect();
        assert!(!destroy.is_empty());
        session.step(&destroy);
        assert_eq!(session.outcome, outcome);
    }
    let old_file = fixture.0.join("two.oyrsave");
    std::fs::write(&old_file, &old_save).unwrap();
    app.menu.setup.set(Field::FreeForAll, 0);
    assert!(app.menu.setup.inactive_computer.is_some());
    app.start_menu_load(Some(old_file));
    wait(&mut app);
    assert!(app.menu.setup.inactive_computer.is_none());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        old_save
    );
    println!("The selected third participant started and reloaded with exact bytes. Defeating the first computer kept play active. Defeating the second won. The two-player save still loaded exactly.");
}
