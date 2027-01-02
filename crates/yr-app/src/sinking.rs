//! Heavy ships that are lost go under slowly instead of exploding.
//!
//! The simulation forgets a ship the moment it dies, so its cell is free and
//! nobody can aim at it. What goes down is a picture from the effect history.
use crate::session::Session;
use yr_formats::IniFile;
use yr_sim::Fix;

/// How far a ship goes down each tick and where it is gone, in leptons, as
/// ModEnc gives them.
const PACE: u64 = 5;
const DEPTH: u64 = 400;
pub(crate) const TICKS: u64 = DEPTH / PACE;

/// A lost ship that is going down.
#[derive(Clone, Copy)]
pub struct Wreck {
    pub kind: u16,
    pub owner: u8,
    pub facing: u8,
    /// Where its gun points, if that is not where the hull does.
    pub turret: Option<u8>,
    pub x: Fix,
    pub y: Fix,
    pub born: u64,
}

/// A type that sinks where there is water. The installed rules say that a
/// ship of the weight limit itself is heavy enough.
pub(crate) fn sinks(rules: &IniFile, kind: &str) -> bool {
    // How a tank drives and how a ship sails.
    const MOVES: [&str; 2] = [
        "{4A582741-9839-11d1-B709-00A024DDAFD1}",
        "{2BEA74E1-7CCA-11d3-BE14-00104B62A16C}",
    ];
    let Some(ship) = rules.section(kind) else {
        return false;
    };
    let is = |key| ship.get_bool(key) == Some(true);
    let limit = rules
        .section("General")
        .and_then(|s| s.get_f64("ShipSinkingWeight"));
    is("Naval")
        && !is("Underwater")
        && !is("Organic")
        && ship
            .get("Locomotor")
            .is_some_and(|id| MOVES.iter().any(|m| m.eq_ignore_ascii_case(id)))
        && ship
            .get_f64("Weight")
            .zip(limit)
            .is_some_and(|(weight, limit)| weight >= limit)
}

/// The ships in sight that are going down, with the leptons each has sunk.
pub fn wrecks(session: &Session) -> Vec<(Wreck, u16)> {
    let tick = session.sim.tick();
    session
        .effect_history
        .wrecks(tick)
        .filter(|wreck| session.sight().point(wreck.x, wreck.y))
        .map(|wreck| (wreck, ((tick - wreck.born) * PACE) as u16))
        .collect()
}

#[cfg(test)]
mod tests;
