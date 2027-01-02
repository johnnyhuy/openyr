//! Tesla Troopers charge a Tesla Coil. New matches store the charged
//! weapon of each overpowerable building kind and the assault weapon of
//! each charging infantry kind after the setup fingerprint. Older saves
//! have no table, so troopers hurt their own coil as they always did and
//! coils fire only on grid power.
use crate::{
    combat::types,
    hash::Hasher,
    save::{require, SaveError},
    Building, Sim, Unit, WeaponSpec,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

/// Troopers that keep an unpowered coil working with its ordinary bolt.
const ONLINE_DONORS: u32 = 2;
/// Troopers that charge an unpowered coil to its charged bolt. A powered
/// coil needs only one, following the `ElectricAssault` warhead page over
/// the passing count on the `IsElectricBolt` page.
const CHARGED_DONORS_OFFLINE: u32 = 3;

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Overpower {
    coils: BTreeMap<u16, WeaponSpec>,
    assaults: BTreeMap<u16, WeaponSpec>,
}

fn gap(pos: crate::Fix, min: u16, len: u16) -> i64 {
    let start = i64::from(min) * 256;
    let end = start + i64::from(len) * 256;
    let p = i64::from(pos.raw());
    (p - p.clamp(start, end)).abs()
}

/// Distance from a point to a footprint's edge, in leptons.
pub(crate) fn edge_distance(u: &Unit, b: &Building) -> (crate::Fix, crate::Fix) {
    (
        crate::Fix::from_raw(gap(u.x, b.cell.0, b.size.0) as i32),
        crate::Fix::from_raw(gap(u.y, b.cell.1, b.size.1) as i32),
    )
}

impl Overpower {
    pub(crate) fn empty(&self) -> bool {
        self.coils.is_empty() && self.assaults.is_empty()
    }

    pub(crate) fn assault(&self, kind: u16) -> Option<WeaponSpec> {
        self.assaults.get(&kind).copied()
    }

    /// What a charged coil of this kind fires.
    pub(crate) fn charged(&self, kind: u16) -> Option<WeaponSpec> {
        self.coils.get(&kind).copied()
    }

    pub(crate) fn is_coil(&self, kind: u16) -> bool {
        self.coils.contains_key(&kind)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"OVERPOW1"));
        h.write_u64(self.coils.len() as u64);
        for (&kind, w) in &self.coils {
            h.write_u64(kind.into());
            w.hash(h);
        }
        h.write_u64(self.assaults.len() as u64);
        for (&kind, w) in &self.assaults {
            h.write_u64(kind.into());
            w.hash(h);
        }
    }

    pub(crate) fn validate(&self) -> Result<(), SaveError> {
        for w in self.coils.values().chain(self.assaults.values()) {
            crate::save::weapon(*w)?;
            require(w.hurts(), "invalid overpower weapon")?;
        }
        Ok(())
    }

    fn load(kinds: &[String], rules: &Rules) -> Self {
        let mut table = Self::default();
        for (kind, t) in types(kinds, rules) {
            let Some(secondary) = t.secondary.as_deref() else {
                continue;
            };
            let Some(weapon) = WeaponSpec::from_rules(rules, secondary).filter(|w| w.hurts())
            else {
                continue;
            };
            if t.kind == TechnoKind::Building && t.overpowerable == Some(true) {
                table.coils.insert(kind, weapon);
            }
            if t.kind == TechnoKind::Infantry
                && rules
                    .weapons
                    .get(secondary)
                    .and_then(|w| w.warhead.as_deref())
                    .and_then(|id| rules.warheads.get(id))
                    .is_some_and(|wh| wh.electric_assault == Some(true))
            {
                table.assaults.insert(kind, weapon);
            }
        }
        table
    }
}

