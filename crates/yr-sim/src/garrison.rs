//! Infantry inside a structure keep their identities but leave the ground unit list.
use crate::{
    beside_footprint, path, terrain::Loco, Building, Fix, Harvest, Role, Sim, Unit, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use std::collections::BTreeMap;
use yr_rules::Decimal;

mod exits;
mod fire;
mod group;
pub(crate) use fire::resolve_weapon;
pub use fire::GarrisonFireRules;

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
    /// Cancel incoming orders and lead survivors through an actual opening.
    ThroughOpening,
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
    // Approaches to civilian sites can outnumber the places inside.
    pub orders: BTreeMap<u32, u32>,
    pub inside: BTreeMap<u32, Vec<Unit>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<GarrisonFireRules>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub volleys: BTreeMap<u32, fire::Volley>,
}

impl Garrisons {
    pub(crate) fn controller(&self, b: &Building) -> u8 {
        if b.owner != OWNER_NEUTRAL || self.neutral_bunker(b) {
            return b.owner;
        }
        self.inside
            .get(&b.id)
            .and_then(|group| group.first())
            .map_or(b.owner, |u| u.owner)
    }

    pub(crate) fn neutral_bunker(&self, b: &Building) -> bool {
        b.owner == OWNER_NEUTRAL
            && matches!(
                self.types.get(usize::from(b.kind)),
                Some(GarrisonType::Bunker(_))
            )
    }

    /// Movement clears the leading unit's target when it reaches the
    /// centre. Its reservation lasts until admission later in this tick.
    pub(crate) fn shares_entrance(&self, walker: &Unit, ahead: &Unit) -> bool {
        walker.owner == ahead.owner
            && (ahead.target.is_none() || walker.target == ahead.target)
            && self
                .orders
                .get(&walker.id)
                .is_some_and(|host| self.orders.get(&ahead.id) == Some(host))
    }

    pub(crate) fn empty(&self) -> bool {
        self.types.is_empty() && self.inside.is_empty() && self.orders.is_empty()
    }
}

pub(crate) fn stop_entry(u: &mut Unit) {
    u.drive_leg = None;
    u.target = None;
    u.path.clear();
    u.blocked = 0;
}

pub(crate) fn cell(u: &Unit) -> (u16, u16) {
    let (x, y) = u.held_cell();
    (x as u16, y as u16)
}

pub(super) fn centre((x, y): (u16, u16)) -> (Fix, Fix) {
    let mid = |v| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
    (mid(x), mid(y))
}

