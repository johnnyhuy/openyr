//! Force Shield charge, fire, building cover and the owner blackout.
//! Saves without this table keep unshielded buildings and the same bytes.
use crate::{
    hash::Hasher,
    save::{require, SaveError},
    Building, Sim, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules};

const TICKS_PER_MINUTE: i64 = 900;
const MAX_RADIUS: i64 = 64;
const MAX_TICKS: i64 = 1_000_000;

/// Resolved rules stay with the match. An empty table is omitted.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForceShield {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    labs: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    recharge: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    powered: bool,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    radius: u16,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    duration: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    blackout: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    owners: BTreeMap<u8, OwnerState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    shielded: BTreeMap<u32, u32>,
    /// What the latest step fired, for drawing and sound. Never saved or
    /// hashed.
    #[serde(skip)]
    fired: Vec<ShieldShot>,
}

/// A Force Shield the simulation accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShieldShot {
    pub owner: u8,
    pub cell: (u16, u16),
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnerState {
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    charged: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    blackout: u32,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

pub(crate) fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

impl ForceShield {
    pub(crate) fn empty(&self) -> bool {
        self.labs.is_empty()
            && self.owners.is_empty()
            && self.shielded.is_empty()
            && self.recharge == 0
    }

    pub(crate) fn blocks(&self, id: u32) -> bool {
        self.shielded.get(&id).copied().unwrap_or(0) > 0
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"FSHLD001"));
        h.write_u64(self.labs.len() as u64);
        for &kind in &self.labs {
            h.write_u64(kind.into());
        }
        h.write_u64(self.recharge.into());
        h.write_u64(self.powered.into());
        h.write_u64(self.radius.into());
        h.write_u64(self.duration.into());
        h.write_u64(self.blackout.into());
        h.write_u64(self.owners.len() as u64);
        for (&owner, state) in &self.owners {
            h.write_u64(owner.into());
            h.write_u64(state.charged.into());
            h.write_u64(state.blackout.into());
        }
        h.write_u64(self.shielded.len() as u64);
        for (&id, &left) in &self.shielded {
            h.write_u64(id.into());
            h.write_u64(left.into());
        }
    }
}

pub(crate) fn minutes_to_ticks(minutes: Decimal) -> Option<u32> {
    if minutes.units() <= 0 {
        return None;
    }
    let ticks = i128::from(minutes.units()) * i128::from(TICKS_PER_MINUTE) / 1_000_000;
    u32::try_from(ticks).ok().filter(|&t| t > 0)
}

fn bound_ticks(value: Option<i64>) -> Option<u32> {
    let value = value?;
    (1..=MAX_TICKS).contains(&value).then_some(value as u32)
}