/// Troopers currently charging this coil: alive, same owner, ordered at
/// it, and close enough for their assault weapon to reach its edge. One
/// still on its way out of a barracks fires nothing and does not count. The
/// charge lasts only while they hold that order in reach, so a trooper
/// who stops, dies or walks away stops counting on the next tick.
pub(crate) fn donors(sim: &Sim, coil: &Building) -> u32 {
    sim.units
        .iter()
        .filter(|u| {
            u.hp > 0
                && !u.walking_out()
                && u.owner == coil.owner
                && u.attack == Some(coil.id)
                && sim.overpower.assault(u.kind).is_some_and(|w| {
                    let (dx, dy) = edge_distance(u, coil);
                    crate::weapon_reaches(dx, dy, w.range, false)
                        && !sim.wall_blocks_aim(
                            u,
                            crate::blast::nearest_cell(coil, (u.x, u.y)),
                            false,
                            w,
                        )
                })
        })
        .count() as u32
}

/// What troopers make of a building this tick.
pub(crate) struct Supply {
    pub(crate) weapon: WeaponSpec,
    pub(crate) online: bool,
    /// It fires its second weapon instead of its first.
    pub(crate) charged: bool,
}

/// The weapon a coil fires with and whether it works at all. One donor
/// charges a powered coil, two keep an unpowered coil working with its
/// ordinary bolt, and three charge it even without power.
pub(crate) fn effective(
    sim: &Sim,
    coil: &Building,
    primary: WeaponSpec,
    grid_online: bool,
) -> Supply {
    let Some(op) = sim.overpower.charged(coil.kind) else {
        return Supply {
            weapon: primary,
            online: grid_online,
            charged: false,
        };
    };
    let n = donors(sim, coil);
    let online = grid_online || n >= ONLINE_DONORS;
    let charged = (grid_online && n >= 1) || n >= CHARGED_DONORS_OFFLINE;
    Supply {
        weapon: if charged { op } else { primary },
        online,
        charged,
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint. A save without this
    /// table keeps coils on grid power alone.
    pub fn configure_overpower(&mut self, kinds: &[String], rules: &Rules) {
        self.overpower = Overpower::load(kinds, rules);
    }

    pub fn charges_coils(&self) -> bool {
        !self.overpower.empty()
    }

    /// Whether this unit can charge that building: it carries an electric
    /// assault weapon and the building is its own overpowerable coil.
    pub fn can_charge_coil(&self, id: u32, coil: u32) -> bool {
        let Some(u) = self.units.iter().find(|u| u.id == id && u.hp > 0) else {
            return false;
        };
        if self.overpower.assault(u.kind).is_none() {
            return false;
        }
        self.buildings.iter().any(|b| {
            b.id == coil
                && b.hp > 0
                && b.owner == u.owner
                && b.owner != crate::OWNER_NEUTRAL
                && self.overpower.is_coil(b.kind)
        })
    }

    /// The assault weapon when this unit's attack target is its own coil
    /// in reach. `Some` with the weapon means the shot charges, never hurts.
    pub(crate) fn charge_shot(&self, u: &Unit, target: u32) -> Option<WeaponSpec> {
        let weapon = self.overpower.assault(u.kind)?;
        let b = self
            .buildings
            .iter()
            .find(|b| b.id == target && b.hp > 0 && b.owner == u.owner)?;
        if !self.overpower.is_coil(b.kind) {
            return None;
        }
        let (dx, dy) = edge_distance(u, b);
        let clear =
            !self.wall_blocks_aim(u, crate::blast::nearest_cell(b, (u.x, u.y)), false, weapon);
        (crate::weapon_reaches(dx, dy, weapon.range, false) && clear).then_some(weapon)
    }

    /// Whether this unit is ordered at its own coil, in reach or not.
    pub(crate) fn holds_charge(&self, u: &Unit, target: u32) -> bool {
        if self.overpower.assault(u.kind).is_none() {
            return false;
        }
        self.buildings.iter().any(|b| {
            b.id == target && b.hp > 0 && b.owner == u.owner && self.overpower.is_coil(b.kind)
        })
    }
}

#[cfg(test)]
mod tests;
