//! Occupants take turns at the host's windows. The property owner never changes.
use super::GarrisonType;
use crate::{
    combat::OCCUPANT,
    save::{require, SaveError},
    Building, CellKnowledge, Event, Fix, Shots, Sim, WeaponSpec, OWNER_NEUTRAL, OWNER_PLAYER,
};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarrisonFireRules {
    hosts: BTreeSet<u16>,
    weapons: BTreeMap<u16, WeaponSpec>,
    // Older saves stored a pre-multiplied delay in each weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rof_multiplier: Option<Decimal>,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Volley {
    pub next: u8,
    pub remaining: u32,
    pub target: Option<u32>,
}

// OccupyROFMultiplier scales the firing rate, so divide the delay by it.
// The numerator fits in u64 even at u32::MAX ticks.
fn reload_ticks(rof: u32, rate: Decimal) -> Option<u32> {
    if rof == 0 || rate <= Decimal::ZERO {
        return None;
    }
    let scaled = u64::from(rof) * Decimal::ONE.units() as u64;
    scaled.div_ceil(rate.units() as u64).try_into().ok()
}

pub(crate) fn resolve_weapon(rules: &Rules, id: &str) -> Option<WeaponSpec> {
    let mut w = WeaponSpec::from_rules(rules, id)?;
    let g = &rules.globals;
    if let Some(range) = g.occupy_weapon_range {
        w.range = Fix::from_raw(range.to_leptons().try_into().ok()?);
    }
    w.damage = g
        .occupy_damage_multiplier
        .unwrap_or(Decimal::ONE)
        .mul_int(w.damage);
    reload_ticks(w.rof_ticks, g.occupy_rof_multiplier.unwrap_or(Decimal::ONE))?;
    crate::save::weapon(w).ok()?;
    (w.damage > 0 && w.range.raw() > 0).then_some(w)
}

impl GarrisonFireRules {
    pub(crate) fn occupant_weapon(&self, kind: u16) -> Option<WeaponSpec> {
        self.weapons.get(&kind).copied()
    }

    pub(crate) fn hosts(&self, kind: u16) -> bool {
        self.hosts.contains(&kind)
    }

    /// Whether a window can fire this weapon.
    pub(crate) fn usable(&self, w: &WeaponSpec) -> bool {
        w.damage > 0
            && w.range.raw() > 0
            && reload_ticks(w.rof_ticks, self.rof_multiplier.unwrap_or(Decimal::ONE)).is_some()
    }

    fn resolve(types: &[GarrisonType], kinds: &[String], rules: &Rules) -> Option<Self> {
        let mut hosts = BTreeSet::new();
        let mut weapons = BTreeMap::new();
        for (i, (ty, name)) in types.iter().zip(kinds).enumerate() {
            let Some(t) = rules.techno(name) else {
                continue;
            };
            let kind = u16::try_from(i).ok()?;
            match ty {
                GarrisonType::Building(_) | GarrisonType::Bunker(_)
                    if t.can_occupy_fire == Some(true) =>
                {
                    hosts.insert(kind);
                }
                GarrisonType::Infantry => {
                    if let Some(w) = t
                        .occupy_weapon
                        .as_ref()
                        .or(t.primary.as_ref())
                        .and_then(|id| resolve_weapon(rules, id))
                    {
                        weapons.insert(kind, w);
                    }
                }
                _ => {}
            }
        }
        (!hosts.is_empty() && !weapons.is_empty()).then_some(Self {
            hosts,
            weapons,
            rof_multiplier: Some(rules.globals.occupy_rof_multiplier.unwrap_or(Decimal::ONE)),
        })
    }

    // Reconstruct the exact previous table from the current setup. A legacy
    // save must still match every host, weapon, damage, range and old delay.
    fn legacy_table(&self) -> Self {
        let mut old = self.clone();
        if let Some(rate) = old.rof_multiplier.take() {
            old.weapons.retain(|_, w| {
                let Ok(delay) = u32::try_from(rate.mul_int(i64::from(w.rof_ticks))) else {
                    return false;
                };
                w.rof_ticks = delay;
                delay > 0
            });
        }
        old
    }

