//! Tank Bunkers (`Bunker=yes`, #1859): eligible turreted ground vehicles drive
//! in, raise protective walls and fire with the global bunker bonuses.
//! Saves without this table keep Tank Bunkers inert with identical bytes.
use crate::{
    combat::{slots, types, MAX_WEAPON_RANGE, OCCUPANT},
    garrison::{cell, centre, stop_entry},
    hash::Hasher,
    native,
    save::{require, SaveError, MAX_STAT},
    terrain::Loco,
    Building, Event, Fix, Role, Sim, Unit, WeaponSpec, OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind, TechnoType};

#[cfg(test)]
mod tests;

const MAX_MULTIPLIER: Decimal = Decimal::from_int(1000);
/// `BunkerWeaponRangeBonus=2` applies when the rules leave it out.
const DEFAULT_RANGE_BONUS: i32 = 512;
const MELEE_RANGE: i32 = 384;
const ELITE_SLOT: u8 = 128;

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BunkerRules {
    hosts: BTreeSet<u16>,
    eligible: BTreeSet<u16>,
    damage_multiplier: Decimal,
    rof_multiplier: Decimal,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    range_bonus: i32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    penetrating: BTreeMap<u16, BTreeSet<u8>>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TankBunkers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<BunkerRules>,
    /// Vehicles driving towards a Tank Bunker, keyed by vehicle ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) orders: BTreeMap<u32, u32>,
    /// Occupied Tank Bunkers, keyed by building ID -> vehicle ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) inside: BTreeMap<u32, u32>,
}

/// Scales the firing rate like `OccupyROFMultiplier` (higher = shorter delay).
pub(crate) fn reload_ticks(rof: u32, rate: Decimal) -> u32 {
    if rof == 0 || rate <= Decimal::ZERO || rate == Decimal::ONE {
        return rof;
    }
    let scaled = u64::from(rof) * Decimal::ONE.units() as u64;
    scaled
        .div_ceil(rate.units() as u64)
        .clamp(1, u64::from(u32::MAX)) as u32
}

/// Whether a vehicle type may enter a Tank Bunker per rules and ModEnc:
/// ground vehicle, `Bunkerable != no`, `Turret=yes`, not Hover/Float, not a
/// harvester or deployable MCV, and carries a combat weapon.
fn vehicle_eligible(rules: &Rules, t: &TechnoType) -> bool {
    if t.kind != TechnoKind::Vehicle
        || t.naval == Some(true)
        || t.considered_aircraft == Some(true)
        || t.bunkerable == Some(false)
        || !t.has_turret
        || t.harvester == Some(true)
        || t.deploys_into.is_some()
    {
        return false;
    }
    if t.speed_type
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("Hover") || s.eq_ignore_ascii_case("Float"))
    {
        return false;
    }
    let has_primary = t
        .primary
        .as_deref()
        .and_then(|id| WeaponSpec::trigger(rules, id))
        .is_some_and(|w| w.hurts());
    has_primary || t.is_charge_turret || t.gattling.is_some()
}

fn weapon_penetrates(rules: &Rules, weapon_id: &str, elite: bool) -> bool {
    let Some(w) = rules.weapons.get(weapon_id) else {
        return false;
    };
    let Some(wh_id) = w.impact_warhead_for(elite) else {
        return false;
    };
    rules
        .warheads
        .get(wh_id)
        .is_some_and(|wh| wh.penetrates_bunker == Some(true))
}

fn penetrating_slots(rules: &Rules, t: &TechnoType) -> BTreeSet<u8> {
    let mut set = BTreeSet::new();
    for (slot, id) in slots(t) {
        if weapon_penetrates(rules, id, false) {
            set.insert(slot);
        }
        if weapon_penetrates(rules, id, true) {
            set.insert(slot | ELITE_SLOT);
        }
    }
    if t.occupier == Some(true) {
        if let Some(id) = t.occupy_weapon.as_deref().or(t.primary.as_deref()) {
            if weapon_penetrates(rules, id, false) {
                set.insert(OCCUPANT);
            }
        }
    }
    if let Some(et) = crate::elite_type(rules, t) {
        for (slot, id) in slots(&et) {
            if weapon_penetrates(rules, id, true) {
                set.insert(slot | ELITE_SLOT);
            }
        }
        if let Some(id) = et.occupy_weapon.as_deref().or(et.primary.as_deref()) {
            if weapon_penetrates(rules, id, true) {
                set.insert(OCCUPANT | ELITE_SLOT);
            }
        }
    }
    set
}

