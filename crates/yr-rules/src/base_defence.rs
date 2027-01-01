//! The defences a computer plans around its base, by side, and how closely it
//! reads the force it faces. Only the keys are read here. The match decides
//! which buildings and values it can use.
use crate::{int, list};
use yr_formats::{IniFile, IniSection};

/// One side's list and how many of it to plan at each difficulty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideDefences {
    pub buildings: Vec<String>,
    pub counts: Levels,
}

/// A value for each difficulty, hardest first. A value that is missing or is
/// not a whole number keeps its place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Levels([Option<i64>; 3]);

impl Levels {
    pub fn get(&self, level: usize) -> Option<i64> {
        self.0.get(level).copied().flatten()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseDefences {
    pub allied: SideDefences,
    pub soviet: SideDefences,
    pub third: SideDefences,
    /// `[AI] AIForcePredictionFudge` in percent, either way.
    pub force_fudge: Levels,
    /// `[AI] PowerSurplus`: build plants until this much is spare.
    pub power_surplus: Option<i64>,
}

pub(crate) fn load(rules: &IniFile) -> BaseDefences {
    let general = rules.section("General");
    let ai = rules.section("AI");
    let levels = |section: Option<&IniSection>, key: &str| {
        let mut values = section.and_then(|s| s.get(key)).unwrap_or("").split(',');
        Levels([(); 3].map(|()| values.next()?.trim().parse().ok()))
    };
    let side = |name: &str| SideDefences {
        buildings: list(ai, &format!("{name}BaseDefenses")),
        counts: levels(general, &format!("{name}BaseDefenseCounts")),
    };
    BaseDefences {
        allied: side("Allied"),
        soviet: side("Soviet"),
        third: side("Third"),
        force_fudge: levels(ai, "AIForcePredictionFudge"),
        power_surplus: int(ai, "PowerSurplus"),
    }
}

#[cfg(test)]
mod tests {
    use crate::Rules;
    use yr_formats::IniFile;

    fn read(text: &str) -> Rules {
        Rules::load(&IniFile::parse(text), &IniFile::default())
    }

    #[test]
    fn each_side_names_its_buildings_and_a_count_for_each_difficulty() {
        let rules = read(
            "[General]\nAlliedBaseDefenseCounts=9,8,7 ; h,m,e\nSovietBaseDefenseCounts=6,5,4\n\
             ThirdBaseDefenseCounts=3,2,1\n[AI]\nAlliedBaseDefenses=Pill, Coil\n\
             SovietBaseDefenses=Gun\nThirdBaseDefenses=Tower\nAIForcePredictionFudge=5,25,80\n\
             PowerSurplus=50",
        );
        let d = &rules.globals.base_defences;
        assert_eq!(d.allied.buildings, ["Pill", "Coil"]);
        assert_eq!(d.soviet.buildings, ["Gun"]);
        assert_eq!(d.third.buildings, ["Tower"]);
        for (side, counts) in [
            (&d.allied, [9, 8, 7]),
            (&d.soviet, [6, 5, 4]),
            (&d.third, [3, 2, 1]),
        ] {
            assert_eq!(
                [0, 1, 2].map(|level| side.counts.get(level)),
                counts.map(Some)
            );
        }
        assert_eq!(
            [0, 1, 2].map(|n| d.force_fudge.get(n)),
            [5, 25, 80].map(Some)
        );
        assert_eq!(d.power_surplus, Some(50));
    }

    #[test]
    fn a_hostile_list_of_counts_keeps_the_place_of_each_difficulty() {
        let many = vec!["4"; 900].join(",");
        for (text, counts) in [
            ("", [None; 3]),
            ("7", [Some(7), None, None]),
            ("x,-3,9223372036854775807", [None, Some(-3), Some(i64::MAX)]),
            ("1,,3", [Some(1), None, Some(3)]),
            ("1,9223372036854775808,3", [Some(1), None, Some(3)]),
            (many.as_str(), [Some(4); 3]),
        ] {
            let rules = read(&format!("[General]\nAlliedBaseDefenseCounts={text}"));
            let read = &rules.globals.base_defences.allied.counts;
            assert_eq!([0, 1, 2].map(|level| read.get(level)), counts, "{text}");
            assert_eq!(read.get(3), None);
        }
        let none = read("[General]\nX=1").globals.base_defences;
        assert_eq!(none, super::BaseDefences::default());
    }

    #[test]
    fn a_building_carries_its_value_against_each_kind_of_force() {
        let rules = read(
            "[BuildingTypes]\n0=Pill\n1=Shed\n[InfantryTypes]\n0=Jet\n[Pill]\n\
             AntiInfantryValue=25\nAntiArmorValue=-10\nAntiAirValue=none\n\
             [Jet]\nConsideredAircraft=yes",
        );
        let pill = rules.techno("Pill").unwrap();
        assert_eq!(
            (
                pill.anti_infantry_value,
                pill.anti_armor_value,
                pill.anti_air_value
            ),
            (Some(25), Some(-10), None)
        );
        assert_eq!(rules.techno("Shed").unwrap().anti_armor_value, None);
        assert_eq!(rules.techno("Jet").unwrap().considered_aircraft, Some(true));
        assert_eq!(pill.considered_aircraft, None);
    }
}
