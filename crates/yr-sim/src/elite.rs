//! The weapons an elite fires. A type with elite names gets a second set of
//! the weapon tables, built by the same code from the same type with those
//! names in place. The rank of a unit picks the set, so every question about
//! its weapon has one answer.
use crate::{
    blast::{Blasts, Key},
    burst::Bursts,
    combat::{types, OCCUPANT, PRIMARY, SECONDARY},
    garrison::resolve_weapon,
    hash::Hasher,
    launcher::Launchers,
    reach::MinimumRanges,
    save::{require, SaveError},
    targets::TargetRules,
    transport::gunner::supported,
    veterancy::Rank,
    Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind, TechnoType};

const RANKS: [Rank; 3] = [Rank::Rookie, Rank::Veteran, Rank::Elite];

/// Resolved with the match. A save without it keeps the ordinary weapons.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Elites {
    /// Each kind with an elite weapon, and what it holds in every slot it
    /// can fire from. The slots without an elite name are here too.
    weapons: BTreeMap<u16, BTreeMap<u8, WeaponSpec>>,
    pub(crate) tables: Arsenal,
    /// Elite missile payloads are included in this table. Older saves
    /// omit the flag and keep their ordinary missiles.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) missiles: bool,
}

/// The same tables the match keeps for ordinary weapons.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Arsenal {
    #[serde(default, skip_serializing_if = "Launchers::empty")]
    pub(crate) launchers: Launchers,
    #[serde(default, skip_serializing_if = "MinimumRanges::empty")]
    minimum_ranges: MinimumRanges,
    #[serde(default, skip_serializing_if = "Bursts::empty")]
    bursts: Bursts,
    #[serde(default, skip_serializing_if = "TargetRules::empty")]
    target_rules: TargetRules,
    #[serde(default, skip_serializing_if = "Blasts::empty")]
    pub(crate) blasts: Blasts,
}

/// The set that applies to one unit or one shot.
#[derive(Clone, Copy)]
pub(crate) struct Tables<'a> {
    pub(crate) elite: bool,
    pub(crate) launchers: &'a Launchers,
    pub(crate) minimum_ranges: &'a MinimumRanges,
    pub(crate) bursts: &'a Bursts,
    pub(crate) target_rules: &'a TargetRules,
    blasts: &'a Blasts,
}

impl Elites {
    pub(crate) fn has_weapon(&self, kind: u16, slot: u8) -> bool {
        self.weapons
            .get(&kind)
            .is_some_and(|slots| slots.contains_key(&slot))
    }
}

impl Tables<'_> {
    fn keyed(self, key: Option<Key>) -> Option<Key> {
        key.map(|k| if self.elite { k.for_elite() } else { k })
    }

    pub(crate) fn blast(
        self,
        kind: u16,
        mode: Option<u8>,
        secondary: bool,
        w: WeaponSpec,
    ) -> Option<Key> {
        self.keyed(self.blasts.key(kind, mode, secondary, w))
    }

    pub(crate) fn occupant_blast(self, kind: u16, w: WeaponSpec) -> Option<Key> {
        self.keyed(self.blasts.occupant(kind, w))
    }
}

/// The type as an elite carries it, or none if no weapon changes. An elite
/// name only replaces a weapon the slot already has. One that cannot fire
/// here leaves the ordinary weapon in place.
pub fn elite_type(rules: &Rules, t: &TechnoType) -> Option<TechnoType> {
    let resolved = |id: &String| {
        WeaponSpec::trigger(rules, id)?;
        WeaponSpec::from_rules(rules, id)
    };
    let hurts = |id: &String| resolved(id).is_some_and(|w| w.hurts());
    let stands_in = |old: &String, new: &String| {
        !new.eq_ignore_ascii_case(old) && resolved(new).is_some() && (hurts(new) || !hurts(old))
    };
    let mut elite = t.clone();
    for (slot, name) in [
        (&mut elite.primary, &t.elite_primary),
        (&mut elite.secondary, &t.elite_secondary),
    ] {
        if let (Some(old), Some(new)) = (slot, name) {
            if stands_in(old, new) {
                old.clone_from(new);
            }
        }
    }
    for (n, old) in &mut elite.weapons {
        if let Some(new) = t.elite_weapons.get(n).filter(|new| stands_in(old, new)) {
            old.clone_from(new);
        }
    }
    // `EliteOccupyWeapon` defaults to `ElitePrimary`. A type without an
    // `OccupyWeapon` gets there through its first weapon.
    let window = |id: &&String| resolve_weapon(rules, id).is_some();
    let first = (elite.primary.as_ref())
        .filter(|&id| t.occupy_weapon.is_some() && t.primary.as_ref() != Some(id));
    let named = (t.elite_occupy_weapon.as_ref().filter(window))
        .or(first.filter(window))
        .cloned();
    let ordinary = t.occupy_weapon.as_ref().or(t.primary.as_ref());
    if ordinary.is_some_and(|id| window(&id)) {
        if named.is_some() {
            elite.occupy_weapon = named;
        } else if elite.occupy_weapon.is_none() && !elite.primary.iter().any(|id| window(&id)) {
            elite.occupy_weapon.clone_from(&t.primary);
        }
    }
    (elite != *t).then_some(elite)
}

