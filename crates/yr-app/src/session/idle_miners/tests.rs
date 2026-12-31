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
