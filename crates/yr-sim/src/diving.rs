//! Submarines and the Dolphin go out of sight until something brings them
//! up. `docs/formats/rules.md` has the sources and the choices made here.
use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    terrain::Ground,
    Event, Sim, Unit, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

/// Side of the squares of cells that detectors are sorted into, so that a
/// boat looks only at the ones near it.
const BUCKET: i32 = 16;
const MAX_TICKS: u64 = 1 << 20;

/// What dives and what finds it, in a new match. Older matches have none.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Diving {
    /// `CloakDelay=` in ticks.
    delay: u32,
    /// The kinds that dive, with the ticks it takes to go down or come up.
    boats: BTreeMap<u16, u32>,
    /// `SensorsSight=` in cells, of the kinds that move and have one.
    sights: BTreeMap<u16, u8>,
    /// Kinds with `Sensors=yes`, which force up what is in the next cell.
    sensing: BTreeSet<u16>,
    /// Weapons with `DecloakToFire=no`.
    quiet: BTreeSet<u64>,
    /// Which boats each side has found. It follows from where everyone
    /// stands, so a load looks again.
    #[serde(skip)]
    spotted: BTreeSet<(u32, u8)>,
}

impl Diving {
    pub(crate) fn empty(&self) -> bool {
        self.boats.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"DIVING01"));
        h.write_u64(self.delay.into());
        h.write_u64(self.boats.len() as u64);
        for (&kind, &ticks) in &self.boats {
            h.write_u64(kind.into());
            h.write_u64(ticks.into());
        }
        h.write_u64(self.sights.len() as u64);
        for (&kind, &sight) in &self.sights {
            h.write_u64(kind.into());
            h.write_u64(sight.into());
        }
        h.write_u64(self.sensing.len() as u64);
        for &kind in &self.sensing {
            h.write_u64(kind.into());
        }
        h.write_u64(self.quiet.len() as u64);
        for &source in &self.quiet {
            h.write_u64(source);
        }
    }
}

/// One boat's place between the surface and the deep.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Dive {
    /// The first tick on which it is out of sight.
    down: u64,
    /// The first tick on which it is fully up.
    up: u64,
    /// Hurt since the tick began.
    #[serde(skip)]
    struck: bool,
}

impl Dive {
    pub(crate) fn strike(&mut self) {
        self.struck = true;
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"DIVE0001"));
        h.write_u64(self.down);
        h.write_u64(self.up);
    }

    /// Raise a boat and put off its next dive. Returns whether it was down
    /// or on the way down.
    fn bring_up(&mut self, tick: u64, delay: u64, turn: u64) -> bool {
        if tick >= self.down {
            self.up = tick + turn;
            self.down = tick + turn + delay + turn;
            return true;
        }
        let sinking = tick + turn > self.down;
        self.down = self.down.max(tick.max(self.up) + delay + turn);
        sinking
    }
}

fn cell(u: &Unit) -> (i32, i32) {
    (u.x.to_int_floor(), u.y.to_int_floor())
}

fn detects(u: &Unit) -> bool {
    u.hp > 0 && u.owner != OWNER_NEUTRAL && !u.is_airborne()
}

