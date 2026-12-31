use super::*;
use crate::{
    match_config::Country,
    session::{load_with_setup, setup, MatchRules, Session, SetupMode, StartOptions},
};
use yr_assets::AssetFs;
use yr_formats::{IniFile, MapFile};

fn installed() -> Option<std::path::PathBuf> {
    let directory = crate::retail_directory();
    if directory.is_dir() {
        return Some(directory);
    }
    eprintln!("skip: retail install not present");
    None
}

fn load(directory: &std::path::Path, country: Country, base_defences: bool) -> Session {
    let mode = SetupMode {
        base_defences,
        ..MatchRules::Current.into()
    };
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

fn planned(session: &Session) -> Option<(u16, Vec<&str>)> {
    let plan = session.sim.ai().unwrap().base_plan()?;
    let name = |kind: u16| session.kinds[usize::from(kind)].as_str();
    Some((plan.count(), plan.kinds().map(name).collect()))
}

#[test]
fn each_side_plans_the_listed_defences_that_can_fire() {
    let Some(directory) = installed() else {
        return;
    };
    let allied = load(&directory, Country::America, true);
    assert_eq!(
        planned(&allied),
        Some((20, vec!["GAPILL", "ATESLA", "NASAM"]))
    );
    let soviet = load(&directory, Country::Russia, true);
    assert_eq!(
        planned(&soviet),
        Some((22, vec!["NALASR", "NABNKR", "TESLA", "NAFLAK"]))
    );
    // A Tesla Coil needs a radar, which this computer never built before.
    let offers = |session: &Session, id: &str| {
        let named = |(_, kind): (_, u16)| session.kinds[usize::from(kind)] == id;
        session.sim.ai().unwrap().offered().any(named)
    };
    assert!(offers(&soviet, "NARADR") && offers(&soviet, "TESLA"));
    // None of the three on this list can fire yet, so none is planned or offered.
    let yuri = load(&directory, Country::Yuri, true);
    assert_eq!(planned(&yuri), None);
    for id in ["YAGGUN", "YAPSYT", "NATBNK", "NAPSIS"] {
        assert!(!offers(&yuri, id), "{id}");
    }
}

#[test]
fn a_plan_leaves_the_setup_key_alone_and_a_restart_keeps_it() {
    let Some(directory) = installed() else {
        return;
    };
    let mut found = Vec::new();
    for current in [false, true] {
        let mut session = load(&directory, Country::Russia, current);
        assert_eq!(planned(&session).is_some(), current);
        for _ in 0..60 {
            session.step(&[]);
        }
        let saved = crate::snapshot::encode(&session).unwrap();
        // The match on screen can be from before or after this change.
        for host in [false, true] {
            let mut restored = load(&directory, Country::Russia, host);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.plans_base_defences(), current);
            assert_eq!(restored.restart_mode().base_defences, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
        found.push((session.setup_hash, session.kinds.clone()));
    }
    assert!(SetupMode::from(MatchRules::Current).base_defences);
    assert_eq!(found[0], found[1]);
}

/// The kinds of match written just before this one, with and without the
/// longer vehicle list and build limits.
#[test]
fn the_newest_older_matches_keep_every_byte_and_no_plan() {
    let Some(directory) = installed() else {
        return;
    };
    let path = std::env::temp_dir().join(format!("openyr-1813-{}.oyrsave", std::process::id()));
    for (roster, build_limits) in [(0, false), (1, false), (1, true)] {
        let mode = SetupMode {
            build_limits,
            base_defences: false,
            ..MatchRules::Current.into()
        };
        let mut config = MatchConfig {
            roster,
            ..MatchConfig::default()
        };
        config.players[1].country = Country::Russia;
        let mut session = load_with_setup(
            || AssetFs::open(&directory).map_err(|e| e.to_string()),
            "EB1.MMX",
            11,
            StartOptions::default(),
            config,
            mode,
            &|| false,
        )
        .unwrap()
        .session;
        for _ in 0..90 {
            session.step(&[]);
        }
        let saved = crate::snapshot::encode(&session).unwrap();
        let text = String::from_utf8_lossy(&saved);
        assert_eq!(text.contains("\"build_limits\""), build_limits);
        assert!(!text.contains("base_plan"));
        std::fs::write(&path, &saved).unwrap();
        let mut loaded = crate::snapshot::load(directory.to_str().unwrap(), "EB1.MMX", &path)
            .unwrap_or_else(|error| panic!("{roster} {build_limits}: {error}"));
        assert!(crate::snapshot::encode(&loaded).unwrap() == saved);
        assert_eq!(loaded.sim.state_hash(), session.sim.state_hash());
        assert_eq!(loaded.restart_mode().build_limits, build_limits);
        assert!(!loaded.restart_mode().base_defences);
        for _ in 0..900 {
            session.step(&[]);
            loaded.step(&[]);
        }
        assert_eq!(loaded.sim.state_hash(), session.sim.state_hash());
        assert_eq!(planned(&loaded), None);
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_map_can_ban_a_defence() {
    let Some(directory) = installed() else {
        return;
    };
    let mut fs = AssetFs::open(&directory).unwrap();
    let map = MapFile::parse(&String::from_utf8_lossy(fs.read("EB1.MMX").unwrap())).unwrap();
    let mut ini = IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    ini.merge_from(&map.ini);
    ini.merge_from(&IniFile::parse(
        "[ATESLA]\nTechLevel=-1\n[NASAM]\nForbiddenHouses=Americans\n",
    ));
    let art = IniFile::parse(&String::from_utf8_lossy(fs.read("ARTMD.INI").unwrap()));
    let rules = Rules::load(&ini, &art);
    let overlays = yr_render::type_list(&ini, "OverlayTypes");
    let session = setup(&mut fs, &map, &rules, &overlays, 7).unwrap();
    assert_eq!(planned(&session), Some((20, vec!["GAPILL"])));
}
