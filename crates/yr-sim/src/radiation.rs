//! Radiation sites, `ImmuneToRadiation`, repeating `AreaFire` deployment and
//! unconditional `SelfHealing` (#1853, #1799).
//!
//! New matches only: older saves omit `Sim::radiation` and keep identical
//! bytes, state hashes, events and behaviour.

use crate::{
    blast::{Profile, MAX_RADIUS, SCALE},
    combat::{types, ARMOR_COUNT},
    hash::Hasher,
    save::{require, SaveError, MAX_STAT},
    Blow, Building, Event, FiringStance, Fix, ShotOrigin, Sim, WeaponSpec, LEPTONS_PER_CELL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Armor, Decimal, Rules};

#[cfg(test)]
mod tests;

const MAX_RAD_LEVEL: i32 = 1_000_000;
const MAX_RAD_DELAY: u32 = 100_000;
const MAX_RAD_SITES: usize = 256;
const MAX_RAD_FACTOR: Decimal = Decimal::from_int(1_000);
const MIN_RAD_FACTOR: Decimal = Decimal::from_int(-1_000);
const MAX_VERSE_UNITS: i64 = 1_000_000_000;

/// Display parameters for rendering ground radiation glow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadDisplay {
    pub color: [u8; 3],
    pub level_max: i32,
    pub light_factor: Decimal,
    pub tint_factor: Decimal,
}

/// Read-only view of one active radiation site on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadSiteView {
    pub cell: (u16, u16),
    pub spread_leptons: i32,
    pub level: i32,
    pub light_level: i32,
    pub remaining: u64,
}

impl RadSiteView {
    /// Spatial contribution of this site's visual light level at `cell`.
    pub fn light_level_at(&self, cell: (i32, i32)) -> i32 {
        level_at(self.cell, self.spread_leptons, self.light_level, cell)
    }

    /// Spatial contribution of this site's damage level at `cell`.
    pub fn level_at(&self, cell: (i32, i32)) -> i32 {
        level_at(self.cell, self.spread_leptons, self.level, cell)
    }
}

