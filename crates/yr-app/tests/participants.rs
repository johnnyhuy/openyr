//! Retail participant choices must reach setup, AI, presentation and save reload.
use yr_app::{
    match_config::{Country, GameSpeed, MatchConfig},
    session::{self, Outcome, StartOptions},
    snapshot,
};
use yr_sim::terrain::{Loco, Overlay};
use yr_sim::{Command, Event, Fix, OWNER_ENEMY, OWNER_PLAYER};

mod retail_support;
use retail_support::retail_directory;

fn install() -> Option<String> {
    let Some(path) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return None;
    };
    Some(path.to_str().unwrap().to_owned())
}

#[test]
fn every_supported_country_gets_its_own_base_force_and_production() {
    let Some(dir) = install() else { return };
    let fs = yr_assets::AssetFs::open(std::path::Path::new(&dir)).unwrap();
    let bytes = fs
        .read("RULESMD.INI")
        .expect("retail install must contain RULESMD.INI");
    let rules = yr_formats::IniFile::parse(&String::from_utf8_lossy(bytes));
    let source = rules.section("Countries").unwrap();
    for (index, country) in Country::ALL.into_iter().enumerate() {
        assert_eq!(
            source.get(&index.to_string()),
            Some(country.id()),
            "retail country order"
        );

        let mut config = MatchConfig::default();
        config.players[0].country = country;
        config.players[1].country = if country.side() == yr_app::match_config::Side::Allied {
            Country::Russia
        } else {
            Country::America
        };
        let mut session =
            session::load_with_config(&dir, "EB1.MMX", 42, StartOptions::default(), config.clone())
                .unwrap();
        for (owner, player) in config.players.iter().enumerate() {
            let side = player.country.side();
            for id in side.buildings() {
                assert!(session.sim.buildings().iter().any(|b| b.owner == owner as u8
                    && session.kinds[usize::from(b.kind)] == id), "{country:?} owner {owner} missing {id}");
            }
            for id in side.force() {
                assert!(session.sim.units().iter().any(|u| u.owner == owner as u8
                    && session.kinds[usize::from(u.kind)] == id), "{country:?} owner {owner} missing {id}");
            }
        }
        let tank = country.side().force()[2];
        assert!(session.buildables.iter().any(|b| b.id == tank));
        let other_tank = config.players[1].country.side().force()[2];
        assert!(!session.buildables.iter().any(|b| b.id == other_tank));
        assert_eq!(
            session.buildables.iter().any(|b| b.id == "SNIPE"),
            country == Country::Britain
        );
        let initial_enemy = session
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_ENEMY)
            .count();
        for _ in 0..1000 {
            session.step(&[]);
        }
        assert!(
            session
                .sim
                .units()
                .iter()
                .filter(|u| u.owner == OWNER_ENEMY)
                .count()
                > initial_enemy,
            "{country:?}: computer must produce units"
        );
        assert!(session
            .sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_ENEMY)
            .all(|u| {
                let id = &session.kinds[usize::from(u.kind)];
                config.players[1]
                    .country
                    .side()
                    .force()
                    .contains(&id.as_str())
            }));
        println!("{country:?}: selected base, force, production and opposing AI verified");
    }
}

