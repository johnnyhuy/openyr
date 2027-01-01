use super::*;
use yr_app::{
    animation::{building_animation, BuildingAnimations},
    snapshot,
};
use yr_sim::{Factory, Role, OWNER_ENEMY};

mod rally;
mod ready;
mod yard_move;

const SIZE: (u32, u32) = (960, 520);
const YELLOW: [u8; 4] = [240, 248, 64, 255];

fn pair() -> App {
    pair_with_health(256)
}

fn pair_with_health(health: u16) -> App {
    yard_pair(health, session())
}

fn yard_pair(health: u16, session: Session) -> App {
    let (mut app, _, _) = scene(SIZE);
    app.session = Some(session);
    app.map.as_mut().unwrap().rgba = [30, 40, 46, 255].repeat(1600 * 1200);
    // Use the same authored tower for both yards.
    let mut palette = vec![0; 768];
    for (entry, rgb) in palette[120..138].as_chunks_mut::<3>().0.iter_mut().zip([
        [7, 12, 16],
        [17, 46, 44],
        [11, 28, 33],
        [49, 32, 14],
        [63, 50, 22],
        [26, 56, 49],
    ]) {
        entry.copy_from_slice(&rgb);
    }
    let fs = AssetFs::from_files(vec![
        ("UNITTEM.PAL".into(), palette.clone()),
        ("ISOTEM.PAL".into(), palette),
        ("GACNST.SHP".into(), construction::tower(&[6, 3])),
        (
            "RULESMD.INI".into(),
            b"[BuildingTypes]\n0=GACNST\n[GACNST]\nStrength=500\n".to_vec(),
        ),
        ("ARTMD.INI".into(), b"[GACNST]\nFoundation=4x4\n".to_vec()),
    ]);
    let map = MapFile::parse("[Map]\nTheater=TEMPERATE\nSize=0,0,32,32\nLocalSize=0,0,32,32\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n").unwrap();
    let bank =
        yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap();
    app.sprites = Some(std::cell::RefCell::new(bank));
    app.selected.clear();
    let s = app.session.as_mut().unwrap();
    let kind = s.kinds.iter().position(|k| k == "GACNST").unwrap() as u16;
    let yard = |x, y, owner, health| Command::PlaceMapBuilding {
        kind,
        x,
        y,
        owner,
        health,
        spec: yr_sim::BuildingSpec {
            w: 4,
            h: 4,
            hp: 500,
            armor: 0,
            power: 0,
            role: Role::ConstructionYard,
            adjacent: 0,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        },
    };
    s.sim = yr_sim::Sim::new(42);
    s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 32, 32));
    s.sim.set_credits(500);
    s.step(&[
        yard(10, 15, OWNER_PLAYER, health),
        yard(15, 10, OWNER_PLAYER, 256),
        yard(25, 25, OWNER_ENEMY, 256),
    ]);
    app.center_world_at((14.5, 14.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
    app
}

fn show(app: &App, name: &str, marked: bool) -> Vec<u8> {
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    app.compose(&mut frame, SIZE.0, SIZE.1);
    let world = SIZE.0 - SIDEBAR_W;
    let count = frame
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, p)| *i as u32 % SIZE.0 < world && **p == YELLOW)
        .count();
    assert_eq!(count > 0, marked, "{name}");
    if let Some(path) = std::env::var_os("OPENYR_PRIMARY_PROOF") {
        let path = PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            path.join(format!("{name}.png")),
            yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
        )
        .unwrap();
        println!(
            "{name} tick {} selected {:?} badge pixels {count}",
            app.session.as_ref().unwrap().sim.tick(),
            app.selected
        );
    }
    frame
}

