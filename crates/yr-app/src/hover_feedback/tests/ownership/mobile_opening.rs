use super::*;
use yr_app::{
    match_config::{Country, MatchConfig},
    session::{self, Outcome, StartOptions},
    sidebar, snapshot,
};
use yr_sim::{Role, OWNER_ENEMY, OWNER_PLAYER};

mod formation;

const MAP: &str = "XMP29U2.MAP";

pub(super) fn check_authored_start(root: &str, country: Country) {
    let mut config = MatchConfig {
        mobile_start: true,
        short_game: true,
        ..Default::default()
    };
    for player in &mut config.players {
        player.country = country;
    }
    let mut s =
        session::load_with_config(root, "MOBILE.MAP", 42, Default::default(), config).unwrap();
    assert_eq!(s.sim.units().len(), 1);
    let u = &s.sim.units()[0];
    assert_eq!(s.kinds[usize::from(u.kind)], country.side().force()[0]);
    let id = u.id;
    assert!(icons(&s).is_empty());
    assert!(s.sim.buildings().is_empty());
    s.step(&[]);
    assert_eq!(s.outcome, Outcome::Ongoing);
    s.step(&[s.deploy(id).unwrap()]);
    assert_eq!(s.outcome, Outcome::Ongoing);
    assert!(icons(&s).contains(&country.side().buildings()[1]));
    s.step(&[Command::Destroy {
        id: s.sim.buildings()[0].id,
    }]);
    assert_eq!(s.outcome, Outcome::Lost);
    formation::check_cramped_start(root, country);
}

pub(super) fn match_on(root: &str, country: Country, units: u16) -> Session {
    match_on_map(root, MAP, country, units)
}

pub(super) fn match_on_map(root: &str, map: &str, country: Country, units: u16) -> Session {
    match_on_map_with_seed(root, map, country, units, 42)
}

pub(super) fn match_on_map_with_seed(
    root: &str,
    map: &str,
    country: Country,
    units: u16,
    seed: u64,
) -> Session {
    let mut config = MatchConfig {
        mobile_start: true,
        short_game: true,
        ..Default::default()
    };
    for (i, player) in config.players.iter_mut().enumerate() {
        player.start = Some(1 - i as u8);
        player.country = country;
    }
    session::load_with_config(
        root,
        map,
        seed,
        StartOptions {
            units: Some(units),
            ..Default::default()
        },
        config,
    )
    .unwrap()
}

pub(super) fn deploy_yard(s: &mut Session, command: Command) {
    let Command::Deploy { id, .. } = command else {
        panic!("expected deploy")
    };
    s.step(&[command]);
    for _ in 1..=128 {
        if !s.sim.units().iter().any(|u| u.id == id && u.deploying()) {
            return;
        }
        s.step(&[]);
    }
    panic!("vehicle {id} still turning after a half turn");
}

fn icons(s: &Session) -> Vec<&str> {
    sidebar::Category::ALL
        .into_iter()
        .flat_map(|c| sidebar::slots(s, c))
        .map(|i| s.buildables[i].id.as_str())
        .collect()
}

