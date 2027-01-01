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
pub(super) const RETRY: u64 = 300;
/// Ticks to keep a finished order that has no room before taking the money back.
pub(super) const GIVE_UP: u64 = 1800;
/// Ticks to order nothing more after that. Each one in a row adds as many again.
pub(super) const REST: u64 = 2700;
pub(super) const MOST_RESTS: u8 = 4;
/// Ticks without another soldier before a bunker counts as left to itself.
const CREW: u64 = 2700;
/// Bunkers that can stand empty before no more are tried.
const MOST_EMPTY: usize = 2;
/// Ticks to stay away from a spot after losing a defence there.
const AVOID: u64 = 2700;
/// Losses remembered at once. The oldest is forgotten first.
const MOST_LOSSES: usize = 16;
const MOST_PLANTS: usize = 16;
/// Ticks to save up for a choice before weighing the enemy again.
const PATIENCE: u64 = 2700;
/// Ticks to go short of power before the plant comes ahead of new units.
const SHORT: u64 = 7200;
/// Defences to own before saving up for what unlocks better ones.
const FIRST: usize = 3;

// Limits on what the rules can ask for.
const MOST_CHOICES: usize = 32;
const MOST_DEFENCES: i64 = 100;
const MOST_VALUE: i64 = 1_000_000;
const MOST_SURPLUS: i64 = 100_000;
/// Kinds of unit whose cost is known.
const MOST_WORTHS: usize = 1024;
/// Standing defences kept track of. A map can place more than the count.
const MOST_POSTS: usize = 128;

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

impl Choice {
    /// None for a building that cannot fire or that answers nothing.
    fn of(sim: &Sim, kind: u16, t: &TechnoType) -> Option<Self> {
        let weight = |n: Option<i64>| n.unwrap_or(0).clamp(0, MOST_VALUE) as u32;
        let values = [t.anti_armor_value, t.anti_infantry_value, t.anti_air_value].map(weight);
        let crewed = sim.defence_needs_crew(kind)?;
        (values != [0; 3]).then_some(Self {
            kind,
            values,
            crewed,
        })
    }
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

/// A defence that stood at the last decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Post {
    cell: (u16, u16),
    crew: u8,
    /// Tick at which it was first seen or its crew last changed.
    since: u64,
}

/// How the orders of one of the two yard queues are going.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Line {
    /// Tick of the next order or search.
    pub(super) next: u64,
    /// Tick at which a finished order was first seen waiting.
    pub(super) stuck: Option<u64>,
    /// Orders given up in a row.
    pub(super) given_up: u8,
}

impl Line {
    /// Nothing is waiting, so whatever was has been placed.
    fn clear(&mut self) {
        if self.stuck.take().is_some() {
            self.given_up = 0;
        }
    }

    /// Put this line to rest after giving up or failing a retry.
    pub(super) fn rest(&mut self, tick: u64) {
        self.stuck = None;
        self.given_up = (self.given_up + 1).min(MOST_RESTS);
        self.next = tick.saturating_add(REST * u64::from(self.given_up));
    }

    /// Whether an order that still has no room has waited long enough.
    pub(super) fn gives_up(&mut self, tick: u64) -> bool {
        let since = *self.stuck.get_or_insert(tick);
        if tick - since.min(tick) < GIVE_UP {
            self.next = tick.saturating_add(RETRY);
            return false;
        }
        self.rest(tick);
        true
    }

    pub(super) fn valid(&self, tick: u64) -> bool {
        self.next <= tick.saturating_add(REST * u64::from(MOST_RESTS))
            && self.stuck.is_none_or(|since| since <= tick)
            && self.given_up <= MOST_RESTS
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.next);
        h.write_u64(self.stuck.unwrap_or(u64::MAX));
        h.write_u64(self.given_up.into());
    }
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
    posts: BTreeMap<u32, Post>,
    losses: Vec<Loss>,
    wanted: Option<Wanted>,
    /// Tick of the decision that first saw the shortage of power there is now.
    short: Option<u64>,
    guns: Line,
    /// Extra plants and the structures that unlock something.
    support: Line,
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
    pub(super) fn structure(&self, kind: u16) -> Option<(&AiBuild, BuildingSpec)> {
        self.builds.iter().find_map(|b| match b.product {
            Product::Building(spec) if b.kind == kind && b.factory.uses_yard() => Some((b, spec)),
            _ => None,
        })
    }
}

