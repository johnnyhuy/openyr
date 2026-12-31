//! Split shots against the installed rules (#1804). Every expected value
//! below was read from the retail `rulesmd.ini` by hand, not copied from
//! what the engine prints.
use std::path::PathBuf;
use yr_rules::Rules;
use yr_sim::combat::WeaponSpec;
use yr_sim::{Command, Event, Fix, Sim, OWNER_ENEMY, OWNER_PLAYER};

fn retail_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(path.is_dir(), "OPENYR_GAMEDIR is not a directory");
        return Some(path);
    }
    let dir =
        PathBuf::from(std::env::var("HOME").ok()?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}

fn load() -> Option<Rules> {
    let dir = retail_directory()?;
    let fs = yr_assets::AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read(n).unwrap()));
    Some(Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI")))
}

#[test]
fn installed_split_values_match_the_hand_read_table() {
    let Some(rules) = load() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // Projectile, split weapon, count: read from rulesmd.ini by hand.
    for (projectile, weapon, count) in [
        ("LargeCometP", "CometFragment", 5),
        ("SuperCometP", "SuperCometFragment", 5),
        ("SuperSmallCometP", "CometFragment", 3),
        ("Electricbounce", "TeslaFragment", 2),
    ] {
        let p = rules.projectiles.get(projectile).unwrap();
        assert_eq!(p.shrapnel_weapon.as_deref(), Some(weapon), "{projectile}");
        assert_eq!(p.shrapnel_count, Some(count), "{projectile}");
    }
    // BlimpBombPE names SuperCometFragment with a count of 8 in the file,
    // but no weapon uses it, so it never reaches the projectile registry.
    let dir = retail_directory().unwrap();
    let fs = yr_assets::AssetFs::open(&dir).unwrap();
    let ini = yr_formats::IniFile::parse(&String::from_utf8_lossy(fs.read("RULESMD.INI").unwrap()));
    let blimp = ini.section("BlimpBombPE").unwrap();
    assert_eq!(blimp.get("ShrapnelWeapon"), Some("SuperCometFragment"));
    assert_eq!(blimp.get("ShrapnelCount"), Some("8"));
    assert!(rules.projectiles.get("BlimpBombPE").is_none());
    // Split weapon damage and range in cells, also read by hand.
    for (weapon, damage, range) in [
        ("CometFragment", 30, 3),
        ("SuperCometFragment", 50, 5),
        ("TeslaFragment", 30, 3),
    ] {
        let spec = WeaponSpec::from_rules(&rules, weapon).unwrap();
        assert_eq!(spec.damage, damage, "{weapon}");
        assert_eq!(spec.range, Fix::from_int(range), "{weapon}");
    }
    // The split weapons are registered even though no techno fires them:
    // the loader follows the chain from the parent projectiles.
    for weapon in ["CometFragment", "SuperCometFragment", "TeslaFragment"] {
        assert!(rules.weapons.get(weapon).unwrap().defined, "{weapon}");
    }
    // The fragment projectiles split no further.
    for projectile in ["SmallCometP", "SmallTeslaP"] {
        assert_eq!(
            rules.projectiles.get(projectile).unwrap().shrapnel_weapon,
            None,
            "{projectile}"
        );
    }
    // TeslaFragment carries a report; the comet fragments do not.
    assert_eq!(
        rules.weapons.get("TeslaFragment").unwrap().report,
        ["TeslaCoilAttack"]
    );
    assert!(rules
        .weapons
        .get("CometFragment")
        .unwrap()
        .report
        .is_empty());
    assert!(rules
        .weapons
        .get("SuperCometFragment")
        .unwrap()
        .report
        .is_empty());
}

#[test]
fn nothing_in_a_new_match_can_drop_blimp_bomb_pe() {
    let Some(rules) = load() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // Both Kirov bomb weapons use BlimpBombP, which names no split weapon,
    // and no registered weapon uses BlimpBombPE at all.
    assert!(rules
        .weapons
        .iter()
        .all(|w| w.projectile.as_deref() != Some("BlimpBombPE")));
    assert_eq!(
        rules.projectiles.get("BlimpBombP").unwrap().shrapnel_weapon,
        None
    );
    for weapon in ["BlimpBomb", "BlimpBombE"] {
        assert_eq!(
            rules.weapons.get(weapon).unwrap().projectile.as_deref(),
            Some("BlimpBombP")
        );
    }
}

