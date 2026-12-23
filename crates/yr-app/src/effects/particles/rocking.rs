//! Transient suspension motion. No impulse enters pathfinding or the simulation.
use super::*;
use crate::visibility::Contact;
use yr_sim::terrain::Loco;

pub(super) const MAX_ROCKS: usize = 64;
const SETTLE: u64 = 18;
const MAX_ANGLE: f64 = 64.;
const FREQUENCY: f64 = std::f64::consts::FRAC_PI_6;

fn level(lean: &[i8; 2]) -> bool {
    *lean == [0; 2]
}

fn bounded(v: [f64; 2]) -> [i8; 2] {
    // Rounding each axis can add up to half a diagonal. Do not shorten
    // an already quantised single hit or a saved pose by another step.
    let [x, y] = v.map(f64::round);
    if x.hypot(y) <= MAX_ANGLE + std::f64::consts::FRAC_1_SQRT_2 {
        return [x as i8, y as i8];
    }
    let scale = MAX_ANGLE / v[0].hypot(v[1]);
    v.map(|x| (x * scale).round() as i8)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Rock {
    pub(super) born: u64,
    pub(super) id: u32,
    pub(super) weapon: u64,
    pub(super) tilt: [i8; 2],
    // Single impacts start level and keep their previous save representation.
    #[serde(default, skip_serializing_if = "level")]
    pub(super) lean: [i8; 2],
}

impl Rock {
    /// The sine term starts the swing. The cosine term starts at the
    /// displacement left by an earlier impact.
    fn sample(self, age: f64) -> [i8; 2] {
        let decay = 1. - age / SETTLE as f64;
        if level(&self.lean) {
            let wave = (age * FREQUENCY).sin() * decay * decay;
            return self.tilt.map(|v| (f64::from(v) * wave).round() as i8);
        }
        let (sin, cos) = (age * FREQUENCY).sin_cos();
        bounded(std::array::from_fn(|i| {
            (f64::from(self.tilt[i]) * sin + f64::from(self.lean[i]) * cos) * decay * decay
        }))
    }

    /// Preserve angular velocity when restarting the damping envelope.
    /// Both the old and new envelopes contribute a derivative at contact.
    fn momentum(self, age: f64) -> [f64; 2] {
        let (sin, cos) = (age * FREQUENCY).sin_cos();
        let decay = 1. - age / SETTLE as f64;
        let correction = 2. * decay * (decay - 1.) / (SETTLE as f64 * FREQUENCY);
        std::array::from_fn(|i| {
            let (a, b) = (f64::from(self.tilt[i]), f64::from(self.lean[i]));
            (a * cos - b * sin) * decay * decay + (a * sin + b * cos) * correction
        })
    }

    pub(super) fn visible(self, sight: Sight<'_>) -> bool {
        matches!(sight.contact(self.id), Some(Contact::Unit(u)) if u.loco == Loco::Track)
    }

    pub(super) fn restore(self, sources: &Sources, sight: Sight<'_>) -> Result<bool, String> {
        let tick = sight.sim.tick();
        if self.born == 0
            || self.born > tick
            || self.id == 0
            || self.id >= sight.sim.next_id_peek()
            || (level(&self.tilt) && level(&self.lean))
            || self
                .tilt
                .iter()
                .chain(&self.lean)
                .any(|x| x.unsigned_abs() > MAX_ANGLE as u8)
        {
            return Err(INVALID.into());
        }
        Ok(tick - self.born < SETTLE
            && sources.rockers.contains_key(&self.weapon)
            && matches!(sight.contact(self.id), Some(Contact::Unit(u)) if u.loco==Loco::Track && sources.weights.contains_key(&u.kind)))
    }
}

fn relative(to: Point, from: Point) -> (f64, f64) {
    (
        f64::from(to.0.raw()) - f64::from(from.0.raw()),
        f64::from(to.1.raw()) - f64::from(from.1.raw()),
    )
}

impl Particles {
    pub(crate) fn is_rocking(&self) -> bool {
        !self.rocks.is_empty()
    }

    /// Map-axis rotation in 1/256 radians. Each half cycle takes six ticks.
    pub(crate) fn vehicle_tilt(&self, id: u32, tick: u64, phase: f32) -> [i8; 2] {
        let Some(rock) = self.rocks.get(&id) else {
            return [0; 2];
        };
        let Some(age) = tick.checked_sub(rock.born).filter(|&age| age < SETTLE) else {
            return [0; 2];
        };
        rock.sample(age as f64 + f64::from(phase))
    }

    pub(super) fn update_rocking(&mut self, sources: &Sources, sight: Sight<'_>, events: &[Event]) {
        let tick = sight.sim.tick();
        self.rocks.retain(|_, r| {
            tick.checked_sub(r.born).is_some_and(|a| a < SETTLE) && r.visible(sight)
        });
        // Sum quantised impulses before applying the limit. Opposite
        // blasts cancel regardless of which projectile was processed last.
        let mut hits = BTreeMap::new();
        for (i, event) in events.iter().enumerate() {
            let Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
            } = *event
            else {
                continue;
            };
            let Some(weapon) = origin.weapon else {
                continue;
            };
            let Some(&radius) = sources.rockers.get(&weapon) else {
                continue;
            };
            let centre = (x, y);
            if origin.damage <= 0 || !visible(sight, centre) {
                continue;
            }
            // Prefer the final flight segment even when the launcher has died.
            let incoming = events[..i]
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::ProjectileMoved {
                        from,
                        to,
                        origin: Some(shot),
                    } if *shot == origin
                        && *to == centre
                        && from != to
                        && visible(sight, *from) =>
                    {
                        Some(*from)
                    }
                    _ => None,
                })
                .or_else(|| sight.target_position(origin.shooter));
            for u in sight.sim.units() {
                if u.loco != Loco::Track || u.hp <= 0 {
                    continue;
                }
                let Some(&weight) = sources.weights.get(&u.kind) else {
                    continue;
                };
                let (dx, dy, scale) = if u.id == target {
                    let Some(from) = incoming else { continue };
                    let (dx, dy) = relative(centre, from);
                    (dx, dy, sources.direct)
                } else {
                    let (dx, dy) = relative((u.x, u.y), centre);
                    let distance = dx.hypot(dy);
                    if distance >= radius {
                        continue;
                    }
                    (dx, dy, 1. - distance / radius)
                };
                let length = dx.hypot(dy);
                if length == 0. || !sight.unit(u) {
                    continue;
                }
                let amplitude =
                    (6. * (origin.damage as f64 / weight).sqrt() * scale).min(MAX_ANGLE);
                let tilt = [dx, dy].map(|d| (d * amplitude / length).round() as i8);
                if tilt == [0, 0] {
                    continue;
                }
                let (source, sum) = hits.entry(u.id).or_insert((weapon, [0i64; 2]));
                // Keep a stable source key for restoring a combined response.
                *source = (*source).min(weapon);
                for (total, impulse) in sum.iter_mut().zip(tilt) {
                    *total += i64::from(impulse);
                }
            }
        }

        for (id, (weapon, impulse)) in hits {
            if impulse == [0; 2] {
                continue;
            }
            let mut velocity = impulse.map(|x| x as f64);
            let mut lean = [0; 2];
            if let Some(previous) = self.rocks.get(&id) {
                let age = (tick - previous.born) as f64;
                lean = previous.sample(age);
                for (v, carry) in velocity.iter_mut().zip(previous.momentum(age)) {
                    *v += carry;
                }
            }
            let tilt = bounded(velocity);
            if level(&tilt) && level(&lean) {
                self.rocks.remove(&id);
                continue;
            }
            if self.rocks.len() == MAX_ROCKS && !self.rocks.contains_key(&id) {
                let oldest = *self.rocks.iter().min_by_key(|(_, r)| r.born).unwrap().0;
                self.rocks.remove(&oldest);
            }
            self.rocks.insert(
                id,
                Rock {
                    born: tick,
                    id,
                    weapon,
                    tilt,
                    lean,
                },
            );
        }
    }
}
