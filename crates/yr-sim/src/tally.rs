//! What every side built, lost, destroyed, earned and spent, for the screen
//! after the match. `docs/formats/rules.md` says what counts as each.

use crate::hash::Hasher;
use crate::save::{require, SaveError, MAX_STAT};
use crate::{Event, Sim, OWNER_NEUTRAL};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

/// Each bail of ore brought home adds this much to the score.
const BAIL_POINTS: i64 = 5;
/// The largest total a save may hold.
const MOST: i64 = 1 << 53;
/// The player, two computers and the neutral side between them.
const SIDES: u8 = 4;

fn plays(side: u8) -> bool {
    side < SIDES && side != OWNER_NEUTRAL
}

/// Units and buildings, counted apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    pub units: u32,
    pub buildings: u32,
}

impl Count {
    pub fn total(self) -> u64 {
        u64::from(self.units) + u64::from(self.buildings)
    }

    fn add(&mut self, structure: bool) {
        let n = if structure {
            &mut self.buildings
        } else {
            &mut self.units
        };
        *n = n.saturating_add(1);
    }
}

/// One side's record of the match so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tally {
    pub built: Count,
    pub lost: Count,
    pub killed: Count,
    pub earned: i64,
    pub spent: i64,
    pub points: i64,
}

fn grow(total: &mut i64, by: i64) {
    *total = total.saturating_add(by).clamp(0, MOST);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scores {
    /// `Cost=` of every kind without `Insignificant=yes` or `DontScore=yes`.
    worth: BTreeMap<u16, i64>,
    structures: BTreeSet<u16>,
    sides: BTreeMap<u8, Tally>,
    /// The side of whoever is gone but still has a shot, wave, charge or bomb
    /// on its way.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    gone: BTreeMap<u32, u8>,
}

impl Scores {
    fn side(&mut self, side: u8) -> Option<&mut Tally> {
        (side != OWNER_NEUTRAL).then(|| self.sides.entry(side).or_default())
    }

    /// The side's record, the price and whether it is a building, for a kind
    /// that scores.
    fn entry(&mut self, side: u8, kind: u16) -> Option<(&mut Tally, i64, bool)> {
        let worth = *self.worth.get(&kind)?;
        let structure = self.structures.contains(&kind);
        Some((self.side(side)?, worth, structure))
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"SCORES01"));
        h.write_u64(self.worth.len() as u64);
        for (&kind, &worth) in &self.worth {
            h.write_u64(kind.into());
            h.write_i64(worth);
            h.write_u64(self.structures.contains(&kind).into());
        }
        h.write_u64(self.sides.len() as u64);
        for (&side, t) in &self.sides {
            h.write_u64(side.into());
            for n in [t.built, t.lost, t.killed] {
                h.write_u64(n.units.into());
                h.write_u64(n.buildings.into());
            }
            for n in [t.earned, t.spent, t.points] {
                h.write_i64(n);
            }
        }
        h.write_u64(self.gone.len() as u64);
        for (&id, &side) in &self.gone {
            h.write_u64(id.into());
            h.write_u64(side.into());
        }
    }
}

impl Sim {
    /// New matches only. Saves from before this table count nothing.
    pub fn configure_scores(&mut self, kinds: &[String], rules: &Rules) {
        let mut scores = Scores::default();
        for (kind, name) in (0u16..).zip(kinds) {
            let Some(t) = rules.techno(name) else {
                continue;
            };
            if t.insignificant == Some(true) || t.dont_score == Some(true) {
                continue;
            }
            scores
                .worth
                .insert(kind, t.cost.unwrap_or(0).clamp(0, MAX_STAT));
            if t.kind == TechnoKind::Building {
                scores.structures.insert(kind);
            }
        }
        self.scores = Some(scores);
    }

    /// What `side` has done so far, or nothing in a match that does not count.
    pub fn tally(&self, side: u8) -> Option<Tally> {
        let scores = self.scores.as_ref()?;
        Some(scores.sides.get(&side).copied().unwrap_or_default())
    }

    /// A factory or construction yard finished it.
    pub(crate) fn count_built(&mut self, side: u8, kind: u16) {
        if let Some((t, _, structure)) = self.entry(side, kind) {
            t.built.add(structure);
        }
    }

    /// It was destroyed while `side` held it.
    pub(crate) fn count_lost(&mut self, id: u32, side: u8, kind: u16) {
        self.remember_side(id, side);
        if let Some((t, _, structure)) = self.entry(side, kind) {
            t.lost.add(structure);
        }
    }

    /// Whoever leaves the match may still have a shot on its way.
    pub(crate) fn remember_side(&mut self, id: u32, side: u8) {
        if let Some(scores) = self.scores.as_mut().filter(|_| side != OWNER_NEUTRAL) {
            scores.gone.insert(id, side);
        }
    }

    /// Credit the lethal hits since `seen` to the side of `shooter`.
    pub(crate) fn count_kills(&mut self, seen: usize, shooter: u32) {
        if self.scores.is_none() {
            return;
        }
        for i in seen..self.events.len() {
            match self.events[i] {
                Event::FatalHit { target, kind, .. } if target != shooter => {
                    self.count_kill(shooter, kind);
                }
                _ => {}
            }
        }
    }

    /// Credit the lethal hits since `seen` to a side that fired a power.
    pub(crate) fn count_power_kills(&mut self, seen: usize, side: u8) {
        for i in seen..self.events.len() {
            if let Event::FatalHit { kind, .. } = self.events[i] {
                self.count_kill_by(side, kind);
            }
        }
    }

