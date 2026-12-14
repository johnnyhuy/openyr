//! The first passenger's rules mode selects a visual attachment. Several
//! modes can share the same art. Keep the choice out of simulation state.

use super::{check_render_cancel, HashMap, IniFile, Rules};

#[derive(Default)]
pub(super) struct PassengerArt {
    modes: HashMap<String, u8>,
    carriers: HashMap<String, Variants>,
}

struct Variants {
    empty: u8,
    by_mode: HashMap<u8, u8>,
}

impl PassengerArt {
    pub(super) fn load(
        rules: &Rules,
        ini: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut art = Self::default();
        for t in rules.vehicles.iter() {
            check_render_cancel(cancelled)?;
            let Some(s) = ini.section(&t.id) else {
                continue;
            };
            if s.get_bool("Gunner") != Some(true) {
                continue;
            }
            let Some(count) = s
                .get("TurretCount")
                .and_then(|v| v.trim().parse::<u8>().ok())
                .filter(|&n| n > 0)
            else {
                continue;
            };
            // Map entries override earlier values regardless of case.
            let mut fields = HashMap::new();
            for (key, value) in &s.entries {
                let key = key.to_ascii_uppercase();
                if key.ends_with("TURRETINDEX") || key.ends_with("TURRETWEAPON") {
                    fields.insert(key, value.trim().parse::<u8>().ok());
                }
            }
            let index = |key: &str| fields.get(key).copied().flatten().filter(|&i| i < count);
            let empty = index("NORMALTURRETINDEX").unwrap_or(0);
            let mut by_mode = HashMap::new();
            // Resolve pairs by their shared prefix. A later entry wins if
            // two names select the same mode.
            for (key, _) in &s.entries {
                let key = key.to_ascii_uppercase();
                let Some(prefix) = key.strip_suffix("TURRETWEAPON") else {
                    continue;
                };
                if let (Some(mode), Some(part)) =
                    (fields[&key], index(&format!("{prefix}TURRETINDEX")))
                {
                    by_mode.insert(mode, part);
                }
            }
            art.carriers
                .insert(t.id.to_ascii_uppercase(), Variants { empty, by_mode });
        }
        if !art.carriers.is_empty() {
            for t in rules.infantry.iter() {
                check_render_cancel(cancelled)?;
                if let Some(mode) = ini
                    .value(&t.id, "IFVMode")
                    .and_then(|v| v.trim().parse().ok())
                {
                    art.modes.insert(t.id.to_ascii_uppercase(), mode);
                }
            }
        }
        Ok(art)
    }

    pub(super) fn variant(&self, id: &str, passenger: Option<&str>) -> u8 {
        let Some(variants) = self.carriers.get(id) else {
            return 0;
        };
        passenger
            .and_then(|name| self.modes.get(&name.to_ascii_uppercase()))
            .and_then(|mode| variants.by_mode.get(mode))
            .copied()
            .unwrap_or(variants.empty)
    }
}
