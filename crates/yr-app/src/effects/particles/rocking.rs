//! Transient suspension motion. No impulse enters pathfinding or the simulation.
use super::*;
use crate::visibility::Contact;
use yr_rules::{Decimal, TechnoType, WeaponType};
use yr_sim::terrain::Loco;

#[derive(Clone, Copy, Default)]
pub(super) struct Blast {
    radius: f64,
    edge: f64,
}

impl Blast {
    pub(super) fn load(
        weapon: &WeaponType,
        ini: &IniFile,
        rules: &Rules,
        elite: bool,
    ) -> Option<Self> {
        let name = weapon.impact_warhead_for(elite)?;
        if ini.section(name)?.get_bool("Rocker") != Some(true) {
            return None;
        }
        let wh = rules.warheads.get(name)?;
        let number = |d: Decimal| d.units() as f64 / Decimal::ONE.units() as f64;
        Some(Self {
            radius: number(wh.cell_spread.unwrap_or_default()).clamp(0., 256.) * 256.,
            edge: number(wh.percent_at_max.unwrap_or_default()).clamp(0., 1.),
        })
    }

    fn scale(self, distance: f64) -> Option<f64> {
        if self.radius <= 0. || distance > self.radius {
            return None;
        }
        Some(1. - (1. - self.edge) * (distance / self.radius))
    }
}

// A named payload on its own does not establish a ground explosion.
// Keep the damage scale local to this object's destruction.
pub(super) fn destruction(t: &TechnoType, ini: &IniFile, rules: &Rules) -> Option<(u64, i64)> {
    let name = t.death_weapon.as_deref()?;
    let section = ini.section(&t.id)?;
    if section.get_bool("Explodes") != Some(true) {
        return None;
    }
    let multiplier = match section.get("DeathWeaponDamageModifier") {
        Some(value) => Decimal::parse(value)?,
        None => Decimal::ONE,
    };
    let weapon = rules.weapons.get(name)?;
    let damage = weapon.damage.filter(|&v| v > 0)?;
    let scaled = multiplier.mul_int(damage);
    (scaled > 0).then(|| (weapon.source_id(), scaled))
}

pub(super) const MAX_ROCKS: usize = 64;
const SETTLE: u64 = 18;
const MAX_ANGLE: f64 = 64.;
pub(crate) const MAX_POSE_TILT: f64 = i8::MAX as f64;
const FREQUENCY: f64 = std::f64::consts::FRAC_PI_6;

pub(in crate::effects) fn valid_tilt(tilt: [i8; 2]) -> bool {
    tilt.into_iter()
        .all(|x| x.unsigned_abs() <= MAX_ANGLE as u8)
}

/// Saved firing poses carry the combined ground slope and blast rocking tilt.
pub(in crate::effects) fn valid_pose_tilt(tilt: [i8; 2]) -> bool {
    tilt.into_iter()
        .all(|x| x.unsigned_abs() <= MAX_POSE_TILT as u8)
        && f64::from(tilt[0]).hypot(f64::from(tilt[1]))
            <= MAX_POSE_TILT + std::f64::consts::FRAC_1_SQRT_2
}

pub(crate) fn combine_tilt(slope: [i8; 2], rock: [i8; 2]) -> [i8; 2] {
    if slope == [0; 2] {
        return rock;
    }
    if rock == [0; 2] {
        return slope;
    }
    let sum = [
        f64::from(slope[0]) + f64::from(rock[0]),
        f64::from(slope[1]) + f64::from(rock[1]),
    ];
    let len = sum[0].hypot(sum[1]);
    if len <= MAX_POSE_TILT {
        return [sum[0] as i8, sum[1] as i8];
    }
    let scale = MAX_POSE_TILT / len;
    sum.map(|x| (x * scale).round() as i8)
}

pub(in crate::effects) fn level(lean: &[i8; 2]) -> bool {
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
        matches!(sight.contact(self.id), Some(Contact::Unit(u)) if rides(u.loco))
    }

    pub(super) fn restore(self, sources: &Sources, sight: Sight<'_>) -> Result<bool, String> {
        let tick = sight.sim.tick();
        if self.born == 0
            || self.born > tick
            || self.id == 0
            || self.id >= sight.sim.next_id_peek()
            || (level(&self.tilt) && level(&self.lean))
            || !valid_tilt(self.tilt)
            || !valid_tilt(self.lean)
        {
            return Err(INVALID.into());
        }
        Ok(tick - self.born < SETTLE
            && sources.rockers.contains_key(&self.weapon)
            && matches!(sight.contact(self.id), Some(Contact::Unit(u)) if rides(u.loco) && sources.weights.contains_key(&u.kind)))
    }
}

/// Vehicles and ships rock. Soldiers and whatever flies do not.
fn rides(loco: Loco) -> bool {
    matches!(loco, Loco::Track | Loco::Hover | Loco::Ship)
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
        for event in events {
            let (target, centre, weapon, damage, approach) = match *event {
                Event::Impact {
                    target,
                    x,
                    y,
                    origin: Some(origin),
                    flight_from,
                } => {
                    let Some(weapon) = origin.weapon else {
                        continue;
                    };
                    (
                        target,
                        (x, y),
                        weapon,
                        origin.damage,
                        Some((origin.shooter, flight_from)),
                    )
                }
                // FatalHit identifies the dying object once, even when
                // several shots arrive together. Selling and removal skip it.
                Event::FatalHit {
                    target, kind, x, y, ..
                } => {
                    let Some(&(weapon, damage)) = sources.destruction.get(&kind) else {
                        continue;
                    };
                    (target, (x, y), weapon, damage, None)
                }
                _ => continue,
            };
            let Some(&blast) = sources.rockers.get(&weapon) else {
                continue;
            };
            if damage <= 0 || !visible(sight, centre) {
                continue;
            }
            // Never substitute the shooter's position for a hidden approach.
            let incoming = approach.and_then(|(shooter, from)| match from {
                Some(p) if p != centre => visible(sight, p).then_some(p),
                _ => sight.target_position(shooter),
            });
            for u in sight.sim.units() {
                if !rides(u.loco) || u.hp <= 0 {
                    continue;
                }
                let Some(&weight) = sources.weights.get(&u.kind) else {
                    continue;
                };
                let direct = u.id == target;
                let (dx, dy) = if direct {
                    let Some(from) = incoming else { continue };
                    relative(centre, from)
                } else {
                    relative((u.x, u.y), centre)
                };
                let length = dx.hypot(dy);
                let scale = if direct {
                    sources.direct
                } else {
                    let Some(scale) = blast.scale(length) else {
                        continue;
                    };
                    scale
                };
                if length == 0. || !sight.unit(u) {
                    continue;
                }
                let amplitude = (6. * (damage as f64 / weight).sqrt() * scale).min(MAX_ANGLE);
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
