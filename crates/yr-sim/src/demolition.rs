//! C4 charges and Crazy Ivan's bombs. Rules, evidence and choices:
//! `docs/formats/rules.md` "C4 and Crazy Ivan".
use crate::{
    blast::Profile,
    combat::ARMOR_COUNT,
    force_shield::minutes_to_ticks,
    garrison::{cell, stop_entry},
    hash::Hasher,
    save::{point, require, SaveError},
    Building, Event, Fix, Sim, Unit, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Armor, Decimal, Rules, TechnoKind, WarheadType};

#[cfg(test)]
mod tests;

/// Cells between a planter and the building it just mined.
const STEP_AWAY: u16 = 2;
/// Bounds what a save may claim; installed fuses are 27 and 450 ticks.
const MAX_FUSE: u32 = 1_000_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemolitionRules {
    /// `C4=yes` infantry.
    planters: BTreeSet<u16>,
    /// `CanC4=no` buildings.
    sealed: BTreeSet<u16>,
    charge_fuse: u32,
    /// `C4Warhead=` against each armour, of the building's full strength.
    charge_verses: [Decimal; ARMOR_COUNT],
    /// Kinds whose weapon sticks a bomb, and kinds whose weapon removes one.
    bombers: BTreeSet<u16>,
    disarmers: BTreeSet<u16>,
    /// `Bombable=no`, and `Ivan=yes` infantry, which never aims at those.
    unbombable: BTreeSet<u16>,
    ivans: BTreeSet<u16>,
    /// `AttackCursorOnFriendlies=yes` bombers.
    on_friends: BTreeSet<u16>,
    /// `BombSight=` in cells.
    sight: BTreeMap<u16, u16>,
    bomb_fuse: u32,
    bomb: Option<Profile>,
    /// What a bomber does when it dies, for those with `Explodes=yes`.
    deaths: BTreeMap<u16, Profile>,
    detonate_timed: bool,
    detonate_death: bool,
}

/// A burning C4 fuse on a building.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Charge {
    /// The tick it goes off on.
    pub at: u64,
    pub planter: u32,
}

/// A bomb stuck on a unit or building.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bomb {
    /// The first tick it may go off on. Inside a carrier it waits past this.
    pub at: u64,
    pub planter: u32,
    pub side: u8,
}

/// A bomb one side can see, and how far its fuse has burnt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombMark {
    pub carrier: u32,
    pub burnt: u32,
    pub fuse: u32,
}

/// What an order from a C4, Ivan or Engineer unit against a target means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeOrder {
    Plant,
    Stick,
    Disarm,
    /// The unit has no other way to hurt it.
    Refused,
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

/// An explosion waiting for its turn in the tick.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blast {
    /// The carrier or the dead bomber, which the area damage leaves out.
    source: u32,
    x: Fix,
    y: Fix,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    altitude: i32,
    planter: u32,
    /// A bomber's death; otherwise a stuck bomb.
    death: Option<u16>,
    /// The carrier still stands and takes the bomb itself.
    direct: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Demolitions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<Box<DemolitionRules>>,
    /// Planter to the building it is walking to.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) orders: BTreeMap<u32, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    charges: BTreeMap<u32, Charge>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    bombs: BTreeMap<u32, Bomb>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blasts: Vec<Blast>,
}

impl Demolitions {
    pub(crate) fn empty(&self) -> bool {
        self.rules.is_none()
            && self.orders.is_empty()
            && self.charges.is_empty()
            && self.bombs.is_empty()
            && self.blasts.is_empty()
    }