/// Prefer the middle of a facing wall or a diagonal last step around its
/// corner. Only replace the search result across open ground in the same
/// number of cells. An obstruction or speed change keeps the original route.
fn entrance_route(
    grid: &crate::TerrainGrid,
    from: (u16, u16),
    host: &Building,
    route: &[(u16, u16)],
    avoid: &[(u16, u16)],
) -> Option<Vec<(u16, u16)>> {
    let (x, y) = (i32::from(from.0), i32::from(from.1));
    let (left, top) = (i32::from(host.cell.0), i32::from(host.cell.1));
    let right = left + i32::from(host.size.0.checked_sub(1)?);
    let bottom = top + i32::from(host.size.1.checked_sub(1)?);
    let dx = x.clamp(left, right) - x;
    let dy = y.clamp(top, bottom) - y;
    let distance = dx.abs().max(dy.abs());
    if distance < 3 || route.len() != (distance - 1) as usize {
        return None;
    }
    let stand = |p: i32, delta: i32, mid: i32| {
        if delta == 0 {
            mid
        } else if delta.abs() == distance {
            p + delta - delta.signum()
        } else {
            p + delta
        }
    };
    let end_x = stand(x, dx, (left + right) / 2);
    let end_y = stand(y, dy, (top + bottom) / 2);
    let approach = (end_x - dx.signum(), end_y - dy.signum());
    let speed = grid.speed_factor(Loco::Foot, from.0, from.1)?;
    let mut result = Vec::with_capacity(route.len());
    let mut prev = from;
    for (i, &old) in route.iter().enumerate() {
        let step = i as i32 + 1;
        let (nx, ny) = if i + 1 == route.len() {
            (end_x, end_y)
        } else {
            (
                x + (approach.0 - x).clamp(-step, step),
                y + (approach.1 - y).clamp(-step, step),
            )
        };
        let next = (u16::try_from(nx).ok()?, u16::try_from(ny).ok()?);
        if prev.0.abs_diff(next.0).max(prev.1.abs_diff(next.1)) != 1
            || !path::legal_step(grid.into(), Loco::Foot, prev, next)
            || grid.speed_factor(Loco::Foot, old.0, old.1)? != speed
            || grid.speed_factor(Loco::Foot, next.0, next.1)? != speed
            || (next != old && avoid.contains(&next))
        {
            return None;
        }
        result.push(next);
        prev = next;
    }
    Some(result)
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
        u.stance.is_none()
            && u.owner != OWNER_NEUTRAL
            && self.exploration.as_ref().map_or_else(
                || {
                    matches!(u.owner, OWNER_PLAYER | crate::OWNER_ENEMY)
                        || self.ai_players().iter().any(|ai| ai.owner() == u.owner)
                },
                |views| views.player_index(u.owner).is_some(),
            )
            && u.hp > 0
            && u.speed.raw() > 0
            && u.loco == Loco::Foot
            && u.role == Role::Combat
            && u.master().is_none()
            && !self.mind_linked(u)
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
        if b.hp <= 0 {
            return None;
        }
        match *self.garrisons.types.get(usize::from(b.kind))? {
            GarrisonType::Building(n) | GarrisonType::Bunker(n) if n > 0 => Some(usize::from(n)),
            _ => None,
        }
    }

    /// Civilian sites follow their occupants. Neutral bunkers can house both sides.
    /// Property and services still use the map owner.
    pub fn building_controller(&self, b: &Building) -> u8 {
        self.garrisons.controller(b)
    }

    pub(crate) fn sees_centre(&self, b: &Building, viewer: u8) -> bool {
        let (x, y) = b.centre();
        self.exploration.is_none()
            || self.cell_knowledge(viewer, x.to_int_floor() as u16, y.to_int_floor() as u16)
                == Some(crate::CellKnowledge::Visible)
    }

    pub(crate) fn visible_controller(&self, b: &Building, viewer: u8) -> u8 {
        let controller = self.building_controller(b);
        if controller == b.owner || viewer == controller || self.sees_centre(b, viewer) {
            controller
        } else {
            b.owner
        }
    }

    pub fn allows_garrison(&self, b: &Building, owner: u8) -> bool {
        let controller = self.building_controller(b);
        controller == OWNER_NEUTRAL || controller == owner
    }

    /// On the current infantry routes a civilian office fills as people
    /// arrive. Bunkers and older matches still reserve places on order.
    fn fills_on_arrival(&self, b: &Building) -> bool {
        self.uses_field_timing() && self.civilian_entrance(b)
    }

    fn approaching_garrison(&self, id: u32, building: u32) -> bool {
        self.garrisons.orders.get(&id) == Some(&building)
    }

    pub fn free_garrison_slots(&self, b: &Building) -> usize {
        self.slots_for(b, OWNER_PLAYER)
    }

    // A distant order does not disclose or block another side's approach.
    fn slots_for(&self, b: &Building, owner: u8) -> usize {
        if self.red_health(b) || !self.allows_garrison(b, owner) {
            return 0;
        }
        let free = self
            .garrison_capacity(b)
            .unwrap_or(0)
            .saturating_sub(self.occupants(b.id).len());
        if free == 0 || self.fills_on_arrival(b) {
            return free;
        }
        let reserved = self
            .garrisons
            .orders
            .iter()
            .filter(|&(&id, &host)| {
                host == b.id
                    && self
                        .units
                        .binary_search_by_key(&id, |u| u.id)
                        .is_ok_and(|i| self.units[i].owner == owner)
            })
            .count();
        free.saturating_sub(reserved)
    }

    pub(crate) fn entry_path(&self, u: &Unit, b: &Building) -> Option<Vec<(u16, u16)>> {
        self.routes().entry_path(u, b)
    }

    pub fn can_enter(&self, u: &Unit, b: &Building) -> bool {
        self.routes().can_enter(u, b)
    }
}

impl crate::Routes<'_> {
    fn entry_path(&self, u: &Unit, b: &Building) -> Option<Vec<(u16, u16)>> {
        // A repeated order never restarts the final step.
        if self.sim.approaching_garrison(u.id, b.id)
            || !self.sim.can_occupy(u)
            || self.sim.slots_for(b, u.owner) == 0
        {
            return None;
        }
        self.approach_path(u, b)
    }

    pub(crate) fn approach_path(&self, u: &Unit, b: &Building) -> Option<Vec<(u16, u16)>> {
        let grid = self.grid(self.sim.terrain()?);
        let mover = self.sim.mover(u);
        let stand =
            |c: (u16, u16)| beside_footprint(b.cell, b.size, c) && grid.passable(mover, c.0, c.1);
        if stand(cell(u)) {
            return Some(Vec::new());
        }
        if !crate::footprint_perimeter(b.cell, b.size)
            .any(|p| stand(p) && grid.may_reach(mover, cell(u), p))
        {
            return None;
        }
        let avoid: Vec<_> = self
            .sim
            .units
            .iter()
            .filter(|o| {
                o.id != u.id
                    && o.loco != Loco::Fly
                    && self.knows(o)
                    && !self.sim.garrisons.orders.contains_key(&o.id)
            })
            .map(cell)
            .collect();
        let route = path::find_path_until(grid, mover, cell(u), b.cell, &avoid, stand)?;
        if matches!(grid.buildings, path::Buildings::All) && self.sim.walk_to_entrance(u, b) {
            if let Some(open) = entrance_route(grid.terrain, cell(u), b, &route, &avoid) {
                return Some(open);
            }
        }
        Some(route)
    }

    pub fn can_enter(&self, u: &Unit, b: &Building) -> bool {
        self.entry_path(u, b).is_some()
    }
}

