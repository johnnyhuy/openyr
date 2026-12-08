//! Small skirmish controller, deliberately separate from original AI fidelity.
//! Decisions run after external commands, before production, at fixed sim ticks.

use crate::{hash::Hasher, Factory, Product, Role, Sim, OWNER_NEUTRAL, OWNER_PLAYER};
use std::collections::BTreeMap;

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
    attackers: Vec<u32>,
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

    pub(crate) fn validate_save(&self) -> Result<(), crate::save::SaveError> {
        if let Self::FreeForAll(players) = self {
            crate::save::require(Self::valid_pair(players), "invalid free-for-all AI owners")?;
        }
        for player in self.as_slice() {
            player.validate_save()?;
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

impl SkirmishAi {
    pub(crate) fn project_legacy_setup(&mut self) {
        for build in &mut self.builds {
            build.product = build.product.without_weapon_source();
            build.unit_prerequisites.clear();
        }
    }

    pub(crate) fn validate_save(&self) -> Result<(), crate::save::SaveError> {
        use crate::save::{order, require};
        require(
            self.owner != self.opponent && self.groups_sent < u64::MAX / 2,
            "invalid AI owners or group count",
        )?;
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
        }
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

    fn step(&mut self, sim: &mut Sim, other_rival: Option<u8>) {
        if !sim.tick.is_multiple_of(30) {
            return;
        }
        let is_rival = |owner| owner == self.opponent || other_rival == Some(owner);
        let targets: Vec<_> = sim
            .buildings
            .iter()
            .filter(|b| is_rival(b.owner))
            .map(|b| (b.id, b.centre()))
            .chain(
                sim.units
                    .iter()
                    .filter(|u| is_rival(u.owner))
                    .map(|u| (u.id, (u.x, u.y))),
            )
            .collect();
        if targets.is_empty() {
            return;
        }
        let base_alive = sim.buildings.iter().any(|b| b.owner == self.owner);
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
            sim.set_credits_of(self.owner, sim.credits_of(self.owner).saturating_add(150));
        }
        if base_alive {
            self.build(sim);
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
                    && u.weapon.is_some()
                    && !self.attackers.contains(&u.id)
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
            let nearest = targets.iter().min_by_key(|(target, (x, y))| {
                let dx = i64::from(x.raw()) - i64::from(u.x.raw());
                let dy = i64::from(y.raw()) - i64::from(u.y.raw());
                (dx * dx + dy * dy, *target)
            });
            if let Some(&(_, (x, y))) = nearest {
                // Attack-move preserves self-defence along the route. An
                // idle unit near a building directly targets it to finish it.
                let close = (i64::from(x.raw()) - i64::from(u.x.raw()))
                    .abs()
                    .max((i64::from(y.raw()) - i64::from(u.y.raw())).abs())
                    <= 6 * 256;
                let u = sim.units.iter_mut().find(|u| u.id == id).unwrap();
                if close {
                    u.attack = nearest.map(|(id, _)| *id);
                } else {
                    u.guard = Some((x, y));
                    u.target = Some((x, y));
                    u.path.clear();
                }
            }
        }
    }

    fn build(&self, sim: &mut Sim) {
        if let Some(order) = sim
            .production_of(self.owner)
            .iter()
            .find(|o| o.factory == Factory::Building && o.done())
            .copied()
        {
            if let Product::Building(spec) = order.product {
                // Bounded search in building id order, then rings, rows and
                // columns. Use the same placement rules as the human player.
                let bases: Vec<_> = sim
                    .buildings
                    .iter()
                    .filter(|b| b.owner == self.owner && b.base_normal)
                    .map(|b| b.cell)
                    .collect();
                'sites: for (bx, by) in bases {
                    for r in 1..=16i32 {
                        for dy in -r..=r {
                            for dx in -r..=r {
                                if dx.abs().max(dy.abs()) != r {
                                    continue;
                                }
                                let (Ok(x), Ok(y)) = (
                                    u16::try_from(i32::from(bx) + dx),
                                    u16::try_from(i32::from(by) + dy),
                                ) else {
                                    continue;
                                };
                                if sim.can_place(self.owner, &spec, x, y) {
                                    sim.place_produced(self.owner, order.kind, x, y);
                                    break 'sites;
                                }
                            }
                        }
                    }
                }
            }
        }
        let army = sim
            .units
            .iter()
            .filter(|u| u.owner == self.owner && u.role == Role::Combat)
            .count();
        for factory in Factory::ALL {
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
            if factory != Factory::Building
                && army
                    + sim
                        .production_of(self.owner)
                        .iter()
                        .filter(|o| matches!(o.product, Product::Unit(_)))
                        .count()
                    >= 12
            {
                continue;
            }
            let choice = self.builds.iter().find(|b| {
                b.factory == factory
                    && self.allowed(sim, b)
                    && (factory != Factory::Building
                        || !sim
                            .buildings
                            .iter()
                            .any(|owned| owned.owner == self.owner && owned.kind == b.kind))
            });
            if let Some(b) = choice {
                sim.queue_produce(self.owner, b.factory, b.kind, b.product, b.cost, b.ticks);
            }
        }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        terrain::Loco, BuildingSpec, Command, Fix, TerrainGrid, UnitSpec, WeaponSpec,
        OWNER_ENEMY as E, OWNER_PLAYER as P,
    };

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
        })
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
        // Known values recorded from this authored scenario before dual AI.
        assert_eq!(sim.state_hash(), 0x1bf8_7155_778d_6b6b);
        let fingerprint = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(fingerprint, 0x2e9d_0dbe_ebbb_c750);
        assert_eq!(
            Sim::from_save_bytes(&bytes).unwrap().save_bytes().unwrap(),
            bytes
        );
        println!(
            "The single-opponent state hash and serialised bytes match the pre-change fixture."
        );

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
}
