//! Death explosions for types with `Explodes=yes` and a named death weapon.
//! Damage reuses the travelling-round falloff. The queue is resolved once
//! per tick after combat, in object-id order, one link of a chain per tick.
use crate::{
    blast::Profile,
    hash::Hasher,
    save::{point, require, SaveError},
    Fix, Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules};

/// Resolved kinds are stored with the match. An empty table is omitted, and
/// a match without one leaves a destroyed object with no area damage.
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Explosions {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    profiles: BTreeMap<u16, Profile>,
    /// Deaths waiting for the next resolution. Empty at rest on a finished tick
    /// only when no chain is in progress.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    queued: Vec<Queued>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Queued {
    id: u32,
    kind: u16,
    x: Fix,
    y: Fix,
}

impl Explosions {
    pub(crate) fn empty(&self) -> bool {
        self.profiles.is_empty() && self.queued.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"EXPL0001"));
        h.write_u64(self.profiles.len() as u64);
        for (&kind, profile) in &self.profiles {
            h.write_u64(kind.into());
            profile.hash_into(h);
        }
        h.write_u64(self.queued.len() as u64);
        for q in &self.queued {
            h.write_u64(q.id.into());
            h.write_u64(q.kind.into());
            h.write_i64(i64::from(q.x.raw()));
            h.write_i64(i64::from(q.y.raw()));
        }
    }
}

impl Sim {
    /// New matches only. Saves from before this table keep silent deaths.
    pub fn configure_explosions(&mut self, kinds: &[String], rules: &Rules) {
        let mut profiles = BTreeMap::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            if t.explodes != Some(true) {
                continue;
            }
            let Some(weapon) = t.death_weapon.as_deref() else {
                continue;
            };
            let modifier = t.death_weapon_damage_modifier.unwrap_or(Decimal::ONE);
            if let Some(profile) = Profile::load_death(rules, weapon, modifier) {
                profiles.insert(kind, profile);
            }
        }
        self.explosions.profiles = profiles;
        self.explosions.queued.clear();
    }

    pub fn explodes_on_death(&self) -> bool {
        !self.explosions.profiles.is_empty()
    }

    pub(crate) fn validate_explosions(&self) -> Result<(), SaveError> {
        let t = &self.explosions;
        require(
            t.empty() || !self.uses_legacy_kernels(),
            "invalid death explosion rules",
        )?;
        require(
            t.profiles.values().all(Profile::valid),
            "invalid death explosion profile",
        )?;
        let mut seen = BTreeSet::new();
        for q in &t.queued {
            // The object has already left the match.
            require(
                t.profiles.contains_key(&q.kind)
                    && q.id > 0
                    && q.id < self.next_id
                    && self.units.iter().all(|u| u.id != q.id)
                    && self.buildings.iter().all(|b| b.id != q.id),
                "invalid queued death explosion",
            )?;
            point((q.x, q.y))?;
            require(seen.insert(q.id), "duplicate queued death explosion")?;
        }
        Ok(())
    }

    /// Record a destroyed object. Selling, capture and boarding never reach here.
    pub(crate) fn queue_death_explosion(&mut self, id: u32, kind: u16, x: Fix, y: Fix) {
        if !self.explosions.profiles.contains_key(&kind) {
            return;
        }
        if self.explosions.queued.iter().any(|q| q.id == id) {
            return;
        }
        self.explosions.queued.push(Queued { id, kind, x, y });
    }

    /// Apply every explosion queued before this call. A victim killed here
    /// waits until the next tick, so a chain is visible and saveable.
    pub(crate) fn resolve_death_explosions(&mut self) {
        if self.explosions.queued.is_empty() {
            return;
        }
        let mut queued = std::mem::take(&mut self.explosions.queued);
        queued.sort_by_key(|q| q.id);
        for q in queued {
            let Some(&profile) = self.explosions.profiles.get(&q.kind) else {
                continue;
            };
            self.apply_profile(profile, q.id, (q.x, q.y), None);
            if let Some(&(hit, damage)) = self.walls.deaths.get(&q.kind) {
                self.blast_walls(profile, (q.x, q.y), hit, damage);
            }
            self.radiate_from_death(q.kind, (q.x, q.y));
        }
        self.reap_dead();
    }
}

#[cfg(test)]
mod tests;
