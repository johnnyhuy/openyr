//! What the drop crates of a match need beside the rules (#1860).
use super::{building_role, intern, unit_spec, Deployment};
use crate::match_config::MatchConfig;
use std::collections::HashSet;
use yr_formats::MapFile;
use yr_rules::{Rules, TechnoKind, TechnoType};
use yr_sim::{CrateHome, CrateSetup, Role};

/// Every vehicle a crate can hold, then what it deploys into. They go last in
/// the list, after the setup key.
pub(super) fn add(
    rules: &Rules,
    config: &MatchConfig,
    map: &MapFile,
    pack: &HashSet<String>,
    kinds: &mut Vec<String>,
    deployments: &mut Vec<Deployment>,
) -> CrateSetup {
    let r = &rules.crates;
    // A save stays loadable after a pack adds a vehicle that it never listed.
    let known: HashSet<String> = kinds.iter().map(|k| k.to_ascii_uppercase()).collect();
    let usable = |id: &String| {
        let id = id.to_ascii_uppercase();
        (rules.techno(&id))
            .filter(|t| t.defined && t.kind == TechnoKind::Vehicle)
            .filter(|_| known.contains(&id) || !pack.contains(&id))
    };
    let bases: Vec<&TechnoType> = r.base_units.iter().filter_map(usable).collect();
    let miners: Vec<&TechnoType> = r.harvesters.iter().filter_map(usable).collect();
    let others = (r.goodies.iter().chain(&r.unit_type)).filter_map(usable);
    let vehicles: Vec<&TechnoType> = bases.iter().chain(&miners).copied().chain(others).collect();
    let specs = (vehicles.iter())
        .map(|t| (intern(kinds, &t.id), unit_spec(rules, t)))
        .collect();
    for t in vehicles {
        let kind = intern(kinds, &t.id);
        if deployments.iter().any(|d| d.vehicle_kind == kind) {
            continue;
        }
        let Some(building) = (t.deploys_into.as_deref()).and_then(|id| rules.techno(id)) else {
            continue;
        };
        let role = building_role(building);
        if matches!(role, Role::ConstructionYard | Role::Refinery) {
            deployments.extend(Deployment::load_pair(
                rules,
                kinds,
                &t.id,
                &building.id,
                role,
            ));
        }
    }
    let homes = (config.participants())
        .map(|(owner, player)| {
            let country = player.country.id();
            let own = |of: &[&TechnoType], kinds: &mut Vec<String>| {
                (of.iter())
                    .find(|t| t.owner.iter().any(|o| o.eq_ignore_ascii_case(country)))
                    .or(of.first())
                    .map(|t| intern(kinds, &t.id))
            };
            let base = own(&bases, kinds);
            let yard = (deployments.iter())
                .find(|d| Some(d.vehicle_kind) == base && d.building.role == Role::ConstructionYard)
                .map(|d| (d.building_kind, d.building));
            let miner = own(&miners, kinds);
            (owner, CrateHome { base, miner, yard })
        })
        .collect();
    CrateSetup {
        area: Some(playable(map)),
        homes,
        specs,
    }
}

