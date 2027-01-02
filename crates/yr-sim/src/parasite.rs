//! Attack dogs and Terror Drones (#1852). A `LimboLaunch=yes` weapon with a
//! `Parasite=yes` warhead takes its owner off the map while it leaps. A
//! soldier it lands on dies at once. Anything else holds it inside, where it
//! bites on the weapon's reload clock until that unit is gone. Nothing here
//! depends on the ground, so that ships can use it too.
use crate::{
    combat::{cells_to_leptons, types, ARMOR_COUNT},
    hash::Hasher,
    save::{require, SaveError},
    Blow, Event, Fix, Projectile, ShotOrigin, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind, TechnoType};

/// ModEnc on `DefaultToGuardArea`: such a unit looks 1.1 times as far as
/// twice its guard range, which is held to sixteen cells first.
const AREA_CAP: i64 = 16 * 256;
const AREA_SCALE: (i64, i64) = (11, 10);

pub(crate) fn guard_area(range: i64) -> i64 {
    range.saturating_mul(2).min(AREA_CAP) * AREA_SCALE.0 / AREA_SCALE.1
}

/// Furthest ring searched for room to set a unit down.
const LANDING_RINGS: i32 = 2;
/// How far to either side a bite appears to come from.
const BITE_OFFSET: i32 = 128;
/// Longest a blow can hold a rider, in ticks.
const MAX_HOLD: u64 = 2 * crate::save::MAX_STAT as u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Hunter {
    /// Leptons within which an idle one picks its own target.
    scan: i64,
    /// `Natural=yes` leaves anything `Unnatural=yes` alone.
    natural: bool,
    /// `SuppressionThreshold=` of the hunter.
    suppression: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rider {
    pub(crate) unit: Unit,
    /// Ticks to the next bite.
    pub(crate) bite_in: u32,
    /// If the host dies before this tick, the rider dies with it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) shaken: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Resolved with the match. In a save without it a jump is an ordinary shot.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parasites {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) hunters: BTreeMap<u16, Hunter>,
    /// Types that die at once rather than carry anyone.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    infantry: BTreeSet<u16>,
    /// `Parasiteable=no`.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    spared: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unnatural: BTreeSet<u16>,
    /// `UnitRepair=yes` buildings.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    depots: BTreeSet<u16>,
    /// Hunters in the air, by their own id. `attack` still names the target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) leaping: BTreeMap<u32, Unit>,
    /// Hunters inside, by host id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) riders: BTreeMap<u32, Rider>,
}

impl Hunter {
    fn load(rules: &Rules, t: &TechnoType) -> Option<Self> {
        let weapon = rules.weapons.get(t.primary.as_deref()?)?;
        let warhead = rules.warheads.get(weapon.warhead.as_deref()?)?;
        if !weapon.limbo_launch || warhead.parasite != Some(true) {
            return None;
        }
        let spec = WeaponSpec::from_rules(rules, &weapon.id)
            .filter(|w| w.hurts() && w.projectile_speed > Fix::ZERO)?;
        let second = (t.secondary.as_deref())
            .and_then(|id| WeaponSpec::from_rules(rules, id))
            .map_or(Fix::ZERO, |w| w.range);
        let guard = t
            .guard_range
            .filter(|&cells| cells > Decimal::ZERO)
            .map_or(spec.range.max(second), cells_to_leptons);
        let mut scan = i64::from(guard.raw());
        if t.default_to_guard_area == Some(true) {
            scan = guard_area(scan);
        }
        Some(Self {
            scan,
            natural: t.natural == Some(true),
            suppression: t.suppression_threshold.unwrap_or(0).max(0),
        })
    }
}

impl Parasites {
    pub(crate) fn empty(&self) -> bool {
        self.hunters.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"PARASIT1"));
        h.write_u64(self.hunters.len() as u64);
        for (&kind, hunter) in &self.hunters {
            h.write_u64(kind.into());
            h.write_i64(hunter.scan);
            h.write_u64(hunter.natural.into());
            h.write_i64(hunter.suppression);
        }
        for set in [&self.infantry, &self.spared, &self.unnatural, &self.depots] {
            h.write_u64(set.len() as u64);
            for &kind in set {
                h.write_u64(kind.into());
            }
        }
        h.write_u64(self.leaping.len() as u64);
        for unit in self.leaping.values() {
            crate::hash::unit(h, unit);
        }
        h.write_u64(self.riders.len() as u64);
        for (&host, rider) in &self.riders {
            h.write_u64(host.into());
            h.write_u64(rider.bite_in.into());
            h.write_u64(rider.shaken);
            crate::hash::unit(h, &rider.unit);
        }
    }

    /// A blow is about to land on `host`. The rider's `SuppressionThreshold=`
    /// is set against its strength before armour, and a heavier one holds the
    /// rider for twice that less the threshold. Its own bite never does.
    pub(crate) fn shake(&mut self, tick: u64, host: u32, blow: Blow) {
        let Some(rider) = self.riders.get_mut(&host) else {
            return;
        };
        if (blow.origin).is_some_and(|o| o.shooter == rider.unit.id) {
            return;
        }
        let threshold = (self.hunters.get(&rider.unit.kind)).map_or(0, |h| h.suppression);
        if blow.strength > threshold {
            let held = blow.strength.saturating_mul(2).saturating_sub(threshold);
            rider.shaken = tick.saturating_add(held.unsigned_abs().min(MAX_HOLD));
        }
    }

    /// Nothing climbs out from under a hull that crushed its host.
    pub(crate) fn crush(&mut self, host: u32) {
        if let Some(rider) = self.riders.get_mut(&host) {
            rider.shaken = u64::MAX;
        }
    }
}