impl BasePlan {
    /// Whether a plan can choose this kind of defence in this match.
    pub fn useful(sim: &Sim, kind: u16, t: &TechnoType) -> bool {
        Choice::of(sim, kind, t).is_some()
    }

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
        let mut seen = BTreeSet::new();
        let choices: Vec<_> = side
            .buildings
            .iter()
            .filter_map(|id| {
                let index = kinds.iter().position(|k| k.eq_ignore_ascii_case(id))?;
                let kind = u16::try_from(index).ok()?;
                let t = rules.techno(id)?;
                ai.structure(kind)
                    .filter(|(b, _)| b.factory == Factory::Defence)?;
                let choice = Choice::of(sim, kind, t)?;
                seen.insert(kind).then_some(choice)
            })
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
            short: None,
            guns: Line::default(),
            support: Line::default(),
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
    /// Returns whether it looked for a place. One decision looks only once.
    pub(super) fn before(
        &mut self,
        sim: &mut Sim,
        ai: &SkirmishAi,
        rival: impl Fn(u8) -> bool,
    ) -> bool {
        let (owner, tick) = (ai.owner, sim.tick);
        self.observe(sim, owner);
        if !owns(sim, owner, Role::ConstructionYard) {
            return false;
        }
        // The ordinary orders place any structure left waiting here, wherever
        // it fits. They leave a defence alone, so that one can wait its turn.
        let looked = self.place(sim, owner, Factory::Building, &rival)
            || self.place(sim, owner, Factory::Defence, &rival);
        let (supply, load) = sim.power_of(owner);
        if looked || supply >= load || tick < self.support.next {
            return looked;
        }
        let plant = self.plant.and_then(|kind| ai.structure(kind));
        let Some((build, spec)) = plant.filter(|(b, _)| self.can_order_plant(sim, ai, b)) else {
            return false;
        };
        // Paid for at once or not at all. A plant bought on the income of a
        // base under attack takes the place of the soldiers holding it, so
        // that is left until the shortage has lasted.
        if build.cost > free_credits(sim, owner) {
            return false;
        }
        self.order_support(sim, owner, build, &spec);
        true
    }

    /// Whether new units wait until there are credits for a plant. They do
    /// after a long shortage, but not for good, as there may be no income.
    pub(super) fn saves_for_plant(&self, sim: &Sim, ai: &SkirmishAi) -> bool {
        let lasted = self.short.map_or(0, |since| sim.tick - since.min(sim.tick));
        lasted % (SHORT + PATIENCE) >= SHORT
            && sim.tick >= self.support.next
            && (self.plant.and_then(|kind| ai.structure(kind)))
                .is_some_and(|(b, _)| self.can_order_plant(sim, ai, b))
    }

    /// Whether this plan handles giving up a finished order of this kind.
    pub(super) fn handles(&self, sim: &Sim, owner: u8, factory: Factory, kind: u16) -> bool {
        factory == Factory::Defence
            || self.unlocks.contains(&kind)
            || (self.plant == Some(kind) && count(sim, owner, kind) > 0)
    }

    /// Place what is finished, or give it up after a while. Returns whether
    /// this looked for a place.
    fn place(
        &mut self,
        sim: &mut Sim,
        owner: u8,
        factory: Factory,
        rival: &impl Fn(u8) -> bool,
    ) -> bool {
        let gun = factory == Factory::Defence;
        let ready = (sim.production_of(owner).iter())
            .find(|o| o.factory == factory && o.done())
            .copied();
        let ready = ready.and_then(|o| match o.product {
            Product::Building(spec) => Some((o.kind, spec)),
            Product::Unit(_) => None,
        });
        // The ordinary search places the first plant and the factories, as it
        // always did.
        let ready = ready.filter(|&(k, _)| self.handles(sim, owner, factory, k));
        let Some((kind, spec)) = ready else {
            self.line(gun).clear();
            return false;
        };
        if sim.tick < self.line(gun).next {
            return false;
        }
        let facing = if gun { Facing::Enemy } else { Facing::Away };
        if let Some((x, y)) = self.site(sim, owner, &spec, facing, rival) {
            sim.place_produced(owner, kind, x, y);
        }
        let waiting = |sim: &Sim| (sim.production_of(owner).iter()).any(|o| o.factory == factory);
        if !waiting(sim) {
            self.line(gun).clear();
            if gun {
                self.guns.next = sim.tick + PAUSE;
            }
        } else if self.line(gun).gives_up(sim.tick) {
            sim.take_back(owner, factory, kind);
        }
        true
    }

    fn line(&mut self, gun: bool) -> &mut Line {
        if gun {
            &mut self.guns
        } else {
            &mut self.support
        }
    }

    /// Order a plant or an unlocking structure if there is anywhere for it.
    fn order_support(&mut self, sim: &mut Sim, owner: u8, build: &AiBuild, spec: &BuildingSpec) {
        if self.fits(sim, owner, spec) {
            order(sim, owner, build);
        } else {
            self.support.next = sim.tick + RETRY;
        }
    }

