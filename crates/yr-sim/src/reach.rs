//! Inner firing limits for the weapon selected against this target.
//! Match setup supplies the kind indices, as it does for missile profiles.
//! Keeping the table in the match preserves earlier saves with no inner limit.
use crate::{
    combat::{types, Types, MAX_WEAPON_RANGE},
    hash::Hasher,
    launcher::Launcher,
    naval::TargetClass,
    save::{self, require, SaveError},
    weapon_reaches, Fix, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::Rules;

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct MinimumRanges(BTreeMap<u16, Limits>);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    primary: i32,
    secondary: i32,
    occupant: i32,
    numbered: BTreeMap<u8, i32>,
}

impl MinimumRanges {
    pub(crate) fn load(types: &Types<'_>, rules: &Rules) -> Self {
        let limit = |id: &String| {
            let w = rules.weapons.get(id)?;
            let min = w.minimum_range?.to_leptons();
            let max = w.range?.to_leptons().min(i64::from(MAX_WEAPON_RANGE));
            (1..=max).contains(&min).then_some(min as i32)
        };
        let mut table = BTreeMap::new();
        for &(kind, t) in types {
            let entry = Limits {
                primary: t.primary.as_ref().and_then(limit).unwrap_or(0),
                secondary: t.secondary.as_ref().and_then(limit).unwrap_or(0),
                occupant: t
                    .occupy_weapon
                    .as_ref()
                    .or(t.primary.as_ref())
                    .and_then(limit)
                    .unwrap_or(0),
                numbered: t
                    .weapons
                    .iter()
                    .filter_map(|(&slot, id)| (slot < 64).then_some((slot, limit(id)?)))
                    .collect(),
            };
            if entry != Limits::default() {
                table.insert(kind, entry);
            }
        }
        Self(table)
    }

    pub(crate) fn kinds(&self) -> impl Iterator<Item = &u16> {
        self.0.keys()
    }

    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn validate(&self) -> Result<(), SaveError> {
        require(
            self.0.values().all(|entry| {
                [entry.primary, entry.secondary, entry.occupant]
                    .into_iter()
                    .all(|n| (0..=MAX_WEAPON_RANGE).contains(&n))
                    && entry
                        .numbered
                        .iter()
                        .all(|(&slot, n)| slot < 64 && (1..=MAX_WEAPON_RANGE).contains(n))
                    && *entry != Limits::default()
            }),
            "invalid minimum range",
        )
    }

    pub fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"MINRANGE"));
        h.write_u64(self.0.len() as u64);
        for (&kind, entry) in &self.0 {
            h.write_u64(kind.into());
            for n in [entry.primary, entry.secondary, entry.occupant] {
                h.write_i64(n.into());
            }
            h.write_u64(entry.numbered.len() as u64);
            for (&mode, &n) in &entry.numbered {
                h.write_u64(mode.into());
                h.write_i64(n.into());
            }
        }
    }

    pub fn primary(&self, kind: u16) -> i64 {
        self.0.get(&kind).map_or(0, |entry| entry.primary.into())
    }

    pub fn numbered(&self, kind: u16, slot: u8) -> i64 {
        self.0
            .get(&kind)
            .and_then(|entry| entry.numbered.get(&slot))
            .map_or(0, |&n| n.into())
    }

    pub fn occupant(&self, kind: u16) -> i64 {
        self.0.get(&kind).map_or(0, |entry| entry.occupant.into())
    }

    pub fn for_slot(&self, kind: u16, slot: u8) -> i64 {
        let Some(entry) = self.0.get(&kind) else {
            return 0;
        };
        match slot {
            crate::combat::PRIMARY => entry.primary.into(),
            crate::combat::SECONDARY => entry.secondary.into(),
            crate::combat::OCCUPANT => entry.occupant.into(),
            numbered => entry.numbered.get(&numbered).copied().unwrap_or(0).into(),
        }
    }
}