    pub(crate) fn count_kill(&mut self, shooter: u32, victim: u16) {
        if let Some(side) = self.side_behind(shooter) {
            self.count_kill_by(side, victim);
        }
    }

    pub(crate) fn count_kill_by(&mut self, side: u8, victim: u16) {
        if let Some((t, worth, structure)) = self.entry(side, victim) {
            t.killed.add(structure);
            grow(&mut t.points, worth);
        }
    }

    /// A captured building is gone for one side and a victory for the other.
    pub(crate) fn count_capture(&mut self, from: u8, to: u8, kind: u16) {
        self.count_kill_by(to, kind);
        if let Some((t, _, structure)) = self.entry(from, kind) {
            t.lost.add(structure);
        }
    }

    /// The units of `side`, for [`Self::count_taken`].
    pub(crate) fn held_by(&self, side: u8) -> Vec<(u32, u16)> {
        if self.scores.is_none() || side == OWNER_NEUTRAL {
            return Vec::new();
        }
        (self.units.iter())
            .filter(|u| u.owner == side)
            .map(|u| (u.id, u.kind))
            .collect()
    }

    /// A captured building takes what stands on it along.
    pub(crate) fn count_taken(&mut self, before: &[(u32, u16)], from: u8, to: u8) {
        for &(id, kind) in before {
            if self.side_of(id) == Some(to) {
                self.count_capture(from, to, kind);
            }
        }
    }

    pub(crate) fn count_bails(&mut self, side: u8, bails: u8) {
        if let Some(t) = self.scores.as_mut().and_then(|s| s.side(side)) {
            grow(&mut t.points, i64::from(bails) * BAIL_POINTS);
        }
    }

    /// Pay `side` and count it as income. A full purse takes less.
    pub(crate) fn earn(&mut self, side: u8, value: i64) {
        let paid = self.pay(side, value);
        if let Some(t) = self.scores.as_mut().and_then(|s| s.side(side)) {
            grow(&mut t.earned, paid);
        }
    }

    /// Return what was paid for a cancelled order.
    pub(crate) fn refund(&mut self, side: u8, value: i64) {
        let paid = self.pay(side, value);
        if let Some(t) = self.scores.as_mut().and_then(|s| s.side(side)) {
            grow(&mut t.spent, -paid);
        }
    }

    fn pay(&mut self, side: u8, value: i64) -> i64 {
        let economy = self.economies.entry(side).or_default();
        let before = economy.credits;
        economy.add_credits(value);
        economy.credits - before
    }

    /// Take `value` from `side`, which has checked that it is there.
    pub(crate) fn spend(&mut self, side: u8, value: i64) {
        self.economies.entry(side).or_default().credits -= value;
        if let Some(t) = self.scores.as_mut().and_then(|s| s.side(side)) {
            grow(&mut t.spent, value);
        }
    }

    fn entry(&mut self, side: u8, kind: u16) -> Option<(&mut Tally, i64, bool)> {
        self.scores.as_mut()?.entry(side, kind)
    }

    fn side_behind(&self, shooter: u32) -> Option<u8> {
        self.side_of(shooter)
            .or_else(|| {
                let inside = self.contained_units().find(|u| u.id == shooter)?;
                Some(inside.owner)
            })
            .or_else(|| self.scores.as_ref()?.gone.get(&shooter).copied())
    }

    /// Everybody who has something on its way that can still kill.
    fn shooters(&self) -> BTreeSet<u32> {
        let falling = self
            .units
            .iter()
            .filter_map(|u| u.flight.as_ref()?.killer());
        (self.projectiles.iter().map(|p| p.shooter()))
            .chain(self.sonic.waves.iter().map(|w| w.shooter))
            .chain(self.demolitions.planters())
            .chain(falling)
            .collect()
    }

    /// Forget whoever is gone once nothing they fired is left.
    pub(crate) fn forget_gone(&mut self) {
        let Some(mut gone) = (self.scores.as_mut())
            .filter(|s| !s.gone.is_empty())
            .map(|s| std::mem::take(&mut s.gone))
        else {
            return;
        };
        let shooters = self.shooters();
        gone.retain(|id, _| shooters.contains(id));
        if let Some(scores) = &mut self.scores {
            scores.gone = gone;
        }
    }

    pub(crate) fn validate_scores(&self) -> Result<(), SaveError> {
        let Some(s) = &self.scores else {
            return Ok(());
        };
        require(!self.uses_legacy_kernels(), "legacy match has a score")?;
        require(
            s.worth.values().all(|v| (0..=MAX_STAT).contains(v))
                && s.structures.iter().all(|kind| s.worth.contains_key(kind)),
            "invalid score rules",
        )?;
        require(
            s.sides.keys().all(|&side| plays(side))
                && (s.sides.values())
                    .flat_map(|t| [t.earned, t.spent, t.points])
                    .all(|n| (0..=MOST).contains(&n)),
            "invalid score",
        )?;
        if s.gone.is_empty() {
            return Ok(());
        }
        let shooters = self.shooters();
        require(
            s.gone.iter().all(|(&id, &side)| {
                plays(side)
                    && shooters.contains(&id)
                    && self.side_of(id).is_none()
                    && self.contained_units().all(|u| u.id != id)
            }),
            "invalid side of a shooter that is gone",
        )
    }
}

#[cfg(test)]
mod tests;
