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
            [(0, 5), (15 | -15, -2)] | [(-15, -2), (15, -2)] => {}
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

const RING: [(i32, i32); 8] = [
    (61, 16),
    (65, 16),
    (69, 16),
    (69, 20),
    (69, 24),
    (65, 24),
    (61, 24),
    (61, 20),
];

fn barricades(dir: &std::path::Path, source: &str, map: &std::path::Path, anchors: &[(i32, i32)]) {
    let assets = AssetFs::open(dir).unwrap();
    let data = assets.read_map(source).unwrap();
    let mut structures = String::from("[Structures]");
    for (i, (x, y)) in anchors.iter().enumerate() {
        structures.push_str(&format!(
            "\n{}=Neutral,CABARR01,256,{x},{y},0,None,0,0,1,0,0,None,None,None,0,0",
            100 + i
        ));
    }
    let text = String::from_utf8_lossy(&data).replacen("[Structures]", &structures, 1);
    std::fs::write(map, text.as_bytes()).unwrap();
}

#[test]
fn retail_formation_varies_across_seeds_and_fills_clear_points_first() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    let map = scratch.0.join("partial.map");
    let blocked = [RING[0], RING[3], RING[6]];
    barricades(&dir, MAP, &map, &blocked);
    let mut app = new_app(root.into(), MAP.into(), 1);
    app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
    app.pointer.focused = true;
    let size = app.frame_size;
    for (country, count, vehicles, foot) in [
        (Country::Russia, 6, 3, 2),
        (Country::Russia, 10, 4, 12),
        (Country::America, 10, 5, 5),
    ] {
        for partial in [false, true] {
            let name = if partial { map.to_str().unwrap() } else { MAP };
            let mut seen = BTreeSet::new();
            for seed in [0, 1, 42, u64::MAX] {
                let s = match_on_map_with_seed(root, name, country, count, seed);
                let repeat = match_on_map_with_seed(root, name, country, count, seed);
                assert!(snapshot::encode(&s).unwrap() == snapshot::encode(&repeat).unwrap());
                let groups = check_groups(&s, OWNER_PLAYER, vehicles, foot);
                check_groups(&s, OWNER_ENEMY, vehicles, foot);
                let mut tracks = BTreeSet::new();
                let mut occupied = BTreeSet::new();
                for u in s.sim.units().iter().filter(|u| u.owner == OWNER_PLAYER) {
                    let p = cell(u);
                    if p == (65, 20) {
                        continue;
                    }
                    assert!(!partial || !blocked.contains(&p));
                    if u.loco == Loco::Track {
                        assert!(RING.contains(&p));
                        tracks.insert(p);
                    }
                    if RING.contains(&p) {
                        occupied.insert(p);
                    }
                }
                assert_eq!(tracks.len(), vehicles);
                if count == 6 {
                    assert_eq!(occupied.len(), vehicles + groups);
                    if !partial {
                        assert!((0..8).any(|i| (i..i + 3).all(|j| tracks.contains(&RING[j % 8]))));
                    }
                } else if partial {
                    assert_eq!(occupied.len(), 5);
                    let on_ring = s
                        .sim
                        .units()
                        .iter()
                        .filter(|u| {
                            u.owner == OWNER_PLAYER
                                && u.loco == Loco::Foot
                                && RING.contains(&cell(u))
                        })
                        .count();
                    assert_eq!(on_ring, if vehicles == 4 { 3 } else { 0 });
                    assert!(
                        (foot.div_ceil(3)..=foot - on_ring + usize::from(on_ring > 0))
                            .contains(&groups)
                    );
                } else {
                    assert_eq!(occupied.len(), vehicles + groups);
                }
                if let Some(folder) = std::env::var_os("OPENYR_PRIOR_RING").map(PathBuf::from) {
                    let path = folder.join(format!("{country:?}-{count}-{partial}-{seed}.oyrsave"));
                    let old = snapshot::load(root, name, &path).unwrap();
                    assert!(snapshot::encode(&old).unwrap() == std::fs::read(path).unwrap());
                    let unchanged = |session: &Session| {
                        session
                            .sim
                            .units()
                            .iter()
                            .filter(|u| {
                                u.loco == Loco::Track
                                    || u.owner == OWNER_PLAYER && RING.contains(&cell(u))
                            })
                            .map(|u| (u.id, u.x, u.y))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(unchanged(&s), unchanged(&old));
                }
                seen.insert(tracks);
                if let Some(folder) = std::env::var_os("OPENYR_RING_PRIVATE").map(PathBuf::from) {
                    std::fs::create_dir_all(&folder).unwrap();
                    snapshot::save(
                        &s,
                        &folder.join(format!("{country:?}-{count}-{partial}-{seed}.oyrsave")),
                    )
                    .unwrap();
                }
                let id = s
                    .sim
                    .units()
                    .iter()
                    .find(|u| s.deploy(u.id).is_some())
                    .unwrap()
                    .id;
                app.session = Some(s);
                app.selected.clear();
                point_at(&mut app, id, size);
                click(&mut app);
                assert_eq!(app.selected, [id].into());
                assert_eq!(app.cursor_kind(size), Kind::Deploy);
                click(&mut app);
                let command = app.pending.pop().unwrap();
                assert!(matches!(command,Command::Deploy{id: who,..} if who == id));
                let mut game = app.session.take().unwrap();
                deploy_yard(&mut game, command);
                for owner in [OWNER_PLAYER, OWNER_ENEMY] {
                    assert!(game
                        .sim
                        .buildings()
                        .iter()
                        .any(|b| b.owner == owner && b.role == Role::ConstructionYard));
                }
            }
            if !partial || vehicles < 5 {
                assert!(
                    seen.len() > 1,
                    "fixed vehicle slots for {country:?} {count}"
                );
            }
        }
    }
}

