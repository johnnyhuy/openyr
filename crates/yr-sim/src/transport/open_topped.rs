//! Open-topped transports let infantry passengers shoot from inside (#1856).
//! Saves without this table keep closed transport behaviour and identical bytes.
use crate::{
    burst::{travelling, Pending},
    combat::{types, MAX_WEAPON_RANGE, PRIMARY, SECONDARY},
    elite::Tables,
    hash::Hasher,
    save::{require, SaveError, MAX_STAT},
    veterancy::Rank,
    CellKnowledge, Event, Fix, ShotBoost, ShotTarget, Shots, Sim, TargetInfo, Unit, WeaponSpec,
    OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoType};

#[cfg(test)]
mod tests;

const MAX_MULTIPLIER: Decimal = Decimal::from_int(1000);

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlotWeapon {
    pub(crate) slot: u8,
    pub(crate) weapon: WeaponSpec,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SlotChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) main: Option<SlotWeapon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) air: Option<SlotWeapon>,
}

impl SlotChoice {
    fn is_empty(&self) -> bool {
        self.main.is_none() && self.air.is_none()
    }

    fn hash(&self, h: &mut Hasher) {
        for opt in [self.main, self.air] {
            h.write_u64(u64::from(opt.is_some()));
            if let Some(sw) = opt {
                h.write_u64(u64::from(sw.slot));
                sw.weapon.hash(h);
            }
        }
    }

    fn validate(&self) -> Result<(), SaveError> {
        require(!self.is_empty(), "empty open-topped weapon entry")?;
        if let Some(sw) = self.main {
            require(
                matches!(sw.slot, PRIMARY | SECONDARY) && sw.weapon.hurts(),
                "invalid open-topped main weapon",
            )?;
            crate::save::weapon(sw.weapon)?;
        }
        if let Some(sw) = self.air {
            require(
                sw.slot == SECONDARY && sw.weapon.hurts(),
                "invalid open-topped air weapon",
            )?;
            crate::save::weapon(sw.weapon)?;
        }
        Ok(())
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OpenTopped {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) carriers: BTreeSet<u16>,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub(crate) range_bonus: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) damage_multiplier: Option<Decimal>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) weapons: BTreeMap<u16, SlotChoice>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) elite_weapons: BTreeMap<u16, SlotChoice>,
}

impl OpenTopped {
    pub(crate) fn empty(&self) -> bool {
        self.carriers.is_empty()
    }

    pub(crate) fn is_carrier(&self, kind: u16) -> bool {
        self.carriers.contains(&kind)
    }

    pub(crate) fn damage_factor(&self) -> Decimal {
        self.damage_multiplier.unwrap_or(Decimal::ONE)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"OPENTOP1"));
        h.write_u64(self.carriers.len() as u64);
        for &kind in &self.carriers {
            h.write_u64(kind.into());
        }
        h.write_i64(i64::from(self.range_bonus));
        h.write_i64(self.damage_factor().units());
        h.write_u64(self.weapons.len() as u64);
        for (&kind, choice) in &self.weapons {
            h.write_u64(kind.into());
            choice.hash(h);
        }
        h.write_u64(self.elite_weapons.len() as u64);
        for (&kind, choice) in &self.elite_weapons {
            h.write_u64(kind.into());
            choice.hash(h);
        }
    }
}

/// Resolve one candidate weapon for an infantry passenger riding inside an
/// open-topped transport. Enforces `FireInTransport=no` and rejects weapons
/// that require being on foot (area waves, parasite leaps, suicide bombs,
/// charges, C4, airstrike flares, disguises).
fn resolve_passenger_weapon(rules: &Rules, weapon_id: &str, elite: bool) -> Option<WeaponSpec> {
    let wt = rules.weapons.get(weapon_id)?;
    if wt.fire_in_transport == Some(false)
        || wt.never_use
        || wt.area_fire
        || wt.limbo_launch
        || wt.suicide == Some(true)
    {
        return None;
    }
    if let Some(wh) = wt.warhead.as_deref().and_then(|id| rules.warheads.get(id)) {
        if wh.ivan_bomb == Some(true)
            || wh.bomb_disarm == Some(true)
            || wh.electric_assault == Some(true)
            || wh.airstrike == Some(true)
            || wh.makes_disguise == Some(true)
        {
            return None;
        }
    }
    WeaponSpec::from_rules_for(rules, weapon_id, elite).filter(WeaponSpec::hurts)
}

