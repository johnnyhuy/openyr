use super::*;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use yr_app::menu::Button;

mod match_result;
mod named_load;
mod quickload;
mod score_screen;

const SCRATCH_ATTEMPTS: usize = 32;

#[derive(Debug)]
pub(crate) struct Scratch(pub(crate) PathBuf);
impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self::claim(&std::env::temp_dir(), &NEXT).expect("create menu-flow scratch directory")
    }

    fn claim(root: &Path, next: &AtomicU64) -> io::Result<Self> {
        for _ in 0..SCRATCH_ATTEMPTS {
            let serial = next.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("openyr-menu-flow-{}-{serial}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no unused menu-flow scratch directory after 32 attempts",
        ))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn scratch_collision_preserves_existing_and_parallel_owners() {
    let root = Scratch::new();
    let claim = || Scratch::claim(&root.0, &AtomicU64::new(0)).unwrap();
    let existing = claim();
    let sentinel = existing.0.join("keep");
    std::fs::write(&sentinel, b"existing fixture").unwrap();
    std::thread::scope(|scope| {
        let a = scope.spawn(claim);
        let b = scope.spawn(claim);
        let (a, b) = (a.join().unwrap(), b.join().unwrap());
        assert_ne!(a.0, b.0);
        let other = b.0.join("keep");
        std::fs::write(&other, b"parallel fixture").unwrap();
        let released = a.0.clone();
        drop(a);
        assert!(!released.exists());
        assert_eq!(std::fs::read(other).unwrap(), b"parallel fixture");
    });
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"existing fixture");
    assert_eq!(std::fs::read_dir(&root.0).unwrap().count(), 1);
    println!(
        "Concurrent claims skipped an occupied candidate and cleaned up their own directories."
    );
}

#[test]
fn scratch_retries_stop_at_the_candidate_limit() {
    let root = Scratch::new();
    let next = AtomicU64::new(0);
    let occupied: Vec<_> = (0..SCRATCH_ATTEMPTS)
        .map(|_| Scratch::claim(&root.0, &next).unwrap())
        .collect();
    let retry = AtomicU64::new(0);
    let error = Scratch::claim(&root.0, &retry).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(retry.load(Ordering::Relaxed), SCRATCH_ATTEMPTS as u64);
    assert!(occupied.iter().all(|dir| dir.0.is_dir()));
    assert_eq!(
        std::fs::read_dir(&root.0).unwrap().count(),
        SCRATCH_ATTEMPTS
    );
    println!("All 32 occupied candidates remained intact after retries stopped.");
}

fn click(app: &mut App, button: Button) {
    let index = app
        .menu
        .buttons()
        .iter()
        .position(|b| b.0 == button)
        .unwrap();
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    let (x, y, _, _) = layout.button(index, button);
    app.cursor = (
        layout.origin.0 + f64::from(x + 10) * layout.scale,
        layout.origin.1 + f64::from(y + 10) * layout.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
}
fn proof(app: &App, name: &str) {
    let Some(out) = std::env::var_os("OPENYR_MENU_PROOF") else {
        return;
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let session = app.session.as_ref().unwrap();
    let hash = session.sim.state_hash();
    let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
    app.compose(&mut frame, WIN_W, WIN_H);
    std::fs::write(
        out.join(format!("{name}.png")),
        yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
    )
    .unwrap();
    std::fs::write(
        out.join(format!("{name}.txt")),
        format!(
            "page={:?}\ntick={}\nhash={hash:016x}\nzoom={}\nmuted={}\npending={}\n",
            app.menu.page,
            session.sim.tick(),
            app.menu.zoom,
            app.menu.muted,
            app.pending.len()
        ),
    )
    .unwrap();
    assert_eq!(
        hash,
        session.sim.state_hash(),
        "drawing never changes the match"
    );
}
fn finish_load(app: &mut App) {
    // Retail reconstruction competes with corpus/capture tests. Match the
    // front-menu loader's bounded budget while retaining every state check.
    let deadline = Instant::now() + Duration::from_secs(180);
    while app.load_job.is_some() {
        app.poll_menu_load();
        assert!(Instant::now() < deadline, "match load timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn retail_long_save_name_edits_preserve_the_complete_filename_and_match() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.save_path = temp.0.join("quicksave.oyrsave");
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    app.open_menu(Page::Save);
    app.menu.name.clear();
    app.menu_key_code(KeyCode::KeyW, Some(&"W".repeat(47)), false);
    app.menu_key_code(KeyCode::KeyA, Some("A"), false);
    assert_eq!(app.menu.name, format!("{}A", "W".repeat(47)));
    app.menu_key_code(KeyCode::Backspace, None, false);
    app.menu_key_code(KeyCode::KeyB, Some("B"), false);
    let name = format!("{}B", "W".repeat(47));
    assert_eq!(app.menu.name, name);
    app.menu_key_code(KeyCode::KeyZ, Some("Z"), false);
    assert_eq!(app.menu.name, name, "the input limit is unchanged");
    assert!(!app.advance_clock(Instant::now() + Duration::from_secs(3600)));
    assert!(app.pending.is_empty());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    app.menu_key_code(KeyCode::Enter, None, false);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(app.save_path, temp.0.join(format!("{name}.oyrsave")));
    assert_eq!(std::fs::read(&app.save_path).unwrap(), saved);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    if let Some(out) = std::env::var_os("OPENYR_SAVE_EDIT_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("fixture.oyrsave"), &saved).unwrap();
    }
    println!("Long-name append/backspace/input cap and actual full-filename save passed; complete match/file bytes unchanged.");
}

#[test]
fn retail_saved_load_success_is_visible_only_after_committing_the_match() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let path = temp.0.join("Checkpoint 07.oyrsave");
    std::fs::write(&path, &saved).unwrap();
    app.start_menu_load(Some(path.clone()));
    assert!(app.order_feedback.message(Instant::now()).is_none());
    finish_load(&mut app);
    assert!(!app.menu.visible());
    assert_eq!(app.save_path, path);
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Match loaded (tick 1): Checkpoint 07")
    );
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    assert!(app.selected.is_empty() && app.pending.is_empty());
    let now = Instant::now();
    for size in [(640, 480), (800, 600), (1280, 800)] {
        let (w, h) = size;
        app.frame_size = size;
        let mut with = vec![0; (w * h * 4) as usize];
        app.compose_at(&mut with, w, h, now);
        let notice = std::mem::take(&mut app.order_feedback);
        let mut without = vec![0; with.len()];
        app.compose_at(&mut without, w, h, now);
        let differences: Vec<_> = with
            .as_chunks::<4>()
            .0
            .iter()
            .zip(without.as_chunks::<4>().0)
            .enumerate()
            .filter_map(|(i, (a, b))| (a != b).then_some((i as u32 % w, i as u32 / w)))
            .collect();
        assert!(
            !differences.is_empty(),
            "load confirmation must actually paint"
        );
        assert!(differences
            .iter()
            .all(|&(x, y)| x < w - SIDEBAR_W && y < 64));
        if let Some(out) = std::env::var_os("OPENYR_LOAD_SUCCESS_PROOF") {
            let out = PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            for (label, frame) in [("notice", &with), ("cleared", &without)] {
                std::fs::write(
                    out.join(format!("{w}x{h}-{label}.png")),
                    yr_render::png::encode_rgba(w, h, frame),
                )
                .unwrap();
            }
            std::fs::write(out.join("fixture.oyrsave"), &saved).unwrap();
        }
        app.order_feedback = notice;
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
    }
    app.open_menu(Page::Pause);
    assert!(app.order_feedback.message(Instant::now()).is_none());
    // A failed load cannot report success or replace the retained match.
    let corrupt = temp.0.join("Damaged.oyrsave");
    std::fs::write(&corrupt, b"damaged").unwrap();
    app.start_menu_load(Some(corrupt));
    finish_load(&mut app);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert!(app.order_feedback.message(Instant::now()).is_none());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    app.start_menu_load(Some(path.clone()));
    app.apply_menu_effect(Effect::CancelLoad);
    finish_load(&mut app);
    assert!(app.order_feedback.message(Instant::now()).is_none());
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    // Restart/new setup uses the same prepared-match path without a saved slot.
    app.start_menu_load(None);
    finish_load(&mut app);
    assert!(app.order_feedback.message(Instant::now()).is_none());
    app.menu.front = true;
    app.menu.set(Page::Load);
    app.apply_menu_effect(Effect::Commit(Intent::Load(path)));
    finish_load(&mut app);
    assert!(!app.menu.front && !app.menu.visible());
    assert_eq!(
        app.order_feedback.message(Instant::now()),
        Some("Match loaded (tick 1): Checkpoint 07")
    );
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    println!("Pause/front saved load confirmation painted at three sizes after commit; failure/cancel/restart stayed silent; complete restored save bytes unchanged.");
}

#[test]
fn retail_quicksave_clears_modal_input_on_success_and_failure() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    app.session.as_mut().unwrap().sim.set_ai(None);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    let id = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|u| u.owner == yr_sim::OWNER_PLAYER && u.hp > 0)
        .unwrap()
        .id;
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let blocked = temp.0.join("not-a-directory");
    std::fs::write(&blocked, b"keep").unwrap();
    for failed in [false, true] {
        for mode in ["attack-move", "repair", "sell", "placement"] {
            app.menu.set(Page::Closed);
            app.pointer.focused = true;
            app.selected = [id].into();
            app.control = true;
            app.group_key(
                KeyCode::Digit1,
                ElementState::Pressed,
                false,
                Instant::now(),
            );
            assert!(app.groups.message(Instant::now()).is_some());
            app.pending = vec![Command::Stop { id }];
            let pending = app.pending.clone();
            app.attack_move = mode == "attack-move";
            app.placing = (mode == "placement").then_some(0);
            app.service_mode = match mode {
                "repair" => ServiceMode::Repair,
                "sell" => ServiceMode::Sell,
                _ => ServiceMode::None,
            };
            app.shift = true;
            app.control = true;
            app.keys = [KeyCode::ArrowRight, KeyCode::KeyA].into();
            app.left_down = Some((200.0, 200.0));
            app.right_down = Some((200.0, 200.0));
            app.right_panning = true;
            app.radar_drag = true;
            let old_target = temp.0.join("previous.oyrsave");
            app.save_path = old_target.clone();
            let path = if failed {
                blocked.join("save.oyrsave")
            } else {
                temp.0.join(format!("{mode}.oyrsave"))
            };
            // This is the same entry point as the live F5 handler.
            app.save_menu_path(path.clone());
            assert!(matches!(app.menu.page, Page::Message { .. }));
            assert!(
                !app.attack_move && app.placing.is_none() && app.service_mode == ServiceMode::None,
                "quicksave must cancel {mode} on both save outcomes"
            );
            assert!(!app.shift && !app.control && app.keys.is_empty());
            assert!(app.left_down.is_none() && app.right_down.is_none());
            assert!(!app.right_panning && !app.radar_drag);
            assert!(app.groups.message(Instant::now()).is_none());
            assert_eq!(app.selected, [id].into());
            assert_eq!(app.pending, pending);
            assert_eq!(
                yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
                saved
            );
            assert!(!app.advance_clock(Instant::now() + Duration::from_secs(3600)));
            if failed {
                assert_eq!(app.save_path, old_target);
                assert_eq!(std::fs::read(&blocked).unwrap(), b"keep");
            } else {
                assert_eq!(app.save_path, path);
                assert_eq!(std::fs::read(&path).unwrap(), saved);
            }
            if let Some(out) = std::env::var_os("OPENYR_QUICKSAVE_PROOF") {
                let out = PathBuf::from(out);
                std::fs::create_dir_all(&out).unwrap();
                if !failed && mode == "attack-move" {
                    std::fs::write(out.join("fixture.oyrsave"), &saved).unwrap();
                }
                for (w, h) in [(640, 480), (1280, 800)] {
                    let mut frame = vec![0; (w * h * 4) as usize];
                    app.compose(&mut frame, w, h);
                    std::fs::write(
                        out.join(format!("{w}x{h}-{mode}-failed-{failed}.png")),
                        yr_render::png::encode_rgba(w, h, &frame),
                    )
                    .unwrap();
                }
            }
            app.menu_key_code(KeyCode::Escape, None, false);
            assert_eq!(app.menu.page, if failed { Page::Save } else { Page::Pause });
            if failed {
                app.menu_key_code(KeyCode::Escape, None, false);
            }
            app.menu_key_code(KeyCode::Escape, None, false);
            assert!(!app.menu.visible());
            app.left_release();
            app.right_release();
            assert_eq!(app.pending, pending, "stale releases cannot add an order");
            assert_eq!(app.selected, [id].into());
            app.selected.clear();
            app.group_key(
                KeyCode::Digit1,
                ElementState::Pressed,
                false,
                Instant::now(),
            );
            assert_eq!(
                app.selected,
                [id].into(),
                "assigned teams survive menu entry"
            );
        }
    }
    println!("Quicksave success/failure clears four modes and held gestures, preserves selection/teams, pending orders and full save bytes; Escape recovery and stale releases passed.");
}