impl Elites {
    pub(crate) fn empty(&self) -> bool {
        self.weapons.is_empty() && self.tables.kinds().next().is_none() && !self.missiles
    }

    fn has_kind(&self, kind: u16) -> bool {
        self.weapons.contains_key(&kind)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"ELITEGUN"));
        h.write_u64(self.weapons.len() as u64);
        for (&kind, slots) in &self.weapons {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for (&slot, w) in slots {
                h.write_u64(slot.into());
                w.hash(h);
            }
        }
        let t = &self.tables;
        t.launchers.hash(h);
        t.minimum_ranges.hash(h);
        t.bursts.hash(h);
        t.target_rules.hash(h);
        t.blasts.hash(h);
        if self.missiles {
            h.write_u64(u64::from_be_bytes(*b"ELITEMSL"));
        }
    }
}

impl Arsenal {
    fn kinds(&self) -> impl Iterator<Item = &u16> {
        (self.launchers.kinds())
            .chain(self.minimum_ranges.kinds())
            .chain(self.bursts.kinds())
            .chain(self.target_rules.kinds())
            .chain(self.blasts.kinds())
    }
}

impl Sim {
    /// Install after the ordinary and elite weapon tables. Old saves omit
    /// these profiles and keep their original targeting.
    pub fn configure_armour_weapons(&mut self, kinds: &[String], rules: &Rules) {
        if self.uses_legacy_kernels() {
            return;
        }
        for (kind, t) in types(kinds, rules) {
            self.target_rules.configure_armour(kind, t, rules);
            if self.elites.has_kind(kind) {
                let elite = elite_type(rules, t);
                self.elites.tables.target_rules.configure_armour(
                    kind,
                    elite.as_ref().unwrap_or(t),
                    rules,
                );
            }
        }
    }

    pub fn uses_armour_weapons(&self) -> bool {
        self.target_rules.has_armour() || self.elites.tables.target_rules.has_armour()
    }

    /// New matches only, after the ranks, garrisons and transports.
    pub fn configure_elite_weapons(&mut self, kinds: &[String], rules: &Rules) {
        let named: Vec<_> = types(kinds, rules)
            .into_iter()
            // No installed structure is promoted with a gun of its own.
            .filter(|(kind, t)| {
                t.kind != TechnoKind::Building && self.veterancy.makes_elites(*kind)
            })
            .filter_map(|(kind, t)| Some((kind, elite_type(rules, t)?)))
            .collect();
        let weapons: BTreeMap<_, _> = (named.iter())
            .map(|(kind, t)| (*kind, self.elite_slots(*kind, t, rules)))
            .filter(|(_, slots)| !slots.is_empty())
            .collect();
        let types: Vec<_> = (named.iter())
            .filter(|(kind, _)| weapons.contains_key(kind))
            .map(|(kind, t)| (*kind, t))
            .collect();
        let occupant = |kind| weapons.get(&kind)?.get(&OCCUPANT).copied();
        let tables = Arsenal {
            launchers: Launchers::load(&types, rules, false),
            minimum_ranges: MinimumRanges::load(&types, rules),
            bursts: Bursts::load(&types, rules),
            target_rules: TargetRules::load(&types, rules),
            blasts: Blasts::load(&types, rules, &self.veterancy, occupant, false),
        };
        self.elites = Elites {
            weapons,
            tables,
            missiles: false,
        };
    }

