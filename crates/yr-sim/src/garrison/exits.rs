//! When a building still stands, everyone comes out through one opening, then
//! walks to a nearby position on the normal movement clock.
use super::{beside_footprint, centre, Building, Event, Loco, Sim, Unit};
use crate::{movement::infantry_positions, path, Fix};

type Cell = (u16, u16);

struct Stop {
    cell: Cell,
    via: Option<Cell>,
    target: (Fix, Fix),
}

impl Sim {
    // Start at the bottom corner on screen. Try the nearest open
    // perimeter cell if another structure or unit covers that corner.
    fn opening(&self, b: &Building) -> Option<Cell> {
        let (x, y) = b.cell;
        let right = x.saturating_add(b.size.0);
        let bottom = y.saturating_add(b.size.1);
        self.open_perimeter(b)
            .min_by_key(|&(cx, cy)| u32::from(right - cx) + u32::from(bottom - cy))
    }

    fn walk_stops(&self, b: &Building, door: Cell, owner: u8) -> Vec<Stop> {
        let Some(terrain) = self.terrain.as_ref() else {
            return Vec::new();
        };
        let step = |p, q| path::legal_step(terrain.into(), Loco::Foot, p, q);
        let mut stops: [Vec<Stop>; 3] = Default::default();
        let preferred = (self.tick % 3) as usize;
        for (dx, dy) in path::DIRS {
            let (Some(x), Some(y)) = (
                door.0.checked_add_signed(dx as i16),
                door.1.checked_add_signed(dy as i16),
            ) else {
                continue;
            };
            let p = (x, y);
            if beside_footprint(b.cell, b.size, p) {
                continue;
            }
            // A narrow opening can require a bend around a wall. Never
            // cut its corner or route through parked units.
            let via = if step(door, p) {
                None
            } else if dx != 0 && dy != 0 {
                let Some(q) = [(door.0, y), (x, door.1)]
                    .into_iter()
                    .find(|&q| self.free_exit(q) && step(door, q) && step(q, p))
                else {
                    continue;
                };
                Some(q)
            } else {
                continue;
            };
            let Some(taken) = self.infantry_places_taken(owner, p) else {
                continue;
            };
            // Use one place per tile before doubling up. The choice
            // among free places can vary without advancing the match RNG.
            let slots = infantry_positions(p);
            let available = (0..3).map(|i| (preferred + i) % 3).filter(|&i| !taken[i]);
            for (row, i) in stops.iter_mut().zip(available) {
                row.push(Stop {
                    cell: p,
                    via,
                    target: slots[i],
                });
            }
        }
        stops.into_iter().flatten().collect()
    }

    pub(super) fn walk_from_garrison(&mut self, b: &Building, mut group: Vec<Unit>) {
        let Some(door) = self.opening(b) else {
            self.events
                .extend(group.into_iter().map(|u| Event::Died { id: u.id }));
            return;
        };
        let Some(first) = group.first() else { return };
        let stops = self.walk_stops(b, door, first.owner);
        group.sort_by_key(|u| u.id);
        let mut stops = stops.into_iter();
        for mut u in group {
            (u.x, u.y) = centre(door);
            if let Some(stop) = stops.next() {
                u.target = Some(stop.target);
                u.path.extend(stop.via);
                u.path.push_back(stop.cell);
            }
            // When the outside is packed, the remaining people stand
            // together at the opening until they receive another order.
            let at = self.units.partition_point(|o| o.id < u.id);
            self.units.insert(at, u);
        }
    }
}