    /// Whoever set a charge, bomb or blast that is still to go off.
    pub(crate) fn planters(&self) -> impl Iterator<Item = u32> + '_ {
        (self.charges.values().map(|c| c.planter))
            .chain(self.bombs.values().map(|b| b.planter))
            .chain(self.blasts.iter().map(|b| b.planter))
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"DEMOLI01"));
        if let Some(r) = &self.rules {
            for kinds in [
                &r.planters,
                &r.sealed,
                &r.bombers,
                &r.disarmers,
                &r.unbombable,
                &r.ivans,
                &r.on_friends,
            ] {
                h.write_u64(kinds.len() as u64);
                kinds.iter().for_each(|&k| h.write_u64(k.into()));
            }
            h.write_u64(r.charge_fuse.into());
            r.charge_verses.iter().for_each(|v| h.write_i64(v.units()));
            h.write_u64(r.sight.len() as u64);
            for (&kind, &cells) in &r.sight {
                h.write_u64(kind.into());
                h.write_u64(cells.into());
            }
            h.write_u64(r.bomb_fuse.into());
            if let Some(profile) = &r.bomb {
                profile.hash_into(h);
            }
            h.write_u64(r.deaths.len() as u64);
            for (&kind, profile) in &r.deaths {
                h.write_u64(kind.into());
                profile.hash_into(h);
            }
            h.write_u64(u64::from(r.detonate_timed) | u64::from(r.detonate_death) << 1);
        }
        h.write_u64(self.orders.len() as u64);
        for (&planter, &building) in &self.orders {
            h.write_u64(planter.into());
            h.write_u64(building.into());
        }
        h.write_u64(self.charges.len() as u64);
        for (&id, c) in &self.charges {
            for v in [id.into(), c.at, c.planter.into()] {
                h.write_u64(v);
            }
        }
        h.write_u64(self.bombs.len() as u64);
        for (&id, b) in &self.bombs {
            for v in [id.into(), b.at, b.planter.into(), b.side.into()] {
                h.write_u64(v);
            }
        }
        h.write_u64(self.blasts.len() as u64);
        for b in &self.blasts {
            h.write_u64(b.source.into());
            h.write_i64(b.x.raw().into());
            h.write_i64(b.y.raw().into());
            if b.altitude != 0 {
                h.write_u64(u64::from_be_bytes(*b"DEMALT01"));
                h.write_i64(b.altitude.into());
            }
            h.write_u64(b.planter.into());
            h.write_u64(b.death.map_or(0, |k| u64::from(k) + 1));
            h.write_u64(b.direct.into());
        }
    }
}

/// Cells from `c` to a footprint, counting a diagonal as one.
fn gap(b: &Building, c: (u16, u16)) -> u16 {
    let past = |p: u16, lo: u16, size: u16| {
        let high = lo.saturating_add(size.saturating_sub(1));
        lo.saturating_sub(p).max(p.saturating_sub(high))
    };
    past(c.0, b.cell.0, b.size.0).max(past(c.1, b.cell.1, b.size.1))
}

