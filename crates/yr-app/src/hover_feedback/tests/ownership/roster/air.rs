//! Airfields (GAAIRC, AMRADR) and pad aircraft (ORCA, BEAG) on installed data (#1851).
use super::*;
use yr_sim::{Factory, FlightPhase};

fn air_match(root: &str, country: Country) -> Session {
    let mut config = MatchConfig::default();
    config.players[0].country = country;
    config.players[1].country = Country::Russia;
    let options = session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut s = session::load_with_config(root, MAP, 42, options, config).unwrap();
    s.sim.set_ai(None);
    s.sim.set_credits(50_000);
    s
}

fn find_pad_site(s: &Session, pad_slot: usize) -> (u16, u16) {
    let grid = s.sim.terrain().unwrap();
    let (ox, oy) = grid.origin();
    for ly in 0..grid.height() {
        for lx in 0..grid.width() {
            let x = (ox + lx as i32) as u16;
            let y = (oy + ly as i32) as u16;
            if s.can_place(pad_slot, (x, y)) {
                return (x, y);
            }
        }
    }
    panic!("no buildable 3x2 site for airfield");
}

fn save_and_reload(root: &str, s: &Session) -> Session {
    let path = std::env::temp_dir().join(format!(
        "openyr-air-{}-{}.oyrsave",
        std::process::id(),
        s.sim.tick()
    ));
    snapshot::save(s, &path).unwrap();
    let loaded = snapshot::load(root, MAP, &path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(s.sim.state_hash(), loaded.sim.state_hash());
    assert_eq!(
        snapshot::encode(s).unwrap(),
        snapshot::encode(&loaded).unwrap()
    );
    loaded
}

fn build_pad_and_plane(
    root: &str,
    country: Country,
    pad_id: &str,
    plane_id: &str,
    absent_plane: &str,
) {
    let mut s = air_match(root, country);
    assert!(
        s.buildables.iter().all(|b| b.id != absent_plane),
        "{country:?} must not offer {absent_plane}"
    );
    let pad_slot = slot(&s, pad_id);
    let plane_slot = slot(&s, plane_id);
    assert!(s.buildables[pad_slot].cameo.is_some(), "{pad_id} cameo");
    assert!(s.buildables[plane_slot].cameo.is_some(), "{plane_id} cameo");
    assert!(
        !s.slot_available(plane_slot),
        "{plane_id} waits for {pad_id}"
    );
    assert!(s.produce(plane_slot).is_none());

    // Build and place the airfield.
    let order = s.produce(pad_slot).expect("queue airfield");
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    assert!(s.slot_ready(pad_slot), "{pad_id} ready");
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .expect("airfield placed")
        .clone();
    assert_eq!(s.kinds[usize::from(pad.kind)], pad_id);
    assert!(!pad.accepts_rally());
    s = save_and_reload(root, &s);

    // Build four aircraft onto the four docks.
    assert!(
        s.slot_available(plane_slot),
        "{plane_id} unlocked by {pad_id}"
    );
    let mut plane_ids = Vec::new();
    for slot_index in 0..4u8 {
        let order = s.produce(plane_slot).expect("queue aircraft");
        assert!(matches!(
            order,
            Command::Produce {
                factory: Factory::Aircraft,
                ..
            }
        ));
        let before = s.sim.units().len();
        s.step(&[order]);
        for _ in 0..1500 {
            s.step(&[]);
            if s.sim.units().len() > before {
                break;
            }
        }
        assert_eq!(s.sim.units().len(), before + 1);
        let plane = s.sim.units().last().unwrap();
        assert_eq!(s.kinds[usize::from(plane.kind)], plane_id);
        assert_eq!(
            plane.flight().unwrap().phase,
            FlightPhase::Docked {
                pad: pad.id,
                slot: slot_index
            }
        );
        assert_eq!(s.sim.unit_ammo(plane), Some((1, 1)));
        plane_ids.push(plane.id);
    }
    s = save_and_reload(root, &s);

    // Send the first aircraft on a real combat sortie against an enemy building.
    let target = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_ENEMY)
        .expect("enemy base exists")
        .id;
    let target_hp_before = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.id == target)
        .unwrap()
        .hp;
    let flyer = plane_ids[0];
    s.step(&[Command::Attack { id: flyer, target }]);
    let mut saw_airborne = false;
    let mut saw_returning = false;
    let mut landed_empty = false;
    for _ in 0..1200 {
        s.step(&[]);
        let u = s.sim.units().iter().find(|u| u.id == flyer).unwrap();
        match u.flight().unwrap().phase {
            FlightPhase::Airborne => {
                saw_airborne = true;
                assert_eq!(u.altitude(), 1500);
            }
            FlightPhase::Returning { .. } => {
                saw_returning = true;
                assert_eq!(s.sim.unit_ammo(u), Some((0, 1)));
            }
            FlightPhase::Docked { .. } if saw_returning => {
                landed_empty = true;
                assert_eq!(s.sim.unit_ammo(u), Some((0, 1)));
                break;
            }
            _ => {}
        }
    }
    assert!(saw_airborne && saw_returning && landed_empty);
    let target_hp_after = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.id == target)
        .map_or(0, |b| b.hp);
    assert!(target_hp_after < target_hp_before, "{plane_id} hit target");

    // Reload completes after 270 ticks on the pad.
    for _ in 0..270 {
        s.step(&[]);
    }
    let reloaded = s.sim.units().iter().find(|u| u.id == flyer).unwrap();
    assert_eq!(s.sim.unit_ammo(reloaded), Some((1, 1)));
    let _ = save_and_reload(root, &s);
}

#[test]
fn installed_airfields_build_sortie_and_reload_harriers_and_black_eagles() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    build_pad_and_plane(root, Country::Germany, "GAAIRC", "ORCA", "BEAG");
    build_pad_and_plane(root, Country::America, "AMRADR", "ORCA", "BEAG");
    build_pad_and_plane(root, Country::Korea, "GAAIRC", "BEAG", "ORCA");
}

fn write_rgba_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) {
    std::fs::write(path, yr_render::png::encode_rgba(width, height, rgba)).unwrap();
}