#[test]
fn primary_building_health_leaves_with_the_pointer_unless_selected() {
    let yard = (246., 260.);
    let away = (396., 420.);
    for (health, colour, filled) in [(128, [255, 238, 74, 255], 15), (64, [255, 60, 24, 255], 7)] {
        let mut app = pair_with_health(health);
        let saved = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let check = |app: &App, name: &str, visible: bool, selected: bool| {
            let frame = show(app, &format!("health-{health}-{name}"), selected);
            // Follow the authored roof from the bottom left to the high end.
            for i in 0..30 {
                let p = (202 - 2 * i) * SIZE.0 as usize + 128 + 4 * i;
                assert_eq!(
                    frame.as_chunks::<4>().0[p] == colour,
                    visible && i >= 30 - filled,
                    "{name} slot {i}"
                );
            }
        };
        app.pointer_moved(yard);
        check(&app, "hover", true, false);
        app.pointer_moved(away);
        check(&app, "away", false, false);
        app.service_mode = sidebar::ServiceMode::Repair;
        app.pointer_moved(yard);
        assert_eq!(app.cursor_kind(SIZE), Kind::Repair);
        check(&app, "repair", true, false);
        app.service_mode = sidebar::ServiceMode::None;
        click(&mut app);
        assert_eq!(app.selected, [1].into());
        app.pointer_moved(away);
        check(&app, "selected", true, true);
        app.pointer_button(ElementState::Pressed, MouseButton::Right);
        app.pointer_button(ElementState::Released, MouseButton::Right);
        check(&app, "cleared", false, false);
        assert!(app.pending.is_empty());
        assert_eq!(
            snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
            saved
        );
        let mut other = pair();
        snapshot::restore(other.session.as_mut().unwrap(), &saved).unwrap();
        check(&other, "restored", false, false);
        other.pointer_moved(yard);
        check(&other, "returned", true, false);
    }
}

#[test]
fn primary_yard_follows_selection_second_click_and_reload() {
    let mut app = pair();
    let centre = f64::from(SIZE.0 - SIDEBAR_W) / 2.;
    let first = (centre - 150., 260.);
    let second = (centre + 150., 260.);
    let away = (centre, 420.);
    app.pointer_moved(first);
    assert_eq!(app.cursor_kind(SIZE), Kind::Select);
    show(&app, "hover", false);
    click(&mut app);
    assert_eq!(app.selected, [1].into());
    app.pointer_moved(away);
    show(&app, "first", true);
    app.pointer_button(ElementState::Pressed, MouseButton::Right);
    app.pointer_button(ElementState::Released, MouseButton::Right);
    assert!(app.selected.is_empty());
    show(&app, "clear", false);
    app.pointer_moved(second);
    click(&mut app);
    assert_eq!(app.selected, [2].into());
    assert!(app.pending.is_empty());
    assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
    show(&app, "second", false);
    app.shift = true;
    assert!(app.world_action(second).unwrap().commands.is_empty());
    app.shift = false;
    click(&mut app);
    assert_eq!(app.pending, [Command::SetPrimary { id: 2 }]);
    app.tick_session();
    app.pointer_moved(away);
    let switched = show(&app, "switched", true);
    let save = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
    app.pointer_moved(first);
    click(&mut app);
    app.pointer_moved(away);
    show(&app, "previous", false);
    let mut other = pair();
    snapshot::restore(other.session.as_mut().unwrap(), &save).unwrap();
    assert!(other.selected.is_empty());
    other.pointer_moved(second);
    click(&mut other);
    other.pointer_moved(away);
    assert!(show(&other, "restored", true) == switched);
    other.pending.push(Command::Sell {
        id: 2,
        cost: 100,
        percent: yr_rules::Decimal::ONE,
    });
    other.tick_session();
    assert!(other.selected.is_empty());
    other.pointer_moved(first);
    click(&mut other);
    other.pointer_moved(away);
    show(&other, "vacant", false);
    other.pointer_moved(first);
    click(&mut other);
    other.tick_session();
    other.pointer_moved(away);
    show(&other, "assigned", true);
}

