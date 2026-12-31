//! What a computer builds to protect its base. The lists, counts and values
//! come from the rules. They do not say when to start, where to build or what
//! to do about money and power, so those are OpenYR choices. They are the
//! constants here and in `sites.rs`, and `docs/formats/ai.md` explains them.
use super::{AiBuild, SkirmishAi, MOST_ARMY};
use crate::{
    combat::types,
    garrison::GarrisonType,
    hash::Hasher,
    save::{require, SaveError, MAX_STAT},
    BuildingSpec, Factory, Product, Role, Sim,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, SideDefences, TechnoKind, TechnoType};

mod sites;
use sites::Facing;

/// Defences for each other building in the base, up to the count.
const PER_BUILDING: usize = 3;
/// Credits left for the economy and the army after paying for everything.
const RESERVE: i64 = 2000;
/// Ticks from placing one defence to ordering the next.
const PAUSE: u64 = 300;
/// Ticks to wait when nothing suits or nowhere is free.
const RETRY: u64 = 300;
/// Ticks to stay away from a spot after losing a defence there.
const AVOID: u64 = 2700;
/// Losses remembered at once. The oldest is forgotten first.
const MOST_LOSSES: usize = 16;
const MOST_PLANTS: usize = 16;
/// Ticks to save up for a choice before weighing the enemy again.
const PATIENCE: u64 = 2700;
/// Defences to own before saving up for what unlocks better ones.
const FIRST: usize = 3;

// Limits on what the rules can ask for.
const MOST_CHOICES: usize = 32;
const MOST_DEFENCES: i64 = 100;
const MOST_VALUE: i64 = 1_000_000;
const MOST_SURPLUS: i64 = 100_000;

/// The kinds of force an enemy can lean on, in the order that breaks a tie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Force {
    Armour,
    Infantry,
    Air,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Worth {
    force: Force,
    cost: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    kind: u16,
    /// Weight against each `Force`.
    values: [u32; 3],
    /// Fires only with infantry inside.
    crewed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Loss {
    cell: (u16, u16),
    /// Tick from which the spot can be used again.
    until: u64,
}

/// A defence, or a structure it needs, that may still need saving for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted {
    kind: u16,
    until: u64,
}

/// Resolved with the match and stored with its controller. A controller from
/// an older save has none and builds no defences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BasePlan {
    choices: Vec<Choice>,
    /// Most to own at once.
    count: u16,
    /// Percent by which each estimate can be off, either way.
    fudge: u8,
    /// Power to keep spare.
    surplus: i64,
    /// The plant that keeps the rest running.
    plant: Option<u16>,
    /// Structures wanted only for what they unlock here, such as a radar.
    unlocks: Vec<u16>,
    /// What each kind of unit adds to a force.
    worth: BTreeMap<u16, Worth>,
    /// Defences that stood at the last decision.
    posts: BTreeMap<u32, (u16, u16)>,
    losses: Vec<Loss>,
    wanted: Option<Wanted>,
    /// Tick of the next order or search.
    next: u64,
}

impl Sim {
    /// Whether a new structure of this kind can fire in this match, and if so
    /// whether it needs infantry inside first.
    pub fn defence_needs_crew(&self, kind: u16) -> Option<bool> {
        if self.defences.arms(kind) {
            return Some(false);
        }
        let holds = matches!(
            self.garrisons.types.get(usize::from(kind)),
            Some(GarrisonType::Bunker(1..))
        );
        let fires = self.garrisons.fire.as_ref().is_some_and(|f| f.hosts(kind));
        (holds && fires).then_some(true)
    }

    pub fn plans_base_defences(&self) -> bool {
        self.ai_players().iter().any(|ai| ai.base_plan.is_some())
    }
}

impl SkirmishAi {
    pub fn set_base_plan(&mut self, plan: Option<BasePlan>) {
        self.base_plan = plan.map(Box::new);
    }

    pub fn base_plan(&self) -> Option<&BasePlan> {
        self.base_plan.as_deref()
    }

