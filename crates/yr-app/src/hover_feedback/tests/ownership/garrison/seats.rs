use super::*;

#[test]
fn occupant_marks_follow_arrivals_selection_and_evacuation() {
    let size = (800, 600);
    let (mut app, _, _) = scene(size);
    boarding::prepare_scene(&mut app);
    app.view.zoom = 2.;
    app.menu.settings.tooltips = false;
    app.sprites = Some(std::cell::RefCell::new(house_with_courier()));
    let mut s = fixture("2");
    s.sim.set_ai(None);
    s.sim.set_field_timing(vec![5; s.kinds.len()]);
    let people = [(16, 18), (14, 19)].map(|(x, y)| spawn(&mut s, "E1", x, y, Loco::Foot));
    let audio = PreferenceDirectory::new();
    s.match_config.speed = yr_app::match_config::GameSpeed::Slow;
    let start = s.sim.tick();
    app.audio = Some(entry_audio::record(&s, &audio));
    app.session = Some(s);
    app.selected = people.into();
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::Enter);
    click(&mut app);
    app.order_feedback.clear();

    let check = |app: &App, name: &str, count: usize| {
        let s = app.session.as_ref().unwrap();
        assert_eq!(s.sim.occupants(1).len(), count);
        let before = s.sim.state_hash();
        let frame = roof::paint(app);
        capture(app, name);
        // A 1x1 foundation at double zoom extends 60 pixels left of centre.
        let left = (size.0 - SIDEBAR_W) / 2 - 60;
        for i in 0..2 {
            let x = left + 3 + 4 * i;
            let y = size.1 / 2 - 8 + 2 * i;
            let offset = ((y * size.0 + x) * 4) as usize;
            let colour = if i < count as u32 {
                [96, 236, 100, 255]
            } else {
                [76, 82, 91, 255]
            };
            assert_eq!(&frame[offset..offset + 4], &colour, "{name} slot {i}");
        }
        assert_eq!(s.sim.state_hash(), before);
    };
    let mut seen = [None; 3];
    for step in 0..=48 {
        capture(&app, &format!("seats-walk-{step:02}"));
        let count = app.session.as_ref().unwrap().sim.occupants(1).len();
        if seen[count].is_none() {
            check(&app, &format!("seats-{count}"), count);
            seen[count] = Some(app.session.as_ref().unwrap().sim.tick());
        }
        if count == 2 {
            break;
        }
        app.tick_session();
    }
    let [empty, inside, full] = seen.map(Option::unwrap);
    assert!(empty < inside && inside < full);
    click(&mut app);
    assert_eq!(app.selected, [1].into());
    app.pointer.inside = false;
    check(&app, "seats-selected", 2);
    point_at(&mut app, 1, size);
    assert_eq!(app.cursor_kind(size), Kind::Evacuate);
    click(&mut app);
    app.tick_session();
    check(&app, "seats-out", 0);
    let exit = app.session.as_ref().unwrap().sim.tick();
    for _ in 0..4 {
        app.tick_session();
    }
    app.audio.take().unwrap().finish().unwrap();
    entry_audio::verify(&audio, start, inside, exit);
}