#[test]
fn retail_pause_recovery_scrolling_keeps_the_match_and_routes_inputs() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let original_target = temp.0.join("quicksave.oyrsave");
    app.save_path = original_target.clone();
    let mut blocked = temp.0.clone();
    for _ in 0..5 {
        blocked.push("diagnostic-folder-with-a-long-name-".repeat(3));
    }
    blocked.push("directory.oyrsave");
    std::fs::create_dir_all(&blocked).unwrap();
    app.save_menu_path(blocked.clone());
    let Page::Message { text, .. } = &app.menu.page else {
        panic!("failed save must expose a recovery message")
    };
    assert!(text.len() > 400);
    assert_eq!(app.save_path, original_target);
    // Exercise an overflowing diagnostic independently of OS error wording.
    let diagnostic = format!(
        "{text}\n\n{}\nEND: select another save or return to the match.",
        "The current match is still in memory. ".repeat(250)
    );
    for size in [(640, 480), (800, 600), (1280, 800)] {
        app.frame_size = size;
        app.menu.message(diagnostic.clone(), Page::Save);
        // The wide layout has a 128-pixel margin on either side.
        app.pointer_moved((f64::from(size.0) / 2., f64::from(size.1) / 2.));
        capture_recovery(&app, "first");
        app.menu_key_code(KeyCode::ArrowDown, None, false);
        assert_eq!(app.menu.message_scroll, 1);
        app.pointer_wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
        assert!(app.menu.message_scroll > 1);
        app.menu_key_code(KeyCode::PageDown, None, true);
        app.menu_key_code(KeyCode::End, None, false);
        let end = app.menu.message_scroll;
        assert!(end > 10);
        capture_recovery(&app, "last");
        app.menu_key_code(KeyCode::End, None, true);
        assert_eq!(app.menu.message_scroll, end);
        app.menu_key_code(KeyCode::PageUp, None, false);
        assert!(app.menu.message_scroll < end);
        app.menu_key_code(KeyCode::Home, None, false);
        assert_eq!(app.menu.message_scroll, 0);
        app.menu_key_code(KeyCode::ArrowUp, None, true);
        assert_eq!(app.menu.message_scroll, 0);
        assert!(!app.advance_clock(Instant::now() + Duration::from_secs(3600)));
        app.menu_key_code(KeyCode::Escape, None, false);
        assert_eq!(app.menu.page, Page::Save);
        assert!(app.pending.is_empty());
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
    }
    assert!(blocked.is_dir());
    println!("Pause recovery: real >400-byte save error, full diagnostic navigation at three layouts, Escape recovery and complete saved-match bytes preserved.");
}

