//! Only an accepted placement starts a buildup or a yard animation.
//! Map buildings and prebuilt bases start complete.
use std::collections::BTreeMap;
use yr_render::sprites::{ConstructionClip, PlacementClip};
use yr_sim::{Building, Event, Role, Sim};

pub(crate) const RECORD: usize = 4 + 8;
const INVALID: &str = "invalid saved construction history";

#[derive(Default)]
pub(crate) struct Construction {
    clips: Vec<Option<ConstructionClip>>,
    placements: Vec<Option<PlacementClip>>,
    started: Starts,
    yards: Starts,
}

type Starts = BTreeMap<u32, u64>;

impl Construction {
    pub(crate) fn load(
        fs: &yr_assets::AssetFs,
        rules: &yr_rules::Rules,
        art: &yr_formats::IniFile,
        kinds: &[String],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut clips = Vec::with_capacity(kinds.len());
        let mut placements = Vec::with_capacity(kinds.len());
        for (i, id) in kinds.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Loading cancelled".into());
            }
            clips.push(ConstructionClip::load(fs, rules, art, id));
            placements.push(PlacementClip::load(fs, rules, art, id));
        }
        Ok(Self {
            clips,
            placements,
            ..Self::default()
        })
    }

    pub(crate) fn update(&mut self, sim: &Sim, first_event: usize) {
        let tick = sim.tick();
        for event in &sim.events()[first_event..] {
            if let Event::Placed { id, yard_id, .. } = event {
                self.started.insert(*id, tick);
                // A second placement by this yard restarts its own clip.
                if let Some(yard) = yard_id {
                    self.yards.insert(*yard, tick);
                }
            }
        }
        // Packing, selling and destruction all remove the original ID.
        self.started
            .retain(|&id, start| buildup(&self.clips, sim, id, *start));
        self.yards
            .retain(|&id, start| placing(&self.placements, sim, id, *start));
    }

    /// Reverse only the part already built. A new destination keeps the old deadline.
    pub(crate) fn packing_ticks(&self, building: &Building, tick: u64) -> u32 {
        let Some(duration) = self
            .clips
            .get(usize::from(building.kind))
            .and_then(|clip| clip.as_ref()?.duration_ticks())
        else {
            return 0;
        };
        match self.started.get(&building.id) {
            Some(&start) => u64::from(duration).min(tick.saturating_sub(start) + 1) as u32,
            None => duration,
        }
    }

    pub(crate) fn frame(&self, building: &Building, tick: u64) -> Option<usize> {
        let age = match &building.packing {
            Some(order) => order.last_tick.checked_sub(tick)?,
            None => tick.checked_sub(*self.started.get(&building.id)?)?,
        };
        self.clips
            .get(usize::from(building.kind))?
            .as_ref()?
            .frame(age)
    }

    pub(crate) fn placement_age(&self, building: &Building, tick: u64) -> Option<u64> {
        tick.checked_sub(*self.yards.get(&building.id)?)
    }

    pub(crate) fn write_history(&self, sim: &Sim, out: &mut Vec<u8>, yards: &mut Vec<u8>) {
        for (&id, &start) in &self.started {
            if buildup(&self.clips, sim, id, start) {
                out.extend(id.to_le_bytes());
                out.extend(start.to_le_bytes());
            }
        }
        for (&id, &start) in &self.yards {
            if placing(&self.placements, sim, id, start) {
                yards.extend(id.to_le_bytes());
                yards.extend(start.to_le_bytes());
            }
        }
    }

    pub(crate) fn restore(
        &mut self,
        sim: &Sim,
        initial_limit: u32,
        data: &[u8],
        yards: &[u8],
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<(), String> {
        let started = read_starts(sim, data, cancelled, |id, start| {
            id >= initial_limit && buildup(&self.clips, sim, id, start)
        })?;
        // A yard can predate the first player order.
        let yards = read_starts(sim, yards, cancelled, |id, start| {
            placing(&self.placements, sim, id, start)
        })?;
        self.started = started;
        self.yards = yards;
        Ok(())
    }
}

fn read_starts(
    sim: &Sim,
    data: &[u8],
    cancelled: Option<&dyn Fn() -> bool>,
    active: impl Fn(u32, u64) -> bool,
) -> Result<Starts, String> {
    let (rows, tail) = data.as_chunks::<RECORD>();
    if !tail.is_empty() || rows.len() > sim.buildings().len() {
        return Err(INVALID.into());
    }
    let mut started = Starts::new();
    let mut last = 0;
    for (i, row) in rows.iter().enumerate() {
        if i.is_multiple_of(256) && cancelled.is_some_and(|f| f()) {
            return Err("Loading cancelled".into());
        }
        let id = u32::from_le_bytes(row[..4].try_into().unwrap());
        let tick = u64::from_le_bytes(row[4..].try_into().unwrap());
        if id <= last || tick < 2 || !active(id, tick) {
            return Err(INVALID.into());
        }
        started.insert(id, tick);
        last = id;
    }
    Ok(started)
}

// Simulation and save validation keep live buildings in ascending ID order.
fn live_clip<'a, T>(
    clips: &'a [Option<T>],
    sim: &'a Sim,
    id: u32,
    start: u64,
) -> Option<(&'a T, &'a Building, u64)> {
    let buildings = sim.buildings();
    let building = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
    let clip = clips.get(usize::from(building.kind))?.as_ref()?;
    Some((clip, building, sim.tick().checked_sub(start)?))
}

fn buildup(clips: &[Option<ConstructionClip>], sim: &Sim, id: u32, start: u64) -> bool {
    live_clip(clips, sim, id, start).is_some_and(|(clip, _, age)| clip.frame(age).is_some())
}

fn placing(clips: &[Option<PlacementClip>], sim: &Sim, id: u32, start: u64) -> bool {
    live_clip(clips, sim, id, start).is_some_and(|(clip, b, age)| {
        b.role == Role::ConstructionYard
            && clip.playing(age, i128::from(b.hp) * 2 <= i128::from(b.max_hp))
    })
}