pub(crate) struct Reach<'a> {
    pub launcher: Option<&'a Launcher>,
    /// The numbered slot. A gattling has one for each kind of target.
    pub mode: Option<u8>,
    pub weapon: &'a WeaponSpec,
    pub secondary: bool,
    pub min_range: i32,
    pub too_close: bool,
    pub in_range: bool,
}

impl Limits {
    fn minimum(&self, mode: Option<u8>, secondary: bool) -> i32 {
        if let Some(mode) = mode {
            self.numbered.get(&mode).copied().unwrap_or(0)
        } else if secondary {
            self.secondary
        } else {
            self.primary
        }
    }
}

impl Sim {
    /// Install after the setup fingerprint. Historical match profiles
    /// and snapshots without this table retain maximum-only checks.
    pub fn configure_minimum_ranges(&mut self, kinds: &[String], rules: &Rules) {
        self.minimum_ranges = MinimumRanges::load(&types(kinds, rules), rules);
    }

    /// Enable ordinary ground fire in new matches without changing older orders.
    pub fn enable_ground_fire(&mut self) {
        self.ground_fire = !self.uses_legacy_kernels();
    }

    pub fn uses_ground_fire(&self) -> bool {
        self.ground_fire
    }

    /// Whether a ground point can be targeted by a force-fire order on this unit.
    pub fn can_attack_ground(&self, u: &Unit, pos: (Fix, Fix)) -> bool {
        !self.is_deactivated(u.id)
            && self.ground_point_valid(pos)
            && self.ground_reach(u, pos).is_some()
    }

    pub(crate) fn ground_point_valid(&self, pos: (Fix, Fix)) -> bool {
        if save::point(pos).is_err() {
            return false;
        }
        if let Some(grid) = &self.terrain {
            let (Ok(cx), Ok(cy)) = (
                u16::try_from(pos.0.to_int_floor()),
                u16::try_from(pos.1.to_int_floor()),
            ) else {
                return false;
            };
            if grid.cell(cx, cy).is_none() {
                return false;
            }
        }
        true
    }

    pub(crate) fn ground_reach(&self, u: &Unit, pos: (Fix, Fix)) -> Option<(WeaponSpec, bool)> {
        self.ground_reach_limits(u, pos)
            .map(|(w, _, in_range)| (w, in_range))
    }

    pub(crate) fn ground_reach_limits(
        &self,
        u: &Unit,
        pos: (Fix, Fix),
    ) -> Option<(WeaponSpec, i32, bool)> {
        if (self.suicides.empty() && !self.ground_fire)
            || u.hp <= 0
            || self.is_repair_carrier(u.id)
            || !self.air_has_ammo(u)
        {
            return None;
        }
        let (mode, w) = self.armament(u).filter(|(_, w)| w.hurts())?;
        let reach = self.targeting(u, mode, &w)(pos, self.point_target_class(pos))?;
        let permitted = self.suicide_slot(u, reach.mode, reach.secondary).is_some()
            || (self.ground_fire
                && !self.takes_minds(u)
                // A bomb needs something to stick to, and a dog somebody to
                // leap at.
                && !self.handles_bombs(u)
                && !self.hunts(u.kind)
                // A plane flies over the point it fires at.
                && (u.is_airborne() || pos != (u.x, u.y))
                && reach.weapon.hurts());
        let pinned = u.stance.is_some() || self.is_bunkered(u.id);
        let clear = !pinned || !self.wall_blocks_aim(u, pos, false, *reach.weapon);
        (permitted && !reach.too_close && (!pinned || (reach.in_range && clear))).then_some((
            *reach.weapon,
            reach.min_range,
            reach.in_range,
        ))
    }

    pub fn configure_stationary_guards(&mut self, kinds: &[String], rules: &Rules) {
        self.stationary_guards = (!self.uses_legacy_kernels()).then(|| {
            types(kinds, rules)
                .into_iter()
                .filter_map(|(kind, t)| (t.can_approach_target == Some(false)).then_some(kind))
                .collect()
        });
    }

    pub fn uses_stationary_guards(&self) -> bool {
        self.stationary_guards.is_some()
    }