fn capture_recovery(app: &App, name: &str) {
    let Some(out) = std::env::var_os("OPENYR_RECOVERY_PROOF") else {
        return;
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let (w, h) = app.camera_size();
    let mut frame = vec![0; (w * h * 4) as usize];
    app.compose(&mut frame, w, h);
    std::fs::write(
        out.join(format!("{w}x{h}-{name}.png")),
        yr_render::png::encode_rgba(w, h, &frame),
    )
    .unwrap();
    std::fs::write(
        out.join(format!("{w}x{h}-{name}.txt")),
        format!(
            "scroll={}\npage={:?}\n",
            app.menu.message_scroll, app.menu.page
        ),
    )
    .unwrap();
}

#[test]
fn pause_button_release_requires_reentry_after_dragging_out() {
    for size in [(320, 240), (800, 600), (WIN_W, WIN_H)] {
        let mut app = new_app(String::new(), String::new(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.open_menu(Page::Pause);

        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let (x, y, _, _) = layout.button(0, Button::Controls);
        let inside = (
            layout.origin.0 + f64::from(x + 8) * layout.scale,
            layout.origin.1 + f64::from(y + 8) * layout.scale,
        );
        let outside = (inside.0 - 20.0, inside.1);

        app.pointer_moved(inside);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_moved(outside);
        assert_eq!(app.menu.pressed, Some(Button::Controls));
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, Page::Pause);
        assert!(app.menu.pressed.is_none());

        app.pointer_moved(inside);
        app.pointer_button(ElementState::Pressed, MouseButton::Left);
        app.pointer_moved(outside);
        app.pointer_moved(inside);
        app.pointer_button(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.page, Page::Controls);
        assert!(app.menu.pressed.is_none());
        assert!(app.pending.is_empty());
    }
}

#[test]
fn battle_loading_cancel_shows_hover_and_press_until_pointer_leaves() {
    for size in [(640, 480), (800, 600), (WIN_W, WIN_H)] {
        for front in [true, false] {
            let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = front;
            app.menu.loading.battle = true;
            app.menu.loading.name = "EB1.MMX".into();
            app.menu.loading.map_name = "EB1.MMX".into();
            let back = if front { Page::Skirmish } else { Page::Pause };
            let (job, sender, _) = LoadJob::channel(back.clone());
            app.load_job = Some(job);
            app.open_menu(Page::Loading);

            let layout = Layout::for_state(&app.menu, size.0, size.1);
            let (x, y, w, h) = layout.button(0, Button::Back);
            let point = |x, y| {
                (
                    layout.origin.0 + f64::from(x) * layout.scale,
                    layout.origin.1 + f64::from(y) * layout.scale,
                )
            };
            let inside = point(x + w - 8, y + h / 2);
            let outside = point(x + w + 8, y + h / 2);
            let render = |app: &App| {
                let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
                app.compose(&mut frame, size.0, size.1);
                frame
            };
            let capture = |app: &App, name| {
                if front && size == (640, 480) {
                    capture_recovery(app, name);
                }
            };

            app.pointer_moved(outside);
            let idle = render(&app);
            capture(&app, "cancel-idle");
            app.pointer_moved(inside);
            let hover = render(&app);
            capture(&app, "cancel-hover");
            assert!(hover != idle, "hover must change the Cancel control");

            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            assert_eq!(app.menu.pressed, Some(Button::Back));
            let pressed = render(&app);
            capture(&app, "cancel-pressed");
            assert!(
                pressed != hover && pressed != idle,
                "press must have its own cue"
            );
            app.pointer_moved(outside);
            assert!(render(&app) == idle, "moving out must restore the idle cue");
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.page, Page::Loading);
            assert!(app.menu.pressed.is_none() && !app.load_job.as_ref().unwrap().cancelled);

            app.pointer_moved(inside);
            assert!(render(&app) == hover, "fresh hover after abandoned press");
            app.pointer_button(ElementState::Pressed, MouseButton::Left);
            app.pointer_button(ElementState::Released, MouseButton::Left);
            assert_eq!(app.menu.page, back);
            assert!(app.load_job.as_ref().unwrap().cancelled);
            sender.send(Err("cancelled fixture".into())).unwrap();
            app.poll_menu_load();
            assert_eq!(app.menu.page, back);
            assert!(app.load_job.is_none());
            println!("{size:?}, front={front}: hover and press differ, release outside preserves loading, fresh click returns to {back:?}");
        }
    }
}

#[test]
fn skirmish_slider_enter_does_not_start_loading() {
    use yr_app::menu::setup::Field;

    let dir = Scratch::new();
    let mut app = new_app(dir.0.to_string_lossy().into_owned(), "TEST.MAP".into(), 1);
    app.resize_window((800, 600), 1.0).unwrap();
    app.menu.front = true;
    app.open_menu(Page::Skirmish);
    let press = |app: &mut App, code| {
        for state in [ElementState::Pressed, ElementState::Released] {
            app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
        }
    };
    for (field, proof_name) in [
        (Field::Credits, "enter-keeps-credits"),
        (Field::Units, "enter-keeps-unit-count"),
    ] {
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.menu.setup.focus, Some(field));
        press(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::ArrowRight);
        let (min, _, step) = app.menu.setup.range(field);
        assert_eq!(app.menu.setup.value(field), min + step);
        for key in [KeyCode::Enter, KeyCode::NumpadEnter] {
            press(&mut app, key);
            assert_eq!(app.menu.page, Page::Skirmish, "{key:?} on {field:?}");
            assert_eq!(app.menu.setup.focus, Some(field));
            assert_eq!(app.menu.setup.value(field), min + step);
            assert!(app.load_job.is_none());
        }
        capture_recovery(&app, proof_name);
    }
    for _ in 1..app.menu.setup.active_fields().len() {
        press(&mut app, KeyCode::Tab);
    }
    assert!(app.menu.setup.focus.is_none());
    assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::Start);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.menu.page, Page::Loading);
    assert!(app.load_job.as_ref().is_some_and(|job| !job.cancelled));
    capture_recovery(&app, "enter-starts-focused-match");
    press(&mut app, KeyCode::Escape);
    assert_eq!(app.menu.page, Page::Skirmish);
    assert!(app.load_job.as_ref().is_some_and(|job| job.cancelled));
    println!("Enter and keypad Enter leave both Skirmish sliders in place. Focused Start still opens a cancellable load.");
}

#[test]
fn front_keyboard_focus_underlines_survive_compact_scaling() {
    use yr_app::menu::{options::Slider, setup::Field};

    for (size, page, tabs, proof_name) in [
        ((644, 483), Page::Main, 1, "main-focus"),
        ((641, 482), Page::Options, 6, "sound-focus"),
        ((641, 482), Page::Skirmish, 1, "credits-focus"),
        ((800, 600), Page::Main, 1, "main-focus"),
        ((800, 600), Page::Options, 6, "sound-focus"),
        ((800, 600), Page::Skirmish, 1, "credits-focus"),
    ] {
        let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
        app.resize_window(size, 1.0).unwrap();
        app.menu.front = true;
        app.open_menu(page.clone());
        let render = |app: &App| {
            let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
            app.compose(&mut frame, size.0, size.1);
            frame
        };
        let idle = render(&app);
        let tab = PhysicalKey::Code(KeyCode::Tab);
        for _ in 0..tabs {
            app.keyboard_input(tab, ElementState::Pressed, None, false, false);
            app.keyboard_input(tab, ElementState::Released, None, false, false);
        }
        assert!(app.menu.keyboard_focus);
        match page {
            Page::Main => assert_eq!(app.menu.buttons()[app.menu.focus].0, Button::SinglePlayer),
            Page::Options => assert_eq!(
                app.menu.buttons()[app.menu.focus].0,
                Button::Slider(Slider::Sound)
            ),
            Page::Skirmish => assert_eq!(app.menu.setup.focus, Some(Field::Credits)),
            _ => unreachable!(),
        }
        let focused = render(&app);
        let row_bytes = size.0 as usize * 4;
        let layout = Layout::for_state(&app.menu, size.0, size.1);
        let footer_top = (layout.origin.1 + 578.0 * layout.scale).ceil() as usize;
        let changed_rows = focused
            .chunks_exact(row_bytes)
            .zip(idle.chunks_exact(row_bytes))
            .take(footer_top)
            .filter(|(after, before)| after != before)
            .count();
        let max_rows = if size == (800, 600) { 1 } else { 2 };
        assert!(
            (1..=max_rows).contains(&changed_rows),
            "{page:?} focus changed {changed_rows} rows at {size:?}"
        );
        if size != (800, 600) {
            capture_recovery(&app, proof_name);
        }
        println!("{page:?} shows its focus underline at {size:?}");
    }
}

