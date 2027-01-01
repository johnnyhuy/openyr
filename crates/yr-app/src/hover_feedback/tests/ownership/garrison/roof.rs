use super::*;

const SIZE: (u32, u32) = (800, 600);
const HOST: u32 = 1;

fn house(zoom: f32) -> (App, u32) {
    let (mut app, _, _) = scene(SIZE);
    app.selected.clear();
    app.map.as_mut().unwrap().rgba = [34, 52, 44, 255].repeat(1600 * 1200);
    let mut s = fixture("2");
    s.sim.set_ai(None);
    let walker = spawn(&mut s, "E1", 14, 17, Loco::Foot);
    app.sprites = Some(std::cell::RefCell::new(house_bank()));
    app.session = Some(s);
    app.view.zoom = zoom;
    point_at(&mut app, HOST, SIZE);
    app.pointer.focused = true;
    (app, walker)
}
pub(super) fn paint(app: &App) -> Vec<u8> {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    frame
}

#[test]
fn roof_pointer_selects_and_enters_through_the_visible_top_edge() {
    for zoom in [1.0, 1.5, 2.0] {
        let (mut app, walker) = house(zoom);
        let (x, y) = app.cursor;
        let frame = paint(&app);
        // Locate the painted trim after nearest-neighbour scaling and rounding.
        let roof = (0..y as usize)
            .rev()
            .find(|row| {
                let at = 4 * (*row * SIZE.0 as usize + x as usize);
                frame[at..at + 3] == [46, 81, 196]
            })
            .unwrap();
        let top = (x, roof as f64);
        app.pointer_moved(top);
        let ground = app.window_to_cell(top).unwrap();
        let tile = (ground.0.floor() as i32, ground.1.floor() as i32);
        assert_ne!(tile, (19, 18));
        let empty = app.cursor_kind(SIZE);
        assert_eq!(empty, Kind::Select);
        if zoom == 1.0 {
            capture(&app, "roof-select");
        }
        app.selected = [walker].into();
        eprintln!(
            "ROOF zoom {zoom} tile {tile:?} empty {empty:?} walker {:?}",
            app.cursor_kind(SIZE)
        );
        capture(&app, &format!("roof-{zoom}-entry"));
        assert_eq!(app.cursor_kind(SIZE), Kind::Enter);
        assert_eq!(app.hover_target(SIZE).unwrap().id, HOST);
        click(&mut app);
        assert_eq!(
            app.pending,
            [Command::EnterBuilding {
                id: walker,
                building: HOST
            }]
        );
        for step in 1..=25 {
            app.tick_session();
            if zoom == 1.0 {
                capture(&app, &format!("roof-walk-{step:02}"));
            }
        }
        assert_eq!(app.session.as_ref().unwrap().sim.occupants(HOST).len(), 1);
        paint(&app);
        click(&mut app);
        assert_eq!(app.selected, [HOST].into());
        assert_eq!(app.cursor_kind(SIZE), Kind::Evacuate);
        capture(&app, &format!("roof-{zoom}-exit"));
        click(&mut app);
        assert_eq!(app.pending, [Command::Evacuate { building: HOST }]);
        app.tick_session();
        let sim = &app.session.as_ref().unwrap().sim;
        assert!(sim.occupants(HOST).is_empty());
        assert!(sim.units().iter().any(|u| u.id == walker));
        if zoom == 1.0 {
            capture(&app, "roof-outside");
        }
    }
}

#[test]
fn roof_pointer_keeps_clear_pixels_and_drops_stale_footprints() {
    let (mut app, walker) = house(1.0);
    let (x, y) = app.cursor;
    app.selected = [walker].into();
    let top = (x, y - 17.0);
    let corner = (x - 4.0, y - 19.0);
    let frame = paint(&app);
    let at = 4 * (corner.1 as usize * SIZE.0 as usize + corner.0 as usize);
    assert_eq!(&frame[at..at + 3], &[34, 52, 44]);
    assert!(app.building_point(corner).is_none());
    assert_eq!(app.world_action(corner).unwrap().cursor, Kind::Move);
    assert_eq!(app.world_action(top).unwrap().cursor, Kind::Enter);
    app.view.cam_x += 64.0;
    assert!(app.building_point(top).is_none());
    paint(&app);
    assert!(app.building_point(top).is_none());
    let shifted = (x - 64.0, top.1);
    assert_eq!(app.world_action(shifted).unwrap().cursor, Kind::Enter);
    app.view.zoom = 1.5;
    assert!(app.building_point(shifted).is_none());
    app.view.zoom = 1.0;
    app.frame_size = (640, 480);
    assert!(app.building_point(shifted).is_none());
    app.frame_size = SIZE;
    app.pending.push(Command::Destroy { id: HOST });
    app.tick_session();
    assert!(app.building_point(shifted).is_none());
    paint(&app);
    assert!(app.building_point(shifted).is_none());
}

