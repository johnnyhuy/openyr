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
        let warhead = reference(Some(combat), &format!("{key}Warhead")).or_else(|| {
            reference(
                Some(combat),
                &format!("{}Warhead", key.strip_suffix("ROCKET")?),
            )
        })?;
        ini.section(&warhead)?;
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
