//! The marks that attacks and good news leave on the radar (#1922). Nothing
//! here goes into the match or its saves.

use super::{Canvas, Rect, INTERIOR};
use std::collections::{BTreeMap, VecDeque};
use yr_rules::{RadarEventKind as Kind, RadarEvents};
use yr_sim::{Event, Fix, Role, Sim, OWNER_PLAYER};

/// How many marks the Space key goes through.
const KEPT: usize = 8;
/// A mark never fades further than this share of its colour.
const DIMMEST: f32 = 0.5;
const TURN: f32 = std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mark {
    pub(super) kind: Kind,
    /// In cells.
    pub(super) at: (f32, f32),
    pub(super) since: u64,
}

/// The corners of a rectangle and its color.
pub(super) type Shape = ([(f32, f32); 4], [u8; 4]);

#[derive(Default)]
pub(super) struct Marks {
    rules: RadarEvents,
    /// The newest comes first.
    recent: VecDeque<Mark>,
    /// Attacked objects and the tick at which each began to flash.
    flashing: BTreeMap<u32, u64>,
    /// How many of `recent` the camera has been to since the last new one.
    visited: usize,
    tick: Option<u64>,
}

fn cells((x, y): (Fix, Fix)) -> (f32, f32) {
    (x.raw() as f32 / 256.0, y.raw() as f32 / 256.0)
}

/// Whose the target of a hit is or was, where, and what an attack on it is.
fn struck(sim: &Sim, events: &[Event], id: u32, building: bool) -> Option<(u8, (Fix, Fix), Kind)> {
    if building {
        let b = (sim.buildings().iter()).find(|b| b.id == id);
        if let Some(b) = b {
            return Some((b.owner, b.centre(), Kind::Base));
        }
    } else if let Some(u) = (sim.units().iter()).find(|u| u.id == id) {
        let miner = u.role == Role::Harvester;
        let kind = if miner { Kind::Harvester } else { Kind::Combat };
        return Some((u.owner, (u.x, u.y), kind));
    }
    events.iter().find_map(|e| match *e {
        Event::FatalHit {
            target,
            owner,
            x,
            y,
            ..
        } if target == id => {
            let kind = if building { Kind::Base } else { Kind::Combat };
            Some((owner, (x, y), kind))
        }
        _ => None,
    })
}

