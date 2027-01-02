//! Hover vehicle movement tuning (`[General] HoverBoost`, `HoverAcceleration`,
//! `HoverBrake`, plus per-type `Accelerates=false`) (#1857).
//!
//! Vertical hover height and bobbing are presentation-only (`yr-app`) and
//! never enter simulation state or the state hash. Older saves omit this
//! table and keep identical bytes and hashes.

use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    terrain::Loco,
    Fix, Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yr_rules::{Decimal, Rules, TechnoKind};

const TICKS_PER_MINUTE: i128 = 900;
const MAX_RAMP_TICKS: u16 = 10_000;
const BASE_PACE: u16 = 256;
const MAX_BOOST: Decimal = Decimal::from_int(10);

fn is_zero_dec(v: &Decimal) -> bool {
    *v == Decimal::ZERO
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

/// Per-unit deterministic hover velocity scale. Omitted when stationary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Motion {
    /// Current speed multiplier in 1/256 units (`256` = 100% base speed).
    pub(crate) pace: u16,
    /// Heading of the previous straight step; turning resets straightaway boost.
    pub(crate) heading: u8,
}

impl Motion {
    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"HOVRMOVE"));
        h.write_u64(u64::from(self.pace));
        h.write_u64(u64::from(self.heading));
    }
}

/// Match-wide hover physics from `[General]`. Empty in older saves.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HoverRules {
    /// Straightaway speed multiplier (`HoverBoost`, e.g. 1.5). Zero means disabled.
    #[serde(default, skip_serializing_if = "is_zero_dec")]
    pub(crate) boost: Decimal,
    /// Ticks to accelerate from 0 to 100% (`HoverAcceleration` * 900).
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub(crate) accel_ticks: u16,
    /// Ticks to brake from 100% to 0 (`HoverBrake` * 900).
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub(crate) brake_ticks: u16,
    /// Hover vehicle kinds with `Accelerates=false` (e.g. `ROBO`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) no_accel: BTreeSet<u16>,
}

fn minutes_to_ticks(value: Option<Decimal>) -> u16 {
    let Some(v) = value.filter(|v| *v > Decimal::ZERO) else {
        return 0;
    };
    let ticks = (i128::from(v.units()) * TICKS_PER_MINUTE + 999_999) / 1_000_000;
    u16::try_from(ticks.clamp(1, i128::from(MAX_RAMP_TICKS))).unwrap_or(MAX_RAMP_TICKS)
}

impl HoverRules {
    pub(crate) fn empty(&self) -> bool {
        self.boost == Decimal::ZERO
            && self.accel_ticks == 0
            && self.brake_ticks == 0
            && self.no_accel.is_empty()
    }

    pub(crate) fn active(&self) -> bool {
        self.boost > Decimal::ZERO
    }

    /// Maximum straightaway pace in 1/256 units (at least `BASE_PACE`).
    pub(crate) fn max_pace(&self) -> u16 {
        let boosted = (i128::from(self.boost.units()) * i128::from(BASE_PACE)
            / i128::from(Decimal::ONE.units()))
        .clamp(i128::from(BASE_PACE), i128::from(u16::MAX));
        boosted as u16
    }

    pub(crate) fn skips_accel(&self, kind: u16) -> bool {
        self.no_accel.contains(&kind)
    }

    pub(crate) fn accel_step(&self) -> u16 {
        if self.accel_ticks == 0 {
            BASE_PACE
        } else {
            BASE_PACE.div_ceil(self.accel_ticks).max(1)
        }
    }

    pub(crate) fn brake_step(&self) -> u16 {
        if self.brake_ticks == 0 {
            BASE_PACE
        } else {
            BASE_PACE.div_ceil(self.brake_ticks).max(1)
        }
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"HOVER001"));
        h.write_i64(self.boost.units());
        h.write_u64(u64::from(self.accel_ticks));
        h.write_u64(u64::from(self.brake_ticks));
        h.write_u64(self.no_accel.len() as u64);
        for &kind in &self.no_accel {
            h.write_u64(u64::from(kind));
        }
    }
}

