//! Keep emission positions on the match clock, including steps without a draw.
use super::{DamageSmoke, Trail, MAX_SMOKE, MAX_TRAILS};
use crate::visibility::Sight;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_assets::AssetFs;
use yr_formats::IniFile;
use yr_render::{LineTrail, SmokeProfile};
use yr_rules::{Rules, TechnoKind};
use yr_sim::{Event, Fix};

mod rocking;
use rocking::{Rock, MAX_ROCKS};

const INVALID: &str = "invalid saved particle or vehicle impact history";
type Point = (Fix, Fix);

#[derive(Default)]
pub(crate) struct Sources {
    pub(super) muzzles: super::muzzle::Muzzles,
    pub(super) flights: BTreeMap<u64, (u16, u16)>,
    weights: BTreeMap<u16, f64>,
    rockers: BTreeMap<u64, f64>,
    direct: f64,
    smoke: BTreeMap<u16, SmokeProfile>,
    trails: BTreeMap<u64, LineTrail>,
}

impl Sources {
    pub(crate) fn trail(&self, source: u64, from: Point, to: Point, born: u64) -> Option<Trail> {
        if from == to {
            return None;
        }
        Some(Trail {
            offsets: Default::default(),
            source,
            from,
            to,
            born,
            style: *self.trails.get(&source)?,
        })
    }

    pub(crate) fn load(
        fs: &AssetFs,
        rules: &Rules,
        ini: &IniFile,
        art: &IniFile,
        kinds: &[String],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut out = Self {
            direct: ini
                .section("AudioVisual")
                .and_then(|s| s.get_f64("DirectRockingCoefficient"))
                .filter(|v| v.is_finite() && *v >= 0.)
                .unwrap_or(1.),
            ..Self::default()
        };
        for (i, id) in kinds.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Particle setup cancelled".into());
            }
            if let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(id)) {
                out.muzzles.register(kind, t, rules, art);
            }
            if rules
                .techno(id)
                .is_some_and(|t| t.kind == TechnoKind::Vehicle)
            {
                if let (Ok(kind), Some(section)) = (u16::try_from(i), ini.section(id)) {
                    if section.get_bool("IsTilter") != Some(false) {
                        let weight = section
                            .get_f64("Weight")
                            .filter(|v| v.is_finite() && *v > 0.)
                            .unwrap_or(1.);
                        out.weights.insert(kind, weight);
                    }
                }
                if let (Ok(kind), Some(profile)) =
                    (u16::try_from(i), SmokeProfile::load(fs, ini, id))
                {
                    out.smoke.insert(kind, profile);
                }
            }
        }
        let mut seen = BTreeSet::new();
        for (i, w) in rules.weapons.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Particle setup cancelled".into());
            }
            let source = w.source_id();
            if !seen.insert(source) {
                out.trails.remove(&source);
                out.rockers.remove(&source);
                out.flights.remove(&source);
                continue;
            }
            if let Some(flight) = &w.missile {
                out.flights.insert(source, (flight.rise, flight.altitude));
            }
            if let Some(wh) = w.impact_warhead().and_then(|id| ini.section(id)) {
                if wh.get_bool("Rocker") == Some(true) {
                    let cells = wh
                        .get_f64("CellSpread")
                        .filter(|v| v.is_finite() && *v > 0.)
                        .unwrap_or(0.);
                    out.rockers.insert(source, cells.min(256.) * 256.);
                }
            }
            if let Some(style) = LineTrail::for_weapon(rules, art, w) {
                out.trails.insert(source, style);
            }
        }
        Ok(out)
    }
}

#[derive(Default)]
pub struct Particles {
    pub smoke: Vec<DamageSmoke>,
    pub trails: Vec<Trail>,
    rocks: BTreeMap<u32, Rock>,
    last_tick: Option<u64>,
}

fn valid_point((x, y): Point) -> bool {
    u16::try_from(x.to_int_floor()).is_ok() && u16::try_from(y.to_int_floor()).is_ok()
}

fn visible(sight: Sight<'_>, p: Point) -> bool {
    valid_point(p) && sight.point(p.0, p.1)
}