/// Linear fixed-point falloff from 100% at `center` across `spread_leptons`.
fn level_at(center: (u16, u16), spread_leptons: i32, level: i32, cell: (i32, i32)) -> i32 {
    if level <= 0 || spread_leptons < 0 {
        return 0;
    }
    let dx = (cell.0 - i32::from(center.0)).abs();
    let dy = (cell.1 - i32::from(center.1)).abs();
    let max_cells = (spread_leptons + LEPTONS_PER_CELL - 1) / LEPTONS_PER_CELL;
    if dx > max_cells || dy > max_cells {
        return 0;
    }
    let dx_lp = i64::from(dx) * i64::from(LEPTONS_PER_CELL);
    let dy_lp = i64::from(dy) * i64::from(LEPTONS_PER_CELL);
    let r = i64::from(spread_leptons);
    let dist2 = dx_lp * dx_lp + dy_lp * dy_lp;
    if dist2 > r * r {
        return 0;
    }
    let dist = dist2.isqrt();
    let span = r + i64::from(LEPTONS_PER_CELL);
    (i128::from(level) * i128::from(span - dist) / i128::from(span)) as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RadParams {
    duration_multiple: u32,
    application_delay: u32,
    level_max: i32,
    level_delay: u32,
    light_delay: u32,
    level_factor: Decimal,
    light_factor: Decimal,
    tint_factor: Decimal,
    color: [u8; 3],
    verses: [Decimal; ARMOR_COUNT],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warhead_source: Option<u64>,
}

impl RadParams {
    fn load(rules: &Rules) -> Option<Self> {
        let g = &rules.globals;
        let duration_multiple = u32::try_from(g.rad_duration_multiple?)
            .ok()
            .filter(|&v| (1..=MAX_RAD_DELAY).contains(&v))?;
        let application_delay = u32::try_from(g.rad_application_delay?)
            .ok()
            .filter(|&v| (1..=MAX_RAD_DELAY).contains(&v))?;
        let level_max = i32::try_from(g.rad_level_max?)
            .ok()
            .filter(|&v| (1..=MAX_RAD_LEVEL).contains(&v))?;
        let level_delay = u32::try_from(g.rad_level_delay?)
            .ok()
            .filter(|&v| (1..=MAX_RAD_DELAY).contains(&v))?;
        let light_delay = u32::try_from(g.rad_light_delay.or(g.rad_level_delay)?)
            .ok()
            .filter(|&v| (1..=MAX_RAD_DELAY).contains(&v))?;
        let level_factor = g
            .rad_level_factor
            .filter(|&v| v > Decimal::ZERO && v <= MAX_RAD_FACTOR)?;
        let light_factor = g
            .rad_light_factor
            .unwrap_or(Decimal::ZERO)
            .clamp(MIN_RAD_FACTOR, MAX_RAD_FACTOR);
        let tint_factor = g
            .rad_tint_factor
            .unwrap_or(Decimal::ZERO)
            .clamp(MIN_RAD_FACTOR, MAX_RAD_FACTOR);
        let wh = rules
            .warheads
            .get(g.rad_site_warhead.as_deref()?)
            .filter(|w| w.defined)?;
        let verses = std::array::from_fn(|i| wh.verse(Armor::ALL[i]));
        let params = Self {
            duration_multiple,
            application_delay,
            level_max,
            level_delay,
            light_delay,
            level_factor,
            light_factor,
            tint_factor,
            color: g.rad_color.unwrap_or([0, 0, 0]),
            verses,
            warhead_source: rules.rad_site_source_id(),
        };
        params.valid().then_some(params)
    }

    fn valid(&self) -> bool {
        (1..=MAX_RAD_DELAY).contains(&self.duration_multiple)
            && (1..=MAX_RAD_DELAY).contains(&self.application_delay)
            && (1..=MAX_RAD_LEVEL).contains(&self.level_max)
            && (1..=MAX_RAD_DELAY).contains(&self.level_delay)
            && (1..=MAX_RAD_DELAY).contains(&self.light_delay)
            && self.level_factor > Decimal::ZERO
            && self.level_factor <= MAX_RAD_FACTOR
            && (MIN_RAD_FACTOR..=MAX_RAD_FACTOR).contains(&self.light_factor)
            && (MIN_RAD_FACTOR..=MAX_RAD_FACTOR).contains(&self.tint_factor)
            && self
                .verses
                .iter()
                .all(|v| (-MAX_VERSE_UNITS..=MAX_VERSE_UNITS).contains(&v.units()))
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.duration_multiple.into());
        h.write_u64(self.application_delay.into());
        h.write_i64(self.level_max.into());
        h.write_u64(self.level_delay.into());
        h.write_u64(self.light_delay.into());
        h.write_i64(self.level_factor.units());
        h.write_i64(self.light_factor.units());
        h.write_i64(self.tint_factor.units());
        for c in self.color {
            h.write_u64(c.into());
        }
        for v in self.verses {
            h.write_i64(v.units());
        }
        h.write_u64(self.warhead_source.unwrap_or(0));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RadWeapon {
    level: i32,
    spread_leptons: i32,
}

impl RadWeapon {
    fn valid(&self) -> bool {
        (1..=MAX_RAD_LEVEL).contains(&self.level)
            && (0..=MAX_RADIUS as i32).contains(&self.spread_leptons)
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_i64(self.level.into());
        h.write_i64(self.spread_leptons.into());
    }
}

/// A soldier whose deployed weapon goes off around him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Deployer {
    stance: FiringStance,
    /// `CellSpread` in leptons and `PercentAtMax` of the warhead.
    radius: i64,
    edge: i64,
}

impl Deployer {
    fn profile(&self, w: WeaponSpec) -> Option<Profile> {
        (self.radius > 0).then(|| Profile::from_weapon(w, self.radius, self.edge))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RadSite {
    cell: (u16, u16),
    spread_leptons: i32,
    level: i32,
    light_level: i32,
    remaining: u64,
    level_timer: u32,
    light_timer: u32,
}

impl RadSite {
    fn level_at(&self, cell: (i32, i32)) -> i32 {
        level_at(self.cell, self.spread_leptons, self.level, cell)
    }

    fn view(&self) -> RadSiteView {
        RadSiteView {
            cell: self.cell,
            spread_leptons: self.spread_leptons,
            level: self.level,
            light_level: self.light_level,
            remaining: self.remaining,
        }
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.cell.0.into());
        h.write_u64(self.cell.1.into());
        h.write_i64(self.spread_leptons.into());
        h.write_i64(self.level.into());
        h.write_i64(self.light_level.into());
        h.write_u64(self.remaining);
        h.write_u64(self.level_timer.into());
        h.write_u64(self.light_timer.into());
    }
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Radiation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    params: Option<RadParams>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sources: BTreeMap<u64, RadWeapon>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    death_sources: BTreeMap<u16, RadWeapon>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    rad_warhead_weapons: BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    immune: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    deployers: BTreeMap<u16, Deployer>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    self_healers: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    heal_ticks: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sites: Vec<RadSite>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    next_apply: u32,
}

impl Radiation {
    pub(crate) fn empty(&self) -> bool {
        self.params.is_none()
            && self.sources.is_empty()
            && self.death_sources.is_empty()
            && self.rad_warhead_weapons.is_empty()
            && self.immune.is_empty()
            && self.deployers.is_empty()
            && self.self_healers.is_empty()
            && self.heal_ticks == 0
            && self.sites.is_empty()
            && self.next_apply == 0
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"RADSITE1"));
        h.write_u64(u64::from(self.params.is_some()));
        if let Some(p) = &self.params {
            p.hash(h);
        }
        h.write_u64(self.sources.len() as u64);
        for (&id, rw) in &self.sources {
            h.write_u64(id);
            rw.hash(h);
        }
        h.write_u64(self.death_sources.len() as u64);
        for (&kind, rw) in &self.death_sources {
            h.write_u64(kind.into());
            rw.hash(h);
        }
        h.write_u64(self.rad_warhead_weapons.len() as u64);
        for &id in &self.rad_warhead_weapons {
            h.write_u64(id);
        }
        h.write_u64(self.immune.len() as u64);
        for &kind in &self.immune {
            h.write_u64(kind.into());
        }
        h.write_u64(self.deployers.len() as u64);
        for (&kind, d) in &self.deployers {
            h.write_u64(kind.into());
            d.stance.hash_area(h);
            h.write_i64(d.radius);
            h.write_i64(d.edge);
        }
        h.write_u64(self.self_healers.len() as u64);
        for &kind in &self.self_healers {
            h.write_u64(kind.into());
        }
        h.write_u64(self.heal_ticks.into());
        h.write_u64(self.sites.len() as u64);
        for s in &self.sites {
            s.hash(h);
        }
        h.write_u64(self.next_apply.into());
    }

    pub(crate) fn heal_ticks(&self) -> u32 {
        self.heal_ticks
    }

    pub(crate) fn self_heals(&self, kind: u16) -> bool {
        self.self_healers.contains(&kind)
    }

    /// True when `weapon` carries a `Radiation=yes` warhead and `kind` has
    /// `ImmuneToRadiation=yes`. Targeting stays allowed, damage becomes zero.
    pub(crate) fn blocks_weapon(&self, kind: u16, weapon: Option<u64>) -> bool {
        weapon
            .is_some_and(|id| self.rad_warhead_weapons.contains(&id) && self.immune.contains(&kind))
    }

    /// What goes off around a deployed soldier of this kind.
    pub(crate) fn pulse(&self, kind: u16, w: WeaponSpec) -> Option<Profile> {
        self.deployers.get(&kind)?.profile(w)
    }

    /// A shot with a known weapon at a building, which may be immune.
    pub(crate) fn hit_building(
        &self,
        events: &mut Vec<Event>,
        b: &mut Building,
        damage: i64,
        origin: Option<ShotOrigin>,
    ) {
        if !self.blocks_weapon(b.kind, origin.and_then(|o| o.weapon)) {
            Sim::hit_building(events, b, damage, origin);
        }
    }

    pub(crate) fn deployer_stance(&self, kind: u16) -> Option<FiringStance> {
        self.deployers.get(&kind).map(|d| d.stance)
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint and explosion/suicide tables.
    pub fn configure_radiation(&mut self, kinds: &[String], rules: &Rules) {
        if self.uses_legacy_kernels() {
            return;
        }
        let params = RadParams::load(rules);
        let mut sources = BTreeMap::new();
        let mut rad_warhead_weapons = BTreeSet::new();
        for w in rules.weapons.iter() {
            for elite in [false, true] {
                let id = w.source_id_for(elite);
                if (elite && !w.has_elite_missile()) || !rules.unique_source(id) {
                    continue;
                }
                let warhead = (w.impact_warhead_for(elite)).and_then(|id| rules.warheads.get(id));
                if warhead.is_some_and(|wh| wh.radiation) {
                    rad_warhead_weapons.insert(id);
                }
                let level = (w.rad_level.and_then(|v| i32::try_from(v).ok()))
                    .filter(|v| params.is_some() && (1..=MAX_RAD_LEVEL).contains(v));
                if let Some(level) = level {
                    let spread = (warhead.and_then(|wh| wh.cell_spread))
                        .map_or(0, |d| d.to_leptons())
                        .clamp(0, MAX_RADIUS);
                    sources.insert(
                        id,
                        RadWeapon {
                            level,
                            spread_leptons: spread as i32,
                        },
                    );
                }
            }
        }
        let entries = types(kinds, rules);
        let mut death_sources = BTreeMap::new();
        let mut immune = BTreeSet::new();
        let mut deployers = BTreeMap::new();
        let mut self_healers = BTreeSet::new();
        for &(kind, t) in &entries {
            if t.immune_to_radiation {
                immune.insert(kind);
            }
            if t.self_healing {
                self_healers.insert(kind);
            }
            if params.is_some() {
                if t.explodes == Some(true) {
                    if let Some(rw) = t
                        .death_weapon
                        .as_deref()
                        .and_then(|id| rules.weapons.get(id))
                        .and_then(|w| sources.get(&w.source_id()))
                        .copied()
                    {
                        death_sources.insert(kind, rw);
                    }
                }
                if let Some(w) = t
                    .secondary
                    .as_deref()
                    .and_then(|id| rules.weapons.get(id))
                    .filter(|w| w.area_fire && sources.contains_key(&w.source_id()))
                {
                    let stance = if w.fire_once == Some(true) {
                        FiringStance::area(rules, t, kind)
                    } else {
                        FiringStance::area_repeat(rules, t, kind)
                    };
                    if let Some(stance) = stance {
                        let warhead = w.impact_warhead().and_then(|id| rules.warheads.get(id));
                        let edge = warhead.and_then(|wh| wh.percent_at_max);
                        deployers.insert(
                            kind,
                            Deployer {
                                stance,
                                radius: sources[&w.source_id()].spread_leptons.into(),
                                edge: edge.unwrap_or_default().units().clamp(0, SCALE),
                            },
                        );
                    }
                }
            }
        }
        let heal = rules
            .globals
            .repair_rate
            .map_or(0, |v| i128::from(v.units()) * 900);
        let heal_ticks = if self_healers.is_empty() {
            0
        } else {
            u32::try_from((heal + 999_999) / 1_000_000)
                .unwrap_or(0)
                .min(MAX_RAD_DELAY)
        };
        self.radiation = Radiation {
            params,
            sources,
            death_sources,
            rad_warhead_weapons,
            immune,
            deployers,
            self_healers,
            heal_ticks,
            sites: Vec::new(),
            next_apply: 0,
        };
    }

    pub fn uses_radiation(&self) -> bool {
        !self.radiation.empty()
    }

    pub fn radiation_display(&self) -> Option<RadDisplay> {
        let p = self.radiation.params?;
        Some(RadDisplay {
            color: p.color,
            level_max: p.level_max,
            light_factor: p.light_factor,
            tint_factor: p.tint_factor,
        })
    }

    pub fn radiation_sites(&self) -> Vec<RadSiteView> {
        self.radiation.sites.iter().map(RadSite::view).collect()
    }

    /// Raw summed radiation level at `cell` across all active sites.
    pub fn radiation_level_at(&self, cell: (i32, i32)) -> i32 {
        self.radiation
            .sites
            .iter()
            .fold(0i32, |acc, s| acc.saturating_add(s.level_at(cell)))
    }

    /// Effective damage radiation level at `cell`, capped by `RadLevelMax`.
    pub fn radiation_effective_level_at(&self, cell: (i32, i32)) -> i32 {
        let Some(p) = self.radiation.params else {
            return 0;
        };
        self.radiation_level_at(cell).min(p.level_max)
    }

    pub(crate) fn radiate_from_weapon(&mut self, weapon: Option<u64>, pos: (Fix, Fix)) {
        let Some(rw) = weapon.and_then(|id| self.radiation.sources.get(&id).copied()) else {
            return;
        };
        self.add_rad_site(pos, rw);
    }

    pub(crate) fn radiate_from_death(&mut self, kind: u16, pos: (Fix, Fix)) {
        let Some(rw) = self.radiation.death_sources.get(&kind).copied() else {
            return;
        };
        self.add_rad_site(pos, rw);
    }

    fn add_rad_site(&mut self, pos: (Fix, Fix), rw: RadWeapon) {
        let Some(params) = self.radiation.params else {
            return;
        };
        let cx = pos.0.to_int_floor();
        let cy = pos.1.to_int_floor();
        let (Ok(cx), Ok(cy)) = (u16::try_from(cx), u16::try_from(cy)) else {
            return;
        };
        if let Some(grid) = &self.terrain {
            if grid.cell(cx, cy).is_none() {
                return;
            }
        }
        let was_empty = self.radiation.sites.is_empty();
        if let Some(existing) = self
            .radiation
            .sites
            .iter_mut()
            .find(|s| s.cell == (cx, cy) && s.spread_leptons == rw.spread_leptons)
        {
            let new_level = existing
                .level
                .saturating_add(rw.level)
                .min(params.level_max)
                .max(existing.level)
                .max(rw.level)
                .min(MAX_RAD_LEVEL);
            let new_remaining = u64::from(new_level as u32) * u64::from(params.duration_multiple);
            existing.level = new_level;
            existing.remaining = existing.remaining.max(new_remaining);
            existing.level_timer = params.level_delay;
            existing.light_level = new_level;
            existing.light_timer = params.light_delay;
        } else {
            if self.radiation.sites.len() >= MAX_RAD_SITES {
                if let Some((drop_idx, _)) = self
                    .radiation
                    .sites
                    .iter()
                    .enumerate()
                    .min_by_key(|&(_, s)| s.remaining)
                {
                    self.radiation.sites.remove(drop_idx);
                }
            }
            let remaining = u64::from(rw.level as u32) * u64::from(params.duration_multiple);
            self.radiation.sites.push(RadSite {
                cell: (cx, cy),
                spread_leptons: rw.spread_leptons,
                level: rw.level,
                light_level: rw.level,
                remaining,
                level_timer: params.level_delay,
                light_timer: params.light_delay,
            });
            self.radiation
                .sites
                .sort_by_key(|s| (s.cell.0, s.cell.1, s.spread_leptons));
        }
        if was_empty {
            self.radiation.next_apply = params.application_delay;
        }
    }

    /// Fire one-shot `AreaFire` radiation deployers on the tick they finish deploying.
    pub(crate) fn fire_one_shot_rad_deployers(&mut self) {
        if self.radiation.deployers.is_empty() {
            return;
        }
        let mut fired = Vec::new();
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if u.hp <= 0 || !u.goes_off_now() {
                continue;
            }
            let Some(stance) = self.radiation.deployer_stance(u.kind) else {
                continue;
            };
            if !stance.goes_off() {
                continue;
            }
            let (weapon, _) = self.crates.armed(u, stance.weapon());
            fired.push((i, u.id, u.kind, weapon, (u.x, u.y)));
        }
        for (i, id, kind, weapon, pos) in fired {
            self.units[i].shots += 1;
            self.events.push(Event::Fired {
                shooter: id,
                target: id,
                mode: None,
                secondary: true,
                follow_up: false,
                elite: false,
            });
            let seen = self.events.len();
            if let Some(profile) = self.radiation.pulse(kind, weapon) {
                let origin = ShotOrigin {
                    shooter: id,
                    weapon: weapon.source,
                    damage: weapon.damage,
                };
                self.apply_profile(profile, 0, pos, Some(origin));
            }
            self.radiate_from_weapon(weapon.source, pos);
            self.credit_kills(seen, id);
        }
    }

    /// Apply periodic radiation damage to non-immune ground/docked units and
    /// advance radiation site decay and visual lighting steps.
    pub(crate) fn radiation_phase(&mut self) {
        let Some(params) = self.radiation.params else {
            return;
        };
        if self.radiation.sites.is_empty() {
            return;
        }
        if self.radiation.next_apply == 0 {
            let mut killed = false;
            for i in 0..self.units.len() {
                let u = &self.units[i];
                if u.hp <= 0
                    || u.is_airborne()
                    || self.radiation.immune.contains(&u.kind)
                    || self.curtain_ticks(u.id) > 0
                    || self.is_bunkered(u.id)
                {
                    continue;
                }
                let cell = (u.x.to_int_floor(), u.y.to_int_floor());
                let raw = self.radiation_level_at(cell);
                if raw <= 0 {
                    continue;
                }
                let effective = raw.min(params.level_max);
                let base = params.level_factor.mul_int(i64::from(effective));
                let verse = params
                    .verses
                    .get(usize::from(u.armor))
                    .copied()
                    .unwrap_or(Decimal::ONE);
                let damage = verse.mul_int(base);
                if damage > 0 {
                    let origin = Some(ShotOrigin {
                        shooter: 0,
                        weapon: params.warhead_source,
                        damage: base.clamp(-MAX_STAT, MAX_STAT),
                    });
                    self.hit_nth(i, Blow::new(damage, origin));
                    if self.units[i].hp <= 0 {
                        killed = true;
                    }
                }
            }
            if killed {
                self.reap_dead();
            }
            self.radiation.next_apply = params.application_delay - 1;
        } else {
            self.radiation.next_apply -= 1;
        }

        let dur_mult = u64::from(params.duration_multiple);
        for site in &mut self.radiation.sites {
            site.remaining = site.remaining.saturating_sub(1);
            if site.remaining == 0 {
                continue;
            }
            site.level_timer -= 1;
            if site.level_timer == 0 {
                site.level_timer = params.level_delay;
                site.level = site.remaining.div_ceil(dur_mult).min(MAX_RAD_LEVEL as u64) as i32;
            }
            site.light_timer -= 1;
            if site.light_timer == 0 {
                site.light_timer = params.light_delay;
                site.light_level = site.level;
            }
        }
        self.radiation.sites.retain(|s| s.remaining > 0);
        if self.radiation.sites.is_empty() {
            self.radiation.next_apply = 0;
        }
    }

    pub(crate) fn validate_radiation(&self) -> Result<(), SaveError> {
        let r = &self.radiation;
        for u in self.units.iter().filter(|u| u.firing_stance().is_some()) {
            let stance = *u.firing_stance().unwrap();
            require(
                !stance.is_area_repeat() || self.radiation.deployer_stance(u.kind) == Some(stance),
                "repeating area stance without its rules",
            )?;
        }
        if r.empty() {
            return Ok(());
        }
        require(!self.uses_legacy_kernels(), "radiation on legacy kernels")?;
        require(r.heal_ticks <= MAX_RAD_DELAY, "invalid self-heal interval")?;
        if let Some(p) = &r.params {
            require(p.valid(), "invalid radiation parameters")?;
            require(
                r.next_apply <= p.application_delay && (!r.sites.is_empty() || r.next_apply == 0),
                "invalid radiation application timer",
            )?;
            require(r.sites.len() <= MAX_RAD_SITES, "too many radiation sites")?;
            let max_rem = u64::from(MAX_RAD_LEVEL as u32) * u64::from(p.duration_multiple);
            let place = |s: &RadSite| (s.cell, s.spread_leptons);
            require(
                r.sites.windows(2).all(|w| place(&w[0]) < place(&w[1])),
                "radiation sites out of order",
            )?;
            for s in &r.sites {
                require(
                    (0..=MAX_RADIUS as i32).contains(&s.spread_leptons)
                        && (1..=MAX_RAD_LEVEL).contains(&s.level)
                        && (0..=MAX_RAD_LEVEL).contains(&s.light_level)
                        && (1..=max_rem).contains(&s.remaining)
                        && (1..=p.level_delay).contains(&s.level_timer)
                        && (1..=p.light_delay).contains(&s.light_timer),
                    "invalid radiation site",
                )?;
                if let Some(grid) = &self.terrain {
                    require(
                        grid.cell(s.cell.0, s.cell.1).is_some(),
                        "radiation site outside map",
                    )?;
                }
            }
        } else {
            require(
                r.sites.is_empty()
                    && r.sources.is_empty()
                    && r.death_sources.is_empty()
                    && r.deployers.is_empty()
                    && r.next_apply == 0,
                "radiation entries without parameters",
            )?;
        }
        for rw in r.sources.values().chain(r.death_sources.values()) {
            require(rw.valid(), "invalid radiation weapon entry")?;
        }
        for (&kind, d) in &r.deployers {
            require(
                (d.stance.valid_area(kind) || d.stance.valid_area_repeat(kind))
                    && (0..=MAX_RADIUS).contains(&d.radius)
                    && (0..=SCALE).contains(&d.edge),
                "invalid radiation deployer stance",
            )?;
        }
        Ok(())
    }
}
