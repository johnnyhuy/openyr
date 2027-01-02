//! `[CrateRules]` and `[Powerups]`. Only the keys are read here. The match
//! decides which values it can use.
use crate::{list, parse_list, reference, Decimal, Registry, TechnoType};
use serde::{Deserialize, Serialize};
use yr_formats::IniFile;

/// The names the game knows, in the order the installed `[Powerups]` section
/// lists them. A name another mod adds is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Powerup {
    Armor,
    Firepower,
    HealBase,
    Money,
    Reveal,
    Speed,
    Veteran,
    Unit,
    Invulnerability,
    IonStorm,
    Gas,
    Tiberium,
    Pod,
    Cloak,
    Darkness,
    Explosion,
    Icbm,
    Napalm,
    Squad,
}

impl Powerup {
    pub const ALL: [Powerup; 19] = [
        Powerup::Armor,
        Powerup::Firepower,
        Powerup::HealBase,
        Powerup::Money,
        Powerup::Reveal,
        Powerup::Speed,
        Powerup::Veteran,
        Powerup::Unit,
        Powerup::Invulnerability,
        Powerup::IonStorm,
        Powerup::Gas,
        Powerup::Tiberium,
        Powerup::Pod,
        Powerup::Cloak,
        Powerup::Darkness,
        Powerup::Explosion,
        Powerup::Icbm,
        Powerup::Napalm,
        Powerup::Squad,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Powerup::Armor => "Armor",
            Powerup::Firepower => "Firepower",
            Powerup::HealBase => "HealBase",
            Powerup::Money => "Money",
            Powerup::Reveal => "Reveal",
            Powerup::Speed => "Speed",
            Powerup::Veteran => "Veteran",
            Powerup::Unit => "Unit",
            Powerup::Invulnerability => "Invulnerability",
            Powerup::IonStorm => "IonStorm",
            Powerup::Gas => "Gas",
            Powerup::Tiberium => "Tiberium",
            Powerup::Pod => "Pod",
            Powerup::Cloak => "Cloak",
            Powerup::Darkness => "Darkness",
            Powerup::Explosion => "Explosion",
            Powerup::Icbm => "ICBM",
            Powerup::Napalm => "Napalm",
            Powerup::Squad => "Squad",
        }
    }

    /// The section and key that name its sound.
    fn sound(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Powerup::HealBase => ("CrateRules", "HealCrateSound"),
            Powerup::Money => ("AudioVisual", "CrateMoneySound"),
            Powerup::Reveal => ("AudioVisual", "CrateRevealSound"),
            Powerup::Firepower => ("AudioVisual", "CrateFireSound"),
            Powerup::Armor => ("AudioVisual", "CrateArmourSound"),
            Powerup::Speed => ("AudioVisual", "CrateSpeedSound"),
            Powerup::Veteran => ("AudioVisual", "CratePromoteSound"),
            Powerup::Unit => ("AudioVisual", "CrateUnitSound"),
            _ => return None,
        })
    }
}

/// `Name=share,animation,found on water,value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerupRule {
    pub powerup: Powerup,
    pub share: i64,
    pub anim: Option<String>,
    pub water: bool,
    pub value: Option<Decimal>,
    pub sound: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrateRules {
    pub minimum: Option<i64>,
    pub maximum: Option<i64>,
    /// Cells around the crate.
    pub radius: Option<Decimal>,
    /// Minutes.
    pub regen: Option<Decimal>,
    pub unit_type: Option<String>,
    pub image: Option<String>,
    pub water_image: Option<String>,
    /// Names absent from `[Powerups]` are absent here.
    pub powerups: Vec<PowerupRule>,
    /// Vehicles with `CrateGoodie=yes`, in registration order.
    pub goodies: Vec<String>,
    pub base_units: Vec<String>,
    pub harvesters: Vec<String>,
    pub refineries: Vec<String>,
    /// `[MultiplayerDialogSettings] Bases`.
    pub bases: Option<bool>,
}

impl CrateRules {
    pub fn powerup(&self, powerup: Powerup) -> Option<&PowerupRule> {
        self.powerups.iter().find(|p| p.powerup == powerup)
    }
}

