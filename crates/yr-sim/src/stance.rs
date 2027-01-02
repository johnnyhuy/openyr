//! A deployed soldier keeps the same identity, health and primary cooldown.
use crate::{
    garrison::stop_entry, hash::Hasher, terrain::Loco, Command, Event, Fix, Role, Sim, Unit,
    WeaponSpec, OWNER_PLAYER,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FiringStance {
    kind: u16,
    deploy_ticks: u8,
    pack_ticks: u8,
    weapon: WeaponSpec,
    /// `UndeployDelay=` of a weapon that is not aimed. It goes off once, and
    /// the soldier packs up on its own after this many ticks.
    #[serde(default, skip_serializing_if = "crate::force_shield::is_zero_u16")]
    hold: u16,
    /// Repeating `AreaFire=yes` with `FireOnce=no` (e.g. Desolator): pulses
    /// on its weapon ROF while deployed until ordered to undeploy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    area_repeat: bool,
}

impl FiringStance {
    pub fn from_rules(rules: &yr_rules::Rules, name: &str, kind: u16) -> Option<Self> {
        let t = rules.techno(name)?;
        let (deploy_ticks, pack_ticks) = t.firing_stance?;
        let weapon = WeaponSpec::from_rules(rules, t.secondary.as_deref()?)?;
        let spec = Self {
            kind,
            deploy_ticks,
            pack_ticks,
            weapon,
            hold: 0,
            area_repeat: false,
        };
        spec.valid().then_some(spec)
    }

    /// The stance of a weapon that goes off once around the soldier.
    pub(crate) fn area(
        rules: &yr_rules::Rules,
        t: &yr_rules::TechnoType,
        kind: u16,
    ) -> Option<Self> {
        let (deploy_ticks, pack_ticks) = t.area_stance?;
        let spec = Self {
            kind,
            deploy_ticks,
            pack_ticks,
            weapon: WeaponSpec::from_rules(rules, t.secondary.as_deref()?)?,
            hold: u16::try_from(t.undeploy_delay?).ok().filter(|&n| n > 0)?,
            area_repeat: false,
        };
        spec.valid().then_some(spec)
    }

    /// The stance of a weapon that pulses repeatedly around the deployed soldier.
    pub(crate) fn area_repeat(
        rules: &yr_rules::Rules,
        t: &yr_rules::TechnoType,
        kind: u16,
    ) -> Option<Self> {
        let (deploy_ticks, pack_ticks) = t.area_stance?;
        let spec = Self {
            kind,
            deploy_ticks,
            pack_ticks,
            weapon: WeaponSpec::from_rules(rules, t.secondary.as_deref()?)?,
            hold: 0,
            area_repeat: true,
        };
        spec.valid().then_some(spec)
    }

    pub(crate) fn goes_off(&self) -> bool {
        self.hold > 0
    }

    pub(crate) fn is_area_repeat(&self) -> bool {
        self.area_repeat
    }

    pub(crate) fn valid_area(&self, kind: u16) -> bool {
        self.kind == kind && self.goes_off() && !self.area_repeat && self.valid()
    }

    pub(crate) fn valid_area_repeat(&self, kind: u16) -> bool {
        self.kind == kind && self.area_repeat && self.hold == 0 && self.valid()
    }

    pub(crate) fn weapon(&self) -> WeaponSpec {
        self.weapon
    }

    fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.deploy_ticks.into());
        h.write_u64(self.pack_ticks.into());
        self.weapon.hash(h);
    }

    pub(crate) fn hash_area(&self, h: &mut Hasher) {
        self.hash(h);
        h.write_u64(self.hold.into());
        if self.area_repeat {
            h.write_u64(u64::from_be_bytes(*b"AREARAD1"));
        }
    }

    fn valid(&self) -> bool {
        self.deploy_ticks > 0
            && self.pack_ticks > 0
            && !(self.area_repeat && self.hold > 0)
            && self.weapon.range > Fix::ZERO
            && self.weapon.damage > 0
            && self.weapon.rof_ticks > 0
            && crate::save::weapon(self.weapon).is_ok()
    }
}

/// Transition ages count completed simulation ticks starting at zero.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfantryPhase {
    Deploying(u8),
    Deployed,
    Packing(u8),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Position {
    spec: FiringStance,
    phase: InfantryPhase,
    /// Ticks since a weapon that is not aimed went off.
    #[serde(default, skip_serializing_if = "crate::force_shield::is_zero_u16")]
    held: u16,
}

impl Position {
    pub(super) fn weapon(&self) -> Option<WeaponSpec> {
        (self.phase == InfantryPhase::Deployed && !self.spec.goes_off() && !self.spec.area_repeat)
            .then_some(self.spec.weapon)
    }

