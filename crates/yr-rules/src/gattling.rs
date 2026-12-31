//! The stages of a weapon that speeds up while it fires. Only the keys are
//! read here. The match decides which values it can use.
use crate::int;
use yr_formats::IniSection;

/// ModEnc's `WeaponStages` page gives this as the most a type can have.
const MOST_STAGES: i64 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gattling {
    /// `Stage1` first, up to `WeaponStages`.
    pub stages: Vec<GattlingStage>,
    /// `RateUp=`: added to the timer on each frame of firing.
    pub rate_up: i64,
    /// `RateDown=`: taken off on each other frame. Zero resets the timer.
    pub rate_down: i64,
}

/// The timer value at which a stage ends, not how long it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GattlingStage {
    pub end: Option<i64>,
    pub elite_end: Option<i64>,
}

pub(crate) fn load(sec: Option<&IniSection>) -> Option<Gattling> {
    if sec?.get_bool("IsGattling") != Some(true) {
        return None;
    }
    let count = int(sec, "WeaponStages")?.clamp(0, MOST_STAGES);
    Some(Gattling {
        stages: (1..=count)
            .map(|n| GattlingStage {
                end: int(sec, &format!("Stage{n}")),
                elite_end: int(sec, &format!("EliteStage{n}")),
            })
            .collect(),
        // Both default to zero on ModEnc's pages for them.
        rate_up: int(sec, "RateUp").unwrap_or(0),
        rate_down: int(sec, "RateDown").unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use crate::Rules;
    use yr_formats::IniFile;

    fn read(body: &str) -> Option<super::Gattling> {
        let text = format!("[VehicleTypes]\n0=Van\n[Van]\n{body}\n");
        let rules = Rules::load(&IniFile::parse(&text), &IniFile::default());
        rules.techno("Van").unwrap().gattling.clone()
    }

    #[test]
    fn stages_and_rates_come_from_the_type_that_asks_for_them() {
        let body = "WeaponStages=2\nStage1=20\nStage2=-7\nEliteStage2=9\nStage3=60\n\
                    RateUp=3\nRateDown=x";
        assert_eq!(read(body), None);
        assert_eq!(read(&format!("IsGattling=no\n{body}")), None);
        assert_eq!(read("IsGattling=yes"), None, "no stages");
        let g = read(&format!("IsGattling=yes\n{body}")).unwrap();
        let ends: Vec<_> = g.stages.iter().map(|s| (s.end, s.elite_end)).collect();
        assert_eq!(ends, [(Some(20), None), (Some(-7), Some(9))]);
        assert_eq!((g.rate_up, g.rate_down), (3, 0));
    }

    #[test]
    fn a_hostile_stage_count_is_bounded_before_any_stage_is_read() {
        for (count, stages) in [
            ("-1", 0),
            ("0", 0),
            ("7", 6),
            ("9223372036854775807", 6),
            ("-9223372036854775808", 0),
        ] {
            let g = read(&format!("IsGattling=yes\nWeaponStages={count}")).unwrap();
            assert_eq!(g.stages.len(), stages, "{count}");
        }
        assert_eq!(
            read("IsGattling=yes\nWeaponStages=9223372036854775808"),
            None
        );
    }
}
