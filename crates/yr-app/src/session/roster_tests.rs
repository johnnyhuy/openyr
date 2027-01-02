//! The longer vehicle list of a new match, and the lists older saves keep (#1814).
use super::*;
use crate::match_config::{
    CURRENT_ROSTER, ROSTER_AIRCRAFT, ROSTER_DIVERS, ROSTER_FLEET, ROSTER_FORTRESS,
    ROSTER_HOVER_TRANSPORTS, ROSTER_INFANTRY, ROSTER_NAVAL, ROSTER_RADIATION, ROSTER_ROBOT,
    ROSTER_ROCKETS_AND_BOMBERS, ROSTER_VEHICLES,
};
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
            walls: false,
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

/// Two old vehicles, an engineer, a structure, all seven roster-1 vehicles,
/// all four roster-2 infantry, all three roster-3 types, both roster-4
/// types, the six roster-5 shipyards and ships, the roster-6 one, the five
/// roster-7 types, both roster-8 aircraft, the three roster-9 ships, the
/// roster-10 Desolator, the roster-11 Fortress and the roster-12 Dolphin.
fn authored(changes: &str) -> Rules {
    let mut ini = IniFile::parse(
        "[VehicleTypes]\n0=MTNK\n1=YTNK\n2=TNKD\n3=TTNK\n4=MGTK\n5=AMCV\n6=SMCV\n7=PCV\n8=SREF\n9=PACK\n10=V3\n11=DTRUCK\n12=MIND\n13=DEST\n14=SUB\n15=BSUB\n16=DRON\n17=AEGIS\n18=HYD\n19=DRED\n20=BFRT\n21=DLPH\n22=ROBO\n23=LCRF\n24=SAPC\n25=YHVR\n\
         [InfantryTypes]\n0=ENGINEER\n1=TANY\n2=GHOST\n3=BORIS\n4=VIRUS\n5=TERROR\n6=YURI\n7=IVAN\n8=ADOG\n9=DOG\n10=YADOG\n11=YDOG\n12=DESO\n\
         [AircraftTypes]\n0=ORCA\n1=BEAG\n\
         [BuildingTypes]\n0=GAPOWR\n1=GAYARD\n2=NAYARD\n3=YAYARD\n\
         [ENGINEER]\nEngineer=yes\nOwner=Americans,Germans\nTechLevel=1\nCost=500\n\
         [GAPOWR]\nPrerequisite=GACNST\nTechLevel=1\nCost=800\n\
         [GAYARD]\nPrerequisite=PROC,POWER,GACNST\nFactory=UnitType\nNaval=yes\nWaterBound=yes\nTechLevel=4\nCost=1000\nOwner=Americans,Germans,Russians,Confederation,Africans,Arabs,YuriCountry\n\
         [NAYARD]\nPrerequisite=PROC,POWER,NACNST\nFactory=UnitType\nNaval=yes\nWaterBound=yes\nTechLevel=2\nCost=1000\nOwner=Americans,Germans,Russians,Confederation,Africans,Arabs,YuriCountry\n\
         [YAYARD]\nPrerequisite=YACNST,POWER,PROC\nFactory=UnitType\nNaval=yes\nWaterBound=yes\nTechLevel=4\nCost=1000\nOwner=Americans,Germans,Russians,Confederation,Africans,Arabs,YuriCountry\n\
         [MTNK]\nCost=700\n[SREF]\nCost=1200\n\
         [PACK]\nOwner=Americans,Germans,Russians,Confederation,Africans\nTechLevel=2\nCost=100\n\
         [YTNK]\nOwner=YuriCountry\nTechLevel=4\nCost=600\n\
         [TNKD]\nOwner=Americans,Germans\nRequiredHouses=Germans\nTechLevel=2\nCost=900\n\
         [TTNK]\nOwner=Russians,Confederation,Africans,Arabs\nRequiredHouses=Russians\nTechLevel=10\nCost=1200\n\
         [MGTK]\nOwner=Americans,Germans\nTechLevel=9\nCost=1000\n\
         [AMCV]\nOwner=Americans,Germans\nTechLevel=10\nCost=3000\n\
         [SMCV]\nOwner=Russians,Confederation,Africans,Arabs\nTechLevel=10\nCost=3000\n\
         [PCV]\nOwner=YuriCountry\nTechLevel=10\nCost=3000\n\
         [TANY]\nOwner=Americans,Germans\nPrerequisite=GAPILE,GATECH\nTechLevel=9\nCost=1500\nBuildLimit=1\n\
         [GHOST]\nOwner=Americans,Germans\nPrerequisite=GAPILE,RADAR\nPrerequisiteOverride=CAWA2A,CAWA2B\nTechLevel=9\nCost=1000\n\
         [BORIS]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAHAND,NATECH\nTechLevel=9\nCost=1500\nBuildLimit=1\n\
         [VIRUS]\nOwner=YuriCountry\nPrerequisite=YABRCK,RADAR\nTechLevel=1\nCost=700\n\
         [V3]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAWEAP,NARADR\nTechLevel=3\nCost=800\n\
         [TERROR]\nOwner=Russians,Confederation,Africans,Arabs\nRequiredHouses=Confederation\nPrerequisite=NAHAND,RADAR\nTechLevel=5\nCost=200\n\
         [DTRUCK]\nOwner=Russians,Confederation,Africans,Arabs\nRequiredHouses=Africans\nPrerequisite=NAWEAP,RADAR\nTechLevel=10\nCost=1500\n\
         [YURI]\nOwner=YuriCountry,Germans,Confederation\nPrerequisite=YABRCK,NAPSIS\nTechLevel=3\nCost=800\n\
         [MIND]\nOwner=YuriCountry\nPrerequisite=YAWEAP,YATECH\nTechLevel=8\nCost=1750\n\
         [DEST]\nOwner=Americans,Germans\nPrerequisite=GAYARD\nNaval=yes\nSpeedType=Float\nTechLevel=4\nCost=1000\n\
         [SUB]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAYARD\nNaval=yes\nSpeedType=Float\nTechLevel=2\nCost=1000\n\
         [BSUB]\nOwner=YuriCountry\nPrerequisite=YAYARD,RADAR\nNaval=yes\nSpeedType=Float\nTechLevel=2\nCost=2000\n\
         [AEGIS]\nOwner=Americans,Germans,British,French,Alliance\nPrerequisite=GAYARD,RADAR\nNaval=yes\nSpeedType=Float\nTechLevel=7\nCost=1200\n\
         [HYD]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAYARD,NARADR\nNaval=yes\nSpeedType=Float\nTechLevel=6\nCost=600\n\
         [DRED]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAYARD,NATECH\nNaval=yes\nSpeedType=Float\nTechLevel=6\nCost=2000\n\
         [DLPH]\nOwner=British,French,Germans,Americans,Alliance\nPrerequisite=GAYARD,GATECH\nNaval=yes\nSpeedType=Float\nTechLevel=5\nCost=500\n\
         [IVAN]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAHAND,NARADR\nTechLevel=5\nCost=600\n\
         [ADOG]\nOwner=Russians,Confederation,Africans,Arabs,YuriCountry,Americans,Germans\nForbiddenHouses=Russians,Confederation,Africans,Arabs,YuriCountry\nTechLevel=2\nCost=200\n\
         [DOG]\nOwner=Russians,Confederation,Africans,Arabs\nTechLevel=2\nCost=200\n\
         [YADOG]\nOwner=Americans,YuriCountry\nRequiredHouses=YuriCountry\nPrerequisite=GAPILE\nTechLevel=2\nCost=200\n\
         [YDOG]\nOwner=Russians,YuriCountry\nRequiredHouses=YuriCountry\nPrerequisite=NAHAND\nTechLevel=2\nCost=200\n\
         [DRON]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAWEAP\nTechLevel=4\nCost=500\n\
         [ORCA]\nOwner=Americans,Germans,British,French\nForbiddenHouses=Alliance\nPrerequisite=RADAR\nTechLevel=3\nCost=1200\n\
         [BEAG]\nOwner=Americans,Germans,British,French,Alliance\nRequiredHouses=Alliance\nPrerequisite=RADAR\nTechLevel=3\nCost=1200\n\
         [DESO]\nOwner=Russians,Confederation,Africans,Arabs\nRequiredHouses=Arabs\nPrerequisite=NAHAND,RADAR\nTechLevel=8\nCost=600\n\
         [BFRT]\nOwner=Americans,Germans,British,French,Alliance\nPrerequisite=GAWEAP,GATECH\nTechLevel=10\nCost=2000\n\
         [ROBO]\nOwner=Americans,Germans,British,French,Alliance\nPrerequisite=GAWEAP,GAROBO\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\nPoweredUnit=yes\nTechLevel=2\nCost=600\n\
         [LCRF]\nOwner=Americans,Germans,British,French,Alliance\nPrerequisite=GAYARD\nNaval=yes\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\nMovementZone=Amphibious\nPassengers=12\nSizeLimit=6\nSize=16\nTechLevel=4\nCost=900\n\
         [SAPC]\nOwner=Russians,Confederation,Africans,Arabs\nPrerequisite=NAYARD\nNaval=yes\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\nMovementZone=Amphibious\nPassengers=12\nSizeLimit=6\nSize=15\nTechLevel=2\nCost=900\n\
         [YHVR]\nOwner=YuriCountry\nPrerequisite=YAYARD\nNaval=yes\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\nMovementZone=Amphibious\nPassengers=12\nSizeLimit=6\nSize=15\nTechLevel=2\nCost=900\n",
    );
    ini.merge_from(&IniFile::parse(changes));
    Rules::load(
        &ini,
        &IniFile::parse(
            "[GAPOWR]\nFoundation=2x2\n[GAYARD]\nFoundation=4x4\n[NAYARD]\nFoundation=4x4\n[YAYARD]\nFoundation=4x4\n",
        ),
    )
}