#[test]
fn retail_mobile_opening_matches_armies_and_deploys_both_yards() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let proof = std::env::var_os("OPENYR_OPENING_PRIVATE").map(PathBuf::from);
    for (country, vehicles, infantry) in [
        (Country::America, 5, 5),
        (Country::Russia, 4, 12),
        (Country::Yuri, 5, 5),
    ] {
        let s = match_on(root, country, 10);
        let [mcv, miner, tank, soldier] = country.side().force();
        let [yard, power, ..] = country.side().buildings();
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            let count = |id: &str| {
                s.sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == owner && s.kinds[usize::from(u.kind)] == id)
                    .count()
            };
            assert_eq!(
                [mcv, miner, tank, soldier].map(count),
                [1, 0, vehicles, infantry]
            );
            assert!(s.sim.buildings().iter().all(|b| b.owner != owner));
            assert!(s.sim.production_of(owner).is_empty());
        }
        assert!(icons(&s).is_empty());
        assert!((0..s.buildables.len()).all(|slot| s.produce(slot).is_none()));
        let id = s
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER && s.kinds[usize::from(u.kind)] == mcv)
            .unwrap()
            .id;
        eprintln!(
            "{mcv} tick {} vehicles {vehicles} infantry {infantry} yards 0 icons 0",
            s.sim.tick()
        );
        let centre = s.sim.units().iter().find(|u| u.id == id).unwrap();
        for u in s
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_PLAYER && s.kinds[usize::from(u.kind)] == tank)
        {
            let dx = (u.x.to_int_floor() - centre.x.to_int_floor()).abs();
            let dy = (u.y.to_int_floor() - centre.y.to_int_floor()).abs();
            assert_eq!(dx.max(dy), 4, "vehicle spacing on clear ground");
        }
        assert_eq!(centre.facing, 0);
        let before = snapshot::encode(&s).unwrap();
        let mut resumed = match_on(root, country, 10);
        snapshot::restore(&mut resumed, &before).unwrap();
        let mut app = new_app(root.into(), MAP.into(), 1);
        app.map = Some(yr_render::render_map_background(root, MAP, 1).unwrap());
        app.sprites = load_sprites(root, MAP);
        app.boundary_masks = yr_render::load_boundary_masks(root);
        app.session = Some(s);
        app.selected = [id].into();
        let size = app.frame_size;
        point_at(&mut app, id, size);
        assert_eq!(app.cursor_kind(size), Kind::Deploy);
        let output = proof.as_ref().map(|path| path.join(mcv));
        if let Some(path) = &output {
            std::fs::create_dir_all(path).unwrap();
            std::fs::write(path.join("start.oyrsave"), before).unwrap();
        }
        click(&mut app);
        assert!(matches!(app.pending.as_slice(),[Command::Deploy{id:who,..}] if *who==id));
        resumed.step(&app.pending);
        resumed.sim.drain_events();
        app.tick_session();
        for step in 1..26 {
            let s = app.session.as_ref().unwrap();
            assert_eq!(s.outcome, Outcome::Ongoing);
            assert!(icons(s).is_empty());
            assert!(app.selected.contains(&id));
            assert_eq!(s.sim.units().iter().filter(|u| u.deploying()).count(), 2);
            for u in s.sim.units().iter().filter(|u| u.deploying()) {
                assert_eq!(u.facing, step * 5);
            }
            if step == 1 || step == 13 {
                let bytes = snapshot::encode(s).unwrap();
                if let Some(path) = &output {
                    std::fs::write(path.join(format!("turn-{step}.oyrsave")), &bytes).unwrap();
                }
                snapshot::restore(&mut resumed, &bytes).unwrap();
            }
            resumed.step(&[]);
            resumed.sim.drain_events();
            app.tick_session();
        }
        let s = app.session.as_mut().unwrap();
        assert_eq!(
            snapshot::encode(s).unwrap(),
            snapshot::encode(&resumed).unwrap()
        );
        assert_eq!(s.outcome, Outcome::Ongoing);
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            let b = s
                .sim
                .buildings()
                .iter()
                .find(|b| b.owner == owner && b.role == Role::ConstructionYard)
                .unwrap();
            assert_eq!(s.construction_frame(b), Some(0));
            if owner == OWNER_PLAYER {
                assert_eq!(app.selected, [b.id].into());
                assert!(s.sim.is_primary_factory(b));
            }
            assert_eq!(s.kinds[usize::from(b.kind)], yard);
            assert_eq!(b.hp, b.max_hp);
        }
        eprintln!("{mcv} after deployment {:?}", icons(s));
        assert_eq!(
            sidebar::slots(s, sidebar::Category::Structures)
                .map(|i| s.buildables[i].id.as_str())
                .collect::<Vec<_>>(),
            [power]
        );
        for tab in [sidebar::Category::Infantry, sidebar::Category::Vehicles] {
            assert!(sidebar::slots(s, tab).next().is_none());
        }
        let index = s.buildables.iter().position(|b| b.id == power).unwrap();
        let crane = |s: &Session| {
            let b = s
                .sim
                .production_host(OWNER_PLAYER, Role::ConstructionYard)
                .unwrap();
            yr_app::animation::BuildingAnimations::for_session(s)
                .get(b)
                .production
        };
        let order = s.produce(index).expect("first power plant");
        if let Some(path) = &output {
            snapshot::save(s, &path.join("deployed.oyrsave")).unwrap();
        }
        s.step(&[order]);
        assert_eq!(crane(s), None);
        if let Some(path) = &output {
            snapshot::save(s, &path.join("queued.oyrsave")).unwrap();
        }
        for _ in 0..3600 {
            if s.sim
                .buildings()
                .iter()
                .any(|b| b.owner == OWNER_ENEMY && s.kinds[usize::from(b.kind)] == power)
            {
                break;
            }
            s.step(&[]);
        }
        eprintln!(
            "{mcv} tick {} computer built {:?} queue {:?}",
            s.sim.tick(),
            s.sim
                .buildings()
                .iter()
                .filter(|b| b.owner == OWNER_ENEMY)
                .map(|b| &s.kinds[usize::from(b.kind)])
                .collect::<Vec<_>>(),
            s.sim
                .production_of(OWNER_ENEMY)
                .iter()
                .map(|o| &s.kinds[usize::from(o.kind)])
                .collect::<Vec<_>>()
        );
        assert!(s
            .sim
            .buildings()
            .iter()
            .any(|b| b.owner == OWNER_ENEMY && s.kinds[usize::from(b.kind)] == power));
        assert_eq!(s.ready_structure(), Some(index));
        assert_eq!(crane(s), None);
        let (x, y) = s
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER)
            .unwrap()
            .cell;
        let place = (y.saturating_sub(10)..=y + 10)
            .find_map(|cy| (x.saturating_sub(10)..=x + 10).find_map(|cx| s.place(index, (cx, cy))))
            .unwrap();
        s.step(&[place]);
        let plant = s
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER && s.kinds[usize::from(b.kind)] == power)
            .unwrap();
        assert_eq!(s.construction_frame(plant), Some(0));
        assert_eq!(crane(s), Some(0));
        if let Some(path) = &output {
            snapshot::save(s, &path.join("power.oyrsave")).unwrap();
        }
        let duration = match country {
            Country::America => 80,
            Country::Russia => 84,
            Country::Yuri => 72,
            _ => unreachable!(),
        };
        for elapsed in 1..=duration {
            s.step(&[]);
            assert_eq!(crane(s), (elapsed < duration).then_some(elapsed));
            if elapsed == duration / 2 {
                let bytes = snapshot::encode(s).unwrap();
                let mut loaded = match_on(root, country, 10);
                snapshot::restore(&mut loaded, &bytes).unwrap();
                assert_eq!(crane(&loaded), Some(elapsed));
                assert!(snapshot::encode(&loaded).unwrap() == bytes);
            }
        }
        let refinery = country.side().buildings()[2];
        assert!(icons(s).contains(&refinery));
        let has_refinery = |s: &Session| {
            s.sim
                .buildings()
                .iter()
                .any(|b| b.owner == OWNER_ENEMY && s.kinds[usize::from(b.kind)] == refinery)
        };
        for _ in 0..3600 {
            if has_refinery(s) {
                break;
            }
            s.step(&[]);
        }
        assert!(has_refinery(s));
        if country == Country::Yuri {
            assert!(s
                .sim
                .buildings()
                .iter()
                .any(|b| b.owner == OWNER_ENEMY && b.slaves.is_some()));
        } else {
            assert!(s.sim.units().iter().any(|u| u.owner == OWNER_ENEMY
                && u.role == Role::Harvester
                && s.kinds[usize::from(u.kind)] == miner));
        }
        eprintln!(
            "{mcv} tick {} computer {refinery} with workers",
            s.sim.tick()
        );
    }
}