#[test]
fn configured_match_reload_retains_identity_rules_colors_and_determinism() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].name = "Johnny".into();
    config.players[0].country = Country::Iraq;
    config.players[0].color = 6;
    config.players[0].team = 1;
    config.players[0].start = Some(1);
    config.players[1].name = "Opponent".into();
    config.players[1].country = Country::Britain;
    config.players[1].color = 4;
    config.players[1].team = 2;
    config.players[1].start = Some(0);
    config.speed = GameSpeed::Fast;
    config.short_game = true;
    let options = StartOptions {
        credits: Some(7500),
        units: Some(6),
        ..Default::default()
    };
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 99, options, config.clone()).unwrap();
    for _ in 0..120 {
        session.step(&[]);
    }
    let path = std::env::temp_dir().join(format!("openyr-participants-{}.oyr", std::process::id()));
    snapshot::save(&session, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 4);
    let (mut loaded, map) =
        snapshot::load_from_menu_with_metadata(&dir, "XMP29U2.MAP", &path, |map, metadata| {
            assert_eq!(map, "EB1.MMX");
            assert_eq!(metadata, &config);
            Ok(())
        })
        .unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(map, "EB1.MMX");
    assert_eq!(loaded.match_config, config);
    assert_eq!(loaded.start_options, options);
    assert_eq!(loaded.owner_colors, session.owner_colors);
    assert_ne!(loaded.owner_colors[0], loaded.owner_colors[1]);
    assert_eq!(snapshot::encode(&loaded).unwrap(), bytes);
    for _ in 0..200 {
        session.step(&[]);
        loaded.step(&[]);
        assert_eq!(loaded.sim.state_hash(), session.sim.state_hash());
    }
    println!(
        "Version 4: country, names, colors, teams, starts, rules and 200 resumed ticks verified"
    );
}

