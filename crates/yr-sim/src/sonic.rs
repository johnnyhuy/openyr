//! The Dolphin's `IsSonic=` weapon: no shot and no `Damage=`, only a wave
//! that takes `AmbientDamage=` from everything it passes.
use crate::{
    combat::{types, ARMOR_COUNT},
    hash::Hasher,
    save::{self, require, SaveError},
    Blow, Fix, ShotOrigin, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules};

/// Ticks a wave lasts. ModEnc's `IsSonic` page gives exactly 20 frames.
pub const WAVE_TICKS: u8 = 20;
/// How far a wave gets in that time, in leptons. The same page says that
/// sonic weapons do not normally fire over 8 cells.
const REACH: i64 = 8 * 256;
/// A thing this close to the line, in leptons, is on it.
const HALF_CELL: i64 = 128;
const MAX_WAVES: usize = 1 << 16;

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sonic {
    pub(crate) weapons: BTreeMap<u64, Song>,
    /// Kinds with `TypeImmune=yes`.
    immune: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) waves: Vec<Wave>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Song {
    pub(crate) ambient: i64,
    pub(crate) verses: [Decimal; ARMOR_COUNT],
    /// The warhead's `Sonic=yes` throws a parasite off.
    cures: bool,
}

/// One wave on its way.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wave {
    pub(crate) shooter: u32,
    kind: u16,
    owner: u8,
    pub(crate) weapon: u64,
    pub(crate) from: (Fix, Fix),
    pub(crate) to: (Fix, Fix),
    /// Zero for a shot at a point.
    pub(crate) target: u32,
    /// `AmbientDamage=` with the shooter's rank.
    pub(crate) damage: i64,
    pub(crate) age: u8,
}

/// A wave as a picture needs it.
#[derive(Debug, Clone, Copy)]
pub struct SonicWave {
    pub shooter: u32,
    pub owner: u8,
    pub from: (Fix, Fix),
    /// Where its front has got.
    pub tip: (Fix, Fix),
    /// Ticks since it was sent.
    pub age: u8,
}

impl Sonic {
    pub(crate) fn empty(&self) -> bool {
        self.weapons.is_empty()
    }

    pub(crate) fn sings(&self, weapon: Option<u64>) -> bool {
        weapon.is_some_and(|w| self.weapons.contains_key(&w))
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"SONIC001"));
        h.write_u64(self.weapons.len() as u64);
        for (&weapon, song) in &self.weapons {
            h.write_u64(weapon);
            h.write_i64(song.ambient);
            for verse in song.verses {
                h.write_u64(verse.units() as u64);
            }
            h.write_u64(song.cures.into());
        }
        h.write_u64(self.immune.len() as u64);
        for &kind in &self.immune {
            h.write_u64(kind.into());
        }
        h.write_u64(self.waves.len() as u64);
        for w in &self.waves {
            h.write_u64(w.shooter.into());
            h.write_u64(w.kind.into());
            h.write_u64(w.owner.into());
            h.write_u64(w.weapon);
            for value in [w.from.0, w.from.1, w.to.0, w.to.1] {
                h.write_i64(value.raw().into());
            }
            h.write_u64(w.target.into());
            h.write_i64(w.damage);
            h.write_u64(w.age.into());
        }
    }
}

/// The line a wave runs along.
struct Line {
    from: (i64, i64),
    way: (i64, i64),
    length: i64,
    /// How far the front has got.
    front: i64,
}

impl Line {
    fn new(w: &Wave) -> Option<Self> {
        let raw = |p: (Fix, Fix)| (i64::from(p.0.raw()), i64::from(p.1.raw()));
        let (from, to) = (raw(w.from), raw(w.to));
        let way = (to.0 - from.0, to.1 - from.1);
        let length = (way.0 * way.0 + way.1 * way.1).isqrt();
        (length > 0).then_some(Self {
            from,
            way,
            length,
            front: i64::from(w.age) * REACH / i64::from(WAVE_TICKS),
        })
    }

    fn tip(&self) -> (Fix, Fix) {
        let far = self.front.min(self.length);
        let at = |from: i64, way: i64| Fix::from_raw((from + way * far / self.length) as i32);
        (at(self.from.0, self.way.0), at(self.from.1, self.way.1))
    }

    /// Whether the front has gone by this point.
    fn passed(&self, x: Fix, y: Fix) -> bool {
        let (x, y) = (
            i64::from(x.raw()) - self.from.0,
            i64::from(y.raw()) - self.from.1,
        );
        let along = (x * self.way.0 + y * self.way.1) / self.length;
        let aside = (x * self.way.1 - y * self.way.0).abs() / self.length;
        along > 0 && along <= self.length + HALF_CELL && along < self.front && aside <= HALF_CELL
    }
}