    /// The offered build of one kind, if the yard makes it.
    fn structure(&self, kind: u16) -> Option<(&AiBuild, BuildingSpec)> {
        self.builds.iter().find_map(|b| match b.product {
            Product::Building(spec) if b.kind == kind && b.factory.uses_yard() => Some((b, spec)),
            _ => None,
        })
    }
}

impl BasePlan {
    /// Keep the listed buildings that this controller can build and that can
    /// fire. None is left when the rules plan nothing useful.
    pub fn load(
        sim: &Sim,
        ai: &SkirmishAi,
        kinds: &[String],
        rules: &Rules,
        side: &SideDefences,
        level: usize,
    ) -> Option<Self> {
        let d = &rules.globals.base_defences;
        let count = side.counts.get(level)?.clamp(0, MOST_DEFENCES) as u16;
        let weight = |n: Option<i64>| n.unwrap_or(0).clamp(0, MOST_VALUE) as u32;
        let mut seen = BTreeSet::new();
        let choices: Vec<_> = side
            .buildings
            .iter()
            .filter_map(|id| {
                let index = kinds.iter().position(|k| k.eq_ignore_ascii_case(id))?;
                let kind = u16::try_from(index).ok()?;
                let t = rules.techno(id)?;
                ai.structure(kind)?;
                let crewed = sim.defence_needs_crew(kind)?;
                seen.insert(kind).then_some(Choice {
                    kind,
                    values: [t.anti_armor_value, t.anti_infantry_value, t.anti_air_value]
                        .map(weight),
                    crewed,
                })
            })
            .filter(|c| c.values != [0; 3])
            .take(MOST_CHOICES)
            .collect();
        if choices.is_empty() || count == 0 {
            return None;
        }
        // The plant that the controller already builds for itself.
        let plant = ai.builds.iter().find_map(|b| match b.product {
            Product::Building(spec) if b.factory == Factory::Building && spec.power > 0 => {
                Some(b.kind)
            }
            _ => None,
        });
        Some(Self {
            choices,
            count,
            fudge: d.force_fudge.get(level).unwrap_or(0).clamp(0, 100) as u8,
            surplus: d.power_surplus.unwrap_or(0).clamp(0, MOST_SURPLUS),
            plant,
            unlocks: Vec::new(),
            worth: worths(kinds, rules),
            posts: BTreeMap::new(),
            losses: Vec::new(),
            wanted: None,
            next: 0,
        })
    }

    /// Buy these when there is money to spare, not with the first factories.
    pub fn unlock_with(mut self, kinds: impl IntoIterator<Item = u16>) -> Self {
        self.unlocks = kinds.into_iter().take(MOST_CHOICES).collect();
        self
    }

    /// Whether the ordinary build orders leave this to the plan.
    pub(super) fn takes(&self, b: &AiBuild) -> bool {
        b.factory == Factory::Defence || self.unlocks.contains(&b.kind)
    }

