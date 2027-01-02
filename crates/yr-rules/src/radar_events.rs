//! The marks that attacks and other events leave on the radar (#1922).
use crate::{dec, int, list, Decimal};
use yr_formats::IniFile;

/// Kinds of mark, in the order of the lists in `[General]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RadarEventKind {
    Combat,
    Noncombat,
    DropZone,
    Base,
    Harvester,
    Sensed,
}

/// `[General]` lists with one number for each `RadarEventKind`, and how the
/// rectangle closes in, turns and changes its brightness in each frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RadarEvents {
    /// `RadarEventSuppressionDistances`, in cells.
    pub suppression: Vec<i64>,
    /// `RadarEventVisibilityDurations`, in frames.
    pub visible: Vec<i64>,
    /// `RadarEventDurations`, in frames.
    pub lasts: Vec<i64>,
    /// `RadarEventMinRadius`, in pixels.
    pub min_radius: Option<Decimal>,
    /// `RadarEventSpeed`, in pixels.
    pub speed: Option<Decimal>,
    /// `RadarEventRotationSpeed`, in radians.
    pub rotation: Option<Decimal>,
    /// `RadarEventColorSpeed`.
    pub color: Option<Decimal>,
    /// `FlashFrameTime`: frames from one colour to the other.
    pub flash_frame: Option<i64>,
    /// `RadarCombatFlashTime`: frames that an attacked object flashes.
    pub combat_flash: Option<i64>,
}

/// What the keyboard orders read from `[General]` and `[CombatDamage]`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrderRules {
    /// `GuardAreaTargetingDelay`: frames between two looks over the area
    /// that a unit guards.
    pub guard_area_targeting_delay: Option<i64>,
    /// `GuardModeStray`: cells a unit may be away from what it guards.
    pub guard_mode_stray: Option<Decimal>,
    /// `MaximumCheerRate`: frames from one cheer to the next.
    pub maximum_cheer_rate: Option<i64>,
    /// `PlayerScatter`: a player's units step aside when they are hit.
    pub player_scatter: bool,
}

pub(crate) fn load(rules: &IniFile) -> (RadarEvents, OrderRules) {
    let g = rules.section("General");
    let numbers = |key| {
        (list(g, key).iter())
            .map(|n| n.parse().unwrap_or(0))
            .collect()
    };
    let radar = RadarEvents {
        suppression: numbers("RadarEventSuppressionDistances"),
        visible: numbers("RadarEventVisibilityDurations"),
        lasts: numbers("RadarEventDurations"),
        min_radius: dec(g, "RadarEventMinRadius"),
        speed: dec(g, "RadarEventSpeed"),
        rotation: dec(g, "RadarEventRotationSpeed"),
        color: dec(g, "RadarEventColorSpeed"),
        flash_frame: int(g, "FlashFrameTime"),
        combat_flash: int(g, "RadarCombatFlashTime"),
    };
    let orders = OrderRules {
        guard_area_targeting_delay: int(g, "GuardAreaTargetingDelay"),
        guard_mode_stray: dec(g, "GuardModeStray"),
        maximum_cheer_rate: int(g, "MaximumCheerRate"),
        player_scatter: (rules.section("CombatDamage"))
            .and_then(|c| c.get_bool("PlayerScatter"))
            .unwrap_or(false),
    };
    (radar, orders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rules;

    #[test]
    fn radar_events_and_keyboard_orders_read_their_own_keys() {
        let ini = IniFile::parse(
            "[General]\nRadarEventSuppressionDistances=8, 7,6 ,5,4,3 ; cells\n\
             RadarEventVisibilityDurations=200,201\nRadarEventDurations=400\n\
             RadarEventMinRadius=8\nRadarEventSpeed=1.2\nRadarEventRotationSpeed=.05\n\
             RadarEventColorSpeed=.1\nFlashFrameTime=7\nRadarCombatFlashTime=49\n\
             GuardAreaTargetingDelay=36\nGuardModeStray=2.0\nMaximumCheerRate=300\n\
             [CombatDamage]\nPlayerScatter=yes\n",
        );
        let globals = Rules::load(&ini, &Default::default()).globals;
        let radar = globals.radar_events;
        assert_eq!(radar.suppression, [8, 7, 6, 5, 4, 3]);
        assert_eq!(radar.visible, [200, 201]);
        assert_eq!(radar.lasts, [400]);
        assert_eq!(radar.min_radius, Decimal::parse("8"));
        assert_eq!(radar.speed, Decimal::parse("1.2"));
        assert_eq!(radar.rotation, Decimal::parse(".05"));
        assert_eq!(radar.color, Decimal::parse(".1"));
        assert_eq!((radar.flash_frame, radar.combat_flash), (Some(7), Some(49)));
        let orders = globals.orders;
        assert_eq!(orders.guard_area_targeting_delay, Some(36));
        assert_eq!(orders.guard_mode_stray, Decimal::parse("2"));
        assert_eq!(orders.maximum_cheer_rate, Some(300));
        assert!(orders.player_scatter);
        let none = Rules::load(&Default::default(), &Default::default()).globals;
        assert_eq!(none.radar_events, RadarEvents::default());
        assert!(!none.orders.player_scatter);
    }
}
