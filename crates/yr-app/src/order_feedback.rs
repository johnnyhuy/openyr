//! Brief native match and tactical acknowledgements, outside the simulation.

use super::*;
use yr_app::{cursor::Kind, menu::options::AttackKey};
use yr_sim::GuardPost;

const LIFETIME: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
enum Target {
    Ground(f32, f32),
    Entity(u32),
}

struct Notice {
    text: String,
    marker: Option<(Target, [u8; 4])>,
    at: Instant,
}

#[derive(Default)]
pub(super) struct Feedback(Option<Notice>);

impl Feedback {
    pub(super) fn follow(&mut self, message: &'static str, now: Instant) {
        self.0 = Some(Notice {
            text: message.into(),
            marker: None,
            at: now,
        });
    }

    pub(super) fn unit_cycle(&mut self, position: usize, count: usize, now: Instant) {
        self.0 = Some(Notice {
            text: if count == 0 {
                "No units available".into()
            } else {
                format!("Next unit ({position}/{count})")
            },
            marker: None,
            at: now,
        });
    }

    pub(super) fn all_selection(&mut self, count: usize, now: Instant) {
        self.0 = Some(Notice {
            text: if count == 0 {
                "No units available".into()
            } else {
                format!(
                    "Selected all ({count} {})",
                    if count == 1 { "unit" } else { "units" }
                )
            },
            marker: None,
            at: now,
        });
    }

    pub(super) fn base_navigation(&mut self, available: bool, now: Instant) {
        self.0 = Some(Notice {
            text: if available {
                "Base centered"
            } else {
                "No construction yard available"
            }
            .into(),
            marker: None,
            at: now,
        });
    }

    pub(super) fn type_selection(&mut self, count: usize, now: Instant) {
        self.0 = Some(Notice {
            text: if count == 0 {
                "Select a unit to select its type".into()
            } else {
                format!(
                    "Type selection ({count} {})",
                    if count == 1 { "unit" } else { "units" }
                )
            },
            marker: None,
            at: now,
        });
    }