fn has_dedicated_air_secondary(rules: &Rules, t: &TechnoType) -> bool {
    let proj_caps = |weapon_id: Option<&str>| {
        let w = rules.weapons.get(weapon_id?)?;
        let p = rules.projectiles.get(w.projectile.as_deref()?)?;
        p.defined
            .then_some((p.anti_ground.unwrap_or(true), p.anti_air.unwrap_or(false)))
    };
    proj_caps(t.primary.as_deref()) == Some((true, false))
        && proj_caps(t.secondary.as_deref()) == Some((false, true))
        && t.firing_stance.is_none()
}

fn resolve_choice(rules: &Rules, t: &TechnoType, elite: bool) -> SlotChoice {
    let pick = |id: Option<&str>, slot| {
        id.and_then(|name| resolve_passenger_weapon(rules, name, elite))
            .map(|weapon| SlotWeapon { slot, weapon })
    };
    let primary_id = if elite {
        t.elite_primary.as_deref().or(t.primary.as_deref())
    } else {
        t.primary.as_deref()
    };
    let secondary_id = if elite {
        t.elite_secondary.as_deref().or(t.secondary.as_deref())
    } else {
        t.secondary.as_deref()
    };
    match t.open_transport_weapon.unwrap_or(-1) {
        0 => SlotChoice {
            main: pick(primary_id, PRIMARY),
            air: None,
        },
        1 => SlotChoice {
            main: pick(secondary_id, SECONDARY),
            air: None,
        },
        _ => {
            let main = pick(primary_id, PRIMARY);
            let air = has_dedicated_air_secondary(rules, t)
                .then(|| pick(secondary_id, SECONDARY))
                .flatten();
            SlotChoice { main, air }
        }
    }
}

impl Tables<'_> {
    /// What is left of a burst after this round of a passenger, or none at
    /// all if `pending` is for another target or weapon.
    fn passenger_round(
        self,
        p: &Unit,
        sw: SlotWeapon,
        target: u32,
        pending: Option<Pending>,
    ) -> Option<Option<Pending>> {
        if !travelling(sw.weapon) {
            return pending.is_none().then_some(None);
        }
        let round = self
            .bursts
            .round((p.kind, p.id), sw.slot, target, pending)?;
        Some(round.1)
    }
}

impl Sim {
    /// New matches only, after transports, veterancy and elites are configured.
    pub fn configure_open_topped(&mut self, kinds: &[String], rules: &Rules) {
        self.open_topped = OpenTopped::default();
        if self.uses_legacy_kernels() {
            return;
        }
        let Some(transport) = self.transport_rules() else {
            return;
        };
        let type_list = types(kinds, rules);
        let carriers: BTreeSet<u16> = type_list
            .iter()
            .filter_map(|&(kind, t)| {
                (t.open_topped == Some(true) && transport.has_carrier(kind)).then_some(kind)
            })
            .collect();
        if carriers.is_empty() {
            return;
        }
        let range_bonus = rules
            .globals
            .open_topped_range_bonus
            .and_then(|d| i32::try_from(d.to_leptons()).ok())
            .filter(|&r| (0..=MAX_WEAPON_RANGE).contains(&r))
            .unwrap_or(0);
        let damage_multiplier = rules
            .globals
            .open_topped_damage_multiplier
            .filter(|&d| d > Decimal::ZERO && d <= MAX_MULTIPLIER && d != Decimal::ONE);
        let mut weapons = BTreeMap::new();
        let mut elite_weapons = BTreeMap::new();
        for &(kind, t) in &type_list {
            if !transport.has_passenger(kind) {
                continue;
            }
            let normal = resolve_choice(rules, t, false);
            if !normal.is_empty() {
                weapons.insert(kind, normal);
            }
            let elite = resolve_choice(rules, t, true);
            if !elite.is_empty() && Some(elite) != weapons.get(&kind).copied() {
                elite_weapons.insert(kind, elite);
            }
        }
        self.open_topped = OpenTopped {
            carriers,
            range_bonus,
            damage_multiplier,
            weapons,
            elite_weapons,
        };
    }

