//! One action resolver for cursor feedback and actual world clicks.

use crate::{cursor::Kind, session::Session, sidebar::ServiceMode};
use yr_sim::{ChargeOrder, Command, Fix, Role, OWNER_PLAYER};

// A saved-match notice can contain a 20-digit tick and a 48-character name.
const FEEDBACK_CHARS: usize = 96;

fn feedback_text_width(width: u32) -> i32 {
    width.saturating_sub(crate::sidebar::WIDTH + 24).min(512) as i32
}

/// Fit the save name around the restored tick in the world feedback strip.
pub fn loaded_feedback_text(session: &Session, path: &std::path::Path, width: u32) -> String {
    use crate::sidebar::text::Typeface;
    const MAX_NAME_CHARS: usize = 48;

    let stem: String = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|ch| !ch.is_control())
        .collect();
    let name = stem.trim();
    let name = if name.is_empty() { "match" } else { name };

    let heading = format!("Match loaded (tick {})", session.sim.tick());
    let face = Typeface(session.sidebar_art.font.as_ref());
    let prefix_width: i32 = heading
        .chars()
        .chain(": ".chars())
        .map(|ch| face.advance(ch))
        .sum();
    match face.fit_suffix_capped(
        name,
        feedback_text_width(width) - prefix_width,
        MAX_NAME_CHARS,
    ) {
        Some(label) => format!("{heading}: {label}"),
        None => heading,
    }
}

