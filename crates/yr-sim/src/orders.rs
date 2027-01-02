//! Orders from the keyboard: guard, scatter and cheer (#1921).
use crate::{
    blast::nearest_cell,
    combat::{cells_to_leptons, types, MAX_WEAPON_RANGE},
    garrison,
    hash::Hasher,
    native::lepton_distance,
    parasite, path,
    save::{require, SaveError},
    terrain::Loco,
    Event, Fix, Harvest, PlayerSight, Role, Sim, Unit, GUARD_ARRIVE_CELLS, LEPTONS_PER_CELL,
    OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

/// For rules that leave the keys out. They are the values that ModEnc lists.
const TARGETING_DELAY: i64 = 36;
const STRAY_CELLS: i32 = 2;
const CHEER_RATE: i64 = 300;
const MAX_DELAY: i64 = 10_000;
/// The eight cells around one, clockwise.
const AROUND: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// What a unit guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum GuardPost {
    Place(Fix, Fix),
    /// A unit or a building of the same side, wherever it goes.
    Object(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Guard {
    post: GuardPost,
    owner: u8,
    /// It has had something to do since it last set out for its post.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    away: bool,
}

/// Kept with a match since its first tick. Saves without it refuse the orders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Orders {
    /// Leptons around its post within which a kind of unit finds work.
    areas: BTreeMap<u16, i64>,
    /// `CanPassiveAquire=no` kinds with a `GuardRange`. They choose targets
    /// on guard only.
    roused: BTreeSet<u16>,
    /// Ticks from one look over the area to the next.
    every: u16,
    /// Leptons from a guarded object at which its guard follows.
    stray: i64,
    cheer_rate: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    player_scatter: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    guards: BTreeMap<u32, Guard>,
    /// The tick of the player's last cheer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cheered: Option<u64>,
}

/// Ground over which a guard looks for a target out of its weapon's range.
#[derive(Clone, Copy)]
pub(crate) struct Watch {
    home: (Fix, Fix),
    radius: i64,
    pub(crate) sight: PlayerSight,
}

impl Watch {
    pub(crate) fn covers(&self, at: (Fix, Fix)) -> bool {
        distance(self.home, at) <= self.radius
    }
}

fn distance(a: (Fix, Fix), b: (Fix, Fix)) -> i64 {
    lepton_distance((a.0 - b.0).raw(), (a.1 - b.1).raw()).into()
}

impl Sim {
    /// Install for a new match, like the other tables. Older matches answer
    /// the keys with a notice only.
    pub fn configure_unit_orders(&mut self, kinds: &[String], rules: &Rules) {
        if self.uses_legacy_kernels() {
            return;
        }
        let keys = &rules.globals.orders;
        let (mut areas, mut roused) = (BTreeMap::new(), BTreeSet::new());
        for (kind, t) in types(kinds, rules) {
            if !matches!(t.kind, TechnoKind::Infantry | TechnoKind::Vehicle) {
                continue;
            }
            // Without a `GuardRange` the primary weapon decides.
            let weapon = (t.primary.as_ref().or(t.secondary.as_ref()))
                .and_then(|id| rules.weapons.get(id)?.range)
                .map_or(0, |range| range.to_leptons());
            let own = (t.guard_range)
                .map(|cells| i64::from(cells_to_leptons(cells).raw()))
                .filter(|&range| range > 0);
            // `GuardRange` of an Engineer is its sight with the five cells
            // that a guide gives it on guard, so it is the area itself.
            let area = match own {
                Some(range) if t.engineer == Some(true) => range,
                own => parasite::guard_area(own.unwrap_or(weapon)).max(weapon),
            };
            if area > 0 {
                areas.insert(kind, area.min(MAX_WEAPON_RANGE.into()));
            }
            if t.can_passive_acquire == Some(false) && own.is_some() {
                roused.insert(kind);
            }
        }
        let delay = |ticks: Option<i64>, usual| ticks.unwrap_or(usual).clamp(1, MAX_DELAY) as u16;
        self.orders = Some(Box::new(Orders {
            areas,
            roused,
            every: delay(keys.guard_area_targeting_delay, TARGETING_DELAY),
            stray: (keys.guard_mode_stray)
                .map_or(Fix::from_int(STRAY_CELLS), cells_to_leptons)
                .raw()
                .clamp(LEPTONS_PER_CELL, MAX_WEAPON_RANGE)
                .into(),
            cheer_rate: delay(keys.maximum_cheer_rate, CHEER_RATE),
            player_scatter: keys.player_scatter,
            guards: BTreeMap::new(),
            cheered: None,
        }));
    }

    pub fn uses_unit_orders(&self) -> bool {
        self.orders.is_some()
    }

    /// What a unit guards, if it does.
    pub fn guard_post(&self, id: u32) -> Option<GuardPost> {
        Some(self.orders.as_ref()?.guards.get(&id)?.post)
    }

    pub(crate) fn guards(&self, id: u32) -> bool {
        self.guard_post(id).is_some()
    }

    /// A unit that can walk somewhere and stay there. Miners keep to their
    /// ore and slaves to their master, a plane cannot wait in the air, and a
    /// deployed soldier or a tank in a bunker is on guard as it is.
    fn free_to_move(&self, u: &Unit) -> bool {
        u.hp > 0
            && u.speed.raw() > 0
            && u.owner != OWNER_NEUTRAL
            && u.flight.is_none()
            && u.stance.is_none()
            && u.master().is_none()
            && !self.is_deactivated(u.id)
            && !self.is_bunkered(u.id)
            && self.docked_at(u.id).is_none()
            && !self.transports.unloading.contains(&u.id)
            && !self.transports.exit_turns.contains(&u.id)
    }

    pub fn can_guard(&self, u: &Unit) -> bool {
        self.uses_unit_orders() && u.role == Role::Combat && self.free_to_move(u)
    }

    /// A miner steps aside from its ore. One on its way to or from a refinery
    /// is moving already.
    pub fn can_scatter(&self, u: &Unit) -> bool {
        self.uses_unit_orders()
            && self.free_to_move(u)
            && !u.walking_out()
            && (u.role == Role::Combat || u.harvest == Harvest::Idle || self.gathers(u))
    }

    /// A scattered miner that has not reached its cell yet.
    pub(crate) fn steps_aside(&self, i: usize) -> bool {
        let u = &self.units[i];
        self.uses_unit_orders() && u.target.is_some() && u.attack.is_none()
    }

    fn gathers(&self, u: &Unit) -> bool {
        self.reachable_ore && matches!(u.harvest, Harvest::Loading(_) | Harvest::Waiting(_))
    }

    /// Where the object that `u` is to guard stands, as close to `u` as its
    /// foundation comes. Nothing if it is gone or on another side.
    fn post_at(&self, u: &Unit, post: GuardPost) -> Option<(Fix, Fix)> {
        let id = match post {
            GuardPost::Place(x, y) => return Some((x, y)),
            GuardPost::Object(id) => id,
        };
        if let Some(o) = (self.ground_unit(id)).or_else(|| self.parasites.leaping.get(&id)) {
            return (o.hp > 0 && o.owner == u.owner).then_some((o.x, o.y));
        }
        let b = &self.buildings[self.buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        (b.hp > 0 && b.owner == u.owner).then(|| nearest_cell(b, (u.x, u.y)))
    }

    /// Without a post the unit guards the place where it is.
    pub(crate) fn order_guard(&mut self, id: u32, post: Option<GuardPost>) {
        let Some(u) = self.ground_unit(id).filter(|u| self.can_guard(u)) else {
            return;
        };
        let here = match u.landing {
            Some(cell) => garrison::centre(cell),
            None => (u.x, u.y),
        };
        let owner = u.owner;
        let post = post.filter(|&post| post != GuardPost::Object(id));
        let post = post.unwrap_or(GuardPost::Place(here.0, here.1));
        let real = match post {
            GuardPost::Place(x, y) => self.ground_point_valid((x, y)),
            GuardPost::Object(_) => self.post_at(u, post).is_some(),
        };
        if !real {
            return;
        }
        match post {
            GuardPost::Place(x, y) if (x, y) != here => self.order_move(id, (x, y)),
            _ => self.halt(id),
        }
        if let Some(orders) = &mut self.orders {
            let away = false;
            orders.guards.insert(id, Guard { post, owner, away });
        }
    }

    /// Any other order takes the unit off guard.
    pub(crate) fn forget_guard(&mut self, id: u32) {
        if let Some(orders) = &mut self.orders {
            orders.guards.remove(&id);
        }
    }

    /// Each guard keeps its target or finds one, and otherwise goes back to
    /// its post.
    pub(crate) fn guard_phase(&mut self, sight: PlayerSight) {
        let Some(orders) = &self.orders else { return };
        let guards: Vec<(u32, Guard)> = orders.guards.iter().map(|(&id, &g)| (id, g)).collect();
        for (id, mut guard) in guards {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                continue;
            };
            let before = guard;
            self.keep_guard(i, &mut guard, sight);
            if let Some(orders) = self.orders.as_mut().filter(|_| guard != before) {
                orders.guards.insert(id, guard);
            }
        }
    }

    fn keep_guard(&mut self, i: usize, guard: &mut Guard, sight: PlayerSight) {
        self.clear_invalid_target(i);
        let u = &self.units[i];
        let (id, at) = (u.id, (u.x, u.y));
        let (Some(orders), Some(home)) = (&self.orders, self.post_at(u, guard.post)) else {
            return;
        };
        if u.hp <= 0
            || u.walking_out()
            || u.pending_yard.is_some()
            || self.is_deactivated(id)
            || self.engineers.orders.contains_key(&id)
        {
            return;
        }
        let stray = orders.stray;
        let turn = (self.tick + u64::from(id)).is_multiple_of(orders.every.into());
        let radius = orders.areas.get(&u.kind).copied().unwrap_or(0);
        let watch = Watch {
            home,
            radius,
            sight,
        };
        let near = watch.covers(at);
        if let Some(target) = u.attack {
            let (covered, reached) = self.target_info(target).map_or((false, false), |t| {
                (watch.covers(t.pos), self.reaches(u, &t))
            });
            if near && (covered || reached) {
                guard.away = true;
                return;
            }
            self.units[i].abandon_target();
            self.units[i].drive_turn = None;
        }
        if near && turn && self.find_work(i, &watch) {
            return;
        }
        let back = std::mem::take(&mut guard.away);
        let gap = distance(at, home);
        let u = &self.units[i];
        let goal = match guard.post {
            GuardPost::Place(..) => {
                let lost = u.target.is_none()
                    && turn
                    && gap > i64::from(Fix::from_int(GUARD_ARRIVE_CELLS).raw());
                (back || lost).then_some(home)
            }
            GuardPost::Object(post) => {
                let moves = (self.ground_unit(post)).is_some_and(|o| o.target.is_some());
                match u.target {
                    _ if gap <= stray => {
                        if u.target.is_some() {
                            let u = &mut self.units[i];
                            u.target = None;
                            u.path.clear();
                            u.drive_turn = None;
                        }
                        None
                    }
                    Some(goal) => (back || distance(goal, home) > stray).then_some(home),
                    None => (back || moves || turn).then_some(home),
                }
            }
        };
        let Some(goal) = goal else { return };
        let open = goal != at && self.can_move_to(id, goal.0, goal.1);
        let u = &mut self.units[i];
        u.path.clear();
        u.blocked = 0;
        u.target = open.then_some(goal);
    }

    /// Whether the unit's weapon reaches a target from where it stands.
    fn reaches(&self, u: &Unit, target: &crate::TargetInfo) -> bool {
        self.armament(u).is_some_and(|(mode, w)| {
            self.targeting(u, mode, &w)(target.pos, target.class).is_some_and(|r| r.in_range)
        })
    }

    /// Set the unit to work on the nearest thing it can do something about.
    fn find_work(&mut self, i: usize, watch: &Watch) -> bool {
        let u = &self.units[i];
        let id = u.id;
        if self.is_engineer(u) {
            let Some((building, action)) = self.engineer_job(u, watch) else {
                return false;
            };
            // The approach ends like any other order, and this guard goes on.
            let guard = (self.orders.as_ref()).and_then(|o| o.guards.get(&id).copied());
            self.order_engineer(id, building, action, watch.sight);
            if let Some((orders, guard)) = self.orders.as_mut().zip(guard) {
                orders.guards.insert(
                    id,
                    Guard {
                        away: true,
                        ..guard
                    },
                );
            }
            return true;
        }
        let target = if self.is_repair_carrier(id) {
            (self.units.iter())
                .filter(|o| watch.covers((o.x, o.y)) && self.can_repair_vehicle(id, o.id))
                .min_by_key(|o| (distance((u.x, u.y), (o.x, o.y)), o.id))
                .map(|o| o.id)
        } else {
            let roused = (self.orders.as_ref()).is_some_and(|o| o.roused.contains(&u.kind));
            (roused || self.can_passive_acquire(u))
                .then(|| self.nearest_hostile(i, Some(watch)))
                .flatten()
        };
        let Some(target) = target else { return false };
        let stationary = self.guard_holds_position(u);
        let u = &mut self.units[i];
        u.attack = Some(target);
        u.stationary_attack = stationary;
        u.target = None;
        u.path.clear();
        self.walls.ordered_hunters.remove(&id);
        true
    }

    /// An Engineer on guard saves its own buildings from the red and takes
    /// those of its enemies, and leaves neutral ones alone (readme of the
    /// original game, section 3.1).
    fn engineer_job(&self, u: &Unit, watch: &Watch) -> Option<(u32, crate::EngineerAction)> {
        use crate::EngineerAction::Repair;
        let mut jobs: Vec<_> = (self.buildings.iter())
            .filter(|b| b.owner != OWNER_NEUTRAL && !self.engineer_sent_to(b.id))
            .filter_map(|b| Some((b, self.engineer_action(b, watch.sight)?)))
            .filter(|&(b, action)| action != Repair || self.red_health(b))
            .map(|(b, action)| (nearest_cell(b, (u.x, u.y)), b, action))
            .filter(|&(at, ..)| watch.covers(at))
            .map(|(at, b, action)| (distance((u.x, u.y), at), b, action))
            .collect();
        jobs.sort_by_key(|&(far, b, _)| (far, b.id));
        (jobs.into_iter())
            .find(|&(_, b, action)| self.can_send_engineer(u, b, action, watch.sight))
            .map(|(_, b, action)| (b.id, action))
    }

    /// At the end of a tick, take off guard whatever can no longer do it. A
    /// guard that has lost what it guarded stays where it is.
    pub(crate) fn settle_guards(&mut self) {
        let Some(mut orders) = self.orders.take() else {
            return;
        };
        orders.guards.retain(|id, guard| {
            let leaping = self.parasites.leaping.get(id);
            let Some(u) = leaping.or_else(|| self.ground_unit(*id)) else {
                return false;
            };
            let on_duty = u.owner == guard.owner
                && u.hp > 0
                && u.role == Role::Combat
                && u.stance.is_none()
                && u.master().is_none()
                && u.pending_yard.is_none()
                && !self.is_bunkered(*id)
                && !self.transports.unloading.contains(id);
            if on_duty && self.post_at(u, guard.post).is_none() {
                guard.post = GuardPost::Place(u.x, u.y);
            }
            on_duty
        });
        self.orders = Some(orders);
    }

    /// Step to a free cell beside this one, in a direction left to chance.
    pub(crate) fn scatter(&mut self, id: u32) {
        let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        if !self.can_scatter(&self.units[i]) {
            return;
        }
        let first = self.next_random() as usize % AROUND.len();
        let u = &self.units[i];
        let (from, mover) = (garrison::cell(u), self.mover(u));
        let mut taken = self.occupied_cells_except(i);
        taken.extend(
            (self.units.iter().filter(|o| o.id != id))
                .filter_map(|o| o.target)
                .filter_map(|(x, y)| {
                    let x = u16::try_from(x.to_int_floor()).ok()?;
                    Some((x, u16::try_from(y.to_int_floor()).ok()?))
                }),
        );
        let to = (0..AROUND.len())
            .map(|n| AROUND[(first + n) % AROUND.len()])
            .filter_map(|(dx, dy)| {
                let x = u16::try_from(i32::from(from.0) + dx).ok()?;
                Some((x, u16::try_from(i32::from(from.1) + dy).ok()?))
            })
            .find(|to| {
                let open = |grid| path::legal_step(path::Grid::from(grid), mover, from, *to);
                !taken.contains(to) && self.terrain.as_ref().is_none_or(open)
            });
        if let Some(to) = to {
            let gathers = self.gathers(&self.units[i]);
            self.order_move(id, garrison::centre(to));
            if gathers {
                // It looks for ore again when it has got there.
                self.units[i].harvest = Harvest::Waiting(1);
            }
        }
    }

    /// With `PlayerScatter=yes` whoever of the player's stands idle and is
    /// hit, steps aside. `Scatter=no` of their missions keeps the others and
    /// miners at work in place.
    pub(crate) fn scatter_from_hits(&mut self, first_event: usize) {
        if !self.orders.as_ref().is_some_and(|o| o.player_scatter) {
            return;
        }
        let hit: BTreeSet<u32> = (self.events[first_event..].iter())
            .filter_map(|e| match *e {
                Event::Hit { target, damage, .. } if damage > 0 => Some(target),
                _ => None,
            })
            .collect();
        for id in hit {
            let idle = self.ground_unit(id).is_some_and(|u| {
                u.owner == OWNER_PLAYER
                    && !self.gathers(u)
                    && u.target.is_none()
                    && u.attack.is_none()
                    && u.attack_ground.is_none()
                    && u.guard.is_none()
                    && !self.guards(id)
            });
            if idle {
                self.scatter(id);
            }
        }
    }

    /// The tick of the player's last cheer, for the soldiers that act it out.
    pub fn cheered(&self) -> Option<u64> {
        self.orders.as_ref()?.cheered
    }

    /// The player has somebody to cheer, and the last time is long enough ago.
    pub fn can_cheer(&self) -> bool {
        self.orders.as_ref().is_some_and(|orders| {
            (orders.cheered).is_none_or(|at| self.tick - at >= u64::from(orders.cheer_rate))
                && self.units.iter().any(|u| {
                    u.owner == OWNER_PLAYER
                        && u.hp > 0
                        && u.loco == Loco::Foot
                        && u.master().is_none()
                })
        })
    }

    pub(crate) fn cheer(&mut self) {
        if !self.can_cheer() {
            return;
        }
        let tick = self.tick;
        if let Some(orders) = &mut self.orders {
            orders.cheered = Some(tick);
            self.events.push(Event::Cheered);
        }
    }

    pub(crate) fn hash_orders(&self, h: &mut Hasher) {
        let Some(orders) = &self.orders else { return };
        h.write_u64(u64::from_be_bytes(*b"KEYORDER"));
        h.write_u64(orders.areas.len() as u64);
        for (&kind, &area) in &orders.areas {
            h.write_u64(kind.into());
            h.write_i64(area);
        }
        h.write_u64(orders.roused.len() as u64);
        for &kind in &orders.roused {
            h.write_u64(kind.into());
        }
        h.write_u64(orders.every.into());
        h.write_i64(orders.stray);
        h.write_u64(orders.cheer_rate.into());
        h.write_u64(orders.player_scatter.into());
        h.write_u64(orders.guards.len() as u64);
        for (&id, guard) in &orders.guards {
            h.write_u64(id.into());
            match guard.post {
                GuardPost::Place(x, y) => {
                    h.write_u64(0);
                    h.write_i64(x.raw().into());
                    h.write_i64(y.raw().into());
                }
                GuardPost::Object(id) => {
                    h.write_u64(1);
                    h.write_u64(id.into());
                }
            }
            h.write_u64(guard.owner.into());
            h.write_u64(guard.away.into());
        }
        h.write_u64(orders.cheered.is_some().into());
        h.write_u64(orders.cheered.unwrap_or(0));
    }

    /// Whether the table names only kinds of the roster.
    pub fn order_kinds_fit(&self, kinds: usize) -> bool {
        (self.orders.as_ref()).is_none_or(|o| o.areas.keys().all(|&k| usize::from(k) < kinds))
    }

    pub(crate) fn validate_orders(&self) -> Result<(), SaveError> {
        let Some(orders) = &self.orders else {
            return Ok(());
        };
        let reach = 1..=i64::from(MAX_WEAPON_RANGE);
        let delay = 1..=MAX_DELAY as u16;
        require(
            !self.uses_legacy_kernels()
                && orders.areas.values().all(|area| reach.contains(area))
                && orders
                    .roused
                    .iter()
                    .all(|kind| orders.areas.contains_key(kind))
                && (i64::from(LEPTONS_PER_CELL)..=*reach.end()).contains(&orders.stray)
                && delay.contains(&orders.every)
                && delay.contains(&orders.cheer_rate)
                && orders.cheered.is_none_or(|at| at < self.tick),
            "invalid rules for keyboard orders",
        )?;
        for (id, guard) in &orders.guards {
            let leaping = self.parasites.leaping.get(id);
            let u = leaping.or_else(|| self.ground_unit(*id));
            require(
                u.is_some_and(|u| {
                    u.owner == guard.owner
                        && u.hp > 0
                        && u.role == Role::Combat
                        && u.stance.is_none()
                        && u.flight.is_none()
                        && u.guard.is_none()
                        && guard.post != GuardPost::Object(*id)
                        && self.post_at(u, guard.post).is_some()
                }),
                "invalid guard order",
            )?;
            if let GuardPost::Place(x, y) = guard.post {
                require(
                    self.ground_point_valid((x, y)),
                    "guard post outside the map",
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