    pub fn uses_open_topped(&self) -> bool {
        !self.open_topped.empty()
    }

    pub fn is_open_topped_carrier(&self, kind: u16) -> bool {
        self.open_topped.is_carrier(kind)
    }

    /// Find a passenger riding inside an open-topped transport by unit ID.
    pub(crate) fn open_topped_passenger(&self, id: u32) -> Option<(u32, &Unit)> {
        if self.open_topped.empty() || self.transports.inside.is_empty() {
            return None;
        }
        for (&carrier, group) in &self.transports.inside {
            let Some(host) = self.ground_unit(carrier) else {
                continue;
            };
            if !self.open_topped.is_carrier(host.kind) {
                continue;
            }
            if let Some(u) = group.iter().find(|u| u.id == id) {
                return Some((carrier, u));
            }
        }
        None
    }

    /// Open-topped weapon for a passenger at its current rank, before `OpenTopped`
    /// range and damage bonuses.
    pub(crate) fn open_topped_choice(&self, u: &Unit) -> Option<SlotChoice> {
        self.open_topped_choice_at(u, self.rank(u))
    }

    fn open_topped_choice_at(&self, u: &Unit, rank: Rank) -> Option<SlotChoice> {
        if rank == Rank::Elite {
            self.open_topped
                .elite_weapons
                .get(&u.kind)
                .or_else(|| self.open_topped.weapons.get(&u.kind))
                .copied()
        } else {
            self.open_topped.weapons.get(&u.kind).copied()
        }
    }

    /// Who learns from a kill of `shooter`: the open-topped transport around
    /// it, or the passenger itself when that type cannot be promoted.
    pub(crate) fn open_topped_trainee(&self, shooter: u32) -> u32 {
        self.open_topped_passenger(shooter)
            .map(|(carrier, _)| carrier)
            .filter(|&id| {
                self.ground_unit(id)
                    .is_some_and(|host| self.veterancy.limit(host.kind) > 0)
            })
            .unwrap_or(shooter)
    }

    /// A passenger keeps the rest of a burst for the next tick only, with the
    /// reload and the count of a rank that it has held.
    pub(crate) fn open_topped_burst_is_valid(&self, p: &Unit, next: Pending) -> bool {
        self.open_topped_passenger(p.id).is_some()
            && (next.target() != 0 || self.ground_fire)
            && next.target() < self.next_id
            && next.target() != p.id
            && p.shots >= u32::from(next.fired())
            && self.held_ranks(p).any(|rank| {
                let choice = self.open_topped_choice_at(p, rank);
                let weapon = choice.and_then(|c| {
                    [c.main, c.air]
                        .into_iter()
                        .flatten()
                        .find(|sw| sw.slot == next.slot())
                });
                weapon.is_some_and(|sw| {
                    travelling(sw.weapon)
                        && self.veterancy.armed_at(p.kind, rank, sw.weapon).rof_ticks == p.cooldown
                        && self.tables_at(p.kind, rank).bursts.valid_slot(p.kind, next)
                })
            })
    }

    fn apply_open_topped_bonuses(&self, mut w: WeaponSpec) -> WeaponSpec {
        w.range = Fix::from_raw(
            w.range
                .raw()
                .saturating_add(self.open_topped.range_bonus)
                .min(MAX_WEAPON_RANGE),
        );
        let mult = self.open_topped.damage_factor();
        if mult != Decimal::ONE && w.damage > 0 {
            let scaled = mult.mul_int(w.damage).clamp(1, MAX_STAT);
            w.damage = scaled;
        }
        w
    }