    pub(super) fn valid(&self, u: &Unit) -> bool {
        u.can_take_position()
            && self.spec.kind == u.kind
            && self.spec.valid()
            && u.path.is_empty()
            && u.target.is_none()
            && u.guard.is_none()
            && match self.phase {
                InfantryPhase::Deploying(t) => t < self.spec.deploy_ticks && u.attack.is_none(),
                InfantryPhase::Packing(t) => t < self.spec.pack_ticks && u.attack.is_none(),
                InfantryPhase::Deployed => !self.spec.area_repeat || u.attack.is_none(),
            }
            && if self.spec.goes_off() && self.phase == InfantryPhase::Deployed {
                self.held < self.spec.hold && u.attack.is_none()
            } else {
                self.held == 0
            }
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"STANCE01"));
        self.spec.hash(h);
        h.write_u64(match self.phase {
            InfantryPhase::Deploying(t) => u64::from(t),
            InfantryPhase::Deployed => 256,
            InfantryPhase::Packing(t) => 512 + u64::from(t),
        });
        if self.spec.goes_off() {
            h.write_u64(u64::from_be_bytes(*b"AREAWAVE"));
            h.write_u64(self.spec.hold.into());
            h.write_u64(self.held.into());
        }
        if self.spec.area_repeat {
            h.write_u64(u64::from_be_bytes(*b"AREARAD1"));
        }
    }
}

impl Unit {
    pub fn infantry_phase(&self) -> Option<InfantryPhase> {
        self.stance.as_ref().map(|p| p.phase)
    }

    pub fn firing_stance(&self) -> Option<&FiringStance> {
        self.stance.as_ref().map(|p| &p.spec)
    }

    fn can_take_position(&self) -> bool {
        self.hp > 0
            && self.owner == OWNER_PLAYER
            && self.loco == Loco::Foot
            && self.role == Role::Combat
            && self.weapon.is_some()
            && !self.walking_out()
            && self.master().is_none()
    }

    pub fn stance_order(&self, spec: FiringStance) -> Option<Command> {
        if !self.can_take_position() || self.kind != spec.kind || !spec.valid() {
            return None;
        }
        let stance = match self.infantry_phase() {
            None => Some(spec),
            // A weapon that is not aimed has to run its course.
            Some(InfantryPhase::Deployed)
                if self.firing_stance() == Some(&spec) && !spec.goes_off() =>
            {
                None
            }
            _ => return None,
        };
        Some(Command::SetStance {
            id: self.id,
            stance,
        })
    }

    /// On the one tick on which a weapon that is not aimed goes off.
    pub(crate) fn goes_off_now(&self) -> bool {
        (self.stance.as_ref())
            .is_some_and(|p| p.spec.goes_off() && p.phase == InfantryPhase::Deployed && p.held == 0)
    }

    /// The deployed repeating area weapon, while the soldier stands deployed.
    pub(crate) fn deployed_area_repeat(&self) -> Option<WeaponSpec> {
        let p = self.stance.as_ref()?;
        (p.spec.area_repeat && p.phase == InfantryPhase::Deployed).then_some(p.spec.weapon)
    }

    /// True when the soldier starts to pack up without an order.
    pub(super) fn advance_stance(&mut self) -> bool {
        let Some(p) = &mut self.stance else {
            return false;
        };
        match &mut p.phase {
            InfantryPhase::Deploying(t) => {
                *t += 1;
                if *t == p.spec.deploy_ticks {
                    p.phase = InfantryPhase::Deployed;
                }
            }
            InfantryPhase::Deployed if p.spec.goes_off() => {
                p.held += 1;
                if p.held == p.spec.hold {
                    p.held = 0;
                    p.phase = InfantryPhase::Packing(0);
                    return true;
                }
            }
            InfantryPhase::Deployed => {}
            InfantryPhase::Packing(t) => {
                *t += 1;
                if *t == p.spec.pack_ticks {
                    self.stance = None;
                }
            }
        }
        false
    }
}

impl Sim {
    fn secondary_for_target(&self, u: &Unit, target: u32) -> Option<bool> {
        let (mode, w) = self.armament(u).filter(|(_, w)| w.damage > 0)?;
        let t = self
            .target_info(target)
            .filter(|_| self.weapon_accepts(u, target, true))?;
        let r = self.targeting(u, mode, &w)(t.pos, t.class)?;
        let clear = u.stance.is_none() || !self.wall_blocks_aim(u, t.pos, t.class.air, *r.weapon);
        (!r.too_close && (u.stance.is_none() || (r.in_range && clear))).then_some(r.secondary)
    }

    pub fn can_attack_target(&self, u: &Unit, target: u32) -> bool {
        !self.is_deactivated(u.id)
            && !self.hidden_from(u.owner, u.kind, target)
            && self.secondary_for_target(u, target).is_some()
    }

    /// Use the same target and range checks for order feedback as for aiming.
    pub fn attack_uses_secondary(&self, id: u32, target: u32) -> bool {
        self.ground_unit(id)
            .and_then(|u| self.secondary_for_target(u, target))
            == Some(true)
    }

