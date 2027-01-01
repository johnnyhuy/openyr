use super::*;
use yr_app::session::Outcome;

const SIZE: (u32, u32) = (800, 600);
const RULES: &str = "[BuildingTypes]\n0=GATECH\n[GATECH]\nSuperWeapon=ForceShieldSpecial\n\
[ForceShieldSpecial]\nType=ForceShield\nRechargeTime=.01\nIsPowered=true\nSidebarImage=FORCICON\n\
FlashSidebarTabFrames=120\n\
[General]\nForceShieldRadius=4\nForceShieldDuration=500\nForceShieldBlackoutDuration=1000\n";

fn place(app: &mut App, name: &str, cell: (u16, u16), power: i64) -> u32 {
    place_for(app, yr_sim::OWNER_PLAYER, name, cell, power)
}

fn place_for(app: &mut App, owner: u8, name: &str, cell: (u16, u16), power: i64) -> u32 {
    let s = app.session.as_mut().unwrap();
    let kind = s.kinds.iter().position(|k| k == name).unwrap() as u16;
    let id = s.sim.next_id_peek();
    s.sim.step(&[Command::PlaceBuilding {
        kind,
        x: cell.0,
        y: cell.1,
        w: 1,
        h: 1,
        hp: 400,
        armor: 0,
        power,
        owner,
        role: yr_sim::Role::Combat,
    }]);
    id
}

/// Arm the session with an authored nine tick recharge lab kind.
fn arm(app: &mut App) {
    let s = app.session.as_mut().unwrap();
    s.sim.set_ai(None);
    if !s.kinds.iter().any(|k| k == "GATECH") {
        s.kinds.push("GATECH".into());
    }
    let kinds = s.kinds.clone();
    let rules = yr_rules::Rules::load(
        &yr_formats::IniFile::parse(RULES),
        &yr_formats::IniFile::default(),
    );
    s.sim.configure_force_shield(&kinds, &rules);
    s.force_shield_flash = sidebar::ShieldFlash::new(
        rules
            .superweapons
            .get("ForceShieldSpecial")
            .unwrap()
            .flash_sidebar_tab_frames,
    );
    assert!(s.sim.force_shield_enabled());
}

/// An authored lab, plant and house on the Defences page fixture.
fn shield_app() -> (App, u32, u32) {
    let (app, _, _) = scene(SIZE);
    shield_base(app)
}

fn shield_base(mut app: App) -> (App, u32, u32) {
    arm(&mut app);
    place(&mut app, "GAPOWR", (18, 20), 200);
    let lab = place(&mut app, "GATECH", (20, 20), -50);
    let house = place(&mut app, "GAREFN", (22, 20), 0);
    (app, lab, house)
}

fn charge(app: &mut App) {
    for _ in 0..200 {
        if app
            .session
            .as_ref()
            .unwrap()
            .sim
            .force_shield_ready(yr_sim::OWNER_PLAYER)
        {
            return;
        }
        app.tick_session();
    }
    panic!("force shield did not charge");
}

fn shield_pos() -> (f64, f64) {
    let (x, y) = sidebar::slot_origin(SIZE.0, 0);
    (f64::from(x + 30), f64::from(y + 24))
}

fn click_at(app: &mut App, pos: (f64, f64)) {
    app.pointer_moved(pos);
    click(app);
}

fn click_shield(app: &mut App) {
    // The button lives on the Defences page. Opening the page here is
    // fixture arrangement; the click itself goes through real input.
    app.sidebar_view.select(sidebar::Category::Defences);
    let pos = shield_pos();
    click_at(app, pos);
}

fn fire_pending(app: &App) -> bool {
    app.pending.iter().any(
        |c| matches!(c, Command::FireForceShield { owner, .. } if *owner == yr_sim::OWNER_PLAYER),
    )
}

fn sidebar_frame(app: &App) -> Vec<u8> {
    sidebar_frame_on(app, sidebar::Category::Defences)
}

fn sidebar_frame_on(app: &App, category: sidebar::Category) -> Vec<u8> {
    let session = app.session.as_ref().unwrap();
    let mut view = app.sidebar_view;
    view.select(category);
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    sidebar::draw(&mut frame, SIZE.0, SIZE.1, session, view, None);
    frame
}

fn shield_pixels(frame: &[u8]) -> Vec<[u8; 4]> {
    let (x, y) = sidebar::slot_origin(SIZE.0, 0);
    let mut out = Vec::new();
    for dy in 0..48 {
        for dx in 0..60 {
            let at = (((y + dy) as u32 * SIZE.0 + (x + dx) as u32) * 4) as usize;
            out.push(frame[at..at + 4].try_into().unwrap());
        }
    }
    out
}

#[test]
fn force_shield_button_charges_ready_and_fires_through_input() {
    let (mut app, _lab, house) = shield_app();
    app.sidebar_view.select(sidebar::Category::Defences);
    if std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").is_some() {
        app.map.as_mut().unwrap().rgba = [30, 40, 30, 255]
            .into_iter()
            .cycle()
            .take(1600 * 1200 * 4)
            .collect();
    }
    assert!(sidebar::force_shield_visible(app.session.as_ref().unwrap()));
    let charging = shield_pixels(&sidebar_frame(&app));
    capture(&app, "force-shield-charging");
    // A click while charging spends nothing and starts no targeting.
    click_shield(&mut app);
    assert!(app.pending.is_empty());
    point_cell(&mut app, (10.0, 10.0), SIZE);
    click(&mut app);
    assert!(!fire_pending(&app), "charging click must not target");

    charge(&mut app);
    let ready = shield_pixels(&sidebar_frame(&app));
    assert_ne!(charging, ready, "charging and ready frames differ");
    capture(&app, "force-shield-ready");
    app.sidebar_view.select(sidebar::Category::Structures);
    capture(&app, "force-shield-structures-page");
    app.sidebar_view.select(sidebar::Category::Defences);

    click_shield(&mut app);
    assert!(app.pending.is_empty(), "starting targeting fires nothing");
    capture(&app, "force-shield-targeting");
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(fire_pending(&app), "map click sends FireForceShield");
    assert!(app.pending.iter().all(
        |c| !matches!(c, Command::FireForceShield { owner, .. } if *owner != yr_sim::OWNER_PLAYER)
    ));
    app.tick_session();
    let s = app.session.as_ref().unwrap();
    assert!(s.sim.building_shield_ticks(house) > 0);
    assert!(!s.sim.force_shield_ready(yr_sim::OWNER_PLAYER));
    capture(&app, "force-shield-fired");
    println!(
        "Force Shield charged in the sidebar, fired through a map click and covered the house."
    );
}

#[test]
fn force_shield_authored_and_installed_cameos_draw_in_the_button() {
    let (mut app, _lab, _house) = shield_app();
    let fallback = shield_pixels(&sidebar_frame(&app));
    assert!(
        fallback.contains(&[255, 220, 96, 255]),
        "authored fallback cameo is drawn without installed art"
    );
    app.session.as_mut().unwrap().force_shield_cameo =
        Some((60, 48, [9, 80, 160, 255].repeat(60 * 48)));
    let installed = shield_pixels(&sidebar_frame(&app));
    assert_eq!(installed[24 * 60 + 30], [9, 80, 160, 255]);
    assert!(
        installed
            .iter()
            .filter(|p| **p == [9, 80, 160, 255])
            .count()
            > 2_500,
        "the supplied cameo fills the button apart from its charge bar"
    );
    println!("Authored and supplied Force Shield cameos both fill the button.");
}

#[test]
fn force_shield_targeting_cancels_by_right_click_escape_and_sidebar_right_click() {
    for route in 0..3 {
        let (mut app, _lab, _house) = shield_app();
        charge(&mut app);
        click_shield(&mut app);
        match route {
            0 => {
                point_cell(&mut app, (22.0, 20.0), SIZE);
                app.pointer_button(ElementState::Pressed, MouseButton::Right);
                app.pointer_button(ElementState::Released, MouseButton::Right);
            }
            1 => key(&mut app, KeyCode::Escape, ElementState::Pressed),
            _ => {
                let pos = shield_pos();
                app.pointer_moved(pos);
                app.pointer_button(ElementState::Pressed, MouseButton::Right);
                app.pointer_button(ElementState::Released, MouseButton::Right);
            }
        }
        assert!(app.pending.is_empty(), "route {route} spent the charge");
        assert!(app
            .session
            .as_ref()
            .unwrap()
            .sim
            .force_shield_ready(yr_sim::OWNER_PLAYER));
        point_cell(&mut app, (22.0, 20.0), SIZE);
        click(&mut app);
        assert!(!fire_pending(&app), "route {route} left targeting active");
    }
    println!("Right click, Escape and a sidebar right click each cancel targeting with the charge intact.");
}

