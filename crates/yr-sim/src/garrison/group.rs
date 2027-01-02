//! Resolve entry and accompanying vehicle moves against one visible map.
use super::{cell, centre};
use crate::{path, terrain::Loco, Building, Command, Fix, Role, Routes, Unit, OWNER_PLAYER};
use std::collections::BTreeSet;

impl Routes<'_> {
    /// Return None to let the player inspect the building when no infantry can use it.
    /// An empty order list means the infantry cannot reach the site.
    pub fn garrison_group(
        &self,
        host: &Building,
        selected: &BTreeSet<u32>,
    ) -> Option<Vec<Command>> {
        let sim = self.sim;
        if sim.red_health(host)
            || !sim.allows_garrison(host, OWNER_PLAYER)
            || sim.occupants(host.id).len() >= sim.garrison_capacity(host)?
        {
            return None;
        }
        let group = sim
            .units()
            .iter()
            .filter(|u| u.owner == OWNER_PLAYER && selected.contains(&u.id));
        let mut walkers = group.clone().filter(|u| sim.can_occupy(u)).peekable();
        walkers.peek()?;
        let on_arrival = sim.fills_on_arrival(host);
        let mut orders = Vec::new();
        let mut repeating = Vec::new();
        let mut entrances = BTreeSet::new();
        let available = sim.free_garrison_slots(host);
        for u in walkers {
            if !on_arrival && orders.len() == available {
                break;
            }
            let order = Command::EnterBuilding {
                id: u.id,
                building: host.id,
            };
            if on_arrival && sim.approaching_garrison(u.id, host.id) {
                entrances.extend(u.path.iter().rev().take(2).copied());
                repeating.push(order);
            } else if let Some(path) = self.entry_path(u, host) {
                entrances.extend(path.iter().rev().take(2).copied());
                orders.push(order);
            }
        }
        // A repeat can acknowledge the existing walk without replacing
        // its path. If anyone is joining, only issue the new orders.
        if orders.is_empty() {
            orders = repeating;
        }
        if on_arrival && !orders.is_empty() {
            for u in group.filter(|u| {
                matches!(u.loco, Loco::Track | Loco::Hover)
                    && !sim.is_deactivated(u.id)
                    && u.role == Role::Combat
                    && u.hp > 0
                    && u.speed > Fix::ZERO
            }) {
                if let Some(p) = self.vehicle_stop(u, host, &entrances) {
                    entrances.insert(p);
                    let (x, y) = centre(p);
                    orders.push(Command::Move { id: u.id, x, y });
                }
            }
        }
        Some(orders)
    }

    // Keep the last two steps of the infantry routes clear. A vehicle
    // can wait one cell back when only a single doorway is open.
    fn vehicle_stop(
        &self,
        u: &Unit,
        b: &Building,
        reserved: &BTreeSet<(u16, u16)>,
    ) -> Option<(u16, u16)> {
        let grid = self.grid(self.sim.terrain()?);
        let avoid = self
            .sim
            .units()
            .iter()
            .filter(|o| o.id != u.id && o.loco != Loco::Fly && self.knows(o))
            .map(cell)
            .collect::<Vec<_>>();
        let near = |p: (u16, u16)| {
            let distance = |x: u16, base: u16, size: u16| {
                x.abs_diff(x.clamp(base, base.saturating_add(size.saturating_sub(1))))
            };
            let dx = distance(p.0, b.cell.0, b.size.0);
            let dy = distance(p.1, b.cell.1, b.size.1);
            (1..=2).contains(&dx.max(dy)) && !reserved.contains(&p)
        };
        let start = cell(u);
        if near(start) {
            return Some(start);
        }
        path::find_path_until(grid, self.sim.mover(u), start, b.cell, &avoid, near)?
            .last()
            .copied()
    }
}
