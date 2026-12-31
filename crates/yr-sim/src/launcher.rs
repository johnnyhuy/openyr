//! Each release arms an independent flight. The invisible trigger never
//! enters the instant-hit queue. Ordinary shots keep their existing path.
mod motion;
mod salvo;

use crate::{
    hash::Hasher,
    save::{require, SaveError},
    terrain::Ground,
    Fix, Projectile, Sim, Unit, WeaponSpec,
};
use motion::Motor;
use salvo::RackSpec;
pub(crate) use salvo::{Rack, Release};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Launchers(BTreeMap<u16, Launcher>);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Launcher {
    pub weapon: WeaponSpec,
    pub secondary: bool,
    pub delay: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) rack: Option<RackSpec>,
    /// Millionths of a lepton per tick squared. Older profiles have no ramp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    acceleration: Option<i64>,
}

/// Fixed launch position and orientation survive movement or loss of the launcher.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub kind: u16,
    pub facing: u8,
    pub start: (Fix, Fix),
    pub remaining: u16,
    /// Select the second firing point even if the launcher has since moved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    motor: Option<Motor>,
}

impl Launch {
    pub fn has_motor(self) -> bool {
        self.motor.is_some()
    }

    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"FLIGHT01"));
        h.write_u64(self.remaining.into());
        if let Some(motor) = self.motor {
            motor.hash(h, self.kind);
        }
    }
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

    pub fn launch(self, u: &Unit, second: bool) -> Launch {
        Launch {
            kind: u.kind,
            facing: u.weapon_facing(),
            start: (u.x, u.y),
            remaining: self.delay,
            second,
            motor: self.acceleration.map(|_| Motor::default()),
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

    pub fn powered_step(
        &self,
        launch: &mut Launch,
        cap: Fix,
        from: (Fix, Fix),
        to: (Fix, Fix),
    ) -> Option<(Fix, Fix)> {
        let motor = launch.motor.as_mut()?;
        let rate = self.0.get(&launch.kind)?.acceleration?;
        Some(motor.step(rate, cap, from, to))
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
            if let Some(spec) = entry.rack {
                spec.hash(h);
            }
            if let Some(rate) = entry.acceleration {
                h.write_u64(u64::from_be_bytes(*b"ACCEL001"));
                h.write_i64(rate);
            }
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
                    && entry.delay <= 8192
                    && entry.acceleration.is_none_or(|rate| {
                        rate > 0
                            && rate <= i64::from(w.projectile_speed.raw()) * Decimal::ONE.units()
                    }),
                "invalid launcher profile",
            )?;
        }
        Ok(())
    }

    pub fn validate_flight(
        &self,
        p: &Projectile,
        blasts: &crate::blast::Blasts,
        ranks: &crate::veterancy::Veterancy,
    ) -> Result<(), SaveError> {
        let Some(state) = p.launch else { return Ok(()) };
        crate::save::point(state.start)?;
        require(
            self.0.get(&state.kind).is_some_and(|spec| {
                let valid = match (spec.acceleration, state.motor) {
                    (Some(rate), Some(motor)) => motor.valid(rate, p.speed, state.remaining),
                    (None, None) => true,
                    _ => false,
                };
                // The launcher may be gone, so accept either damage it could
                // have fired with. The area always matches the hit.
                let mut fired =
                    std::iter::once(spec.weapon).chain(ranks.boosted(state.kind, spec.weapon));
                valid
                    && (!state.second || spec.rack.is_some_and(RackSpec::paired))
                    && state.remaining <= spec.delay
                    && (state.remaining == 0 || state.start == (p.x, p.y))
                    && p.speed == spec.weapon.projectile_speed
                    && p.origin.is_some_and(|o| {
                        fired.any(|w| {
                            (o.weapon, o.damage) == (w.source, w.damage)
                                && p.blast == blasts.key(state.kind, None, spec.secondary, w)
                        })
                    })
            }),
            "invalid missile flight",
        )
    }
}

impl Sim {
    /// Identify the resolved launcher slot, including after a shooter is lost.
    /// Old matches without a launcher table keep their original trigger.
    pub fn missile_source(&self, kind: u16, secondary: bool) -> Option<u64> {
        self.launchers
            .0
            .get(&kind)
            .filter(|entry| entry.secondary == secondary)?
            .weapon
            .source
    }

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
                            rack: RackSpec::read(t, w),
                            acceleration: profile.acceleration.map(|value| {
                                value
                                    .units()
                                    .saturating_mul(crate::combat::SPEED_SCALE)
                                    .min(
                                        i64::from(weapon.projectile_speed.raw())
                                            * Decimal::ONE.units(),
                                    )
                            }),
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
#[cfg(test)]
pub(crate) use tests::paired as paired_launcher_rules;
