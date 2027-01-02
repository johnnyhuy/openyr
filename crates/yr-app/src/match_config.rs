//! Local skirmish choices and their save metadata.
use serde::{Deserialize, Serialize};

pub const SECOND_COMPUTER: u8 = 3;

/// The unit list that a new match offers. Slot numbers are the kind numbers
/// of the whole match, so a match keeps the list it started with. Zero is
/// the list from before saves recorded one, 1 adds seven vehicles, 2 adds
/// four infantry types, 3 adds the V3 Launcher, Terrorist and Demolition
/// Truck, 4 adds the two types that came with mind control, 5 adds the
/// three shipyards and the first ship for each side, 6 the Crazy Ivan, 7
/// the attack dogs and the Terror Drone, 8 the Intruder and the Black
/// Eagle, 9 the Aegis Cruiser, the Sea Scorpion and the Dreadnought, 10 the
/// Iraqi Desolator, 11 the Battle Fortress, 12 the Dolphin, 13 the Robot
/// Tank, and 14 the three amphibious hover transports.
pub const CURRENT_ROSTER: u8 = 14;

/// Vehicles that roster 1 adds, in slot order (#1814). The rules decide
/// which countries can build each one, and what it needs.
pub const ROSTER_VEHICLES: [&str; 7] = ["YTNK", "TNKD", "TTNK", "MGTK", "AMCV", "SMCV", "PCV"];

/// Infantry that roster 2 adds, in slot order (#1814). The rules decide
/// which countries can build each one, its cost, prerequisites and limit.
pub const ROSTER_INFANTRY: [&str; 4] = ["TANY", "GHOST", "BORIS", "VIRUS"];

/// Units that roster 3 adds, in slot order (#1814). The rules decide
/// which countries can build each one, its cost and prerequisites.
pub const ROSTER_ROCKETS_AND_BOMBERS: [&str; 3] = ["V3", "TERROR", "DTRUCK"];

/// What roster 4 adds, in slot order (#964): one soldier and one vehicle.
pub const ROSTER_MINDS: [&str; 2] = ["YURI", "MIND"];

/// Shipyards and first ships that roster 5 adds, in slot order (#1850).
pub const ROSTER_NAVAL: [&str; 6] = ["GAYARD", "NAYARD", "YAYARD", "DEST", "SUB", "BSUB"];

/// What roster 6 adds (#1849). The rules decide which countries can build it.
pub const ROSTER_BOMBERS: [&str; 1] = ["IVAN"];

/// Attack dogs and the Terror Drone that roster 7 adds, in slot order
/// (#1852). The Yuri dogs need a captured barracks.
pub const ROSTER_PARASITES: [&str; 5] = ["ADOG", "DOG", "YADOG", "YDOG", "DRON"];

/// Fixed-wing pad aircraft that roster 8 adds, in slot order (#1851).
pub const ROSTER_AIRCRAFT: [&str; 2] = ["ORCA", "BEAG"];

/// Ships that roster 9 adds, in slot order (#1850).
pub const ROSTER_FLEET: [&str; 3] = ["AEGIS", "HYD", "DRED"];

/// Infantry that roster 10 adds (#1853).
pub const ROSTER_RADIATION: [&str; 1] = ["DESO"];

/// Vehicles that roster 11 adds, in slot order (#1856).
pub const ROSTER_FORTRESS: [&str; 1] = ["BFRT"];

/// What roster 12 adds (#1850). The rules let only the Allies build it.
pub const ROSTER_DIVERS: [&str; 1] = ["DLPH"];

/// What roster 13 adds (#1857). The rules let only the Allies build it.
pub const ROSTER_ROBOT: [&str; 1] = ["ROBO"];

/// Amphibious hover transports that roster 14 adds, in slot order (#1850).
pub const ROSTER_HOVER_TRANSPORTS: [&str; 3] = ["LCRF", "SAPC", "YHVR"];

