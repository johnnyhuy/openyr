//! Guard, scatter and cheer, the tenth team, the camera keys and Space.
use super::*;
use winit::keyboard::ModifiersState;
use yr_app::cursor::Kind;
use yr_sim::{GuardPost, OWNER_PLAYER};

const SIZE: (u32, u32) = (1280, 800);

fn saved(app: &App) -> Vec<u8> {
    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap()
}

fn notice(app: &App) -> Option<&str> {
    app.order_feedback.message(Instant::now())
}

fn step(app: &mut App, commands: &[Command]) {
    app.session.as_mut().unwrap().step(commands);
}

#[test]
fn g_and_x_order_the_selection_and_c_every_soldier() {
    let mut app = radar_order_scene();
    let own: Vec<u32> = app.selected.iter().copied().collect();
    let before = saved(&app);
    for (code, text) in [(KeyCode::KeyG, "Guard"), (KeyCode::KeyX, "Scatter")] {
        app.attack_move = true;
        press_key(&mut app, code);
        let expected: Vec<_> = (own.iter())
            .map(|&id| match code {
                KeyCode::KeyG => Command::Guard { id, post: None },
                _ => Command::Scatter { id },
            })
            .collect();
        assert_eq!(app.pending, expected);
        assert!(!app.attack_move);
        let sent = format!("{text} order sent (2 units)");
        assert_eq!(notice(&app), Some(sent.as_str()));
        app.pending.clear();
        app.control = true;
        press_key(&mut app, code);
        app.control = false;
        assert!(app.pending.is_empty());
    }
    press_key(&mut app, KeyCode::KeyC);
    assert!(app.pending.is_empty(), "no soldier on the field");
    assert_eq!(notice(&app), Some("Nobody can cheer now"));
    assert_eq!(saved(&app), before);
    let id = app.session.as_ref().unwrap().sim.next_id_peek();
    let owner = OWNER_PLAYER;
    let soldier = Command::Spawn {
        kind: 0,
        x: Fix::from_int(12),
        y: Fix::from_int(12),
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    };
    step(&mut app, &[soldier, Command::AssignOwner { id, owner }]);
    app.selected.clear();
    press_key(&mut app, KeyCode::KeyC);
    assert_eq!(app.pending, [Command::Cheer]);
    app.pending.clear();
    step(&mut app, &[Command::Cheer]);
    press_key(&mut app, KeyCode::KeyC);
    assert!(app.pending.is_empty(), "too soon");
    for (code, text) in [
        (KeyCode::KeyG, "No selected unit can guard"),
        (KeyCode::KeyX, "No selected unit can scatter"),
    ] {
        press_key(&mut app, code);
        assert!(app.pending.is_empty());
        assert_eq!(notice(&app), Some(text));
    }
}

/// A player who moved Attack Move to G loses nothing.
#[test]
fn g_stays_with_attack_move_where_the_player_put_it() {
    let mut app = radar_order_scene();
    app.menu.settings.attack_key = yr_app::menu::options::AttackKey::G;
    press_key(&mut app, KeyCode::KeyG);
    assert!(app.attack_move && app.pending.is_empty());
    press_key(&mut app, KeyCode::KeyX);
    assert_eq!(app.pending.len(), 2);
}

#[test]
fn control_alt_and_a_click_guard_what_is_under_the_pointer() {
    let (mut app, own, enemy) = scene(SIZE);
    let post = |app: &mut App, cell: (f32, f32)| {
        point_cell(app, cell, SIZE);
        app.modifiers_changed(ModifiersState::CONTROL | ModifiersState::ALT);
        let action = app.world_action(app.cursor).unwrap();
        click(app);
        app.modifiers_changed(ModifiersState::empty());
        let pending = std::mem::take(&mut app.pending);
        assert_eq!(pending, action.commands);
        (action.cursor, pending)
    };
    let centre = |v: i32| Fix::from_int(v) + Fix::from_raw(128);
    let guard = |post| (Kind::Guard, vec![Command::Guard { id: own, post }]);
    let place = |x, y| Some(GuardPost::Place(centre(x), centre(y)));
    assert_eq!(post(&mut app, (12.5, 9.5)), guard(place(12, 9)));
    assert_eq!(notice(&app), Some("Guard order sent (1 unit)"));
    // What belongs to somebody else is no more than the place where it is.
    assert_eq!(post(&mut app, (8.0, 4.0)), guard(place(8, 4)));
    let owner = OWNER_PLAYER;
    step(&mut app, &[Command::AssignOwner { id: enemy, owner }]);
    let friend = Some(GuardPost::Object(enemy));
    assert_eq!(post(&mut app, (8.0, 4.0)), guard(friend));
    let yard = (app.session.as_ref().unwrap().sim.buildings().iter())
        .find(|b| b.owner == OWNER_PLAYER)
        .map(|b| (b.id, b.centre()))
        .unwrap();
    let at = (
        yard.1 .0.raw() as f32 / 256.0,
        yard.1 .1.raw() as f32 / 256.0,
    );
    assert_eq!(post(&mut app, at), guard(Some(GuardPost::Object(yard.0))));
    // The body of a unit counts as well as its cell.
    for (owner, post) in [(OWNER_PLAYER, friend), (yr_sim::OWNER_ENEMY, place(8, 4))] {
        step(&mut app, &[Command::AssignOwner { id: enemy, owner }]);
        let session = app.session.as_ref().unwrap();
        let hit = yr_app::interaction::PointerHit {
            ground: (8.5, 4.5),
            unit: Some(enemy),
        };
        let shown = [(enemy, (8.5, 4.5))];
        let frame = yr_app::interaction::UnitPositions::Drawn(&shown);
        let action = yr_app::interaction::guard_at(session, frame, &app.selected, hit);
        assert_eq!((action.cursor, action.commands), guard(post));
    }
    // Without Alt the click still attacks, and a miner has no guard to keep.
    point_cell(&mut app, (12.5, 9.5), SIZE);
    app.control = true;
    assert_ne!(app.world_action(app.cursor).unwrap().cursor, Kind::Guard);
    app.control = false;
    let role = yr_sim::Role::Harvester;
    step(&mut app, &[Command::AssignRole { id: own, role }]);
    assert_eq!(post(&mut app, (12.5, 9.5)), (Kind::Blocked, vec![]));
    assert_eq!(notice(&app), Some("No selected unit can act here"));
    app.selected.clear();
    assert_eq!(post(&mut app, (12.5, 9.5)).0, Kind::Pointer);
}

