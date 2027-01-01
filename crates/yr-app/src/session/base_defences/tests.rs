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
    // The cannon fires its numbered weapons (#1808). The other two on this list
    // cannot fire yet, so neither they nor their radar are planned or offered.
    let yuri = load(&directory, Country::Yuri, true);
    assert_eq!(planned(&yuri), Some((22, vec!["YAGGUN"])));
    assert!(offers(&yuri, "YAGGUN"));
    for id in ["YAPSYT", "NATBNK", "NAPSIS"] {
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

const RULES: &str = "[BuildingTypes]\n0=Dome\n1=Gun\n2=Coil\n3=Hall\n\
    [Gun]\nPrimary=Round\nAntiArmorValue=9\n[Coil]\nPrimary=Round\nAntiArmorValue=9\n\
    [Hall]\nPrimary=Round\nAntiArmorValue=9\n\
    [Round]\nDamage=20\nROF=15\nRange=6\nSpeed=60\nProjectile=Shell\nWarhead=AP\n[Shell]\nAG=yes\n\
    [AP]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
    [AI]\nAlliedBaseDefenses=Gun,Coil\n[General]\nAlliedBaseDefenseCounts=9,9,9\n";

/// What a computer that starts with nothing to build is offered, by name, and
/// what it plans. The coil needs the dome and the hall is no defence.
fn armed(changes: &str) -> (Vec<String>, Option<Vec<String>>) {
    let rules = Rules::load(
        &IniFile::parse(&format!("{RULES}{changes}")),
        &IniFile::default(),
    );
    let kinds: Vec<String> = ["Dome", "Gun", "Coil", "Hall"].map(str::to_owned).to_vec();
    let mut sim = Sim::new(5);
    sim.configure_target_rules(&kinds, &rules);
    sim.configure_defences(&kinds, &rules);
    let catalog = kinds.iter().map(|id| {
        let factory = match id.as_str() {
            "Gun" | "Coil" => Factory::Defence,
            _ => Factory::Building,
        };
        Buildable {
            id: id.clone(),
            name: id.clone(),
            category: Default::default(),
            factory,
            cost: 100,
            ticks: 60,
            cameo: None,
            prerequisite: if id == "Coil" {
                vec!["Dome".into()]
            } else {
                Vec::new()
            },
            prerequisite_override: Vec::new(),
            product: yr_sim::Product::Building(yr_sim::BuildingSpec {
                w: 1,
                h: 1,
                hp: 100,
                armor: 0,
                power: 0,
                role: yr_sim::Role::Combat,
                adjacent: 2,
                base_normal: false,
                free_unit: None,
                slaves: None,
                water_bound: false,
            }),
        }
    });
    let mut controllers = [SkirmishAi::new(
        yr_sim::OWNER_ENEMY,
        yr_sim::OWNER_PLAYER,
        Vec::new(),
    )];
    let config = MatchConfig::default();
    let catalogs = [catalog.collect()];
    arm(
        &mut sim,
        &mut controllers,
        &catalogs,
        &rules,
        &kinds,
        &config,
    )
    .unwrap();
    let ai = sim.ai().unwrap();
    let name = |kind: u16| kinds[usize::from(kind)].clone();
    (
        ai.offered().map(|(_, kind)| name(kind)).collect(),
        ai.base_plan().map(|plan| plan.kinds().map(name).collect()),
    )
}

#[test]
fn a_computer_is_offered_only_what_its_plan_uses() {
    let offered = |changes: &str, names: &[&str], plan: Option<&[&str]>| {
        let owned = |l: &[&str]| l.iter().map(|&n| n.to_owned()).collect::<Vec<_>>();
        assert_eq!(armed(changes), (owned(names), plan.map(owned)), "{changes}");
    };
    offered("", &["Gun", "Dome", "Coil"], Some(&["Gun", "Coil"]));
    // Rules that ask for no defences.
    for none in [
        "[General]\nAlliedBaseDefenseCounts=9,0,9\n",
        "[General]\nAlliedBaseDefenseCounts=9\n",
        "[Gun]\nAntiArmorValue=0\n[Coil]\nAntiArmorValue=-1\n",
        "[AI]\nAlliedBaseDefenses=Hall\n",
        "[AI]\nAlliedBaseDefenses=\n",
    ] {
        offered(none, &[], None);
    }
    // One that would never be chosen brings nothing it needs.
    offered("[Coil]\nAntiArmorValue=0\n", &["Gun"], Some(&["Gun"]));
    offered(
        "[AI]\nAlliedBaseDefenses=Hall,Gun\n",
        &["Gun"],
        Some(&["Gun"]),
    );
}
