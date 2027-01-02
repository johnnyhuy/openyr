//! Per-type construction limits from `BuildLimit=`.
//!
//! Resolved once per new match after the setup fingerprint. Saves without
//! this table keep earlier unlimited construction and identical bytes and hash.

use crate::{
    hash::Hasher,
    production,
    save::{require, SaveError},
    BuildOrder, Command, Sim, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::{cell::OnceCell, collections::BTreeMap};
use yr_rules::Rules;

/// Resolved with the match. An empty table is omitted from saves and hashes.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BuildLimits {
    /// Positive values cap owned plus queued items at once.
    /// Zero forbids human construction and hides the icon.
    /// Negative values cap how many the player may finish during the match.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) limits: BTreeMap<u16, i32>,
    /// Match-lifetime completions by the human player for negative limits.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) built: BTreeMap<u16, u32>,
    /// Lazily computed owned counts for positive-limit kinds on the current tick.
    #[serde(skip)]
    pub(crate) owned: OnceCell<BTreeMap<u16, u32>>,
}

impl BuildLimits {
    pub(crate) fn empty(&self) -> bool {
        self.limits.is_empty() && self.built.is_empty()
    }

    pub(crate) fn invalidate(&mut self) {
        self.owned.take();
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"BLDLMT01"));
        h.write_u64(self.limits.len() as u64);
        for (&kind, &limit) in &self.limits {
            h.write_u64(kind.into());
            h.write_i64(limit.into());
        }
        if !self.built.is_empty() {
            h.write_u64(u64::from_be_bytes(*b"BLDCNT01"));
            h.write_u64(self.built.len() as u64);
            for (&kind, &count) in &self.built {
                h.write_u64(kind.into());
                h.write_u64(count.into());
            }
        }
    }
}

/// The player's queue as pending commands will leave it, for the sidebar and
/// the announcer. It follows orders and sales. It does not follow a vehicle
/// that deploys in the same tick, so the simulation can still refuse an order
/// for the structure that vehicle becomes.
pub struct QueuePreview<'a> {
    sim: &'a Sim,
    queue: Vec<BuildOrder>,
    sold: Vec<u32>,
}

impl QueuePreview<'_> {
    pub fn queue(&self) -> &[BuildOrder] {
        &self.queue
    }

    /// Whether the build limit leaves room for another order of `kind`.
    pub fn within_limit(&self, kind: u16) -> bool {
        let sold = self.sold.iter().filter(|&&id| {
            let buildings = self.sim.buildings();
            buildings
                .binary_search_by_key(&id, |b| b.id)
                .is_ok_and(|i| buildings[i].kind == kind)
        });
        self.sim
            .can_queue_build_limit(OWNER_PLAYER, kind, &self.queue, sold.count() as u32)
    }

    /// Whether more unit orders can fit in the projected factory queue.
    pub fn unit_queue_full(&self, factory: crate::Factory) -> bool {
        self.sim.unit_queue_full_with(factory, &self.queue)
    }

    /// Returns whether the command put a new order in the queue.
    pub fn apply(&mut self, command: Command) -> bool {
        match command {
            Command::Sell { id, cost, percent }
                if !self.sold.contains(&id) && self.sim.sale(id, cost, percent).is_some() =>
            {
                self.sold.push(id);
            }
            Command::Produce { factory, kind, .. }
                if self.unit_queue_full(factory)
                    || !self.within_limit(kind)
                    || (factory == crate::Factory::Aircraft
                        && self.sim.uses_air_rules()
                        && self.sim.free_aircraft_docks_with_queue(
                            OWNER_PLAYER,
                            kind,
                            &self.queue,
                        ) == 0) =>
            {
                return false;
            }
            _ => {}
        }
        let before = self.queue.len();
        production::apply(&mut self.queue, command);
        self.queue.len() > before
    }
}

