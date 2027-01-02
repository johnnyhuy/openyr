//! Vehicles turn a turret, or the whole hull when the gun is fixed to it,
//! before they fire. Hull and turret have headings of their own.
use super::{gun_step, heading_step, on_target};
use crate::{
    movement::VehicleTiming,
    native,
    save::{require, SaveError},
    terrain::Loco,
    Fix, Sim, Unit, WeaponSpec,
};
use std::collections::BTreeSet;
use yr_rules::Rules;

type Offset = (Fix, Fix);

impl Sim {
    /// New matches keep the weapons that need no aim, by source. The missile
    /// an elite launches has a source of its own. Older matches have no such
    /// list and their guns point at once.
    pub fn configure_vehicle_aim(&mut self, rules: &Rules) {
        if let Some(VehicleTiming::Field { free_aim, .. }) = &mut self.vehicle_turn_rates {
            *free_aim = Some(
                (rules.weapons.iter())
                    .filter(|w| w.omni_fire)
                    .flat_map(|w| [false, true].map(|elite| w.source_id_for(elite)))
                    .collect(),
            );
        }
    }

    pub(crate) fn free_aim(&self) -> Option<&BTreeSet<u64>> {
        match &self.vehicle_turn_rates {
            Some(VehicleTiming::Field { free_aim, .. }) => free_aim.as_ref(),
            _ => None,
        }
    }

    pub fn aims_vehicles(&self) -> bool {
        self.free_aim().is_some()
    }

    /// Whether the vehicles of this save aim as they do in a fresh match. A
    /// match without the list fits.
    pub fn fits_vehicle_aim(&self, setup: &Sim) -> bool {
        (self.free_aim().zip(setup.free_aim())).is_none_or(|(saved, fresh)| saved == fresh)
    }

    pub(crate) fn validate_vehicle_aim(&self, u: &Unit) -> Result<(), SaveError> {
        require(
            u.kept.is_none_or(|target| {
                self.vehicle_gun_step(u).is_some()
                    && target != u.id
                    && (1..self.next_id).contains(&target)
            }),
            "invalid kept target",
        )
    }

    /// Heading units in one tick, or nothing for a gun that points at once.
    /// Soldiers and aircraft do not turn a gun.
    pub(crate) fn vehicle_gun_step(&self, u: &Unit) -> Option<u8> {
        self.free_aim()
            .filter(|_| !matches!(u.loco, Loco::Foot | Loco::Fly))?;
        let rate = *self.vehicle_turn_rates()?.get(usize::from(u.kind))?;
        (rate != 0).then(|| gun_step(rate))
    }

    fn aims_freely(&self, w: &WeaponSpec) -> bool {
        let source = w.source;
        self.free_aim()
            .zip(source)
            .is_some_and(|(free, source)| free.contains(&source))
    }

    /// Whether the gun points close enough to a target this far away. A
    /// target on top of the vehicle has no bearing.
    pub(crate) fn vehicle_on_target(&self, u: &Unit, w: &WeaponSpec, (dx, dy): Offset) -> bool {
        self.vehicle_gun_step(u).is_none()
            || self.aims_freely(w)
            || (dx, dy) == (Fix::ZERO, Fix::ZERO)
            || on_target(u.weapon_facing(), native::facing(dx.raw(), dy.raw()))
    }

    /// Turret headings at the start of a tick. A turn of the hull clears
    /// them, and `aim_vehicles` goes on from here.
    pub(crate) fn turret_headings(&self) -> Vec<(u32, u8)> {
        (self.units.iter())
            .filter(|u| self.vehicle_gun_step(u).is_some() && self.has_turret(u))
            .map(|u| (u.id, u.weapon_facing()))
            .collect()
    }

    /// Turn every gun once, after the hulls have moved. A turret follows its
    /// target out of range too, and goes back to the front without one. A
    /// fixed gun turns the hull once the vehicle has stopped in range.
    pub(crate) fn aim_vehicles(&mut self, before: &[(u32, u8)]) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if self.is_deactivated(u.id) {
                continue;
            }
            let Some(step) = self.vehicle_gun_step(u) else {
                continue;
            };
            let target = self.vehicle_target(u);
            let bearing = |(dx, dy): Offset| {
                ((dx, dy) != (Fix::ZERO, Fix::ZERO)).then(|| native::facing(dx.raw(), dy.raw()))
            };
            if self.has_turret(u) {
                let from = (before.binary_search_by_key(&u.id, |b| b.0))
                    .map_or(u.weapon_facing(), |n| before[n].1);
                let goal = target.map_or(u.facing, |(at, ..)| bearing(at).unwrap_or(from));
                let heading = heading_step(from, goal, step);
                let u = &mut self.units[i];
                u.turret_aim = (heading != u.facing).then_some(heading);
            } else if let Some((at, Some(w))) = target.filter(|_| u.target.is_none()) {
                if self.aims_freely(&w) {
                    continue;
                }
                let goal = bearing(at).unwrap_or(u.facing);
                let u = &mut self.units[i];
                u.facing = heading_step(u.facing, goal, step);
            }
        }
    }

    /// The target a team has to leave this vehicle for now. As with the gun
    /// of a structure, a choice stands until the next shot, as long as the
    /// vehicle can hit it. A burst or a pair of missiles that has begun goes
    /// on as well, with a weapon that needs no aim too.
    pub(crate) fn kept_target(&self, u: &Unit) -> Option<u32> {
        self.vehicle_gun_step(u)?;
        let weapon = self.vehicle_target(u)?.1?;
        let waits = u.kept == u.attack && !self.aims_freely(&weapon);
        u.attack.filter(|_| waits || u.mid_salvo())
    }

    /// Any other order ends the choice of the team as well.
    pub(crate) fn forget_dropped_targets(&mut self) {
        for u in &mut self.units {
            u.kept = u.kept.filter(|_| u.kept == u.attack);
        }
    }

    /// How far away the target of this vehicle is, and the weapon in range
    /// of it, if there is one.
    pub(crate) fn vehicle_target(&self, u: &Unit) -> Option<(Offset, Option<WeaponSpec>)> {
        if u.walking_out() {
            return None;
        }
        if let Some(pos) = u.attack_ground {
            let (w, in_range) = self.ground_reach(u, pos)?;
            let clear = in_range && !self.wall_blocks_aim(u, pos, false, w);
            return Some(((pos.0 - u.x, pos.1 - u.y), clear.then_some(w)));
        }
        let target_id = u.attack.or(u.passing)?;
        let target = self.target_info(target_id)?;
        let (mode, w) = self.armament(u)?;
        if let Some((ax, ay, in_range)) = self.suicide_building_reach(u, mode, &w, target_id) {
            let clear = in_range && !self.wall_blocks_aim(u, (ax, ay), false, w);
            return Some(((ax - u.x, ay - u.y), clear.then_some(w)));
        }
        let reach = self.targeting(u, mode, &w)(target.pos, target.class)?;
        let offset = (target.pos.0 - u.x, target.pos.1 - u.y);
        let clear =
            reach.in_range && !self.wall_blocks_aim(u, target.pos, target.class.air, *reach.weapon);
        Some((offset, clear.then_some(*reach.weapon)))
    }
}

#[cfg(test)]
mod tests;