    /// Run after them, so a defence never takes the place of a factory.
    pub(super) fn after(&mut self, sim: &mut Sim, ai: &SkirmishAi, rival: impl Fn(u8) -> bool) {
        let owner = ai.owner;
        if sim.tick < self.guns.next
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
        let standing = self.posts.len() - self.empty_bunkers(sim, owner);
        let room = standing + usize::from(pending.is_some()) < most;
        let rested = sim.tick >= self.support.next;
        // One order at each decision keeps the sums below simple.
        if let Some((build, spec)) = self
            .spare_plant(sim, ai, pending.unwrap_or(0), room)
            .filter(|_| rested)
        {
            // Some defences run without one, so they do not wait for this.
            if self.site(sim, owner, &spec, Facing::Away, &rival).is_some() {
                order(sim, owner, build);
            } else {
                self.support.next = sim.tick + RETRY;
            }
            return;
        }
        if !room {
            return;
        }
        let busy = Factory::Building.yard_queue_full(sim.production_of(owner));
        if let Some((build, spec)) = self.unlock(sim, ai).filter(|_| rested && !busy) {
            if build.cost <= spare_credits(sim, owner) && self.powers(sim, ai, build) {
                self.order_support(sim, owner, build, &spec);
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
        if self
            .site(sim, owner, &spec, Facing::Enemy, &rival)
            .is_some()
        {
            order(sim, owner, build);
            self.wanted = None;
        } else {
            self.guns.next = sim.tick + RETRY;
        }
    }

    /// The first structure on that list that is missing and can be built.
    fn unlock<'a>(&self, sim: &Sim, ai: &'a SkirmishAi) -> Option<(&'a AiBuild, BuildingSpec)> {
        (self.unlocks.iter())
            .filter(|&&kind| count(sim, ai.owner, kind) == 0)
            .filter_map(|&kind| ai.structure(kind))
            .find(|(b, _)| ai.allowed(sim, b))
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
                self.guns.next = sim.tick + RETRY;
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
        let on_map = |(x, y)| (sim.terrain.as_ref()).is_none_or(|g| g.cell(x, y).is_some());
        let standing: BTreeMap<_, _> = (sim.buildings.iter())
            .filter(|b| b.owner == owner && self.lists(b.kind) && on_map(b.cell))
            .take(MOST_POSTS)
            .map(|b| {
                let crew = u8::try_from(sim.occupants(b.id).len()).unwrap_or(u8::MAX);
                let same = self.posts.get(&b.id).filter(|p| p.crew == crew);
                let since = same.map_or(sim.tick, |p| p.since);
                let cell = b.cell;
                (b.id, Post { cell, crew, since })
            })
            .collect();
        self.losses.retain(|l| l.until > sim.tick);
        let gone = self
            .posts
            .iter()
            .filter(|(id, _)| !standing.contains_key(id));
        self.losses.extend(gone.map(|(_, post)| Loss {
            cell: post.cell,
            until: sim.tick + AVOID,
        }));
        let extra = self.losses.len().saturating_sub(MOST_LOSSES);
        self.losses.drain(..extra);
        let (supply, load) = sim.power_of(owner);
        self.short = (supply < load).then(|| self.short.unwrap_or(sim.tick));
        self.posts = standing;
    }

    /// The plant to add, if there is not yet power to spare for the hungriest
    /// defence and money to spare for the plant.
    fn spare_plant<'a>(
        &self,
        sim: &Sim,
        ai: &'a SkirmishAi,
        pending: i64,
        room: bool,
    ) -> Option<(&'a AiBuild, BuildingSpec)> {
        let (build, spec) = ai.structure(self.plant?)?;
        let hungriest = (self.choices.iter())
            .filter_map(|c| ai.structure(c.kind))
            .map(|(b, _)| b)
            .chain(self.unlock(sim, ai).map(|(b, _)| b))
            .filter(|b| room && ai.allowed(sim, b))
            .map(|b| drain(b.product))
            .max()
            .unwrap_or(0);
        let (supply, load) = sim.power_of(ai.owner);
        (supply - load < self.surplus + pending + hungriest
            && self.can_order_plant(sim, ai, build)
            && build.cost <= spare_credits(sim, ai.owner))
        .then_some((build, spec))
    }