    /// Kinds this computer chooses from, in the order of its list.
    pub fn kinds(&self) -> impl Iterator<Item = u16> + '_ {
        self.choices.iter().map(|c| c.kind)
    }

    pub fn count(&self) -> u16 {
        self.count
    }

    /// Run ahead of the other build orders, so a shortage of power goes first.
    pub(super) fn before(&mut self, sim: &mut Sim, ai: &SkirmishAi, rival: impl Fn(u8) -> bool) {
        let owner = ai.owner;
        self.observe(sim, owner);
        if !owns(sim, owner, Role::ConstructionYard) {
            return;
        }
        for factory in [Factory::Building, Factory::Defence] {
            let ready = (sim.production_of(owner).iter())
                .find(|o| o.factory == factory && o.done())
                .copied();
            let Some((kind, Product::Building(spec))) = ready.map(|o| (o.kind, o.product)) else {
                continue;
            };
            if factory == Factory::Defence {
                if sim.tick < self.next {
                    continue;
                }
                let site = self.site(sim, owner, &spec, Facing::Enemy, &rival);
                self.next = sim.tick + if site.is_some() { PAUSE } else { RETRY };
                if let Some((x, y)) = site {
                    sim.place_produced(owner, kind, x, y);
                }
            } else if self.plant == Some(kind) && count(sim, owner, kind) > 0 {
                // The ordinary search takes the first, as it always did, and
                // any that finds no room here.
                if let Some((x, y)) = self.site(sim, owner, &spec, Facing::Away, &rival) {
                    sim.place_produced(owner, kind, x, y);
                }
            }
        }
        let (supply, load) = sim.power_of(owner);
        if supply < load {
            self.order_plant(sim, ai);
        }
    }

    /// Run after them, so a defence never takes the place of a factory.
    pub(super) fn after(&mut self, sim: &mut Sim, ai: &SkirmishAi, rival: impl Fn(u8) -> bool) {
        let owner = ai.owner;
        if sim.tick < self.next
            || !owns(sim, owner, Role::ConstructionYard)
            || !economy_stands(sim, ai)
            || army_wanted(sim, ai)
        {
            return;
        }
        let pending = (sim.production_of(owner).iter())
            .find(|o| o.factory == Factory::Defence)
            .map(|o| drain(o.product));
        let others = (sim.buildings.iter())
            .filter(|b| b.owner == owner && !self.lists(b.kind))
            .count();
        let most = usize::from(self.count).min(others.saturating_mul(PER_BUILDING));
        let room = self.posts.len() + usize::from(pending.is_some()) < most;
        let mut next = sim.tick;
        // One order at each decision keeps the sums below simple.
        if let Some(plant) = self.spare_plant(sim, ai, pending.unwrap_or(0), room) {
            let site = self.site(sim, owner, &plant, Facing::Away, &rival);
            if site.is_some() {
                self.order_plant(sim, ai);
                return;
            }
            // Some defences run without one.
            next += RETRY;
            self.next = next;
        }
        if !room {
            return;
        }
        let busy = Factory::Building.yard_queue_full(sim.production_of(owner));
        if let Some(build) = self.unlock(sim, ai).filter(|_| !busy) {
            if build.cost <= spare_credits(sim, owner) && self.powers(sim, ai, build) {
                order(sim, owner, build);
                return;
            }
            if self.posts.len() >= FIRST && self.powers(sim, ai, build) {
                let kind = build.kind;
                let until = sim.tick + PATIENCE;
                if self.wanted.get_or_insert(Wanted { kind, until }).kind == kind
                    && self.wanted.is_some_and(|w| w.until > sim.tick)
                {
                    return;
                }
            }
        }
        if pending.is_some() {
            return;
        }
        let Some((build, spec)) = self.choose(sim, ai, &rival) else {
            return;
        };
        if build.cost > spare_credits(sim, owner) {
            return;
        }
        // Look before paying. The spot is chosen again once it is built.
        let site = self.site(sim, owner, &spec, Facing::Enemy, &rival);
        self.next = if site.is_some() {
            order(sim, owner, build);
            self.wanted = None;
            next
        } else {
            sim.tick + RETRY
        };
    }

    /// The first structure on that list that is missing and can be built.
    fn unlock<'a>(&self, sim: &Sim, ai: &'a SkirmishAi) -> Option<&'a AiBuild> {
        (self.unlocks.iter())
            .filter(|&&kind| count(sim, ai.owner, kind) == 0)
            .filter_map(|&kind| ai.structure(kind))
            .map(|(b, _)| b)
            .find(|b| ai.allowed(sim, b))
    }

    /// The choice already made, while it can still be built, or a new one.
    fn choose<'a>(
        &mut self,
        sim: &mut Sim,
        ai: &'a SkirmishAi,
        rival: &impl Fn(u8) -> bool,
    ) -> Option<(&'a AiBuild, BuildingSpec)> {
        let kept = self.wanted.filter(|w| w.until > sim.tick);
        let kept = kept.filter(|w| self.options(sim, ai).iter().any(|c| c.kind == w.kind));
        if kept.is_none() {
            self.wanted = self.pick(sim, ai, rival).map(|kind| Wanted {
                kind,
                until: sim.tick + PATIENCE,
            });
            if self.wanted.is_none() {
                self.next = sim.tick + RETRY;
            }
        }
        ai.structure(self.wanted?.kind)
    }

    /// Whether this build can run and still leave power to spare.
    fn powers(&self, sim: &Sim, ai: &SkirmishAi, build: &AiBuild) -> bool {
        let (supply, load) = sim.power_of(ai.owner);
        let drain = drain(build.product);
        drain == 0 || supply - load - drain >= self.surplus
    }

    fn lists(&self, kind: u16) -> bool {
        self.choices.iter().any(|c| c.kind == kind)
    }

    /// Note what was lost since the last decision and forget the oldest.
    fn observe(&mut self, sim: &Sim, owner: u8) {
        let standing: BTreeMap<_, _> = (sim.buildings.iter())
            .filter(|b| b.owner == owner && self.lists(b.kind))
            .map(|b| (b.id, b.cell))
            .collect();
        self.losses.retain(|l| l.until > sim.tick);
        let gone = self
            .posts
            .iter()
            .filter(|(id, _)| !standing.contains_key(id));
        self.losses.extend(gone.map(|(_, &cell)| Loss {
            cell,
            until: sim.tick + AVOID,
        }));
        let extra = self.losses.len().saturating_sub(MOST_LOSSES);
        self.losses.drain(..extra);
        self.posts = standing;
    }

    /// The plant to add, if there is not yet power to spare for the hungriest
    /// defence and money to spare for the plant.
    fn spare_plant(
        &self,
        sim: &Sim,
        ai: &SkirmishAi,
        pending: i64,
        room: bool,
    ) -> Option<BuildingSpec> {
        let (build, spec) = ai.structure(self.plant?)?;
        let hungriest = (self.choices.iter())
            .filter_map(|c| ai.structure(c.kind))
            .map(|(b, _)| b)
            .chain(self.unlock(sim, ai))
            .filter(|b| room && ai.allowed(sim, b))
            .map(|b| drain(b.product))
            .max()
            .unwrap_or(0);
        let (supply, load) = sim.power_of(ai.owner);
        (supply - load < self.surplus + pending + hungriest
            && self.can_order_plant(sim, ai, build)
            && build.cost <= spare_credits(sim, ai.owner))
        .then_some(spec)
    }

    fn can_order_plant(&self, sim: &Sim, ai: &SkirmishAi, build: &AiBuild) -> bool {
        let owned = count(sim, ai.owner, build.kind);
        let busy = Factory::Building.yard_queue_full(sim.production_of(ai.owner));
        !busy && owned < MOST_PLANTS && ai.allowed(sim, build)
    }

    fn order_plant(&self, sim: &mut Sim, ai: &SkirmishAi) {
        let Some((build, _)) = self.plant.and_then(|kind| ai.structure(kind)) else {
            return;
        };
        if self.can_order_plant(sim, ai, build) {
            order(sim, ai.owner, build);
        }
    }

    /// What can be built and powered now, whatever it costs.
    fn options(&self, sim: &Sim, ai: &SkirmishAi) -> Vec<&Choice> {
        let crew = self.finds_crew(sim, ai.owner);
        (self.choices.iter())
            .filter(|c| {
                ai.structure(c.kind).is_some_and(|(b, _)| {
                    ai.allowed(sim, b) && self.powers(sim, ai, b) && (!c.crewed || crew)
                })
            })
            .collect()
    }

    /// Weigh the enemy, then draw one. A computer that cannot pay for the
    /// cheapest does neither.
    fn pick(&self, sim: &mut Sim, ai: &SkirmishAi, rival: &impl Fn(u8) -> bool) -> Option<u16> {
        let options = self.options(sim, ai);
        let cost = |c: &&Choice| ai.structure(c.kind).map(|(b, _)| b.cost);
        let cheapest = options.iter().filter_map(cost).min()?;
        if cheapest > spare_credits(sim, ai.owner) {
            return None;
        }
        let force = self.strongest(sim, rival) as usize;
        let total: u64 = options.iter().map(|c| u64::from(c.values[force])).sum();
        if total == 0 {
            return None;
        }
        let mut roll = sim.next_random() % total;
        options.iter().find_map(|c| {
            let weight = u64::from(c.values[force]);
            if roll < weight {
                return Some(c.kind);
            }
            roll -= weight;
            None
        })
    }

    /// A bunker is empty until soldiers walk in, so one is built at a time.
    fn finds_crew(&self, sim: &Sim, owner: u8) -> bool {
        owns(sim, owner, Role::Barracks)
            && !sim.buildings.iter().any(|b| {
                b.owner == owner
                    && self.choices.iter().any(|c| c.crewed && c.kind == b.kind)
                    && sim.garrison_capacity(b) > Some(sim.occupants(b.id).len())
            })
    }

    /// The kind of force most of the enemy's money is in, give or take the
    /// fudge. Units inside a building or a transport are not counted.
    fn strongest(&self, sim: &mut Sim, rival: &impl Fn(u8) -> bool) -> Force {
        let mut spent = [Force::Armour, Force::Infantry, Force::Air].map(|f| (f, 0i64));
        for u in &sim.units {
            if u.role != Role::Combat || u.hp <= 0 || !rival(u.owner) {
                continue;
            }
            if let Some(w) = self.worth.get(&u.kind) {
                let sum = &mut spent[w.force as usize].1;
                *sum = sum.saturating_add(w.cost);
            }
        }
        if self.fudge > 0 {
            let fudge = u64::from(self.fudge);
            for (_, sum) in &mut spent {
                let percent = 100 - fudge + sim.next_random() % (2 * fudge + 1);
                *sum = (i128::from(*sum) * i128::from(percent) / 100) as i64;
            }
        }
        // The first of equals wins.
        let mut best = spent[0];
        for next in &spent[1..] {
            if next.1 > best.1 {
                best = *next;
            }
        }
        best.0
    }

    pub(super) fn validate(&self) -> Result<(), SaveError> {
        let kinds: BTreeSet<_> = self.kinds().collect();
        require(
            (1..=MOST_CHOICES).contains(&self.choices.len())
                && kinds.len() == self.choices.len()
                && self.unlocks.len() <= MOST_CHOICES
                && (self.choices.iter().flat_map(|c| c.values)).all(|n| i64::from(n) <= MOST_VALUE)
                && (1..=MOST_DEFENCES).contains(&i64::from(self.count))
                && self.fudge <= 100
                && (0..=MOST_SURPLUS).contains(&self.surplus),
            "invalid base defence plan",
        )?;
        require(
            self.worth
                .values()
                .all(|w| (1..=MAX_STAT).contains(&w.cost)),
            "invalid unit value in a base defence plan",
        )?;
        let soon = |tick: u64| tick < u64::MAX / 2 + AVOID;
        require(
            soon(self.next)
                && self.wanted.is_none_or(|w| {
                    (self.lists(w.kind) || self.unlocks.contains(&w.kind)) && soon(w.until)
                })
                && self.losses.len() <= MOST_LOSSES
                && self.losses.iter().all(|l| soon(l.until)),
            "invalid base defence history",
        )
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"BASEPLAN"));
        h.write_u64(self.choices.len() as u64);
        for c in &self.choices {
            h.write_u64(c.kind.into());
            for n in c.values {
                h.write_u64(n.into());
            }
            h.write_u64(c.crewed.into());
        }
        h.write_u64(self.count.into());
        h.write_u64(self.fudge.into());
        h.write_i64(self.surplus);
        h.write_u64(self.plant.map_or(u64::MAX, u64::from));
        h.write_u64(self.unlocks.len() as u64);
        for &kind in &self.unlocks {
            h.write_u64(kind.into());
        }
        h.write_u64(self.worth.len() as u64);
        for (&kind, w) in &self.worth {
            h.write_u64(kind.into());
            h.write_u64(w.force as u64);
            h.write_i64(w.cost);
        }
        let mut cell = |(x, y): (u16, u16), n: u64| {
            h.write_u64(n);
            h.write_u64(x.into());
            h.write_u64(y.into());
        };
        cell((0, 0), self.posts.len() as u64);
        for (&id, &at) in &self.posts {
            cell(at, id.into());
        }
        cell((0, 0), self.losses.len() as u64);
        for l in &self.losses {
            cell(l.cell, l.until);
        }
        let wanted = self
            .wanted
            .map_or((u64::MAX, 0), |w| (w.kind.into(), w.until));
        h.write_u64(wanted.0);
        h.write_u64(wanted.1);
        h.write_u64(self.next);
    }
}

