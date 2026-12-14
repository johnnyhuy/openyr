//! One-shot construction is presentation state. Only an accepted placement
//! starts a clock. Map buildings and prebuilt bases start complete.
use std::collections::BTreeMap;
use yr_render::sprites::ConstructionClip;
use yr_sim::{Building, Event, Sim};

pub(crate) const RECORD: usize = 4 + 8;
const INVALID: &str = "invalid saved construction history";

#[derive(Default)]
pub(crate) struct Construction {
    clips: Vec<Option<ConstructionClip>>,
    started: BTreeMap<u32, u64>,
}

impl Construction {
    pub(crate) fn load(
        fs: &yr_assets::AssetFs,
        rules: &yr_rules::Rules,
        art: &yr_formats::IniFile,
        kinds: &[String],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut clips = Vec::with_capacity(kinds.len());
        for (i, id) in kinds.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Loading cancelled".into());
            }
            clips.push(ConstructionClip::load(fs, rules, art, id));
        }
        Ok(Self {
            clips,
            ..Self::default()
        })
    }

    pub(crate) fn update(&mut self, sim: &Sim, first_event: usize) {
        let tick = sim.tick();
        for e in &sim.events()[first_event..] {
            if let Event::Placed { id, kind, .. } = e {
                if self
                    .clips
                    .get(usize::from(*kind))
                    .is_some_and(Option::is_some)
                {
                    self.started.insert(*id, tick);
                }
            }
        }
        // Packing, selling and destruction all remove the original ID.
        self.started
            .retain(|&id, start| active(&self.clips, sim, id, *start));
    }

    pub(crate) fn frame(&self, building: &Building, tick: u64) -> Option<usize> {
        frame(
            &self.clips,
            building,
            tick,
            *self.started.get(&building.id)?,
        )
    }

    pub(crate) fn write_history(&self, sim: &Sim, out: &mut Vec<u8>) {
        for (&id, &start) in &self.started {
            if !active(&self.clips, sim, id, start) {
                continue;
            }
            out.extend(id.to_le_bytes());
            out.extend(start.to_le_bytes());
        }
    }

    pub(crate) fn restore(
        &mut self,
        sim: &Sim,
        initial_limit: u32,
        data: &[u8],
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<(), String> {
        let (rows, tail) = data.as_chunks::<RECORD>();
        if !tail.is_empty() || rows.len() > sim.buildings().len() {
            return Err(INVALID.into());
        }
        let mut started = BTreeMap::new();
        let mut last = 0;
        for (i, row) in rows.iter().enumerate() {
            if i.is_multiple_of(256) && cancelled.is_some_and(|f| f()) {
                return Err("Loading cancelled".into());
            }
            let id = u32::from_le_bytes(row[..4].try_into().unwrap());
            let tick = u64::from_le_bytes(row[4..].try_into().unwrap());
            if id <= last || id < initial_limit || tick < 2 || !active(&self.clips, sim, id, tick) {
                return Err(INVALID.into());
            }
            started.insert(id, tick);
            last = id;
        }
        self.started = started;
        Ok(())
    }
}

// Simulation and save validation keep live buildings in ascending ID order.
fn active(clips: &[Option<ConstructionClip>], sim: &Sim, id: u32, start: u64) -> bool {
    let buildings = sim.buildings();
    buildings
        .binary_search_by_key(&id, |b| b.id)
        .is_ok_and(|i| frame(clips, &buildings[i], sim.tick(), start).is_some())
}

fn frame(clips: &[Option<ConstructionClip>], b: &Building, tick: u64, start: u64) -> Option<usize> {
    clips
        .get(usize::from(b.kind))?
        .as_ref()?
        .frame(tick.checked_sub(start)?)
}
