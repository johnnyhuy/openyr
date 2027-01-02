//! Small skirmish controller, deliberately separate from original AI fidelity.
//! Decisions run after external commands, before production, at fixed sim ticks.
//!
//! An armed attack team can follow one retail script beside that controller.
//! `SkirmishAi::new` leaves the team unset. The skirmish session arms Allied
//! Bombard after the setup fingerprint when `AIMD.INI` resolves. While that
//! team still needs members, the factory that builds them queues the missing
//! kind and leaves the generic vehicle alone.

use crate::{
    hash::Hasher, Factory, Harvest, PlayerSight, Product, Role, Sim, Unit, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use std::collections::BTreeMap;
use yr_rules::Decimal;

mod defences;
mod stuck;
pub use defences::BasePlan;

#[cfg(test)]
mod miner_tests;

/// Units a computer keeps before its factories rest.
const MOST_ARMY: usize = 12;

/// Ticks between looks for idle miners. One look scans the map once for
/// every idle miner of this owner, however many there are.
const MINER_LOOK: u64 = 150;

/// One rules-resolved choice. Every prerequisite group needs one owned kind.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AiBuild {
    pub factory: Factory,
    pub kind: u16,
    pub product: Product,
    pub cost: i64,
    pub ticks: u32,
    pub prerequisites: Vec<Vec<u16>>,
    /// Live unit alternatives by prerequisite group index. Other groups use buildings.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unit_prerequisites: BTreeMap<usize, Vec<u16>>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SkirmishAi {
    owner: u8,
    opponent: u8,
    builds: Vec<AiBuild>,
    next_attack: u64,
    groups_sent: u64,
    scout_sent: bool,
    pub(crate) attackers: Vec<u32>,
    /// Retail script armed for this controller. Boxed so the unset
    /// controller keeps its previous size. Absent on older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attack_team: Option<Box<AttackTeam>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening: Option<Box<crate::YardOrder>>,
    /// Defences to build around the base. Absent on older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_plan: Option<Box<BasePlan>>,
    /// Send this computer's idle miners to harvest. Older saves do not
    /// carry the flag and never send them.
    #[serde(default, skip_serializing_if = "is_false")]
    idle_miners: bool,
    /// Recovery when a finished structure has no room. Absent on older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stuck_builds: Option<Box<stuck::StuckBuilds>>,
}

// A single controller keeps the existing JSON object shape. A local free-for-all
// stores exactly two controllers in ascending owner order.
#[derive(serde::Serialize, Debug, Clone)]
#[serde(untagged)]
pub(crate) enum ComputerPlayers {
    Single(SkirmishAi),
    FreeForAll([SkirmishAi; 2]),
}

impl<'de> serde::Deserialize<'de> for ComputerPlayers {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::{value, MapAccess, SeqAccess, Visitor};
        use serde::Deserialize;

        struct ControllersVisitor;

        impl<'de> Visitor<'de> for ControllersVisitor {
            type Value = ComputerPlayers;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("one computer controller or a pair of computer controllers")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                SkirmishAi::deserialize(value::MapAccessDeserializer::new(map))
                    .map(ComputerPlayers::Single)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                <[SkirmishAi; 2]>::deserialize(value::SeqAccessDeserializer::new(seq))
                    .map(ComputerPlayers::FreeForAll)
            }
        }

        // Keep JSON's conversion of string keys to group indexes in AiBuild.
        deserializer.deserialize_any(ControllersVisitor)
    }
}

impl ComputerPlayers {
    pub(crate) fn free_for_all(mut players: [SkirmishAi; 2]) -> Result<Self, &'static str> {
        players.sort_by_key(SkirmishAi::owner);
        if !Self::valid_pair(&players) {
            return Err("free-for-all requires two distinct computer owners and a human rival");
        }
        Ok(Self::FreeForAll(players))
    }

    fn valid_pair(players: &[SkirmishAi; 2]) -> bool {
        players[0].owner < players[1].owner
            && players.iter().all(|player| {
                !matches!(player.owner, OWNER_PLAYER | OWNER_NEUTRAL)
                    && player.opponent == OWNER_PLAYER
            })
    }

    pub(crate) fn as_slice(&self) -> &[SkirmishAi] {
        match self {
            Self::Single(player) => std::slice::from_ref(player),
            Self::FreeForAll(players) => players,
        }
    }

    pub(crate) fn project_legacy_setup(&mut self) {
        match self {
            Self::Single(player) => player.project_legacy_setup(),
            Self::FreeForAll(players) => {
                for player in players {
                    player.project_legacy_setup();
                }
            }
        }
    }

    /// Take a unit that changes sides out of every group.
    pub(crate) fn forget_unit(&mut self, id: u32) {
        let players = match self {
            Self::Single(player) => std::slice::from_mut(player),
            Self::FreeForAll(players) => players,
        };
        for player in players {
            player.attackers.retain(|&other| other != id);
            if let Some(team) = player.attack_team.as_deref_mut() {
                team.keep(|other| other != id);
            }
        }
    }

    pub(crate) fn validate_save(&self, sim: &Sim) -> Result<(), crate::save::SaveError> {
        if let Self::FreeForAll(players) = self {
            crate::save::require(Self::valid_pair(players), "invalid free-for-all AI owners")?;
        }
        for player in self.as_slice() {
            player.validate_save(sim)?;
        }
        Ok(())
    }

    pub(crate) fn step(&mut self, sim: &mut Sim) {
        match self {
            Self::Single(player) => player.step(sim, None),
            Self::FreeForAll([first, second]) => {
                first.step(sim, Some(second.owner));
                second.step(sim, Some(first.owner));
            }
        }
    }
}

impl Sim {
    /// Whether any computer of this match sends its idle miners to harvest.
    pub fn sends_idle_miners(&self) -> bool {
        self.ai_players().iter().any(|ai| ai.idle_miners)
    }
}

impl SkirmishAi {
    pub(crate) fn project_legacy_setup(&mut self) {
        // A setup an older build wrote has neither of these rules.
        self.idle_miners = false;
        self.stuck_builds = None;
        for build in &mut self.builds {
            build.factory = build.factory.setup_host();
            build.product = build.product.without_weapon_source();
            build.unit_prerequisites.clear();
        }
    }

    pub(crate) fn validate_save(&self, sim: &Sim) -> Result<(), crate::save::SaveError> {
        use crate::save::{order, require};
        require(
            self.owner != self.opponent && self.groups_sent < u64::MAX / 2,
            "invalid AI owners or group count",
        )?;
        if let Some(orders) = &self.opening {
            require(
                !matches!(self.owner, OWNER_PLAYER | OWNER_NEUTRAL)
                    && orders.building.role == Role::ConstructionYard
                    && orders.vehicle != orders.yard,
                "invalid computer opening yard",
            )?;
            crate::save::product(Product::Building(orders.building))?;
        }
        if let Some(team) = &self.attack_team {
            team.validate()?;
        }
        if let Some(plan) = &self.base_plan {
            plan.validate(sim, self)?;
        }
        if let Some(stuck) = &self.stuck_builds {
            stuck.validate(sim, self)?;
        }
        for b in &self.builds {
            require(
                b.unit_prerequisites
                    .iter()
                    .all(|(&index, kinds)| index < b.prerequisites.len() && !kinds.is_empty()),
                "invalid AI unit prerequisite group",
            )?;
            order(&crate::BuildOrder {
                factory: b.factory,
                kind: b.kind,
                product: b.product,
                cost: b.cost,
                ticks: b.ticks,
                progress: 0,
                paid: 0,
                held: false,
            })?;
        }
        Ok(())
    }

    pub fn new(owner: u8, opponent: u8, builds: Vec<AiBuild>) -> Self {
        Self {
            owner,
            opponent,
            builds,
            next_attack: 1350,
            groups_sent: 0,
            scout_sent: false,
            attackers: Vec::new(),
            attack_team: None,
            opening: None,
            base_plan: None,
            idle_miners: false,
            stuck_builds: None,
        }
    }

    /// Issue the starting vehicle's deployment order on the first live tick.
    pub fn set_opening_yard(&mut self, vehicle: u16, yard: u16, building: crate::BuildingSpec) {
        self.opening = Some(Box::new(crate::YardOrder {
            vehicle,
            yard,
            building,
        }));
    }

    /// Send this computer's idle miners to harvest in new matches.
    pub fn set_idle_miners(&mut self, enabled: bool) {
        self.idle_miners = enabled;
    }

    pub fn idle_miners(&self) -> bool {
        self.idle_miners
    }

    /// Replace any armed script. The team stays idle until its members exist.
    pub fn set_attack_team(&mut self, team: AttackTeam) {
        self.attack_team = Some(Box::new(team));
    }

    /// Add a production choice. A factory that already offers this kind is unchanged.
    pub fn offer_build(&mut self, build: AiBuild) -> bool {
        if self
            .builds
            .iter()
            .any(|existing| existing.factory == build.factory && existing.kind == build.kind)
        {
            return false;
        }
        self.builds.push(build);
        true
    }

