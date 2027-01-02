mod curtain;
mod public;
use crate::{
    force_shield::minutes_to_ticks,
    hash::Hasher,
    save::{require, SaveError},
    Building, Sim, OWNER_NEUTRAL,
};
pub use public::PowerTimer;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, SuperWeaponType};

/// Stable codes for the match hash. The shield retains its own state and command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Power {
    Shield = 0,
    Reveal = 1,
    Curtain = 2,
    Missile = 3,
    Storm = 4,
    Sphere = 5,
    Mutator = 6,
    Dominator = 7,
}

impl Power {
    pub const CLICKABLE: &[Self] = &[Self::Shield, Self::Reveal, Self::Curtain];

    pub fn from_rules(sw: &SuperWeaponType) -> Option<Self> {
        Some(match sw.kind.as_deref()? {
            "ForceShield" => Self::Shield,
            "PsychicReveal" => Self::Reveal,
            "IronCurtain" => Self::Curtain,
            "MultiMissile" => Self::Missile,
            "LightningStorm" => Self::Storm,
            "ChronoSphere" => Self::Sphere,
            "GeneticConverter" => Self::Mutator,
            "PsychicDominator" => Self::Dominator,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Clock {
    providers: BTreeSet<u16>,
    ticks: u32,
    powered: bool,
    public: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    elapsed: BTreeMap<u8, u32>,
}

impl Clock {
    fn grants(&self, b: &Building) -> bool {
        b.owner != OWNER_NEUTRAL
            && b.hp > 0
            && b.packing.is_none()
            && self.providers.contains(&b.kind)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Powers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    curtain: Option<curtain::Curtain>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cover: BTreeMap<u32, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reveal_radius: Option<u8>,
    #[serde(skip)]
    fired: Vec<PowerShot>,
    #[serde(skip)]
    warnings: Vec<(Power, u8)>,
    enabled: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    disabled: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    clocks: BTreeMap<Power, Clock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerShot {
    pub owner: u8,
    pub power: Power,
    pub cell: (u16, u16),
}

impl Powers {
    pub(crate) fn surveys(&self) -> impl Iterator<Item = (PowerShot, u8)> + '_ {
        self.fired
            .iter()
            .filter(|s| s.power == Power::Reveal)
            .filter_map(|s| Some((*s, self.reveal_radius?)))
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"POWERS01"));
        h.write_u64(self.enabled.into());
        self.hash_curtain(h);
        h.write_u64(self.reveal_radius.unwrap_or_default().into());
        h.write_u64(self.disabled.len() as u64);
        for &kind in &self.disabled {
            h.write_u64(kind.into());
        }
        h.write_u64(self.clocks.len() as u64);
        for (&power, c) in &self.clocks {
            h.write_u64(power as u64);
            h.write_u64(c.ticks.into());
            h.write_u64(c.powered.into());
            h.write_u64(c.public.into());
            h.write_u64(c.providers.len() as u64);
            for &kind in &c.providers {
                h.write_u64(kind.into());
            }
            h.write_u64(c.elapsed.len() as u64);
            for (&owner, &elapsed) in &c.elapsed {
                h.write_u64(owner.into());
                h.write_u64(elapsed.into());
            }
        }
    }
}

const MAX_TICKS: u32 = 1_000_000;
/// ModEnc gives ten cells as the most that `PsychicRevealRadius` reaches.
const MAX_REVEAL: i64 = 10;

impl Sim {
    pub fn configure_powers(&mut self, kinds: &[String], rules: &Rules, enabled: bool) {
        let mut p = Powers {
            enabled,
            ..Default::default()
        };
        for (i, name) in kinds.iter().enumerate() {
            let Ok(kind) = u16::try_from(i) else { break };
            let Some(sw) = rules
                .buildings
                .get(name)
                .and_then(|b| b.super_weapon.as_ref())
                .and_then(|id| rules.superweapons.get(id))
            else {
                continue;
            };
            let Some(power) = Power::from_rules(sw) else {
                continue;
            };
            if power == Power::Shield {
                continue;
            }
            if !enabled && sw.disableable_from_shell == Some(true) {
                p.disabled.insert(kind);
                continue;
            }
            let Some(ticks) = sw
                .recharge_time
                .and_then(minutes_to_ticks)
                .filter(|t| *t <= MAX_TICKS)
            else {
                continue;
            };
            if power == Power::Curtain && p.curtain.is_none() {
                let Some(field) = curtain::Curtain::resolve(rules, sw) else {
                    continue;
                };
                p.curtain = Some(field);
            }
            if power == Power::Reveal {
                let Some(radius) = rules
                    .globals
                    .psychic_reveal_radius
                    .filter(|&r| r > 0)
                    .and_then(|r| u8::try_from(r.min(MAX_REVEAL)).ok())
                else {
                    continue;
                };
                p.reveal_radius = Some(radius);
            }
            p.clocks
                .entry(power)
                .or_insert_with(|| Clock {
                    providers: BTreeSet::new(),
                    ticks,
                    powered: sw.is_powered != Some(false),
                    public: sw.show_timer == Some(true),
                    elapsed: BTreeMap::new(),
                })
                .providers
                .insert(kind);
        }
        self.powers = Some(p);
    }

    /// None is a match from before the switch distinguished support powers.
    pub fn power_profile(&self) -> Option<bool> {
        self.powers.as_ref().map(|p| p.enabled)
    }

    pub fn power_kinds_fit(&self, kinds: usize) -> bool {
        self.powers.as_ref().is_none_or(|p| {
            p.disabled
                .iter()
                .chain(p.clocks.values().flat_map(|c| &c.providers))
                .all(|&kind| usize::from(kind) < kinds)
        })
    }

    pub fn power_build_allowed(&self, kind: u16) -> bool {
        self.powers
            .as_ref()
            .is_none_or(|p| !p.disabled.contains(&kind))
    }

    pub fn power_charge(&self, owner: u8, power: Power) -> Option<(u32, u32)> {
        if power == Power::Shield {
            return self
                .has_force_shield_lab(owner)
                .then(|| self.force_shield_charge(owner));
        }
        let c = self.powers.as_ref()?.clocks.get(&power)?;
        self.buildings
            .iter()
            .any(|b| b.owner == owner && c.grants(b))
            .then(|| (c.elapsed.get(&owner).copied().unwrap_or(0), c.ticks))
    }

    pub fn power_ready(&self, owner: u8, power: Power) -> bool {
        self.power_charge(owner, power)
            .is_some_and(|(elapsed, ticks)| elapsed == ticks)
            && !self.power_held(owner, power)
    }

    /// Whether low power stops `owner` from charging and using `power`.
    pub fn power_held(&self, owner: u8, power: Power) -> bool {
        self.powers.as_ref().is_some_and(|p| {
            let powered = if power == Power::Shield {
                self.force_shield_needs_power()
            } else {
                p.clocks.get(&power).is_some_and(|c| c.powered)
            };
            powered && self.devices_lack_power(owner)
        })
    }

    pub fn power_shots(&self) -> &[PowerShot] {
        self.powers.as_ref().map_or(&[], |p| p.fired.as_slice())
    }

    pub fn power_target(&self, owner: u8, power: Power, cell: (u16, u16)) -> bool {
        if power == Power::Shield {
            return self.force_shield_target(owner, cell);
        }
        self.terrain
            .as_ref()
            .is_some_and(|g| g.cell(cell.0, cell.1).is_some())
            && match power {
                Power::Curtain => true,
                Power::Reveal => self.player_knowledge(owner).is_some(),
                _ => false,
            }
    }

    pub(crate) fn powers_begin(&mut self) {
        if let Some(p) = &mut self.powers {
            p.fired.clear();
            p.remember_devices(&self.buildings);
            p.cover.retain(|_, ticks| {
                *ticks -= 1;
                *ticks > 0
            });
        }
    }

    pub(crate) fn fire_power(&mut self, owner: u8, power: Power, cell: (u16, u16)) {
        if owner == OWNER_NEUTRAL
            || power == Power::Shield
            || !self.power_ready(owner, power)
            || !self.power_target(owner, power, cell)
        {
            return;
        }
        let Some(p) = &mut self.powers else { return };
        let Some(c) = p.clocks.get_mut(&power) else {
            return;
        };
        c.elapsed.remove(&owner);
        p.fired.push(PowerShot { owner, power, cell });
        if power == Power::Curtain {
            let seen = self.events.len();
            self.invoke_curtain(owner, cell);
            self.count_power_kills(seen, owner);
        }
    }

    pub(crate) fn powers_phase(&mut self) {
        let Some(mut p) = self.powers.take() else {
            return;
        };
        p.keep_live_cover(self);
        let mut warnings = Vec::new();
        for (&power, c) in &mut p.clocks {
            let owners: BTreeSet<_> = self
                .buildings
                .iter()
                .filter(|b| c.grants(b))
                .map(|b| b.owner)
                .collect();
            c.elapsed.retain(|owner, _| owners.contains(owner));
            for owner in owners {
                if c.public && p.warnings.binary_search(&(power, owner)).is_err() {
                    warnings.push((power, owner));
                }
                if c.powered && self.devices_lack_power(owner) {
                    continue;
                }
                let t = c.elapsed.entry(owner).or_default();
                *t = (*t + 1).min(c.ticks);
            }
        }
        p.warnings = warnings;
        self.powers = Some(p);
    }

    pub(crate) fn validate_powers(&self) -> Result<(), SaveError> {
        let Some(p) = &self.powers else { return Ok(()) };
        require(
            !self.uses_legacy_kernels() && (!p.enabled || p.disabled.is_empty()),
            "invalid power profile",
        )?;
        require(
            p.reveal_radius.is_some() == p.clocks.contains_key(&Power::Reveal)
                && p.reveal_radius
                    .is_none_or(|r| (1..=crate::exploration::MAX_SIGHT).contains(&r)),
            "invalid survey radius",
        )?;
        p.validate_curtain(self)?;
        let mut kinds = p.disabled.clone();
        for (&power, c) in &p.clocks {
            require(
                power != Power::Shield
                    && (1..=MAX_TICKS).contains(&c.ticks)
                    && !c.providers.is_empty()
                    && c.providers.iter().all(|&k| kinds.insert(k)),
                "invalid power clock",
            )?;
            for (&owner, &elapsed) in &c.elapsed {
                require(
                    (1..=c.ticks).contains(&elapsed)
                        && self
                            .buildings
                            .iter()
                            .any(|b| b.owner == owner && c.grants(b)),
                    "invalid power charge",
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
