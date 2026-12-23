//! A launch order arms one delayed flight. The invisible trigger never
//! enters the instant-hit queue. Ordinary shots keep their existing path.
use crate::{
    hash::Hasher,
    save::{require, SaveError},
    terrain::Ground,
    Fix, Projectile, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::Rules;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Launchers(BTreeMap<u16, Launcher>);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Launcher {
    pub weapon: WeaponSpec,
    pub secondary: bool,
    pub delay: u16,
}

/// Fixed launch position and orientation survive movement or loss of the launcher.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub kind: u16,
    pub facing: u8,
    pub start: (Fix, Fix),
    pub remaining: u16,
}

impl Launcher {
    /// A dual-weapon unit retains its normal primary on water.
    pub fn targets(&self, sim: &Sim, (x, y): (Fix, Fix)) -> bool {
        if !self.secondary {
            return true;
        }
        let (Ok(x), Ok(y)) = (
            u16::try_from(x.to_int_floor()),
            u16::try_from(y.to_int_floor()),
        ) else {
            return false;
        };
        sim.terrain
            .as_ref()
            .and_then(|t| t.cell(x, y))
            .is_some_and(|c| !matches!(c.ground, Ground::Water | Ground::Absent))
    }

    pub fn launch(self, u: &Unit) -> Launch {
        Launch {
            kind: u.kind,
            facing: u.facing,
            start: (u.x, u.y),
            remaining: self.delay,
        }
    }
}

impl Launchers {
    pub fn get(&self, u: &Unit, mode: Option<u8>) -> Option<&Launcher> {
        if mode.is_some() || u.stance.is_some() || u.weapon.is_none() {
            return None;
        }
        self.0.get(&u.kind)
    }

    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"LAUNCH01"));
        h.write_u64(self.0.len() as u64);
        for (&kind, entry) in &self.0 {
            h.write_u64(kind.into());
            h.write_u64(entry.delay.into());
            h.write_u64(entry.secondary.into());
            entry.weapon.hash(h);
        }
    }

    pub fn validate(&self) -> Result<(), SaveError> {
        for entry in self.0.values() {
            let w = entry.weapon;
            crate::save::weapon(w)?;
            require(
                w.projectile_speed > Fix::ZERO
                    && w.damage > 0
                    && w.rof_ticks > 0
                    && entry.delay <= 8192,
                "invalid launcher profile",
            )?;
        }
        Ok(())
    }

    pub fn validate_flight(&self, p: &Projectile) -> Result<(), SaveError> {
        let Some(state) = p.launch else { return Ok(()) };
        crate::save::point(state.start)?;
        require(
            self.0.get(&state.kind).is_some_and(|spec| {
                state.remaining <= spec.delay
                    && (state.remaining == 0 || state.start == (p.x, p.y))
                    && p.speed == spec.weapon.projectile_speed
                    && p.origin.is_some_and(|o| {
                        o.weapon == spec.weapon.source && o.damage == spec.weapon.damage
                    })
            }),
            "invalid missile flight",
        )
    }
}

impl Sim {
    /// Resolve the launcher per kind, after the legacy setup fingerprint.
    pub fn configure_launchers(&mut self, kinds: &[String], rules: &Rules) {
        self.launchers.0 = kinds
            .iter()
            .enumerate()
            .filter_map(|(i, name)| {
                let t = rules.techno(name)?;
                let kind = u16::try_from(i).ok()?;
                for (secondary, id) in [(false, &t.primary), (true, &t.secondary)] {
                    let Some(w) = id.as_ref().and_then(|id| rules.weapons.get(id)) else {
                        continue;
                    };
                    let Some(profile) = &w.missile else { continue };
                    let weapon = WeaponSpec::from_rules(rules, &w.id)?;
                    if weapon.rof_ticks == 0 || weapon.projectile_speed == Fix::ZERO {
                        return None;
                    }
                    return Some((
                        kind,
                        Launcher {
                            weapon,
                            secondary,
                            delay: profile.pause.checked_add(profile.rise)?,
                        },
                    ));
                }
                None
            })
            .collect();
    }
}

#[cfg(test)]
mod tests;