    /// Factory and kind of each offered build, in decision order.
    pub fn offered(&self) -> impl Iterator<Item = (Factory, u16)> + '_ {
        self.builds.iter().map(|build| (build.factory, build.kind))
    }

    pub fn attack_team(&self) -> Option<&AttackTeam> {
        self.attack_team.as_deref()
    }

    pub fn owner(&self) -> u8 {
        self.owner
    }

    pub fn groups_sent(&self) -> u64 {
        self.groups_sent
    }
    pub fn scout_sent(&self) -> bool {
        self.scout_sent
    }

    fn allowed(&self, sim: &Sim, build: &AiBuild) -> bool {
        build
            .prerequisites
            .iter()
            .enumerate()
            .all(|(index, group)| {
                sim.buildings
                    .iter()
                    .any(|b| b.owner == self.owner && group.contains(&b.kind))
                    || build.unit_prerequisites.get(&index).is_some_and(|kinds| {
                        sim.units
                            .iter()
                            .any(|u| u.owner == self.owner && u.hp > 0 && kinds.contains(&u.kind))
                    })
            })
    }

    fn on_attack_team(&self, id: u32) -> bool {
        self.attack_team
            .as_deref()
            .is_some_and(|team| team.ids.contains(&id))
    }

    fn advance_attack_team(&mut self, sim: &mut Sim, other_rival: Option<u8>) {
        let Some(team) = self.attack_team.as_deref_mut() else {
            return;
        };
        team.advance(sim, self.owner, self.opponent, other_rival);
    }

    fn step(&mut self, sim: &mut Sim, other_rival: Option<u8>) {
        if let Some(orders) = self.opening.take() {
            if let Some(id) = sim
                .units
                .iter()
                .find(|u| u.owner == self.owner && u.kind == orders.vehicle)
                .map(|u| u.id)
            {
                sim.deploy(self.owner, id, orders.vehicle, orders.yard, orders.building);
            }
        }
        if self.idle_miners && sim.tick.is_multiple_of(MINER_LOOK) {
            self.send_idle_miners(sim);
        }
        if !sim.tick.is_multiple_of(30) {
            return;
        }
        self.advance_attack_team(sim, other_rival);
        let opponent = self.opponent;
        let is_rival = |owner| owner == opponent || other_rival == Some(owner);
        let targets: Vec<_> = sim
            .buildings
            .iter()
            .filter(|b| is_rival(sim.visible_controller(b, self.owner)))
            .map(|b| (b.id, b.centre(), sim.target_class_building(b)))
            .chain(
                sim.units
                    .iter()
                    .filter(|u| is_rival(u.owner) && !sim.conceals(self.owner, u))
                    .map(|u| (u.id, (u.x, u.y), sim.target_class_unit(u))),
            )
            .collect();
        if targets.is_empty() {
            return;
        }
        let base_alive = sim.buildings.iter().any(|b| b.owner == self.owner);
        // A slow turn can cross the first decision tick. Keep the escorts
        // at home until the yard exists or the order fails.
        if !base_alive
            && sim
                .units
                .iter()
                .any(|u| u.owner == self.owner && u.deploying())
        {
            return;
        }
        // Economy-lite is a fallback for a refinery without a real harvester.
        // A live owned harvester supplies the resource loop instead.
        if sim.tick.is_multiple_of(150)
            && !sim
                .units
                .iter()
                .any(|u| u.owner == self.owner && u.role == Role::Harvester && u.hp > 0)
            && sim
                .buildings
                .iter()
                .any(|b| b.owner == self.owner && b.role == Role::Refinery)
        {
            sim.economies
                .entry(self.owner)
                .or_default()
                .add_credits(150);
        }
        if base_alive {
            let mut plan = self.base_plan.take();
            let looked = (plan.as_mut()).is_some_and(|plan| plan.before(sim, self, is_rival));
            self.build(sim, plan.as_deref());
            if let Some(plan) = plan.as_mut().filter(|_| !looked) {
                plan.after(sim, self, is_rival);
            }
            self.base_plan = plan;
            self.garrison_nearby(sim);
        }
        self.attackers
            .retain(|id| sim.units.iter().any(|u| u.id == *id));
        // Send one trained infantry scout after thirty seconds. The scout
        // uses normal attack-move and can be intercepted like any other unit.
        if !self.scout_sent && sim.tick >= 450 {
            if let Some(u) = sim.units.iter().find(|u| {
                u.owner == self.owner
                    && u.role == Role::Combat
                    && u.weapon.is_some()
                    && u.loco == crate::terrain::Loco::Foot
                    && !sim.garrisons.orders.contains_key(&u.id)
                    && !self.on_attack_team(u.id)
            }) {
                self.attackers.push(u.id);
                self.scout_sent = true;
            }
        }
        let waiting: Vec<u32> = sim
            .units
            .iter()
            .filter(|u| {
                u.owner == self.owner
                    && u.role == Role::Combat
                    && (u.weapon.is_some() || sim.charge_turrets.weapon(u.kind).is_some())
                    // A plane cannot go along on an attack move.
                    && u.flight.is_none()
                    && !self.attackers.contains(&u.id)
                    && !sim.garrisons.orders.contains_key(&u.id)
                    && !self.on_attack_team(u.id)
            })
            .map(|u| u.id)
            .collect();
        // After the base falls, surviving guards join the last stand.
        if (!base_alive || (sim.tick >= self.next_attack && waiting.len() >= 4))
            && !waiting.is_empty()
        {
            self.attackers
                .extend(
                    waiting
                        .into_iter()
                        .take(if base_alive { 6 } else { usize::MAX }),
                );
            self.groups_sent += 1;
            self.next_attack = sim.tick.saturating_add(900);
        }
        for &id in &self.attackers {
            let Some(u) = sim.units.iter().find(|u| u.id == id) else {
                continue;
            };
            if u.target.is_some() || u.attack.is_some() || u.guard.is_some() {
                continue;
            }
            let armament = sim.armament(u);
            let reach = armament
                .as_ref()
                .map(|(mode, w)| sim.targeting(u, *mode, w));
            let full = sim.mind_is_full(u);
            let nearest = targets
                .iter()
                .filter(|(target, pos, class)| {
                    !full
                        && reach.is_none_or(|check| {
                            check(*pos, *class).is_some_and(|r| {
                                let afloat = !r.in_range && sim.ground_unit(*target).is_some();
                                let wall_ok = !sim.wall_blocks_aim(u, *pos, class.air, *r.weapon)
                                    || sim.has_firing_stand(u, *pos, r.min_range, *r.weapon);
                                !r.too_close
                                    && wall_ok
                                    && !(afloat && sim.out_of_depth(u, *pos, *class))
                            })
                        })
                        && sim.weapon_accepts(u, *target, false)
                })
                .min_by_key(|(target, (x, y), _)| {
                    let dx = i64::from(x.raw()) - i64::from(u.x.raw());
                    let dy = i64::from(y.raw()) - i64::from(u.y.raw());
                    (dx * dx + dy * dy, *target)
                });
            if let Some(&(_, (x, y), _)) = nearest {
                // Attack-move preserves self-defence along the route. An
                // idle unit near a building directly targets it to finish it.
                // A Dreadnought picks no targets on its way, and would sail
                // on until it is too close to fire.
                let close = sim.fleet.lobs(u.kind)
                    || (i64::from(x.raw()) - i64::from(u.x.raw()))
                        .abs()
                        .max((i64::from(y.raw()) - i64::from(u.y.raw())).abs())
                        <= 6 * 256;
                let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
                if close {
                    u.set_attack_target(nearest.map(|(id, ..)| *id));
                } else {
                    u.guard = Some((x, y));
                    u.target = Some((x, y));
                    u.path.clear();
                }
            }
        }
    }

    /// A miner with no order of its own. Taking fire alone does not count,
    /// because the miner has no fleeing order to protect in this engine.
    fn miner_is_idle(sim: &Sim, u: &Unit, owner: u8) -> bool {
        u.owner == owner
            && u.hp > 0
            && u.role == Role::Harvester
            && u.harvest == Harvest::Idle
            && u.target.is_none()
            && u.attack.is_none()
            && u.guard.is_none()
            && !u.walking_out()
            && u.rolling_out_of().is_none()
            && !u.disembarking()
            && !u.deploying()
            && u.stance.is_none()
            && u.enslaver.is_none()
            && !sim.repairing(u.id)
            && !sim.garrisons.orders.contains_key(&u.id)
    }

    /// Send each idle miner through the order a player gives. A miner with
    /// no live refinery stays put, even when a replacement is on offer.
    /// When the nearest ore cannot be reached, one outward search finds
    /// the nearest ore that can be, and the miner is ordered to that cell
    /// and keeps working it after each delivery. A full miner goes back
    /// whatever the ore looks like, and a partly loaded one with no ore
    /// it can reach goes home with its load.
    fn send_idle_miners(&self, sim: &mut Sim) {
        let has_refinery = sim
            .buildings
            .iter()
            .any(|b| b.owner == self.owner && b.role == Role::Refinery && b.hp > 0)
            || sim
                .units
                .iter()
                .any(|u| u.owner == self.owner && u.role == Role::Refinery && u.hp > 0);
        if !has_refinery || sim.terrain().is_none() {
            return;
        }
        let idle: Vec<usize> = (0..sim.units.len())
            .filter(|&i| Self::miner_is_idle(sim, &sim.units[i], self.owner))
            .collect();
        if idle.is_empty() {
            return;
        }
        if sim.uses_reachable_ore() {
            // The harvest loop itself finds ore that can be reached.
            for i in idle {
                sim.order_harvest(sim.units[i].id, None, PlayerSight::Current);
            }
            return;
        }
        let starts: Vec<(u16, u16)> = idle
            .iter()
            .map(|&i| crate::garrison::cell(&sim.units[i]))
            .collect();
        let nearest = sim.terrain().unwrap().nearest_resources(&starts);
        let routes = sim.routes();
        enum Order {
            /// The order a player gives with no cell in mind.
            Auto,
            /// A named patch, when the nearest ore cannot be reached.
            To((u16, u16)),
            /// Home with a part load and no ore in reach.
            Home,
        }
        let mut orders: Vec<(u32, Order)> = Vec::new();
        for (&i, ore) in idle.iter().zip(&nearest) {
            let u = &sim.units[i];
            let order = if u.bails >= sim.carry_limit(i) {
                Some(Order::Auto)
            } else {
                match *ore {
                    Some((x, y, _)) if routes.can_harvest_at(u, (x, y)) => Some(Order::Auto),
                    Some(_) => match routes.nearest_reachable_resource(u) {
                        Some(cell) => Some(Order::To(cell)),
                        None => (u.bails > 0).then_some(Order::Home),
                    },
                    None => (u.bails > 0).then_some(Order::Auto),
                }
            };
            if let Some(order) = order {
                orders.push((u.id, order));
            }
        }
        drop(routes);
        for (id, order) in orders {
            match order {
                Order::Auto => sim.order_harvest(id, None, PlayerSight::Current),
                Order::To(cell) => {
                    sim.order_harvest(id, Some(cell), PlayerSight::Current);
                    // Keep working the chosen patch after each delivery.
                    // Choosing again by nearest ore would name the patch
                    // that cannot be reached.
                    if let Some(u) = sim.units.iter_mut().find(|u| u.id == id) {
                        if u.harvest == Harvest::ToOre(cell.0, cell.1) {
                            u.resume_ore = Some(cell);
                        }
                    }
                }
                Order::Home => sim.order_return_to_refinery(id),
            }
        }
    }

    /// Commit at most one idle guard per decision. Only consider sites within
    /// the guard's own sight and leave scouts and attack teams on their orders.
    fn garrison_nearby(&self, sim: &mut Sim) {
        let Some(sight) = sim
            .exploration_sight()
            .filter(|_| !sim.garrison_types().is_empty())
        else {
            return;
        };
        for (index, u) in sim.units.iter().enumerate() {
            if u.owner != self.owner
                || u.target.is_some()
                || u.attack.is_some()
                || u.guard.is_some()
                || !sim.can_occupy(u)
                || self.attackers.contains(&u.id)
                || self.on_attack_team(u.id)
            {
                continue;
            }
            let Some(&radius) = sight.get(usize::from(u.kind)) else {
                continue;
            };
            let mut sites: Vec<_> = sim
                .buildings
                .iter()
                .filter_map(|b| {
                    sim.garrison_capacity(b)?;
                    let (x, y) = b.centre();
                    let dx = i64::from(x.to_int_floor() - u.x.to_int_floor());
                    let dy = i64::from(y.to_int_floor() - u.y.to_int_floor());
                    let d = dx * dx + dy * dy;
                    (d <= i64::from(radius).pow(2) && sim.sees_centre(b, self.owner))
                        .then_some((d, b))
                })
                .collect();
            sites.sort_unstable_by_key(|(d, b)| (*d, b.id));
            if let Some((host, path)) = sites
                .into_iter()
                .find_map(|(_, b)| sim.entry_path(u, b).map(|path| (b.id, path)))
            {
                sim.start_entry(index, host, path);
                return;
            }
        }
    }

    /// Combat units in the field and every unit on order.
    fn army(&self, sim: &Sim) -> usize {
        let field = (sim.units.iter())
            .filter(|u| u.owner == self.owner && u.role == Role::Combat)
            .count();
        let queued = (sim.production_of(self.owner).iter())
            .filter(|o| matches!(o.product, Product::Unit(_)))
            .count();
        field + queued
    }

    /// A computer with a plan leaves its defences to that.
    fn build(&mut self, sim: &mut Sim, plan: Option<&BasePlan>) {
        let skipped = |factory| plan.is_some() && factory == Factory::Defence;
        let has_yard = sim
            .production_host(self.owner, Role::ConstructionYard)
            .is_some();
        let mut stuck = self.stuck_builds.take();
        if let Some(sb) = stuck.as_deref_mut() {
            sb.sync(sim, self.owner, plan, has_yard);
        }
        // A blocked site on one page must not prevent placement from the other.
        for factory in [Factory::Building, Factory::Defence] {
            if skipped(factory) {
                continue;
            }
            let Some(order) = sim
                .production_of(self.owner)
                .iter()
                .find(|o| o.factory == factory && o.done())
                .copied()
            else {
                continue;
            };
            let Product::Building(spec) = order.product else {
                continue;
            };
            let planned = plan.is_some_and(|p| p.handles(sim, self.owner, factory, order.kind));
            if let Some(sb) = stuck.as_deref_mut().filter(|_| !planned) {
                if has_yard {
                    sb.place(sim, self.owner, factory, order.kind, &spec);
                }
            } else if let Some((x, y)) = stuck::find_site(sim, self.owner, &spec) {
                sim.place_produced(self.owner, order.kind, x, y);
            }
        }
        let saves = plan.is_some_and(|plan| plan.saves_for_plant(sim, self));
        for factory in Factory::ALL {
            if skipped(factory) || saves && !factory.uses_yard() {
                continue;
            }
            if sim
                .production_of(self.owner)
                .iter()
                .any(|o| o.factory == factory)
                || !sim
                    .buildings
                    .iter()
                    .any(|b| b.owner == self.owner && b.role == factory.role())
            {
                continue;
            }
            if let Some(build) = self.team_build(sim, factory) {
                // Hold this factory for the missing team member. A generic
                // vehicle would spend the queue before the retail prerequisites
                // allow the task-force kind.
                if self.allowed(sim, build) {
                    sim.queue_produce(
                        self.owner,
                        build.factory,
                        build.kind,
                        build.product,
                        build.cost,
                        build.ticks,
                    );
                }
                continue;
            }
            if !factory.uses_yard() && self.army(sim) >= MOST_ARMY {
                continue;
            }
            let choice = self.builds.iter().find(|b| {
                b.factory == factory
                    && self.allowed(sim, b)
                    && !plan.is_some_and(|plan| plan.takes(b))
                    && (!factory.uses_yard()
                        || (!sim
                            .buildings
                            .iter()
                            .any(|owned| owned.owner == self.owner && owned.kind == b.kind)
                            && stuck
                                .as_deref_mut()
                                .is_none_or(|sb| sb.can_order(sim, self.owner, b))))
            });
            if let Some(b) = choice {
                sim.queue_produce(self.owner, b.factory, b.kind, b.product, b.cost, b.ticks);
            }
        }
        self.stuck_builds = stuck;
    }

    /// Living units plus unit orders of this kind. Building orders do not count.
    fn stock(&self, sim: &Sim, kind: u16) -> usize {
        let living = sim
            .units
            .iter()
            .filter(|unit| unit.owner == self.owner && unit.hp > 0 && unit.kind == kind)
            .count();
        let queued = sim
            .production_of(self.owner)
            .iter()
            .filter(|order| order.kind == kind && matches!(order.product, Product::Unit(_)))
            .count();
        living.saturating_add(queued)
    }

    fn team_shortfall(&self, sim: &Sim) -> Option<u16> {
        self.attack_team
            .as_deref()
            .and_then(|team| team.recruitment_shortfall(|kind| self.stock(sim, kind)))
    }

    fn team_build(&self, sim: &Sim, factory: Factory) -> Option<&AiBuild> {
        let kind = self.team_shortfall(sim)?;
        self.builds
            .iter()
            .find(|build| build.factory == factory && build.kind == kind)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from(self.owner));
        h.write_u64(u64::from(self.opponent));
        h.write_u64(self.next_attack);
        h.write_u64(self.groups_sent);
        h.write_u64(u64::from(self.scout_sent));
        h.write_u64(self.attackers.len() as u64);
        for &id in &self.attackers {
            h.write_u64(u64::from(id));
        }
        if let Some(orders) = &self.opening {
            orders.hash(h);
        }
        h.write_u64(self.builds.len() as u64);
        for b in &self.builds {
            h.write_u64(b.factory as u64);
            h.write_u64(u64::from(b.kind));
            h.write_i64(b.cost);
            h.write_u64(u64::from(b.ticks));
            b.product.hash(h);
            h.write_u64(b.prerequisites.len() as u64);
            for group in &b.prerequisites {
                h.write_u64(group.len() as u64);
                for &kind in group {
                    h.write_u64(u64::from(kind));
                }
            }
            if !b.unit_prerequisites.is_empty() {
                // Extend the hash only when the rules enable unit alternatives.
                h.write_u64(u64::MAX);
                h.write_u64(b.unit_prerequisites.len() as u64);
                for (&index, kinds) in &b.unit_prerequisites {
                    h.write_u64(index as u64);
                    h.write_u64(kinds.len() as u64);
                    for &kind in kinds {
                        h.write_u64(u64::from(kind));
                    }
                }
            }
        }
        if let Some(team) = &self.attack_team {
            // Extend the hash only when a script is armed.
            h.write_u64(u64::MAX - 1);
            team.hash(h);
        }
        if let Some(plan) = &self.base_plan {
            plan.hash(h);
        }
        if self.idle_miners {
            h.write_u64(u64::from_be_bytes(*b"IDLEMINR"));
        }
        if let Some(stuck) = &self.stuck_builds {
            stuck.hash(h);
        }
    }
}