impl DemolitionRules {
    fn resolve(kinds: &[String], rules: &Rules) -> Option<Self> {
        let g = &rules.globals;
        let warhead = |id: &Option<String>| rules.warheads.get(id.as_deref()?);
        let charge = (g.c4_delay.and_then(minutes_to_ticks))
            .filter(|&fuse| fuse <= MAX_FUSE)
            .zip(warhead(&g.c4_warhead));
        let bomb = (g.ivan_timed_delay)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|fuse| (1..=MAX_FUSE).contains(fuse))
            .zip(
                (g.ivan_warhead.as_deref().zip(g.ivan_damage))
                    .and_then(|(wh, damage)| Profile::load_blast(rules, wh, damage)),
            );
        let mut out = DemolitionRules {
            planters: BTreeSet::new(),
            sealed: BTreeSet::new(),
            charge_fuse: charge.map_or(0, |(fuse, _)| fuse),
            charge_verses: std::array::from_fn(|i| {
                charge.map_or(Decimal::ZERO, |(_, wh)| wh.verse(Armor::ALL[i]))
            }),
            bombers: BTreeSet::new(),
            disarmers: BTreeSet::new(),
            unbombable: BTreeSet::new(),
            ivans: BTreeSet::new(),
            on_friends: BTreeSet::new(),
            sight: BTreeMap::new(),
            bomb_fuse: bomb.map_or(0, |(fuse, _)| fuse),
            bomb: bomb.map(|(_, profile)| profile),
            deaths: BTreeMap::new(),
            detonate_timed: g.can_detonate_time_bomb,
            detonate_death: g.can_detonate_death_bomb,
        };
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            if !t.bombable {
                out.unbombable.insert(kind);
            }
            if t.kind == TechnoKind::Building {
                if !t.can_c4 {
                    out.sealed.insert(kind);
                }
                continue;
            }
            if t.kind == TechnoKind::Infantry && t.c4 && charge.is_some() {
                out.planters.insert(kind);
            }
            if t.kind == TechnoKind::Infantry && t.ivan {
                out.ivans.insert(kind);
            }
            if let Some(cells) = t.bomb_sight.and_then(|v| u16::try_from(v).ok()) {
                out.sight.insert(kind, cells);
            }
            let Some(weapon) = t.primary.as_deref().and_then(|id| rules.weapons.get(id)) else {
                continue;
            };
            let head = warhead(&weapon.warhead);
            let is = |key: fn(&WarheadType) -> Option<bool>| head.and_then(key) == Some(true);
            if bomb.is_none() {
                continue;
            }
            if is(|w| w.bomb_disarm) {
                out.disarmers.insert(kind);
            } else if is(|w| w.ivan_bomb) && t.kind == TechnoKind::Infantry {
                out.bombers.insert(kind);
                if t.attack_cursor_on_friendlies {
                    out.on_friends.insert(kind);
                }
                // A weapon's `Damage=` on a bomber is only for its death.
                let modifier = t.death_weapon_damage_modifier.unwrap_or(Decimal::ONE);
                let death = (weapon.damage)
                    .filter(|_| t.explodes == Some(true) && t.death_weapon.is_none())
                    .zip(g.ivan_warhead.as_deref())
                    .and_then(|(damage, wh)| {
                        Profile::load_blast(rules, wh, modifier.mul_int(damage))
                    });
                if let Some(profile) = death {
                    out.deaths.insert(kind, profile);
                }
            }
        }
        let used = !out.planters.is_empty() || !out.bombers.is_empty();
        used.then_some(out)
    }
}

impl Sim {
    /// New matches only. Older saves keep guns where charges would be.
    pub fn configure_demolitions(&mut self, kinds: &[String], rules: &Rules) {
        self.demolitions.rules = DemolitionRules::resolve(kinds, rules).map(Box::new);
    }

    /// Whether this match has C4 charges and bombs.
    pub fn has_demolitions(&self) -> bool {
        self.demolitions.rules.is_some()
    }

    pub fn charge_on(&self, building: u32) -> Option<Charge> {
        self.demolitions.charges.get(&building).copied()
    }

    pub fn bomb_on(&self, carrier: u32) -> Option<Bomb> {
        self.demolitions.bombs.get(&carrier).copied()
    }

    /// Bombs on the map that `side` can see: its own, and any within a
    /// `BombSight=` unit of its own.
    pub fn bombs_seen_by(&self, side: u8) -> Vec<BombMark> {
        let Some(rules) = self.demolitions.rules.as_deref() else {
            return Vec::new();
        };
        let fuse = rules.bomb_fuse;
        (self.demolitions.bombs.iter())
            .filter(|&(&id, b)| self.stands(id) && self.sees_bomb(side, id, b))
            .map(|(&carrier, b)| {
                let left = b.at.saturating_sub(self.tick).min(u64::from(fuse)) as u32;
                BombMark {
                    carrier,
                    burnt: fuse - left,
                    fuse,
                }
            })
            .collect()
    }

    /// Whether an ordinary click on its own side orders an attack.
    pub fn attacks_friends(&self, id: u32) -> bool {
        self.demolitions.rules.as_deref().is_some_and(|r| {
            self.ground_unit(id)
                .is_some_and(|u| r.on_friends.contains(&u.kind))
        })
    }

