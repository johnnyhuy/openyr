//! Retail random streams and constant-speed steps.
//!
//! The retail `gamemd.exe` next to a normal install (4,813,072 bytes, image
//! base `0x400000`) builds two Random2 objects from one 32-bit seed. The
//! constructor is at `0x65c6d0`. One copy is stored on the scenario at
//! `+0x218` and the other at global `0x886b88` (both filled from
//! `0x52fe17`). A draw is `0x65c780`; a closed range is `0x65c7e0`.
//!
//! Each object holds a 250-word table. The table is filled by the mixer at
//! `0x65c8b0`, whose two 20-word tables are the bytes at `0x839644` and
//! `0x839694`. Those words are the same constants Westwood shipped in the
//! GPL Generals `WWLib` mixer. The older 15-bit generator at `0x65c640` has
//! no direct calls in this executable. A byte mixer calls `0x65c8b0` for
//! buffers and is not one of the two gameplay streams.
//!
//! Scatter headings at `0x49f420` still go through x87 sine and cosine.
//! This module does not emulate that unit. Straight movement divides by the
//! Euclidean length so a diagonal step is no longer a full step on both
//! axes. The retail lepton-distance routine is not pinned yet.

use crate::hash::Hasher;
use crate::Fix;
use serde::de::{Deserializer, Error as DeError};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

const TABLE_LEN: i32 = 250;
const INDEX2_START: i32 = 103;

const MIX1: [i32; 20] = [
    0xbaa9_6887u32 as i32,
    0x1e17_d32c,
    0x03bc_dc3c,
    0x0f33_d1b2,
    0x76a6_491d,
    0xc570_d85du32 as i32,
    0xe382_b1e3u32 as i32,
    0x78db_4362,
    0x7439_a9d4,
    0x9cea_8ac5u32 as i32,
    0x8953_7c5cu32 as i32,
    0x2588_f55d,
    0x415b_5e1d,
    0x216e_3d95,
    0x85c6_62e7u32 as i32,
    0x5e8a_b368,
    0x3ea5_cc8c,
    0xd26a_0f74u32 as i32,
    0xf3a9_222bu32 as i32,
    0x48aa_d7e4,
];

const MIX2: [i32; 20] = [
    0x4b0f_3b58,
    0xe874_f0c3u32 as i32,
    0x6955_c5a6,
    0x55a7_ca46,
    0x4d9a_9d86,
    0xfe28_a195u32 as i32,
    0xb1ca_7865u32 as i32,
    0x6b23_5751,
    0x9a99_7a61u32 as i32,
    0xaa6e_95c8u32 as i32,
    0xaaa9_8ee1u32 as i32,
    0x5af9_154c,
    0xfc8e_2263u32 as i32,
    0x390f_5e8c,
    0x58ff_d802,
    0xac0a_5ebau32 as i32,
    0xac48_74f6u32 as i32,
    0xa9df_0913u32 as i32,
    0x86be_4c74u32 as i32,
    0xed2c_123bu32 as i32,
];

/// One retail Random2 object: a flag byte, two indices and 250 words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Random2 {
    blocked: u8,
    index1: i32,
    index2: i32,
    #[serde(
        serialize_with = "serialize_table",
        deserialize_with = "deserialize_table"
    )]
    table: [i32; 250],
}

fn serialize_table<S: Serializer>(table: &[i32; 250], serializer: S) -> Result<S::Ok, S::Error> {
    table.as_slice().serialize(serializer)
}

fn deserialize_table<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[i32; 250], D::Error> {
    let words = Vec::<i32>::deserialize(deserializer)?;
    words
        .try_into()
        .map_err(|words: Vec<i32>| DeError::invalid_length(words.len(), &"250 random words"))
}

impl Random2 {
    pub(crate) fn from_seed(seed: u32) -> Random2 {
        let seed = seed as i32;
        let mut table = [0; 250];
        for (index, slot) in table.iter_mut().enumerate() {
            *slot = mix(seed, index as i32);
        }
        Random2 {
            blocked: 0,
            index1: 0,
            index2: INDEX2_START,
            table,
        }
    }

    /// Next word. A blocked object returns 0 and does not advance.
    pub(crate) fn draw(&mut self) -> i32 {
        if self.blocked != 0 {
            return 0;
        }
        if !index_in_range(self.index1) || !index_in_range(self.index2) {
            return 0;
        }
        let first = self.index1 as usize;
        let second = self.index2 as usize;
        let value = self.table[first] ^ self.table[second];
        self.table[first] = value;
        self.index1 = wrap_index(self.index1);
        self.index2 = wrap_index(self.index2);
        value
    }

    /// Inclusive range. Equal bounds do not draw. The mask is the one at
    /// `0x65c7e0`: one bit past the highest set bit of the span, then reject.
    /// Scatter and damage rolls will call this. The tests cover it until then.
    #[allow(dead_code)]
    pub(crate) fn inclusive(&mut self, mut min: i32, mut max: i32) -> i32 {
        if min == max {
            return min;
        }
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        let span = max.wrapping_sub(min);
        let mask = low_mask(span);
        loop {
            let value = self.draw() & mask;
            if value <= span {
                return value.wrapping_add(min);
            }
        }
    }

