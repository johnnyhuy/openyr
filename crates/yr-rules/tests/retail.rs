//! Load the retail rules through the VFS and check known answers. Skips when
//! the retail install is absent.

use std::path::PathBuf;
use yr_assets::AssetFs;
use yr_formats::IniFile;
use yr_rules::{Armor, Decimal, Rules, Severity, SoundData, TechnoKind};

/// Retail install from the configured directory, or the local home copy.
/// An explicit path must never turn a missing install into a pass.
fn retail_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let dir =
        PathBuf::from(std::env::var("HOME").ok()?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}

fn retail() -> Option<Rules> {
    let dir = retail_directory()?;
    let fs = AssetFs::open(&dir).expect("install opens");
    let ini = |n: &str| IniFile::parse(&String::from_utf8_lossy(fs.read(n).expect(n)));
    Some(Rules::load(&ini("RULESMD.INI"), &ini("ARTMD.INI")))
}

fn retail_sound() -> Option<SoundData> {
    let dir = retail_directory()?;
    let fs = AssetFs::open(&dir).expect("install opens");
    let ini = IniFile::parse(&String::from_utf8_lossy(
        fs.read("SOUNDMD.INI").expect("SOUNDMD.INI"),
    ));
    Some(SoundData::load(&ini))
}

fn retail_ai() -> Option<yr_rules::AiData> {
    let dir = retail_directory()?;
    let fs = AssetFs::open(&dir).expect("install opens");
    let ini = IniFile::parse(&String::from_utf8_lossy(
        fs.read("AIMD.INI").expect("AIMD.INI"),
    ));
    Some(yr_rules::AiData::load(&ini))
}

#[test]
fn registries_match_type_lists() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    assert_eq!(r.infantry.len(), 65);
    assert_eq!(r.vehicles.len(), 80);
    assert_eq!(r.aircraft.len(), 12);
    // 403 list entries; NAPSYA is listed twice.
    assert_eq!(r.buildings.len(), 402);
    assert!(r
        .issues
        .iter()
        .any(|i| i.message.contains("NAPSYA listed twice")));
    // Every referenced weapon, warhead and projectile has a section, and
    // every armor value parses (retail mixes `plate` and `Plate`).
    let warnings: Vec<_> = r
        .issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .collect();
    assert!(warnings.is_empty(), "{warnings:#?}");
}

#[test]
fn elite_slots_resolve_the_installed_weapon_and_projectile_chains() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let mut numbered = 0;
    let mut occupied = 0;
    for t in rules.technos() {
        let section = ini.section(&t.id);
        let read = |key: &str| section.and_then(|s| s.get(key));
        assert_eq!(t.elite_occupy_weapon.as_deref(), read("EliteOccupyWeapon"));
        for i in 0..64 {
            assert_eq!(
                t.elite_weapons.get(&i).map(String::as_str),
                read(&format!("EliteWeapon{}", i + 1)),
                "{} slot {}",
                t.id,
                i + 1
            );
        }
        numbered += t.elite_weapons.len();
        occupied += usize::from(t.elite_occupy_weapon.is_some());
        let ids = t.all_weapons();
        for id in t.elite_weapons.values().chain(&t.elite_occupy_weapon) {
            assert_eq!(ids.iter().filter(|w| w.eq_ignore_ascii_case(id)).count(), 1);
            let weapon = rules.weapons.get(id).unwrap();
            assert!(weapon.defined);
            let projectile = weapon.projectile.as_deref().unwrap();
            let warhead = weapon.warhead.as_deref().unwrap();
            assert!(rules.projectiles.get(projectile).unwrap().defined);
            assert!(rules.warheads.get(warhead).unwrap().defined);
        }
    }
    assert_eq!((numbered, occupied), (30, 3));
    assert_eq!((rules.weapons.len(), rules.projectiles.len()), (204, 39));
    let fv = rules.techno("FV").unwrap();
    assert_eq!(fv.elite_weapons.len(), 17);
    assert_eq!(fv.weapons[&0], "HoverMissile");
    assert_eq!(fv.elite_weapons[&0], "HoverMissileE");
    assert_eq!(fv.elite_weapons[&16], fv.weapons[&16]);
    let beam = rules.weapons.get("SuperComet").unwrap();
    assert_eq!(beam.projectile.as_deref(), Some("SuperCometP"));
}

#[test]
fn installed_elite_missiles_match_the_values_read_by_hand() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let dec = |text: &str| Decimal::parse(text).unwrap();
    for (weapon, damage, elite_damage, warhead, elite_warhead) in [
        ("V3Launcher", 200, 400, "V3WH", "V3EWH"),
        ("DredLauncher", 300, 600, "DMISLWH", "DMISLEWH"),
        ("CruiseLauncher", 200, 250, "CMISLWH", "CMISLEWH"),
    ] {
        let w = rules.weapons.get(weapon).unwrap();
        let m = w.missile.as_ref().unwrap();
        assert_eq!((m.damage, m.elite_damage), (damage, Some(elite_damage)));
        assert_eq!(m.warhead, warhead);
        assert_eq!(m.elite_warhead.as_deref(), Some(elite_warhead));
        assert_eq!(w.damage_for(false), Some(damage));
        assert_eq!(w.damage_for(true), Some(elite_damage));
        assert_eq!(w.impact_warhead_for(false), Some(warhead));
        assert_eq!(w.impact_warhead_for(true), Some(elite_warhead));
        assert!(w.has_elite_missile());
        assert_ne!(w.source_id_for(false), w.source_id_for(true));
        assert!(rules.warheads.get(elite_warhead).unwrap().defined);
    }
    for (name, spread, edge) in [
        ("V3WH", "1", ".25"),
        ("V3EWH", "2", ".5"),
        ("DMISLWH", "1.5", ".25"),
        ("DMISLEWH", "3", ".5"),
        ("CMISLWH", "1.5", ".25"),
        ("CMISLEWH", "3", ".5"),
    ] {
        let wh = rules.warheads.get(name).unwrap();
        assert_eq!(wh.cell_spread, Some(dec(spread)), "{name}");
        assert_eq!(wh.percent_at_max, Some(dec(edge)), "{name}");
        assert_eq!(
            ini.section(name).unwrap().get_bool("Rocker"),
            Some(wh.id == "V3WH" || wh.id == "V3EWH")
        );
        assert_eq!(
            ini.section(name).unwrap().get("AnimList"),
            Some(if wh.id.ends_with("EWH") {
                "MININUKE"
            } else {
                "XGRYSML1,XGRYSML2,EXPLOSML,XGRYMED1,XGRYMED2,EXPLOMED,EXPLOLRG,TWLT070"
            }),
            "{name}"
        );
    }
    let v3 = rules.warheads.get("V3WH").unwrap();
    let v3e = rules.warheads.get("V3EWH").unwrap();
    assert_eq!(v3.verse(Armor::ALL[3]), dec("90%"));
    assert_eq!(v3e.verse(Armor::ALL[3]), dec("80%"));
    assert_eq!(v3.verse(Armor::ALL[7]), dec("100%"));
    assert_eq!(v3e.verse(Armor::ALL[7]), dec("75%"));
    assert_eq!(v3.verse(Armor::ALL[0]), dec("100%"));
    assert_eq!(v3e.verse(Armor::ALL[0]), dec("100%"));
}

