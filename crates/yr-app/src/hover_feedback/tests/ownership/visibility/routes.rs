use super::*;

const SIZE: (u32, u32) = (800, 600);
const GOAL: (f32, f32) = (19.5, 16.5);

fn session_for(overrides: &str) -> Session {
    let rules = "[MultiplayerDialogSettings]\nFogOfWar=yes\n\
                 [E1]\nOccupier=yes\nSize=1\n[MTNK]\nPassengers=2\nSizeLimit=1\n\
                 [GAPOWR]\nCanBeOccupied=yes\nMaxNumberOccupants=2\n";
    let mut s = session_with_rules("", &format!("{rules}{overrides}"));
    s.sim.set_ai(None);
    let tiles = (0..32)
        .flat_map(|y| (0..32).map(move |x| (x, y, 0, if x == 15 && y != 16 { 15 } else { 13 }, 0)));
    s.sim
        .set_terrain(yr_sim::TerrainGrid::from_tiles(0, 0, 32, 32, tiles));
    s
}

fn building(s: &mut Session, x: u16, owner: u8) {
    let kind = s.kinds.iter().position(|k| k == "GAPOWR").unwrap() as u16;
    s.sim.step(&[Command::PlaceBuilding {
        kind,
        x,
        y: 16,
        w: 1,
        h: 1,
        hp: 100,
        armor: 0,
        power: 0,
        owner,
        role: yr_sim::Role::Combat,
    }]);
}

fn setup(blocked: bool) -> (App, u32) {
    let (mut app, _, _) = scene(SIZE);
    let mut s = session_for("");
    let walker = garrison::spawn(&mut s, "E1", 12, 16, Loco::Foot);
    garrison::spawn(&mut s, "E1", 19, 17, Loco::Foot);
    if blocked {
        building(&mut s, 15, OWNER_ENEMY);
    } else {
        s.sim.step(&[]);
    }
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    app.selected = [walker].into();
    app.session = Some(s);
    let map = app.map.as_mut().unwrap();
    map.rgba = [39, 64, 63, 255].repeat(1600 * 1200);
    for x in 4..29 {
        for y in 4..29 {
            let (cx, cy) = map.cell_to_px(x as f32, y as f32);
            let colour = if y == 16 {
                [100, 109, 102, 255]
            } else if x == 15 {
                [23, 40, 46, 255]
            } else if (x + y) % 2 == 0 {
                [42, 73, 67, 255]
            } else {
                [47, 78, 71, 255]
            };
            blend_diamond(&mut map.rgba, 1600, 1200, cx, cy, 29., colour);
        }
    }
    app.sprites = Some(std::cell::RefCell::new(garrison::house_with_courier()));
    app.pointer.focused = true;
    point_cell(&mut app, GOAL, SIZE);
    (app, walker)
}

#[test]
fn route_cursors_do_not_disclose_a_hidden_building() {
    for blocked in [false, true] {
        let (mut app, walker) = setup(blocked);
        let s = app.session.as_ref().unwrap();
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, 19, 16),
            Some(CellKnowledge::Visible)
        );
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, 15, 16),
            Some(CellKnowledge::Unexplored)
        );
        assert!(s
            .sim
            .can_move_to(walker, Fix::from_int(19), Fix::from_int(16)));
        assert_eq!(
            yr_sim::path::find_path(s.sim.terrain().unwrap(), Loco::Foot, (12, 16), (19, 16))
                .is_some(),
            !blocked
        );
        let name = if blocked { "hidden" } else { "clear" };
        capture(&app, name);
        assert_eq!(app.cursor_kind(SIZE), Kind::Move);
        app.radar_click(GOAL);
        assert!(matches!(app.pending.as_slice(), [Command::Move{id,..}] if *id==walker));
        app.order_feedback.clear();
        let orders = std::mem::take(&mut app.pending);
        for frame in 1..=48 {
            let sim = &mut app.session.as_mut().unwrap().sim;
            sim.step(if frame == 1 { &orders } else { &[] });
            if frame % 2 == 0 {
                capture(&app, &format!("{name}-{frame}"));
            }
        }
        let sim = &app.session.as_ref().unwrap().sim;
        let unit = sim.units().iter().find(|u| u.id == walker).unwrap();
        assert_eq!(unit.x.to_int_floor(), if blocked { 14 } else { 19 });
    }
}