#[test]
fn retail_formation_overflow_shares_ground_around_the_whole_ring() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    for (source, centre) in [(MAP, (65, 20)), ("XEB1.MAP", (34, 78))] {
        let ring = RING.map(|(x, y)| (x - 65 + centre.0, y - 20 + centre.1));
        let map = scratch.0.join("overflow.map");
        let blocked = [ring[0], ring[3], ring[6]];
        barricades(&dir, source, &map, &blocked);
        let name = map.to_str().unwrap();
        let mut app = new_app(root.into(), name.into(), 1);
        app.map = Some(yr_render::render_map_background(root, name, 1).unwrap());
        app.pointer.focused = true;
        let size = app.frame_size;
        let mut shared = false;
        let mut by_vehicle = false;
        let mut by_group = false;
        let mut by_obstacle = false;
        for (country, tracks, foot) in [(Country::Russia, 4, 12), (Country::America, 5, 5)] {
            for seed in [0, 1, 2, 3, 42, 99] {
                let game = match_on_map_with_seed(root, name, country, 10, seed);
                check_groups(&game, OWNER_PLAYER, tracks, foot);
                let own: Vec<_> = game
                    .sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == OWNER_PLAYER)
                    .collect();
                let vehicles: BTreeSet<_> = own
                    .iter()
                    .filter(|u| u.loco == Loco::Track)
                    .map(|u| cell(u))
                    .collect();
                let mut outside = std::collections::BTreeMap::new();
                let mut ids = Vec::new();
                for u in own.iter().filter(|u| u.loco == Loco::Foot) {
                    let (x, y) = cell(u);
                    if ring.contains(&(x, y)) {
                        continue;
                    }
                    ids.push(u.id);
                    *outside.entry((x, y)).or_insert(0) += 1;
                    let site = ring
                        .iter()
                        .find(|&&(a, b)| x.abs_diff(a).max(y.abs_diff(b)) == 1)
                        .expect("within one tile of a starting point");
                    if vehicles.contains(site) {
                        by_vehicle = true;
                    } else if blocked.contains(site) {
                        by_obstacle = true;
                    } else {
                        by_group = true;
                    }
                }
                assert_eq!(ids.len(), if tracks == 4 { 9 } else { 5 });
                shared |= outside.values().any(|&n| n > 1);
                let path = scratch.0.join("overflow.oyrsave");
                snapshot::save(&game, &path).unwrap();
                let restored = snapshot::load(root, name, &path).unwrap();
                assert!(snapshot::encode(&restored).unwrap() == snapshot::encode(&game).unwrap());
                app.session = Some(restored);
                for id in ids {
                    app.selected.clear();
                    point_at(&mut app, id, size);
                    assert_eq!(
                        app.hover_target(size).unwrap().id,
                        id,
                        "{source} {country:?} {seed}"
                    );
                    click(&mut app);
                    assert_eq!(app.selected, [id].into());
                }
            }
        }
        assert!(
            by_vehicle && by_group && by_obstacle,
            "missing neighbours on {source}"
        );
        assert!(shared, "no shared overflow on {source}");
    }
}

