//! Simulation ticks drive powered loops even when there is no redraw.
use std::collections::BTreeMap;
use yr_sim::Sim;

pub(crate) const RECORD: usize = 4 + 8;
const INVALID: &str = "invalid saved powered building clocks";

#[derive(Default)]
pub(crate) struct PoweredLoops {
    kinds: Vec<bool>,
    elapsed: BTreeMap<u32, u64>,
}

impl PoweredLoops {
    pub(crate) fn new(
        sim: &Sim,
        rules: &yr_rules::Rules,
        art: &yr_formats::IniFile,
        ids: &[String],
    ) -> Self {
        let mut kinds = Vec::new();
        for (index, id) in ids.iter().enumerate() {
            let Some(section) = rules
                .buildings
                .get(id)
                .and_then(|t| t.art.as_ref())
                .and_then(|a| art.section(&a.section))
            else {
                continue;
            };
            if yr_render::sprites::has_powered_loop(section) {
                kinds.resize(index + 1, false);
                kinds[index] = true;
            }
        }
        let mut clocks = Self {
            kinds,
            ..Self::default()
        };
        clocks.update(sim);
        clocks
    }

    pub(crate) fn get(&self, id: u32) -> Option<u64> {
        self.elapsed.get(&id).copied()
    }

    pub(crate) fn update(&mut self, sim: &Sim) {
        if self.kinds.is_empty() {
            return;
        }
        let mut power = BTreeMap::new();
        let buildings = sim.buildings();
        self.elapsed
            .retain(|&id, _| buildings.binary_search_by_key(&id, |b| b.id).is_ok());
        for b in buildings {
            if self.kinds.get(usize::from(b.kind)) != Some(&true) {
                continue;
            }
            let powered = *power.entry(b.owner).or_insert_with(|| {
                let (supply, demand) = sim.power_of(b.owner);
                supply >= demand
            });
            // New buildings follow the world phase unless they start without
            // power. Once stopped, resume at the next tick of their own loop.
            self.elapsed
                .entry(b.id)
                .and_modify(|ticks| {
                    if powered {
                        *ticks = ticks.saturating_add(1);
                    }
                })
                .or_insert(if powered { sim.tick() } else { 0 });
        }
    }

    pub(crate) fn write_history(&self, sim: &Sim, bytes: &mut Vec<u8>) {
        for (&id, &ticks) in &self.elapsed {
            if ticks == 0
                || ticks >= sim.tick()
                || sim.buildings().binary_search_by_key(&id, |b| b.id).is_err()
            {
                continue;
            }
            bytes.extend(id.to_le_bytes());
            bytes.extend(ticks.to_le_bytes());
        }
    }

    pub(crate) fn restored(
        &self,
        sim: &Sim,
        data: &[u8],
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<Self, String> {
        let (rows, tail) = data.as_chunks::<RECORD>();
        if !tail.is_empty() || rows.len() > sim.buildings().len() {
            return Err(INVALID.into());
        }
        let mut restored = Self {
            kinds: self.kinds.clone(),
            ..Self::default()
        };
        restored.update(sim);
        let mut last = 0;
        for (i, row) in rows.iter().enumerate() {
            if i.is_multiple_of(256) && cancelled.is_some_and(|f| f()) {
                return Err("Loading cancelled".into());
            }
            let id = u32::from_le_bytes(row[..4].try_into().unwrap());
            let ticks = u64::from_le_bytes(row[4..].try_into().unwrap());
            if id <= last || ticks == 0 || ticks >= sim.tick() {
                return Err(INVALID.into());
            }
            *restored.elapsed.get_mut(&id).ok_or(INVALID)? = ticks;
            last = id;
        }
        Ok(restored)
    }
}