    pub(super) fn loaded(&mut self, text: String, now: Instant) {
        self.0 = Some(Notice {
            text,
            marker: None,
            at: now,
        });
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    fn current(&self, now: Instant) -> Option<&Notice> {
        self.0
            .as_ref()
            .filter(|n| now >= n.at && now.saturating_duration_since(n.at) < LIFETIME)
    }

    pub(super) fn expire(&mut self, now: Instant) -> bool {
        if self.0.is_some() && self.current(now).is_none() {
            self.clear();
            true
        } else {
            false
        }
    }

    fn record(&mut self, kind: Kind, commands: &[Command], cell: (f32, f32), now: Instant) {
        // The badge, rally line or change in posture shows the result.
        if matches!(
            commands,
            [Command::SetPrimary { .. } | Command::SetRally { .. } | Command::SetStance { .. }]
        ) {
            self.clear();
            return;
        }
        let target = commands.first().and_then(|command| match *command {
            Command::Move { x, y, .. }
            | Command::AttackMove { x, y, .. }
            | Command::AttackGround { x, y, .. } => Some(Target::Ground(
                x.raw() as f32 / 256.0,
                y.raw() as f32 / 256.0,
            )),
            Command::HarvestAt { cell: (x, y), .. }
            | Command::Undeploy {
                destination: Some((x, y)),
                ..
            } => Some(Target::Ground(f32::from(x) + 0.5, f32::from(y) + 0.5)),
            Command::Guard {
                post: Some(GuardPost::Place(x, y)),
                ..
            } => Some(Target::Ground(
                x.raw() as f32 / 256.0,
                y.raw() as f32 / 256.0,
            )),
            Command::Guard {
                post: Some(GuardPost::Object(target)),
                ..
            }
            | Command::Attack { target, .. }
            | Command::RepairVehicle { target, .. }
            | Command::Board {
                carrier: target, ..
            } => Some(Target::Entity(target)),
            _ => None,
        });
        let (text, marker) = if commands.is_empty() {
            (
                match kind {
                    Kind::NoRepair | Kind::NoVehicleRepair => "Cannot repair here",
                    Kind::NoEnter => "Cannot enter here",
                    Kind::NoDeploy => "Cannot deploy here",
                    _ => "No selected unit can act here",
                }
                .into(),
                Some((
                    Target::Ground(cell.0.floor() + 0.5, cell.1.floor() + 0.5),
                    ENEMY_COL,
                )),
            )
        } else {
            let (name, color) = match kind {
                Kind::Attack => ("Attack", ENEMY_COL),
                Kind::AttackMove => ("Attack-move", [255, 220, 64, 255]),
                Kind::Demolish => ("Plant charge", ENEMY_COL),
                Kind::IvanBomb => ("Plant bomb", ENEMY_COL),
                Kind::Disarm => ("Remove bomb", PLAYER_COL),
                Kind::Guard => ("Guard", PLAYER_COL),
                Kind::Harvest => ("Harvest", PLAYER_COL),
                Kind::Deploy => ("Deploy", PLAYER_COL),
                Kind::EngineerRepair
                    if matches!(commands.first(), Some(Command::RepairVehicle { .. })) =>
                {
                    ("Repair vehicle", PLAYER_COL)
                }
                Kind::EngineerRepair => ("Repair building", PLAYER_COL),
                Kind::Enter if matches!(commands.first(), Some(Command::Engineer { .. })) => {
                    ("Capture building", PLAYER_COL)
                }
                Kind::Enter if matches!(commands.first(), Some(Command::Board { .. })) => {
                    ("Board transport", PLAYER_COL)
                }
                Kind::Enter => ("Enter building", PLAYER_COL),
                Kind::Blocked
                    if matches!(commands.first(), Some(Command::EnterBuilding { .. })) =>
                {
                    ("Approach building", PLAYER_COL)
                }
                Kind::Evacuate => ("Evacuate", PLAYER_COL),
                _ => ("Move", PLAYER_COL),
            };
            (
                if matches!(commands, [Command::Unload { .. }]) {
                    "Unload ordered".into()
                } else if kind == Kind::Evacuate {
                    "Evacuation ordered".into()
                } else {
                    order_text(name, commands.len())
                },
                target.map(|target| (target, color)),
            )
        };
        self.0 = Some(Notice {
            text,
            marker,
            at: now,
        });
    }

    pub(super) fn message(&self, now: Instant) -> Option<&str> {
        self.current(now).map(|n| n.text.as_str())
    }
}

fn order_text(name: &str, count: usize) -> String {
    format!(
        "{name} order sent ({count} {})",
        if count == 1 { "unit" } else { "units" }
    )
}

impl App {
    pub(super) fn acknowledge_placement_order(
        &mut self,
        command: Option<&Command>,
        cell: (f32, f32),
        now: Instant,
    ) {
        let (text, point, color) = match command {
            Some(Command::PlaceProduced { kind, x, y }) => {
                let (w, h) = self
                    .session
                    .as_ref()
                    .and_then(|s| s.buildables.get(usize::from(*kind)))
                    .and_then(|b| b.footprint())
                    .unwrap_or((1, 1));
                (
                    "Placement order sent",
                    (
                        f32::from(*x) + f32::from(w) / 2.0,
                        f32::from(*y) + f32::from(h) / 2.0,
                    ),
                    PLAYER_COL,
                )
            }
            None if self.placing.is_some() => {
                if !self.menu.muted {
                    if let (Some(audio), Some(session)) = (&mut self.audio, &self.session) {
                        audio.placement_rejected(session.sim.tick());
                    }
                }
                (
                    "Cannot place here",
                    (cell.0.floor() + 0.5, cell.1.floor() + 0.5),
                    ENEMY_COL,
                )
            }
            _ => return,
        };
        self.groups.interrupt();
        self.order_feedback.0 = Some(Notice {
            text: text.into(),
            marker: Some((Target::Ground(point.0, point.1), color)),
            at: now,
        });
    }

