//! A weapon that speeds up while it fires. A timer rises on each tick the
//! vehicle has a target its weapon can hit in range, and falls on every
//! other. The timer picks a stage, and the stage picks a pair of numbered
//! weapons, one for the ground and one for the air. The rules and the choices
//! where they are silent are in `docs/formats/rules.md`.
use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    targets::Profile,
    veterancy::Rank,
    Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind, TechnoType};

/// Two numbered weapons for each of the six stages a type can have.
const SLOTS: u8 = 12;

/// Resolved with the match. A save without it keeps the first weapon.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Gattlings(BTreeMap<u16, Gattling>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gattling {
    rate_up: i32,
    /// Zero resets the timer.
    rate_down: i32,
    /// Only the stages with an end that can be used.
    stages: Vec<Stage>,
    weapons: BTreeMap<u8, WeaponSpec>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage {
    /// The weapon for the ground. The one after it is for the air.
    slot: u8,
    /// Timer value at which the stage is over.
    end: i32,
    elite_end: i32,
}

/// Absent from a unit at rest in its first stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spin {
    timer: i32,
    /// Index into the stages. Ends out of order make it depend on more than
    /// the timer.
    stage: u8,
}

impl Spin {
    pub(crate) fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"SPINNING"));
        h.write_i64(self.timer.into());
        h.write_u64(self.stage.into());
    }

    #[cfg(test)]
    pub(crate) fn timer(self) -> i32 {
        self.timer
    }

    #[cfg(test)]
    pub(crate) fn stage(self) -> u8 {
        self.stage
    }
}

impl Stage {
    fn end(self, elite: bool) -> i32 {
        if elite {
            self.elite_end
        } else {
            self.end
        }
    }
}

impl Gattling {
    pub(crate) fn first_weapon(&self) -> Option<WeaponSpec> {
        self.weapons.values().next().copied()
    }

    pub(crate) fn weapons(&self) -> impl Iterator<Item = (u8, &WeaponSpec)> {
        self.weapons.iter().map(|(&slot, w)| (slot, w))
    }

    pub(crate) fn spin_valid(&self, spin: Spin) -> bool {
        spin != Spin::default()
            && usize::from(spin.stage) < self.stages.len()
            && (0..=self.limit(false)).contains(&spin.timer)
    }

    fn slot_can_hit(&self, stage: &Stage, profile: Option<&Profile>, air: bool) -> bool {
        let Some(slot) = stage.slot.checked_add(u8::from(air)) else {
            return false;
        };
        self.weapons
            .get(&slot)
            .is_some_and(|w| Profile::select(profile, Some(slot), false, w, air).is_some())
    }

    /// Whether some stage can hit this kind of target. The stages before a
    /// stage stand in for it, so the union over every stage is the answer.
    pub(crate) fn can_hit(&self, profile: Option<&Profile>, air: bool) -> bool {
        self.stages
            .iter()
            .any(|s| self.slot_can_hit(s, profile, air))
    }

    /// Whether the first stage itself can hit either kind of target. A
    /// timer only rises while the gun fires, so nothing later can save it.
    pub(crate) fn first_stage_can_hit(&self, profile: Option<&Profile>) -> bool {
        let Some(first) = self.stages.first() else {
            return false;
        };
        [false, true]
            .into_iter()
            .any(|air| self.slot_can_hit(first, profile, air))
    }

    pub(crate) fn load(t: &TechnoType, rules: &Rules) -> Option<Self> {
        Self::load_as(t, rules, false)
    }

    /// The stages of a structure, read only when it is given a gun, so a
    /// match without one keeps the table the older code wrote.
    pub(crate) fn load_structure(t: &TechnoType, rules: &Rules) -> Option<Self> {
        Self::load_as(t, rules, true)
    }

    fn load_as(t: &TechnoType, rules: &Rules, structure: bool) -> Option<Self> {
        // A gunner already chooses among the numbered weapons.
        let kind = if structure {
            TechnoKind::Building
        } else {
            TechnoKind::Vehicle
        };
        if t.kind != kind || t.gunner {
            return None;
        }
        let g = t.gattling.as_ref()?;
        let usable = |n: Option<i64>| i32::try_from(n?).ok().filter(|&n| n >= 0);
        let stages: Vec<_> = (g.stages.iter().zip(0..))
            .filter_map(|(s, n)| {
                let end = usable(s.end)?;
                Some(Stage {
                    slot: 2 * n,
                    end,
                    elite_end: usable(s.elite_end).unwrap_or(end),
                })
            })
            .filter(|s| s.slot < SLOTS)
            .collect();
        let weapons: BTreeMap<_, _> = (stages.iter())
            .flat_map(|s| [s.slot, s.slot + 1])
            .filter_map(|slot| {
                let w = WeaponSpec::from_rules(rules, t.weapons.get(&slot)?)?;
                w.hurts().then_some((slot, w))
            })
            .collect();
        let rate = |n: i64| n.clamp(-i64::from(i32::MAX), i64::from(i32::MAX)) as i32;
        (!weapons.is_empty()).then(|| Self {
            rate_up: rate(g.rate_up),
            rate_down: rate(g.rate_down),
            stages,
            weapons,
        })
    }

