//! Infantry inside a structure keep their identities but leave the ground unit list.
use crate::{
    beside_footprint, path, terrain::Loco, Building, Event, Fix, Harvest, Role, Sim, Unit,
    OWNER_NEUTRAL, OWNER_PLAYER,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GarrisonType {
    Ineligible,
    Infantry,
    Building(u8),
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Garrisons {
    pub types: Vec<GarrisonType>,
    // A slot is reserved while a unit walks to the perimeter.
    pub orders: BTreeMap<u32, u32>,
    pub inside: BTreeMap<u32, Vec<Unit>>,
}

impl Garrisons {
    pub(crate) fn empty(&self) -> bool {
        self.types.is_empty() && self.inside.is_empty() && self.orders.is_empty()
    }
}

fn cell(u: &Unit) -> (u16, u16) {
    (u.x.to_int_floor() as u16, u.y.to_int_floor() as u16)
}

fn centre((x, y): (u16, u16)) -> (Fix, Fix) {
    let mid = |v| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
    (mid(x), mid(y))
}

impl Sim {
    /// One entry per session kind. Loading a match retains the saved table.
    pub fn configure_garrisons(&mut self, types: Vec<GarrisonType>) {
        if self.garrisons.empty()
            && types
                .iter()
                .any(|t| matches!(t, GarrisonType::Building(1..)))
        {
            self.garrisons.types = types;
        }
    }

    pub fn garrison_types(&self) -> &[GarrisonType] {
        &self.garrisons.types
    }

    pub fn occupants(&self, building: u32) -> &[Unit] {
        self.garrisons
            .inside
            .get(&building)
            .map_or(&[], Vec::as_slice)
    }

    pub fn has_occupants(&self, owner: u8) -> bool {
        self.garrisons
            .inside
            .values()
            .any(|group| group.iter().any(|u| u.owner == owner))
    }

    pub fn can_occupy(&self, u: &Unit) -> bool {
        u.owner == OWNER_PLAYER
            && u.hp > 0
            && u.speed.raw() > 0
            && u.loco == Loco::Foot
            && u.role == Role::Combat
            && u.master().is_none()
            && self.garrisons.types.get(usize::from(u.kind)) == Some(&GarrisonType::Infantry)
    }

    pub fn garrison_capacity(&self, b: &Building) -> Option<usize> {
        if b.hp <= 0 || !matches!(b.owner, OWNER_PLAYER | OWNER_NEUTRAL) {
            return None;
        }
        match *self.garrisons.types.get(usize::from(b.kind))? {
            GarrisonType::Building(n) if n > 0 => Some(usize::from(n)),
            _ => None,
        }
    }

    pub fn free_garrison_slots(&self, b: &Building) -> usize {
        let reserved = self
            .garrisons
            .orders
            .values()
            .filter(|&&id| id == b.id)
            .count();
        self.garrison_capacity(b)
            .unwrap_or(0)
            .saturating_sub(self.occupants(b.id).len() + reserved)
    }

    fn entry_path(&self, u: &Unit, b: &Building) -> Option<Vec<(u16, u16)>> {
        if !self.can_occupy(u) || self.free_garrison_slots(b) == 0 {
            return None;
        }
        let grid = self.terrain.as_ref()?;
        let stand =
            |c: (u16, u16)| beside_footprint(b.cell, b.size, c) && grid.passable(u.loco, c.0, c.1);
        if stand(cell(u)) {
            return Some(Vec::new());
        }
        let avoid: Vec<_> = self
            .units
            .iter()
            .filter(|o| {
                o.id != u.id && o.loco != Loco::Fly && !self.garrisons.orders.contains_key(&o.id)
            })
            .map(cell)
            .collect();
        path::find_path_until(grid, u.loco, cell(u), b.cell, &avoid, stand)
    }

    pub fn can_enter(&self, u: &Unit, b: &Building) -> bool {
        self.entry_path(u, b).is_some()
    }

    pub(crate) fn order_entry(&mut self, id: u32, building: u32) {
        let Some(index) = self.units.iter().position(|u| u.id == id) else {
            return;
        };
        let u = &self.units[index];
        let Some(host) = self.buildings.iter().find(|b| b.id == building) else {
            return;
        };
        let Some(path) = self.entry_path(u, host) else {
            return;
        };
        let dest = path.last().copied().unwrap_or_else(|| cell(u));
        let u = &mut self.units[index];
        u.target = Some(centre(dest));
        u.path = path.into();
        u.blocked = 0;
        u.attack = None;
        u.guard = None;
        self.garrisons.orders.insert(id, building);
    }

    pub(crate) fn cancel_entry(&mut self, id: u32) {
        if self.garrisons.orders.remove(&id).is_some() {
            if let Some(u) = self.units.iter_mut().find(|u| u.id == id) {
                u.target = None;
                u.path.clear();
                u.blocked = 0;
            }
        }
    }

    pub(crate) fn admit_infantry(&mut self) {
        if self.garrisons.orders.is_empty() {
            return;
        }
        for (id, building) in std::mem::take(&mut self.garrisons.orders) {
            let Some(i) = self.units.iter().position(|u| u.id == id) else {
                continue;
            };
            let u = &self.units[i];
            let Some(b) = self.buildings.iter().find(|b| b.id == building) else {
                continue;
            };
            if !self.can_occupy(u)
                || self.occupants(building).len() >= self.garrison_capacity(b).unwrap_or(0)
            {
                continue;
            }
            if !beside_footprint(b.cell, b.size, cell(u)) {
                if u.target.is_some() {
                    self.garrisons.orders.insert(id, building);
                }
                continue;
            }
            let mut guest = self.units.remove(i);
            guest.target = None;
            guest.path.clear();
            guest.blocked = 0;
            self.garrisons
                .inside
                .entry(building)
                .or_default()
                .push(guest);
            for other in &mut self.units {
                if other.attack == Some(id) {
                    other.attack = None;
                    other.target = None;
                    other.path.clear();
                }
            }
        }
    }

    fn exit_stand(&self, b: &Building) -> Option<(u16, u16)> {
        let grid = self.terrain.as_ref()?;
        let (x, y) = (b.cell.0, b.cell.1);
        let right = x.saturating_add(b.size.0);
        let bottom = y.saturating_add(b.size.1);
        let left = x.saturating_sub(1);
        let top = y.saturating_sub(1);
        (left..=right)
            .flat_map(|cx| [(cx, bottom), (cx, top)])
            .chain((y..bottom).flat_map(|cy| [(left, cy), (right, cy)]))
            .find(|&p| {
                beside_footprint(b.cell, b.size, p)
                    && grid.passable(Loco::Foot, p.0, p.1)
                    && self
                        .units
                        .iter()
                        .all(|u| u.loco == Loco::Fly || cell(u) != p)
            })
    }

    pub fn can_evacuate(&self, b: &Building) -> bool {
        !self.occupants(b.id).is_empty() && self.exit_stand(b).is_some()
    }

    pub(crate) fn evacuate(&mut self, b: &Building, removed: bool) {
        let orders: Vec<_> = self
            .garrisons
            .orders
            .iter()
            .filter_map(|(&id, &host)| (host == b.id).then_some(id))
            .collect();
        for id in orders {
            self.cancel_entry(id);
        }
        let Some(group) = self.garrisons.inside.remove(&b.id) else {
            return;
        };
        for mut u in group {
            let dest = self.exit_stand(b).or_else(|| {
                if removed {
                    self.exit_cell(Loco::Foot, b.cell, b.size)
                } else {
                    None
                }
            });
            if let Some(dest) = dest {
                (u.x, u.y) = centre(dest);
                let at = self.units.partition_point(|o| o.id < u.id);
                self.units.insert(at, u);
            } else if removed {
                self.events.push(Event::Died { id: u.id });
            } else {
                // The player can try the remaining occupants again once the ring clears.
                self.garrisons.inside.entry(b.id).or_default().push(u);
            }
        }
    }

    pub(crate) fn validate_garrisons(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        let state = &self.garrisons;
        require(
            state.types.len() <= usize::from(u16::MAX) + 1
                && !state.types.contains(&GarrisonType::Building(0)),
            "invalid garrison rules",
        )?;
        let mut counts = BTreeMap::<u32, usize>::new();
        for (&id, &b) in &state.orders {
            let u = self
                .units
                .binary_search_by_key(&id, |u| u.id)
                .ok()
                .map(|i| &self.units[i]);
            require(
                u.is_some_and(|u| {
                    self.can_occupy(u)
                        && u.target.is_some()
                        && u.guard.is_none()
                        && u.attack.is_none()
                }),
                "invalid entry order",
            )?;
            *counts.entry(b).or_default() += 1;
        }
        for (&b, group) in &state.inside {
            require(
                !group.is_empty()
                    && group.iter().all(|u| {
                        self.can_occupy(u)
                            && u.target.is_none()
                            && u.guard.is_none()
                            && u.attack.is_none()
                            && u.path.is_empty()
                            && u.harvest == Harvest::Idle
                    }),
                "invalid garrison occupants",
            )?;
            *counts.entry(b).or_default() += group.len();
        }
        for (id, n) in counts {
            let cap = self
                .buildings
                .binary_search_by_key(&id, |b| b.id)
                .ok()
                .and_then(|i| self.garrison_capacity(&self.buildings[i]));
            require(
                self.terrain.is_some() && cap.is_some_and(|max| n <= max),
                "missing or overfull garrison",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
