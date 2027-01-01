use crate::{
    match_config::{Country, MatchConfig},
    session::{load_with_setup, MatchRules, Session, SetupMode, StartOptions},
};
use yr_assets::AssetFs;
use yr_sim::{Role, OWNER_ENEMY};

fn installed() -> Option<std::path::PathBuf> {
    let directory = crate::retail_directory();
    if directory.is_dir() {
        return Some(directory);
    }
    eprintln!("skip: retail install not present");
    None
}

fn load(directory: &std::path::Path, country: Country, idle_miners: bool) -> Session {
    load_with_mode(
        directory,
        country,
        SetupMode {
            idle_miners,
            ..MatchRules::Current.into()
        },
    )
}

fn load_with_mode(directory: &std::path::Path, country: Country, mode: SetupMode) -> Session {
    let mut config = MatchConfig::default();
    config.players[1].country = country;
    load_with_setup(
        || AssetFs::open(directory).map_err(|e| e.to_string()),
        "EB1.MMX",
        11,
        StartOptions::default(),
        config,
        mode,
        &|| false,
    )
    .unwrap()
    .session
}

fn computer_miner(session: &Session) -> Option<(u32, (i32, i32))> {
    session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_ENEMY && u.role == Role::Harvester)
        .map(|u| (u.id, (u.x.raw(), u.y.raw())))
}

/// Step until the miner carries ore or delivers it, or the tick budget ends.
fn miner_worked(session: &mut Session, id: u32, ticks: u64) -> bool {
    for _ in 0..ticks {
        session.step(&[]);
        let worked = session
            .sim
            .units()
            .iter()
            .any(|u| u.id == id && u.bails > 0)
            || session
                .sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, yr_sim::Event::Unloaded { id: uid, .. } if *uid == id));
        if worked {
            return true;
        }
    }
    false
}

#[test]
fn built_start_sends_each_sides_vehicle_miner_and_leaves_yuris_alone() {
    let Some(directory) = installed() else {
        return;
    };
    for country in [Country::America, Country::Russia] {
        let mut session = load(&directory, country, true);
        assert!(session.sim.sends_idle_miners());
        let (id, start) = computer_miner(&session).expect("a vehicle miner");
        assert!(miner_worked(&mut session, id, 18_000), "{country:?}");
        let now = session
            .sim
            .units()
            .iter()
            .find(|u| u.id == id)
            .map(|u| (u.x.raw(), u.y.raw()));
        assert_ne!(now, Some(start), "{country:?} miner moved");
        assert!(session.sim.credits_of(OWNER_ENEMY) > 0, "{country:?}");
    }
    // Yuri's miner deploys into a refinery before it can gather, and the
    // deployed refinery works through its slaves, so the vehicle is left
    // where it stands while the match still earns.
    let mut session = load(&directory, Country::Yuri, true);
    assert!(session.sim.sends_idle_miners());
    let smin = session
        .sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_ENEMY && session.kinds[usize::from(u.kind)] == "SMIN")
        .map(|u| (u.id, u.role, (u.x.raw(), u.y.raw())))
        .expect("a Yuri miner vehicle");
    assert_ne!(smin.1, Role::Harvester, "SMIN has no harvester role");
    let mut earned = 0;
    for _ in 0..18_000 {
        session.step(&[]);
        for event in session.sim.drain_events() {
            if let yr_sim::Event::Unloaded { value, .. } = event {
                earned += value;
            }
        }
        if earned > 0 {
            break;
        }
    }
    assert!(earned > 0, "the deployed refinery earns through its slaves");
    let now = session
        .sim
        .units()
        .iter()
        .find(|u| u.id == smin.0)
        .map(|u| (u.x.raw(), u.y.raw()));
    assert_eq!(now, Some(smin.2), "the Yuri miner vehicle was not sent");
}

#[test]
fn unflagged_built_start_miner_stands_still_and_setup_key_is_unchanged() {
    let Some(directory) = installed() else {
        return;
    };
    let mut on = load(&directory, Country::Russia, true);
    let mut off = load(&directory, Country::Russia, false);
    assert_eq!(on.setup_hash, off.setup_hash);
    assert!(!off.sim.sends_idle_miners());
    assert!(!off.restart_mode().idle_miners);
    assert!(on.restart_mode().idle_miners);
    let (id, start) = computer_miner(&off).expect("a vehicle miner");
    for _ in 0..4500 {
        off.step(&[]);
        on.step(&[]);
        off.sim.drain_events();
        on.sim.drain_events();
    }
    let now = off
        .sim
        .units()
        .iter()
        .find(|u| u.id == id)
        .map(|u| (u.x.raw(), u.y.raw()));
    assert_eq!(now, Some(start));
    let (on_id, _) = computer_miner(&on).expect("a vehicle miner");
    assert_eq!(on_id, id);
}