/// Brief command feedback in framebuffer pixels, independent of world zoom.
pub fn draw_feedback(frame: &mut [u8], width: u32, height: u32, session: &Session, text: &str) {
    use crate::sidebar::{text::Typeface, Canvas};
    if (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        != Some(frame.len())
    {
        return;
    }
    let available = feedback_text_width(width);
    if available <= 0 {
        return;
    }
    let mut canvas = Canvas {
        frame,
        width,
        height,
        face: Typeface(session.sidebar_art.font.as_ref()),
    };
    let mut fitted = String::new();
    for ch in text.chars().take(FEEDBACK_CHARS) {
        fitted.push(ch);
        if canvas.face.width(&fitted) > available {
            fitted.pop();
            break;
        }
    }
    canvas.rect(
        (8, 8),
        (
            canvas.face.width(&fitted) + 8,
            canvas.face.line_height() + 8,
        ),
        [0, 0, 0, 255],
    );
    canvas.text((12, 12), &fitted, [255, 255, 0, 255], FEEDBACK_CHARS);
}

mod guard;
mod projection;
pub use guard::guard_at;
pub(crate) use projection::ground_height;
pub use projection::{air_point, altitude_lift, cell_at, ground_point, ground_slope_tilt};

pub struct Action {
    pub cursor: Kind,
    pub commands: Vec<Command>,
    pub select: Option<u32>,
    /// Visible structure under a selection, service or entry cursor.
    pub building_target: Option<u32>,
    pub unit_target: Option<u32>,
}

impl Action {
    fn new(cursor: Kind) -> Self {
        Self {
            cursor,
            commands: Vec::new(),
            select: None,
            building_target: None,
            unit_target: None,
        }
    }
}

pub fn at(
    session: &Session,
    selected: &std::collections::BTreeSet<u32>,
    cell: (i32, i32),
    attack_move: bool,
    selection_only: bool,
    service: ServiceMode,
) -> Action {
    at_frame(
        session,
        &Default::default(),
        selected,
        (cell.0 as f32 + 0.5, cell.1 as f32 + 0.5),
        attack_move,
        selection_only,
        service,
    )
}

/// The ground point and a possible foreground unit from the displayed frame.
pub struct PointerHit {
    pub ground: (f32, f32),
    pub unit: Option<u32>,
}

impl From<(f32, f32)> for PointerHit {
    fn from(ground: (f32, f32)) -> Self {
        Self { ground, unit: None }
    }
}

/// Ground anchors for the frame the player can see. Input can advance the
/// simulation before a redraw, so a newly arrived unit may have no anchor.
#[derive(Clone, Copy)]
pub enum UnitPositions<'a> {
    Animated(&'a crate::animation::UnitAnimations),
    /// Visible anchors in ascending simulation ID order.
    Drawn(&'a [(u32, (f32, f32))]),
}

impl<'a> From<&'a crate::animation::UnitAnimations> for UnitPositions<'a> {
    fn from(frame: &'a crate::animation::UnitAnimations) -> Self {
        Self::Animated(frame)
    }
}

impl UnitPositions<'_> {
    pub fn get(self, unit: &yr_sim::Unit) -> Option<(f32, f32)> {
        match self {
            Self::Animated(frame) => Some(frame.pose(unit).0),
            Self::Drawn(anchors) => {
                let i = anchors
                    .binary_search_by_key(&unit.id, |entry| entry.0)
                    .ok()?;
                Some(anchors[i].1)
            }
        }
    }

    /// On bare ground, resolve the nearest visible anchor on the requested
    /// side without computing routes or issuing an order.
    pub fn nearest_in_cell(
        self,
        sight: crate::visibility::Sight<'_>,
        point: (f32, f32),
        friendly: bool,
    ) -> Option<u32> {
        let cell = (point.0.floor() as i32, point.1.floor() as i32);
        sight
            .sim
            .units()
            .iter()
            .filter_map(|u| {
                if (u.owner == OWNER_PLAYER) != friendly || u.hp <= 0 {
                    return None;
                }
                let (x, y) = self.get(u)?;
                if (x.floor() as i32, y.floor() as i32) != cell || (!friendly && !sight.unit(u)) {
                    return None;
                }
                let (dx, dy) = (x - point.0, y - point.1);
                let (horizontal, vertical) = (2.0 * (dx - dy), dx + dy);
                Some((u.id, horizontal * horizontal + vertical * vertical))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }
}

pub fn at_frame<'a>(
    session: &Session,
    frame: impl Into<UnitPositions<'a>>,
    selected: &std::collections::BTreeSet<u32>,
    hit: impl Into<PointerHit>,
    attack_move: bool,
    selection_only: bool,
    service: ServiceMode,
) -> Action {
    at_frame_with_force_fire(
        session,
        frame,
        selected,
        hit,
        attack_move,
        false,
        selection_only,
        service,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn at_frame_with_force_fire<'a>(
    session: &Session,
    frame: impl Into<UnitPositions<'a>>,
    selected: &std::collections::BTreeSet<u32>,
    hit: impl Into<PointerHit>,
    attack_move: bool,
    force_fire: bool,
    selection_only: bool,
    service: ServiceMode,
) -> Action {
    let hit = hit.into();
    let point = hit.ground;
    let cell = (point.0.floor() as i32, point.1.floor() as i32);
    if service != ServiceMode::None {
        let command = service.command(session, cell);
        let kind = match (service, command.is_some()) {
            (ServiceMode::Repair, true) => Kind::Repair,
            (ServiceMode::Repair, false) => Kind::NoRepair,
            (ServiceMode::Sell, true) => Kind::Sell,
            _ => Kind::NoSell,
        };
        let mut action = Action::new(kind);
        action.building_target = service.target(session, cell);
        action.commands.extend(command);
        return action;
    }
    // Inspect only a painted map unit that the player can still see.
    // Keep a neutral selection out of order and deployment resolution.
    let empty = std::collections::BTreeSet::new();
    let selected = if inspecting_unit(session, selected) {
        &empty
    } else {
        selected
    };
    if selected.is_empty() && !attack_move && !force_fire && !selection_only {
        if let Some(id) = hit.unit.filter(|&id| inspectable_unit(session, id)) {
            let mut action = Action::new(Kind::Select);
            action.select = Some(id);
            return action;
        }
    }
    let mut action = frame_orders(
        session.sight(),
        frame.into(),
        selected,
        hit,
        attack_move,
        force_fire,
        selection_only,
    );
    // Preserve the ordinary pointer for yards without a packing recipe.
    if !attack_move
        && !force_fire
        && !selection_only
        && action.cursor == Kind::Pointer
        && action.select.is_none()
    {
        if let Some(id) =
            selected_building(&session.sim, selected).filter(|&id| session.movable_yard(id))
        {
            let goal = (cell.0 as u16, cell.1 as u16);
            action.commands.extend(session.pack_order(id, Some(goal)));
            action.cursor = if action.commands.is_empty() {
                Kind::Blocked
            } else {
                Kind::Move
            };
            return action;
        }
    }
    if let Some(id) = action.select {
        if action.building_target.is_some() {
            if !session.building_selectable(id) {
                return Action::new(Kind::Pointer);
            }
            if !selection_only
                && !attack_move
                && selected.len() == 1
                && selected.contains(&id)
                && session
                    .sim
                    .buildings()
                    .iter()
                    .any(|b| b.id == id && b.owner == OWNER_PLAYER && b.factory().is_some())
            {
                action.select = None;
                action.cursor = Kind::Deploy;
                action.commands.push(Command::SetPrimary { id });
            }
        } else if !selection_only
            && !attack_move
            && selected.len() == 1
            && selected.contains(&id)
            && session
                .sim
                .units()
                .iter()
                .any(|u| u.id == id && session.supports_deployment(u.kind))
        {
            let command = session.deploy(id);
            action = Action::new(if command.is_some() {
                Kind::Deploy
            } else {
                Kind::NoDeploy
            });
            action.commands.extend(command);
        }
    }
    action
}

#[cfg(test)]
fn orders(
    sim: &yr_sim::Sim,
    selected: &std::collections::BTreeSet<u32>,
    cell: (i32, i32),
    attack_move: bool,
    selection_only: bool,
) -> Action {
    frame_orders(
        crate::visibility::Sight::new(sim, true),
        UnitPositions::Animated(&Default::default()),
        selected,
        (cell.0 as f32 + 0.5, cell.1 as f32 + 0.5).into(),
        attack_move,
        false,
        selection_only,
    )
}

fn inspectable_unit(session: &Session, id: u32) -> bool {
    matches!(
        session.sight().contact(id),
        Some(crate::visibility::Contact::Unit(u))
            if u.owner == yr_sim::OWNER_NEUTRAL
                && u.loco != yr_sim::terrain::Loco::Fly
                && session.map_unit_house(u).is_some_and(|h| h.eq_ignore_ascii_case("Neutral"))
    )
}

pub fn inspecting_unit(session: &Session, selected: &std::collections::BTreeSet<u32>) -> bool {
    selected.len() == 1
        && selected
            .first()
            .is_some_and(|&id| inspectable_unit(session, id))
}

/// Buildings are selected individually.
pub fn selected_building(
    sim: &yr_sim::Sim,
    selected: &std::collections::BTreeSet<u32>,
) -> Option<u32> {
    let id = *selected.first()?;
    (selected.len() == 1 && sim.buildings().binary_search_by_key(&id, |b| b.id).is_ok())
        .then_some(id)
}

fn vehicle_repair_action(
    sim: &yr_sim::Sim,
    selected: &std::collections::BTreeSet<u32>,
    target: u32,
) -> Option<Action> {
    let mut action = Action::new(Kind::NoVehicleRepair);
    for &id in selected {
        if id != target && sim.is_repair_carrier(id) {
            action.unit_target = Some(target);
            if sim.can_repair_vehicle(id, target) {
                action.commands.push(Command::RepairVehicle { id, target });
                action.cursor = Kind::EngineerRepair;
            }
        }
    }
    action.unit_target.map(|_| action)
}

fn transport_action(
    sight: crate::visibility::Sight<'_>,
    selected: &std::collections::BTreeSet<u32>,
    id: u32,
) -> Option<Action> {
    let sim = sight.sim;
    let host = sim.units().iter().find(|u| u.id == id)?;
    if host.owner != OWNER_PLAYER {
        return None;
    }
    sim.transport_capacity(host)?;
    let mut action = Action::new(Kind::NoEnter);
    action.unit_target = Some(id);
    if selected.len() == 1 && selected.contains(&id) && !sim.passengers(id).is_empty() {
        action.cursor = if sim.can_unload(host) {
            action.commands.push(Command::Unload { id });
            Kind::Evacuate
        } else {
            Kind::NoDeploy
        };
        return Some(action);
    }
    let mut walkers = sim
        .units()
        .iter()
        .filter(|u| {
            u.id != id
                && selected.contains(&u.id)
                && u.owner == OWNER_PLAYER
                && (u.loco == yr_sim::terrain::Loco::Foot
                    || (sim.uses_vehicle_transports()
                        && matches!(
                            u.loco,
                            yr_sim::terrain::Loco::Track | yr_sim::terrain::Loco::Hover
                        )
                        && sim.kind_fits_transport(u.kind, host)))
        })
        .peekable();
    walkers.peek()?;
    action.commands.extend(
        sight
            .routes()
            .boarding_group(host, walkers)
            .into_iter()
            .map(|passenger| Command::Board {
                id: passenger,
                carrier: id,
            }),
    );
    if !action.commands.is_empty() {
        action.cursor = Kind::Enter;
    }
    Some(action)
}

/// Orders against one unit or building. The cursor shows charge or bomb
/// work when any of these does it.
fn attack_orders(sim: &yr_sim::Sim, units: &[&yr_sim::Unit], target: u32) -> (Kind, Vec<Command>) {
    let mut cursor = Kind::Attack;
    let mut commands = Vec::new();
    for u in units {
        let kind = match sim.charge_order(u.id, target) {
            Some(ChargeOrder::Plant) => Kind::Demolish,
            Some(ChargeOrder::Stick) => Kind::IvanBomb,
            Some(ChargeOrder::Disarm) => Kind::Disarm,
            None if sim.can_attack_target(u, target) => Kind::Attack,
            Some(ChargeOrder::Refused) | None => continue,
        };
        if cursor == Kind::Attack {
            cursor = kind;
        }
        commands.push(Command::Attack { id: u.id, target });
    }
    (cursor, commands)
}

/// An Engineer in the selection takes a bomb off before anything else.
fn disarm_action(
    sim: &yr_sim::Sim,
    selected: &std::collections::BTreeSet<u32>,
    target: u32,
) -> Option<Action> {
    let mut action = Action::new(Kind::Disarm);
    action.commands = selected
        .iter()
        .filter(|&&id| sim.charge_order(id, target) == Some(ChargeOrder::Disarm))
        .filter(|&&id| {
            sim.units()
                .iter()
                .any(|u| u.id == id && u.owner == OWNER_PLAYER)
        })
        .map(|&id| Command::Attack { id, target })
        .collect();
    (!action.commands.is_empty()).then_some(action)
}

/// Crazy Ivans need no forced fire on their own side. A group with anybody
/// else in it keeps the ordinary click.
fn friendly_bomb_action(
    sim: &yr_sim::Sim,
    selected: &std::collections::BTreeSet<u32>,
    target: u32,
) -> Option<Action> {
    if selected.contains(&target) || !selected.iter().all(|&id| sim.attacks_friends(id)) {
        return None;
    }
    let units: Vec<_> = sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && u.hp > 0 && selected.contains(&u.id))
        .collect();
    let (cursor, commands) = attack_orders(sim, &units, target);
    let mut action = Action::new(cursor);
    action.commands = commands;
    (cursor == Kind::IvanBomb).then_some(action)
}

/// The building the player sees standing on `cell`.
fn building_at<'a>(
    sight: crate::visibility::Sight<'a>,
    cell: (u16, u16),
) -> Option<&'a yr_sim::Building> {
    sight.sim.buildings().iter().find(|b| {
        b.hp > 0
            && cell.0 >= b.cell.0
            && cell.1 >= b.cell.1
            && u32::from(cell.0) < u32::from(b.cell.0) + u32::from(b.size.0)
            && u32::from(cell.1) < u32::from(b.cell.1) + u32::from(b.size.1)
            && !sight.hidden_building(b)
            && sight.cell(i32::from(cell.0), i32::from(cell.1))
    })
}

