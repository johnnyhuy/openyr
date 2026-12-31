//! A structure's own primary weapon is independent of any occupant guns.
use crate::{
    burst::{self, Pending},
    combat::{instant_fire, InstantFire, PRIMARY},
    hash::Hasher,
    save::{require, SaveError},
    Building, Event, Shots, Sim, WeaponSpec, OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gun {
    weapon: WeaponSpec,
    powered: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Battery {
    order: Option<u32>,
    remaining: u32,
    pending: Option<Pending>,
    facing: u8,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Defences {
    guns: BTreeMap<u16, Gun>,
    active: BTreeMap<u32, Battery>,
}

fn valid_gun(weapon: WeaponSpec) -> bool {
    weapon.damage > 0 && weapon.rof_ticks > 0 && weapon.range.raw() > 0
}

impl Defences {
    pub fn empty(&self) -> bool {
        self.guns.is_empty() && self.active.is_empty()
    }

    pub fn forget(&mut self, id: u32) {
        self.active.remove(&id);
    }

    pub fn order(&mut self, id: u32, target: u32) {
        let state = self.active.entry(id).or_default();
        if state.pending.is_some_and(|next| next.target() != target) {
            state.pending = None;
        }
        state.order = Some(target);
    }

    pub fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"DEFENCE1"));
        h.write_u64(self.guns.len() as u64);
        for (&kind, gun) in &self.guns {
            h.write_u64(kind.into());
            gun.weapon.hash(h);
            h.write_u64(gun.powered.into());
        }
        h.write_u64(self.active.len() as u64);
        for (&id, state) in &self.active {
            h.write_u64(id.into());
            h.write_u64(state.order.unwrap_or(0).into());
            h.write_u64(state.remaining.into());
            h.write_u64(state.facing.into());
            if let Some(p) = state.pending {
                p.hash(h);
            }
        }
    }
}