/// Count each occupied waypoint cell once, regardless of its authored numbers.
pub(crate) fn has_three_distinct_starts(starts: [Option<(u16, u16)>; 8]) -> bool {
    starts
        .iter()
        .enumerate()
        .filter(|&(index, cell)| cell.is_some() && !starts[..index].contains(cell))
        .count()
        >= 3
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Country {
    #[default]
    America,
    Korea,
    France,
    Germany,
    Britain,
    Russia,
    Cuba,
    Libya,
    Iraq,
    Yuri,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Allied,
    Soviet,
    Yuri,
}

impl Country {
    pub const ALL: [Self; 10] = [
        Self::America,
        Self::Korea,
        Self::France,
        Self::Germany,
        Self::Britain,
        Self::Libya,
        Self::Iraq,
        Self::Cuba,
        Self::Russia,
        Self::Yuri,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::America => "Americans",
            Self::Korea => "Alliance",
            Self::France => "French",
            Self::Germany => "Germans",
            Self::Britain => "British",
            Self::Russia => "Russians",
            Self::Cuba => "Confederation",
            Self::Libya => "Africans",
            Self::Iraq => "Arabs",
            Self::Yuri => "YuriCountry",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::America => "America",
            Self::Korea => "Korea",
            Self::France => "France",
            Self::Germany => "Germany",
            Self::Britain => "Britain",
            Self::Russia => "Russia",
            Self::Cuba => "Cuba",
            Self::Libya => "Libya",
            Self::Iraq => "Iraq",
            Self::Yuri => "Yuri",
        }
    }
    pub fn side(self) -> Side {
        match self {
            Self::America | Self::Korea | Self::France | Self::Germany | Self::Britain => {
                Side::Allied
            }
            Self::Russia | Self::Cuba | Self::Libya | Self::Iraq => Side::Soviet,
            Self::Yuri => Side::Yuri,
        }
    }
    pub fn loading_art(self) -> (&'static str, &'static str) {
        match self {
            Self::America => ("LS800USTATES.SHP", "MPLSU.PAL"),
            Self::Korea => ("LS800KOREA.SHP", "MPLSK.PAL"),
            Self::France => ("LS800FRANCE.SHP", "MPLSF.PAL"),
            Self::Germany => ("LS800GERMANY.SHP", "MPLSG.PAL"),
            Self::Britain => ("LS800UKINGDOM.SHP", "MPLSUK.PAL"),
            Self::Russia => ("LS800RUSSIA.SHP", "MPLSR.PAL"),
            Self::Cuba => ("LS800CUBA.SHP", "MPLSC.PAL"),
            Self::Libya => ("LS800LIBYA.SHP", "MPLSL.PAL"),
            Self::Iraq => ("LS800IRAQ.SHP", "MPLSI.PAL"),
            Self::Yuri => ("LS800YURI.SHP", "MPYLS.PAL"),
        }
    }
    pub fn flag(self) -> &'static str {
        match self {
            Self::America => "USAI.PCX",
            Self::Korea => "JAPI.PCX",
            Self::France => "FRAI.PCX",
            Self::Germany => "GERI.PCX",
            Self::Britain => "GBRI.PCX",
            Self::Russia => "RUSI.PCX",
            Self::Cuba => "LATI.PCX",
            Self::Libya => "DJBI.PCX",
            Self::Iraq => "ARBI.PCX",
            Self::Yuri => "YRII.PCX",
        }
    }
    pub fn specialty(self) -> &'static str {
        match self {
            Self::America => "para",
            Self::Korea => "beagle",
            Self::France => "gtgcan",
            Self::Germany => "tnkd",
            Self::Britain => "snipe",
            Self::Russia => "ttnk",
            Self::Cuba => "terror",
            Self::Libya => "dtruck",
            Self::Iraq => "deso",
            Self::Yuri => "yuri",
        }
    }
    pub fn brief(self) -> &'static str {
        match self {
            Self::America => "USA",
            Self::Korea => "Korea",
            Self::France => "French",
            Self::Germany => "Germans",
            Self::Britain => "British",
            Self::Russia => "Russia",
            Self::Cuba => "Cuba",
            Self::Libya => "Lybia",
            Self::Iraq => "Iraq",
            Self::Yuri => "YuriCountry",
        }
    }
}