#[test]
fn prism_tank_reads_its_charge_turret_values() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let sref = r.techno("SREF").unwrap();
    assert_eq!(sref.primary, None);
    assert!(sref.is_charge_turret);
    assert_eq!(sref.normal_weapon(), Some("Comet"));
    assert_eq!(sref.weapons[&0], "Comet");
    assert_eq!(sref.elite_weapons[&0], "SuperComet");
    let comet = r.weapons.get("Comet").unwrap();
    assert_eq!(
        (
            comet.damage,
            comet.rof,
            comet.range,
            comet.minimum_range,
            comet.projectile.as_deref(),
            comet.warhead.as_deref(),
            comet.report.as_slice(),
            comet.is_laser,
        ),
        (
            Some(100),
            Some(100),
            Some(Decimal::from_int(10)),
            None,
            Some("LargeCometP"),
            Some("CometWH"),
            &["PrismTankAttack".to_string()][..],
            Some(true),
        )
    );
    let elite = r.weapons.get("SuperComet").unwrap();
    assert_eq!(
        (
            elite.damage,
            elite.rof,
            elite.range,
            elite.minimum_range,
            elite.projectile.as_deref(),
            elite.warhead.as_deref(),
            elite.report.as_slice(),
        ),
        (
            Some(150),
            Some(100),
            Some(Decimal::from_int(10)),
            None,
            Some("SuperCometP"),
            Some("CometWH"),
            &["PrismTankAttack".to_string()][..],
        )
    );
    // CometWH has no spread, so the shot hurts only the target, and neither
    // weapon has a minimum range. Both projectiles are invisible lasers whose split
    // shrapnel files are not read yet.
    let wh = r.warheads.get("CometWH").unwrap();
    assert_eq!(wh.cell_spread, None);
    assert_eq!(wh.percent_at_max, None);
    for projectile in ["LargeCometP", "SuperCometP"] {
        let p = r.projectiles.get(projectile).unwrap();
        assert_eq!(p.inviso, Some(true));
        assert_eq!(p.image, None, "Image=none");
    }
}

#[test]
fn rhino_tank_known_answers() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let t = r.techno("HTNK").unwrap();
    assert_eq!(t.kind, TechnoKind::Vehicle);
    assert_eq!(
        (t.strength, t.armor, t.cost),
        (Some(400), Some(Armor::Heavy), Some(900))
    );
    assert_eq!(t.primary.as_deref(), Some("120mm"));
    assert!(t.art.as_ref().unwrap().voxel);
    let w = r.weapons.get("120mm").unwrap();
    assert_eq!((w.damage, w.rof), (Some(90), Some(65)));
    assert_eq!(w.range, Decimal::parse("5.75"));
    let ap = r.warheads.get("AP").unwrap();
    assert_eq!(ap.verse(Armor::Heavy).mul_int(90), 90);
}

#[test]
fn mirage_header_comment_does_not_corrupt_lunarwh() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // `[MirageWH]\t// Supposed to be a heat ray.` must open its own section.
    let mirage = r.warheads.get("MirageWH").unwrap();
    assert!(mirage.defined);
    assert_eq!(mirage.verse(Armor::Wood), Decimal::parse("30%").unwrap());
    let lunar = r.warheads.get("LUNARWH").unwrap();
    assert_eq!(lunar.verse(Armor::Plate), Decimal::ONE);
    assert_eq!(lunar.verse(Armor::Wood), Decimal::ONE);
}

#[test]
fn globals_houses_and_skirmish_defaults() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    // [General] BuildSpeed=.7 (minutes per 1000 credits), exact decimal.
    assert_eq!(rules.globals.build_speed.map(|d| d.units()), Some(700_000));
    assert_eq!(
        rules.globals.refund_percent.map(|d| d.units()),
        Some(500_000),
        "RefundPercent=50%"
    );
    assert_eq!(rules.globals.atom_damage, Some(1000));
    // [General] AISafeDistance=20, the gather ring for script action 53.
    assert_eq!(rules.globals.ai_safe_distance, Some(20));
    assert_eq!(rules.globals.bridge_strength, Some(1500));
    assert_eq!(rules.globals.tiberium_grows, Some(true));
    assert_eq!(rules.skirmish.money, Some(10_000));
    assert_eq!(rules.skirmish.unit_count, Some(10));
    // [Sides]: 5 Allied + 4 Soviet + Yuri + Neutral + Special.
    assert_eq!(rules.houses.len(), 12);
    let usa = rules.houses.get("Americans").expect("Americans house");
    assert_eq!(usa.side, "GDI");
    assert_eq!(usa.color.as_deref(), Some("Gold"));
    assert_eq!(usa.color_hsv, Some((43, 239, 255)));
    assert_eq!(
        rules.houses.get("YuriCountry").map(|h| h.side.as_str()),
        Some("ThirdSide")
    );
    assert_eq!(
        rules.houses.get("Neutral").map(|h| h.side.as_str()),
        Some("Civilian")
    );
}

#[test]
fn superweapons_match_retail() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // The 12 active [SuperWeaponTypes]; the IonCannonSpecial section is
    // retail legacy (commented out of the list, granted by nothing).
    let ids: Vec<&str> = r.superweapons.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "NukeSpecial",
            "IronCurtainSpecial",
            "LightningStormSpecial",
            "ChronoSphereSpecial",
            "ChronoWarpSpecial",
            "ParaDropSpecial",
            "AmericanParaDropSpecial",
            "PsychicDominatorSpecial",
            "SpyPlaneSpecial",
            "GeneticConverterSpecial",
            "ForceShieldSpecial",
            "PsychicRevealSpecial"
        ]
    );
    assert!(r.superweapons.iter().all(|s| s.defined));
    assert!(r.superweapons.get("IonCannonSpecial").is_none());
    let nuke = r.superweapons.get("NukeSpecial").unwrap();
    assert_eq!(nuke.kind.as_deref(), Some("MultiMissile"));
    assert_eq!(nuke.weapon_type.as_deref(), Some("NukeCarrier"));
    assert_eq!(nuke.recharge_time.map(|d| d.units()), Some(10_000_000));
    assert_eq!(nuke.ai_defend_against, Some(true));
    assert_eq!(nuke.range.map(|d| d.to_leptons()), Some(1792));
    let warp = r.superweapons.get("ChronoWarpSpecial").unwrap();
    // Retail writes `PreDependent=ChronoSphere`, which names no registered
    // superweapon (the sphere itself is ChronoSphereSpecial). Kept verbatim.
    assert_eq!(warp.pre_dependent.as_deref(), Some("ChronoSphere"));
    assert_eq!(warp.is_powered, Some(false));
    let shield = r.superweapons.get("ForceShieldSpecial").unwrap();
    assert_eq!(shield.special_sound.as_deref(), Some("ForceShieldFading"));
    assert_eq!(shield.start_sound.as_deref(), Some("ForceShieldStarting"));
    assert_eq!(shield.flash_sidebar_tab_frames, Some(120));
    assert_eq!(
        r.globals.force_shield_invoke_anim.as_deref(),
        Some("FORCSHLD")
    );
    assert_eq!(r.globals.force_shield_play_fade_sound_time, Some(75));
    assert_eq!(r.globals.force_shield_color, Some(6));
    assert_eq!(r.force_shield_color_add(), Some([0, 0, 24]));
    // Building grants resolve to the same registry entries.
    assert_eq!(
        r.techno("NAMISL").unwrap().super_weapon.as_deref(),
        Some("NukeSpecial")
    );
    assert_eq!(
        r.techno("GACSPH").unwrap().super_weapon.as_deref(),
        Some("ChronoSphereSpecial")
    );
    assert_eq!(
        r.techno("GADUMY").unwrap().super_weapon.as_deref(),
        Some("ChronoWarpSpecial")
    );
}

