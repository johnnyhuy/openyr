//! Drop crates of a skirmish (#1860). `docs/formats/rules.md` has the sources
//! and the choices made here.
use crate::{
    hash::Hasher,
    save::{self, require, SaveError, MAX_STAT},
    terrain::{Ground, Loco, Overlay},
    veterancy::scaled,
    BuildingSpec, Event, Fix, Product, Role, Sim, Unit, UnitSpec, WeaponSpec, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Powerup, Rules};

const TICKS_PER_MINUTE: i64 = 900;
/// How far a computer looks for room for a construction yard.
const YARD_SEARCH: i32 = 12;
/// A crate without a free cell looks again this often.
const RETRY_TICKS: u64 = 15;
/// ModEnc's `Powerups` page: up to this much on top of the listed money.
const EXTRA_MONEY: i32 = 900;
/// ModEnc's `CrateGoodie` page: a side with this many vehicles gets money.
const MOST_VEHICLES: usize = 50;
/// ModEnc's `FreeMCV` page: what a side without a base needs more than.
const FREE_MCV_CREDITS: i64 = 1500;
/// ModEnc's `CrateMaximum` default, and the most a table may hold.
const MOST_CRATES: i64 = 255;
/// ModEnc's `CrateMinimum` default when the key is absent.
const DEFAULT_MINIMUM: i64 = 1;
/// ModEnc's `CrateRegen` default when the key is absent, in minutes.
const DEFAULT_REGEN_MINUTES: Decimal = Decimal::from_int(10);
/// ModEnc's `CrateRadius` default when the key is absent: 2.5 cells.
const DEFAULT_RADIUS_LEPTONS: i64 = 640;
const MAX_MULTIPLIER: Decimal = Decimal::from_int(1000);
const MAX_RADIUS: i64 = 256 * 256;
const MAX_MINUTES: Decimal = Decimal::from_int(1000);

const ARMOR: u8 = 1;
const FIREPOWER: u8 = 2;
const SPEED: u8 = 4;

/// The construction vehicle and the miner that a side can own.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CrateHome {
    pub base: Option<u16>,
    pub miner: Option<u16>,
    /// What a computer sets that vehicle up as.
    pub yard: Option<(u16, BuildingSpec)>,
}

/// What the rules do not say about this map and its players.
#[derive(Debug, Clone, Default)]
pub struct CrateSetup {
    /// Least and most `x - y`, then `x + y`, of the cells in play.
    pub area: Option<[i32; 4]>,
    pub homes: BTreeMap<u8, CrateHome>,
    /// How to build each vehicle a crate can hold.
    pub specs: BTreeMap<u16, UnitSpec>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Share {
    powerup: Powerup,
    share: i32,
    water: bool,
    value: Decimal,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Table {
    /// How many crates there are at once.
    count: u16,
    radius: i64,
    /// Fewest and most ticks a crate stays. Zero stays until it is found.
    lasts: [u32; 2],
    shares: Vec<Share>,
    unit: Option<u16>,
    /// `Bases=yes` allows the construction-vehicle bailout.
    bailout: bool,
    goodies: Vec<u16>,
    bases: BTreeSet<u16>,
    miners: BTreeSet<u16>,
    refineries: BTreeSet<u16>,
    homes: BTreeMap<u8, CrateHome>,
    specs: BTreeMap<u16, UnitSpec>,
    area: Option<[i32; 4]>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Crate {
    cell: (u16, u16),
    left: u32,
}

/// Saves without this table have no crates.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Crates {
    table: Option<Box<Table>>,
    /// Oldest first.
    live: Vec<Crate>,
}

impl Table {
    fn share(&self, powerup: Powerup) -> Option<&Share> {
        self.shares.iter().find(|s| s.powerup == powerup)
    }

    fn value(&self, powerup: Powerup) -> Option<Decimal> {
        self.share(powerup).map(|s| s.value)
    }

    fn kinds(&self) -> impl Iterator<Item = &u16> {
        (self.bases.iter())
            .chain(&self.miners)
            .chain(&self.refineries)
            .chain(self.specs.keys())
            .chain(self.yards().map(|(kind, _)| kind))
    }

    fn yards(&self) -> impl Iterator<Item = &(u16, BuildingSpec)> {
        self.homes.values().filter_map(|h| h.yard.as_ref())
    }

    /// Everything a crate hands out has to be buildable.
    fn given(&self) -> impl Iterator<Item = u16> + '_ {
        let homes = self.homes.values().flat_map(|h| [h.base, h.miner]);
        (self.goodies.iter().copied())
            .chain(self.unit)
            .chain(homes.flatten())
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.count.into());
        h.write_i64(self.radius);
        for ticks in self.lasts {
            h.write_u64(ticks.into());
        }
        h.write_u64(self.shares.len() as u64);
        for s in &self.shares {
            h.write_u64(s.powerup as u64);
            h.write_i64(s.share.into());
            h.write_u64(s.water.into());
            h.write_i64(s.value.units());
        }
        let kind = |h: &mut Hasher, k: Option<u16>| h.write_u64(k.map_or(0, |k| u64::from(k) + 1));
        kind(h, self.unit);
        h.write_u64(self.bailout.into());
        h.write_u64(self.goodies.len() as u64);
        for &k in &self.goodies {
            h.write_u64(k.into());
        }
        for set in [&self.bases, &self.miners, &self.refineries] {
            h.write_u64(set.len() as u64);
            for &k in set {
                h.write_u64(k.into());
            }
        }
        h.write_u64(self.homes.len() as u64);
        for (&owner, home) in &self.homes {
            h.write_u64(owner.into());
            kind(h, home.base);
            kind(h, home.miner);
            kind(h, home.yard.map(|(yard, _)| yard));
            if let Some((_, spec)) = home.yard {
                Product::Building(spec).hash(h);
            }
        }
        h.write_u64(self.specs.len() as u64);
        for (&k, spec) in &self.specs {
            h.write_u64(k.into());
            spec.hash(h);
        }
        for edge in self.area.into_iter().flatten() {
            h.write_i64(edge.into());
        }
    }
}