#[test]
fn a_computer_without_a_defence_plan_still_sends_its_miner() {
    let Some(directory) = installed() else {
        return;
    };
    let mode = SetupMode {
        base_defences: false,
        idle_miners: true,
        ..MatchRules::Current.into()
    };
    let mut session = load_with_mode(&directory, Country::Russia, mode);
    assert!(!session.sim.plans_base_defences());
    assert!(session.sim.sends_idle_miners());
    let (id, _) = computer_miner(&session).expect("a vehicle miner");
    assert!(miner_worked(&mut session, id, 18_000));
}

#[test]
fn an_older_save_keeps_its_bytes_and_its_standing_miner() {
    let Some(directory) = installed() else {
        return;
    };
    let path = std::env::temp_dir().join(format!("openyr-1826-{}.oyrsave", std::process::id()));
    let mut session = load(&directory, Country::Russia, false);
    for _ in 0..60 {
        session.step(&[]);
    }
    let (id, start) = computer_miner(&session).expect("a vehicle miner");
    let saved = crate::snapshot::encode(&session).unwrap();
    assert!(!String::from_utf8_lossy(&saved).contains("idle_miners"));
    std::fs::write(&path, &saved).unwrap();
    let mut loaded = crate::snapshot::load(directory.to_str().unwrap(), "EB1.MMX", &path).unwrap();
    assert!(crate::snapshot::encode(&loaded).unwrap() == saved);
    assert!(!loaded.sim.sends_idle_miners());
    assert!(!loaded.restart_mode().idle_miners);
    for _ in 0..900 {
        session.step(&[]);
        loaded.step(&[]);
    }
    assert_eq!(loaded.sim.state_hash(), session.sim.state_hash());
    let now = loaded
        .sim
        .units()
        .iter()
        .find(|u| u.id == id)
        .map(|u| (u.x.raw(), u.y.raw()));
    assert_eq!(now, Some(start), "the older match plays on as it did");
    std::fs::remove_file(&path).ok();
}