#[test]
fn sound_data_matches_retail() {
    let Some(s) = retail_sound() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // 818 unique [SoundList] names (KirovVoiceDie is listed twice) plus
    // the unlisted [GuardianGiUnDeploy] section.
    assert_eq!(s.events.len(), 819);
    assert!(s.events.iter().all(|e| e.defined));
    assert!(s
        .issues
        .iter()
        .any(|i| i.section == "SoundList" && i.message.contains("KirovVoiceDie listed twice")));
    assert!(s.issues.iter().all(|i| i.severity == Severity::Note));
    let gi = s.events.get("GISelect").unwrap();
    assert_eq!(
        gi.sounds,
        ["$igisea", "$igiseb", "$igisec", "$igised", "$igisee", "$igisef"]
    );
    assert_eq!(gi.control, ["random"]);
    assert_eq!(gi.volume, Some(85));
    assert_eq!(s.defaults.volume, Some(80));
    assert_eq!(s.defaults.limit, Some(5));
    assert_eq!(s.defaults.min_volume, Some(50));
    assert_eq!(s.defaults.range, Decimal::parse("10"));
    assert_eq!(s.defaults.priority.as_deref(), Some("NORMAL"));
    assert_eq!(s.defaults.event_type, ["NORMAL", "SCREEN", "UNSHROUD"]);
    // An event without its own volume takes the default.
    assert_eq!(s.events.get("GrizzlyTankAttack").unwrap().volume, None);
    assert_eq!(s.volume("GrizzlyTankAttack"), Some(80));
    assert_eq!(s.volume("PowerPlantDie"), Some(80));
    // An event with its own volume keeps it.
    assert_eq!(s.volume("RhinoTankAttack"), Some(75));
    assert_eq!(s.volume("GISelect"), Some(85));
    let without_volume = s.events.iter().filter(|e| e.volume.is_none()).count();
    assert_eq!(without_volume, 166, "retail events without a volume");
}

#[test]
fn building_placement_keys_and_prerequisite_groups() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail corpus not present");
        return;
    };
    let refinery = rules.techno("GAREFN").unwrap();
    assert_eq!(refinery.adjacent, Some(2));
    assert_eq!(refinery.free_unit.as_deref(), Some("CMIN"));
    assert_eq!(refinery.refinery, Some(true));
    assert_eq!(refinery.resource_destination, Some(true));
    assert_eq!(refinery.prerequisite, ["POWER", "GACNST"]);
    assert_eq!(
        rules.techno("NAREFN").unwrap().resource_destination,
        Some(true)
    );
    let yuri_refinery = rules.techno("YAREFN").unwrap();
    assert_eq!(
        (
            yuri_refinery.refinery,
            yuri_refinery.resource_destination,
            yuri_refinery.base_normal,
            yuri_refinery.undeploys_into.as_deref(),
            yuri_refinery.art.as_ref().and_then(|art| art.foundation),
        ),
        (None, Some(true), Some(false), Some("SMIN"), Some((2, 2)))
    );
    assert_eq!(
        (
            yuri_refinery.enslaves.as_deref(),
            yuri_refinery.slaves_number,
            yuri_refinery.slave_reload_rate,
            yuri_refinery.slave_regen_rate,
        ),
        (Some("SLAV"), Some(5), Some(25), Some(500))
    );
    let slave = rules.techno("SLAV").unwrap();
    assert_eq!(
        (slave.slaved, slave.storage, slave.harvest_rate),
        (Some(true), Some(4), Some(150))
    );
    let slave_miner = rules.techno("SMIN").unwrap();
    assert_eq!(
        (
            slave_miner.deploys_into.as_deref(),
            slave_miner.resource_destination,
            slave_miner.undeploys_into.as_deref(),
        ),
        (Some("YAREFN"), Some(true), None)
    );
    assert_eq!(
        rules.techno("YACNST").unwrap().undeploys_into.as_deref(),
        Some("PCV")
    );
    assert_eq!(
        rules.techno("GACNST").unwrap().undeploys_into.as_deref(),
        Some("AMCV")
    );
    assert_eq!(
        rules.techno("NACNST").unwrap().undeploys_into.as_deref(),
        Some("SMCV")
    );
    let yard = rules.techno("GACNST").unwrap();
    assert_eq!(
        (
            yard.construction_yard,
            yard.factory.as_deref(),
            yard.tech_level
        ),
        (Some(true), Some("BuildingType"), Some(-1))
    );
    // Defences and walls do not extend the base.
    assert_eq!(rules.techno("GAPILL").unwrap().base_normal, Some(false));
    for (id, prereq, tech, cameo) in [
        ("GAWALL", "GAPILE", 1, "WALLICON"),
        ("NAWALL", "NAHAND", 1, "NWALICON"),
        ("GAFWLL", "YABRCK", 2, "CITWICON"),
    ] {
        let wall = rules.techno(id).unwrap();
        assert_eq!(wall.wall, Some(true), "{id}");
        assert_eq!(wall.cost, Some(100), "{id}");
        assert_eq!(wall.strength, Some(300), "{id}");
        assert_eq!(wall.armor, Some(yr_rules::Armor::Concrete), "{id}");
        assert_eq!(wall.build_category.as_deref(), Some("Combat"), "{id}");
        assert_eq!(wall.guard_range.map(|v| v.trunc()), Some(5), "{id}");
        assert_eq!(wall.adjacent, Some(8), "{id}");
        assert_eq!(wall.base_normal, Some(false), "{id}");
        assert_eq!(wall.repairable, Some(false), "{id}");
        assert_eq!(wall.selectable, Some(false), "{id}");
        assert_eq!(wall.tech_level, Some(tech), "{id}");
        assert_eq!(wall.prerequisite, [prereq], "{id}");
        let art = wall.art.as_ref().unwrap();
        assert_eq!(art.to_overlay.as_deref(), Some(id), "{id}");
        assert_eq!(art.damage_levels, Some(3), "{id}");
        assert_eq!(art.cameo.as_deref(), Some(cameo), "{id}");
        assert!(art.new_theater, "{id}");
    }
    assert_eq!(rules.warheads.get("AP").unwrap().wall, Some(true));
    assert_eq!(rules.warheads.get("SA").unwrap().wall, None);
    assert_eq!(rules.warheads.get("Fire").unwrap().wood, Some(true));
    assert_eq!(
        rules.warheads.get("NUKE").unwrap().wall_absolute_destroyer,
        Some(true)
    );
    assert_eq!(rules.techno("GAYARD").unwrap().water_bound, Some(true));
    assert_eq!(
        rules.techno("AMRADR").unwrap().required_houses,
        ["Americans"]
    );
    assert_eq!(
        rules.techno("GAAIRC").unwrap().forbidden_houses,
        ["Americans"]
    );
    let group = |t: &str| rules.prerequisite_group(t).map(<[String]>::to_vec);
    assert_eq!(
        group("POWER").unwrap(),
        ["GAPOWR", "NAPOWR", "NANRCT", "YAPOWR"]
    );
    assert_eq!(
        group("proc").unwrap(),
        ["GAREFN", "NAREFN", "YAREFN", "SMIN"]
    );
    assert!(group("RADAR").unwrap().iter().any(|i| i == "AMRADR"));
    assert_eq!(group("GACNST"), None);
}

