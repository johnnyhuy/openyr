//! Infantry inside a structure keep their identities but leave the ground unit list.
use crate::{
    beside_footprint, path, terrain::Loco, Building, Event, Fix, Harvest, Role, Sim, Unit,
    OWNER_NEUTRAL, OWNER_PLAYER,
};
use std::collections::BTreeMap;
use yr_rules::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GarrisonType {
    Ineligible,
    Infantry,
    Building(u8),
    /// Retains existing occupants at red health.
    Bunker(u8),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Evacuation {
    Ordered,
    Damage,
    Removal,
}

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Garrisons {
    pub types: Vec<GarrisonType>,
    // Keep the default implicit so existing matches retain their bytes and hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition_red: Option<Decimal>,
    // A slot is reserved while a unit walks to the perimeter.
    pub orders: BTreeMap<u32, u32>,
    pub inside: BTreeMap<u32, Vec<Unit>>,
}

impl Garrisons {
    pub(crate) fn empty(&self) -> bool {
        self.types.is_empty() && self.inside.is_empty() && self.orders.is_empty()
    }
}

fn stop_entry(u: &mut Unit) {
    u.target = None;
    u.path.clear();
    u.blocked = 0;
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
        self.configure_garrisons_with_health(types, Decimal::QUARTER);
    }

    pub fn configure_garrisons_with_health(
        &mut self,
        types: Vec<GarrisonType>,
        condition_red: Decimal,
    ) {
        if self.garrisons.empty()
            && types
                .iter()
                .any(|t| matches!(t, GarrisonType::Building(1..) | GarrisonType::Bunker(1..)))
        {
            self.garrisons.types = types;
            self.garrisons.condition_red = ((Decimal::ZERO..=Decimal::ONE)
                .contains(&condition_red)
                && condition_red != Decimal::QUARTER)
                .then_some(condition_red);
        }
    }

    pub fn garrison_types(&self) -> &[GarrisonType] {
        &self.garrisons.types
    }

    /// Old saves described every host as a building. Only upgrade the
    /// missing bunker distinction when all saved capacities still match.
    pub fn restore_garrison_types(&mut self, expected: &[GarrisonType]) -> bool {
        let saved = &mut self.garrisons.types;
        if saved == expected {
            return true;
        }
        if saved.len() != expected.len()
            || saved.iter().any(|t| matches!(t, GarrisonType::Bunker(_)))
            || !expected
                .iter()
                .zip(saved.iter())
                .all(|(new, old)| match new {
                    GarrisonType::Bunker(n) => *old == GarrisonType::Building(*n),
                    _ => new == old,
                })
        {
            return false;
        }
        saved.copy_from_slice(expected);
        true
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

    pub fn condition_red(&self) -> Decimal {
        self.garrisons.condition_red.unwrap_or(Decimal::QUARTER)
    }

    pub fn red_health(&self, b: &Building) -> bool {
        b.at_red_health(self.condition_red())
    }

    /// Physical places stay visible even if the building cannot admit anyone.
    pub fn garrison_capacity(&self, b: &Building) -> Option<usize> {
        if b.hp <= 0 || !matches!(b.owner, OWNER_PLAYER | OWNER_NEUTRAL) {
            return None;
        }
        match *self.garrisons.types.get(usize::from(b.kind))? {
            GarrisonType::Building(n) | GarrisonType::Bunker(n) if n > 0 => Some(usize::from(n)),
            _ => None,
        }
    }

    pub fn free_garrison_slots(&self, b: &Building) -> usize {
        if self.red_health(b) {
            return 0;
        }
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
                stop_entry(u);
            }
        }
    }

    /// Resolve surviving hosts in id order once all impacts have landed.
    pub(crate) fn evacuate_damaged_garrisons(&mut self) {
        if self.garrisons.inside.is_empty() && self.garrisons.orders.is_empty() {
            return;
        }
        let red = self.condition_red();
        let buildings = &self.buildings;
        let damaged = |id| {
            let i = buildings.binary_search_by_key(&id, |b| b.id).ok()?;
            let b = &buildings[i];
            b.at_red_health(red).then_some(b)
        };
        // Infantry finish the walk to the perimeter without a reservation.
        self.garrisons
            .orders
            .retain(|_, host| damaged(*host).is_none());
        let hosts: Vec<_> = self
            .garrisons
            .inside
            .keys()
            .filter_map(|&id| damaged(id))
            .filter(|b| {
                matches!(
                    self.garrisons.types.get(usize::from(b.kind)),
                    Some(GarrisonType::Building(_))
                )
            })
            .cloned()
            .collect();
        for b in hosts {
            self.evacuate(&b, Evacuation::Damage);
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
            if self.red_health(b)
                || !self.can_occupy(u)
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
            stop_entry(&mut guest);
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

    fn free_exit(&self, p: (u16, u16)) -> bool {
        self.terrain
            .as_ref()
            .is_some_and(|g| g.passable(Loco::Foot, p.0, p.1))
            && self
                .units
                .iter()
                .all(|u| u.loco == Loco::Fly || cell(u) != p)
    }

    fn exit_stand(&self, b: &Building) -> Option<(u16, u16)> {
        let (x, y) = (b.cell.0, b.cell.1);
        let right = x.saturating_add(b.size.0);
        let bottom = y.saturating_add(b.size.1);
        let left = x.saturating_sub(1);
        let top = y.saturating_sub(1);
        (left..=right)
            .flat_map(|cx| [(cx, bottom), (cx, top)])
            .chain((y..bottom).flat_map(|cy| [(left, cy), (right, cy)]))
            .find(|&p| beside_footprint(b.cell, b.size, p) && self.free_exit(p))
    }

    pub fn can_evacuate(&self, b: &Building) -> bool {
        !self.occupants(b.id).is_empty() && self.exit_stand(b).is_some()
    }

    pub(crate) fn evacuate(&mut self, b: &Building, reason: Evacuation) {
        if reason != Evacuation::Damage {
            let orders: Vec<_> = self
                .garrisons
                .orders
                .iter()
                .filter_map(|(&id, &host)| (host == b.id).then_some(id))
                .collect();
            for id in orders {
                self.cancel_entry(id);
            }
        }
        let Some(group) = self.garrisons.inside.remove(&b.id) else {
            return;
        };
        let mut exits = std::collections::VecDeque::<(u16, u16)>::new();
        for mut u in group {
            let dest = self.exit_stand(b).or_else(|| match reason {
                Evacuation::Ordered => None,
                Evacuation::Removal => self.exit_cell(Loco::Foot, b.cell, b.size),
                // Fan out through actual openings. Never jump a sealed ring.
                Evacuation::Damage => {
                    while let Some(&(x, y)) = exits.front() {
                        if let Some(next) = [
                            (x, y.saturating_add(1)),
                            (x.saturating_add(1), y),
                            (x, y.saturating_sub(1)),
                            (x.saturating_sub(1), y),
                        ]
                        .into_iter()
                        .find(|&p| self.free_exit(p))
                        {
                            return Some(next);
                        }
                        exits.pop_front();
                    }
                    None
                }
            });
            if let Some(dest) = dest {
                if reason == Evacuation::Damage {
                    exits.push_back(dest);
                }
                (u.x, u.y) = centre(dest);
                let at = self.units.partition_point(|o| o.id < u.id);
                self.units.insert(at, u);
            } else if reason == Evacuation::Ordered {
                self.garrisons.inside.entry(b.id).or_default().push(u);
            } else {
                self.events.push(Event::Died { id: u.id });
            }
        }
    }

    pub(crate) fn validate_garrisons(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        let state = &self.garrisons;
        require(
            state.types.len() <= usize::from(u16::MAX) + 1
                && !state.types.contains(&GarrisonType::Building(0))
                && !state.types.contains(&GarrisonType::Bunker(0))
                && state.condition_red.is_none_or(|v| {
                    !state.types.is_empty()
                        && v != Decimal::QUARTER
                        && (Decimal::ZERO..=Decimal::ONE).contains(&v)
                }),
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