    pub(crate) fn open_topped_fire_phase(&mut self, shots: &mut Shots) {
        if self.open_topped.empty() || self.transports.inside.is_empty() {
            return;
        }
        // Step 1: tick down every passenger's reload inside an open-topped carrier.
        let carrier_ids: Vec<u32> = self
            .transports
            .inside
            .keys()
            .copied()
            .filter(|&id| {
                self.ground_unit(id)
                    .is_some_and(|h| h.hp > 0 && self.open_topped.is_carrier(h.kind))
            })
            .collect();
        if carrier_ids.is_empty() {
            return;
        }
        for &carrier_id in &carrier_ids {
            if let Some(group) = self.transports.inside.get_mut(&carrier_id) {
                for p in group.iter_mut() {
                    p.cooldown = p.cooldown.saturating_sub(1);
                }
            }
        }
        // Step 2: fire ready passengers in carrier ID then seat slot order.
        let mut fired: Vec<(u32, usize, u32, Option<Pending>)> = Vec::new();
        for carrier_id in carrier_ids {
            let Some(host) = self.ground_unit(carrier_id) else {
                continue;
            };
            if host.hp <= 0 || host.walking_out() {
                continue;
            }
            let host_pos = (host.x, host.y);
            let host_owner = host.owner;
            let host_attack = host.attack;
            let host_ground = host.attack_ground;
            let group_len = self.transports.inside[&carrier_id].len();
            for slot_idx in 0..group_len {
                let pending = self
                    .transports
                    .inside
                    .get_mut(&carrier_id)
                    .and_then(|group| group[slot_idx].burst.take());
                let p = &self.transports.inside[&carrier_id][slot_idx];
                if p.hp <= 0 || (p.cooldown > 0 && pending.is_none()) {
                    continue;
                }
                let Some(choice) = self.open_topped_choice(p) else {
                    continue;
                };
                // Ground force-fire order on the Fortress.
                if let (Some(pos), true) = (host_ground, self.ground_fire) {
                    if let Some(sw) = choice.main {
                        let secondary = sw.slot == SECONDARY;
                        let tables = self.tables_for(p);
                        let allows_ground = tables.target_rules.allows_slot(p.kind, sw.slot, false);
                        if allows_ground && !self.takes_minds(p) {
                            let armed = self.veterancy.armed(p, sw.weapon);
                            let boosted = self.apply_open_topped_bonuses(armed);
                            let (boosted, crated) = self.crates.armed(p, boosted);
                            let min_range = tables.minimum_ranges.for_slot(p.kind, sw.slot);
                            let d2 = crate::dist2(pos.0 - host_pos.0, pos.1 - host_pos.1);
                            let r = i64::from(boosted.range.raw());
                            let in_band = (min_range * min_range..=r * r).contains(&d2);
                            let round = tables.passenger_round(p, sw, 0, pending);
                            if let (true, Some(next)) = (
                                in_band
                                    && pos != host_pos
                                    && !self.wall_blocks_from(host_pos, pos, boosted),
                                round,
                            ) {
                                let elite = tables.elite;
                                let blast = tables.blast(p.kind, None, secondary, armed);
                                let stops = self.weapon_subject_to_walls(boosted.source);
                                self.events.push(Event::OpenToppedFired {
                                    elite,
                                    carrier: carrier_id,
                                    shooter: p.id,
                                    kind: p.kind,
                                    slot: slot_idx as u8,
                                    secondary,
                                    target: 0,
                                });
                                let slot_id = crate::combat::slot(None, secondary);
                                let penetrates =
                                    self.weapon_penetrates_bunker(p.kind, slot_id, elite);
                                shots.fire_with(
                                    (p.id, host_owner),
                                    host_pos,
                                    boosted,
                                    ShotTarget::Ground(pos),
                                    None,
                                    blast,
                                    stops,
                                    ShotBoost::OpenTopped.crated(crated),
                                    penetrates,
                                );
                                fired.push((carrier_id, slot_idx, boosted.rof_ticks, next));
                                continue;
                            }
                        }
                    }
                }
                // The rest of a burst goes to the same target. Otherwise try the
                // Fortress's explicit attack target first, then acquire passively.
                let selected = pending
                    .map(Pending::target)
                    .or(host_attack)
                    .and_then(|tid| {
                        self.open_topped_check_target(p, host_pos, host_owner, choice, tid, true)
                    })
                    .or_else(|| {
                        (pending.is_none() && self.can_passive_acquire(p)).then(|| {
                            self.open_topped_passive_target(p, host_pos, host_owner, choice)
                        })?
                    });
                let Some((sw, target_id, armor, target_air)) = selected else {
                    continue;
                };
                let secondary = sw.slot == SECONDARY;
                let armed = self.veterancy.armed(p, sw.weapon);
                let boosted = self.apply_open_topped_bonuses(armed);
                let (boosted, crated) = self.crates.armed(p, boosted);
                let tables = self.tables_for(p);
                let Some(next) = tables.passenger_round(p, sw, target_id, pending) else {
                    continue;
                };
                let elite = tables.elite;
                let blast = tables.blast(p.kind, None, secondary, armed);
                let stops = !target_air && self.weapon_subject_to_walls(boosted.source);
                let is_mind = self.takes_minds(p);
                let (shooter, kind) = (p.id, p.kind);
                self.events.push(Event::OpenToppedFired {
                    elite,
                    carrier: carrier_id,
                    shooter,
                    kind,
                    slot: slot_idx as u8,
                    secondary,
                    target: target_id,
                });
                if is_mind {
                    shots.minds.push((shooter, target_id));
                } else {
                    let slot_id = crate::combat::slot(None, secondary);
                    let penetrates = self.weapon_penetrates_bunker(kind, slot_id, elite);
                    let penetrates = self.reaches_into_bunker(&boosted, target_id, penetrates);
                    let impact_armor = self.effective_impact_armor(target_id, armor, penetrates);
                    shots.fire_with(
                        (shooter, host_owner),
                        host_pos,
                        boosted,
                        ShotTarget::Object(target_id, impact_armor),
                        None,
                        blast,
                        stops,
                        ShotBoost::OpenTopped.crated(crated),
                        penetrates,
                    );
                }
                fired.push((carrier_id, slot_idx, boosted.rof_ticks, next));
            }
        }
        for (carrier_id, slot_idx, rof, next) in fired {
            let p = &mut self.transports.inside.get_mut(&carrier_id).unwrap()[slot_idx];
            p.cooldown = rof;
            p.burst = next;
            p.shots += 1;
        }
    }

