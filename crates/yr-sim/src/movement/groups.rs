//! Allocate stops once for a ground order. Movement, saves and replays
//! use each unit's ordinary fixed-point destination from then on.
use super::infantry_positions;
use crate::{
    garrison::{cell, centre},
    path,
    terrain::{Loco, Mover, TerrainGrid},
    Command, Fix, GuardPost, PlayerSight, Role, Routes, Sim, Unit, GOAL_SEARCH_CELLS, OWNER_PLAYER,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Cell = (u16, u16);
type Position = (Fix, Fix);

fn tile((x, y): Position) -> Option<Cell> {
    Some((
        u16::try_from(x.to_int_floor()).ok()?,
        u16::try_from(y.to_int_floor()).ok()?,
    ))
}

fn slot(position: Position) -> Option<usize> {
    infantry_positions(tile(position)?)
        .iter()
        .position(|&p| p == position)
}

impl Unit {
    // Reserve the last stop, never a crossing or another side's orders.
    // Only a friendly walker heading for an infantry place can share it.
    pub(super) fn planned_stop(&self, owner: u8) -> Option<(Cell, Option<usize>)> {
        let target = self.target.filter(|_| self.owner == owner)?;
        let goal = self.path.back().copied().or_else(|| tile(target))?;
        let place =
            if self.loco == Loco::Foot && self.role == Role::Combat && self.master().is_none() {
                infantry_positions(goal).iter().position(|&p| p == target)
            } else {
                None
            };
        Some((goal, place))
    }
}

// Translate an existing formation, including a repeat click before it
// arrives. An unrelated route to a cell centre is not an infantry place.
fn source(u: &Unit) -> Position {
    u.target
        .filter(|&p| matches!(u.loco, Loco::Track | Loco::Hover) || slot(p).is_some())
        .unwrap_or((u.x, u.y))
}

// Compress each axis separately. A dense band stays at the click. A
// wider selection keeps its outer bands on either side of the middle.
fn offsets(members: &[&Unit], axis: impl Fn(Position) -> Fix) -> Vec<i32> {
    let mut counts = BTreeMap::<i32, usize>::new();
    let columns: Vec<_> = members
        .iter()
        .map(|u| axis(source(u)).to_int_floor())
        .collect();
    for &x in &columns {
        *counts.entry(x).or_default() += 1;
    }
    let (&low, &left) = counts.first_key_value().unwrap();
    let (&high, &right) = counts.last_key_value().unwrap();
    let origin = if counts.len() == 2 && left > right {
        low
    } else {
        *counts.keys().nth(counts.len() / 2).unwrap()
    };
    // Two equally populated, separated bands left one walker in
    // the middle. Use unit order to break ties within the far band.
    let spread = counts.len() == 2 && high - low > 1 && left == right;
    let middle = columns.iter().position(|&x| x == origin).unwrap();
    columns
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            if spread && x == origin && i != middle {
                1
            } else {
                (x - origin).signum()
            }
        })
        .collect()
}

fn stops(grid: path::Grid<'_>, start: Cell, mover: impl Into<Mover>) -> Vec<Cell> {
    let mover = mover.into();
    let Some(start) = super::move_goal(grid, mover, start) else {
        return Vec::new();
    };
    reachable_stops(grid, start, mover, |_, _| true)
}

fn reachable_stops(
    grid: path::Grid<'_>,
    start: Cell,
    mover: Mover,
    allow: impl Fn(Cell, Cell) -> bool,
) -> Vec<Cell> {
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut out = Vec::new();
    while let Some(p) = queue.pop_front() {
        out.push(p);
        for (dx, dy) in path::DIRS {
            let (Some(x), Some(y)) = (
                p.0.checked_add_signed(dx as i16),
                p.1.checked_add_signed(dy as i16),
            ) else {
                continue;
            };
            let next = (x, y);
            if x.abs_diff(start.0).max(y.abs_diff(start.1)) <= GOAL_SEARCH_CELLS as u16
                && !seen.contains(&next)
                && allow(p, next)
                && path::legal_step(grid, mover, p, next)
            {
                seen.insert(next);
                queue.push_back(next);
            }
        }
    }
    out
}

impl Routes<'_> {
    fn occupied_places(&self, owner: u8, members: &BTreeSet<u32>) -> BTreeMap<Cell, [bool; 3]> {
        self.places_held_against(None, owner, members)
    }

    /// Leave out the units that this vehicle would drive over.
    fn places_held_against(
        &self,
        vehicle: Option<&Unit>,
        owner: u8,
        members: &BTreeSet<u32>,
    ) -> BTreeMap<Cell, [bool; 3]> {
        let mut used = BTreeMap::<Cell, [bool; 3]>::new();
        let mut reserve = |p, place: Option<usize>| {
            let taken = used.entry(p).or_default();
            if let Some(i) = place {
                taken[i] = true;
            } else {
                *taken = [true; 3];
            }
        };
        for u in &self.sim.units {
            if u.loco == Loco::Fly
                || !self.knows(u)
                || (members.contains(&u.id) && !u.walking_out())
                || vehicle.is_some_and(|v| self.sim.drives_over(v, u))
            {
                continue;
            }
            let p = cell(u);
            reserve(p, u.infantry_place(owner, &infantry_positions(p)));
            if let Some((goal, place)) = u.planned_stop(owner) {
                reserve(goal, place);
            }
        }
        used
    }
}