impl TankBunkers {
    pub(crate) fn empty(&self) -> bool {
        self.rules.is_none() && self.orders.is_empty() && self.inside.is_empty()
    }

    pub(crate) fn damage_factor(&self) -> Decimal {
        self.rules
            .as_ref()
            .map_or(Decimal::ONE, |r| r.damage_multiplier)
    }

    pub(crate) fn rof_factor(&self) -> Decimal {
        self.rules
            .as_ref()
            .map_or(Decimal::ONE, |r| r.rof_multiplier)
    }

    pub(crate) fn range_bonus(&self) -> i32 {
        self.rules.as_ref().map_or(0, |r| r.range_bonus)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        let Some(r) = &self.rules else { return };
        h.write_u64(u64::from_be_bytes(*b"TNKBNK01"));
        h.write_u64(r.hosts.len() as u64);
        for &k in &r.hosts {
            h.write_u64(k.into());
        }
        h.write_u64(r.eligible.len() as u64);
        for &k in &r.eligible {
            h.write_u64(k.into());
        }
        h.write_i64(r.damage_multiplier.units());
        h.write_i64(r.rof_multiplier.units());
        h.write_i64(i64::from(r.range_bonus));
        h.write_u64(r.penetrating.len() as u64);
        for (&kind, slots) in &r.penetrating {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for &slot in slots {
                h.write_u64(slot.into());
            }
        }
        h.write_u64(self.orders.len() as u64);
        for (&u, &b) in &self.orders {
            h.write_u64(u.into());
            h.write_u64(b.into());
        }
        h.write_u64(self.inside.len() as u64);
        for (&b, &u) in &self.inside {
            h.write_u64(b.into());
            h.write_u64(u.into());
        }
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint.
    pub fn configure_tank_bunkers(&mut self, kinds: &[String], rules: &Rules) {
        self.bunkers = TankBunkers::default();
        if self.uses_legacy_kernels() {
            return;
        }
        let type_list = types(kinds, rules);
        let hosts: BTreeSet<u16> = type_list
            .iter()
            .filter_map(|&(kind, t)| {
                (t.kind == TechnoKind::Building && t.bunker == Some(true)).then_some(kind)
            })
            .collect();
        if hosts.is_empty() {
            return;
        }
        let eligible: BTreeSet<u16> = type_list
            .iter()
            .filter_map(|&(kind, t)| vehicle_eligible(rules, t).then_some(kind))
            .collect();
        let damage_multiplier = rules
            .globals
            .bunker_damage_multiplier
            .map(Decimal::abs)
            .filter(|&d| d > Decimal::ZERO && d <= MAX_MULTIPLIER)
            .unwrap_or(Decimal::ONE);
        let rof_multiplier = rules
            .globals
            .bunker_rof_multiplier
            .filter(|&d| d > Decimal::ZERO && d <= MAX_MULTIPLIER)
            .unwrap_or(Decimal::ONE);
        let range_bonus = rules
            .globals
            .bunker_weapon_range_bonus
            .and_then(|d| i32::try_from(d.to_leptons()).ok())
            .filter(|&r| (0..=MAX_WEAPON_RANGE).contains(&r))
            .unwrap_or(DEFAULT_RANGE_BONUS);
        let mut penetrating = BTreeMap::new();
        for &(kind, t) in &type_list {
            let slots = penetrating_slots(rules, t);
            if !slots.is_empty() {
                penetrating.insert(kind, slots);
            }
        }
        self.bunkers.rules = Some(BunkerRules {
            hosts,
            eligible,
            damage_multiplier,
            rof_multiplier,
            range_bonus,
            penetrating,
        });
    }

    pub fn uses_tank_bunkers(&self) -> bool {
        self.bunkers.rules.is_some()
    }

    pub fn is_tank_bunker(&self, kind: u16) -> bool {
        self.bunkers
            .rules
            .as_ref()
            .is_some_and(|r| r.hosts.contains(&kind))
    }

    /// The vehicle currently parked inside Tank Bunker `building`, if any.
    pub fn bunker_occupant(&self, building: u32) -> Option<u32> {
        self.bunkers.inside.get(&building).copied()
    }

    /// The Tank Bunker currently housing `unit`, if any.
    pub fn bunker_of(&self, unit: u32) -> Option<u32> {
        if self.bunkers.inside.is_empty() {
            return None;
        }
        self.bunkers
            .inside
            .iter()
            .find_map(|(&b, &u)| (u == unit).then_some(b))
    }

    pub fn is_bunkered(&self, unit: u32) -> bool {
        self.bunker_of(unit).is_some()
    }

    pub(crate) fn bunker_range_bonus(&self, unit: u32) -> i32 {
        if self.is_bunkered(unit) {
            self.bunkers.range_bonus()
        } else {
            0
        }
    }

    pub(crate) fn bunkered_weapon(&self, unit: u32, mut w: WeaponSpec) -> (WeaponSpec, bool) {
        if !self.is_bunkered(unit) {
            return (w, false);
        }
        let Some(r) = &self.bunkers.rules else {
            return (w, false);
        };
        w.range = Fix::from_raw(
            w.range
                .raw()
                .saturating_add(r.range_bonus)
                .min(MAX_WEAPON_RANGE),
        );
        if r.damage_multiplier != Decimal::ONE && w.damage > 0 {
            w.damage = r.damage_multiplier.mul_int(w.damage).clamp(1, MAX_STAT);
        }
        w.rof_ticks = reload_ticks(w.rof_ticks, r.rof_multiplier);
        (w, true)
    }

    pub(crate) fn weapon_penetrates_bunker(&self, kind: u16, slot: u8, elite: bool) -> bool {
        let Some(r) = &self.bunkers.rules else {
            return false;
        };
        let Some(slots) = r.penetrating.get(&kind) else {
            return false;
        };
        let key = if elite { slot | ELITE_SLOT } else { slot };
        slots.contains(&key)
    }

    /// Armour of the Tank Bunker around `unit`, if it is in one.
    pub(crate) fn bunker_armor(&self, unit: u32) -> Option<u8> {
        let host = self.bunker_of(unit)?;
        let i = self.buildings.binary_search_by_key(&host, |b| b.id).ok()?;
        Some(self.buildings[i].armor)
    }

    /// A penetrating weapon still has to hurt the armour of the occupied
    /// bunker that `target` is, or stands in, to reach the vehicle.
    pub(crate) fn reaches_into_bunker(
        &self,
        w: &WeaponSpec,
        target: u32,
        penetrates: bool,
    ) -> bool {
        penetrates && {
            let inside = self.bunker_occupant(target).unwrap_or(target);
            self.bunker_armor(inside)
                .is_none_or(|armor| w.damage_against(armor) > 0)
        }
    }

    /// Weapons of less than a cell and a half find nobody in a Tank Bunker.
    pub(crate) fn bunker_accepts(&self, u: &Unit, target: u32) -> bool {
        u.weapon.is_none_or(|w| w.range.raw() >= MELEE_RANGE) || !self.is_bunkered(target)
    }

    pub fn can_enter_bunker(&self, u: &Unit, b: &Building) -> bool {
        let Some(r) = &self.bunkers.rules else {
            return false;
        };
        r.hosts.contains(&b.kind)
            && b.hp > 0
            && b.packing.is_none()
            && b.size.0.max(b.size.1) > 1
            && self.bunker_occupant(b.id).is_none()
            && u.hp > 0
            && u.owner != OWNER_NEUTRAL
            && u.owner == b.owner
            && u.loco == Loco::Track
            && u.role == Role::Combat
            && u.speed > Fix::ZERO
            && u.master().is_none()
            && u.stance.is_none()
            && u.pending_yard.is_none()
            && !u.walking_out()
            && r.eligible.contains(&u.kind)
            && !self.is_bunkered(u.id)
            && self.parasite_in(u.id).is_none()
            && !self.transports.unloading.contains(&u.id)
            && !self.turning_to_unload(u.id)
    }

    /// Free passable track cell on the bunker's perimeter, nearest to `towards` if given.
    fn bunker_exit_cell(&self, b: &Building, towards: Option<(Fix, Fix)>) -> Option<(u16, u16)> {
        let grid = self.terrain.as_ref()?;
        let free = |p: (u16, u16)| {
            grid.passable(Loco::Track, p.0, p.1)
                && self
                    .units
                    .iter()
                    .all(|u| u.hp <= 0 || u.loco == Loco::Fly || cell(u) != p)
        };
        let mut candidates = crate::footprint_perimeter(b.cell, b.size).filter(|&p| free(p));
        if let Some(goal) = towards {
            candidates.min_by_key(|&p| {
                let (cx, cy) = centre(p);
                (crate::dist2(goal.0 - cx, goal.1 - cy), p.1, p.0)
            })
        } else {
            candidates.next()
        }
    }

    pub fn can_evacuate_bunker(&self, b: &Building) -> bool {
        b.owner == OWNER_PLAYER
            && b.hp > 0
            && self.bunker_occupant(b.id).is_some()
            && self.bunker_exit_cell(b, None).is_some()
    }

    pub(crate) fn order_bunker_entry(&mut self, id: u32, building: u32) -> bool {
        let Some(index) = self.units.iter().position(|u| u.id == id) else {
            return false;
        };
        let u = &self.units[index];
        let Some(host) = self.buildings.iter().find(|b| b.id == building) else {
            return false;
        };
        if !self.can_enter_bunker(u, host) {
            return false;
        }
        let Some(path) = self.routes().approach_path(u, host) else {
            return false;
        };
        self.start_approach(index, path);
        self.engineers.orders.remove(&id);
        self.transports.orders.remove(&id);
        self.garrisons.orders.remove(&id);
        self.demolitions.orders.remove(&id);
        self.support.orders.remove(&id);
        self.bunkers.orders.insert(id, building);
        true
    }

    pub(crate) fn admit_bunkers(&mut self) {
        if self.bunkers.orders.is_empty() {
            return;
        }
        for (id, building) in std::mem::take(&mut self.bunkers.orders) {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                continue;
            };
            let Some(host) = self
                .buildings
                .iter()
                .find(|b| b.id == building && b.hp > 0)
                .cloned()
            else {
                stop_entry(&mut self.units[i]);
                continue;
            };
            let u = &self.units[i];
            if !self.can_enter_bunker(u, &host) {
                stop_entry(&mut self.units[i]);
                continue;
            }
            if u.walking_out()
                || !crate::beside_footprint(host.cell, host.size, cell(u))
                || !u.path.is_empty()
            {
                if u.target.is_some() {
                    self.bunkers.orders.insert(id, building);
                }
                continue;
            }
            self.cancel_boarders(id);
            let pos = host.centre();
            let u = &mut self.units[i];
            stop_entry(u);
            u.drive_turn = None;
            u.drive_leg = None;
            u.burst = None;
            u.kept = None;
            u.passing = None;
            u.set_attack_target(None);
            u.attack_ground = None;
            u.guard = None;
            (u.x, u.y) = pos;
            // The hull comes to rest facing the bottom left of the screen.
            u.facing = native::facing(0, 1);
            for other in &mut self.units {
                if other.attack == Some(id) {
                    other.abandon_target();
                }
                if other.passing == Some(id) {
                    other.passing = None;
                }
                if other.kept == Some(id) {
                    other.kept = None;
                }
            }
            self.bunkers.inside.insert(building, id);
            self.events.push(Event::BunkerWalls {
                building,
                vehicle: id,
                up: true,
            });
        }
    }

