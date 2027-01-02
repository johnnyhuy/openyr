//! A passenger selects a numbered weapon. Keep the carrier's own weapon
//! intact so a reservation, cancellation or release needs no weapon swap.
use super::{require, Hasher, Loco, Rules, SaveError, Sim, TransportRules, Unit};
use crate::{
    combat::{PRIMARY, SECONDARY},
    veterancy::Rank,
    Fix, WeaponSpec, OWNER_PLAYER,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Gunners {
    modes: BTreeMap<u16, u8>,
    weapons: BTreeMap<u16, BTreeMap<u8, WeaponSpec>>,
}

pub(crate) fn supported(w: &WeaponSpec) -> bool {
    w.range > Fix::ZERO
        && w.rof_ticks > 0
        && (w.damage > 0 || (w.damage < 0 && w.projectile_speed == Fix::ZERO))
}

impl Gunners {
    pub(super) fn resolve(table: &TransportRules, kinds: &[String], rules: &Rules) -> Option<Self> {
        let mut weapons = BTreeMap::new();
        for (&kind, seats) in &table.carriers {
            let t = rules.techno(&kinds[usize::from(kind)])?;
            if !t.gunner || seats.capacity != 1 {
                continue;
            }
            let slots: BTreeMap<_, _> = t
                .weapons
                .iter()
                .filter_map(|(&mode, id)| {
                    Some((mode, WeaponSpec::from_rules(rules, id).filter(supported)?))
                })
                .collect();
            if !slots.is_empty() {
                weapons.insert(kind, slots);
            }
        }
        if weapons.is_empty() {
            return None;
        }
        let modes: BTreeMap<_, _> = table
            .sizes
            .keys()
            .filter_map(|&kind| {
                let mode = rules.techno(&kinds[usize::from(kind)])?.ifv_mode?;
                (mode < 64).then_some((kind, mode))
            })
            .collect();
        (!modes.is_empty()).then_some(Self { modes, weapons })
    }

    pub(super) fn validate(&self, table: &TransportRules) -> Result<(), SaveError> {
        require(
            !self.modes.is_empty()
                && !self.weapons.is_empty()
                && self
                    .modes
                    .iter()
                    .all(|(k, &m)| table.sizes.contains_key(k) && m < 64),
            "invalid passenger modes",
        )?;
        for (kind, slots) in &self.weapons {
            require(
                table.carriers.get(kind).is_some_and(|s| s.capacity == 1) && !slots.is_empty(),
                "invalid gunner carrier",
            )?;
            for (&mode, &w) in slots {
                require(mode < 64 && supported(&w), "invalid gunner weapon")?;
                crate::save::weapon(w)?;
            }
        }
        Ok(())
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"GUNNER01"));
        h.write_u64(self.modes.len() as u64);
        for (&kind, &mode) in &self.modes {
            h.write_u64(kind.into());
            h.write_u64(mode.into());
        }
        h.write_u64(self.weapons.len() as u64);
        for (&kind, slots) in &self.weapons {
            h.write_u64(kind.into());
            h.write_u64(slots.len() as u64);
            for (&mode, w) in slots {
                h.write_u64(mode.into());
                w.hash(h);
            }
        }
    }
}

impl Sim {
    /// The numbered weapon of a type before any rank changes it.
    pub(crate) fn numbered_weapon(&self, kind: u16, mode: u8) -> Option<&WeaponSpec> {
        (self.transport_rules())
            .and_then(|r| r.gunners.as_ref()?.weapons.get(&kind)?.get(&mode))
            .or_else(|| self.gattlings.weapon(kind, mode))
    }

    fn gunner(&self, u: &Unit, rank: Rank) -> Option<(u8, WeaponSpec)> {
        let passenger = self.passengers(u.id).first()?;
        let rules = self.transport_rules()?.gunners.as_ref()?;
        let mode = *rules.modes.get(&passenger.kind)?;
        let w = *rules.weapons.get(&u.kind)?.get(&mode)?;
        Some((mode, self.issued(u.kind, rank, mode, w)))
    }

    pub(crate) fn armament(&self, u: &Unit) -> Option<(Option<u8>, WeaponSpec)> {
        self.armament_at(u, self.rank(u))
    }

    /// The weapon this unit would hold at that rank, before any rank bonus.
    pub(crate) fn armament_at(&self, u: &Unit, rank: Rank) -> Option<(Option<u8>, WeaponSpec)> {
        let issued = |slot, w| (None, self.issued(u.kind, rank, slot, w));
        if let Some(p) = &u.stance {
            return p.weapon().map(|w| issued(SECONDARY, w));
        }
        if let Some(w) = self.charge_turrets.weapon(u.kind) {
            return Some((Some(0), self.issued(u.kind, rank, 0, w)));
        }
        if let Some(pair) = self.gattling_pair(u, rank) {
            let (slot, w) = pair.into_iter().flatten().next()?;
            return Some((Some(slot), *w));
        }
        self.gunner(u, rank)
            .map(|(m, w)| (Some(m), w))
            .or_else(|| u.weapon.map(|w| issued(PRIMARY, w)))
    }

    pub fn unit_weapon(&self, u: &Unit) -> Option<WeaponSpec> {
        self.armament(u).map(|(_, w)| w)
    }

    fn repair_tool(&self, id: u32) -> Option<WeaponSpec> {
        let host = self.ground_unit(id)?;
        let (_, w) = self.gunner(host, self.rank(host))?;
        (host.hp > 0 && host.owner == OWNER_PLAYER && w.damage < 0).then_some(w)
    }

    pub fn is_repair_carrier(&self, id: u32) -> bool {
        self.repair_tool(id).is_some()
    }

    pub fn can_repair_vehicle(&self, id: u32, target: u32) -> bool {
        id != target
            && self.ground_unit(target).is_some_and(|u| {
                u.owner == OWNER_PLAYER
                    && matches!(u.loco, Loco::Track | Loco::Hover)
                    && u.hp > 0
                    && u.hp < u.max_hp
                    && self
                        .repair_tool(id)
                        .is_some_and(|w| w.damage_against(u.armor) < 0)
            })
    }

    pub(crate) fn end_repair(&mut self, i: usize) {
        let host = &mut self.units[i];
        host.set_attack_target(None);
        super::stop_entry(host);
    }
}