impl Sim {
    /// New matches only. A match without hunters stores nothing.
    pub fn configure_parasites(&mut self, kinds: &[String], rules: &Rules) {
        let types = types(kinds, rules);
        let mut table = Parasites::default();
        for &(kind, t) in &types {
            if let Some(hunter) = Hunter::load(rules, t) {
                table.hunters.insert(kind, hunter);
            }
        }
        if !table.hunters.is_empty() {
            for &(kind, t) in &types {
                if t.kind == TechnoKind::Infantry {
                    table.infantry.insert(kind);
                }
                if t.parasiteable == Some(false) {
                    table.spared.insert(kind);
                }
                if t.unnatural == Some(true) {
                    table.unnatural.insert(kind);
                }
                if t.kind == TechnoKind::Building && t.unit_repair == Some(true) {
                    table.depots.insert(kind);
                }
            }
        }
        self.parasites = table;
    }

    pub fn has_parasites(&self) -> bool {
        !self.parasites.empty()
    }

    /// Dogs and drones that are off the map, in the air or inside a victim.
    pub fn parasite_units(&self) -> impl Iterator<Item = &Unit> {
        (self.parasites.leaping.values()).chain(self.parasites.riders.values().map(|r| &r.unit))
    }

    /// A dog or drone in the air, as it was when it leapt.
    pub fn leaper(&self, id: u32) -> Option<&Unit> {
        self.parasites.leaping.get(&id)
    }

    /// The parasite inside this unit.
    pub fn parasite_in(&self, host: u32) -> Option<u32> {
        self.parasites.riders.get(&host).map(|r| r.unit.id)
    }

    pub(crate) fn hunts(&self, kind: u16) -> bool {
        self.parasites.hunters.contains_key(&kind)
    }

    /// Leptons an idle hunter looks around it. Other units use their range.
    pub(crate) fn hunting_reach(&self, kind: u16) -> Option<i64> {
        self.parasites.hunters.get(&kind).map(|h| h.scan)
    }

    pub(crate) fn is_depot(&self, kind: u16) -> bool {
        self.parasites.depots.contains(&kind)
    }

    /// Whether this unit's jump can end in that one. Anything suits an
    /// ordinary weapon.
    pub(crate) fn parasite_accepts(&self, u: &Unit, target: u32) -> bool {
        let table = &self.parasites;
        let Some(hunter) = table.hunters.get(&u.kind) else {
            return true;
        };
        // Buildings are never entered.
        let Some(t) = self.ground_unit(target) else {
            return false;
        };
        t.id != u.id
            && t.hp > 0
            && !t.is_airborne()
            && !t.walking_out()
            && !table.spared.contains(&t.kind)
            && !(hunter.natural && table.unnatural.contains(&t.kind))
            && u.weapon.is_some_and(|w| {
                w.verses
                    .get(usize::from(t.armor))
                    .is_some_and(|&v| v > Decimal::ZERO)
            })
            && self.curtain_ticks(target) == 0
            && !self.is_bunkered(target)
            && !table.riders.contains_key(&target)
    }