#[test]
fn yuri_skirmish_resumes_ore_production_and_orders_through_match_result() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].name = "Yuri".into();
    config.players[0].country = Country::Yuri;
    config.players[0].color = 1;
    config.players[0].start = Some(1);
    config.players[1].country = Country::America;
    config.players[1].color = 2;
    config.players[1].start = Some(0);
    config.short_game = true;
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 7, StartOptions::default(), config.clone())
            .unwrap();
    // The earlier layout fills every walkable entrance with starting units.
    let previous = session::load_with_map_and_rules(
        &dir,
        "EB1.MMX",
        7,
        StartOptions::default(),
        config.clone(),
        session::MatchRules::InstantTurns,
        &|| false,
    )
    .unwrap()
    .session;
    let free_entrance = |s: &session::Session| {
        let b = s
            .sim
            .buildings()
            .iter()
            .find(|b| b.owner == OWNER_PLAYER && b.slaves.is_some())
            .unwrap();
        let (x, y) = b.cell;
        let (w, h) = b.size;
        (y - 1..=y + h).any(|cy| {
            (x - 1..=x + w).any(|cx| {
                s.sim.terrain().unwrap().passable(Loco::Foot, cx, cy)
                    && !s.sim.units().iter().any(|u| {
                        u.loco != Loco::Fly
                            && u.master().is_none()
                            && (u.x.to_int_floor(), u.y.to_int_floor())
                                == (i32::from(cx), i32::from(cy))
                    })
            })
        })
    };
    assert!(!free_entrance(&previous));
    assert!(free_entrance(&session));
    let path = std::env::temp_dir().join(format!("openyr-instant-{}.oyr", std::process::id()));
    snapshot::save(&previous, &path).unwrap();
    let restored = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        snapshot::encode(&restored).unwrap(),
        snapshot::encode(&previous).unwrap()
    );
    for id in Country::Yuri.side().buildings() {
        assert!(
            session
                .sim
                .buildings()
                .iter()
                .any(|b| { b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == id }),
            "missing {id}"
        );
    }
    for id in Country::Yuri.side().force() {
        assert!(
            session
                .sim
                .units()
                .iter()
                .any(|u| { u.owner == OWNER_PLAYER && session.kinds[usize::from(u.kind)] == id }),
            "missing {id}"
        );
    }
    let slot = session
        .buildables
        .iter()
        .position(|b| b.id == "INIT")
        .expect("INIT is buildable");
    assert!(session.prerequisites_met(slot));
    let player_unit = |session: &session::Session, id| {
        session
            .sim
            .units()
            .iter()
            .find(|u| u.id == id && u.owner == OWNER_PLAYER)
            .map(|u| (u.x, u.y))
    };
    let command = session.produce(slot).unwrap();
    let produced_initiate = |session: &session::Session, event| match event {
        Event::Produced { id, kind }
            if usize::from(kind) == slot && player_unit(session, id).is_some() =>
        {
            Some(id)
        }
        _ => None,
    };
    session.step(&[command]);
    let initiate = (0..400)
        .find_map(|_| {
            session.step(&[]);
            session
                .sim
                .drain_events()
                .into_iter()
                .find_map(|event| produced_initiate(&session, event))
        })
        .expect("first Initiate produced");
    let (x, y) = player_unit(&session, initiate).unwrap();
    let destination = (x + Fix::from_int(3), y);
    session.step(&[
        command,
        Command::Move {
            id: initiate,
            x: destination.0,
            y: destination.1,
        },
    ]);
    session.sim.drain_events();
    let checkpoint = session.sim.tick();
    assert_eq!(session.slot_status(slot).0, 1);
    let path = std::env::temp_dir().join(format!("openyr-yuri-{}.oyr", std::process::id()));
    snapshot::save(&session, &path).unwrap();
    let mut loaded = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    let saved = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(snapshot::encode(&loaded).unwrap() == saved);
    assert_eq!(loaded.match_config, config);
    assert!(loaded
        .sim
        .units()
        .iter()
        .any(|u| { u.id == initiate && u.owner == OWNER_PLAYER && u.target == Some(destination) }));
    assert_eq!(loaded.slot_status(slot), session.slot_status(slot));

    let saved_position = player_unit(&loaded, initiate).unwrap();
    let mut moved = false;
    let mut produced = None;
    let mut delivery = None;
    for _ in 0..2000 {
        session.step(&[]);
        loaded.step(&[]);
        let events = session.sim.drain_events();
        assert_eq!(
            loaded.sim.drain_events(),
            events,
            "tick {}",
            session.sim.tick()
        );
        moved |= player_unit(&loaded, initiate).is_some_and(|position| position != saved_position);
        for event in events {
            if produced_initiate(&session, event).is_some() {
                produced.get_or_insert(session.sim.tick());
            }
            if let Event::Unloaded { id, value, .. } = event {
                if value > 0
                    && session
                        .sim
                        .units()
                        .iter()
                        .any(|u| u.id == id && u.owner == OWNER_PLAYER && u.master().is_some())
                {
                    delivery.get_or_insert((session.sim.tick(), value));
                }
            }
        }
        if moved && delivery.is_some() && produced.is_some() {
            break;
        }
    }
    let (ore_tick, ore_value) = delivery.expect("a Yuri slave delivered ore after reload");
    let production_tick = produced.expect("the queued Initiate finished after reload");
    assert_eq!(session.slot_status(slot).0, 0);
    assert!(moved, "the restored Initiate resumed its move");
    assert_eq!(session.outcome, Outcome::Ongoing);
    assert!(snapshot::encode(&loaded).unwrap() == snapshot::encode(&session).unwrap());

    // Short Game stays active until the last mobile yard is gone too.
    let buildings: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|building| building.owner == OWNER_PLAYER)
        .map(|building| (building.id, building.kind))
        .collect();
    for (id, kind) in buildings {
        let order = session.sell(id).or_else(|| session.undeploy(id));
        let order =
            order.unwrap_or_else(|| panic!("cannot clear {}", session.kinds[usize::from(kind)]));
        session.step(&[order]);
        loaded.step(&[order]);
    }
    assert_eq!(session.outcome, Outcome::Ongoing);
    assert_eq!(loaded.outcome, Outcome::Ongoing);
    let destroy = destroy_vehicles(&session, OWNER_PLAYER, "PCV");
    session.step(&destroy);
    loaded.step(&destroy);
    assert!(session.sim.units().iter().any(|u| u.owner == OWNER_PLAYER));
    assert_eq!(session.outcome, Outcome::Lost);
    assert_eq!(loaded.outcome, Outcome::Lost);
    let result = snapshot::encode(&session).unwrap();
    assert!(snapshot::encode(&loaded).unwrap() == result);
    println!(
        "Yuri checkpoint tick {checkpoint} with a move and queued Initiate. Production finished at tick {production_tick}. Ore delivered at tick {ore_tick} for {ore_value} credits. Both runs ended {:?} at tick {} with hash {:016x} and identical save bytes.",
        session.outcome,
        session.sim.tick(),
        session.sim.state_hash()
    );
    if let Some(directory) = std::env::var_os("OPENYR_YURI_PROOF") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("yuri-checkpoint.oyrsave"), saved).unwrap();
        std::fs::write(directory.join("yuri-result.oyrsave"), result).unwrap();
    }
}