#[test]
fn roof_pointer_sends_the_previewed_service_to_the_plant() {
    let Some(directory) = retail_directory() else {
        return;
    };
    let mut app = new_app(directory.to_string_lossy().into(), "EB1.MMX".into(), 1);
    app.frame_size = SIZE;
    app.pointer.focused = true;
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    let s = app.load_session().unwrap();
    let plant = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && s.kinds[usize::from(b.kind)] == "GAPOWR")
        .unwrap()
        .id;
    app.session = Some(s);
    for zoom in [0.5, 1.0, 2.0] {
        app.pending.clear();
        app.order_feedback.clear();
        app.view.zoom = zoom;
        point_at(&mut app, plant, SIZE);
        app.service_mode = ServiceMode::Sell;
        paint(&app);
        let (x, y) = app.cursor;
        let s = app.session.as_ref().unwrap();
        // Sample ten native pixels below the top of this plant. The
        // ground ray through this pixel misses every foundation.
        let top = (x, y - 60.0 * f64::from(zoom));
        let ground = app.window_to_cell(top).unwrap();
        let tile = (ground.0.floor() as i32, ground.1.floor() as i32);
        assert_eq!(app.service_mode.target(s, tile), None);
        app.pointer_moved(top);
        assert_eq!(app.hover_target(SIZE).unwrap().id, plant);
        assert_eq!(app.cursor_kind(SIZE), Kind::Sell);
        let command = app.world_action(top).unwrap().commands;
        assert!(matches!(command.as_slice(),[Command::Sell{id,..}] if *id==plant));
        click(&mut app);
        assert_eq!(app.pending, command);
        eprintln!("ROOF sale zoom {zoom} at {top:?} matched plant {plant}");
    }
    let proof = std::env::var_os("OPENYR_ROOF_PRIVATE").map(PathBuf::from);
    let save = |app: &App, name: &str| {
        if let Some(folder) = &proof {
            std::fs::create_dir_all(folder).unwrap();
            snapshot::save(
                app.session.as_ref().unwrap(),
                &folder.join(format!("{name}.oyrsave")),
            )
            .unwrap();
        }
    };
    save(&app, "before");
    app.tick_session();
    assert!(!app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .any(|b| b.id == plant));
    assert!(app.building_point(app.cursor).is_none());
    save(&app, "sold");
    for _ in 0..20 {
        app.tick_session();
    }
    save(&app, "continued");
}

#[test]
fn roof_pointer_tracks_the_top_body_without_claiming_shadows() {
    use yr_render::sprites::{Sprite, SHADOW_ALPHA};
    let sprite = Sprite {
        w: 4,
        h: 1,
        ax: 0,
        ay: 0,
        rgba: [0, SHADOW_ALPHA, 255, 127]
            .into_iter()
            .flat_map(|a| [20, 40, 60, a])
            .collect(),
    };
    let mut ids = [9; 4];
    let mut pixels = [0; 16];
    blit_sprite(
        &mut pixels,
        4,
        1,
        &sprite,
        0.,
        0.,
        1.,
        SpritePass::Object(&mut ids, 1, None),
    );
    assert_eq!(ids, [9, 9, 1, 1]);
    // A nearer unit covers the right side. Transparent and shadow
    // pixels leave the previously visible building alone.
    blit_sprite(
        &mut pixels,
        4,
        1,
        &sprite,
        0.,
        0.,
        1.,
        SpritePass::Object(&mut ids, 0, None),
    );
    assert_eq!(ids, [9, 9, 0, 0]);
    draw_diamond(&mut pixels, (4, 1), (0., 0.), 1., [0; 4], Some(&mut ids));
    assert_eq!(ids, [0; 4]);
}

#[test]
fn roof_pointer_respects_current_sight_before_the_next_redraw() {
    let (mut app, _) = house(1.0);
    let top = (app.cursor.0, app.cursor.1 - 17.);
    paint(&app);
    assert_eq!(app.world_action(top).unwrap().select, Some(HOST));
    let s = app.session.as_mut().unwrap();
    s.explored_terrain_fog = true;
    s.sim.enable_exploration(vec![0; s.kinds.len()]);
    assert!(app.building_point(top).is_none());
    assert_ne!(app.world_action(top).unwrap().building_target, Some(HOST));
    paint(&app);
    assert!(app.building_point(top).is_none());
}