    /// New matches only, after the weapon tables. A type whose launcher
    /// carries elite missile values is included in the same elite table.
    /// With elite weapons off, only those missile payloads are included.
    /// A type that has only a secondary launcher is not supported.
    pub fn configure_elite_missiles(&mut self, kinds: &[String], rules: &Rules) {
        let mut named = Vec::new();
        let mut fires_missile = Vec::new();
        for (kind, t) in types(kinds, rules) {
            if t.kind == TechnoKind::Building || !self.veterancy.makes_elites(kind) {
                continue;
            }
            let armed = self.elites.has_kind(kind);
            let elite = elite_type(rules, t).filter(|_| armed);
            let elite = elite.unwrap_or_else(|| t.clone());
            let fires = [&elite.primary, &elite.secondary]
                .into_iter()
                .flatten()
                .filter_map(|id| rules.weapons.get(id))
                .any(yr_rules::WeaponType::has_elite_missile);
            if !armed && !fires {
                continue;
            }
            if fires {
                fires_missile.push(kind);
            }
            named.push((kind, elite));
        }
        let weapons: BTreeMap<_, _> = (named.iter())
            .map(|(kind, t)| (*kind, self.elite_slots(*kind, t, rules)))
            .filter(|(_, slots)| !slots.is_empty())
            .collect();
        let types: Vec<_> = (named.iter())
            .filter(|(kind, _)| weapons.contains_key(kind))
            .map(|(kind, t)| (*kind, t))
            .collect();
        let occupant = |kind| weapons.get(&kind)?.get(&OCCUPANT).copied();
        let tables = Arsenal {
            launchers: Launchers::load(&types, rules, true),
            minimum_ranges: MinimumRanges::load(&types, rules),
            bursts: Bursts::load(&types, rules),
            target_rules: TargetRules::load(&types, rules),
            blasts: Blasts::load(&types, rules, &self.veterancy, occupant, true),
        };
        let missiles = fires_missile.iter().any(|kind| weapons.contains_key(kind));
        self.elites = Elites {
            weapons,
            tables,
            missiles,
        };
    }

    /// Each slot as the ordinary table for it resolves a weapon.
    fn elite_slots(&self, kind: u16, t: &TechnoType, rules: &Rules) -> BTreeMap<u8, WeaponSpec> {
        let first = (t.primary.as_ref()).and_then(|id| WeaponSpec::trigger(rules, id));
        // The other uses of a second weapon keep it in their own table.
        let deployed = (t.secondary.as_ref().filter(|_| t.firing_stance.is_some()))
            .and_then(|id| WeaponSpec::from_rules(rules, id))
            .filter(WeaponSpec::hurts);
        let window = (self.garrison_fire_rules())
            .filter(|r| r.occupant_weapon(kind).is_some())
            .and(t.occupy_weapon.as_ref().or(t.primary.as_ref()))
            .and_then(|id| resolve_weapon(rules, id));
        let numbered = (t.weapons.iter())
            .filter(|(&mode, _)| {
                self.numbered_weapon(kind, mode).is_some()
                    || (mode == 0 && self.charge_turrets.weapon(kind).is_some())
            })
            .map(|(&mode, id)| (mode, WeaponSpec::from_rules(rules, id).filter(supported)));
        [(PRIMARY, first), (SECONDARY, deployed), (OCCUPANT, window)]
            .into_iter()
            .chain(numbered)
            .filter_map(|(slot, w)| Some((slot, w?)))
            .collect()
    }

    pub fn arms_elites(&self) -> bool {
        !self.elites.empty()
    }

    pub fn arms_elite_missiles(&self) -> bool {
        self.elites.missiles
    }

