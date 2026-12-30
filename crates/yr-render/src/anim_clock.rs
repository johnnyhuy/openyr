//! Per-frame delay shared by ARTMD animations.

use std::num::NonZeroU64;

pub(crate) fn frame_delay(rate: Option<&str>) -> Option<NonZeroU64> {
    let Some(rate) = rate else {
        return Some(NonZeroU64::MIN);
    };
    let delay = 900u64.checked_div(rate.parse().ok()?)?;
    NonZeroU64::new(delay.max(1))
}
