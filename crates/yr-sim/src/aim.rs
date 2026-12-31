//! A gun turns towards its target at the rate the rules give and holds its
//! fire until it points there. Hulls and guns share one clock. The choices
//! the rules leave open are in `docs/formats/rules.md`.

/// How far from the target a gun may point and still fire, in 256ths of a
/// turn. See `docs/formats/rules.md` for what a slow gun does with it.
pub(crate) const TOLERANCE: u8 = 4;

/// Heading units in one tick at a rules `ROT`. Zero turns at once.
pub(crate) fn turn_step(rate: u8, measured: bool) -> u8 {
    // The fitted half turn takes 26 ticks at ROT 5. Other rates keep the
    // earlier estimate.
    if measured && rate == 5 {
        rate
    } else {
        ((u16::from(rate) * 4 + 2) / 5).min(128) as u8
    }
}

/// What a gun turns in one tick. Only matches with the measured clock have
/// turning guns, whether or not one of their vehicles has that rate.
pub(crate) fn gun_step(rate: u8) -> u8 {
    turn_step(rate, true)
}

/// Turn once along the shorter arc. An exact half turn goes clockwise.
pub(crate) fn heading_step(from: u8, goal: u8, step: u8) -> u8 {
    let clockwise = goal.wrapping_sub(from);
    if step == 0 {
        goal
    } else if clockwise <= 128 {
        from.wrapping_add(clockwise.min(step))
    } else {
        from.wrapping_sub(from.wrapping_sub(goal).min(step))
    }
}

pub(crate) fn on_target(heading: u8, bearing: u8) -> bool {
    let clockwise = bearing.wrapping_sub(heading);
    clockwise.min(clockwise.wrapping_neg()) <= TOLERANCE
}

mod vehicles;

#[cfg(test)]
mod tests;
