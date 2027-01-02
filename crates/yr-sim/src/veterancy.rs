//! Units collect the value of what they destroy. One running total is
//! stored per unit and its rank follows from the rules saved with the match.
mod bonus;
pub(crate) use bonus::{scaled, MAX_SPEED};

use crate::{
    hash::Hasher,
    save::{require, SaveError, MAX_STAT},
    Building, Event, Sim, Unit,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind};

const ONE: i128 = Decimal::ONE.units() as i128;
const MAX_RATIO: Decimal = Decimal::from_int(1000);
/// Veteran, then elite. A higher `VeteranCap=` has no further rank to give.
const MAX_LEVEL: i64 = 2;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    #[default]
    Rookie,
    Veteran,
    Elite,
}

/// Resolved values are stored with the match. An empty table is omitted, and
/// a match without one counts no kills.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Veterancy {
    ratio: Decimal,
    cap: u8,
    /// Credits each kind is worth, both to its killer and for its own ranks.
    values: BTreeMap<u16, i64>,
    trainable: BTreeSet<u16>,
    /// Kinds with a value of their own that pay their killer nothing.
    unpaid: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bonuses: Option<bonus::Bonuses>,
}

pub(crate) fn none(experience: &i64) -> bool {
    *experience == 0
}

impl Veterancy {
    pub(crate) fn empty(&self) -> bool {
        *self == Self::default()
    }

    /// Credits for one level in millionths, or none if it cannot be promoted.
    fn level(&self, kind: u16) -> Option<i128> {
        let value = self.values.get(&kind)?;
        self.trainable
            .contains(&kind)
            .then(|| i128::from(self.ratio.units()) * i128::from(*value))
    }

    fn rank(&self, kind: u16, experience: i64) -> Rank {
        if experience == 0 {
            return Rank::Rookie;
        }
        // A level needs more than the multiple, so reaching it exactly is short.
        let earned = self
            .level(kind)
            .map_or(0, |level| (i128::from(experience) * ONE - 1).max(0) / level);
        match earned.min(self.cap.into()) {
            0 => Rank::Rookie,
            1 => Rank::Veteran,
            _ => Rank::Elite,
        }
    }

    /// The highest rank needs this many credits. Nothing is counted past it.
    pub(crate) fn limit(&self, kind: u16) -> i64 {
        self.level(kind)
            .map_or(0, |level| (level * i128::from(self.cap) / ONE + 1) as i64)
    }

    /// The least total for that many more ranks, or for the last one.
    pub(crate) fn raised(&self, kind: u16, experience: i64, levels: i64) -> i64 {
        let rank = self.rank(kind, experience) as i64;
        let goal = rank.saturating_add(levels.max(0)).min(self.cap.into());
        self.level(kind)
            .filter(|_| goal > rank)
            .map_or(experience, |level| {
                (level * i128::from(goal) / ONE + 1) as i64
            })
    }

    /// Whether this kind can reach the last rank.
    pub(crate) fn makes_elites(&self, kind: u16) -> bool {
        self.cap == MAX_LEVEL as u8 && self.trainable.contains(&kind)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"VETERAN1"));
        h.write_i64(self.ratio.units());
        h.write_u64(self.cap.into());
        h.write_u64(self.values.len() as u64);
        for (&kind, &value) in &self.values {
            h.write_u64(kind.into());
            h.write_i64(value);
        }
        h.write_u64(self.trainable.len() as u64);
        for &kind in &self.trainable {
            h.write_u64(kind.into());
        }
        h.write_u64(self.unpaid.len() as u64);
        for &kind in &self.unpaid {
            h.write_u64(kind.into());
        }
        if let Some(b) = &self.bonuses {
            b.hash(h);
        }
    }
}

pub(crate) fn hash_experience(h: &mut Hasher, experience: i64) {
    if experience != 0 {
        h.write_u64(u64::from_be_bytes(*b"KILLSUM1"));
        h.write_i64(experience);
    }
}