impl Crates {
    pub(crate) fn empty(&self) -> bool {
        self.table.is_none() && self.live.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        let Some(table) = &self.table else { return };
        h.write_u64(u64::from_be_bytes(*b"CRATES01"));
        table.hash(h);
        h.write_u64(self.live.len() as u64);
        for c in &self.live {
            h.write_u64(c.cell.0.into());
            h.write_u64(c.cell.1.into());
            h.write_u64(c.left.into());
        }
    }

    fn factor(&self, u: &Unit, bit: u8, powerup: Powerup) -> Option<Decimal> {
        if u.boosts & bit == 0 {
            return None;
        }
        self.table.as_ref()?.value(powerup)
    }

    pub(crate) fn firepower(&self) -> Decimal {
        (self.table.as_ref())
            .and_then(|t| t.value(Powerup::Firepower))
            .unwrap_or(Decimal::ONE)
    }

    /// What this unit multiplies an area that has its damage worked out.
    pub(crate) fn strengthens(&self, u: &Unit) -> Decimal {
        self.factor(u, FIREPOWER, Powerup::Firepower)
            .unwrap_or(Decimal::ONE)
    }

    /// The weapon as this unit fires it, and whether a crate had a part in it.
    pub(crate) fn armed(&self, u: &Unit, mut w: WeaponSpec) -> (WeaponSpec, bool) {
        let factor = self.factor(u, FIREPOWER, Powerup::Firepower);
        let Some(by) = factor.filter(|_| w.damage > 0) else {
            return (w, false);
        };
        w.damage = scaled(w.damage, by, Decimal::ONE);
        (w, true)
    }

    /// What a hit takes from this unit.
    pub(crate) fn absorbed(&self, u: &Unit, damage: i64) -> i64 {
        self.factor(u, ARMOR, Powerup::Armor)
            .map_or(damage, |by| scaled(damage, Decimal::ONE, by))
    }

    pub(crate) fn speed(&self, u: &Unit, speed: Fix) -> Fix {
        self.factor(u, SPEED, Powerup::Speed).map_or(speed, |by| {
            let raw = scaled(speed.raw().into(), by, Decimal::ONE);
            Fix::from_raw(raw.min(crate::veterancy::MAX_SPEED) as i32)
        })
    }
}

pub(crate) fn none(boosts: &u8) -> bool {
    *boosts == 0
}

pub(crate) fn hash_boosts(h: &mut Hasher, boosts: u8) {
    if boosts != 0 {
        h.write_u64(u64::from_be_bytes(*b"CRATEBST"));
        h.write_u64(boosts.into());
    }
}