    pub(super) fn acknowledge_service_order(
        &mut self,
        command: Option<&Command>,
        cell: (f32, f32),
        now: Instant,
    ) {
        let (text, marker) = match command {
            Some(Command::Repair { id, spec }) => (
                if spec.is_some() {
                    "Repair order sent"
                } else {
                    "Cancel repair order sent"
                },
                (Target::Entity(*id), PLAYER_COL),
            ),
            Some(Command::Sell { id, .. }) => {
                ("Sell order sent", (Target::Entity(*id), PLAYER_COL))
            }
            None => {
                let text = match self.service_mode {
                    ServiceMode::Repair => "Cannot repair here",
                    ServiceMode::Sell => "Cannot sell here",
                    ServiceMode::None => return,
                };
                (
                    text,
                    (
                        Target::Ground(cell.0.floor() + 0.5, cell.1.floor() + 0.5),
                        ENEMY_COL,
                    ),
                )
            }
            _ => return,
        };
        self.groups.interrupt();
        self.order_feedback.0 = Some(Notice {
            text: text.into(),
            marker: Some(marker),
            at: now,
        });
    }

    pub(super) fn acknowledge_production_order(
        &mut self,
        command: Option<&Command>,
        right: bool,
        now: Instant,
    ) {
        let text = match command {
            Some(Command::Produce { .. }) => "Build order sent",
            Some(Command::HoldProduce { held: true, .. }) => "Production held",
            Some(Command::HoldProduce { held: false, .. }) => "Production resumed",
            Some(Command::CancelProduce { .. }) => "Build order cancelled",
            None if !right => "Cannot build here",
            _ => return,
        };
        self.groups.interrupt();
        self.order_feedback.0 = Some(Notice {
            text: text.into(),
            marker: None,
            at: now,
        });
    }

    pub(super) fn acknowledge_placement_start(&mut self, now: Instant) {
        self.groups.interrupt();
        self.order_feedback.0 = Some(Notice {
            text: "Select a location to place the structure".into(),
            marker: None,
            at: now,
        });
    }

    pub(super) fn acknowledge_radar_order(
        &mut self,
        commands: &[Command],
        cell: (f32, f32),
        attack_move: bool,
        now: Instant,
    ) {
        self.groups.interrupt();
        self.order_feedback.record(
            if attack_move {
                Kind::AttackMove
            } else {
                Kind::Move
            },
            commands,
            cell,
            now,
        );
    }

    pub(super) fn acknowledge_order(
        &mut self,
        action: &yr_app::interaction::Action,
        pos: (f64, f64),
        now: Instant,
    ) {
        if let Some(cell) = self.window_to_cell(pos) {
            self.groups.interrupt();
            self.order_feedback
                .record(action.cursor, &action.commands, cell, now);
        }
    }

    pub(super) fn is_unit_order_key(&self, code: KeyCode) -> bool {
        !self.super_key
            && !self.alt_key
            && match code {
                KeyCode::KeyS => true,
                KeyCode::KeyH => self.control && !self.shift,
                KeyCode::KeyD => !self.control && !self.shift,
                // A player who has put Attack Move on G keeps it there.
                KeyCode::KeyG => {
                    !self.control && !self.shift && self.menu.settings.attack_key != AttackKey::G
                }
                KeyCode::KeyX | KeyCode::KeyC => !self.control && !self.shift,
                _ => false,
            }
    }