impl Sim {
    /// Install after the naval rules. Older matches keep everybody in sight.
    pub fn configure_diving(&mut self, kinds: &[String], rules: &Rules) {
        let g = &rules.globals;
        let stages = g.cloaking_stages.unwrap_or(1).clamp(-1, 255);
        let minutes = g.cloak_delay.map_or(0, |m| m.units().max(0));
        let delay = (i128::from(minutes) * 900 + 999_999) / 1_000_000;
        // With no wait at all a watched boat would be raised over and over.
        let delay = u64::try_from(delay).unwrap_or(0).clamp(1, MAX_TICKS) as u32;
        let mut diving = Diving {
            delay,
            ..Diving::default()
        };
        for (kind, t) in types(kinds, rules) {
            if t.kind == TechnoKind::Vehicle
                && t.cloakable == Some(true)
                && t.underwater == Some(true)
                && stages > 0
            {
                let speed = t.cloaking_speed.unwrap_or(1).clamp(1, 255);
                diving.boats.insert(kind, (stages * speed) as u32);
            }
            // Neither a building nor anything in the air finds them.
            if matches!(t.kind, TechnoKind::Vehicle | TechnoKind::Infantry) {
                let sight = t.sensors_sight.unwrap_or(0).clamp(0, 255) as u8;
                if sight > 0 {
                    diving.sights.insert(kind, sight);
                }
                if t.sensors.unwrap_or(t.kind == TechnoKind::Infantry) {
                    diving.sensing.insert(kind);
                }
            }
        }
        if diving.empty() {
            return;
        }
        diving.quiet = (rules.weapons.iter())
            .filter(|w| w.decloak_to_fire == Some(false))
            .map(|w| w.source_id())
            .collect();
        self.diving = diving;
        self.configure_sonic(kinds, rules);
    }

    pub fn uses_diving(&self) -> bool {
        !self.diving.empty()
    }

    pub(crate) fn is_down(&self, u: &Unit) -> bool {
        u.dive.is_some_and(|d| self.tick >= d.down)
    }

    /// Whether this unit is fully under water.
    pub fn submerged(&self, id: u32) -> bool {
        self.ground_unit(id).is_some_and(|u| self.is_down(u))
    }

    /// Whether `house` cannot see the unit because it is under water.
    pub fn conceals(&self, house: u8, u: &Unit) -> bool {
        u.owner != house && self.is_down(u) && !self.diving.spotted.contains(&(u.id, house))
    }

    /// Whether a detector of `house` shows it this unit under water.
    pub fn detected(&self, house: u8, u: &Unit) -> bool {
        u.owner != house && self.is_down(u) && !self.conceals(house, u)
    }

    /// Whether a unit or building of `kind`, owned by `house`, must leave
    /// `target` alone: it cannot see it, or cannot reach under water.
    pub(crate) fn hidden_from(&self, house: u8, kind: u16, target: u32) -> bool {
        if self.diving.empty() {
            return false;
        }
        self.ground_unit(target).is_some_and(|u| {
            self.is_down(u) && (self.conceals(house, u) || !self.naval.reaches_under_water(kind))
        })
    }

    /// Whether unit `i` may fire this tick. A weapon that needs the surface
    /// brings its boat up first.
    pub(crate) fn surface_to_fire(&mut self, i: usize, source: Option<u64>) -> bool {
        let tick = self.tick;
        let u = &mut self.units[i];
        let Some(&turn) = self.diving.boats.get(&u.kind) else {
            return true;
        };
        if source.is_some_and(|s| self.diving.quiet.contains(&s)) {
            return true;
        }
        let Some(dive) = &mut u.dive else {
            return true;
        };
        let ready = tick >= dive.up && tick < dive.down;
        if dive.bring_up(tick, self.diving.delay.into(), turn.into()) {
            self.events.push(Event::Surfacing {
                id: u.id,
                x: u.x,
                y: u.y,
            });
        }
        ready
    }