fn owns(sim: &Sim, owner: u8, role: Role) -> bool {
    sim.buildings
        .iter()
        .any(|b| b.owner == owner && b.role == role)
}

fn count(sim: &Sim, owner: u8, kind: u16) -> usize {
    let same = |b: &&crate::Building| b.owner == owner && b.kind == kind;
    sim.buildings.iter().filter(same).count()
}

/// Credits left after the reserve and what is already on order.
fn spare_credits(sim: &Sim, owner: u8) -> i64 {
    let owed = (sim.production_of(owner).iter())
        .map(|o| o.cost.saturating_sub(o.paid))
        .fold(RESERVE, i64::saturating_add);
    sim.credits_of(owner).saturating_sub(owed)
}

fn drain(product: Product) -> i64 {
    match product {
        Product::Building(spec) => spec.power.saturating_neg().clamp(0, MOST_SURPLUS),
        Product::Unit(_) => 0,
    }
}

fn order(sim: &mut Sim, owner: u8, b: &AiBuild) {
    sim.queue_produce(owner, b.factory, b.kind, b.product, b.cost, b.ticks);
}

/// The army is short of its usual size and there is a factory to fill it.
fn army_wanted(sim: &Sim, ai: &SkirmishAi) -> bool {
    ai.army(sim) < MOST_ARMY
        && ai.builds.iter().any(|b| {
            !b.factory.uses_yard() && owns(sim, ai.owner, b.factory.role()) && ai.allowed(sim, b)
        })
}

