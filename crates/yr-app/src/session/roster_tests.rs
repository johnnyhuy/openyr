//! The longer vehicle list of a new match, and the lists older saves keep (#1814).
use super::*;
use crate::match_config::{CURRENT_ROSTER, ROSTER_VEHICLES};
use crate::snapshot;
use yr_formats::IniFile;

const NO_PACK: &[&str] = &[];

fn catalog(
    fs: &AssetFs,
    rules: &Rules,
    country: Country,
    roster: u8,
    pack: &[&str],
) -> Vec<Buildable> {
    let addon_vehicles = pack.iter().map(|id| id.to_string()).collect();
    let names = crate::localization::SidebarNames::load_with_cancel(fs, &|| false).unwrap();
    let (slots, kinds) = catalog_buildables(
        fs,
        Some(&names),
        rules,
        Some(country.side().buildings()[0]),
        country,
        CatalogExtras {
            addon_vehicles: &addon_vehicles,
            engineers: true,
            roster,
        },
        &|| false,
    )
    .unwrap();
    // Slot numbers are kind numbers.
    assert!(slots
        .iter()
        .zip(&kinds)
        .all(|(slot, kind)| slot.id == *kind));
    slots
}

fn ids(slots: &[Buildable]) -> Vec<&str> {
    slots.iter().map(|slot| slot.id.as_str()).collect()
}

/// Two old vehicles, an engineer, a structure and all seven new vehicles.
fn authored(changes: &str) -> Rules {
    let mut ini = IniFile::parse(
        "[VehicleTypes]\n0=MTNK\n1=YTNK\n2=TNKD\n3=TTNK\n4=MGTK\n5=AMCV\n6=SMCV\n7=PCV\n8=SREF\n9=PACK\n\
         [InfantryTypes]\n0=ENGINEER\n[BuildingTypes]\n0=GAPOWR\n\
         [ENGINEER]\nEngineer=yes\nOwner=Americans,Germans\nTechLevel=1\nCost=500\n\
         [GAPOWR]\nPrerequisite=GACNST\nTechLevel=1\nCost=800\n\
         [MTNK]\nCost=700\n[SREF]\nCost=1200\n\
         [PACK]\nOwner=Americans,Germans\nTechLevel=2\nCost=100\n\
         [YTNK]\nOwner=YuriCountry\nTechLevel=4\nCost=600\n\
         [TNKD]\nOwner=Americans,Germans\nRequiredHouses=Germans\nTechLevel=2\nCost=900\n\
         [TTNK]\nOwner=Russians,Arabs\nRequiredHouses=Russians\nTechLevel=10\nCost=1200\n\
         [MGTK]\nOwner=Americans,Germans\nTechLevel=9\nCost=1000\n\
         [AMCV]\nOwner=Americans,Germans\nTechLevel=10\nCost=3000\n\
         [SMCV]\nOwner=Russians,Arabs\nTechLevel=10\nCost=3000\n\
         [PCV]\nOwner=YuriCountry\nTechLevel=10\nCost=3000\n",
    );
    ini.merge_from(&IniFile::parse(changes));
    Rules::load(&ini, &IniFile::parse("[GAPOWR]\nFoundation=2x2\n"))
}