impl Sim {
    fn walk_to_entrance(&self, u: &Unit, b: &Building) -> bool {
        self.civilian_entrance(b) && self.can_occupy(u)
    }

    fn civilian_entrance(&self, b: &Building) -> bool {
        self.terrain
            .as_ref()
            .is_some_and(|g| g.uses_infantry_routes())
            && matches!(
                self.garrisons.types.get(usize::from(b.kind)),
                Some(GarrisonType::Building(_))
            )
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
        self.start_entry(index, building, path);
    }

    pub(crate) fn start_entry(&mut self, index: usize, building: u32, path: Vec<(u16, u16)>) {
        self.start_approach(index, path);
        let id = self.units[index].id;
        self.engineers.orders.remove(&id);
        self.transports.orders.remove(&id);
        self.demolitions.orders.remove(&id);
        self.bunkers.orders.remove(&id);
        self.garrisons.orders.insert(id, building);
    }

    pub(crate) fn start_approach(&mut self, index: usize, path: Vec<(u16, u16)>) {
        self.forget_guard(self.units[index].id);
        let u = &mut self.units[index];
        let dest = path.last().copied().unwrap_or_else(|| cell(u));
        u.target = Some(centre(dest));
        u.path = path.into();
        u.blocked = 0;
        u.burst = None;
        u.set_attack_target(None);
        u.attack_ground = None;
        u.guard = None;
    }

    pub(crate) fn cancel_entry(&mut self, id: u32) {
        self.release_dock(id);
        if self.garrisons.orders.remove(&id).is_some()
            || self.support.orders.remove(&id).is_some()
            || self.engineers.orders.remove(&id).is_some()
            || self.demolitions.orders.remove(&id).is_some()
            || self.transports.orders.remove(&id).is_some()
            || self.bunkers.orders.remove(&id).is_some()
        {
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
        // Settle arrivals in unit id order before deciding which walks may continue.
        let mut walking = Vec::new();
        for (id, building) in std::mem::take(&mut self.garrisons.orders) {
            let Some(i) = self.units.iter().position(|u| u.id == id) else {
                continue;
            };
            let u = &self.units[i];
            let Some(b) = self.buildings.iter().find(|b| b.id == building) else {
                continue;
            };
            if self.red_health(b) || !self.can_occupy(u) || !self.allows_garrison(b, u.owner) {
                stop_entry(&mut self.units[i]);
                continue;
            }
            // Walking across a cell boundary still leaves part of the
            // final step outdoors. An order given at the door has no path.
            if self.occupants(building).len() >= self.garrison_capacity(b).unwrap_or(0)
                || u.walking_out()
                || !beside_footprint(b.cell, b.size, cell(u))
                || (!u.path.is_empty() && self.walk_to_entrance(u, b))
            {
                if u.target.is_some() {
                    walking.push((id, b, u.owner));
                }
                continue;
            }
            let mut guest = self.units.remove(i);
            if let (Some(grid), Some(sight)) = (&self.terrain, &mut self.exploration) {
                let bunker = self.garrisons.neutral_bunker(b);
                sight.remember_entry(grid, &guest, bunker.then_some(b));
            }
            stop_entry(&mut guest);
            self.garrisons
                .inside
                .entry(building)
                .or_default()
                .push(guest);
            let controller = self.building_controller(b);
            for other in &mut self.units {
                if other.attack == Some(id)
                    || (other.attack == Some(building) && other.owner == controller)
                {
                    other.abandon_target();
                }
            }
        }
        // Recheck after the last arrival. It may have filled the office
        // or taken control while an earlier unit was still walking.
        let mut outside = BTreeMap::<u8, Vec<usize>>::new();
        for (id, b, owner) in walking {
            let keep = if self.garrisons.neutral_bunker(b) && !self.occupants(b.id).is_empty() {
                self.slots_for(b, owner) > 0
            } else {
                self.allows_garrison(b, owner)
            };
            let full = self.garrison_capacity(b) == Some(self.occupants(b.id).len());
            if keep && !full {
                self.garrisons.orders.insert(id, b.id);
            } else if let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) {
                if keep && self.fills_on_arrival(b) && !self.units[i].path.is_empty() {
                    outside.entry(owner).or_default().push(i);
                } else {
                    stop_entry(&mut self.units[i]);
                }
            }
        }
        for (owner, indices) in outside {
            self.finish_approaches(owner, indices);
        }
    }