    /// The end of the last stage is also the most the timer can reach.
    fn limit(&self, elite: bool) -> i32 {
        self.stages.last().map_or(0, |s| s.end(elite))
    }

    /// The timer moves into the next stage on the tick it reaches the end of
    /// one, in either direction. It passes any others it has already left
    /// behind at once. A burst keeps its stage until the last round.
    fn turn(&self, spin: Spin, elite: bool, firing: bool, mid_burst: bool) -> Spin {
        if !firing && self.rate_down == 0 {
            return Spin::default();
        }
        let step = if firing {
            i64::from(self.rate_up)
        } else {
            -i64::from(self.rate_down)
        };
        let limit = i64::from(self.limit(elite));
        let timer = (i64::from(spin.timer) + step).clamp(0, limit) as i32;
        let mut stage = usize::from(spin.stage);
        let end = |stage: usize| self.stages[stage].end(elite);
        if mid_burst {
            // The round to come must match the weapon of the last one.
        } else if step >= 0 {
            let last = self.stages.len() - 1;
            while stage < last && timer > end(stage) {
                stage += 1;
            }
            if stage < last && timer == end(stage) {
                stage += 1;
            }
        } else {
            while stage > 0 && timer < end(stage - 1) {
                stage -= 1;
            }
            if stage > 0 && timer == end(stage - 1) {
                stage -= 1;
            }
        }
        Spin {
            timer,
            stage: stage as u8,
        }
    }
}

/// The slot and weapon for a target on the ground, then for one in the air.
pub(crate) type Pair<'a> = [Option<(u8, &'a WeaponSpec)>; 2];

impl Sim {
    /// New matches only, before the elite weapons.
    pub fn configure_gattlings(&mut self, kinds: &[String], rules: &Rules) {
        self.gattlings = Gattlings(
            types(kinds, rules)
                .into_iter()
                .filter_map(|(kind, t)| Some((kind, Gattling::load(t, rules)?)))
                .collect(),
        );
    }

    pub fn spins_gattlings(&self) -> bool {
        !self.gattlings.empty()
    }

    fn stage_weapon(&self, kind: u16, rank: Rank, slot: u8) -> Option<&WeaponSpec> {
        let ordinary = self.gattlings.weapon(kind, slot)?;
        let elite = (rank == Rank::Elite).then(|| self.elite_weapon(kind, slot));
        Some(elite.flatten().unwrap_or(ordinary))
    }

    /// The weapon for one kind of target, whatever chooses it.
    pub(crate) fn armament_against(
        &self,
        u: &Unit,
        rank: Rank,
        air: bool,
    ) -> Option<(Option<u8>, WeaponSpec)> {
        match self.gattling_pair(u, rank) {
            Some(pair) => pair[usize::from(air)].map(|(slot, w)| (Some(slot), *w)),
            None => self.armament_at(u, rank),
        }
    }