#[test]
fn primary_yard_uses_fixed_text_and_clips_at_the_sidebar() {
    let mut app = pair();
    let s = app.session.as_ref().unwrap();
    for zoom in [0.5, 1., 2.] {
        for (index, selected, visible) in [
            (0, true, true),
            (1, true, false),
            (0, false, false),
            (2, true, false),
        ] {
            let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
            let world = SIZE.0 - SIDEBAR_W;
            let b = &s.sim.buildings()[index];
            s.draw_building_status(
                &mut frame,
                SIZE,
                b,
                (world as f32 - 4., 306.),
                zoom,
                selected,
            );
            let mut xs = vec![];
            for (i, p) in frame.as_chunks::<4>().0.iter().enumerate() {
                let x = i as u32 % SIZE.0;
                if x >= world {
                    assert_eq!(*p, [0; 4]);
                }
                if *p == YELLOW {
                    xs.push(x);
                }
            }
            assert_eq!(!xs.is_empty(), visible);
            if visible {
                assert_eq!(xs.iter().max().unwrap() - xs.iter().min().unwrap() + 1, 65);
            }
        }
    }
    app.selected = [3].into();
    point_at(&mut app, 3, SIZE);
    assert!(app.world_action(app.cursor).unwrap().commands.is_empty());
    show(&app, "enemy", false);
}

