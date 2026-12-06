use super::*;

#[cfg(unix)]
#[test]
fn preferences_storage_preserves_a_preexisting_temporary_symlink_and_its_target() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new();
    let path = dir.0.join("interface.json");
    let old_temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let unrelated = dir.0.join("unrelated.txt");
    let original = b"unrelated user data must survive a preference write";
    std::fs::write(&unrelated, original).unwrap();
    symlink(&unrelated, &old_temporary).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.preferences_path = Some(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Controls);
    app.apply_menu_effect(Effect::EdgeScroll);
    assert_eq!(
        std::fs::read(&unrelated).unwrap(),
        original,
        "preexisting temporary symlink cannot redirect/truncate the write"
    );
    assert!(std::fs::symlink_metadata(&old_temporary)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(std::fs::symlink_metadata(&path).unwrap().is_file());
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(reopened.menu.edge_scroll);
    assert_eq!(app.menu.page, Page::Controls);
    println!("Actual EdgeScroll preference route preserves unrelated symlink-target bytes and publishes a regular interface.json.");
}

#[test]
fn preferences_storage_publication_error_returns_to_controls_and_allows_retry() {
    let dir = Scratch::new();
    let path = dir.0.join("interface.json");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("keep"), b"protected destination").unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.preferences_path = Some(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Controls);
    app.apply_menu_effect(Effect::EdgeScroll);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(
        std::fs::read(path.join("keep")).unwrap(),
        b"protected destination"
    );
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    let effect = app.menu.escape();
    app.apply_menu_effect(effect);
    assert_eq!(app.menu.page, Page::Controls);
    // Remove only the fixture's owned obstruction, then use the same UI route.
    std::fs::remove_file(path.join("keep")).unwrap();
    std::fs::remove_dir(&path).unwrap();
    app.apply_menu_effect(Effect::EdgeScroll);
    assert_eq!(app.menu.page, Page::Controls);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(!reopened.menu.edge_scroll);
    println!("Actual failed EdgeScroll write preserves the destination, recovers to Controls, and retries successfully after the owned obstruction is removed.");
}

#[test]
fn original_options_controls_persist_and_route_the_attack_shortcut() {
    use yr_app::menu::{
        options::{AttackKey, Slider},
        Button,
    };
    let temp = Scratch::new();
    let path = temp.0.join("interface.json");
    std::fs::write(&path, br#"{"muted":false,"zoom":100}"#).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.read_preferences_file(path.clone());
    app.menu.front = true;
    app.menu.set(Page::Main);
    click(&mut app, Button::Controls);
    assert_eq!(app.menu.page, Page::Options);
    click(&mut app, Button::Tooltips);
    let layout = Layout::for_state(&app.menu, app.camera_size().0, app.camera_size().1);
    let point = |x: i32, y: i32| {
        (
            layout.origin.0 + f64::from(x) * layout.scale,
            layout.origin.1 + f64::from(y) * layout.scale,
        )
    };
    app.cursor = point(125, 478);
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    assert_eq!(app.menu.settings.volume, [0, 10, 10]);
    app.pointer_moved(point(175, 478));
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert!(app.menu.settings.volume[0] > 0 && app.menu.settings.volume[0] < 10);
    app.menu.focus = app
        .menu
        .buttons()
        .iter()
        .position(|&(b, _)| b == Button::Slider(Slider::Sound))
        .unwrap();
    app.menu.keyboard_focus = true;
    app.menu_key_code(KeyCode::ArrowLeft, None, false);
    assert_eq!(app.menu.settings.volume[1], 9);
    click(&mut app, Button::Keyboard);
    click(&mut app, Button::NewKey);
    app.menu_key_code(KeyCode::F5, None, false);
    assert!(app.menu.reserved_key && !app.menu.buttons().contains(&(Button::AssignKey, true)));
    click(&mut app, Button::NewKey);
    app.menu_key_code(KeyCode::KeyU, Some("u"), false);
    click(&mut app, Button::AssignKey);
    assert_eq!(app.menu.settings.attack_key, AttackKey::U);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path);
    assert!(!reopened.menu.settings.tooltips);
    assert_eq!(reopened.menu.settings.volume, app.menu.settings.volume);
    assert_eq!(reopened.menu.settings.attack_key, AttackKey::U);
    reopened.menu.set(Page::Save);
    let key = |app: &mut App, code, repeat| {
        app.keyboard_input(
            PhysicalKey::Code(code),
            ElementState::Pressed,
            Some("u"),
            repeat,
            false,
        )
    };
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(reopened.menu.name.ends_with('u') && !reopened.attack_move);
    reopened.suppress_held_keys();
    reopened.menu.set(Page::Closed);
    key(&mut reopened, KeyCode::KeyU, true);
    assert!(!reopened.attack_move);
    key(&mut reopened, KeyCode::KeyA, false);
    assert!(!reopened.attack_move);
    reopened.super_key = true;
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(!reopened.attack_move);
    reopened.super_key = false;
    key(&mut reopened, KeyCode::KeyU, false);
    assert!(reopened.attack_move);
    click(&mut app, Button::ResetKeys);
    assert_eq!(app.menu.settings.attack_key, AttackKey::A);
    click(&mut app, Button::Back);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Main);
}
