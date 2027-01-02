//! Transient presentation of damage at the player's own structures.
use super::{Canvas, Rect};
use std::collections::{BTreeMap, VecDeque};
use std::f32::consts::TAU;
use yr_rules::{BaseRadarEventRules, Decimal};
use yr_sim::{Event, Fix, Sim, OWNER_PLAYER};

const MAX_ALERTS: usize = 16;
type Position = (Fix, Fix);

#[derive(Clone, Copy)]
struct Config {
    lifetime: u64,
    visible: u64,
    suppression: i64,
    min_radius: f32,
    shrink: f32,
    rotation: f32,
    color_speed: f32,
    flash_until: u64,
    flash_every: u64,
}

impl Config {
    fn load(rules: &BaseRadarEventRules) -> Option<Self> {
        let lifetime = u64::try_from(rules.duration?).ok()?.min(3600);
        if lifetime == 0 {
            return None;
        }
        let number = |value: Option<Decimal>, default: f32, max: f32| {
            value
                .map_or(default, |v| v.units() as f32 / Decimal::ONE.units() as f32)
                .clamp(0., max)
        };
        Some(Self {
            lifetime,
            visible: rules.visibility.unwrap_or(48).clamp(0, lifetime as i64) as u64,
            suppression: rules.suppression_distance.unwrap_or(4).clamp(0, 127) * 256,
            min_radius: rules.min_radius.unwrap_or(3).clamp(1, 32) as f32,
            shrink: number(rules.speed, 0.5, 32.),
            rotation: number(rules.rotation_speed, 0.025, 1.),
            color_speed: number(rules.color_speed, 0.1, 1.),
            flash_until: rules.combat_flash_time.unwrap_or(15).clamp(0, 3600) as u64,
            flash_every: rules.flash_frame_time.unwrap_or(3).clamp(1, 3600) as u64,
        })
    }

    fn inside_suppression(self, a: Position, b: Position) -> bool {
        let dx = (i64::from(a.0.raw()) - i64::from(b.0.raw())).abs();
        let dy = (i64::from(a.1.raw()) - i64::from(b.1.raw())).abs();
        self.suppression > 0
            && dx <= self.suppression
            && dy <= self.suppression
            && dx * dx + dy * dy <= self.suppression * self.suppression
    }

    fn color(self, age: u64) -> [u8; 4] {
        let (r, g, b) = if age < self.flash_until && (age / self.flash_every) % 2 == 1 {
            (255, 155, 126)
        } else {
            (236, 76, 60)
        };
        let phase = (age as f32 * self.color_speed).fract();
        let brightness = 1.0 - 0.2 * (1.0 - (1.0 - 2.0 * phase).abs());
        [
            (r as f32 * brightness) as u8,
            (g as f32 * brightness) as u8,
            (b as f32 * brightness) as u8,
            255,
        ]
    }
}

struct Notice {
    position: Position,
    tick: u64,
}

impl Notice {
    fn cell(&self) -> (f32, f32) {
        (
            self.position.0.raw() as f32 / 256.,
            self.position.1.raw() as f32 / 256.,
        )
    }
}

#[derive(Default)]
pub(super) struct Alerts {
    config: Option<Config>,
    history: VecDeque<Notice>,
    next: usize,
}

impl Alerts {
    pub(super) fn new(rules: &BaseRadarEventRules) -> Self {
        Self {
            config: Config::load(rules),
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.history.clear();
        self.next = 0;
    }

    pub(super) fn observe(&mut self, sim: &Sim, events: &[Event]) {
        let Some(config) = self.config else { return };
        let tick = sim.tick();
        while self
            .history
            .front()
            .is_some_and(|n| tick.saturating_sub(n.tick) >= config.lifetime)
        {
            self.history.pop_front();
        }
        // The hit records the owner before the building can be removed.
        // A lethal hit also records its position in the same tick.
        let lost: BTreeMap<_, _> = events
            .iter()
            .filter_map(|event| match event {
                Event::FatalHit {
                    target,
                    owner: OWNER_PLAYER,
                    x,
                    y,
                    ..
                } => Some((*target, (*x, *y))),
                _ => None,
            })
            .collect();
        for event in events {
            let Event::Hit {
                target,
                damage,
                building_owner: Some(OWNER_PLAYER),
            } = event
            else {
                continue;
            };
            if *damage <= 0 {
                continue;
            }
            let position = sim
                .buildings()
                .binary_search_by_key(target, |b| b.id)
                .ok()
                .map(|i| sim.buildings()[i].centre())
                .or_else(|| lost.get(target).copied());
            let Some(position) = position else { continue };
            if self
                .history
                .iter()
                .any(|n| config.inside_suppression(n.position, position))
            {
                continue;
            }
            if self.history.len() == MAX_ALERTS {
                self.history.pop_front();
            }
            self.history.push_back(Notice { position, tick });
            self.next = 0;
        }
    }

    pub(super) fn next(&mut self) -> Option<(f32, f32)> {
        let len = self.history.len();
        if len == 0 {
            return None;
        }
        let cell = self.history[len - 1 - self.next % len].cell();
        self.next = (self.next + 1) % len;
        Some(cell)
    }

    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        bounds: Rect,
        tick: u64,
        centre: impl Fn((f32, f32)) -> (i32, i32),
    ) {
        let Some(config) = self.config else { return };
        for notice in &self.history {
            let age = tick.saturating_sub(notice.tick);
            if age >= config.visible {
                continue;
            }
            let (cx, cy) = centre(notice.cell());
            if !bounds.contains((f64::from(cx), f64::from(cy))) {
                continue;
            }
            let radius = config.min_radius + (14. - age as f32 * config.shrink).max(0.);
            let (sin, cos) = ((age as f32 * config.rotation).fract() * TAU).sin_cos();
            let corners = [
                (-radius, -radius),
                (radius, -radius),
                (radius, radius),
                (-radius, radius),
            ]
            .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos));
            let color = config.color(age);
            for (&from, &to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let steps = dx.abs().max(dy.abs()).ceil().max(1.) as u32;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let x = cx + (from.0 + t * dx).round() as i32;
                    let y = cy + (from.1 + t * dy).round() as i32;
                    if bounds.contains((f64::from(x), f64::from(y))) {
                        canvas.pixel(x, y, color);
                    }
                }
            }
        }
    }
}