#[test]
fn retail_mobile_opening_has_a_usable_yard_on_every_battle_map() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let fs = AssetFs::open(&dir).unwrap();
    let maps = yr_app::menu::maps::catalog(&fs).unwrap();
    assert!(!maps.is_empty());
    let mut failures = vec![];
    for map in &maps {
        let config = MatchConfig {
            mobile_start: true,
            short_game: true,
            ..Default::default()
        };
        let mut s = match session::load_with_config(
            dir.to_str().unwrap(),
            &map.asset,
            42,
            Default::default(),
            config,
        ) {
            Ok(s) => s,
            Err(error) => {
                failures.push(format!("{} {error}", map.asset));
                continue;
            }
        };
        let deploy = s
            .sim
            .units()
            .iter()
            .find_map(|u| s.deploy(u.id))
            .unwrap_or_else(|| panic!("{} has no clear starting vehicle", map.asset));
        deploy_yard(&mut s, deploy);
        for owner in [OWNER_PLAYER, OWNER_ENEMY] {
            if !s
                .sim
                .buildings()
                .iter()
                .any(|b| b.role == Role::ConstructionYard && b.owner == owner)
            {
                failures.push(format!("{} player {owner} could not deploy", map.asset));
            }
        }
    }
    eprintln!("{} battle maps checked for mobile starts", maps.len());
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn retail_mobile_opening_short_game_counts_packed_yards_but_not_escorts() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let mut config = MatchConfig {
        mobile_start: true,
        short_game: true,
        ..MatchConfig::free_for_all()
    };
    config.players[0].country = Country::America;
    config.players[1].country = Country::Yuri;
    let mut s = session::load_with_config(
        root,
        "XMP26S6.MAP",
        42,
        StartOptions {
            units: Some(0),
            ..Default::default()
        },
        config.clone(),
    )
    .unwrap();
    let owners = [
        (OWNER_PLAYER, Country::America),
        (OWNER_ENEMY, Country::Yuri),
        (yr_app::match_config::SECOND_COMPUTER, Country::Russia),
    ];
    for (owner, country) in owners {
        let units = s
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == owner)
            .collect::<Vec<_>>();
        assert_eq!(units.len(), 1);
        assert_eq!(
            s.kinds[usize::from(units[0].kind)],
            country.side().force()[0]
        );
        assert_eq!(s.deploy(units[0].id).is_some(), owner == OWNER_PLAYER);
    }
    for _ in 0..30 {
        s.step(&[]);
    }
    assert_eq!(s.outcome, Outcome::Ongoing);
    for (owner, country) in owners.into_iter().skip(1) {
        assert!(s
            .sim
            .buildings()
            .iter()
            .any(|b| b.owner == owner
                && s.kinds[usize::from(b.kind)] == country.side().buildings()[0]));
    }
    let id = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    let deploy = s.deploy(id).unwrap();
    deploy_yard(&mut s, deploy);
    let yard = s
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    s.step(&[s.undeploy(yard).unwrap()]);
    assert_eq!(s.outcome, Outcome::Ongoing);
    // Only frame zero had been built when the player repacked.
    assert!(s
        .sim
        .buildings()
        .iter()
        .any(|b| b.id == yard && s.construction_frame(b) == Some(0)));
    s.step(&[]);
    assert_eq!(s.outcome, Outcome::Ongoing);
    let id = s
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .id;
    s.step(&[Command::Destroy { id }]);
    assert_eq!(s.outcome, Outcome::Lost);
    for short_game in [true, false] {
        let mut s = match_on(root, Country::Russia, 6);
        s.match_config.short_game = short_game;
        let units = s
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_PLAYER)
            .collect::<Vec<_>>();
        assert_eq!(units.len(), 6);
        let id = units
            .iter()
            .find(|u| s.kinds[usize::from(u.kind)] == "SMCV")
            .unwrap()
            .id;
        s.step(&[Command::Destroy { id }]);
        assert_eq!(
            s.outcome,
            if short_game {
                Outcome::Lost
            } else {
                Outcome::Ongoing
            }
        );
    }
}

