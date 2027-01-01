//! Give up a finished ordinary structure that finds no room, try the next
//! one that fits, and come back to the resting one later.
use super::{
    defences::{BasePlan, Line, REST, RETRY},
    AiBuild, SkirmishAi,
};
use crate::{
    hash::Hasher,
    save::{require, SaveError},
    BuildingSpec, Factory, Product, Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Per-kind waiting and rest state for ordinary yard structures. Absent on
/// older saves; present (even when empty) when the rule is enabled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StuckBuilds {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    lines: BTreeMap<u16, Line>,
}

impl Sim {
    /// Whether any computer gives up a finished structure that finds no room.
    pub fn gives_up_stuck_structures(&self) -> bool {
        self.ai_players().iter().any(|ai| ai.stuck_builds.is_some())
    }
}

impl SkirmishAi {
    /// Enable or disable giving up finished structures that find no room.
    pub fn set_stuck_structures(&mut self, enabled: bool) {
        self.stuck_builds = enabled.then(Default::default);
    }

    pub fn gives_up_stuck_structures(&self) -> bool {
        self.stuck_builds.is_some()
    }
}

impl StuckBuilds {
    /// Clear any wait timer whose finished order is gone, handled by the base
    /// plan, or has no active construction yard to place it.
    pub(super) fn sync(&mut self, sim: &Sim, owner: u8, plan: Option<&BasePlan>, has_yard: bool) {
        let ready = |kind: u16| {
            sim.production_of(owner).iter().any(|o| {
                o.done()
                    && o.kind == kind
                    && o.factory.uses_yard()
                    && matches!(o.product, Product::Building(_))
                    && !plan.is_some_and(|p| p.handles(sim, owner, o.factory, o.kind))
            })
        };
        self.lines.retain(|&kind, line| {
            if line.stuck.is_some() && (!has_yard || !ready(kind)) {
                line.stuck = None;
                if line.given_up == 0 {
                    return false;
                }
                line.next = line.next.min(sim.tick);
            }
            true
        });
    }

    /// Place a finished ordinary structure or give it up after waiting.
    pub(super) fn place(
        &mut self,
        sim: &mut Sim,
        owner: u8,
        factory: Factory,
        kind: u16,
        spec: &BuildingSpec,
    ) {
        if self
            .lines
            .get(&kind)
            .is_some_and(|l| l.stuck.is_some() && sim.tick < l.next)
        {
            return;
        }
        if let Some((x, y)) = find_site(sim, owner, spec) {
            sim.place_produced(owner, kind, x, y);
        }
        let waiting = sim
            .production_of(owner)
            .iter()
            .any(|o| o.factory == factory && o.kind == kind);
        if !waiting {
            self.lines.remove(&kind);
        } else if self.lines.entry(kind).or_default().gives_up(sim.tick) {
            sim.take_back(owner, factory, kind);
        }
    }

    /// Whether this structure may be ordered now. A resting kind stays out
    /// until its wait ends, then checks for room before paying again.
    pub(super) fn can_order(&mut self, sim: &Sim, owner: u8, build: &AiBuild) -> bool {
        let Some(line) = self.lines.get_mut(&build.kind) else {
            return true;
        };
        if sim.tick < line.next {
            return false;
        }
        let Product::Building(spec) = build.product else {
            return true;
        };
        if find_site(sim, owner, &spec).is_some() {
            true
        } else {
            line.rest(sim.tick);
            false
        }
    }

    pub(super) fn validate(&self, sim: &Sim, ai: &SkirmishAi) -> Result<(), SaveError> {
        let tick = sim.tick;
        // A computer stops deciding once no enemy is left, so a finished
        // structure may have waited longer than it otherwise could.
        for (&kind, line) in &self.lines {
            let cap = if line.stuck.is_some() {
                RETRY
            } else {
                REST * u64::from(line.given_up)
            };
            require(
                ai.structure(kind).is_some()
                    && line.valid(tick)
                    && (line.stuck.is_some() || line.given_up > 0)
                    && line.next <= tick.saturating_add(cap),
                "invalid stuck structure history",
            )?;
        }
        Ok(())
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"STUCKBLD"));
        h.write_u64(self.lines.len() as u64);
        for (&kind, line) in &self.lines {
            h.write_u64(kind.into());
            line.hash(h);
        }
    }
}

/// Bounded search in building id order, then rings, rows and columns.
/// Uses the same placement rules as the human player and skips cells already
/// tested for an earlier base building.
pub(super) fn find_site(sim: &Sim, owner: u8, spec: &BuildingSpec) -> Option<(u16, u16)> {
    let grid = sim.terrain.as_ref()?;
    // The map's cells, from its first to just past its last.
    let (left, top) = grid.origin();
    let (right, bottom) = (
        left.checked_add(i32::try_from(grid.width()).ok()?)?,
        top.checked_add(i32::try_from(grid.height()).ok()?)?,
    );
    let bases: Vec<_> = sim
        .buildings
        .iter()
        .filter(|b| b.owner == owner && b.base_normal)
        .map(|b| b.cell)
        .collect();
    if bases.is_empty() {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (right, bottom, left, top);
    for &(bx, by) in &bases {
        let (bx, by) = (i32::from(bx), i32::from(by));
        x0 = x0.min((bx - 16).max(left));
        y0 = y0.min((by - 16).max(top));
        x1 = x1.max((bx + 17).min(right));
        y1 = y1.max((by + 17).min(bottom));
    }
    // With every base off the map there is nowhere to look.
    let bw = usize::try_from(x1 - x0).ok()?;
    let bh = usize::try_from(y1 - y0).ok()?;
    let mut tested = vec![0u64; (bw * bh).div_ceil(64)];
    let mut check = |x: i32, y: i32| -> Option<(u16, u16)> {
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return None;
        }
        let bit = (y - y0) as usize * bw + (x - x0) as usize;
        let mask = 1u64 << (bit & 63);
        if tested[bit >> 6] & mask != 0 {
            return None;
        }
        tested[bit >> 6] |= mask;
        let at = (u16::try_from(x).ok()?, u16::try_from(y).ok()?);
        sim.can_place(owner, spec, at.0, at.1).then_some(at)
    };
    for (bx, by) in bases {
        let (bx, by) = (i32::from(bx), i32::from(by));
        for r in 1..=16i32 {
            for dy in -r..=r {
                let step = if dy.abs() == r { 1 } else { 2 * r } as usize;
                for dx in (-r..=r).step_by(step) {
                    if let Some(at) = check(bx + dx, by + dy) {
                        return Some(at);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
