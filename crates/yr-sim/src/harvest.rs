//! Manual orders and the automatic gathering loop share one destination.
use crate::{
    garrison, hash::Hasher, save, Harvest, PlayerSight, Role, Sim, Unit, OWNER_NEUTRAL,
    OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use yr_rules::{Decimal, Rules, TechnoKind};

#[cfg(test)]
mod reachable_tests;
#[cfg(test)]
mod refinery_tests;
#[cfg(test)]
mod tests;

/// Resolved per-match rules. Older saves omit the table.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OrePurifiers {
    kinds: BTreeSet<u16>,
    bonus: Decimal,
}

impl OrePurifiers {
    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"OREPUR01"));
        h.write_i64(self.bonus.units());
        h.write_u64(self.kinds.len() as u64);
        for &kind in &self.kinds {
            h.write_u64(kind.into());
        }
    }

    pub(super) fn validate(&self, legacy: bool) -> Result<(), save::SaveError> {
        save::require(
            !legacy && !self.kinds.is_empty() && self.bonus > Decimal::ZERO,
            "invalid ore purifier rules",
        )
    }
}

impl Unit {
    pub(super) fn finish_harvest(&mut self) {
        self.harvest = Harvest::Idle;
        self.resume_ore = None;
        self.refinery = None;
    }

    pub(super) fn cancel_harvest(&mut self) {
        if self.harvest != Harvest::Idle || self.refinery.is_some() {
            self.finish_harvest();
            garrison::stop_entry(self);
        }
    }
}

/// Ticks a harvester waits before it looks for ore again. It looks on the
/// tick after them.
pub(crate) const ORE_WAIT_TICKS: u32 = 150;

impl Sim {
    /// Seat the Yuri's Revenge delivery bonus after the setup fingerprint.
    pub fn configure_ore_purifiers(&mut self, kinds: &[String], rules: &Rules) {
        self.ore_purifiers = None;
        let Some(bonus) = rules.globals.purifier_bonus.filter(|&b| b > Decimal::ZERO) else {
            return;
        };
        if self.uses_legacy_kernels() {
            return;
        }
        let kinds: BTreeSet<_> = kinds
            .iter()
            .enumerate()
            .filter(|(_, id)| {
                rules.techno(id).is_some_and(|ty| {
                    ty.kind == TechnoKind::Building && ty.ore_purifier == Some(true)
                })
            })
            .filter_map(|(i, _)| u16::try_from(i).ok())
            .collect();
        if !kinds.is_empty() {
            self.ore_purifiers = Some(OrePurifiers { kinds, bonus });
        }
    }

    pub fn uses_ore_purifiers(&self) -> bool {
        self.ore_purifiers.is_some()
    }

    pub(super) fn ore_delivery_value(&self, owner: u8, cargo: i64) -> i64 {
        let Some(purifiers) = &self.ore_purifiers else {
            return cargo;
        };
        if owner == OWNER_NEUTRAL {
            return cargo;
        }
        // Yuri's Revenge keeps the bonus in low power. Count the owner and
        // live structures at payout so a capture or loss needs no cached update.
        let count = self
            .buildings
            .iter()
            .filter(|b| {
                b.owner == owner
                    && b.hp > 0
                    && b.packing.is_none()
                    && purifiers.kinds.contains(&b.kind)
            })
            .count();
        // Cargo fits i32 and the building count fits the u32 ID space.
        let cargo = i128::from(cargo);
        let bonus = cargo * count as i128 * i128::from(purifiers.bonus.units())
            / i128::from(Decimal::ONE.units());
        (cargo + bonus).min(i128::from(save::MAX_STAT)) as i64
    }

    /// Send gatherers to ore they can reach in new matches. Older saves
    /// omit the flag and keep choosing by distance alone.
    pub fn enable_reachable_ore(&mut self) {
        self.reachable_ore = true;
    }

    pub fn uses_reachable_ore(&self) -> bool {
        self.reachable_ore
    }

    pub(super) fn order_harvest(&mut self, id: u32, cell: Option<(u16, u16)>, sight: PlayerSight) {
        let Some(i) = self
            .units
            .iter()
            .position(|u| u.id == id && u.hp > 0 && u.role == Role::Harvester)
        else {
            return;
        };
        let u = &self.units[i];
        if let Some(cell) = cell {
            let routes = if u.owner == OWNER_PLAYER {
                self.player_routes(sight)
            } else {
                self.routes()
            };
            if !routes.can_harvest_at(u, cell) {
                return;
            }
            // Repeating a click must not restart a turn or the loading timer.
            match u.harvest {
                Harvest::ToOre(x, y) if cell == (x, y) => return,
                Harvest::Loading(_) if cell == garrison::cell(u) => return,
                Harvest::ToRefinery(..) | Harvest::Unloading(_) => {
                    self.units[i].resume_ore = Some(cell);
                    return;
                }
                _ => {}
            }
        } else if !matches!(u.harvest, Harvest::Idle | Harvest::Waiting(_)) {
            return;
        }
        let full = u.bails >= self.carry_limit(i);
        let Some(u) = self.interrupt_unit(id) else {
            return;
        };
        garrison::stop_entry(u);
        u.guard = None;
        u.attack = None;
        u.cancel_salvo();
        if full {
            u.resume_ore = cell;
            u.harvest = Harvest::ToRefinery(u16::MAX, u16::MAX);
        } else {
            let (x, y) = cell.unwrap_or((u16::MAX, u16::MAX));
            u.harvest = Harvest::ToOre(x, y);
        }
    }

    /// Send a loaded gatherer home without a new gathering trip. This is
    /// the same state the harvest order enters for a full load, so the
    /// delivery itself follows the ordinary loop.
    pub(super) fn order_return_to_refinery(&mut self, id: u32) {
        let Some(u) = self.interrupt_unit(id) else {
            return;
        };
        garrison::stop_entry(u);
        u.guard = None;
        u.attack = None;
        u.cancel_salvo();
        u.resume_ore = None;
        u.harvest = Harvest::ToRefinery(u16::MAX, u16::MAX);
    }
}