#[test]
fn the_tenth_team_is_on_zero() {
    let (mut app, own, _) = scene(SIZE);
    app.control = true;
    press_key(&mut app, KeyCode::Digit0);
    app.control = false;
    assert_eq!(
        app.groups.message(Instant::now()),
        Some("Assigned team 0 (1 unit)")
    );
    assert_eq!(app.groups.number(own), Some(0));
    app.selected.clear();
    press_key(&mut app, KeyCode::Digit0);
    assert_eq!(app.selected, BTreeSet::from([own]));
    press_key(&mut app, KeyCode::Digit9);
    assert_eq!(app.groups.message(Instant::now()), Some("Team 9 is empty"));
}

#[test]
fn f_keys_store_and_recall_four_views_outside_the_match() {
    let (mut app, _, _) = scene(SIZE);
    let map = app.map.as_mut().unwrap();
    (map.width, map.height) = (12_000, 8_000);
    let before = saved(&app);
    let keys = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4];
    press_key(&mut app, KeyCode::F1);
    assert_eq!(notice(&app), Some("View 1 is empty"));
    for (n, key) in keys.into_iter().enumerate() {
        (app.view.cam_x, app.view.cam_y) = (1_000.0 * (n + 1) as f32, 500.0 * (n + 1) as f32);
        app.control = true;
        press_key(&mut app, key);
        app.control = false;
    }
    assert_eq!(notice(&app), Some("View 4 stored"));
    let middle = |app: &App| {
        let width = (SIZE.0 - SIDEBAR_W) as f32;
        (
            app.view.cam_x + width / (2.0 * app.view.zoom),
            app.view.cam_y + SIZE.1 as f32 / (2.0 * app.view.zoom),
        )
    };
    let half = ((SIZE.0 - SIDEBAR_W) as f32 / 2.0, SIZE.1 as f32 / 2.0);
    for zoom in [1.0, 2.0] {
        app.view.zoom = zoom;
        for (n, key) in keys.into_iter().enumerate() {
            press_key(&mut app, key);
            let (x, y) = middle(&app);
            let n = (n + 1) as f32;
            assert!((x - 1_000.0 * n - half.0).abs() < 1.0, "{x}");
            assert!((y - 500.0 * n - half.1).abs() < 1.0, "{y}");
        }
    }
    assert!(app.pending.is_empty());
    assert_eq!(saved(&app), before);
}

/// The sounds have their names from the map or the rules.
#[test]
fn guard_scatter_and_cheer_play_the_sounds_of_the_rules() {
    let dir = PreferenceDirectory::new();
    let out = dir.0.join("capture");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(
        dir.0.join("RULESMD.INI"),
        b"[AudioVisual]\nGuardSound=Shield\nScatterSound=Apart\nCheerSound=Hooray\n",
    )
    .unwrap();
    std::fs::write(
        dir.0.join("SOUNDMD.INI"),
        b"[Shield]\nSounds=tone\n[Apart]\nSounds=tone\n[Hooray]\nSounds=tone\n",
    )
    .unwrap();
    std::fs::write(dir.0.join("plain.map"), "").unwrap();
    let wav = yr_formats::audio::encode_wav(&yr_formats::audio::Pcm {
        sample_rate: 22050,
        channels: 1,
        samples: vec![16000; 10],
    })
    .unwrap();
    std::fs::write(dir.0.join("tone.wav"), wav).unwrap();
    let mut app = radar_order_scene();
    let id = app.session.as_ref().unwrap().sim.next_id_peek();
    let owner = OWNER_PLAYER;
    let soldier = Command::Spawn {
        kind: 0,
        x: Fix::from_int(12),
        y: Fix::from_int(12),
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ONE,
        hp: 100,
        armor: 0,
        weapon: None,
    };
    step(&mut app, &[soldier, Command::AssignOwner { id, owner }]);
    let audio = yr_app::audio::AudioScene::capture(
        dir.0.to_str().unwrap(),
        "plain.map",
        app.session.as_ref().unwrap(),
        out.to_str().unwrap(),
    );
    app.audio = Some(audio.unwrap());
    for code in [KeyCode::KeyG, KeyCode::KeyX, KeyCode::KeyC] {
        press_key(&mut app, code);
        for _ in 0..3 {
            app.tick_session();
        }
    }
    app.audio.take().unwrap().finish().unwrap();
    let log = std::fs::read_to_string(out.join("audio-cues.tsv")).unwrap();
    let played: Vec<_> = (log.lines())
        .filter_map(|line| line.split('\t').nth(2))
        .filter(|name| ["Shield", "Apart", "Hooray"].contains(name))
        .collect();
    assert_eq!(played, ["Shield", "Apart", "Hooray"]);
}
