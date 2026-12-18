//! Combat art follows simulation events. Saves retain recent visible cues.

pub(crate) mod history;

use crate::session::Session;
use std::collections::BTreeMap;
use yr_render::sprites::SpriteBank;
use yr_sim::{Event, Fix};

const MAX_EFFECTS: usize = 256;
const MAX_TRAILS: usize = 512;
const MAX_SMOKE: usize = 128;

pub struct DamageSmoke {
    pub emitter: u32,
    pub particle: String,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
}

pub struct Trail {
    pub from: (Fix, Fix),
    pub to: (Fix, Fix),
    pub born: u64,
    pub style: yr_render::LineTrail,
}

impl Trail {
    pub fn color(&self, tick: u64) -> Option<[u8; 3]> {
        self.style.color_at(tick.checked_sub(self.born)?)
    }
}

#[derive(Clone)]
struct Entity {
    kind: String,
    x: Fix,
    y: Fix,
    facing: u8,
    owner: u8,
    foundation: Option<Foundation>,
}

/// Retained structure bounds keep its combat art above its own body while
/// still allowing foreground neighbours to occlude it after destruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Foundation {
    pub cell: (u16, u16),
    pub size: (u16, u16),
}

#[derive(Clone)]
pub struct Effect {
    /// Native pixels from the building canvas centre for an occupied window.
    pub window: Option<(i16, i16)>,
    pub name: String,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
    pub foundation: Option<Foundation>,
}

pub struct InfantryDeath {
    pub kind: String,
    pub sequence: u8,
    pub facing: u8,
    pub owner: u8,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
}

#[derive(Default)]
pub struct EffectScene {
    entities: BTreeMap<u32, Entity>,
    pub active: Vec<Effect>,
    pub deaths: Vec<InfantryDeath>,
    pub trails: Vec<Trail>,
    pub smoke: Vec<DamageSmoke>,
    smoke_tick: Option<u64>,
}

impl EffectScene {
    pub fn remember(&mut self, session: &Session) {
        self.entities = session
            .sim
            .units()
            .iter()
            .map(|u| (u.id, u.kind, u.x, u.y, u.facing, u.owner, None))
            .chain(session.sim.buildings().iter().map(|b| {
                let (x, y) = b.centre();
                (
                    b.id,
                    b.kind,
                    x,
                    y,
                    0,
                    b.owner,
                    Some(Foundation {
                        cell: b.cell,
                        size: b.size,
                    }),
                )
            }))
            .filter_map(|(id, kind, x, y, facing, owner, foundation)| {
                Some((
                    id,
                    Entity {
                        kind: session.kinds.get(usize::from(kind))?.clone(),
                        x,
                        y,
                        facing,
                        owner,
                        foundation,
                    },
                ))
            })
            .collect();
    }

