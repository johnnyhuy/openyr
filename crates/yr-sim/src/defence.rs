//! A structure's own primary weapon is independent of any occupant guns.
use crate::{
    aim,
    burst::{self, Pending},
    combat::{instant_fire, InstantFire, PRIMARY},
    gattling::{Gattling, Spin},
    hash::Hasher,
    save::{require, SaveError},
    Building, Event, Fix, ShotTarget, Shots, Sim, WeaponSpec, OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_rules::{Rules, TechnoKind};

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gun {
    weapon: WeaponSpec,
    powered: bool,
    /// The numbered weapons of a gattling stage table, not this one, fire.
    #[serde(default, skip_serializing_if = "is_false")]
    gattling: bool,
    /// `ROT=` of a gun that turns before it fires. Zero points at once.
    #[serde(default, skip_serializing_if = "crate::production::is_zero_u8")]
    rot: u8,
    /// Its shots take a mind instead of doing damage.
    #[serde(default, skip_serializing_if = "is_false")]
    control: bool,
    /// `DelayedFireDelay=` ticks held before a shot when `IsAnimDelayedFire=yes`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    wind_up: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WindUp {
    target: u32,
    remaining: u32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Battery {
    order: Option<u32>,
    remaining: u32,
    pending: Option<Pending>,
    facing: u8,
    /// What a gun that turns has chosen and not fired at yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aim: Option<u32>,
    /// How far a gattling gun has spun up. Absent at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spin: Option<Spin>,
    /// Active pre-firing wind-up (`IsAnimDelayedFire=yes`). Absent at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wind_up: Option<WindUp>,
}

impl Gun {
    /// One tick of turning towards a target this far away, and whether the
    /// gun may fire from there. A gun without a rate points at once. One
    /// that turns has no bearing to a target on top of it, so it fires
    /// without moving.
    fn swing(&self, from: u8, (dx, dy): (Fix, Fix)) -> (u8, bool) {
        let bearing = crate::native::facing(dx.raw(), dy.raw());
        if self.rot == 0 {
            return (bearing, true);
        }
        if (dx, dy) == (Fix::ZERO, Fix::ZERO) {
            return (from, true);
        }
        let heading = aim::heading_step(from, bearing, aim::gun_step(self.rot));
        (heading, aim::on_target(heading, bearing))
    }
}

/// The weapon one shot leaves with. A gattling names its numbered slot.
#[derive(Clone, Copy)]
struct Shot {
    target: u32,
    armor: u8,
    weapon: WeaponSpec,
    slot: Option<u8>,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Defences {
    guns: BTreeMap<u16, Gun>,
    active: BTreeMap<u32, Battery>,
}

fn offset(b: &Building, (x, y): (Fix, Fix)) -> (Fix, Fix) {
    let (cx, cy) = b.centre();
    (x - cx, y - cy)
}

fn valid_gun(weapon: WeaponSpec) -> bool {
    weapon.damage > 0 && weapon.rof_ticks > 0 && weapon.range.raw() > 0
}

/// What a defence cannot fire at all, whichever weapon it uses. A defence
/// has no launcher for a missile, and a weapon with no speed that does not
/// hit at once is an incomplete definition or a special action.
fn blocked_defence_weapon(rules: &Rules, id: &str, weapon: WeaponSpec) -> bool {
    match rules.weapons.get(id) {
        None => true,
        Some(w) => {
            w.missile.is_some()
                || (weapon.projectile_speed == crate::Fix::ZERO && instant_fire(rules, w).is_none())
        }
    }
}

impl Defences {
    pub fn empty(&self) -> bool {
        self.guns.is_empty() && self.active.is_empty()
    }

    pub fn arms(&self, kind: u16) -> bool {
        self.guns.contains_key(&kind)
    }

    pub fn forget(&mut self, id: u32) {
        self.active.remove(&id);
    }

    pub(crate) fn can_fire_at_air_state(
        &self,
        kind: u16,
        targets: &crate::targets::TargetRules,
        gattlings: &crate::gattling::Gattlings,
        air: bool,
    ) -> bool {
        let Some(gun) = self.guns.get(&kind) else {
            return false;
        };
        if gun.gattling {
            return gattlings.weapon(kind, u8::from(air)).is_some();
        }
        crate::targets::Profile::select(targets.get(kind), None, false, &gun.weapon, air).is_some()
    }

    pub(crate) fn clear_target(&mut self, building: u32, target: u32) {
        let Some(state) = self.active.get_mut(&building) else {
            return;
        };
        if state.order == Some(target) {
            state.order = None;
        }
        if state.aim == Some(target) {
            state.aim = None;
        }
        if state.pending.is_some_and(|p| p.target() == target) {
            state.pending = None;
        }
        if state.wind_up.is_some_and(|w| w.target == target) {
            state.wind_up = None;
        }
    }

    /// The next owner gets a gun without orders or a reload. One that turns
    /// still points the way it did.
    pub fn capture(&mut self, id: u32, kind: u16) {
        let Some(old) = self.active.remove(&id) else {
            return;
        };
        if self.guns.get(&kind).is_some_and(|gun| gun.rot != 0) {
            let state = Battery {
                facing: old.facing,
                ..Default::default()
            };
            self.active.insert(id, state);
        }
    }

    /// A site that can fire or help on this tick: no reload left and no
    /// round still owed to a burst.
    pub(crate) fn ready(&self, id: u32) -> bool {
        self.active
            .get(&id)
            .is_none_or(|s| s.remaining == 0 && s.pending.is_none())
    }

    /// A helper that just lent its shot cannot fire for `delay` ticks. Its
    /// order and facing stay, so it resumes on its own target afterwards.
    pub(crate) fn delay_helper(&mut self, id: u32, delay: u32) {
        let state = self.active.entry(id).or_default();
        state.remaining = delay;
        state.pending = None;
        state.aim = None;
        state.wind_up = None;
    }

    pub fn order(&mut self, id: u32, target: u32) {
        let state = self.active.entry(id).or_default();
        if state.pending.is_some_and(|next| next.target() != target) {
            state.pending = None;
        }
        state.aim = None;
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
            if gun.gattling {
                h.write_u64(u64::from_be_bytes(*b"GATTLING"));
            }
            if gun.rot != 0 {
                h.write_u64(u64::from_be_bytes(*b"GUNTURNS"));
                h.write_u64(gun.rot.into());
            }
            if gun.control {
                h.write_u64(u64::from_be_bytes(*b"GUNMINDS"));
            }
            if gun.wind_up != 0 {
                h.write_u64(u64::from_be_bytes(*b"WINDUP01"));
                h.write_u64(gun.wind_up.into());
            }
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
            if let Some(target) = state.aim {
                h.write_u64(u64::from_be_bytes(*b"GUNAIMS1"));
                h.write_u64(target.into());
            }
            if let Some(spin) = state.spin {
                spin.hash(h);
            }
            if let Some(wind_up) = state.wind_up {
                h.write_u64(u64::from_be_bytes(*b"WINDUP02"));
                h.write_u64(wind_up.target.into());
                h.write_u64(wind_up.remaining.into());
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
            if t.kind != TechnoKind::Building || !self.primary_targets(kind) {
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
            if blocked_defence_weapon(rules, &primary.id, weapon)
                || !valid_gun(weapon)
                || civilian_beam
            {
                continue;
            }
            guns.insert(
                kind,
                Gun {
                    weapon,
                    powered: t.powered == Some(true),
                    gattling: false,
                    rot: 0,
                    control: false,
                    wind_up: 0,
                },
            );
        }
        self.defences = Defences {
            guns,
            active: BTreeMap::new(),
        };
    }

    /// Give a structure with staged numbered weapons a gun in new matches.
    /// The stages themselves live in the gattling table, so a match whose
    /// defence table has no such gun keeps the cannon silent. A type with a
    /// primary weapon keeps firing that one.
    pub fn configure_defence_gattlings(&mut self, kinds: &[String], rules: &Rules) {
        for (index, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(index), rules.techno(name)) else {
                continue;
            };
            if t.kind != TechnoKind::Building || self.defences.guns.contains_key(&kind) {
                continue;
            }
            let Some(g) = Gattling::load_structure(t, rules) else {
                continue;
            };
            // A monument with only beam weapons stays silent, as it does
            // with a primary beam. No side may own it or build it.
            let all_beam = !t.weapons.is_empty()
                && t.weapons.values().all(|id| {
                    rules
                        .weapons
                        .get(id.as_str())
                        .is_some_and(|w| instant_fire(rules, w) == Some(InstantFire::Beam))
                });
            if all_beam && t.owner.is_empty() && t.tech_level.is_some_and(|level| level < 0) {
                continue;
            }
            // The same weapons a primary gun is refused for, in any stage.
            let blocked = g.weapons().any(|(slot, w)| {
                t.weapons
                    .get(&slot)
                    .is_some_and(|id| blocked_defence_weapon(rules, id, *w))
            });
            let profile = self.target_rules.get(kind);
            if blocked
                || !g.first_stage_can_hit(profile)
                || (!g.can_hit(profile, false) && !g.can_hit(profile, true))
            {
                continue;
            }
            let Some(weapon) = g.first_weapon().filter(|w| valid_gun(*w)) else {
                continue;
            };
            self.gattlings.insert(kind, g);
            self.defences.guns.insert(
                kind,
                Gun {
                    weapon,
                    powered: t.powered == Some(true),
                    gattling: true,
                    rot: 0,
                    control: false,
                    wind_up: 0,
                },
            );
        }
    }

    /// Give the structures whose primary weapon controls minds their gun. A
    /// match without one keeps them silent.
    pub(crate) fn arm_controlling_defences(
        &mut self,
        types: &crate::combat::Types<'_>,
        rules: &Rules,
        controls: impl Fn(u16) -> bool,
    ) {
        for &(kind, t) in types {
            let weapon = (t.primary.as_deref()).and_then(|id| WeaponSpec::trigger(rules, id));
            if t.kind != TechnoKind::Building || !controls(kind) || !self.primary_targets(kind) {
                continue;
            }
            if let Some(weapon) = weapon.filter(|w| valid_gun(*w)) {
                self.defences.guns.insert(
                    kind,
                    Gun {
                        weapon,
                        powered: t.powered == Some(true),
                        gattling: false,
                        rot: 0,
                        control: true,
                        wind_up: 0,
                    },
                );
            }
        }
    }

    /// Whether a structure that controls minds still stands and has power.
    pub(crate) fn controlling_defence_works(&self, id: u32) -> bool {
        self.defence_site(id).is_some_and(|b| {
            (self.defences.guns.get(&b.kind))
                .is_some_and(|gun| gun.control && (!gun.powered || self.grid_online(b.owner)))
        })
    }

    pub fn spins_defence_gattlings(&self) -> bool {
        self.defences.guns.values().any(|gun| gun.gattling)
    }

    /// Give the guns their turn rates in new matches, once every gun is in
    /// the table. A match without rates keeps guns that point at once.
    pub fn configure_defence_turns(&mut self, kinds: &[String], rules: &Rules) {
        for (&kind, gun) in &mut self.defences.guns {
            gun.rot = kinds
                .get(usize::from(kind))
                .and_then(|name| rules.techno(name))
                .filter(|t| t.has_turret)
                .and_then(|t| u8::try_from(t.rot?).ok())
                .unwrap_or(0);
        }
    }

    /// Whether this structure has a gun that turns at a rate.
    pub fn turns_defence(&self, b: &Building) -> bool {
        (self.defences.guns.get(&b.kind)).is_some_and(|gun| gun.rot != 0)
    }

    pub fn turns_defences(&self) -> bool {
        self.defences.guns.values().any(|gun| gun.rot != 0)
    }

    /// Give guns whose art sets `IsAnimDelayedFire=yes` their `DelayedFireDelay`
    /// wait in new matches, once every gun is in the table. Older saves keep zero.
    pub fn configure_defence_wind_ups(&mut self, kinds: &[String], rules: &Rules) {
        let limit = crate::save::MAX_STAT;
        for (&kind, gun) in &mut self.defences.guns {
            gun.wind_up = kinds
                .get(usize::from(kind))
                .and_then(|name| rules.techno(name))
                .and_then(|t| t.art.as_ref())
                .filter(|art| art.anim_delayed_fire)
                .and_then(|art| art.delayed_fire_delay)
                .filter(|&delay| delay > 0 && delay <= limit)
                .and_then(|delay| u32::try_from(delay).ok())
                .unwrap_or(0);
        }
    }

    pub fn winds_up_defences(&self) -> bool {
        self.defences.guns.values().any(|gun| gun.wind_up != 0)
    }

    /// The configured wait of a delayed-fire gun in this match.
    pub fn defence_wind_up_delay(&self, kind: u16) -> Option<u32> {
        self.defences
            .guns
            .get(&kind)
            .map(|gun| gun.wind_up)
            .filter(|&delay| delay != 0)
    }

    /// Elapsed ticks of a building's running wind-up, if any.
    pub fn defence_wind_up_elapsed(&self, id: u32) -> Option<u32> {
        let b = self.defence_site(id)?;
        let gun = self.defences.guns.get(&b.kind)?;
        let wind_up = self.defences.active.get(&id)?.wind_up?;
        gun.wind_up.checked_sub(wind_up.remaining)
    }

    /// Whether the guns of this save turn as they do in a fresh match. A
    /// match without rates fits, and so does a gun only one of them has.
    pub fn fits_defence_turns(&self, setup: &Sim) -> bool {
        !self.turns_defences()
            || !setup.turns_defences()
            || self.defences.guns.iter().all(|(kind, gun)| {
                let fresh = setup.defences.guns.get(kind);
                fresh.is_none_or(|fresh| fresh.rot == gun.rot)
            })
    }

    fn primary_targets(&self, kind: u16) -> bool {
        self.target_rules.primary(kind, false) || self.target_rules.primary(kind, true)
    }

    fn gattling_targets(&self, kind: u16) -> bool {
        self.gattling_can_hit(kind, false) || self.gattling_can_hit(kind, true)
    }

    pub(crate) fn validate_defences(&self) -> Result<(), SaveError> {
        for (&kind, gun) in &self.defences.guns {
            let w = gun.weapon;
            crate::save::weapon(w)?;
            // Each gun is judged by its own weapons, never the other kind.
            let targets = if gun.gattling {
                self.gattling_targets(kind)
            } else {
                self.primary_targets(kind)
            };
            require(valid_gun(w) && targets, "invalid defence weapon")?;
            require(
                gun.rot == 0 || !self.uses_legacy_kernels(),
                "invalid defence turn rate",
            )?;
            require(
                gun.wind_up <= crate::save::MAX_STAT as u32,
                "invalid defence wind-up delay",
            )?;
            if gun.gattling {
                require(
                    self.gattlings
                        .table(kind)
                        .is_some_and(|g| g.first_weapon() == Some(w)),
                    "invalid defence gattling weapon",
                )?;
            }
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
            let rof = if gun.gattling {
                self.defence_pickable_rof(b.kind)
            } else {
                gun.weapon.rof_ticks
            };
            let charged = self.overpower.charged(b.kind).map(|w| w.rof_ticks);
            require(
                b.owner != OWNER_NEUTRAL
                    && state.remaining
                        <= rof
                            .max(self.prism_support.delay(b.kind))
                            .max(charged.unwrap_or(0))
                    && state
                        .order
                        .is_none_or(|target| b.owner == OWNER_PLAYER && valid(target))
                    && state.aim.is_none_or(|target| {
                        gun.rot != 0
                            && valid(target)
                            && state.order.is_none()
                            && state.pending.is_none()
                    })
                    && state.pending.is_none_or(|p| {
                        let travelling = if gun.gattling {
                            self.defence_pair(b.kind, state.spin.unwrap_or_default())
                                .and_then(|pair| {
                                    pair.into_iter()
                                        .flatten()
                                        .find(|(slot, _)| *slot == p.slot())
                                })
                                .is_some_and(|(_, w)| burst::travelling(*w))
                                && self.bursts.valid_slot(b.kind, p)
                        } else {
                            burst::travelling(gun.weapon) && self.bursts.valid_primary(b.kind, p)
                        };
                        let pending_rof = if gun.gattling {
                            self.gattlings
                                .weapon(b.kind, p.slot())
                                .map_or(0, |w| w.rof_ticks)
                        } else {
                            gun.weapon.rof_ticks
                        };
                        travelling
                            && (state.remaining == pending_rof || Some(state.remaining) == charged)
                            && valid(p.target())
                            // The target may have died after the round left.
                            && (!gun.gattling
                                || self
                                    .target_info(p.target())
                                    .is_none_or(|target| (p.slot() % 2 == 1) == target.class.air))
                            && state.order.is_none_or(|target| target == p.target())
                    })
                    && if gun.gattling {
                        state
                            .spin
                            .is_none_or(|spin| self.defence_spin_valid(b.kind, spin))
                    } else {
                        state.spin.is_none()
                    }
                    && state.wind_up.is_none_or(|w| {
                        gun.wind_up > 0
                            && w.remaining > 0
                            && w.remaining <= gun.wind_up
                            && valid(w.target)
                            && state.remaining == 0
                            && state.pending.is_none()
                            && state.aim.is_none()
                            && state.order.is_none_or(|target| target == w.target)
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
            |id, air| {
                self.target_rules.primary(b.kind, air)
                    && (air || self.naval_allows_primary(b.kind, id))
                    && (!gun.control || self.can_control(b.id, id, order.is_some()))
            },
        )
    }

    /// The shot for this order or the nearest target. A gattling picks the
    /// weapon of its stage for the target's kind, so the ground and air
    /// weapons keep their own ranges.
    fn defence_shot(
        &self,
        b: &Building,
        gun: &Gun,
        spin: Option<Spin>,
        order: Option<u32>,
    ) -> Option<Shot> {
        if !gun.gattling {
            let (target, armor) = self.defence_target(b, gun, order)?;
            return Some(Shot {
                target,
                armor,
                weapon: gun.weapon,
                slot: None,
            });
        }
        let pair = self.defence_pair(b.kind, spin.unwrap_or_default())?;
        let scored = |air: bool, order: Option<u32>| {
            let (slot, weapon) = pair[usize::from(air)]?;
            let (distance, target, armor) = self.site_target_scored(
                b,
                b.owner,
                weapon,
                self.minimum_ranges.numbered(b.kind, slot),
                order,
                |id, seen| seen == air && (air || self.naval_allows_primary(b.kind, id)),
                true,
            )?;
            Some((
                distance,
                Shot {
                    target,
                    armor,
                    weapon: *weapon,
                    slot: Some(slot),
                },
            ))
        };
        if let Some(id) = order {
            let air = self.target_info(id)?.class.air;
            return scored(air, Some(id)).map(|(_, shot)| shot);
        }
        match (scored(false, None), scored(true, None)) {
            (Some(g), Some(a)) => Some(if (a.0, a.1.target) < (g.0, g.1.target) {
                a.1
            } else {
                g.1
            }),
            (Some((_, g)), None) => Some(g),
            (None, Some((_, a))) => Some(a),
            (None, None) => None,
        }
    }

    fn spin_of(&self, id: u32) -> Option<Spin> {
        self.defences.active.get(&id).and_then(|state| state.spin)
    }

    /// Whether a gattling gun has anything in range, so that its timer
    /// rises. One pass answers it for every unit. A structure is a target
    /// only when it is ordered.
    fn defence_engaged(&self, b: &Building, gun: &Gun, state: &Battery) -> bool {
        let Some(pair) = self.defence_pair(b.kind, state.spin.unwrap_or_default()) else {
            return false;
        };
        let weapons = pair
            .map(|entry| entry.map(|(slot, w)| (w, self.minimum_ranges.numbered(b.kind, slot))));
        self.site_any(b, b.owner, weapons)
            || state
                .order
                .is_some_and(|id| self.defence_shot(b, gun, state.spin, Some(id)).is_some())
    }

    pub fn can_order_defence_attack(&self, id: u32, target: u32) -> bool {
        self.defence_site(id)
            .filter(|b| b.owner == OWNER_PLAYER)
            .is_some_and(|b| {
                self.defences.guns.get(&b.kind).is_some_and(|gun| {
                    let grid_online = !gun.powered || self.grid_online(b.owner);
                    let supply = crate::overpower::effective(self, b, gun.weapon, grid_online);
                    let gun = Gun {
                        weapon: supply.weapon,
                        ..*gun
                    };
                    supply.online
                        && self
                            .defence_shot(b, &gun, self.spin_of(id), Some(target))
                            .is_some()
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

    /// A Prism Tower lends its second weapon and a charged Tesla Coil
    /// fires it. No other defence uses one.
    pub fn defence_uses_secondary(&self, kind: u16) -> bool {
        self.lends_prism_shot(kind) || self.overpower.is_coil(kind)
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
                state.aim = None;
                state.wind_up = None;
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
        // Count every reload down before any gun fires. A gun may need to
        // know whether a later one is ready on this tick.
        for b in &self.buildings {
            if b.owner != OWNER_NEUTRAL && b.hp > 0 && self.defences.guns.contains_key(&b.kind) {
                if let Some(state) = self.defences.active.get_mut(&b.id) {
                    state.remaining = state.remaining.saturating_sub(1);
                }
            }
        }
        for b in &self.buildings {
            if b.owner == OWNER_NEUTRAL || b.hp <= 0 {
                continue;
            }
            let Some(&gun) = self.defences.guns.get(&b.kind) else {
                continue;
            };
            let mut state = Battery::default();
            let mut had = false;
            let mut reloading = false;
            if let Some(prev) = self.defences.active.get_mut(&b.id) {
                had = true;
                state = *prev;
                reloading = prev.remaining != 0 && prev.pending.is_none();
                prev.pending = None;
            }
            if reloading && !gun.gattling && gun.rot == 0 {
                continue;
            }
            let grid_online = !gun.powered
                || *grid[usize::from(b.owner)].get_or_insert_with(|| self.grid_online(b.owner));
            let crate::overpower::Supply {
                weapon,
                online,
                charged,
            } = crate::overpower::effective(self, b, gun.weapon, grid_online);
            let gun = &Gun { weapon, ..gun };
            if reloading {
                if gun.rot != 0 && online {
                    // Choose the next target now and follow it through the
                    // reload. The order is only given up when the gun could
                    // fire.
                    let next = (state.order.or(state.aim))
                        .and_then(|id| self.defence_shot(b, gun, state.spin, Some(id)))
                        .or_else(|| self.defence_shot(b, gun, state.spin, None));
                    state.aim = next
                        .map(|shot| shot.target)
                        .filter(|_| state.order.is_none());
                    if let Some(pos) = next.and_then(|shot| self.target_pos(shot.target)) {
                        state.facing = gun.swing(state.facing, offset(b, pos)).0;
                    }
                }
                if gun.gattling {
                    // The time spent reloading counts as firing, as it
                    // does for a vehicle, so the timer still turns while
                    // anything the gun can hit is in range.
                    let firing = online && self.defence_engaged(b, gun, &state);
                    state.spin = self.turn_defence_spin(
                        b.kind,
                        state.spin.unwrap_or_default(),
                        firing,
                        false,
                    );
                }
                self.defences.active.insert(b.id, state);
                continue;
            }
            if !online {
                if state.wind_up.take().is_some() && !gun.gattling {
                    self.defences.active.insert(b.id, state);
                }
                if gun.gattling && had {
                    // Without power the gun does not fire, so its timer
                    // falls at the usual rate until power returns.
                    state.pending = None;
                    state.spin = self.turn_defence_spin(
                        b.kind,
                        state.spin.unwrap_or_default(),
                        false,
                        false,
                    );
                    self.defences.active.insert(b.id, state);
                }
                continue;
            }
            let pending = state.pending.take();
            let wind_up = state.wind_up.take();
            // A burst cannot transfer its remaining shots to another target.
            // A gun that turns or winds up keeps the target it chose until it
            // has fired; if that target is lost while another is in range, the
            // wind-up goes on so targets coming and going cannot silence it.
            let kept = state.aim.take();
            let request = pending
                .map(Pending::target)
                .or(state.order)
                .or(wind_up.map(|w| w.target))
                .or(kept);
            let mut shot = self.defence_shot(b, gun, state.spin, request);
            if shot.is_none() && request.is_some() {
                state.order = None;
                if pending.is_none() {
                    shot = self.defence_shot(b, gun, state.spin, None);
                }
            }
            let swing = shot
                .and_then(|found| self.target_pos(found.target))
                .map(|pos| gun.swing(state.facing, offset(b, pos)));
            // A burst that has begun goes on, because the gun pointed at the
            // target a tick ago. Any other round waits for the gun.
            if let Some((heading, false)) = swing.filter(|_| pending.is_none()) {
                state.facing = heading;
                if state.order.is_none() {
                    state.aim = shot.map(|found| found.target);
                }
                if gun.gattling {
                    // The target is in range, so the timer rises.
                    state.spin =
                        self.turn_defence_spin(b.kind, state.spin.unwrap_or_default(), true, false);
                }
                self.defences.active.insert(b.id, state);
                continue;
            }
            if gun.wind_up > 0 && pending.is_none() {
                if let Some(found) = shot {
                    let next_wait = match wind_up {
                        Some(w) => w.remaining.saturating_sub(1),
                        None => {
                            self.events.push(Event::DefenceWindUp {
                                shooter: b.id,
                                target: found.target,
                            });
                            gun.wind_up
                        }
                    };
                    if next_wait > 0 {
                        if let Some((heading, _)) = swing {
                            state.facing = heading;
                        }
                        state.wind_up = Some(WindUp {
                            target: found.target,
                            remaining: next_wait,
                        });
                        if gun.gattling {
                            state.spin = self.turn_defence_spin(
                                b.kind,
                                state.spin.unwrap_or_default(),
                                true,
                                false,
                            );
                        }
                        self.defences.active.insert(b.id, state);
                        continue;
                    }
                }
            }
            if let Some(found) = shot {
                let (alternate, next) = if burst::travelling(found.weapon) {
                    let Some(round) = self.bursts.round(
                        (b.kind, b.id),
                        found.slot.unwrap_or(PRIMARY),
                        found.target,
                        pending,
                    ) else {
                        if gun.gattling {
                            state.spin = self.turn_defence_spin(
                                b.kind,
                                state.spin.unwrap_or_default(),
                                true,
                                pending.is_some(),
                            );
                            self.defences.active.insert(b.id, state);
                        }
                        continue;
                    };
                    round
                } else {
                    (false, None)
                };
                let start = b.centre();
                let Some((heading, _)) = swing else {
                    if gun.gattling {
                        state.spin = self.turn_defence_spin(
                            b.kind,
                            state.spin.unwrap_or_default(),
                            false,
                            false,
                        );
                        if had {
                            self.defences.active.insert(b.id, state);
                        }
                    }
                    continue;
                };
                state.facing = heading;
                state.pending = next;
                state.remaining = found.weapon.rof_ticks;
                let gattling = gun.gattling;
                let weapon = crate::prism::lend(
                    &self.buildings,
                    &mut self.defences,
                    &mut self.events,
                    b,
                    gattling,
                    self.prism_support.get(b.kind),
                    found.weapon,
                );
                self.events.push(Event::Fired {
                    shooter: b.id,
                    target: found.target,
                    mode: found.slot,
                    secondary: charged && !gattling,
                    follow_up: alternate,
                    elite: false,
                });
                if gun.control {
                    shots.minds.push((b.id, found.target));
                    // One shot is the whole order.
                    state.order = None;
                    self.defences.active.insert(b.id, state);
                    continue;
                }
                let target_air = (self.ground_unit(found.target)).is_some_and(|t| t.is_airborne());
                let stops_at_walls = !target_air && self.weapon_subject_to_walls(weapon.source);
                shots.fire(
                    (b.id, b.owner),
                    start,
                    weapon,
                    ShotTarget::Object(
                        found.target,
                        self.effective_impact_armor(found.target, found.armor, false),
                    ),
                    None,
                    self.blasts
                        .key(b.kind, found.slot, charged && !gattling, weapon),
                    stops_at_walls,
                );
            }
            if gun.gattling {
                // A burst whose target died fires nothing for one tick. The
                // timer keeps rising while something else is in range.
                let firing = shot.is_some() || self.defence_engaged(b, gun, &state);
                state.spin = self.turn_defence_spin(
                    b.kind,
                    state.spin.unwrap_or_default(),
                    firing,
                    state.pending.is_some(),
                );
            }
            if shot.is_some() || request.is_some() || state.spin.is_some() {
                self.defences.active.insert(b.id, state);
            } else if had && gun.gattling {
                if let Some(prev) = self.defences.active.get_mut(&b.id) {
                    prev.spin = state.spin;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod turning_tests;
#[cfg(test)]
mod wind_up_tests;