    /// Exit a Tank Bunker onto a free perimeter cell, lowering the walls.
    /// Returns false when no perimeter cell is free (occupant stays inside).
    pub(crate) fn evacuate_bunker(&mut self, building: u32, towards: Option<(Fix, Fix)>) -> bool {
        let Some(&uid) = self.bunkers.inside.get(&building) else {
            return false;
        };
        let Some(host) = self.buildings.iter().find(|b| b.id == building).cloned() else {
            self.bunkers.inside.remove(&building);
            return false;
        };
        let Some(exit) = self.bunker_exit_cell(&host, towards) else {
            return false;
        };
        self.bunkers.inside.remove(&building);
        let (bx, by) = host.centre();
        let (ex, ey) = centre(exit);
        if let Ok(i) = self.units.binary_search_by_key(&uid, |u| u.id) {
            let u = &mut self.units[i];
            (u.x, u.y) = (ex, ey);
            let facing = native::facing((ex - bx).raw(), (ey - by).raw());
            u.facing = facing;
            u.drive_turn = None;
            u.drive_leg = None;
            if towards.is_none() {
                u.set_attack_target(None);
                u.attack_ground = None;
                u.guard = None;
                u.burst = None;
            }
        }
        self.events.push(Event::BunkerWalls {
            building,
            vehicle: uid,
            up: false,
        });
        true
    }

