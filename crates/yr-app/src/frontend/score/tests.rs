use super::*;
use crate::{
    frontend::{draw as draw_shell, Scene},
    match_config::{GameSpeed, Participant},
    menu::{Button, Effect, Layout, Page},
    retail_directory,
    session::save_tests::fresh,
};
use yr_formats::IniFile;
use yr_sim::{terrain::Loco, Command, Count, Fix};

const SIZES: [(u32, u32); 6] = [
    (320, 240),
    (640, 480),
    (800, 600),
    (1024, 768),
    (1920, 1080),
    (500, 1400),
];

fn n(units: u32, buildings: u32) -> Count {
    Count { units, buildings }
}

/// Invented players and numbers.
fn screen() -> Screen {
    let row = |name: &str, country, color, defeated, killed, points| Row {
        name: name.into(),
        country,
        color,
        defeated,
        tally: Tally {
            built: n(41, 12),
            lost: n(17, 3),
            killed,
            earned: 23_450,
            spent: 21_900,
            points,
        },
    };
    Screen {
        won: true,
        seconds: 1265,
        rows: vec![
            row(
                "Ada",
                Country::France,
                [248, 224, 64],
                false,
                n(30, 9),
                31_250,
            ),
            row("Basil", Country::Cuba, [248, 88, 72], true, n(12, 1), 9_400),
            row("Chen", Country::Yuri, [184, 120, 248], true, n(6, 0), 4_100),
        ],
        selected: 0,
    }
}

fn state() -> State {
    let mut state = State {
        score: screen(),
        ..Default::default()
    };
    state.set(Page::Score);
    state
}

fn plain(width: i32, height: i32, pixel: impl Fn(i32, i32) -> [u8; 4]) -> Image {
    Image {
        width: width as u32,
        height: height as u32,
        pixels: (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| pixel(x, y))
            .collect(),
    }
}

/// Bars, flags and a background painted here.
fn painted() -> art::Art {
    let bar = || {
        plain(BAR.0, BAR.1, |x, y| match y {
            0 => [120, 144, 184, 255],
            34.. => [8, 12, 20, 255],
            _ => [24 + (x / 12) as u8, 36 + (x / 16) as u8, 72, 255],
        })
    };
    let flag = |a: [u8; 4], b: [u8; 4]| plain(47, 23, move |x, _| if x < 23 { a } else { b });
    art::Art {
        score: Art {
            background: Some(plain(632, 568, |x, y| {
                [16, 24 + (y / 24) as u8, 40 + (x / 24) as u8, 255]
            })),
            bars: (0..10).map(|_| bar()).collect(),
            flags: vec![
                (
                    Country::France,
                    flag([40, 72, 168, 255], [216, 216, 216, 255]),
                ),
                (Country::Cuba, flag([184, 40, 40, 255], [40, 72, 168, 255])),
                (Country::Yuri, flag([120, 40, 168, 255], [24, 24, 24, 255])),
            ],
        },
        ..Default::default()
    }
}

fn render(art: &art::Art, state: &State, (w, h): (u32, u32), cursor: (f64, f64)) -> Vec<u8> {
    let mut frame = vec![0; (w * h * 4) as usize];
    let scene = Scene {
        state,
        movie: None,
        preview: None,
        phase: 0,
        cursor,
    };
    draw_shell(&mut frame, w, h, art, scene);
    frame
}

/// Shell pixels of one colour within a rectangle.
fn count(frame: &[u8], (x, y, w, h): (i32, i32, i32, i32), rgb: [u8; 3]) -> usize {
    let want = [rgb[0] & 0xf8, rgb[1] & 0xfc, rgb[2] & 0xf8];
    (y..y + h)
        .flat_map(|y| (x..x + w).map(move |x| ((y * 800 + x) * 4) as usize))
        .filter(|&at| frame[at..at + 3] == want)
        .count()
}

fn bar(i: i32) -> (i32, i32, i32, i32) {
    (LEFT, TOP + i * BAR.1, BAR.0, BAR.1)
}

#[test]
fn every_button_works_with_the_mouse_at_every_window_size() {
    for (width, height) in SIZES {
        for (button, effect, y) in [
            (Button::Restart, Effect::Restart, 199),
            (Button::Quit, Effect::Quit, 241),
            (Button::Continue, Effect::MainMenu, 535),
        ] {
            let mut state = state();
            let layout = Layout::for_state(&state, width, height);
            assert!(layout.front);
            let index = (state.buttons().iter().position(|b| b.0 == button)).unwrap();
            let place = layout.button(index, button);
            assert_eq!(place, (644, y, 156, 42));
            let centre = (
                layout.origin.0 + f64::from(place.0 + 78) * layout.scale,
                layout.origin.1 + f64::from(place.1 + 21) * layout.scale,
            );
            assert_eq!(layout.hit(&state, centre), Some(button), "{width}x{height}");
            assert_eq!(state.activate(button), effect);
        }
    }
}