#[test]
fn force_shield_targeting_switches_with_repair_sell_placement_and_tabs() {
    // Repair and sell keys end targeting; the shield button ends theirs.
    for code in [KeyCode::KeyK, KeyCode::KeyL] {
        let (mut app, _lab, _house) = shield_app();
        charge(&mut app);
        click_shield(&mut app);
        key(&mut app, code, ElementState::Pressed);
        assert_ne!(app.service_mode, ServiceMode::None);
        point_cell(&mut app, (22.0, 20.0), SIZE);
        click(&mut app);
        assert!(!fire_pending(&app), "{code:?} left targeting active");
        // Starting targeting from the service mode clears that mode.
        click_shield(&mut app);
        assert_eq!(app.service_mode, ServiceMode::None);
        point_cell(&mut app, (22.0, 20.0), SIZE);
        click(&mut app);
        assert!(fire_pending(&app), "{code:?} survived starting targeting");
    }
    // A build tab ends targeting, as it ends placement.
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    key(&mut app, KeyCode::KeyR, ElementState::Pressed);
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(!fire_pending(&app), "a build tab left targeting active");
    // Picking up a ready structure ends targeting, and the shield button
    // ends placement.
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    let slot = {
        let s = app.session.as_mut().unwrap();
        let slot = s.buildables.iter().position(|b| b.id == "GAPOWR").unwrap();
        let produce = s.produce(slot).unwrap();
        s.sim.step(&[produce]);
        for _ in 0..20 {
            if s.ready_structure() == Some(slot) {
                break;
            }
            s.sim.step(&[]);
        }
        assert_eq!(s.ready_structure(), Some(slot));
        slot
    };
    click_shield(&mut app);
    app.sidebar_view.select(sidebar::Category::Structures);
    // Find the ready cameo through the shared hit test.
    let mut cameo = None;
    for index in 0..8 {
        let (x, y) = sidebar::slot_origin(SIZE.0, index);
        let pos = (f64::from(x + 30), f64::from(y + 24));
        app.pointer_moved(pos);
        if app.sidebar_slot_at(app.cursor, SIZE) == Some(slot) {
            cameo = Some(pos);
            break;
        }
    }
    click_at(&mut app, cameo.unwrap());
    assert_eq!(app.placing, Some(slot));
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(
        !fire_pending(&app),
        "placement pickup left targeting active"
    );
    click_shield(&mut app);
    assert!(app.placing.is_none(), "starting targeting kept placement");
    println!("Repair, sell, tabs and placement each trade places with Force Shield targeting.");
}

#[test]
fn force_shield_targeting_ends_on_lab_loss_pause_finish_and_sidebar_clicks() {
    // Losing the lab ends targeting by itself.
    let (mut app, lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    app.session
        .as_mut()
        .unwrap()
        .sim
        .step(&[Command::Destroy { id: lab }]);
    app.tick_session();
    assert!(!sidebar::force_shield_visible(
        app.session.as_ref().unwrap()
    ));
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(!fire_pending(&app), "lab loss left targeting active");

    // Sidebar and radar clicks, a pause menu and a finished match never
    // fire at a random cell.
    for route in 0..4 {
        let (mut app, _lab, _house) = shield_app();
        charge(&mut app);
        click_shield(&mut app);
        match route {
            0 => {
                // The dark radar panel at the top of the sidebar.
                click_at(&mut app, (f64::from(SIZE.0 - 84), 100.0));
            }
            1 => {
                // An empty sidebar gutter below the tabs.
                click_at(&mut app, (f64::from(SIZE.0 - 84), 500.0));
            }
            2 => {
                app.open_menu(Page::Pause);
                app.menu.set(Page::Closed);
            }
            _ => {
                app.session.as_mut().unwrap().outcome = Outcome::Won;
                app.advance_clock(Instant::now() + Duration::from_secs(2));
                app.menu.set(Page::Closed);
            }
        }
        assert!(
            app.pending.is_empty(),
            "route {route} fired from the sidebar"
        );
        point_cell(&mut app, (22.0, 20.0), SIZE);
        click(&mut app);
        assert!(!fire_pending(&app), "route {route} left targeting active");
    }

    // Scrolling over the sidebar or the world neither fires nor cancels.
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    app.pointer_moved((f64::from(SIZE.0 - 84), 300.0));
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    app.pointer_moved((100.0, 100.0));
    app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    assert!(app.pending.is_empty(), "scrolling fired the shield");
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(fire_pending(&app), "scrolling ended targeting");
    println!("Lab loss, sidebar and radar clicks, pause and a finished match end targeting without firing. Scrolling keeps it.");
}

#[test]
fn retail_force_shield_cameo_loads_from_the_installed_rules() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let session = yr_app::session::load(dir.to_str().unwrap(), "EB1.MMX", 42).unwrap();
    let (w, h, pixels) = session
        .force_shield_cameo
        .expect("FORCICON loads through the cameo path");
    assert_eq!((w, h), (60, 48));
    assert_eq!(pixels.len(), 60 * 48 * 4);
    assert!(pixels.iter().any(|p| *p != 0));
    println!("Installed FORCICON cameo loaded at {w}x{h}.");
}

fn grid_crop(frame: &[u8]) -> Vec<[u8; 4]> {
    let (x0, y0) = sidebar::slot_origin(SIZE.0, 0);
    let mut out = Vec::new();
    for y in y0..y0 + 200 {
        for x in x0..x0 + 123 {
            let at = ((y as u32 * SIZE.0 + x as u32) * 4) as usize;
            out.push(frame[at..at + 4].try_into().unwrap());
        }
    }
    out
}

#[test]
fn force_shield_leaves_the_other_three_pages_exactly_as_they_were() {
    let (mut app, _, _) = scene(SIZE);
    let cats = [
        sidebar::Category::Structures,
        sidebar::Category::Infantry,
        sidebar::Category::Vehicles,
    ];
    let hits = |app: &App, cat: sidebar::Category| {
        let s = app.session.as_ref().unwrap();
        let mut view = app.sidebar_view;
        view.select(cat);
        (0..6)
            .map(|i| {
                let (x, y) = sidebar::slot_origin(SIZE.0, i);
                sidebar::slot_at(
                    SIZE.0,
                    SIZE.1,
                    s,
                    view,
                    (f64::from(x + 30), f64::from(y + 24)),
                )
            })
            .collect::<Vec<_>>()
    };
    let before: Vec<_> = cats
        .iter()
        .map(|&c| (grid_crop(&sidebar_frame_on(&app, c)), hits(&app, c)))
        .collect();
    arm(&mut app);
    place(&mut app, "GAPOWR", (18, 20), 200);
    place(&mut app, "GATECH", (20, 20), -50);
    for (cat, (pixels, slots)) in cats.iter().zip(before) {
        assert_eq!(
            grid_crop(&sidebar_frame_on(&app, *cat)),
            pixels,
            "{cat:?} page changed when the lab arrived"
        );
        assert_eq!(hits(&app, *cat), slots, "{cat:?} hit tests changed");
    }
    // The Defences page did change, which is where the button now lives.
    assert_ne!(
        grid_crop(&sidebar_frame_on(&app, sidebar::Category::Defences)),
        grid_crop(&sidebar_frame_on(&app, sidebar::Category::Structures))
    );
    println!("Structures, Infantry and Vehicles draw and hit test the same with a lab standing.");
}

fn defence_app(defences: usize) -> App {
    let (mut app, _lab, _house) = shield_app();
    let s = app.session.as_mut().unwrap();
    let have = sidebar::slots(s, sidebar::Category::Defences).count();
    let base = s
        .buildables
        .iter()
        .find(|b| b.category == sidebar::Category::Structures)
        .unwrap()
        .clone();
    for i in have..defences {
        let mut b = base.clone();
        b.category = sidebar::Category::Defences;
        b.id = format!("DEF{i}");
        b.name = format!("Defence {i}");
        s.buildables.push(b);
    }
    app
}