    pub fn update(&mut self, session: &Session, events: &[Event], bank: &mut SpriteBank) {
        let tick = session.sim.tick();
        self.trails.retain(|t| t.color(tick).is_some());
        self.active
            .retain(|e| tick < e.born || bank.effect_alive(&e.name, tick - e.born));
        self.deaths.retain(|d| {
            tick >= d.born && bank.infantry_death_alive(&d.kind, d.sequence, tick - d.born)
        });
        self.update_smoke(session, bank);
        // Current poses win for survivors; previous poses preserve entities
        // which fire and die in the same tick. Refresh the table afterwards.
        let mut entities = self.entities.clone();
        self.remember(session);
        entities.extend(self.entities.iter().map(|(&id, e)| (id, e.clone())));
        let mut fatal_hits = BTreeMap::new();
        for event in events {
            if let Event::GarrisonFired {
                building,
                kind,
                slot,
                ..
            } = *event
            {
                let Some(host) = entities.get(&building) else {
                    continue;
                };
                let Some(foundation) = host.foundation else {
                    continue;
                };
                let Some(infantry) = session.kinds.get(usize::from(kind)) else {
                    continue;
                };
                if !session.sight().point(host.x, host.y) {
                    continue;
                }
                if let Some((name, offset)) = bank.occupant_effect(&host.kind, infantry, slot) {
                    self.push(
                        bank,
                        Effect {
                            name,
                            window: Some(offset),
                            x: host.x,
                            y: host.y,
                            born: tick,
                            foundation: Some(foundation),
                        },
                    );
                }
                continue;
            }
            if let Event::ProjectileMoved { from, to, origin } = *event {
                if from != to {
                    if let Some(style) = origin
                        .and_then(|o| o.weapon)
                        .and_then(|source| bank.projectile_line_trail(source))
                    {
                        if self.trails.len() == MAX_TRAILS {
                            self.trails.remove(0);
                        }
                        self.trails.push(Trail {
                            from,
                            to,
                            born: tick,
                            style,
                        });
                    }
                    if let Some(trailer) = origin
                        .and_then(|o| o.weapon)
                        .and_then(|source| bank.projectile_trailer(source))
                        .filter(|t| tick.is_multiple_of(u64::from(t.interval)))
                    {
                        // Absolute tick phase is reconstructible after load.
                        // Emit at the vacated position; drift/height and the
                        // original launch-relative phase remain uncalibrated.
                        self.push(
                            bank,
                            Effect {
                                window: None,
                                name: trailer.name,
                                x: from.0,
                                y: from.1,
                                born: tick,
                                foundation: None,
                            },
                        );
                    }
                }
                continue;
            }
            if let Event::FatalHit {
                target,
                kind,
                owner,
                facing,
                x,
                y,
                origin,
            } = *event
            {
                if let Some(kind) = session.kinds.get(usize::from(kind)) {
                    fatal_hits.entry(target).or_insert((
                        Entity {
                            kind: kind.clone(),
                            x,
                            y,
                            facing,
                            owner,
                            foundation: None,
                        },
                        origin,
                    ));
                }
                continue;
            }
            if let Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
                ..
            } = *event
            {
                if let Some(name) = origin
                    .weapon
                    .and_then(|weapon| bank.impact_effect(weapon, origin.damage))
                {
                    self.push(
                        bank,
                        Effect {
                            window: None,
                            name,
                            x,
                            y,
                            born: tick,
                            foundation: entities.get(&target).and_then(|e| e.foundation),
                        },
                    );
                }
                continue;
            }
            let (id, firing, mode) = match *event {
                Event::Fired { shooter, mode, .. } => (shooter, true, mode),
                Event::Died { id } => (id, false, None),
                _ => continue,
            };
            if !firing {
                if let Some((victim, sequence)) =
                    fatal_hits.remove(&id).and_then(|(victim, origin)| {
                        let source = origin?.weapon?;
                        let sequence = bank.infantry_death_sequence(&victim.kind, source)?;
                        Some((victim, sequence))
                    })
                {
                    if self.deaths.len() == MAX_EFFECTS {
                        self.deaths.remove(0);
                    }
                    self.deaths.push(InfantryDeath {
                        kind: victim.kind,
                        sequence,
                        facing: victim.facing,
                        owner: victim.owner,
                        x: victim.x,
                        y: victim.y,
                        born: tick,
                    });
                    continue;
                }
            }
            let Some(entity) = entities.get(&id) else {
                continue;
            };
            if let (false, Some(foundation)) = (firing, entity.foundation) {
                let clips = bank.building_explosions(&entity.kind);
                self.building_blasts(id, tick, foundation, &clips, bank);
                continue;
            }
            let name = if firing {
                bank.muzzle_effect_for_mode(&entity.kind, entity.facing, mode)
            } else {
                bank.destruction_effect(&entity.kind)
            };
            if let Some(name) = name {
                self.push(
                    bank,
                    Effect {
                        window: None,
                        name,
                        x: entity.x,
                        y: entity.y,
                        born: tick,
                        foundation: entity.foundation,
                    },
                );
            }
        }
    }

    /// Stagger the blasts over the lost footprint. A private stream keeps
    /// presentation choices independent of simulation draws and frame rate.
    fn building_blasts(
        &mut self,
        id: u32,
        tick: u64,
        foundation: Foundation,
        clips: &[String],
        bank: &mut SpriteBank,
    ) {
        if clips.is_empty() {
            return;
        }
        let mut rng = yr_sim::Rng::new(tick ^ (u64::from(id) << 32));
        let width = u64::from(foundation.size.0);
        let area = width * u64::from(foundation.size.1);
        // Sample large custom foundations evenly without exhausting the scene.
        let count = area.min(64);
        for i in 0..count {
            let cell = i * area / count;
            let mut coordinate = |origin: u16, offset: u64| {
                let centre = (i32::from(origin) + offset as i32) * 256 + 128;
                Fix::from_raw(centre + rng.below(129) as i32 - 64)
            };
            let x = coordinate(foundation.cell.0, cell % width);
            let y = coordinate(foundation.cell.1, cell / width);
            self.push(
                bank,
                Effect {
                    window: None,
                    name: clips[rng.below(clips.len() as u64) as usize].clone(),
                    x,
                    y,
                    born: tick.saturating_add(rng.below(4)),
                    foundation: Some(foundation),
                },
            );
        }
    }

    fn update_smoke(&mut self, session: &Session, bank: &mut SpriteBank) {
        let tick = session.sim.tick();
        self.smoke
            .retain(|p| tick >= p.born && bank.damage_smoke_alive(&p.particle, tick - p.born));
        if self.smoke_tick == Some(tick) {
            return;
        }
        self.smoke_tick = Some(tick);
        for unit in session.sim.units() {
            let Some(spec) = session
                .kinds
                .get(usize::from(unit.kind))
                .and_then(|kind| bank.damage_smoke(kind, unit.hp, unit.max_hp))
            else {
                continue;
            };
            if !tick.is_multiple_of(spec.interval)
                || self.smoke.iter().filter(|p| p.emitter == unit.id).count() >= spec.cap
            {
                continue;
            }
            if self.smoke.len() == MAX_SMOKE {
                self.smoke.remove(0);
            }
            self.smoke.push(DamageSmoke {
                emitter: unit.id,
                particle: spec.particle,
                x: unit.x,
                y: unit.y,
                born: tick,
            });
        }
    }

    fn push(&mut self, bank: &mut SpriteBank, effect: Effect) {
        if !bank.effect_alive(&effect.name, 0) {
            return;
        }
        if self.active.len() == MAX_EFFECTS {
            self.active.remove(0);
        }
        self.active.push(effect);
    }
}

#[cfg(test)]
mod tests;
