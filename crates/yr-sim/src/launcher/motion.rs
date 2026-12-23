//! Accelerated horizontal motion after lift. Integers below are millionths
//! of a lepton so a small step on either axis survives until the next tick.
use super::{Fix, Hasher};
use serde::{Deserialize, Serialize};
use yr_rules::Decimal;

const SCALE: i64 = Decimal::ONE.units();

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Motor {
    pub(super) speed: i64,
    pub(super) remainder: [i32; 2],
}

impl Motor {
    pub fn valid(self, rate: i64, limit: Fix, remaining: u16) -> bool {
        let cap = i64::from(limit.raw()) * SCALE;
        rate > 0
            && (0..=cap).contains(&self.speed)
            && (self.speed == cap || self.speed % rate == 0)
            && (remaining == 0 || self.speed == 0)
            && self
                .remainder
                .iter()
                .all(|&n| i64::from(n).abs() < SCALE && (self.speed > 0 || n == 0))
    }

    pub fn hash(self, h: &mut Hasher, kind: u16) {
        h.write_u64(u64::from_be_bytes(*b"MOTOR001"));
        h.write_u64(kind.into());
        h.write_i64(self.speed);
        for n in self.remainder {
            h.write_i64(n.into());
        }
    }

    /// Increase speed once per horizontal tick. Return the exact target
    /// only when this tick can cover the remaining distance.
    pub fn step(&mut self, rate: i64, cap: Fix, from: (Fix, Fix), to: (Fix, Fix)) -> (Fix, Fix) {
        self.speed = (self.speed + rate).min(i64::from(cap.raw()) * SCALE);
        let delta = |a: Fix, b: Fix, r: i32| {
            (i64::from(b.raw()) - i64::from(a.raw())) * SCALE - i64::from(r)
        };
        let dx = delta(from.0, to.0, self.remainder[0]);
        let dy = delta(from.1, to.1, self.remainder[1]);
        // Widen before squaring coordinates or multiplying by the speed.
        let square = |v: i64| i128::from(v) * i128::from(v);
        let d2 = square(dx) + square(dy);
        if d2 <= square(self.speed) {
            return to;
        }
        let floor = d2.isqrt();
        let distance = floor + i128::from(floor * floor < d2);
        let axis = |start: Fix, d: i64, r: &mut i32| {
            let step = (i128::from(d) * i128::from(self.speed) / distance) as i64;
            let total = step + i64::from(*r);
            *r = (total % SCALE) as i32;
            start + Fix::from_raw((total / SCALE) as i32)
        };
        (
            axis(from.0, dx, &mut self.remainder[0]),
            axis(from.1, dy, &mut self.remainder[1]),
        )
    }
}