#[test]
fn battle_cancel_keyboard_focus_stays_visible_on_scaled_loading_screens() {
    for size in [(643, 484), (640, 480), (800, 600)] {
        for (front, back) in [(true, Page::Skirmish), (false, Page::Pause)] {
            let mut app = new_app(String::new(), "TEST.MAP".into(), 1);
            app.resize_window(size, 1.0).unwrap();
            app.menu.front = front;
            app.menu.loading.battle = true;
            app.menu.loading.name = "Test map".into();
            app.menu.loading.map_name = "TEST.MAP".into();
            let (job, sender, _) = LoadJob::channel(back.clone());
            app.load_job = Some(job);
            app.open_menu(Page::Loading);
            let press = |app: &mut App, code| {
                for state in [ElementState::Pressed, ElementState::Released] {
                    app.keyboard_input(PhysicalKey::Code(code), state, None, false, false);
                }
            };
            let render = |app: &App| {
                let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
                app.compose(&mut frame, size.0, size.1);
                frame
            };
            let idle = render(&app);
            press(&mut app, KeyCode::Tab);
            assert!(app.menu.keyboard_focus);
            assert_eq!(app.menu.page, Page::Loading);
            assert!(!app.load_job.as_ref().unwrap().cancelled);
            assert!(
                render(&app) != idle,
                "Cancel has no visible focus cue at {size:?}, front={front}"
            );
            if size == (643, 484) {
                let image = if front {
                    "cancel-focus-front"
                } else {
                    "cancel-focus-pause"
                };
                capture_recovery(&app, image);
            }
            let cancel = if front {
                KeyCode::Enter
            } else {
                KeyCode::NumpadEnter
            };
            press(&mut app, cancel);
            assert_eq!(app.menu.page, back);
            assert!(app.load_job.as_ref().unwrap().cancelled);
            sender.send(Err("cancelled fixture".into())).unwrap();
            app.poll_menu_load();
            assert_eq!(app.menu.page, back);
            assert!(app.load_job.is_none());
        }
    }
    println!("Tab shows Cancel focus at three framebuffer sizes. Enter cancels the front load and keypad Enter cancels the pause load.");
}