#[test]
fn retail_opening_sight_tracks_the_vehicle_then_the_first_yard_cell() {
    use yr_sim::CellKnowledge::{Unexplored, Visible};
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    for country in [Country::America, Country::Russia, Country::Yuri] {
        let vehicle = country.side().force()[0];
        let mut s = match_on(root, country, 0);
        let u = s
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER)
            .unwrap();
        assert_eq!((u.x.to_int_floor(), u.y.to_int_floor()), (65, 20));
        let deploy = s.deploy(u.id).unwrap();
        let mut resumed = match_on(root, country, 0);
        let out = std::env::var_os("OPENYR_VERGE_PRIVATE").map(|p| PathBuf::from(p).join(vehicle));
        let (mobile, yard) = if country == Country::Yuri {
            (8, 10)
        } else {
            (6, 8)
        };
        for tick in 1..=60 {
            if tick > 1 {
                s.step(if tick == 2 {
                    std::slice::from_ref(&deploy)
                } else {
                    &[]
                });
                s.sim.drain_events();
            }
            if tick > 14 {
                resumed.step(&[]);
                resumed.sim.drain_events();
            }
            if !matches!(tick, 1 | 2 | 14 | 27 | 60) {
                continue;
            }
            assert_eq!(s.sim.tick(), tick);
            let (x, y, r) = if tick < 27 {
                (65, 20, mobile)
            } else {
                let b = s
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| b.owner == OWNER_PLAYER && b.role == Role::ConstructionYard)
                    .unwrap();
                assert_eq!((b.cell, b.size), ((64, 19), (4, 4)));
                (64, 19, yard)
            };
            for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
                for (a, b, expected) in [
                    (r, 1, Visible),
                    (1, r, Visible),
                    (r, 2, Unexplored),
                    (2, r, Unexplored),
                ] {
                    let cell = ((x + dx * a) as u16, (y + dy * b) as u16);
                    assert_eq!(
                        s.sim.cell_knowledge(OWNER_PLAYER, cell.0, cell.1),
                        Some(expected),
                        "{vehicle} tick {tick} {cell:?}"
                    );
                }
            }
            if tick == 14 {
                snapshot::restore(&mut resumed, &snapshot::encode(&s).unwrap()).unwrap();
            }
            if tick >= 14 {
                assert_eq!(
                    snapshot::encode(&s).unwrap(),
                    snapshot::encode(&resumed).unwrap()
                );
            }
            if let Some(path) = &out {
                std::fs::create_dir_all(path).unwrap();
                snapshot::save(&s, &path.join(format!("tick-{tick:03}.oyrsave"))).unwrap();
            }
        }
    }
}