impl Sim {
    /// Follow pending commands without ticking, spending or changing RNG.
    pub fn queue_preview(&self, commands: &[Command]) -> QueuePreview<'_> {
        let mut preview = QueuePreview {
            sim: self,
            queue: self.production().to_vec(),
            sold: Vec::new(),
        };
        for &command in commands {
            preview.apply(command);
        }
        preview
    }

    /// New matches only, after the setup fingerprint. Saves without this table
    /// keep unlimited construction and identical bytes and hash.
    pub fn configure_build_limits(&mut self, kinds: &[String], rules: &Rules) {
        let mut limits = BTreeMap::new();
        let max = i64::from(i32::MAX);
        for (i, id) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(id).filter(|t| t.defined))
            else {
                continue;
            };
            if let Some(raw) = t.build_limit {
                let clamped = raw.clamp(-max, max) as i32;
                limits.insert(kind, clamped);
            }
        }
        self.build_limits = BuildLimits {
            limits,
            built: BTreeMap::new(),
            owned: OnceCell::new(),
        };
    }

    pub fn enforces_build_limits(&self) -> bool {
        !self.build_limits.empty()
    }

    pub fn build_limit(&self, kind: u16) -> Option<i32> {
        self.build_limits.limits.get(&kind).copied()
    }

    /// Whether `owner` may queue another order of `kind` given the current queue.
    pub fn within_build_limit(&self, owner: u8, kind: u16) -> bool {
        self.can_queue_build_limit(owner, kind, self.production_of(owner), 0)
    }

    /// Whether `owner` may queue another order of `kind` onto `queue` once it
    /// has given up `sold` of them. Computer players are not held to limits.
    pub(crate) fn can_queue_build_limit(
        &self,
        owner: u8,
        kind: u16,
        queue: &[BuildOrder],
        sold: u32,
    ) -> bool {
        if !self.power_build_allowed(kind) {
            return false;
        }
        if owner != OWNER_PLAYER {
            return true;
        }
        let Some(&limit) = self.build_limits.limits.get(&kind) else {
            return true;
        };
        if limit == 0 {
            return false;
        }
        let queued = queue
            .iter()
            .filter(|o| o.kind == kind)
            .count()
            .min(u32::MAX as usize) as u32;
        if limit < 0 {
            let built = self.build_limits.built.get(&kind).copied().unwrap_or(0);
            built.saturating_add(queued) < limit.unsigned_abs()
        } else {
            let owned = self.limited_owned_count(kind).saturating_sub(sold);
            owned.saturating_add(queued) < limit as u32
        }
    }

    /// Whether the sidebar should omit `kind` for `owner`.
    /// Zero-limit icons never appear; negative-limit icons disappear once the
    /// match cap is met and nothing of that kind remains in the queue.
    pub fn build_limit_hides(&self, owner: u8, kind: u16) -> bool {
        if owner != OWNER_PLAYER {
            return false;
        }
        match self.build_limits.limits.get(&kind).copied() {
            Some(0) => true,
            Some(limit) if limit < 0 => {
                let built = self.build_limits.built.get(&kind).copied().unwrap_or(0);
                built >= limit.unsigned_abs()
                    && !self.production_of(owner).iter().any(|o| o.kind == kind)
            }
            _ => false,
        }
    }

    fn limited_owned_count(&self, kind: u16) -> u32 {
        let counts = self.build_limits.owned.get_or_init(|| {
            let mut map = BTreeMap::new();
            let mut add = |k: u16| {
                if self.build_limits.limits.get(&k).is_some_and(|&l| l > 0) {
                    let entry = map.entry(k).or_insert(0u32);
                    *entry = entry.saturating_add(1);
                }
            };
            for u in self.units.iter().chain(self.contained_units()) {
                if u.owner == OWNER_PLAYER && u.hp > 0 {
                    add(u.kind);
                }
            }
            for b in &self.buildings {
                if b.owner == OWNER_PLAYER && b.hp > 0 {
                    add(b.kind);
                }
            }
            map
        });
        counts.get(&kind).copied().unwrap_or(0)
    }

    pub(crate) fn record_built(&mut self, owner: u8, kind: u16) {
        if owner != OWNER_PLAYER {
            return;
        }
        if self.build_limits.limits.get(&kind).is_some_and(|&l| l < 0) {
            let count = self.build_limits.built.entry(kind).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    pub(crate) fn validate_build_limits(&self) -> Result<(), SaveError> {
        let t = &self.build_limits;
        if t.empty() {
            return Ok(());
        }
        require(!self.uses_legacy_kernels(), "invalid build limits")?;
        require(!t.limits.is_empty(), "build counts without build limits")?;
        for &limit in t.limits.values() {
            require(limit != i32::MIN, "build limit out of range")?;
        }
        for (&kind, &count) in &t.built {
            require(count > 0, "zero build count")?;
            let Some(&limit) = t.limits.get(&kind) else {
                return Err(SaveError("invalid save: build count without limit".into()));
            };
            require(limit < 0, "build count for non-negative build limit")?;
            require(count <= limit.unsigned_abs(), "build count exceeds limit")?;
        }
        let mut queued: BTreeMap<u16, u32> = BTreeMap::new();
        for o in self.production_of(OWNER_PLAYER) {
            let Some(&limit) = t.limits.get(&o.kind) else {
                continue;
            };
            require(limit != 0, "order for zero build limit")?;
            if limit < 0 {
                let entry = queued.entry(o.kind).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        for (kind, q) in queued {
            let limit = t.limits[&kind];
            let built = t.built.get(&kind).copied().unwrap_or(0);
            require(
                built.saturating_add(q) <= limit.unsigned_abs(),
                "queued orders exceed negative build limit",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