impl Sim {
    pub(crate) fn configure_sonic(&mut self, kinds: &[String], rules: &Rules) {
        self.sonic = Sonic::default();
        for w in rules.weapons.iter() {
            if w.is_sonic != Some(true) {
                continue;
            }
            let Some(spec) = WeaponSpec::from_rules(rules, &w.id) else {
                continue;
            };
            let Some(source) = spec.source else {
                continue;
            };
            let warhead = w.warhead.as_deref().and_then(|w| rules.warheads.get(w));
            self.sonic.weapons.insert(
                source,
                Song {
                    ambient: w.ambient_damage.unwrap_or(0).clamp(0, 1 << 20),
                    verses: spec.verses,
                    cures: warhead.is_some_and(|w| w.sonic == Some(true)),
                },
            );
        }
        if !self.sonic.empty() {
            self.sonic.immune = (types(kinds, rules).into_iter())
                .filter(|(_, t)| t.type_immune)
                .map(|(kind, _)| kind)
                .collect();
        }
    }

    pub fn sonic_waves(&self) -> impl Iterator<Item = SonicWave> + '_ {
        self.sonic.waves.iter().map(|w| SonicWave {
            shooter: w.shooter,
            owner: w.owner,
            from: w.from,
            tip: Line::new(w).map_or(w.from, |line| line.tip()),
            age: w.age,
        })
    }

    /// Send a wave from unit `i` in place of a shot.
    pub(crate) fn send_wave(&mut self, i: usize, weapon: WeaponSpec, target: u32, to: (Fix, Fix)) {
        let Some(source) = weapon.source else {
            return;
        };
        let Some(song) = self.sonic.weapons.get(&source) else {
            return;
        };
        let u: &Unit = &self.units[i];
        let mut ambient = weapon;
        ambient.damage = song.ambient;
        let damage = self.veterancy.armed(u, ambient).damage;
        self.sonic.waves.push(Wave {
            shooter: u.id,
            kind: u.kind,
            owner: u.owner,
            weapon: source,
            from: (u.x, u.y),
            to,
            target,
            damage,
            age: 0,
        });
    }

    pub(crate) fn wave_phase(&mut self) {
        if self.sonic.waves.is_empty() {
            return;
        }
        let mut waves = std::mem::take(&mut self.sonic.waves);
        for wave in &mut waves {
            wave.age += 1;
            if let Some(to) = self.target_pos(wave.target) {
                wave.to = to;
            }
            self.strike_along(wave);
        }
        waves.retain(|w| w.age < WAVE_TICKS);
        self.sonic.waves = waves;
        self.reap_dead();
    }

    fn strike_along(&mut self, wave: &Wave) {
        let (Some(line), Some(&song)) = (Line::new(wave), self.sonic.weapons.get(&wave.weapon))
        else {
            return;
        };
        // A shooter that changes sides turns on those it swam with.
        let owner = (self.ground_unit(wave.shooter)).map_or(wave.owner, |u| u.owner);
        let spared = |u: &Unit| {
            u.kind == wave.kind && u.owner == owner && self.sonic.immune.contains(&u.kind)
        };
        let units: Vec<(u32, u8)> = (self.units.iter())
            .filter(|u| u.hp > 0 && u.id != wave.shooter && !u.is_airborne() && !spared(u))
            .filter(|u| line.passed(u.x, u.y))
            .map(|u| (u.id, u.armor))
            .collect();
        let half = Fix::from_raw(128);
        let buildings: Vec<(u32, u8)> = (self.buildings.iter())
            .filter(|b| b.hp > 0 && b.id != wave.shooter)
            .filter(|b| {
                (b.cell.0..b.cell.0 + b.size.0).any(|x| {
                    (b.cell.1..b.cell.1 + b.size.1).any(|y| {
                        let centre = |v: u16| Fix::from_int(v.into()) + half;
                        line.passed(centre(x), centre(y))
                    })
                })
            })
            .map(|b| (b.id, b.armor))
            .collect();
        let origin = Some(ShotOrigin {
            shooter: wave.shooter,
            weapon: Some(wave.weapon),
            damage: wave.damage,
        });
        let taken = |armor: u8| {
            (song.verses.get(usize::from(armor)))
                .copied()
                .unwrap_or(Decimal::ZERO)
                .mul_int(wave.damage)
        };
        let seen = self.events.len();
        for (id, armor) in units {
            if self.curtain_ticks(id) == 0 {
                self.hit(id, Blow::new(taken(armor), origin));
                if song.cures {
                    if let Some(hidden) = self.cure(id) {
                        self.count_kill(wave.shooter, hidden);
                    }
                }
            }
        }
        for (id, armor) in buildings {
            if self.curtain_ticks(id) == 0 && !self.force_shield.blocks(id) {
                if let Some(b) = self.buildings.iter_mut().find(|b| b.id == id) {
                    Self::hit_building(&mut self.events, b, taken(armor), origin);
                }
            }
        }
        self.credit_kills(seen, wave.shooter);
    }

    pub(crate) fn validate_sonic(&self) -> Result<(), SaveError> {
        let s = &self.sonic;
        require(
            s.weapons
                .values()
                .all(|w| (0..=1 << 20).contains(&w.ambient) && save::verses(&w.verses))
                && s.waves.len() <= MAX_WAVES,
            "invalid sonic rules",
        )?;
        for w in &s.waves {
            require(
                s.weapons.contains_key(&w.weapon)
                    && w.age < WAVE_TICKS
                    && w.shooter < self.next_id
                    && w.target < self.next_id
                    && (0..=1 << 24).contains(&w.damage),
                "invalid sonic wave",
            )?;
            save::point(w.from)?;
            save::point(w.to)?;
        }
        Ok(())
    }
}
