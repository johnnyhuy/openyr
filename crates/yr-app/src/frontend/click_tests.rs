use super::*;
use crate::menu::{Button, Effect, Layout, Page, State};
use crate::sidebar::art::Image;

fn art() -> Art {
    Art {
        buttons: (0..17)
            .map(|n| Image {
                width: 156,
                height: 42,
                pixels: [n * 8, 32, 80, 255]
                    .into_iter()
                    .cycle()
                    .take(156 * 42 * 4)
                    .collect(),
            })
            .collect(),
        ..Art::default()
    }
}
fn frame(state: &State, phase: u64, art: &Art, cursor: (f64, f64)) -> Vec<u8> {
    let mut frame = vec![0; 800 * 600 * 4];
    draw(
        &mut frame,
        800,
        600,
        art,
        Scene {
            state,
            movie: None,
            preview: None,
            phase,
            cursor,
        },
    );
    frame
}
fn sample(state: &State, button: Button, pixels: &[u8]) -> [u8; 4] {
    let index = state
        .buttons()
        .iter()
        .position(|&(id, _)| id == button)
        .unwrap();
    let (x, y, _, _) = Layout::for_state(state, 800, 600).button(index, button);
    let at = (((y + 1) * 800 + x + 1) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}
#[test]
fn pressed_buttons_stay_lit_and_release_without_retracting() {
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.set(Page::Main);
    let art = art();
    state.press_button(Some(Button::SinglePlayer));
    for (phase, expected) in [(10, 4), (11, 4), (22, 4), (u64::MAX, 4)] {
        assert_eq!(
            sample(
                &state,
                Button::SinglePlayer,
                &frame(&state, phase, &art, (660., 210.))
            ),
            [expected * 8, 32, 80, 255]
        );
    }
    assert_eq!(
        state.activate_feedback(Button::SinglePlayer, 23),
        Some(Effect::None)
    );
    assert_eq!(state.page, Page::SinglePlayer);
    assert!(
        state.activation.is_none(),
        "departing control must not paint over another button"
    );
    state.set(Page::Controls);
    for (phase, expected) in [(30, 4), (31, 3), (32, 2), (43, 2)] {
        if phase == 30 {
            assert_eq!(
                state.activate_feedback(Button::EdgeScroll, phase),
                Some(Effect::EdgeScroll)
            );
        }
        let image = frame(&state, phase, &art, (-1., -1.));
        assert_eq!(
            sample(&state, Button::EdgeScroll, &image),
            [expected * 8, 32, 80, 255]
        );
        if let Some(path) = std::env::var_os("OPENYR_MENU_CLICK_PROOF") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("menu-click-phase-{phase}.png")),
                yr_render::png::encode_rgba(800, 600, &image),
            )
            .unwrap();
        }
    }
    state.set(Page::Main);
    assert_eq!(state.activate_feedback(Button::Internet, 50), None);
    assert!(state.activation.is_none());
}
#[test]
fn held_front_button_restores_idle_art_outside_its_hit_box() {
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.set(Page::Main);
    let art = art();
    let button = Button::SinglePlayer;
    let inside = (660., 210.);
    let outside = (630., 210.);
    state.press_button(Some(button));
    for (name, cursor, expected) in [
        ("press-inside", inside, 4),
        ("drag-out", outside, 2),
        ("drag-back", inside, 4),
    ] {
        let image = frame(&state, 10, &art, cursor);
        assert_eq!(
            sample(&state, button, &image),
            [expected * 8, 32, 80, 255],
            "{name}"
        );
        assert_eq!(state.pressed, Some(button));
        if let Some(path) = std::env::var_os("OPENYR_MENU_CLICK_PROOF") {
            let path = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join(format!("{name}.png")),
                yr_render::png::encode_rgba(800, 600, &image),
            )
            .unwrap();
        }
    }
}

#[test]
fn menu_click_animation_tolerates_missing_or_short_optional_sheet() {
    let mut state = State {
        front: true,
        ..State::default()
    };
    state.set(Page::Main);
    state.press_button(Some(Button::SinglePlayer));
    for count in [0, 3, 5, 17] {
        let mut art = art();
        art.buttons.truncate(count);
        let image = frame(&state, u64::MAX, &art, (660., 210.));
        assert_eq!(image.len(), 800 * 600 * 4);
        if count > 0 {
            let n = if count == 3 { 2 } else { 4 };
            assert_eq!(
                sample(&state, Button::SinglePlayer, &image),
                [n * 8, 32, 80, 255]
            );
        }
    }
}