#[test]
fn the_rules_decide_which_country_gets_each_added_vehicle() {
    let fs = AssetFs::from_files(Vec::new());
    let rules = authored("");
    for (country, added) in [
        (Country::America, vec!["MGTK", "AMCV"]),
        (Country::Germany, vec!["TNKD", "MGTK", "AMCV"]),
        (Country::Russia, vec!["TTNK", "SMCV"]),
        (Country::Iraq, vec!["SMCV"]),
        (Country::Yuri, vec!["YTNK", "PCV"]),
    ] {
        let old = catalog(&fs, &rules, country, 0, &["PACK"]);
        let new = catalog(&fs, &rules, country, CURRENT_ROSTER, &["PACK"]);
        assert!(ids(&old).iter().all(|id| !ROSTER_VEHICLES.contains(id)));
        // Every earlier slot, add-on vehicle and engineer stays in its place.
        assert_eq!(ids(&new)[..old.len()], ids(&old), "{country:?}");
        assert_eq!(ids(&new)[old.len()..], added, "{country:?}");
        assert!(new[old.len()..].iter().all(
            |slot| slot.factory == Factory::Vehicle && slot.category == BuildCategory::Vehicles
        ));
    }
    // An older list is the same list, not only the same names.
    let text = |roster| {
        let slots = catalog(&fs, &rules, Country::Germany, roster, &["PACK"]);
        serde_json::to_string(&slots[..5]).unwrap()
    };
    assert_eq!(text(0), text(CURRENT_ROSTER));
}

#[test]
fn changed_rules_can_withdraw_an_added_vehicle() {
    let fs = AssetFs::from_files(Vec::new());
    let offers = |changes: &str| {
        let slots = catalog(
            &fs,
            &authored(changes),
            Country::Germany,
            CURRENT_ROSTER,
            NO_PACK,
        );
        slots.iter().any(|slot| slot.id == "TNKD")
    };
    assert!(offers(""));
    for change in [
        "TechLevel=11",
        "TechLevel=-1",
        "Owner=Americans",
        "RequiredHouses=Americans",
        "ForbiddenHouses=Germans",
        "Cost=-1",
    ] {
        assert!(!offers(&format!("[TNKD]\n{change}\n")), "{change}");
    }
}

#[test]
fn a_pack_that_adds_the_same_vehicle_offers_it_once_in_its_own_slot() {
    let fs = AssetFs::from_files(Vec::new());
    let rules = authored("");
    let pack = ["MGTK", "TNKD"];
    let old = catalog(&fs, &rules, Country::Germany, 0, &pack);
    let new = catalog(&fs, &rules, Country::Germany, CURRENT_ROSTER, &pack);
    assert_eq!(ids(&new)[..old.len()], ids(&old));
    assert_eq!(ids(&new)[old.len()..], ["AMCV"]);
    for id in pack {
        assert_eq!(ids(&new).iter().filter(|slot| **slot == id).count(), 1);
    }
}

fn installed() -> Option<std::path::PathBuf> {
    let directory = crate::retail_directory();
    if !directory.is_dir() {
        eprintln!("skip: retail install not present");
        return None;
    }
    Some(directory)
}

#[test]
fn installed_rules_offer_the_seven_vehicles_with_icons_and_reachable_prerequisites() {
    let Some(directory) = installed() else { return };
    let fs = AssetFs::open(&directory).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    for country in Country::ALL {
        let old = catalog(&fs, &rules, country, 0, NO_PACK);
        let new = catalog(&fs, &rules, country, CURRENT_ROSTER, NO_PACK);
        let expected: &[(&str, &str, i64, &[&str])] = match country {
            Country::Germany => &[
                ("TNKD", "Tank Destroyer", 900, &["GAWEAP", "RADAR"]),
                ("MGTK", "Mirage Tank", 1000, &["GAWEAP", "GATECH"]),
                (
                    "AMCV",
                    "Allied Construction Vehicle",
                    3000,
                    &["GAWEAP", "GADEPT"],
                ),
            ],
            Country::Russia => &[
                ("TTNK", "Tesla Tank", 1200, &["NAWEAP", "NARADR"]),
                (
                    "SMCV",
                    "Soviet Construction Vehicle",
                    3000,
                    &["NAWEAP", "NADEPT"],
                ),
            ],
            Country::Yuri => &[
                ("YTNK", "Gattling Tank", 600, &["YAWEAP"]),
                ("PCV", "Yuri MCV", 3000, &["YAWEAP", "YAGRND"]),
            ],
            _ if country.side() == Side::Allied => &[
                ("MGTK", "Mirage Tank", 1000, &["GAWEAP", "GATECH"]),
                (
                    "AMCV",
                    "Allied Construction Vehicle",
                    3000,
                    &["GAWEAP", "GADEPT"],
                ),
            ],
            _ => &[(
                "SMCV",
                "Soviet Construction Vehicle",
                3000,
                &["NAWEAP", "NADEPT"],
            )],
        };
        assert_eq!(ids(&new)[..old.len()], ids(&old), "{country:?}");
        assert_eq!(new.len(), old.len() + expected.len(), "{country:?}");
        for (slot, (id, name, cost, needs)) in new[old.len()..].iter().zip(expected) {
            assert_eq!((slot.id.as_str(), slot.cost), (*id, *cost), "{country:?}");
            assert_eq!(slot.name, *name, "{id}");
            assert_eq!(slot.prerequisite, *needs);
            let (w, h, _) = slot.cameo.as_ref().expect("an icon");
            assert_eq!((*w, *h), (60, 48), "{id}");
            // Each requirement is something this country can build.
            for token in &slot.prerequisite {
                let from = first_catalog_id(&rules, &new, token)
                    .unwrap_or_else(|| panic!("{country:?} cannot build {token} for {id}"));
                assert!(new.iter().any(|slot| slot.id == from));
            }
        }
    }
}

