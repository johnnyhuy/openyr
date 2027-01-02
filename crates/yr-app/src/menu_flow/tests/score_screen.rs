//! The end of a match that keeps counts, from the last tick to the menu.

use super::*;
use crate::hover_feedback::authored_match;
use yr_formats::audio::{decode_wav, encode_wav, Pcm};
use yr_sim::{Count, OWNER_ENEMY, OWNER_PLAYER};

fn finished(install: &Path, loser: u8) -> App {
    let mut app = new_app(install.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.session = Some(authored_match());
    let session = app.session.as_ref().unwrap();
    let units = session.sim.units().iter().map(|u| (u.id, u.owner));
    let buildings = session.sim.buildings().iter().map(|b| (b.id, b.owner));
    app.pending = (units.chain(buildings))
        .filter(|(_, owner)| *owner == loser)
        .map(|(id, _)| Command::Destroy { id })
        .collect();
    assert!(!app.pending.is_empty());
    assert!(app.advance_clock(app.last_tick + Duration::from_millis(100)));
    app
}

fn bytes(app: &App) -> Vec<u8> {
    yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap()
}

#[test]
fn a_finished_match_opens_its_score_and_stands_still() {
    let scratch = Scratch::new();
    for (loser, won) in [(OWNER_ENEMY, true), (OWNER_PLAYER, false)] {
        let mut app = finished(&scratch.0, loser);
        assert_eq!(app.menu.page, Page::Score);
        assert!(!app.menu.front);
        let score = app.menu.score.clone();
        assert_eq!((score.won, score.rows.len()), (won, 2));
        let (first, last) = (&score.rows[0], &score.rows[1]);
        assert!(!first.defeated && last.defeated);
        assert!(last.tally.lost.buildings > 0);
        assert_eq!(first.tally.lost, Count::default());
        assert_eq!(score.rows[score.selected].name, "Commander");
        // The lamp of the shell blinks while the match stands still.
        let (saved, phase) = (bytes(&app), app.front_phase);
        app.front_epoch -= Duration::from_secs(2);
        app.view.dirty = false;
        app.poll_front_presentation();
        assert!(app.front_phase != phase && app.view.dirty);
        assert!(!app.advance_clock(app.last_tick + Duration::from_secs(60)));
        assert_eq!(bytes(&app), saved);
        let mut frame = vec![0; (WIN_W * WIN_H * 4) as usize];
        app.compose(&mut frame, WIN_W, WIN_H);
        assert!(frame
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [248, 252, 0]));
    }
}

#[test]
fn keys_and_the_mouse_choose_a_row_and_leave_for_the_menu() {
    let scratch = Scratch::new();
    let mut app = finished(&scratch.0, OWNER_ENEMY);
    let own = app.menu.score.selected;
    app.menu_key_code(KeyCode::ArrowRight, None, false);
    assert_eq!(app.menu.score.selected, own + 1);
    app.menu_key_code(KeyCode::ArrowLeft, None, false);
    assert_eq!(app.menu.score.selected, own);
    let layout = Layout::for_state(&app.menu, WIN_W, WIN_H);
    app.cursor = (
        layout.origin.0 + 300.0 * layout.scale,
        layout.origin.1 + 235.0 * layout.scale,
    );
    app.menu_mouse(ElementState::Pressed, MouseButton::Left);
    app.menu_mouse(ElementState::Released, MouseButton::Left);
    assert_eq!(
        (app.menu.page.clone(), app.menu.score.selected),
        (Page::Score, 1)
    );
    app.menu_key_code(KeyCode::Escape, None, false);
    app.menu_mouse(ElementState::Pressed, MouseButton::Right);
    assert_eq!(app.menu.page, Page::Score);
    app.menu_key_code(KeyCode::Enter, None, false);
    assert!(app.menu.front && app.session.is_none());

    let mut app = finished(&scratch.0, OWNER_ENEMY);
    click(&mut app, Button::Continue);
    assert!(app.menu.front && app.session.is_none());
    let mut app = finished(&scratch.0, OWNER_ENEMY);
    click(&mut app, Button::Quit);
    assert!(app.quit_requested);
}