    pub(crate) fn guard_holds_position(&self, u: &Unit) -> bool {
        self.stationary_guards
            .as_ref()
            .is_some_and(|kinds| kinds.contains(&u.kind))
    }

    /// Resolve the range-only second weapon of dogs and drones for attack-move.
    pub fn configure_attack_move_ranges(&mut self, kinds: &[String], rules: &Rules) {
        self.attack_move_ranges = (!self.uses_legacy_kernels()).then(|| {
            types(kinds, rules)
                .into_iter()
                .filter(|&(kind, _)| self.hunts(kind))
                .filter_map(|(kind, t)| {
                    let weapon = rules.weapons.get(t.secondary.as_deref()?)?;
                    let range = i32::try_from(weapon.range?.to_leptons()).ok()?;
                    (weapon.never_use && (1..=MAX_WEAPON_RANGE).contains(&range))
                        .then_some((kind, Fix::from_raw(range)))
                })
                .collect()
        });
    }

    pub fn uses_attack_move_ranges(&self) -> bool {
        self.attack_move_ranges.is_some()
    }

    pub(crate) fn validate_attack_move_ranges(&self) -> Result<(), SaveError> {
        require(
            self.attack_move_ranges.as_ref().is_none_or(|ranges| {
                !self.uses_legacy_kernels()
                    && ranges.iter().all(|(&kind, range)| {
                        self.hunts(kind) && (1..=MAX_WEAPON_RANGE).contains(&range.raw())
                    })
            }),
            "invalid attack-move ranges",
        )
    }

    pub(crate) fn in_attack_move_range(
        &self,
        u: &Unit,
        reach: &Reach<'_>,
        (dx, dy): (Fix, Fix),
    ) -> bool {
        reach.in_range
            || (!reach.too_close
                && self.attack_move_ranges.as_ref().is_some_and(|ranges| {
                    ranges
                        .get(&u.kind)
                        .is_some_and(|&range| weapon_reaches(dx, dy, range, false))
                }))
    }

    fn can_keep_guard_target(&self, u: &Unit, target: &crate::TargetInfo) -> bool {
        let Some((mode, w)) = self.armament(u).filter(|(_, w)| w.damage > 0) else {
            return false;
        };
        self.targeting(u, mode, &w)(target.pos, target.class).is_some_and(|reach| {
            let delta = (target.pos.0 - u.x, target.pos.1 - u.y);
            let near = if u.stationary_attack {
                reach.in_range
            } else {
                self.in_attack_move_range(u, &reach, delta)
            };
            near && !self.wall_blocks_aim(u, target.pos, target.class.air, *reach.weapon)
        })
    }