#[test]
fn airborne_harrier_separates_shadow_lifts_body_and_clicks_in_the_sky_on_installed_art() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = air_match(root, Country::Germany);

    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .unwrap()
        .clone();

    let mut planes = Vec::new();
    for _ in 0..4 {
        let order = s.produce(orca_slot).unwrap();
        let before = s.sim.units().len();
        s.step(&[order]);
        for _ in 0..1500 {
            s.step(&[]);
            if s.sim.units().len() > before {
                break;
            }
        }
        planes.push(s.sim.units().last().unwrap().id);
    }

    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    app.session = Some(s);

    let size = (960u32, 640u32);
    app.resize_window(size, 1.0).unwrap();
    app.view.zoom = 1.0;
    let center_on = |app: &mut App, cell: (f32, f32)| {
        let map = app.map.as_ref().unwrap();
        let grid = app.session.as_ref().unwrap().sim.terrain();
        let (mx, my) = yr_app::interaction::ground_point(map, grid, cell);
        app.view.cam_x = mx - (size.0.saturating_sub(SIDEBAR_W)) as f32 * 0.5;
        app.view.cam_y = my - size.1 as f32 * 0.55;
        app.update_camera(Instant::now(), size);
    };
    let compose = |app: &mut App| -> Vec<u8> {
        let mut frame = vec![0; (size.0 * size.1 * 4) as usize];
        app.compose(&mut frame, size.0, size.1);
        app.object_hits
            .get_mut()
            .remember_anchors(app.session.as_ref().unwrap());
        frame
    };

    let pic_dir = std::env::var_os("OPENYR_AIR_PICTURES").map(std::path::PathBuf::from);
    if let Some(dir) = &pic_dir {
        std::fs::create_dir_all(dir).unwrap();
    }

    // 1. All four Harriers parked on GAAIRC: each parked plane claims body pixels over the pad.
    let pad_centre = (
        f32::from(pad.cell.0) + f32::from(pad.size.0) * 0.5,
        f32::from(pad.cell.1) + f32::from(pad.size.1) * 0.5,
    );
    center_on(&mut app, pad_centre);
    app.selected = [planes[0]].into();
    let frame_docked = compose(&mut app);
    for &id in &planes {
        assert!(
            app.object_hits.borrow().ids().contains(&id),
            "parked Harrier {id} must draw over GAAIRC and claim hit pixels"
        );
    }
    if let Some(dir) = &pic_dir {
        write_rgba_png(
            &dir.join("01-docked-4-harriers.png"),
            size.0,
            size.1,
            &frame_docked,
        );
    }

    // 2. Lift plane 0 into flight at 1500 leptons over open ground east of the pad.
    let flyer = planes[0];
    let dest = (
        Fix::from_int(i32::from(pad.cell.0) + 8) + Fix::from_raw(128),
        Fix::from_int(i32::from(pad.cell.1) + 1) + Fix::from_raw(128),
    );
    app.session.as_mut().unwrap().step(&[Command::Move {
        id: flyer,
        x: dest.0,
        y: dest.1,
    }]);
    for _ in 0..45 {
        app.session.as_mut().unwrap().step(&[]);
    }
    let (ground_cell, alt) = {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == flyer).unwrap();
        (s.animations.pose(u).0, u.altitude())
    };
    assert_eq!(alt, 1500);
    center_on(&mut app, ground_cell);
    app.selected = [flyer].into();
    let frame_air = compose(&mut app);
    if let Some(dir) = &pic_dir {
        write_rgba_png(
            &dir.join("02-airborne-selected.png"),
            size.0,
            size.1,
            &frame_air,
        );
    }

    let (ground_win, air_win) = {
        let map = app.map.as_ref().unwrap();
        let grid = app.session.as_ref().unwrap().sim.terrain();
        let g = yr_app::interaction::ground_point(map, grid, ground_cell);
        let a = yr_app::interaction::air_point(map, grid, ground_cell, alt);
        (
            app.camera.screen_point(&app.view, g),
            app.camera.screen_point(&app.view, a),
        )
    };
    assert!(
        (ground_win.1 - air_win.1 - 1500.0 * 15.0 / 256.0).abs() < 1.5,
        "airborne body lifted by ~88 px at scale 1"
    );

    // Disable only the aircraft shadow in a second art bank. The same
    // installed scene, flight state, camera and body provide the control.
    let (vfs, mut map) = yr_render::load_map_with_cancel(root, MAP, &|| false).unwrap();
    map.ini
        .merge_from(&yr_formats::IniFile::parse("[ORCA]\nNoShadow=yes\n"));
    let unshadowed_bank =
        yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(vfs, &map, &|| false).unwrap();
    let active_bank = app
        .sprites
        .replace(std::cell::RefCell::new(unshadowed_bank));
    let unshadowed = compose(&mut app);
    app.sprites = active_bank;
    let darkens_ground = frame_air
        .as_chunks::<4>()
        .0
        .iter()
        .zip(unshadowed.as_chunks::<4>().0)
        .enumerate()
        .any(|(i, (shadow, ground))| {
            let (x, y) = ((i % size.0 as usize) as f32, (i / size.0 as usize) as f32);
            (x - ground_win.0).abs() < 48.
                && (y - ground_win.1).abs() < 36.
                && shadow != ground
                && *shadow == [ground[0] / 2, ground[1] / 2, ground[2] / 2, ground[3]]
        });
    assert!(
        darkens_ground,
        "the installed Harrier darkens its ground footprint"
    );

    // Find actual hit pixels for the flying Harrier in object_hits: they lie near air_win, NOT ground_win!
    let (min_y, max_y, sample_hit) = {
        let hits = app.object_hits.borrow();
        let ids = hits.ids();
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        let mut sample = None;
        for y in 0..size.1 {
            for x in 0..size.0 {
                if ids[(y * size.0 + x) as usize] == flyer {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                    sample.get_or_insert((f64::from(x), f64::from(y)));
                }
            }
        }
        (
            min_y,
            max_y,
            sample.expect("airborne Harrier claims sky hit pixels"),
        )
    };
    let mid_y = f32::from((min_y + max_y) as u16) * 0.5;
    assert!(
        (mid_y - air_win.1).abs() < 25.0,
        "painted Harrier body centred near lifted anchor ({air_win:?}), got y={mid_y}"
    );
    assert!(
        (ground_win.1 - f32::from(max_y as u16)) > 40.0,
        "ground anchor ({ground_win:?}) is cleanly separated below lifted body (max_y={max_y})"
    );

    // Clicking on the sky body selects the aircraft; rubber-band over sky selects it too.
    app.selected.clear();
    let click_hit = app.order_point(sample_hit).unwrap();
    assert_eq!(click_hit.unit, Some(flyer));
    let action = yr_app::interaction::at_frame(
        app.session.as_ref().unwrap(),
        app.object_hits
            .borrow()
            .positions(&app, app.session.as_ref().unwrap()),
        &app.selected,
        click_hit,
        false,
        false,
        ServiceMode::None,
    );
    assert_eq!(action.select, Some(flyer));

    let sky_box = crate::selection_box::Bounds::new(
        (f64::from(air_win.0 - 20.0), f64::from(air_win.1 - 20.0)),
        (f64::from(air_win.0 + 20.0), f64::from(air_win.1 + 20.0)),
        size,
    )
    .unwrap();
    let boxed: Vec<u32> = {
        let s = app.session.as_ref().unwrap();
        sky_box
            .ids(
                app.map.as_ref().unwrap(),
                &s.sim,
                app.camera.projection(&app.view),
                app.object_hits.borrow().positions(&app, s),
            )
            .collect()
    };
    assert_eq!(
        boxed,
        [flyer],
        "box-select over sky selects airborne Harrier"
    );

    // 3. Also capture a falling wreck frame (returning plane whose last pad is destroyed).
    app.session
        .as_mut()
        .unwrap()
        .step(&[Command::EnterBuilding {
            id: flyer,
            building: pad.id,
        }]);
    app.session
        .as_mut()
        .unwrap()
        .step(&[Command::Destroy { id: pad.id }]);
    for _ in 0..6 {
        app.session.as_mut().unwrap().step(&[]);
    }
    let falling_cell = {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == flyer).unwrap();
        assert!(u.is_falling());
        s.animations.pose(u).0
    };
    center_on(&mut app, falling_cell);
    let frame_falling = compose(&mut app);
    assert!(
        !app.object_hits.borrow().ids().contains(&flyer),
        "falling wreck is not selectable in object_hits"
    );
    if let Some(dir) = &pic_dir {
        write_rgba_png(
            &dir.join("03-falling-wreck.png"),
            size.0,
            size.1,
            &frame_falling,
        );
    }
}