/// `LocalSize=` as the least and most `x - y`, then `x + y`, the way the
/// radar reads it.
fn playable(map: &MapFile) -> [i32; 4] {
    let (x, y, w, h) = map.local_size;
    let width = map.size.2;
    [
        2 * x - width + 1,
        2 * x - width + 2 * w,
        width + 1 + 2 * y,
        width + 2 * (y + h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_config::Country;
    use yr_formats::IniFile;

    const RULES: &str = "[General]\nBaseUnit=AMCV,SMCV\nHarvesterUnit=HARV,CMIN\n\
        [VehicleTypes]\n0=AMCV\n1=SMCV\n2=HARV\n3=CMIN\n4=CART\n5=NOVA\n6=SMIN\n\
        [BuildingTypes]\n0=ACON\n1=SCON\n2=MILL\n3=HUT\n\
        [AMCV]\nOwner=Americans\nDeploysInto=ACON\nCrateGoodie=yes\n\
        [SMCV]\nOwner=Russians\nDeploysInto=SCON\n[HARV]\nOwner=Russians\nHarvester=yes\n\
        [CMIN]\nOwner=Americans\nHarvester=yes\n[CART]\nDeploysInto=HUT\nCrateGoodie=yes\n\
        [NOVA]\nCrateGoodie=yes\n[SMIN]\nDeploysInto=MILL\nCrateGoodie=yes\n\
        [ACON]\nFactory=BuildingType\nUndeploysInto=AMCV\n[SCON]\nFactory=BuildingType\n\
        [MILL]\nRefinery=yes\n[HUT]\nStrength=5\n";
    const ART: &str = "[ACON]\nFoundation=4x4\n[SCON]\nFoundation=4x3\n[MILL]\nFoundation=2x2\n\
        [HUT]\nFoundation=1x1\n";

    fn lists(
        pack: &[&str],
        listed: &[&str],
    ) -> (Vec<String>, Vec<Deployment>, CrateSetup, MapFile) {
        let rules = Rules::load(&IniFile::parse(RULES), &IniFile::parse(ART));
        let map = "[Map]\nTheater=TEMPERATE\nSize=0,0,40,30\nLocalSize=3,5,30,20\n\
                   [IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n";
        let mut config = MatchConfig::free_for_all();
        config.players[0].country = Country::America;
        config.players[1].country = Country::Russia;
        config.second_computer.as_mut().unwrap().country = Country::Yuri;
        let pack = pack.iter().map(|id| id.to_string()).collect();
        let mut kinds: Vec<String> = listed.iter().map(|id| id.to_string()).collect();
        let mut deployments = Vec::new();
        let map = MapFile::parse(map).unwrap();
        let setup = add(&rules, &config, &map, &pack, &mut kinds, &mut deployments);
        (kinds, deployments, setup, map)
    }

    #[test]
    fn crates_add_what_they_hold_behind_the_list_of_the_match() {
        let (kinds, deployments, setup, _) = lists(&[], &["HARV", "TANK"]);
        let vehicles = ["AMCV", "SMCV", "CMIN", "CART", "NOVA", "SMIN"];
        assert_eq!(kinds[..2], ["HARV", "TANK"]);
        assert_eq!(kinds[2..8], vehicles);
        assert_eq!(kinds[8..], ["ACON", "SCON", "MILL"]);
        let given: Vec<_> = setup
            .specs
            .keys()
            .map(|&k| &kinds[usize::from(k)])
            .collect();
        assert_eq!(given.len(), 7);
        assert!(!given.contains(&&"TANK".to_string()));
        // A yard of any side and the slave miner can be set up.
        let pairs: Vec<_> = (deployments.iter())
            .map(|d| [d.vehicle_kind, d.building_kind].map(|k| kinds[usize::from(k)].as_str()))
            .collect();
        let wanted = [["AMCV", "ACON"], ["SMCV", "SCON"], ["SMIN", "MILL"]];
        assert_eq!(pairs, wanted);
        // Each side has its own, and one that owns none has the first.
        let name = |k: Option<u16>| k.map(|k| kinds[usize::from(k)].as_str());
        let homes: Vec<_> = (setup.homes.values())
            .map(|h| (name(h.base), name(h.miner), name(h.yard.map(|y| y.0))))
            .collect();
        let allied = (Some("AMCV"), Some("CMIN"), Some("ACON"));
        let soviet = (Some("SMCV"), Some("HARV"), Some("SCON"));
        assert_eq!(
            homes,
            [allied, soviet, (Some("AMCV"), Some("HARV"), Some("ACON"))]
        );
    }

    #[test]
    fn a_pack_vehicle_comes_only_in_a_match_that_lists_it() {
        let without = lists(&[], &["TANK"]).0.len();
        let (kinds, _, _, _) = lists(&["NOVA"], &["TANK"]);
        assert!(!kinds.contains(&"NOVA".into()));
        assert_eq!(kinds.len(), without - 1);
        let (kinds, _, setup, _) = lists(&["NOVA"], &["TANK", "NOVA"]);
        assert!(setup.specs.contains_key(&1));
        assert_eq!(kinds.iter().filter(|k| *k == "NOVA").count(), 1);
    }

    #[test]
    fn crates_keep_inside_the_local_size_of_the_map() {
        let (_, _, setup, map) = lists(&[], &[]);
        let [left, right, top, bottom] = setup.area.unwrap();
        let (_, _, width, height) = map.local_size;
        let (pixel_width, pixel_height) = (width * 2, height);
        let mut inside = 0;
        let mut outside = 0;
        for y in 0..80 {
            for x in 0..80 {
                let in_area =
                    (left..=right).contains(&(x - y)) && (top..=bottom).contains(&(x + y));
                let (px, py) = crate::sidebar::radar::project_cell(&map, x, y);
                let on_radar = (0..pixel_width).contains(&px) && (0..pixel_height).contains(&py);
                assert_eq!(in_area, on_radar, "cell {x},{y}");
                if in_area {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        assert!(inside > 0 && outside > 0);
    }
}