fn centre((x, y): (u16, u16)) -> (Fix, Fix) {
    let middle = |v: u16| Fix::from_int(v.into()) + Fix::from_raw(128);
    (middle(x), middle(y))
}

impl Sim {
    /// The weapon as this unit fires it, with its rank and its crates.
    pub(crate) fn armed(&self, u: &Unit, w: WeaponSpec) -> WeaponSpec {
        self.crates.armed(u, self.veterancy.armed(u, w)).0
    }

    /// Speed on open ground, with its rank and its crates.
    pub(crate) fn top_speed(&self, u: &Unit) -> Fix {
        self.crates.speed(u, self.veterancy.speed(u))
    }

    /// New matches only, after the setup fingerprint.
    pub fn configure_crates(&mut self, kinds: &[String], rules: &Rules, setup: CrateSetup) {
        self.crates = Crates::default();
        let r = &rules.crates;
        let count = (r.minimum.unwrap_or(DEFAULT_MINIMUM)).min(r.maximum.unwrap_or(MOST_CRATES));
        let usable = |v: &Decimal| *v > Decimal::ZERO && *v <= MAX_MULTIPLIER;
        let shares: Vec<Share> = (r.powerups.iter())
            .map(|p| Share {
                powerup: p.powerup,
                share: p.share.clamp(0, 1_000_000) as i32,
                water: p.water,
                value: match p.powerup {
                    // An absent or unusable factor changes nothing.
                    Powerup::Armor | Powerup::Firepower | Powerup::Speed => {
                        p.value.filter(usable).unwrap_or(Decimal::ONE)
                    }
                    Powerup::Veteran => p.value.unwrap_or(Decimal::ONE),
                    _ => p.value.unwrap_or(Decimal::ZERO),
                },
            })
            .collect();
        if self.uses_legacy_kernels() || count <= 0 || shares.iter().all(|s| s.share == 0) {
            return;
        }
        let kind = |name: &String| {
            let i = kinds.iter().position(|k| k.eq_ignore_ascii_case(name))?;
            u16::try_from(i).ok()
        };
        let built = |name: &String| kind(name).filter(|k| setup.specs.contains_key(k));
        // Half and twice the average. Zero is kept as the key's own value.
        let minutes = Some(r.regen.unwrap_or(DEFAULT_REGEN_MINUTES))
            .filter(|v| *v > Decimal::ZERO && *v <= MAX_MINUTES);
        let lasts = minutes.map_or([0; 2], |m| {
            [
                (m.mul_int(TICKS_PER_MINUTE) / 2).max(1) as u32,
                (m.mul_int(TICKS_PER_MINUTE) * 2).max(1) as u32,
            ]
        });
        self.crates.table = Some(Box::new(Table {
            count: count.min(MOST_CRATES) as u16,
            radius: r
                .radius
                .map_or(DEFAULT_RADIUS_LEPTONS, Decimal::to_leptons)
                .clamp(0, MAX_RADIUS),
            lasts,
            shares,
            unit: r.unit_type.as_ref().and_then(built),
            bailout: r.bases.unwrap_or(true),
            goodies: r.goodies.iter().filter_map(built).collect(),
            bases: r.base_units.iter().filter_map(kind).collect(),
            miners: r.harvesters.iter().filter_map(kind).collect(),
            refineries: r.refineries.iter().filter_map(kind).collect(),
            homes: setup.homes,
            specs: setup.specs,
            area: setup.area,
        }));
    }

    pub fn drops_crates(&self) -> bool {
        self.crates.table.is_some()
    }

    pub fn crate_kinds_fit(&self, kinds: usize) -> bool {
        (self.crates.table.iter())
            .flat_map(|t| t.kinds())
            .all(|&k| usize::from(k) < kinds)
    }