    /// What ordering `id` against `target` would do, if it is not a shot.
    pub fn charge_order(&self, id: u32, target: u32) -> Option<ChargeOrder> {
        let rules = self.demolitions.rules.as_deref()?;
        let u = self.ground_unit(id).filter(|u| u.hp > 0)?;
        if u.stance.is_some() {
            return None;
        }
        if rules.planters.contains(&u.kind) && self.minable(rules, target) {
            return Some(ChargeOrder::Plant);
        }
        let act = if rules.bombers.contains(&u.kind) {
            ChargeOrder::Stick
        } else if rules.disarmers.contains(&u.kind) {
            ChargeOrder::Disarm
        } else {
            return None;
        };
        Some(if self.bomb_accepts(u, target) {
            act
        } else {
            ChargeOrder::Refused
        })
    }

    fn minable(&self, rules: &DemolitionRules, id: u32) -> bool {
        (self.building(id)).is_some_and(|b| b.hp > 0 && !rules.sealed.contains(&b.kind))
    }

    fn building(&self, id: u32) -> Option<&Building> {
        let i = self.buildings.binary_search_by_key(&id, |b| b.id).ok()?;
        self.buildings.get(i)
    }

    /// A living unit on the map, or a standing building.
    fn stands(&self, id: u32) -> bool {
        self.ground_unit(id).is_some_and(|u| u.hp > 0)
            || self.building(id).is_some_and(|b| b.hp > 0)
    }

    fn sticks_or_disarms_kind(&self, kind: u16) -> bool {
        (self.demolitions.rules.as_deref())
            .is_some_and(|r| r.bombers.contains(&kind) || r.disarmers.contains(&kind))
    }

    /// Whether the weapon of this unit attaches or removes a bomb and does
    /// no damage.
    pub(crate) fn handles_bombs(&self, u: &Unit) -> bool {
        u.stance.is_none() && self.sticks_or_disarms_kind(u.kind)
    }

    /// Whether an Engineer, which waits to be told.
    pub(crate) fn disarms(&self, u: &Unit) -> bool {
        (self.demolitions.rules.as_deref()).is_some_and(|r| r.disarmers.contains(&u.kind))
    }

    /// A bomber needs a target that can still take a bomb; an Engineer needs
    /// one with a bomb it can see. Any target suits everybody else.
    pub(crate) fn bomb_accepts(&self, u: &Unit, target: u32) -> bool {
        let Some(rules) = self.demolitions.rules.as_deref() else {
            return true;
        };
        let kind = (self.ground_unit(target).map(|t| t.kind))
            .or_else(|| self.building(target).map(|b| b.kind));
        let refuses = kind.is_some_and(|kind| rules.unbombable.contains(&kind));
        if !self.handles_bombs(u) {
            return !(refuses && rules.ivans.contains(&u.kind));
        }
        let bomb = self.demolitions.bombs.get(&target);
        target != u.id
            && kind.is_some()
            && if rules.bombers.contains(&u.kind) {
                bomb.is_none() && !refuses
            } else {
                bomb.is_some_and(|b| self.sees_bomb(u.owner, target, b))
            }
    }

    fn sees_bomb(&self, side: u8, carrier: u32, bomb: &Bomb) -> bool {
        bomb.side == side
            || self
                .units
                .iter()
                .any(|u| u.owner == side && u.hp > 0 && self.spots_bomb(u, carrier))
    }

    /// Whether `side` knows of a bomb on this carrier.
    pub(crate) fn sees_bomb_on(&self, side: u8, carrier: u32) -> bool {
        self.bomb_on(carrier)
            .is_some_and(|bomb| self.sees_bomb(side, carrier, &bomb))
    }

    /// A repair dock takes the bomb off without a sound.
    pub(crate) fn defuse(&mut self, carrier: u32) {
        self.demolitions.bombs.remove(&carrier);
    }