#[test]
#[ignore = "measurement harness, run by hand in a release build"]
fn measure_idle_miners_matrix() {
    use std::time::Instant;
    let Some(directory) = installed() else {
        return;
    };
    for map in ["INVASION.MMX", "EB2.MMX", "EB5.MMX"] {
        for mobile in [false, true] {
            for country in [Country::America, Country::Russia, Country::Yuri] {
                for on in [false, true] {
                    let mode = SetupMode {
                        idle_miners: on,
                        ..MatchRules::Current.into()
                    };
                    let mut config = MatchConfig {
                        mobile_start: mobile,
                        ..MatchConfig::default()
                    };
                    config.players[1].country = country;
                    let mut session = load_with_setup(
                        || AssetFs::open(&directory).map_err(|e| e.to_string()),
                        map,
                        7,
                        StartOptions::default(),
                        config,
                        mode,
                        &|| false,
                    )
                    .unwrap()
                    .session;
                    let tank = session.kinds.iter().position(|k| k == "MTNK").unwrap() as u16;
                    let start_credits = session.sim.credits_of(OWNER_ENEMY);
                    let start_buildings = session
                        .sim
                        .buildings()
                        .iter()
                        .filter(|b| b.owner == OWNER_ENEMY)
                        .count();
                    let mut earned = 0i64;
                    let mut slowest = 0u128;
                    for tick in 0..18_000u64 {
                        let mut cmds = Vec::new();
                        if tick > 0 && tick % 3600 == 0 {
                            if let Some(yard) = session
                                .sim
                                .buildings()
                                .iter()
                                .find(|b| {
                                    b.owner == OWNER_ENEMY && b.role == Role::ConstructionYard
                                })
                                .map(|b| b.centre())
                            {
                                let base = session
                                    .sim
                                    .buildings()
                                    .iter()
                                    .find(|b| {
                                        b.owner == yr_sim::OWNER_PLAYER
                                            && b.role == Role::ConstructionYard
                                    })
                                    .map(|b| b.cell)
                                    .unwrap_or((5, 5));
                                for n in 0..4 {
                                    let id = session.sim.next_id_peek();
                                    let cell = (base.0 + 3 + n as u16, base.1 + 3);
                                    cmds.push(yr_sim::Command::Spawn {
                                        kind: tank,
                                        x: yr_sim::Fix::from_int(i32::from(cell.0))
                                            + yr_sim::Fix::from_raw(128),
                                        y: yr_sim::Fix::from_int(i32::from(cell.1))
                                            + yr_sim::Fix::from_raw(128),
                                        loco: yr_sim::terrain::Loco::Track,
                                        speed: yr_sim::Fix::from_raw(128),
                                        hp: 400,
                                        armor: 0,
                                        weapon: Some(yr_sim::WeaponSpec {
                                            source: None,
                                            damage: 60,
                                            rof_ticks: 30,
                                            range: yr_sim::Fix::from_int(6),
                                            projectile_speed: yr_sim::Fix::ZERO,
                                            verses: [yr_rules::Decimal::ONE; 11],
                                        }),
                                    });
                                    cmds.push(yr_sim::Command::AssignOwner {
                                        id,
                                        owner: yr_sim::OWNER_PLAYER,
                                    });
                                    cmds.push(yr_sim::Command::AttackMove {
                                        id,
                                        x: yard.0,
                                        y: yard.1,
                                    });
                                }
                            }
                        }
                        let began = Instant::now();
                        session.step(&cmds);
                        slowest = slowest.max(began.elapsed().as_micros());
                        for event in session.sim.drain_events() {
                            if let yr_sim::Event::Unloaded { id, value, .. } = event {
                                let owner = session
                                    .sim
                                    .units()
                                    .iter()
                                    .find(|u| u.id == id)
                                    .map(|u| u.owner);
                                if owner == Some(OWNER_ENEMY) {
                                    earned += value;
                                }
                            }
                        }
                    }
                    let buildings = session
                        .sim
                        .buildings()
                        .iter()
                        .filter(|b| b.owner == OWNER_ENEMY)
                        .count();
                    let units = session
                        .sim
                        .units()
                        .iter()
                        .filter(|u| u.owner == OWNER_ENEMY)
                        .count();
                    let yard = session
                        .sim
                        .buildings()
                        .iter()
                        .any(|b| b.owner == OWNER_ENEMY && b.role == Role::ConstructionYard);
                    println!(
                        "MEASURE map={map} mobile={mobile} side={country:?} on={on} earned={earned} credits={} start_credits={start_credits} buildings={buildings} start_buildings={start_buildings} units={units} yard={yard} slowest_us={slowest}",
                        session.sim.credits_of(OWNER_ENEMY)
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "measurement harness, run by hand in a release build"]
fn measure_the_miner_look_on_a_large_map() {
    use std::time::Instant;
    use yr_sim::terrain::{Loco, Overlay};
    // Ore in a walled corner, so every look pays the full scan and a failed
    // search for each miner. Eight miners stand in for eight computers,
    // whose looks are the same work one after another.
    let mut sim = yr_sim::Sim::new(7);
    let mut grid = yr_sim::TerrainGrid::new(0, 0, 200, 200);
    grid.set_resource(199, 199, Overlay::Ore, 40);
    for x in 198..=199u16 {
        for y in 198..=199u16 {
            if (x, y) != (199, 199) {
                grid.set_overlay(x, y, Overlay::Wall);
            }
        }
    }
    sim.set_terrain(grid);
    sim.set_field_timing(vec![5]);
    sim.enable_nearest_refinery();
    sim.set_credits_of(OWNER_ENEMY, 1000);
    sim.step(&[yr_sim::Command::PlaceBuilding {
        kind: 13,
        x: 10,
        y: 10,
        w: 2,
        h: 2,
        hp: 1000,
        armor: 0,
        power: 0,
        owner: OWNER_ENEMY,
        role: Role::Refinery,
    }]);
    for n in 0..8u16 {
        let id = sim.next_id_peek();
        sim.step(&[
            yr_sim::Command::Spawn {
                kind: 0,
                x: yr_sim::Fix::from_int(20 + i32::from(n) * 10),
                y: yr_sim::Fix::from_int(20),
                loco: Loco::Track,
                speed: yr_sim::Fix::from_raw(128),
                hp: 100,
                armor: 0,
                weapon: None,
            },
            yr_sim::Command::AssignOwner {
                id,
                owner: OWNER_ENEMY,
            },
            yr_sim::Command::AssignRole {
                id,
                role: Role::Harvester,
            },
        ]);
    }
    let mut ai = yr_sim::ai::SkirmishAi::new(OWNER_ENEMY, yr_sim::OWNER_PLAYER, Vec::new());
    ai.set_idle_miners(true);
    sim.set_ai(Some(ai));
    let mut worst = 0u128;
    let mut total = 0u128;
    while sim.tick() < 3000 {
        let look = sim.tick().is_multiple_of(150);
        let began = Instant::now();
        sim.step(&[]);
        if look {
            let took = began.elapsed().as_micros();
            total += took;
            worst = worst.max(took);
        }
    }
    println!("MEASURE look unreachable ore, 8 miners, 200x200: total_us={total} worst_us={worst}");
    assert!(sim.units().iter().all(|u| u.bails == 0));
}
