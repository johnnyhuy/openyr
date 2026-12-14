//! Match-only infantry history. Positions, visibility, interpolation and
//! current sprites are reconstructed from the restored simulation.
use super::UnitAnimations;
use crate::visibility::Sight;
use yr_sim::{terrain::Loco, Sim};

const INVALID: &str = "invalid saved infantry history";
pub(crate) const RECORD: usize = 4 + 1 + 8 + 8;

// A new match puts its initial units on the map in step one. Older
// saves cannot tell us when reinforcements first appeared.
fn initial_tick(id: u32, initial_id_limit: u32, tick: u64) -> u64 {
    if id < initial_id_limit {
        tick.min(1)
    } else {
        tick
    }
}

impl UnitAnimations {
    /// Upgrade the match wrapper only when there is extra history to store.
    pub(crate) fn write_history(&self, sim: &Sim, initial_id_limit: u32, out: &mut Vec<u8>) {
        if self.tick != Some(sim.tick()) {
            return;
        }
        for u in sim.units().iter().filter(|u| u.loco == Loco::Foot) {
            let Some(state) = self.units.get(&u.id) else {
                continue;
            };
            if !state.moving
                && state.fired_at.is_none()
                && state.changed_at == initial_tick(u.id, initial_id_limit, sim.tick())
            {
                continue;
            }
            out.extend(u.id.to_le_bytes());
            out.push(u8::from(state.moving));
            out.extend(state.changed_at.to_le_bytes());
            out.extend(state.fired_at.unwrap_or(0).to_le_bytes());
        }
    }

    pub(crate) fn from_history(
        sight: Sight<'_>,
        initial_id_limit: u32,
        bytes: &[u8],
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Self, String> {
        let sim = sight.sim;
        let tick = sim.tick();
        let (records, tail) = bytes.as_chunks::<RECORD>();
        if !tail.is_empty() || records.len() > sim.units().len() {
            return Err(INVALID.into());
        }
        let mut result = Self::default();
        result.update_with_sight(sight);
        let mut records = records.iter().peekable();
        // Both lists are strictly ordered. An unknown, duplicate, out of
        // order or non-infantry ID leaves an unconsumed record.
        for (i, u) in sim.units().iter().enumerate() {
            if i.is_multiple_of(256) && cancelled.is_some_and(|f| f()) {
                return Err("Loading cancelled".into());
            }
            if u.loco != Loco::Foot {
                continue;
            }
            let state = result.units.get_mut(&u.id).ok_or(INVALID)?;
            state.changed_at = initial_tick(u.id, initial_id_limit, tick);
            let Some(record) = records.next_if(|b| b[..4] == u.id.to_le_bytes()) else {
                continue;
            };
            let changed = u64::from_le_bytes(record[5..13].try_into().unwrap());
            let shot = u64::from_le_bytes(record[13..].try_into().unwrap());
            if record[4] > 1
                || changed == 0
                || changed > tick
                || shot > tick
                || (shot > 0 && u.shots == 0)
            {
                return Err(INVALID.into());
            }
            state.moving = record[4] == 1;
            state.changed_at = changed;
            state.fired_at = (shot != 0).then_some(shot);
        }
        if records.next().is_some() {
            return Err(INVALID.into());
        }
        Ok(result)
    }
}