/// One of the setups that `load` can rebuild for a save.
#[derive(Clone, Copy)]
struct Older {
    layout: opening::Layout,
    legacy_terrain: bool,
    match_rules: MatchRules,
    engineer_slots: bool,
    pack: bool,
}

/// Every setup that `load` tries, newest first.
fn older_setups(pack: bool) -> Vec<Older> {
    use opening::Layout::*;
    let shared = |layout, legacy_terrain| Older {
        layout,
        legacy_terrain,
        match_rules: MatchRules::Current,
        engineer_slots: true,
        pack,
    };
    let mut setups = vec![
        shared(Varied { scatter: true }, false),
        shared(Varied { scatter: false }, false),
        shared(Field, false),
        shared(Grouped, false),
        shared(Separate, false),
        shared(Separate, true),
    ];
    for (match_rules, engineer_slots) in [
        (MatchRules::Current, true),
        (MatchRules::Current, false),
        (MatchRules::InstantTurns, false),
        (MatchRules::SplitMix, false),
    ] {
        for pack in [true, false].into_iter().filter(|p| pack || !p) {
            setups.push(Older {
                match_rules,
                engineer_slots,
                pack,
                ..shared(LegacyYard, true)
            });
        }
    }
    setups
}

/// The parsed inputs of a match, shared by every setup of one test.
struct Inputs {
    fs: AssetFs,
    map: MapFile,
    rules_ini: IniFile,
    art_ini: IniFile,
    rules: Rules,
    overlay_types: Vec<String>,
}

impl Inputs {
    fn open(directory: &std::path::Path, map: &str) -> Self {
        let fs = AssetFs::open(directory).unwrap();
        let map = MapFile::parse(&String::from_utf8_lossy(fs.read(map).unwrap())).unwrap();
        let mut rules_ini = fs.read_ini("RULESMD.INI").unwrap();
        rules_ini.merge_from(&map.ini);
        let art_ini = fs.read_ini("ARTMD.INI").unwrap();
        Self {
            rules: Rules::load(&rules_ini, &art_ini),
            overlay_types: yr_render::type_list(&rules_ini, "OverlayTypes"),
            fs,
            map,
            rules_ini,
            art_ini,
        }
    }
}