    /// True if `(x, y)` lies inside `b`'s footprint.
    pub(crate) fn point_in_building(b: &Building, (x, y): (Fix, Fix)) -> bool {
        let cx = x.to_int_floor();
        let cy = y.to_int_floor();
        let bx = i32::from(b.cell.0);
        let by = i32::from(b.cell.1);
        cx >= bx && cx < bx + i32::from(b.size.0) && cy >= by && cy < by + i32::from(b.size.1)
    }

    /// Called when a Tank Bunker is destroyed or sold. The footprint is freed
    /// immediately afterwards, so the occupant stays alive on clear ground.
    pub(crate) fn release_bunker(&mut self, building: &Building) {
        let cancelled: Vec<u32> = self
            .bunkers
            .orders
            .iter()
            .filter_map(|(&u, &b)| (b == building.id).then_some(u))
            .collect();
        for u in cancelled {
            self.bunkers.orders.remove(&u);
            if let Ok(i) = self.units.binary_search_by_key(&u, |unit| unit.id) {
                stop_entry(&mut self.units[i]);
            }
        }
        self.bunkers.inside.remove(&building.id);
    }

    /// Called when a Tank Bunker is captured or loses its owner (becomes neutral).
    pub(crate) fn on_bunker_owner_changed(&mut self, building: u32, new_owner: u8) {
        let cancelled: Vec<u32> = self
            .bunkers
            .orders
            .iter()
            .filter_map(|(&u, &b)| (b == building).then_some(u))
            .collect();
        for u in cancelled {
            self.bunkers.orders.remove(&u);
            if let Ok(i) = self.units.binary_search_by_key(&u, |unit| unit.id) {
                stop_entry(&mut self.units[i]);
            }
        }
        if let Some(&uid) = self.bunkers.inside.get(&building) {
            let same_owner = self
                .ground_unit(uid)
                .is_some_and(|u| u.owner == new_owner && new_owner != OWNER_NEUTRAL);
            if !same_owner {
                // Try to eject onto a free perimeter cell. If completely walled in,
                // keep the vehicle inside until an opening appears or the bunker falls.
                let _ = self.evacuate_bunker(building, None);
            }
        }
    }

