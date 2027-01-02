//! Mind control. `owner` is always the side that commands a unit now, and
//! every question about sides asks that field. This table alone remembers
//! the first owner, and only to hand the unit back when the link ends.
use crate::{
    blast::Profile,
    combat::{types, Types},
    hash::Hasher,
    save::{require, SaveError},
    Blow, Event, FiringStance, ShotOrigin, Sim, Unit, WeaponSpec, OWNER_NEUTRAL, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Globals, Rules, TechnoType};

/// Resolved with the match. In a save without it the weapons hit for their
/// printed damage and nobody changes sides.
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MindControl {
    controllers: BTreeMap<u16, Reach>,
    immune: BTreeSet<u16>,
    overload: Vec<Load>,
    /// Keyed by the victim, so nothing is ever held twice.
    links: BTreeMap<u32, Link>,
    /// Ticks since an overloaded controller was last hurt.
    strain: BTreeMap<u32, u32>,
    /// The psychic weapons of soldiers who deploy to use them.
    waves: BTreeMap<u16, Wave>,
}

/// It hurts everybody around the soldier once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wave {
    stance: FiringStance,
    profile: Profile,
    /// Types this warhead cannot hurt.
    spared: BTreeSet<u16>,
    /// `AffectsAllies=no` spares the own side, `TypeImmune=yes` only the
    /// same type on it.
    spares_side: bool,
    spares_kin: bool,
}