impl Side {
    pub fn buildings(self) -> [&'static str; 5] {
        match self {
            Self::Allied => ["GACNST", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"],
            Self::Soviet => ["NACNST", "NAPOWR", "NAREFN", "NAWEAP", "NAHAND"],
            Self::Yuri => ["YACNST", "YAPOWR", "YAREFN", "YAWEAP", "YABRCK"],
        }
    }
    pub fn force(self) -> [&'static str; 4] {
        match self {
            Self::Allied => ["AMCV", "CMIN", "MTNK", "E1"],
            Self::Soviet => ["SMCV", "HARV", "HTNK", "E2"],
            Self::Yuri => ["PCV", "SMIN", "LTNK", "INIT"],
        }
    }
    pub fn vehicles(self) -> &'static [&'static str] {
        match self {
            Self::Allied => &["MTNK", "FV", "SREF", "CMIN"],
            Self::Soviet => &["HTNK", "HTK", "APOC", "HARV"],
            Self::Yuri => &["LTNK", "TELE", "CAOS", "SMIN"],
        }
    }
    pub fn infantry(self) -> &'static [&'static str] {
        match self {
            Self::Allied => &["E1", "GGI", "SNIPE"],
            Self::Soviet => &["E2", "SHK", "FLAKT"],
            Self::Yuri => &["INIT", "BRUTE", "YURIPR"],
        }
    }
    pub fn sidebar(self) -> &'static str {
        match self {
            Self::Allied => "SIDEC01.MIX",
            Self::Soviet => "SIDEC02.MIX",
            Self::Yuri => "SIDEC02MD.MIX",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameSpeed {
    Slow,
    Normal,
    Fast,
    #[default]
    VeryFast,
}
impl GameSpeed {
    pub const ALL: [Self; 4] = [Self::Slow, Self::Normal, Self::Fast, Self::VeryFast];
    pub fn label(self) -> &'static str {
        match self {
            Self::Slow => "Slow",
            Self::Normal => "Normal",
            Self::Fast => "Fast",
            Self::VeryFast => "Very Fast",
        }
    }
    pub fn ticks_per_second(self) -> u32 {
        match self {
            Self::Slow => 10,
            Self::Normal => crate::session::TICKS_PER_SEC as u32,
            Self::Fast => 30,
            Self::VeryFast => 60,
        }
    }

    /// Shortest whole-nanosecond delay that guarantees a tick from a fresh clock.
    pub fn tick(self) -> std::time::Duration {
        std::time::Duration::from_nanos(
            1_000_000_000u64.div_ceil(u64::from(self.ticks_per_second())),
        )
    }
}

pub const COLOR_NAMES: [&str; 8] = [
    "Gold",
    "DarkRed",
    "DarkBlue",
    "DarkGreen",
    "Orange",
    "Purple",
    "DarkSky",
    "Magenta",
];
pub const COLOR_LABELS: [&str; 8] = [
    "Yellow", "Red", "Blue", "Green", "Orange", "Purple", "Cyan", "Pink",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Participant {
    pub name: String,
    pub country: Country,
    pub color: u8,
    /// Zero means an independent participant; 1..=4 are explicit teams.
    pub team: u8,
    /// Authored waypoint index, independent of compacted start ordering.
    pub start: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchConfig {
    pub players: [Participant; 2],
    pub short_game: bool,
    /// Older saves allowed packing with D and carry no explicit switch.
    #[serde(default = "repacks_enabled", skip_serializing_if = "is_enabled")]
    pub mcv_repacks: bool,
    /// Missing in saves made with prebuilt bases and in demonstration matches.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mobile_start: bool,
    /// Missing in matches without drop crates, as every older one is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crates: bool,
    /// Missing in saves made before the Skirmish choice existed.
    #[serde(default = "superweapons_enabled", skip_serializing_if = "is_enabled")]
    pub superweapons: bool,
    /// Missing in saves made before the list grew.
    #[serde(default, skip_serializing_if = "is_first_roster")]
    pub roster: u8,
    pub speed: GameSpeed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_computer: Option<Participant>,
}

fn repacks_enabled() -> bool {
    true
}

fn superweapons_enabled() -> bool {
    true
}

fn is_enabled(value: &bool) -> bool {
    *value
}

fn is_first_roster(roster: &u8) -> bool {
    *roster == 0
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            players: [
                Participant {
                    name: "Commander".into(),
                    country: Country::America,
                    color: 0,
                    team: 0,
                    start: None,
                },
                Participant {
                    name: "Computer".into(),
                    country: Country::America,
                    color: 1,
                    team: 0,
                    start: None,
                },
            ],
            short_game: false,
            mcv_repacks: true,
            mobile_start: false,
            crates: false,
            superweapons: true,
            roster: CURRENT_ROSTER,
            speed: GameSpeed::default(),
            second_computer: None,
        }
    }
}
impl MatchConfig {
    /// Envelopes 1 to 3 omit the participants and always ran at Normal,
    /// with the first unit list.
    pub(crate) fn implicit() -> Self {
        Self {
            roster: 0,
            speed: GameSpeed::Normal,
            ..Self::default()
        }
    }