#[test]
fn a_restart_that_is_cancelled_or_fails_returns_to_the_score() {
    let scratch = Scratch::new();
    let mut app = finished(&scratch.0, OWNER_ENEMY);
    let saved = bytes(&app);
    let score = app.menu.score.clone();
    click(&mut app, Button::Restart);
    assert_eq!(app.menu.page, Page::Loading);
    app.menu_key_code(KeyCode::Escape, None, false);
    finish_load(&mut app);
    assert_eq!(app.menu.page, Page::Score);
    // There is no game in this folder.
    click(&mut app, Button::Restart);
    finish_load(&mut app);
    assert!(matches!(&app.menu.page, Page::Message { back, .. } if **back == Page::Score));
    click(&mut app, Button::Back);
    assert_eq!(app.menu.page, Page::Score);
    assert_eq!((app.menu.score.clone(), bytes(&app)), (score, saved));
}

#[test]
fn a_saved_result_opens_its_score_again() {
    let scratch = Scratch::new();
    let app = finished(&scratch.0, OWNER_ENEMY);
    let saved = bytes(&app);
    let mut session = authored_match();
    yr_app::snapshot::restore(&mut session, &saved).unwrap();
    let mut again = new_app(scratch.0.to_string_lossy().into(), "EB1.MMX".into(), 1);
    again.session = Some(session);
    assert!(!again.advance_clock(again.last_tick + Duration::from_millis(100)));
    assert_eq!(again.menu.page, Page::Score);
    assert_eq!(again.menu.score, app.menu.score);
    assert_eq!(bytes(&again), saved);
}

#[test]
fn the_score_theme_takes_over_and_starts_again() {
    let scratch = Scratch::new();
    let install = &scratch.0;
    for (repeat, loops) in [("yes", true), ("no", false)] {
        let themes = format!(
            "[Themes]\n0=Amber\n1=SCORE\n[Amber]\nSound=Warm\n\
             [SCORE]\nSound=Tally\nNormal=no\nRepeat={repeat}\n"
        );
        std::fs::write(install.join("THEMEMD.INI"), themes).unwrap();
        for (name, sample, frames) in [("Warm", 6000, 44_100), ("Tally", -6000, 2000)] {
            let pcm = Pcm {
                sample_rate: 44_100,
                channels: 1,
                samples: vec![sample; frames],
            };
            std::fs::write(
                install.join(format!("{name}.wav")),
                encode_wav(&pcm).unwrap(),
            )
            .unwrap();
        }
        let out = install.join(format!("capture-{repeat}"));
        std::fs::create_dir(&out).unwrap();
        let mut app = finished(install, OWNER_ENEMY);
        app.menu.set(Page::Closed);
        let session = app.session.as_ref().unwrap();
        let audio = yr_app::audio::AudioScene::capture(
            install.to_str().unwrap(),
            "",
            session,
            out.to_str().unwrap(),
        )
        .unwrap();
        app.set_match_audio(Some(audio));
        assert!(!app.advance_clock(app.last_tick + Duration::from_millis(100)));
        assert_eq!(app.menu.page, Page::Score);
        // Ten ticks are longer than the theme.
        let mut audio = app.audio.take().unwrap();
        let session = app.session.as_ref().unwrap();
        for _ in 0..10 {
            audio.update(session, &[]);
        }
        audio.finish().unwrap();
        let wave = decode_wav(&std::fs::read(out.join("audio.wav")).unwrap()).unwrap();
        let low = wave.samples.iter().filter(|s| **s < -1000).count();
        let high = wave.samples.iter().filter(|s| **s > 1000).count();
        assert!(low > 0 && high < 200, "{repeat}: {low} {high}");
        let one = 2000 * usize::from(wave.channels);
        assert_eq!(low > one + 200, loops, "{repeat}: {low}");
    }
}
