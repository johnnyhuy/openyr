use super::*;
use std::collections::BTreeSet;
use yr_sim::{terrain::Loco, Unit};

fn cell(u: &Unit) -> (i32, i32) {
    (u.x.to_int_floor(), u.y.to_int_floor())
}

fn check_groups(s: &Session, owner: u8, vehicles: usize, foot: usize) -> usize {
    let (walkers, tracks): (Vec<_>, Vec<_>) = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == owner)
        .partition(|u| u.loco == Loco::Foot);
    assert_eq!(tracks.len(), vehicles + 1);
    assert_eq!(walkers.len(), foot);
    let mut taken: BTreeSet<_> = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner != owner)
        .map(cell)
        .collect();
    for vehicle in tracks {
        assert!(taken.insert(cell(vehicle)));
        assert_eq!((vehicle.x.raw() % 256, vehicle.y.raw() % 256), (128, 128));
    }
    let mut groups = std::collections::BTreeMap::new();
    for u in walkers {
        let anchor = cell(u);
        assert!(!taken.contains(&anchor));
        let dx = u.x.raw() % 256 - 128;
        let dy = u.y.raw() % 256 - 128;
        let pixel = |n: i32| (n + 128).div_euclid(256);
        groups
            .entry(anchor)
            .or_insert_with(Vec::new)
            .push((pixel(30 * (dx - dy)), pixel(15 * (dx + dy))));
    }
    for people in groups.values() {
        match people.as_slice() {
            [(0, 5)] | [(-15 | 15, -2)] => {}
            [(0, 5), (15 | -15, -2)] => {}
            [(0, 5), (-15, -2), (15, -2)] => {}
            _ => panic!("unexpected projected group {people:?}"),
        }
    }
    groups.len()
}

// The fixture has only a four by four patch of walkable ground. None
// of the four-cell anchors fit and the yard already reserves nine tiles.
pub(super) fn check_cramped_start(root: &str, country: Country) {
    let mut config = MatchConfig {
        mobile_start: true,
        ..Default::default()
    };
    for player in &mut config.players {
        player.country = country;
    }
    let s = session::load_with_config(
        root,
        "MOBILE.MAP",
        42,
        StartOptions {
            units: Some(6),
            ..Default::default()
        },
        config,
    )
    .unwrap();
    let groups = check_groups(
        &s,
        OWNER_PLAYER,
        3,
        if country == Country::Russia { 2 } else { 3 },
    );
    // Only one neighbour of the fallback tile remains free beside the yard.
    assert_eq!(groups, 2);
    assert!(s.sim.units().iter().all(|u| {
        let (x, y) = cell(u);
        (20..=23).contains(&x) && (20..=23).contains(&y)
    }));
    assert!(s.sim.units().iter().any(|u| s.deploy(u.id).is_some()));
}

#[test]
fn retail_formation_keeps_groups_separate_from_other_owners_and_vehicles() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for (country, units, vehicles, foot) in [
        (Country::America, 0, 0, 0),
        (Country::America, 1, 0, 1),
        (Country::America, 6, 3, 3),
        (Country::America, 10, 5, 5),
        (Country::Russia, 6, 3, 2),
        (Country::Russia, 10, 4, 12),
        (Country::Yuri, 10, 5, 5),
    ] {
        let s = match_on(root, country, units);
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            let groups = check_groups(&s, owner, vehicles, foot);
            match foot {
                12 => assert_eq!(groups, 4),
                5 => assert!((2..=3).contains(&groups)),
                _ => {}
            }
        }
        assert!(s.sim.units().iter().any(|u| s.deploy(u.id).is_some()));
    }
}