#[test]
fn retail_formation_issues_separate_moves_to_a_displaced_pair() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    let map = scratch.0.join("partial.map");
    barricades(&dir, MAP, &map, &[RING[0], RING[3], RING[6]]);
    let name = map.to_str().unwrap();
    let mut app = new_app(root.into(), name.into(), 1);
    app.map = Some(yr_render::render_map_background(root, name, 1).unwrap());
    let s = match_on_map(root, name, Country::Russia, 10);
    let pair: Vec<_> = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && u.loco == Loco::Foot && cell(u) == (65, 15))
        .map(|u| u.id)
        .collect();
    assert_eq!(pair.len(), 2);
    let size = app.frame_size;
    app.pointer.focused = true;
    app.session = Some(s);
    let goals = [(63, 13), (67, 13)];
    for (&id, (x, y)) in pair.iter().zip(goals) {
        point_at(&mut app, id, size);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
        point_cell(&mut app, (x as f32 + 0.5, y as f32 + 0.5), size);
        click(&mut app);
        assert!(matches!(app.pending.last(),Some(Command::Move{id:who,..}) if *who==id));
    }
    let mut game = app.session.take().unwrap();
    let proof = std::env::var_os("OPENYR_OVERFLOW_PRIVATE").map(PathBuf::from);
    if let Some(folder) = &proof {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::copy(&map, folder.join("partial.map")).unwrap();
    }
    let save = |s: &Session| {
        if let Some(folder) = &proof {
            snapshot::save(s, &folder.join(format!("tick-{}.oyrsave", s.sim.tick()))).unwrap();
        }
    };
    save(&game);
    game.step(&app.pending);
    game.sim.drain_events();
    save(&game);
    let path = scratch.0.join("moving.oyrsave");
    snapshot::save(&game, &path).unwrap();
    let mut loaded = snapshot::load(root, name, &path).unwrap();
    while game.sim.tick() < 41 {
        for s in [&mut game, &mut loaded] {
            s.step(&[]);
            s.sim.drain_events();
        }
        save(&game);
    }
    assert!(snapshot::encode(&loaded).unwrap() == snapshot::encode(&game).unwrap());
    for (&id, goal) in pair.iter().zip(goals) {
        assert_eq!(
            cell(game.sim.units().iter().find(|u| u.id == id).unwrap()),
            goal
        );
    }
}

#[test]
fn retail_formation_scatter_avoids_all_eight_blocked_anchors() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    let map = scratch.0.join("blocked.map");
    barricades(&dir, MAP, &map, &RING);
    let name = map.to_str().unwrap();
    for (country, vehicles, foot) in [(Country::Russia, 4, 12), (Country::America, 5, 5)] {
        let s = match_on_map(root, name, country, 10);
        for anchor in RING {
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
            assert!(RING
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

#[test]
fn retail_group_walk_from_a_shared_start_reaches_three_individual_stops() {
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
        .take(3)
        .collect();
    let (x, y) = cell(walkers[0]);
    assert!(walkers.iter().all(|u| cell(u) == (x, y)));
    let ids: BTreeSet<_> = walkers.iter().map(|u| u.id).collect();
    assert_eq!(ids.len(), 3);
    let goal = (x - 2, y - 2);
    let size = app.frame_size;
    app.pointer.focused = true;
    app.selected = ids.clone();
    app.session = Some(s);
    point_cell(&mut app, (goal.0 as f32 + 0.5, goal.1 as f32 + 0.5), size);
    click(&mut app);
    assert_eq!(app.pending.len(), 3);
    assert!(app
        .pending
        .iter()
        .all(|cmd| matches!(cmd,Command::Move{id,..} if ids.contains(id))));
    let mut s = app.session.take().unwrap();
    s.step(&app.pending);
    s.sim.drain_events();
    let save = |s: &Session, name: &str| {
        if let Some(dir) = std::env::var_os("OPENYR_WALK_PRIVATE") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            snapshot::save(s, &dir.join(format!("{name}.oyrsave"))).unwrap();
        }
    };
    save(&s, "walking");
    let mut copy = match_on(root, Country::Russia, 10);
    snapshot::restore(&mut copy, &snapshot::encode(&s).unwrap()).unwrap();
    let mut arrived = None;
    for _ in 0..96 {
        for game in [&mut s, &mut copy] {
            game.step(&[]);
            game.sim.drain_events();
        }
        assert_eq!(s.sim.state_hash(), copy.sim.state_hash());
        if s.sim
            .units()
            .iter()
            .filter(|u| ids.contains(&u.id))
            .all(|u| u.target.is_none())
        {
            arrived.get_or_insert(s.sim.tick());
        }
    }
    let mut stops = BTreeSet::new();
    for u in s.sim.units().iter().filter(|u| ids.contains(&u.id)) {
        assert_eq!(cell(u), goal);
        assert!(stops.insert((u.x, u.y)));
    }
    assert_eq!(stops.len(), 3);
    assert!(snapshot::encode(&s).unwrap() == snapshot::encode(&copy).unwrap());
    eprintln!(
        "retail trio arrived at tick {} with stops {stops:?}",
        arrived.unwrap()
    );
    save(&s, "arrived");
    app.pending.clear();
    app.session = Some(s);
    for &id in &ids {
        app.selected.clear();
        point_at(&mut app, id, size);
        click(&mut app);
        assert_eq!(app.selected, [id].into());
    }
}