impl Sim {
    /// New matches only. Saves from before this table keep unshielded buildings.
    pub fn configure_force_shield(&mut self, kinds: &[String], rules: &Rules) {
        let mut labs = BTreeSet::new();
        let mut recharge = None;
        let mut powered = false;
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            let Some(id) = t.super_weapon.as_deref() else {
                continue;
            };
            let Some(sw) = rules.superweapons.get(id) else {
                continue;
            };
            if sw.kind.as_deref() != Some("ForceShield") {
                continue;
            }
            labs.insert(kind);
            if recharge.is_none() {
                recharge = sw.recharge_time.and_then(minutes_to_ticks);
                powered = sw.is_powered == Some(true);
            }
        }
        let radius = rules
            .globals
            .force_shield_radius
            .filter(|&r| (1..=MAX_RADIUS).contains(&r))
            .map(|r| r as u16);
        let duration = bound_ticks(rules.globals.force_shield_duration);
        let blackout = bound_ticks(rules.globals.force_shield_blackout_duration);
        self.force_shield = match (labs.is_empty(), recharge, radius, duration, blackout) {
            (false, Some(recharge), Some(radius), Some(duration), Some(blackout)) => ForceShield {
                labs,
                recharge,
                powered,
                radius,
                duration,
                blackout,
                ..ForceShield::default()
            },
            _ => ForceShield::default(),
        };
    }

    pub fn force_shield_enabled(&self) -> bool {
        !self.force_shield.empty()
    }

    /// Charge progress as elapsed ticks over the recharge length.
    pub fn force_shield_charge(&self, owner: u8) -> (u32, u32) {
        let charged = self
            .force_shield
            .owners
            .get(&owner)
            .map(|s| s.charged)
            .unwrap_or(0);
        (charged, self.force_shield.recharge)
    }

    pub fn has_force_shield_lab(&self, owner: u8) -> bool {
        self.owns_force_shield_lab(owner)
    }

    pub fn force_shield_ready(&self, owner: u8) -> bool {
        let (charged, recharge) = self.force_shield_charge(owner);
        recharge > 0
            && charged >= recharge
            && self.owns_force_shield_lab(owner)
            && !self.power_held(owner, crate::Power::Shield)
    }

    pub(crate) fn force_shield_needs_power(&self) -> bool {
        self.force_shield.powered
    }

    /// Whether `owner` may aim the shield at this cell. The game's manual
    /// uses it on a friendly structure, and no match has allied sides yet.
    pub fn force_shield_target(&self, owner: u8, cell: (u16, u16)) -> bool {
        self.buildings
            .iter()
            .any(|b| b.owner == owner && b.hp > 0 && footprint_in_radius(b, cell, 0))
    }

    pub fn building_shield_ticks(&self, id: u32) -> u32 {
        self.force_shield.shielded.get(&id).copied().unwrap_or(0)
    }

    pub fn force_shield_blackout_ticks(&self, owner: u8) -> u32 {
        self.force_shield
            .owners
            .get(&owner)
            .map(|s| s.blackout)
            .unwrap_or(0)
    }

    pub(crate) fn force_shield_blacked_out(&self, owner: u8) -> bool {
        self.force_shield_blackout_ticks(owner) > 0
    }

    pub(crate) fn validate_force_shield(&self) -> Result<(), SaveError> {
        let t = &self.force_shield;
        if t.empty() {
            return Ok(());
        }
        require(!self.uses_legacy_kernels(), "invalid force shield rules")?;
        require(
            !t.labs.is_empty()
                && t.recharge > 0
                && t.radius > 0
                && t.duration > 0
                && t.blackout > 0,
            "invalid force shield rules",
        )?;
        for (&owner, state) in &t.owners {
            require(owner != OWNER_NEUTRAL, "invalid force shield owner")?;
            require(
                state.charged <= t.recharge && state.blackout <= t.blackout,
                "force shield timers out of range",
            )?;
            if state.charged > 0 {
                require(
                    self.owns_force_shield_lab(owner),
                    "force shield charge without a lab",
                )?;
            }
        }
        for (&id, &left) in &t.shielded {
            require(
                left > 0
                    && left <= t.duration
                    && self.buildings.iter().any(|b| b.id == id && b.hp > 0),
                "invalid shielded building",
            )?;
        }
        Ok(())
    }

    pub(crate) fn fire_force_shield(&mut self, owner: u8, cell: (u16, u16)) {
        if self.force_shield.empty() || owner == OWNER_NEUTRAL {
            return;
        }
        if !self.force_shield_ready(owner) {
            return;
        }
        if !self.force_shield_target(owner, cell) {
            return;
        }
        let radius = i32::from(self.force_shield.radius);
        let duration = self.force_shield.duration;
        let blackout = self.force_shield.blackout;
        let ids: Vec<u32> = self
            .buildings
            .iter()
            .filter(|b| b.owner == owner && b.hp > 0 && footprint_in_radius(b, cell, radius))
            .map(|b| b.id)
            .collect();
        for id in ids {
            self.force_shield.shielded.insert(id, duration);
        }
        let state = self.force_shield.owners.entry(owner).or_default();
        state.charged = 0;
        state.blackout = blackout;
        self.force_shield.fired.push(ShieldShot { owner, cell });
    }

    /// The shots the latest step accepted, in order. Empty after a load.
    pub fn force_shield_shots(&self) -> &[ShieldShot] {
        &self.force_shield.fired
    }

    /// Count down cover and blackout at the start of the tick, before combat.
    pub(crate) fn force_shield_begin(&mut self) {
        self.force_shield.fired.clear();
        if self.force_shield.empty() {
            return;
        }
        self.force_shield.shielded.retain(|id, left| {
            if *left == 0 {
                return false;
            }
            *left -= 1;
            *left > 0 && self.buildings.iter().any(|b| b.id == *id && b.hp > 0)
        });
        for state in self.force_shield.owners.values_mut() {
            if state.blackout > 0 {
                state.blackout -= 1;
            }
        }
        self.force_shield
            .owners
            .retain(|_, state| state.charged > 0 || state.blackout > 0);
    }

    /// Drop a lost lab's charge, then advance the recharge.
    pub(crate) fn force_shield_phase(&mut self) {
        if self.force_shield.empty() {
            return;
        }
        let owners: Vec<u8> = self.force_shield.owners.keys().copied().collect();
        for owner in owners {
            if !self.owns_force_shield_lab(owner) {
                if let Some(state) = self.force_shield.owners.get_mut(&owner) {
                    state.charged = 0;
                }
            }
        }
        let recharge = self.force_shield.recharge;
        let powered = self.force_shield.powered;
        let mut charging = Vec::new();
        for b in &self.buildings {
            if b.hp > 0
                && b.packing.is_none()
                && b.owner != OWNER_NEUTRAL
                && self.force_shield.labs.contains(&b.kind)
                && !charging.contains(&b.owner)
            {
                charging.push(b.owner);
            }
        }
        for owner in charging {
            let low = {
                let (produced, drained) = self.power_of(owner);
                drained > produced
            };
            let state = self.force_shield.owners.entry(owner).or_default();
            if state.charged >= recharge || state.blackout > 0 {
                continue;
            }
            if powered && low {
                continue;
            }
            state.charged = state.charged.saturating_add(1).min(recharge);
        }
        self.force_shield
            .owners
            .retain(|_, state| state.charged > 0 || state.blackout > 0);
    }

    pub(crate) fn forget_force_shield(&mut self, id: u32) {
        self.force_shield.shielded.remove(&id);
    }

    fn owns_force_shield_lab(&self, owner: u8) -> bool {
        self.buildings.iter().any(|b| {
            b.owner == owner
                && b.hp > 0
                && b.packing.is_none()
                && self.force_shield.labs.contains(&b.kind)
        })
    }
}

pub(crate) fn footprint_in_radius(building: &Building, target: (u16, u16), radius: i32) -> bool {
    let (tx, ty) = (i32::from(target.0), i32::from(target.1));
    for dy in 0..building.size.1 {
        for dx in 0..building.size.0 {
            let cx = i32::from(building.cell.0) + i32::from(dx);
            let cy = i32::from(building.cell.1) + i32::from(dy);
            if (cx - tx).abs().max((cy - ty).abs()) <= radius {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests;