    /// The hunter has just fired. Take it off the map until the shot lands.
    pub(crate) fn take_off(&mut self, id: u32) {
        self.cancel_entry(id);
        let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        let mut unit = self.units.remove(i);
        unit.target = None;
        unit.path.clear();
        unit.kept = None;
        unit.burst = None;
        unit.drive_turn = None;
        unit.drive_leg = None;
        unit.turret_aim = None;
        unit.landing = None;
        unit.exit_from = None;
        for other in &mut self.units {
            if other.attack == Some(id) {
                other.abandon_target();
            }
        }
        self.parasites.leaping.insert(id, unit);
    }

    pub(crate) fn is_leap(&self, p: &Projectile) -> bool {
        self.parasites.leaping.contains_key(&p.owner)
    }

    /// The shot that is a hunter arrives, `from` the step before.
    pub(crate) fn strike(&mut self, p: &Projectile, from: (Fix, Fix)) {
        let Some(hunter) = self.parasites.leaping.remove(&p.owner) else {
            return;
        };
        let victim = (self.units.binary_search_by_key(&p.target, |u| u.id).ok())
            .filter(|_| self.parasite_accepts(&hunter, p.target));
        let Some(i) = victim else {
            let at = self.target_pos(p.target).unwrap_or((p.x, p.y));
            self.land(hunter, at);
            return;
        };
        let at = (self.units[i].x, self.units[i].y);
        if self.parasites.infantry.contains(&self.units[i].kind) {
            self.events.push(Event::Impact {
                target: p.target,
                x: at.0,
                y: at.1,
                origin: p.origin,
                flight_from: Some(from),
            });
            let victim = &mut self.units[i];
            Self::damage_unit(&mut self.events, victim, victim.hp, p.origin);
            self.land(hunter, at);
            return;
        }
        let rof = hunter.weapon.map_or(1, |w| w.rof_ticks.max(1));
        let host = p.target;
        // Going inside ends an attack-move. A leap does not.
        let mut hunter = hunter;
        hunter.guard = None;
        self.parasites.riders.insert(
            host,
            Rider {
                unit: hunter,
                bite_in: rof,
                shaken: 0,
            },
        );
        // A conversion yard turning to unpack stays a vehicle.
        self.units[i].pending_yard = None;
        self.apply_impact(host, p.damage, p.origin, Some(from));
    }

    /// Bites fall due before this tick's shots land.
    pub(crate) fn parasite_bites(&mut self) {
        if self.parasites.riders.is_empty() {
            return;
        }
        let hosts: Vec<u32> = self.parasites.riders.keys().copied().collect();
        let mut kills = Vec::new();
        for host in hosts {
            let Some(rider) = self.parasites.riders.get_mut(&host) else {
                continue;
            };
            if rider.bite_in > 1 {
                rider.bite_in -= 1;
                continue;
            }
            let Some(weapon) = rider.unit.weapon else {
                continue;
            };
            let (weapon, _) = self.crates.armed(&rider.unit, weapon);
            let parasite = rider.unit.id;
            let rof = weapon.rof_ticks.max(1);
            rider.bite_in = rof;
            let Ok(i) = self.units.binary_search_by_key(&host, |u| u.id) else {
                continue;
            };
            let u = &self.units[i];
            let (x, y, armor, kind, owner, alive) = (u.x, u.y, u.armor, u.kind, u.owner, u.hp > 0);
            // Alternate sides, so the hull rocks to and fro.
            let side = if (self.tick / u64::from(rof)).is_multiple_of(2) {
                BITE_OFFSET
            } else {
                -BITE_OFFSET
            };
            let origin = ShotOrigin {
                shooter: parasite,
                weapon: weapon.source,
                damage: weapon.damage,
            };
            let damage = weapon.damage_against(armor);
            self.apply_impact_at_with(
                host,
                damage,
                Some(origin),
                Some((x + Fix::from_raw(side), y)),
                None,
                true,
            );
            if alive && self.units[i].hp <= 0 {
                kills.push((parasite, kind, owner));
            }
        }
        self.reap_dead();
        for (parasite, kind, owner) in kills {
            self.count_kill(parasite, kind);
            self.credit_kill(parasite, kind, owner);
        }
    }