fn build(inputs: &mut Inputs, config: &MatchConfig, older: Older) -> Session {
    let Inputs {
        fs,
        map,
        rules_ini,
        art_ini,
        rules,
        overlay_types,
    } = inputs;
    let addon_vehicles = fs
        .addon_ini_patch("RULESMD.INI")
        .filter(|_| older.pack)
        .map_or_else(HashSet::new, |patch| addon_vehicle_ids(patch, &map.ini));
    setup_profile(
        fs,
        map,
        rules,
        overlay_types,
        MatchSetup {
            seed: 42,
            match_rules: older.match_rules,
            measured_steering: true,
            crushing: true,
            nearest_refinery: true,
            explosions: true,
            veterancy: true,
            rank_bonuses: true,
            elite_weapons: true,
            elite_missiles: true,
            charge_turrets: true,
            gattlings: true,
            defence_gattlings: true,
            defence_turns: true,
            vehicle_aim: true,
            build_limits: false,
            split_shots: false,
            base_defences: false,
            idle_miners: false,
            stuck_structures: false,
            prism_support: false,
            tesla_charge: false,
            reachable_ore: false,
            defence_wind_up: false,
            force_shield: true,
            walk_out: true,
            roll_out: true,
            legacy_auto_starts: false,
            layout: older.layout,
            legacy_terrain: older.legacy_terrain,
            shared_forces: true,
            engineer_slots: older.engineer_slots,
            config,
            addon_vehicles: &addon_vehicles,
            rules_ini: Some(rules_ini),
            art_ini,
        },
        &|| false,
    )
    .unwrap()
}

const MAP: &str = "XMP29U2.MAP";

/// The saves an older build could write for one install, opponent count and
/// kind of base. Each part is its own test, so they can run side by side.
fn check_older_saves(pack: bool, computers: usize, mobile_start: bool) {
    let Some(mut directory) = installed() else {
        return;
    };
    let name = format!("{pack}-{computers}-{mobile_start}");
    let install = pack.then(|| PackInstall::new(&format!("roster-{name}"), &directory));
    if let Some(install) = &install {
        directory.clone_from(&install.0);
    }
    let map = if computers == 2 { "XMP26S6.MAP" } else { MAP };
    let path = std::env::temp_dir().join(format!("openyr-{name}-{}.oyrsave", std::process::id()));
    let mut inputs = Inputs::open(&directory, map);
    let mut keys = HashSet::new();
    for (index, older) in older_setups(pack).into_iter().enumerate() {
        // A prebuilt base has no starting layout to vary.
        if !mobile_start && (1..5).contains(&index) {
            continue;
        }
        let mut config = if computers == 2 {
            MatchConfig::free_for_all()
        } else {
            MatchConfig::default()
        };
        config.roster = 0;
        config.mobile_start = mobile_start;
        config.players[0].country = Country::Germany;
        let mut session = build(&mut inputs, &config, older);
        keys.insert(session.setup_hash);
        session.start_options = StartOptions::default();
        session.match_config = config;
        session.source_map = Some(map.to_owned());
        session.step(&[]);
        session.step(&[]);
        let saved = snapshot::encode(&session).unwrap();
        assert!(!String::from_utf8_lossy(&saved).contains("\"roster\""));
        std::fs::write(&path, &saved).unwrap();
        let loaded = snapshot::load(directory.to_str().unwrap(), map, &path)
            .unwrap_or_else(|error| panic!("setup {index}: {error}"));
        assert_eq!(loaded.setup_hash, session.setup_hash, "setup {index}");
        assert_eq!(loaded.kinds, session.kinds, "setup {index}");
        assert!(!ids(&loaded.buildables).contains(&"MGTK"), "setup {index}");
        // Loading a save from before transports gives it their rules.
        session
            .sim
            .restore_transports(loaded.transport_rules.as_ref());
        assert!(
            snapshot::encode(&loaded).unwrap() == snapshot::encode(&session).unwrap(),
            "setup {index}"
        );
    }
    std::fs::remove_file(&path).unwrap();
    println!("{} different setup keys", keys.len());
    // Different setups, so a save needs its own candidate.
    let least = [[4, 6], [3, 4]][usize::from(!mobile_start)][usize::from(pack)];
    assert!(keys.len() >= least, "{}", keys.len());
}