/// One task-force slot. `count` is how many living units of `kind` the
/// team needs. It is a quota, never an allocation size.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct TeamMember {
    kind: u16,
    count: u16,
}

/// One `action,argument` line from a retail script. The numbers stay
/// verbatim. Only the actions documented in `docs/formats/ai.md` issue orders.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct TeamScriptStep {
    action: i64,
    argument: i64,
}

/// A formed retail team and the script it is executing.
///
/// Allied Bombard uses actions 54 (regroup at the friendly yard), 53
/// (gather `AISafeDistance` cells from the enemy base), 0 (attack a
/// quarry), and 49,0 (record success). Other action numbers hold the team
/// on that line. A parsed trigger weight moves when the life dissolves.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AttackTeam {
    members: Vec<TeamMember>,
    max: u64,
    steps: Vec<TeamScriptStep>,
    defense_kinds: Vec<u16>,
    gather_cells: i32,
    formed: u64,
    ids: Vec<u32>,
    posts: Vec<(u16, u16)>,
    step: u32,
    success: bool,
    /// Retail trigger weight. Omitted from saves that never armed one,
    /// so an unarmed opponent keeps its previous bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weight: Option<TriggerWeight>,
    /// This life already scored a dissolution.
    #[serde(default, skip_serializing_if = "is_false")]
    weight_settled: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Current weight of one AI trigger, plus the deltas from `[General]`.
/// Counts include every dissolution already scored.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct TriggerWeight {
    current: Decimal,
    minimum: Decimal,
    maximum: Decimal,
    success_delta: i64,
    failure_delta: i64,
    track_record: Decimal,
    successes: u64,
    dissolutions: u64,
}

impl TriggerWeight {
    /// Score one dissolution. Success means this life ran action 49,0.
    /// The ratio is truncated to six decimal places, then clamped.
    fn settle(&mut self, succeeded: bool) {
        if self.minimum > self.maximum {
            return;
        }
        self.dissolutions = self.dissolutions.saturating_add(1);
        if succeeded {
            self.successes = self.successes.saturating_add(1);
        }
        let Some(ratio) = Decimal::trunc_ratio(self.successes, self.dissolutions) else {
            return;
        };
        let offset = ratio.saturating_sub(Decimal::HALF);
        let scaled = if succeeded {
            offset
        } else {
            offset.saturating_mul(self.track_record)
        };
        let param = count_as_decimal(self.successes).saturating_mul(scaled);
        let historical = if succeeded {
            param.max(Decimal::ZERO)
        } else {
            param.min(Decimal::ZERO)
        };
        let delta = Decimal::from_int(if succeeded {
            self.success_delta
        } else {
            self.failure_delta
        });
        let possible = self
            .current
            .saturating_add(historical)
            .saturating_add(delta);
        self.current = possible.clamp(self.minimum, self.maximum);
    }
}

fn count_as_decimal(count: u64) -> Decimal {
    match i64::try_from(count) {
        Ok(value) => Decimal::from_int(value),
        Err(_) => Decimal::from_int(i64::MAX),
    }
}