    pub(super) fn set_stance(&mut self, id: u32, stance: Option<FiringStance>) {
        let Some(u) = self.ground_unit(id) else {
            return;
        };
        let Some(spec) = stance.or_else(|| u.firing_stance().copied()) else {
            return;
        };
        if u.stance_order(spec) != Some(Command::SetStance { id, stance })
            || ((spec.goes_off() || spec.is_area_repeat())
                && self.area_stance(spec.kind) != Some(spec))
        {
            return;
        }
        let u = self.interrupt_unit(id).unwrap();
        stop_entry(u);
        u.guard = None;
        u.set_attack_target(None);
        u.attack_ground = None;
        let deploying = stance.is_some();
        let phase = if deploying {
            InfantryPhase::Deploying(0)
        } else {
            InfantryPhase::Packing(0)
        };
        u.stance = Some(Box::new(Position {
            spec,
            phase,
            held: 0,
        }));
        self.events.push(Event::StanceChanged { id, deploying });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{terrain::Loco, OWNER_ENEMY};
    use yr_formats::IniFile;
    use yr_rules::Rules;

    fn rules(firing: &str) -> Rules {
        Rules::load(
            &IniFile::parse("[InfantryTypes]\n0=Scout\n[Scout]\nDeployer=yes\nDeployFire=yes\nPrimary=Gun\nSecondary=Rifle\n\
                [Gun]\nRange=1\nROF=3\nDamage=1\nWarhead=Test\n[Rifle]\nRange=4\nMinimumRange=2\nROF=4\nDamage=12\nWarhead=Test\n\
                [Test]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%"),
            &IniFile::parse(&format!("[Scout]\nSequence=Post\n[Post]\nDeploy=0,3,0\nDeployed=3,1,1\nDeployedFire={firing}\nUndeploy=19,2,0"))
        )
    }

    #[test]
    fn stance_rejects_area_powers_and_invalid_frames() {
        for clip in [
            "",
            "11,1,0",
            "11,0,1",
            "11,256,1",
            "65535,1,1",
            "11,1,65535",
        ] {
            assert!(FiringStance::from_rules(&rules(clip), "Scout", 0).is_none());
        }
    }

    #[test]
    fn stance_holds_when_the_target_leaves_and_validates_transition_age() {
        let rules = rules("11,1,1");
        let spec = FiringStance::from_rules(&rules, "Scout", 0).unwrap();
        let mut sim = Sim::new(42);
        sim.configure_minimum_ranges(&["Scout".into()], &rules);
        let spawn = |x, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon,
        };
        sim.step(&[
            spawn(2, WeaponSpec::from_rules(&rules, "Gun")),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            spawn(6, None),
            Command::AssignOwner {
                id: 2,
                owner: OWNER_ENEMY,
            },
        ]);
        sim.units[1].x = Fix::from_int(3);
        assert!(sim.can_attack_target(&sim.units[0], 2));
        sim.units[1].x = Fix::from_int(6);
        let deploy = sim.units[0].stance_order(spec).unwrap();
        assert!(sim.units[1].stance_order(spec).is_none());
        sim.step(&[deploy]);
        let hash = sim.state_hash();
        let mut invalid = sim.clone();
        invalid.units[0].stance.as_mut().unwrap().phase = InfantryPhase::Deploying(3);
        assert_ne!(invalid.state_hash(), hash);
        assert!(invalid.save_bytes().is_err());
        for _ in 0..3 {
            sim.step(&[]);
        }
        let attack = Command::Attack { id: 1, target: 2 };
        assert_eq!(sim.units[0].shots, 1);
        assert_eq!(sim.units[1].hp, 88);
        sim.units[1].x = Fix::from_int(3);
        assert!(!sim.can_attack_target(&sim.units[0], 2));
        sim.units[1].x = Fix::from_int(4);
        assert!(sim.can_attack_target(&sim.units[0], 2));
        sim.units[1].x = Fix::from_int(6);
        sim.step(&[
            attack,
            Command::Move {
                id: 2,
                x: Fix::from_int(12),
                y: Fix::ONE,
            },
        ]);
        assert!(!sim.can_attack_target(&sim.units[0], 2));
        for _ in 0..8 {
            sim.step(&[attack]);
        }
        let u = &sim.units[0];
        assert_eq!(
            (u.x, u.y, u.attack, u.target, u.shots),
            (Fix::from_int(2), Fix::ONE, None, None, 1)
        );
        sim.step(&[Command::Stop { id: 1 }]);
        assert_eq!(sim.units[0].infantry_phase(), Some(InfantryPhase::Deployed));
        sim.step(&[Command::AssignOwner {
            id: 1,
            owner: OWNER_ENEMY,
        }]);
        assert_eq!(sim.units[0].infantry_phase(), None);
    }
}