#[test]
fn route_cursors_follow_scouting_fog_and_reload() {
    let (mut app, walker) = setup(true);
    let mut scout = 0;
    for (phase, knowledge, visible) in [
        ("scout", CellKnowledge::Visible, true),
        ("fog", CellKnowledge::Explored, false),
        ("reload", CellKnowledge::Explored, false),
        ("fog-off", CellKnowledge::Explored, true),
        ("return", CellKnowledge::Visible, true),
    ] {
        app.order_feedback.clear();
        let s = app.session.as_mut().unwrap();
        match phase {
            "scout" | "return" => {
                s.explored_terrain_fog = true;
                scout = garrison::spawn(s, "E1", 14, 15, Loco::Foot);
            }
            "fog" => s.sim.step(&[Command::Remove { id: scout }]),
            "reload" => {
                let bytes = yr_app::snapshot::encode(s).unwrap();
                let mut restored = session_for("");
                yr_app::snapshot::restore(&mut restored, &bytes).unwrap();
                assert_eq!(yr_app::snapshot::encode(&restored).unwrap(), bytes);
                *s = restored;
            }
            "fog-off" => s.explored_terrain_fog = false,
            _ => unreachable!(),
        }
        assert_eq!(s.sim.cell_knowledge(OWNER_PLAYER, 15, 16), Some(knowledge));
        let saved = yr_app::snapshot::encode(s).unwrap();
        let attack =
            yr_app::interaction::at(s, &app.selected, (19, 16), true, false, ServiceMode::None);
        let obstacle = s
            .sim
            .buildings()
            .iter()
            .find(|b| b.cell == (15, 16))
            .unwrap();
        assert_eq!(s.sight().building(obstacle), visible);
        assert_eq!(attack.cursor, Kind::AttackMove);
        assert!(matches!(attack.commands.as_slice(), [Command::AttackMove{id,..}] if *id==walker));
        assert_eq!(app.cursor_kind(SIZE), Kind::Move, "{phase}");
        capture(&app, phase);
        click(&mut app);
        let orders = std::mem::take(&mut app.pending);
        app.radar_click(GOAL);
        assert_eq!(app.pending, orders, "{phase}");
        assert_eq!(orders.len(), 1);
        app.pending.clear();
        app.attack_move = true;
        app.radar_click(GOAL);
        assert_eq!(app.pending, attack.commands);
        app.attack_move = false;
        app.pending.clear();
        assert_eq!(
            yr_app::snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
    }
}

#[test]
fn entry_previews_hide_both_mobile_and_static_obstructions() {
    for job in ["occupy", "board", "capture"] {
        for mobile in [false, true] {
            let mut s = session_for(if job == "capture" {
                "[E1]\nEngineer=yes\n[GAPOWR]\nCapturable=yes\n"
            } else {
                ""
            });
            let walker = garrison::spawn(&mut s, "E1", 12, 16, Loco::Foot);
            let host = s.sim.next_id_peek();
            if job == "board" {
                garrison::spawn(&mut s, "MTNK", 19, 16, Loco::Track);
            } else {
                building(&mut s, 19, yr_sim::OWNER_NEUTRAL);
                garrison::spawn(&mut s, "E1", 19, 17, Loco::Foot);
            }
            if mobile {
                let id = garrison::spawn(&mut s, "MTNK", 15, 16, Loco::Track);
                s.sim.step(&[Command::AssignOwner {
                    id,
                    owner: OWNER_ENEMY,
                }]);
            } else {
                building(&mut s, 15, OWNER_ENEMY);
            }
            s.sim.enable_exploration(vec![2; s.kinds.len()]);
            let action = |s: &Session| {
                yr_app::interaction::at(
                    s,
                    &[walker].into(),
                    (19, 16),
                    false,
                    false,
                    ServiceMode::None,
                )
            };
            let preview = action(&s);
            assert_eq!(preview.cursor, Kind::Enter, "{job} mobile={mobile}");
            assert!(match preview.commands.as_slice() {
                [Command::EnterBuilding { id, building }] =>
                    job == "occupy" && *id == walker && *building == host,
                [Command::Board { id, carrier }] =>
                    job == "board" && *id == walker && *carrier == host,
                [Command::Engineer { id, building, .. }] =>
                    job == "capture" && *id == walker && *building == host,
                _ => false,
            });
            s.sim.step(&preview.commands);
            let unit = s.sim.units().iter().find(|u| u.id == walker).unwrap();
            assert_eq!(unit.x, Fix::from_int(12));
            assert!(unit.target.is_none());
            garrison::spawn(&mut s, "E1", 14, 15, Loco::Foot);
            let visible = action(&s);
            assert_eq!(visible.cursor, Kind::NoEnter, "{job} mobile={mobile}");
            assert!(visible.commands.is_empty());
        }
    }
}

#[test]
fn shroud_hides_occupancy_but_preserves_terrain_restrictions() {
    use yr_sim::terrain::{Ground, Overlay};
    let mut s = session_for("[MultiplayerDialogSettings]\nFogOfWar=no");
    let walker = garrison::spawn(&mut s, "E1", 12, 16, Loco::Foot);
    garrison::spawn(&mut s, "E1", 19, 17, Loco::Foot);
    building(&mut s, 15, OWNER_ENEMY);
    s.sim.enable_exploration(vec![2; s.kinds.len()]);
    let terrain = s.sim.terrain().unwrap().clone();
    for obstruction in ["clear", "wall", "cliff", "height", "ramp"] {
        let mut grid = terrain.clone();
        let cell = grid.cell_mut(15, 16).unwrap();
        assert!(cell.building);
        match obstruction {
            "wall" => cell.overlay = Overlay::Wall,
            "cliff" => cell.ground = Ground::Cliff,
            "height" => cell.height = 3,
            "ramp" => {
                cell.height = 3;
                cell.ramp = 1;
            }
            _ => (),
        }
        s.sim.set_terrain(grid);
        assert_eq!(
            s.sim.cell_knowledge(OWNER_PLAYER, 15, 16),
            Some(CellKnowledge::Unexplored)
        );
        let routes = s.sight().routes();
        assert_eq!(
            routes.can_move_to(walker, Fix::from_int(19), Fix::from_int(16)),
            matches!(obstruction, "clear" | "ramp"),
            "{obstruction}"
        );
        if obstruction == "clear" {
            assert!(routes.can_move_to(walker, Fix::from_int(15), Fix::from_int(16)));
        }
    }
}
