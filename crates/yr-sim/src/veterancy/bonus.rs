//! What a rank changes. Each listed ability applies one factor, once.
use super::{Rank, Veterancy, MAX_RATIO};
use crate::{hash::Hasher, save::MAX_STAT, Fix, Sim, Unit, WeaponSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules, TechnoKind};

const FIREPOWER: u8 = 1;
const STRONGER: u8 = 2;
const FASTER: u8 = 4;
const ROF: u8 = 8;
const SELF_HEAL: u8 = 16;
/// `SIGHT` is absent because `VeteranSight=0.0` means no change.
const ABILITIES: [(&str, u8); 5] = [
    ("FIREPOWER", FIREPOWER),
    ("STRONGER", STRONGER),
    ("FASTER", FASTER),
    ("ROF", ROF),
    ("SELF_HEAL", SELF_HEAL),
];
const ALL: u8 = 31;
const HEALED: i64 = 1;
pub(crate) const MAX_SPEED: i64 = 1 << 24;

/// Resolved with the match. A save with ranks but without this table keeps
/// its markers and changes no numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Bonuses {
    combat: Decimal,
    armor: Decimal,
    speed: Decimal,
    rof: Decimal,
    /// Ticks between healing steps. Zero never heals.
    heal_ticks: u32,
    /// Abilities of a veteran and of an elite, which has both lists.
    kinds: BTreeMap<u16, [u8; 2]>,
}

/// All bonuses round here. The fraction is dropped, but a shot, a hit, a
/// delay or a step that was not zero never becomes zero.
pub(crate) fn scaled(value: i64, by: Decimal, over: Decimal) -> i64 {
    let n = i128::from(value) * i128::from(by.units()) / i128::from(over.units());
    let n = n.clamp(-i128::from(MAX_STAT), i128::from(MAX_STAT)) as i64;
    if n == 0 {
        value.signum()
    } else {
        n
    }
}

fn mask(names: &[String]) -> u8 {
    let known = |n: &String| ABILITIES.iter().find(|(id, _)| n.eq_ignore_ascii_case(id));
    names
        .iter()
        .filter_map(known)
        .fold(0, |all, (_, a)| all | a)
}

impl Bonuses {
    fn load(kinds: &[String], rules: &Rules, table: &Veterancy) -> Option<Self> {
        let g = &rules.globals;
        // An absent or unusable factor changes nothing.
        let usable = |v: &Decimal| *v > Decimal::ZERO && *v <= MAX_RATIO;
        let factor = |v: Option<Decimal>| v.filter(usable).unwrap_or(Decimal::ONE);
        // Minutes at 900 ticks each, rounded up like a structure's repairs.
        let heal = g.repair_rate.map_or(0, |v| i128::from(v.units()) * 900);
        let kinds: BTreeMap<_, _> = (kinds.iter().enumerate())
            .filter_map(|(i, name)| {
                let (kind, t) = (u16::try_from(i).ok()?, rules.techno(name)?);
                let veteran = mask(&t.veteran_abilities);
                let elite = veteran | mask(&t.elite_abilities);
                // No installed structure lists any.
                let gains = table.trainable.contains(&kind) && t.kind != TechnoKind::Building;
                (gains && elite != 0).then_some((kind, [veteran, elite]))
            })
            .collect();
        (!kinds.is_empty()).then(|| Self {
            combat: factor(g.veteran_combat),
            armor: factor(g.veteran_armor),
            speed: factor(g.veteran_speed),
            rof: factor(g.veteran_rof),
            heal_ticks: u32::try_from((heal + 999_999) / 1_000_000).unwrap_or(0),
            kinds,
        })
    }

    pub(super) fn valid(&self, table: &Veterancy) -> bool {
        [self.combat, self.armor, self.speed, self.rof]
            .iter()
            .all(|v| *v > Decimal::ZERO && *v <= MAX_RATIO)
            && !self.kinds.is_empty()
            && self.kinds.iter().all(|(kind, &[veteran, elite])| {
                table.trainable.contains(kind)
                    && elite != 0
                    && elite <= ALL
                    && veteran & elite == veteran
            })
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"BONUSES1"));
        for factor in [self.combat, self.armor, self.speed, self.rof] {
            h.write_i64(factor.units());
        }
        h.write_u64(self.heal_ticks.into());
        h.write_u64(self.kinds.len() as u64);
        for (&kind, &[veteran, elite]) in &self.kinds {
            h.write_u64(kind.into());
            h.write_u64(veteran.into());
            h.write_u64(elite.into());
        }
    }
}

