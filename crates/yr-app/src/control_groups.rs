//! Documented team keys with native timing and transient selection state.

use super::*;

const DOUBLE_PRESS: Duration = Duration::from_millis(400);
const NOTICE_TIME: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct ControlGroups {
    members: [BTreeSet<u32>; 10],
    // Most recent Shift+number additions board first. Other orders keep ID order.
    additions: std::collections::BTreeMap<u32, usize>,
    recalled: Option<(usize, Instant)>,
    notice: Option<(String, Instant)>,
}

#[derive(Default)]
struct Roster {
    field: BTreeSet<u32>,
    inside: BTreeSet<u32>,
}

impl Roster {
    fn new(sim: &yr_sim::Sim) -> Self {
        let owned = |u: &yr_sim::Unit| (u.owner == OWNER_PLAYER && u.hp > 0).then_some(u.id);
        Self {
            field: sim.units().iter().filter_map(owned).collect(),
            inside: sim.contained_units().filter_map(owned).collect(),
        }
    }
}

struct Activation {
    center: bool,
    recalled: bool,
}

impl ControlGroups {
    pub(super) fn number(&self, id: u32) -> Option<u8> {
        self.members
            .iter()
            .position(|group| group.contains(&id))
            .map(|i| digit(i) as u8)
    }

    /// Drop any unit that now belongs to another side from every number group.
    pub(super) fn retain_owned(&mut self, sim: &yr_sim::Sim) {
        if self.members.iter().all(BTreeSet::is_empty) {
            return;
        }
        let alien = |id: u32| {
            let units = sim.units();
            if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
                return units[i].owner != OWNER_PLAYER;
            }
            sim.contained_units()
                .chain(sim.parasite_units())
                .any(|u| u.id == id && u.owner != OWNER_PLAYER)
        };
        for group in &mut self.members {
            group.retain(|&id| !alien(id));
        }
        self.additions.retain(|&id, _| !alien(id));
    }

    fn activate(
        &mut self,
        index: usize,
        selected: &mut BTreeSet<u32>,
        owned: &Roster,
        control: bool,
        shift: bool,
        now: Instant,
    ) -> Activation {
        selected.retain(|id| owned.field.contains(id));
        for group in &mut self.members {
            group.retain(|id| {
                owned.inside.contains(id)
                    || (owned.field.contains(id) && !(control && selected.contains(id)))
            });
        }
        // Members inside a host keep their number but cannot receive orders.
        let members = &self.members[index];
        let available: BTreeSet<_> = members.intersection(&owned.field).copied().collect();
        if !control {
            if shift {
                self.additions.retain(|id, _| selected.contains(id));
                let next = self.additions.values().copied().max().unwrap_or(0) + 1;
                for &id in available.difference(selected) {
                    self.additions.insert(id, next);
                }
            } else {
                self.additions.clear();
            }
        }
        let mut center = false;
        let recalled = !control && !available.is_empty();
        let text = if control {
            self.members[index] = selected.clone();
            self.recalled = None;
            if selected.is_empty() {
                format!("Team {} cleared", digit(index))
            } else {
                format!(
                    "Assigned team {} ({} {})",
                    digit(index),
                    selected.len(),
                    if selected.len() == 1 { "unit" } else { "units" }
                )
            }
        } else if available.is_empty() {
            self.recalled = None;
            if !shift {
                selected.clear();
            }
            if members.is_empty() {
                format!("Team {} is empty", digit(index))
            } else {
                format!("Team {} has no units on the field", digit(index))
            }
        } else {
            center = !shift
                && *selected == available
                && self.recalled.is_some_and(|(last, at)| {
                    last == index && now >= at && now.duration_since(at) <= DOUBLE_PRESS
                });
            if !shift {
                selected.clear();
            }
            selected.extend(available);
            self.recalled = (!shift).then_some((index, now));
            format!(
                "{} team {} ({} {} selected)",
                if shift { "Added" } else { "Selected" },
                digit(index),
                selected.len(),
                if selected.len() == 1 { "unit" } else { "units" }
            )
        };
        self.notice = Some((text, now));
        Activation { center, recalled }
    }

    pub(super) fn reset_selection_order(&mut self) {
        self.additions.clear();
    }

    pub(super) fn order_boarders(&self, commands: &mut [Command]) {
        if self.additions.is_empty() || !matches!(commands.first(), Some(Command::Board { .. })) {
            return;
        }
        commands.sort_by_key(|cmd| {
            std::cmp::Reverse(match cmd {
                Command::Board { id, .. } => self.additions.get(id).copied().unwrap_or_default(),
                _ => 0,
            })
        });
    }

    pub(super) fn interrupt(&mut self) {
        self.recalled = None;
        self.notice = None;
    }

    pub(super) fn message(&self, now: Instant) -> Option<&str> {
        self.notice.as_ref().and_then(|(text, at)| {
            (now.saturating_duration_since(*at) < NOTICE_TIME).then_some(text.as_str())
        })
    }
}