    pub(crate) fn hash(&self, h: &mut crate::hash::Hasher) {
        h.write_u64(0x47464952);
        h.write_u64(self.hosts.len() as u64);
        for &kind in &self.hosts {
            h.write_u64(u64::from(kind));
        }
        h.write_u64(self.weapons.len() as u64);
        for (&kind, w) in &self.weapons {
            h.write_u64(u64::from(kind));
            w.hash(h);
        }
        if let Some(rate) = self.rof_multiplier {
            h.write_u64(0x47524f46);
            h.write_i64(rate.units());
        }
    }
}

impl Sim {
    pub fn configure_garrison_fire(&mut self, kinds: &[String], rules: &Rules) {
        self.garrisons.fire = GarrisonFireRules::resolve(&self.garrisons.types, kinds, rules);
    }

    pub fn garrison_fire_rules(&self) -> Option<&GarrisonFireRules> {
        self.garrisons.fire.as_ref()
    }

    /// Upgrade after checking the saved hash. Leave any running countdown intact.
    pub fn restore_garrison_fire(&mut self, expected: Option<&GarrisonFireRules>) -> bool {
        let saved = self.garrison_fire_rules();
        if saved == expected {
            return true;
        }
        let upgrade = match (saved, expected) {
            (None, Some(_)) => !self.garrisons.types.is_empty(),
            (Some(old), Some(current)) if old.rof_multiplier.is_none() => {
                *old == current.legacy_table()
            }
            _ => false,
        };
        if upgrade {
            self.garrisons.fire = expected.cloned();
        }
        upgrade
    }

    pub(crate) fn validate_garrison_fire(&self) -> Result<(), SaveError> {
        let state = &self.garrisons;
        let Some(rules) = &state.fire else {
            return require(state.volleys.is_empty(), "garrison shots without rules");
        };
        require(
            !rules.weapons.is_empty()
                && !rules.hosts.is_empty()
                && rules.hosts.iter().all(|&kind| {
                    matches!(
                        state.types.get(usize::from(kind)),
                        Some(GarrisonType::Building(_) | GarrisonType::Bunker(_))
                    )
                }),
            "invalid firing host",
        )?;
        for (&kind, &w) in &rules.weapons {
            crate::save::weapon(w)?;
            require(
                state.types.get(usize::from(kind)) == Some(&GarrisonType::Infantry)
                    && rules.usable(&w),
                "invalid occupant weapon",
            )?;
        }
        for (&host, v) in &state.volleys {
            require(
                usize::from(v.next) < self.occupants(host).len()
                    && v.target != Some(0)
                    && self
                        .buildings
                        .binary_search_by_key(&host, |b| b.id)
                        .is_ok_and(|i| rules.hosts.contains(&self.buildings[i].kind)),
                "invalid garrison firing order",
            )?;
        }
        Ok(())
    }