    /// Called when a unit dies or is removed; frees any Tank Bunker it occupied.
    pub(crate) fn remove_bunkered_unit(&mut self, unit: u32) -> bool {
        self.bunkers.orders.remove(&unit);
        let Some(building) = self.bunker_of(unit) else {
            return false;
        };
        self.bunkers.inside.remove(&building);
        self.events.push(Event::BunkerWalls {
            building,
            vehicle: unit,
            up: false,
        });
        true
    }

    /// Whether a bunkered vehicle may leave on its own to a destination point.
    /// A vehicle that changed sides inside may leave as well. Returns
    /// `Some(true)` if it exited, `Some(false)` if it stayed inside (blocked,
    /// or the destination is inside the bunker), or `None` if the unit is not
    /// in a bunker.
    pub(crate) fn try_exit_bunker_towards(&mut self, unit: u32, dest: (Fix, Fix)) -> Option<bool> {
        let building = self.bunker_of(unit)?;
        let host = self.buildings.iter().find(|b| b.id == building)?;
        if Self::point_in_building(host, dest) {
            return Some(false);
        }
        Some(self.evacuate_bunker(building, Some(dest)))
    }

    /// Resolve bunker damage redirection for direct impacts:
    /// - Non-penetrating hit on a bunkered tank -> hits the bunker instead.
    /// - Penetrating hit on an occupied Tank Bunker -> hits the tank inside.
    pub(crate) fn redirect_bunker_impact(&self, target: u32, penetrates: bool) -> u32 {
        if self.bunkers.inside.is_empty() {
            return target;
        }
        if penetrates {
            if let Some(occupant) = self.bunker_occupant(target) {
                return occupant;
            }
        } else if let Some(bunker) = self.bunker_of(target) {
            return bunker;
        }
        target
    }

