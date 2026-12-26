use super::*;
use yr_sim::{terrain::Overlay, Role, TerrainGrid, BAIL_GEM};

fn two_deposits() -> (App, u32) {
    let (mut app, _, _) = scene(SIZE);
    prepare_scene(&mut app);
    let mut s = session_with_rules("", "[MTNK]\nROT=5\n");
    s.sim.set_ai(None);
    let mut land = TerrainGrid::new(0, 0, 32, 32);
    land.set_resource(15, 17, Overlay::Ore, 4);
    land.set_resource(20, 17, Overlay::Gem, 4);
    s.sim.set_terrain(land);
    let kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let id = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind,
            x: Fix::from_raw(4480),
            y: Fix::from_raw(4480),
            loco: Loco::Track,
            speed: Fix::from_raw(102),
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignRole {
            id,
            role: Role::Harvester,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitFacing { id, facing: 64 },
    ]);
    app.install_session(s);
    app.sprites = Some(std::cell::RefCell::new(appearance::van_bank()));
    let map = app.map.as_mut().unwrap();
    for (x, colour) in [(15.5, [235, 174, 52, 255]), (20.5, [44, 215, 239, 255])] {
        let (cx, cy) = map.cell_to_px(x, 17.5);
        blend_diamond(&mut map.rgba, 1600, 1200, cx, cy, 27., colour);
    }
    app.view.zoom = 2.;
    app.selected = [id].into();
    (app, id)
}

fn choose(app: &mut App, x: f32) {
    point_cell(app, (x, 17.5), SIZE);
    assert_eq!(app.cursor_kind(SIZE), Kind::Harvest);
    click(app);
    assert_eq!(app.pending.len(), 1);
    app.pointer.inside = false;
    app.center_world_at((17.5, 17.5), (SIZE.0 - SIDEBAR_W, SIZE.1));
}

#[test]
fn clicking_distant_gems_overrides_the_nearer_ore() {
    let (mut app, id) = two_deposits();
    choose(&mut app, 20.5);
    let proof = std::env::var_os("OPENYR_MINER_PROOF").map(PathBuf::from);
    if let Some(root) = &proof {
        std::fs::create_dir_all(root).unwrap();
    }
    println!("clicked gems at (20,17), pending {:?}", app.pending);
    let mut first = None;
    let mut collected = None;
    for tick in 2..=82 {
        if tick == 3 {
            app.order_feedback.clear();
        }
        if tick > 2 {
            app.tick_session();
        }
        let s = app.session.as_mut().unwrap();
        s.present_motion(1.);
        assert_eq!(s.sim.tick(), tick);
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        if tick == 3 {
            first = Some((u.facing, u.x.raw(), u.target));
        }
        if u.cargo > 0 {
            collected.get_or_insert(tick);
        }
        println!(
            "tick {tick} x {} y {} facing {} cargo {}",
            u.x.raw(),
            u.y.raw(),
            u.facing,
            u.cargo
        );
        if tick % 2 == 0 || tick == 3 {
            let pos = app
                .map
                .as_ref()
                .unwrap()
                .cell_to_px(u.x.raw() as f32 / 256., u.y.raw() as f32 / 256.);
            let (x, y) = app.camera.screen_point(&app.view, pos);
            let image = appearance::paint(&app);
            let hits = app.object_hits.borrow();
            assert!(
                (-12..=0)
                    .any(|dy| hits.at(&app, (x.into(), f64::from(y) + f64::from(dy))) == Some(id)),
                "tick {tick} at {x} {y}"
            );
            if let Some(root) = &proof {
                std::fs::write(
                    root.join(format!("{tick}.png")),
                    yr_render::png::encode_rgba(SIZE.0, SIZE.1, &image),
                )
                .unwrap();
            }
        }
    }
    assert_eq!(collected, Some(64));
    let sim = &app.session.as_ref().unwrap().sim;
    let grid = sim.terrain().unwrap();
    let left = |x| grid.cell(x, 17).unwrap().resource;
    let u = sim.units().iter().find(|u| u.id == id).unwrap();
    assert_eq!(
        (first, u.cargo, left(15), left(20)),
        (
            Some((64, 4496, Some((Fix::from_raw(5248), Fix::from_raw(4480))))),
            BAIL_GEM,
            4,
            3
        )
    );
}