#[test]
fn enter_continues_and_escape_does_not_throw_the_screen_away() {
    let mut state = state();
    assert_eq!(state.buttons()[state.focus].0, Button::Continue);
    assert_eq!(state.escape(), Effect::None);
    assert_eq!(state.page, Page::Score);
    for expected in [Button::Restart, Button::Quit, Button::Continue] {
        state.navigate(1);
        assert_eq!(state.buttons()[state.focus].0, expected);
    }
}

#[test]
fn each_player_has_a_bar_with_a_flag_and_numbers_in_their_colour() {
    let state = state();
    let art = painted();
    let away = (-1.0, -1.0);
    let frame = render(&art, &state, (800, 600), away);
    for (i, row) in state.score.rows.iter().enumerate() {
        let (x, y, w, h) = bar(2 + i as i32);
        for column in &COLUMNS {
            let cell = (x + column.left, y, column.width, h);
            assert!(
                count(&frame, cell, row.color) > 15,
                "{} {}",
                row.name,
                column.label.1
            );
        }
        // Nobody else's colour is on this bar.
        for other in state.score.rows.iter().filter(|r| r.name != row.name) {
            assert_eq!(count(&frame, (x, y, w, h), other.color), 0);
        }
        let flag = &art.score.flags[i].1.pixels[..3];
        let place = (x + FLAG.0, y + FLAG.1, 23, 23);
        assert_eq!(count(&frame, place, [flag[0], flag[1], flag[2]]), 23 * 23);
    }
    // Bars nobody needs stay away, and the picture shows.
    let (x, y, ..) = bar(5);
    let at = ((y * 800 + x) * 4) as usize;
    let back = &art.score.background.as_ref().unwrap().pixels;
    let source = ((y * 632 + x) * 4) as usize;
    assert_eq!(frame[at], back[source] & 0xf8);
    assert_eq!(frame[at + 2], back[source + 2] & 0xf8);
    for caption in 0..2 {
        assert!(count(&frame, bar(caption), [255, 255, 0]) > 100);
    }
    // A defeat reads differently, and so does a longer match.
    let mut lost = state.clone();
    lost.score.won = false;
    lost.score.seconds += 3600;
    let other = render(&art, &lost, (800, 600), away);
    let (x, y, w, h) = bar(0);
    for (x, w) in [(x, w / 2), (x + w / 2, w / 2)] {
        let half = (x, y, w, h);
        assert_ne!(
            count(&frame, half, [255, 255, 0]),
            count(&other, half, [255, 255, 0])
        );
    }
}

#[test]
fn the_screen_draws_without_any_art_and_at_every_size() {
    let state = state();
    for (w, h) in SIZES {
        for art in [art::Art::default(), painted()] {
            let frame = render(&art, &state, (w, h), (0.0, 0.0));
            assert!(frame
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] == [248, 252, 0]));
        }
    }
}

#[test]
fn the_status_line_explains_columns_and_details_a_row() {
    let art = art::Art::default();
    let mut s = screen();
    let at = |bar: i32, x: i32| Some((LEFT + x, TOP + bar * BAR.1 + 9));
    assert_eq!(status(&art, &s, at(0, 9)), "How long the match lasted.");
    for column in &COLUMNS {
        assert_eq!(status(&art, &s, at(1, column.left + 2)), column.tip.1);
    }
    let own = "Units and buildings: 41 + 12 built, 17 + 3 lost, 30 + 9 destroyed. \
               Earned 23450, spent 21900.";
    assert_eq!(status(&art, &s, None), own);
    assert!(status(&art, &s, at(3, 9)).contains("12 + 1 destroyed"));
    assert_eq!(status(&art, &s, at(5, 9)), own);
    for (delta, selected) in [(-1, 0), (1, 1), (1, 2), (1, 2), (-1, 1)] {
        s.select(delta);
        assert_eq!(s.selected, selected);
    }
    assert!(status(&art, &s, None).contains("12 + 1 destroyed"));
    assert_eq!(s.row_at((LEFT - 1, TOP + 80)), None);
    assert_eq!(s.row_at((LEFT, TOP + 2 * BAR.1)), Some(0));
    assert_eq!(s.row_at((LEFT + 439, TOP + 5 * BAR.1 - 1)), Some(2));
    assert_eq!(s.row_at((LEFT, TOP + 5 * BAR.1)), None);
    assert_eq!(s.row_at((LEFT, TOP - 1)), None);
}

#[test]
fn the_match_length_follows_the_installed_format() {
    let art = art::Art::default();
    for (seconds, text) in [
        (0, "Time: 00:00"),
        (1265, "Time: 21:05"),
        (3599, "Time: 59:59"),
        (3661, "Time: 01:01:01"),
        (360_000, "Time: 100:00:00"),
    ] {
        assert_eq!(time(&art, seconds), text);
    }
}