    pub(crate) fn free_exit(&self, p: (u16, u16)) -> bool {
        self.terrain
            .as_ref()
            .is_some_and(|g| g.passable(Loco::Foot, p.0, p.1))
            && self
                .units
                .iter()
                .all(|u| u.loco == Loco::Fly || cell(u) != p)
    }

    fn open_perimeter(&self, b: &Building) -> impl Iterator<Item = (u16, u16)> + '_ {
        crate::footprint_perimeter(b.cell, b.size).filter(|&p| self.free_exit(p))
    }

    /// Only the controlling player can order a voluntary exit.
    pub fn can_evacuate(&self, b: &Building) -> bool {
        self.building_controller(b) == OWNER_PLAYER
            && !self.occupants(b.id).is_empty()
            && self.garrison_capacity(b).is_some()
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
        self.garrisons.volleys.remove(&b.id);
        let Some(group) = self.garrisons.inside.remove(&b.id) else {
            return;
        };
        if b.owner == OWNER_NEUTRAL {
            for u in &mut self.units {
                if u.attack == Some(b.id) {
                    // The hit can empty the building after this tick's firing phase.
                    u.abandon_target();
                    u.blocked = 0;
                }
            }
        }
        if reason != Evacuation::Removal && self.uses_field_timing() {
            self.walk_from_garrison(b, group);
            return;
        }
        let mut exits = std::collections::VecDeque::<(u16, u16)>::new();
        for mut u in group {
            let first = self.open_perimeter(b).next();
            let dest = first.or_else(|| match reason {
                Evacuation::Removal => self.exit_cell(Loco::Foot, b.cell, b.size),
                // Fan out through actual openings. Never jump a sealed ring.
                Evacuation::ThroughOpening | Evacuation::Damage => {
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
                if reason != Evacuation::Removal {
                    exits.push_back(dest);
                }
                (u.x, u.y) = centre(dest);
                let at = self.units.partition_point(|o| o.id < u.id);
                self.units.insert(at, u);
            } else {
                let (x, y) = b.centre();
                self.die_inside(&u, x, y);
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
        let mut counts = BTreeMap::<(u32, u8), usize>::new();
        for (&id, &b) in &state.orders {
            let u = self
                .units
                .binary_search_by_key(&id, |u| u.id)
                .ok()
                .map(|i| &self.units[i])
                .ok_or_else(|| crate::save::SaveError("invalid save: missing entry unit".into()))?;
            require(
                self.can_occupy(u) && u.target.is_some() && u.guard.is_none() && u.attack.is_none(),
                "invalid entry order",
            )?;
            *counts.entry((b, u.owner)).or_default() += 1;
        }
        let host = |id| {
            self.buildings
                .binary_search_by_key(&id, |b| b.id)
                .ok()
                .map(|i| &self.buildings[i])
        };
        for (&id, group) in &state.inside {
            let b = host(id)
                .ok_or_else(|| crate::save::SaveError("invalid save: missing garrison".into()))?;
            require(
                self.terrain.is_some()
                    && !group.is_empty()
                    && self
                        .garrison_capacity(b)
                        .is_some_and(|cap| group.len() <= cap)
                    && group.iter().all(|u| {
                        self.can_occupy(u)
                            && !u.walking_out()
                            && self.allows_garrison(b, u.owner)
                            && u.target.is_none()
                            && u.guard.is_none()
                            && u.attack.is_none()
                            && u.path.is_empty()
                            && u.harvest == Harvest::Idle
                    }),
                "invalid garrison occupants",
            )?;
        }
        for ((id, owner), n) in counts {
            // An open civilian door admits the first arrivals. Only
            // occupants count against capacity for this approach.
            let valid = host(id).is_some_and(|b| {
                let needed = if self.fills_on_arrival(b) { 1 } else { n };
                self.allows_garrison(b, owner)
                    && !self.red_health(b)
                    && self
                        .garrison_capacity(b)
                        .is_some_and(|max| self.occupants(id).len() + needed <= max)
            });
            require(
                self.terrain.is_some() && valid,
                "missing or overfull garrison",
            )?;
        }
        self.validate_garrison_fire()
    }
}

#[cfg(test)]
mod tests;