#[test]
fn allied_bombard_team_matches_retail_aimd() {
    let Some(ai) = retail_ai() else {
        eprintln!("skip: retail install not present");
        return;
    };
    assert_eq!(ai.task_forces.len(), 132);
    assert_eq!(ai.scripts.len(), 88);
    assert_eq!(ai.teams.len(), 163);
    assert_eq!(ai.triggers.len(), 165);
    assert!(ai.issues.is_empty(), "{:#?}", ai.issues);

    let team = ai.teams.get("0A6E452C-G").unwrap();
    assert_eq!(team.name.as_deref(), Some("Allied Bombard - E1"));
    assert_eq!(team.task_force.as_deref(), Some("0A6E441C-G"));
    assert_eq!(team.script.as_deref(), Some("0607B8FC-G"));
    assert_eq!(team.max, Some(1));
    assert_eq!(team.priority, Some(5));
    assert_eq!(team.autocreate, Some(true));
    assert_eq!(team.suicide, Some(false));
    assert_eq!(team.is_base_defense, Some(false));
    assert_eq!(team.house.as_deref(), Some("<none>"));

    let force = ai
        .task_forces
        .get(team.task_force.as_deref().unwrap())
        .unwrap();
    assert_eq!(force.name.as_deref(), Some("2 Prism Tanks"));
    assert_eq!(force.group, Some(-1));
    assert_eq!(force.members.len(), 1);
    assert_eq!(force.members[0].index, 0);
    assert_eq!(force.members[0].count, 2);
    assert_eq!(force.members[0].kind, "SREF");

    let script = ai.scripts.get(team.script.as_deref().unwrap()).unwrap();
    assert_eq!(script.name.as_deref(), Some("General Base Defense Attack"));
    assert_eq!(
        script
            .steps
            .iter()
            .map(|step| (step.index, step.action, step.argument))
            .collect::<Vec<_>>(),
        vec![
            (0, 54, 0),
            (1, 53, 0),
            (2, 0, 7),
            (3, 49, 0),
            (4, 0, 2),
            (5, 0, 1)
        ]
    );

    let trigger = ai.triggers.get("0C0C7AEC-G").unwrap();
    assert_eq!(trigger.name, "Allied Bombard - E1");
    assert_eq!(trigger.team, "0A6E452C-G");
    assert_eq!(trigger.fields[0], "<all>");
    assert_eq!(trigger.fields[3], "GATECH");
    assert_eq!(trigger.fields.len(), 16);
    assert_eq!(trigger.starting_weight, Some(Decimal::from_int(50)));
    assert_eq!(trigger.minimum_weight, Some(Decimal::from_int(10)));
    assert_eq!(trigger.maximum_weight, Some(Decimal::from_int(50)));
}

#[test]
fn allied_bombard_weight_deltas_match_retail_rules() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    assert_eq!(rules.globals.ai_trigger_success_weight_delta, Some(20));
    assert_eq!(rules.globals.ai_trigger_failure_weight_delta, Some(-50));
    assert_eq!(
        rules.globals.ai_trigger_track_record_coefficient,
        Some(Decimal::ONE)
    );
}

#[test]
fn crushing_flags_match_the_installed_types() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    use yr_rules::TechnoKind;
    let of = |kind| rules.technos().filter(move |t| t.kind == kind);
    let crushers = of(TechnoKind::Vehicle).filter(|t| t.crusher == Some(true));
    assert_eq!(crushers.count(), 29);
    let mut refused: Vec<_> = of(TechnoKind::Infantry)
        .filter(|t| t.crushable == Some(false))
        .map(|t| t.id.as_str())
        .collect();
    refused.sort_unstable();
    assert_eq!(
        refused,
        [
            "ALL", "BORIS", "BRUTE", "CAML", "CCOMAND", "CIVAN", "CLEG", "COW", "DESO", "DNOA",
            "DNOB", "JOSH", "POLARB", "PTROOP", "SHK", "TANY", "YURIPR"
        ]
    );
    // The Conscript has no entry. GGI is the only type with its own deployed flag.
    assert_eq!(rules.techno("E2").unwrap().crushable, None);
    let deployed: Vec<_> = of(TechnoKind::Infantry)
        .filter_map(|t| Some((t.id.as_str(), t.crushable, t.deployed_crushable?)))
        .collect();
    assert_eq!(deployed, [("GGI", Some(true), false)]);
    let flagged = |flag: fn(&yr_rules::TechnoType) -> Option<bool>| {
        let mut ids: Vec<_> = rules
            .technos()
            .filter(|t| flag(t) == Some(true))
            .map(|t| t.id.as_str())
            .collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(flagged(|t| t.omni_crusher), ["BFRT"]);
    assert_eq!(
        flagged(|t| t.omni_crush_resistant),
        ["AMCV", "BFRT", "DNOA", "PCV", "SMCV", "SMIN"]
    );
}