/// The refinery and both factories that this controller can build are up. A
/// finished one that finds no room does not hold the defences back.
fn economy_stands(sim: &Sim, ai: &SkirmishAi) -> bool {
    let role = |product: Product| match product {
        Product::Building(spec) => Some(spec.role),
        Product::Unit(_) => None,
    };
    [Role::Refinery, Role::WarFactory, Role::Barracks]
        .into_iter()
        .all(|part| {
            owns(sim, ai.owner, part)
                || !ai.builds.iter().any(|b| role(b.product) == Some(part))
                || (sim.production_of(ai.owner).iter())
                    .any(|o| o.done() && role(o.product) == Some(part))
        })
}

fn worths(kinds: &[String], rules: &Rules) -> BTreeMap<u16, Worth> {
    let flies = |t: &TechnoType| {
        // The comment beside `AIForcePredictionFudge` counts the V3 with them.
        let missile = (t.primary.as_deref())
            .and_then(|id| rules.weapons.get(id))
            .is_some_and(|w| w.missile.is_some());
        t.kind == TechnoKind::Aircraft || t.considered_aircraft == Some(true) || missile
    };
    types(kinds, rules)
        .into_iter()
        .filter_map(|(kind, t)| {
            let force = match t.kind {
                TechnoKind::Building => return None,
                _ if flies(t) => Force::Air,
                TechnoKind::Infantry => Force::Infantry,
                _ => Force::Armour,
            };
            let cost = t.cost.filter(|n| (1..=MAX_STAT).contains(n))?;
            Some((kind, Worth { force, cost }))
        })
        .collect()
}

#[cfg(test)]
mod tests;