#[test]
fn force_shield_scrolls_with_the_defences_list_and_stays_above_the_cap() {
    const HEIGHT: u32 = 352; // One complete cameo row above the bottom cap.
    for defences in [4, 5] {
        let app = defence_app(defences);
        let session = app.session.as_ref().unwrap();
        let expected: Vec<usize> = sidebar::slots(session, sidebar::Category::Defences).collect();
        assert_eq!(expected.len(), defences);
        let mut view: sidebar::View = sidebar::Category::Defences.into();
        let mut seen: Vec<usize> = Vec::new();
        let mut shield_rows: Vec<usize> = Vec::new();
        loop {
            let mut frame = vec![0; (SIZE.0 * HEIGHT * 4) as usize];
            sidebar::draw(&mut frame, SIZE.0, HEIGHT, session, view, None);
            for index in 0..4 {
                let (x, y) = sidebar::slot_origin(SIZE.0, index);
                let at = (((y + 10) as u32 * SIZE.0 + (x + 10) as u32) * 4) as usize;
                if frame[at..at + 4] == [36, 64, 96, 255] {
                    shield_rows.push(view.first_row(session, HEIGHT));
                } else if let Some(slot) = sidebar::slot_at(
                    SIZE.0,
                    HEIGHT,
                    session,
                    view,
                    (f64::from(x + 30), f64::from(y + 24)),
                ) {
                    if !seen.contains(&slot) {
                        seen.push(slot);
                    }
                }
            }
            // Nothing is drawn or clickable in the first row below the cap.
            let (x, _) = sidebar::slot_origin(SIZE.0, 4);
            let at = ((330 * SIZE.0 + (x + 30) as u32) * 4) as usize;
            assert_eq!(
                frame[at..at + 4],
                [24, 26, 32, 255],
                "{defences} defences drew below the bottom cap"
            );
            assert_eq!(
                sidebar::slot_at(SIZE.0, HEIGHT, session, view, (f64::from(x + 30), 330.0)),
                None,
                "{defences} defences stayed clickable below the bottom cap"
            );
            if !view.scroll(session, HEIGHT, 1) {
                break;
            }
        }
        assert_eq!(shield_rows, [0], "the button must scroll away with row one");
        assert_eq!(seen, expected, "every defence entry must be reachable");
        // At the limit an odd entry count leaves the last position empty.
        let last = sidebar::slot_at(SIZE.0, HEIGHT, session, view, {
            let (x, y) = sidebar::slot_origin(SIZE.0, 3);
            (f64::from(x + 30), f64::from(y + 24))
        });
        assert_eq!(last.is_some(), defences == 5, "{defences} defences");
        println!(
            "With {defences} defence slots every entry was reached by scrolling and none sat below the cap."
        );
    }
}

#[test]
fn a_lab_alone_enables_the_defences_tab_and_a_ready_shield_flashes_it() {
    let (mut app, lab, _house) = shield_app();
    app.session.as_mut().unwrap().match_config.mobile_start = true;
    let session = app.session.as_ref().unwrap();
    assert_eq!(
        sidebar::slots(session, sidebar::Category::Defences).count(),
        0
    );
    assert!(
        sidebar::tab_enabled(session, sidebar::Category::Defences),
        "a lab with nothing to build still needs its Defences tab"
    );
    assert!(
        !sidebar::ready_categories(session).any(|c| c == sidebar::Category::Defences),
        "a charging shield must not flash the tab"
    );
    let flashing = |app: &App| {
        sidebar::ready_categories(app.session.as_ref().unwrap())
            .any(|c| c == sidebar::Category::Defences)
    };
    let flash = |app: &mut App| {
        charge(app);
        let mut ticks = 0;
        while flashing(app) {
            ticks += 1;
            assert!(ticks <= 120, "the tab must stop flashing");
            app.tick_session();
        }
        let s = app.session.as_ref().unwrap();
        assert!(s.sim.force_shield_ready(yr_sim::OWNER_PLAYER));
        ticks
    };
    assert_eq!(flash(&mut app), 120);
    for _ in 0..200 {
        app.tick_session();
        assert!(!flashing(&app), "one charge flashes the tab once");
    }
    // A new lab charges again, so the tab flashes again.
    let s = app.session.as_mut().unwrap();
    s.sim.step(&[Command::Destroy { id: lab }]);
    app.tick_session();
    assert!(!flashing(&app));
    place(&mut app, "GATECH", (20, 20), -50);
    assert_eq!(flash(&mut app), 120);
    println!("A lab alone enables the Defences tab and a ready shield flashes it for 120 ticks.");
}

#[test]
fn force_shield_clicks_away_from_own_buildings_keep_targeting() {
    let (mut app, _lab, house) = shield_app();
    place_for(&mut app, yr_sim::OWNER_ENEMY, "GAREFN", (24, 20), 0);
    charge(&mut app);
    click_shield(&mut app);
    for (cell, name) in [
        ((100.0, 100.0), "off the map"),
        ((14.0, 14.0), "bare ground"),
        ((24.0, 20.0), "an enemy building"),
    ] {
        point_cell(&mut app, cell, SIZE);
        click(&mut app);
        assert!(app.pending.is_empty(), "{name} spent the charge");
    }
    // The player is still targeting, so a click on their building fires.
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(fire_pending(&app), "a refused click ended targeting");
    app.tick_session();
    assert!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .building_shield_ticks(house)
            > 0
    );
    println!("Clicks away from the player's buildings keep targeting.");
}

#[test]
fn force_shield_targeting_ends_on_every_selection_and_order_key() {
    let keys = [
        (KeyCode::Digit1, "group"),
        (KeyCode::KeyT, "same type"),
        (KeyCode::KeyP, "all units"),
        (KeyCode::KeyN, "next unit"),
        (KeyCode::KeyF, "follow"),
        (KeyCode::KeyS, "stop"),
        (KeyCode::KeyD, "deploy"),
        (KeyCode::KeyA, "attack-move"),
    ];
    for (code, name) in keys {
        let (mut app, _lab, _house) = shield_app();
        charge(&mut app);
        click_shield(&mut app);
        assert!(app.aiming_power.is_some());
        key(&mut app, code, ElementState::Pressed);
        key(&mut app, code, ElementState::Released);
        assert!(!app.aiming_power.is_some(), "{name} left targeting active");
        assert_eq!(app.attack_move, code == KeyCode::KeyA, "{name}");
        point_cell(&mut app, (22.0, 20.0), SIZE);
        click(&mut app);
        assert!(!fire_pending(&app), "{name}: the next click fired");
        // The button ends whatever that key starts.
        key(&mut app, code, ElementState::Pressed);
        key(&mut app, code, ElementState::Released);
        assert_eq!(app.attack_move, code == KeyCode::KeyA, "{name}");
        app.pending.clear();
        app.camera.follow = app.selected.first().copied();
        click_shield(&mut app);
        assert!(app.aiming_power.is_some(), "{name}");
        assert!(!app.attack_move, "{name}: attack-move survived the button");
        assert_eq!(app.camera.follow, None, "{name}: the view kept following");
    }
    println!("Every selection and order key trades places with Force Shield targeting.");
}

#[test]
fn a_right_press_ends_force_shield_targeting_before_any_drag() {
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    let selected = app.selected.clone();
    assert!(!selected.is_empty());
    point_cell(&mut app, (22.0, 20.0), SIZE);
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    assert!(!app.aiming_power.is_some());
    let (x, y) = app.cursor;
    app.pointer_moved((x + 30.0, y + 10.0));
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert_eq!(app.selected, selected, "only the targeting was cancelled");
    click(&mut app);
    assert!(!fire_pending(&app));
    println!("A right press ends Force Shield targeting, even when the pointer then moves.");
}

#[test]
fn force_shield_targeting_needs_a_charge_that_is_not_already_spent() {
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(fire_pending(&app));
    // The order is waiting for the next tick, so the button still says Ready.
    click_shield(&mut app);
    assert!(!app.aiming_power.is_some(), "one charge was aimed twice");
    app.tick_session();
    assert!(!app.aiming_power.is_some());

    // A charge spent some other way ends the targeting too.
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    assert!(app.aiming_power.is_some());
    app.pending.push(Command::FireForceShield {
        owner: yr_sim::OWNER_PLAYER,
        x: 22,
        y: 20,
    });
    app.tick_session();
    assert!(!app.aiming_power.is_some(), "nothing is left to fire");
    println!("Force Shield targeting needs a charge that is not already spent.");
}

