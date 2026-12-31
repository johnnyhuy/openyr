//! Resolve the flight object independently of the weapon that orders its launch.
use super::{reference, Decimal, Rules, WeaponType};
use std::collections::BTreeMap;
use yr_formats::IniFile;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missile {
    pub aircraft: String,
    pub image: String,
    pub warhead: String,
    pub damage: i64,
    pub elite_damage: Option<i64>,
    pub elite_warhead: Option<String>,
    pub speed: i64,
    /// Positive aircraft speed units gained per horizontal flight tick.
    pub acceleration: Option<Decimal>,
    pub pause: u16,
    pub rise: u16,
    /// Normalised endpoints for the renderer. Reject incomplete pairs.
    pub pitch: Option<[Decimal; 2]>,
    pub altitude: u16,
}

impl WeaponType {
    pub fn impact_warhead(&self) -> Option<&str> {
        self.missile
            .as_ref()
            .map(|m| m.warhead.as_str())
            .or(self.warhead.as_deref())
    }

    pub fn impact_warhead_for(&self, elite: bool) -> Option<&str> {
        if elite {
            if let Some(warhead) = self
                .missile
                .as_ref()
                .and_then(|m| m.elite_warhead.as_deref())
            {
                return Some(warhead);
            }
        }
        self.impact_warhead()
    }

    pub fn damage_for(&self, elite: bool) -> Option<i64> {
        if elite {
            if let Some(damage) = self.missile.as_ref().and_then(|m| m.elite_damage) {
                return Some(damage);
            }
        }
        self.missile.as_ref().map(|m| m.damage).or(self.damage)
    }
}

impl Rules {
    pub(super) fn resolve_missiles(
        &mut self,
        ini: &IniFile,
        refs: &[(String, String)],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), &'static str> {
        // A saved shot identifies its weapon. Do not pick the first aircraft
        // if different owners use that weapon for different payloads.
        let mut users: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (i, (weapon, owner)) in refs.iter().enumerate() {
            super::check_rule_batch(i, cancelled)?;
            if ini.section(weapon).and_then(|s| s.get_bool("Spawner")) != Some(true) {
                continue;
            }
            let spawn = reference(ini.section(owner), "Spawns").map(|s| s.to_ascii_uppercase());
            users
                .entry(weapon.to_ascii_uppercase())
                .and_modify(|entry| {
                    if *entry != spawn {
                        *entry = None
                    }
                })
                .or_insert(spawn);
        }
        for (i, weapon) in self.weapons.items.iter_mut().enumerate() {
            super::check_rule_batch(i, cancelled)?;
            let Some(Some(id)) = users.get(&weapon.id.to_ascii_uppercase()) else {
                continue;
            };
            let Some(body) = self.aircraft.get(id) else {
                continue;
            };
            if ini.section(id).and_then(|s| s.get_bool("MissileSpawn")) == Some(true) {
                weapon.missile = Missile::read(ini, body);
            }
        }
        Ok(())
    }
}

// Match the simulation save domains so a bad elite part falls back to the
// ordinary value instead of dropping the launcher.
const MAX_ELITE_DAMAGE: i64 = i32::MAX as i64;
const MAX_ELITE_VERSE_UNITS: i64 = 1_000_000_000;

fn elite_warhead_ok(ini: &IniFile, name: &str) -> bool {
    let Some(section) = ini.section(name) else {
        return false;
    };
    let Some(text) = section.get("Verses") else {
        return true;
    };
    let mut count = 0usize;
    let mut valid = true;
    for part in text.split(',') {
        count += 1;
        valid = valid
            && Decimal::parse(part)
                .is_some_and(|v| v.units().unsigned_abs() <= MAX_ELITE_VERSE_UNITS as u64);
    }
    count == 11 && valid
}