#[test]
fn explosion_flags_match_the_installed_types() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let mut exploding: Vec<_> = rules
        .technos()
        .filter(|t| t.explodes == Some(true))
        .map(|t| t.id.as_str())
        .collect();
    exploding.sort_unstable();
    assert_eq!(
        exploding,
        [
            "AMMOCRAT", "APOC", "CAMISC01", "CAMISC02", "CAOILD", "DTRUCK", "GAYARD", "IVAN",
            "NANRCT", "NAYARD", "TERROR", "YAPPPT", "YAYARD"
        ]
    );
    assert_eq!(
        rules.techno("CAMISC01").unwrap().death_weapon.as_deref(),
        Some("BarrelExplosion")
    );
    assert_eq!(
        rules.techno("NANRCT").unwrap().death_weapon_damage_modifier,
        Decimal::parse("0.5")
    );
    assert!(rules.techno("APOC").unwrap().death_weapon.is_none());
    assert_eq!(rules.techno("FV").unwrap().explodes, None);
    assert_eq!(
        rules.weapons.get("BarrelExplosion").unwrap().damage,
        Some(200)
    );
    assert!(rules
        .weapons
        .get("BarrelExplosion")
        .unwrap()
        .range
        .is_none());
}

#[test]
fn veterancy_settings_match_the_installed_types() {
    let Some(rules) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    use yr_rules::TechnoKind;
    assert_eq!(rules.globals.veteran_ratio, Some(Decimal::from_int(3)));
    assert_eq!(rules.globals.veteran_cap, Some(2));
    let of = |kind, value| {
        let same = move |t: &&yr_rules::TechnoType| t.kind == kind && t.trainable == value;
        rules.technos().filter(same)
    };
    // The deployed Slave Miner is the only structure that can be promoted.
    let sites: Vec<_> = of(TechnoKind::Building, Some(true))
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(sites, ["YAREFN"]);
    let refused = [
        TechnoKind::Infantry,
        TechnoKind::Vehicle,
        TechnoKind::Aircraft,
    ]
    .map(|kind| of(kind, Some(false)).count());
    assert_eq!(refused, [38, 40, 4]);
    // One set of factors serves both ranks. A type lists what it gains.
    let g = &rules.globals;
    let factors = [
        g.veteran_combat,
        g.veteran_armor,
        g.veteran_speed,
        g.veteran_rof,
        g.repair_rate,
    ];
    let expected = ["1.1", "1.5", "1.2", "0.6", ".016"].map(Decimal::parse);
    assert_eq!(factors, expected);
    let lists = |id: &str| {
        let t = rules.techno(id).unwrap();
        [&t.veteran_abilities, &t.elite_abilities].map(|l| l.join(" "))
    };
    assert_eq!(
        lists("MTNK"),
        [
            "STRONGER FIREPOWER SIGHT FASTER",
            "SELF_HEAL STRONGER FIREPOWER ROF"
        ]
    );
    assert_eq!(lists("SMIN"), ["", ""]);
    // No structure lists any, and only these seven words appear.
    let mut words = std::collections::BTreeSet::new();
    for t in rules.technos() {
        for word in t.veteran_abilities.iter().chain(&t.elite_abilities) {
            assert_ne!(t.kind, TechnoKind::Building, "{}", t.id);
            words.insert(word.as_str());
        }
    }
    assert_eq!(
        words.into_iter().collect::<Vec<_>>(),
        [
            "FASTER",
            "FIREPOWER",
            "ROF",
            "SCATTER",
            "SELF_HEAL",
            "SIGHT",
            "STRONGER"
        ]
    );
    // Slaves, missiles and walls pay their killer nothing.
    let flags = |id: &str| {
        let t = rules.techno(id).unwrap();
        (t.insignificant, t.dont_score)
    };
    assert_eq!(flags("SLAV"), (None, Some(true)));
    assert_eq!(flags("V3ROCKET"), (None, Some(true)));
    assert_eq!(flags("GAWALL"), (Some(true), None));
    assert_eq!(flags("E2"), (None, None));
}

#[test]
fn retail_beam_rules_and_global_colors_match_installed_weapons() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    assert_eq!(r.globals.rad_color, Some([0, 255, 0]));
    assert_eq!(r.globals.chrono_beam_color, Some([128, 200, 255]));
    assert_eq!(r.warheads.get("ChronoBeam").unwrap().temporal, Some(true));
    assert_eq!(r.warheads.get("RadBeamWarhead").unwrap().temporal, None);
    let prism = r.weapons.get("PrismShot").unwrap();
    assert_eq!(prism.is_laser, Some(true));
    assert_eq!(prism.laser_duration, Some(15));
    assert_eq!(prism.is_house_color, Some(true));
    assert_eq!(prism.laser_outer_spread, Some([0, 0, 0]));
    let cow = r.weapons.get("CowShot").unwrap();
    assert_eq!(cow.is_laser, Some(true));
    assert_eq!(cow.laser_duration, Some(15));
    assert_eq!(cow.laser_inner_color, Some([216, 0, 184]));
    assert_eq!(cow.laser_outer_color, Some([80, 0, 88]));
    assert_eq!(cow.laser_outer_spread, Some([0, 0, 0]));
    let assault = r.weapons.get("AssaultBolt").unwrap();
    assert_eq!(assault.is_electric_bolt, Some(true));
    assert_eq!(assault.is_alternate_color, Some(true));
    let deso = r.weapons.get("RadBeamWeapon").unwrap();
    assert_eq!(deso.is_rad_beam, Some(true));
    for w in r.weapons.iter().filter(|w| w.is_laser == Some(true)) {
        assert_eq!(w.laser_duration, Some(15), "{}", w.id);
    }
}

#[test]
fn retail_build_limits_match_installed_rules() {
    let Some(dir) = retail_directory() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let fs = AssetFs::open(&dir).unwrap();
    let ini = fs.read_ini("RULESMD.INI").unwrap();
    let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
    let mut buildings = 0usize;
    let mut infantry = 0usize;
    let mut other = 0usize;
    for t in rules.technos() {
        let raw = ini.section(&t.id).and_then(|s| s.get_i64("BuildLimit"));
        assert_eq!(t.build_limit, raw, "{}", t.id);
        if let Some(limit) = t.build_limit {
            assert_eq!(limit, 1, "{}", t.id);
            match t.kind {
                TechnoKind::Building => buildings += 1,
                TechnoKind::Infantry => infantry += 1,
                _ => other += 1,
            }
        }
    }
    assert_eq!((buildings, infantry, other), (9, 3, 0));
}