    fn open_topped_slot_for(&self, p: &Unit, choice: SlotChoice, air: bool) -> Option<SlotWeapon> {
        let tables = self.tables_for(p);
        if air {
            if let Some(sw) = choice.air {
                return Some(sw);
            }
        }
        choice
            .main
            .filter(|sw| tables.target_rules.allows_slot(p.kind, sw.slot, air))
    }

    fn open_topped_check_target(
        &self,
        p: &Unit,
        host_pos: (Fix, Fix),
        host_owner: u8,
        choice: SlotChoice,
        target_id: u32,
        ordered: bool,
    ) -> Option<(SlotWeapon, u32, u8, bool)> {
        let TargetInfo { pos, armor, class } = self.target_info(target_id)?;
        let side = self.ground_unit(target_id).map(|u| u.owner).or_else(|| {
            let i = self
                .buildings
                .binary_search_by_key(&target_id, |b| b.id)
                .ok()?;
            Some(self.visible_controller(&self.buildings[i], host_owner))
        })?;
        if side == host_owner || side == OWNER_NEUTRAL {
            return None;
        }
        let sw = self.open_topped_slot_for(p, choice, class.air)?;
        let tables = self.tables_for(p);
        if !class.air
            && (!self.naval_allows_primary(p.kind, target_id)
                || self.hidden_from(host_owner, p.kind, target_id))
        {
            return None;
        }
        if self.takes_minds(p) {
            if host_owner != p.owner || !self.can_control(p.id, target_id, ordered) {
                return None;
            }
        } else if sw.weapon.damage_against(armor) <= 0 {
            return None;
        }
        let visible = self.exploration.is_none()
            || self.cell_knowledge(
                host_owner,
                pos.0.to_int_floor() as u16,
                pos.1.to_int_floor() as u16,
            ) == Some(CellKnowledge::Visible);
        if !visible {
            return None;
        }
        let range = i64::from(
            sw.weapon
                .range
                .raw()
                .saturating_add(self.open_topped.range_bonus)
                .min(MAX_WEAPON_RANGE),
        );
        let dx = i64::from((pos.0 - host_pos.0).raw()).abs();
        let dy = i64::from((pos.1 - host_pos.1).raw()).abs();
        if dx > range || dy > range {
            return None;
        }
        let d2 = dx * dx + dy * dy;
        let min_range = tables.minimum_ranges.for_slot(p.kind, sw.slot);
        if d2 < min_range * min_range || d2 > range * range {
            return None;
        }
        if !class.air && self.wall_blocks_from(host_pos, pos, sw.weapon) {
            return None;
        }
        Some((sw, target_id, armor, class.air))
    }