#[test]
fn aircraft_sidebar_darkens_when_all_docks_are_taken_or_queued() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = air_match(root, Country::Germany);
    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let mut planes = Vec::new();
    for _ in 0..3 {
        let order = s.produce(orca_slot).unwrap();
        let before = s.sim.units().len();
        s.step(&[order]);
        for _ in 0..1500 {
            s.step(&[]);
            if s.sim.units().len() > before {
                break;
            }
        }
        planes.push(s.sim.units().last().unwrap().id);
    }
    assert!(s.slot_available(orca_slot), "1 dock still free");
    // Queue the 4th Harrier: all 4 docks are now taken/queued so cameo goes dark.
    let order4 = s.produce(orca_slot).unwrap();
    s.step(&[order4]);
    assert!(
        !s.slot_available(orca_slot),
        "4th queued aircraft uses the last dock so sidebar cameo must go dark"
    );
    assert!(s.produce(orca_slot).is_none());
    // Finish the 4th Harrier and launch all 4 into the air: airborne planes keep their docks.
    for _ in 0..1500 {
        s.step(&[]);
        if s.sim.units().len() >= 4 {
            break;
        }
    }
    assert!(!s.slot_available(orca_slot), "all 4 docks occupied");
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .unwrap();
    let dest = (
        Fix::from_int(i32::from(pad.cell.0) + 6) + Fix::from_raw(128),
        Fix::from_int(i32::from(pad.cell.1) + 1) + Fix::from_raw(128),
    );
    let moves: Vec<Command> = s
        .sim
        .units()
        .iter()
        .filter(|u| u.flight().is_some())
        .map(|u| Command::Move {
            id: u.id,
            x: dest.0,
            y: dest.1,
        })
        .collect();
    s.step(&moves);
    for _ in 0..25 {
        s.step(&[]);
    }
    assert!(
        !s.slot_available(orca_slot),
        "airborne planes keep their docks so sidebar cameo stays dark"
    );
    // Destroy one plane -> 1 dock frees up -> cameo lights up again.
    s.step(&[Command::Destroy { id: planes[0] }]);
    for _ in 0..25 {
        s.step(&[]);
    }
    assert!(
        s.slot_available(orca_slot),
        "losing one aircraft frees a dock and re-enables sidebar cameo"
    );
}

#[test]
fn empty_ammo_pips_are_not_drawn_on_harrier() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = air_match(root, Country::Germany);
    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let order = s.produce(orca_slot).unwrap();
    let before = s.sim.units().len();
    s.step(&[order]);
    for _ in 0..1500 {
        s.step(&[]);
        if s.sim.units().len() > before {
            break;
        }
    }
    let orca = s.sim.units().last().unwrap().id;
    let size = (256u32, 128u32);
    let mut full_frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    s.draw_ammo(&mut full_frame, size, orca, (60.0, 60.0));
    let full_pixels = full_frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p != [0, 0, 0, 0])
        .count();
    assert_eq!(full_pixels, 16, "1 filled ammo pip draws one 4x4 pip box");

    // Spawn a nearby enemy tank so the Harrier fires quickly, dropping ammo to 0.
    let tank_kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
    let target = s.sim.next_id_peek();
    s.step(&[
        Command::Spawn {
            kind: tank_kind,
            x: Fix::from_int(i32::from(site.0) + 10) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(site.1) + 1) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        },
        Command::AssignOwner {
            id: target,
            owner: OWNER_ENEMY,
        },
    ]);
    s.step(&[Command::Attack { id: orca, target }]);
    for _ in 0..160 {
        s.step(&[]);
        let u = s.sim.units().iter().find(|u| u.id == orca).unwrap();
        if s.sim.unit_ammo(u) == Some((0, 1)) {
            break;
        }
    }
    let u = s.sim.units().iter().find(|u| u.id == orca).unwrap();
    assert_eq!(s.sim.unit_ammo(u), Some((0, 1)));
    let mut empty_frame = vec![0u8; (size.0 * size.1 * 4) as usize];
    s.draw_ammo(&mut empty_frame, size, orca, (60.0, 60.0));
    let empty_pixels = empty_frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| **p != [0, 0, 0, 0])
        .count();
    assert_eq!(
        empty_pixels, 0,
        "ModEnc PipScale: empty ammo pips must draw zero pixels, drew {empty_pixels}"
    );
}

