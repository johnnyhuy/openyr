//! Retail animation frame delay.
//!
//! `gamemd.exe` loads an animation `Rate` at `0x427f86`. A positive value
//! is stored as `900 / Rate` logic ticks between frames. The constructor
//! at `0x42756f` leaves that delay at 1 when the key is absent, which is
//! the same as `Rate=900`. A result of 0, from a Rate above 900, advances
//! one frame every logic tick.
//!
//! The previous clock used `ticks * Rate / 225`. That treated 900 as a
//! 60 Hz quantity and then sampled it at 15 Hz, so every positive Rate
//! played four times too fast.

/// Ticks between frames. Zero means one frame per logic tick.
pub fn frame_delay(rate: u64) -> u64 {
    900_u64.checked_div(rate).unwrap_or(0)
}

/// Source-frame offset after `ticks` logic ticks at this `Rate`.
pub fn frame_phase(ticks: u64, rate: u64) -> u64 {
    ticks.checked_div(frame_delay(rate)).unwrap_or(ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_rate_is_the_retail_tick_delay() {
        assert_eq!(frame_delay(200), 4);
        assert_eq!(frame_delay(220), 4);
        assert_eq!(frame_delay(300), 3);
        assert_eq!(frame_delay(400), 2);
        assert_eq!(frame_delay(450), 2);
        assert_eq!(frame_delay(500), 1);
        assert_eq!(frame_delay(900), 1);
        assert_eq!(frame_phase(0, 200), 0);
        assert_eq!(frame_phase(3, 200), 0);
        assert_eq!(frame_phase(4, 200), 1);
        assert_eq!(frame_phase(7, 450), 3);
        assert_eq!(frame_phase(5, 1000), 5);
        assert_eq!(frame_phase(5, 0), 5);
    }
}