impl Sim {
    /// Configure fresh matches after resolving the slot permissions.
    pub fn configure_defences(&mut self, kinds: &[String], rules: &Rules) {
        let mut guns = BTreeMap::new();
        for (index, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                continue;
            };
            if t.kind != TechnoKind::Building || !self.defence_targets(kind) {
                continue;
            }
            let Some(primary) = t.primary.as_deref().and_then(|id| rules.weapons.get(id)) else {
                continue;
            };
            let Some(weapon) = WeaponSpec::trigger(rules, &primary.id) else {
                continue;
            };
            let fire = instant_fire(rules, primary);
            // Nobody has measured what a monument with a beam weapon does in
            // the original game, so those stay silent. No side may own them
            // or build them. A map can still ban a coil with the tech level
            // alone, and coils it places keep firing.
            let civilian_beam = fire == Some(InstantFire::Beam)
                && t.owner.is_empty()
                && t.tech_level.is_some_and(|level| level < 0);
            if primary.missile.is_some()
                || !valid_gun(weapon)
                || civilian_beam
                || (weapon.projectile_speed == crate::Fix::ZERO && fire.is_none())
            {
                continue;
            }
            guns.insert(
                kind,
                Gun {
                    weapon,
                    powered: t.powered == Some(true),
                },
            );
        }
        self.defences = Defences {
            guns,
            active: BTreeMap::new(),
        };
    }

    fn defence_targets(&self, kind: u16) -> bool {
        self.target_rules.primary(kind, false) || self.target_rules.primary(kind, true)
    }

    pub(crate) fn validate_defences(&self) -> Result<(), SaveError> {
        for (&kind, gun) in &self.defences.guns {
            let w = gun.weapon;
            crate::save::weapon(w)?;
            require(
                valid_gun(w) && self.defence_targets(kind),
                "invalid defence weapon",
            )?;
        }
        for (&id, state) in &self.defences.active {
            let b = self
                .defence_site(id)
                .ok_or_else(|| SaveError("missing defence site".into()))?;
            let gun = self
                .defences
                .guns
                .get(&b.kind)
                .ok_or_else(|| SaveError("missing defence weapon".into()))?;
            let valid = |target| (1..self.next_id).contains(&target) && target != id;
            require(
                b.owner != OWNER_NEUTRAL
                    && state.remaining <= gun.weapon.rof_ticks
                    && state
                        .order
                        .is_none_or(|target| b.owner == OWNER_PLAYER && valid(target))
                    && state.pending.is_none_or(|p| {
                        burst::travelling(gun.weapon)
                            && self.bursts.valid_primary(b.kind, p)
                            && state.remaining == gun.weapon.rof_ticks
                            && valid(p.target())
                            && state.order.is_none_or(|target| target == p.target())
                    }),
                "invalid defence firing order",
            )?;
        }
        Ok(())
    }

    fn defence_site(&self, id: u32) -> Option<&Building> {
        let i = self.buildings.binary_search_by_key(&id, |b| b.id).ok()?;
        self.buildings.get(i).filter(|b| b.hp > 0)
    }

    fn grid_online(&self, owner: u8) -> bool {
        let (supply, load) = self.power_of(owner);
        supply >= load
    }

    fn defence_target(&self, b: &Building, gun: &Gun, order: Option<u32>) -> Option<(u32, u8)> {
        self.site_target(
            b,
            b.owner,
            &gun.weapon,
            self.minimum_ranges.primary(b.kind),
            order,
            |air| self.target_rules.primary(b.kind, air),
        )
    }

    pub fn can_order_defence_attack(&self, id: u32, target: u32) -> bool {
        self.defence_site(id)
            .filter(|b| b.owner == OWNER_PLAYER)
            .is_some_and(|b| {
                self.defences.guns.get(&b.kind).is_some_and(|gun| {
                    (!gun.powered || self.grid_online(b.owner))
                        && self.defence_target(b, gun, Some(target)).is_some()
                })
            })
    }

    pub fn defence_attack_order(&self, id: u32) -> Option<u32> {
        self.defences
            .active
            .get(&id)?
            .order
            .filter(|&target| self.can_order_defence_attack(id, target))
    }

    pub fn defence_facing(&self, id: u32) -> Option<u8> {
        self.defences.active.get(&id).map(|state| state.facing)
    }

    pub(crate) fn stop_defence_attack(&mut self, id: u32) {
        if self
            .defence_site(id)
            .is_some_and(|b| b.owner == OWNER_PLAYER)
        {
            if let Some(state) = self.defences.active.get_mut(&id) {
                state.order = None;
                state.pending = None;
            }
        }
    }

    pub(crate) fn defence_fire_phase(&mut self, shots: &mut Shots) {
        if self.defences.guns.is_empty() {
            return;
        }
        // Damage lands after the firing phase. Every site of one owner
        // sees the same power balance throughout this pass.
        let mut grid = [None; 256];
        for b in &self.buildings {
            if b.owner == OWNER_NEUTRAL || b.hp <= 0 {
                continue;
            }
            let Some(gun) = self.defences.guns.get(&b.kind) else {
                continue;
            };
            let mut state = Battery::default();
            if let Some(prev) = self.defences.active.get_mut(&b.id) {
                prev.remaining = prev.remaining.saturating_sub(1);
                if prev.remaining != 0 && prev.pending.is_none() {
                    continue;
                }
                state = *prev;
                prev.pending = None;
            }
            if gun.powered
                && !*grid[usize::from(b.owner)].get_or_insert_with(|| self.grid_online(b.owner))
            {
                continue;
            }
            let pending = state.pending.take();
            // A burst cannot transfer its remaining shots to another target.
            let request = pending.map(Pending::target).or(state.order);
            let mut target = self.defence_target(b, gun, request);
            if target.is_none() && request.is_some() {
                state.order = None;
                if pending.is_none() {
                    target = self.defence_target(b, gun, None);
                }
            }
            if let Some((enemy, armor)) = target {
                let (alternate, next) = if burst::travelling(gun.weapon) {
                    let Some(round) = self.bursts.round((b.kind, b.id), PRIMARY, enemy, pending)
                    else {
                        continue;
                    };
                    round
                } else {
                    (false, None)
                };
                let start = b.centre();
                let Some((x, y)) = self.target_pos(enemy) else {
                    continue;
                };
                state.facing = crate::native::facing((x - start.0).raw(), (y - start.1).raw());
                state.pending = next;
                state.remaining = gun.weapon.rof_ticks;
                self.events.push(Event::Fired {
                    shooter: b.id,
                    target: enemy,
                    mode: None,
                    secondary: false,
                    follow_up: alternate,
                    elite: false,
                });
                shots.fire(
                    b.id,
                    start,
                    gun.weapon,
                    (enemy, armor),
                    None,
                    self.blasts.key(b.kind, None, false, gun.weapon),
                );
            }
            if target.is_some() || request.is_some() {
                self.defences.active.insert(b.id, state);
            }
        }
    }
}

#[cfg(test)]
mod tests;