#[test]
fn yuri_construction_vehicle_deploys_into_its_yard_and_reloads() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Yuri;
    config.players[0].color = 1;
    config.players[1].country = Country::America;
    config.players[1].color = 2;
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 11, StartOptions::default(), config).unwrap();
    let kind = |session: &session::Session, id: &str| -> u16 {
        u16::try_from(session.kinds.iter().position(|name| name == id).unwrap()).unwrap()
    };
    let pcv_kind = kind(&session, "PCV");
    let yards = |session: &session::Session| -> usize {
        session
            .sim
            .buildings()
            .iter()
            .filter(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YACNST")
            .count()
    };
    let before = yards(&session);
    let starter = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER && u.kind == pcv_kind)
        .expect("starting PCV")
        .id;
    let slave = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER && session.kinds[usize::from(u.kind)] == "SMIN")
        .expect("starting slave miner")
        .id;
    if let Some(Command::Deploy { building_kind, .. }) = session.deploy(slave) {
        assert_eq!(
            session.kinds[usize::from(building_kind)],
            "YAREFN",
            "SMIN deploys into YAREFN, never YACNST"
        );
    }

    let yard = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YACNST")
        .expect("starting yard")
        .clone();
    assert_eq!(yard.size, (4, 4));
    let blocked = session.sim.next_id_peek();
    let center = (
        i32::from(yard.cell.0) + i32::from(yard.size.0) / 2,
        i32::from(yard.cell.1) + i32::from(yard.size.1) / 2,
    );
    session.step(&[
        Command::Spawn {
            kind: pcv_kind,
            x: Fix::from_int(center.0) + Fix::from_raw(128),
            y: Fix::from_int(center.1) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: blocked,
            owner: OWNER_PLAYER,
        },
    ]);
    assert!(session.deploy(blocked).is_none());
    session.step(&[Command::Remove { id: blocked }]);
    assert_eq!(yards(&session), before);

    let (width, height) = yard.size;
    let grid = session.sim.terrain().expect("map terrain");
    let mut site = None;
    'scan: for ly in 0..grid.height().saturating_sub(usize::from(height - 1)) {
        for lx in 0..grid.width().saturating_sub(usize::from(width - 1)) {
            let (x, y) = grid.cell_at_local(lx, ly);
            if footprint_open(&session, x, y, width, height) {
                site = Some((x, y));
                break 'scan;
            }
        }
    }
    let (x, y) = site.expect("clear 4x4 for a Yuri yard");
    let id = session.sim.next_id_peek();
    let vehicle = (
        i32::from(x) + i32::from(width) / 2,
        i32::from(y) + i32::from(height) / 2,
    );
    session.step(&[
        Command::Spawn {
            kind: pcv_kind,
            x: Fix::from_int(vehicle.0) + Fix::from_raw(128),
            y: Fix::from_int(vehicle.1) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
    ]);
    let command = session.deploy(id).expect("PCV can deploy on clear land");
    session.step(std::slice::from_ref(&command));
    assert!(session.sim.units().iter().all(|u| u.id != id));
    assert!(session.sim.units().iter().any(|u| u.id == starter));
    assert_eq!(yards(&session), before + 1);
    let deployed = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (x, y))
        .expect("deployed yard");
    assert_eq!(
        (
            session.kinds[usize::from(deployed.kind)].as_str(),
            deployed.size,
            deployed.owner,
            deployed.hp,
            deployed.max_hp,
        ),
        ("YACNST", (4, 4), OWNER_PLAYER, 1000, 1000)
    );
    let path = std::env::temp_dir().join(format!("openyr-yuri-deploy-{}.oyr", std::process::id()));
    snapshot::save(&session, &path).unwrap();
    let loaded = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        snapshot::encode(&loaded).unwrap(),
        snapshot::encode(&session).unwrap()
    );
    println!(
        "PCV at ({}, {}) deployed one owned 4x4 YACNST at ({x}, {y}) and reloaded",
        vehicle.0, vehicle.1
    );
}