    fn can_order_plant(&self, sim: &Sim, ai: &SkirmishAi, build: &AiBuild) -> bool {
        let owned = count(sim, ai.owner, build.kind);
        let busy = Factory::Building.yard_queue_full(sim.production_of(ai.owner));
        !busy && owned < MOST_PLANTS && ai.allowed(sim, build)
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

    /// A bunker is empty until soldiers walk in, so one is filled at a time.
    /// Soldiers may never reach the first, so after a while a second is tried
    /// somewhere else. If that stays empty as well none are coming, and a third
    /// would do nothing either.
    fn finds_crew(&self, sim: &Sim, owner: u8) -> bool {
        let filling = |b: &crate::Building| {
            sim.garrison_capacity(b) > Some(sim.occupants(b.id).len())
                && (self.posts.get(&b.id)).is_none_or(|p| sim.tick - p.since.min(sim.tick) < CREW)
        };
        owns(sim, owner, Role::Barracks)
            && !self.bunkers(sim, owner).any(filling)
            && self.empty_bunkers(sim, owner) < MOST_EMPTY
    }

    fn bunkers<'a>(&'a self, sim: &'a Sim, owner: u8) -> impl Iterator<Item = &'a crate::Building> {
        let crewed = |kind| self.choices.iter().any(|c| c.crewed && c.kind == kind);
        (sim.buildings.iter()).filter(move |b| b.owner == owner && crewed(b.kind))
    }

    /// Bunkers that have waited too long. They protect nothing, so they do not
    /// use up the count. No more than are tried at once are left out of it.
    fn empty_bunkers(&self, sim: &Sim, owner: u8) -> usize {
        self.bunkers(sim, owner)
            .filter_map(|b| self.posts.get(&b.id))
            .filter(|p| p.crew == 0 && sim.tick - p.since.min(sim.tick) >= CREW)
            .count()
            .min(MOST_EMPTY)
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

    pub(super) fn validate(&self, sim: &Sim, ai: &SkirmishAi) -> Result<(), SaveError> {
        let kinds: BTreeSet<_> = self.kinds().collect();
        let unlocks: BTreeSet<_> = self.unlocks.iter().collect();
        let builds =
            |kind: u16, factory| ai.structure(kind).is_some_and(|b| b.0.factory == factory);
        require(
            (1..=MOST_CHOICES).contains(&self.choices.len())
                && kinds.len() == self.choices.len()
                && kinds.iter().all(|&kind| builds(kind, Factory::Defence))
                && self.choices.iter().all(|c| c.values != [0; 3])
                && self.unlocks.len() <= MOST_CHOICES
                && unlocks.len() == self.unlocks.len()
                && (self.unlocks.iter()).all(|&kind| builds(kind, Factory::Building))
                && (self.plant).is_none_or(|kind| builds(kind, Factory::Building))
                && (self.choices.iter().flat_map(|c| c.values)).all(|n| i64::from(n) <= MOST_VALUE)
                && (1..=MOST_DEFENCES).contains(&i64::from(self.count))
                && self.fudge <= 100
                && (0..=MOST_SURPLUS).contains(&self.surplus),
            "invalid base defence plan",
        )?;
        require(
            self.worth.len() <= MOST_WORTHS
                && (self.worth.values()).all(|w| (1..=MAX_STAT).contains(&w.cost)),
            "invalid unit value in a base defence plan",
        )?;
        let tick = sim.tick;
        let on_map = |(x, y)| (sim.terrain.as_ref()).is_none_or(|g| g.cell(x, y).is_some());
        require(
            self.guns.valid(tick)
                && self.support.valid(tick)
                && self.wanted.is_none_or(|w| {
                    (self.lists(w.kind) || self.unlocks.contains(&w.kind))
                        && w.until <= tick.saturating_add(PATIENCE)
                })
                && self.short.is_none_or(|since| since <= tick)
                && self.posts.len() <= MOST_POSTS
                && (self.posts.iter()).all(|(id, p)| {
                    (1..sim.next_id).contains(id) && on_map(p.cell) && p.since <= tick
                })
                && self.losses.len() <= MOST_LOSSES
                && (self.losses.iter())
                    .all(|l| on_map(l.cell) && l.until <= tick.saturating_add(AVOID)),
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
        for (&id, p) in &self.posts {
            cell(p.cell, id.into());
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
        for p in self.posts.values() {
            h.write_u64(p.crew.into());
            h.write_u64(p.since);
        }
        h.write_u64(self.short.unwrap_or(u64::MAX));
        self.guns.hash(h);
        self.support.hash(h);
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

/// Credits left after what is already on order.
fn free_credits(sim: &Sim, owner: u8) -> i64 {
    let owed = (sim.production_of(owner).iter())
        .map(|o| o.cost.saturating_sub(o.paid))
        .fold(0, i64::saturating_add);
    sim.credits_of(owner).saturating_sub(owed)
}

/// Credits left after that and the reserve.
fn spare_credits(sim: &Sim, owner: u8) -> i64 {
    free_credits(sim, owner).saturating_sub(RESERVE)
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
        .take(MOST_WORTHS)
        .collect()
}

#[cfg(test)]
mod tests;
