//! Production belongs to the owner. Changing the host keeps queue progress.

use crate::{Building, Factory, Role, Sim, OWNER_PLAYER};

fn factory_for(role: Role) -> Option<Factory> {
    Factory::ALL
        .into_iter()
        .find(|key| key.role() == role)
        .map(Factory::setup_host)
}

impl Building {
    pub fn factory(&self) -> Option<Factory> {
        factory_for(self.role)
    }
}

impl Sim {
    fn first_factory(&self, owner: u8, role: Role) -> Option<&Building> {
        self.buildings
            .iter()
            .find(|b| b.owner == owner && b.role == role && b.hp > 0)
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
            .filter(|b| b.owner == owner && b.role == role && b.hp > 0);
        preferred.or_else(|| self.first_factory(owner, role))
    }

    pub fn is_primary_factory(&self, b: &Building) -> bool {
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

    pub(super) fn set_primary(&mut self, id: u32) {
        let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.id == id && b.owner == OWNER_PLAYER && b.hp > 0)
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