#[test]
fn airborne_shots_flak_and_ivan_bombs_use_flight_altitude_and_survive_reload() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = air_match(root, Country::Germany);
    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .unwrap()
        .clone();
    let order = s.produce(orca_slot).unwrap();
    let before = s.sim.units().len();
    s.step(&[order]);
    for _ in 0..1500 {
        s.step(&[]);
        if s.sim.units().len() > before {
            break;
        }
    }
    let orca = s.sim.units().last().unwrap().id;
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    app.install_session(s);
    let size = (960u32, 640u32);
    app.resize_window(size, 1.0).unwrap();
    app.view.zoom = 1.0;

    // 1. Maverick fired from airborne Harrier starts at lifted sky altitude and survives reload.
    let target = {
        let s = app.session.as_ref().unwrap();
        let tank_kind = s.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
        let id = s.sim.next_id_peek();
        app.pending.push(Command::Spawn {
            kind: tank_kind,
            x: Fix::from_int(i32::from(site.0) + 10) + Fix::from_raw(128),
            y: Fix::from_int(i32::from(site.1) + 1) + Fix::from_raw(128),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 5000,
            armor: 4,
            weapon: None,
        });
        app.pending.push(Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        });
        app.pending.push(Command::Attack {
            id: orca,
            target: id,
        });
        id
    };
    let mut saw_lifted_maverick = false;
    for _ in 0..160 {
        app.tick_session();
        let s = app.session.as_ref().unwrap();
        let (shots, _) = s.flight_layer();
        if let Some(shot) = shots.iter().find(|sh| {
            s.sim
                .projectiles()
                .iter()
                .any(|p| p.origin.is_some_and(|o| o.shooter == orca) && (p.x, p.y) == sh.position)
        }) {
            assert!(
                shot.offset.1 < -20.0,
                "Maverick from airborne Harrier must leave from sky altitude, got offset {:?}",
                shot.offset
            );
            // Save and reload mid-flight: restored shot must keep the exact same sky offset.
            let bytes = snapshot::encode(s).unwrap();
            let mut copy = air_match(root, Country::Germany);
            snapshot::restore(&mut copy, &bytes).unwrap();
            let (reloaded_shots, _) = copy.flight_layer();
            assert_eq!(reloaded_shots.len(), shots.len());
            assert!(
                (reloaded_shots[0].offset.1 - shot.offset.1).abs() < 0.01,
                "reloaded Maverick offset {:?} must match live {:?}",
                reloaded_shots[0].offset,
                shot.offset
            );
            saw_lifted_maverick = true;
            break;
        }
    }
    assert!(
        saw_lifted_maverick,
        "must observe airborne Maverick in flight"
    );
    let _ = target;

    // 2. Spawn an enemy Flak Trooper (FlakGuyAAGun -> instant FlakProj) and shoot the airborne Harrier.
    let (flak_id, plane_pos) = {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == orca).unwrap();
        let flak_kind = s.kinds.iter().position(|k| k == "FLAKT").unwrap() as u16;
        let rules_ini = AssetFs::open(&dir)
            .unwrap()
            .read_ini("RULESMD.INI")
            .unwrap();
        let art_ini = AssetFs::open(&dir).unwrap().read_ini("ARTMD.INI").unwrap();
        let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
        let gun = yr_sim::WeaponSpec::trigger(&rules, "FlakGuyGun");
        let id = s.sim.next_id_peek();
        app.pending.push(Command::Spawn {
            kind: flak_kind,
            x: u.x + Fix::from_int(2),
            y: u.y,
            loco: yr_sim::terrain::Loco::Foot,
            speed: Fix::ZERO,
            hp: 200,
            armor: 1,
            weapon: gun,
        });
        app.pending.push(Command::AssignOwner {
            id,
            owner: OWNER_ENEMY,
        });
        app.pending.push(Command::Attack { id, target: orca });
        (id, (u.x, u.y))
    };
    let _ = (flak_id, plane_pos);
    let expected_lift = -1500.0 * 15.0 / 256.0;
    let mut saw_flak_burst = false;
    for _ in 0..40 {
        app.tick_session();
        if let Some(burst) = app
            .effects
            .active
            .iter()
            .find(|e| e.impact_target == Some(orca))
        {
            let burst_born = burst.born;
            let burst_offset = burst.offset;
            assert!(
                (burst_offset.1 - expected_lift).abs() < 2.0,
                "flak burst on airborne Harrier must appear at sky altitude ({expected_lift}), got {:?}",
                burst_offset
            );
            // Save/reload right after the flak burst: resumed EffectScene must keep the exact sky lift!
            let s = app.session.as_ref().unwrap();
            let bytes = snapshot::encode(s).unwrap();
            let mut copy = air_match(root, Country::Germany);
            snapshot::restore(&mut copy, &bytes).unwrap();
            let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
            let resumed = yr_app::effects::EffectScene::resume(&copy, &mut bank);
            let restored_burst = resumed
                .active
                .iter()
                .find(|e| e.impact_target == Some(orca))
                .expect("resumed EffectScene must restore flak burst");
            assert!(
                (restored_burst.offset.1 - burst_offset.1).abs() < 0.01,
                "resumed flak burst offset {:?} must match live {:?}",
                restored_burst.offset,
                burst_offset
            );
            drop(bank);
            // Next tick: plane moves onward, yet the existing flak burst stays at the same sky altitude.
            app.tick_session();
            if let Some(still) = app
                .effects
                .active
                .iter()
                .find(|e| e.impact_target == Some(orca) && e.born == burst_born)
            {
                assert!(
                    (still.offset.1 - burst_offset.1).abs() < 0.01,
                    "existing flak burst must stay at the hit tick's altitude after plane moves"
                );
            }
            saw_flak_burst = true;
            break;
        }
    }
    assert!(
        saw_flak_burst,
        "must observe flak burst at Harrier altitude"
    );

    // 3. AA IFV missile (HoverMissile -> travelling AAHeatSeeker2) rises toward airborne Harrier and survives reload.
    {
        let s = app.session.as_ref().unwrap();
        let u = s.sim.units().iter().find(|u| u.id == orca).unwrap();
        let fv_kind = s.kinds.iter().position(|k| k == "FV").unwrap() as u16;
        let rules_ini = AssetFs::open(&dir)
            .unwrap()
            .read_ini("RULESMD.INI")
            .unwrap();
        let art_ini = AssetFs::open(&dir).unwrap().read_ini("ARTMD.INI").unwrap();
        let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
        let gun = yr_sim::WeaponSpec::trigger(&rules, "HoverMissile");
        let fv_id = s.sim.next_id_peek();
        let hold = (
            Fix::from_int(i32::from(site.0) + 12) + Fix::from_raw(128),
            Fix::from_int(i32::from(site.1) + 2) + Fix::from_raw(128),
        );
        app.pending.push(Command::Spawn {
            kind: fv_kind,
            x: hold.0 - Fix::from_int(3),
            y: hold.1,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 300,
            armor: 3,
            weapon: gun,
        });
        app.pending.push(Command::AssignOwner {
            id: fv_id,
            owner: OWNER_ENEMY,
        });
        app.pending.push(Command::SetMapUnitFacing {
            id: fv_id,
            facing: 64,
        });
        app.pending.push(Command::Attack {
            id: fv_id,
            target: orca,
        });
        let _ = u;
        let mut saw_rising_aa = false;
        for _ in 0..80 {
            // Keep the empty Harrier circling/moving near the IFV (Feng Rao rule).
            app.pending.push(Command::Move {
                id: orca,
                x: hold.0,
                y: hold.1,
            });
            app.tick_session();
            let s = app.session.as_ref().unwrap();
            let (shots, _) = s.flight_layer();
            if let Some(shot) = shots.iter().find(|sh| {
                s.sim.projectiles().iter().any(|p| {
                    p.origin.is_some_and(|o| o.shooter == fv_id) && (p.x, p.y) == sh.position
                })
            }) {
                if shot.offset.1 < -15.0 {
                    let bytes = snapshot::encode(s).unwrap();
                    let mut copy = air_match(root, Country::Germany);
                    snapshot::restore(&mut copy, &bytes).unwrap();
                    let (reloaded, _) = copy.flight_layer();
                    let matched = reloaded
                        .iter()
                        .find(|r| r.position == shot.position)
                        .expect("reloaded AA missile present");
                    assert!(
                        (matched.offset.1 - shot.offset.1).abs() < 0.01,
                        "reloaded AA missile offset {:?} must match live {:?}",
                        matched.offset,
                        shot.offset
                    );
                    saw_rising_aa = true;
                    break;
                }
            }
        }
        assert!(
            saw_rising_aa,
            "AA missile must climb toward airborne Harrier"
        );
    }

    // 4. Crazy Ivan bomb planted on a parked Harrier lifts into the sky when the Harrier takes off.
    {
        let mut s2 = air_match(root, Country::Germany);
        let pad_slot = slot(&s2, "GAAIRC");
        let orca_slot = slot(&s2, "ORCA");
        let order = s2.produce(pad_slot).unwrap();
        s2.step(&[order]);
        for _ in 0..800 {
            if s2.slot_ready(pad_slot) {
                break;
            }
            s2.step(&[]);
        }
        let site2 = find_pad_site(&s2, pad_slot);
        s2.step(&[Command::PlaceProduced {
            kind: pad_slot as u16,
            x: site2.0,
            y: site2.1,
        }]);
        let order = s2.produce(orca_slot).unwrap();
        let before = s2.sim.units().len();
        s2.step(&[order]);
        for _ in 0..1500 {
            s2.step(&[]);
            if s2.sim.units().len() > before {
                break;
            }
        }
        let parked_orca = s2.sim.units().last().unwrap().id;
        let (ox, oy) = {
            let u = s2.sim.units().iter().find(|u| u.id == parked_orca).unwrap();
            (u.x, u.y)
        };
        let ivan_kind = s2.kinds.iter().position(|k| k == "IVAN").unwrap() as u16;
        let rules_ini = AssetFs::open(&dir)
            .unwrap()
            .read_ini("RULESMD.INI")
            .unwrap();
        let art_ini = AssetFs::open(&dir).unwrap().read_ini("ARTMD.INI").unwrap();
        let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
        let ivan_w = yr_sim::WeaponSpec::trigger(&rules, "IvanBomber");
        let ivan = s2.sim.next_id_peek();
        s2.step(&[
            Command::Spawn {
                kind: ivan_kind,
                x: ox + Fix::ONE,
                y: oy,
                loco: yr_sim::terrain::Loco::Foot,
                speed: Fix::ZERO,
                hp: 125,
                armor: 0,
                weapon: ivan_w,
            },
            Command::AssignOwner {
                id: ivan,
                owner: OWNER_PLAYER,
            },
            Command::Attack {
                id: ivan,
                target: parked_orca,
            },
        ]);
        for _ in 0..15 {
            s2.step(&[]);
            if !yr_app::bombs::icons(&s2).is_empty() {
                break;
            }
        }
        assert!(
            yr_app::bombs::icons(&s2)
                .iter()
                .any(|ic| ic.carrier == parked_orca),
            "Crazy Ivan must plant a visible bomb on the parked Harrier"
        );
        // Launch the bombed Harrier to cruising altitude 1500.
        s2.step(&[Command::Move {
            id: parked_orca,
            x: ox + Fix::from_int(8),
            y: oy,
        }]);
        for _ in 0..25 {
            s2.step(&[]);
        }
        let (cell, alt) = {
            let u = s2.sim.units().iter().find(|u| u.id == parked_orca).unwrap();
            assert_eq!(u.altitude(), 1500);
            (s2.animations.pose(u).0, u.altitude())
        };
        let mut app2 = new_app(root.into(), MAP.into(), 1);
        app2.map =
            Some(yr_render::render_map_background(&app2.gamedir, &app2.map_name, 1).unwrap());
        app2.sprites = load_sprites(&app2.gamedir, &app2.map_name);
        app2.install_session(s2);
        app2.resize_window(size, 1.0).unwrap();
        app2.view.zoom = 1.0;
        let (mx, my) = {
            let map = app2.map.as_ref().unwrap();
            let grid = app2.session.as_ref().unwrap().sim.terrain();
            yr_app::interaction::ground_point(map, grid, cell)
        };
        app2.view.cam_x = mx - (size.0.saturating_sub(SIDEBAR_W)) as f32 * 0.5;
        app2.view.cam_y = my - size.1 as f32 * 0.55;
        app2.update_camera(Instant::now(), size);
        let mut with_bomb = vec![0u8; (size.0 * size.1 * 4) as usize];
        app2.compose(&mut with_bomb, size.0, size.1);
        // Disable bomb art and repaint: the diff pixels are the bomb icon itself!
        app2.session.as_mut().unwrap().bomb_art = None;
        let mut without_bomb = vec![0u8; (size.0 * size.1 * 4) as usize];
        app2.compose(&mut without_bomb, size.0, size.1);
        let (ground_y, air_y) = {
            let map = app2.map.as_ref().unwrap();
            let grid = app2.session.as_ref().unwrap().sim.terrain();
            let g = yr_app::interaction::ground_point(map, grid, cell);
            let a = yr_app::interaction::air_point(map, grid, cell, alt);
            (
                app2.camera.screen_point(&app2.view, g).1,
                app2.camera.screen_point(&app2.view, a).1,
            )
        };
        let mut diff_ys = Vec::new();
        for y in 0..size.1 {
            for x in 0..size.0 {
                let off = ((y * size.0 + x) * 4) as usize;
                if with_bomb[off..off + 4] != without_bomb[off..off + 4] {
                    diff_ys.push(y as f32);
                }
            }
        }
        assert!(!diff_ys.is_empty(), "bomb icon must paint pixels on screen");
        let avg_y = diff_ys.iter().sum::<f32>() / diff_ys.len() as f32;
        assert!(
            (avg_y - (air_y - 15.0)).abs() < 15.0 && (ground_y - avg_y) > 60.0,
            "bomb icon must fly in the sky near air_y-15 ({:.1}), not ground_y ({:.1}); got avg_y={avg_y:.1}",
            air_y - 15.0,
            ground_y
        );

        // Detonate the bomb while the Harrier is still flying at altitude 1500:
        // the bomb explosion effect must appear lifted in the sky, not on the ground.
        let mut saw_air_bomb_blast = false;
        for _ in 0..460 {
            let had_bomb = app2
                .session
                .as_ref()
                .unwrap()
                .sim
                .bomb_on(parked_orca)
                .is_some();
            app2.tick_session();
            let s = app2.session.as_ref().unwrap();
            if had_bomb && s.sim.bomb_on(parked_orca).is_none() {
                let blast = app2
                    .effects
                    .active
                    .iter()
                    .find(|e| e.born == s.sim.tick() && e.impact_target.is_none())
                    .expect("bomb detonation must spawn an active blast effect");
                assert!(
                    (blast.offset.1 - expected_lift).abs() < 2.0,
                    "bomb detonation on flying plane must draw at sky altitude ({expected_lift}), got {:?}",
                    blast.offset
                );
                saw_air_bomb_blast = true;
                break;
            }
        }
        assert!(
            saw_air_bomb_blast,
            "must observe Crazy Ivan bomb detonation lifted in the sky"
        );

        // Detonate a Crazy Ivan bomb on a parked Harrier at altitude 0:
        // on the ground nothing changes (offset stays (0, 0)).
        let mut s3 = air_match(root, Country::Germany);
        let pad_slot3 = slot(&s3, "GAAIRC");
        let orca_slot3 = slot(&s3, "ORCA");
        let order = s3.produce(pad_slot3).unwrap();
        s3.step(&[order]);
        for _ in 0..800 {
            if s3.slot_ready(pad_slot3) {
                break;
            }
            s3.step(&[]);
        }
        let site3 = find_pad_site(&s3, pad_slot3);
        s3.step(&[Command::PlaceProduced {
            kind: pad_slot3 as u16,
            x: site3.0,
            y: site3.1,
        }]);
        let order = s3.produce(orca_slot3).unwrap();
        let before = s3.sim.units().len();
        s3.step(&[order]);
        for _ in 0..1500 {
            s3.step(&[]);
            if s3.sim.units().len() > before {
                break;
            }
        }
        let ground_orca = s3.sim.units().last().unwrap().id;
        let (gx, gy) = {
            let u = s3.sim.units().iter().find(|u| u.id == ground_orca).unwrap();
            (u.x, u.y)
        };
        let ivan_kind = s3.kinds.iter().position(|k| k == "IVAN").unwrap() as u16;
        let ivan3 = s3.sim.next_id_peek();
        s3.step(&[
            Command::Spawn {
                kind: ivan_kind,
                x: gx + Fix::ONE,
                y: gy,
                loco: yr_sim::terrain::Loco::Foot,
                speed: Fix::ZERO,
                hp: 125,
                armor: 0,
                weapon: ivan_w,
            },
            Command::AssignOwner {
                id: ivan3,
                owner: OWNER_PLAYER,
            },
            Command::Attack {
                id: ivan3,
                target: ground_orca,
            },
        ]);
        let mut app3 = new_app(root.into(), MAP.into(), 1);
        app3.map =
            Some(yr_render::render_map_background(&app3.gamedir, &app3.map_name, 1).unwrap());
        app3.sprites = load_sprites(&app3.gamedir, &app3.map_name);
        app3.install_session(s3);
        app3.resize_window(size, 1.0).unwrap();
        let mut saw_ground_bomb_blast = false;
        for _ in 0..480 {
            let had_bomb = app3
                .session
                .as_ref()
                .unwrap()
                .sim
                .bomb_on(ground_orca)
                .is_some();
            app3.tick_session();
            let s = app3.session.as_ref().unwrap();
            if had_bomb && s.sim.bomb_on(ground_orca).is_none() {
                let blast = app3
                    .effects
                    .active
                    .iter()
                    .find(|e| e.born == s.sim.tick() && e.impact_target.is_none())
                    .expect("ground bomb detonation must spawn an active blast effect");
                assert_eq!(
                    blast.offset,
                    (0.0, 0.0),
                    "bomb detonation on parked plane on the ground must stay at offset (0, 0)"
                );
                saw_ground_bomb_blast = true;
                break;
            }
        }
        assert!(
            saw_ground_bomb_blast,
            "must observe Crazy Ivan bomb detonation on the ground"
        );
    }
    let _ = pad;
}