mod older_saves_keep_their_list {
    use super::check_older_saves;

    #[test]
    fn an_older_mobile_match() {
        check_older_saves(false, 1, true);
    }
    #[test]
    fn an_older_prebuilt_match() {
        check_older_saves(false, 1, false);
    }
    #[test]
    fn an_older_mobile_with_two_computers() {
        check_older_saves(false, 2, true);
    }
    #[test]
    fn an_older_prebuilt_with_two_computers() {
        check_older_saves(false, 2, false);
    }
    #[test]
    fn an_older_mobile_with_an_addon() {
        check_older_saves(true, 1, true);
    }
    #[test]
    fn an_older_prebuilt_with_an_addon() {
        check_older_saves(true, 1, false);
    }
    #[test]
    fn an_older_mobile_with_an_addon_and_two_computers() {
        check_older_saves(true, 2, true);
    }
    #[test]
    fn an_older_prebuilt_with_an_addon_and_two_computers() {
        check_older_saves(true, 2, false);
    }
}

/// The installed archives and maps with one authored add-on vehicle.
struct PackInstall(std::path::PathBuf);

impl PackInstall {
    fn new(name: &str, installed: &std::path::Path) -> Self {
        let root = std::env::temp_dir().join(format!("openyr-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        for entry in installed.read_dir().unwrap() {
            let source = entry.unwrap().path();
            let kind = source.extension().unwrap_or_default();
            if ["mix", "map", "mmx", "yro"]
                .iter()
                .any(|e| kind.eq_ignore_ascii_case(e))
            {
                let target = root.join(source.file_name().unwrap());
                std::fs::hard_link(source.canonicalize().unwrap(), &target)
                    .or_else(|_| std::fs::copy(&source, &target).map(|_| ()))
                    .unwrap();
            }
        }
        let addon = root.join("addons/authored");
        std::fs::create_dir_all(&addon).unwrap();
        std::fs::write(
            addon.join("rulesmd.ini"),
            "[VehicleTypes]\n9901=OYRPC\n[OYRPC]\nName=Authored\nStrength=450\nCost=400\n\
             Speed=7\nSight=8\nArmor=light\nOwner=Germans,Russians,Americans\nTechLevel=2\n\
             Prerequisite=GAWEAP\n",
        )
        .unwrap();
        std::fs::write(addon.join("artmd.ini"), "[OYRPC]\nVoxel=no\n").unwrap();
        Self(root)
    }
}

impl Drop for PackInstall {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_new_match_has_the_addon_vehicle_and_the_longer_list() {
    let Some(directory) = installed() else { return };
    let install = PackInstall::new("roster-pack-new", &directory);
    let mut config = MatchConfig::default();
    config.players[0].country = Country::Germany;
    let root = install.0.to_str().unwrap();
    let new = load_with_config(root, MAP, 42, Default::default(), config).unwrap();
    let ids = ids(&new.buildables);
    assert_eq!(ids.iter().filter(|id| **id == "OYRPC").count(), 1);
    assert_eq!(ids[ids.len() - 3..], ["TNKD", "MGTK", "AMCV"]);
}

#[test]
fn a_new_match_keeps_the_longer_list_through_saves_and_restarts() {
    let Some(directory) = installed() else { return };
    let root = directory.to_str().unwrap();
    let path =
        std::env::temp_dir().join(format!("openyr-roster-new-{}.oyrsave", std::process::id()));
    for (roster, mobile_start) in [(0, true), (CURRENT_ROSTER, true), (CURRENT_ROSTER, false)] {
        let mut config = MatchConfig {
            roster,
            mobile_start,
            ..Default::default()
        };
        config.players[0].country = Country::Yuri;
        let start = load_with_config(root, MAP, 7, Default::default(), config).unwrap();
        let offered = roster == CURRENT_ROSTER;
        assert_eq!(ids(&start.buildables).contains(&"YTNK"), offered);
        snapshot::save(&start, &path).unwrap();
        let loaded = snapshot::load(root, MAP, &path).unwrap();
        assert_eq!(
            snapshot::encode(&loaded).unwrap(),
            snapshot::encode(&start).unwrap()
        );
        // The pause menu restarts with the settings and mode of the session.
        let again = load_with_map_and_rules(
            root,
            MAP,
            loaded.seed(),
            loaded.start_options,
            loaded.match_config.clone(),
            loaded.restart_mode(),
            &|| false,
        )
        .unwrap()
        .session;
        assert_eq!(again.match_config.roster, roster);
        assert_eq!(ids(&again.buildables), ids(&start.buildables));
        assert_eq!(again.setup_hash, start.setup_hash);
    }
    std::fs::remove_file(&path).unwrap();
}

/// Slot of `id` in the player's list.
fn slot(session: &Session, id: &str) -> usize {
    (session.buildables.iter().position(|b| b.id == id)).unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn each_missing_building_closes_the_slot_and_each_present_one_opens_it() {
    let Some(directory) = installed() else { return };
    let root = directory.to_str().unwrap();
    for (country, id, needs) in [
        (Country::Germany, "TNKD", "AMRADR"),
        (Country::Germany, "TNKD", "GAAIRC"),
        (Country::Germany, "MGTK", "GATECH"),
        (Country::Germany, "AMCV", "GADEPT"),
        (Country::Russia, "TTNK", "NARADR"),
        (Country::Russia, "SMCV", "NADEPT"),
        (Country::Yuri, "PCV", "YAGRND"),
        (Country::Yuri, "YTNK", "YAWEAP"),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let mut s = load_with_config(root, MAP, 42, Default::default(), config).unwrap();
        s.sim.set_ai(None);
        s.sim.set_credits(100_000);
        let slot = slot(&s, id);
        let owned = |s: &Session, id: &str| {
            s.sim
                .buildings()
                .iter()
                .find(|b| b.owner == PLAYER && s.kinds[usize::from(b.kind)] == id)
                .map(|b| b.id)
        };
        if needs != "YAWEAP" {
            // Only one name of the radar group exists for some countries.
            assert!(!s.prerequisites_met(slot), "{id} without {needs}");
            assert!(s.produce(slot).is_none());
            let kind = intern(&mut s.kinds, needs);
            s.step(&[Command::PlaceBuilding {
                kind,
                x: 1,
                y: 1,
                w: 1,
                h: 1,
                hp: 500,
                armor: 0,
                power: 0,
                owner: PLAYER,
                role: Role::Combat,
            }]);
        }
        assert!(s.prerequisites_met(slot), "{id} with {needs}");
        assert!(s.slot_available(slot) && s.produce(slot).is_some());
        let present = owned(&s, needs).unwrap();
        s.step(&[Command::Destroy { id: present }]);
        assert!(!s.prerequisites_met(slot), "{id} after losing {needs}");
        assert!(s.produce(slot).is_none());
    }
}

#[test]
fn the_computer_offers_the_same_builds_with_either_list() {
    let Some(directory) = installed() else { return };
    let root = directory.to_str().unwrap();
    for country in [Country::Germany, Country::Russia, Country::Yuri] {
        let builds = |roster| {
            let mut config = MatchConfig {
                roster,
                ..Default::default()
            };
            config.players[1].country = country;
            let s = load_with_config(root, MAP, 42, Default::default(), config).unwrap();
            (s.sim.ai().unwrap().offered())
                .map(|(_, kind)| s.kinds[usize::from(kind)].clone())
                .collect::<Vec<_>>()
        };
        let old = builds(0);
        assert!(old.contains(&country.side().force()[2].to_string()));
        assert_eq!(builds(CURRENT_ROSTER), old, "{country:?}");
    }
}