    fn write_hash(&self, hasher: &mut Hasher) {
        hasher.write_u64(u64::from(self.blocked));
        hasher.write_i64(i64::from(self.index1));
        hasher.write_i64(i64::from(self.index2));
        for word in self.table {
            hasher.write_i64(i64::from(word));
        }
    }
}

/// The two gameplay streams start from the same seed and diverge as drawn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Random2Pair {
    scenario: Random2,
    global: Random2,
}

/// The serialized RNG shape also selects the match's movement rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Streams {
    Current(Box<Random2Pair>),
    Legacy(crate::Rng),
}

impl Streams {
    pub(crate) fn from_seed(seed: u64) -> Streams {
        let seed = seed as u32;
        Self::Current(Box::new(Random2Pair {
            scenario: Random2::from_seed(seed),
            global: Random2::from_seed(seed),
        }))
    }

    pub(crate) fn is_legacy(&self) -> bool {
        matches!(self, Self::Legacy(_))
    }

    pub(crate) fn draw_scenario(&mut self) -> u64 {
        match self {
            Self::Current(pair) => pair.scenario.draw() as u32 as u64,
            Self::Legacy(rng) => rng.next_u64(),
        }
    }

    pub(crate) fn write_hash(&self, hasher: &mut Hasher) {
        match self {
            Self::Current(pair) => {
                pair.scenario.write_hash(hasher);
                pair.global.write_hash(hasher);
            }
            Self::Legacy(rng) => hasher.write_u64(rng.state()),
        }
    }

    pub(crate) fn indices_in_range(&self) -> bool {
        match self {
            Self::Current(pair) => {
                index_in_range(pair.scenario.index1)
                    && index_in_range(pair.scenario.index2)
                    && index_in_range(pair.global.index1)
                    && index_in_range(pair.global.index2)
            }
            Self::Legacy(_) => true,
        }
    }
}

/// Old OpenYR saves use a full speed budget on each axis.
pub(crate) fn legacy_approach(x: Fix, y: Fix, tx: Fix, ty: Fix, speed: Fix) -> (Fix, Fix) {
    (
        x + (tx - x).clamp(-speed, speed),
        y + (ty - y).clamp(-speed, speed),
    )
}

/// Direction quantization used by the earlier OpenYR movement rules.
pub(crate) fn legacy_facing(dx: Fix, dy: Fix) -> u8 {
    match (dx.raw().signum(), dy.raw().signum()) {
        (0, -1) => 0,
        (1, -1) => 32,
        (1, 0) => 64,
        (1, 1) => 96,
        (0, 1) => 128,
        (-1, 1) => 160,
        (-1, 0) => 192,
        (-1, -1) => 224,
        _ => 128,
    }
}

/// Move at most `speed` leptons toward `(tx, ty)`.
///
/// Arrival snaps to the target, so a cardinal run still lands on exact
/// leptons. The length used for the scale is the ceiling of the integer
/// square root, which keeps the step from running long when the floor root
/// underestimates. A step that would truncate to nothing still moves one
/// lepton on the longer axis when speed is at least one.
pub(crate) fn approach(x: Fix, y: Fix, tx: Fix, ty: Fix, speed: Fix) -> (Fix, Fix) {
    let dx = i64::from(tx.raw()) - i64::from(x.raw());
    let dy = i64::from(ty.raw()) - i64::from(y.raw());
    let step = i64::from(speed.raw().max(0));
    let dist2 = dx * dx + dy * dy;
    if dist2 <= step * step {
        return (tx, ty);
    }
    let floor = (dist2 as u64).isqrt();
    let dist = if floor * floor < dist2 as u64 {
        floor + 1
    } else {
        floor
    }
    .max(1) as i64;
    let mut sx = dx * step / dist;
    let mut sy = dy * step / dist;
    if step > 0 && sx == 0 && sy == 0 {
        if dx.abs() >= dy.abs() {
            sx = dx.signum();
        } else {
            sy = dy.signum();
        }
    }
    (
        Fix::from_raw(saturate_i32(i64::from(x.raw()) + sx)),
        Fix::from_raw(saturate_i32(i64::from(y.raw()) + sy)),
    )
}

/// Facing in 256ths. Zero is cell -y and the circle runs clockwise.
/// The eight compass points stay on the old 32-unit marks.
pub(crate) fn facing(dx: i32, dy: i32) -> u8 {
    if dx == 0 && dy == 0 {
        return 0;
    }
    let ax = dx.unsigned_abs();
    let ay = dy.unsigned_abs();
    let span = ax + ay;
    let share = |part: u32| ((part * 64) / span) as u8;
    if dx >= 0 && dy <= 0 {
        share(ax)
    } else if dx >= 0 {
        64 + share(ay)
    } else if dy >= 0 {
        128 + share(ax)
    } else {
        192u8.wrapping_add(share(ay))
    }
}