#[test]
fn preferences_are_bounded_and_errors_remain_recoverable() {
    let temp = Scratch::new();
    let path = temp.0.join("interface.json");
    let mut app = new_app(String::new(), String::new(), 1);
    app.read_preferences_file(path.clone());
    app.view.zoom = 1.5;
    app.apply_menu_effect(Effect::Mute);
    app.apply_menu_effect(Effect::EdgeScroll);
    let mut reopened = new_app(String::new(), String::new(), 1);
    reopened.read_preferences_file(path.clone());
    assert!(reopened.menu.muted);
    assert_eq!(reopened.view.zoom, 1.5);
    assert!(reopened.menu.edge_scroll);
    // Existing preferences predate the optional scrolling field.
    std::fs::write(&path, br#"{"muted":false,"zoom":125}"#).unwrap();
    reopened.read_preferences_file(path.clone());
    assert!(!reopened.menu.edge_scroll);
    assert_eq!(reopened.view.zoom, 1.25);
    std::fs::write(&path, br#"{"muted":true,"zoom":150,"edge_scroll":true}"#).unwrap();
    reopened.read_preferences_file(path.clone());
    for bytes in [
        br#"{"muted":false,"zoom":0}"#.to_vec(),
        vec![b' '; 16 * 1024 + 1],
        br#"{"muted":false,"zoom":100,"extra":1}"#.to_vec(),
        br#"{"muted":false,"zoom":100,"edge_scroll":1}"#.to_vec(),
    ] {
        std::fs::write(&path, bytes).unwrap();
        reopened.read_preferences_file(path.clone());
        assert!(matches!(reopened.menu.page, Page::Message { .. }));
        let effect = reopened.menu.escape();
        reopened.apply_menu_effect(effect);
        assert_eq!(reopened.menu.page, Page::Pause);
        assert_eq!(reopened.view.zoom, 1.5);
    }
    app.save_path = PathBuf::from("relative.oyrsave");
    assert_eq!(app.save_directory(), std::path::Path::new("."));
}

#[test]
fn nonregular_interface_preferences_report_the_path_and_recover() {
    let temp = Scratch::new();
    let path = temp.0.join("interface.json");
    let initial = br#"{"muted":true,"zoom":150,"edge_scroll":true}"#;
    std::fs::write(&path, initial).unwrap();
    let mut app = new_app(String::new(), String::new(), 1);
    app.read_preferences_file(path.clone());
    assert!(app.menu.muted && app.menu.edge_scroll);
    assert_eq!(app.view.zoom, 1.5);

    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let protected = path.join("keep");
    std::fs::write(&protected, b"unrelated").unwrap();
    app.read_preferences_file(path.clone());
    capture_recovery(&app, "nonregular-preference");
    println!(
        "Nonregular interface preferences produce {:?}",
        app.menu.page
    );
    assert!(matches!(&app.menu.page, Page::Message { text, back }
        if text.contains(path.to_str().unwrap()) && text.contains("regular file")
            && **back == Page::Pause));
    assert!(app.menu.muted && app.menu.edge_scroll);
    assert_eq!(app.view.zoom, 1.5);
    assert_eq!(std::fs::read(&protected).unwrap(), b"unrelated");
    let effect = app.menu.escape();
    app.apply_menu_effect(effect);
    assert_eq!(app.menu.page, Page::Pause);

    std::fs::remove_dir_all(&path).unwrap();
    let updated = br#"{"muted":false,"zoom":125,"edge_scroll":false}"#;
    #[cfg(unix)]
    {
        let target = temp.0.join("linked.json");
        std::fs::write(&target, updated).unwrap();
        std::os::unix::fs::symlink(target, &path).unwrap();
    }
    #[cfg(not(unix))]
    std::fs::write(&path, updated).unwrap();
    app.read_preferences_file(path.clone());
    assert_eq!(app.menu.page, Page::Pause);
    assert!(!app.menu.muted && !app.menu.edge_scroll);
    assert_eq!(app.view.zoom, 1.25);
    assert_eq!(std::fs::read(path).unwrap(), updated);
    println!("A regular replacement loads the updated settings.");
}

#[test]
fn escape_cancels_commands_before_pause_and_modal_clicks_do_not_become_orders() {
    let temp = Scratch::new();
    let mut app = new_app(String::new(), String::new(), 1);
    app.save_path = temp.0.join("quicksave.oyrsave");
    app.selected.insert(7);
    for mode in [0, 1, 2] {
        match mode {
            0 => app.service_mode = ServiceMode::Repair,
            1 => app.placing = Some(1),
            _ => app.attack_move = true,
        }
        app.left_down = Some((10.0, 10.0));
        app.escape_command_or_pause();
        assert!(!app.menu.visible());
        assert!(app.left_down.is_none());
        assert_eq!(app.selected.len(), 1);
    }
    app.keys.insert(KeyCode::ArrowRight);
    app.shift = true;
    app.control = true;
    app.right_down = Some((10.0, 10.0));
    app.escape_command_or_pause();
    assert_eq!(app.menu.page, Page::Pause);
    assert!(app.keys.is_empty() && !app.shift && !app.control && app.right_down.is_none());
    app.cursor = (500.0, 500.0);
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    app.menu_key_code(KeyCode::KeyA, Some("a"), false);
    app.menu_key_code(KeyCode::KeyS, Some("s"), false);
    assert!(app.pending.is_empty() && !app.attack_move);
    click(&mut app, Button::Controls);
    app.focus_changed(false);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Controls);
    click(&mut app, Button::Back);
    click(&mut app, Button::Resume);
    assert!(!app.menu.visible());
    assert!(app.keys.is_empty() && app.left_down.is_none());
}

#[test]
fn delete_slots_requires_confirmation_and_refreshes_scrolling_in_both_flows() {
    for (front, from_load) in [(false, false), (false, true), (true, true)] {
        let temp = Scratch::new();
        let mut app = new_app(String::new(), String::new(), 1);
        app.save_path = temp.0.join("Match 11.oyrsave");
        app.menu.front = front;
        for i in 0..12 {
            std::fs::write(temp.0.join(format!("Match {i:02}.oyrsave")), [i]).unwrap();
        }
        std::fs::write(temp.0.join("keep.txt"), b"keep").unwrap();
        app.open_menu(if front {
            Page::SinglePlayer
        } else {
            Page::Pause
        });
        // Single Player normally receives its refreshed slots from Main.
        if front {
            app.menu.slots = yr_app::menu::slots(&temp.0).unwrap();
        }
        if from_load {
            click(&mut app, Button::Load);
        }
        click(&mut app, Button::Delete);
        assert_eq!(app.menu.page, Page::Delete);
        click(&mut app, Button::Delete);
        assert_eq!(app.menu.page, Page::Delete, "no selection cannot delete");
        for _ in 0..12 {
            app.menu_key_code(KeyCode::ArrowDown, None, false);
        }
        assert_eq!(app.menu.selected, Some(11));
        assert_eq!(app.menu.scroll, 2);
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(
            app.menu.page,
            Page::Confirm(Intent::Delete(app.save_path.clone()))
        );
        assert_eq!(
            app.menu.focus, 1,
            "confirmation defaults to keeping the save"
        );
        app.menu_key_code(KeyCode::Enter, None, true);
        assert!(matches!(app.menu.page, Page::Confirm(Intent::Delete(_))));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(app.menu.page, Page::Delete);
        assert_eq!(std::fs::read(&app.save_path).unwrap(), [11]);
        click(&mut app, Button::Delete);
        app.menu_key_code(KeyCode::Escape, None, false);
        assert_eq!(app.menu.page, Page::Delete);
        assert!(app.save_path.is_file());
        click(&mut app, Button::Delete);
        click(&mut app, Button::Accept);
        assert!(matches!(app.menu.page, Page::Message { .. }));
        assert!(!app.save_path.exists());
        assert_eq!(app.menu.selected, Some(10));
        assert_eq!(app.menu.scroll, 1);
        assert_eq!(app.menu.slots.len(), 11);
        assert_eq!(
            std::fs::read(temp.0.join("Match 10.oyrsave")).unwrap(),
            [10]
        );
        assert_eq!(std::fs::read(temp.0.join("keep.txt")).unwrap(), b"keep");
        click(&mut app, Button::Back);
        // Mouse slot selection uses the same scaled list geometry in both shells.
        let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
        app.cursor = (
            layout.origin.0 + 50.0 * layout.scale,
            layout.origin.1 + 155.0 * layout.scale,
        );
        app.menu_mouse(ElementState::Pressed, MouseButton::Left);
        app.menu_mouse(ElementState::Released, MouseButton::Left);
        assert_eq!(app.menu.selected, Some(1));
        while !app.menu.slots.is_empty() {
            click(&mut app, Button::Delete);
            click(&mut app, Button::Accept);
            click(&mut app, Button::Back);
        }
        assert_eq!(app.menu.selected, None);
        assert_eq!(app.menu.scroll, 0);
        assert!(!app.menu.buttons()[0].1);
        click(&mut app, Button::Delete);
        assert_eq!(app.menu.page, Page::Delete);
        click(&mut app, Button::Back);
        assert_eq!(
            app.menu.page,
            if from_load { Page::Load } else { Page::Pause }
        );
        assert!(app.pending.is_empty());
        assert!(app.load_job.is_none());
        assert_eq!(app.save_path, temp.0.join("Match 11.oyrsave"));
    }
}

#[test]
fn delete_slots_rejects_stale_symlink_directory_and_outside_targets() {
    let temp = Scratch::new();
    let outside = Scratch::new();
    let mut app = new_app(String::new(), String::new(), 1);
    app.save_path = temp.0.join("active.oyrsave");
    let path = temp.0.join("selected.oyrsave");
    std::fs::write(&path, b"save").unwrap();
    app.open_menu(Page::Delete);
    app.menu.select_slot(0);
    click(&mut app, Button::Delete);
    std::fs::remove_file(&path).unwrap();
    click(&mut app, Button::Accept);
    assert!(
        matches!(&app.menu.page, Page::Message { text, .. } if text.starts_with("Could not delete"))
    );
    assert!(app.menu.slots.is_empty());
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Delete);

    let protected = outside.0.join("protected.oyrsave");
    std::fs::write(&protected, b"protected").unwrap();
    let unrelated = temp.0.join("keep.txt");
    std::fs::write(&unrelated, b"unrelated").unwrap();
    for invalid in [&protected, &unrelated] {
        app.menu.slots = vec![yr_app::menu::Slot {
            name: "invalid".into(),
            path: invalid.clone(),
        }];
        app.delete_menu_path(invalid.clone());
        assert!(
            matches!(&app.menu.page, Page::Message { text, .. } if text.starts_with("Could not delete"))
        );
        assert!(invalid.is_file());
    }
    for directory in [true, false] {
        std::fs::write(&path, b"save").unwrap();
        app.open_menu(Page::Delete);
        app.menu.select_slot(0);
        click(&mut app, Button::Delete);
        std::fs::remove_file(&path).unwrap();
        if directory {
            std::fs::create_dir(&path).unwrap();
        } else {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&protected, &path).unwrap();
        }
        click(&mut app, Button::Accept);
        assert!(
            matches!(&app.menu.page, Page::Message { text, .. } if text.starts_with("Could not delete"))
        );
        assert!(app.menu.slots.is_empty());
        assert_eq!(std::fs::read(&protected).unwrap(), b"protected");
        if directory {
            std::fs::remove_dir(&path).unwrap();
        } else {
            #[cfg(unix)]
            std::fs::remove_file(&path).unwrap();
        }
    }
}