    /// Shared with the live keyboard handler. Repeats and inactive matches do nothing.
    pub(super) fn unit_order_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        now: Instant,
    ) -> bool {
        if matches!(code, KeyCode::KeyG | KeyCode::KeyX | KeyCode::KeyC)
            && self.is_unit_order_key(code)
        {
            self.posture_key(code, state, repeat, now);
            return true;
        }
        if !matches!(code, KeyCode::KeyS | KeyCode::KeyH | KeyCode::KeyD) {
            return false;
        }
        if state != ElementState::Pressed || repeat || self.menu.visible() || !self.pointer.focused
        {
            return true;
        }
        // Bare H belongs to base navigation; Ctrl+H retains the native order.
        if !self.is_unit_order_key(code) {
            return true;
        }
        let Some(session) = &self.session else {
            return true;
        };
        if session.outcome != Outcome::Ongoing {
            return true;
        }
        if code == KeyCode::KeyS {
            let before = self.pending.len();
            self.pending.retain(|cmd| match cmd {
                Command::Undeploy { id, .. } => !self.selected.contains(id),
                _ => true,
            });
            if self.pending.len() != before {
                self.order_feedback.clear();
                self.view.dirty = true;
                if !session
                    .sim
                    .buildings()
                    .iter()
                    .any(|b| b.packing.is_some() && self.selected.contains(&b.id))
                {
                    return true;
                }
            }
        }
        let harvest = code == KeyCode::KeyH;
        let mut blocked_deployment = false;
        let mut changing_stance = false;
        let mut blocked_evacuation = false;
        let mut blocked_unload = false;
        let mut commands: Vec<_> = session
            .sim
            .units()
            .iter()
            .filter(|u| {
                u.owner == yr_sim::OWNER_PLAYER
                    && u.hp > 0
                    && self.selected.contains(&u.id)
                    && (!harvest || u.role == yr_sim::Role::Harvester)
            })
            .filter_map(|u| match code {
                KeyCode::KeyH => Some(Command::Harvest { id: u.id }),
                KeyCode::KeyD => {
                    if !session.sim.passengers(u.id).is_empty() {
                        let can_unload = session.sim.can_unload(u);
                        blocked_unload |= !can_unload;
                        return can_unload.then_some(Command::Unload { id: u.id });
                    }
                    let command = session.deploy(u.id);
                    changing_stance |= command.is_none() && u.infantry_phase().is_some();
                    blocked_deployment |= command.is_none()
                        && matches!(
                            u.loco,
                            yr_sim::terrain::Loco::Track | yr_sim::terrain::Loco::Hover
                        )
                        && session.supports_deployment(u.kind);
                    command
                }
                _ => Some(Command::Stop { id: u.id }),
            })
            .collect();
        if code == KeyCode::KeyS {
            commands.extend(
                session
                    .sim
                    .buildings()
                    .iter()
                    .filter(|b| {
                        self.selected.contains(&b.id)
                            && (b.packing.is_some() || session.sim.can_evacuate(b) || b.rally.is_some()
                                || self.pending.iter().any(|cmd| matches!(cmd, Command::SetRally { id, .. } if *id == b.id)))
                    })
                    .map(|b| Command::Stop { id: b.id }),
            );
        }
        if code == KeyCode::KeyD {
            for b in session
                .sim
                .buildings()
                .iter()
                .filter(|b| self.selected.contains(&b.id) && b.hp > 0)
            {
                if !session.sim.occupants(b.id).is_empty() {
                    if session.sim.can_evacuate(b) {
                        commands.push(Command::Evacuate { building: b.id });
                    } else {
                        blocked_evacuation = true;
                    }
                } else if session.sim.bunker_occupant(b.id).is_some() {
                    if session.sim.can_evacuate_bunker(b) {
                        commands.push(Command::Evacuate { building: b.id });
                    } else {
                        blocked_evacuation = true;
                    }
                } else if b.owner == yr_sim::OWNER_PLAYER {
                    commands.extend(session.undeploy(b.id));
                }
            }
        }
        let text = if commands.is_empty() {
            if blocked_deployment && !self.menu.muted {
                if let Some(audio) = &mut self.audio {
                    audio.placement_rejected(session.sim.tick());
                }
            }
            match code {
                KeyCode::KeyH => "Select a harvester to harvest",
                KeyCode::KeyD if blocked_unload => "No space to unload",
                KeyCode::KeyD if blocked_evacuation => "Cannot evacuate this building",
                KeyCode::KeyD if changing_stance => "Infantry already changing position",
                KeyCode::KeyD => "No selected vehicle can deploy here",
                _ => "Select a unit to stop",
            }
            .into()
        } else if matches!(commands.as_slice(), [Command::Evacuate { .. }]) {
            "Evacuation ordered".into()
        } else {
            if code == KeyCode::KeyS && !self.menu.muted {
                if let Some(audio) = &mut self.audio {
                    audio.stop_order(session.sim.tick());
                }
            }
            let order = match code {
                KeyCode::KeyH => "Harvest",
                KeyCode::KeyD if commands.iter().all(|c| matches!(c, Command::Unload { .. })) => {
                    "Unload"
                }
                KeyCode::KeyD => "Deploy",
                _ => "Stop",
            };
            order_text(order, commands.len())
        };
        self.groups.interrupt();
        self.cancel_pointer_action();
        self.end_click_modes();
        if !commands.is_empty()
            && commands
                .iter()
                .all(|c| matches!(c, Command::SetStance { .. }))
        {
            self.order_feedback.clear();
        } else {
            self.order_feedback.0 = Some(Notice {
                text,
                marker: None,
                at: now,
            });
        }
        self.pending.extend(commands);
        self.view.dirty = true;
        true
    }