    pub fn can_order_garrison_attack(&self, host: u32, target: u32) -> bool {
        let Some(rules) = &self.garrisons.fire else {
            return false;
        };
        let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.id == host && b.hp > 0 && rules.hosts.contains(&b.kind))
        else {
            return false;
        };
        let group = self.occupants(host);
        self.building_controller(b) == OWNER_PLAYER
            && group.iter().any(|u| {
                self.window_weapon(u)
                    .is_some_and(|w| self.garrison_target(b, u, &w, Some(target)).is_some())
            })
    }

    /// What this soldier fires from a window, before any rank bonus.
    fn window_weapon(&self, u: &crate::Unit) -> Option<WeaponSpec> {
        let w = self.garrison_fire_rules()?.occupant_weapon(u.kind)?;
        Some(self.issued(u.kind, self.rank(u), OCCUPANT, w))
    }

    pub fn garrison_attack_order(&self, host: u32) -> Option<u32> {
        self.garrisons
            .volleys
            .get(&host)?
            .target
            .filter(|&id| self.can_order_garrison_attack(host, id))
    }

    pub(crate) fn stop_garrison_attack(&mut self, id: u32) {
        if self
            .occupants(id)
            .first()
            .is_some_and(|u| u.owner == OWNER_PLAYER)
        {
            if let Some(v) = self.garrisons.volleys.get_mut(&id) {
                v.target = None;
            }
        }
    }

    /// Distance from the footprint, with stable ties by target id.
    /// Mobile enemies trigger a response. Structures require an explicit order.
    fn garrison_target(
        &self,
        b: &Building,
        shooter: &crate::Unit,
        w: &WeaponSpec,
        order: Option<u32>,
    ) -> Option<(u32, u8)> {
        let tables = self.tables_for(shooter);
        self.site_target(
            b,
            shooter.owner,
            w,
            tables.minimum_ranges.occupant(shooter.kind),
            order,
            |id, air| {
                tables.target_rules.occupant(shooter.kind, air)
                    && (air || self.naval_allows_primary(shooter.kind, id))
            },
        )
    }

    pub(crate) fn site_target(
        &self,
        b: &Building,
        owner: u8,
        w: &WeaponSpec,
        minimum: i64,
        order: Option<u32>,
        permits: impl Fn(u32, bool) -> bool,
    ) -> Option<(u32, u8)> {
        self.site_target_scored(b, owner, w, minimum, order, permits, false)
            .map(|(_, id, armor)| (id, armor))
    }

    /// The same choice with its distance, so a site with a weapon for each
    /// kind can compare the two choices. A staged weapon still fires at an
    /// armour it cannot hurt yet, because a later stage may hurt it. That
    /// is what a vehicle does, and `zero` asks for that rule.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn site_target_scored(
        &self,
        b: &Building,
        owner: u8,
        w: &WeaponSpec,
        minimum: i64,
        order: Option<u32>,
        permits: impl Fn(u32, bool) -> bool,
        zero: bool,
    ) -> Option<(i64, u32, u8)> {
        let candidate = |id, side, x: Fix, y: Fix, armor, air| {
            if side == owner
                || side == OWNER_NEUTRAL
                || self.hidden_from(owner, b.kind, id)
                || order.is_some_and(|t| t != id)
                || (!zero && w.damage_against(armor) <= 0)
            {
                return None;
            }
            let visible = self.exploration.is_none()
                || self.cell_knowledge(owner, x.to_int_floor() as u16, y.to_int_floor() as u16)
                    == Some(CellKnowledge::Visible);
            if !visible {
                return None;
            }
            let gap = |pos: Fix, min: u16, len: u16| {
                let start = i64::from(min) * 256;
                let end = start + i64::from(len) * 256;
                let p = i64::from(pos.raw());
                (p - p.clamp(start, end)).abs()
            };
            let dx = gap(x, b.cell.0, b.size.0);
            let dy = gap(y, b.cell.1, b.size.1);
            if dx > i64::from(w.range.raw()) || dy > i64::from(w.range.raw()) {
                return None;
            }
            let distance = dx * dx + dy * dy;
            ((minimum.pow(2)..=i64::from(w.range.raw()).pow(2)).contains(&distance)
                && permits(id, air)
                && (air || !self.wall_blocks_from(b.centre(), (x, y), *w)))
            .then_some((distance, id, armor))
        };
        if let Some(id) = order {
            if let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) {
                let target = &self.buildings[i];
                let (x, y) = target.centre();
                return candidate(
                    id,
                    self.building_controller(target),
                    x,
                    y,
                    target.armor,
                    false,
                );
            }
        }
        self.units
            .iter()
            .filter(|u| u.hp > 0)
            .filter_map(|u| candidate(u.id, u.owner, u.x, u.y, u.armor, u.is_airborne()))
            .min()
    }

    /// Whether anything at all is in reach of one of the two weapons, ground
    /// first in the array. One pass stops at the first match, so a gun that
    /// only needs to know it is engaged does not rank every target.
    pub(crate) fn site_any(
        &self,
        b: &Building,
        owner: u8,
        weapons: [Option<(&WeaponSpec, i64)>; 2],
    ) -> bool {
        let gap = |pos: Fix, min: u16, len: u16| {
            let start = i64::from(min) * 256;
            let end = start + i64::from(len) * 256;
            let p = i64::from(pos.raw());
            (p - p.clamp(start, end)).abs()
        };
        self.units.iter().filter(|u| u.hp > 0).any(|u| {
            let Some((w, minimum)) = weapons[usize::from(u.is_airborne())] else {
                return false;
            };
            if u.owner == owner || u.owner == OWNER_NEUTRAL || self.hidden_from(owner, b.kind, u.id)
            {
                return false;
            }
            let visible = self.exploration.is_none()
                || self.cell_knowledge(owner, u.x.to_int_floor() as u16, u.y.to_int_floor() as u16)
                    == Some(CellKnowledge::Visible);
            if !visible {
                return false;
            }
            let range = i64::from(w.range.raw());
            let dx = gap(u.x, b.cell.0, b.size.0);
            let dy = gap(u.y, b.cell.1, b.size.1);
            dx <= range
                && dy <= range
                && (minimum.pow(2)..=range.pow(2)).contains(&(dx * dx + dy * dy))
                && (u.is_airborne() || !self.wall_blocks_from(b.centre(), (u.x, u.y), *w))
        })
    }

    pub(crate) fn garrison_fire_phase(&mut self, shots: &mut Shots) {
        let Some(rules) = &self.garrisons.fire else {
            return;
        };
        if self.garrisons.inside.is_empty() {
            return;
        }
        let mut fired = Vec::new();
        for (&host, group) in &self.garrisons.inside {
            let Ok(i) = self.buildings.binary_search_by_key(&host, |b| b.id) else {
                continue;
            };
            let b = &self.buildings[i];
            if !rules.hosts.contains(&b.kind) {
                continue;
            }
            let mut v = self
                .garrisons
                .volleys
                .get(&host)
                .copied()
                .unwrap_or_default();
            let count = group
                .iter()
                .filter(|u| rules.weapons.contains_key(&u.kind))
                .count() as u32;
            if count == 0 {
                continue;
            }
            // Each armed occupant advances the shared clock once per tick.
            if v.remaining > count {
                v.remaining -= count;
                self.garrisons.volleys.insert(host, v);
                continue;
            }
            let next = usize::from(v.next);
            // Skip occupants unable to reach or affect this target. An explicit
            // order has priority over an automatic response by an earlier slot.
            let select = |order| {
                (0..group.len()).find_map(|n| {
                    let slot = (next + n) % group.len();
                    let u = &group[slot];
                    let w = self.window_weapon(u)?;
                    let (target, armor) = self.garrison_target(b, u, &w, order)?;
                    Some((slot, w, target, armor))
                })
            };
            let ordered = v.target.and_then(|id| select(Some(id)));
            if ordered.is_none() {
                v.target = None;
            }
            v.remaining = 0;
            if let Some((slot, w, target, armor)) = ordered.or_else(|| select(None)) {
                let u = &group[slot];
                let w = self.veterancy.armed(u, w);
                let tables = self.tables_for(u);
                let (elite, blast) = (tables.elite, tables.occupant_blast(u.kind, w));
                let (w, crated) = self.crates.armed(u, w);
                self.events.push(Event::GarrisonFired {
                    elite,
                    building: host,
                    shooter: u.id,
                    kind: u.kind,
                    slot: slot as u8,
                    target,
                });
                let target_air = self.ground_unit(target).is_some_and(|t| t.is_airborne());
                let stops_at_walls = !target_air && self.weapon_subject_to_walls(w.source);
                shots.fire_with(
                    (u.id, u.owner),
                    b.centre(),
                    w,
                    crate::ShotTarget::Object(
                        target,
                        self.effective_impact_armor(target, armor, false),
                    ),
                    None,
                    blast,
                    stops_at_walls,
                    crate::ShotBoost::None.crated(crated),
                    false,
                );
                fired.push((host, slot));
                v.next = ((slot + 1) % group.len()) as u8;
                // Start a fresh interval. Three GIs keep a five-tick gap
                // even when the last tick finished the previous reload early.
                v.remaining =
                    reload_ticks(w.rof_ticks, rules.rof_multiplier.unwrap_or(Decimal::ONE))
                        .unwrap_or(u32::MAX);
            }
            self.garrisons.volleys.insert(host, v);
        }
        for (host, slot) in fired {
            let u = &mut self.garrisons.inside.get_mut(&host).unwrap()[slot];
            u.shots += 1;
        }
    }
}