impl Wave {
    fn load(rules: &Rules, types: &Types<'_>, t: &TechnoType, kind: u16) -> Option<Self> {
        let name = t.secondary.as_deref()?;
        let weapon = rules.weapons.get(name).filter(|w| w.area_fire)?;
        let warhead = rules.warheads.get(weapon.warhead.as_deref()?)?;
        if !warhead.psychic_damage {
            return None;
        }
        Some(Self {
            stance: FiringStance::area(rules, t, kind)?,
            profile: Profile::load_death(rules, name, Decimal::ONE)?,
            spared: (types.iter())
                .filter(|(_, t)| t.immune_to_psionic_weapons)
                .map(|&(kind, _)| kind)
                .collect(),
            spares_side: warhead.affects_allies == Some(false),
            spares_kin: t.type_immune,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reach {
    /// `Damage=` of the primary weapon: how many it holds at once.
    capacity: u16,
    infinite: bool,
    /// One bit for each armour its warhead can touch.
    armors: u16,
}

/// One step of `OverloadCount=`, `OverloadDamage=` and `OverloadFrames=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Load {
    count: u32,
    damage: i64,
    frames: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    controller: u32,
    home: u8,
    since: u64,
}

/// One controlled unit or building, for the line between the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MindLink {
    pub controller: u32,
    pub victim: u32,
    /// Tick on which the link began.
    pub since: u64,
}

fn controller(rules: &Rules, t: &TechnoType) -> Option<Reach> {
    let weapon = rules.weapons.get(t.primary.as_deref()?)?;
    let warhead = rules.warheads.get(weapon.warhead.as_deref()?)?;
    let spec = WeaponSpec::from_rules(rules, &weapon.id).filter(|w| w.hurts())?;
    let touched = (spec.verses.iter().enumerate())
        .filter(|(_, verse)| **verse > Decimal::ZERO)
        .fold(0, |mask, (armor, _)| mask | 1 << armor);
    (warhead.mind_control == Some(true) && touched != 0).then_some(Reach {
        capacity: u16::try_from(spec.damage).unwrap_or(u16::MAX),
        infinite: weapon.infinite_mind_control,
        armors: touched,
    })
}

/// The steps up to the first one that is incomplete or out of order.
fn loads(g: &Globals) -> Vec<Load> {
    let mut steps: Vec<Load> = Vec::new();
    for ((&count, &damage), &frames) in
        (g.overload_count.iter().zip(&g.overload_damage)).zip(&g.overload_frames)
    {
        let (Ok(count), Ok(frames)) = (u32::try_from(count), u32::try_from(frames)) else {
            break;
        };
        let step = Load {
            count,
            damage,
            frames,
        };
        if !step.valid(steps.last()) {
            break;
        }
        steps.push(step);
    }
    steps
}

impl Load {
    fn valid(&self, before: Option<&Self>) -> bool {
        self.frames > 0
            && i64::from(self.frames) <= crate::save::MAX_STAT
            && (0..=crate::save::MAX_STAT).contains(&self.damage)
            && before.is_none_or(|b| b.count < self.count)
    }
}

impl MindControl {
    pub(crate) fn empty(&self) -> bool {
        self.controllers.is_empty()
    }

    fn held(&self, controller: u32) -> usize {
        (self.links.values())
            .filter(|l| l.controller == controller)
            .count()
    }

    fn victims(&self, controller: u32) -> Vec<u32> {
        (self.links.iter())
            .filter_map(|(&id, l)| (l.controller == controller).then_some(id))
            .collect()
    }

    pub(crate) fn holds(&self, victim: u32) -> bool {
        self.links.contains_key(&victim)
    }

    /// What this many victims cost. Past the last step it stays the worst.
    fn load(&self, held: usize) -> Option<&Load> {
        (self.overload.iter())
            .find(|l| held <= l.count as usize)
            .or(self.overload.last())
            .filter(|l| l.damage > 0)
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"MINDCTL1"));
        h.write_u64(self.controllers.len() as u64);
        for (&kind, r) in &self.controllers {
            h.write_u64(kind.into());
            h.write_u64(r.capacity.into());
            h.write_u64(r.infinite.into());
            h.write_u64(r.armors.into());
        }
        h.write_u64(self.immune.len() as u64);
        for &kind in &self.immune {
            h.write_u64(kind.into());
        }
        h.write_u64(self.overload.len() as u64);
        for l in &self.overload {
            h.write_u64(l.count.into());
            h.write_i64(l.damage);
            h.write_u64(l.frames.into());
        }
        h.write_u64(self.links.len() as u64);
        for (&victim, l) in &self.links {
            h.write_u64(victim.into());
            h.write_u64(l.controller.into());
            h.write_u64(l.home.into());
            h.write_u64(l.since);
        }
        h.write_u64(self.strain.len() as u64);
        for (&id, &ticks) in &self.strain {
            h.write_u64(id.into());
            h.write_u64(ticks.into());
        }
        h.write_u64(self.waves.len() as u64);
        for (&kind, w) in &self.waves {
            h.write_u64(kind.into());
            w.stance.hash_area(h);
            w.profile.hash_into(h);
            h.write_u64(w.spared.len() as u64);
            for &kind in &w.spared {
                h.write_u64(kind.into());
            }
            h.write_u64(w.spares_side.into());
            h.write_u64(w.spares_kin.into());
        }
    }
}

impl Sim {
    /// New matches only, after the setup fingerprint and the guns of the
    /// structures, and before their turn rates and delays.
    pub fn configure_mind_control(&mut self, kinds: &[String], rules: &Rules) {
        let types = types(kinds, rules);
        let controllers: BTreeMap<_, _> = (types.iter())
            .filter_map(|&(kind, t)| Some((kind, controller(rules, t)?)))
            .collect();
        if controllers.is_empty() {
            return;
        }
        self.arm_controlling_defences(&types, rules, |kind| controllers.contains_key(&kind));
        self.mind = MindControl {
            controllers,
            immune: (types.iter())
                .filter(|(_, t)| t.immune_to_psionics)
                .map(|&(kind, _)| kind)
                .collect(),
            overload: loads(&rules.globals),
            waves: (types.iter())
                .filter_map(|&(kind, t)| Some((kind, Wave::load(rules, &types, t, kind)?)))
                .collect(),
            ..Default::default()
        };
    }

    pub fn controls_minds(&self) -> bool {
        !self.mind.empty()
    }

