use super::*;

const YURI: (i32, i32) = (7, 10);
const TANK: (i32, i32) = (12, 10);

/// A controller of this side and an enemy of it with a link that is new. The
/// third unit stands out of reach, so that the other side has something left.
fn linked(side: u8, victim: u8) -> App {
    let (mut session, rules) = authored_session(true);
    let kinds = session.kinds.clone();
    session.sim.configure_mind_control(&kinds, &rules);
    let (yuri, tank) = (kind_id(&session, "MINDER"), kind_id(&session, "MTNK"));
    let gun = WeaponSpec::from_rules(&rules, "TakeMind");
    let mut app = authored_app(session);
    for (id, owner, command) in [
        (1, side, spawn_unit(yuri, YURI.0, YURI.1, 200, gun)),
        (2, victim, spawn_unit(tank, TANK.0, TANK.1, 200, None)),
        (3, victim, spawn_unit(tank, 21, 21, 200, None)),
    ] {
        app.pending
            .extend([command, Command::AssignOwner { id, owner }]);
    }
    app.tick_session();
    app
}

fn sim(app: &App) -> &yr_sim::Sim {
    &app.session.as_ref().unwrap().sim
}

/// Pixels of this colour half way between the two, clear of both bodies.
fn line(app: &App, color: [u8; 3]) -> usize {
    let frame = compose_sized(app);
    let map = app.map.as_ref().unwrap();
    let cell = |from: i32, to: i32| (from + to) as f32 / 2. + 0.5;
    let middle = (cell(YURI.0, TANK.0), cell(YURI.1, TANK.1));
    let (mx, _) = yr_app::interaction::ground_point(map, sim(app).terrain(), middle);
    let middle = app.camera.projection(&app.view).0.project(mx);
    let blank = vec![0; frame.len()];
    (field_diff(&frame, &blank, app.frame_size).iter())
        .filter(|&&(x, _, pixel)| pixel == color && (f64::from(x) - middle).abs() < 40.)
        .count()
}

#[test]
fn a_new_link_shows_a_line_and_later_only_for_a_selected_end() {
    let mut app = linked(OWNER_PLAYER, OWNER_ENEMY);
    assert_eq!(sim(&app).mind_controller(2), Some(1));
    let color = [40, 120, 240];
    let drawn = line(&app, color);
    assert!(drawn > 40, "{drawn}");
    let born = sim(&app).mind_links().next().unwrap().since;
    while sim(&app).tick() < born + 19 {
        app.tick_session();
    }
    assert!(line(&app, color) > 40);
    app.tick_session();
    assert_eq!(line(&app, color), 0);
    for end in [1, 2] {
        app.selected = [end].into();
        assert!(line(&app, color) > 40, "{end}");
    }
    app.selected = [3].into();
    assert_eq!(line(&app, color), 0);
}

#[test]
fn the_line_has_the_colour_of_the_side_that_controls() {
    let app = linked(OWNER_ENEMY, OWNER_PLAYER);
    assert_eq!(line(&app, [40, 120, 240]), 0);
    assert!(line(&app, [240, 50, 40]) > 40);
}

#[test]
fn an_animation_stays_over_the_held_unit_until_the_link_ends() {
    let mut app = linked(OWNER_PLAYER, OWNER_ENEMY);
    for _ in 0..200 {
        app.tick_session();
    }
    let session = app.session.as_ref().unwrap();
    let marks = yr_app::mind::marks(session);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].name, "HALO");
    let held = &session.sim.units()[1];
    assert_eq!((marks[0].x, marks[0].y), (held.x, held.y));
    let with = compose_sized(&app);
    app.pending.push(Command::Destroy { id: 1 });
    app.tick_session();
    assert_eq!(sim(&app).units()[0].owner, OWNER_ENEMY);
    let session = app.session.as_ref().unwrap();
    assert!(yr_app::mind::marks(session).is_empty());
    assert_ne!(with, compose_sized(&app));
}