#[test]
fn yuri_slave_miner_deploys_into_its_refinery_and_reloads() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Yuri;
    config.players[1].country = Country::America;
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 42, StartOptions::default(), config).unwrap();
    session.sim.set_ai(None);
    let smin_kind = session
        .kinds
        .iter()
        .position(|k| k == "SMIN")
        .expect("SMIN kind") as u16;
    let refineries = |session: &session::Session| {
        session
            .sim
            .buildings()
            .iter()
            .filter(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YAREFN")
            .count()
    };
    let before = refineries(&session);
    assert!(before >= 1);

    let yard = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YACNST")
        .expect("starting yard")
        .clone();
    let blocked = session.sim.next_id_peek();
    let center = (
        i32::from(yard.cell.0) + i32::from(yard.size.0) / 2,
        i32::from(yard.cell.1) + i32::from(yard.size.1) / 2,
    );
    session.step(&[
        Command::Spawn {
            kind: smin_kind,
            x: Fix::from_int(center.0) + Fix::from_raw(128),
            y: Fix::from_int(center.1) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 2000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id: blocked,
            owner: OWNER_PLAYER,
        },
    ]);
    assert!(session.deploy(blocked).is_none());
    session.step(&[Command::Remove { id: blocked }]);
    assert_eq!(refineries(&session), before);

    // Pick a clear 2x2 site far from any player base building so BaseNormal=no
    // on the deployed YAREFN can be verified independently.
    let (width, height) = (2u16, 2u16);
    let grid = session.sim.terrain().expect("map terrain");
    let mut site = None;
    'scan: for ly in 0..grid.height().saturating_sub(usize::from(height - 1)) {
        for lx in 0..grid.width().saturating_sub(usize::from(width - 1)) {
            let (x, y) = grid.cell_at_local(lx, ly);
            let far_from_base = session
                .sim
                .buildings()
                .iter()
                .filter(|b| b.owner == OWNER_PLAYER)
                .all(|b| {
                    let dx = (i32::from(x) - i32::from(b.cell.0)).abs();
                    let dy = (i32::from(y) - i32::from(b.cell.1)).abs();
                    dx > 12 || dy > 12
                });
            if far_from_base && footprint_open(&session, x, y, width, height) {
                site = Some((x, y));
                break 'scan;
            }
        }
    }
    let (x, y) = site.expect("clear distant 2x2 for a Yuri refinery");
    let id = session.sim.next_id_peek();
    let vehicle = (
        i32::from(x) + i32::from(width) / 2,
        i32::from(y) + i32::from(height) / 2,
    );
    session.step(&[
        Command::Spawn {
            kind: smin_kind,
            x: Fix::from_int(vehicle.0) + Fix::from_raw(128),
            y: Fix::from_int(vehicle.1) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 2000,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::SetMapUnitHealth { id, health: 128 },
    ]);
    let command = session.deploy(id).expect("SMIN can deploy on clear land");
    session.step(std::slice::from_ref(&command));
    let events = session.sim.drain_events();
    assert!(session.sim.units().iter().all(|u| u.id != id));
    assert_eq!(refineries(&session), before + 1);
    let deployed = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.cell == (x, y))
        .expect("deployed refinery");
    assert_eq!(
        (
            session.kinds[usize::from(deployed.kind)].as_str(),
            deployed.size,
            deployed.role,
            deployed.base_normal,
            deployed.owner,
            deployed.hp,
            deployed.max_hp,
            deployed.power,
        ),
        (
            "YAREFN",
            (2, 2),
            yr_sim::Role::Refinery,
            false,
            OWNER_PLAYER,
            1000,
            2000,
            0,
        )
    );
    assert!(events.into_iter().any(|event| matches!(
        event,
        yr_sim::Event::Placed {
            kind,
            deployed_from: Some(from),
            ..
        } if session.kinds[usize::from(kind)] == "YAREFN" && from == smin_kind
    )));

    let deployed_id = deployed.id;
    let weap_slot = session
        .buildables
        .iter()
        .position(|b| b.id == "YAWEAP")
        .expect("YAWEAP slot");
    let remove_other_proc: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|b| {
            b.owner == OWNER_PLAYER
                && b.id != deployed_id
                && session.kinds[usize::from(b.kind)] == "YAREFN"
        })
        .map(|b| Command::Destroy { id: b.id })
        .chain(
            session
                .sim
                .units()
                .iter()
                .filter(|u| u.owner == OWNER_PLAYER && u.kind == smin_kind)
                .map(|u| Command::Destroy { id: u.id }),
        )
        .collect();
    session.step(&remove_other_proc);
    assert!(
        session.slot_available(weap_slot) && session.produce(weap_slot).is_some(),
        "deployed YAREFN alone satisfies PROC"
    );
    let power_slot = session
        .buildables
        .iter()
        .position(|b| b.id == "YAPOWR")
        .expect("YAPOWR slot");
    assert!(
        session.place(power_slot, (x + width, y)).is_none(),
        "BaseNormal=no YAREFN does not expand build radius"
    );

    let path = std::env::temp_dir().join(format!(
        "openyr-yuri-smin-deploy-{}.oyr",
        std::process::id()
    ));
    snapshot::save(&session, &path).unwrap();
    let loaded = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        snapshot::encode(&loaded).unwrap(),
        snapshot::encode(&session).unwrap()
    );
    println!(
        "SMIN at ({}, {}) deployed one owned 2x2 YAREFN at ({x}, {y}) with BaseNormal=no and reloaded",
        vehicle.0, vehicle.1
    );
}

