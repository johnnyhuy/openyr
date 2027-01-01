//! Presentation clock for delayed-fire `SpecialAnim` wind-ups (#1835).
//! Driven by `Event::DefenceWindUp` and `Event::Fired`; a shot may leave
//! before the one-shot clip finishes (e.g. tick 28 of a 30-tick clip), while
//! an aborted wind-up stops immediately.
use super::{live_building_clip, read_building_starts, BuildingStarts};
use std::collections::BTreeMap;
use yr_render::sprites::WindUpClip;
use yr_sim::{Building, Event, Sim};

#[derive(Clone, Copy)]
struct Entry {
    start: u64,
    fired: bool,
}

#[derive(Default)]
pub(crate) struct WindUps {
    clips: Vec<Option<WindUpClip>>,
    active: BTreeMap<u32, Entry>,
}

impl WindUps {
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
            clips.push(WindUpClip::load(fs, rules, art, id));
        }
        Ok(Self {
            clips,
            active: BTreeMap::new(),
        })
    }

    pub(crate) fn update(&mut self, sim: &Sim, first_event: usize) {
        let tick = sim.tick();
        let buildings = sim.buildings();
        for event in &sim.events()[first_event..] {
            match *event {
                Event::DefenceWindUp { shooter, .. } => {
                    self.active.insert(
                        shooter,
                        Entry {
                            start: tick,
                            fired: false,
                        },
                    );
                }
                Event::Fired {
                    shooter, secondary, ..
                } => {
                    if let Some(entry) = self.active.get_mut(&shooter).filter(|e| !e.fired) {
                        let helper = secondary
                            && buildings
                                .binary_search_by_key(&shooter, |b| b.id)
                                .ok()
                                .is_some_and(|i| sim.lends_prism_shot(buildings[i].kind));
                        if helper {
                            self.active.remove(&shooter);
                        } else {
                            entry.fired = true;
                        }
                    }
                }
                _ => {}
            }
        }
        self.active.retain(|&id, entry| {
            let Ok(i) = buildings.binary_search_by_key(&id, |b| b.id) else {
                return false;
            };
            let b = &buildings[i];
            let Some(age) = tick.checked_sub(entry.start) else {
                return false;
            };
            if !entry.fired && sim.defence_wind_up_elapsed(id).is_none() {
                return false;
            }
            match self.clips.get(usize::from(b.kind)).and_then(Option::as_ref) {
                Some(clip) => clip.playing(age, i128::from(b.hp) * 2 <= i128::from(b.max_hp)),
                None => !entry.fired,
            }
        });
    }

    fn fired_clip_playing(&self, sim: &Sim, id: u32, start: u64) -> bool {
        live_building_clip(&self.clips, sim, id, start).is_some_and(|(clip, b, age)| {
            start > 0
                && sim.defence_wind_up_elapsed(id).is_none()
                && sim
                    .defence_wind_up_delay(b.kind)
                    .is_some_and(|delay| age >= u64::from(delay))
                && clip.playing(age, i128::from(b.hp) * 2 <= i128::from(b.max_hp))
        })
    }

    pub(crate) fn write_fired(&self, sim: &Sim, out: &mut Vec<u8>) {
        for (&id, entry) in &self.active {
            if entry.fired && self.fired_clip_playing(sim, id, entry.start) {
                out.extend(id.to_le_bytes());
                out.extend(entry.start.to_le_bytes());
            }
        }
    }

    pub(crate) fn read_fired(
        &self,
        sim: &Sim,
        data: &[u8],
        cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<BuildingStarts, String> {
        read_building_starts(
            sim,
            data,
            cancelled,
            "invalid saved post-shot wind-up history",
            |id, start| self.fired_clip_playing(sim, id, start),
        )
    }

    /// Running waits come from the sim. Only still-playing clips whose shots
    /// already left need a separate presentation clock.
    pub(crate) fn sync_from_sim(&mut self, sim: &Sim, fired: BuildingStarts) {
        self.active = fired
            .into_iter()
            .map(|(id, start)| (id, Entry { start, fired: true }))
            .collect();
        let tick = sim.tick();
        for b in sim.buildings() {
            if let Some(elapsed) = sim.defence_wind_up_elapsed(b.id) {
                self.active.insert(
                    b.id,
                    Entry {
                        start: tick.saturating_sub(u64::from(elapsed)),
                        fired: false,
                    },
                );
            }
        }
    }

    pub(crate) fn age(&self, building: &Building, sim: &Sim) -> Option<u64> {
        let entry = self.active.get(&building.id)?;
        sim.tick().checked_sub(entry.start)
    }
}