#[test]
fn losing_focus_ends_force_shield_targeting() {
    let (mut app, _lab, _house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    app.focus_changed(false);
    app.focus_changed(true);
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(!fire_pending(&app));
    println!("Losing focus ends Force Shield targeting.");
}

#[test]
fn a_live_radar_click_cancels_the_force_shield_and_orders_nothing() {
    let (mut app, _, _) = scene(SIZE);
    let mut session = session_with_rules("", "[GAPOWR]\nRadar=yes\n");
    let own = session.sim.next_id_peek();
    session.sim.step(&[
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(4),
            y: Fix::from_int(4),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: own,
            owner: yr_sim::OWNER_PLAYER,
        },
    ]);
    app.session = Some(session);
    app.selected = [own].into();
    let (mut app, _lab, _house) = shield_base(app);
    charge(&mut app);
    for _ in 0..100 {
        app.tick_session();
    }
    let radar = (0..190)
        .flat_map(|y| (SIZE.0 - SIDEBAR_W..SIZE.0).map(move |x| (f64::from(x), f64::from(y))))
        .find(|&pos| app.radar_target(pos).is_some())
        .expect("the authored radar has a picture");
    click_shield(&mut app);
    app.pointer_moved(radar);
    assert_eq!(app.cursor_kind(SIZE), Kind::Pointer);
    let view = (app.view.cam_x, app.view.cam_y);
    click_at(&mut app, radar);
    assert!(app.pending.is_empty(), "{:?}", app.pending);
    assert!(!app.aiming_power.is_some());
    assert_eq!((app.view.cam_x, app.view.cam_y), view);
    // The same click is an ordinary radar order once targeting has ended.
    click_at(&mut app, radar);
    assert!(
        matches!(app.pending.as_slice(), [Command::Move { id, .. }] if *id == own),
        "{:?}",
        app.pending
    );
    println!("A click on a live radar cancels targeting, and the next one gives an order.");
}

/// A charged shield in targeting, with the pointer on the top edge of the
/// painted power plant. The ground under that pixel is another cell.
fn aiming_at_a_roof() -> App {
    let (mut app, _lab, _house) = shield_app();
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    app.sprites = Some(std::cell::RefCell::new(garrison::house_bank()));
    charge(&mut app);
    click_shield(&mut app);
    point_cell(&mut app, (18.0, 20.0), SIZE);
    draw(&mut app);
    let (x, y) = app.cursor;
    let top = (0..60)
        .map(|up| (x, y - f64::from(up)))
        .take_while(|&at| app.building_point(at).is_some())
        .last()
        .expect("the plant is painted under the pointer");
    app.pointer_moved(top);
    let ground = app.window_to_cell(top).unwrap();
    assert_ne!((ground.0.floor(), ground.1.floor()), (18.0, 20.0));
    app
}

fn draw(app: &mut App) -> crate::object_hits::Submission {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    app.object_hits
        .get_mut()
        .submission(app.session.as_ref().unwrap())
}

const PLANT_SHOT: Command = Command::FireForceShield {
    owner: yr_sim::OWNER_PLAYER,
    x: 18,
    y: 20,
};

#[test]
fn a_click_on_a_roof_aims_the_force_shield_at_that_building() {
    let mut app = aiming_at_a_roof();
    let (x, y) = app.cursor;
    app.pointer_moved((x, y - 1.0));
    assert_eq!(app.cursor_kind(SIZE), Kind::NoForceShield);
    click_at(&mut app, (x, y - 1.0));
    assert!(app.pending.is_empty(), "above the roof is bare ground");
    app.pointer_moved((x, y));
    assert_eq!(app.cursor_kind(SIZE), Kind::ForceShield);
    click_at(&mut app, (x, y));
    assert_eq!(app.pending, [PLANT_SHOT]);
    println!("A click on a roof fires the Force Shield at that building.");
}

#[test]
fn a_force_shield_press_waits_when_only_one_frame_shows_the_roof() {
    for roof_first in [true, false] {
        let mut app = aiming_at_a_roof();
        let ground = app.window_to_cell(app.cursor).unwrap();
        let shown = draw(&mut app);
        // One pixel of scrolling takes the roof off the pointer. The ground
        // under it stays in the same cell.
        app.view.cam_y -= 1.0;
        let gone = draw(&mut app);
        assert!(app.building_point(app.cursor).is_none());
        let moved = app.window_to_cell(app.cursor).unwrap();
        assert_eq!(
            (ground.0.floor(), ground.1.floor()),
            (moved.0.floor(), moved.1.floor())
        );
        gone.presented(1.04);
        let time = crate::object_hits::pending_drawables::test_drawable(1, shown);
        app.button_at_display_time(
            app.last_tick,
            ElementState::Pressed,
            MouseButton::Left,
            1.05,
            Some((1.02, app.cursor)),
        );
        assert!(
            app.pending.is_empty(),
            "the frames disagree about the target"
        );
        if roof_first {
            time.set(Some(1.0));
            app.check_click_before_event(&WindowEvent::Occluded(false));
            assert_eq!(app.pending, [PLANT_SHOT]);
            assert!(!app.aiming_power.is_some());
        } else {
            // The roof was never confirmed, so the next tick uses bare ground.
            app.tick_session();
            assert!(app.pending.is_empty());
            assert!(app.aiming_power.is_some());
        }
    }
    println!("A Force Shield press waits for the frame the player saw.");
}

#[test]
fn force_shield_cursor_shows_valid_over_own_building_refused_elsewhere_and_clears_on_end() {
    let (mut app, _lab, _house) = shield_app();
    place_for(&mut app, yr_sim::OWNER_ENEMY, "GAREFN", (24, 20), 0);
    charge(&mut app);
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let hash = app.session.as_ref().unwrap().sim.state_hash();

    click_shield(&mut app);
    assert!(app.aiming_power.is_some());
    for (cell, expected, label) in [
        ((22.0, 20.0), Kind::ForceShield, "own building"),
        ((20.0, 20.0), Kind::ForceShield, "own lab"),
        ((24.0, 20.0), Kind::NoForceShield, "enemy building"),
        ((14.0, 14.0), Kind::NoForceShield, "bare ground"),
        ((100.0, 100.0), Kind::NoForceShield, "off the map"),
    ] {
        point_cell(&mut app, cell, SIZE);
        assert_eq!(app.cursor_kind(SIZE), expected, "{label}");
    }
    // Sidebar hover keeps the neutral pointer while targeting.
    app.pointer_moved(shield_pos());
    assert_eq!(app.cursor_kind(SIZE), Kind::Pointer);

    // Ending targeting restores ordinary world cursors.
    point_cell(&mut app, (22.0, 20.0), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::ForceShield);
    key(&mut app, KeyCode::Escape, ElementState::Pressed);
    assert!(!app.aiming_power.is_some());
    assert_ne!(app.cursor_kind(SIZE), Kind::ForceShield);
    assert_ne!(app.cursor_kind(SIZE), Kind::NoForceShield);

    // Refused clicks keep targeting and the refused cursor; firing ends it.
    click_shield(&mut app);
    point_cell(&mut app, (14.0, 14.0), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::NoForceShield);
    click(&mut app);
    assert!(app.aiming_power.is_some());
    assert_eq!(app.cursor_kind(SIZE), Kind::NoForceShield);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );

    point_cell(&mut app, (22.0, 20.0), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::ForceShield);
    click(&mut app);
    assert!(!app.aiming_power.is_some());
    assert_ne!(app.cursor_kind(SIZE), Kind::ForceShield);
    assert_ne!(app.cursor_kind(SIZE), Kind::NoForceShield);
}