#[test]
fn rows_start_with_whoever_is_still_standing_and_then_follow_the_score() {
    let rules = yr_rules::Rules::load(
        &IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\n"),
        &IniFile::default(),
    );
    let mut session = fresh("E1", 900, None);
    assert_eq!(Screen::of(&session), None, "an older match keeps its card");
    session.sim.configure_scores(&session.kinds, &rules);
    session.match_config.speed = GameSpeed::Fast;
    session.match_config.second_computer = Some(Participant {
        name: "Third".into(),
        country: Country::Iraq,
        color: 4,
        team: 0,
        start: None,
    });
    session.owner_colors = [[1; 3], [2; 3], [3; 3], [4; 3]];
    let spawn = |x: i32, id, owner| {
        [
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(x),
                y: Fix::ZERO,
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 10,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner },
        ]
    };
    let soldiers = [(OWNER_PLAYER, 1), (OWNER_ENEMY, 2), (SECOND_COMPUTER, 3)];
    for (owner, id) in soldiers {
        session.sim.step(&spawn(id as i32 * 9, id, owner));
    }
    for _ in session.sim.tick()..90 {
        session.sim.step(&[]);
    }
    session.outcome = Outcome::Lost;
    let names = |s: &Screen| s.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    let all = Screen::of(&session).unwrap();
    assert_eq!(names(&all), ["Commander", "Computer", "Third"]);
    assert_eq!((all.seconds, all.won, all.selected), (3, false, 0));
    session.sim.step(&[Command::Destroy { id: 1 }]);
    let lost = Screen::of(&session).unwrap();
    assert_eq!(names(&lost), ["Computer", "Third", "Commander"]);
    assert_eq!(lost.selected, 2, "the player's own row");
    let flags: Vec<_> = (lost.rows.iter())
        .map(|r| (r.defeated, r.color[0], r.country, r.tally.lost.units))
        .collect();
    assert_eq!(
        flags,
        [
            (false, 2, Country::America, 0),
            (false, 4, Country::Iraq, 0),
            (true, 1, Country::America, 1),
        ]
    );
}

#[test]
fn equal_standing_is_settled_by_the_score() {
    let mut session = fresh("E1", 900, None);
    let rules = yr_rules::Rules::load(
        &IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\n"),
        &IniFile::default(),
    );
    session.sim.configure_scores(&session.kinds, &rules);
    // Both sides are gone. Only the computer brought anything home.
    session.sim = {
        let bytes = session.sim.save_bytes().unwrap();
        let text = std::str::from_utf8(&bytes[12..]).unwrap();
        let zero = r#"{"units":0,"buildings":0}"#;
        let side = format!(
            r#""sides":{{"1":{{"built":{zero},"lost":{zero},"killed":{zero},"earned":0,"spent":0,"points":50}}}}"#
        );
        let mut changed = bytes[..12].to_vec();
        changed.extend(text.replacen(r#""sides":{}"#, &side, 1).bytes());
        yr_sim::Sim::from_save_bytes(&changed).unwrap()
    };
    let screen = Screen::of(&session).unwrap();
    assert!(screen.rows.iter().all(|row| row.defeated));
    assert_eq!(screen.rows[0].name, "Computer");
    assert_eq!((screen.rows[0].tally.points, screen.selected), (50, 1));
}

/// Writes public proof when asked to. Everything in it is painted above.
#[test]
fn painted_screen() {
    let mut state = state();
    state.keyboard_focus = true;
    let frame = render(&painted(), &state, (800, 600), (-1.0, -1.0));
    if let Some(path) = std::env::var_os("OPENYR_SCORE_PROOF") {
        std::fs::write(path, yr_render::png::encode_rgba(800, 600, &frame)).unwrap();
    }
}

#[test]
fn retail_score_art_and_words_are_found_for_each_side() {
    let dir = retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    for (side, name) in [
        (Side::Allied, "allied"),
        (Side::Soviet, "soviet"),
        (Side::Yuri, "yuri"),
    ] {
        let art = art::Art::load_with_score(&fs, side);
        assert!(art.score.background.is_some(), "{name}");
        assert_eq!((art.score.bars.len(), art.score.flags.len()), (10, 10));
        for column in &COLUMNS {
            for (key, _) in [column.label, column.tip] {
                assert_ne!(art.label(key, "missing"), "missing", "{key}");
            }
        }
        for key in [
            "GUI:SkirmishScore",
            "GUI:Continue",
            "GUI:Restart",
            "STT:MPScoreButtonContinue",
            "STT:MPScoreLabelTime",
            "TXT_VICTORIOUS",
            "TXT_SCENARIO_LOST",
        ] {
            assert_ne!(art.label(key, "missing"), "missing", "{key}");
        }
        assert!(time(&art, 3661).contains("01:01:01"));
        assert!(time(&art, 61).contains("01:01"));
        let state = state();
        let frame = render(&art, &state, (800, 600), (-1.0, -1.0));
        for (i, row) in state.score.rows.iter().enumerate() {
            assert!(count(&frame, bar(2 + i as i32), row.color) > 100, "{name}");
        }
        // Private: these pixels come from the game.
        if let Some(dir) = std::env::var_os("OPENYR_SCORE_PRIVATE") {
            let path = std::path::Path::new(&dir).join(format!("{name}.png"));
            std::fs::write(path, yr_render::png::encode_rgba(800, 600, &frame)).unwrap();
        }
    }
}