impl Sim {
    /// Configure hover physics and hover land rules for new matches.
    pub fn configure_hover(&mut self, kinds: &[String], rules: &Rules) {
        self.hover = HoverRules::default();
        if self.uses_legacy_kernels() {
            return;
        }
        if let Some(grid) = &mut self.terrain {
            grid.configure_hover_land(&rules.globals.land);
        }
        let g = &rules.globals;
        let boost = g
            .hover_boost
            .filter(|&v| v > Decimal::ZERO && v <= MAX_BOOST)
            .unwrap_or(Decimal::ONE);
        let accel_ticks = minutes_to_ticks(g.hover_acceleration);
        let brake_ticks = minutes_to_ticks(g.hover_brake);
        let no_accel = types(kinds, rules)
            .into_iter()
            .filter(|(_, t)| {
                t.kind == TechnoKind::Vehicle
                    && t.is_hover_vehicle()
                    && t.accelerates == Some(false)
            })
            .map(|(kind, _)| kind)
            .collect();
        self.hover = HoverRules {
            boost,
            accel_ticks,
            brake_ticks,
            no_accel,
        };
        self.configure_hover_docks(kinds, rules);
    }

    pub fn uses_hover_rules(&self) -> bool {
        self.hover.active()
    }

    /// Update `u.hover_motion` for one movement step along `heading` and scale
    /// `base_budget` by the resulting pace. Non-hover units pass through unchanged.
    pub(crate) fn hover_step_budget(
        &mut self,
        i: usize,
        base_budget: Fix,
        heading: u8,
        remaining_dist: i32,
    ) -> Fix {
        if self.units[i].loco != Loco::Hover || !self.hover.active() {
            return base_budget;
        }
        let kind = self.units[i].kind;
        let instant = self.hover.skips_accel(kind);
        let max_pace = self.hover.max_pace();
        let accel = self.hover.accel_step();
        let brake = self.hover.brake_step();
        let braking = !instant
            && self.hover.brake_ticks > 0
            && self.units[i].path.len() <= 1
            && remaining_dist > 0
            && i64::from(remaining_dist)
                <= i64::from(base_budget.raw()) * i64::from(self.hover.brake_ticks) / 2;

        let next_pace = match self.units[i].hover_motion {
            None => {
                if instant || self.hover.accel_ticks == 0 {
                    BASE_PACE
                } else {
                    accel.min(BASE_PACE)
                }
            }
            Some(prev) => {
                let same_dir = prev.heading == heading;
                let base = if same_dir {
                    prev.pace
                } else {
                    prev.pace.min(BASE_PACE)
                };
                if braking {
                    let floor = brake.clamp(16, BASE_PACE);
                    base.saturating_sub(brake).max(floor)
                } else if instant || self.hover.accel_ticks == 0 {
                    if same_dir {
                        max_pace
                    } else {
                        BASE_PACE
                    }
                } else if same_dir {
                    base.saturating_add(accel).min(max_pace)
                } else {
                    base.saturating_add(accel).min(BASE_PACE)
                }
            }
        };
        self.units[i].hover_motion = Some(Motion {
            pace: next_pace,
            heading,
        });
        let raw = i64::from(base_budget.raw()) * i64::from(next_pace) / i64::from(BASE_PACE);
        Fix::from_raw(raw.max(i64::from(base_budget.raw() > 0)) as i32)
    }

    pub(crate) fn validate_hover(&self) -> Result<(), SaveError> {
        let h = &self.hover;
        if h.empty() {
            require(
                self.units.iter().all(|u| u.hover_motion.is_none()),
                "hover motion without hover rules",
            )?;
            return Ok(());
        }
        require(
            !self.uses_legacy_kernels()
                && h.boost > Decimal::ZERO
                && h.boost <= MAX_BOOST
                && h.accel_ticks <= MAX_RAMP_TICKS
                && h.brake_ticks <= MAX_RAMP_TICKS,
            "invalid hover rules",
        )?;
        let max_pace = h.max_pace();
        for u in &self.units {
            if let Some(m) = u.hover_motion {
                require(
                    u.loco == Loco::Hover
                        && (1..=max_pace).contains(&m.pace)
                        && !self.is_deactivated(u.id),
                    "invalid unit hover motion",
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