impl Particles {
    pub(crate) fn update(&mut self, sources: &Sources, sight: Sight<'_>, events: &[Event]) {
        let tick = sight.sim.tick();
        if self.last_tick == Some(tick) {
            return;
        }
        self.last_tick = Some(tick);
        self.update_rocking(sources, sight, events);
        self.smoke.retain(|p| {
            tick.checked_sub(p.born).is_some_and(|age| {
                sources
                    .smoke
                    .get(&p.kind)
                    .is_some_and(|profile| profile.alive(age))
            }) && visible(sight, (p.x, p.y))
        });
        self.trails
            .retain(|t| t.color(tick).is_some() && visible(sight, t.from) && visible(sight, t.to));
        for unit in sight.sim.units().iter().filter(|u| u.hp < u.max_hp) {
            let Some(profile) = sources.smoke.get(&unit.kind) else {
                continue;
            };
            if !profile.emits(unit.hp, unit.max_hp, tick)
                || !visible(sight, (unit.x, unit.y))
                || self.smoke.iter().filter(|p| p.emitter == unit.id).count() >= profile.spec.cap
            {
                continue;
            }
            if self.smoke.len() == MAX_SMOKE {
                self.smoke.remove(0);
            }
            self.smoke.push(DamageSmoke {
                emitter: unit.id,
                kind: unit.kind,
                particle: profile.spec.particle.clone(),
                x: unit.x,
                y: unit.y,
                born: tick,
            });
        }
        for event in events {
            let Event::ProjectileMoved { from, to, origin } = *event else {
                continue;
            };
            let Some(source) = origin.and_then(|o| o.weapon) else {
                continue;
            };
            let Some(trail) = sources.trail(source, from, to, tick) else {
                continue;
            };
            if !visible(sight, from) || !visible(sight, to) {
                continue;
            }
            if self.trails.len() == MAX_TRAILS {
                self.trails.remove(0);
            }
            self.trails.push(trail);
        }
    }

    pub(crate) fn encode(&self, sight: Sight<'_>) -> Result<Vec<u8>, String> {
        if self.last_tick != Some(sight.sim.tick())
            || (self.smoke.is_empty() && self.trails.is_empty() && self.rocks.is_empty())
        {
            return Ok(Vec::new());
        }
        let smoke = self
            .smoke
            .iter()
            .filter(|p| visible(sight, (p.x, p.y)))
            .map(|p| Puff(p.born, p.emitter, p.kind, (p.x, p.y)))
            .collect::<Vec<_>>();
        let trails = self
            .trails
            .iter()
            .filter(|t| visible(sight, t.from) && visible(sight, t.to))
            .map(|t| Segment(t.born, t.source, t.from, t.to))
            .collect::<Vec<_>>();
        let rocks: Vec<_> = self
            .rocks
            .values()
            .copied()
            .filter(|r| r.visible(sight))
            .collect();
        if smoke.is_empty() && trails.is_empty() && rocks.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::to_vec(&Saved(smoke, trails, rocks)).map_err(|e| e.to_string())
    }

    pub(crate) fn decode(
        bytes: &[u8],
        sources: &Sources,
        sight: Sight<'_>,
        kinds: usize,
    ) -> Result<Self, String> {
        let mut out = Self::default();
        if bytes.is_empty() {
            return Ok(out);
        }
        let Saved(smoke, trails, rocks) = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if smoke.len() > MAX_SMOKE
            || trails.len() > MAX_TRAILS
            || rocks.len() > MAX_ROCKS
            || (smoke.is_empty() && trails.is_empty() && rocks.is_empty())
        {
            return Err(INVALID.into());
        }
        let tick = sight.sim.tick();
        let mut last = (0, 0);
        let mut counts = BTreeMap::new();
        for Puff(born, emitter, kind, (x, y)) in smoke {
            if born == 0
                || born > tick
                || (born, emitter) <= last
                || emitter == 0
                || emitter >= sight.sim.next_id_peek()
                || usize::from(kind) >= kinds
                || !valid_point((x, y))
            {
                return Err(INVALID.into());
            }
            last = (born, emitter);
            let Some(profile) = sources.smoke.get(&kind) else {
                continue;
            };
            let count = counts.entry(emitter).or_insert(0);
            if *count >= profile.spec.cap
                || !profile.alive(tick - born)
                || !born.is_multiple_of(profile.spec.interval)
                || !visible(sight, (x, y))
            {
                continue;
            }
            *count += 1;
            out.smoke.push(DamageSmoke {
                born,
                emitter,
                kind,
                x,
                y,
                particle: profile.spec.particle.clone(),
            });
        }
        let mut last = 0;
        for Segment(born, source, from, to) in trails {
            if born == 0
                || born > tick
                || born < last
                || from == to
                || !valid_point(from)
                || !valid_point(to)
            {
                return Err(INVALID.into());
            }
            last = born;
            let Some(trail) = sources.trail(source, from, to, born) else {
                continue;
            };
            if trail.color(tick).is_some() && visible(sight, from) && visible(sight, to) {
                out.trails.push(trail);
            }
        }
        let mut previous = 0;
        for rock in rocks {
            if rock.id <= previous {
                return Err(INVALID.into());
            }
            previous = rock.id;
            if rock.restore(sources, sight)? {
                out.rocks.insert(rock.id, rock);
            }
        }
        out.last_tick = Some(tick);
        Ok(out)
    }
}

// Only the emission data travels with the save. The installed rules and art
// supply the particle names, colours, fade rates and lifetimes on load.
#[derive(Serialize, Deserialize)]
struct Saved(
    Vec<Puff>,
    Vec<Segment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] Vec<Rock>,
);
#[derive(Serialize, Deserialize)]
struct Puff(u64, u32, u16, Point);
#[derive(Serialize, Deserialize)]
struct Segment(u64, u64, Point, Point);

#[cfg(test)]
mod tests;