fn mix(seed: i32, index: i32) -> i32 {
    let mut loword = seed;
    let mut hiword = index;
    for round in 0..4 {
        let hihold = hiword;
        let bits = (hihold as u32) ^ (MIX1[round] as u32);
        let low = (bits & 0xffff) as i32;
        let high = (bits as i32) >> 16;
        let square_low = low.wrapping_mul(low);
        let square_high = high.wrapping_mul(high);
        let cross = low.wrapping_mul(high);
        let mixed = (!square_high).wrapping_add(square_low);
        let rotated = ((mixed >> 16) as u32) | mixed.wrapping_shl(16) as u32;
        let mixed = (rotated ^ (MIX2[round] as u32)).wrapping_add(cross as u32);
        hiword = (loword as u32 ^ mixed) as i32;
        loword = hihold;
    }
    hiword
}

fn index_in_range(index: i32) -> bool {
    (0..TABLE_LEN).contains(&index)
}

fn wrap_index(index: i32) -> i32 {
    if index + 1 >= TABLE_LEN {
        0
    } else {
        index + 1
    }
}

#[allow(dead_code)]
fn low_mask(span: i32) -> i32 {
    let mut bits = 31i32;
    if span >= 0 {
        while bits > 0 {
            bits -= 1;
            if span & (1i32 << bits) != 0 {
                break;
            }
        }
    }
    bits += 1;
    !(-1i32).wrapping_shl(bits as u32)
}

fn saturate_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_draws_match_the_retail_mixer() {
        let mut scenario = Random2::from_seed(1);
        let draws = std::array::from_fn(|_| scenario.draw());
        assert_eq!(
            draws,
            [
                2_025_287_381,
                660_436_142,
                -630_998_735,
                -1_393_837_358,
                -415_083_311,
            ]
        );
        assert_eq!(Random2::from_seed(42).draw(), 398_029_982);
        assert_eq!(Random2::from_seed(0).draw(), 1_229_352_179);
    }

    #[test]
    fn ranged_draws_reject_above_the_span_and_equal_bounds_do_not_advance() {
        let mut scenario = Random2::from_seed(1);
        let draws = std::array::from_fn(|_| scenario.inclusive(0, 9));
        assert_eq!(draws, [5, 1, 2, 1, 8, 5, 1, 9]);
        let mut held = Random2::from_seed(1);
        assert_eq!(held.inclusive(4, 4), 4);
        assert_eq!(held.index1, 0);
        assert_eq!(held.index2, INDEX2_START);
    }

    #[test]
    fn blocked_object_returns_zero_without_advancing() {
        let mut scenario = Random2::from_seed(1);
        scenario.blocked = 1;
        assert_eq!(scenario.draw(), 0);
        assert_eq!(scenario.index1, 0);
    }

    #[test]
    fn the_two_streams_start_equal_and_diverge_on_one_draw() {
        let mut streams = Streams::from_seed(42);
        let Streams::Current(pair) = &streams else {
            unreachable!()
        };
        assert_eq!(pair.scenario, pair.global);
        streams.draw_scenario();
        let Streams::Current(pair) = streams else {
            unreachable!()
        };
        assert_ne!(pair.scenario, pair.global);
    }

    #[test]
    fn compass_points_stay_on_32_unit_marks_and_a_shallow_slope_does_not() {
        assert_eq!(facing(0, -5), 0);
        assert_eq!(facing(3, -3), 32);
        assert_eq!(facing(4, 0), 64);
        assert_eq!(facing(2, 2), 96);
        assert_eq!(facing(0, 7), 128);
        assert_eq!(facing(-1, 1), 160);
        assert_eq!(facing(-9, 0), 192);
        assert_eq!(facing(-1, -1), 224);
        assert_eq!(facing(2, -1), 42);
    }

    #[test]
    fn diagonal_step_keeps_the_speed_budget_and_cardinal_steps_stay_exact() {
        let speed = Fix::from_raw(160);
        let (x, y) = approach(Fix::ZERO, Fix::ZERO, Fix::from_raw(1000), Fix::ZERO, speed);
        assert_eq!((x.raw(), y.raw()), (160, 0));
        let (x, y) = approach(
            Fix::ZERO,
            Fix::ZERO,
            Fix::from_raw(1000),
            Fix::from_raw(1000),
            speed,
        );
        assert_eq!(x.raw(), y.raw());
        let travelled =
            i64::from(x.raw()) * i64::from(x.raw()) + i64::from(y.raw()) * i64::from(y.raw());
        assert!(travelled <= 160 * 160, "{travelled}");
        assert!(travelled > 140 * 140, "{travelled}");
        let (x, y) = approach(
            Fix::from_raw(90),
            Fix::ZERO,
            Fix::from_raw(100),
            Fix::ZERO,
            speed,
        );
        assert_eq!((x.raw(), y.raw()), (100, 0));
    }
}