    /// Look up the available slots once per shooter. A dual-weapon
    /// launcher still selects its slot separately for every candidate.
    pub(crate) fn targeting<'a>(
        &'a self,
        u: &'a Unit,
        mode: Option<u8>,
        weapon: &'a WeaponSpec,
    ) -> impl Fn((Fix, Fix), TargetClass) -> Option<Reach<'a>> + Copy + 'a {
        let tables = self.tables_for(u);
        let launchers = tables.launchers.get(u, mode);
        let limits = tables.minimum_ranges.0.get(&u.kind);
        let profile = tables.target_rules.get(u.kind);
        let pair = self.gattling_pair(u, self.rank(u));
        let takes_minds = self.takes_minds(u);
        let naval = self.naval.limits(u.kind);
        let bunker_bonus = self.bunker_range_bonus(u.id);
        move |to, target| {
            let air = target.air;
            let (mode, weapon) = match pair {
                Some(pair) => pair[usize::from(air)].map(|(slot, w)| (Some(slot), w))?,
                None => (mode, weapon),
            };
            let launcher = launchers.filter(|l| l.targets(self, to));
            let secondary = u.stance.is_some() || launcher.is_some_and(|l| l.secondary);
            let (weapon, secondary) = crate::targets::Profile::select(
                profile,
                mode,
                secondary,
                launcher.map_or(weapon, |l| &l.weapon),
                air,
            )
            // The second weapon of a controller is its deployed wave.
            .filter(|(_, secondary)| !(takes_minds && *secondary))?;
            let (weapon, secondary) = match naval.filter(|_| !air) {
                Some(naval) => naval.select(
                    mode,
                    secondary,
                    u.stance.is_some(),
                    takes_minds,
                    weapon,
                    profile,
                    target,
                )?,
                None => (weapon, secondary),
            };
            let armour = target
                .armour
                .filter(|_| !air && mode.is_none() && !secondary && launcher.is_none());
            let (weapon, secondary) = match armour {
                Some(armour) => crate::targets::Profile::against_armour(profile, weapon, armour)?,
                None => (weapon, secondary),
            };
            let minimum = limits.map_or(0, |l| l.minimum(mode, secondary));
            let (dx, dy) = (to.0 - u.x, to.1 - u.y);
            // The boundary is inclusive, even at a fractional cell.
            let too_close = minimum > 0
                && dx.raw().unsigned_abs() < minimum as u32
                && dy.raw().unsigned_abs() < minimum as u32
                && crate::dist2(dx, dy) < i64::from(minimum).pow(2);
            let range = if bunker_bonus > 0 {
                Fix::from_raw(
                    weapon
                        .range
                        .raw()
                        .saturating_add(bunker_bonus)
                        .min(MAX_WEAPON_RANGE),
                )
            } else {
                weapon.range
            };
            Some(Reach {
                launcher: launcher.filter(|l| l.secondary == secondary),
                mode,
                weapon,
                secondary,
                min_range: minimum,
                too_close,
                in_range: !too_close && weapon_reaches(dx, dy, range, self.rng.is_legacy()),
            })
        }
    }

    pub(super) fn rejects_target(&self, u: &Unit, target: crate::TargetInfo) -> bool {
        let tables = self.tables_for(u);
        (tables.minimum_ranges.0.contains_key(&u.kind)
            || tables.target_rules.get(u.kind).is_some()
            || !self.naval.empty())
            && self.armament(u).is_some_and(|(mode, w)| {
                self.targeting(u, mode, &w)(target.pos, target.class).is_none_or(|r| r.too_close)
            })
    }

    /// Release a stale attack before acquisition so a guard can resume
    /// its route or choose another hostile in the same tick.
    pub(crate) fn clear_invalid_target(&mut self, index: usize) {
        let u = &self.units[index];
        let Some(id) = u.attack else { return };
        // Removal and deployment can retire an ID without a death event.
        let limited_guard =
            u.stationary_attack || (self.uses_attack_move_ranges() && u.guard.is_some());
        if self
            .target_info(id)
            .map_or(self.uses_field_timing() || limited_guard, |t| {
                if limited_guard {
                    !self.can_keep_guard_target(u, &t)
                } else {
                    self.rejects_target(u, t)
                }
            })
            || !self.weapon_accepts(u, id, true)
        {
            let u = &mut self.units[index];
            let uid = u.id;
            u.abandon_target();
            u.drive_turn = None;
            self.walls.ordered_hunters.remove(&uid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_move_resumes_when_a_retreating_target_leaves_range() {
        use crate::{terrain::Loco, Command, Event, TerrainGrid, OWNER_ENEMY, OWNER_PLAYER};

        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 26, 18));
        let rules = Rules::load(&Default::default(), &Default::default());
        let setup = sim.setup_fingerprint_bytes().unwrap();
        let earlier_hash = sim.state_hash();
        sim.configure_attack_move_ranges(&[], &rules);
        assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
        assert_ne!(sim.state_hash(), earlier_hash);
        let (x, y) = crate::garrison::centre((3, 3));
        let end = crate::garrison::centre((3, 13));
        let gun = WeaponSpec {
            source: None,
            damage: 1,
            rof_ticks: 4,
            range: Fix::from_int(3),
            projectile_speed: Fix::ZERO,
            verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
        };
        let spawn = |x, weapon| Command::Spawn {
            kind: 0,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::ONE,
            hp: 200,
            armor: 0,
            weapon,
        };
        sim.step(&[
            spawn(x, Some(gun)),
            spawn(x + gun.range, None),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
            Command::AttackMove {
                id: 1,
                x: end.0,
                y: end.1,
            },
        ]);
        assert!(sim.drain_events().iter().any(|e| matches!(
            e,
            Event::Fired {
                shooter: 1,
                target: 2,
                ..
            }
        )));
        assert_eq!(sim.units()[0].attack, Some(2));
        sim.step(&[Command::Move {
            id: 2,
            x: Fix::from_int(23),
            y,
        }]);
        assert!(!weapon_reaches(
            sim.units()[1].x - x,
            Fix::ZERO,
            gun.range,
            false
        ));
        let bytes = sim.save_bytes().unwrap();
        let mut resumed = Sim::from_save_bytes(&bytes).unwrap();
        let mut direct = resumed.clone();
        direct.step(&[Command::Attack { id: 1, target: 2 }]);
        assert_eq!(direct.units()[0].attack, Some(2));
        assert!(direct.units()[0].guard.is_none());
        assert!(direct.units()[0].x > x);

        let mut earlier = resumed.clone();
        earlier.attack_move_ranges = None;
        let earlier_bytes = earlier.save_bytes().unwrap();
        let mut earlier = Sim::from_save_bytes(&earlier_bytes).unwrap();
        assert_eq!(earlier.save_bytes().unwrap(), earlier_bytes);
        earlier.step(&[]);
        assert_eq!(earlier.units()[0].attack, Some(2));
        assert_eq!(earlier.units()[0].guard, Some(end));
        assert!(earlier.units()[0].x > x);
        eprintln!("direct attack and the earlier save still pursue the retreating tank");

        sim.step(&[]);
        resumed.step(&[]);
        assert_eq!(resumed.state_hash(), sim.state_hash());
        assert_eq!(resumed.drain_events(), sim.drain_events());
        let gunner = &sim.units()[0];
        assert_eq!(
            gunner.attack,
            None,
            "tick {} kept chasing the retreating tank",
            sim.tick()
        );
        assert_eq!(gunner.target, Some(end));
        assert_eq!(gunner.guard, Some(end));
        assert_eq!(gunner.x, x);
        assert!(gunner.y > y);
        eprintln!(
            "tick {}: target dropped and gunner resumed the held destination",
            sim.tick()
        );
    }

    #[test]
    fn save_rejects_empty_or_unbounded_firing_limits() {
        for limits in [
            Limits::default(),
            Limits {
                primary: -1,
                ..Default::default()
            },
            Limits {
                secondary: MAX_WEAPON_RANGE + 1,
                ..Default::default()
            },
            Limits {
                numbered: [(64, 256)].into(),
                ..Default::default()
            },
            Limits {
                numbered: [(0, 0)].into(),
                ..Default::default()
            },
        ] {
            let mut sim = Sim::new(1);
            sim.minimum_ranges.0.insert(1, limits);
            assert!(sim.save_bytes().is_err());
        }
    }
}