#[test]
fn yuri_refinery_releases_five_slaves_and_packs_them_away() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Yuri;
    config.players[1].country = Country::America;
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 42, StartOptions::default(), config).unwrap();
    session.sim.set_ai(None);
    let slaves = |session: &session::Session| {
        session
            .sim
            .units()
            .iter()
            .filter(|unit| {
                unit.owner == OWNER_PLAYER && session.kinds[usize::from(unit.kind)] == "SLAV"
            })
            .count()
    };
    assert_eq!(slaves(&session), 1, "setup releases the first slave");
    for _ in 0..100 {
        session.step(&[]);
    }
    assert_eq!(slaves(&session), 5, "SlavesNumber=5 at SlaveReloadRate=25");
    let miner = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YAREFN")
        .expect("starting YAREFN")
        .id;
    assert!(session.sim.units().iter().all(|unit| {
        session.kinds[usize::from(unit.kind)] != "SLAV" || unit.master() == Some(miner)
    }));
    let path = std::env::temp_dir().join(format!("openyr-yuri-slaves-{}.oyr", std::process::id()));
    snapshot::save(&session, &path).unwrap();
    if let Some(proof) = std::env::var_os("OPENYR_SLAVE_PROOF") {
        let proof = std::path::PathBuf::from(proof);
        std::fs::create_dir_all(&proof).unwrap();
        std::fs::copy(&path, proof.join("yuri-slaves.oyr")).unwrap();
    }
    let loaded = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(slaves(&loaded), 5);
    assert_eq!(
        snapshot::encode(&loaded).unwrap(),
        snapshot::encode(&session).unwrap()
    );
    session.step(&[Command::Destroy { id: miner }]);
    assert_eq!(
        slaves(&session),
        0,
        "packing or losing the refinery takes the slaves"
    );
    println!("YAREFN released 5 SLAV, reloaded them, then dismissed them with the refinery");
}