    /// Armor class of the actual victim after bunker redirection.
    pub(crate) fn effective_impact_armor(
        &self,
        target: u32,
        base_armor: u8,
        penetrates: bool,
    ) -> u8 {
        let actual = self.redirect_bunker_impact(target, penetrates);
        if actual == target {
            return base_armor;
        }
        self.ground_unit(actual)
            .map(|u| u.armor)
            .or_else(|| {
                self.buildings
                    .binary_search_by_key(&actual, |b| b.id)
                    .ok()
                    .map(|i| self.buildings[i].armor)
            })
            .unwrap_or(base_armor)
    }

    /// Drop entry orders whose vehicle or bunker became ineligible this tick
    /// so a save at the end of the tick never carries a stale order.
    pub(crate) fn settle_bunkers(&mut self) {
        if self.bunkers.orders.is_empty() {
            return;
        }
        let stale: Vec<(u32, bool)> = self
            .bunkers
            .orders
            .iter()
            .filter_map(|(&uid, &bid)| {
                let u = self.ground_unit(uid);
                let b = self
                    .buildings
                    .binary_search_by_key(&bid, |b| b.id)
                    .ok()
                    .map(|i| &self.buildings[i]);
                let ok = u.is_some_and(|u| {
                    b.is_some_and(|b| self.can_enter_bunker(u, b))
                        && u.target.is_some()
                        && u.attack.is_none()
                        && u.guard.is_none()
                        && u.attack_ground.is_none()
                });
                (!ok).then_some((uid, b.is_none()))
            })
            .collect();
        for (uid, gone) in stale {
            self.bunkers.orders.remove(&uid);
            if gone {
                if let Ok(i) = self.units.binary_search_by_key(&uid, |u| u.id) {
                    stop_entry(&mut self.units[i]);
                }
            }
        }
    }

    pub(crate) fn validate_bunkers(&self) -> Result<(), SaveError> {
        let state = &self.bunkers;
        let Some(r) = &state.rules else {
            return require(state.empty(), "bunker state without rules");
        };
        require(
            !self.uses_legacy_kernels()
                && !r.hosts.is_empty()
                && r.damage_multiplier > Decimal::ZERO
                && r.damage_multiplier <= MAX_MULTIPLIER
                && r.rof_multiplier > Decimal::ZERO
                && r.rof_multiplier <= MAX_MULTIPLIER
                && (0..=MAX_WEAPON_RANGE).contains(&r.range_bonus),
            "invalid tank bunker rules",
        )?;
        for slots in r.penetrating.values() {
            require(
                !slots.is_empty() && slots.iter().all(|&s| (s & !ELITE_SLOT) <= OCCUPANT),
                "invalid penetrating weapon slot",
            )?;
        }
        for (&uid, &bid) in &state.orders {
            let u = self.ground_unit(uid);
            let b = self
                .buildings
                .binary_search_by_key(&bid, |b| b.id)
                .ok()
                .map(|i| &self.buildings[i]);
            require(
                !self.garrisons.orders.contains_key(&uid)
                    && !self.engineers.orders.contains_key(&uid)
                    && !self.transports.orders.contains_key(&uid)
                    && !self.demolitions.orders.contains_key(&uid)
                    && !self.support.orders.contains_key(&uid)
                    && u.is_some_and(|u| {
                        b.is_some_and(|b| self.can_enter_bunker(u, b))
                            && u.target.is_some()
                            && u.attack.is_none()
                            && u.guard.is_none()
                            && u.attack_ground.is_none()
                    }),
                "invalid tank bunker entry order",
            )?;
        }
        let mut seen = BTreeSet::new();
        for (&bid, &uid) in &state.inside {
            let b = self
                .buildings
                .binary_search_by_key(&bid, |b| b.id)
                .ok()
                .map(|i| &self.buildings[i]);
            let u = self.ground_unit(uid);
            require(
                seen.insert(uid)
                    && b.is_some_and(|b| {
                        b.hp > 0
                            && r.hosts.contains(&b.kind)
                            && u.is_some_and(|u| {
                                u.hp > 0
                                    && r.eligible.contains(&u.kind)
                                    && (u.x, u.y) == b.centre()
                                    && u.target.is_none()
                                    && u.path.is_empty()
                                    && u.drive_turn.is_none()
                                    && u.drive_leg.is_none()
                                    && !u.walking_out()
                                    && u.pending_yard.is_none()
                            })
                    }),
                "invalid tank bunker occupant",
            )?;
        }
        Ok(())
    }
}
