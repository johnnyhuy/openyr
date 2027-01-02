//! Manual orders and the automatic gathering loop share one destination.
use crate::{garrison, Harvest, PlayerSight, Role, Sim, Unit, OWNER_PLAYER};

#[cfg(test)]
mod reachable_tests;
#[cfg(test)]
mod refinery_tests;
#[cfg(test)]
mod tests;

impl Unit {
    pub(super) fn finish_harvest(&mut self) {
        self.harvest = Harvest::Idle;
        self.resume_ore = None;
        self.refinery = None;
    }

    pub(super) fn cancel_harvest(&mut self) {
        if self.harvest != Harvest::Idle || self.refinery.is_some() {
            self.finish_harvest();
            garrison::stop_entry(self);
        }
    }
}

/// Ticks a harvester waits before it looks for ore again. It looks on the
/// tick after them.
pub(crate) const ORE_WAIT_TICKS: u32 = 150;

impl Sim {
    /// Send gatherers to ore they can reach in new matches. Older saves
    /// omit the flag and keep choosing by distance alone.
    pub fn enable_reachable_ore(&mut self) {
        self.reachable_ore = true;
    }

    pub fn uses_reachable_ore(&self) -> bool {
        self.reachable_ore
    }

    pub(super) fn order_harvest(&mut self, id: u32, cell: Option<(u16, u16)>, sight: PlayerSight) {
        let Some(i) = self
            .units
            .iter()
            .position(|u| u.id == id && u.hp > 0 && u.role == Role::Harvester)
        else {
            return;
        };
        let u = &self.units[i];
        if let Some(cell) = cell {
            let routes = if u.owner == OWNER_PLAYER {
                self.player_routes(sight)
            } else {
                self.routes()
            };
            if !routes.can_harvest_at(u, cell) {
                return;
            }
            // Repeating a click must not restart a turn or the loading timer.
            match u.harvest {
                Harvest::ToOre(x, y) if cell == (x, y) => return,
                Harvest::Loading(_) if cell == garrison::cell(u) => return,
                Harvest::ToRefinery(..) | Harvest::Unloading(_) => {
                    self.units[i].resume_ore = Some(cell);
                    return;
                }
                _ => {}
            }
        } else if !matches!(u.harvest, Harvest::Idle | Harvest::Waiting(_)) {
            return;
        }
        let full = u.bails >= self.carry_limit(i);
        let Some(u) = self.interrupt_unit(id) else {
            return;
        };
        garrison::stop_entry(u);
        u.guard = None;
        u.set_attack_target(None);
        u.attack_ground = None;
        u.cancel_salvo();
        if full {
            u.resume_ore = cell;
            u.harvest = Harvest::ToRefinery(u16::MAX, u16::MAX);
        } else {
            let (x, y) = cell.unwrap_or((u16::MAX, u16::MAX));
            u.harvest = Harvest::ToOre(x, y);
        }
    }

    /// Send a loaded gatherer home without a new gathering trip. This is
    /// the same state the harvest order enters for a full load, so the
    /// delivery itself follows the ordinary loop.
    pub(super) fn order_return_to_refinery(&mut self, id: u32) {
        let Some(u) = self.interrupt_unit(id) else {
            return;
        };
        garrison::stop_entry(u);
        u.guard = None;
        u.set_attack_target(None);
        u.attack_ground = None;
        u.cancel_salvo();
        u.resume_ore = None;
        u.harvest = Harvest::ToRefinery(u16::MAX, u16::MAX);
    }
}