#[test]
fn retail_formation_individual_clicks_and_independent_routes_survive_reload() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    let s = match_on(root, Country::Russia, 10);
    let walkers: Vec<_> = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && u.loco == Loco::Foot)
        .map(|u| u.id)
        .collect();
    assert_eq!(walkers.len(), 12);
    let first = s.sim.units().iter().find(|u| u.id == walkers[0]).unwrap();
    let (x, y) = cell(first);
    let size = app.frame_size;
    app.pointer.focused = true;
    app.session = Some(s);
    for &id in &walkers {
        point_at(&mut app, id, size);
        assert_eq!(app.hover_target(size).unwrap().id, id);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
    }
    point_at(&mut app, walkers[0], size);
    let (cx, cy) = app.cursor;
    app.select_box((cx - 20.0, cy - 11.0), (cx + 20.0, cy + 4.0), false);
    assert_eq!(app.selected, walkers[..3].iter().copied().collect());
    app.selected.clear();
    app.shift = true;
    for &id in &walkers[..3] {
        point_at(&mut app, id, size);
        click(&mut app);
    }
    assert_eq!(app.selected, walkers[..3].iter().copied().collect());
    app.shift = false;
    let goals = [(x - 2, y - 2), (x - 2, y + 2), (x + 2, y - 2)];
    for (&id, (gx, gy)) in walkers.iter().zip(goals) {
        point_at(&mut app, id, size);
        click(&mut app);
        point_cell(&mut app, (gx as f32 + 0.5, gy as f32 + 0.5), size);
        click(&mut app);
        assert!(matches!(app.pending.last(), Some(Command::Move{id: who,..}) if *who==id));
    }
    assert_eq!(app.pending.len(), 3);
    let mut s = app.session.take().unwrap();
    let proof = std::env::var_os("OPENYR_FORMATION_PRIVATE").map(PathBuf::from);
    let save = |s: &Session, name: &str| {
        if let Some(path) = &proof {
            std::fs::create_dir_all(path).unwrap();
            snapshot::save(s, &path.join(format!("{name}.oyrsave"))).unwrap();
        }
    };
    save(&s, "start");
    s.step(&app.pending);
    s.sim.drain_events();
    save(&s, "walking");
    let mut resumed = match_on(root, Country::Russia, 10);
    snapshot::restore(&mut resumed, &snapshot::encode(&s).unwrap()).unwrap();
    while s.sim.tick() < 41 {
        for game in [&mut s, &mut resumed] {
            game.step(&[]);
            game.sim.drain_events();
        }
        if proof.is_some() {
            save(&s, &format!("tick-{}", s.sim.tick()));
        }
        assert!(snapshot::encode(&s).unwrap() == snapshot::encode(&resumed).unwrap());
    }
    for (&id, goal) in walkers.iter().zip(goals) {
        let u = s.sim.units().iter().find(|u| u.id == id).unwrap();
        assert_eq!(cell(u), goal);
    }
    save(&s, "arrived");
}

#[test]
fn retail_formation_scatter_avoids_all_eight_blocked_anchors() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    let map = scratch.0.join("blocked.map");
    let assets = AssetFs::open(&dir).unwrap();
    let data = assets.read_map(MAP).unwrap();
    let anchors = [
        (61, 16),
        (65, 16),
        (69, 16),
        (69, 20),
        (69, 24),
        (65, 24),
        (61, 24),
        (61, 20),
    ];
    let mut structures = String::from("[Structures]");
    for (i, (x, y)) in anchors.into_iter().enumerate() {
        structures.push_str(&format!(
            "\n{}=Neutral,CABARR01,256,{x},{y},0,None,0,0,1,0,0,None,None,None,0,0",
            100 + i
        ));
    }
    let text = String::from_utf8_lossy(&data).replacen("[Structures]", &structures, 1);
    std::fs::write(&map, text.as_bytes()).unwrap();
    let name = map.to_str().unwrap();
    for (country, vehicles, foot) in [(Country::Russia, 4, 12), (Country::America, 5, 5)] {
        let s = match_on_map(root, name, country, 10);
        for anchor in anchors {
            assert!(s
                .sim
                .buildings()
                .iter()
                .any(|b| (i32::from(b.cell.0), i32::from(b.cell.1)) == anchor));
            assert!(s.sim.units().iter().all(|u| cell(u) != anchor));
        }
        assert_eq!(check_groups(&s, OWNER_PLAYER, vehicles, foot), foot);
        for u in s
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_PLAYER && u.loco == Loco::Foot)
        {
            let (x, y) = cell(u);
            assert!(anchors
                .iter()
                .any(|&(a, b)| x.abs_diff(a).max(y.abs_diff(b)) == 1));
        }
        assert!(s.sim.units().iter().any(|u| s.deploy(u.id).is_some()));
        let path = scratch.0.join("scatter.oyrsave");
        snapshot::save(&s, &path).unwrap();
        let loaded = snapshot::load(root, name, &path).unwrap();
        assert!(snapshot::encode(&loaded).unwrap() == snapshot::encode(&s).unwrap());
        if let Some(folder) = std::env::var_os("OPENYR_FORMATION_PRIVATE").map(PathBuf::from) {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::copy(&path, folder.join(format!("blocked-{country:?}.oyrsave"))).unwrap();
        }
    }
}