impl AttackTeam {
    /// Build an idle team. Member counts above the retail slot maximum,
    /// and scripts longer than a retail section, are rejected.
    pub fn try_new(
        members: &[(u16, u16)],
        max: u64,
        steps: &[(i64, i64)],
        defense_kinds: &[u16],
        gather_cells: i32,
    ) -> Result<Self, &'static str> {
        if !(1..=8).contains(&max) || members.is_empty() || members.len() > 5 {
            return Err("attack team size is outside the retail bounds");
        }
        if steps.is_empty() || steps.len() > 32 || defense_kinds.len() > 32 {
            return Err("attack team script is outside the retail bounds");
        }
        if !(1..=64).contains(&gather_cells) {
            return Err("attack team gather distance is outside the supported range");
        }
        let mut total = 0u32;
        for (_, count) in members {
            if !(1..=20).contains(count) {
                return Err("attack team member count is outside the retail slot");
            }
            total += u32::from(*count);
        }
        if total > 20 {
            return Err("attack team member count is outside the retail slot");
        }
        Ok(Self {
            members: members
                .iter()
                .map(|(kind, count)| TeamMember {
                    kind: *kind,
                    count: *count,
                })
                .collect(),
            max,
            steps: steps
                .iter()
                .map(|(action, argument)| TeamScriptStep {
                    action: *action,
                    argument: *argument,
                })
                .collect(),
            defense_kinds: defense_kinds.to_vec(),
            gather_cells,
            formed: 0,
            ids: Vec::new(),
            posts: Vec::new(),
            step: 0,
            success: false,
            weight: None,
            weight_settled: false,
        })
    }

    pub fn step_index(&self) -> u32 {
        self.step
    }

    pub fn succeeded(&self) -> bool {
        self.success
    }

    /// Arm the retail weight bounds. Inverted bounds are rejected.
    /// The current weight starts inside the minimum and maximum.
    pub fn set_trigger_weight(
        &mut self,
        starting: Decimal,
        minimum: Decimal,
        maximum: Decimal,
        success_delta: i64,
        failure_delta: i64,
        track_record: Decimal,
    ) -> Result<(), &'static str> {
        if minimum > maximum {
            return Err("attack team weight bounds are inverted");
        }
        self.weight = Some(TriggerWeight {
            current: starting.clamp(minimum, maximum),
            minimum,
            maximum,
            success_delta,
            failure_delta,
            track_record,
            successes: 0,
            dissolutions: 0,
        });
        self.weight_settled = false;
        Ok(())
    }

    /// Current weight, successes, and dissolutions. `None` when no weight is armed.
    pub fn trigger_weight(&self) -> Option<(Decimal, u64, u64)> {
        self.weight
            .as_ref()
            .map(|weight| (weight.current, weight.successes, weight.dissolutions))
    }

    pub fn member_ids(&self) -> &[u32] {
        &self.ids
    }

    /// Kind indexes of the task force, in slot order.
    pub fn member_kinds(&self) -> impl Iterator<Item = u16> + '_ {
        self.members.iter().map(|member| member.kind)
    }

    /// The first slot that is still short of living and queued units.
    /// A team that is already in the field, or that has formed `max` times,
    /// does not ask for more.
    fn recruitment_shortfall(&self, stock: impl Fn(u16) -> usize) -> Option<u16> {
        if self.formed >= self.max || !self.ids.is_empty() {
            return None;
        }
        self.members.iter().find_map(|member| {
            (stock(member.kind) < usize::from(member.count)).then_some(member.kind)
        })
    }

    fn validate(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::require;
        require(
            (1..=8).contains(&self.max) && self.formed <= self.max,
            "invalid attack team size",
        )?;
        require(
            !self.members.is_empty() && self.members.len() <= 5,
            "invalid attack team members",
        )?;
        require(
            self.members
                .iter()
                .all(|member| (1..=20).contains(&member.count)),
            "invalid attack team member count",
        )?;
        let total: u32 = self
            .members
            .iter()
            .map(|member| u32::from(member.count))
            .sum();
        require(total <= 20, "invalid attack team member count")?;
        require(
            !self.steps.is_empty()
                && self.steps.len() <= 32
                && self.step <= self.steps.len() as u32,
            "invalid attack team script",
        )?;
        require(
            (1..=64).contains(&self.gather_cells),
            "invalid attack team gather distance",
        )?;
        require(
            self.defense_kinds.len() <= 32,
            "invalid attack team defenses",
        )?;
        require(
            self.ids.len() <= 20 && (self.posts.is_empty() || self.posts.len() == self.ids.len()),
            "invalid attack team roster",
        )?;
        let mut seen = self.ids.clone();
        seen.sort_unstable();
        seen.dedup();
        require(seen.len() == self.ids.len(), "invalid attack team roster")?;
        if let Some(weight) = &self.weight {
            require(
                weight.minimum <= weight.maximum
                    && weight.current >= weight.minimum
                    && weight.current <= weight.maximum
                    && weight.successes <= weight.dissolutions,
                "invalid attack team weight",
            )?;
        }
        Ok(())
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.members.len() as u64);
        for member in &self.members {
            h.write_u64(u64::from(member.kind));
            h.write_u64(u64::from(member.count));
        }
        h.write_u64(self.max);
        h.write_u64(self.steps.len() as u64);
        for step in &self.steps {
            h.write_i64(step.action);
            h.write_i64(step.argument);
        }
        h.write_u64(self.defense_kinds.len() as u64);
        for kind in &self.defense_kinds {
            h.write_u64(u64::from(*kind));
        }
        h.write_i64(i64::from(self.gather_cells));
        h.write_u64(self.formed);
        h.write_u64(self.ids.len() as u64);
        for id in &self.ids {
            h.write_u64(u64::from(*id));
        }
        h.write_u64(self.posts.len() as u64);
        for (x, y) in &self.posts {
            h.write_u64(u64::from(*x));
            h.write_u64(u64::from(*y));
        }
        h.write_u64(u64::from(self.step));
        h.write_u64(u64::from(self.success));
        if let Some(weight) = &self.weight {
            h.write_u64(u64::MAX - 2);
            h.write_i64(weight.current.units());
            h.write_i64(weight.minimum.units());
            h.write_i64(weight.maximum.units());
            h.write_i64(weight.success_delta);
            h.write_i64(weight.failure_delta);
            h.write_i64(weight.track_record.units());
            h.write_u64(weight.successes);
            h.write_u64(weight.dissolutions);
            h.write_u64(u64::from(self.weight_settled));
        }
    }

    fn advance(&mut self, sim: &mut Sim, owner: u8, opponent: u8, other_rival: Option<u8>) {
        if self.ids.is_empty() {
            if self.formed > 0 {
                self.settle_weight(true);
            }
            if self.formed >= self.max {
                return;
            }
            let Some(ids) = recruit(sim, owner, &self.members) else {
                return;
            };
            if self.formed > 0 {
                self.step = 0;
                self.success = false;
                self.weight_settled = false;
                self.posts.clear();
            }
            self.ids = ids;
            self.formed += 1;
            self.posts.clear();
        } else if self.step >= self.steps.len() as u32 {
            self.settle_weight(false);
            return;
        }
        let roster = self.ids.len();
        self.retain_living(sim);
        if self.ids.is_empty() {
            if roster > 0 {
                self.settle_weight(true);
            }
            return;
        }
        let is_rival = |unit_owner: u8| unit_owner == opponent || other_rival == Some(unit_owner);
        for _ in 0..self.steps.len() {
            if self.step >= self.steps.len() as u32 {
                break;
            }
            let action = self.steps[self.step as usize].action;
            let argument = self.steps[self.step as usize].argument;
            let done = match action {
                49 if argument == 0 => {
                    self.success = true;
                    true
                }
                54 => regroup(sim, &self.ids, &mut self.posts, owner),
                53 => gather(sim, &self.ids, &mut self.posts, self.gather_cells, is_rival),
                0 => attack_quarry(sim, &self.ids, argument, &self.defense_kinds, is_rival),
                _ => false,
            };
            if !done {
                break;
            }
            self.step += 1;
            self.posts.clear();
        }
        if self.step >= self.steps.len() as u32 {
            self.settle_weight(false);
        }
    }

    /// Score the trigger weight once per life. Death before the script
    /// ends still counts as success when action 49,0 already ran.
    fn settle_weight(&mut self, died: bool) {
        if self.weight_settled {
            return;
        }
        let script_done = self.step >= self.steps.len() as u32;
        if !script_done && !died {
            return;
        }
        if let Some(weight) = &mut self.weight {
            weight.settle(self.success);
        }
        self.weight_settled = true;
    }

    fn retain_living(&mut self, sim: &Sim) {
        self.keep(|id| sim.units.iter().any(|unit| unit.id == id && unit.hp > 0));
    }

    fn keep(&mut self, stays: impl Fn(u32) -> bool) {
        let before = self.ids.len();
        self.ids.retain(|&id| stays(id));
        if self.ids.len() != before {
            self.posts.clear();
        }
    }
}

fn recruit(sim: &Sim, owner: u8, slots: &[TeamMember]) -> Option<Vec<u32>> {
    let mut pool: Vec<(u32, u16)> = sim
        .units
        .iter()
        .filter(|unit| {
            unit.owner == owner && unit.hp > 0 && !sim.garrisons.orders.contains_key(&unit.id)
        })
        .map(|unit| (unit.id, unit.kind))
        .collect();
    pool.sort_by_key(|unit| unit.0);
    let mut chosen = Vec::new();
    for slot in slots {
        let mut found = 0u16;
        for (id, kind) in &pool {
            if *kind != slot.kind || chosen.contains(id) {
                continue;
            }
            chosen.push(*id);
            found += 1;
            if found == slot.count {
                break;
            }
        }
        if found != slot.count {
            return None;
        }
    }
    Some(chosen)
}

fn friendly_anchor(sim: &Sim, owner: u8) -> Option<(u16, u16)> {
    let mut yard: Option<(u32, u16, u16)> = None;
    let mut any: Option<(u32, u16, u16)> = None;
    for building in sim
        .buildings
        .iter()
        .filter(|building| building.owner == owner && building.hp > 0)
    {
        let cell = (building.id, building.cell.0, building.cell.1);
        if building.role == Role::ConstructionYard && yard.is_none_or(|kept| building.id < kept.0) {
            yard = Some(cell);
        }
        if any.is_none_or(|kept| building.id < kept.0) {
            any = Some(cell);
        }
    }
    yard.or(any).map(|(_, x, y)| (x, y))
}

fn enemy_anchor(sim: &Sim, is_rival: impl Fn(u8) -> bool) -> Option<(u16, u16)> {
    sim.buildings
        .iter()
        .filter(|building| building.hp > 0 && is_rival(building.owner))
        .min_by_key(|building| building.id)
        .map(|building| building.cell)
}

fn members_can_stand(sim: &Sim, ids: &[u32], x: u16, y: u16) -> bool {
    let Some(grid) = sim.terrain() else {
        return false;
    };
    ids.iter().all(|id| {
        sim.units
            .iter()
            .find(|unit| unit.id == *id)
            .is_some_and(|unit| grid.passable(sim.mover(unit), x, y))
    })
}

fn held_by_other(sim: &Sim, x: u16, y: u16, ids: &[u32]) -> bool {
    sim.units.iter().any(|unit| {
        unit.hp > 0
            && unit.loco != crate::terrain::Loco::Fly
            && !ids.contains(&unit.id)
            && unit.held_cell() == (i32::from(x), i32::from(y))
    })
}

fn seat(
    sim: &Sim,
    anchor: (u16, u16),
    ids: &[u32],
    start: i32,
    end: i32,
) -> Option<Vec<(u16, u16)>> {
    if ids.is_empty() || start > end {
        return None;
    }
    let mut posts = Vec::new();
    let (ax, ay) = (i32::from(anchor.0), i32::from(anchor.1));
    for radius in start..=end {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dy.abs()) != radius {
                    continue;
                }
                let (Some(x), Some(y)) = (ax.checked_add(dx), ay.checked_add(dy)) else {
                    continue;
                };
                let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                    continue;
                };
                if posts.contains(&(x, y))
                    || held_by_other(sim, x, y, ids)
                    || !members_can_stand(sim, ids, x, y)
                {
                    continue;
                }
                posts.push((x, y));
                if posts.len() == ids.len() {
                    return Some(posts);
                }
            }
        }
    }
    None
}

fn cell_centre(cell: (u16, u16)) -> (crate::Fix, crate::Fix) {
    (
        crate::Fix::from_int(i32::from(cell.0)) + crate::Fix::from_raw(128),
        crate::Fix::from_int(i32::from(cell.1)) + crate::Fix::from_raw(128),
    )
}

fn on_post(unit: &crate::Unit, post: (u16, u16)) -> bool {
    let dist = (unit.x.to_int_floor() - i32::from(post.0))
        .abs()
        .max((unit.y.to_int_floor() - i32::from(post.1)).abs());
    dist == 0 || (dist <= 1 && unit.target.is_none() && unit.path.is_empty())
}