    /// Whether the carrier is within this unit's `BombSight=`.
    fn spots_bomb(&self, u: &Unit, carrier: u32) -> bool {
        let rules = self.demolitions.rules.as_deref();
        let Some(&range) = rules.and_then(|r| r.sight.get(&u.kind)) else {
            return false;
        };
        let at = cell(u);
        let cells = if let Some(t) = self.ground_unit(carrier) {
            let to = cell(t);
            at.0.abs_diff(to.0).max(at.1.abs_diff(to.1))
        } else if let Some(b) = self.building(carrier) {
            gap(b, at)
        } else {
            return false;
        };
        cells <= range
    }

    /// Send a planter to a building instead of shooting it.
    pub(crate) fn order_charge(&mut self, id: u32, target: u32) -> bool {
        if self.charge_order(id, target) != Some(ChargeOrder::Plant) {
            return false;
        }
        let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
            return false;
        };
        let Some(b) = self.building(target) else {
            return false;
        };
        let Some(path) = self.routes().approach_path(&self.units[i], b) else {
            return true;
        };
        self.cancel_entry(id);
        self.start_approach(i, path);
        self.demolitions.orders.insert(id, target);
        true
    }

    /// Light the fuses of the planters that have arrived.
    pub(crate) fn resolve_planters(&mut self) {
        let Some(fuse) = self.demolitions.rules.as_deref().map(|r| r.charge_fuse) else {
            return;
        };
        let mut orders = std::mem::take(&mut self.demolitions.orders);
        orders.retain(|&id, &mut target| {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                return false;
            };
            let Some(b) = self.building(target).filter(|b| b.hp > 0) else {
                stop_entry(&mut self.units[i]);
                return false;
            };
            let u = &self.units[i];
            if u.walking_out() || gap(b, cell(u)) > 1 {
                return u.target.is_some();
            }
            if !self.demolitions.charges.contains_key(&target) {
                let charge = Charge {
                    at: self.tick + u64::from(fuse),
                    planter: id,
                };
                self.demolitions.charges.insert(target, charge);
                self.events.push(Event::ChargePlanted {
                    planter: id,
                    building: target,
                });
            }
            self.step_away(i, target);
            false
        });
        self.demolitions.orders = orders;
    }

    fn step_away(&mut self, index: usize, building: u32) {
        let (Some(b), Some(grid)) = (self.building(building), &self.terrain) else {
            return;
        };
        let u = &self.units[index];
        let from = cell(u);
        let reach = STEP_AWAY + 1;
        let columns = b.cell.0.saturating_sub(reach)..=b.cell.0 + b.size.0 + reach;
        let to = columns
            .flat_map(|x| {
                (b.cell.1.saturating_sub(reach)..=b.cell.1 + b.size.1 + reach).map(move |y| (x, y))
            })
            .filter(|&c| {
                gap(b, c) == STEP_AWAY
                    && grid.passable(self.mover(u), c.0, c.1)
                    && grid.can_reach(self.mover(u), false, from, c)
            })
            .min_by_key(|&(x, y)| {
                let (dx, dy) = (x.abs_diff(from.0), y.abs_diff(from.1));
                (u32::from(dx).pow(2) + u32::from(dy).pow(2), y, x)
            });
        let centre = |v: u16| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
        let u = &mut self.units[index];
        stop_entry(u);
        if let Some((x, y)) = to {
            u.target = Some((centre(x), centre(y)));
        }
    }

    /// Put bombs on, or take them off, for the shots of this tick.
    pub(crate) fn handle_bombs(&mut self, shots: Vec<(u32, u32)>) {
        for (id, carrier) in shots {
            let Some(rules) = self.demolitions.rules.as_deref() else {
                return;
            };
            let Some(u) = self.ground_unit(id) else {
                continue;
            };
            // An earlier shot of the same tick may have got there first.
            if !self.stands(carrier) || !self.bomb_accepts(u, carrier) {
                continue;
            }
            if rules.bombers.contains(&u.kind) {
                let bomb = Bomb {
                    at: self.tick + u64::from(rules.bomb_fuse),
                    planter: id,
                    side: u.owner,
                };
                self.demolitions.bombs.insert(carrier, bomb);
                self.events.push(Event::BombAttached {
                    planter: id,
                    carrier,
                });
            } else {
                self.demolitions.bombs.remove(&carrier);
                self.events.push(Event::BombDisarmed {
                    engineer: id,
                    carrier,
                });
            }
        }
    }

    /// Whether the player may set off the bomb on `carrier` by hand, which
    /// `CanDetonateTimeBomb=` and `CanDetonateDeathBomb=` decide.
    pub fn can_detonate_bomb(&self, carrier: u32) -> bool {
        let (Some(rules), Some(bomb)) = (
            self.demolitions.rules.as_deref(),
            self.demolitions.bombs.get(&carrier),
        ) else {
            return false;
        };
        let owner = (self.ground_unit(carrier).map(|u| u.owner))
            .or_else(|| self.building(carrier).map(|b| b.owner));
        bomb.side == OWNER_PLAYER
            && (rules.detonate_timed || (rules.detonate_death && owner == Some(bomb.side)))
    }

    pub(crate) fn detonate_bomb(&mut self, carrier: u32) {
        if !self.can_detonate_bomb(carrier) {
            return;
        }
        if let Some(bomb) = self.demolitions.bombs.get_mut(&carrier) {
            bomb.at = self.tick;
        }
    }

    /// A unit or building was destroyed: its bomb goes off where it was, and
    /// a bomber blows up.
    pub(crate) fn demolition_death(&mut self, id: u32, kind: u16, x: Fix, y: Fix) {
        let Some(rules) = self.demolitions.rules.as_deref() else {
            return;
        };
        let altitude = self.ground_unit(id).map_or(0, Unit::altitude);
        let bomb = self.demolitions.bombs.remove(&id);
        let mut queue = |planter, death| {
            self.demolitions.blasts.push(Blast {
                source: id,
                x,
                y,
                altitude,
                planter,
                death,
                direct: false,
            });
        };
        if rules.deaths.contains_key(&kind) {
            queue(id, Some(kind));
        }
        if let Some(bomb) = bomb {
            queue(bomb.planter, None);
        }
    }

    /// Somebody died inside a vehicle or building at `x`, `y`, and a bomb
    /// they carried goes off there.
    pub(crate) fn die_inside(&mut self, unit: &Unit, x: Fix, y: Fix) {
        self.die_inside_at_altitude(unit, x, y, 0);
    }

    pub(crate) fn die_inside_at_altitude(
        &mut self,
        unit: &Unit,
        x: Fix,
        y: Fix,
        altitude: i32,
    ) {
        let id = unit.id;
        if let Some(bomb) = self.demolitions.bombs.remove(&id) {
            self.demolitions.blasts.push(Blast {
                source: id,
                x,
                y,
                altitude,
                planter: bomb.planter,
                death: None,
                direct: false,
            });
        }
        self.count_lost(id, unit.owner, unit.kind);
        self.events.push(Event::Died { id });
    }

    /// A deployed or packed-up object keeps the bomb it had.
    pub(crate) fn move_bomb(&mut self, from: u32, to: u32) {
        if let Some(bomb) = self.demolitions.bombs.remove(&from) {
            self.demolitions.bombs.insert(to, bomb);
        }
    }

    /// Fuses run out and explosions land, after this tick's other damage.
    pub(crate) fn demolition_phase(&mut self) {
        if self.demolitions.rules.is_none() {
            return;
        }
        self.burn_charges();
        self.burn_bombs();
        self.resolve_demolition_blasts();
        self.reap_dead();
        self.drop_lost_orders();
        // Whatever was sold or ground up takes its charge or bomb with it.
        let mut charges = std::mem::take(&mut self.demolitions.charges);
        charges.retain(|&id, _| self.building(id).is_some());
        self.demolitions.charges = charges;
        let mut bombs = std::mem::take(&mut self.demolitions.bombs);
        if !bombs.is_empty() {
            let inside: BTreeSet<u32> = self.contained_units().map(|u| u.id).collect();
            bombs.retain(|&id, _| {
                inside.contains(&id)
                    || self.ground_unit(id).is_some()
                    || self.building(id).is_some()
            });
        }
        self.demolitions.bombs = bombs;
    }

    /// Whether a planter is still on its way to a standing building.
    fn walking_to_plant(&self, planter: u32, building: u32) -> bool {
        (self.ground_unit(planter))
            .is_some_and(|u| u.target.is_some() && u.attack.is_none() && u.guard.is_none())
            && self.building(building).is_some()
    }

    /// The end of a tick can lose a planter or its building, and a save must
    /// not hold the order.
    fn drop_lost_orders(&mut self) {
        let mut orders = std::mem::take(&mut self.demolitions.orders);
        orders.retain(|&id, &mut building| {
            let keep = self.walking_to_plant(id, building);
            if !keep && self.building(building).is_none() {
                if let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) {
                    stop_entry(&mut self.units[i]);
                }
            }
            keep
        });
        self.demolitions.orders = orders;
    }

    fn burn_charges(&mut self) {
        let due: Vec<(u32, Charge)> = (self.demolitions.charges.iter())
            .filter(|(_, c)| c.at <= self.tick)
            .map(|(&id, &c)| (id, c))
            .collect();
        for (id, charge) in due {
            self.demolitions.charges.remove(&id);
            if self.shielded_from_blasts(id) {
                continue;
            }
            let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) else {
                continue;
            };
            let verses = self.demolitions.rules.as_deref().unwrap().charge_verses;
            let b = &mut self.buildings[i];
            let damage = verses
                .get(usize::from(b.armor))
                .map_or(0, |v| v.mul_int(b.max_hp));
            let seen = self.events.len();
            Self::hit_building(&mut self.events, b, damage, None);
            self.credit_kills(seen, charge.planter);
        }
    }

    fn burn_bombs(&mut self) {
        let due: Vec<(u32, Bomb)> = (self.demolitions.bombs.iter())
            .filter(|(&id, b)| b.at <= self.tick && self.stands(id))
            .map(|(&id, &b)| (id, b))
            .collect();
        for (source, bomb) in due {
            self.demolitions.bombs.remove(&source);
            let (x, y, altitude) = match (self.ground_unit(source), self.building(source)) {
                (Some(u), _) => (u.x, u.y, u.altitude()),
                (None, Some(b)) => {
                    let (x, y) = b.centre();
                    (x, y, 0)
                }
                (None, None) => continue,
            };
            self.demolitions.blasts.push(Blast {
                source,
                x,
                y,
                altitude,
                planter: bomb.planter,
                death: None,
                direct: true,
            });
        }
    }

    /// Whether a Force Shield or the Iron Curtain covers it.
    fn shielded_from_blasts(&self, id: u32) -> bool {
        self.force_shield.blocks(id) || self.powers.as_ref().is_some_and(|p| p.covers(id))
    }

    fn resolve_demolition_blasts(&mut self) {
        if self.demolitions.blasts.is_empty() {
            return;
        }
        let mut blasts = std::mem::take(&mut self.demolitions.blasts);
        blasts.sort_by_key(|b| (b.source, b.death));
        for blast in blasts {
            let rules = self.demolitions.rules.as_deref().unwrap();
            let profile = match blast.death {
                Some(kind) => rules.deaths.get(&kind).copied(),
                None => rules.bomb,
            };
            let Some(profile) = profile else {
                continue;
            };
            let centre = (blast.x, blast.y);
            let seen = self.events.len();
            self.events.push(Event::BombExploded {
                x: blast.x,
                y: blast.y,
                altitude: blast.altitude,
            });
            if blast.direct && !self.shielded_from_blasts(blast.source) {
                let damage = |armor| profile.damage_at(centre, centre, armor);
                if let Ok(i) = self.units.binary_search_by_key(&blast.source, |u| u.id) {
                    let amount = damage(self.units[i].armor);
                    self.hit_nth(i, profile.blow(amount, None));
                } else if let Ok(i) = self.buildings.binary_search_by_key(&blast.source, |b| b.id) {
                    let b = &mut self.buildings[i];
                    let amount = damage(b.armor);
                    Self::hit_building(&mut self.events, b, amount, None);
                }
            }
            self.apply_profile(profile, blast.source, centre, None);
            let walls = match blast.death {
                Some(kind) => self.walls.deaths.get(&kind).copied(),
                None => self.walls.bomb,
            };
            // One that goes off on a plane does not reach the ground.
            if let Some((hit, damage)) = walls.filter(|_| blast.altitude == 0) {
                self.blast_walls(profile, centre, hit, damage);
            }
            self.credit_kills(seen, blast.planter);
        }
    }

    pub(crate) fn validate_demolitions(&self) -> Result<(), SaveError> {
        let state = &self.demolitions;
        let Some(rules) = state.rules.as_deref() else {
            return require(state.empty(), "bombs or charges without rules");
        };
        require(
            (rules.planters.is_empty() || (1..=MAX_FUSE).contains(&rules.charge_fuse))
                && (rules.bombers.is_empty()
                    || (rules.bomb.is_some() && (1..=MAX_FUSE).contains(&rules.bomb_fuse)))
                && rules.bomb.iter().all(Profile::valid)
                && rules.deaths.values().all(Profile::valid)
                && rules.deaths.keys().all(|k| rules.bombers.contains(k))
                && rules.bombers.is_disjoint(&rules.disarmers),
            "invalid bomb rules",
        )?;
        // A planter may be gone by now.
        let planted_by = |planter, kinds: &BTreeSet<u16>| {
            (self.ground_unit(planter)).is_none_or(|u| kinds.contains(&u.kind))
        };
        for (&id, &target) in &state.orders {
            require(
                self.walking_to_plant(id, target)
                    && (self.ground_unit(id)).is_some_and(|u| rules.planters.contains(&u.kind))
                    && (self.building(target)).is_some_and(|b| !rules.sealed.contains(&b.kind)),
                "invalid order to plant a charge",
            )?;
        }
        for (&id, c) in &state.charges {
            require(
                self.minable(rules, id)
                    && c.planter < self.next_id
                    && planted_by(c.planter, &rules.planters)
                    && c.at >= self.tick
                    && c.at - self.tick <= u64::from(rules.charge_fuse),
                "invalid charge",
            )?;
        }
        if !state.bombs.is_empty() {
            let inside: BTreeSet<u32> = self.contained_units().map(|u| u.id).collect();
            for (&id, b) in &state.bombs {
                require(
                    (inside.contains(&id)
                        || self.ground_unit(id).is_some()
                        || self.building(id).is_some())
                        && b.planter < self.next_id
                        && b.planter != id
                        && planted_by(b.planter, &rules.bombers)
                        && b.at.saturating_sub(self.tick) <= u64::from(rules.bomb_fuse),
                    "invalid bomb",
                )?;
            }
        }
        for b in &state.blasts {
            point((b.x, b.y))?;
            require(
                (0..=crate::air::MAX_FLIGHT_LEVEL).contains(&b.altitude)
                    && (b.altitude == 0 || self.uses_air_rules()),
                "invalid queued explosion altitude",
            )?;
        }
        require(
            state.blasts.iter().all(|b| {
                b.source < self.next_id
                    && b.planter < self.next_id
                    && b.death
                        .map_or(rules.bomb.is_some(), |k| rules.deaths.contains_key(&k))
            }),
            "invalid queued explosion",
        )
    }
}