    /// The ordinary set, or the elite one if this kind has it.
    pub(crate) fn tables(&self, kind: u16, elite: bool) -> Option<Tables<'_>> {
        if !elite {
            return Some(Tables {
                elite,
                launchers: &self.launchers,
                minimum_ranges: &self.minimum_ranges,
                bursts: &self.bursts,
                target_rules: &self.target_rules,
                blasts: &self.blasts,
            });
        }
        let table = self.elites.has_kind(kind).then_some(&self.elites.tables)?;
        Some(Tables {
            elite,
            launchers: &table.launchers,
            minimum_ranges: &table.minimum_ranges,
            bursts: &table.bursts,
            target_rules: &table.target_rules,
            blasts: &table.blasts,
        })
    }

    pub(crate) fn tables_at(&self, kind: u16, rank: Rank) -> Tables<'_> {
        self.tables(kind, rank == Rank::Elite)
            .or_else(|| self.tables(kind, false))
            .unwrap()
    }

    pub(crate) fn tables_for(&self, u: &Unit) -> Tables<'_> {
        self.tables_at(u.kind, self.rank(u))
    }

    /// The weapon this rank holds in a slot that has `ordinary`.
    pub(crate) fn issued(
        &self,
        kind: u16,
        rank: Rank,
        slot: u8,
        ordinary: WeaponSpec,
    ) -> WeaponSpec {
        (self.elite_weapon(kind, slot))
            .filter(|_| rank == Rank::Elite)
            .copied()
            .unwrap_or(ordinary)
    }

    pub(crate) fn elite_weapon(&self, kind: u16, slot: u8) -> Option<&WeaponSpec> {
        self.elites.weapons.get(&kind)?.get(&slot)
    }

    /// Ranks are never lost, so these are the ones a unit can have fired at.
    pub(crate) fn held_ranks(&self, u: &Unit) -> impl Iterator<Item = Rank> {
        let held = self.rank(u);
        RANKS.into_iter().filter(move |&rank| rank <= held)
    }

    /// The ranks at which this kind fires from that set of tables.
    pub(crate) fn ranks_with(&self, kind: u16, elite: bool) -> impl Iterator<Item = Rank> + '_ {
        (RANKS.into_iter()).filter(move |&rank| self.tables_at(kind, rank).elite == elite)
    }

    /// A shooter that has gone cannot be asked.
    pub(crate) fn fired_by_elite(&self, shooter: u32) -> bool {
        (self.ground_unit(shooter))
            .or_else(|| self.contained_units().find(|u| u.id == shooter))
            .is_none_or(|u| self.rank(u) == Rank::Elite)
    }

    pub(crate) fn validate_elites(&self) -> Result<(), SaveError> {
        let (weapons, tables) = (&self.elites.weapons, &self.elites.tables);
        if self.elites.missiles {
            require(!weapons.is_empty(), "elite missiles without weapons")?;
        }
        for (&kind, slots) in weapons {
            require(
                self.veterancy.makes_elites(kind) && !slots.is_empty(),
                "elite weapons without an elite",
            )?;
            for (&slot, w) in slots {
                crate::save::weapon(*w)?;
                let fires = match slot {
                    // Only bounded, like the weapon a unit carries itself.
                    PRIMARY => true,
                    SECONDARY => w.hurts(),
                    OCCUPANT => self
                        .garrison_fire_rules()
                        .is_some_and(|r| r.occupant_weapon(kind).is_some() && r.usable(w)),
                    mode => {
                        (self.numbered_weapon(kind, mode).is_some() && supported(w))
                            || (mode == 0
                                && self.charge_turrets.weapon(kind).is_some()
                                && w.hurts())
                    }
                };
                require(fires, "invalid elite weapon")?;
            }
        }
        require(
            tables.kinds().all(|kind| weapons.contains_key(kind)),
            "elite tables without a weapon",
        )?;
        if self.elites.missiles {
            // Without its launcher the elite fires the trigger, a shot for one
            // damage. Rules can change anything else about a launcher.
            for (&kind, slots) in weapons {
                require(
                    !(slots.get(&PRIMARY)).is_some_and(|w| self.launchers.triggered_by(w))
                        || tables.launchers.has_kind(kind),
                    "elite weapon without its launcher",
                )?;
            }
        }
        tables.launchers.validate()?;
        tables.minimum_ranges.validate()?;
        tables.bursts.validate()?;
        tables.target_rules.validate()?;
        tables.blasts.validate(&self.veterancy)
    }
}

#[cfg(test)]
mod missile_tests;