impl Sim {
    fn parked_companion(&self, mover: &Unit, other: &Unit) -> bool {
        if !other.path.is_empty()
            || other.attack.is_some()
            || other.guard.is_some()
            || other.steering()
            || other.deploying()
        {
            return false;
        }
        match other.loco {
            Loco::Track | Loco::Hover => {
                other.owner == mover.owner
                    && other.role == Role::Combat
                    && other.target.is_none()
                    && !other.walking_out()
                    && !self.transports.unloading.contains(&other.id)
                    && !self.transports.exit_turns.contains(&other.id)
            }
            Loco::Foot if mover.loco == Loco::Foot => other
                .infantry_place(mover.owner, &infantry_positions(cell(other)))
                .is_some(),
            _ => false,
        }
    }

    // Only a plain ground move can finish beside a parked group. Keep
    // waiting on a blocked way through to a boarding or combat target.
    pub(crate) fn park_near_group(
        &mut self,
        i: usize,
        grid: &TerrainGrid,
        start: Cell,
        goal: Cell,
        occupied: &[Cell],
    ) {
        let u = &self.units[i];
        let mover = self.mover(u);
        let distance = |(x, y): Cell| x.abs_diff(goal.0).max(y.abs_diff(goal.1));
        if !self.uses_field_timing()
            || u.owner != OWNER_PLAYER
            || u.role != Role::Combat
            || u.attack.is_some()
            || u.guard.is_some()
            || self.transports.orders.contains_key(&u.id)
            || self.garrisons.orders.contains_key(&u.id)
            || distance(start) > GOAL_SEARCH_CELLS as u16
        {
            return;
        }
        let walker = match u.loco {
            Loco::Foot if u.heading_for_place(goal) && u.master().is_none() => true,
            Loco::Track | Loco::Hover
                if u.target == Some(centre(goal)) && occupied.contains(&goal) =>
            {
                false
            }
            _ => return,
        };
        let parked: BTreeSet<_> = self
            .units
            .iter()
            .filter(|other| distance(cell(other)) <= GOAL_SEARCH_CELLS as u16)
            .filter(|other| self.parked_companion(u, other))
            .map(cell)
            .collect();
        // A single settled walker stops others crossing a tile, even
        // when there is room to stand beside them. The assigned place
        // can be empty. Moving units never close the last approach.
        if (!walker && !parked.contains(&goal))
            || parked.iter().filter(|&&p| distance(p) == 1).count() != path::DIRS.len()
        {
            return;
        }

        // Expand from the goal through parked units to the first free
        // cell on each side. A walker may also share a parked cell.
        let group: BTreeSet<_> = reachable_stops(grid.into(), goal, mover, |from, _| {
            from == goal || parked.contains(&from)
        })
        .into_iter()
        .collect();
        let used = self
            .routes()
            .occupied_places(u.owner, &BTreeSet::from([u.id]));
        let taken: BTreeSet<_> = occupied.iter().copied().collect();
        // A shared cell can only be the last step. Choose the closest
        // ring, breaking ties by steps from here and then by direction.
        let best = reachable_stops(grid.into(), start, mover, |from, _| {
            from == start || !taken.contains(&from)
        })
        .into_iter()
        .filter(|p| *p != goal && group.contains(p))
        .filter_map(|p| {
            let places = used.get(&p).copied().unwrap_or_default();
            if walker {
                let free = places.iter().position(|&busy| !busy)?;
                Some((p, infantry_positions(p)[free]))
            } else if !places.contains(&true) || (p == start && !parked.contains(&p)) {
                Some((p, centre(p)))
            } else {
                None
            }
        })
        .min_by_key(|&(p, _)| distance(p));
        let Some((stop, target)) = best else {
            return;
        };
        if !walker && stop == start {
            crate::garrison::stop_entry(&mut self.units[i]);
            return;
        }
        let Some(mut approach) = path::find_path_avoiding(grid, mover, start, stop, occupied)
        else {
            return;
        };
        // Reserve a walker's precise place. Vehicles keep the click in
        // case the approach closes before arrival or the crowd leaves.
        if walker {
            self.units[i].target = Some(target);
        } else if let Some(rest) = path::find_path(grid, mover, stop, goal) {
            approach.extend(rest);
        } else {
            return;
        }
        self.units[i].path = approach.into();
    }