fn authored_shp(w: u16, h: u16, frames: &[Vec<u8>]) -> Vec<u8> {
    let count = frames.len() as u16;
    let mut out = Vec::new();
    for v in [0u16, w, h, count] {
        out.extend(v.to_le_bytes());
    }
    let mut offset = 8u32 + u32::from(count) * 24;
    for pixels in frames {
        assert_eq!(pixels.len(), usize::from(w) * usize::from(h));
        for v in [0u16, 0, w, h] {
            out.extend(v.to_le_bytes());
        }
        out.extend(1u32.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(offset.to_le_bytes());
        offset += pixels.len() as u32;
    }
    for pixels in frames {
        out.extend(pixels);
    }
    assert!(yr_formats::ShpFile::parse(&out).is_ok());
    out
}

fn authored_palette(entries: &[(u8, [u8; 3])]) -> Vec<u8> {
    let mut pal = vec![0u8; 768];
    for &(index, rgb6) in entries {
        let at = usize::from(index) * 3;
        pal[at..at + 3].copy_from_slice(&rgb6);
    }
    pal
}

fn authored_mouse_sha() -> Vec<u8> {
    let (w, h, count) = (55u16, 43u16, 517u16);
    let mut out = Vec::new();
    for v in [0u16, w, h, count] {
        out.extend(v.to_le_bytes());
    }
    let mut offset = 8u32 + u32::from(count) * 24;
    let mut payloads = Vec::new();
    for i in 0..count {
        let (rx, ry, rw, rh, pixels): (u16, u16, u16, u16, Vec<u8>) = if i == 0 {
            (0, 0, 4, 4, vec![1; 16])
        } else if (450..460).contains(&i) {
            // Centred authored Force Shield crosshair around (27, 21).
            let mut buf = vec![0u8; 15 * 15];
            for d in 0..15 {
                buf[7 * 15 + d] = 2;
                buf[d * 15 + 7] = 2;
            }
            (20, 14, 15, 15, buf)
        } else if (460..470).contains(&i) {
            // Centred authored refused X around (27, 21).
            let mut buf = vec![0u8; 15 * 15];
            for d in 0..15 {
                buf[d * 15 + d] = 3;
                buf[d * 15 + (14 - d)] = 3;
            }
            (20, 14, 15, 15, buf)
        } else {
            (0, 0, 1, 1, vec![1])
        };
        for v in [rx, ry, rw, rh] {
            out.extend(v.to_le_bytes());
        }
        out.extend(1u32.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(offset.to_le_bytes());
        offset += pixels.len() as u32;
        payloads.push(pixels);
    }
    for pixels in payloads {
        out.extend(pixels);
    }
    assert!(yr_formats::ShpFile::parse(&out).is_ok());
    out
}

fn shield_ticks(app: &App, id: u32) -> u32 {
    app.session.as_ref().unwrap().sim.building_shield_ticks(id)
}

fn kind_of(app: &App, name: &str) -> u16 {
    app.session
        .as_ref()
        .unwrap()
        .kinds
        .iter()
        .position(|k| k == name)
        .unwrap() as u16
}

fn charge_owner(app: &mut App, owner: u8) {
    for _ in 0..40 {
        if app.session.as_ref().unwrap().sim.force_shield_ready(owner) {
            return;
        }
        app.tick_session();
    }
    panic!("owner {owner} force shield did not charge");
}

fn authored_look_app(duration: u32, include_anim: bool, color_index: Option<i64>) -> (App, u32) {
    let mut rules_text = format!(
        "[MultiplayerDialogSettings]\nUnitCount=0\n\
         [General]\nBuildSpeed=0.001\nForceShieldRadius=4\nForceShieldDuration={duration}\n\
         ForceShieldBlackoutDuration=100\nForceShieldPlayFadeSoundTime=10\n{}\
         [AudioVisual]\n{}\
         [ColorAdd]\nNone=0,0,0\nStrongRed=31,0,0\nStrongGreen=0,63,0\nStrongBlue=0,0,31\n\
         HighRed=24,0,0\nHighGreen=0,56,0\nHighBlue=0,0,24\n\
         [Colors]\nGold=43,239,255\nRed=0,255,255\n[Sides]\nGDI=Americans\nNod=Russians\n\
         [Americans]\nColor=Gold\n[Russians]\nColor=Red\n\
         [BuildingTypes]\n0=GACNST\n1=GAPOWR\n2=GAREFN\n3=GAWEAP\n4=GAPILE\n5=GATECH\n\
         [VehicleTypes]\n0=AMCV\n1=CMIN\n2=MTNK\n[InfantryTypes]\n0=E1\n1=ENGINEER\n\
         [AircraftTypes]\n0=ORCA\n[SuperWeaponTypes]\n0=ForceShieldSpecial\n\
         [ForceShieldSpecial]\nType=ForceShield\nRechargeTime=.01\nIsPowered=true\n\
         SidebarImage=FORCICON\nFlashSidebarTabFrames=120\n\
         StartSound=ForceShieldStarting\nSpecialSound=ForceShieldFading\n",
        if include_anim {
            "ForceShieldInvokeAnim=FORCSHLD\n"
        } else {
            ""
        },
        color_index.map_or(String::new(), |i| format!("ForceShieldColor={i}\n")),
    );
    let mut art_text = String::from("[FORCSHLD]\nRate=450\nTranslucent=yes\nTranslucency=25\n");
    for (id, extra) in [
        (
            "GACNST",
            "Factory=BuildingType\nConstructionYard=yes\nUndeploysInto=AMCV\n",
        ),
        ("GAPOWR", "Power=200\nPrerequisite=GACNST\n"),
        ("GAREFN", "Prerequisite=GACNST\nCapturable=yes\n"),
        ("GAWEAP", "Prerequisite=GACNST\n"),
        ("GAPILE", "Prerequisite=GACNST\n"),
        (
            "GATECH",
            "Power=-50\nPrerequisite=GACNST\nSuperWeapon=ForceShieldSpecial\n",
        ),
    ] {
        rules_text.push_str(&format!(
            "[{id}]\nOwner=Americans\nStrength=400\nCost=100\nTechLevel=1\n{extra}"
        ));
        art_text.push_str(&format!("[{id}]\nFoundation=1x1\n"));
    }
    for (id, extra) in [
        ("AMCV", "DeploysInto=GACNST\n"),
        ("CMIN", "Harvester=yes\n"),
        ("MTNK", ""),
        ("E1", ""),
        ("ENGINEER", "Engineer=yes\n"),
        ("ORCA", ""),
    ] {
        rules_text.push_str(&format!(
            "[{id}]\nOwner=Americans,Russians\nStrength=100\nCost=100\nSpeed=4\nTechLevel=1\n{extra}"
        ));
    }
    let pal = authored_palette(&[(1, [20, 22, 10]), (2, [40, 10, 10]), (3, [10, 40, 10])]);
    let bldg = |idx| authored_shp(44, 44, &[vec![idx; 44 * 44], vec![0; 44 * 44]]);
    let unit = |w: u16| {
        let n = usize::from(w) * usize::from(w);
        authored_shp(w, w, &[vec![3; n], vec![0; n]])
    };
    let mut files = vec![
        ("RULESMD.INI".into(), rules_text.as_bytes().to_vec()),
        ("ARTMD.INI".into(), art_text.as_bytes().to_vec()),
        ("ISOTEM.PAL".into(), pal.clone()),
        ("UNITTEM.PAL".into(), pal),
        ("ANIM.PAL".into(), authored_palette(&[(1, [0, 63, 63])])),
        (
            "MOUSEPAL.PAL".into(),
            authored_palette(&[(1, [63, 63, 63]), (2, [0, 63, 63]), (3, [63, 0, 0])]),
        ),
        ("MOUSE.SHA".into(), authored_mouse_sha()),
        (
            "TEMPERATMD.INI".into(),
            b"[TileSet0000]\nFileName=Clear\nTilesInSet=1\n".to_vec(),
        ),
    ];
    for id in ["GACNST", "GAPOWR", "GAREFN", "GAPILE", "GATECH"] {
        files.push((format!("{id}.SHP"), bldg(1)));
    }
    files.push(("GAWEAP.SHP".into(), bldg(2)));
    files.push(("AMCV.SHP".into(), unit(16)));
    let mut tank_frames = vec![vec![3; 64]; 8];
    tank_frames.extend(vec![vec![0; 64]; 8]);
    files.push(("MTNK.SHP".into(), authored_shp(8, 8, &tank_frames)));
    for id in ["CMIN", "E1", "ENGINEER", "ORCA"] {
        files.push((format!("{id}.SHP"), unit(8)));
    }
    if include_anim {
        let mut dome = vec![0u8; 28 * 28];
        for y in 4..24 {
            for x in 4..24 {
                dome[y * 28 + x] = 1;
            }
        }
        files.push(("FORCSHLD.SHP".into(), authored_shp(28, 28, &vec![dome; 4])));
    }
    let mut tmp = [1u32, 1, 8, 4, 20]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    tmp.extend([0; 52]);
    tmp[61] = 13;
    tmp.extend([1; 16]);
    files.push(("CLEAR01.TEM".into(), tmp));
    let mut fs = AssetFs::from_files(files.clone());
    let rules = yr_rules::Rules::load(&IniFile::parse(&rules_text), &IniFile::parse(&art_text));
    let mut map = MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    )
    .unwrap();
    map.tiles = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| yr_formats::map::IsoTile {
                x,
                y,
                tile: Some(0),
                subtile: 0,
                level: 0,
            })
        })
        .collect();
    let mut session = yr_app::session::setup(&mut fs, &map, &rules, &[], 42).unwrap();
    session.sim.set_ai(None);
    let bank = yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(
        AssetFs::from_files(files),
        &map,
        &|| false,
    )
    .unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.frame_size = SIZE;
    app.pointer.inside = true;
    app.pointer.focused = true;
    app.map = Some(yr_render::RenderedMap {
        width: 1600,
        height: 1200,
        rgba: [30, 40, 30, 255]
            .into_iter()
            .cycle()
            .take(1600 * 1200 * 4)
            .collect(),
        terrain_coverage: None,
        lighting: None,
        summary: "Authored Force Shield look canvas".into(),
        origin_x: -600,
        origin_y: -200,
        scale: 1,
    });
    app.sprites = Some(std::cell::RefCell::new(bank));
    app.session = Some(session);
    place(&mut app, "GAPOWR", (18, 20), 200);
    place(&mut app, "GATECH", (20, 20), -50);
    let house = place(&mut app, "GAREFN", (22, 20), 0);
    (app, house)
}