#[test]
fn retail_delete_saved_matches_keeps_live_state_and_supports_front_menus() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let capture = |app: &App, name: &str| {
        if let Some(out) = std::env::var_os("OPENYR_DELETE_PROOF") {
            let out = PathBuf::from(out);
            std::fs::create_dir_all(&out).unwrap();
            let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
            app.compose(&mut frame, WIN_W, WIN_H);
            std::fs::write(
                out.join(format!("{name}.png")),
                yr_render::png::encode_rgba(WIN_W, WIN_H, &frame),
            )
            .unwrap();
            std::fs::write(
                out.join(format!("{name}.txt")),
                format!(
                    "page={:?}\nfront={}\nslots={}\nselected={:?}\ntick={:?}\nhash={:?}\n",
                    app.menu.page,
                    app.menu.front,
                    app.menu.slots.len(),
                    app.menu.selected,
                    app.session.as_ref().map(|s| s.sim.tick()),
                    app.session
                        .as_ref()
                        .map(|s| format!("{:016x}", s.sim.state_hash()))
                ),
            )
            .unwrap();
        }
    };
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.0.join("Checkpoint 01.oyrsave");
    app.session = Some(app.load_session().unwrap());
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    let bytes = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    let hash = app.session.as_ref().unwrap().sim.state_hash();
    let active = app.save_path.clone();
    let other = temp.0.join("Checkpoint 02.oyrsave");
    std::fs::write(&active, &bytes).unwrap();
    std::fs::write(&other, &bytes).unwrap();
    app.open_menu(Page::Pause);
    capture(&app, "01-pause-delete-enabled-t1");
    click(&mut app, Button::Delete);
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    capture(&app, "02-delete-slot-t1");
    click(&mut app, Button::Delete);
    capture(&app, "03-delete-confirm-t1");
    app.menu_key_code(KeyCode::Escape, None, false);
    assert_eq!(std::fs::read(&active).unwrap(), bytes);
    click(&mut app, Button::Delete);
    click(&mut app, Button::Accept);
    capture(&app, "04-delete-success-t1");
    assert!(!active.exists());
    assert_eq!(std::fs::read(&other).unwrap(), bytes);
    click(&mut app, Button::Back);
    click(&mut app, Button::Delete);
    std::fs::remove_file(&other).unwrap();
    click(&mut app, Button::Accept);
    capture(&app, "05-delete-error-t1");
    click(&mut app, Button::Back);
    capture(&app, "06-delete-empty-t1");
    assert!(app.menu.slots.is_empty());
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(3600)));
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), hash);
    assert_eq!(
        app.save_path, active,
        "deleting a save keeps the future save target"
    );
    click(&mut app, Button::Back);
    click(&mut app, Button::Resume);
    assert_eq!(app.accum, Duration::ZERO);
    app.save_menu_path(app.save_path.clone());
    assert_eq!(
        std::fs::read(&active).unwrap(),
        bytes,
        "the running match can recreate its save"
    );

    let own = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|unit| unit.owner == yr_sim::OWNER_PLAYER)
        .unwrap()
        .id;
    app.selected.insert(own);
    app.pending.push(Command::Stop { id: own });
    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    capture(&app, "12-pause-load");
    click(&mut app, Button::Delete);
    capture(&app, "13-delete-from-pause-load");
    // The Load list should reflect files added while the nested list was visible.
    std::fs::write(&other, &bytes).unwrap();
    click(&mut app, Button::Back);
    capture(&app, "14-back-from-nested-delete");
    println!(
        "Back from in-match Load > Delete returned to {:?}",
        app.menu.page
    );
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.slots.len(), 2);
    assert_eq!(app.menu.slots[1].path, other);
    assert!(app.menu.selected.is_none() && app.menu.scroll == 0);

    click(&mut app, Button::Delete);
    app.menu_mouse(ElementState::Pressed, MouseButton::Right);
    assert_eq!(app.menu.page, Page::Load);
    click(&mut app, Button::Delete);
    app.menu_key_code(KeyCode::End, None, false);
    click(&mut app, Button::Delete);
    assert_eq!(app.menu.page, Page::Confirm(Intent::Delete(other.clone())));
    click(&mut app, Button::Accept);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Delete);
    app.keyboard_input(
        PhysicalKey::Code(KeyCode::Escape),
        ElementState::Pressed,
        None,
        false,
        false,
    );
    assert_eq!(app.menu.page, Page::Load);
    assert_eq!(app.menu.slots.len(), 1);
    assert_eq!(app.menu.slots[0].path, active);
    assert!(!other.exists());
    assert_eq!(std::fs::read(&active).unwrap(), bytes);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        bytes
    );
    assert_eq!(app.save_path, active);
    assert_eq!(app.selected, [own].into());
    assert_eq!(app.pending, [Command::Stop { id: own }]);
    assert!(app.load_job.is_none());
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(3600)));

    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Pause);
    click(&mut app, Button::Delete);
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Pause);

    app.enter_front();
    assert!(app.session.is_none());
    click(&mut app, Button::SinglePlayer);
    click(&mut app, Button::Load);
    capture(&app, "07-front-saved-matches");
    click(&mut app, Button::Delete);
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    capture(&app, "08-front-delete-slot");
    click(&mut app, Button::Delete);
    capture(&app, "09-front-delete-confirm");
    app.menu_key_code(KeyCode::Enter, None, false);
    assert!(
        active.is_file(),
        "front confirmation defaults to keeping the save"
    );
    click(&mut app, Button::Delete);
    click(&mut app, Button::Accept);
    capture(&app, "10-front-delete-success");
    click(&mut app, Button::Back);
    capture(&app, "11-front-delete-empty");
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Load);
    assert!(app.menu.slots.is_empty());
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::SinglePlayer);
    assert!(app.session.is_none() && app.pending.is_empty() && app.load_job.is_none());
    println!("Deleted confirmed retail saves in pause and front menus; cancellation preserved bytes; stale-file recovery and empty lists passed; live tick 1 hash {hash:016x} and complete save bytes unchanged; recreated active save at the retained target.");
}

#[test]
fn retail_menu_pause_save_overwrite_async_load_cancel_restart_and_results() {
    let dir = retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.0.join("quicksave.oyrsave");
    app.preferences_path = Some(temp.0.join("interface.json"));
    app.session = Some(app.load_session().unwrap());
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    app.menu_art = yr_app::menu::Art::load(&yr_assets::AssetFs::open(&dir).unwrap());
    app.pointer.inside = true;
    let initial_hash = app.session.as_ref().unwrap().sim.state_hash();
    proof(&app, "01-world-t1");
    app.escape_command_or_pause();
    app.cursor = (-1.0, -1.0);
    proof(&app, "02-pause-normal-t1");
    let layout = Layout::new(WIN_W, WIN_H);
    app.cursor = (layout.origin.0 + 890.0, layout.origin.1 + 235.0);
    proof(&app, "03-pause-hover-t1");
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    proof(&app, "04-pause-pressed-t1");
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert_eq!(app.menu.page, Page::Controls);
    click(&mut app, Button::Mute);
    click(&mut app, Button::ZoomIn);
    assert!(app.menu.muted && app.menu.zoom == 125);
    proof(&app, "05-controls-t1");
    click(&mut app, Button::Back);
    assert!(!app.advance_clock(app.last_tick + Duration::from_secs(3600)));
    app.tick_session();
    assert_eq!(initial_hash, app.session.as_ref().unwrap().sim.state_hash());
    click(&mut app, Button::Save);
    app.menu.name.clear();
    app.menu_key_code(KeyCode::KeyM, Some("Mission One"), false);
    proof(&app, "06-save-empty-list-t1");
    click(&mut app, Button::Save);
    assert_eq!(
        app.menu.slots.len(),
        1,
        "new saves are immediately loadable"
    );
    let saved = app.save_path.clone();
    assert!(saved.is_file());
    proof(&app, "07-save-success-t1");
    click(&mut app, Button::Back);
    click(&mut app, Button::Save);
    click(&mut app, Button::Save);
    assert!(matches!(app.menu.page, Page::Confirm(Intent::Save(_))));
    proof(&app, "08-overwrite-confirm-t1");
    click(&mut app, Button::Decline);
    click(&mut app, Button::Save);
    click(&mut app, Button::Accept);
    click(&mut app, Button::Back);
    click(&mut app, Button::Resume);
    assert_eq!(app.accum, Duration::ZERO);
    app.advance_clock(app.last_tick + app.session.as_ref().unwrap().match_config.speed.tick());
    assert_eq!(
        app.session.as_ref().unwrap().sim.tick(),
        2,
        "resume has no catch-up burst"
    );
    let tick2_hash = app.session.as_ref().unwrap().sim.state_hash();
    app.save_path = temp.0.join("other-target.oyrsave");
    app.open_menu(Page::Pause);
    click(&mut app, Button::Load);
    app.menu_key_code(KeyCode::ArrowDown, None, false);
    assert_eq!(app.menu.selected, Some(0));
    proof(&app, "09-load-slot-t2");
    click(&mut app, Button::Load);
    proof(&app, "10-discard-confirm-t2");
    click(&mut app, Button::Decline);
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), tick2_hash);
    click(&mut app, Button::Load);
    click(&mut app, Button::Accept);
    proof(&app, "11-loading-t2");
    app.selected.insert(7);
    app.pending.push(Command::Stop { id: 7 });
    finish_load(&mut app);
    assert!(!app.menu.visible());
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    assert_eq!(app.save_path, saved);
    assert!(app.pending.is_empty() && app.keys.is_empty() && app.selected.is_empty());
    proof(&app, "12-restored-world-t1");
    let corrupt = temp.0.join("damaged.oyrsave");
    std::fs::write(&corrupt, b"damaged").unwrap();
    app.start_menu_load(Some(corrupt));
    finish_load(&mut app);
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    proof(&app, "13-load-error-t1");
    click(&mut app, Button::Back);
    app.start_menu_load(Some(saved));
    click(&mut app, Button::Back);
    finish_load(&mut app);
    assert_eq!(
        app.menu.page,
        Page::Pause,
        "cancelled worker cannot replace or resume the match"
    );
    proof(&app, "14-load-cancelled-t1");
    click(&mut app, Button::Abort);
    proof(&app, "15-abort-t1");
    click(&mut app, Button::Restart);
    finish_load(&mut app);
    assert!(!app.menu.visible());
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    let blocked_parent = temp.0.join("not-a-directory");
    std::fs::write(&blocked_parent, b"keep").unwrap();
    app.save_menu_path(blocked_parent.join("unwritable.oyrsave"));
    assert!(matches!(app.menu.page, Page::Message { .. }));
    assert_eq!(std::fs::read(&blocked_parent).unwrap(), b"keep");
    assert_eq!(app.session.as_ref().unwrap().sim.state_hash(), initial_hash);
    proof(&app, "18-save-error-t1");
    app.session.as_mut().unwrap().outcome = Outcome::Won;
    app.open_menu(Page::Result(true));
    proof(&app, "16-won-t1");
    assert_eq!(app.menu.escape(), Effect::None);
    app.session.as_mut().unwrap().outcome = Outcome::Lost;
    app.open_menu(Page::Result(false));
    proof(&app, "17-lost-t1");
    click(&mut app, Button::Quit);
    assert!(app.quit_requested);
    println!("Menu flow verified: frozen tick 1, single resumed tick 2, restored hash {initial_hash:016x}, cancelled load retained pause, restart retained seed.");
}