#[test]
fn primary_label_stays_whole_at_the_viewport_edges() {
    let mut app = pair();
    let session = app.session.as_ref().unwrap();
    let before = snapshot::encode(session).unwrap();
    app.selected = [session.sim.buildings()[0].id].into();
    let badge = |frame: &[u8]| {
        let mut top = SIZE.1;
        let mut bottom = 0;
        let mut count = 0;
        for (index, pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
            let index = index as u32;
            if index % SIZE.0 < SIZE.0 - SIDEBAR_W && *pixel == YELLOW {
                let y = index / SIZE.0;
                top = top.min(y);
                bottom = bottom.max(y);
                count += 1;
            }
        }
        (top, bottom, count)
    };
    let mut clipped = Vec::new();
    for zoom in [1.0, 2.0] {
        app.view.zoom = zoom;
        app.center_world_at((14.5, 14.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
        let initial_y = app.view.cam_y;
        let (top, bottom, count) = badge(&show(&app, &format!("edge-{zoom}-center"), true));
        let height = bottom - top + 1;
        assert_eq!(height, 16);
        let anchor = (top + bottom).div_ceil(2);
        for (edge, at, expected_top) in [("top", 3, 0), ("bottom", SIZE.1 - 4, SIZE.1 - height)] {
            app.view.cam_y = initial_y + (anchor as f32 - at as f32) / zoom;
            let camera_y = app.view.cam_y;
            app.bound_camera(SIZE);
            assert_eq!(app.view.cam_y, camera_y, "the edge is reachable at {zoom}x");
            let frame = show(&app, &format!("edge-{zoom}-{edge}"), true);
            let expected = (expected_top, expected_top + height - 1, count);
            let actual = badge(&frame);
            if actual != expected {
                clipped.push((zoom, edge, actual, expected));
            }
        }
    }
    let session = app.session.as_ref().unwrap();
    let mut one_row = vec![0; SIZE.0 as usize * 4];
    session.draw_building_status(
        &mut one_row,
        (SIZE.0, 1),
        &session.sim.buildings()[0],
        (100., 52.),
        1.0,
        true,
    );
    assert_eq!(snapshot::encode(session).unwrap(), before);
    assert_eq!(app.selected, [session.sim.buildings()[0].id].into());
    assert!(app.pending.is_empty());
    assert!(
        clipped.is_empty() && badge(&one_row).2 == 0,
        "clipped badges {clipped:?}, one-row label pixels {}",
        badge(&one_row).2,
    );
}

#[test]
fn primary_yard_change_preserves_payment_and_keeps_both_cranes_idle() {
    for factory in [Factory::Building, Factory::Defence] {
        let mut app = pair();
        let sim = &mut app.session.as_mut().unwrap().sim;
        let product = yr_sim::Product::Building(yr_sim::BuildingSpec {
            w: 1,
            h: 1,
            hp: 90,
            armor: 0,
            power: 0,
            role: Role::Combat,
            adjacent: 1,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        });
        sim.step(&[Command::Produce {
            kind: 1,
            product,
            factory,
            cost: 100,
            ticks: 4,
        }]);
        sim.step(&[Command::SetPrimary { id: 2 }]);
        assert_eq!(sim.production()[0].paid, 50);
        let animations = BuildingAnimations::new(sim);
        for b in sim.buildings() {
            let expected = None;
            assert_eq!(building_animation(sim, b).production, expected);
            assert_eq!(animations.get(b).production, expected);
        }
    }
}

#[test]
fn retail_primary_yard_follows_only_a_still_selected_vehicle() {
    use yr_app::match_config::Country;
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let map = "XMP29U2.MAP";
    for (country, frames, roof) in [
        (Country::America, 29, 140),
        (Country::Russia, 31, 110),
        (Country::Yuri, 27, 140),
    ] {
        let mut app = new_app(root.into(), map.into(), 1);
        app.frame_size = SIZE;
        app.map = Some(yr_render::render_map_background(root, map, 1).unwrap());
        app.sprites = load_sprites(root, map);
        app.boundary_masks = yr_render::load_boundary_masks(root);
        let start = super::mobile_opening::match_on(root, country, 0);
        let id = start
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER)
            .unwrap()
            .id;
        let vehicle = country.side().force()[0];
        let proof =
            std::env::var_os("OPENYR_PRIMARY_PRIVATE").map(|d| PathBuf::from(d).join(vehicle));
        let last_stage = 26 + frames - 1;
        let before = snapshot::encode(&start).unwrap();
        app.session = Some(start);
        for keep in [false, true] {
            snapshot::restore(app.session.as_mut().unwrap(), &before).unwrap();
            app.selected = [id].into();
            point_at(&mut app, id, SIZE);
            assert_eq!(app.cursor_kind(SIZE), Kind::Deploy);
            click(&mut app);
            app.pointer_moved((650., 410.));
            for step in 1..=59 {
                app.tick_session();
                if step == 13 && !keep {
                    app.pointer_button(ElementState::Pressed, MouseButton::Right);
                    app.pointer_button(ElementState::Released, MouseButton::Right);
                    assert!(app.selected.is_empty());
                }
                let s = app.session.as_ref().unwrap();
                if step >= 26 {
                    let b = s
                        .sim
                        .buildings()
                        .iter()
                        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
                        .unwrap();
                    assert!(s.sim.is_primary_factory(b));
                    if keep {
                        assert_eq!(app.selected, [b.id].into());
                    } else {
                        assert!(app.selected.is_empty());
                    }
                    if step == 26 || step == last_stage || step == last_stage + 1 {
                        assert_eq!((b.cell, b.size), ((64, 19), (4, 4)));
                        assert_eq!(
                            s.construction_frame(b),
                            (step <= last_stage).then_some(step - 26)
                        );
                    }
                    if step == 26 {
                        let mut overlay = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                        s.draw_building_status(&mut overlay, SIZE, b, (400., 260.), 1., keep);
                        let at = |x: usize, y: usize| {
                            overlay.as_chunks::<4>().0[y * SIZE.0 as usize + x]
                        };
                        assert_eq!(at(280, roof + 60) == [255; 4], keep);
                        assert_eq!(at(284, roof + 60), [0, 142, 0, 255]);
                        assert_eq!(at(284, roof + 61), [0, 255, 0, 255]);
                        assert_ne!(at(340, roof + 30), [255; 4]);
                        let pixels = overlay
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|p| **p == YELLOW)
                            .count();
                        assert_eq!(pixels > 0, keep);
                        println!(
                            "{vehicle} tick {} selected {:?} badge pixels {pixels}",
                            s.sim.tick(),
                            app.selected
                        );
                    }
                }
                if let Some(out) = proof.as_ref().filter(|_| {
                    keep && (matches!(step, 13 | 25 | 26 | 59)
                        || step == last_stage
                        || step == last_stage + 1)
                }) {
                    std::fs::create_dir_all(out).unwrap();
                    let stem = out.join(format!("tick-{:03}", s.sim.tick()));
                    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
                    app.compose(&mut frame, SIZE.0, SIZE.1);
                    std::fs::write(
                        stem.with_extension("png"),
                        yr_render::png::encode_rgba(SIZE.0, SIZE.1, &frame),
                    )
                    .unwrap();
                    snapshot::save(s, &stem.with_extension("oyrsave")).unwrap();
                }
            }
        }
    }
}