#[test]
fn the_rules_decide_which_country_gets_each_added_vehicle() {
    let fs = AssetFs::from_files(Vec::new());
    let rules = authored("");
    for (country, vehicles, infantry, ordnance, minds, bombers) in [
        (
            Country::America,
            vec!["MGTK", "AMCV"],
            vec!["TANY", "GHOST"],
            vec![],
            vec![],
            vec![],
        ),
        (
            Country::Germany,
            vec!["TNKD", "MGTK", "AMCV"],
            vec!["TANY", "GHOST"],
            vec![],
            vec!["YURI"],
            vec![],
        ),
        (
            Country::Russia,
            vec!["TTNK", "SMCV"],
            vec!["BORIS"],
            vec!["V3"],
            vec![],
            vec!["IVAN"],
        ),
        (
            Country::Cuba,
            vec!["SMCV"],
            vec!["BORIS"],
            vec!["V3", "TERROR"],
            vec!["YURI"],
            vec!["IVAN"],
        ),
        (
            Country::Libya,
            vec!["SMCV"],
            vec!["BORIS"],
            vec!["V3", "DTRUCK"],
            vec![],
            vec!["IVAN"],
        ),
        (
            Country::Iraq,
            vec!["SMCV"],
            vec!["BORIS"],
            vec!["V3"],
            vec![],
            vec!["IVAN"],
        ),
        (
            Country::Yuri,
            vec!["YTNK", "PCV"],
            vec!["VIRUS"],
            vec![],
            vec!["YURI", "MIND"],
            vec![],
        ),
    ] {
        let r0 = catalog(&fs, &rules, country, 0, &["PACK"]);
        let r1 = catalog(&fs, &rules, country, 1, &["PACK"]);
        let r2 = catalog(&fs, &rules, country, 2, &["PACK"]);
        let r3 = catalog(&fs, &rules, country, 3, &["PACK"]);
        assert!(ids(&r0).iter().all(|id| !ROSTER_VEHICLES.contains(id)));
        assert!(ids(&r0).iter().all(|id| !ROSTER_INFANTRY.contains(id)));
        assert!(ids(&r0)
            .iter()
            .all(|id| !ROSTER_ROCKETS_AND_BOMBERS.contains(id)));
        assert!(ids(&r1).iter().all(|id| !ROSTER_INFANTRY.contains(id)));
        assert!(ids(&r1)
            .iter()
            .all(|id| !ROSTER_ROCKETS_AND_BOMBERS.contains(id)));
        assert!(ids(&r2)
            .iter()
            .all(|id| !ROSTER_ROCKETS_AND_BOMBERS.contains(id)));
        // Every earlier slot, add-on vehicle and engineer stays in its place across all six lists.
        assert_eq!(ids(&r1)[..r0.len()], ids(&r0), "{country:?}");
        assert_eq!(ids(&r1)[r0.len()..], vehicles, "{country:?}");
        assert!(r1[r0.len()..].iter().all(
            |slot| slot.factory == Factory::Vehicle && slot.category == BuildCategory::Vehicles
        ));
        assert_eq!(ids(&r2)[..r1.len()], ids(&r1), "{country:?}");
        assert_eq!(ids(&r2)[r1.len()..], infantry, "{country:?}");
        assert!(r2[r1.len()..]
            .iter()
            .all(|slot| slot.factory == Factory::Infantry
                && slot.category == BuildCategory::Infantry));
        assert_eq!(ids(&r3)[..r2.len()], ids(&r2), "{country:?}");
        assert_eq!(ids(&r3)[r2.len()..], ordnance, "{country:?}");
        let r4 = catalog(&fs, &rules, country, 4, &["PACK"]);
        assert_eq!(ids(&r4)[..r3.len()], ids(&r3), "{country:?}");
        assert_eq!(ids(&r4)[r3.len()..], minds, "{country:?}");
        for slot in &r4[r3.len()..] {
            let (factory, category) = if slot.id == "MIND" {
                (Factory::Vehicle, BuildCategory::Vehicles)
            } else {
                (Factory::Infantry, BuildCategory::Infantry)
            };
            assert_eq!((slot.factory, slot.category), (factory, category));
        }
        assert!(ids(&r4).iter().all(|id| !ROSTER_NAVAL.contains(id)));
        let r5 = catalog(&fs, &rules, country, 5, &["PACK"]);
        let naval = match country.side() {
            Side::Allied => vec!["GAYARD", "DEST"],
            Side::Soviet => vec!["NAYARD", "SUB"],
            Side::Yuri => vec!["YAYARD", "BSUB"],
        };
        assert_eq!(ids(&r5)[..r4.len()], ids(&r4), "{country:?}");
        assert_eq!(ids(&r5)[r4.len()..], naval, "{country:?}");
        assert_eq!(
            (r5[r4.len()].factory, r5[r4.len()].category),
            (Factory::Building, BuildCategory::Structures)
        );
        assert_eq!(
            (r5[r4.len() + 1].factory, r5[r4.len() + 1].category),
            (Factory::Naval, BuildCategory::Vehicles)
        );
        let r6 = catalog(&fs, &rules, country, 6, &["PACK"]);
        assert_eq!(ids(&r6)[..r5.len()], ids(&r5), "{country:?}");
        assert_eq!(ids(&r6)[r5.len()..], bombers, "{country:?}");
        assert!(r6[r5.len()..]
            .iter()
            .all(|slot| slot.factory == Factory::Infantry
                && slot.category == BuildCategory::Infantry));
        let r7 = catalog(&fs, &rules, country, 7, &["PACK"]);
        let hunters: &[&str] = match country.side() {
            Side::Allied => &["ADOG"],
            Side::Soviet => &["DOG", "DRON"],
            Side::Yuri => &["YADOG", "YDOG"],
        };
        assert_eq!(ids(&r7)[..r6.len()], ids(&r6), "{country:?}");
        assert_eq!(ids(&r7)[r6.len()..], *hunters, "{country:?}");
        for slot in &r7[r6.len()..] {
            let drone = slot.id == "DRON";
            assert_eq!(slot.factory == Factory::Vehicle, drone, "{}", slot.id);
            assert_eq!(slot.factory == Factory::Infantry, !drone, "{}", slot.id);
        }
        assert!(ids(&r7).iter().all(|id| !ROSTER_AIRCRAFT.contains(id)));
        let r8 = catalog(&fs, &rules, country, 8, &["PACK"]);
        let air = match country {
            Country::Korea => vec!["BEAG"],
            _ if country.side() == Side::Allied => vec!["ORCA"],
            _ => vec![],
        };
        assert_eq!(ids(&r8)[..r7.len()], ids(&r7), "{country:?}");
        assert_eq!(ids(&r8)[r7.len()..], air, "{country:?}");
        for slot in &r8[r7.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Aircraft, BuildCategory::Vehicles)
            );
        }
        assert!(ids(&r8).iter().all(|id| !ROSTER_FLEET.contains(id)));
        let r9 = catalog(&fs, &rules, country, 9, &["PACK"]);
        let fleet: &[&str] = match country.side() {
            Side::Allied => &["AEGIS"],
            Side::Soviet => &["HYD", "DRED"],
            Side::Yuri => &[],
        };
        assert_eq!(ids(&r9)[..r8.len()], ids(&r8), "{country:?}");
        assert_eq!(ids(&r9)[r8.len()..], *fleet, "{country:?}");
        for slot in &r9[r8.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Naval, BuildCategory::Vehicles)
            );
        }
        assert!(ids(&r9).iter().all(|id| !ROSTER_RADIATION.contains(id)));
        let r10 = catalog(&fs, &rules, country, 10, &["PACK"]);
        let rad: &[&str] = if country == Country::Iraq {
            &["DESO"]
        } else {
            &[]
        };
        assert_eq!(ids(&r10)[..r9.len()], ids(&r9), "{country:?}");
        assert_eq!(ids(&r10)[r9.len()..], *rad, "{country:?}");
        for slot in &r10[r9.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Infantry, BuildCategory::Infantry)
            );
        }
        assert!(ids(&r10).iter().all(|id| !ROSTER_FORTRESS.contains(id)));
        let r11 = catalog(&fs, &rules, country, 11, &["PACK"]);
        let fortress: &[&str] = match country.side() {
            Side::Allied => &["BFRT"],
            Side::Soviet | Side::Yuri => &[],
        };
        assert_eq!(ids(&r11)[..r10.len()], ids(&r10), "{country:?}");
        assert_eq!(ids(&r11)[r10.len()..], *fortress, "{country:?}");
        for slot in &r11[r10.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Vehicle, BuildCategory::Vehicles)
            );
        }
        assert!(ids(&r11).iter().all(|id| !ROSTER_DIVERS.contains(id)));
        let r12 = catalog(&fs, &rules, country, 12, &["PACK"]);
        let divers: &[&str] = match country.side() {
            Side::Allied => &["DLPH"],
            _ => &[],
        };
        assert_eq!(ids(&r12)[..r11.len()], ids(&r11), "{country:?}");
        assert_eq!(ids(&r12)[r11.len()..], *divers, "{country:?}");
        for slot in &r12[r11.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Naval, BuildCategory::Vehicles)
            );
        }
        assert!(ids(&r12).iter().all(|id| !ROSTER_ROBOT.contains(id)));
        let r13 = catalog(&fs, &rules, country, 13, &["PACK"]);
        let robot: &[&str] = match country.side() {
            Side::Allied => &["ROBO"],
            _ => &[],
        };
        assert_eq!(ids(&r13)[..r12.len()], ids(&r12), "{country:?}");
        assert_eq!(ids(&r13)[r12.len()..], *robot, "{country:?}");
        for slot in &r13[r12.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Vehicle, BuildCategory::Vehicles)
            );
        }
        assert!(ids(&r13)
            .iter()
            .all(|id| !ROSTER_HOVER_TRANSPORTS.contains(id)));
        let r14 = catalog(&fs, &rules, country, 14, &["PACK"]);
        let transports: &[&str] = match country.side() {
            Side::Allied => &["LCRF"],
            Side::Soviet => &["SAPC"],
            Side::Yuri => &["YHVR"],
        };
        assert_eq!(ids(&r14)[..r13.len()], ids(&r13), "{country:?}");
        assert_eq!(ids(&r14)[r13.len()..], *transports, "{country:?}");
        for slot in &r14[r13.len()..] {
            assert_eq!(
                (slot.factory, slot.category),
                (Factory::Naval, BuildCategory::Vehicles)
            );
        }
    }
    // Every earlier list is the same list, not only the same names.
    let text = |country, roster, len| {
        let slots = catalog(&fs, &rules, country, roster, &["PACK"]);
        serde_json::to_string(&slots[..len]).unwrap()
    };
    assert_eq!(text(Country::Germany, 0, 5), text(Country::Germany, 1, 5));
    assert_eq!(text(Country::Germany, 0, 5), text(Country::Germany, 2, 5));
    assert_eq!(text(Country::Germany, 1, 8), text(Country::Germany, 2, 8));
    assert_eq!(text(Country::Cuba, 2, 3), text(Country::Cuba, 3, 3));
    assert_eq!(text(Country::Germany, 2, 10), text(Country::Germany, 4, 10));
    assert_eq!(text(Country::Cuba, 3, 5), text(Country::Cuba, 4, 5));
    assert_eq!(text(Country::Germany, 4, 11), text(Country::Germany, 5, 11));
    assert_eq!(text(Country::Yuri, 4, 5), text(Country::Yuri, 5, 5));
    assert_eq!(text(Country::Cuba, 5, 7), text(Country::Cuba, 6, 7));
    assert_eq!(text(Country::Germany, 7, 14), text(Country::Germany, 8, 14));
    assert_eq!(text(Country::Cuba, 6, 8), text(Country::Cuba, 7, 8));
}