fn pixel_at_cell(app: &App, cell: (f32, f32), offset: (i32, i32)) -> [u8; 4] {
    let mut frame = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    let map = app.map.as_ref().unwrap();
    let (mx, my) = map.cell_to_px(cell.0, cell.1);
    let (sx, sy) = app.camera.screen_point(&app.view, (mx, my));
    let x = sx.round() as i32 + offset.0;
    let y = sy.round() as i32 + offset.1;
    let at = ((y as u32 * SIZE.0 + x as u32) * 4) as usize;
    frame[at..at + 4].try_into().unwrap()
}

#[test]
fn force_shield_invoke_animation_plays_once_at_target_order_and_expiry() {
    let (mut app, house) = authored_look_app(20, true, Some(6));
    // Place a foreground structure directly south-east of the target to check painter order.
    place(&mut app, "GAWEAP", (23, 20), 0);
    charge(&mut app);
    app.sidebar_view.select(sidebar::Category::Defences);
    app.center_world_at((21.5, 20.5), (SIZE.0 - SIDEBAR_W, SIZE.1));

    let untinted_house = pixel_at_cell(&app, (22.5, 20.5), (0, 0));
    let untinted_fg = pixel_at_cell(&app, (23.5, 20.5), (0, 0));
    assert_ne!(untinted_house, [30, 40, 30, 255]);
    assert_ne!(untinted_fg, untinted_house);

    click_shield(&mut app);
    point_cell(&mut app, (22.5, 20.5), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::ForceShield);
    capture(&app, "force-shield-before-fire");

    click(&mut app);
    app.tick_session();
    let born = app.session.as_ref().unwrap().sim.tick();
    assert_eq!(app.effects.active.len(), 1, "one animation per shot");
    let anim = &app.effects.active[0];
    assert_eq!(anim.name, "FORCSHLD");
    assert_eq!(
        (anim.x, anim.y),
        (
            Fix::from_int(22) + Fix::from_raw(128),
            Fix::from_int(20) + Fix::from_raw(128)
        )
    );
    assert_eq!(anim.offset, (0.0, 0.0));
    assert_eq!(
        anim.foundation,
        Some(yr_app::effects::Foundation {
            cell: (22, 20),
            size: (1, 1),
        })
    );
    // Calling update twice on the same tick does not spawn a second clip.
    {
        let session = app.session.as_ref().unwrap();
        let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
        app.effects.update(session, &[], &mut bank);
    }
    assert_eq!(app.effects.active.len(), 1);

    // On the firing tick, the invoke animation blends at 25% translucency
    // (alpha 191) over the tinted target building.
    let at_centre = pixel_at_cell(&app, (22.5, 20.5), (0, 0));
    let tinted_house = [
        untinted_house[0],
        untinted_house[1],
        untinted_house[2].saturating_add(197),
        255,
    ];
    let blended = [
        ((u32::from(tinted_house[0]) * (255 - 191)) / 255) as u8,
        ((255 * 191 + u32::from(tinted_house[1]) * (255 - 191)) / 255) as u8,
        ((255 * 191 + u32::from(tinted_house[2]) * (255 - 191)) / 255) as u8,
        255,
    ];
    assert_eq!(
        at_centre, blended,
        "invoke animation blends above the tinted target"
    );
    // A point above the dome (dome covers dy -10..+10, building -37..+7)
    // shows the tinted target building itself.
    assert_eq!(
        pixel_at_cell(&app, (22.5, 20.5), (0, -25)),
        tinted_house,
        "the dome leaves the upper target pixels tinted without blending"
    );
    // At (+9, -5) both the target's dome and the foreground GAWEAP at (23, 20)
    // overlap: painter order puts GAWEAP in front of the target's animation.
    let fg_overlap = pixel_at_cell(&app, (22.5, 20.5), (9, -5));
    assert_eq!(
        fg_overlap,
        [
            untinted_fg[0],
            untinted_fg[1],
            untinted_fg[2].saturating_add(197),
            255
        ],
        "foreground building paints in front of the rear target's invoke animation"
    );
    capture(&app, "force-shield-while-shielded");

    // 4 frames at Rate=450 (2 ticks/frame) last ages 0..8 and expire at age 8.
    for _ in 0..7 {
        app.tick_session();
        assert_eq!(app.effects.active.len(), 1);
    }
    assert_eq!(app.session.as_ref().unwrap().sim.tick(), born + 7);
    app.tick_session();
    assert!(app.effects.active.is_empty(), "invoke animation expired");
    // Building remains tinted until cover ends, then returns to untinted.
    assert!(shield_ticks(&app, house) > 0);
    while shield_ticks(&app, house) > 0 {
        app.tick_session();
    }
    assert_eq!(pixel_at_cell(&app, (22.5, 20.5), (0, 0)), untinted_house);
    capture(&app, "force-shield-after-end");
}