    /// Every link in the order of the victims' ids.
    pub fn mind_links(&self) -> impl Iterator<Item = MindLink> + '_ {
        self.mind.links.iter().map(|(&victim, l)| MindLink {
            controller: l.controller,
            victim,
            since: l.since,
        })
    }

    /// Who controls this unit or building, if anybody.
    pub fn mind_controller(&self, victim: u32) -> Option<u32> {
        self.mind.links.get(&victim).map(|l| l.controller)
    }

    /// At either end of a link, which keeps a unit out of every door.
    pub(crate) fn mind_linked(&self, u: &Unit) -> bool {
        self.mind.holds(u.id)
            || (self.mind.controllers.contains_key(&u.kind) && self.mind.held(u.id) > 0)
    }

    /// Whether this unit can only take a mind in exchange for another, which
    /// needs an order. It spares a look at every possible target.
    pub(crate) fn mind_is_full(&self, u: &Unit) -> bool {
        self.takes_minds(u)
            && (self.mind.controllers.get(&u.kind))
                .is_some_and(|r| !r.infinite && self.mind.held(u.id) >= r.capacity.into())
    }

    /// Whether the shots of this unit take a mind and do no damage.
    pub(crate) fn takes_minds(&self, u: &Unit) -> bool {
        u.stance.is_none() && self.mind.controllers.contains_key(&u.kind)
    }

    /// Whether the weapon of this unit may be aimed at that target. Only
    /// mind controllers, bombers, Engineers and hunters are particular.
    pub(crate) fn weapon_accepts(&self, u: &Unit, target: u32, ordered: bool) -> bool {
        !self.is_deactivated(u.id)
            && !self.hidden_from(u.owner, u.kind, target)
            && self.parasite_accepts(u, target)
            && self.bunker_accepts(u, target)
            && (!self.takes_minds(u) || self.can_control(u.id, target, ordered))
            && self.bomb_accepts(u, target)
    }

    /// Whether this unit or building can take control of that one now. An
    /// order also reaches buildings, and lets a controller that holds only
    /// one mind trade it. One with room for several has to have a free
    /// place.
    pub fn can_control(&self, controller: u32, target: u32, ordered: bool) -> bool {
        let building = |id| {
            let i = self.buildings.binary_search_by_key(&id, |b| b.id).ok()?;
            self.buildings.get(i).filter(|b| b.hp > 0)
        };
        let Some((kind, side)) = (self.ground_unit(controller).filter(|u| u.hp > 0))
            .map(|u| (u.kind, u.owner))
            .or_else(|| building(controller).map(|b| (b.kind, b.owner)))
            .or_else(|| {
                let (carrier, u) = self.open_topped_passenger(controller)?;
                let host = self.ground_unit(carrier).filter(|h| h.hp > 0)?;
                (u.hp > 0 && host.owner == u.owner).then_some((u.kind, u.owner))
            })
        else {
            return false;
        };
        let Some(reach) = self.mind.controllers.get(&kind) else {
            return false;
        };
        if side == OWNER_NEUTRAL
            || self.mind.holds(target)
            || self.powers.as_ref().is_some_and(|p| p.covers(target))
            || !(reach.infinite
                || (ordered && reach.capacity == 1)
                || self.mind.held(controller) < reach.capacity.into())
        {
            return false;
        }
        let armed_for = |armor: u8| reach.armors >> armor & 1 == 1;
        let open = |kind, owner, armor: u8| {
            owner != side && !self.mind.immune.contains(&kind) && armed_for(armor)
        };
        if let Some(u) = self.ground_unit(target) {
            return u.hp > 0
                && !u.walking_out()
                && u.master().is_none()
                && open(u.kind, u.owner, u.armor)
                && self.bunker_armor(target).is_none_or(armed_for);
        }
        // Whoever aims at a loaded Tank Bunker takes the vehicle inside.
        if let Some(inside) = self.bunker_occupant(target) {
            return ordered && self.can_control(controller, inside, true);
        }
        ordered
            && building(target).is_some_and(|b| {
                open(b.kind, b.owner, b.armor)
                    && b.slaves.is_none()
                    && self.occupants(target).is_empty()
                    && !self.force_shield.blocks(target)
            })
    }

    /// The stance in which this type uses a weapon that goes off around it.
    pub fn area_stance(&self, kind: u16) -> Option<FiringStance> {
        self.mind
            .waves
            .get(&kind)
            .map(|w| w.stance)
            .or_else(|| self.radiation.deployer_stance(kind))
    }

    /// Every soldier who has just finished deploying. The dead are removed
    /// by the caller.
    pub(crate) fn area_stance_phase(&mut self) {
        let ready: Vec<_> = (self.units.iter())
            .filter(|u| u.hp > 0 && u.goes_off_now())
            .map(|u| {
                (
                    u.id,
                    u.kind,
                    u.owner,
                    (u.x, u.y),
                    self.crates.strengthens(u),
                )
            })
            .collect();
        for (id, kind, side, centre, strength) in ready {
            let Some(wave) = self.mind.waves.get(&kind).cloned() else {
                continue;
            };
            self.events.push(Event::Fired {
                shooter: id,
                target: id,
                mode: None,
                secondary: true,
                follow_up: false,
                elite: false,
            });
            let weapon = wave.stance.weapon();
            let origin = ShotOrigin {
                shooter: id,
                weapon: weapon.source,
                damage: weapon.damage,
            };
            let seen = self.events.len();
            let profile = wave.profile.scaled(strength);
            self.apply_profile_filtered(profile, id, centre, Some(origin), |victim, owner| {
                wave.spared.contains(&victim)
                    || (owner == side && (wave.spares_side || (wave.spares_kin && victim == kind)))
            });
            self.credit_kills(seen, id);
        }
        self.fire_one_shot_rad_deployers();
    }

    /// Resolve the shots of this tick in order. An earlier one can use the
    /// last place, take the victim or turn the next controller round.
    pub(crate) fn take_minds(&mut self, shots: Vec<(u32, u32)>) {
        for (controller, victim) in shots {
            if !self.can_control(controller, victim, true) {
                continue;
            }
            let victim = self.bunker_occupant(victim).unwrap_or(victim);
            let Some(side) = self.side_of(controller) else {
                continue;
            };
            let Some(home) = self.side_of(victim) else {
                continue;
            };
            let kind = (self.ground_unit(controller).map(|u| u.kind))
                .or_else(|| {
                    let b = self.buildings.iter().find(|b| b.id == controller)?;
                    Some(b.kind)
                })
                .or_else(|| self.open_topped_passenger(controller).map(|(_, u)| u.kind))
                .unwrap();
            if !self.mind.controllers[&kind].infinite && self.mind.controllers[&kind].capacity == 1
            {
                self.release_minds(controller);
            }
            self.release_minds(victim);
            self.change_sides(victim, side);
            self.mind.links.insert(
                victim,
                Link {
                    controller,
                    home,
                    since: self.tick,
                },
            );
            self.events
                .push(Event::MindControlled { controller, victim });
        }
    }

    pub(crate) fn side_of(&self, id: u32) -> Option<u8> {
        (self.ground_unit(id).map(|u| u.owner))
            .or_else(|| {
                let i = self.buildings.binary_search_by_key(&id, |b| b.id).ok()?;
                Some(self.buildings[i].owner)
            })
            .or_else(|| self.open_topped_passenger(id).map(|(_, u)| u.owner))
    }

    /// Let go of everybody this unit or building controls.
    fn release_minds(&mut self, controller: u32) {
        self.mind.strain.remove(&controller);
        for victim in self.mind.victims(controller) {
            // Sending one home can change the sides of the controller itself,
            // which then lets go of the rest.
            let Some(Link { home, .. }) = self.mind.links.remove(&victim) else {
                continue;
            };
            if self.side_of(victim).is_none() {
                continue;
            }
            // A victim that loses its own controller loses its victims too.
            self.release_minds(victim);
            self.send_home(victim, home);
        }
    }

    /// A reactor takes the soldier out of the hands of its controller, and
    /// the soldier lets go of everybody. Returns the side it goes back to
    /// once it comes out.
    pub(crate) fn shelter_mind(&mut self, id: u32) -> Option<u8> {
        self.release_minds(id);
        self.mind.links.remove(&id).map(|l| l.home)
    }

    /// A sheltered soldier came out.
    pub(crate) fn send_home(&mut self, id: u32, home: u8) {
        let side = if self.side_stands(home) {
            home
        } else {
            OWNER_NEUTRAL
        };
        self.change_sides(id, side);
        self.events.push(Event::MindReleased { id });
    }

    /// An engineer or a setup command gave this to a side for good.
    pub(crate) fn settle_mind(&mut self, id: u32) {
        self.release_minds(id);
        self.mind.links.remove(&id);
    }

    /// Whether a side has anything left to come home to.
    fn side_stands(&self, side: u8) -> bool {
        side == OWNER_NEUTRAL
            || self.buildings.iter().any(|b| b.owner == side && b.hp > 0)
            || (self.units.iter())
                .chain(self.transports.inside.values().flatten())
                .chain(self.garrisons.inside.values().flatten())
                .any(|u| u.owner == side && u.hp > 0)
    }

    /// The new side starts without the orders of the old one. Cargo, health,
    /// rank and passengers stay. The passengers keep their own side.
    pub(crate) fn change_sides(&mut self, id: u32, side: u8) {
        if let Some(u) = self.interrupt_unit(id) {
            u.abandon_target();
            u.blocked = 0;
            u.guard = None;
            u.kept = None;
            u.stance = None;
            u.owner = side;
            self.cancel_boarders(id);
            let riders: Vec<u32> = self.passengers(id).iter().map(|p| p.id).collect();
            for rider in riders {
                self.release_minds(rider);
            }
            self.forget_refinery(id);
            self.on_air_owner_changed(id);
            if let Some(ai) = &mut self.ai {
                ai.forget_unit(id);
            }
        } else if let Ok(i) = self.buildings.binary_search_by_key(&id, |b| b.id) {
            self.change_building_side(i, side);
        }
        for u in &mut self.units {
            if u.attack == Some(id) && u.owner == side {
                u.abandon_target();
            }
        }
    }

    /// The same steps an engineer takes when it captures a building.
    fn change_building_side(&mut self, i: usize, side: u8) {
        let (id, kind) = (self.buildings[i].id, self.buildings[i].kind);
        let (old, role) = (self.buildings[i].owner, self.buildings[i].role);
        self.repairs.remove(&id);
        self.cancel_engineers_at(id);
        let host = self.buildings[i].clone();
        self.release_support(&host);
        if side == OWNER_PLAYER {
            self.prepare_factory_capture(role, id);
        }
        if side == OWNER_NEUTRAL {
            self.defences.forget(id);
        } else {
            self.defences.capture(id, kind);
        }
        let b = &mut self.buildings[i];
        b.owner = side;
        b.rally = None;
        b.packing = None;
        self.forget_factory(old, role, id);
        self.forget_refinery(id);
        self.transfer_airfield(id, old, side);
        self.on_bunker_owner_changed(id, side);
        self.transfer_dock(id, old, side);
    }

    /// Hurt the controllers that hold too many. It comes before the deaths
    /// of this tick explode, so a controller that bursts does as well.
    pub(crate) fn mind_overload_phase(&mut self) {
        let mut held = BTreeMap::new();
        for (&victim, l) in &self.mind.links {
            if self.side_of(victim).is_some() {
                *held.entry(l.controller).or_insert(0usize) += 1;
            }
        }
        let mut hurt = Vec::new();
        for (id, held) in held {
            let Some(u) = self.ground_unit(id).filter(|u| u.hp > 0) else {
                continue;
            };
            if self.powers.as_ref().is_some_and(|p| p.covers(id)) {
                continue;
            }
            if !(self.mind.controllers.get(&u.kind)).is_some_and(|r| r.infinite) {
                continue;
            }
            let Some(&load) = self.mind.load(held) else {
                self.mind.strain.remove(&id);
                continue;
            };
            if !self.mind.strain.contains_key(&id) {
                self.events.push(Event::MindOverloaded { id });
            }
            let ticks = self.mind.strain.entry(id).or_default();
            *ticks += 1;
            if *ticks >= load.frames {
                *ticks = 0;
                hurt.push((id, load.damage));
            }
        }
        if hurt.is_empty() {
            return;
        }
        for (id, damage) in hurt {
            self.hit(id, Blow::new(damage, None));
        }
        self.reap_dead();
    }

    /// End every link whose controller died, left the field or lost the
    /// power it needs, and forget the victims that are gone.
    pub(crate) fn mind_release_phase(&mut self) {
        if self.mind.links.is_empty() {
            return;
        }
        let gone: Vec<u32> = (self.mind.links.keys().copied())
            .filter(|&id| self.side_of(id).is_none())
            .collect();
        for id in gone {
            self.mind.links.remove(&id);
        }
        let controllers: BTreeSet<u32> = self.mind.links.values().map(|l| l.controller).collect();
        for id in controllers {
            if self.ground_unit(id).is_none()
                && self.open_topped_passenger(id).is_none()
                && !self.controlling_defence_works(id)
            {
                self.release_minds(id);
            }
        }
        let held: BTreeSet<u32> = self.mind.links.values().map(|l| l.controller).collect();
        self.mind.strain.retain(|id, _| held.contains(id));
    }

    pub(crate) fn validate_mind_control(&self) -> Result<(), SaveError> {
        let m = &self.mind;
        for u in self.units.iter().filter(|u| u.firing_stance().is_some()) {
            let stance = *u.firing_stance().unwrap();
            require(
                !stance.goes_off() || self.area_stance(u.kind) == Some(stance),
                "psychic wave without its rules",
            )?;
        }
        if m.empty() {
            return require(*m == MindControl::default(), "links without controllers");
        }
        require(
            m.controllers.values().all(|r| {
                r.capacity > 0 && r.armors != 0 && r.armors >> crate::combat::ARMOR_COUNT == 0
            }),
            "invalid mind controller",
        )?;
        for (&kind, w) in &m.waves {
            require(
                w.profile.valid() && w.stance.valid_area(kind),
                "invalid psychic wave",
            )?;
        }
        for (i, load) in m.overload.iter().enumerate() {
            let before = i.checked_sub(1).map(|i| &m.overload[i]);
            require(load.valid(before), "invalid overload step")?;
        }
        let reach = |id: u32| {
            let kind = (self.ground_unit(id).map(|u| u.kind))
                .or_else(|| {
                    let b = self.buildings.iter().find(|b| b.id == id)?;
                    Some(b.kind)
                })
                .or_else(|| self.open_topped_passenger(id).map(|(_, u)| u.kind))?;
            m.controllers.get(&kind)
        };
        let mut held = BTreeMap::<u32, usize>::new();
        for (&victim, l) in &m.links {
            let side = self.side_of(victim);
            *held.entry(l.controller).or_default() += 1;
            require(
                victim != l.controller
                    && side.is_some()
                    && side == self.side_of(l.controller)
                    && side != Some(OWNER_NEUTRAL)
                    && side != Some(l.home)
                    && l.since <= self.tick
                    && self
                        .ground_unit(victim)
                        .is_none_or(|u| u.master().is_none())
                    && reach(l.controller)
                        .is_some_and(|r| r.infinite || held[&l.controller] <= r.capacity.into()),
                "invalid mind control link",
            )?;
        }
        let longest = m.overload.iter().map(|l| l.frames).max().unwrap_or(0);
        for (id, &ticks) in &m.strain {
            require(
                ticks < longest
                    && held.contains_key(id)
                    && self.ground_unit(*id).is_some()
                    && reach(*id).is_some_and(|r| r.infinite),
                "invalid mind control overload",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