#[test]
fn yuri_refinery_packs_back_into_the_slave_miner_and_reloads() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Yuri;
    config.players[1].country = Country::America;
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 42, StartOptions::default(), config).unwrap();
    session.sim.set_ai(None);
    let smin_kind = session.kinds.iter().position(|k| k == "SMIN").unwrap() as u16;
    let refinery = session
        .sim
        .buildings()
        .iter()
        .find(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YAREFN")
        .expect("starting YAREFN")
        .clone();
    let center = (
        i32::from(refinery.cell.0) + i32::from(refinery.size.0) / 2,
        i32::from(refinery.cell.1) + i32::from(refinery.size.1) / 2,
    );
    let standing: Vec<_> = session
        .sim
        .units()
        .iter()
        .filter(|unit| {
            unit.loco != Loco::Fly
                && unit.x.to_int_floor() == center.0
                && unit.y.to_int_floor() == center.1
        })
        .map(|unit| Command::Remove { id: unit.id })
        .collect();
    session.step(&standing);
    let blocker = session.sim.next_id_peek();
    session.step(&[Command::Spawn {
        kind: smin_kind,
        x: Fix::from_int(center.0) + Fix::from_raw(128),
        y: Fix::from_int(center.1) + Fix::from_raw(128),
        loco: Loco::Track,
        speed: Fix::ZERO,
        hp: 100,
        armor: 0,
        weapon: None,
    }]);
    assert!(session.undeploy(refinery.id).is_none());
    session.step(&[Command::Remove { id: blocker }]);
    let command = session
        .undeploy(refinery.id)
        .expect("clear YAREFN packs into SMIN");
    session.step(&[command, command]);
    assert!(session.sim.buildings().iter().all(|b| b.id != refinery.id));
    let packed: Vec<_> = session
        .sim
        .units()
        .iter()
        .filter(|u| u.kind == smin_kind && u.owner == OWNER_PLAYER)
        .filter(|u| u.x.to_int_floor() == center.0 && u.y.to_int_floor() == center.1)
        .map(|u| (u.id, u.hp, u.max_hp))
        .collect();
    assert_eq!(
        packed.len(),
        1,
        "a repeated pack order consumes the refinery once"
    );
    let (packed_id, hp, max_hp) = packed[0];
    let expected_hp = (i128::from(max_hp) * i128::from(refinery.hp.min(refinery.max_hp))
        / i128::from(refinery.max_hp)) as i64;
    assert_eq!((hp, max_hp), (expected_hp.max(1), 2000));
    let events = session.sim.drain_events();
    assert!(events.into_iter().any(|event| matches!(
        event,
        yr_sim::Event::Undeployed {
            vehicle_kind,
            building_kind,
            ..
        } if vehicle_kind == smin_kind
            && session.kinds[usize::from(building_kind)] == "YAREFN"
    )));

    let weap_slot = session
        .buildables
        .iter()
        .position(|b| b.id == "YAWEAP")
        .expect("YAWEAP slot");
    let remove_other_proc: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_PLAYER && session.kinds[usize::from(b.kind)] == "YAREFN")
        .map(|b| Command::Destroy { id: b.id })
        .chain(
            session
                .sim
                .units()
                .iter()
                .filter(|u| u.owner == OWNER_PLAYER && u.kind == smin_kind && u.id != packed_id)
                .map(|u| Command::Destroy { id: u.id }),
        )
        .collect();
    session.step(&remove_other_proc);
    assert!(
        session.slot_available(weap_slot) && session.produce(weap_slot).is_some(),
        "packed SMIN still satisfies PROC"
    );

    let path = std::env::temp_dir().join(format!(
        "openyr-yuri-smin-undeploy-{}.oyr",
        std::process::id()
    ));
    snapshot::save(&session, &path).unwrap();
    let loaded = snapshot::load(&dir, "EB1.MMX", &path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        snapshot::encode(&loaded).unwrap(),
        snapshot::encode(&session).unwrap()
    );
    let redeploy = session
        .deploy(packed_id)
        .expect("packed SMIN can deploy again");
    session.step(std::slice::from_ref(&redeploy));
    assert!(session.sim.buildings().iter().any(|b| {
        b.owner == OWNER_PLAYER
            && b.cell == refinery.cell
            && session.kinds[usize::from(b.kind)] == "YAREFN"
    }));
    println!(
        "YAREFN at {:?} packed into SMIN at ({}, {}) with {hp}/{max_hp} health, kept PROC, and reloaded",
        refinery.cell, center.0, center.1
    );
}