    /// The office filled before these walkers arrived. Take the last
    /// available place along each existing route, nearest walkers first.
    pub(crate) fn finish_approaches(&mut self, owner: u8, mut indices: Vec<usize>) {
        indices.sort_by_key(|&i| self.units[i].path.len());
        let ids = indices.iter().map(|&i| self.units[i].id).collect();
        let mut used = self.routes().occupied_places(owner, &ids);
        for i in indices {
            let u = &mut self.units[i];
            let stop = u.path.iter().enumerate().rev().find_map(|(step, &p)| {
                let taken = used.entry(p).or_default();
                let slot = taken.iter().position(|&busy| !busy)?;
                taken[slot] = true;
                Some((step, infantry_positions(p)[slot]))
            });
            if let Some((step, target)) = stop {
                u.path.truncate(step + 1);
                u.target = Some(target);
                u.blocked = 0;
            } else {
                used.insert(cell(u), [true; 3]);
                crate::garrison::stop_entry(u);
            }
        }
    }

    pub(crate) fn group_moves(
        &self,
        commands: &[Command],
        sight: PlayerSight,
    ) -> BTreeMap<(u32, Position), Position> {
        let mut result = BTreeMap::new();
        if commands.len() < 2 || !self.uses_field_timing() {
            return result;
        }
        let Some(terrain) = self.terrain() else {
            return result;
        };
        let mut orders = BTreeMap::<Cell, BTreeSet<u32>>::new();
        for cmd in commands {
            let (Command::Move { id, x, y }
            | Command::Guard {
                id,
                post: Some(GuardPost::Place(x, y)),
            }) = *cmd
            else {
                continue;
            };
            let Some(p) = tile((x, y)).filter(|&p| centre(p) == (x, y)) else {
                continue;
            };
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                continue;
            };
            let u = &self.units[i];
            if u.owner == OWNER_PLAYER
                && u.stance.is_none()
                && u.hp > 0
                && u.speed > Fix::ZERO
                && !self.is_deactivated(u.id)
                && (matches!(u.loco, Loco::Track | Loco::Hover)
                    || (u.loco == Loco::Foot && u.role == Role::Combat && u.master().is_none()))
            {
                orders.entry(p).or_default().insert(id);
            }
        }
        let routes = self.player_routes(sight);
        let grid = routes.grid(terrain);
        let mut reserved = BTreeSet::new();
        for (&goal, ids) in &orders {
            if ids.len() < 2 || terrain.cell(goal.0, goal.1).is_none() {
                continue;
            }
            let mut members: Vec<_> = self.units.iter().filter(|u| ids.contains(&u.id)).collect();
            if !members.iter().any(|u| u.loco == Loco::Foot) {
                continue;
            }
            let mut used = routes.occupied_places(OWNER_PLAYER, ids);
            let foot = stops(grid, goal, Loco::Foot);
            // One list for each kind of wall that a vehicle flattens.
            let mut tracks = BTreeMap::new();
            let mut crushers = None;
            let mut omni_crushers = None;
            // Reserve whole vehicle tiles first. Other groups on this
            // tick retain their own clicks and any stops already assigned.
            members.sort_by_key(|u| u.loco == Loco::Foot);
            let xs = offsets(&members, |p| p.0);
            let ys = offsets(&members, |p| p.1);
            let mut assigned = BTreeSet::new();
            for ((u, dx), dy) in members.into_iter().zip(xs).zip(ys) {
                let vehicle = matches!(u.loco, Loco::Track | Loco::Hover);
                let cells = if vehicle {
                    let mover = self.mover(u);
                    (tracks.entry((mover.loco as u8, mover.flattens)))
                        .or_insert_with(|| stops(grid, goal, mover))
                } else {
                    &foot
                };
                let Some(&(cx, cy)) = cells.first() else {
                    continue;
                };
                let x = i32::from(cx) + dx;
                let y = i32::from(cy) + dy;
                // Vehicles of the same owner and crushing class share a map.
                let crusher_places = if self.can_omni_crush(u) {
                    Some(&mut omni_crushers)
                } else if self.can_crush(u) {
                    Some(&mut crushers)
                } else {
                    None
                };
                let held = if let Some(places) = crusher_places {
                    places.get_or_insert_with(|| {
                        routes.places_held_against(Some(u), OWNER_PLAYER, ids)
                    })
                } else {
                    &used
                };
                let best = cells
                    .iter()
                    .copied()
                    .filter(|&p| {
                        if (p != goal && orders.contains_key(&p)) || reserved.contains(&p) {
                            return false;
                        }
                        let taken = held.get(&p).copied().unwrap_or_default();
                        if vehicle {
                            !assigned.contains(&p) && !taken.contains(&true)
                        } else {
                            taken.contains(&false)
                        }
                    })
                    .min_by_key(|&p| x.abs_diff(i32::from(p.0)) + y.abs_diff(i32::from(p.1)));
                let Some(p) = best else { continue };
                let taken = used.entry(p).or_default();
                let stop = if vehicle {
                    *taken = [true; 3];
                    centre(p)
                } else {
                    let i = slot(source(u))
                        .filter(|&i| !taken[i])
                        .unwrap_or_else(|| taken.iter().position(|v| !*v).unwrap());
                    taken[i] = true;
                    infantry_positions(p)[i]
                };
                assigned.insert(p);
                result.insert((u.id, centre(goal)), stop);
            }
            reserved.extend(assigned);
        }
        result
    }
}