#[test]
fn retail_neutral_roof_sight_starts_at_the_waypoint_beside_ore() {
    let Some(dir) = retail_directory() else {
        return;
    };
    let scratch = PreferenceDirectory::new();
    let root = dir.to_str().unwrap();
    let map = scratch.0.join("WAYPOINT.MAP");
    let fs = AssetFs::open(&dir).unwrap();
    let data = fs.read_map(MAP).unwrap();
    let text = String::from_utf8_lossy(&data).replacen("\n1=20065", "\n1=29064", 1);
    std::fs::write(&map, text.as_bytes()).unwrap();

    for units in [0, 10] {
        let start = || match_on_map(root, map.to_str().unwrap(), Country::America, units);
        let mut s = start();
        let mcv = s
            .sim
            .units()
            .iter()
            .find(|u| u.owner == OWNER_PLAYER && s.kinds[usize::from(u.kind)] == "AMCV")
            .unwrap();
        let id = mcv.id;
        assert_eq!((mcv.x.to_int_floor(), mcv.y.to_int_floor()), (64, 29));
        assert!(s.sight().cell(70, 29));
        if units == 0 {
            assert!(!s.sight().cell(57, 28));
        }
        assert!(s.deploy(id).is_none(), "ore still blocks the far row");
        for u in s.sim.units().iter().filter(|u| u.id != id) {
            assert!(
                !((62..=65).contains(&u.x.to_int_floor())
                    && (27..=30).contains(&u.y.to_int_floor()))
            );
        }
        let centre = |i| Fix::from_int(i) + Fix::from_raw(128);
        s.step(&[Command::Move {
            id,
            x: centre(63),
            y: centre(28),
        }]);
        let bytes = snapshot::encode(&s).unwrap();
        let mut restored = start();
        snapshot::restore(&mut restored, &bytes).unwrap();
        for session in [&mut s, &mut restored] {
            for _ in 0..80 {
                session.step(&[]);
                if session.deploy(id).is_some() {
                    break;
                }
            }
            let deploy = session.deploy(id).unwrap();
            deploy_yard(session, deploy);
            for owner in [OWNER_PLAYER, OWNER_ENEMY] {
                assert!(session
                    .sim
                    .buildings()
                    .iter()
                    .any(|b| b.role == Role::ConstructionYard && b.owner == owner));
            }
            assert_eq!(
                session.sim.terrain().unwrap().cell(64, 31).unwrap().overlay,
                yr_sim::terrain::Overlay::Ore
            );
        }
        assert_eq!(s.sim.state_hash(), restored.sim.state_hash());
        assert_eq!(
            snapshot::encode(&s).unwrap(),
            snapshot::encode(&restored).unwrap()
        );
    }
}

