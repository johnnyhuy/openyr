use super::*;
use yr_app::{
    cursor::{Art, Kind},
    match_config::GameSpeed,
};

// A ten-position dial makes each cursor frame identifiable in the composed image.
const DIAL: [(usize, usize); 10] = [
    (27, 6),
    (36, 9),
    (41, 16),
    (41, 26),
    (36, 33),
    (27, 36),
    (18, 33),
    (13, 26),
    (13, 16),
    (18, 9),
];

fn dial_art(first: usize) -> Art {
    let mut sheet = Vec::new();
    for value in [0u16, 55, 43, 450] {
        sheet.extend_from_slice(&value.to_le_bytes());
    }
    sheet.resize(8 + 450 * 24, 0);
    for phase in 0..10 {
        let start = sheet.len() as u32;
        let header = 8 + (first + phase) * 24;
        sheet[header + 4..header + 8].copy_from_slice(&[55, 0, 43, 0]);
        sheet[header + 8] = 1;
        sheet[header + 20..header + 24].copy_from_slice(&start.to_le_bytes());
        let mut pixels = [0; 55 * 43];
        for (index, (x, y)) in DIAL.into_iter().enumerate() {
            for row in y - 2..=y + 2 {
                pixels[row * 55 + x - 2..=row * 55 + x + 2].fill(if index == phase {
                    1
                } else {
                    2
                });
            }
        }
        pixels[21 * 55 + 27] = 1;
        sheet.extend_from_slice(&pixels);
    }
    let mut palette = vec![0; 768];
    palette[3..9].copy_from_slice(&[63, 63, 63, 6, 43, 41]);
    Art::load(&AssetFs::from_files(vec![
        ("MOUSE.SHA".into(), sheet),
        ("MOUSEPAL.PAL".into(), palette),
    ]))
}

#[test]
fn move_and_entry_cursors_follow_match_speed_and_keep_their_hotspots() {
    use GameSpeed::*;
    let size = (800, 600);
    for (speed, hold) in [(VeryFast, 4), (Fast, 2), (Normal, 1), (Slow, 1)] {
        let (mut app, _, _) = scene(size);
        app.pointer.focused = true;
        app.view.zoom = if hold == 1 { 1.5 } else { 1.0 };
        let map = app.map.as_mut().unwrap();
        map.rgba = [39, 64, 63, 255].repeat((map.width * map.height) as usize);
        point_cell(&mut app, (14.5, 14.5), size);
        check_cycle(&mut app, Kind::Move, 31, speed, hold);

        let mut session = garrison::fixture("2");
        let id = garrison::spawn(&mut session, "E1", 14, 17, yr_sim::terrain::Loco::Foot);
        app.selected = [id].into();
        app.session = Some(session);
        point_at(&mut app, 1, size);
        check_cycle(&mut app, Kind::Enter, 89, speed, hold);
        click(&mut app);
        assert_eq!(app.pending, [Command::EnterBuilding { id, building: 1 }]);
    }
}

fn check_cycle(app: &mut App, kind: Kind, first: usize, speed: GameSpeed, hold: u64) {
    let name = format!("{kind:?}").to_lowercase();
    let size = app.camera_size();
    let session = app.session.as_mut().unwrap();
    session.sim.set_ai(None);
    session.match_config.speed = speed;
    session.cursor_art = dial_art(first);
    let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
    for _ in 0..=hold * 10 {
        assert_eq!(app.cursor_kind(size), kind);
        let sim = &app.session.as_ref().unwrap().sim;
        let tick = sim.tick();
        let state = sim.state_hash();
        app.compose(&mut frame, size.0, size.1);
        let white = |(x, y): (usize, usize)| {
            let col = app.cursor.0 as usize + x - 27;
            let row = app.cursor.1 as usize + y - 21;
            let i = 4 * (row * size.0 as usize + col);
            frame[i..i + 4] == [255; 4]
        };
        assert!(white((27, 21)));
        for (phase, pos) in DIAL.into_iter().enumerate() {
            assert_eq!(
                white(pos),
                phase as u64 == tick / hold % 10,
                "{speed:?} tick {tick} phase {phase}"
            );
        }
        capture(app, &format!("{name}-{speed:?}-{tick}"));
        assert_eq!(sim.state_hash(), state);
        app.session.as_mut().unwrap().sim.step(&[]);
    }
}