    /// G puts the selection on guard where it stands, X scatters it, and C is
    /// for every soldier of the player.
    fn posture_key(&mut self, code: KeyCode, state: ElementState, repeat: bool, now: Instant) {
        let inactive = state != ElementState::Pressed || repeat || !self.pointer.focused;
        let Some(session) = self.session.as_ref().filter(|_| !inactive) else {
            return;
        };
        if session.outcome != Outcome::Ongoing {
            return;
        }
        let sim = &session.sim;
        let selected = (sim.units().iter())
            .filter(|u| u.owner == yr_sim::OWNER_PLAYER && self.selected.contains(&u.id));
        let (commands, text, sound): (Vec<_>, _, _) = match code {
            KeyCode::KeyG => (
                (selected.filter(|u| sim.can_guard(u)))
                    .map(|u| Command::Guard {
                        id: u.id,
                        post: None,
                    })
                    .collect(),
                ("Guard", "No selected unit can guard"),
                Some("GuardSound"),
            ),
            KeyCode::KeyX => (
                (selected.filter(|u| sim.can_scatter(u)))
                    .map(|u| Command::Scatter { id: u.id })
                    .collect(),
                ("Scatter", "No selected unit can scatter"),
                Some("ScatterSound"),
            ),
            // The cheer itself is heard when it happens.
            _ => (
                sim.can_cheer()
                    .then_some(Command::Cheer)
                    .into_iter()
                    .collect(),
                ("", "Nobody can cheer now"),
                None,
            ),
        };
        let text = match commands.as_slice() {
            [] => text.1.into(),
            [Command::Cheer] => "Cheer".into(),
            orders => order_text(text.0, orders.len()),
        };
        if let Some(key) = sound.filter(|_| !commands.is_empty() && !self.menu.muted) {
            if let Some(audio) = &mut self.audio {
                audio.keyboard_order(session.sim.tick(), key);
            }
        }
        self.groups.interrupt();
        self.cancel_pointer_action();
        self.end_click_modes();
        self.order_feedback.loaded(text, now);
        self.pending.extend(commands);
        self.view.dirty = true;
    }