    /// What the current stage fires at each kind of target. The stages before
    /// it stand in for a weapon that cannot attack one.
    pub(crate) fn gattling_pair(&self, u: &Unit, rank: Rank) -> Option<Pair<'_>> {
        self.pair_at(u.kind, u.spin.unwrap_or_default(), rank)
    }

    fn pair_at(&self, kind: u16, spin: Spin, rank: Rank) -> Option<Pair<'_>> {
        let g = self.gattlings.0.get(&kind)?;
        let profile = self.tables_at(kind, rank).target_rules.get(kind);
        let stage = usize::from(spin.stage);
        Some([false, true].map(|air| {
            g.stages.iter().take(stage + 1).rev().find_map(|s| {
                let slot = s.slot.checked_add(u8::from(air))?;
                let w = self.stage_weapon(kind, rank, slot)?;
                let (w, _) = Profile::select(profile, Some(slot), false, w, air)?;
                Some((slot, w))
            })
        }))
    }

    /// The pair a structure fires. Structures use the ordinary weapons and
    /// stage ends, because no structure is given elite weapons.
    pub(crate) fn defence_pair(&self, kind: u16, spin: Spin) -> Option<Pair<'_>> {
        self.pair_at(kind, spin, Rank::Rookie)
    }

    /// Advance a structure's timer by the same rule as a vehicle's.
    pub(crate) fn turn_defence_spin(
        &self,
        kind: u16,
        spin: Spin,
        firing: bool,
        mid_burst: bool,
    ) -> Option<Spin> {
        let g = self.gattlings.0.get(&kind)?;
        let next = g.turn(spin, false, firing, mid_burst);
        (next != Spin::default()).then_some(next)
    }

    pub(crate) fn gattling_can_hit(&self, kind: u16, air: bool) -> bool {
        let Some(g) = self.gattlings.0.get(&kind) else {
            return false;
        };
        let profile = self.tables_at(kind, Rank::Rookie).target_rules.get(kind);
        g.can_hit(profile, air)
    }

    /// The longest reload among the weapons any stage can pick, with the
    /// stages before it standing in.
    pub(crate) fn defence_pickable_rof(&self, kind: u16) -> u32 {
        let Some(g) = self.gattlings.0.get(&kind) else {
            return 0;
        };
        (0..g.stages.len())
            .flat_map(|stage| {
                let spin = Spin {
                    timer: 0,
                    stage: stage as u8,
                };
                self.defence_pair(kind, spin)
            })
            .flatten()
            .flatten()
            .map(|(_, w)| w.rof_ticks)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn defence_spin_valid(&self, kind: u16, spin: Spin) -> bool {
        self.gattlings
            .0
            .get(&kind)
            .is_some_and(|g| g.spin_valid(spin))
    }

    /// Run after every unit has had its chance to fire this tick. The time
    /// spent reloading counts as firing.
    pub(crate) fn turn_gattlings(&mut self) {
        if self.gattlings.empty() {
            return;
        }
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let Some(g) = self.gattlings.0.get(&u.kind) else {
                continue;
            };
            let elite = self.rank(u) == Rank::Elite;
            let spin = u.spin.unwrap_or_default();
            let next = g.turn(spin, elite, self.engages(u), u.burst.is_some());
            self.units[i].spin = (next != Spin::default()).then_some(next);
        }
    }

    fn engages(&self, u: &Unit) -> bool {
        !u.walking_out()
            && (|| {
                if let Some(pos) = u.attack_ground {
                    let (w, near) = self.ground_reach(u, pos)?;
                    return Some(near && !self.wall_blocks_aim(u, pos, false, w));
                }
                let target = self.target_info(u.attack.or(u.passing)?)?;
                let (mode, w) = self.armament(u)?;
                let reach = self.targeting(u, mode, &w)(target.pos, target.class)?;
                Some(
                    reach.in_range
                        && !self.wall_blocks_aim(u, target.pos, target.class.air, *reach.weapon),
                )
            })() == Some(true)
    }

    pub(crate) fn validate_gattlings(&self) -> Result<(), SaveError> {
        for (&kind, g) in &self.gattlings.0 {
            let slots = || g.stages.iter().map(|s| s.slot);
            require(
                !g.stages.is_empty()
                    && slots().all(|slot| slot < SLOTS && slot.is_multiple_of(2))
                    && g.stages.windows(2).all(|p| p[0].slot < p[1].slot)
                    && g.stages.iter().all(|s| s.end >= 0 && s.elite_end >= 0),
                "invalid gattling stages",
            )?;
            require(!g.weapons.is_empty(), "gattling without a weapon")?;
            for (&slot, w) in &g.weapons {
                crate::save::weapon(*w)?;
                require(
                    slots().any(|first| first == slot & !1)
                        && w.hurts()
                        && self.elite_weapon(kind, slot).is_none_or(WeaponSpec::hurts),
                    "invalid gattling weapon",
                )?;
            }
        }
        for u in self.units.iter().chain(self.contained_units()) {
            let Some(spin) = u.spin else { continue };
            require(
                spin != Spin::default()
                    && self.gattlings.0.get(&u.kind).is_some_and(|g| {
                        let limit = (self.held_ranks(u))
                            .map(|rank| g.limit(rank == Rank::Elite))
                            .max();
                        usize::from(spin.stage) < g.stages.len()
                            && (0..=limit.unwrap_or(0)).contains(&spin.timer)
                    }),
                "invalid gattling timer",
            )?;
        }
        Ok(())
    }
}

impl Gattlings {
    pub(crate) fn insert(&mut self, kind: u16, gattling: Gattling) {
        self.0.insert(kind, gattling);
    }

    pub(crate) fn table(&self, kind: u16) -> Option<&Gattling> {
        self.0.get(&kind)
    }

    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn weapon(&self, kind: u16, slot: u8) -> Option<&WeaponSpec> {
        self.0.get(&kind)?.weapons.get(&slot)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"GATTLING"));
        h.write_u64(self.0.len() as u64);
        for (&kind, g) in &self.0 {
            h.write_u64(kind.into());
            h.write_i64(g.rate_up.into());
            h.write_i64(g.rate_down.into());
            h.write_u64(g.stages.len() as u64);
            for s in &g.stages {
                h.write_u64(s.slot.into());
                h.write_i64(s.end.into());
                h.write_i64(s.elite_end.into());
            }
            h.write_u64(g.weapons.len() as u64);
            for (&slot, w) in &g.weapons {
                h.write_u64(slot.into());
                w.hash(h);
            }
        }
    }
}

#[cfg(test)]
mod tests;