#[test]
fn save_name_select_all_does_not_insert_shortcut_text() {
    let temp = Scratch::new();
    let mut app = new_app(temp.0.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.0.join("quicksave.oyrsave");
    app.open_menu(Page::Save);
    app.menu.name = "Original checkpoint".into();
    app.control = true;
    app.menu_key_code(KeyCode::KeyA, Some("a"), false);
    assert_eq!(app.menu.name, "Original checkpoint");
    app.control = false;
    app.menu_key_code(KeyCode::KeyN, Some("New checkpoint"), false);
    assert_eq!(app.menu.name, "New checkpoint");
}

#[test]
fn name_shortcuts_replace_clear_bound_and_reset_in_save_and_both_player_fields() {
    use yr_app::menu::setup::Field;
    let temp = Scratch::new();
    let mut app = new_app(temp.0.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.0.join("quicksave.oyrsave");
    for field in [None, Some(Field::Name(0)), Some(Field::Name(1))] {
        for command in [false, true] {
            app.menu.front = field.is_some();
            app.open_menu(if field.is_some() {
                Page::Skirmish
            } else {
                Page::Save
            });
            app.menu.setup.focus = field;
            let name = |app: &App| match field {
                Some(Field::Name(row)) => app.menu.setup.config.players[row].name.clone(),
                _ => app.menu.name.clone(),
            };
            app.menu_key_code(KeyCode::KeyN, Some("Original"), false);
            let original = name(&app);
            app.control = !command;
            app.super_key = command;
            for repeat in [false, true] {
                app.menu_key_code(KeyCode::KeyA, Some("a"), repeat);
                assert_eq!(name(&app), original, "Select All must not insert text");
            }
            for code in [
                KeyCode::KeyC,
                KeyCode::KeyX,
                KeyCode::KeyV,
                KeyCode::KeyZ,
                KeyCode::Backspace,
            ] {
                app.menu_key_code(code, Some("shortcut"), false);
                assert_eq!(
                    name(&app),
                    original,
                    "unsupported shortcuts must not mutate names"
                );
            }
            app.control = false;
            app.super_key = false;
            app.menu_key_code(KeyCode::KeyN, Some("\n\t"), false);
            assert_eq!(name(&app), original);
            app.menu_key_code(KeyCode::KeyN, Some("新 checkpoint"), false);
            assert_eq!(name(&app), "新 checkpoint");
            app.menu_key_code(KeyCode::Backspace, None, false);
            assert_eq!(name(&app), "新 checkpoin");
            app.super_key = true;
            app.menu_key_code(KeyCode::KeyA, Some("a"), false);
            app.super_key = false;
            app.menu_key_code(KeyCode::Backspace, None, false);
            assert!(name(&app).is_empty(), "Backspace clears the selected name");
            app.menu_key_code(KeyCode::KeyN, Some(&"界".repeat(100)), false);
            assert_eq!(
                name(&app).chars().count(),
                if field.is_some() { 32 } else { 48 }
            );
            app.super_key = true;
            app.menu_key_code(KeyCode::KeyA, Some("a"), false);
            app.focus_changed(false);
            assert!(!app.super_key && !app.control);
            assert!(!app.menu.name_selected && !app.menu.setup.name_selected);
            app.focus_changed(true);
            // No stale modifier or selection can replace the name on refocus.
            app.menu_key_code(KeyCode::Backspace, None, false);
            assert_eq!(
                name(&app).chars().count(),
                if field.is_some() { 31 } else { 47 }
            );
            app.super_key = true;
            app.menu_key_code(KeyCode::KeyA, Some("a"), false);
            app.super_key = false;
            app.menu_key_code(KeyCode::Tab, None, false);
            assert!(!app.menu.name_selected && !app.menu.setup.name_selected);
            app.menu.set(Page::Pause);
            assert!(!app.menu.name_selected && !app.menu.setup.name_selected);
        }
    }
}

#[test]
fn name_select_all_does_not_type_after_modifier_release() {
    use winit::keyboard::ModifiersState;
    use yr_app::menu::setup::Field;

    let scratch = Scratch::new();
    let save = scratch.0.join("Original checkpoint.oyrsave");
    let original_bytes = b"existing checkpoint";
    std::fs::write(&save, original_bytes).unwrap();
    let a = PhysicalKey::Code(KeyCode::KeyA);

    for page in [Page::Save, Page::Skirmish] {
        let front = page == Page::Skirmish;
        for row in 0..=usize::from(front) {
            for modifier in [ModifiersState::CONTROL, ModifiersState::SUPER] {
                let mut app = new_app(String::new(), String::new(), 1);
                app.resize_window((800, 600), 1.0).unwrap();
                app.save_path = scratch.0.join("quicksave.oyrsave");
                app.menu.front = front;
                app.open_menu(page.clone());

                let layout = Layout::for_state(&app.menu, 800, 600);
                let (x, y) = if front {
                    let (x, y, _, _) = Field::Name(row).rect();
                    (x + 8, y + 8)
                } else {
                    (48, 158)
                };
                app.pointer_moved((
                    layout.origin.0 + f64::from(x) * layout.scale,
                    layout.origin.1 + f64::from(y) * layout.scale,
                ));
                app.pointer_button(ElementState::Pressed, MouseButton::Left);
                app.pointer_button(ElementState::Released, MouseButton::Left);

                let name = |app: &App| {
                    if front {
                        app.menu.setup.config.players[row].name.clone()
                    } else {
                        app.menu.name.clone()
                    }
                };
                let original = name(&app);
                assert!(!original.is_empty());
                if !front {
                    assert_eq!(app.menu.selected_save_path(), Some(save.as_path()));
                }
                app.modifiers_changed(modifier);
                app.keyboard_input(a, ElementState::Pressed, Some("a"), false, false);
                app.modifiers_changed(ModifiersState::empty());
                app.keyboard_input(a, ElementState::Pressed, Some("a"), true, false);
                if row == 0 && modifier == ModifiersState::CONTROL {
                    let editor = if front { "skirmish" } else { "save" };
                    capture_recovery(&app, &format!("name-repeat-{editor}"));
                }
                assert_eq!(name(&app), original);
                if front {
                    assert!(app.menu.setup.name_selected);
                } else {
                    assert!(app.menu.name_selected);
                    assert_eq!(app.menu.selected_save_path(), Some(save.as_path()));
                }

                app.keyboard_input(a, ElementState::Released, None, false, false);
                app.keyboard_input(a, ElementState::Pressed, Some("a"), false, false);
                assert_eq!(name(&app), "a", "fresh typing replaces the selection");
                if !front {
                    assert_eq!(app.menu.selected_save_path(), None);
                }
                assert_eq!(std::fs::read(&save).unwrap(), original_bytes);
            }
        }
    }
}

#[test]
fn retail_name_shortcut_save_preserves_complete_match_bytes() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(app.load_session().unwrap());
    let saved = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.save_path = temp.0.join("quicksave.oyrsave");
    app.open_menu(Page::Save);
    app.menu.name = "Old checkpoint".into();
    app.super_key = true;
    app.menu_key_code(KeyCode::KeyA, Some("a"), false);
    app.super_key = false;
    app.menu_key_code(KeyCode::KeyN, Some("New checkpoint"), false);
    assert_eq!(app.menu.name, "New checkpoint");
    assert!(!app.advance_clock(Instant::now() + Duration::from_secs(3600)));
    assert!(app.pending.is_empty());
    app.menu_key_code(KeyCode::Enter, None, false);
    assert_eq!(app.save_path, temp.0.join("New checkpoint.oyrsave"));
    assert_eq!(std::fs::read(&app.save_path).unwrap(), saved);
    assert_eq!(
        yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        saved
    );
    assert!(!app.super_key && !app.control && !app.menu.name_selected);
    if let Some(out) = std::env::var_os("OPENYR_NAME_SHORTCUT_PROOF") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("fixture.oyrsave"), saved).unwrap();
    }
}

