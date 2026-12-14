//! Native target previews derived from the same resolver as world clicks.
use super::unit_status::draw_brackets;
use super::*;
use yr_app::cursor::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Target {
    id: u32,
    color: [u8; 4],
}

impl App {
    fn current_attack_targets(&self) -> BTreeSet<u32> {
        let Some(session) = &self.session else {
            return BTreeSet::new();
        };
        if !self.pointer.focused
            || self.menu.visible()
            || session.outcome != Outcome::Ongoing
            || self.placing.is_some()
            || self.service_mode != ServiceMode::None
        {
            return BTreeSet::new();
        }
        session
            .sim
            .units()
            .iter()
            .filter(|u| {
                self.selected.contains(&u.id)
                    && u.owner == yr_sim::OWNER_PLAYER
                    && u.hp > 0
                    && u.weapon.is_some_and(|w| w.damage > 0)
            })
            .filter_map(|u| u.attack)
            .filter(|id| {
                session
                    .sim
                    .units()
                    .iter()
                    .any(|u| u.id == *id && u.hp > 0 && u.owner != yr_sim::OWNER_PLAYER)
                    || session
                        .sim
                        .buildings()
                        .iter()
                        .any(|b| b.id == *id && b.hp > 0 && b.owner != yr_sim::OWNER_PLAYER)
            })
            .collect()
    }

    pub(super) fn draw_attack_targets(&self, frame: &mut [u8], size: (u32, u32)) {
        for id in self.current_attack_targets() {
            self.draw_target_status(
                frame,
                size,
                Target {
                    id,
                    color: ENEMY_COL,
                },
                false,
            );
        }
    }

    fn hover_target(&self, size: (u32, u32)) -> Option<Target> {
        if !self.pointer.active(size, self.cursor)
            || self.menu.visible()
            || self.in_sidebar(self.cursor)
            || self.world_pointer_busy()
            || self.placing.is_some()
            || self.edge_cursor(size).is_some()
            || self.session.as_ref()?.outcome != Outcome::Ongoing
        {
            return None;
        }
        let action = self.world_action(self.cursor)?;
        if self.service_mode != ServiceMode::None {
            let id = action.service_target?;
            return Some(Target {
                id,
                color: if action.commands.is_empty() {
                    ENEMY_COL
                } else {
                    PLAYER_COL
                },
            });
        }
        if let Some(id) = action.select {
            return Some(Target {
                id,
                color: PLAYER_COL,
            });
        }
        // Shift alone routes the click to additive selection instead of orders.
        if self.shift && !self.control {
            return None;
        }
        if let Some(Command::EnterBuilding { building, .. } | Command::Evacuate { building }) =
            action.commands.first()
        {
            return Some(Target {
                id: *building,
                color: PLAYER_COL,
            });
        }
        if action.cursor == Kind::Attack {
            if let Some(Command::Attack { target, .. }) = action.commands.first() {
                return Some(Target {
                    id: *target,
                    color: ENEMY_COL,
                });
            }
        }
        None
    }

    pub(super) fn draw_hover_target(&self, frame: &mut [u8], size: (u32, u32)) {
        let Some(target) = self.hover_target(size) else {
            return;
        };
        self.draw_target_status(frame, size, target, true);
        let now = Instant::now();
        if self.service_mode != ServiceMode::None
            || target.color != PLAYER_COL
            || self.order_feedback.message(now).is_some()
            || self.groups.message(now).is_some()
        {
            return;
        }
        let Some(session) = &self.session else { return };
        let Some(b) = session.sim.buildings().iter().find(|b| b.id == target.id) else {
            return;
        };
        if let Some(capacity) = session.sim.garrison_capacity(b) {
            let count = session.sim.occupants(b.id).len();
            let verb = if self.selected.is_empty() {
                "Evacuate"
            } else {
                "Enter building"
            };
            yr_app::interaction::draw_feedback(
                frame,
                size.0,
                size.1,
                session,
                &format!("{verb} ({count}/{capacity})"),
            );
        }
    }