    fn open_topped_passive_target(
        &self,
        p: &Unit,
        host_pos: (Fix, Fix),
        host_owner: u8,
        choice: SlotChoice,
    ) -> Option<(SlotWeapon, u32, u8, bool)> {
        let is_mind = self.takes_minds(p);
        if is_mind && (host_owner != p.owner || self.mind_is_full(p)) {
            return None;
        }
        let tables = self.tables_for(p);
        let ground_sw = self.open_topped_slot_for(p, choice, false);
        let air_sw = self.open_topped_slot_for(p, choice, true);
        if ground_sw.is_none() && air_sw.is_none() {
            return None;
        }
        let bonus = self.open_topped.range_bonus;
        let max_range = [ground_sw, air_sw]
            .into_iter()
            .flatten()
            .map(|sw| {
                i64::from(
                    sw.weapon
                        .range
                        .raw()
                        .saturating_add(bonus)
                        .min(MAX_WEAPON_RANGE),
                )
            })
            .max()
            .unwrap_or(0);
        let mut best: Option<(i64, u32, SlotWeapon, u8, bool)> = None;
        for u in &self.units {
            if u.hp <= 0 || u.owner == host_owner || u.owner == OWNER_NEUTRAL {
                continue;
            }
            let dx = i64::from((u.x - host_pos.0).raw()).abs();
            let dy = i64::from((u.y - host_pos.1).raw()).abs();
            if dx > max_range || dy > max_range {
                continue;
            }
            let air = u.is_airborne();
            let Some(sw) = (if air { air_sw } else { ground_sw }) else {
                continue;
            };
            let range = i64::from(
                sw.weapon
                    .range
                    .raw()
                    .saturating_add(bonus)
                    .min(MAX_WEAPON_RANGE),
            );
            if dx > range || dy > range {
                continue;
            }
            let d2 = dx * dx + dy * dy;
            let min_range = tables.minimum_ranges.for_slot(p.kind, sw.slot);
            if d2 < min_range * min_range || d2 > range * range {
                continue;
            }
            if best.is_some_and(|(bd2, bid, ..)| (d2, u.id) >= (bd2, bid)) {
                continue;
            }
            if is_mind {
                if !self.can_control(p.id, u.id, false) {
                    continue;
                }
            } else if sw.weapon.damage_against(u.armor) <= 0 {
                continue;
            }
            if !air
                && (!self.naval_allows_primary(p.kind, u.id)
                    || self.hidden_from(host_owner, p.kind, u.id))
            {
                continue;
            }
            let visible = self.exploration.is_none()
                || self.cell_knowledge(
                    host_owner,
                    u.x.to_int_floor() as u16,
                    u.y.to_int_floor() as u16,
                ) == Some(CellKnowledge::Visible);
            if !visible {
                continue;
            }
            if !air && self.wall_blocks_from(host_pos, (u.x, u.y), sw.weapon) {
                continue;
            }
            best = Some((d2, u.id, sw, u.armor, air));
        }
        best.map(|(_, id, sw, armor, air)| (sw, id, armor, air))
    }

    pub(crate) fn validate_open_topped(&self) -> Result<(), SaveError> {
        let ot = &self.open_topped;
        if ot.empty() {
            require(
                ot.range_bonus == 0
                    && ot.damage_multiplier.is_none()
                    && ot.weapons.is_empty()
                    && ot.elite_weapons.is_empty(),
                "open-topped data without carriers",
            )?;
            return Ok(());
        }
        require(!self.uses_legacy_kernels(), "open-topped in legacy kernel")?;
        let transport = self
            .transport_rules()
            .ok_or_else(|| SaveError("invalid save: open-topped without transports".into()))?;
        require(
            (0..=MAX_WEAPON_RANGE).contains(&ot.range_bonus)
                && ot
                    .damage_multiplier
                    .is_none_or(|d| d > Decimal::ZERO && d <= MAX_MULTIPLIER && d != Decimal::ONE)
                && ot.carriers.iter().all(|&k| transport.has_carrier(k)),
            "invalid open-topped rules",
        )?;
        for (&kind, choice) in ot.weapons.iter().chain(&ot.elite_weapons) {
            require(
                transport.has_passenger(kind),
                "invalid open-topped passenger",
            )?;
            choice.validate()?;
        }
        Ok(())
    }
}