#[test]
fn confirmation_scrolling_preserves_button_navigation_and_decline() {
    for front in [false, true] {
        let mut app = new_app(String::new(), "EB1.MMX".into(), 1);
        app.menu.front = front;
        app.menu.set(Page::Confirm(Intent::Delete(
            format!("{}.oyrsave", "W".repeat(3000)).into(),
        )));
        app.menu.focus = 1;
        for key in [KeyCode::PageDown, KeyCode::End] {
            app.menu_key_code(key, None, false);
            assert!(app.menu.message_scroll > 0);
            assert_eq!(app.menu.focus, 1);
        }
        app.menu_key_code(KeyCode::ArrowUp, None, false);
        assert_eq!(app.menu.focus, 0);
        app.menu_key_code(KeyCode::ArrowDown, None, false);
        assert_eq!(app.menu.focus, 1);
        app.menu_key_code(KeyCode::Home, None, false);
        assert_eq!(app.menu.message_scroll, 0);
        app.menu_scroll(i32::MAX);
        assert!(app.menu.message_scroll > 0);
        app.menu_key_code(KeyCode::Enter, None, true);
        assert!(matches!(app.menu.page, Page::Confirm(_)));
        app.menu_key_code(KeyCode::Enter, None, false);
        assert_eq!(
            app.menu.page,
            Page::Delete,
            "Enter still chooses the default No"
        );
        assert_eq!(app.menu.message_scroll, 0);
        assert!(app.pending.is_empty() && app.load_job.is_none());
    }
}

#[test]
fn retail_confirmation_targets_preserve_save_load_delete_and_match_bytes() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    for front in [false, true] {
        let temp = Scratch::new();
        let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
        app.save_path = temp.0.join("quicksave.oyrsave");
        app.session = Some(app.load_session().unwrap());
        app.session.as_mut().unwrap().sim.step(&[]);
        let first = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let a = temp.0.join(format!("{}A.oyrsave", "W".repeat(47)));
        std::fs::write(&a, &first).unwrap();
        app.session.as_mut().unwrap().sim.step(&[]);
        let second = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let b = temp.0.join(format!("{}B.oyrsave", "W".repeat(200)));
        std::fs::write(&b, &second).unwrap();
        app.session.as_mut().unwrap().sim.step(&[]);
        let live = yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        app.menu.front = front;
        if !front {
            app.open_menu(Page::Save);
            app.menu.name = a.file_stem().unwrap().to_string_lossy().into();
            app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
            assert_eq!(app.menu.page, Page::Confirm(Intent::Save(a.clone())));
            assert!(!app.advance_clock(Instant::now() + Duration::from_secs(3600)));
            app.menu_key_code(KeyCode::Escape, None, false);
            assert_eq!(std::fs::read(&a).unwrap(), first);
            app.apply_menu_effect(yr_app::menu::Effect::RequestSave);
            app.menu_key_code(KeyCode::Enter, None, false);
            assert_eq!(std::fs::read(&a).unwrap(), live);
        }
        app.open_menu(Page::Load);
        let index = app.menu.slots.iter().position(|s| s.path == b).unwrap();
        app.menu.select_slot(index);
        app.apply_menu_effect(yr_app::menu::Effect::RequestLoad);
        assert_eq!(app.menu.page, Page::Confirm(Intent::Load(b.clone())));
        app.menu_key_code(KeyCode::Escape, None, false);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            live
        );
        assert_eq!(std::fs::read(&b).unwrap(), second);
        app.apply_menu_effect(yr_app::menu::Effect::RequestLoad);
        app.menu_key_code(KeyCode::Enter, None, false);
        finish_load(&mut app);
        assert_eq!(app.save_path, b);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            second
        );
        app.menu.front = front;
        app.open_menu(Page::Delete);
        let index = app.menu.slots.iter().position(|s| s.path == a).unwrap();
        app.menu.select_slot(index);
        app.apply_menu_effect(yr_app::menu::Effect::RequestDelete);
        assert_eq!(app.menu.page, Page::Confirm(Intent::Delete(a.clone())));
        assert_eq!(app.menu.focus, 1);
        app.menu_key_code(KeyCode::Enter, None, false);
        assert!(a.is_file());
        app.apply_menu_effect(yr_app::menu::Effect::RequestDelete);
        app.menu_key_code(KeyCode::Escape, None, false);
        assert!(a.is_file());
        app.apply_menu_effect(yr_app::menu::Effect::RequestDelete);
        click(&mut app, Button::Accept);
        assert!(!a.exists());
        assert_eq!(std::fs::read(&b).unwrap(), second);
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            second
        );
        assert!(app.pending.is_empty());
    }
}

mod save_identity;

mod list_keys;

mod keyboard_tracking;

mod preferences_storage;

#[test]
fn retail_match_completion_frames_the_owned_yard_on_start_and_restore() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let temp = Scratch::new();
    let mut app = new_app(dir.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.save_path = temp.0.join("startup.oyrsave");
    let mut saved = None;
    for restore in [false, true] {
        app.start_menu_load(restore.then(|| app.save_path.clone()));
        finish_load(&mut app);
        assert!(!app.menu.visible());
        let session = app.session.as_ref().unwrap();
        let yard = session
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == yr_sim::OWNER_PLAYER && b.role == yr_sim::Role::ConstructionYard)
            .unwrap();
        let (x, y) = yard.centre();
        let point = yr_app::interaction::ground_point(
            app.map.as_ref().unwrap(),
            session.sim.terrain(),
            (x.raw() as f32 / 256.0, y.raw() as f32 / 256.0),
        );
        let size = app.camera_size();
        let map = app.map.as_ref().unwrap();
        // EB1's yard is close enough to the raster edge to constrain Y.
        // Verify the actual load commit against its projected target and bounds.
        let expected = |target: f32, extent: u32, visible: u32| {
            let spare = extent as f32 - visible as f32 / app.view.zoom;
            if spare <= 0.0 {
                spare / 2.0
            } else {
                (target - visible as f32 / (2.0 * app.view.zoom)).clamp(0.0, spare)
            }
        };
        assert!((app.view.cam_x - expected(point.0, map.width, size.0 - SIDEBAR_W)).abs() < 0.01);
        assert!((app.view.cam_y - expected(point.1, map.height, size.1)).abs() < 0.01);
        let bytes = yr_app::snapshot::encode(session).unwrap();
        if let Some(saved) = &saved {
            assert_eq!(&bytes, saved);
        } else {
            yr_app::snapshot::save(session, &app.save_path).unwrap();
            saved = Some(bytes);
        }
    }
}
