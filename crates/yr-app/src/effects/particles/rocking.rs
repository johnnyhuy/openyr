//! Transient suspension motion. No impulse enters pathfinding or the simulation.
use super::*;
use crate::visibility::Contact;
use yr_sim::terrain::Loco;

pub(super) const MAX_ROCKS: usize = 64;
const SETTLE: u64 = 18;
const MAX_ANGLE: f64 = 64.;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Rock {
    pub(super) born: u64,
    pub(super) id: u32,
    pub(super) weapon: u64,
    pub(super) tilt: [i8; 2],
}

impl Rock {
    pub(super) fn visible(self, sight: Sight<'_>) -> bool {
        matches!(sight.contact(self.id), Some(Contact::Unit(u)) if u.loco == Loco::Track)
    }

    pub(super) fn restore(self, sources: &Sources, sight: Sight<'_>) -> Result<bool, String> {
        let tick = sight.sim.tick();
        if self.born == 0
            || self.born > tick
            || self.id == 0
            || self.id >= sight.sim.next_id_peek()
            || self.tilt == [0, 0]
            || self.tilt.iter().any(|x| x.unsigned_abs() > MAX_ANGLE as u8)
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
        let age = age as f64 + f64::from(phase);
        let decay = 1. - age / SETTLE as f64;
        let wave = (age * std::f64::consts::FRAC_PI_6).sin() * decay * decay;
        rock.tilt.map(|v| (f64::from(v) * wave).round() as i8)
    }

    pub(super) fn update_rocking(&mut self, sources: &Sources, sight: Sight<'_>, events: &[Event]) {
        let tick = sight.sim.tick();
        self.rocks.retain(|_, r| {
            tick.checked_sub(r.born).is_some_and(|a| a < SETTLE) && r.visible(sight)
        });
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
                if self.rocks.len() == MAX_ROCKS && !self.rocks.contains_key(&u.id) {
                    let oldest = *self.rocks.iter().min_by_key(|(_, r)| r.born).unwrap().0;
                    self.rocks.remove(&oldest);
                }
                self.rocks.insert(
                    u.id,
                    Rock {
                        born: tick,
                        id: u.id,
                        weapon,
                        tilt,
                    },
                );
            }
        }
    }
}
