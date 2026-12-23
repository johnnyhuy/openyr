use super::*;
use std::collections::BTreeSet;
use yr_sim::ShotOrigin;

#[test]
fn retail_impact_audio_matches_the_selected_animation_across_all_weapon_slots() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        eprintln!("skip: retail install not present");
        return;
    }
    let root = dir.to_str().unwrap();
    let map = "EB1.MMX";
    let fs = AssetFs::open(&dir).unwrap();
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let mut audio = SoundBank::new(fs, map, Side::Allied);
    let rules = yr_rules::Rules::load(&audio.rules, &art);
    let bank = yr_render::sprites::SpriteBank::open(root, map).unwrap();
    let session = crate::session::load(root, map, 42).unwrap();
    let mut launchers = BTreeSet::new();
    let mut reports = BTreeSet::new();
    let mut count = 0;
    let mut audible = 0;
    let mut missile_slots = 0;
    assert_eq!(rules.technos().count(), 559);
    for unit in rules.technos() {
        for name in unit.all_weapons() {
            let weapon = rules.weapons.get(name).unwrap();
            let missile = weapon.missile.is_some()
                || yr_render::LineTrail::for_weapon(&rules, &art, weapon).is_some();
            if missile {
                launchers.insert(&unit.id);
            }
            let source = weapon.source_id();
            let damage = weapon
                .missile
                .as_ref()
                .map(|m| m.damage)
                .or(weapon.damage)
                .unwrap_or(0);
            let anim = bank.impact_effect(source, damage);
            let expected = anim.as_deref().and_then(|n| art.value(n, "Report"));
            let actual = session.particle_sources.impact_report(ShotOrigin {
                shooter: 1,
                weapon: Some(source),
                damage,
            });
            assert_eq!(actual, expected, "{} {name} {anim:?}", unit.id);
            count += 1;
            if let Some(report) = actual {
                audible += 1;
                if reports.insert(report) {
                    assert!(audio.cue(report, Bus::Effect).is_some(), "{name} {report}");
                }
            }
            if missile {
                assert!(actual.is_some(), "{} {name}", unit.id);
                missile_slots += 1;
                println!("MISSILE {} {name} {damage} {anim:?} {actual:?}", unit.id);
            }
            match name {
                "V3Launcher" | "CruiseLauncher" | "DredLauncher" => {
                    assert_eq!(actual, Some("Explosion09"))
                }
                "105mm" | "Maverick" => assert_eq!(actual, Some("Explosion14")),
                "Medusa" | "RedEye2" => assert_eq!(actual, Some("Explosion13")),
                _ => {}
            }
        }
    }
    println!(
        "IMPACT slots={count} audible={audible} launchers={} events={reports:?}",
        launchers.len()
    );
    assert_eq!((launchers.len(), missile_slots), (17, 27));
    assert_eq!((count, audible, reports.len()), (261, 71, 9));
}