#[test]
fn a_retail_prism_hit_splits_and_an_elite_one_splits_twice() {
    let Some(rules) = load() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let kinds: Vec<String> = ["SREF", "E1"].into_iter().map(str::to_string).collect();
    for (weapon, first, second) in [("Comet", 5usize, 0usize), ("SuperComet", 5, 15)] {
        let mut sim = Sim::new(11);
        sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 40, 24));
        sim.configure_split_shots(&kinds, &rules);
        let spec = WeaponSpec::from_rules(&rules, weapon).unwrap();
        let mut commands: Vec<Command> = Vec::new();
        let mut next = sim.next_id_peek();
        let mut spawn = |x: i32, y: i32, owner: u8, weapon: Option<WeaponSpec>| {
            let id = next;
            next += 1;
            commands.push(Command::Spawn {
                kind: 1,
                x: Fix::from_int(x),
                y: Fix::from_int(y),
                loco: yr_sim::terrain::Loco::Track,
                speed: Fix::ZERO,
                hp: 10000,
                armor: 0,
                weapon,
            });
            commands.push(Command::AssignOwner { id, owner });
            id
        };
        let shooter = spawn(5, 10, OWNER_PLAYER, Some(spec));
        let primary = spawn(12, 10, OWNER_ENEMY, None);
        for x in 9..=15 {
            for y in 7..=13 {
                if (x, y) != (12, 10) {
                    spawn(x, y, OWNER_ENEMY, None);
                }
            }
        }
        sim.step(&commands);
        let mut events = sim.drain_events();
        sim.step(&[Command::Attack {
            id: shooter,
            target: primary,
        }]);
        events.extend(sim.drain_events());
        let splits: Vec<i64> = events
            .iter()
            .filter_map(|e| match e {
                Event::SplitImpact {
                    origin: Some(o), ..
                } => Some(o.damage),
                _ => None,
            })
            .collect();
        let (frag_damage, n_first, n_second) = if weapon == "Comet" {
            (30, first, second)
        } else {
            (50, first, second)
        };
        assert_eq!(
            splits.iter().filter(|&&d| d == frag_damage).count(),
            n_first,
            "{weapon} first generation"
        );
        if n_second > 0 {
            assert_eq!(
                splits.iter().filter(|&&d| d == 30).count(),
                n_second,
                "{weapon} second generation"
            );
        }
        assert_eq!(splits.len(), n_first + n_second, "{weapon} total");
    }
    // The elite Tesla bolt splits twice through Electricbounce.
    let mut sim = Sim::new(11);
    sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 40, 24));
    sim.configure_split_shots(&kinds, &rules);
    let bolt = WeaponSpec::from_rules(&rules, "ElectricBoltE").unwrap();
    let mut commands: Vec<Command> = Vec::new();
    let mut next = sim.next_id_peek();
    let mut spawn = |x: i32, y: i32, owner: u8, weapon: Option<WeaponSpec>| {
        let id = next;
        next += 1;
        commands.push(Command::Spawn {
            kind: 1,
            x: Fix::from_int(x),
            y: Fix::from_int(y),
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 10000,
            armor: 0,
            weapon,
        });
        commands.push(Command::AssignOwner { id, owner });
        id
    };
    let shooter = spawn(5, 10, OWNER_PLAYER, Some(bolt));
    let primary = spawn(10, 10, OWNER_ENEMY, None);
    for (x, y) in [(11, 10), (10, 11), (11, 11)] {
        spawn(x, y, OWNER_ENEMY, None);
    }
    sim.step(&commands);
    let mut events = sim.drain_events();
    sim.step(&[Command::Attack {
        id: shooter,
        target: primary,
    }]);
    events.extend(sim.drain_events());
    let splits: Vec<i64> = events
        .iter()
        .filter_map(|e| match e {
            Event::SplitImpact {
                origin: Some(o), ..
            } => Some(o.damage),
            _ => None,
        })
        .collect();
    assert_eq!(splits.len(), 2, "two TeslaFragment shots: {events:?}");
    assert!(
        splits.iter().all(|&d| d == 30),
        "TeslaFragment damage: {splits:?}"
    );
}
