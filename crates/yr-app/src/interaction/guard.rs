//! Ctrl+Alt and a click: guard the place, unit or building under the pointer.
use super::{building_at, Action, PointerHit, UnitPositions};
use crate::{cursor::Kind, session::Session, visibility::Contact};
use std::collections::BTreeSet;
use yr_sim::{Command, Fix, GuardPost, OWNER_PLAYER};

/// Something of an enemy or of nobody is no more than the place it stands on.
pub fn guard_at<'a>(
    session: &Session,
    frame: impl Into<UnitPositions<'a>>,
    selected: &BTreeSet<u32>,
    hit: impl Into<PointerHit>,
) -> Action {
    let (frame, hit) = (frame.into(), hit.into());
    let (sight, sim) = (session.sight(), &session.sim);
    let guards: Vec<_> = (sim.units().iter())
        .filter(|u| u.owner == OWNER_PLAYER && selected.contains(&u.id))
        .collect();
    if guards.is_empty() {
        return Action::new(Kind::Pointer);
    }
    let body = match hit.unit.and_then(|id| sight.contact(id)) {
        Some(Contact::Unit(u)) => Some(u),
        _ => None,
    };
    let point = body.and_then(|u| frame.get(u)).unwrap_or(hit.ground);
    let mut action = Action::new(Kind::Blocked);
    let cell = (u16::try_from(point.0.floor() as i32).ok())
        .zip(u16::try_from(point.1.floor() as i32).ok())
        .filter(|&(x, y)| sim.terrain().is_some_and(|g| g.cell(x, y).is_some()));
    let Some(cell) = cell else {
        return action;
    };
    let friend = match body {
        Some(u) => (u.owner == OWNER_PLAYER).then_some(u.id),
        None => frame.nearest_in_cell(sight, point, true),
    };
    let building = (building_at(sight, cell))
        .filter(|b| body.is_none() && b.owner == OWNER_PLAYER)
        .map(|b| b.id);
    action.unit_target = friend;
    action.building_target = building.filter(|_| friend.is_none());
    let centre = |v: u16| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
    let (x, y) = (centre(cell.0), centre(cell.1));
    let post = (friend.or(building)).map_or(GuardPost::Place(x, y), GuardPost::Object);
    let routes = sight.routes();
    action.commands = (guards.into_iter())
        .filter(|u| sim.can_guard(u))
        // The one that is clicked stays with the rest of its group.
        .filter(|u| Some(u.id) == friend || routes.can_move_to(u.id, x, y))
        .map(|u| Command::Guard {
            id: u.id,
            post: Some(post),
        })
        .collect();
    if !action.commands.is_empty() {
        action.cursor = Kind::Guard;
    }
    action
}