fn issue_posts(sim: &mut Sim, ids: &[u32], posts: &[(u16, u16)]) {
    for (id, post) in ids.iter().zip(posts.iter()) {
        let Some(index) = sim.units.iter().position(|unit| unit.id == *id) else {
            continue;
        };
        if on_post(&sim.units[index], *post) {
            continue;
        }
        let centre = cell_centre(*post);
        let unit = &mut sim.units[index];
        if unit.target == Some(centre) && unit.attack.is_none() && unit.guard.is_none() {
            continue;
        }
        unit.set_attack_target(None);
        unit.guard = None;
        unit.target = Some(centre);
        unit.path.clear();
    }
}

fn regroup(sim: &mut Sim, ids: &[u32], posts: &mut Vec<(u16, u16)>, owner: u8) -> bool {
    if posts.len() != ids.len() {
        let Some(anchor) = friendly_anchor(sim, owner) else {
            return false;
        };
        let Some(found) = seat(sim, anchor, ids, 1, 8) else {
            return false;
        };
        *posts = found;
    }
    issue_posts(sim, ids, posts);
    ids.iter().zip(posts.iter()).all(|(id, post)| {
        sim.units
            .iter()
            .any(|unit| unit.id == *id && on_post(unit, *post))
    })
}

fn gather(
    sim: &mut Sim,
    ids: &[u32],
    posts: &mut Vec<(u16, u16)>,
    gather_cells: i32,
    is_rival: impl Fn(u8) -> bool,
) -> bool {
    let Some(anchor) = enemy_anchor(sim, &is_rival) else {
        return false;
    };
    if posts.len() != ids.len() {
        let Some(found) = seat(
            sim,
            anchor,
            ids,
            gather_cells,
            gather_cells.saturating_add(4),
        ) else {
            return false;
        };
        *posts = found;
    }
    issue_posts(sim, ids, posts);
    ids.iter().all(|id| {
        sim.units.iter().any(|unit| {
            unit.id == *id
                && (unit.x.to_int_floor() - i32::from(anchor.0))
                    .abs()
                    .max((unit.y.to_int_floor() - i32::from(anchor.1)).abs())
                    <= gather_cells
        })
    })
}

pub(crate) fn attack_quarry(
    sim: &mut Sim,
    ids: &[u32],
    argument: i64,
    defense_kinds: &[u16],
    is_rival: impl Fn(u8) -> bool,
) -> bool {
    if argument == 0 {
        for id in ids {
            if let Some(unit) = sim.units.iter_mut().find(|unit| unit.id == *id) {
                unit.set_attack_target(None);
            }
        }
        return true;
    }
    if !matches!(argument, 1 | 2 | 7) {
        return false;
    }
    let Some(origin) = ids.first().and_then(|id| {
        sim.units
            .iter()
            .find(|unit| unit.id == *id)
            .map(|unit| (unit.x.to_int_floor(), unit.y.to_int_floor()))
    }) else {
        return false;
    };
    let mut engaged = false;
    for id in ids {
        let Ok(index) = sim.units.binary_search_by_key(id, |u| u.id) else {
            continue;
        };
        // Keep the team's common origin and tie break. Different weapons
        // may need different targets within the same objective.
        let shooter = &sim.units[index];
        // A gun that is turning gets to fire before it hears of another one,
        // if this step could have chosen its target.
        if let Some(kept) = sim.kept_target(shooter) {
            if !sim.hidden_from(shooter.owner, shooter.kind, kept)
                && quarry(sim, argument, defense_kinds, &is_rival).any(|q| q.id == kept)
            {
                engaged = true;
                continue;
            }
        }
        let turns = sim.vehicle_gun_step(shooter).is_some();
        let armament = (sim
            .tables_for(shooter)
            .target_rules
            .get(shooter.kind)
            .is_some()
            || !sim.naval.empty()
            || sim.walls_stop_shots())
        .then(|| sim.armament(shooter))
        .flatten();
        let reach = armament
            .as_ref()
            .map(|(mode, w)| sim.targeting(shooter, *mode, w));
        let Some(target) = nearest_quarry(sim, origin, argument, defense_kinds, &is_rival, |q| {
            reach.is_none_or(|check| {
                check(q.aim, q.class).is_some_and(|r| {
                    !r.too_close
                        && (!sim.wall_blocks_aim(shooter, q.aim, q.class.air, *r.weapon)
                            || sim.has_firing_stand(shooter, q.aim, r.min_range, *r.weapon))
                })
            }) && sim.weapon_accepts(shooter, q.id, false)
        }) else {
            continue;
        };
        engaged = true;
        let unit = &mut sim.units[index];
        // A vehicle that has just changed sides can find itself here.
        unit.kept = turns.then_some(target).filter(|&t| t != unit.id);
        if unit.attack == Some(target) && !unit.stationary_attack {
            continue;
        }
        unit.burst = None;
        unit.set_attack_target(Some(target));
        unit.guard = None;
        unit.target = None;
        unit.path.clear();
    }
    !engaged
}

/// Something a step can send its team against.
struct Quarry {
    id: u32,
    cell: (i32, i32),
    aim: (crate::Fix, crate::Fix),
    class: crate::naval::TargetClass,
}

fn quarry<'a>(
    sim: &'a Sim,
    argument: i64,
    defense_kinds: &'a [u16],
    is_rival: &'a impl Fn(u8) -> bool,
) -> impl Iterator<Item = Quarry> + 'a {
    let buildings = (sim.buildings.iter())
        .filter(move |b| b.hp > 0 && is_rival(b.owner))
        .filter(move |b| match argument {
            1 | 2 => true,
            7 => defense_kinds.contains(&b.kind),
            _ => false,
        })
        .map(|b| Quarry {
            id: b.id,
            cell: (i32::from(b.cell.0), i32::from(b.cell.1)),
            aim: b.centre(),
            class: sim.target_class_building(b),
        });
    let units = (sim.units.iter())
        .filter(move |u| argument == 1 && u.hp > 0 && is_rival(u.owner))
        .map(|u| Quarry {
            id: u.id,
            cell: (u.x.to_int_floor(), u.y.to_int_floor()),
            aim: (u.x, u.y),
            class: sim.target_class_unit(u),
        });
    buildings.chain(units)
}