    /// A host died at `at`. Its rider climbs out, unless a blow still held
    /// it, the host was somewhere it cannot stand, such as on water or in
    /// the air, or no ground nearby takes it.
    pub(crate) fn leave_host(&mut self, host: u32, at: (Fix, Fix), with_it: bool) {
        let Some(mut rider) = self.parasites.riders.remove(&host) else {
            return;
        };
        let home = (at.0.to_int_floor(), at.1.to_int_floor());
        let spot = (!with_it && self.tick >= rider.shaken && self.can_stand_at(&rider.unit, home))
            .then(|| self.landing_spot(&rider.unit, at))
            .flatten();
        match spot {
            Some(spot) => {
                // It is ready for the next one.
                rider.unit.cooldown = 0;
                self.set_down(rider.unit, spot);
            }
            None => {
                let altitude = self.ground_unit(host).map_or(0, Unit::altitude);
                self.die_inside_at_altitude(&rider.unit, at.0, at.1, altitude);
            }
        }
    }

    /// Remove and destroy whatever is inside `host`, and say what it was.
    pub(crate) fn cure(&mut self, host: u32) -> Option<u16> {
        let rider = self.parasites.riders.remove(&host)?;
        let id = rider.unit.id;
        match self.ground_unit(host).map(|u| (u.x, u.y, u.altitude())) {
            Some((x, y, altitude)) => self.die_inside_at_altitude(&rider.unit, x, y, altitude),
            None => {
                self.count_lost(id, rider.unit.owner, rider.unit.kind);
                self.events.push(Event::Died { id });
            }
        }
        // A depot that only takes the rider off has nothing left to do.
        let done = (self.support.orders.get(&host))
            .and_then(|&id| self.buildings.iter().find(|b| b.id == id))
            .filter(|b| self.is_depot(b.kind) || self.bay(b.kind).is_some())
            .is_some_and(|b| {
                !self
                    .ground_unit(host)
                    .is_some_and(|u| self.keeps_support_order(u, b))
            });
        if done {
            self.cancel_entry(host);
        }
        Some(rider.unit.kind)
    }

    /// The end of a tick. Hosts that left the map some other way took their
    /// riders with them, and a hunter whose shot is gone comes back down.
    pub(crate) fn settle_parasites(&mut self) {
        if self.parasites.empty() {
            return;
        }
        if !self.parasites.riders.is_empty() {
            let gone: Vec<u32> = (self.parasites.riders.keys().copied())
                .filter(|&host| self.ground_unit(host).is_none())
                .collect();
            for host in gone {
                self.cure(host);
            }
        }
        // An entry order whose vehicle or building went this tick would
        // refuse a save before the next tick drops it.
        let stale: Vec<u32> = (self.support.orders.iter())
            .filter(|&(&id, &host)| {
                let unit = self.ground_unit(id);
                let building = self.buildings.iter().find(|b| b.id == host);
                !(unit.zip(building)).is_some_and(|(u, b)| self.keeps_support_order(u, b))
            })
            .map(|(&id, _)| id)
            .collect();
        for id in stale {
            self.cancel_entry(id);
        }
        if !self.parasites.leaping.is_empty() {
            let flying: BTreeSet<u32> = self.projectiles.iter().map(|p| p.owner).collect();
            let grounded: Vec<u32> = (self.parasites.leaping.keys().copied())
                .filter(|id| !flying.contains(id))
                .collect();
            for id in grounded {
                if let Some(hunter) = self.parasites.leaping.remove(&id) {
                    let at = (hunter.x, hunter.y);
                    self.land(hunter, at);
                }
            }
        }
        if !self.walls.ordered_hunters.is_empty() {
            let keep: BTreeSet<u32> = self
                .walls
                .ordered_hunters
                .iter()
                .copied()
                .filter(|&id| self.is_ordered_hunter_live(id))
                .collect();
            self.walls.ordered_hunters = keep;
        }
    }

    /// Whether `id` is a live or leaping hunter still carrying an attack target.
    pub(crate) fn is_ordered_hunter_live(&self, id: u32) -> bool {
        let unit = self
            .ground_unit(id)
            .filter(|u| u.hp > 0)
            .or_else(|| self.parasites.leaping.get(&id));
        unit.is_some_and(|u| self.hunts(u.kind) && u.attack.is_some())
    }

    /// The shot's target is gone, so it comes down where it had got to.
    pub(crate) fn drop_leap(&mut self, p: &Projectile) {
        self.walls.ordered_hunters.remove(&p.owner);
        if let Some(hunter) = self.parasites.leaping.remove(&p.owner) {
            self.land(hunter, (p.x, p.y));
        }
    }