#[test]
fn installed_defences_have_these_turrets_and_turn_rates() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // Read by hand from rulesmd.ini. GAPILL gives no Turret, which defaults
    // to yes on a structure.
    for (id, has_turret, rot) in [
        ("NALASR", true, Some(10)),
        ("YAGGUN", true, Some(10)),
        ("NASAM", true, Some(8)),
        ("NAFLAK", true, Some(8)),
        ("GTGCAN", true, Some(1)),
        ("CAEAST02", true, Some(3)),
        ("CAOUTP", true, None),
        ("YAREFN", true, None),
        ("GAPILL", true, Some(10)),
        ("TESLA", false, None),
        ("ATESLA", false, None),
    ] {
        let t = r.techno(id).unwrap();
        assert_eq!((t.has_turret, t.rot), (has_turret, rot), "{id}");
    }
    // Everywhere else a missing Turret means no.
    assert!(r.techno("HTNK").unwrap().has_turret);
    assert!(!r.techno("AMCV").unwrap().has_turret);
    assert!(!r.techno("E1").unwrap().has_turret);
}

#[test]
fn installed_vehicles_have_these_turrets_turn_rates_and_weapons_without_aim() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    // Read by hand from rulesmd.ini.
    for (id, has_turret, rot) in [
        ("HTNK", true, 5),
        ("SREF", true, 5),
        ("FV", true, 5),
        ("YTNK", true, 10),
        ("V3", false, 5),
        ("TNKD", false, 5),
        ("CAOS", false, 40),
        ("AEGIS", false, 1),
        ("DEST", false, 5),
    ] {
        let t = r.techno(id).unwrap();
        assert_eq!((t.has_turret, t.rot), (has_turret, Some(rot)), "{id}");
    }
    let mut free: Vec<_> = (r.weapons.iter())
        .filter(|w| w.omni_fire)
        .map(|w| w.id.as_str())
        .collect();
    free.sort_unstable();
    assert_eq!(
        free,
        [
            "ASWLauncher",
            "BlackHawkCannon",
            "BlackHawkCannonE",
            "BlimpBomb",
            "BlimpBombE",
            "BlimpBombEffect",
            "ChaosAttack",
            "CruiseLauncher",
            "DiskDrain",
            "DiskLaser",
            "DiskLaserE",
            "DredLauncher",
            "HornetLauncher",
            "Medusa",
            "MedusaE",
            "MultipleMindControlTank",
        ]
    );
    // No structure has one, so the guns of structures need no such list.
    let primary = |id: &str| r.techno(id).and_then(|t| t.primary.clone());
    for id in ["GTGCAN", "NALASR", "NASAM", "NAFLAK", "GAPILL", "YAGGUN"] {
        assert!(
            primary(id).is_none_or(|w| !free.contains(&w.as_str())),
            "{id}"
        );
    }
}

#[test]
fn retail_building_turrets_match_the_eight_installed_structures() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let mut found: Vec<_> = r
        .buildings
        .iter()
        .filter_map(|b| b.turret.as_ref().map(|t| (b.id.as_str(), t)))
        .collect();
    found.sort_by_key(|(id, _)| *id);
    let expected = [
        ("CAEAST02", "CAHEAD", true, 0, -45, -150),
        ("CAOUTP", "OUTP", true, -30, 14, -140),
        ("GTGCAN", "GTGCANTUR", true, 3, 28, -60),
        ("NAFLAK", "FLAKTUR", true, 0, 2, -40),
        ("NALASR", "LASER", true, 0, 10, -20),
        ("NASAM", "SAM", true, 0, 0, -20),
        ("YAGGUN", "YAGGUN", true, 0, 15, -40),
        ("YAREFN", "SMINTUR", true, -25, 15, -50),
    ];
    assert_eq!(found.len(), expected.len());
    for ((id, got), (exp_id, anim, is_voxel, x, y, z_adjust)) in found.into_iter().zip(expected) {
        assert_eq!(id, exp_id);
        assert_eq!(
            got,
            &yr_rules::BuildingTurret {
                anim: anim.into(),
                is_voxel,
                x,
                y,
                z_adjust,
            },
            "{id}"
        );
    }
}

#[test]
fn base_defences_and_their_values_match_the_installed_rules() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let d = &r.globals.base_defences;
    for (side, buildings, counts) in [
        (&d.allied, vec!["GAPILL", "ATESLA", "NASAM"], [25, 20, 6]),
        (
            &d.soviet,
            vec!["NALASR", "NABNKR", "TESLA", "NAFLAK"],
            [25, 22, 6],
        ),
        (&d.third, vec!["YAGGUN", "YAPSYT", "NATBNK"], [25, 22, 6]),
    ] {
        assert_eq!(side.buildings, buildings);
        assert_eq!([0, 1, 2].map(|n| side.counts.get(n)), counts.map(Some));
    }
    assert_eq!(
        [0, 1, 2].map(|n| d.force_fudge.get(n)),
        [5, 25, 80].map(Some)
    );
    assert_eq!(d.power_surplus, Some(50));
    for (id, infantry, armor, air) in [
        ("GAPILL", 25, 10, 0),
        ("ATESLA", 25, 25, 0),
        ("NASAM", 0, 0, 25),
        ("NABNKR", 25, 10, 0),
        ("YAGGUN", 25, 10, 25),
        ("NATBNK", 10, 25, 0),
    ] {
        let t = r.techno(id).unwrap();
        assert_eq!(
            (t.anti_infantry_value, t.anti_armor_value, t.anti_air_value),
            (Some(infantry), Some(armor), Some(air)),
            "{id}"
        );
    }
    for id in ["JUMPJET", "ZEP", "SHAD"] {
        assert_eq!(r.techno(id).unwrap().considered_aircraft, Some(true));
    }
}

#[test]
fn only_prism_tower_and_tesla_coil_declare_anim_delayed_fire() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let delayed: Vec<_> = r
        .buildings
        .iter()
        .filter_map(|b| {
            let art = b.art.as_ref()?;
            art.anim_delayed_fire.then_some((
                b.id.as_str(),
                art.section.as_str(),
                art.delayed_fire_delay,
            ))
        })
        .collect();
    assert_eq!(
        delayed,
        [
            ("TESLA", "NATSLA", Some(28)),
            ("ATESLA", "GAPRIS", Some(28))
        ]
    );
}