impl Veterancy {
    /// The factors, if this unit's rank has the ability. A rookie without a
    /// kill stops at the first comparison.
    fn with(&self, u: &Unit, ability: u8) -> Option<&Bonuses> {
        if u.experience == 0 || self.bonuses.is_none() {
            return None;
        }
        self.gained(u.kind, self.rank(u.kind, u.experience), ability)
    }

    fn gained(&self, kind: u16, rank: Rank, ability: u8) -> Option<&Bonuses> {
        let b = self.bonuses.as_ref()?;
        let [veteran, elite] = *b.kinds.get(&kind)?;
        let held = match rank {
            Rank::Rookie => 0,
            Rank::Veteran => veteran,
            Rank::Elite => elite,
        };
        (held & ability != 0).then_some(b)
    }

    /// The weapon as this unit fires it now. The result is fixed for the shot.
    pub(crate) fn armed(&self, u: &Unit, w: WeaponSpec) -> WeaponSpec {
        if u.experience == 0 {
            return w;
        }
        self.armed_at(u.kind, self.rank(u.kind, u.experience), w)
    }

    /// The weapon as a unit of this kind and rank fires it.
    pub(crate) fn armed_at(&self, kind: u16, rank: Rank, mut w: WeaponSpec) -> WeaponSpec {
        if let Some(b) = self.gained(kind, rank, FIREPOWER) {
            w.damage = scaled(w.damage, b.combat, Decimal::ONE);
        }
        if let Some(b) = self.gained(kind, rank, ROF) {
            w.rof_ticks = scaled(w.rof_ticks.into(), b.rof, Decimal::ONE) as u32;
        }
        w
    }

    /// Whether a rank of this kind has `FIREPOWER`. An elite keeps what a
    /// veteran has.
    pub(crate) fn boosts(&self, kind: u16) -> bool {
        self.bonuses
            .as_ref()
            .and_then(|b| b.kinds.get(&kind))
            .is_some_and(|&[_, elite]| elite & FIREPOWER != 0)
    }

    /// The same weapon in the hands of that rank.
    pub(crate) fn boosted(&self, kind: u16, w: WeaponSpec) -> Option<WeaponSpec> {
        let b = self.bonuses.as_ref().filter(|_| self.boosts(kind))?;
        Some(WeaponSpec {
            damage: scaled(w.damage, b.combat, Decimal::ONE),
            ..w
        })
    }

    /// What a hit takes from this unit, after the warhead and any falloff.
    pub(crate) fn absorbed(&self, u: &Unit, damage: i64) -> i64 {
        self.with(u, STRONGER)
            .map_or(damage, |b| scaled(damage, Decimal::ONE, b.armor))
    }

    /// Top speed on open ground.
    pub(crate) fn speed(&self, u: &Unit) -> Fix {
        self.with(u, FASTER).map_or(u.speed, |b| {
            let raw = scaled(u.speed.raw().into(), b.speed, Decimal::ONE);
            Fix::from_raw(raw.min(MAX_SPEED) as i32)
        })
    }
}

impl Sim {
    /// New matches only, after the rank table and before the blast profiles.
    /// Saves from before this keep ranks as a marker.
    pub fn configure_rank_bonuses(&mut self, kinds: &[String], rules: &Rules) {
        debug_assert!(self.blasts.empty(), "blast profiles depend on the bonuses");
        self.veterancy.bonuses = Bonuses::load(kinds, rules, &self.veterancy);
    }

    pub fn grants_rank_bonuses(&self) -> bool {
        self.veterancy.bonuses.is_some()
    }

    /// Units on the field heal together on the match clock, which needs no
    /// timer in the save.
    pub(crate) fn rank_heal_phase(&mut self) {
        let table = &self.veterancy;
        let rank_period = table.bonuses.as_ref().map_or(0, |b| b.heal_ticks);
        let innate_period = self.radiation.heal_ticks();
        let rank_due = rank_period > 0 && (self.tick + 1).is_multiple_of(rank_period.into());
        let innate_due = innate_period > 0 && (self.tick + 1).is_multiple_of(innate_period.into());
        if !rank_due && !innate_due {
            return;
        }
        for u in &mut self.units {
            if !(1..u.max_hp).contains(&u.hp) {
                continue;
            }
            let by_rank = rank_due && table.with(u, SELF_HEAL).is_some();
            let by_type = innate_due && self.radiation.self_heals(u.kind);
            if by_rank || by_type {
                u.hp = (u.hp + HEALED).min(u.max_hp);
            }
        }
        for b in &mut self.buildings {
            if innate_due && (1..b.max_hp).contains(&b.hp) && self.radiation.self_heals(b.kind) {
                b.hp = (b.hp + HEALED).min(b.max_hp);
            }
        }
    }
}