#[test]
fn retail_land_rates_follow_map_overrides_and_preserve_old_matches() {
    use yr_sim::terrain::Loco;
    let Some(dir) = retail_directory() else {
        return;
    };
    let root = dir.to_str().unwrap();
    let scratch = PreferenceDirectory::new();
    let path = scratch.0.join("land.map");
    let fs = AssetFs::open(&dir).unwrap();
    let data = fs.read_map(MAP).unwrap();
    let mut text = String::from_utf8_lossy(&data).into_owned();
    text.push_str("\n[Rough]\nTrack=50%\n[Road]\nTrack=0.25\n[Clear]\nFoot=0%\n");
    std::fs::write(&path, text).unwrap();
    let map = path.to_str().unwrap();
    let start = match_on_map(root, map, Country::America, 0);
    let grid = start.sim.terrain().unwrap();
    assert_eq!(
        grid.speed_factor(Loco::Track, 65, 20),
        Some(Fix::from_raw(128))
    );
    assert_eq!(grid.speed_factor(Loco::Foot, 65, 20), Some(Fix::ONE));
    for y in [20, 23] {
        assert_eq!(
            grid.speed_factor(Loco::Track, 63, y),
            Some(Fix::from_raw(64))
        );
    }
    assert!(!grid.passable(Loco::Foot, 62, 27));
    assert!(grid.passable(Loco::Track, 62, 27));

    let previous = session::load_with_map_and_rules(
        root,
        map,
        42,
        start.start_options,
        start.match_config.clone(),
        session::MatchRules::InstantDeployment,
        &|| false,
    )
    .unwrap()
    .session;
    for session in [start, previous] {
        let save = scratch.0.join("land.oyrsave");
        snapshot::save(&session, &save).unwrap();
        let restored = snapshot::load(root, map, &save).unwrap();
        assert_eq!(
            snapshot::encode(&restored).unwrap(),
            snapshot::encode(&session).unwrap()
        );
    }
}