    fn draw_target_status(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        target: Target,
        show_health: bool,
    ) {
        let (Some(map), Some(session)) = (&self.map, &self.session) else {
            return;
        };
        let object = session
            .sim
            .units()
            .iter()
            .find(|u| u.id == target.id && u.hp > 0 && session.sight().unit(u))
            .map(|u| {
                (
                    (u.x, u.y),
                    (14.0 * self.view.zoom).max(5.0),
                    hp_frac(u.hp, u.max_hp),
                    session.unit_indicator(u.kind),
                )
            })
            .or_else(|| {
                session
                    .sim
                    .buildings()
                    .iter()
                    .find(|b| b.id == target.id && b.hp > 0 && session.sight().building(b))
                    .map(|b| {
                        (
                            b.centre(),
                            ((f32::from(b.size.0) + f32::from(b.size.1)) * 15.0
                                / map.scale.max(1) as f32
                                * self.view.zoom)
                                .max(8.0),
                            hp_frac(b.hp, b.max_hp),
                            None,
                        )
                    })
            });
        let Some(((x, y), half, health, indicator)) = object else {
            return;
        };
        let (x, y) = yr_app::interaction::ground_point(
            map,
            session.sim.terrain(),
            (x.raw() as f32 / 256.0, y.raw() as f32 / 256.0),
        );
        let center = (
            (x - self.view.cam_x) * self.view.zoom,
            (y - self.view.cam_y) * self.view.zoom,
        );
        draw_brackets(frame, size, center, half.max(8.0) + 6.0, target.color);
        if show_health {
            if let Some(indicator) = indicator {
                let scale = self.view.zoom / map.scale.max(1) as f32;
                indicator.draw(frame, size, center, scale, health, false);
                return;
            }
            unit_status::draw_health(
                frame,
                size,
                (center.0, center.1 - (half.max(8.0) + 6.0) * 0.5 - 6.0),
                half * 2.0,
                health,
            );
        }
    }
}

#[cfg(test)]
fn retail_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let path =
        PathBuf::from(std::env::var_os("HOME")?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    path.is_dir().then_some(path)
}

// These retail input fixtures exercise attacks on contacts away from the
// starting base. Keep the scout outside the target's picking cell.
#[cfg(test)]
pub(crate) fn scout_contacts_for_fixture(session: &mut Session, targets: &[u32]) {
    use yr_sim::{terrain::Loco, OWNER_PLAYER};

    let sim = &mut session.sim;
    let Some(sight) = sim.exploration_sight() else {
        return;
    };
    let mut sight = sight.to_vec();
    let kind = sim
        .units()
        .iter()
        .find(|u| u.owner == OWNER_PLAYER)
        .unwrap()
        .kind;
    sight.resize(sight.len().max(usize::from(kind) + 1), 0);
    sight[usize::from(kind)] = yr_sim::exploration::MAX_SIGHT;
    let grid = sim.terrain().unwrap();
    let mut commands = Vec::new();
    for (index, &target) in targets.iter().enumerate() {
        let (x, y) = sim.target_pos(target).unwrap();
        let (x, y) = (x.to_int_floor(), y.to_int_floor());
        let (x, y) = (5..=12)
            .flat_map(|d| [(x + d, y), (x - d, y), (x, y + d), (x, y - d)])
            .filter_map(|(x, y)| Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?)))
            .find(|&(x, y)| grid.cell(x, y).is_some())
            .expect("retail target has nearby terrain for a scout");
        commands.extend([
            Command::Spawn {
                kind,
                x: Fix::from_int(i32::from(x)),
                y: Fix::from_int(i32::from(y)),
                loco: Loco::Fly,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: sim.next_id_peek() + u32::try_from(index).unwrap(),
                owner: OWNER_PLAYER,
            },
        ]);
    }
    sim.enable_exploration(sight);
    sim.step(&commands);
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::radar_order_scene;

#[cfg(test)]
mod current_tests;