    /// Default participants for a three-player local free-for-all.
    pub fn free_for_all() -> Self {
        Self {
            second_computer: Some(Participant {
                name: "Computer 2".into(),
                country: Country::Russia,
                color: 2,
                team: 0,
                start: None,
            }),
            ..Self::default()
        }
    }

    pub(crate) fn participants(&self) -> impl Iterator<Item = (u8, &Participant)> {
        [
            (yr_sim::OWNER_PLAYER, &self.players[0]),
            (yr_sim::OWNER_ENEMY, &self.players[1]),
        ]
        .into_iter()
        .chain(self.second_computer.iter().map(|p| (SECOND_COMPUTER, p)))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.roster > CURRENT_ROSTER {
            return Err("This match uses a unit list from a newer OpenYR version".into());
        }
        for (_, p) in self.participants() {
            if p.name.trim().is_empty()
                || p.name.len() > 96
                || p.name.chars().count() > 32
                || p.name.chars().any(char::is_control)
            {
                return Err("Enter a player name of 1 to 32 characters".into());
            }
            if usize::from(p.color) >= COLOR_NAMES.len()
                || p.team > 4
                || p.start.is_some_and(|s| s >= 8)
            {
                return Err("Invalid player color, team or starting position".into());
            }
        }
        if self.second_computer.is_some() && self.participants().any(|(_, p)| p.team != 0) {
            return Err("Free-for-all participants cannot join teams".into());
        }
        for (owner, p) in self.participants() {
            for (_, other) in self.participants().filter(|(other, _)| *other > owner) {
                if p.color == other.color {
                    return Err("Choose different player colors".into());
                }
                if p.team != 0 && p.team == other.team {
                    return Err("Choose opposing teams for this two-player match".into());
                }
                if p.start.is_some() && p.start == other.start {
                    return Err("Choose different starting positions".into());
                }
            }
        }
        Ok(())
    }
    pub fn color(&self, rules: &yr_formats::IniFile, owner: u8) -> [u8; 3] {
        let Some((_, player)) = self.participants().find(|(id, _)| *id == owner) else {
            return [170; 3];
        };
        yr_render::named_color(rules, COLOR_NAMES[usize::from(player.color)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn participants_reject_invalid_names_and_conflicting_choices() {
        let mut config = MatchConfig::default();
        assert!(config.validate().is_ok());
        for name in ["", "  ", "bad\nname", &"a".repeat(33), &"界".repeat(33)] {
            config.players[0].name = name.into();
            assert!(config.validate().is_err(), "{name:?}");
        }
        config.players[0].name = "指揮官".into();
        assert!(config.validate().is_ok());
        config.players[0].color = 8;
        assert!(config.validate().is_err());
        config.players[0].color = 1;
        assert!(config.validate().is_err());
        config.players[0].color = 0;
        config.players[0].team = 1;
        config.players[1].team = 1;
        assert!(config.validate().is_err());
        config.players[1].team = 2;
        config.players[0].start = Some(7);
        config.players[1].start = Some(7);
        assert!(config.validate().is_err());
        config.players[1].start = Some(0);
        assert!(config.validate().is_ok());
        config.players[0].start = Some(8);
        assert!(config.validate().is_err());
    }

    #[test]
    fn superweapons_default_on_and_old_saves_reencode_the_same() {
        assert!(MatchConfig::default().superweapons);
        let old = serde_json::to_string(&MatchConfig::default()).unwrap();
        assert!(!old.contains("superweapons"), "{old}");
        let loaded: MatchConfig = serde_json::from_str(&old).unwrap();
        assert!(loaded.superweapons);
        assert_eq!(serde_json::to_string(&loaded).unwrap(), old);
        let off = MatchConfig {
            superweapons: false,
            ..Default::default()
        };
        let saved = serde_json::to_string(&off).unwrap();
        assert!(saved.contains("\"superweapons\":false"), "{saved}");
        let loaded: MatchConfig = serde_json::from_str(&saved).unwrap();
        assert!(!loaded.superweapons);
        assert_eq!(serde_json::to_string(&loaded).unwrap(), saved);
    }

    #[test]
    fn saves_name_drop_crates_only_when_a_match_has_them() {
        let old = serde_json::to_string(&MatchConfig::default()).unwrap();
        assert!(!old.contains("crates"), "{old}");
        let loaded: MatchConfig = serde_json::from_str(&old).unwrap();
        assert!(!loaded.crates && !MatchConfig::implicit().crates);
        let on = MatchConfig {
            crates: true,
            ..Default::default()
        };
        let saved = serde_json::to_string(&on).unwrap();
        assert!(saved.contains("\"crates\":true"), "{saved}");
        assert_eq!(serde_json::from_str::<MatchConfig>(&saved).unwrap(), on);
    }

    #[test]
    fn a_missing_roster_is_the_first_list_and_stays_missing() {
        assert_eq!(CURRENT_ROSTER, 14);
        assert_eq!(MatchConfig::default().roster, CURRENT_ROSTER);
        assert_eq!(MatchConfig::free_for_all().roster, CURRENT_ROSTER);
        assert_eq!(MatchConfig::implicit().roster, 0);
        let new = serde_json::to_string(&MatchConfig::default()).unwrap();
        let newest = format!("\"roster\":{CURRENT_ROSTER}");
        assert!(new.contains(&newest), "{new}");
        for earlier in 1..CURRENT_ROSTER {
            let text = new.replace(&newest, &format!("\"roster\":{earlier}"));
            let loaded: MatchConfig = serde_json::from_str(&text).unwrap();
            assert_eq!(loaded.roster, earlier);
            assert!(loaded.validate().is_ok());
            assert_eq!(serde_json::to_string(&loaded).unwrap(), text);
        }
        let old = new.replace(&format!("{newest},"), "");
        let loaded: MatchConfig = serde_json::from_str(&old).unwrap();
        assert_eq!(loaded.roster, 0);
        assert!(loaded.validate().is_ok());
        assert_eq!(serde_json::to_string(&loaded).unwrap(), old);
        let later = MatchConfig {
            roster: CURRENT_ROSTER + 1,
            ..Default::default()
        };
        assert!(later.validate().unwrap_err().contains("newer"));
    }

    #[test]
    fn yuri_uses_the_retail_country_order_and_side_ids() {
        assert_eq!(Country::ALL[9], Country::Yuri);
        assert_eq!(Country::Yuri.id(), "YuriCountry");
        assert_eq!(Country::Yuri.name(), "Yuri");
        assert_eq!(Country::Yuri.side(), Side::Yuri);
        assert_eq!(
            Side::Yuri.buildings(),
            ["YACNST", "YAPOWR", "YAREFN", "YAWEAP", "YABRCK"]
        );
        assert_eq!(Side::Yuri.force(), ["PCV", "SMIN", "LTNK", "INIT"]);
        assert_eq!(Side::Yuri.sidebar(), "SIDEC02MD.MIX");
        assert_eq!(Country::America.side(), Side::Allied);
        assert_eq!(Country::Russia.side(), Side::Soviet);
    }
}