    /// Put a leaping hunter back down on the near side of a wall. An explicit
    /// attack order survives while the prey is still valid so the hunter routes
    /// around the wall; a self-chosen target is dropped.
    pub(crate) fn abort_leap_at_wall(&mut self, owner: u32, at: (Fix, Fix)) {
        let Some(mut hunter) = self.parasites.leaping.remove(&owner) else {
            return;
        };
        let keep = self.walls.ordered_hunters.contains(&owner)
            && hunter
                .attack
                .is_some_and(|target| self.parasite_accepts(&hunter, target));
        let spot = self.landing_spot(&hunter, at).unwrap_or(at);
        if keep {
            (hunter.x, hunter.y) = spot;
            let idx = self.units.partition_point(|u| u.id < hunter.id);
            self.units.insert(idx, hunter);
        } else {
            self.walls.ordered_hunters.remove(&owner);
            self.set_down(hunter, spot);
        }
    }

    fn land(&mut self, hunter: Unit, at: (Fix, Fix)) {
        // A leap never loses the dog, even with no room anywhere.
        let spot = self.landing_spot(&hunter, at).unwrap_or(at);
        self.set_down(hunter, spot);
    }

    fn set_down(&mut self, mut unit: Unit, (x, y): (Fix, Fix)) {
        (unit.x, unit.y) = (x, y);
        unit.set_attack_target(None);
        let at = self.units.partition_point(|u| u.id < unit.id);
        self.units.insert(at, unit);
    }

    fn can_stand_at(&self, unit: &Unit, (x, y): (i32, i32)) -> bool {
        let Some(grid) = &self.terrain else {
            return true;
        };
        u16::try_from(x)
            .ok()
            .zip(u16::try_from(y).ok())
            .is_some_and(|(x, y)| grid.passable(unit.loco, x, y))
    }

    /// `at` if that cell is free, else the nearest free one it can stand on.
    /// A crowded spot still beats none.
    fn landing_spot(&self, unit: &Unit, at: (Fix, Fix)) -> Option<(Fix, Fix)> {
        if self.terrain.is_none() {
            return Some(at);
        }
        let home = (at.0.to_int_floor(), at.1.to_int_floor());
        let empty = |cell: (i32, i32)| {
            !(self.units.iter()).any(|u| {
                u.hp > 0 && !u.is_airborne() && (u.x.to_int_floor(), u.y.to_int_floor()) == cell
            })
        };
        let around = (0..=LANDING_RINGS).flat_map(|ring| {
            (-ring..=ring)
                .flat_map(move |dy| (-ring..=ring).map(move |dx| (dx, dy)))
                .filter(move |(dx, dy)| dx.abs().max(dy.abs()) == ring)
                .map(|(dx, dy)| (home.0 + dx, home.1 + dy))
        });
        let centre = |(x, y): (i32, i32)| {
            if (x, y) == home {
                at
            } else {
                let half = Fix::from_raw(128);
                (Fix::from_int(x) + half, Fix::from_int(y) + half)
            }
        };
        (around
            .clone()
            .find(|&c| self.can_stand_at(unit, c) && empty(c)))
        .or_else(|| around.clone().find(|&c| self.can_stand_at(unit, c)))
        .map(centre)
    }

    pub(crate) fn validate_parasites(&self) -> Result<(), SaveError> {
        let table = &self.parasites;
        if table.empty() {
            return require(
                table.leaping.is_empty()
                    && table.riders.is_empty()
                    && table.infantry.is_empty()
                    && table.spared.is_empty()
                    && table.unnatural.is_empty()
                    && table.depots.is_empty(),
                "parasites without hunters",
            );
        }
        require(
            table.hunters.values().all(|h| {
                (0..=crate::save::MAX_STAT).contains(&h.scan)
                    && (0..=crate::save::MAX_STAT).contains(&h.suppression)
            }),
            "invalid hunter",
        )?;
        let hunter = |u: &Unit| {
            u.hp > 0
                && table.hunters.contains_key(&u.kind)
                && u.weapon.is_some()
                && usize::from(u.armor) < ARMOR_COUNT
        };
        for (&id, unit) in &table.leaping {
            require(
                id == unit.id && hunter(unit) && self.projectiles.iter().any(|p| p.owner == id),
                "invalid leap",
            )?;
        }
        for (&host, rider) in &table.riders {
            require(
                hunter(&rider.unit)
                    && rider.shaken.saturating_sub(self.tick) <= MAX_HOLD
                    && rider
                        .unit
                        .weapon
                        .is_some_and(|w| (1..=w.rof_ticks.max(1)).contains(&rider.bite_in))
                    && self
                        .ground_unit(host)
                        .is_some_and(|u| u.hp > 0 && !table.infantry.contains(&u.kind)),
                "invalid rider",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