#[test]
fn falling_aircraft_draws_every_tick_and_explodes_at_exact_impact_point() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut s = air_match(root, Country::Germany);
    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .unwrap()
        .id;
    let order = s.produce(orca_slot).unwrap();
    let before = s.sim.units().len();
    s.step(&[order]);
    for _ in 0..1500 {
        s.step(&[]);
        if s.sim.units().len() > before {
            break;
        }
    }
    let orca = s.sim.units().last().unwrap().id;
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    app.install_session(s);
    let size = (960u32, 640u32);
    app.resize_window(size, 1.0).unwrap();
    app.view.zoom = 1.0;

    // Fly out into the air, then order return and destroy the last airfield so it enters Falling.
    app.pending.push(Command::Move {
        id: orca,
        x: Fix::from_int(i32::from(site.0) + 8) + Fix::from_raw(128),
        y: Fix::from_int(i32::from(site.1) + 1) + Fix::from_raw(128),
    });
    for _ in 0..35 {
        app.tick_session();
    }
    app.pending.push(Command::EnterBuilding {
        id: orca,
        building: pad,
    });
    app.tick_session();
    app.pending.push(Command::Destroy { id: pad });
    app.tick_session();

    // Build an identical background session with the falling plane removed so we
    // can diff every falling tick's painted pixels against the exact background.
    let mut clean_session = {
        let bytes = snapshot::encode(app.session.as_ref().unwrap()).unwrap();
        let mut copy = air_match(root, Country::Germany);
        snapshot::restore(&mut copy, &bytes).unwrap();
        copy.step(&[Command::Remove { id: orca }]);
        copy
    };

    let mut falling_ticks = 0u32;
    let mut impact_pos = None;
    let mut last_alt = i32::MAX;
    let mut prev_sim = None;
    let mut body_y_samples = Vec::new();
    for _ in 0..30 {
        let still_falling = app
            .session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .map(|u| (u.x, u.y, u.altitude(), u.is_falling()));
        if let Some((ux, uy, alt, falling)) = still_falling {
            assert!(falling && alt > 0);
            assert!(alt < last_alt, "falling altitude must descend each tick");
            last_alt = alt;
            falling_ticks += 1;
            // Center camera on the falling wreck and verify the body paints pixels at its lifted point.
            let cell = (ux.raw() as f32 / 256.0, uy.raw() as f32 / 256.0);
            let (mx, my) = {
                let map = app.map.as_ref().unwrap();
                let grid = app.session.as_ref().unwrap().sim.terrain();
                yr_app::interaction::ground_point(map, grid, cell)
            };
            app.view.cam_x = mx - (size.0.saturating_sub(SIDEBAR_W)) as f32 * 0.5;
            app.view.cam_y = my - size.1 as f32 * 0.55;
            app.update_camera(Instant::now(), size);
            let mut with_wreck = vec![0u8; (size.0 * size.1 * 4) as usize];
            app.compose(&mut with_wreck, size.0, size.1);

            let live_session = app.session.replace(clean_session);
            let mut without_wreck = vec![0u8; (size.0 * size.1 * 4) as usize];
            app.compose(&mut without_wreck, size.0, size.1);
            clean_session = app.session.replace(live_session.unwrap()).unwrap();

            let air = {
                let map = app.map.as_ref().unwrap();
                let grid = app.session.as_ref().unwrap().sim.terrain();
                yr_app::interaction::air_point(map, grid, cell, alt)
            };
            let (ax, ay) = app.camera.screen_point(&app.view, air);
            assert!(
                ax > 20.0 && ay > 20.0 && ax < (size.0 - SIDEBAR_W) as f32 && ay < size.1 as f32
            );
            let mut body_pixels = 0usize;
            let mut sum_y = 0.0f32;
            let x0 = (ax - 28.0).max(0.0) as u32;
            let x1 = (ax + 28.0).min((size.0 - SIDEBAR_W) as f32) as u32;
            let y0 = (ay - 28.0).max(0.0) as u32;
            let y1 = (ay + 28.0).min(size.1 as f32) as u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let off = ((y * size.0 + x) * 4) as usize;
                    if with_wreck[off..off + 4] != without_wreck[off..off + 4] {
                        body_pixels += 1;
                        sum_y += y as f32;
                    }
                }
            }
            assert!(
                body_pixels >= 20,
                "tick {falling_ticks} (alt={alt}): falling wreck must paint visible body pixels near ({ax:.1}, {ay:.1}), got {body_pixels}"
            );
            let avg_body_y = sum_y / body_pixels as f32;
            assert!(
                (avg_body_y - ay).abs() < 18.0,
                "tick {falling_ticks} (alt={alt}): painted wreck body centre y={avg_body_y:.1} must match lifted anchor ay={ay:.1}"
            );
            body_y_samples.push((alt, avg_body_y));

            prev_sim = Some(app.session.as_ref().unwrap().sim.clone());
            app.tick_session();
            clean_session.step(&[]);
        } else {
            // Wreck just impacted! Step our pre-impact sim clone to get the exact AirCrashed point.
            let mut probe = prev_sim.expect("saw falling wreck before impact");
            probe.step(&[]);
            let exact_impact = probe
                .drain_events()
                .into_iter()
                .find_map(|e| match e {
                    yr_sim::Event::AirCrashed { id, x, y, .. } if id == orca => Some((x, y)),
                    _ => None,
                })
                .expect("AirCrashed event must fire on the impact tick");
            let s = app.session.as_ref().unwrap();
            let destruction = app
                .effects
                .active
                .iter()
                .find(|e| {
                    e.born == s.sim.tick()
                        && e.impact_target.is_none()
                        && (e.x, e.y) == exact_impact
                })
                .expect("crash destruction effect must appear at exact AirCrashed coordinates");
            impact_pos = Some((destruction.x, destruction.y));

            // Save and reload on the impact tick: EffectScene::resume must restore at exact impact.
            let bytes = snapshot::encode(s).unwrap();
            let mut copy = air_match(root, Country::Germany);
            snapshot::restore(&mut copy, &bytes).unwrap();
            let mut bank = app.sprites.as_ref().unwrap().borrow_mut();
            let resumed = yr_app::effects::EffectScene::resume(&copy, &mut bank);
            assert!(
                resumed
                    .active
                    .iter()
                    .any(|e| e.born == copy.sim.tick() && (e.x, e.y) == exact_impact),
                "resumed EffectScene must restore aircraft crash explosion at exact impact point {exact_impact:?}"
            );
            break;
        }
    }
    assert!(
        falling_ticks >= 18,
        "expected ~20 falling ticks from 1500 at 75/tick, saw {falling_ticks}"
    );
    let first_sample = body_y_samples.first().unwrap();
    let last_sample = body_y_samples.last().unwrap();
    assert!(
        last_sample.1 > first_sample.1 + 50.0,
        "falling body pixels must descend across screen y from {:?} to {:?}",
        first_sample,
        last_sample
    );
    assert!(impact_pos.is_some(), "wreck must impact and explode");
}