fn footprint_open(session: &session::Session, x: u16, y: u16, w: u16, h: u16) -> bool {
    let Some(grid) = session.sim.terrain() else {
        return false;
    };
    let Some(origin) = grid.cell(x, y) else {
        return false;
    };
    let level = origin.height;
    let (x1, y1) = (x.checked_add(w), y.checked_add(h));
    let (Some(x1), Some(y1)) = (x1, y1) else {
        return false;
    };
    for cy in y..y1 {
        for cx in x..x1 {
            let Some(cell) = grid.cell(cx, cy) else {
                return false;
            };
            if cell.ramp != 0
                || cell.height != level
                || cell.overlay != Overlay::None
                || cell.building
                || !grid.passable(Loco::Track, cx, cy)
            {
                return false;
            }
        }
    }
    !session.sim.units().iter().any(|unit| {
        unit.loco != Loco::Fly
            && (i32::from(x)..i32::from(x1)).contains(&unit.x.to_int_floor())
            && (i32::from(y)..i32::from(y1)).contains(&unit.y.to_int_floor())
    })
}

fn destroy_vehicles(s: &session::Session, owner: u8, kind: &str) -> Vec<Command> {
    let orders: Vec<_> = s
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == owner && s.kinds[usize::from(u.kind)] == kind)
        .map(|u| Command::Destroy { id: u.id })
        .collect();
    assert!(!orders.is_empty());
    orders
}

#[test]
fn auto_start_avoids_explicit_opponent_and_short_game_counts_mobile_yards() {
    let Some(dir) = install() else { return };
    let mut config = MatchConfig::default();
    config.players[1].start = Some(0);
    let mut session =
        session::load_with_config(&dir, "EB1.MMX", 42, StartOptions::default(), config).unwrap();
    let yards: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|b| session.kinds[usize::from(b.kind)] == "GACNST")
        .collect();
    assert_eq!(yards.len(), 2);
    assert_ne!(yards[0].cell, yards[1].cell);
    session.sim.set_ai(None);
    let destroy: Vec<_> = session
        .sim
        .buildings()
        .iter()
        .filter(|b| b.owner == OWNER_ENEMY)
        .map(|b| Command::Destroy { id: b.id })
        .collect();
    session.step(&destroy);
    assert!(session.sim.units().iter().any(|u| u.owner == OWNER_ENEMY));
    assert_eq!(session.outcome, Outcome::Ongoing);
    session.match_config.short_game = true;
    session.step(&[]);
    assert_eq!(session.outcome, Outcome::Ongoing);
    session.step(&destroy_vehicles(&session, OWNER_ENEMY, "AMCV"));
    assert!(session.sim.units().iter().any(|u| u.owner == OWNER_ENEMY));
    assert_eq!(session.outcome, Outcome::Won);
    assert!(session
        .sim
        .buildings()
        .iter()
        .any(|b| b.owner == OWNER_PLAYER));
}
