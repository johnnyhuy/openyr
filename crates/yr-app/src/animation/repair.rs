//! When each repair dock stopped working, for its closing clip (#1885).
//! Saves do not hold it, so a match loaded just after a repair shows none.
use std::collections::{BTreeMap, BTreeSet};
use yr_render::sprites::RepairAnimation;
use yr_sim::Sim;

/// Longer than any closing clip.
const FORGET_TICKS: u64 = 900;

#[derive(Default)]
pub(crate) struct Repairs {
    working: BTreeSet<u32>,
    closed: BTreeMap<u32, u64>,
}

impl Repairs {
    pub(crate) fn update(&mut self, sim: &Sim) {
        if !sim.repairs_units() {
            return;
        }
        let tick = sim.tick();
        for b in sim.buildings() {
            if sim.repair_time(b.id).is_some() {
                self.working.insert(b.id);
                self.closed.remove(&b.id);
            } else if self.working.remove(&b.id) {
                self.closed.insert(b.id, tick);
            }
        }
        self.closed
            .retain(|_, at| tick.saturating_sub(*at) < FORGET_TICKS);
    }

    pub(crate) fn state(&self, building: u32, sim: &Sim) -> Option<RepairAnimation> {
        let working = sim.repair_time(building).map(RepairAnimation::Working);
        working.or_else(|| {
            let at = self.closed.get(&building)?;
            Some(RepairAnimation::Closing(sim.tick().saturating_sub(*at)))
        })
    }
}