#[test]
fn force_shield_tint_covers_exact_ticks_load_capture_and_undeploy() {
    let (mut app, house) = authored_look_app(15, true, Some(6));
    let yard_kind = kind_of(&app, "GACNST");
    let yard = {
        let s = app.session.as_mut().unwrap();
        let id = s.sim.next_id_peek();
        s.sim.step(&[Command::PlaceBuilding {
            kind: yard_kind,
            x: 19,
            y: 20,
            w: 1,
            h: 1,
            hp: 400,
            armor: 0,
            power: 0,
            owner: yr_sim::OWNER_PLAYER,
            role: yr_sim::Role::ConstructionYard,
        }]);
        id
    };
    charge(&mut app);
    app.center_world_at((21.0, 20.0), (SIZE.0 - SIDEBAR_W, SIZE.1));

    let untinted = pixel_at_cell(&app, (22.5, 20.5), (0, 0));
    let expected_tinted = [
        untinted[0],
        untinted[1],
        untinted[2].saturating_add(197),
        255,
    ];
    assert_ne!(untinted, expected_tinted);

    app.pending.push(Command::FireForceShield {
        owner: yr_sim::OWNER_PLAYER,
        x: 20,
        y: 20,
    });
    app.tick_session();
    assert_eq!(shield_ticks(&app, house), 15);
    assert_eq!(pixel_at_cell(&app, (22.5, 20.5), (0, 0)), expected_tinted);

    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let (mut loaded, _) = authored_look_app(15, true, Some(6));
    loaded.center_world_at((21.0, 20.0), (SIZE.0 - SIDEBAR_W, SIZE.1));
    yr_app::snapshot::restore(loaded.session.as_mut().unwrap(), &saved).unwrap();
    assert_eq!(
        pixel_at_cell(&loaded, (22.5, 20.5), (0, 0)),
        expected_tinted
    );

    // Capture a shielded enemy building: tint stays until cover expires.
    place_for(&mut loaded, yr_sim::OWNER_ENEMY, "GATECH", (10, 10), 200);
    let enemy_house = place_for(&mut loaded, yr_sim::OWNER_ENEMY, "GAREFN", (12, 10), 0);
    charge_owner(&mut loaded, yr_sim::OWNER_ENEMY);
    loaded.pending.push(Command::FireForceShield {
        owner: yr_sim::OWNER_ENEMY,
        x: 10,
        y: 10,
    });
    loaded.tick_session();
    assert!(shield_ticks(&loaded, enemy_house) > 0);
    let eng_kind = kind_of(&loaded, "ENGINEER");
    let eng_id = loaded.session.as_ref().unwrap().sim.next_id_peek();
    loaded.pending.extend([
        Command::Spawn {
            kind: eng_kind,
            x: Fix::from_int(12) + Fix::from_raw(128),
            y: Fix::from_int(11) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Foot,
            speed: Fix::from_int(2),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: eng_id,
            owner: yr_sim::OWNER_PLAYER,
        },
        Command::Engineer {
            id: eng_id,
            building: enemy_house,
            action: yr_sim::EngineerAction::Capture,
        },
    ]);
    loaded.center_world_at((12.5, 10.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    let captured = |app: &App| {
        app.session
            .as_ref()
            .unwrap()
            .sim
            .buildings()
            .iter()
            .any(|b| b.id == enemy_house && b.owner == yr_sim::OWNER_PLAYER)
    };
    for _ in 0..8 {
        loaded.tick_session();
        if captured(&loaded) {
            break;
        }
    }
    assert!(captured(&loaded));
    assert!(shield_ticks(&loaded, enemy_house) > 0);
    assert_eq!(
        pixel_at_cell(&loaded, (12.5, 10.5), (0, 0)),
        expected_tinted
    );
    while shield_ticks(&loaded, enemy_house) > 0 {
        loaded.tick_session();
    }
    assert_eq!(pixel_at_cell(&loaded, (12.5, 10.5), (0, 0)), untinted);

    // Undeploy the shielded yard into an AMCV while cover is active.
    let mcv_kind = {
        let s = app.session.as_mut().unwrap();
        if !s.kinds.iter().any(|k| k == "AMCV") {
            s.kinds.push("AMCV".into());
        }
        kind_of(&app, "AMCV")
    };
    assert_eq!(pixel_at_cell(&app, (19.5, 20.5), (0, 0)), expected_tinted);
    app.pending.push(Command::Undeploy {
        id: yard,
        building_kind: yard_kind,
        vehicle_kind: mcv_kind,
        vehicle: yr_sim::UnitSpec {
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 400,
            armor: 0,
            weapon: None,
            role: yr_sim::Role::Combat,
        },
        packing_ticks: 0,
        destination: None,
    });
    app.tick_session();
    let mcv = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|u| u.kind == mcv_kind)
        .expect("yard packed into AMCV");
    assert!(shield_ticks(&app, house) > 1);
    assert_eq!(
        pixel_at_cell(
            &app,
            (mcv.x.raw() as f32 / 256.0, mcv.y.raw() as f32 / 256.0),
            (0, 0),
        ),
        [40, 162, 40, 255]
    );

    while shield_ticks(&app, house) > 1 {
        app.tick_session();
    }
    assert_eq!(shield_ticks(&app, house), 1);
    assert_eq!(pixel_at_cell(&app, (22.5, 20.5), (0, 0)), expected_tinted);
    app.tick_session();
    assert_eq!(shield_ticks(&app, house), 0);
    assert_eq!(pixel_at_cell(&app, (22.5, 20.5), (0, 0)), untinted);
}

#[test]
fn force_shield_visuals_respect_sight_and_missing_art_or_color_add() {
    let (mut app, _) = authored_look_app(30, true, Some(6));
    place_for(&mut app, yr_sim::OWNER_ENEMY, "GATECH", (10, 10), 200);
    let enemy_house = place_for(&mut app, yr_sim::OWNER_ENEMY, "GAREFN", (12, 10), 0);
    let scout_kind = kind_of(&app, "MTNK");
    {
        let s = app.session.as_mut().unwrap();
        let mut sight = vec![0u8; s.kinds.len()];
        sight[usize::from(scout_kind)] = 4;
        s.sim.enable_exploration(sight);
    }
    app.center_world_at((12.0, 10.0), (SIZE.0 - SIDEBAR_W, SIZE.1));
    charge_owner(&mut app, yr_sim::OWNER_ENEMY);
    let hidden_bg = pixel_at_cell(&app, (12.5, 10.5), (0, 0));
    app.pending.push(Command::FireForceShield {
        owner: yr_sim::OWNER_ENEMY,
        x: 12,
        y: 10,
    });
    app.tick_session();
    assert!(shield_ticks(&app, enemy_house) > 0);
    assert!(app.effects.active.is_empty());
    assert_eq!(pixel_at_cell(&app, (12.5, 10.5), (0, 0)), hidden_bg);

    let scout_id = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.extend([
        Command::Spawn {
            kind: scout_kind,
            x: Fix::from_int(14),
            y: Fix::from_int(10),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: scout_id,
            owner: yr_sim::OWNER_PLAYER,
        },
    ]);
    app.tick_session();
    assert_eq!(
        pixel_at_cell(&app, (12.5, 10.5), (0, 0)),
        [81, 89, 40u8.saturating_add(197), 255]
    );

    let (mut broken, broken_house) = authored_look_app(20, false, Some(99));
    charge(&mut broken);
    broken.center_world_at((22.0, 20.0), (SIZE.0 - SIDEBAR_W, SIZE.1));
    let before = pixel_at_cell(&broken, (22.5, 20.5), (0, 0));
    broken.pending.push(Command::FireForceShield {
        owner: yr_sim::OWNER_PLAYER,
        x: 22,
        y: 20,
    });
    broken.tick_session();
    assert!(shield_ticks(&broken, broken_house) > 0);
    assert!(broken.effects.active.is_empty());
    assert_eq!(pixel_at_cell(&broken, (22.5, 20.5), (0, 0)), before);
}

#[test]
fn force_shield_presentation_preserves_simulation_hashes_and_saves() {
    let (mut presented, _) = authored_look_app(20, true, Some(6));
    let (mut bare, _) = authored_look_app(20, true, Some(6));
    bare.sprites = None;
    bare.map = None;

    let mut frame = vec![0u8; (SIZE.0 * SIZE.1 * 4) as usize];
    for tick in 0..40 {
        if tick == 10 {
            // Aim over own, enemy and bare ground on the presented app only.
            presented.aiming_power = Some(yr_sim::Power::Shield);
            for cell in [(22.5, 20.5), (14.5, 14.5), (20.5, 20.5)] {
                point_cell(&mut presented, cell, SIZE);
                let _ = presented.cursor_kind(SIZE);
            }
            presented.aiming_power = None;
            let fire = Command::FireForceShield {
                owner: yr_sim::OWNER_PLAYER,
                x: 22,
                y: 20,
            };
            presented.pending.push(fire);
            bare.pending.push(fire);
        }
        presented.tick_session();
        bare.tick_session();
        presented.compose(&mut frame, SIZE.0, SIZE.1);
        let ps = presented.session.as_ref().unwrap();
        let bs = bare.session.as_ref().unwrap();
        assert_eq!(
            ps.sim.state_hash(),
            bs.sim.state_hash(),
            "state hash diverged on tick {tick}"
        );
        assert_eq!(
            yr_app::snapshot::encode(ps).unwrap(),
            yr_app::snapshot::encode(bs).unwrap(),
            "save bytes diverged on tick {tick}"
        );
    }
}

#[test]
fn psychic_reveal_click_uses_the_second_cameo_and_keeps_the_shield() {
    use yr_sim::{Power, OWNER_PLAYER};
    let (mut app, _, _) = shield_app();
    let s = app.session.as_mut().unwrap();
    let ini = "[BuildingTypes]\n0=GAREFN\n\
         [GAREFN]\nSuperWeapon=Survey\n\
         [Survey]\nType=PsychicReveal\nRechargeTime=.003\n\
         [CombatDamage]\nPsychicRevealRadius=2";
    let rules = yr_rules::Rules::load(&IniFile::parse(ini), &Default::default());
    s.sim.configure_powers(&s.kinds, &rules, true);
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    s.power_cameos
        .insert(Power::Reveal, (60, 48, [17, 83, 115, 255].repeat(60 * 48)));
    app.sidebar_view.select(sidebar::Category::Defences);
    charge(&mut app);
    let (x, y) = sidebar::slot_origin(SIZE.0, 1);
    let pos = (f64::from(x + 28), f64::from(y + 33));
    let frame = sidebar_frame(&app);
    let at = ((y + 33) as usize * SIZE.0 as usize + (x + 28) as usize) * 4;
    assert_eq!(&frame[at..at + 4], &[17, 83, 115, 255]);
    click_at(&mut app, pos);
    assert_eq!(app.aiming_power, Some(Power::Reveal));
    app.escape_command_or_pause();
    assert_eq!(app.aiming_power, None);
    click_at(&mut app, pos);
    point_cell(&mut app, (16.5, 16.5), SIZE);
    click(&mut app);
    assert!(matches!(
        app.pending.as_slice(),
        [Command::FirePower {
            power: Power::Reveal,
            owner: OWNER_PLAYER,
            ..
        }]
    ));
    click_at(&mut app, pos);
    assert_eq!(app.aiming_power, None);
    app.tick_session();
    let sim = &app.session.as_ref().unwrap().sim;
    assert_eq!(sim.power_shots().len(), 1);
    assert!(sim.force_shield_ready(OWNER_PLAYER));
}

#[test]
fn iron_curtain_changes_bodies_without_changing_pick_ids() {
    use yr_sim::Power;
    let (mut app, house) = authored_look_app(20, false, None);
    let session = app.session.as_mut().unwrap();
    let ini = "[BuildingTypes]\n0=GAPOWR\n\
         [GAPOWR]\nSuperWeapon=Ward\n\
         [Ward]\nType=IronCurtain\nRechargeTime=.003\nRange=1.4\n\
         [CombatDamage]\nIronCurtainDuration=3";
    let rules = yr_rules::Rules::load(&IniFile::parse(ini), &Default::default());
    session.sim.configure_powers(&session.kinds, &rules, true);
    let tank = session.sim.next_id_peek();
    let kind = session.kinds.iter().position(|s| s == "MTNK").unwrap() as u16;
    session.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_int(21) + Fix::from_raw(128),
            y: Fix::from_int(20) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: tank,
            owner: yr_sim::OWNER_PLAYER,
        },
    ]);
    charge(&mut app);
    app.sidebar_view.select(sidebar::Category::Defences);
    app.center_world_at((21.5, 20.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    let samples = |app: &App| {
        [(22.5, 20.5), (21.5, 20.5)].map(|cell| {
            let color = pixel_at_cell(app, cell, (0, 0));
            let px = app.map.as_ref().unwrap().cell_to_px(cell.0, cell.1);
            let (x, y) = app.camera.screen_point(&app.view, px);
            (
                color,
                app.object_hits.borrow().at(app, (x.into(), y.into())),
            )
        })
    };
    let before = samples(&app);
    assert_eq!(before.map(|p| p.1), [Some(house), Some(tank)]);
    let mut control = app.session.as_ref().unwrap().sim.clone();
    control.step(&[]);
    let (x, y) = sidebar::slot_origin(SIZE.0, 1);
    click_at(&mut app, (f64::from(x + 30), f64::from(y + 20)));
    assert_eq!(app.aiming_power, Some(Power::Curtain));
    point_cell(&mut app, (22.5, 20.5), SIZE);
    click(&mut app);
    app.tick_session();
    std::mem::swap(&mut app.session.as_mut().unwrap().sim, &mut control);
    assert_eq!(samples(&app), before);
    capture(&app, "curtain-before");
    std::mem::swap(&mut app.session.as_mut().unwrap().sim, &mut control);
    let after = samples(&app);
    for ((color, id), (tinted, pick)) in before.into_iter().zip(after) {
        assert_eq!(pick, id);
        assert_eq!(tinted, [color[0] / 2, color[1] / 2, color[2] / 2, 255]);
    }
    capture(&app, "curtain-covered");
    for _ in 0..3 {
        app.tick_session();
    }
    assert_eq!(samples(&app), before);
}

#[test]
fn public_powers_warn_off_tab_and_scroll_past_two_clickable_slots() {
    use yr_sim::{Power, OWNER_ENEMY, OWNER_PLAYER};
    let mut app = defence_app(8);
    let s = app.session.as_mut().unwrap();
    let rules = yr_rules::Rules::load(
        &IniFile::parse(
            "[BuildingTypes]\n0=GAREFN\n1=Post\n2=Station\n\
        [GAREFN]\nSuperWeapon=Survey\n[Post]\nSuperWeapon=Cover\n[Station]\nSuperWeapon=Storm\n\
        [Survey]\nType=PsychicReveal\nRechargeTime=.003\n\
        [Cover]\nType=IronCurtain\nRange=1.4\nShowTimer=yes\nRechargeTime=.003\n\
        [Storm]\nType=LightningStorm\nShowTimer=yes\nRechargeTime=1\n\
        [CombatDamage]\nIronCurtainDuration=3\nPsychicRevealRadius=2",
        ),
        &Default::default(),
    );
    s.kinds.extend(["Post".into(), "Station".into()]);
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    s.sim.configure_powers(&s.kinds, &rules, true);
    s.power_labels.insert(Power::Storm, "Storm".into());
    s.power_labels.insert(Power::Curtain, "Cover".into());
    place(&mut app, "Post", (13, 14), 1000);
    let s = app.session.as_mut().unwrap();
    let kind = s.kinds.iter().position(|k| k == "Station").unwrap() as u16;
    let device = s.sim.next_id_peek();
    s.step(&[Command::PlaceBuilding {
        kind,
        x: 10,
        y: 10,
        w: 1,
        h: 1,
        hp: 100,
        power: 0,
        armor: 0,
        owner: OWNER_ENEMY,
        role: yr_sim::Role::Combat,
    }]);
    assert!(s.sight().contact(device).is_some());
    assert!(s
        .sim
        .power_warnings()
        .contains(&(Power::Storm, OWNER_ENEMY)));
    assert_eq!(s.sim.public_timers().len(), 2);
    assert!(!s.sim.power_ready(OWNER_PLAYER, Power::Storm));
    let world = |app: &App| {
        sidebar_frame_on(app, sidebar::Category::Vehicles)
            .as_chunks::<{ SIZE.0 as usize * 4 }>()
            .0
            .iter()
            .flat_map(|row| row[..(SIZE.0 - SIDEBAR_W) as usize * 4].iter().copied())
            .collect::<Vec<_>>()
    };
    if std::env::var_os("OPENYR_WORLD_FEEDBACK_PROOF").is_some() {
        app.map.as_mut().unwrap().rgba = [30, 40, 30, 255].repeat(1600 * 1200);
        app.sidebar_view.select(sidebar::Category::Defences);
        capture(&app, "device-clock");
    }
    let announced = world(&app);
    assert!(announced.iter().any(|&b| b != 0));
    charge(&mut app);
    let s = app.session.as_ref().unwrap();
    let mut view: sidebar::View = sidebar::Category::Defences.into();
    let powers: Vec<_> = sidebar::entries(s, sidebar::Category::Defences)
        .filter_map(|e| match e {
            sidebar::Entry::Power(p) => Some(p),
            _ => None,
        })
        .collect();
    assert_eq!(powers, [Power::Shield, Power::Reveal, Power::Curtain]);
    assert!(view.scroll(s, 352, 1));
    assert_eq!(
        sidebar::power_at(SIZE.0, 352, s, view, shield_pos()),
        Some(Power::Curtain)
    );
    let s = app.session.as_mut().unwrap();
    s.step(&[Command::Destroy { id: device }]);
    assert!(s.sim.power_warnings().is_empty());
    assert_eq!(s.sim.public_timers().len(), 1);
    assert_ne!(world(&app), announced);
}
