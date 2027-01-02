//! One-use infantry orders. Ownership and health change only at the perimeter.
use crate::{
    beside_footprint,
    garrison::{cell, stop_entry},
    hash::Hasher,
    save::{require, SaveError},
    terrain::Loco,
    Building, Event, PlayerSight, Role, Sim, Unit, OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Rules, TechnoKind};

mod recovery;
use recovery::Recovery;
pub use recovery::SiteBenefit;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineerAction {
    Capture,
    Repair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    role: Role,
    capture: bool,
    repair: bool,
    civilian: bool,
    startup: u32,
    amount: u32,
    delay: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineerRules {
    infantry: BTreeSet<u16>,
    sites: BTreeMap<u16, Site>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    recovery: BTreeMap<SiteBenefit, Recovery>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Order {
    building: u32,
    owner: u8,
    action: EngineerAction,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Engineers {
    rules: Option<EngineerRules>,
    pub orders: BTreeMap<u32, Order>,
    // Building id to ticks before its next payment.
    income: BTreeMap<u32, u32>,
}

impl Engineers {
    pub(crate) fn empty(&self) -> bool {
        self.rules.is_none() && self.orders.is_empty() && self.income.is_empty()
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        let Some(rules) = &self.rules else { return };
        h.write_u64(0x454e_4749);
        h.write_u64(rules.infantry.len() as u64);
        for &kind in &rules.infantry {
            h.write_u64(kind.into());
        }
        h.write_u64(rules.sites.len() as u64);
        for (&kind, site) in &rules.sites {
            h.write_u64(kind.into());
            h.write_u64(site.role as u64);
            for flag in [site.capture, site.repair, site.civilian] {
                h.write_u64(flag.into());
            }
            for n in [site.startup, site.amount, site.delay] {
                h.write_u64(n.into());
            }
        }
        if !rules.recovery.is_empty() {
            h.write_u64(0x4845_414c);
            h.write_u64(rules.recovery.len() as u64);
            for (&benefit, recovery) in &rules.recovery {
                h.write_u64(benefit as u64);
                recovery.hash(h);
            }
        }
        h.write_u64(self.orders.len() as u64);
        for (&id, o) in &self.orders {
            h.write_u64(id.into());
            h.write_u64(o.building.into());
            h.write_u64(o.owner.into());
            h.write_u64(o.action as u64);
        }
        h.write_u64(self.income.len() as u64);
        for (&id, &ticks) in &self.income {
            h.write_u64(id.into());
            h.write_u64(ticks.into());
        }
    }
}

impl Sim {
    pub fn configure_engineers(&mut self, kinds: &[String], rules: &Rules) {
        if !self.engineers.empty() {
            return;
        }
        let mut table = EngineerRules::default();
        let number = |value: Option<i64>| value.and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
        for (i, id) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(id)) else {
                continue;
            };
            match t.kind {
                TechnoKind::Infantry if t.engineer == Some(true) => {
                    table.infantry.insert(kind);
                }
                TechnoKind::Building
                    if t.defined
                        && t.invisible_in_game != Some(true)
                        && t.selectable != Some(false) =>
                {
                    table.sites.insert(
                        kind,
                        Site {
                            role: crate::building::building_role(t),
                            capture: t.capturable == Some(true),
                            repair: t.repairable != Some(false),
                            civilian: t.civilian_garrison(),
                            startup: number(t.produce_cash_startup),
                            amount: number(t.produce_cash_amount),
                            delay: number(t.produce_cash_delay),
                        },
                    );
                }
                _ => {}
            }
        }
        if !table.infantry.is_empty() && !table.sites.is_empty() {
            for benefit in [SiteBenefit::Hospital, SiteBenefit::MachineShop] {
                if let Some(r) = Recovery::load(benefit, rules, kinds, &table.sites) {
                    table.recovery.insert(benefit, r);
                }
            }
            self.engineers.rules = Some(table);
        }
    }

    pub fn engineer_rules(&self) -> Option<&EngineerRules> {
        self.engineers.rules.as_ref()
    }

    /// Old matches can acquire the rules once their saved state hash has matched.
    pub fn restore_engineers(&mut self, expected: Option<&EngineerRules>) -> bool {
        if self.engineers.empty() {
            self.engineers.rules = expected.cloned();
        }
        let Some(current) = expected else {
            return self.engineer_rules().is_none();
        };
        let uses_air = self.uses_air_rules();
        let Some(saved) = &mut self.engineers.rules else {
            return false;
        };
        // Pre-airfield saves recorded `Role::Combat` for `Factory=AircraftType` sites.
        let sites_match = saved.sites.len() == current.sites.len()
            && saved
                .sites
                .iter()
                .zip(&current.sites)
                .all(|((sk, sv), (ck, cv))| {
                    sk == ck
                        && (sv == cv
                            || (!uses_air
                                && sv.role == Role::Combat
                                && cv.role == Role::Airfield
                                && Site {
                                    role: Role::Airfield,
                                    ..*sv
                                } == *cv))
                });
        // Saves from before site recovery have the engineer table without
        // either benefit. Preserve every previously checked rule.
        if saved.recovery.is_empty() && sites_match && saved.infantry == current.infantry {
            saved.recovery.clone_from(&current.recovery);
        }
        sites_match && saved.infantry == current.infantry && saved.recovery == current.recovery
    }

    pub fn is_engineer(&self, u: &Unit) -> bool {
        u.hp > 0
            && u.owner == OWNER_PLAYER
            && u.loco == Loco::Foot
            && u.role == Role::Combat
            && u.speed.raw() > 0
            && u.master().is_none()
            && self
                .engineer_rules()
                .is_some_and(|r| r.infantry.contains(&u.kind))
    }

    /// The invalid wrench is still useful on an intact repairable structure.
    pub fn engineer_action(&self, b: &Building, sight: PlayerSight) -> Option<EngineerAction> {
        let site = self.engineer_rules()?.sites.get(&b.kind)?;
        if b.hp <= 0 || !sight.building(self, b) {
            return None;
        }
        if b.owner != OWNER_PLAYER && site.capture && self.occupants(b.id).is_empty() {
            return Some(EngineerAction::Capture);
        }
        let repair = b.owner == OWNER_PLAYER
            || (b.owner == OWNER_NEUTRAL && site.civilian && self.allows_garrison(b, OWNER_PLAYER));
        (repair && site.repair).then_some(EngineerAction::Repair)
    }

    fn engineer_eligible(
        &self,
        u: &Unit,
        b: &Building,
        action: EngineerAction,
        sight: PlayerSight,
    ) -> bool {
        self.is_engineer(u)
            && self.engineer_action(b, sight) == Some(action)
            && (action != EngineerAction::Repair || b.hp < b.max_hp)
    }

    pub fn can_send_engineer(
        &self,
        u: &Unit,
        b: &Building,
        action: EngineerAction,
        sight: PlayerSight,
    ) -> bool {
        self.engineer_eligible(u, b, action, sight)
            && self.player_routes(sight).approach_path(u, b).is_some()
    }

    pub(crate) fn order_engineer(
        &mut self,
        id: u32,
        building: u32,
        action: EngineerAction,
        sight: PlayerSight,
    ) {
        let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        let Some(b) = self.buildings.iter().find(|b| b.id == building) else {
            return;
        };
        let u = &self.units[i];
        if !self.engineer_eligible(u, b, action, sight) {
            return;
        }
        let Some(path) = self.routes().approach_path(u, b) else {
            return;
        };
        let order = Order {
            building,
            owner: b.owner,
            action,
        };
        self.cancel_entry(id);
        self.start_approach(i, path);
        self.engineers.orders.insert(id, order);
    }

    pub(crate) fn engineer_sent_to(&self, building: u32) -> bool {
        (self.engineers.orders.values()).any(|o| o.building == building)
    }

    pub(crate) fn cancel_engineers_at(&mut self, building: u32) {
        self.engineers.income.remove(&building);
        let units = &mut self.units;
        self.engineers.orders.retain(|&id, o| {
            if o.building != building {
                return true;
            }
            if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
                stop_entry(&mut units[i]);
            }
            false
        });
    }

    pub(crate) fn cash_phase(&mut self) {
        if self.engineers.income.is_empty() {
            return;
        }
        let Some(rules) = &self.engineers.rules else {
            return;
        };
        let mut payment = 0i64;
        self.engineers.income.retain(|&id, remaining| {
            let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) else {
                return false;
            };
            let b = &self.buildings[i];
            if b.owner != OWNER_PLAYER {
                return false;
            }
            let Some(site) = rules.sites.get(&b.kind) else {
                return false;
            };
            *remaining -= 1;
            if *remaining == 0 {
                payment += i64::from(site.amount);
                *remaining = site.delay;
            }
            true
        });
        if payment > 0 {
            self.add_income(payment);
        }
    }

    fn add_income(&mut self, value: i64) {
        self.earn(OWNER_PLAYER, value);
    }

    pub(crate) fn resolve_engineers(&mut self, sight: PlayerSight) {
        if self.engineers.orders.is_empty() {
            return;
        }
        // Check the original owner before any arrivals change it. Collecting
        // arrivals in unit id order breaks ties without reserving the first job.
        let mut orders = std::mem::take(&mut self.engineers.orders);
        let mut arrivals = Vec::new();
        orders.retain(|&id, order| {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                return false;
            };
            let Ok(j) = self
                .buildings
                .binary_search_by_key(&order.building, |b| b.id)
            else {
                stop_entry(&mut self.units[i]);
                return false;
            };
            let b = &self.buildings[j];
            let u = &self.units[i];
            if b.owner != order.owner || !self.engineer_eligible(u, b, order.action, sight) {
                stop_entry(&mut self.units[i]);
                return false;
            }
            if u.walking_out() || !beside_footprint(b.cell, b.size, cell(u)) {
                return u.target.is_some();
            }
            arrivals.push((id, j));
            true
        });

        for (id, j) in arrivals {
            let Some(order) = orders.remove(&id) else {
                continue;
            };
            let i = self.units.binary_search_by_key(&id, |u| u.id).unwrap();
            let b = &self.buildings[j];
            let kind = b.kind;
            let building = b.id;
            let site = self.engineers.rules.as_ref().unwrap().sites[&kind];
            self.units.remove(i);
            self.repairs.remove(&building);
            match order.action {
                EngineerAction::Capture => {
                    let old_role = self.buildings[j].role;
                    let role = if old_role == Role::Combat {
                        site.role
                    } else {
                        old_role
                    };
                    self.settle_mind(building);
                    self.prepare_factory_capture(role, building);
                    self.defences.capture(building, kind);
                    self.count_capture(order.owner, OWNER_PLAYER, kind);
                    self.buildings[j].owner = OWNER_PLAYER;
                    self.buildings[j].rally = None;
                    self.buildings[j].role = role;
                    self.forget_factory(order.owner, old_role, building);
                    self.forget_refinery(building);
                    let theirs = self.held_by(order.owner);
                    self.transfer_airfield(building, order.owner, OWNER_PLAYER);
                    self.transfer_dock(building, order.owner, OWNER_PLAYER);
                    self.count_taken(&theirs, order.owner, OWNER_PLAYER);
                    if order.owner == OWNER_NEUTRAL && site.startup != 0 {
                        self.add_income(i64::from(site.startup));
                    }
                    if site.amount > 0 && site.delay > 0 {
                        self.engineers.income.insert(building, site.delay);
                    }
                    self.evacuate_support(building);
                    self.on_bunker_owner_changed(building, OWNER_PLAYER);
                    self.events
                        .push(Event::BuildingCaptured { id: building, kind });
                }
                EngineerAction::Repair => {
                    self.buildings[j].hp = self.buildings[j].max_hp;
                    self.events.push(Event::EngineerRepaired { id: building });
                }
            }
            // The next arrival can repair a newly captured site. Once the
            // work is done, spare engineers finish their walks without entering.
            let b = &self.buildings[j];
            let needs_repair = site.repair && b.hp < b.max_hp;
            orders.retain(|_, next| {
                if next.building != building {
                    return true;
                }
                if needs_repair {
                    next.owner = b.owner;
                    next.action = EngineerAction::Repair;
                }
                needs_repair
            });
            for other in &mut self.units {
                if other.attack == Some(id)
                    || (other.attack == Some(building)
                        && other.owner == OWNER_PLAYER
                        && order.action == EngineerAction::Capture)
                {
                    other.set_attack_target(None);
                    stop_entry(other);
                }
            }
        }
        self.engineers.orders = orders;
    }

    pub(crate) fn validate_engineers(&self) -> Result<(), SaveError> {
        let state = &self.engineers;
        let Some(rules) = self.engineer_rules() else {
            return require(state.empty(), "engineer state without rules");
        };
        require(
            !rules.infantry.is_empty()
                && !rules.sites.is_empty()
                && rules.recovery.values().all(|r| r.valid(rules))
                && rules.infantry.iter().all(|k| !rules.sites.contains_key(k)),
            "invalid engineer rules",
        )?;
        let site = |id| {
            self.buildings
                .binary_search_by_key(&id, |b| b.id)
                .ok()
                .and_then(|j| {
                    let b = &self.buildings[j];
                    Some((b, rules.sites.get(&b.kind)?))
                })
        };
        for (&id, o) in &state.orders {
            let u = self
                .units
                .binary_search_by_key(&id, |u| u.id)
                .ok()
                .map(|i| &self.units[i]);
            require(
                u.is_some_and(|u| {
                    self.is_engineer(u)
                        && u.target.is_some()
                        && u.attack.is_none()
                        && u.guard.is_none()
                }) && !self.garrisons.orders.contains_key(&id)
                    && site(o.building).is_some_and(|(b, s)| {
                        b.owner == o.owner
                            && match o.action {
                                EngineerAction::Capture => s.capture && b.owner != OWNER_PLAYER,
                                EngineerAction::Repair => {
                                    s.repair
                                        && (b.owner == OWNER_PLAYER
                                            || (b.owner == OWNER_NEUTRAL && s.civilian))
                                }
                            }
                    }),
                "invalid engineer order",
            )?;
        }
        for (&id, &remaining) in &state.income {
            require(
                site(id).is_some_and(|(b, s)| {
                    b.owner == OWNER_PLAYER
                        && s.capture
                        && s.amount > 0
                        && (1..=s.delay).contains(&remaining)
                }),
                "invalid income countdown",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