impl Sim {
    /// New matches only. Saves from before this table never promote a unit.
    pub fn configure_veterancy(&mut self, kinds: &[String], rules: &Rules) {
        self.veterancy = Veterancy::default();
        let (Some(ratio), Some(cap)) = (rules.globals.veteran_ratio, rules.globals.veteran_cap)
        else {
            return;
        };
        if ratio <= Decimal::ZERO || ratio > MAX_RATIO || cap <= 0 {
            return;
        }
        let mut table = Veterancy {
            ratio,
            cap: cap.min(MAX_LEVEL) as u8,
            ..Default::default()
        };
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            let Some(cost) = t.cost.filter(|n| (1..=MAX_STAT).contains(n)) else {
                continue;
            };
            table.values.insert(kind, cost);
            if t.trainable.unwrap_or(t.kind != TechnoKind::Building) {
                table.trainable.insert(kind);
            }
            if t.insignificant == Some(true) || t.dont_score == Some(true) {
                table.unpaid.insert(kind);
            }
        }
        if !table.trainable.is_empty() {
            self.veterancy = table;
        }
    }

    pub fn promotes_units(&self) -> bool {
        !self.veterancy.empty()
    }

    pub fn rank(&self, unit: &Unit) -> Rank {
        self.veterancy.rank(unit.kind, unit.experience)
    }

    /// A deployed vehicle keeps its rank while it stands as a structure.
    pub fn building_rank(&self, building: &Building) -> Rank {
        self.veterancy.rank(building.kind, building.experience)
    }

    pub(crate) fn validate_veterancy(&self) -> Result<(), SaveError> {
        let t = &self.veterancy;
        require(
            t.empty()
                || (!self.uses_legacy_kernels()
                    && t.ratio > Decimal::ZERO
                    && t.ratio <= MAX_RATIO
                    && (1..=MAX_LEVEL).contains(&t.cap.into())
                    && t.values.values().all(|v| (1..=MAX_STAT).contains(v))
                    && !t.trainable.is_empty()
                    && t.bonuses.as_ref().is_none_or(|b| b.valid(t))
                    && (t.trainable.iter().chain(&t.unpaid)).all(|k| t.values.contains_key(k))),
            "invalid veterancy rules",
        )?;
        require(
            self.units
                .iter()
                .chain(self.contained_units())
                .all(|u| (0..=t.limit(u.kind)).contains(&u.experience)),
            "unit experience out of range",
        )?;
        // A structure can hold the total of a vehicle worth more than itself.
        let most = t.trainable.iter().map(|&k| t.limit(k)).max().unwrap_or(0);
        require(
            self.buildings
                .iter()
                .all(|b| (0..=most).contains(&b.experience)),
            "building experience out of range",
        )
    }

    /// Credit one shot for the lethal hits since `seen`, before the dead are
    /// removed. Only the hit that emptied a victim's health reports one.
    pub(crate) fn credit_kills(&mut self, seen: usize, shooter: u32) {
        self.count_kills(seen, shooter);
        if self.veterancy.empty() {
            return;
        }
        for i in seen..self.events.len() {
            if let Event::FatalHit { kind, owner, .. } = self.events[i] {
                self.credit_kill(shooter, kind, owner);
            }
        }
    }

    /// Ids are never reused, so a shooter that has gone is simply not found.
    pub(crate) fn credit_kill(&mut self, shooter: u32, victim: u16, side: u8) {
        let table = &self.veterancy;
        let Some(&value) = table.values.get(&victim) else {
            return;
        };
        if table.unpaid.contains(&victim) {
            return;
        }
        let shooter = self.open_topped_trainee(shooter);
        let table = &self.veterancy;
        let (kind, owner, experience) =
            if let Ok(i) = self.units.binary_search_by_key(&shooter, |u| u.id) {
                let u = &mut self.units[i];
                if u.hp <= 0 {
                    return;
                }
                (u.kind, u.owner, &mut u.experience)
            } else if let Ok(i) = self.buildings.binary_search_by_key(&shooter, |b| b.id) {
                let b = &mut self.buildings[i];
                (b.kind, b.owner, &mut b.experience)
            } else if let Some(u) = (self.garrisons.inside.values_mut())
                .chain(self.transports.inside.values_mut())
                .flatten()
                .find(|u| u.id == shooter)
            {
                (u.kind, u.owner, &mut u.experience)
            } else {
                return;
            };
        if owner != side {
            let total = experience.saturating_add(value).min(table.limit(kind));
            *experience = total.max(*experience);
        }
    }
}

#[cfg(test)]
mod tests;