#[test]
fn changed_rules_can_withdraw_an_added_vehicle() {
    let fs = AssetFs::from_files(Vec::new());
    let offers = |changes: &str| {
        let slots = catalog(&fs, &authored(changes), Country::Germany, 1, NO_PACK);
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
fn a_map_that_withdraws_a_shipyard_withdraws_its_ship() {
    let fs = AssetFs::from_files(Vec::new());
    let naval = |changes: &str, country: Country| {
        let slots = catalog(&fs, &authored(changes), country, 5, NO_PACK);
        let naval = slots.into_iter().map(|slot| slot.id);
        naval
            .filter(|id| ROSTER_NAVAL.contains(&id.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(naval("", Country::Germany), ["GAYARD", "DEST"]);
    for level in [-1, 0, 11] {
        let changes = format!("[GAYARD]\nTechLevel={level}\n");
        assert!(naval(&changes, Country::Germany).is_empty(), "{level}");
        // The yards of the other sides are not affected.
        assert_eq!(naval(&changes, Country::Cuba), ["NAYARD", "SUB"]);
    }
    // The ship can go alone.
    let changes = "[DEST]\nTechLevel=-1\n";
    assert_eq!(naval(changes, Country::Germany), ["GAYARD"]);
    // The later ships go with their yard too.
    let fleet = |changes: &str, country: Country| {
        catalog(&fs, &authored(changes), country, 9, NO_PACK)
            .into_iter()
            .map(|slot| slot.id)
            .filter(|id| ROSTER_FLEET.contains(&id.as_str()))
            .collect::<Vec<_>>()
    };
    assert_eq!(fleet("", Country::Germany), ["AEGIS"]);
    assert_eq!(fleet("", Country::Cuba), ["HYD", "DRED"]);
    assert!(fleet("[GAYARD]\nTechLevel=-1\n", Country::Germany).is_empty());
    assert!(fleet("[NAYARD]\nTechLevel=-1\n", Country::Cuba).is_empty());
    let diver = |changes: &str| {
        let slots = catalog(&fs, &authored(changes), Country::Germany, 12, NO_PACK);
        slots.iter().any(|slot| slot.id == "DLPH")
    };
    assert!(diver(""));
    assert!(!diver("[GAYARD]\nTechLevel=-1\n"));
}

#[test]
fn changed_rules_can_withdraw_or_alter_an_added_infantry() {
    let fs = AssetFs::from_files(Vec::new());
    let slot_of = |changes: &str, country: Country, id: &str| {
        catalog(&fs, &authored(changes), country, 2, NO_PACK)
            .into_iter()
            .find(|slot| slot.id == id)
    };
    assert_eq!(slot_of("", Country::Germany, "TANY").unwrap().cost, 1500);
    assert_eq!(
        slot_of("[TANY]\nCost=2200\n", Country::Germany, "TANY")
            .unwrap()
            .cost,
        2200
    );
    for change in [
        "TechLevel=11",
        "TechLevel=-1",
        "Owner=Russians",
        "RequiredHouses=Americans",
        "ForbiddenHouses=Germans",
        "Cost=-1",
    ] {
        assert!(
            slot_of(&format!("[TANY]\n{change}\n"), Country::Germany, "TANY").is_none(),
            "{change}"
        );
    }
    // An add-on can turn one into a vehicle. Only its own slot is left then.
    let vehicle = authored("[InfantryTypes]\n2=OTHER\n[VehicleTypes]\n10=GHOST\n");
    for (pack, factories) in [(NO_PACK, vec![]), (&["GHOST"], vec![Factory::Vehicle])] {
        let slots = catalog(&fs, &vehicle, Country::Germany, 2, pack);
        let found: Vec<_> = (slots.iter().filter(|slot| slot.id == "GHOST"))
            .map(|slot| slot.factory)
            .collect();
        assert_eq!(found, factories);
    }
}

#[test]
fn a_pack_that_adds_the_same_vehicle_offers_it_once_in_its_own_slot() {
    let fs = AssetFs::from_files(Vec::new());
    let rules = authored("");
    let pack = ["MGTK", "TNKD"];
    let old = catalog(&fs, &rules, Country::Germany, 0, &pack);
    let mid = catalog(&fs, &rules, Country::Germany, 1, &pack);
    let new = catalog(&fs, &rules, Country::Germany, 2, &pack);
    assert_eq!(ids(&mid)[..old.len()], ids(&old));
    assert_eq!(ids(&mid)[old.len()..], ["AMCV"]);
    assert_eq!(ids(&new)[..mid.len()], ids(&mid));
    assert_eq!(ids(&new)[mid.len()..], ["TANY", "GHOST"]);
    for id in pack {
        assert_eq!(ids(&new).iter().filter(|slot| **slot == id).count(), 1);
    }
}

#[test]
fn an_earlier_slot_for_an_added_infantry_keeps_its_place_and_appears_once() {
    let fs = AssetFs::from_files(Vec::new());
    // An add-on or map marking TANY as an engineer gives it a specialist slot before roster 2.
    let rules = authored("[TANY]\nEngineer=yes\n");
    let r1 = catalog(&fs, &rules, Country::Germany, 1, NO_PACK);
    let r2 = catalog(&fs, &rules, Country::Germany, 2, NO_PACK);
    let tany_r1 = r1.iter().position(|slot| slot.id == "TANY").unwrap();
    let tany_r2 = r2.iter().position(|slot| slot.id == "TANY").unwrap();
    assert_eq!(tany_r2, tany_r1);
    assert_eq!(ids(&r2).iter().filter(|id| **id == "TANY").count(), 1);
    assert_eq!(ids(&r2)[r1.len()..], ["GHOST"]);
}

#[test]
fn changed_rules_can_withdraw_or_deduplicate_roster_3_types() {
    let fs = AssetFs::from_files(Vec::new());
    let slot_of = |changes: &str, country: Country, id: &str, pack: &[&str]| {
        catalog(&fs, &authored(changes), country, 3, pack)
            .into_iter()
            .find(|slot| slot.id == id)
    };
    assert_eq!(
        slot_of("", Country::Russia, "V3", NO_PACK).unwrap().cost,
        800
    );
    assert_eq!(
        slot_of("", Country::Cuba, "TERROR", NO_PACK).unwrap().cost,
        200
    );
    assert_eq!(
        slot_of("", Country::Libya, "DTRUCK", NO_PACK).unwrap().cost,
        1500
    );
    for (country, id) in [
        (Country::Russia, "V3"),
        (Country::Cuba, "TERROR"),
        (Country::Libya, "DTRUCK"),
    ] {
        for change in ["TechLevel=11", "TechLevel=-1", "Owner=Americans", "Cost=-1"] {
            assert!(
                slot_of(&format!("[{id}]\n{change}\n"), country, id, NO_PACK).is_none(),
                "{id} {change}"
            );
        }
    }
    // An add-on pack listing V3 or DTRUCK gives it one slot in the pack position.
    let libya = catalog(&fs, &authored(""), Country::Libya, 3, &["V3", "DTRUCK"]);
    assert_eq!(ids(&libya).iter().filter(|id| **id == "V3").count(), 1);
    assert_eq!(ids(&libya).iter().filter(|id| **id == "DTRUCK").count(), 1);
    // A Terrorist marked Engineer=yes keeps its specialist slot and appears once.
    let cuba = catalog(
        &fs,
        &authored("[TERROR]\nEngineer=yes\n"),
        Country::Cuba,
        3,
        NO_PACK,
    );
    assert_eq!(ids(&cuba).iter().filter(|id| **id == "TERROR").count(), 1);
}

#[test]
fn an_override_on_an_earlier_type_leaves_the_setup_key_of_older_lists_alone() {
    let fs = AssetFs::from_files(Vec::new());
    let key = |rules: &Rules, roster| {
        let slots = catalog(&fs, rules, Country::Germany, roster, &["PACK"]);
        let kinds: Vec<String> = slots.iter().map(|s| s.id.clone()).collect();
        for id in ["MTNK", "PACK", "GAPOWR"] {
            assert!(kinds.iter().any(|kind| kind == id), "{id} in {roster}");
        }
        assert_eq!(kinds.iter().any(|kind| kind == "TNKD"), roster >= 1);
        setup_fingerprint(&Sim::new(1), &slots, &kinds, &[]).unwrap()
    };
    let plain = authored("");
    let changed = authored(
        "[MTNK]\nPrerequisiteOverride=CAWA2A\n[TNKD]\nPrerequisiteOverride=CAWA2A\n\
         [PACK]\nPrerequisiteOverride=CAWA2A\n[GAPOWR]\nPrerequisiteOverride=CAWA2A\n",
    );
    for roster in [0, 1] {
        assert_eq!(key(&plain, roster), key(&changed, roster), "{roster}");
    }
    assert_ne!(key(&plain, 2), key(&changed, 2));
}

#[test]
fn prerequisite_override_opens_a_slot_with_any_listed_building() {
    let fs = AssetFs::from_files(Vec::new());
    let rules = authored("");
    let slots = catalog(&fs, &rules, Country::America, 2, NO_PACK);
    let ghost = slots.iter().position(|s| s.id == "GHOST").unwrap();
    let mut kinds: Vec<String> = slots.iter().map(|s| s.id.clone()).collect();
    let gapile = intern(&mut kinds, "GAPILE");
    let cawa2b = intern(&mut kinds, "CAWA2B");
    let sim = Sim::new(1);
    let setup_hash = setup_fingerprint(&sim, &slots, &kinds, &[]).unwrap();
    let mut session = Session {
        still_walls: Vec::new(),
        credit_counter: Default::default(),
        animations: Default::default(),
        sound_history: Default::default(),
        blast_kinds: vec![false; kinds.len()],
        sink_kinds: vec![false; kinds.len()],
        effect_history: Default::default(),
        particles: Default::default(),
        particle_sources: Default::default(),
        reselected: Default::default(),
        powered_loops: Default::default(),
        construction: Default::default(),
        wind_ups: Default::default(),
        bunker_walls: Default::default(),
        repairs: Default::default(),
        hover_visuals: Default::default(),
        initial_id_limit: sim.next_id_peek(),
        civilian_sites: Vec::new(),
        building_ui: Default::default(),
        transport_rules: None,
        engineer_rules: None,
        garrison_rules: Vec::new(),
        garrison_fire: None,
        garrison_red: yr_rules::Decimal::QUARTER,
        map_unit_houses: Default::default(),
        match_config: MatchConfig::default(),
        owner_colors: [[170; 3]; 4],
        color_palette: [[170; 3]; 8],
        start_options: StartOptions::default(),
        sim,
        outcome: Outcome::Ongoing,
        had_enemy: false,
        buildables: slots,
        force_shield_cameo: None,
        device_alerts: Default::default(),
        power_labels: Default::default(),
        power_cameos: Default::default(),
        curtain_color: None,
        force_shield_flash: Default::default(),
        deployments: Vec::new(),
        stances: HashMap::new(),
        sidebar_art: Default::default(),
        radar: Default::default(),
        explored_terrain_fog: true,
        blended_fog: true,
        selection: None,
        cursor_art: Default::default(),
        bomb_art: None,
        services: Default::default(),
        kind_classes: vec![None; kinds.len()],
        kinds,
        prerequisite_groups: vec![("RADAR".into(), vec!["AMRADR".into()])],
        prerequisite_proc_alternates: Vec::new(),
        seed: 1,
        setup_hash,
        source_map: None,
    };
    assert!(!session.prerequisites_met(ghost));
    assert!(!session.can_build(ghost));
    // Owning the override building alone satisfies prerequisites, though training still needs a barracks.
    let pentagon = session.sim.next_id_peek();
    session.step(&[Command::PlaceBuilding {
        kind: cawa2b,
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
    assert!(session.prerequisites_met(ghost));
    assert!(!session.can_build(ghost));
    // An order without a barracks would wait for one for good, with either start.
    for mobile_start in [true, false] {
        session.match_config.mobile_start = mobile_start;
        assert!(session.produce(ghost).is_none(), "{mobile_start}");
    }
    // With a barracks and the override building (no radar), the slot is buildable.
    session.step(&[Command::PlaceBuilding {
        kind: gapile,
        x: 4,
        y: 1,
        w: 1,
        h: 1,
        hp: 500,
        armor: 0,
        power: 0,
        owner: PLAYER,
        role: Role::Barracks,
    }]);
    assert!(session.prerequisites_met(ghost));
    assert!(session.can_build(ghost));
    for mobile_start in [true, false] {
        session.match_config.mobile_start = mobile_start;
        assert!(session.produce(ghost).is_some(), "{mobile_start}");
    }
    // Losing the override building closes the slot again.
    session.step(&[Command::Destroy { id: pentagon }]);
    assert!(!session.prerequisites_met(ghost));
    assert!(!session.can_build(ghost));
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
        let new = catalog(&fs, &rules, country, 1, NO_PACK);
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

#[test]
fn installed_rules_offer_the_four_infantry_with_icons_limits_and_prerequisites() {
    let Some(directory) = installed() else { return };
    let fs = AssetFs::open(&directory).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    type ExpectedInfantry<'a> = (&'a str, &'a str, i64, Option<i64>, &'a [&'a str]);
    for country in Country::ALL {
        let r0 = catalog(&fs, &rules, country, 0, NO_PACK);
        let r1 = catalog(&fs, &rules, country, 1, NO_PACK);
        let r2 = catalog(&fs, &rules, country, 2, NO_PACK);
        let expected: &[ExpectedInfantry<'_>] = match country.side() {
            Side::Allied => &[
                ("TANY", "Tanya", 1500, Some(1), &["GAPILE", "GATECH"]),
                ("GHOST", "SEAL", 1000, None, &["GAPILE", "RADAR"]),
            ],
            Side::Soviet => &[("BORIS", "Boris", 1500, Some(1), &["NAHAND", "NATECH"])],
            Side::Yuri => &[("VIRUS", "Virus", 700, None, &["YABRCK", "RADAR"])],
        };
        assert_eq!(ids(&r1)[..r0.len()], ids(&r0), "{country:?}");
        assert_eq!(ids(&r2)[..r1.len()], ids(&r1), "{country:?}");
        assert_eq!(r2.len(), r1.len() + expected.len(), "{country:?}");
        for (slot, (id, name, cost, limit, needs)) in r2[r1.len()..].iter().zip(expected) {
            assert_eq!((slot.id.as_str(), slot.cost), (*id, *cost), "{country:?}");
            assert_eq!(slot.name, *name, "{id}");
            assert_eq!(slot.factory, Factory::Infantry);
            assert_eq!(slot.category, BuildCategory::Infantry);
            assert_eq!(slot.prerequisite, *needs);
            assert_eq!(rules.techno(id).unwrap().build_limit, *limit, "{id}");
            let (w, h, _) = slot.cameo.as_ref().expect("an icon");
            assert_eq!((*w, *h), (60, 48), "{id}");
            for token in &slot.prerequisite {
                let from = first_catalog_id(&rules, &r2, token)
                    .unwrap_or_else(|| panic!("{country:?} cannot build {token} for {id}"));
                assert!(r2.iter().any(|slot| slot.id == from));
            }
        }
    }
}

#[test]
fn installed_rules_offer_v3_terrorist_and_demo_truck_with_icons_and_prerequisites() {
    let Some(directory) = installed() else { return };
    let fs = AssetFs::open(&directory).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    type Expected<'a> = (&'a str, &'a str, Factory, i64, &'a [&'a str]);
    for country in Country::ALL {
        let r2 = catalog(&fs, &rules, country, 2, NO_PACK);
        let r3 = catalog(&fs, &rules, country, 3, NO_PACK);
        let expected: &[Expected<'_>] = match country {
            Country::Russia | Country::Iraq => &[(
                "V3",
                "V3 Launcher",
                Factory::Vehicle,
                800,
                &["NAWEAP", "NARADR"],
            )],
            Country::Cuba => &[
                (
                    "V3",
                    "V3 Launcher",
                    Factory::Vehicle,
                    800,
                    &["NAWEAP", "NARADR"],
                ),
                (
                    "TERROR",
                    "Terrorist",
                    Factory::Infantry,
                    200,
                    &["NAHAND", "RADAR"],
                ),
            ],
            Country::Libya => &[
                (
                    "V3",
                    "V3 Launcher",
                    Factory::Vehicle,
                    800,
                    &["NAWEAP", "NARADR"],
                ),
                (
                    "DTRUCK",
                    "Demolition Truck",
                    Factory::Vehicle,
                    1500,
                    &["NAWEAP", "RADAR"],
                ),
            ],
            _ => &[],
        };
        assert_eq!(ids(&r3)[..r2.len()], ids(&r2), "{country:?}");
        assert_eq!(r3.len(), r2.len() + expected.len(), "{country:?}");
        for (slot, (id, name, factory, cost, needs)) in r3[r2.len()..].iter().zip(expected) {
            assert_eq!((slot.id.as_str(), slot.cost), (*id, *cost), "{country:?}");
            assert_eq!(slot.name, *name, "{id}");
            assert_eq!(slot.factory, *factory, "{id}");
            assert_eq!(slot.prerequisite, *needs, "{id}");
            let (w, h, _) = slot.cameo.as_ref().expect("an icon");
            assert_eq!((*w, *h), (60, 48), "{id}");
            for token in &slot.prerequisite {
                let from = first_catalog_id(&rules, &r3, token)
                    .unwrap_or_else(|| panic!("{country:?} cannot build {token} for {id}"));
                assert!(r3.iter().any(|slot| slot.id == from));
            }
        }
    }
}

#[test]
fn installed_rules_offer_the_two_mind_controllers_last() {
    let Some(directory) = installed() else { return };
    let fs = AssetFs::open(&directory).unwrap();
    let rules = Rules::load(
        &fs.read_ini("RULESMD.INI").unwrap(),
        &fs.read_ini("ARTMD.INI").unwrap(),
    );
    for country in Country::ALL {
        let before = catalog(&fs, &rules, country, 3, NO_PACK);
        let new = catalog(&fs, &rules, country, 4, NO_PACK);
        // The rules let every country train the clone. The others need the
        // barracks and the sensor of Yuri's side first.
        let clone = ("YURI", "Yuri Clone", 800, &["YABRCK", "NAPSIS"]);
        let tank = ("MIND", "Master Mind", 1750, &["YAWEAP", "YATECH"]);
        let expected = match country.side() {
            Side::Yuri => vec![clone, tank],
            _ => vec![clone],
        };
        assert_eq!(ids(&new)[..before.len()], ids(&before), "{country:?}");
        assert_eq!(new.len(), before.len() + expected.len(), "{country:?}");
        for (slot, (id, name, cost, needs)) in new[before.len()..].iter().zip(expected) {
            assert_eq!((slot.id.as_str(), slot.cost), (id, cost), "{country:?}");
            assert_eq!(slot.name, name);
            assert_eq!(slot.prerequisite, *needs);
            let (w, h, _) = slot.cameo.as_ref().expect("an icon");
            assert_eq!((*w, *h), (60, 48), "{id}");
            for token in needs {
                let here = first_catalog_id(&rules, &new, token).is_some();
                assert_eq!(here, country == Country::Yuri, "{country:?} {token}");
            }
        }
    }
}

#[test]
fn installed_infantry_firing_points_follow_primary_fire_flh() {
    let Some(directory) = installed() else { return };
    let root = directory.to_str().unwrap();
    for (country, id, expected_flh) in [
        (Country::America, "TANY", [100, 0, 100]),
        (Country::America, "GHOST", [100, 0, 100]),
        (Country::Russia, "BORIS", [100, 0, 100]),
        (Country::Yuri, "VIRUS", [80, 0, 85]),
    ] {
        let mut config = MatchConfig::default();
        config.players[0].country = country;
        let s = load_with_config(root, MAP, 42, Default::default(), config).unwrap();
        let kind = slot(&s, id) as u16;
        let gun = crate::effects::Gun {
            mode: None,
            secondary: false,
            elite: false,
        };
        for facing in (0..=224u8).step_by(32) {
            let (_, got) = s
                .particle_sources
                .muzzles
                .point(kind, facing, gun, false, [0; 2])
                .unwrap_or_else(|| panic!("no muzzle for {id}"));
            let want = yr_render::tilted_firing_offset(facing, expected_flh, [0; 2]);
            assert_eq!(got, want, "{id} facing {facing}");
        }
    }
}

/// Drives an installed Battle Fortress over an open field with the installed
/// rules, then checks omni-crusher setup on roster 10 and roster 9.
#[test]
fn an_installed_battle_fortress_drives_over_all_but_the_resistant_types() {
    use yr_sim::{Event, OWNER_ENEMY, OWNER_PLAYER};
    let Some(directory) = installed() else { return };
    let inputs = Inputs::open(&directory, MAP);
    let kinds = ["BFRT", "HTNK", "SHK", "E2", "SMCV"].map(String::from);
    let centre = |cell: i32| Fix::from_int(cell) + Fix::from_raw(128);
    let drive = |omni: bool| {
        let mut sim = Sim::new(42);
        sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 24, 12));
        sim.set_field_timing(vec![5, 5, 0, 0, 5]);
        sim.configure_crushing(&kinds, &inputs.rules);
        if omni {
            sim.configure_omni_crushing(&kinds, &inputs.rules);
        }
        let mut commands = Vec::new();
        for (kind, x) in [(0u16, 2), (1, 5), (2, 8), (3, 11), (4, 14)] {
            let id = u32::from(kind) + 1;
            let foot = matches!(kind, 2 | 3);
            commands.extend([
                Command::Spawn {
                    kind,
                    x: centre(x),
                    y: centre(5),
                    loco: if foot { Loco::Foot } else { Loco::Track },
                    speed: Fix::from_raw(102),
                    hp: 600,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: if kind == 0 { OWNER_PLAYER } else { OWNER_ENEMY },
                },
                Command::SetMapUnitFacing { id, facing: 64 },
            ]);
        }
        sim.step(&commands);
        sim.drain_events();
        sim.step(&[Command::Move {
            id: 1,
            x: centre(18),
            y: centre(5),
        }]);
        let mut run_over = Vec::new();
        for _ in 0..400 {
            run_over.extend(sim.drain_events().into_iter().filter_map(|e| match e {
                Event::Crushed { kind, by: 1, .. } => Some(kinds[usize::from(kind)].as_str()),
                _ => None,
            }));
            sim.step(&[]);
        }
        let left: Vec<u16> = sim.units().iter().map(|u| u.kind).collect();
        (left, run_over)
    };
    // The Tesla Trooper says Crushable=no, and the MCV resists.
    assert_eq!(drive(true), (vec![0, 4], vec!["HTNK", "SHK", "E2"]));
    // Without the rule it steers around the tank and misses everyone.
    assert_eq!(drive(false), (vec![0, 1, 2, 3, 4], vec![]));
    // Roster 10 puts BFRT (OmniCrusher=yes) on America's build list.
    // Roster 9 has no omni-crusher until a rule patches one in.
    let mut inputs = inputs;
    let current = build(&mut inputs, &MatchConfig::default(), older_setups(false)[0]);
    assert!(current.sim.crushes_with_omni_crushers());
    let roster_9 = MatchConfig {
        roster: 9,
        ..MatchConfig::default()
    };
    for (patch, omni) in [("", false), ("[MTNK]\nOmniCrusher=yes\n", true)] {
        inputs.rules_ini.merge_from(&IniFile::parse(patch));
        inputs.rules = Rules::load(&inputs.rules_ini, &inputs.art_ini);
        let session = build(&mut inputs, &roster_9, older_setups(false)[0]);
        assert_eq!(session.sim.crushes_with_omni_crushers(), omni);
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
    naval: bool,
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
        naval: false,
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
            omni_crushing: true,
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
            diving: false,
            depot_repairs: false,
            naval: older.naval,
            fleet: false,
            rocket_aim: false,
            parasites: false,
            air: false,
            attack_move_ranges: false,
            stationary_guards: false,
            passing_fire: false,
            unit_orders: false,
            open_topped: false,
            tank_bunkers: false,
            suicide_rules: false,
            ground_fire: false,
            support_buildings: false,
            mind_control: false,
            vision: false,
            demolitions: false,
            walls: false,
            wall_shots: false,
            radiation: false,
            hover: false,
            powered: false,
            vehicle_transports: false,
            scores: false,
            force_shield: true,
            powers: Some(true),
            walk_out: true,
            roll_out: true,
            legacy_auto_starts: false,
            layout: older.layout,
            legacy_terrain: older.legacy_terrain,
            shared_forces: true,
            engineer_slots: older.engineer_slots,
            config,
            addon_vehicles: &addon_vehicles,
            pack: &addon_vehicles,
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
    for roster in [0u8, 1u8, 2u8] {
        let mut keys = HashSet::new();
        for (index, older) in older_setups(pack).into_iter().enumerate() {
            // A prebuilt base has no starting layout to vary.
            if !mobile_start && (1..5).contains(&index) {
                continue;
            }
            // Rosters 1 and 2 only existed with the current layout.
            if roster >= 1 && index > 0 {
                continue;
            }
            let mut config = if computers == 2 {
                MatchConfig::free_for_all()
            } else {
                MatchConfig::default()
            };
            config.roster = roster;
            config.mobile_start = mobile_start;
            config.players[0].country = if roster == 2 {
                Country::Cuba
            } else {
                Country::Germany
            };
            let mut session = build(&mut inputs, &config, older);
            keys.insert(session.setup_hash);
            session.start_options = StartOptions::default();
            session.match_config = config;
            session.source_map = Some(map.to_owned());
            session.step(&[]);
            session.step(&[]);
            let saved = snapshot::encode(&session).unwrap();
            let text = String::from_utf8_lossy(&saved);
            if roster == 0 {
                assert!(!text.contains("\"roster\""));
            } else {
                assert!(text.contains(&format!("\"roster\":{roster}")));
            }
            std::fs::write(&path, &saved).unwrap();
            let loaded = snapshot::load(directory.to_str().unwrap(), map, &path)
                .unwrap_or_else(|error| panic!("roster {roster} setup {index}: {error}"));
            assert_eq!(
                loaded.setup_hash, session.setup_hash,
                "roster {roster} setup {index}"
            );
            assert_eq!(loaded.kinds, session.kinds, "roster {roster} setup {index}");
            if roster < 2 {
                assert_eq!(
                    ids(&loaded.buildables).contains(&"MGTK"),
                    roster >= 1,
                    "roster {roster} setup {index}"
                );
                assert!(
                    !ids(&loaded.buildables).contains(&"TANY")
                        && !ids(&loaded.buildables).contains(&"GHOST"),
                    "roster {roster} setup {index}"
                );
            } else {
                assert!(ids(&loaded.buildables).contains(&"BORIS"));
                assert!(
                    !ids(&loaded.buildables).contains(&"V3")
                        && !ids(&loaded.buildables).contains(&"TERROR"),
                    "roster {roster} setup {index}"
                );
            }
            assert!(!loaded.sim.has_suicide_rules());
            // Loading a save from before transports gives it their rules.
            session
                .sim
                .restore_transports(loaded.transport_rules.as_ref());
            assert!(
                snapshot::encode(&loaded).unwrap() == snapshot::encode(&session).unwrap(),
                "roster {roster} setup {index}"
            );
        }
        println!("roster {roster}: {} different setup keys", keys.len());
        // Different setups, so a save needs its own candidate.
        if roster == 0 {
            let least = [[4, 6], [3, 4]][usize::from(!mobile_start)][usize::from(pack)];
            assert!(keys.len() >= least, "roster {roster}: {}", keys.len());
        } else {
            assert_eq!(keys.len(), 1, "roster {roster}");
        }
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_save_still_loads_after_an_addon_vehicle_is_installed() {
    let Some(directory) = installed() else { return };
    let install = PackInstall::new("roster-pack-later", &directory);
    let (plain, packed) = (directory.to_str().unwrap(), install.0.to_str().unwrap());
    let path =
        std::env::temp_dir().join(format!("openyr-pack-later-{}.oyrsave", std::process::id()));
    // One map with water, where the ships are on offer, and one without.
    // A mobile start has starting layouts of its own.
    for (map, country, mobile_start) in [
        ("AMAZON.MMX", Country::Germany, false),
        ("AMAZON.MMX", Country::Russia, true),
        (MAP, Country::Russia, false),
        (MAP, Country::Germany, true),
    ] {
        let mut config = MatchConfig {
            mobile_start,
            ..Default::default()
        };
        config.players[0].country = country;
        let mut start = load_with_config(plain, map, 42, Default::default(), config).unwrap();
        start.step(&[]);
        snapshot::save(&start, &path).unwrap();
        let loaded = snapshot::load(packed, map, &path).unwrap();
        assert_eq!(loaded.setup_hash, start.setup_hash, "{map} {mobile_start}");
        assert_eq!(ids(&loaded.buildables), ids(&start.buildables), "{map}");
        assert_eq!(
            snapshot::encode(&loaded).unwrap(),
            snapshot::encode(&start).unwrap()
        );
        // A restart from the loaded save keeps the list it had.
        let again = load_with_map_and_rules(
            packed,
            map,
            loaded.seed(),
            loaded.start_options,
            loaded.match_config.clone(),
            loaded.restart_mode(),
            &|| false,
        )
        .unwrap()
        .session;
        assert_eq!(ids(&again.buildables), ids(&start.buildables), "{map}");
        assert_eq!(again.setup_hash, start.setup_hash, "{map}");
    }
    std::fs::remove_file(&path).unwrap();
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
    // This map switches the shipyards off, so it offers no ship either.
    assert_eq!(
        ids[ids.len() - 10..],
        ["TNKD", "MGTK", "AMCV", "TANY", "GHOST", "YURI", "ADOG", "ORCA", "BFRT", "ROBO"]
    );
}

#[test]
fn a_new_match_keeps_the_longer_list_through_saves_and_restarts() {
    let Some(directory) = installed() else { return };
    let root = directory.to_str().unwrap();
    let path =
        std::env::temp_dir().join(format!("openyr-roster-new-{}.oyrsave", std::process::id()));
    for (country, roster, mobile_start) in [
        (Country::Yuri, 0, true),
        (Country::Yuri, 1, true),
        (Country::Yuri, 2, true),
        (Country::Yuri, 3, true),
        (Country::Yuri, 4, true),
        (Country::Yuri, CURRENT_ROSTER, true),
        (Country::Cuba, 3, true),
        (Country::Cuba, 4, true),
        (Country::Cuba, 5, true),
        (Country::Cuba, 2, true),
        (Country::Cuba, CURRENT_ROSTER, true),
        (Country::Libya, CURRENT_ROSTER, false),
        (Country::Iraq, 9, true),
        (Country::Iraq, CURRENT_ROSTER, true),
        (Country::Korea, 7, true),
        (Country::Korea, 8, true),
        (Country::Korea, CURRENT_ROSTER, true),
    ] {
        let mut config = MatchConfig {
            roster,
            mobile_start,
            ..Default::default()
        };
        config.players[0].country = country;
        let start = load_with_config(root, MAP, 7, Default::default(), config).unwrap();
        // This map switches the shipyards off.
        assert!(ids(&start.buildables)
            .iter()
            .all(|id| !ROSTER_NAVAL.contains(id) && !ROSTER_FLEET.contains(id)));
        if country == Country::Yuri {
            assert_eq!(ids(&start.buildables).contains(&"YTNK"), roster >= 1);
            assert_eq!(ids(&start.buildables).contains(&"VIRUS"), roster >= 2);
            for id in ["YURI", "MIND"] {
                assert_eq!(ids(&start.buildables).contains(&id), roster >= 4, "{id}");
            }
            assert_eq!(ids(&start.buildables).contains(&"YADOG"), roster >= 7);
        } else if country == Country::Cuba {
            assert_eq!(ids(&start.buildables).contains(&"V3"), roster >= 3);
            assert_eq!(ids(&start.buildables).contains(&"DRON"), roster >= 7);
            assert_eq!(ids(&start.buildables).contains(&"TERROR"), roster >= 3);
            assert_eq!(ids(&start.buildables).contains(&"IVAN"), roster >= 6);
        } else if country == Country::Korea {
            assert_eq!(ids(&start.buildables).contains(&"BEAG"), roster >= 8);
            assert!(!ids(&start.buildables).contains(&"ORCA"));
        } else if country == Country::Iraq {
            assert_eq!(ids(&start.buildables).contains(&"DESO"), roster >= 10);
            assert_eq!(ids(&start.buildables).contains(&"V3"), roster >= 3);
            assert_eq!(ids(&start.buildables).contains(&"IVAN"), roster >= 6);
            assert_eq!(ids(&start.buildables).contains(&"DRON"), roster >= 7);
        } else {
            assert_eq!(ids(&start.buildables).contains(&"V3"), roster >= 3);
            assert_eq!(ids(&start.buildables).contains(&"DRON"), roster >= 7);
            assert_eq!(ids(&start.buildables).contains(&"DTRUCK"), roster >= 3);
            assert_eq!(ids(&start.buildables).contains(&"IVAN"), roster >= 6);
        }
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
        (Country::Germany, "BFRT", "GATECH"),
        (Country::Germany, "AMCV", "GADEPT"),
        (Country::Germany, "TANY", "GATECH"),
        (Country::Germany, "GHOST", "AMRADR"),
        (Country::Germany, "GHOST", "GAAIRC"),
        (Country::Germany, "GHOST", "CAWA2A"),
        (Country::Russia, "TTNK", "NARADR"),
        (Country::Russia, "SMCV", "NADEPT"),
        (Country::Russia, "BORIS", "NATECH"),
        (Country::Russia, "V3", "NARADR"),
        (Country::Cuba, "TERROR", "NARADR"),
        (Country::Libya, "DTRUCK", "NARADR"),
        (Country::Iraq, "DESO", "NARADR"),
        (Country::Yuri, "PCV", "YAGRND"),
        (Country::Yuri, "YTNK", "YAWEAP"),
        (Country::Yuri, "VIRUS", "NAPSIS"),
        (Country::Yuri, "YURI", "NAPSIS"),
        (Country::Yuri, "MIND", "YATECH"),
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
    for country in [
        Country::Germany,
        Country::Russia,
        Country::Cuba,
        Country::Libya,
        Country::Yuri,
    ] {
        let trace = |roster| {
            let mut config = MatchConfig {
                roster,
                ..Default::default()
            };
            config.players[1].country = country;
            let mut s = load_with_config(root, MAP, 42, Default::default(), config).unwrap();
            let offered: Vec<String> = (s.sim.ai().unwrap().offered())
                .map(|(_, kind)| s.kinds[usize::from(kind)].clone())
                .collect();
            let mut produced = Vec::new();
            for _ in 0..300 {
                s.step(&[]);
                for event in s.sim.drain_events() {
                    if let yr_sim::Event::Produced { id, kind } = event {
                        if s.sim.units().iter().any(|u| u.id == id && u.owner == ENEMY) {
                            produced.push((s.sim.tick(), s.kinds[usize::from(kind)].clone()));
                        }
                    }
                }
            }
            let saved: serde_json::Value =
                serde_json::from_slice(&s.sim.save_bytes().unwrap()[12..]).unwrap();
            (offered, produced, saved["rng"].clone())
        };
        let r0 = trace(0);
        assert!(r0.0.contains(&country.side().force()[2].to_string()));
        assert_eq!(trace(1), r0, "{country:?} roster 1");
        assert_eq!(trace(2), r0, "{country:?} roster 2");
        assert_eq!(trace(3), r0, "{country:?} roster 3");
        assert_eq!(trace(4), r0, "{country:?} roster 4");
        assert_eq!(trace(5), r0, "{country:?} roster 5");
        assert_eq!(
            trace(CURRENT_ROSTER),
            r0,
            "{country:?} roster {CURRENT_ROSTER}"
        );
    }
}

/// Ships that a map puts down used to be vehicles on land.
#[test]
fn an_older_match_keeps_the_ships_of_its_map_as_they_were() {
    let Some(directory) = installed() else { return };
    let mut inputs = Inputs::open(&directory, "AMAZON.MMX");
    let setup = older_setups(false)[0];
    let config = MatchConfig::default();
    let grid = (build(&mut inputs, &config, setup).sim.terrain().cloned()).unwrap();
    let cells = (0..grid.width()).flat_map(|x| (0..grid.height()).map(move |y| (x, y)));
    let (x, y) = cells
        .map(|(x, y)| grid.cell_at_local(x, y))
        .find(|&(x, y)| grid.supports_water_foundation(x, y, 4, 4))
        .unwrap();
    inputs.map.units.push(yr_formats::MapObject {
        owner: "Neutral".into(),
        kind: "DEST".into(),
        health: 256,
        x,
        y,
        facing: None,
    });
    let mut load = |naval| build(&mut inputs, &config, Older { naval, ..setup });
    let (older, new) = (load(false), load(true));
    let loco = |session: &Session| {
        let mut units = session.sim.units().iter();
        let ship = units.find(|u| session.kinds[usize::from(u.kind)] == "DEST");
        ship.unwrap().loco
    };
    assert_eq!((loco(&older), loco(&new)), (Loco::Track, Loco::Ship));
    // One key for both, so that a new setup still recognises an older save.
    assert_eq!(older.setup_hash, new.setup_hash);
}
