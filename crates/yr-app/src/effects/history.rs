//! Keep recent visual cues even when advancing a match without a sprite bank.
//! Rebuild clips from the current art without sending events back through the sim.
use super::{Effect, EffectScene, Foundation, MAX_EFFECTS};
use crate::{animation::UnitAnimations, session::Session, visibility::Sight};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use yr_render::sprites::SpriteBank;
use yr_sim::{Building, Event, Fix, Sim};

const HISTORY_TICKS: u64 = 120;
const INVALID: &str = "invalid saved effect history";

#[derive(Default)]
pub(crate) struct History(VecDeque<Cue>);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cue {
    born: u64,
    x: Fix,
    y: Fix,
    source: Source,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Source {
    Window {
        building: u32,
        kind: u16,
        slot: u8,
    },
    Unit {
        kind: u16,
        facing: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<u8>,
    },
    VehicleDestroyed {
        kind: u16,
    },
    Impact {
        target: u32,
        weapon: u64,
        damage: i64,
    },
}

fn building(sim: &Sim, id: u32) -> Option<&Building> {
    let buildings = sim.buildings();
    Some(&buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?])
}

fn foundation(b: &Building) -> Foundation {
    Foundation {
        cell: b.cell,
        size: b.size,
    }
}

impl Cue {
    fn observe(sim: &Sim, previous: &UnitAnimations, event: &Event) -> Option<Self> {
        let (x, y, source) = match *event {
            Event::GarrisonFired {
                building: id,
                kind,
                slot,
                ..
            } => {
                let (x, y) = building(sim, id)?.centre();
                (
                    x,
                    y,
                    Source::Window {
                        building: id,
                        kind,
                        slot,
                    },
                )
            }
            Event::Fired { shooter, mode, .. } => {
                let units = sim.units();
                let unit = &units[units.binary_search_by_key(&shooter, |u| u.id).ok()?];
                (
                    unit.x,
                    unit.y,
                    Source::Unit {
                        kind: unit.kind,
                        facing: unit.facing,
                        mode,
                    },
                )
            }
            Event::Died { id } => {
                let (kind, x, y) = previous.last_vehicle(id)?;
                (x, y, Source::VehicleDestroyed { kind })
            }
            Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
            } if origin.damage > 0 => (
                x,
                y,
                Source::Impact {
                    target,
                    weapon: origin.weapon?,
                    damage: origin.damage,
                },
            ),
            _ => return None,
        };
        Some(Self {
            born: sim.tick(),
            x,
            y,
            source,
        })
    }

    fn valid(&self, sim: &Sim, kinds: usize) -> bool {
        let valid_id = |id| id > 0 && id < sim.next_id_peek();
        self.born > 0
            && sim
                .tick()
                .checked_sub(self.born)
                .is_some_and(|age| age < HISTORY_TICKS)
            && u16::try_from(self.x.to_int_floor()).is_ok()
            && u16::try_from(self.y.to_int_floor()).is_ok()
            && match self.source {
                Source::Window {
                    building: id,
                    kind,
                    slot,
                } => {
                    valid_id(id)
                        && usize::from(kind) < kinds
                        && building(sim, id).is_none_or(|b| {
                            b.centre() == (self.x, self.y)
                                && sim
                                    .garrison_capacity(b)
                                    .is_some_and(|cap| usize::from(slot) < cap)
                        })
                }
                Source::Unit { kind, mode, .. } => {
                    usize::from(kind) < kinds && mode.is_none_or(|m| m < 64)
                }
                Source::VehicleDestroyed { kind } => usize::from(kind) < kinds,
                Source::Impact { target, damage, .. } => valid_id(target) && damage > 0,
            }
    }

    fn resolve(&self, session: &Session, bank: &mut SpriteBank) -> Option<Effect> {
        let sim = &session.sim;
        let kind_name = |kind| session.kinds.get(usize::from(kind)).map(String::as_str);
        let (name, window, foundation) = match self.source {
            Source::Window {
                building: id,
                kind,
                slot,
            } => {
                let b = building(sim, id)?;
                let (name, offset) =
                    bank.occupant_effect(kind_name(b.kind)?, kind_name(kind)?, slot)?;
                (name, Some(offset), Some(foundation(b)))
            }
            Source::Unit { kind, facing, mode } => (
                bank.muzzle_effect_for_mode(kind_name(kind)?, facing, mode)?,
                None,
                None,
            ),
            Source::VehicleDestroyed { kind } => {
                (bank.destruction_effect(kind_name(kind)?)?, None, None)
            }
            Source::Impact {
                target,
                weapon,
                damage,
            } => (
                bank.impact_effect(weapon, damage)?,
                None,
                building(sim, target).map(foundation),
            ),
        };
        bank.effect_alive(&name, sim.tick().checked_sub(self.born)?)
            .then_some(Effect {
                name,
                window,
                x: self.x,
                y: self.y,
                born: self.born,
                foundation,
            })
    }
}

impl History {
    pub(crate) fn update(
        &mut self,
        sight: Sight<'_>,
        previous: &UnitAnimations,
        kinds: usize,
        first_event: usize,
    ) {
        let sim = sight.sim;
        while self
            .0
            .front()
            .is_some_and(|cue| sim.tick().saturating_sub(cue.born) >= HISTORY_TICKS)
        {
            self.0.pop_front();
        }
        for event in &sim.events()[first_event..] {
            self.observe(sight, previous, kinds, event);
        }
    }

    fn observe(
        &mut self,
        sight: Sight<'_>,
        previous: &UnitAnimations,
        kinds: usize,
        event: &Event,
    ) {
        let Some(cue) = Cue::observe(sight.sim, previous, event) else {
            return;
        };
        if cue.valid(sight.sim, kinds) && sight.point(cue.x, cue.y) {
            if self.0.len() == MAX_EFFECTS {
                self.0.pop_front();
            }
            self.0.push_back(cue);
        }
    }

    fn recent(&self, tick: u64) -> impl Iterator<Item = &Cue> {
        self.0.iter().filter(move |cue| {
            tick.checked_sub(cue.born)
                .is_some_and(|age| age < HISTORY_TICKS)
        })
    }

    // Older readers reject unknown cue variants even if the clip has ended.
    pub(crate) fn has_vehicle_blast(&self, tick: u64) -> bool {
        self.recent(tick)
            .any(|cue| matches!(cue.source, Source::VehicleDestroyed { .. }))
    }

    pub(crate) fn encode(&self, sim: &Sim) -> Result<Vec<u8>, String> {
        let cues: Vec<_> = self.recent(sim.tick()).collect();
        if cues.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::to_vec(&cues).map_err(|e| e.to_string())
    }

    pub(crate) fn decode(bytes: &[u8], sim: &Sim, kinds: usize) -> Result<Self, String> {
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        let cues: VecDeque<Cue> = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let mut last = 0;
        if cues.is_empty() || cues.len() > MAX_EFFECTS {
            return Err(INVALID.into());
        }
        for cue in &cues {
            if cue.born < last || !cue.valid(sim, kinds) {
                return Err(INVALID.into());
            }
            last = cue.born;
        }
        Ok(Self(cues))
    }
}

impl EffectScene {
    pub fn resume(session: &Session, bank: &mut SpriteBank) -> Self {
        let active = session
            .effect_history
            .0
            .iter()
            .filter(|cue| session.sight().point(cue.x, cue.y))
            .filter_map(|cue| cue.resolve(session, bank))
            .collect();
        Self {
            active,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests;