#[cfg(test)]
mod guard_approach_tests {
    use super::*;
    use crate::{garrison::centre, terrain::Loco, Command, Event, TerrainGrid};

    fn encounter(stationary: Option<&str>, destination: Option<(Fix, Fix)>) -> (Sim, (Fix, Fix)) {
        let mut sim = Sim::new(42);
        sim.set_terrain(TerrainGrid::new(0, 0, 26, 18));
        if let Some(flag) = stationary {
            let rules = Rules::load(
                &yr_formats::IniFile::parse(&format!(
                    "[VehicleTypes]\n0=Guard\n1=Runner\n[Guard]\n{flag}\n",
                )),
                &Default::default(),
            );
            let setup = sim.setup_fingerprint_bytes().unwrap();
            sim.configure_stationary_guards(&["Guard".into(), "Runner".into()], &rules);
            assert_eq!(sim.setup_fingerprint_bytes().unwrap(), setup);
        }
        let (x, y) = centre((3, 3));
        let gun = WeaponSpec {
            source: None,
            damage: 1,
            rof_ticks: 4,
            range: Fix::from_int(3),
            projectile_speed: Fix::ZERO,
            verses: [yr_rules::Decimal::ONE; crate::combat::ARMOR_COUNT],
        };
        let spawn = |kind, x, weapon| Command::Spawn {
            kind,
            x,
            y,
            loco: Loco::Track,
            speed: Fix::ONE,
            hp: 200,
            armor: 0,
            weapon,
        };
        let mut commands = vec![
            spawn(0, x, Some(gun)),
            spawn(1, x + gun.range, None),
            Command::AssignOwner {
                id: 1,
                owner: crate::OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: crate::OWNER_ENEMY,
            },
        ];
        if let Some((x, y)) = destination {
            commands.push(Command::AttackMove { id: 1, x, y });
        }
        sim.step(&commands);
        assert!(sim.drain_events().iter().any(|event| matches!(
            event,
            Event::Fired {
                shooter: 1,
                target: 2,
                ..
            }
        )));
        assert_eq!(sim.units()[0].attack, Some(2));
        sim.step(&[Command::Move {
            id: 2,
            x: Fix::from_int(22),
            y,
        }]);
        assert!(sim.units()[1].x - x > gun.range);
        (sim, (x, y))
    }