    /// Run once the tick is over: raise what was hurt or stumbled on, send
    /// the rest down, and let each side look for what is down.
    pub(crate) fn dive_phase(&mut self) {
        // Most matches have rules for boats and no boat.
        let boats = &self.diving.boats;
        if !self.units.iter().any(|u| boats.contains_key(&u.kind)) {
            self.diving.spotted.clear();
            return;
        }
        let mut senses: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
        for u in &self.units {
            if detects(u) && self.diving.sensing.contains(&u.kind) {
                senses.entry(cell(u)).or_default().push(u.owner);
            }
        }
        let tick = self.tick;
        let delay = u64::from(self.diving.delay);
        let terrain = self.terrain.as_ref();
        let ashore = |(x, y): (i32, i32)| {
            terrain.is_some_and(|g| {
                let at = u16::try_from(x).ok().zip(u16::try_from(y).ok());
                at.and_then(|(x, y)| g.cell(x, y))
                    .is_none_or(|c| c.ground != Ground::Water)
            })
        };
        for u in &mut self.units {
            let Some(&turn) = self.diving.boats.get(&u.kind) else {
                continue;
            };
            if u.hp <= 0 {
                continue;
            }
            let (x, y) = cell(u);
            let met = (x - 1..=x + 1).any(|x| {
                (y - 1..=y + 1)
                    .any(|y| (senses.get(&(x, y))).is_some_and(|o| o.iter().any(|&o| o != u.owner)))
            }) || ashore((x, y));
            let turn = u64::from(turn);
            let dive = u.dive.get_or_insert(Dive {
                down: tick + delay + turn,
                up: tick,
                struck: false,
            });
            let struck = std::mem::take(&mut dive.struck);
            let (id, x, y) = (u.id, u.x, u.y);
            if struck || met {
                if dive.bring_up(tick, delay, turn) {
                    self.events.push(Event::Surfacing { id, x, y });
                }
            } else if dive.down == tick + turn {
                self.events.push(Event::Submerging { id, x, y });
            }
        }
        self.look_for_boats();
    }

    /// Rebuild who has found which boat.
    pub(crate) fn look_for_boats(&mut self) {
        let mut found = Vec::new();
        let boats: Vec<&Unit> = (self.units.iter()).filter(|u| self.is_down(u)).collect();
        if !boats.is_empty() {
            type Watch = (i32, i32, i32, u8);
            let mut watch: BTreeMap<(i32, i32), Vec<Watch>> = BTreeMap::new();
            let mut farthest = 0;
            for u in &self.units {
                let Some(&sight) = self.diving.sights.get(&u.kind).filter(|_| detects(u)) else {
                    continue;
                };
                let ((x, y), r) = (cell(u), i32::from(sight));
                farthest = farthest.max(r);
                let square = (x.div_euclid(BUCKET), y.div_euclid(BUCKET));
                watch.entry(square).or_default().push((x, y, r, u.owner));
            }
            for boat in boats {
                let (x, y) = cell(boat);
                let span =
                    |v: i32| (v - farthest).div_euclid(BUCKET)..=(v + farthest).div_euclid(BUCKET);
                let mut sides = Vec::new();
                for square in span(x).flat_map(|a| span(y).map(move |b| (a, b))) {
                    for &(wx, wy, r, side) in watch.get(&square).into_iter().flatten() {
                        let (dx, dy) = (wx - x, wy - y);
                        if side != boat.owner
                            && dx * dx + dy * dy <= r * r
                            && !sides.contains(&side)
                        {
                            sides.push(side);
                            found.push((boat.id, side));
                        }
                    }
                }
            }
        }
        self.diving.spotted = found.into_iter().collect();
    }

    pub(crate) fn validate_diving(&self) -> Result<(), SaveError> {
        let d = &self.diving;
        require(
            u64::from(d.delay) <= MAX_TICKS
                && d.boats.values().all(|&t| (1..=255 * 255).contains(&t))
                && d.sights.values().all(|&r| r > 0),
            "invalid diving rules",
        )?;
        let inside = self.garrisons.inside.values().flatten();
        require(
            self.units.iter().chain(inside).all(|u| {
                u.dive.is_none_or(|dive| {
                    d.boats.get(&u.kind).is_some_and(|&turn| {
                        let turn = u64::from(turn);
                        dive.up <= self.tick + turn
                            && dive.up <= dive.down
                            && dive.down <= self.tick + turn + u64::from(d.delay) + turn
                    })
                })
            }),
            "invalid dive",
        )
    }
}

#[cfg(test)]
mod tests;