#[test]
fn primary_yard_keeps_headless_frames_on_the_base_without_escorts() {
    use crate::base_navigation::frame_focus;
    let mut app = pair();
    let s = app.session.as_mut().unwrap();
    assert_eq!(frame_focus(&s.sim, Some((6, 9))), Some((6.5, 9.5)));
    assert_eq!(frame_focus(&s.sim, None), Some((12., 17.)));
    let saved = snapshot::encode(s).unwrap();
    s.step(&[Command::Destroy { id: 1 }]);
    assert_eq!(frame_focus(&s.sim, None), Some((17., 12.)));
    s.step(&[Command::Destroy { id: 2 }]);
    assert_eq!(frame_focus(&s.sim, None), None);
    snapshot::restore(s, &saved).unwrap();
    assert_eq!(frame_focus(&s.sim, None), Some((12., 17.)));
    let id = super::garrison::spawn(s, "E1", 4, 8, yr_sim::terrain::Loco::Foot);
    s.step(&[Command::AssignOwner {
        id,
        owner: OWNER_PLAYER,
    }]);
    assert_eq!(frame_focus(&s.sim, None), Some((4.5, 8.5)));
    assert_eq!(frame_focus(&s.sim, Some((6, 9))), Some((6.5, 9.5)));
}

#[test]
fn primary_anchor_tracks_the_first_tile_across_rectangles_and_zoom() {
    for (role, w, h) in [(Role::WarFactory, 5, 3), (Role::Barracks, 3, 2)] {
        let mut app = pair();
        let s = app.session.as_mut().unwrap();
        let kind = s.sim.buildings()[0].kind;
        s.step(&[Command::Destroy { id: 2 }]);
        let host = s.sim.next_id_peek();
        s.step(&[Command::PlaceBuilding {
            kind,
            x: 15,
            y: 10,
            w,
            h,
            hp: 500,
            armor: 0,
            power: 0,
            owner: OWNER_PLAYER,
            role,
        }]);
        for zoom in [0.5, 1., 1.5, 2.] {
            app.view.zoom = zoom;
            app.center_world_at((14.5, 14.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
            for (id, side) in [(1, -1.), (host, 1.)] {
                app.selected.clear();
                let x = (SIZE.0 - SIDEBAR_W) as f32 / 2. + side * 150. * zoom;
                let tip = SIZE.1 as f32 / 2. - 60. * zoom;
                let point = |dy: f32| (f64::from(x), f64::from(tip + dy * zoom));
                // The first tile still starts at the tip. The painted tower
                // above it also accepts a click after the world has drawn.
                let ground = app.window_to_cell(point(-5.)).unwrap();
                let tile = (ground.0.floor() as i32, ground.1.floor() as i32);
                assert_eq!(tile, if id == 1 { (9, 14) } else { (14, 9) });
                app.pointer_moved(point(-5.));
                show(&app, &format!("top-{w}x{h}-{id}-{zoom}"), false);
                assert_eq!(
                    app.world_action(app.cursor).unwrap().building_target,
                    Some(id)
                );
                assert_ne!(
                    app.world_action(point(-65.)).unwrap().building_target,
                    Some(id)
                );
                app.pointer_moved(point(5.));
                assert_eq!(
                    app.world_action(app.cursor).unwrap().building_target,
                    Some(id)
                );
                click(&mut app);
                assert_eq!(app.selected, [id].into());
                app.pointer_moved((396., 490.));
                let frame = show(&app, &format!("anchor-{w}x{h}-{id}-{zoom}"), true);
                let pixel = |x: f32, y: f32| {
                    let index = (y as usize * SIZE.0 as usize + x as usize) * 4;
                    &frame[index..index + 4]
                };
                assert_eq!(pixel(x, tip + 8. * zoom - 8.), YELLOW);
                assert_eq!(pixel(x, tip - 60. * zoom), [255; 4]);
            }
        }
    }
}