    #[test]
    fn stationary_guard_fires_then_drops_a_retreating_target() {
        let (mut sim, origin) = encounter(Some("CanApproachTarget=no"), None);
        assert!(sim.units()[0].stationary_attack);
        let save = sim.save_bytes().unwrap();
        let mut restored = Sim::from_save_bytes(&save).unwrap();
        assert_eq!(restored.save_bytes().unwrap(), save);
        assert_eq!(restored.state_hash(), sim.state_hash());

        let mut ordered = restored.clone();
        ordered.step(&[Command::Attack { id: 1, target: 2 }]);
        assert_eq!(ordered.units()[0].attack, Some(2));
        assert!(!ordered.units()[0].stationary_attack);
        assert!(ordered.units()[0].x > origin.0);

        sim.drain_events();
        sim.step(&[]);
        restored.step(&[]);
        let guard = &sim.units()[0];
        assert_eq!(
            guard.attack,
            None,
            "tick {} kept the retreating target",
            sim.tick()
        );
        assert_eq!(
            (guard.x, guard.y),
            origin,
            "tick {} moved the guard",
            sim.tick()
        );
        assert_eq!(restored.state_hash(), sim.state_hash());
        assert_eq!(restored.drain_events(), sim.drain_events());
        eprintln!(
            "tick {}: idle guard dropped the target and held its cell, direct order pursued",
            sim.tick()
        );
    }

    #[test]
    fn stationary_guard_resumes_attack_move_and_default_kinds_keep_pursuit() {
        let destination = centre((3, 13));
        let (mut sim, origin) = encounter(Some("CanApproachTarget=no"), Some(destination));
        sim.step(&[]);
        let guard = &sim.units()[0];
        assert!(guard.attack.is_none());
        assert_eq!(guard.guard, Some(destination));
        assert_eq!(guard.x, origin.0);
        assert!(guard.y > origin.1);
        eprintln!(
            "tick {}: stationary guard resumed its attack-move destination",
            sim.tick()
        );

        for setting in [None, Some(""), Some("CanApproachTarget=yes")] {
            let (sim, origin) = encounter(setting, None);
            assert!(!sim.units()[0].stationary_attack);
            let save = sim.save_bytes().unwrap();
            let mut restored = Sim::from_save_bytes(&save).unwrap();
            assert_eq!(restored.save_bytes().unwrap(), save);
            assert_eq!(restored.state_hash(), sim.state_hash());
            restored.step(&[]);
            assert_eq!(restored.units()[0].attack, Some(2));
            assert!(restored.units()[0].x > origin.0);
        }
        eprintln!("tick 3: old save, default rule and explicit yes still pursued");
    }
}