/// A team goes by its key. The tenth one is on 0.
fn digit(index: usize) -> usize {
    (index + 1) % 10
}

fn slot(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::Digit1 => Some(0),
        KeyCode::Digit2 => Some(1),
        KeyCode::Digit3 => Some(2),
        KeyCode::Digit4 => Some(3),
        KeyCode::Digit5 => Some(4),
        KeyCode::Digit6 => Some(5),
        KeyCode::Digit7 => Some(6),
        KeyCode::Digit8 => Some(7),
        KeyCode::Digit9 => Some(8),
        KeyCode::Digit0 => Some(9),
        _ => None,
    }
}

impl App {
    /// Called by the live key handler; menus retain their own number input.
    pub(super) fn group_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        now: Instant,
    ) -> bool {
        let Some(index) = slot(code) else {
            return false;
        };
        if state != ElementState::Pressed || repeat || self.menu.visible() || !self.pointer.focused
        {
            return true;
        }
        let Some(session) = &self.session else {
            return true;
        };
        if session.outcome != Outcome::Ongoing {
            return true;
        }
        if self.super_key {
            self.groups.interrupt();
            self.view.dirty = true;
            return true;
        }
        let owned = Roster::new(&session.sim);
        let activation = self.groups.activate(
            index,
            &mut self.selected,
            &owned,
            self.control,
            self.shift,
            now,
        );
        self.order_feedback.clear();
        self.interrupt_type_press();
        self.cancel_pointer_action();
        self.end_click_modes();
        if activation.center {
            self.center_group();
        }
        if activation.recalled {
            self.selection_audio();
        }
        self.view.dirty = true;
        true
    }

    fn center_group(&mut self) {
        let (Some(map), Some(session)) = (&self.map, &self.session) else {
            return;
        };
        let points = session
            .sim
            .units()
            .iter()
            .filter(|u| {
                u.owner == yr_sim::OWNER_PLAYER && u.hp > 0 && self.selected.contains(&u.id)
            })
            .map(|u| {
                yr_app::interaction::ground_point(
                    map,
                    session.sim.terrain(),
                    session.animations.pose(u).0,
                )
            });
        let bounds = points.fold(None, |bounds, (x, y)| {
            Some(
                bounds.map_or((x, y, x, y), |(x0, y0, x1, y1): (f32, f32, f32, f32)| {
                    (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
                }),
            )
        });
        if let Some((x0, y0, x1, y1)) = bounds {
            let (width, height) = self.camera_size();
            self.view.cam_x =
                (x0 + x1) * 0.5 - width.saturating_sub(SIDEBAR_W) as f32 / (2.0 * self.view.zoom);
            self.view.cam_y = (y0 + y1) * 0.5 - height as f32 / (2.0 * self.view.zoom);
            self.camera.reset_pan_position(&self.view);
        }
    }
}

#[cfg(test)]
mod tests;