/// What is under the pointer with a bomb the player may set off by hand.
pub fn detonatable_at<'a>(
    session: &Session,
    frame: impl Into<UnitPositions<'a>>,
    hit: impl Into<PointerHit>,
) -> Option<u32> {
    let (frame, hit) = (frame.into(), hit.into());
    let sight = session.sight();
    let cell = (hit.ground.0.floor() as i32, hit.ground.1.floor() as i32);
    let cell = u16::try_from(cell.0).ok().zip(u16::try_from(cell.1).ok());
    let painted = hit.unit.filter(|&id| sight.contact(id).is_some());
    [
        painted,
        frame.nearest_in_cell(sight, hit.ground, false),
        frame.nearest_in_cell(sight, hit.ground, true),
        cell.and_then(|cell| building_at(sight, cell)).map(|b| b.id),
    ]
    .into_iter()
    .flatten()
    .find(|&id| session.sim.can_detonate_bomb(id))
}

fn frame_orders(
    sight: crate::visibility::Sight<'_>,
    frame: UnitPositions<'_>,
    selected: &std::collections::BTreeSet<u32>,
    hit: PointerHit,
    attack_move: bool,
    force_fire: bool,
    selection_only: bool,
) -> Action {
    let sim = sight.sim;
    let body = match hit.unit.and_then(|id| sight.contact(id)) {
        Some(crate::visibility::Contact::Unit(u))
            if (!attack_move || u.owner != OWNER_PLAYER) || force_fire =>
        {
            Some(u)
        }
        _ => None,
    };
    let point = body.and_then(|u| frame.get(u)).unwrap_or(hit.ground);
    let cell = (point.0.floor() as i32, point.1.floor() as i32);
    let coordinate = u16::try_from(cell.0).ok().zip(u16::try_from(cell.1).ok());
    let Some(cell) =
        coordinate.filter(|&(x, y)| sim.terrain().is_some_and(|g| g.cell(x, y).is_some()))
    else {
        return Action::new(if selection_only || selected.is_empty() {
            Kind::Pointer
        } else {
            Kind::Blocked
        });
    };
    // A painted body wins even when units share the same ground anchor.
    // On bare ground retain the closest displayed unit in the cell.
    let nearest = |friendly: bool| {
        if let Some(u) = body {
            return ((u.owner == OWNER_PLAYER) == friendly).then_some(u.id);
        }
        frame.nearest_in_cell(sight, point, friendly)
    };
    if force_fire && !selection_only && !attack_move {
        let units: Vec<_> = sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_PLAYER && u.hp > 0 && selected.contains(&u.id))
            .collect();
        if units.is_empty() {
            return Action::new(Kind::Pointer);
        }
        let any_unit = nearest(false).or_else(|| nearest(true));
        let any_building = building_at(sight, cell).filter(|_| body.is_none());
        let mut action = Action::new(Kind::Blocked);
        let mut cursor = Kind::Attack;
        if let Some(target) = any_unit {
            let (own, others): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| u.id == target);
            for u in own {
                if sim.can_attack_ground(u, (u.x, u.y)) {
                    action.commands.push(Command::AttackGround {
                        id: u.id,
                        x: u.x,
                        y: u.y,
                    });
                }
            }
            let (shown, commands) = attack_orders(sim, &others, target);
            cursor = shown;
            action.commands.extend(commands);
        } else if let Some(b) = any_building {
            let (shown, commands) = attack_orders(sim, &units, b.id);
            cursor = shown;
            action.commands = commands;
        } else {
            let (x, y) = (
                Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
                Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
            );
            for u in units {
                if sim.can_attack_ground(u, (x, y)) {
                    action
                        .commands
                        .push(Command::AttackGround { id: u.id, x, y });
                }
            }
        }
        if !action.commands.is_empty() {
            action.cursor = cursor;
        }
        return action;
    }
    if selection_only || !attack_move {
        if let Some(id) = nearest(true) {
            if !selection_only && !selected.is_empty() {
                if let Some(mut action) = disarm_action(sim, selected, id)
                    .or_else(|| transport_action(sight, selected, id))
                    .or_else(|| vehicle_repair_action(sim, selected, id))
                    .or_else(|| friendly_bomb_action(sim, selected, id))
                {
                    action.unit_target = Some(id);
                    return action;
                }
            }
            let mut action = Action::new(Kind::Select);
            action.select = Some(id);
            return action;
        }
    }
    if selection_only {
        return Action::new(Kind::Pointer);
    }
    let building = sim.buildings().iter().find(|b| {
        body.is_none()
            && b.hp > 0
            && cell.0 >= b.cell.0
            && cell.1 >= b.cell.1
            && u32::from(cell.0) < u32::from(b.cell.0) + u32::from(b.size.0)
            && u32::from(cell.1) < u32::from(b.cell.1) + u32::from(b.size.1)
            && !sight.hidden_building(b)
            && sight.cell(i32::from(cell.0), i32::from(cell.1))
    });
    let enemy_at_pointer = || {
        building
            .filter(|b| b.owner != OWNER_PLAYER)
            .map(|b| b.id)
            .or_else(|| nearest(false))
    };
    let selected_building = selected_building(sim, selected);
    if let Some(id) = selected_building {
        if let Some(target) = enemy_at_pointer().filter(|&target| {
            sim.can_order_garrison_attack(id, target) || sim.can_order_defence_attack(id, target)
        }) {
            let mut action = Action::new(Kind::Attack);
            action.commands.push(Command::Attack { id, target });
            return action;
        }
    }
    if let Some(b) = building {
        let occupants = sim.occupants(b.id);
        let select = || {
            let mut action = Action::new(Kind::Select);
            action.building_target = Some(b.id);
            action.select = Some(b.id);
            action
        };
        if !attack_move && (selected.is_empty() || selected_building.is_some()) {
            let mut action = select();
            if selected_building == Some(b.id) {
                if sim.can_evacuate(b) || sim.can_evacuate_support(b) || sim.can_evacuate_bunker(b)
                {
                    action.select = None;
                    action.cursor = Kind::Evacuate;
                    action.commands.push(Command::Evacuate { building: b.id });
                } else {
                    action.cursor = Kind::Pointer;
                }
            }
            return action;
        }
        if !attack_move {
            if let Some(mut action) = disarm_action(sim, selected, b.id) {
                action.building_target = Some(b.id);
                return action;
            }
        }
        if !attack_move {
            if let Some(job) = sim.engineer_action(b, sight.policy) {
                let mut engineers = sim
                    .units()
                    .iter()
                    .filter(|u| selected.contains(&u.id) && sim.is_engineer(u))
                    .peekable();
                if engineers.peek().is_some() {
                    let (ready, blocked) = match job {
                        yr_sim::EngineerAction::Capture => (Kind::Enter, Kind::NoEnter),
                        yr_sim::EngineerAction::Repair => (Kind::EngineerRepair, Kind::NoRepair),
                    };
                    let mut action = Action::new(blocked);
                    action.building_target = Some(b.id);
                    for u in engineers.filter(|u| sim.can_send_engineer(u, b, job, sight.policy)) {
                        action.cursor = ready;
                        action.commands.push(Command::Engineer {
                            id: u.id,
                            building: b.id,
                            action: job,
                        });
                    }
                    return action;
                }
            }
        }
        if !attack_move && b.owner == yr_sim::OWNER_PLAYER {
            // A Tesla Trooper ordered at its own coil charges it. The click
            // shows the ordinary attack cursor, as a force-fire would.
            let chargers: Vec<_> = sim
                .units()
                .iter()
                .filter(|u| {
                    u.owner == OWNER_PLAYER
                        && selected.contains(&u.id)
                        && sim.can_charge_coil(u.id, b.id)
                })
                .collect();
            if !chargers.is_empty() {
                let mut action = Action::new(Kind::Attack);
                action.building_target = Some(b.id);
                action.commands = chargers
                    .iter()
                    .map(|u| Command::Attack {
                        id: u.id,
                        target: b.id,
                    })
                    .collect();
                return action;
            }
        }
        if !attack_move && b.owner == yr_sim::OWNER_PLAYER {
            let returners: Vec<Command> = sim
                .units()
                .iter()
                .filter(|u| selected.contains(&u.id) && sim.can_return_to_pad(u, b))
                .map(|u| Command::EnterBuilding {
                    id: u.id,
                    building: b.id,
                })
                .collect();
            if !returners.is_empty() {
                let mut action = Action::new(Kind::Enter);
                action.building_target = Some(b.id);
                action.commands = returners;
                return action;
            }
            let entrants: Vec<Command> = sim
                .units()
                .iter()
                .filter(|u| selected.contains(&u.id) && sim.can_enter_support(u, b))
                .map(|u| Command::EnterBuilding {
                    id: u.id,
                    building: b.id,
                })
                .collect();
            if !entrants.is_empty() {
                let mut action = Action::new(Kind::Enter);
                action.building_target = Some(b.id);
                action.commands = entrants;
                return action;
            }
            if sim.is_tank_bunker(b.kind) {
                let vehicles: Vec<&yr_sim::Unit> = sim
                    .units()
                    .iter()
                    .filter(|u| {
                        selected.contains(&u.id)
                            && u.owner == OWNER_PLAYER
                            && !sim.is_deactivated(u.id)
                            && matches!(
                                u.loco,
                                yr_sim::terrain::Loco::Track | yr_sim::terrain::Loco::Hover
                            )
                    })
                    .collect();
                if !vehicles.is_empty() {
                    let mut action = Action::new(Kind::NoEnter);
                    action.building_target = Some(b.id);
                    if let Some(entrant) = vehicles.into_iter().find(|u| sim.can_enter_bunker(u, b))
                    {
                        action.cursor = Kind::Enter;
                        action.commands.push(Command::EnterBuilding {
                            id: entrant.id,
                            building: b.id,
                        });
                    }
                    return action;
                }
            }
        }
        if !attack_move {
            if let Some(commands) = sight.routes().garrison_group(b, selected) {
                let mut action = Action::new(match commands.last() {
                    None => Kind::NoEnter,
                    // The mixed group shows the slashed movement cursor
                    // while walkers enter and vehicles stop outside.
                    Some(Command::Move { .. }) => Kind::Blocked,
                    _ => Kind::Enter,
                });
                action.building_target = Some(b.id);
                action.commands = commands;
                return action;
            }
        }
        if !attack_move && b.owner == yr_sim::OWNER_PLAYER && !selected.is_empty() {
            if let Some(mut action) = friendly_bomb_action(sim, selected, b.id) {
                action.building_target = Some(b.id);
                return action;
            }
        }
        // A stationary guard cannot enter an empty office. Do not turn the
        // click into an attack on the neutral site when it is within range.
        if !selected.is_empty()
            && occupants.is_empty()
            && b.owner == yr_sim::OWNER_NEUTRAL
            && sim.garrison_capacity(b).is_some()
            && sim
                .units()
                .iter()
                .filter(|u| u.owner == OWNER_PLAYER && selected.contains(&u.id))
                .all(|u| u.infantry_phase().is_some())
        {
            return Action::new(Kind::Blocked);
        }
        if !occupants.is_empty()
            && sim.building_controller(b) == OWNER_PLAYER
            && (b.owner == OWNER_PLAYER || !sim.red_health(b))
        {
            return if attack_move {
                Action::new(Kind::Blocked)
            } else {
                select()
            };
        }
    }
    let enemy = enemy_at_pointer();
    if !attack_move && enemy.is_none() {
        if let Some(b) = selected_building
            .and_then(|id| sim.buildings().iter().find(|b| b.id == id))
            .filter(|b| sim.takes_rally(b))
        {
            if !sim.can_rally_to(b, cell) {
                return Action::new(Kind::Blocked);
            }
            let mut action = Action::new(Kind::Move);
            action.commands.push(Command::SetRally { id: b.id, cell });
            return action;
        }
    }
    let units: Vec<_> = sim
        .units()
        .iter()
        .filter(|u| u.owner == OWNER_PLAYER && u.hp > 0 && selected.contains(&u.id))
        .collect();
    if units.is_empty() {
        return Action::new(Kind::Pointer);
    }
    let mut action = Action::new(Kind::Blocked);
    if let Some(target) = enemy {
        let (cursor, commands) = attack_orders(sim, &units, target);
        if !commands.is_empty() {
            action.cursor = cursor;
            action.commands = commands;
        }
    } else {
        let (x, y) = (
            Fix::from_int(i32::from(cell.0)) + Fix::from_raw(128),
            Fix::from_int(i32::from(cell.1)) + Fix::from_raw(128),
        );
        let resource = sight.cell(i32::from(cell.0), i32::from(cell.1))
            && sim
                .terrain()
                .and_then(|g| g.cell(cell.0, cell.1))
                .is_some_and(|c| c.resource > 0);
        let routes = sight.routes();
        for unit in units {
            if resource && unit.role == Role::Harvester && !attack_move {
                if routes.can_harvest_at(unit, cell) {
                    action
                        .commands
                        .push(Command::HarvestAt { id: unit.id, cell });
                }
            } else if routes.can_move_to(unit.id, x, y) {
                if attack_move && sim.prevents_attack_move(unit.kind) {
                    continue;
                }
                action.commands.push(if attack_move {
                    Command::AttackMove { id: unit.id, x, y }
                } else {
                    Command::Move { id: unit.id, x, y }
                });
            }
        }
        if !action.commands.is_empty() {
            action.cursor = if action
                .commands
                .iter()
                .any(|c| matches!(c, Command::HarvestAt { .. }))
            {
                // A mixed selection gives one acknowledgement. Let the miner speak.
                action
                    .commands
                    .sort_by_key(|c| !matches!(c, Command::HarvestAt { .. }));
                Kind::Harvest
            } else if attack_move {
                Kind::AttackMove
            } else {
                Kind::Move
            };
        }
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_sim::{
        terrain::{Loco, TerrainGrid},
        Sim,
    };

    use std::collections::BTreeSet;
    mod demolitions;
    mod selection_only;

    #[test]
    fn loaded_feedback_fits_the_save_name_after_the_tick() {
        use std::path::{Path, PathBuf};

        let session = crate::session::save_tests::fresh("GI", 200, None);
        let heading = format!("Match loaded (tick {})", session.sim.tick());
        let long =
            PathBuf::from("/private/saves").join(format!("{}\n07B .oyrsave", "W".repeat(120)));
        let text = loaded_feedback_text(&session, &long, 640);
        assert!(text.starts_with(&format!("{heading}: ..")));
        assert!(text.ends_with("07B"));
        assert!(!text.contains(['/', '\n']));
        assert!(text.split_once(": ").unwrap().1.chars().count() <= 48);
        assert_eq!(
            loaded_feedback_text(&session, Path::new("  Checkpoint 07 .oyrsave"), 640),
            format!("{heading}: Checkpoint 07")
        );
        assert_eq!(
            loaded_feedback_text(&session, Path::new(""), 640),
            format!("{heading}: match")
        );
        assert_eq!(loaded_feedback_text(&session, &long, 320), heading);
    }

    #[test]
    fn a_trooper_clicking_its_own_coil_gets_the_attack_cursor_and_order() {
        use yr_rules::Rules;
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Coil\n[InfantryTypes]\n0=Trooper\n[Coil]\nPrimary=Bolt\nSecondary=OPBolt\nPowered=yes\nOverpowerable=yes\n[Trooper]\nPrimary=TroopBolt\nSecondary=Assault\n[Bolt]\nDamage=200\nROF=80\nRange=7\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[OPBolt]\nDamage=300\nROF=80\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[TroopBolt]\nDamage=50\nROF=60\nRange=4\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[Assault]\nDamage=10\nROF=25\nRange=1.83\nProjectile=BeamP\nWarhead=AssaultWH\nIsElectricBolt=yes\n[BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n[AssaultWH]\nElectricAssault=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let kinds = ["Coil", "Trooper"].map(str::to_owned);
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        sim.configure_overpower(&kinds, &rules);
        sim.step(&[Command::PlaceBuilding {
            kind: 0,
            x: 5,
            y: 2,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: -75,
            owner: OWNER_PLAYER,
            role: yr_sim::Role::Combat,
        }]);
        let trooper = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: 1,
                x: Fix::from_int(3),
                y: Fix::from_int(2),
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: trooper,
                owner: OWNER_PLAYER,
            },
        ]);
        let action = orders(&sim, &[trooper].into(), (5, 2), false, false);
        assert_eq!(action.cursor, Kind::Attack);
        assert_eq!(
            action.commands,
            [Command::Attack {
                id: trooper,
                target: 1
            }]
        );
        // An ordinary soldier selected instead gets no charge order.
        let other = orders(&sim, &[trooper].into(), (3, 2), false, false);
        assert_ne!(other.cursor, Kind::Attack);
    }

    fn scene() -> Sim {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::from_tiles(
            0,
            0,
            8,
            6,
            (0..6).flat_map(|y| (0..8).map(move |x| (x, y, 0, if x == 4 { 15 } else { 13 }, 0))),
        ));
        for (x, owner, weapon) in [
            (
                1,
                OWNER_PLAYER,
                Some(yr_sim::WeaponSpec {
                    source: None,
                    damage: 10,
                    rof_ticks: 10,
                    range: Fix::from_int(1),
                    projectile_speed: Fix::ZERO,
                    verses: [yr_rules::Decimal::ONE; 11],
                }),
            ),
            (2, OWNER_PLAYER, None),
            (6, yr_sim::OWNER_ENEMY, None),
        ] {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind: 0,
                    x: Fix::from_int(x),
                    y: Fix::from_int(2),
                    loco: Loco::Track,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon,
                },
                Command::AssignOwner { id, owner },
            ]);
        }
        sim
    }

    #[test]
    fn shared_cell_targets_the_closest_visible_unit_and_keeps_ties_stable() {
        let mut sim = scene();
        let id = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(6) + Fix::from_raw(192),
                y: Fix::from_int(2) + Fix::from_raw(64),
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id,
                owner: yr_sim::OWNER_ENEMY,
            },
        ]);
        let target = |sim: &Sim, point: (f32, f32)| {
            let action = frame_orders(
                crate::visibility::Sight::new(sim, true),
                UnitPositions::Animated(&Default::default()),
                &[1].into(),
                point.into(),
                false,
                false,
                false,
            );
            match action.commands.first() {
                Some(Command::Attack { target, .. }) => Some(*target),
                _ => None,
            }
        };
        assert_eq!(target(&sim, (6.75, 2.25)), Some(id));
        assert_eq!(target(&sim, (6.375, 2.125)), Some(3));
        // This point is closer to unit 3 in cell coordinates, but closer
        // to the new arrival after projection onto the screen.
        assert_eq!(target(&sim, (6.375, 2.0)), Some(id));
        sim.enable_exploration(vec![1]);
        assert_eq!(target(&sim, (6.75, 2.25)), None);
    }

    #[test]
    fn moving_unit_is_selectable_at_the_displayed_cell() {
        let mut sim = scene();
        sim.set_vehicle_turn_rates(Some(vec![0]));
        let mut frame = crate::animation::UnitAnimations::default();
        frame.update(&sim);
        sim.step(&[Command::Move {
            id: 2,
            x: Fix::from_int(3),
            y: Fix::from_int(2),
        }]);
        frame.update(&sim);
        let u = &sim.units()[1];
        let saved = sim.save_bytes().unwrap();
        assert_eq!(frame.cell(u), (3, 2));
        for (phase, x) in [
            (0.0, 2.0),
            (0.25, 2.25),
            (0.5, 2.5),
            (0.75, 2.75),
            (1.0, 3.0),
        ] {
            assert!(frame.present(phase));
            assert_eq!(frame.pose(u).0, (x, 2.0));
            let picked = frame_orders(
                crate::visibility::Sight::new(&sim, true),
                (&frame).into(),
                &Default::default(),
                (x, 2.0).into(),
                false,
                false,
                false,
            );
            assert_eq!(picked.select, Some(2));
            println!("POSE phase={phase} x={x} picked=2");
        }
        assert_eq!(sim.save_bytes().unwrap(), saved);
    }

    #[test]
    fn movement_cursor_checks_the_bank_and_unreachable_land_beyond_it() {
        let mut sim = scene();
        let mut grid = TerrainGrid::new(0, 0, 8, 6);
        for y in 0..6 {
            grid.cell_mut(4, y).unwrap().ground = yr_sim::terrain::Ground::Beach;
        }
        grid.cell_mut(3, 3).unwrap().ground = yr_sim::terrain::Ground::Paved;
        let mut rules = yr_rules::LandRules::default();
        rules.road.track = Some(yr_rules::Decimal::ZERO);
        grid.configure_land(&rules);
        sim.set_terrain(grid);
        let selected = [1].into();
        let bank = orders(&sim, &selected, (4, 2), false, false);
        assert_eq!(bank.cursor, Kind::Move);
        assert_eq!(bank.commands.len(), 1);
        for cell in [(5, 2), (3, 3)] {
            for attack in [false, true] {
                let blocked = orders(&sim, &selected, cell, attack, false);
                assert_eq!(blocked.cursor, Kind::Blocked);
                assert!(blocked.commands.is_empty());
            }
        }
        sim.step(&bank.commands);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert_eq!(sim.units()[0].x.to_int_floor(), 3);
    }

    #[test]
    fn absent_tiles_produce_blocked_cursor_and_no_world_orders() {
        let mut sim = scene();
        sim.set_terrain(TerrainGrid::from_tiles(
            0,
            0,
            8,
            6,
            (0..6).flat_map(|y| {
                (0..8).filter_map(move |x| ((x, y) != (3, 2)).then_some((x, y, 0, 13, 0)))
            }),
        ));
        for attack_move in [false, true] {
            let action = orders(&sim, &[1].into(), (3, 2), attack_move, false);
            assert_eq!(action.cursor, Kind::Blocked);
            assert!(action.commands.is_empty());
        }
    }

    #[test]
    fn resource_cells_offer_harvest_only_to_harvesters() {
        let mut sim = scene();
        let mut grid = yr_sim::TerrainGrid::from_tiles(
            0,
            0,
            8,
            6,
            (0..6).flat_map(|y| (0..8).map(move |x| (x, y, 0, 13, 0))),
        );
        grid.set_resource(5, 2, yr_sim::terrain::Overlay::Ore, 40);
        sim.set_terrain(grid);
        sim.step(&[Command::AssignRole {
            id: 2,
            role: Role::Harvester,
        }]);
        let harvest = orders(&sim, &[2].into(), (5, 2), false, false);
        assert_eq!(harvest.cursor, Kind::Harvest);
        assert!(matches!(
            harvest.commands.as_slice(),
            [Command::HarvestAt {
                id: 2,
                cell: (5, 2)
            }]
        ));
        let tank = orders(&sim, &[1].into(), (5, 2), false, false);
        assert_eq!(tank.cursor, Kind::Move);
        assert!(matches!(
            tank.commands.as_slice(),
            [Command::Move { id: 1, .. }]
        ));
        let mixed = orders(&sim, &[1, 2].into(), (5, 2), false, false);
        assert_eq!(mixed.cursor, Kind::Harvest);
        assert!(matches!(
            mixed.commands.as_slice(),
            [
                Command::HarvestAt {
                    id: 2,
                    cell: (5, 2)
                },
                Command::Move { id: 1, .. }
            ]
        ));
        let attack_move = orders(&sim, &[2].into(), (5, 2), true, false);
        assert_eq!(attack_move.cursor, Kind::AttackMove);
        assert!(matches!(
            attack_move.commands.as_slice(),
            [Command::AttackMove { id: 2, .. }]
        ));
        let plain = orders(&sim, &[2].into(), (4, 2), false, false);
        assert_eq!(plain.cursor, Kind::Move);
        sim.enable_exploration(vec![1]);
        let hidden = orders(&sim, &[2].into(), (5, 2), false, false);
        assert_eq!(hidden.cursor, Kind::Move);
        assert!(matches!(
            hidden.commands.as_slice(),
            [Command::Move { id: 2, .. }]
        ));
    }

    #[test]
    fn missile_defence_cursor_and_orders_share_air_and_grid_checks() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Post\n1=Grid\n[Post]\nPrimary=Dart\nPowered=yes\n\
                 [Dart]\nProjectile=Seeker\nRange=6\nROF=90\nDamage=10\nSpeed=20\nWarhead=Hit\n\
                 [Seeker]\nAA=yes\nAG=no\n[Hit]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let kinds = ["Post".into(), "Grid".into()];
        let mut sim = Sim::new(21);
        sim.set_terrain(TerrainGrid::new(0, 0, 12, 10));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_defences(&kinds, &rules);
        let site = |kind, x, power| Command::PlaceBuilding {
            kind,
            x,
            y: 2,
            w: 1,
            h: 1,
            hp: 500,
            armor: 0,
            power,
            owner: OWNER_PLAYER,
            role: Role::Combat,
        };
        sim.step(&[site(0, 2, -25), site(1, 0, 100)]);
        for (id, y, loco) in [(3, 2, Loco::Fly), (4, 4, Loco::Track)] {
            sim.step(&[
                Command::Spawn {
                    kind: 2,
                    x: Fix::from_int(6),
                    y: Fix::from_int(y),
                    loco,
                    speed: Fix::ZERO,
                    hp: 1000,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: yr_sim::OWNER_ENEMY,
                },
            ]);
        }
        let click = |sim: &Sim, y| orders(sim, &[1].into(), (6, y), false, false);
        let air = click(&sim, 2);
        assert_eq!(air.cursor, Kind::Attack);
        assert_eq!(air.commands, [Command::Attack { id: 1, target: 3 }]);
        assert!(click(&sim, 4).commands.is_empty());
        sim.step(&air.commands);
        assert_eq!(sim.defence_attack_order(1), Some(3));
        sim.step(&[Command::Destroy { id: 2 }]);
        assert_ne!(click(&sim, 2).cursor, Kind::Attack);
        assert!(click(&sim, 2).commands.is_empty());
        assert_eq!(sim.defence_attack_order(1), None);
    }

    #[test]
    fn mixed_attack_cursor_and_command_list_respect_projectile_targets() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Gun\n1=Missile\n[Gun]\nPrimary=Shell\n[Missile]\nPrimary=Dart\n\
                 [Shell]\nProjectile=Round\nRange=6\nROF=90\nDamage=1\nWarhead=Hit\n\
                 [Dart]\nProjectile=Seeker\nRange=6\nROF=90\nDamage=1\nWarhead=Hit\n\
                 [Round]\nAA=no\n[Seeker]\nAA=yes\nAG=no\n[Hit]",
            ),
            &yr_formats::IniFile::default(),
        );
        for (loco, eligible, blocked) in [(Loco::Fly, 2, 1), (Loco::Ship, 1, 2), (Loco::Foot, 1, 2)]
        {
            let mut sim = Sim::new(1);
            sim.set_terrain(TerrainGrid::new(0, 0, 8, 6));
            sim.configure_target_rules(&["Gun".into(), "Missile".into()], &rules);
            for (kind, x, loco, name) in [
                (0, 1, Loco::Track, Some("Shell")),
                (1, 2, Loco::Track, Some("Dart")),
                (0, 6, loco, None),
            ] {
                let id = sim.next_id_peek();
                sim.step(&[
                    Command::Spawn {
                        kind,
                        x: Fix::from_int(x),
                        y: Fix::from_int(2),
                        loco,
                        speed: Fix::ZERO,
                        hp: 200,
                        armor: 0,
                        weapon: name.and_then(|n| yr_sim::WeaponSpec::trigger(&rules, n)),
                    },
                    Command::AssignOwner {
                        id,
                        owner: if id == 3 {
                            yr_sim::OWNER_ENEMY
                        } else {
                            OWNER_PLAYER
                        },
                    },
                ]);
            }
            let single = orders(&sim, &[blocked].into(), (6, 2), false, false);
            assert_eq!(single.cursor, Kind::Blocked);
            assert!(single.commands.is_empty());
            let both = orders(&sim, &[1, 2].into(), (6, 2), false, false);
            assert_eq!(both.cursor, Kind::Attack);
            assert_eq!(
                both.commands,
                [Command::Attack {
                    id: eligible,
                    target: 3
                }]
            );
        }
    }

    #[test]
    fn attack_cursor_and_mixed_selection_exclude_launchers_inside_the_minimum() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Van\n[Van]\nPrimary=Dart\n\
                [Dart]\nRange=6\nMinimumRange=3\nROF=30\nDamage=1\nWarhead=Hit\n[Hit]",
            ),
            &yr_formats::IniFile::default(),
        );
        let mut sim = Sim::new(1);
        sim.set_terrain(TerrainGrid::new(0, 0, 8, 6));
        sim.configure_minimum_ranges(&["Van".into()], &rules);
        let weapon = yr_sim::WeaponSpec::from_rules(&rules, "Dart").unwrap();
        for x in [1, 4, 6] {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind: 0,
                    x: Fix::from_int(x),
                    y: Fix::from_int(2),
                    loco: Loco::Track,
                    speed: Fix::ONE,
                    hp: 100,
                    armor: 0,
                    weapon: (x != 6).then_some(weapon),
                },
                Command::AssignOwner {
                    id,
                    owner: if x == 6 {
                        yr_sim::OWNER_ENEMY
                    } else {
                        OWNER_PLAYER
                    },
                },
            ]);
        }
        let near = orders(&sim, &[2].into(), (6, 2), false, false);
        assert_eq!(near.cursor, Kind::Blocked);
        assert!(near.commands.is_empty());
        let both = orders(&sim, &[1, 2].into(), (6, 2), false, false);
        assert_eq!(both.cursor, Kind::Attack);
        assert_eq!(both.commands, [Command::Attack { id: 1, target: 3 }]);
    }

    #[test]
    fn same_resolver_selects_and_filters_click_commands_by_ownership_weapon_and_route() {
        let sim = scene();
        let armed = [1].into();
        let unarmed = [2].into();
        let both = [1, 2].into();
        let select = orders(&sim, &armed, (2, 2), false, false);
        assert_eq!(
            (select.cursor, select.select, select.commands.len()),
            (Kind::Select, Some(2), 0)
        );
        let attack = orders(&sim, &both, (6, 2), false, false);
        assert_eq!(attack.cursor, Kind::Attack);
        assert!(matches!(
            attack.commands.as_slice(),
            [Command::Attack { id: 1, target: 3 }]
        ));
        assert_eq!(
            orders(&sim, &unarmed, (6, 2), false, false).cursor,
            Kind::Blocked
        );
        let movement = orders(&sim, &armed, (3, 2), false, false);
        assert_eq!(movement.cursor, Kind::Move);
        assert!(matches!(
            movement.commands.as_slice(),
            [Command::Move { id: 1, .. }]
        ));
        assert_eq!(
            orders(&sim, &armed, (3, 2), true, false).cursor,
            Kind::AttackMove
        );
        assert!(
            orders(&sim, &armed, (6, 4), false, false)
                .commands
                .is_empty(),
            "disconnected terrain is not advertised as reachable"
        );
        for cell in [(-1, 0), (8, 0), (0, 6), (i32::MAX, 0)] {
            assert_eq!(
                orders(&sim, &armed, cell, false, false).cursor,
                Kind::Blocked
            );
        }
        assert_eq!(
            orders(&sim, &Default::default(), (6, 2), false, false).cursor,
            Kind::Pointer
        );
        assert_eq!(
            orders(&sim, &[3].into(), (3, 2), false, false).cursor,
            Kind::Pointer,
            "stale/enemy selections cannot issue commands"
        );
        let before = sim.state_hash();
        for _ in 0..3 {
            let _ = orders(&sim, &both, (3, 4), false, false);
        }
        assert_eq!(sim.state_hash(), before);
    }

    #[test]
    fn force_fire_orders_suicide_units_on_ground_friends_and_self() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[InfantryTypes]\n0=Bomber\n1=Rifle\n[BuildingTypes]\n0=House\n\
                 [Bomber]\nPrimary=Bomb\nCanPassiveAquire=no\nCanRetaliate=no\n\
                 [Rifle]\nPrimary=Gun\n\
                 [Bomb]\nDamage=225\nROF=10\nRange=1.5\nProjectile=Invis\nWarhead=Boom\nSuicide=yes\n\
                 [Gun]\nDamage=15\nROF=20\nRange=4\nProjectile=Invis\nWarhead=Bullet\n\
                 [Invis]\nInviso=yes\n[Boom]\nCellSpread=2\nPercentAtMax=.5\n\
                 Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n\
                 [Bullet]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
            ),
            &yr_formats::IniFile::default(),
        );
        let kinds = ["Bomber", "Rifle", "House"].map(String::from);
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 12, 8));
        sim.configure_target_rules(&kinds, &rules);
        sim.configure_suicides(&kinds, &rules);
        let centre = |c| Fix::from_int(c) + Fix::from_raw(128);
        sim.step(&[
            Command::Spawn {
                kind: 0,
                x: centre(2),
                y: centre(2),
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 75,
                armor: 0,
                weapon: yr_sim::WeaponSpec::trigger(&rules, "Bomb"),
            },
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::Spawn {
                kind: 1,
                x: centre(4),
                y: centre(2),
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: yr_sim::WeaponSpec::trigger(&rules, "Gun"),
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 6,
                y: 2,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
        ]);
        let ff = |sim: &Sim, sel: &[u32], cell: (i32, i32)| {
            frame_orders(
                crate::visibility::Sight::new(sim, true),
                UnitPositions::Animated(&Default::default()),
                &sel.iter().copied().collect(),
                (cell.0 as f32 + 0.5, cell.1 as f32 + 0.5).into(),
                false,
                true,
                false,
            )
        };
        // Force-fire bomber on bare ground emits AttackGround.
        let ground = ff(&sim, &[1], (5, 2));
        assert_eq!(ground.cursor, Kind::Attack);
        assert_eq!(
            ground.commands,
            [Command::AttackGround {
                id: 1,
                x: centre(5),
                y: centre(2)
            }]
        );
        // Force-fire non-suicide rifle on bare ground is blocked.
        let rifle_ground = ff(&sim, &[2], (5, 2));
        assert_eq!(rifle_ground.cursor, Kind::Blocked);
        assert!(rifle_ground.commands.is_empty());
        // Force-fire bomber on friendly unit or building emits Attack.
        let friend_unit = ff(&sim, &[1], (4, 2));
        assert_eq!(friend_unit.cursor, Kind::Attack);
        assert_eq!(friend_unit.commands, [Command::Attack { id: 1, target: 2 }]);
        let friend_bldg = ff(&sim, &[1], (6, 2));
        assert_eq!(friend_bldg.cursor, Kind::Attack);
        assert_eq!(friend_bldg.commands, [Command::Attack { id: 1, target: 3 }]);
        // Force-fire bomber on itself detonates in place via AttackGround.
        let self_det = ff(&sim, &[1], (2, 2));
        assert_eq!(self_det.cursor, Kind::Attack);
        assert_eq!(
            self_det.commands,
            [Command::AttackGround {
                id: 1,
                x: centre(2),
                y: centre(2)
            }]
        );

        sim.enable_ground_fire();
        let mixed = ff(&sim, &[1, 2], (5, 2));
        assert_eq!(mixed.cursor, Kind::Attack);
        assert_eq!(
            mixed.commands,
            [1, 2].map(|id| Command::AttackGround {
                id,
                x: centre(5),
                y: centre(2),
            })
        );
        let self_fire = ff(&sim, &[2], (4, 2));
        assert_eq!(self_fire.cursor, Kind::Blocked);
        assert!(self_fire.commands.is_empty());
    }

    #[test]
    fn airfield_return_click_and_prevent_attack_move() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nFlightLevel=1500\nReloadRate=.3\nPadAircraft=ORCA\n\
                 [BuildingTypes]\n0=GAAIRC\n\
                 [AircraftTypes]\n0=ORCA\n\
                 [VehicleTypes]\n0=MTNK\n\
                 [GAAIRC]\nFactory=AircraftType\nHelipad=yes\nUnitReload=yes\nNumberOfDocks=4\n\
                 [ORCA]\nDock=GAAIRC\nAmmo=1\nAirportBound=yes\nFighter=yes\nLandable=yes\n\
                 PreventAttackMove=yes\nSpeed=14\nROT=3\nStrength=150\n\
                 [MTNK]\nSpeed=6\nStrength=300",
            ),
            &yr_formats::IniFile::parse(
                "[GAAIRC]\nFoundation=3x2\nDockingOffset0=0,-128,0\nDockingOffset1=0,128,0\n\
                 DockingOffset2=256,-128,0\nDockingOffset3=256,128,0",
            ),
        );
        let kinds = ["GAAIRC".into(), "ORCA".into(), "MTNK".into()];
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        sim.configure_air(&kinds, &rules);
        sim.set_credits(10_000);
        sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 2,
                y: 2,
                w: 3,
                h: 2,
                hp: 600,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Airfield,
            },
            Command::Produce {
                factory: yr_sim::Factory::Aircraft,
                kind: 1,
                cost: 100,
                ticks: 1,
                product: yr_sim::Product::Unit(yr_sim::UnitSpec {
                    loco: Loco::Fly,
                    speed: Fix::from_raw(14 * 256 / 10),
                    hp: 150,
                    armor: 0,
                    weapon: None,
                    role: Role::Combat,
                }),
            },
            Command::Spawn {
                kind: 2,
                x: Fix::from_int(8),
                y: Fix::from_int(6),
                loco: Loco::Track,
                speed: Fix::from_raw(16),
                hp: 300,
                armor: 0,
                weapon: None,
            },
        ]);
        sim.step(&[]);
        let orca = sim
            .units()
            .iter()
            .find(|u| u.kind == 1)
            .expect("produced Harrier")
            .id;
        let tank = sim
            .units()
            .iter()
            .find(|u| u.kind == 2)
            .expect("spawned tank")
            .id;
        sim.step(&[Command::AssignOwner {
            id: tank,
            owner: OWNER_PLAYER,
        }]);
        // Lift the Harrier off the pad so it can be ordered back to its pad.
        sim.step(&[Command::Move {
            id: orca,
            x: Fix::from_int(10),
            y: Fix::from_int(4),
        }]);
        for _ in 0..25 {
            sim.step(&[]);
        }
        assert!(
            sim.units()
                .iter()
                .find(|u| u.id == orca)
                .unwrap()
                .altitude()
                > 0
        );

        // Clicking an owned matching airfield gives Enter + EnterBuilding.
        let back = orders(&sim, &[orca].into(), (3, 2), false, false);
        assert_eq!(back.cursor, Kind::Enter);
        assert_eq!(
            back.commands,
            [Command::EnterBuilding {
                id: orca,
                building: 1
            }]
        );

        // Attack-move ignores PreventAttackMove aircraft alone and in mixed selections.
        let only_air = orders(&sim, &[orca].into(), (12, 4), true, false);
        assert_eq!(only_air.cursor, Kind::Blocked);
        assert!(only_air.commands.is_empty());

        let mixed = orders(&sim, &[orca, tank].into(), (12, 4), true, false);
        assert_eq!(mixed.cursor, Kind::AttackMove);
        assert!(matches!(
            mixed.commands.as_slice(),
            [Command::AttackMove { id, .. }] if *id == tank
        ));
    }

    #[test]
    fn hover_vehicle_is_refused_by_tank_bunker_and_deactivated_unit_takes_no_orders() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=NATBNK\n1=GAROBO\n2=GAPOWR\n\
                 [VehicleTypes]\n0=ROBO\n\
                 [NATBNK]\nBunker=yes\nStrength=600\n\
                 [GAROBO]\nPowered=true\nTogglePower=yes\nPowersUnit=ROBO\nPower=-100\n\
                 [GAPOWR]\nPower=200\n\
                 [ROBO]\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 PoweredUnit=yes\nSpeed=10\n",
            ),
            &yr_formats::IniFile::parse(
                "[NATBNK]\nFoundation=2x2\n[GAROBO]\nFoundation=2x2\n[GAPOWR]\nFoundation=2x2\n",
            ),
        );
        let kinds: Vec<String> = ["NATBNK", "GAROBO", "GAPOWR", "ROBO"]
            .into_iter()
            .map(String::from)
            .collect();
        let mut sim = yr_sim::Sim::new(7);
        sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 20, 20));
        sim.configure_tank_bunkers(&kinds, &rules);
        sim.configure_powered(&kinds, &rules);
        sim.step(&[
            Command::PlaceBuilding {
                kind: 0,
                x: 6,
                y: 6,
                w: 2,
                h: 2,
                hp: 600,
                armor: 0,
                power: 0,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 1,
                x: 1,
                y: 1,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: -100,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 4,
                y: 1,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 200,
                owner: OWNER_PLAYER,
                role: Role::Combat,
            },
            Command::Spawn {
                kind: 3,
                x: Fix::from_int(3) + Fix::from_raw(128),
                y: Fix::from_int(7) + Fix::from_raw(128),
                loco: yr_sim::terrain::Loco::Hover,
                speed: Fix::from_raw(256),
                hp: 180,
                armor: 4,
                weapon: None,
            },
        ]);
        let robo = sim.units()[0].id;
        let ctrl = sim.buildings().iter().find(|b| b.kind == 1).unwrap().id;
        sim.step(&[Command::AssignOwner {
            id: robo,
            owner: OWNER_PLAYER,
        }]);
        let hover_bunker = orders(&sim, &[robo].into(), (6, 6), false, false);
        assert_eq!(hover_bunker.cursor, Kind::NoEnter);
        assert!(hover_bunker.commands.is_empty());

        let online_move = orders(&sim, &[robo].into(), (12, 7), false, false);
        assert_eq!(online_move.cursor, Kind::Move);
        assert_eq!(online_move.commands.len(), 1);

        sim.step(&[Command::Destroy { id: ctrl }]);
        assert!(sim.is_deactivated(robo));
        let offline_move = orders(&sim, &[robo].into(), (12, 7), false, false);
        assert_eq!(offline_move.cursor, Kind::Blocked);
        assert!(offline_move.commands.is_empty());
    }

    #[test]
    fn vehicle_boarding_cursors_follow_the_size_limit() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse(
                "[InfantryTypes]\n0=GI\n\
                 [VehicleTypes]\n0=LCRF\n1=HTK\n2=MTNK\n\
                 [GI]\nSize=1\n\
                 [LCRF]\nNaval=yes\nSpeedType=Hover\n\
                 Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 MovementZone=Amphibious\nPassengers=12\nSizeLimit=6\nSize=16\n\
                 [HTK]\nPassengers=5\nSizeLimit=2\nSize=3\n\
                 [MTNK]\nSize=3\n",
            ),
            &Default::default(),
        );
        let kinds: Vec<String> = ["GI", "LCRF", "HTK", "MTNK"]
            .into_iter()
            .map(String::from)
            .collect();
        let mut grid = yr_sim::TerrainGrid::new(0, 0, 16, 16);
        grid.cell_mut(10, 5).unwrap().ground = yr_sim::terrain::Ground::Water;
        let mut sim = Sim::new(5);
        sim.set_terrain(grid);
        sim.set_field_timing(vec![5; kinds.len()]);
        sim.configure_transports(&kinds, &rules);
        sim.configure_vehicle_transports(&kinds, &rules);
        let at = |x, y| {
            (
                Fix::from_int(x) + Fix::from_raw(128),
                Fix::from_int(y) + Fix::from_raw(128),
            )
        };
        let spawn = |sim: &mut Sim, kind: u16, x: i32, y: i32, loco| {
            let id = sim.next_id_peek();
            let (px, py) = at(x, y);
            sim.step(&[
                Command::Spawn {
                    kind,
                    x: px,
                    y: py,
                    loco,
                    speed: Fix::from_raw(256),
                    hp: 300,
                    armor: 0,
                    weapon: None,
                },
                Command::AssignOwner {
                    id,
                    owner: OWNER_PLAYER,
                },
            ]);
            id
        };
        let lcrf = spawn(&mut sim, 1, 5, 5, yr_sim::terrain::Loco::Hover);
        let htk = spawn(&mut sim, 2, 5, 8, yr_sim::terrain::Loco::Track);
        let mtnk = spawn(&mut sim, 3, 4, 5, yr_sim::terrain::Loco::Track);
        let water_lcrf = spawn(&mut sim, 1, 10, 5, yr_sim::terrain::Loco::Hover);

        // Tank can enter LCRF (Size 3 <= SizeLimit 6).
        let board_lcrf = orders(&sim, &[mtnk].into(), (5, 5), false, false);
        assert_eq!(board_lcrf.cursor, Kind::Enter);
        assert_eq!(
            board_lcrf.commands,
            vec![Command::Board {
                id: mtnk,
                carrier: lcrf
            }]
        );

        // Tank hovering over HTK (SizeLimit 2) gets plain Select, not NoEnter.
        let click_htk = orders(&sim, &[mtnk].into(), (5, 8), false, false);
        assert_eq!(click_htk.cursor, Kind::Select);
        assert_eq!(click_htk.select, Some(htk));

        // A transport on water comes ashore for the tank.
        let board_water = orders(&sim, &[mtnk].into(), (10, 5), false, false);
        assert_eq!(board_water.cursor, Kind::Enter);
        assert_eq!(
            board_water.commands,
            vec![Command::Board {
                id: mtnk,
                carrier: water_lcrf
            }]
        );
    }
}