#[test]
fn parked_plane_leaves_selection_and_groups_when_airfield_changes_sides() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let root = dir.to_str().unwrap();
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Germany;
    config.players[1].country = Country::Yuri;
    let options = session::StartOptions {
        units: Some(0),
        ..Default::default()
    };
    let mut s = session::load_with_config(root, MAP, 42, options, config).unwrap();
    s.sim.set_ai(None);
    s.sim.set_credits(50_000);
    let pad_slot = slot(&s, "GAAIRC");
    let orca_slot = slot(&s, "ORCA");
    let order = s.produce(pad_slot).unwrap();
    s.step(&[order]);
    for _ in 0..800 {
        if s.slot_ready(pad_slot) {
            break;
        }
        s.step(&[]);
    }
    let site = find_pad_site(&s, pad_slot);
    s.step(&[Command::PlaceProduced {
        kind: pad_slot as u16,
        x: site.0,
        y: site.1,
    }]);
    let pad = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && b.role == Role::Airfield)
        .unwrap()
        .clone();
    let order = s.produce(orca_slot).unwrap();
    let before = s.sim.units().len();
    s.step(&[order]);
    for _ in 0..1500 {
        s.step(&[]);
        if s.sim.units().len() > before {
            break;
        }
    }
    let orca = s.sim.units().last().unwrap().id;
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(&app.gamedir, &app.map_name, 1).unwrap());
    app.sprites = load_sprites(&app.gamedir, &app.map_name);
    app.install_session(s);
    let size = (960u32, 640u32);
    app.resize_window(size, 1.0).unwrap();
    app.pointer.focused = true;
    app.selected.insert(orca);
    app.control = true;
    app.group_key(
        KeyCode::Digit1,
        ElementState::Pressed,
        false,
        Instant::now(),
    );
    app.control = false;
    assert_eq!(app.groups.number(orca), Some(1));

    let yuri_kind = app
        .session
        .as_ref()
        .unwrap()
        .kinds
        .iter()
        .position(|k| k == "YURIPR")
        .expect("YURIPR kind") as u16;
    let rules_ini = AssetFs::open(&dir)
        .unwrap()
        .read_ini("RULESMD.INI")
        .unwrap();
    let art_ini = AssetFs::open(&dir).unwrap().read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&rules_ini, &art_ini);
    let primary = rules.techno("YURIPR").unwrap().primary.clone().unwrap();
    let weapon = yr_sim::WeaponSpec::from_rules(&rules, &primary);

    // 1. Enemy Yuri Prime mind-controls the player's airfield: parked Harrier
    // leaves both app.selected and control group 1.
    let enemy_yuri = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.push(Command::Spawn {
        kind: yuri_kind,
        x: Fix::from_int(i32::from(site.0) + 5) + Fix::from_raw(128),
        y: Fix::from_int(i32::from(site.1) + 1) + Fix::from_raw(128),
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ZERO,
        hp: 150,
        armor: 0,
        weapon,
    });
    app.pending.push(Command::AssignOwner {
        id: enemy_yuri,
        owner: OWNER_ENEMY,
    });
    app.pending.push(Command::Attack {
        id: enemy_yuri,
        target: pad.id,
    });
    for _ in 0..120 {
        app.tick_session();
        if app
            .session
            .as_ref()
            .unwrap()
            .sim
            .buildings()
            .iter()
            .find(|b| b.id == pad.id)
            .is_some_and(|b| b.owner == OWNER_ENEMY)
        {
            break;
        }
    }
    let s = app.session.as_ref().unwrap();
    assert_eq!(
        s.sim
            .buildings()
            .iter()
            .find(|b| b.id == pad.id)
            .unwrap()
            .owner,
        OWNER_ENEMY,
        "Yuri must mind-control the airfield"
    );
    assert_eq!(
        s.sim.units().iter().find(|u| u.id == orca).unwrap().owner,
        OWNER_ENEMY,
        "docked plane changes sides with the mind-controlled airfield"
    );
    assert!(
        !app.selected.contains(&orca),
        "a docked plane taken with its airfield must leave the player's selection"
    );
    assert_eq!(
        app.groups.number(orca),
        None,
        "a docked plane taken with its airfield must leave its number group"
    );

    // 2. Release of a mind-controlled airfield: player takes an enemy airfield
    // with a player Yuri Prime, selects its parked Harrier into group 2, then
    // loses Yuri Prime -> MindReleased drops the plane from selection and group 2.
    let enemy_pad = app.session.as_ref().unwrap().sim.next_id_peek();
    let pad_kind = pad.kind;
    let orca_kind = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .units()
        .iter()
        .find(|u| u.id == orca)
        .unwrap()
        .kind;
    // Free enemy_yuri so pad returns to player first, then place a second airfield for enemy.
    app.pending.push(Command::Destroy { id: enemy_yuri });
    app.tick_session();
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .owner,
        OWNER_PLAYER
    );
    // Group 1 must NOT silently reappear on release.
    assert_eq!(app.groups.number(orca), None);

    // Place an enemy airfield beside the player's base, dock an enemy Harrier via
    // capture-transfer or direct AssignOwner, then have a player Yuri Prime take it and release it.
    let enemy_site = (site.0, site.1 + 4);
    app.pending.push(Command::PlaceBuilding {
        kind: pad_kind,
        x: enemy_site.0,
        y: enemy_site.1,
        w: pad.size.0,
        h: pad.size.1,
        hp: pad.max_hp,
        armor: pad.armor,
        power: pad.power,
        owner: OWNER_ENEMY,
        role: Role::Airfield,
    });
    app.tick_session();
    let enemy_pad = app
        .session
        .as_ref()
        .unwrap()
        .sim
        .buildings()
        .iter()
        .find(|b| b.id >= enemy_pad && b.owner == OWNER_ENEMY && b.role == Role::Airfield)
        .unwrap()
        .id;
    let _ = orca_kind;
    // Reassign the player's Harrier to enemy so it flies to and docks on enemy_pad.
    app.pending.push(Command::AssignOwner {
        id: orca,
        owner: OWNER_ENEMY,
    });
    for _ in 0..300 {
        app.tick_session();
        if app
            .session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .is_some_and(|u| u.docked_pad() == Some(enemy_pad))
        {
            break;
        }
    }
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .docked_pad(),
        Some(enemy_pad)
    );
    let player_yuri = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.push(Command::Spawn {
        kind: yuri_kind,
        x: Fix::from_int(i32::from(enemy_site.0) + 5) + Fix::from_raw(128),
        y: Fix::from_int(i32::from(enemy_site.1) + 1) + Fix::from_raw(128),
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::ZERO,
        hp: 150,
        armor: 0,
        weapon,
    });
    app.pending.push(Command::AssignOwner {
        id: player_yuri,
        owner: OWNER_PLAYER,
    });
    app.pending.push(Command::Attack {
        id: player_yuri,
        target: enemy_pad,
    });
    for _ in 0..120 {
        app.tick_session();
        if app
            .session
            .as_ref()
            .unwrap()
            .sim
            .buildings()
            .iter()
            .find(|b| b.id == enemy_pad)
            .is_some_and(|b| b.owner == OWNER_PLAYER)
        {
            break;
        }
    }
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .owner,
        OWNER_PLAYER
    );
    app.selected.insert(orca);
    app.control = true;
    app.group_key(
        KeyCode::Digit2,
        ElementState::Pressed,
        false,
        Instant::now(),
    );
    app.control = false;
    assert_eq!(app.groups.number(orca), Some(2));
    // Destroy player_yuri -> MindReleased returns enemy_pad and parked orca to OWNER_ENEMY.
    app.pending.push(Command::Destroy { id: player_yuri });
    app.tick_session();
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .owner,
        OWNER_ENEMY
    );
    assert!(
        !app.selected.contains(&orca),
        "mind-released parked plane must leave selection"
    );
    assert_eq!(
        app.groups.number(orca),
        None,
        "mind-released parked plane must leave its number group"
    );

    // 3. Engineer capture: player captures enemy_pad -> docked plane transfers to
    // OWNER_PLAYER; if later transferred away from OWNER_PLAYER it leaves selection and groups.
    let engi_kind = app
        .session
        .as_ref()
        .unwrap()
        .kinds
        .iter()
        .position(|k| k == "ENGINEER")
        .expect("ENGINEER kind") as u16;
    let engi = app.session.as_ref().unwrap().sim.next_id_peek();
    app.pending.push(Command::Spawn {
        kind: engi_kind,
        x: Fix::from_int(i32::from(enemy_site.0) - 1) + Fix::from_raw(128),
        y: Fix::from_int(i32::from(enemy_site.1)) + Fix::from_raw(128),
        loco: yr_sim::terrain::Loco::Foot,
        speed: Fix::from_raw(128),
        hp: 75,
        armor: 0,
        weapon: None,
    });
    app.pending.push(Command::AssignOwner {
        id: engi,
        owner: OWNER_PLAYER,
    });
    app.pending.push(Command::Engineer {
        id: engi,
        building: enemy_pad,
        action: yr_sim::EngineerAction::Capture,
    });
    for _ in 0..80 {
        app.tick_session();
        if app
            .session
            .as_ref()
            .unwrap()
            .sim
            .buildings()
            .iter()
            .find(|b| b.id == enemy_pad)
            .is_some_and(|b| b.owner == OWNER_PLAYER)
        {
            break;
        }
    }
    assert_eq!(
        app.session
            .as_ref()
            .unwrap()
            .sim
            .units()
            .iter()
            .find(|u| u.id == orca)
            .unwrap()
            .owner,
        OWNER_PLAYER,
        "engineer capture must transfer parked Harrier to player"
    );
    app.selected.insert(orca);
    app.control = true;
    app.group_key(
        KeyCode::Digit3,
        ElementState::Pressed,
        false,
        Instant::now(),
    );
    app.control = false;
    assert_eq!(app.groups.number(orca), Some(3));
    // Somewhere for it to go, or it would crash.
    app.pending.push(Command::PlaceBuilding {
        kind: pad_kind,
        x: enemy_site.0,
        y: enemy_site.1 + 6,
        w: pad.size.0,
        h: pad.size.1,
        hp: pad.max_hp,
        armor: pad.armor,
        power: pad.power,
        owner: OWNER_ENEMY,
        role: Role::Airfield,
    });
    app.pending.push(Command::AssignOwner {
        id: orca,
        owner: OWNER_ENEMY,
    });
    app.tick_session();
    let sim = &app.session.as_ref().unwrap().sim;
    assert!(sim.units().iter().any(|u| u.id == orca));
    assert!(
        !app.selected.contains(&orca),
        "reassigned plane must leave selection"
    );
    assert_eq!(
        app.groups.number(orca),
        None,
        "reassigned plane must leave its number group"
    );
}