#[test]
fn retail_airfields_and_pad_aircraft_match_rules_and_art() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    assert_eq!(r.globals.flight_level, Some(1500));
    assert_eq!(
        r.globals.reload_rate,
        Some(yr_rules::Decimal::parse(".3").unwrap())
    );
    assert_eq!(r.globals.pad_aircraft, ["ORCA", "BEAG"]);
    assert_eq!(r.globals.separate_aircraft, Some(true));

    for id in ["GAAIRC", "AMRADR"] {
        let b = r.techno(id).unwrap();
        assert_eq!(b.factory.as_deref(), Some("AircraftType"), "{id}");
        assert_eq!(b.helipad, Some(true), "{id}");
        assert_eq!(b.unit_reload, Some(true), "{id}");
        assert_eq!(b.number_of_docks, Some(4), "{id}");
        let art = b.art.as_ref().unwrap();
        assert_eq!(art.foundation, Some((3, 2)), "{id}");
        assert_eq!(art.docking_offsets.len(), 4, "{id}");
        assert_eq!(art.docking_offsets.get(&0), Some(&(0, -128, 0)), "{id}");
        assert_eq!(art.docking_offsets.get(&1), Some(&(0, 128, 0)), "{id}");
        assert_eq!(art.docking_offsets.get(&2), Some(&(256, -128, 0)), "{id}");
        assert_eq!(art.docking_offsets.get(&3), Some(&(256, 128, 0)), "{id}");
    }

    for (id, hp, primary, elite) in [
        ("ORCA", 150, "Maverick", "MaverickE"),
        ("BEAG", 200, "Maverick2", "Maverick2E"),
    ] {
        let a = r.techno(id).unwrap();
        assert_eq!(a.kind, yr_rules::TechnoKind::Aircraft, "{id}");
        assert_eq!(a.strength, Some(hp), "{id}");
        assert_eq!(a.primary.as_deref(), Some(primary), "{id}");
        assert_eq!(a.elite_primary.as_deref(), Some(elite), "{id}");
        assert_eq!(a.dock, ["GAAIRC", "AMRADR"], "{id}");
        assert_eq!(a.ammo, Some(1), "{id}");
        assert_eq!(a.airport_bound, Some(true), "{id}");
        assert_eq!(a.fighter, Some(true), "{id}");
        assert_eq!(a.landable, Some(true), "{id}");
        assert_eq!(a.prevent_attack_move, Some(true), "{id}");
        assert_eq!(a.can_passive_acquire, Some(false), "{id}");
        assert_eq!(a.can_retaliate, Some(false), "{id}");
        assert_eq!(a.pip_scale.as_deref(), Some("Ammo"), "{id}");
        assert!(a.immune_to_psionics, "{id}");
    }
}

#[test]
fn retail_radiation_and_desolator_rules_match_installed_data() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let g = &r.globals;
    assert_eq!(g.rad_duration_multiple, Some(1));
    assert_eq!(g.rad_application_delay, Some(16));
    assert_eq!(g.rad_level_max, Some(500));
    assert_eq!(g.rad_level_delay, Some(90));
    assert_eq!(g.rad_light_delay, Some(90));
    assert_eq!(g.rad_level_factor, yr_rules::Decimal::parse("0.2"));
    assert_eq!(g.rad_light_factor, yr_rules::Decimal::parse("0.1"));
    assert_eq!(g.rad_tint_factor, yr_rules::Decimal::parse("1.0"));
    assert_eq!(g.rad_color, Some([0, 255, 0]));
    assert_eq!(g.rad_site_warhead.as_deref(), Some("RadSite"));
    assert!(r.rad_site_source_id().is_some());

    let site_wh = r.warheads.get("RadSite").unwrap();
    assert!(site_wh.radiation);
    assert!(r.warheads.get("RadBeamWarhead").unwrap().radiation);
    let erupt_wh = r.warheads.get("RadEruptionWarhead").unwrap();
    assert!(erupt_wh.radiation);
    assert_eq!(erupt_wh.cell_spread, yr_rules::Decimal::parse("10"));
    assert_eq!(erupt_wh.cell_inset, Some(3));

    for (weapon, level) in [
        ("RadEruptionWeapon", 500),
        ("NukePayload", 500),
        ("CRNuke", 500),
        ("Demobomb", 100),
    ] {
        assert_eq!(
            r.weapons.get(weapon).unwrap().rad_level,
            Some(level),
            "{weapon}"
        );
    }
    let erupt = r.weapons.get("RadEruptionWeapon").unwrap();
    assert!(erupt.area_fire);
    assert_eq!(erupt.fire_once, Some(false));

    for id in [
        "DESO", "CMON", "CMIN", "ROBO", "DRON", "HORV", "HARV", "CAOS", "SMON", "SMIN",
    ] {
        assert!(r.techno(id).unwrap().immune_to_radiation, "{id}");
    }
    assert!(!r.techno("E1").unwrap().immune_to_radiation);
    assert!(!r.techno("MTNK").unwrap().immune_to_radiation);

    let deso = r.techno("DESO").unwrap();
    assert_eq!(deso.primary.as_deref(), Some("RadBeamWeapon"));
    assert_eq!(deso.secondary.as_deref(), Some("RadEruptionWeapon"));
    assert_eq!(deso.elite_primary.as_deref(), Some("RadBeamWeaponE"));
    assert_eq!(deso.required_houses, ["Arabs"]);
    assert_eq!(deso.tech_level, Some(8));
    assert_eq!(deso.strength, Some(150));
    assert_eq!(deso.cost, Some(600));
    assert_eq!(deso.ifv_mode, Some(9));
    assert!(deso.fearless);
    assert!(deso.self_healing);
    assert_eq!(deso.crushable, Some(false));
    assert!(!deso.immune_to_psionics);
    assert_eq!(deso.firing_stance, None);
    assert_eq!(deso.area_stance, Some((15, 1)));
}

#[test]
fn retail_battle_fortress_and_tank_bunker_rules_match_install() {
    let Some(r) = retail() else {
        eprintln!("skip: retail install not present");
        return;
    };
    let g = &r.globals;
    assert_eq!(g.bunker_damage_multiplier, yr_rules::Decimal::parse("1.3"));
    assert_eq!(g.bunker_rof_multiplier, yr_rules::Decimal::parse("1.3"));
    assert_eq!(g.bunker_weapon_range_bonus, yr_rules::Decimal::parse("2"));
    assert_eq!(g.open_topped_range_bonus, yr_rules::Decimal::parse("2"));
    assert_eq!(
        g.open_topped_damage_multiplier,
        yr_rules::Decimal::parse("1.2")
    );
    assert_eq!(g.open_topped_warp_distance, yr_rules::Decimal::parse("7"));

    let bfrt = r.techno("BFRT").unwrap();
    assert_eq!(bfrt.open_topped, Some(true));
    assert_eq!(bfrt.passengers, Some(5));
    assert_eq!(bfrt.size_limit, Some(2));
    assert_eq!(bfrt.passenger_size, Some(6));
    assert_eq!(bfrt.primary.as_deref(), Some("20mmRapid"));
    assert_eq!(bfrt.omni_crusher, Some(true));
    assert!(!bfrt.has_turret);

    let bnk = r.techno("NATBNK").unwrap();
    assert_eq!(bnk.bunker, Some(true));
    assert_eq!(bnk.number_of_docks, Some(1));
    assert_eq!(bnk.number_impassable_rows, Some(0));
    assert_eq!(bnk.capturable, Some(false));
    assert!(!bnk.immune_to_psionics);

    for (id, slot) in [
        ("E1", 1),
        ("GGI", 1),
        ("YURIPR", 1),
        ("GHOST", 0),
        ("TANY", 0),
        ("CCOMAND", 0),
        ("BORIS", 0),
    ] {
        assert_eq!(
            r.techno(id).unwrap().open_transport_weapon,
            Some(slot),
            "{id}"
        );
    }
    for id in [
        "AMCV", "LCRF", "CMIN", "DRON", "V3", "SMCV", "SAPC", "HARV", "TELE", "CAOS", "PCV",
        "YHVR", "SMIN", "SHAD", "SCHP", "SCHD", "ZEP",
    ] {
        assert_eq!(r.techno(id).unwrap().bunkerable, Some(false), "{id}");
    }
    for id in [
        "TerrorBomb",
        "DroneJump",
        "BadTeeth",
        "GoodTeeth",
        "Punch",
        "Smash",
        "Mummypunch",
        "DefuseKit",
        "IvanBomber",
        "MakeupKit",
        "PunchE",
        "SmashE",
        "IvanBomberE",
    ] {
        assert_eq!(
            r.weapons.get(id).unwrap().fire_in_transport,
            Some(false),
            "{id}"
        );
    }
    for id in ["PsychicJab", "Virusgun", "VirusgunE", "PsychicJabE"] {
        assert_eq!(
            r.weapons.get(id).unwrap().open_topped_anim.as_deref(),
            Some("GUNFIRE"),
            "{id}"
        );
    }
    for id in ["ORCAAP", "DiskWH", "Crush"] {
        assert_eq!(
            r.warheads.get(id).unwrap().penetrates_bunker,
            Some(true),
            "{id}"
        );
    }
    if let Some(super_wh) = r.warheads.get("Super") {
        assert_eq!(super_wh.penetrates_bunker, Some(true));
    }
}

