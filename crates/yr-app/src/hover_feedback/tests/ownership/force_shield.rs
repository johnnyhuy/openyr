use super::*;
use yr_app::session::Outcome;

const SIZE: (u32, u32) = (800, 600);
const RULES: &str = "[BuildingTypes]\n0=GATECH\n[GATECH]\nSuperWeapon=ForceShieldSpecial\n\
[ForceShieldSpecial]\nType=ForceShield\nRechargeTime=.01\nIsPowered=true\nSidebarImage=FORCICON\n\
[General]\nForceShieldRadius=4\nForceShieldDuration=500\nForceShieldBlackoutDuration=1000\n";

fn place(app: &mut App, name: &str, cell: (u16, u16), power: i64) -> u32 {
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
        owner: yr_sim::OWNER_PLAYER,
        role: yr_sim::Role::Combat,
    }]);
    id
}

/// An authored lab, plant and house. The lab kind is appended to the
/// session kind table, then armed with an authored nine tick recharge.
fn shield_app() -> (App, u32, u32) {
    let (mut app, _, _) = scene(SIZE);
    {
        let s = app.session.as_mut().unwrap();
        s.sim.set_ai(None);
        s.kinds.push("GATECH".into());
        let kinds = s.kinds.clone();
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(RULES),
            &yr_formats::IniFile::default(),
        );
        s.sim.configure_force_shield(&kinds, &rules);
        assert!(s.sim.force_shield_enabled());
    }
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
    let pos = shield_pos();
    click_at(app, pos);
}

fn fire_pending(app: &App) -> bool {
    app.pending.iter().any(
        |c| matches!(c, Command::FireForceShield { owner, .. } if *owner == yr_sim::OWNER_PLAYER),
    )
}

fn sidebar_frame(app: &App) -> Vec<u8> {
    let session = app.session.as_ref().unwrap();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    sidebar::draw(&mut frame, SIZE.0, SIZE.1, session, app.sidebar_view, None);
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
                point_cell(&mut app, (12.0, 12.0), SIZE);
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
                // Radar strip at the top of the sidebar.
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

#[test]
fn force_shield_off_map_click_keeps_targeting_and_shroud_is_allowed() {
    let (mut app, _lab, house) = shield_app();
    charge(&mut app);
    click_shield(&mut app);
    point_cell(&mut app, (100.0, 100.0), SIZE);
    click(&mut app);
    assert!(app.pending.is_empty(), "an off map click spent the charge");
    // The player is still targeting, so an on map click now fires.
    point_cell(&mut app, (22.0, 20.0), SIZE);
    click(&mut app);
    assert!(fire_pending(&app), "an off map click ended targeting");
    app.tick_session();
    assert!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .building_shield_ticks(house)
            > 0
    );
    println!("An off map click keeps targeting and a later on map click fires.");
}