impl Missile {
    fn read(ini: &IniFile, body: &super::TechnoType) -> Option<Self> {
        let general = ini.section("General")?;
        let combat = ini.section("CombatDamage")?;
        let mut profiles = general.entries.iter().filter_map(|(k, v)| {
            let key = k.to_ascii_uppercase();
            let stem = key.strip_suffix("TYPE")?;
            (!stem.is_empty() && v.eq_ignore_ascii_case(&body.id)).then(|| stem.to_owned())
        });
        let key = profiles.next()?;
        if profiles.next().is_some() {
            return None;
        }
        // Some flight keys end in Rocket while the warhead key omits it.
        let warhead_key = |suffix: &str| {
            reference(Some(combat), &format!("{key}{suffix}")).or_else(|| {
                reference(
                    Some(combat),
                    &format!("{}{suffix}", key.strip_suffix("ROCKET")?),
                )
            })
        };
        let warhead = warhead_key("Warhead")?;
        ini.section(&warhead)?;
        let elite_warhead = warhead_key("EliteWarhead").filter(|name| elite_warhead_ok(ini, name));
        let ticks = |suffix: &str| match general.get(&format!("{key}{suffix}")) {
            None => Some(0),
            Some(s) => s.parse::<u16>().ok().filter(|n| *n <= 4096),
        };
        let angle = |suffix: &str| {
            super::dec(Some(general), &format!("{key}{suffix}"))
                .filter(|v| (Decimal::ZERO..=Decimal::ONE).contains(v))
        };
        Some(Self {
            aircraft: body.id.clone(),
            image: body.image.clone(),
            warhead,
            damage: general
                .get_i64(&format!("{key}Damage"))
                .filter(|n| *n > 0)?,
            elite_damage: general
                .get_i64(&format!("{key}EliteDamage"))
                .filter(|n| (1..=MAX_ELITE_DAMAGE).contains(n)),
            elite_warhead,
            speed: body.speed.filter(|v| *v > 0)?,
            acceleration: super::dec(Some(general), &format!("{key}Acceleration"))
                .filter(|v| *v > Decimal::ZERO),
            pause: ticks("PauseFrames")?,
            rise: ticks("TiltFrames")?,
            pitch: angle("PitchInitial")
                .zip(angle("PitchFinal"))
                .map(|(start, end)| [start, end]),
            altitude: ticks("Altitude")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RULES:&str="[VehicleTypes]\n0=One\n1=Two\n[One]\nPrimary=Launch\nSpawns=Package\n[Two]\nPrimary=Launch\nSpawns=package\n[Launch]\nSpawner=yes\nWarhead=Blank\n[AircraftTypes]\n0=Package\n[Package]\nMissileSpawn=yes\nSpeed=17\nImage=Glider\n[General]\nPodRocketType=Package\nPodRocketDamage=120\nPodRocketTiltFrames=15\n[CombatDamage]\nPodWarhead=Pop\n[Pop]\nRocker=yes\n[Blank]\n";

    fn load(text: &str) -> WeaponType {
        let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
        rules.weapons.get("launch").unwrap().clone()
    }

    #[test]
    fn duplicate_launchers_can_agree_on_one_payload() {
        let weapon = load(RULES);
        assert_eq!(weapon.impact_warhead(), Some("Pop"));
        let m = weapon.missile.unwrap();
        assert_eq!(m.image, "Glider");
        assert_eq!(m.acceleration, None);
        assert_eq!((m.damage, m.speed, m.pause, m.rise), (120, 17, 0, 15));
    }

    #[test]
    fn elite_slots_resolve_their_own_launcher_and_reject_conflicting_payloads() {
        let elite = RULES.replace("Primary=Launch", "WeaponCount=2\nEliteWeapon2=Launch");
        assert_eq!(load(&elite).missile.unwrap().aircraft, "Package");
        let conflict = elite.replace("Spawns=package", "Spawns=Other");
        assert!(load(&conflict).missile.is_none());
    }

    #[test]
    fn pitch_requires_two_bounded_values_on_the_selected_profile() {
        let read = |fields: &str| {
            let ini = RULES.replace(
                "[General]",
                &format!("[General]\nOtherPitchInitial=0\nOtherPitchFinal=1\n{fields}"),
            );
            load(&ini).missile.unwrap().pitch
        };
        assert_eq!(read(""), None);
        assert_eq!(read("PodRocketPitchInitial=0"), None);
        assert_eq!(read("PodRocketPitchFinal=0.5"), None);
        assert_eq!(
            read("PodRocketPitchInitial=0.21\nPodRocketPitchFinal=1.0")
                .unwrap()
                .map(Decimal::units),
            [210000, 1000000]
        );
        for bad in ["-1", "bad", "1.000001", "99999999999999999999"] {
            assert_eq!(
                read(&format!(
                    "PodRocketPitchInitial={bad}\nPodRocketPitchFinal=1"
                )),
                None
            );
            assert_eq!(
                read(&format!(
                    "PodRocketPitchInitial=0\nPodRocketPitchFinal={bad}"
                )),
                None
            );
        }
    }

    #[test]
    fn acceleration_is_optional_and_belongs_to_the_selected_profile() {
        let read = |value: &str| {
            let ini = RULES.replace(
                "[General]",
                &format!("[General]\nOtherAcceleration=7\nPodRocketAcceleration={value}"),
            );
            load(&ini).missile.unwrap().acceleration
        };
        assert_eq!(read(".4").unwrap().units(), 400_000);
        for value in ["0", "-1", "bad", "99999999999999999999"] {
            assert_eq!(read(value), None);
        }
    }

    const ELITE: &str = "[AircraftTypes]
0=V3ROCKET
1=DMISL
2=CMISL
[V3ROCKET]
MissileSpawn=yes
Speed=15
[DMISL]
MissileSpawn=yes
Speed=18
[CMISL]
MissileSpawn=yes
Speed=20
[VehicleTypes]
0=V3
1=DRED
2=Boat
[V3]
Primary=LaunchV3
Spawns=V3ROCKET
[DRED]
Primary=LaunchDM
Spawns=DMISL
[Boat]
Secondary=LaunchCM
Spawns=CMISL
[LaunchV3]
Spawner=yes
Damage=1
ROF=150
Range=18
[LaunchDM]
Spawner=yes
Damage=1
ROF=50
Range=25
[LaunchCM]
Spawner=yes
Damage=1
ROF=50
Range=20
[General]
V3RocketType=V3ROCKET
V3RocketDamage=200
V3RocketEliteDamage=400
DMislType=DMISL
DMislDamage=300
DMislEliteDamage=600
CMislType=CMISL
CMislDamage=200
CMislEliteDamage=250
[CombatDamage]
V3Warhead=V3WH
V3EliteWarhead=V3EWH
DMislWarhead=DMISLWH
DMislEliteWarhead=DMISLEWH
CMislWarhead=CMISLWH
CMislEliteWarhead=CMISLEWH
[V3WH]
[V3EWH]
[DMISLWH]
[DMISLEWH]
[CMISLWH]
[CMISLEWH]
";

    fn load_named(text: &str, weapon: &str) -> WeaponType {
        let rules = Rules::load(&IniFile::parse(text), &IniFile::default());
        rules.weapons.get(weapon).unwrap().clone()
    }

    #[test]
    fn elite_missile_profiles_read_damage_and_warhead_for_each_stem() {
        let rules = Rules::load(&IniFile::parse(ELITE), &IniFile::default());
        for (weapon, damage, elite, warhead, elite_warhead) in [
            ("LaunchV3", 200, 400, "V3WH", "V3EWH"),
            ("LaunchDM", 300, 600, "DMISLWH", "DMISLEWH"),
            ("LaunchCM", 200, 250, "CMISLWH", "CMISLEWH"),
        ] {
            let w = rules.weapons.get(weapon).unwrap();
            let m = w.missile.as_ref().unwrap();
            assert_eq!(m.damage, damage, "{weapon}");
            assert_eq!(m.elite_damage, Some(elite), "{weapon}");
            assert_eq!(m.warhead, warhead, "{weapon}");
            assert_eq!(m.elite_warhead.as_deref(), Some(elite_warhead), "{weapon}");
            assert_eq!(w.damage_for(false), Some(damage), "{weapon}");
            assert_eq!(w.damage_for(true), Some(elite), "{weapon}");
            assert_eq!(w.impact_warhead_for(false), Some(warhead), "{weapon}");
            assert_eq!(w.impact_warhead_for(true), Some(elite_warhead), "{weapon}");
            assert!(w.has_elite_missile(), "{weapon}");
            assert!(rules.warheads.get(elite_warhead).is_some(), "{weapon}");
            assert_ne!(w.source_id_for(false), w.source_id_for(true), "{weapon}");
            assert_eq!(w.source_id_for(false), w.source_id(), "{weapon}");
            assert_eq!(
                rules
                    .weapon_for_source(w.source_id_for(true))
                    .map(|(_, elite)| elite),
                Some(true),
                "{weapon}"
            );
            assert_eq!(
                rules
                    .weapon_for_source(w.source_id_for(false))
                    .map(|(_, elite)| elite),
                Some(false),
                "{weapon}"
            );
        }
    }

    #[test]
    fn missing_or_hostile_elite_parts_fall_back_to_the_ordinary_value() {
        let cases = [
            ("", "", None, None),
            ("V3RocketEliteDamage=400\n", "", Some(400), None),
            ("", "V3EliteWarhead=V3EWH\n", None, Some("V3EWH")),
            ("V3RocketEliteDamage=-5\n", "", None, None),
            ("V3RocketEliteDamage=0\n", "", None, None),
            ("V3RocketEliteDamage=bad\n", "", None, None),
            ("", "V3EliteWarhead=Missing\n", None, None),
            (
                "V3RocketEliteDamage=-1\n",
                "V3EliteWarhead=Missing\n",
                None,
                None,
            ),
            (
                "V3RocketEliteDamage=400\n",
                "V3EliteWarhead=Missing\n",
                Some(400),
                None,
            ),
            (
                "V3RocketEliteDamage=-1\n",
                "V3EliteWarhead=V3EWH\n",
                None,
                Some("V3EWH"),
            ),
        ];
        let base = ELITE
            .replace("V3RocketEliteDamage=400\n", "")
            .replace("V3EliteWarhead=V3EWH\n", "");
        for (general, combat, damage, warhead) in cases {
            let text = base
                .replacen("[General]\n", &format!("[General]\n{general}"), 1)
                .replacen("[CombatDamage]\n", &format!("[CombatDamage]\n{combat}"), 1);
            let label = format!("{general}{combat}");
            let w = load_named(&text, "LaunchV3");
            let m = w.missile.as_ref().unwrap();
            assert_eq!(m.elite_damage, damage, "{label}");
            assert_eq!(m.elite_warhead.as_deref(), warhead, "{label}");
            assert_eq!(
                w.impact_warhead_for(true),
                warhead.or(Some("V3WH")),
                "{label}"
            );
            assert_eq!(w.damage_for(true), damage.or(Some(200)), "{label}");
            assert_eq!(
                w.has_elite_missile(),
                damage.is_some() || warhead.is_some(),
                "{label}"
            );
        }
        // A map can add an elite warhead section and point the key at it.
        let added = ELITE.replace("[V3EWH]", "[V3EWH]\nCellSpread=4\n[OtherEWH]\nCellSpread=5");
        let w = load_named(
            &added.replace("V3EliteWarhead=V3EWH", "V3EliteWarhead=OtherEWH"),
            "LaunchV3",
        );
        assert_eq!(w.impact_warhead_for(true), Some("OtherEWH"));
    }

    #[test]
    fn elite_values_outside_the_sim_domain_fall_back_to_ordinary() {
        for (value, expected) in [
            ("-1", None),
            ("0", None),
            ("2147483647", Some(2_147_483_647)),
            ("2147483648", None),
            ("9223372036854775807", None),
        ] {
            let text = ELITE.replace(
                "V3RocketEliteDamage=400",
                &format!("V3RocketEliteDamage={value}"),
            );
            let w = load_named(&text, "LaunchV3");
            let m = w.missile.as_ref().unwrap();
            assert_eq!(m.elite_damage, expected, "{value}");
            assert_eq!(w.damage_for(true), expected.or(Some(200)), "{value}");
        }
        for verses in [
            "99999999%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            "100%,100%",
            "bad,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
        ] {
            let text = ELITE.replace(
                "[V3EWH]",
                &format!("[V3EWH]\nCellSpread=2\nPercentAtMax=.5\nVerses={verses}"),
            );
            let w = load_named(&text, "LaunchV3");
            let m = w.missile.as_ref().unwrap();
            assert_eq!(m.elite_warhead, None, "{verses}");
            assert_eq!(w.impact_warhead_for(true), Some("V3WH"), "{verses}");
            assert_eq!(w.damage_for(true), Some(400), "{verses}");
            assert!(w.has_elite_missile(), "{verses}");
        }
    }

    #[test]
    fn ambiguous_or_malformed_bindings_never_borrow_another_body() {
        for (key, bad) in [
            ("Spawns=package", "Spawns=Other"),
            ("Spawner=yes", "Spawner=no"),
            ("MissileSpawn=yes", "MissileSpawn=no"),
            ("Speed=17", "Speed=0"),
            ("TiltFrames=15", "TiltFrames=65535"),
            (
                "PodRocketType=Package",
                "PodRocketType=Package\nAnotherType=Package",
            ),
            ("PodWarhead=Pop", "PodWarhead=Unknown"),
        ] {
            let w = load(&RULES.replace(key, bad));
            assert_eq!(w.impact_warhead(), Some("Blank"), "{bad}");
            assert_eq!(w.missile, None);
        }
    }
}
