//! Prism Towers lend each other their shots. New matches store the support
//! weapon and the `[General]` support values by kind after the setup
//! fingerprint. Older saves have no table, so their towers fire alone and
//! their setup keeps its key.
use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    Building, Sim, WeaponSpec, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules, TechnoKind};

/// Hard bound on helpers, whatever a mod writes in `PrismSupportMax=`. The
/// rules value still caps first, so installed matches stop at eight.
const MAX_HELPERS: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Support {
    pub(crate) weapon: WeaponSpec,
    pub(crate) modifier: Decimal,
    pub(crate) max: u32,
    pub(crate) delay: u32,
}

/// Resolved with the match. An empty table is omitted from saves.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct PrismSupport(BTreeMap<u16, Support>);

/// Total damage for a shot helped by `helpers` towers. Each helper adds the
/// firing weapon's damage times the support modifier, so the sum is
/// `damage * (1 + helpers * modifier)` in exact decimal arithmetic. The
/// widened product stops at the most damage a saved shot can hold.
pub(crate) fn boosted_damage(damage: i64, helpers: u32, modifier: Decimal) -> i64 {
    let scale = i128::from(Decimal::ONE.units());
    let factor = scale + i128::from(helpers) * i128::from(modifier.units());
    let total = i128::from(damage) * factor / scale;
    let most = i128::from(crate::save::MAX_STAT);
    total.clamp(-most, most) as i64
}

impl PrismSupport {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn get(&self, kind: u16) -> Option<Support> {
        self.0.get(&kind).copied()
    }

    pub(crate) fn delay(&self, kind: u16) -> u32 {
        self.0.get(&kind).map_or(0, |s| s.delay)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"PRISM001"));
        h.write_u64(self.0.len() as u64);
        for (&kind, s) in &self.0 {
            h.write_u64(kind.into());
            s.weapon.hash(h);
            h.write_i64(s.modifier.units());
            h.write_u64(s.max.into());
            h.write_u64(s.delay.into());
        }
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for s in self.0.values() {
            crate::save::weapon(s.weapon)?;
            require(
                s.weapon.rof_ticks > 0 && s.weapon.range.raw() > 0,
                "invalid prism support weapon",
            )?;
            require(
                s.modifier >= Decimal::ZERO && s.max >= 1 && s.max <= MAX_HELPERS && s.delay > 0,
                "invalid prism support values",
            )?;
        }
        Ok(())
    }

    fn load(kinds: &[String], rules: &Rules) -> Self {
        let mut towers = BTreeMap::new();
        let Some(prism_type) = rules.globals.prism_type.as_deref() else {
            return Self(towers);
        };
        let (Some(modifier), Some(max)) = (
            rules.globals.prism_support_modifier,
            rules.globals.prism_support_max,
        ) else {
            return Self(towers);
        };
        if modifier < Decimal::ZERO {
            return Self(towers);
        }
        let Ok(max) = u32::try_from(max).map(|m| m.min(MAX_HELPERS)) else {
            return Self(towers);
        };
        if max == 0 {
            return Self(towers);
        }
        for (kind, t) in types(kinds, rules) {
            if t.kind != TechnoKind::Building || !t.id.eq_ignore_ascii_case(prism_type) {
                continue;
            }
            let Some(secondary) = t.secondary.as_deref() else {
                continue;
            };
            // A support weapon hurts nobody, so it may declare no damage
            // and fail ordinary weapon resolution. Its reach and reload
            // are all the sim needs from it.
            let weapon = WeaponSpec::from_rules(rules, secondary).or_else(|| {
                let w = rules.weapons.get(secondary)?;
                Some(WeaponSpec {
                    source: None,
                    damage: 0,
                    rof_ticks: u32::try_from(w.rof?.max(0)).ok()?,
                    range: crate::combat::cells_to_leptons(w.range?),
                    projectile_speed: crate::Fix::ZERO,
                    verses: [Decimal::ZERO; crate::combat::ARMOR_COUNT],
                })
            });
            // The same limit as in ordinary resolution, and as in a save.
            let Some(weapon) = weapon.filter(|w| {
                w.rof_ticks > 0 && (1..=crate::combat::MAX_WEAPON_RANGE).contains(&w.range.raw())
            }) else {
                continue;
            };
            let delay = rules
                .globals
                .prism_support_delay
                .and_then(|d| u32::try_from(d).ok())
                .filter(|&d| d > 0)
                .unwrap_or(weapon.rof_ticks);
            towers.insert(
                kind,
                Support {
                    weapon,
                    modifier,
                    max,
                    delay,
                },
            );
        }
        Self(towers)
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. A save without this
    /// table keeps towers firing alone.
    pub fn configure_prism_support(&mut self, kinds: &[String], rules: &Rules) {
        self.prism_support = PrismSupport::load(kinds, rules);
    }

    pub fn lends_prism_support(&self) -> bool {
        !self.prism_support.empty()
    }

    /// Whether this kind fires its second weapon only to help another tower.
    pub fn lends_prism_shot(&self, kind: u16) -> bool {
        self.prism_support.get(kind).is_some()
    }
}

/// Ready helpers for a firing tower, nearest first with ties by building id.
/// A helper is a live tower of the same kind and owner, in support range.
/// It shares the grid of the tower that fires, so it has power too. A tower
/// on any reload or with a round still to fire cannot help, which also stops
/// a helper helping in a chain on the tick it was helped or the tick it
/// fired itself. Every reload has been counted down for the tick by now, so
/// the order of ids changes nothing.
pub(crate) fn pick_helpers(
    buildings: &[Building],
    defences: &crate::defence::Defences,
    master: &Building,
    support: Support,
) -> Vec<u32> {
    if master.owner == OWNER_NEUTRAL {
        return Vec::new();
    }
    let (mx, my) = master.centre();
    let mut found: Vec<(i64, u32)> = buildings
        .iter()
        .filter(|b| {
            b.hp > 0
                && b.id != master.id
                && b.kind == master.kind
                && b.owner == master.owner
                && defences.ready(b.id)
        })
        .filter_map(|b| {
            let (x, y) = b.centre();
            let (dx, dy) = (x - mx, y - my);
            crate::weapon_reaches(dx, dy, support.weapon.range, false)
                .then_some((crate::dist2(dx, dy), b.id))
        })
        .collect();
    found.sort();
    found.truncate(support.max as usize);
    found.into_iter().map(|(_, id)| id).collect()
}

/// Lend a firing tower its neighbours' shots. Helper beams are pushed
/// before the master's own shot event, in pick order, and each helper is
/// delayed. Returns the boosted weapon for the master's shot.
pub(crate) fn lend(
    buildings: &[Building],
    defences: &mut crate::defence::Defences,
    events: &mut Vec<crate::Event>,
    master: &Building,
    gattling: bool,
    support: Option<Support>,
    weapon: WeaponSpec,
) -> WeaponSpec {
    let Some(support) = support.filter(|_| !gattling) else {
        return weapon;
    };
    let helpers = pick_helpers(buildings, defences, master, support);
    if helpers.is_empty() {
        return weapon;
    }
    for helper in &helpers {
        defences.delay_helper(*helper, support.delay);
        events.push(crate::Event::Fired {
            shooter: *helper,
            target: master.id,
            mode: None,
            secondary: true,
            follow_up: false,
            elite: false,
        });
    }
    let helpers = u32::try_from(helpers.len()).unwrap_or(u32::MAX);
    WeaponSpec {
        damage: boosted_damage(weapon.damage, helpers, support.modifier),
        ..weapon
    }
}

#[cfg(test)]
mod tests;