#[test]
fn a_unit_that_is_taken_leaves_the_selection_of_the_player() {
    let (mut session, rules) = authored_session(true);
    let kinds = session.kinds.clone();
    session.sim.configure_mind_control(&kinds, &rules);
    let (yuri, tank) = (kind_id(&session, "MINDER"), kind_id(&session, "MTNK"));
    let mut app = authored_app(session);
    for (id, x) in [(1, 12), (2, 14)] {
        let owner = OWNER_PLAYER;
        app.pending.extend([
            spawn_unit(tank, x, 10, 200, None),
            Command::AssignOwner { id, owner },
        ]);
    }
    app.tick_session();
    app.selected = [1, 2].into();
    let gun = WeaponSpec::from_rules(&rules, "TakeMind");
    app.pending.extend([
        spawn_unit(yuri, YURI.0, YURI.1, 200, gun),
        Command::AssignOwner {
            id: 3,
            owner: OWNER_ENEMY,
        },
    ]);
    app.tick_session();
    assert_eq!(sim(&app).mind_controller(1), Some(3));
    assert_eq!(app.selected, [2].into());
}

/// The installed clip never ends by itself, so only its link may play it.
#[test]
fn retail_mind_control_draws_its_line_and_its_clip() {
    let dir = crate::menu_flow::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let dir = dir.to_str().unwrap();
    let fs = AssetFs::open(std::path::Path::new(dir)).unwrap();
    let rules = yr_rules::Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    let clip = rules.globals.controlled_animation_type.clone().unwrap();
    let mut app = new_app(dir.into(), "EB1.MMX".into(), 1);
    app.map = Some(yr_render::render_map_background(dir, "EB1.MMX", 1).unwrap());
    app.sprites = load_sprites(dir, "EB1.MMX");
    {
        let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
        assert!(bank.get_effect(&clip, 0).is_none());
        let first = bank.get_lasting_effect(&clip, 0).unwrap().rgba.clone();
        assert!((1..40).any(|t| bank.get_lasting_effect(&clip, t).unwrap().rgba != first));
        assert!(bank.get_lasting_effect(&clip, 1_000_000).is_some());
    }
    let mut config = yr_app::match_config::MatchConfig::default();
    config.players[0].country = yr_app::match_config::Country::Yuri;
    let options = yr_app::session::StartOptions::default();
    let mut session =
        yr_app::session::load_with_config(dir, "EB1.MMX", 7, options, config).unwrap();
    let grid = session.sim.terrain().unwrap().clone();
    let (cx, cy) = crate::combat_depth_tests::flat_patch(&grid);
    let (cx, cy) = (i32::from(cx), i32::from(cy));
    session.sim = yr_sim::Sim::new(42);
    session.sim.set_terrain(grid);
    let kinds = session.kinds.clone();
    session.sim.configure_mind_control(&kinds, &rules);
    let [brain, tank, man] = ["MIND", "LTNK", "INIT"].map(|id| kind_id(&session, id));
    app.session = Some(session);
    app.view.zoom = 2.0;
    app.center_world_at((cx as f32 + 2., cy as f32 + 2.), (WIN_W - SIDEBAR_W, WIN_H));
    let gun = WeaponSpec::from_rules(
        &rules,
        rules.techno("MIND").unwrap().primary.as_ref().unwrap(),
    );
    for (id, kind, x, y, owner, gun) in [
        (1, brain, cx, cy + 3, OWNER_PLAYER, gun),
        (2, tank, cx + 4, cy + 3, OWNER_ENEMY, None),
        (3, man, cx + 2, cy, OWNER_ENEMY, None),
    ] {
        app.pending.extend([
            spawn_unit(kind, x, y, 200, gun),
            Command::AssignOwner { id, owner },
        ]);
    }
    for _ in 0..12 {
        app.tick_session();
    }
    assert_eq!(sim(&app).mind_links().count(), 2);
    let size = app.frame_size;
    let differ = |a: &[u8], b: &[u8]| field_diff(a, b, size).len();
    let new = compose_sized(&app);
    for _ in 0..20 {
        app.tick_session();
    }
    let later = compose_sized(&app);
    app.selected = [1].into();
    let selected = compose_sized(&app);
    assert!(differ(&new, &later) > 200);
    assert!(differ(&selected, &later) > 200);
    app.selected.clear();
    app.pending.push(Command::Destroy { id: 1 });
    app.tick_session();
    assert!(differ(&compose_sized(&app), &later) > 200);
    if let Some(out) = std::env::var_os("OPENYR_ROSTER_PRIVATE").map(PathBuf::from) {
        for (name, frame) in [("new", &new), ("later", &later), ("selected", &selected)] {
            let png = yr_render::png::encode_rgba(size.0, size.1, frame);
            std::fs::write(out.join(format!("mind-{name}.png")), png).unwrap();
        }
    }
}