    pub(super) fn draw_order_marker(&self, frame: &mut [u8], size: (u32, u32), now: Instant) {
        let Some((target, color)) = self.order_feedback.current(now).and_then(|n| n.marker) else {
            return;
        };
        let (Some(map), Some(session)) = (&self.map, &self.session) else {
            return;
        };
        let cell = match target {
            Target::Ground(x, y) => Some((x, y)),
            Target::Entity(id) => session
                .sight()
                .contact(id)
                .map(|target| target.displayed_position(&session.animations)),
        };
        let Some(cell) = cell else { return };
        let (x, y) = yr_app::interaction::ground_point(map, session.sim.terrain(), cell);
        let (x, y) = self.camera.screen_point(&self.view, (x, y));
        if !x.is_finite()
            || !y.is_finite()
            || x < -16.0
            || y < -16.0
            || x >= size.0.saturating_sub(SIDEBAR_W) as f32 + 16.0
            || y >= size.1 as f32 + 16.0
        {
            return;
        }
        draw_diamond(frame, size, (x, y), 14.0, [0, 0, 0, 255], None);
        draw_diamond_outline(frame, size.0, size.1, x, y, 12.0, color);
        draw_diamond_outline(frame, size.0, size.1, x, y, 8.0, color);
    }
}

/// Clip work to the visible major axis. Dashes keep their phase when the camera pans.
pub(super) fn draw_rally_line(
    frame: &mut [u8],
    size: (u32, u32),
    from: (f32, f32),
    to: (f32, f32),
    tick: u64,
) {
    draw_dashed_line(frame, size, from, to, tick, [240, 248, 64, 255]);
}

pub(super) fn draw_dashed_line(
    frame: &mut [u8],
    size: (u32, u32),
    from: (f32, f32),
    to: (f32, f32),
    tick: u64,
    color: [u8; 4],
) {
    draw_world_line(frame, size, from, to, color, Some(tick));
}

pub(super) fn draw_world_line(
    frame: &mut [u8],
    size: (u32, u32),
    from: (f32, f32),
    to: (f32, f32),
    color: [u8; 4],
    dash_tick: Option<u64>,
) {
    // Bound intermediate products even for invalid camera coordinates.
    if ![from.0, from.1, to.0, to.1]
        .iter()
        .all(|v| v.abs() <= 1.0e9)
    {
        return;
    }
    let width = size.0.saturating_sub(SIDEBAR_W);
    let (x, y) = (from.0.round() as i64, from.1.round() as i64);
    let (dx, dy) = (to.0.round() as i64 - x, to.1.round() as i64 - y);
    let steep = dy.abs() > dx.abs();
    let (start, delta, limit) = if steep {
        (y, dy, size.1)
    } else {
        (x, dx, width)
    };
    if delta == 0 || limit == 0 {
        return;
    }
    let low = start.min(start + delta).max(0);
    let high = start.max(start + delta).min(i64::from(limit) - 1);
    let thickness = if dash_tick.is_some() { 3 } else { 1 };
    for axis in low..=high {
        let step = (axis - start).abs();
        if dash_tick.is_some_and(|tick| (step - (tick % 8) as i64).rem_euclid(8) >= 5) {
            continue;
        }
        let along = |d: i64| (d * step + d.signum() * (delta.abs() / 2)) / delta.abs();
        let (px, py) = (x + along(dx), y + along(dy));
        for offset in 0..thickness {
            let (cx, cy) = if steep {
                (px + offset, py)
            } else {
                (px, py + offset)
            };
            if !(0..i64::from(width)).contains(&cx) || !(0..i64::from(size.1)).contains(&cy) {
                continue;
            }
            let index = (cy as usize * size.0 as usize + cx as usize) * 4;
            let colour = if offset == 2 { [0, 0, 0, 255] } else { color };
            frame[index..index + 4].copy_from_slice(&colour);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod production_tests;

#[cfg(test)]
mod radar_tests;

#[cfg(test)]
mod service_tests;

#[cfg(test)]
mod placement_tests;