    /// Where the crates lie and whether each one floats.
    pub fn crates(&self) -> impl Iterator<Item = ((u16, u16), bool)> + '_ {
        (self.crates.live.iter()).map(|c| (c.cell, self.floats(c.cell)))
    }

    /// Any number of the range, each as likely. Equal bounds draw nothing.
    fn roll(&mut self, least: i32, most: i32) -> i32 {
        let span = most.abs_diff(least);
        if span == 0 {
            return least;
        }
        let mask = u32::MAX >> span.leading_zeros();
        loop {
            let value = self.rng.draw_scenario() as u32 & mask;
            if value <= span {
                return least + value as i32;
            }
        }
    }

    fn floats(&self, (x, y): (u16, u16)) -> bool {
        (self.terrain.as_ref())
            .and_then(|g| g.cell(x, y))
            .is_some_and(|c| c.ground == Ground::Water)
    }

    /// Right after everyone has moved.
    pub(crate) fn crate_phase(&mut self) {
        let Some(table) = self.crates.table.take() else {
            return;
        };
        let mut live = std::mem::take(&mut self.crates.live);
        let before = live.len();
        live.retain_mut(|c| {
            if let Some(i) = self.finder(c.cell) {
                self.open_crate(&table, c.cell, i);
                return false;
            }
            // Something was built on it.
            let (x, y) = c.cell;
            let free = (self.terrain.as_ref())
                .and_then(|g| g.cell(x, y))
                .is_some_and(|cell| !cell.building && cell.overlay == Overlay::None);
            if !free || c.left == 1 {
                return false;
            }
            c.left = c.left.saturating_sub(1);
            true
        });
        let missing = usize::from(table.count).saturating_sub(live.len());
        if missing > 0 && (live.len() < before || self.tick.is_multiple_of(RETRY_TICKS)) {
            self.drop_crates(&table, missing, &mut live);
        }
        self.crates.live = live;
        self.crates.table = Some(table);
    }

    /// The unit that has reached this cell. Ids are in order, so two that
    /// arrive together always settle it the same way.
    fn finder(&self, cell: (u16, u16)) -> Option<usize> {
        let cell = (i32::from(cell.0), i32::from(cell.1));
        self.units.iter().position(|u| {
            (u.x.to_int_floor(), u.y.to_int_floor()) == cell
                && u.hp > 0
                && u.owner != OWNER_NEUTRAL
                && u.loco != Loco::Fly
        })
    }

    fn drop_crates(&mut self, table: &Table, missing: usize, live: &mut Vec<Crate>) {
        let mut free = self.crate_cells(table, live);
        for _ in 0..missing {
            if free.is_empty() {
                return;
            }
            let pick = self.roll(0, free.len() as i32 - 1) as usize;
            let [least, most] = table.lasts.map(|n| n as i32);
            live.push(Crate {
                cell: free.swap_remove(pick),
                left: self.roll(least, most) as u32,
            });
        }
    }

    /// Flat open ground or water with nothing on it, in map order.
    fn crate_cells(&self, table: &Table, live: &[Crate]) -> Vec<(u16, u16)> {
        let Some(grid) = &self.terrain else {
            return Vec::new();
        };
        let mut taken: BTreeSet<(i32, i32)> = self.units.iter().map(Unit::held_cell).collect();
        taken.extend(live.iter().map(|c| (c.cell.0.into(), c.cell.1.into())));
        let inside = |x: i32, y: i32| {
            table.area.is_none_or(|[left, right, top, bottom]| {
                (left..=right).contains(&(x - y)) && (top..=bottom).contains(&(x + y))
            })
        };
        let mut out = Vec::new();
        for ly in 0..grid.height() {
            for lx in 0..grid.width() {
                let (x, y) = grid.cell_at_local(lx, ly);
                let Some(cell) = grid.cell(x, y) else {
                    continue;
                };
                let mover = if cell.ground == Ground::Water {
                    Loco::Ship
                } else {
                    Loco::Track
                };
                if cell.ramp == 0
                    && cell.overlay == Overlay::None
                    && !cell.building
                    && inside(x.into(), y.into())
                    && grid.passable(mover, x, y)
                    && !taken.contains(&(x.into(), y.into()))
                {
                    out.push((x, y));
                }
            }
        }
        out
    }

    fn open_crate(&mut self, table: &Table, cell: (u16, u16), i: usize) {
        let (kind, owner) = (self.units[i].kind, self.units[i].owner);
        let (experience, boosts) = (self.units[i].experience, self.units[i].boosts);
        let homeless = table.bailout && self.wants_base(table, owner);
        let mut powerup = if homeless {
            Powerup::Unit
        } else {
            self.draw_powerup(table)
        };
        if self.floats(cell) && !table.share(powerup).is_some_and(|s| s.water) {
            powerup = Powerup::Money;
        }
        let at = centre(cell);
        let more = |bit: u8| boosts & bit == 0;
        match powerup {
            Powerup::Armor if more(ARMOR) => self.boost_around(table, at, ARMOR),
            Powerup::Firepower if more(FIREPOWER) => self.boost_around(table, at, FIREPOWER),
            Powerup::Speed if more(SPEED) => self.boost_around(table, at, SPEED),
            Powerup::Veteran if experience < self.veterancy.limit(kind) => {
                self.promote_around(table, at);
            }
            Powerup::HealBase => self.heal_side(owner),
            Powerup::Reveal => self.explore_all(owner),
            Powerup::Unit if self.give_vehicle(table, cell, owner, homeless) => {}
            // These show their animation and do nothing.
            Powerup::IonStorm | Powerup::Pod | Powerup::Invulnerability => {}
            // A second one of the same, or one that is not built.
            _ => {
                powerup = Powerup::Money;
                let listed = table.value(powerup).map_or(0, Decimal::trunc);
                let sum = listed + i64::from(self.roll(0, EXTRA_MONEY));
                self.earn(owner, sum.clamp(0, MAX_STAT));
            }
        }
        self.events.push(Event::CrateOpened {
            powerup,
            owner,
            x: at.0,
            y: at.1,
        });
    }

    fn draw_powerup(&mut self, table: &Table) -> Powerup {
        let total: i32 = table.shares.iter().map(|s| s.share).sum();
        let mut pick = self.roll(1, total);
        for s in &table.shares {
            pick -= s.share;
            if pick <= 0 {
                return s.powerup;
            }
        }
        unreachable!("the draw is within the shares")
    }

    fn all_of(&self, owner: u8) -> impl Iterator<Item = &Unit> {
        (self.units.iter().chain(self.contained_units())).filter(move |u| u.owner == owner)
    }

    fn wants_base(&self, table: &Table, owner: u8) -> bool {
        self.credits_of(owner) > FREE_MCV_CREDITS
            && !self.buildings.iter().any(|b| b.owner == owner)
            && !self.all_of(owner).any(|u| table.bases.contains(&u.kind))
    }

    /// A vehicle beside the crate, unless there is none to give or no room.
    fn give_vehicle(&mut self, table: &Table, cell: (u16, u16), owner: u8, homeless: bool) -> bool {
        let vehicles = self
            .all_of(owner)
            .filter(|u| !matches!(u.loco, Loco::Foot | Loco::Fly));
        if vehicles.count() >= MOST_VEHICLES {
            return false;
        }
        let home = table.homes.get(&owner).copied().unwrap_or_default();
        let hungry = (self.buildings.iter())
            .any(|b| b.owner == owner && table.refineries.contains(&b.kind))
            && !self.all_of(owner).any(|u| table.miners.contains(&u.kind));
        let kind = (table.unit)
            .or(home.base.filter(|_| homeless))
            .or(home.miner.filter(|_| hungry))
            .or_else(|| {
                let computer = self.ai_players().iter().any(|ai| ai.owner() == owner);
                let choice: Vec<u16> = (table.goodies.iter().copied())
                    .filter(|k| !computer || !table.bases.contains(k))
                    .collect();
                let last = choice.len().checked_sub(1)?;
                Some(choice[self.roll(0, last as i32) as usize])
            });
        let Some((kind, spec)) = kind.and_then(|k| Some((k, *table.specs.get(&k)?))) else {
            return false;
        };
        let Some(exit) = self.exit_cell(spec.loco, cell, (1, 1)) else {
            return false;
        };
        self.spawn_owned(kind, &spec, exit, owner);
        true
    }

    /// A computer that lost its base sets up the construction vehicle it was
    /// given, at the nearest place with room for the yard.
    pub(crate) fn settle(&mut self, owner: u8) {
        let Some(home) = (self.crates.table.as_ref()).and_then(|t| t.homes.get(&owner)) else {
            return;
        };
        let (Some(kind), Some((yard, building))) = (home.base, home.yard) else {
            return;
        };
        let Some(unit) = (self.units.iter())
            .find(|u| u.owner == owner && u.kind == kind && u.hp > 0 && u.target.is_none())
        else {
            return;
        };
        let id = unit.id;
        let (x, y) = (unit.x.to_int_floor(), unit.y.to_int_floor());
        let mut there = unit.clone();
        for r in 0..=YARD_SEARCH {
            for (dy, dx) in (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dy, dx))) {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (Ok(x), Ok(y)) = (u16::try_from(x + dx), u16::try_from(y + dy)) else {
                    continue;
                };
                (there.x, there.y) = centre((x, y));
                if (self.deploy_site(owner, &there, kind, &building)).is_none() {
                    continue;
                }
                if r == 0 {
                    self.deploy(owner, id, kind, yard, building);
                } else {
                    self.order_move(id, centre((x, y)));
                }
                return;
            }
        }
    }

    /// Everybody on the ground around the crate, friend or foe.
    fn around(&self, table: &Table, at: (Fix, Fix)) -> Vec<usize> {
        let near = |u: &Unit| {
            crate::dist2(u.x - at.0, u.y - at.1) <= table.radius * table.radius
                || (u.x.to_int_floor(), u.y.to_int_floor())
                    == (at.0.to_int_floor(), at.1.to_int_floor())
        };
        (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.hp > 0 && !u.is_airborne() && near(u)
            })
            .collect()
    }

    fn boost_around(&mut self, table: &Table, at: (Fix, Fix), bit: u8) {
        for i in self.around(table, at) {
            self.units[i].boosts |= bit;
        }
    }

    fn promote_around(&mut self, table: &Table, at: (Fix, Fix)) {
        let levels = table.value(Powerup::Veteran).map_or(1, Decimal::trunc);
        for i in self.around(table, at) {
            let u = &self.units[i];
            self.units[i].experience = self.veterancy.raised(u.kind, u.experience, levels);
        }
    }

    fn heal_side(&mut self, owner: u8) {
        let inside = (self.garrisons.inside.values_mut())
            .chain(self.transports.inside.values_mut())
            .chain(self.support.inside.values_mut())
            .flatten();
        for u in self.units.iter_mut().chain(inside) {
            if u.owner == owner && u.hp > 0 {
                u.hp = u.max_hp;
            }
        }
        for b in &mut self.buildings {
            if b.owner == owner && b.hp > 0 {
                b.hp = b.max_hp;
                self.repairs.remove(&b.id);
            }
        }
        let hosts: Vec<u32> = (self.units.iter())
            .filter(|u| u.owner == owner)
            .map(|u| u.id)
            .collect();
        for id in hosts {
            self.cure(id);
        }
    }

    pub(crate) fn validate_crates(&self) -> Result<(), SaveError> {
        let boosts = (self
            .units
            .iter()
            .chain(self.contained_units())
            .map(|u| u.boosts))
        .chain(self.buildings.iter().map(|b| b.boosts));
        let Crates { table, live } = &self.crates;
        let Some(t) = table else {
            return require(
                live.is_empty() && boosts.max().unwrap_or(0) == 0,
                "crate state without crate rules",
            );
        };
        let usable = |v: Decimal| v > Decimal::ZERO && v <= MAX_MULTIPLIER;
        require(
            !self.uses_legacy_kernels()
                && (1..=MOST_CRATES).contains(&t.count.into())
                && (0..=MAX_RADIUS).contains(&t.radius)
                && t.lasts[0] <= t.lasts[1]
                && t.lasts[1] < 1 << 30
                && t.shares.windows(2).all(|s| s[0].powerup < s[1].powerup)
                && t.shares.iter().all(|s| (0..=1_000_000).contains(&s.share))
                && t.shares.iter().any(|s| s.share > 0)
                && [Powerup::Armor, Powerup::Firepower, Powerup::Speed]
                    .into_iter()
                    .all(|p| t.value(p).is_none_or(usable))
                && t.given().all(|k| t.specs.contains_key(&k)),
            "invalid crate rules",
        )?;
        for &spec in t.specs.values() {
            save::unit(spec)?;
        }
        for &(_, spec) in t.yards() {
            require(spec.role == Role::ConstructionYard, "invalid crate yard")?;
            save::product(Product::Building(spec))?;
        }
        let cells: BTreeSet<_> = live.iter().map(|c| c.cell).collect();
        require(
            live.len() <= usize::from(t.count)
                && cells.len() == live.len()
                && live.iter().all(|c| {
                    (c.left > 0 || t.lasts[0] == 0)
                        && c.left <= t.lasts[1]
                        && (self.terrain.as_ref())
                            .is_some_and(|g| g.cell(c.cell.0, c.cell.1).is_some())
                }),
            "invalid crate",
        )?;
        require(
            boosts.max().unwrap_or(0) <= ARMOR | FIREPOWER | SPEED,
            "invalid crate bonus",
        )
    }
}

#[cfg(test)]
mod tests;