#[test]
fn airborne_voxel_aircraft_casts_a_separate_unpickable_shadow() {
    const SIZE: (u32, u32) = (640, 432);
    const PLANE: &str = "[AircraftTypes]\n0=ORCA\n[ORCA]\nFlightLevel=1500\nSpeed=14\n";
    let plane =
        super::super::map_unit_lifetime::voxel_part([34, 28, 4], [-17., -14., 0.], |x, y, z| {
            let span = x.abs_diff(16);
            let cross = y.abs_diff(13);
            if cross < 3 || (span < 5 && cross + span < 16) || (x < 6 && cross < 7) {
                if z < 2 || cross < 3 {
                    24
                } else {
                    0
                }
            } else {
                0
            }
        });
    let map = MapFile::parse(&super::super::map_unit_lifetime::map("")).unwrap();
    let bank = |rule: &str, index: &str| {
        let mut palette = [0u8; 768];
        palette[72..75].copy_from_slice(&[55, 35, 18]);
        let fs = AssetFs::from_files(vec![
            ("ISOTEM.PAL".into(), palette.to_vec()),
            ("ORCA.VXL".into(), plane.clone()),
            (
                "RULESMD.INI".into(),
                format!("{PLANE}{rule}\n").into_bytes(),
            ),
            (
                "ARTMD.INI".into(),
                format!("[ORCA]\nVoxel=yes\nShadowIndex={index}\n").into_bytes(),
            ),
        ]);
        yr_render::sprites::SpriteBank::from_parsed_map_with_cancel(fs, &map, &|| false).unwrap()
    };
    let (mut app, _, _) = super::super::scene(SIZE);
    super::super::boarding::prepare_scene(&mut app);
    let mut session =
        super::super::session_with_rules("[Aircraft]\n0=FixtureHouse,ORCA,256,16,16,128\n", PLANE);
    session.sim.set_ai(None);
    let kind = session.kinds.iter().position(|id| id == "ORCA").unwrap() as u16;
    let flyer = session
        .sim
        .units()
        .iter()
        .find(|u| u.kind == kind)
        .unwrap()
        .id;
    session.step(&[Command::AssignOwner {
        id: flyer,
        owner: OWNER_PLAYER,
    }]);
    let rules = yr_rules::Rules::load(&yr_formats::IniFile::parse(PLANE), &Default::default());
    let u = session.sim.units().iter().find(|u| u.id == flyer).unwrap();
    let raw = (u.x.raw(), u.y.raw());
    let (px, py) = app
        .map
        .as_ref()
        .unwrap()
        .cell_to_px(raw.0 as f32 / 256., raw.1 as f32 / 256.);
    app.install_session(session);
    app.selected.clear();
    app.view.zoom = 1.;
    app.view.cam_x = px - 240.;
    app.view.cam_y = py - 256.;
    app.pointer.inside = false;
    let now = Instant::now();
    let paint = |app: &mut App, rule, index| {
        app.sprites = Some(std::cell::RefCell::new(bank(rule, index)));
        let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
        app.compose_at(&mut frame, SIZE.0, SIZE.1, now);
        (frame, app.object_hits.borrow().ids().to_vec())
    };
    let grounded = paint(&mut app, "", "0");
    assert_eq!(grounded, paint(&mut app, "NoShadow=yes", "0"));

    let session = app.session.as_mut().unwrap();
    session.sim.configure_air(&session.kinds, &rules);
    assert_eq!(
        session
            .sim
            .units()
            .iter()
            .find(|u| u.id == flyer)
            .unwrap()
            .altitude(),
        1500
    );
    let tick = session.sim.tick();
    let save = snapshot::encode(session).unwrap();
    let (with, hits) = paint(&mut app, "", "0");
    let (without, unshadowed_hits) = paint(&mut app, "NoShadow=yes", "0");
    assert_eq!(hits, unshadowed_hits);
    assert!(hits.contains(&flyer));
    assert_eq!(
        snapshot::encode(app.session.as_ref().unwrap()).unwrap(),
        save
    );
    if let Some(dir) = std::env::var_os("OPENYR_AIRCRAFT_SHADOW_PROOF") {
        write_rgba_png(
            &std::path::PathBuf::from(dir).join("aircraft.png"),
            SIZE.0,
            SIZE.1,
            &with,
        );
    }
    let mut count = 0;
    for (i, (shadow, ground)) in with
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0)
        .enumerate()
    {
        if shadow == ground {
            continue;
        }
        let y = i / SIZE.0 as usize;
        assert!(
            (225..287).contains(&y),
            "shadow pixel is outside the ground anchor region"
        );
        assert_eq!(hits[i], 0, "ground shadow claimed a pick pixel");
        assert_eq!(
            *shadow,
            [ground[0] / 2, ground[1] / 2, ground[2] / 2, ground[3]]
        );
        count += 1;
    }
    assert!(
        count >= 32,
        "tick {tick}: found {count} darkened ground pixels below the aircraft"
    );
    assert_eq!((without, hits), paint(&mut app, "", "99"));
    println!("tick {tick}: {count} half-bright, unpickable pixels under the aircraft");
}
