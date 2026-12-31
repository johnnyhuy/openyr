//! Charge turrets step through their numbered turret models as the shot's
//! reload counts down. The art and step choices are in `docs/formats/vxl.md`.

use super::{check_render_cancel, ChargeReload, HashMap, IniFile, Rules};

#[derive(Default)]
pub(super) struct ChargeArt {
    counts: HashMap<String, u8>,
}

impl ChargeArt {
    pub(super) fn load(
        rules: &Rules,
        ini: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut art = Self::default();
        for t in rules.vehicles.iter() {
            check_render_cancel(cancelled)?;
            // A gunner already chooses numbered turrets through its passenger.
            if !t.is_charge_turret || t.gunner {
                continue;
            }
            let Some(s) = ini.section(&t.id) else {
                continue;
            };
            let Some(count) = s
                .get("TurretCount")
                .and_then(|v| v.trim().parse::<u8>().ok())
                .filter(|&n| n > 1)
            else {
                continue;
            };
            art.counts.insert(t.id.to_ascii_uppercase(), count);
        }
        Ok(art)
    }

    /// `None` when this type does not step; `Some(0)` is the plain turret.
    pub(super) fn variant(&self, id: &str, reload: Option<ChargeReload>) -> Option<u8> {
        let count = *self.counts.get(&id.to_ascii_uppercase())?;
        let Some(state) = reload else {
            return Some(0);
        };
        if state.left == 0 || state.reload == 0 {
            return Some(0);
        }
        // A promotion can shorten the current reload below the shot's wait.
        let left = state.left.min(state.reload);
        let elapsed = u64::from(state.reload - left);
        let slice = elapsed * u64::from(count) / u64::from(state.reload);
        Some(count - 1 - slice as u8)
    }
}