pub(crate) fn load(rules: &IniFile, vehicles: &Registry<TechnoType>) -> CrateRules {
    let s = rules.section("CrateRules");
    let number = |key| s?.get(key).and_then(Decimal::parse);
    let dialog = rules.section("MultiplayerDialogSettings");
    let general = rules.section("General");
    let table = rules.section("Powerups");
    let powerups = (Powerup::ALL.into_iter())
        .filter_map(|powerup| {
            let fields = parse_list(table?.get(powerup.name())?);
            let sound =
                (powerup.sound()).and_then(|(section, key)| reference(rules.section(section), key));
            let field = |n: usize| fields.get(n).map(String::as_str);
            Some(PowerupRule {
                powerup,
                share: field(0)?.parse().ok()?,
                anim: field(1)
                    .filter(|name| *name != "<none>")
                    .and_then(crate::value::parse_ref),
                water: field(2).is_some_and(yes),
                value: field(3).and_then(Decimal::parse),
                sound,
            })
        })
        .collect();
    CrateRules {
        minimum: s.and_then(|s| s.get_i64("CrateMinimum")),
        maximum: s.and_then(|s| s.get_i64("CrateMaximum")),
        radius: number("CrateRadius"),
        regen: number("CrateRegen"),
        unit_type: reference(s, "UnitCrateType"),
        image: reference(s, "CrateImg"),
        water_image: reference(s, "WaterCrateImg"),
        powerups,
        goodies: (vehicles.iter())
            .filter(|t| {
                (rules.section(&t.id)).and_then(|s| s.get_bool("CrateGoodie")) == Some(true)
            })
            .map(|t| t.id.clone())
            .collect(),
        base_units: list(general, "BaseUnit"),
        harvesters: list(general, "HarvesterUnit"),
        refineries: list(rules.section("AI"), "BuildRefinery"),
        bases: dialog.and_then(|s| s.get_bool("Bases")),
    }
}

fn yes(text: &str) -> bool {
    matches!(text.bytes().next(), Some(b'y' | b'Y' | b't' | b'T' | b'1'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rules;

    fn read(text: &str) -> CrateRules {
        Rules::load(&IniFile::parse(text), &IniFile::default()).crates
    }

    #[test]
    fn powerups_keep_the_order_of_the_game_and_their_own_sounds() {
        let crates = read(
            "[Powerups]\nUnit=20,<none>,no\nMoney=20,CASH,yes,2000\nArmor=7,PLATE,yes,1.5\n\
             Gold=90,CASH,yes,1\nSquad=x\nCloak=0,VEIL,yes\n\
             [AudioVisual]\nCrateMoneySound=Ching\nCrateArmourSound=Clank\n",
        );
        let order: Vec<_> = crates.powerups.iter().map(|p| p.powerup).collect();
        assert_eq!(
            order,
            [
                Powerup::Armor,
                Powerup::Money,
                Powerup::Unit,
                Powerup::Cloak
            ]
        );
        let money = crates.powerup(Powerup::Money).unwrap();
        assert_eq!((money.share, money.water), (20, true));
        assert_eq!(money.anim.as_deref(), Some("CASH"));
        assert_eq!(money.sound.as_deref(), Some("Ching"));
        assert_eq!(money.value, Some(Decimal::from_int(2000)));
        let unit = crates.powerup(Powerup::Unit).unwrap();
        assert_eq!((&unit.anim, unit.water, unit.value), (&None, false, None));
        let armor = crates.powerup(Powerup::Armor).unwrap();
        assert_eq!(armor.sound.as_deref(), Some("Clank"));
        assert_eq!(armor.value, Decimal::parse("1.5"));
        assert_eq!(crates.powerup(Powerup::Squad), None);
    }

    #[test]
    fn crate_rules_read_their_own_sections_and_leave_absent_keys_open() {
        assert_eq!(read(""), CrateRules::default());
        let crates = read(
            "[VehicleTypes]\n0=Tank\n1=Cart\n2=Yardless\n[Tank]\nCrateGoodie=yes\n[Cart]\n\
             CrateGoodie=no\n[Yardless]\nCrateGoodie=yes\n\
             [CrateRules]\nCrateMinimum=2\nCrateMaximum=9\nCrateRadius=3.0\nCrateRegen=1.5\n\
             UnitCrateType=none\nFreeMCV=yes\nCrateImg=BOX\nWaterCrateImg=RAFT\n\
             HealCrateSound=Mend\n[General]\nBaseUnit=Yardless\nHarvesterUnit=Cart\n\
             [AI]\nBuildRefinery=Mill,Press\n[MultiplayerDialogSettings]\nCrates=yes\nBases=no\n\
             [Powerups]\nHealBase=1,MEND,yes\n",
        );
        assert_eq!(crates.goodies, ["Tank", "Yardless"]);
        assert_eq!((crates.minimum, crates.maximum), (Some(2), Some(9)));
        assert_eq!(crates.radius, Some(Decimal::from_int(3)));
        assert_eq!(crates.regen, Decimal::parse("1.5"));
        assert_eq!(&crates.unit_type, &None);
        assert_eq!(crates.image.as_deref(), Some("BOX"));
        assert_eq!(crates.water_image.as_deref(), Some("RAFT"));
        assert_eq!(crates.refineries, ["Mill", "Press"]);
        assert_eq!(crates.bases, Some(false));
        let heal = crates.powerup(Powerup::HealBase).unwrap();
        assert_eq!(heal.sound.as_deref(), Some("Mend"));
    }
}