#[test]
fn retail_hover_and_robot_tank_rules_match_installed_data() {
    let Some(r) = retail() else { return };
    let g = &r.globals;
    assert_eq!(g.hover_height, Some(120));
    assert_eq!(g.hover_dampen, Decimal::parse("40%"));
    assert_eq!(g.hover_bob, Decimal::parse(".04"));
    assert_eq!(g.hover_boost, Decimal::parse("150%"));
    assert_eq!(g.hover_acceleration, Decimal::parse(".02"));
    assert_eq!(g.hover_brake, Decimal::parse(".03"));
    assert_eq!(g.wake.as_deref(), Some("WAKE1"));
    assert_eq!(g.land.clear.hover, Decimal::parse("50%"));
    assert_eq!(g.land.rough.hover, Decimal::parse("50%"));
    assert_eq!(g.land.road.hover, Decimal::parse("75%"));
    assert_eq!(g.land.water.hover, Decimal::parse("100%"));
    assert_eq!(g.land.beach.hover, Decimal::parse("75%"));
    assert_eq!(g.land.tiberium.hover, Decimal::parse("50%"));
    assert_eq!(g.land.rock.hover, Decimal::parse("0%"));

    for id in ["ROBO", "LCRF", "SAPC", "YHVR"] {
        let t = r.techno(id).unwrap();
        assert!(t.is_hover_vehicle(), "{id}");
        assert_eq!(
            t.locomotor.as_deref(),
            Some(yr_rules::HOVER_LOCOMOTOR),
            "{id}"
        );
    }
    for id in ["DISK", "ZEP", "SHAD", "MTNK", "DEST", "JUMPJET"] {
        assert!(!r.techno(id).unwrap().is_hover_vehicle(), "{id}");
    }

    let robo = r.techno("ROBO").unwrap();
    assert_eq!(robo.movement_zone.as_deref(), Some("AmphibiousDestroyer"));
    assert_eq!(robo.powered_unit, Some(true));
    assert_eq!(robo.accelerates, Some(false));
    assert_eq!(robo.naval, None);
    assert!(robo.immune_to_psionics);
    assert!(robo.immune_to_radiation);
    assert_eq!(robo.crusher, Some(true));
    assert_eq!(robo.parasiteable, None);
    assert_eq!(robo.organic, None);
    assert_eq!(robo.activate_sound.as_deref(), Some("RobotTankOnline"));
    assert_eq!(robo.deactivate_sound.as_deref(), Some("RobotTankOffline"));
    assert_eq!(
        robo.voice_select_deactivated.as_deref(),
        Some("RobotTankSelectDeactivated")
    );

    let ctrl = r.techno("GAROBO").unwrap();
    assert_eq!(ctrl.powers_unit.as_deref(), Some("ROBO"));
    assert_eq!(ctrl.powered, Some(true));
    assert_eq!(ctrl.toggle_power, Some(true));
    assert_eq!(ctrl.power, Some(-100));
}

#[test]
fn retail_hover_transport_rules_match_installed_data() {
    let Some(r) = retail() else { return };
    let cases = [
        (
            "LCRF",
            "GAYARD",
            "LCRF",
            "LANDICON",
            16,
            false,
            4,
            Armor::Light,
        ),
        (
            "SAPC",
            "NAYARD",
            "TRS",
            "SAPCICON",
            15,
            true,
            2,
            Armor::Heavy,
        ),
        (
            "YHVR",
            "YAYARD",
            "YHVR",
            "YHVRICON",
            15,
            true,
            2,
            Armor::Heavy,
        ),
    ];
    for (id, prereq, image, cameo, size, crusher, tech, armor) in cases {
        let t = r.techno(id).unwrap();
        assert!(t.is_hover_vehicle(), "{id}");
        assert_eq!(t.naval, Some(true), "{id}");
        assert_eq!(t.image, image, "{id}");
        assert_eq!(
            t.art.as_ref().and_then(|a| a.cameo.as_deref()),
            Some(cameo),
            "{id}"
        );
        assert_eq!(t.prerequisite, vec![prereq], "{id}");
        assert_eq!(t.cost, Some(900), "{id}");
        assert_eq!(t.strength, Some(300), "{id}");
        assert_eq!(t.armor, Some(armor), "{id}");
        assert_eq!(t.tech_level, Some(tech), "{id}");
        assert_eq!(t.speed, Some(6), "{id}");
        assert_eq!(t.rot, Some(5), "{id}");
        assert_eq!(t.sight, Some(6), "{id}");
        assert_eq!(t.passengers, Some(12), "{id}");
        assert_eq!(t.size_limit, Some(6), "{id}");
        assert_eq!(t.passenger_size, Some(size), "{id}");
        assert_eq!(t.open_topped, None, "{id}");
        assert_eq!(t.pip_scale.as_deref(), Some("Passengers"), "{id}");
        assert_eq!(t.deploy_time, Decimal::parse(".022"), "{id}");
        assert_eq!(t.too_big_to_fit_under_bridge, Some(true), "{id}");
        assert_eq!(t.movement_zone.as_deref(), Some("Amphibious"), "{id}");
        assert_eq!(t.crusher, Some(crusher), "{id}");
        assert_eq!(
            t.enter_transport_sound.as_deref(),
            Some("EnterTransport"),
            "{id}"
        );
        assert_eq!(
            t.leave_transport_sound.as_deref(),
            Some("ExitTransport"),
            "{id}"
        );
    }
}