fn nearest_quarry(
    sim: &Sim,
    origin: (i32, i32),
    argument: i64,
    defense_kinds: &[u16],
    is_rival: impl Fn(u8) -> bool,
    accepts: impl Fn(&Quarry) -> bool,
) -> Option<u32> {
    let mut best: Option<(i32, u32)> = None;
    for q in quarry(sim, argument, defense_kinds, &is_rival) {
        let dist = (origin.0 - q.cell.0).abs().max((origin.1 - q.cell.1).abs());
        if best.is_none_or(|kept| (dist, q.id) < kept) && accepts(&q) {
            best = Some((dist, q.id));
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        terrain::Loco, BuildingSpec, Command, Fix, TerrainGrid, UnitSpec, WeaponSpec,
        OWNER_ENEMY as E, OWNER_PLAYER as P,
    };

    #[test]
    fn a_mixed_attack_team_chooses_an_eligible_target_for_each_member() {
        use crate::{Command, WeaponSpec};
        use yr_formats::IniFile;
        let rules = yr_rules::Rules::load(
            &IniFile::parse(
                "[VehicleTypes]\n0=Guard\n1=Gun\n\
        [Guard]\nPrimary=Sky\n[Gun]\nPrimary=Land\n\
        [Sky]\nRange=2\nDamage=1\nROF=10\nWarhead=Hit\nProjectile=Seeker\n\
        [Land]\nRange=2\nDamage=1\nROF=10\nWarhead=Hit\nProjectile=Slug\n\
        [Hit]\n[Seeker]\nAA=yes\nAG=no\n[Slug]\nAA=no\nAG=yes",
            ),
            &IniFile::default(),
        );
        let mut sim = Sim::new(2);
        sim.configure_target_rules(&["Guard".into(), "Gun".into()], &rules);
        for (kind, x, loco, weapon) in [
            (0, 0, Loco::Track, Some("Sky")),
            (1, 1, Loco::Track, Some("Land")),
            (1, 4, Loco::Foot, None),
            (1, 6, Loco::Fly, None),
        ] {
            let id = sim.next_id_peek();
            sim.step(&[
                Command::Spawn {
                    kind,
                    x: Fix::from_int(x),
                    y: Fix::ONE,
                    loco,
                    speed: Fix::ZERO,
                    hp: 100,
                    armor: 0,
                    weapon: weapon.and_then(|w| WeaponSpec::trigger(&rules, w)),
                },
                Command::AssignOwner {
                    id,
                    owner: if id <= 2 { E } else { P },
                },
            ]);
        }
        assert!(!attack_quarry(&mut sim, &[1, 2], 1, &[], |owner| owner == P));
        assert_eq!(sim.units[0].attack, Some(4));
        assert_eq!(sim.units[1].attack, Some(3));
        for unit in &mut sim.units {
            unit.attack = None;
        }
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        sim.tick = 30;
        ai.step(&mut sim, None);
        assert_eq!(sim.units[0].attack, Some(4));
        assert_eq!(sim.units[1].attack, Some(3));
    }

    fn soldier(loco: Loco) -> UnitSpec {
        UnitSpec {
            loco,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: Some(WeaponSpec {
                source: None,
                damage: 10,
                rof_ticks: 10,
                range: Fix::from_int(3),
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
            }),
            role: Role::Combat,
        }
    }

    fn structure(role: Role, power: i64) -> Product {
        Product::Building(BuildingSpec {
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power,
            role,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        })
    }

    #[test]
    fn mobile_opening_deploys_only_the_computers_vehicle_once_after_restore() {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        let player = sim.spawn_owned(4, &soldier(Loco::Track), (4, 4), P);
        let enemy = sim.spawn_owned(4, &soldier(Loco::Track), (12, 12), E);
        let Product::Building(yard) = structure(Role::ConstructionYard, 0) else {
            unreachable!()
        };
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        sim.set_ai(Some(ai.clone()));
        let without_order = sim.state_hash();
        ai.set_opening_yard(4, 5, yard);
        sim.set_ai(Some(ai));
        assert_ne!(sim.state_hash(), without_order);
        assert!(!sim.can_deploy(enemy, 4, &yard));
        let mut resumed = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        for s in [&mut sim, &mut resumed] {
            s.step(&[Command::Deploy {
                id: enemy,
                vehicle_kind: 4,
                building_kind: 99,
                building: yard,
            }]);
            assert_eq!(s.units().len(), 1);
            assert_eq!(s.units()[0].id, player);
            assert_eq!(s.buildings().len(), 1);
            let b = &s.buildings()[0];
            assert_eq!((b.owner, b.kind, b.cell), (E, 5, (12, 12)));
            s.spawn_owned(4, &soldier(Loco::Track), (16, 16), E);
            s.step(&[]);
            assert_eq!(s.buildings().len(), 1);
        }
        assert_eq!(sim.save_bytes().unwrap(), resumed.save_bytes().unwrap());
    }

    #[test]
    fn slow_yard_turn_keeps_escorts_home_until_placement() {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        sim.spawn_owned(4, &soldier(Loco::Track), (4, 4), P);
        let vehicle = sim.spawn_owned(4, &soldier(Loco::Track), (12, 12), E);
        sim.spawn_owned(1, &soldier(Loco::Foot), (16, 16), E);
        sim.set_field_timing(vec![0, 0, 0, 0, 3, 0]);
        sim.enable_yard_turns([vehicle]);
        let Product::Building(yard) = structure(Role::ConstructionYard, 0) else {
            unreachable!()
        };
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        ai.set_opening_yard(4, 5, yard);
        sim.set_ai(Some(ai));
        for _ in 0..42 {
            sim.step(&[]);
            assert!(sim.buildings().is_empty());
            assert_eq!(sim.ai().unwrap().groups_sent(), 0);
        }
        sim.step(&[]);
        assert_eq!(sim.buildings()[0].owner, E);
    }

    #[test]
    fn a_real_computer_harvester_prevents_duplicate_economy_lite_income() {
        let mut sim = scenario();
        sim.set_ai(None);
        let id = sim.next_id_peek();
        sim.step(&[
            Command::Spawn {
                kind: 90,
                x: Fix::from_int(40),
                y: Fix::from_int(8),
                loco: Loco::Track,
                speed: Fix::ZERO,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner { id, owner: E },
            Command::AssignRole {
                id,
                role: Role::Harvester,
            },
        ]);
        sim.tick = 150;
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        let credits = sim.credits_of(E);
        ai.step(&mut sim, None);
        assert_eq!(
            sim.credits_of(E),
            credits,
            "the real harvester supplies income"
        );
        let mut restored = Sim::from_save_bytes(&sim.save_bytes().unwrap()).unwrap();
        restored.tick = 300;
        ai.step(&mut restored, None);
        assert_eq!(
            restored.credits_of(E),
            credits,
            "the income condition survives save/load"
        );
        restored
            .units
            .iter_mut()
            .find(|u| u.id == id)
            .unwrap()
            .owner = P;
        restored.tick = 450;
        ai.step(&mut restored, None);
        assert_eq!(
            restored.credits_of(E),
            credits + 150,
            "another owner's harvester cannot suppress this owner's fallback"
        );
        sim.units.retain(|u| u.id != id);
        sim.tick = 300;
        ai.step(&mut sim, None);
        assert_eq!(
            sim.credits_of(E),
            credits + 150,
            "legacy economy-lite remains available without a harvester"
        );
    }

    #[test]
    fn fallback_income_credits_respect_save_limit() {
        let limit = crate::save::MAX_STAT;
        for (starting, expected) in [(1_000, 1_150), (limit - 50, limit)] {
            let mut sim = scenario();
            sim.set_ai(Some(SkirmishAi::new(E, P, Vec::new())));
            sim.set_credits_of(E, starting);
            sim.tick = 150;
            sim.step(&[]);
            let saved = sim.save_bytes();
            println!(
                "Computer income on tick 150: {} credits, {}",
                sim.credits_of(E),
                saved
                    .as_ref()
                    .map_or_else(ToString::to_string, |_| "saved".into()),
            );
            assert_eq!(sim.credits_of(E), expected);
            assert_eq!(sim.credits_of(P), 1_000);
            let bytes = saved.unwrap();
            let mut restored = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(bytes, restored.save_bytes().unwrap());
            while sim.tick() <= 300 {
                sim.step(&[]);
                restored.step(&[]);
            }
            assert_eq!(sim.credits_of(E), (expected + 150).min(limit));
            assert_eq!(sim.state_hash(), restored.state_hash());
            assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
        }
    }

    fn scenario() -> Sim {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 64, 16));
        sim.set_credits(1000);
        sim.set_credits_of(E, 1000);
        for (kind, role, x, y, power) in [
            (10, Role::WarFactory, 50, 2, -25),
            (11, Role::Barracks, 50, 5, -10),
            (12, Role::Combat, 47, 5, 200),
            (13, Role::Refinery, 47, 8, -50),
            (14, Role::ConstructionYard, 47, 2, 0),
        ] {
            sim.step(&[Command::PlaceBuilding {
                kind,
                x,
                y,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power,
                owner: E,
                role,
            }]);
        }
        sim.step(&[Command::PlaceBuilding {
            kind: 14,
            x: 2,
            y: 2,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner: P,
            role: Role::ConstructionYard,
        }]);
        let mut builds = vec![
            AiBuild {
                factory: Factory::Vehicle,
                kind: 0,
                product: Product::Unit(soldier(Loco::Track)),
                cost: 100,
                ticks: 60,
                prerequisites: vec![vec![10]],
                unit_prerequisites: BTreeMap::new(),
            },
            AiBuild {
                factory: Factory::Infantry,
                kind: 1,
                product: Product::Unit(soldier(Loco::Foot)),
                cost: 50,
                ticks: 30,
                prerequisites: vec![vec![11]],
                unit_prerequisites: BTreeMap::new(),
            },
        ];
        for (kind, role, power) in [
            (12, Role::Combat, 200),
            (13, Role::Refinery, -50),
            (10, Role::WarFactory, -25),
            (11, Role::Barracks, -10),
        ] {
            builds.push(AiBuild {
                factory: Factory::Building,
                kind,
                product: structure(role, power),
                cost: 200,
                ticks: 60,
                prerequisites: vec![vec![14]],
                unit_prerequisites: BTreeMap::new(),
            });
        }
        sim.set_ai(Some(SkirmishAi::new(E, P, builds)));
        sim
    }

    #[test]
    fn production_pays_own_account_and_missing_factory_stalls() {
        let mut sim = scenario();
        while sim.tick() < 100 {
            sim.step(&[]);
        }
        assert!(sim.units.iter().any(|u| u.owner == E && u.kind == 0));
        assert!(sim.units.iter().any(|u| u.owner == E && u.kind == 1));
        assert_eq!(sim.credits(), 1000);
        assert!(sim.credits_of(E) < 1000);
        let factory = sim
            .buildings
            .iter()
            .find(|b| b.owner == E && b.kind == 10)
            .unwrap()
            .id;
        sim.step(&[Command::Destroy { id: factory }]);
        let progress = sim
            .production_of(E)
            .iter()
            .find(|o| o.factory == Factory::Vehicle)
            .unwrap()
            .progress;
        for _ in 0..20 {
            sim.step(&[]);
        }
        assert_eq!(
            sim.production_of(E)
                .iter()
                .find(|o| o.factory == Factory::Vehicle)
                .unwrap()
                .progress,
            progress
        );
    }

    #[test]
    fn yard_queues_place_a_ready_defence_while_a_structure_builds() {
        let mut sim = scenario();
        let mut ai = sim.ai().unwrap().clone();
        let mut extra = ai
            .builds
            .iter()
            .find(|b| b.factory == Factory::Building)
            .unwrap()
            .clone();
        extra.kind = 29;
        extra.factory = Factory::Defence;
        extra.ticks = 2;
        ai.builds.push(extra);
        sim.set_ai(None);
        let id = sim.buildings.iter().find(|b| b.kind == 10).unwrap().id;
        sim.step(&[Command::Destroy { id }]);
        ai.build(&mut sim, None);
        for _ in 0..2 {
            sim.step(&[]);
        }
        assert!(sim
            .production_of(E)
            .iter()
            .any(|o| o.factory == Factory::Defence && o.done()));
        ai.build(&mut sim, None);
        assert!(sim.buildings.iter().any(|b| b.owner == E && b.kind == 29));
        assert!(sim
            .production_of(E)
            .iter()
            .any(|o| o.factory == Factory::Building && !o.done()));
    }

    #[test]
    fn rebuild_uses_paid_structure_and_normal_placement() {
        let mut sim = scenario();
        let id = sim.buildings.iter().find(|b| b.kind == 10).unwrap().id;
        sim.step(&[Command::Destroy { id }]);
        assert!(!sim.buildings.iter().any(|b| b.kind == 10));
        while sim.tick() < 300 {
            sim.step(&[]);
        }
        let rebuilt = sim
            .buildings
            .iter()
            .find(|b| b.owner == E && b.kind == 10)
            .expect("rebuilt factory");
        assert_ne!(rebuilt.id, id);
        assert!(
            sim.units.iter().any(|u| u.owner == E && u.kind == 0),
            "rebuilt factory rolls out tanks"
        );
        assert_eq!(sim.credits(), 1000);
        assert!(sim.credits_of(E) < 1000 + 150 - 200, "replacement paid for");
    }

    #[test]
    fn no_credits_stalls_and_refinery_loss_stops_income() {
        let mut sim = scenario();
        // No yard prevents rebuilding the destroyed refinery.
        let kills: Vec<_> = sim
            .buildings
            .iter()
            .filter(|b| b.owner == E && matches!(b.role, Role::Refinery | Role::ConstructionYard))
            .map(|b| Command::Destroy { id: b.id })
            .collect();
        sim.step(&kills);
        sim.set_credits_of(E, 0);
        while sim.tick() < 600 {
            sim.step(&[]);
        }
        assert!(sim.units.is_empty(), "no free reinforcements");
        assert_eq!(sim.credits_of(E), 0);
        assert_eq!(sim.credits(), 1000);
    }

    #[test]
    fn independent_clones_match_through_scout_and_group_decisions() {
        let mut sim = scenario();
        let mut twin = sim.clone();
        for _ in 0..1600 {
            sim.step(&[]);
            twin.step(&[]);
            assert_eq!(sim.state_hash(), twin.state_hash());
        }
        assert!(sim.ai().unwrap().scout_sent());
        assert!(sim.ai().unwrap().groups_sent() > 0);
        let original = sim.state_hash();
        let Some(ComputerPlayers::Single(ai)) = &mut sim.ai else {
            panic!("expected a single opponent");
        };
        ai.next_attack += 1;
        assert_ne!(original, sim.state_hash(), "AI deadlines are authoritative");
    }

    #[test]
    fn free_for_all_produces_independently_and_keeps_fighting_after_elimination() {
        const SECOND: u8 = 3;
        let mut sim = Sim::new(13);
        sim.set_terrain(TerrainGrid::new(0, 0, 32, 16));
        let mut building_ids = Vec::new();
        for (owner, x, y, role) in [
            (P, 5, 4, Role::ConstructionYard),
            (E, 12, 4, Role::WarFactory),
            (SECOND, 25, 4, Role::WarFactory),
            (OWNER_NEUTRAL, 16, 8, Role::Combat),
        ] {
            building_ids.push(sim.next_id_peek());
            sim.step(&[Command::PlaceBuilding {
                kind: u16::from(owner),
                x,
                y,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power: 100,
                owner,
                role,
            }]);
        }
        let [human_yard, first_factory, _, _] = building_ids.try_into().unwrap();
        let vehicle = UnitSpec {
            weapon: None,
            ..soldier(Loco::Track)
        };
        let computer = |owner, kind| {
            SkirmishAi::new(
                owner,
                P,
                vec![AiBuild {
                    factory: Factory::Vehicle,
                    kind,
                    product: Product::Unit(vehicle),
                    cost: 100,
                    ticks: 4,
                    prerequisites: vec![vec![u16::from(owner)]],
                    unit_prerequisites: BTreeMap::from([(0, vec![90])]),
                }],
            )
        };
        sim.set_credits_of(P, 999);
        sim.set_credits_of(E, 225);
        sim.set_credits_of(SECOND, 150);
        let mut legacy = sim.clone();
        legacy.set_ai(Some(computer(E, 10)));
        sim.set_free_for_all_ai([computer(SECOND, 11), computer(E, 10)])
            .unwrap();
        let mut ordered = sim.clone();
        ordered
            .set_free_for_all_ai([computer(E, 10), computer(SECOND, 11)])
            .unwrap();
        assert_eq!(ordered.save_bytes().unwrap(), sim.save_bytes().unwrap());
        while sim.tick() < 440 {
            sim.step(&[]);
            legacy.step(&[]);
        }

        let produced = |s: &Sim, owner, kind| {
            s.units
                .iter()
                .filter(|u| u.owner == owner && u.kind == kind)
                .count()
        };
        assert_eq!(produced(&legacy, SECOND, 11), 0);
        assert_eq!(produced(&sim, E, 10), 2);
        assert_eq!(produced(&sim, SECOND, 11), 1);
        assert_eq!(
            [sim.credits_of(P), sim.credits_of(E), sim.credits_of(SECOND)],
            [999, 0, 0]
        );
        assert_eq!(sim.production_of(E)[0].paid, 25);
        assert_eq!(sim.production_of(SECOND)[0].paid, 50);
        println!("Computer owners 1 and 3 produced 2 and 1 vehicles from separate accounts. The single-opponent control produced nothing for owner 3.");

        let scout = UnitSpec {
            speed: Fix::ZERO,
            weapon: Some(WeaponSpec {
                range: Fix::ONE,
                ..soldier(Loco::Foot).weapon.unwrap()
            }),
            ..soldier(Loco::Foot)
        };
        let first_scout = sim.spawn_owned(20, &scout, (8, 6), E);
        let second_scout = sim.spawn_owned(21, &scout, (16, 6), SECOND);
        let snapshot = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&snapshot).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), snapshot);
        assert_eq!(restored.state_hash(), sim.state_hash());
        assert!(restored.ai_players().iter().all(|ai| !ai.scout_sent()));
        let scout_order = |s: &Sim, id| {
            let u = s.units.iter().find(|unit| unit.id == id).unwrap();
            (u.attack, u.guard)
        };
        while sim.tick() < 451 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(restored.state_hash(), sim.state_hash());
        }
        assert_eq!(scout_order(&sim, first_scout).0, Some(human_yard));
        let second_target = scout_order(&sim, second_scout).0.unwrap();
        assert!(
            second_target == first_factory
                || sim
                    .units
                    .iter()
                    .any(|u| u.id == second_target && u.owner == E),
            "the second scout targets the closest rival, through a nearer neutral"
        );
        assert!(sim.ai_players().iter().all(SkirmishAi::scout_sent));

        let mut defeat_first = vec![Command::Destroy { id: first_factory }];
        defeat_first.extend(
            sim.units
                .iter()
                .filter(|u| u.owner == E)
                .map(|u| Command::Destroy { id: u.id }),
        );
        for candidate in [&mut sim, &mut restored] {
            candidate.step(&defeat_first);
            candidate.set_credits_of(SECOND, 50);
        }
        while sim.tick() < 541 {
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(restored.state_hash(), sim.state_hash());
        }
        assert_eq!(
            scout_order(&sim, second_scout).1,
            sim.target_pos(human_yard)
        );
        assert_eq!(produced(&sim, SECOND, 11), 2);
        assert_eq!(sim.save_bytes().unwrap(), restored.save_bytes().unwrap());
        println!("The scouts targeted different rivals. After owner 1 was eliminated, owner 3 redirected to the human and built again. Restored state matched through every tick.");
    }

    #[test]
    fn free_for_all_rejects_invalid_owner_pairs_and_retains_single_opponent_bytes() {
        let mut sim = scenario();
        let bytes = sim.save_bytes().unwrap();
        // Known values for this authored scenario. The hash moved when the
        // single integer generator was replaced by the two retail tables.
        assert_eq!(sim.state_hash(), 0x5672_d07e_9c87_c8ec);
        let fingerprint = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(fingerprint, 0x42e0_bad9_1241_82c9);
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
            bytes
        );
        println!("The single-opponent state hash and serialised bytes match the pinned fixture.");

        let computer = |owner, opponent| SkirmishAi::new(owner, opponent, vec![]);
        for invalid_player in [
            computer(E, P),
            computer(P, E),
            computer(OWNER_NEUTRAL, P),
            computer(3, E),
        ] {
            assert!(sim
                .set_free_for_all_ai([computer(E, P), invalid_player])
                .is_err());
            assert_eq!(sim.save_bytes().unwrap(), bytes);
        }

        sim.set_free_for_all_ai([computer(E, P), computer(3, P)])
            .unwrap();
        let snapshot = sim.save_bytes().unwrap();
        let (header, payload) = snapshot.split_at(12);
        let mut json: serde_json::Value = serde_json::from_slice(payload).unwrap();
        json["ai"][1]["owner"] = serde_json::json!(E);
        let mut invalid = header.to_vec();
        invalid.extend(serde_json::to_vec(&json).unwrap());
        let err = Sim::from_save_bytes(&invalid).unwrap_err();
        assert!(err.to_string().contains("invalid free-for-all AI owners"));
        println!("Invalid controller pairs are rejected at setup and load.");
    }

    fn bombard() -> AttackTeam {
        AttackTeam::try_new(
            &[(7, 2)],
            1,
            &[(54, 0), (53, 0), (0, 7), (49, 0), (0, 2), (0, 1)],
            &[2],
            6,
        )
        .expect("retail bombard script")
    }

    fn tank(kind: u16, x: i32, y: i32) -> Command {
        Command::Spawn {
            kind,
            x: Fix::from_int(x) + Fix::from_raw(128),
            y: Fix::from_int(y) + Fix::from_raw(128),
            loco: Loco::Track,
            speed: Fix::from_int(1),
            hp: 200,
            armor: 0,
            weapon: Some(WeaponSpec {
                source: None,
                damage: 40,
                rof_ticks: 1,
                range: Fix::from_int(6),
                projectile_speed: Fix::ZERO,
                verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
            }),
        }
    }

    #[test]
    fn allied_bombard_regroups_then_attacks_the_defense_before_the_base() {
        assert!(AttackTeam::try_new(&[(7, 21)], 1, &[(54, 0)], &[], 6).is_err());
        assert!(AttackTeam::try_new(&[(7, 2)], 1, &[(54, 0)], &[], 0).is_err());

        let mut sim = Sim::new(3);
        sim.set_terrain(TerrainGrid::new(0, 0, 40, 16));
        sim.step(&[
            Command::PlaceBuilding {
                kind: 14,
                x: 2,
                y: 4,
                w: 2,
                h: 2,
                hp: 1000,
                armor: 0,
                power: 0,
                owner: E,
                role: Role::ConstructionYard,
            },
            Command::PlaceBuilding {
                kind: 1,
                x: 26,
                y: 4,
                w: 2,
                h: 2,
                hp: 400,
                armor: 0,
                power: 0,
                owner: P,
                role: Role::ConstructionYard,
            },
            Command::PlaceBuilding {
                kind: 2,
                x: 20,
                y: 4,
                w: 2,
                h: 2,
                hp: 80,
                armor: 0,
                power: 0,
                owner: P,
                role: Role::Combat,
            },
        ]);
        let first = sim.next_id_peek();
        let second = first + 1;
        sim.step(&[
            tank(7, 8, 10),
            Command::AssignOwner {
                id: first,
                owner: E,
            },
            Command::AssignRole {
                id: first,
                role: Role::Combat,
            },
            tank(7, 9, 10),
            Command::AssignOwner {
                id: second,
                owner: E,
            },
            Command::AssignRole {
                id: second,
                role: Role::Combat,
            },
        ]);
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        ai.set_attack_team(bombard());
        sim.set_ai(Some(ai));
        // Decisions run on multiples of 30. Setup already consumed tick 0.
        sim.tick = 30;

        sim.step(&[]);
        let team = sim.ai_players()[0].attack_team().unwrap();
        assert_eq!(team.member_ids(), &[first, second]);
        assert_eq!(team.step_index(), 0);
        assert!(!team.succeeded());
        assert_eq!(sim.ai_players()[0].groups_sent(), 0);
        let posts: Vec<_> = [first, second]
            .into_iter()
            .map(|id| {
                sim.units
                    .iter()
                    .find(|unit| unit.id == id)
                    .unwrap()
                    .target
                    .unwrap()
            })
            .collect();
        assert_eq!(posts, [cell_centre((1, 3)), cell_centre((2, 3)),]);

        let saved = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), saved);
        while sim.tick() <= 60 {
            sim.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(sim.state_hash(), restored.state_hash());
        let team = sim.ai_players()[0].attack_team().unwrap();
        assert!(team.step_index() >= 1, "regroup completed before gather");
        assert!(!team.succeeded());

        let mut saw_defense_attack = false;
        let defense = sim
            .buildings
            .iter()
            .find(|building| building.kind == 2)
            .unwrap()
            .id;
        let yard = sim
            .buildings
            .iter()
            .find(|building| building.owner == P && building.kind == 1)
            .unwrap()
            .id;
        while sim.tick() < 240 && !sim.ai_players()[0].attack_team().unwrap().succeeded() {
            sim.step(&[]);
            if sim
                .units
                .iter()
                .any(|unit| unit.owner == E && unit.attack == Some(defense))
            {
                saw_defense_attack = true;
                assert!(
                    sim.buildings
                        .iter()
                        .any(|building| building.id == yard && building.hp > 0),
                    "the base stays up while the defense is the quarry"
                );
            }
        }
        let team = sim.ai_players()[0].attack_team().unwrap();
        assert!(saw_defense_attack);
        assert!(team.succeeded());
        assert!(team.trigger_weight().is_none());
        assert!(team.step_index() >= 4);
        assert!(sim
            .buildings
            .iter()
            .find(|building| building.id == defense)
            .is_none_or(|building| building.hp <= 0));
        println!(
            "Allied Bombard formed two tanks, regrouped beside the yard, gathered, destroyed the defense, and recorded success at step {} on tick {}.",
            team.step_index(),
            sim.tick()
        );
    }

    #[test]
    fn gather_ring_uses_retail_ai_safe_distance() {
        let rules = yr_rules::Rules::load(
            &yr_formats::IniFile::parse("[General]\nAISafeDistance=10 ;gs gathering\n"),
            &yr_formats::IniFile::parse(""),
        );
        let distance = i32::try_from(rules.globals.ai_safe_distance.expect("parsed distance"))
            .expect("distance fits");
        let team =
            AttackTeam::try_new(&[(7, 2)], 1, &[(53, 0)], &[], distance).expect("gather script");

        // A value outside 1..=64 must fail before the ring search runs.
        assert!(AttackTeam::try_new(&[(7, 2)], 1, &[(53, 0)], &[], 0).is_err());
        assert!(AttackTeam::try_new(&[(7, 2)], 1, &[(53, 0)], &[], 65).is_err());
        assert!(AttackTeam::try_new(&[(7, 2)], 1, &[(53, 0)], &[], i32::MAX).is_err());
        let wide = yr_rules::Rules::load(
            &yr_formats::IniFile::parse("[General]\nAISafeDistance=9223372036854775807\n"),
            &yr_formats::IniFile::parse(""),
        );
        assert!(i32::try_from(wide.globals.ai_safe_distance.expect("stored extreme")).is_err());

        let mut sim = Sim::new(3);
        sim.set_terrain(TerrainGrid::new(0, 0, 48, 48));
        sim.step(&[Command::PlaceBuilding {
            kind: 1,
            x: 24,
            y: 24,
            w: 2,
            h: 2,
            hp: 400,
            armor: 0,
            power: 0,
            owner: P,
            role: Role::ConstructionYard,
        }]);
        let first = sim.next_id_peek();
        let second = first + 1;
        sim.step(&[
            tank(7, 2, 2),
            Command::AssignOwner {
                id: first,
                owner: E,
            },
            Command::AssignRole {
                id: first,
                role: Role::Combat,
            },
            tank(7, 3, 2),
            Command::AssignOwner {
                id: second,
                owner: E,
            },
            Command::AssignRole {
                id: second,
                role: Role::Combat,
            },
        ]);
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        ai.set_attack_team(team);
        sim.set_ai(Some(ai));
        sim.tick = 30;
        sim.step(&[]);

        let posts: Vec<_> = [first, second]
            .into_iter()
            .map(|id| {
                sim.units
                    .iter()
                    .find(|unit| unit.id == id)
                    .unwrap()
                    .target
                    .unwrap()
            })
            .collect();
        let anchor = (24i32, 24i32);
        let cells = [(14i32, 14i32), (15, 14)];
        assert_eq!(posts, [cell_centre((14, 14)), cell_centre((15, 14))]);
        for (x, y) in cells {
            let ring = (x - anchor.0).abs().max((y - anchor.1).abs());
            assert_eq!(ring, distance);
        }
        println!("Action 53 seated both tanks on the AISafeDistance={distance} ring at {cells:?}.");
    }

    #[test]
    fn trigger_weight_follows_the_retail_success_and_failure_rules() {
        let mut weight = TriggerWeight {
            current: Decimal::from_int(30),
            minimum: Decimal::from_int(10),
            maximum: Decimal::from_int(80),
            success_delta: 20,
            failure_delta: -50,
            track_record: Decimal::ONE,
            successes: 0,
            dissolutions: 0,
        };
        weight.settle(true);
        assert_eq!(weight.current, Decimal::parse("50.5").unwrap());
        assert_eq!((weight.successes, weight.dissolutions), (1, 1));

        weight.settle(false);
        assert_eq!(weight.current, Decimal::from_int(10));
        assert_eq!((weight.successes, weight.dissolutions), (1, 2));

        let mut capped = TriggerWeight {
            current: Decimal::from_int(70),
            minimum: Decimal::ZERO,
            maximum: Decimal::from_int(80),
            success_delta: 20,
            failure_delta: -50,
            track_record: Decimal::from_int(2),
            successes: 0,
            dissolutions: 0,
        };
        capped.settle(true);
        assert_eq!(capped.current, Decimal::from_int(80));

        let mut history = TriggerWeight {
            current: Decimal::from_int(40),
            minimum: Decimal::ZERO,
            maximum: Decimal::from_int(200),
            success_delta: 0,
            failure_delta: 0,
            track_record: Decimal::from_int(2),
            successes: 0,
            dissolutions: 0,
        };
        history.settle(true);
        history.settle(false);
        history.settle(false);
        assert_eq!(history.current.units(), 40_166_666);
        assert_eq!((history.successes, history.dissolutions), (1, 3));
        println!(
            "Trigger weight scored success to 50.5, clamped a failure at 10, and kept the six-place failure history at {}.",
            history.current
        );
    }

    #[test]
    fn action_49_adjusts_the_weight_when_the_script_finishes() {
        let mut team = AttackTeam::try_new(&[(7, 2)], 1, &[(49, 0)], &[], 6).unwrap();
        assert!(team
            .set_trigger_weight(
                Decimal::from_int(10),
                Decimal::from_int(20),
                Decimal::from_int(10),
                20,
                -50,
                Decimal::ONE,
            )
            .is_err());
        team.set_trigger_weight(
            Decimal::from_int(30),
            Decimal::from_int(10),
            Decimal::from_int(80),
            20,
            -50,
            Decimal::ONE,
        )
        .unwrap();

        let mut sim = Sim::new(3);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        let first = sim.next_id_peek();
        let second = first + 1;
        sim.step(&[
            tank(7, 4, 4),
            Command::AssignOwner {
                id: first,
                owner: E,
            },
            tank(7, 5, 4),
            Command::AssignOwner {
                id: second,
                owner: E,
            },
        ]);
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        ai.set_attack_team(team);
        sim.set_ai(Some(ai));
        sim.tick = 30;
        sim.step(&[]);

        let team = sim.ai_players()[0].attack_team().unwrap();
        assert!(team.succeeded());
        assert_eq!(team.step_index(), 1);
        assert_eq!(
            team.trigger_weight(),
            Some((Decimal::parse("50.5").unwrap(), 1, 1))
        );
        let saved = sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&saved).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), saved);
        assert_eq!(
            restored.ai_players()[0]
                .attack_team()
                .unwrap()
                .trigger_weight(),
            Some((Decimal::parse("50.5").unwrap(), 1, 1))
        );

        let (header, payload) = saved.split_at(12);
        let mut json: serde_json::Value = serde_json::from_slice(payload).unwrap();
        json["ai"]["attack_team"]["weight"]["current"] = serde_json::json!(0);
        let mut invalid = header.to_vec();
        invalid.extend(serde_json::to_vec(&json).unwrap());
        let err = Sim::from_save_bytes(&invalid).unwrap_err();
        assert!(err.to_string().contains("invalid attack team weight"));
        println!("Action 49,0 moved the trigger weight to 50.5 and the save kept that score.");
    }

    #[test]
    fn a_destroyed_team_that_missed_action_49_loses_weight() {
        let mut team = AttackTeam::try_new(&[(7, 2)], 1, &[(99, 0)], &[], 6).unwrap();
        team.set_trigger_weight(
            Decimal::from_int(30),
            Decimal::from_int(10),
            Decimal::from_int(80),
            20,
            -50,
            Decimal::ONE,
        )
        .unwrap();
        let mut sim = Sim::new(3);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 20));
        let first = sim.next_id_peek();
        let second = first + 1;
        sim.step(&[
            tank(7, 4, 4),
            Command::AssignOwner {
                id: first,
                owner: E,
            },
            tank(7, 5, 4),
            Command::AssignOwner {
                id: second,
                owner: E,
            },
        ]);
        let mut ai = SkirmishAi::new(E, P, Vec::new());
        ai.set_attack_team(team);
        sim.set_ai(Some(ai));
        sim.tick = 30;
        sim.step(&[]);
        assert_eq!(
            sim.ai_players()[0].attack_team().unwrap().trigger_weight(),
            Some((Decimal::from_int(30), 0, 0))
        );
        assert!(!sim.ai_players()[0].attack_team().unwrap().succeeded());

        sim.step(&[
            Command::Destroy { id: first },
            Command::Destroy { id: second },
        ]);
        while sim.tick() <= 60 {
            sim.step(&[]);
        }
        let team = sim.ai_players()[0].attack_team().unwrap();
        assert!(!team.succeeded());
        assert_eq!(team.trigger_weight(), Some((Decimal::from_int(10), 0, 1)));
        println!("A team destroyed before action 49,0 clamped its weight from 30 down to 10.");
    }

    fn team_vehicle(kind: u16, prerequisites: Vec<Vec<u16>>) -> AiBuild {
        AiBuild {
            factory: Factory::Vehicle,
            kind,
            product: Product::Unit(soldier(Loco::Track)),
            cost: 100,
            ticks: 30,
            prerequisites,
            unit_prerequisites: BTreeMap::new(),
        }
    }

    fn arm_team(sim: &mut Sim, build: AiBuild) {
        let Some(ComputerPlayers::Single(ai)) = &mut sim.ai else {
            panic!("expected a single opponent");
        };
        assert!(ai.offer_build(build));
        ai.set_attack_team(bombard());
    }

    #[test]
    fn war_factory_queues_the_attack_team_before_the_generic_vehicle() {
        let mut sim = scenario();
        arm_team(&mut sim, team_vehicle(7, vec![vec![10]]));
        while sim.tick() <= 30 {
            sim.step(&[]);
        }
        let queued = sim
            .production_of(E)
            .iter()
            .find(|order| order.factory == Factory::Vehicle)
            .expect("war factory queued the team");
        assert_eq!(queued.kind, 7);
        while sim
            .units
            .iter()
            .filter(|unit| unit.owner == E && unit.kind == 7 && unit.hp > 0)
            .count()
            < 2
            && sim.tick() < 400
        {
            sim.step(&[]);
        }
        assert_eq!(
            sim.units
                .iter()
                .filter(|unit| unit.owner == E && unit.kind == 7 && unit.hp > 0)
                .count(),
            2
        );
        while sim
            .production_of(E)
            .iter()
            .any(|order| order.factory == Factory::Vehicle && order.kind == 7)
            && sim.tick() < 500
        {
            sim.step(&[]);
        }
        while sim.tick() < 600
            && sim
                .production_of(E)
                .iter()
                .all(|order| order.factory != Factory::Vehicle)
        {
            sim.step(&[]);
        }
        let generic = sim
            .production_of(E)
            .iter()
            .find(|order| order.factory == Factory::Vehicle)
            .expect("generic vehicle follows the team");
        assert_eq!(generic.kind, 0);
        let saved = sim.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&saved).unwrap().save_bytes().unwrap(),
            saved
        );
        println!(
            "The war factory built two kind-7 team units by tick {}, then queued generic kind 0.",
            sim.tick()
        );

        let mut blocked = scenario();
        arm_team(&mut blocked, team_vehicle(7, vec![vec![99]]));
        while blocked.tick() < 120 {
            blocked.step(&[]);
        }
        assert!(
            blocked
                .production_of(E)
                .iter()
                .all(|order| order.factory != Factory::Vehicle),
            "an unmet team prerequisite holds the war factory"
        );
        assert!(
            blocked
                .units
                .iter()
                .any(|unit| unit.owner == E && unit.kind == 1)
                || blocked
                    .production_of(E)
                    .iter()
                    .any(|order| order.factory == Factory::Infantry),
            "the barracks still trains the generic infantry"
        );

        let mut filled = scenario();
        arm_team(&mut filled, team_vehicle(7, vec![vec![10]]));
        let first = filled.next_id_peek();
        let second = first + 1;
        filled.step(&[
            tank(7, 8, 8),
            Command::AssignOwner {
                id: first,
                owner: E,
            },
            tank(7, 9, 8),
            Command::AssignOwner {
                id: second,
                owner: E,
            },
        ]);
        while filled.tick() < 60 {
            filled.step(&[]);
        }
        let ready = filled
            .production_of(E)
            .iter()
            .find(|order| order.factory == Factory::Vehicle)
            .expect("a full team releases the war factory");
        assert_eq!(ready.kind, 0);
        println!("Two existing team units left the war factory on generic kind 0.");
    }
}
