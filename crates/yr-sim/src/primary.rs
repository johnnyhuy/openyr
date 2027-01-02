//! Production belongs to the owner. Changing the host keeps queue progress.

use crate::terrain::{Flattens, Loco, Mover};
use crate::{Building, Factory, Role, Sim, OWNER_PLAYER};

fn factory_for(role: Role) -> Option<Factory> {
    Factory::ALL
        .into_iter()
        .find(|key| key.role() == role)
        .map(Factory::setup_host)
}

impl Building {
    pub fn accepts_rally(&self) -> bool {
        self.owner == OWNER_PLAYER
            && self.hp > 0
            && matches!(
                self.role,
                Role::Barracks | Role::WarFactory | Role::Shipyard
            )
    }

    pub fn factory(&self) -> Option<Factory> {
        factory_for(self.role)
    }
}

impl Sim {
    fn first_factory(&self, owner: u8, role: Role) -> Option<&Building> {
        self.buildings
            .iter()
            .find(|b| b.owner == owner && b.role == role && b.hp > 0 && b.packing.is_none())
    }

    pub fn production_host(&self, owner: u8, role: Role) -> Option<&Building> {
        let preferred = factory_for(role)
            .and_then(|key| {
                self.economies
                    .get(&owner)?
                    .primary
                    .get(&key)
                    .copied()
                    .flatten()
            })
            .and_then(|id| self.buildings.binary_search_by_key(&id, |b| b.id).ok())
            .map(|i| &self.buildings[i])
            .filter(|b| b.owner == owner && b.role == role && b.hp > 0 && b.packing.is_none());
        preferred.or_else(|| self.first_factory(owner, role))
    }

    pub fn is_primary_factory(&self, b: &Building) -> bool {
        if b.packing.is_some() {
            return false;
        }
        let Some(key) = b.factory() else { return false };
        if let Some(id) = self
            .economies
            .get(&b.owner)
            .and_then(|e| e.primary.get(&key))
        {
            return *id == Some(b.id);
        }
        self.first_factory(b.owner, b.role)
            .is_some_and(|host| host.id == b.id)
    }

    /// The player's factories, and buildings with a repair dock.
    pub fn takes_rally(&self, b: &Building) -> bool {
        b.accepts_rally() || (b.owner == OWNER_PLAYER && b.hp > 0 && self.bay(b.kind).is_some())
    }

    /// A hidden foundation must not change the cursor or reject the command.
    /// The actual unit plans around obstacles once its exit is clear.
    pub fn can_rally_to(&self, b: &Building, cell: (u16, u16)) -> bool {
        // Most of what a War Factory builds or a dock repairs drives over a
        // fence.
        let vehicles = b.role == Role::WarFactory || self.bay(b.kind).is_some();
        let flattens = if vehicles && self.has_crushers() {
            Flattens::Fences
        } else {
            Flattens::Nothing
        };
        self.rallies_at(b, cell, flattens)
    }

    /// A wall can go up on a rally point that is already set.
    pub(crate) fn keeps_rally_at(&self, b: &Building, cell: (u16, u16)) -> bool {
        self.rallies_at(b, cell, Flattens::Walls)
    }

    fn rallies_at(&self, b: &Building, (x, y): (u16, u16), flattens: Flattens) -> bool {
        if !self.takes_rally(b)
            || (x >= b.cell.0
                && x - b.cell.0 < b.size.0
                && y >= b.cell.1
                && y - b.cell.1 < b.size.1)
        {
            return false;
        }
        let loco = match b.role {
            Role::Barracks => Loco::Foot,
            Role::Shipyard => Loco::Ship,
            _ => self.bay(b.kind).map_or(Loco::Track, |bay| bay.loco()),
        };
        self.terrain
            .as_ref()
            .is_some_and(|g| g.passable_ignoring_buildings(Mover { loco, flattens }, x, y))
    }

    pub(super) fn set_rally(&mut self, id: u32, cell: Option<(u16, u16)>) {
        let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) else {
            return;
        };
        if cell.is_none_or(|c| self.can_rally_to(&self.buildings[i], c)) {
            self.buildings[i].rally = cell;
        }
    }

    pub(super) fn set_primary(&mut self, id: u32) {
        let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.id == id && b.owner == OWNER_PLAYER && b.hp > 0 && b.packing.is_none())
        else {
            return;
        };
        let Some(key) = b.factory() else { return };
        if !self.is_primary_factory(b) {
            self.economies
                .entry(OWNER_PLAYER)
                .or_default()
                .primary
                .insert(key, Some(id));
        }
    }

    /// An older building joining the base must not take over a live queue.
    pub(super) fn prepare_factory_capture(&mut self, role: Role, id: u32) {
        let Some(key) = factory_for(role) else { return };
        if let Some(current) = self.first_factory(OWNER_PLAYER, role).map(|b| b.id) {
            if id < current {
                self.economies
                    .entry(OWNER_PLAYER)
                    .or_default()
                    .primary
                    .entry(key)
                    .or_insert(Some(current));
            }
        }
    }

    /// Called after removing the building or changing its owner.
    pub(super) fn forget_factory(&mut self, owner: u8, role: Role, id: u32) {
        let Some(key) = factory_for(role) else { return };
        let first = self.first_factory(owner, role);
        let Some(first) = first else {
            if let Some(e) = self.economies.get_mut(&owner) {
                e.primary.remove(&key);
            }
            return;
        };
        let lost_primary = match self.economies.get(&owner).and_then(|e| e.primary.get(&key)) {
            Some(choice) => *choice == Some(id),
            None => id < first.id,
        };
        if lost_primary {
            self.economies
                .entry(owner)
                .or_default()
                .primary
                .insert(key, None);
        }
    }
}

#[cfg(test)]
mod tests;