impl Marks {
    pub(super) fn new(rules: &RadarEvents) -> Self {
        Self {
            rules: rules.clone(),
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::new(&self.rules);
    }

    /// Read what happened in the tick that has just ended. They are the
    /// moments at which the announcer speaks of an attack, a new unit, a
    /// captured building and a repaired vehicle.
    pub(super) fn update(&mut self, sim: &Sim, events: &[Event]) {
        let tick = sim.tick();
        if self.tick.is_some_and(|before| before + 1 != tick) {
            self.clear();
        }
        self.tick = Some(tick);
        let flash = self.flash_time();
        self.flashing.retain(|_, since| tick < *since + flash);
        let rules = &self.rules;
        let lasts = |m: &Mark| tick < m.since + Self::number(&rules.lasts, m.kind);
        self.visited = (self.recent.iter().take(self.visited))
            .filter(|m| lasts(m))
            .count();
        self.recent.retain(lasts);
        for event in events {
            match *event {
                Event::Hit {
                    target,
                    damage,
                    building_owner,
                } if damage > 0 && building_owner.is_none_or(|owner| owner == OWNER_PLAYER) => {
                    let building = building_owner.is_some();
                    // A hit that takes a building away leaves no owner behind.
                    let Some((owner, at, kind)) = struck(sim, events, target, building) else {
                        continue;
                    };
                    if building || owner == OWNER_PLAYER {
                        self.flashing.entry(target).or_insert(tick);
                        self.add(kind, cells(at), tick);
                    }
                }
                Event::Produced { id, .. } | Event::UnitRepaired { id, .. } => {
                    let own = (sim.units().iter()).find(|u| u.id == id && u.owner == OWNER_PLAYER);
                    if let Some(u) = own {
                        self.add(Kind::Noncombat, cells((u.x, u.y)), tick);
                    }
                }
                Event::BuildingCaptured { id, .. } => {
                    if let Some(b) = sim.buildings().iter().find(|b| b.id == id) {
                        self.add(Kind::Noncombat, cells(b.centre()), tick);
                    }
                }
                _ => {}
            }
        }
    }

    fn number(list: &[i64], kind: Kind) -> u64 {
        (list.get(kind as usize)).map_or(0, |&n| n.max(0) as u64)
    }

    /// A mark close to one of its own kind is left out, and so is one of a
    /// kind that the rules give no time.
    fn add(&mut self, kind: Kind, at: (f32, f32), tick: u64) {
        if Self::number(&self.rules.lasts, kind) == 0 {
            return;
        }
        let room = Self::number(&self.rules.suppression, kind) as f32;
        let crowded = self
            .recent
            .iter()
            .any(|old| old.kind == kind && (old.at.0 - at.0).hypot(old.at.1 - at.1) <= room);
        if crowded {
            return;
        }
        let since = tick;
        self.recent.push_front(Mark { kind, at, since });
        self.recent.truncate(KEPT);
        self.visited = 0;
    }

    /// Where Space takes the camera: to the newest mark that still lasts, then
    /// to the one before it, and from the oldest back to the newest.
    pub(super) fn next(&mut self) -> Option<(f32, f32)> {
        let seen = self.visited.checked_rem(self.recent.len())?;
        self.visited = seen + 1;
        Some(self.recent[seen].at)
    }

    fn flash_time(&self) -> u64 {
        self.rules.combat_flash.map_or(0, |n| n.max(0) as u64)
    }

    /// An attacked object changes between its own colour and that of an
    /// attack.
    pub(super) fn flash(&self, id: u32) -> Option<[u8; 4]> {
        let age = self.tick? - self.flashing.get(&id)?;
        let frame = self.rules.flash_frame.map_or(1, |n| n.max(1) as u64);
        (age < self.flash_time() && (age / frame).is_multiple_of(2))
            .then(|| color(Kind::Combat, 1.0))
    }

    /// Corners of each rectangle that still shows, and its colour. It closes
    /// in from the size of the whole radar while it turns.
    pub(super) fn shapes(&self, place: impl Fn((f32, f32)) -> (i32, i32)) -> Vec<Shape> {
        let Some(tick) = self.tick else {
            return Vec::new();
        };
        let number = |n: Option<yr_rules::Decimal>| {
            let one = yr_rules::Decimal::ONE.units() as f32;
            n.map_or(0.0, |n| (n.units() as f32 / one).max(0.0))
        };
        let widest = INTERIOR.2.max(INTERIOR.3) as f32 / 2.0;
        let least = number(self.rules.min_radius).min(widest);
        (self.recent.iter().rev())
            .filter(|m| tick < m.since + Self::number(&self.rules.visible, m.kind))
            .map(|m| {
                let age = (tick - m.since) as f32;
                let radius = (widest - age * number(self.rules.speed)).max(least);
                let angle = (age * number(self.rules.rotation)) % TURN;
                let (x, y) = place(m.at);
                let corners = [1.0, 3.0, 5.0, 7.0].map(|eighth: f32| {
                    let (sin, cos) = (angle + eighth * TURN / 8.0).sin_cos();
                    (x as f32 + radius * cos, y as f32 + radius * sin)
                });
                // The brightness goes down and up again in two steps of one.
                let phase = (age * number(self.rules.color)) % 2.0;
                let light = 1.0 - (1.0 - DIMMEST) * phase.min(2.0 - phase);
                (corners, color(m.kind, light))
            })
            .collect()
    }
}

/// Attacks are red, news is yellow and what a sensor finds is blue.
fn color(kind: Kind, light: f32) -> [u8; 4] {
    let level = (255.0 * light) as u8;
    match kind {
        Kind::Combat | Kind::Base | Kind::Harvester => [level, 0, 0, 255],
        Kind::Noncombat | Kind::DropZone => [level, level, 0, 255],
        Kind::Sensed => [0, 0, level, 255],
    }
}

/// A line that stays inside `area`.
pub(super) fn line(
    canvas: &mut Canvas<'_>,
    area: Rect,
    from: (f32, f32),
    to: (f32, f32),
    color: [u8; 4],
) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    for step in 0..=steps {
        let share = step as f32 / steps as f32;
        let (x, y) = (from.0 + dx * share, from.1 + dy * share);
        if area.contains((f64::from(x), f64::from(y))) {
            canvas.pixel(x as i32, y as i32, color);
        }
    }
}

#[cfg(test)]
mod tests;
