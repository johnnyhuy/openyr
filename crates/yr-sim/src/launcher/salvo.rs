//! Timers belong to the firing unit. Each released missile is independent.
use super::{Hasher, Unit};
use crate::save::{require, SaveError};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RackSpec {
    regen: NonZeroU16,
    second_after: Option<NonZeroU16>,
}

impl RackSpec {
    pub fn read(t: &yr_rules::TechnoType, w: &yr_rules::WeaponType) -> Option<Self> {
        let regen = NonZeroU16::new(u16::try_from(t.spawn_regen_rate?).ok()?)?;
        // Capacity alone does not request another shot. Keep unsupported
        // combinations on the ordinary weapon timer.
        let second_after = match (t.spawns_number?, w.burst.unwrap_or(1)) {
            (1, 1) => None,
            (2, 2) => {
                // One release per firing phase. Zero adds no idle ticks.
                let gap = u16::try_from(t.spawn_reload_rate?).ok()?;
                NonZeroU16::new(gap.max(1))
            }
            _ => return None,
        };
        Some(Self {
            regen,
            second_after,
        })
    }

    /// With `gap` ticks between two missiles, where the match has one.
    pub fn spaced(self, gap: Option<NonZeroU16>) -> Self {
        let second_after = self.second_after.map(|own| gap.unwrap_or(own));
        Self {
            second_after,
            ..self
        }
    }

    pub fn paired(self) -> bool {
        self.second_after.is_some()
    }

    pub fn hash(self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"RACKSPEC"));
        h.write_u64(self.regen.get().into());
        h.write_u64(self.second_after.map_or(0, NonZeroU16::get).into());
    }

    pub fn release(self, u: &mut Unit, target: u32, second: bool) {
        let rack = u.rack.get_or_insert_with(Default::default);
        rack.left[usize::from(second)] = self.regen.get();
        if !second {
            rack.pending = self.second_after.map(|gap| Pending {
                target,
                wait: gap.get(),
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    target: u32,
    wait: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rack {
    left: [u16; 2],
    pending: Option<Pending>,
}

impl Rack {
    pub fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"RAILTIME"));
        for left in self.left {
            h.write_u64(left.into());
        }
        if let Some(next) = self.pending {
            h.write_u64(u64::from_be_bytes(*b"FOLLOWUP"));
            h.write_u64(next.target.into());
            h.write_u64(next.wait.into());
        }
    }

    /// Whether these timers follow from one release by this launcher. An
    /// earlier rank can have filled the second slot with a longer reload.
    fn valid(&self, spec: RackSpec, rof: u32, longest: Option<u16>, u: &Unit) -> bool {
        let Some(next) = self.pending else {
            return false;
        };
        let Some(elapsed) = (spec.second_after).and_then(|gap| gap.get().checked_sub(next.wait))
        else {
            return false;
        };
        let second = longest.map_or(next.wait, |n| n.saturating_sub(elapsed));
        next.wait > 0
            && self.left[0] == spec.regen.get().saturating_sub(elapsed)
            && self.left[1] <= second
            && u.cooldown == rof.saturating_sub(u32::from(elapsed))
    }
}

impl crate::Sim {
    pub(crate) fn validate_rack(&self, u: &Unit) -> Result<(), SaveError> {
        let Some(rack) = &u.rack else { return Ok(()) };
        // A slot can still be counting down from before a promotion.
        let fired: Vec<_> = self
            .held_ranks(u)
            .filter_map(|rank| {
                let launcher = self.tables_at(u.kind, rank).launchers.0.get(&u.kind)?;
                let w = self.veterancy.armed_at(u.kind, rank, launcher.weapon);
                let rack = launcher.rack?.spaced(self.fleet.missile_gap());
                Some((rack, w.rof_ticks))
            })
            .collect();
        let regen = |paired: bool| {
            (fired.iter())
                .filter(|(spec, _)| !paired || spec.paired())
                .map(|(spec, _)| spec.regen.get())
                .max()
        };
        let mixed = fired.windows(2).any(|w| w[0].0 != w[1].0);
        let longest = regen(true).filter(|_| mixed);
        require(
            rack.left[0] <= regen(false).unwrap_or(0)
                && rack.left[1] <= regen(true).unwrap_or(0)
                && !fired.is_empty()
                && rack.pending.is_none_or(|next| {
                    ((1..self.next_id).contains(&next.target) && next.target != u.id
                        || (next.target == 0 && self.ground_fire && u.attack_ground.is_some()))
                        && (fired.iter()).any(|&(spec, rof)| rack.valid(spec, rof, longest, u))
                }),
            "invalid missile rack",
        )
    }
}

pub(crate) enum Release {
    First,
    FollowUp,
}

impl crate::Sim {
    /// A pending follow-up still occupies its slot. The first ready slot
    /// restores the loaded appearance even if the weapon is on cooldown.
    pub fn missile_rack_empty(&self, unit: &Unit) -> bool {
        !unit.slot_ready(false)
            && self
                .tables_for(unit)
                .launchers
                .0
                .get(&unit.kind)
                .and_then(|launcher| launcher.rack)
                .is_some_and(|spec| !spec.paired() || !unit.slot_ready(true))
    }
}

impl Unit {
    pub(crate) fn cancel_salvo(&mut self) {
        self.burst = None;
        if let Some(rack) = self.rack.as_mut() {
            rack.pending = None;
        }
    }

    /// A zero target denotes the fixed point on this unit's ground order.
    pub(crate) fn firing_target(&self) -> Option<u32> {
        self.attack.or_else(|| self.attack_ground.map(|_| 0))
    }

    /// Whether more rounds are to follow at the same target.
    pub(crate) fn mid_salvo(&self) -> bool {
        let missile = self.rack.as_ref().and_then(|rack| rack.pending);
        let next = missile.map(|next| next.target);
        next.or(self.burst.map(|next| next.target()))
            .is_some_and(|target| self.firing_target() == Some(target))
    }

    /// Count down even while idle. Only a follow-up for the same target
    /// can bypass the weapon cooldown, and only on its scheduled tick.
    pub(crate) fn firing_slot(&mut self) -> Option<Release> {
        self.cooldown = self.cooldown.saturating_sub(1);
        let target = self.firing_target();
        if let Some(rack) = self.rack.as_mut() {
            for left in &mut rack.left {
                *left = left.saturating_sub(1);
            }
            if let Some(mut next) = rack.pending.take() {
                if Some(next.target) == target {
                    next.wait -= 1;
                    if next.wait == 0 {
                        return Some(Release::FollowUp);
                    }
                    rack.pending = Some(next);
                    return None;
                }
            }
            if rack.left == [0; 2] {
                self.rack = None;
            }
        }
        (self.cooldown == 0).then_some(Release::First)
    }

    pub(crate) fn slot_ready(&self, second: bool) -> bool {
        self.rack
            .as_ref()
            .is_none_or(|rack| rack.left[usize::from(second)] == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::tests::{launch_with, paired};
    use crate::terrain::Ground;

    #[test]
    fn a_ground_order_keeps_the_scheduled_missile_through_reload() {
        use crate::{Command, Fix, Sim};

        let mut sim = launch_with(Ground::Clear, 10, &paired());
        sim.step(&[Command::Stop { id: 1 }]);
        for _ in 0..100 {
            sim.step(&[]);
        }
        sim.enable_ground_fire();
        let point = (Fix::from_int(10), Fix::from_int(2));
        sim.step(&[Command::AttackGround {
            id: 1,
            x: point.0,
            y: point.1,
        }]);
        assert_eq!(sim.projectiles()[0].ground_target(), Some(point));
        assert!(sim.units()[0].mid_salvo());
        for step in 1..=4 {
            let bytes = sim.save_bytes().unwrap();
            let mut restored = Sim::from_save_bytes(&bytes).unwrap();
            assert_eq!(restored.save_bytes().unwrap(), bytes);
            sim.step(&[]);
            restored.step(&[]);
            assert_eq!(restored.state_hash(), sim.state_hash());
            assert_eq!(restored.drain_events(), sim.drain_events());
            assert_eq!(sim.projectiles().len(), if step == 4 { 2 } else { 1 });
        }
        let second = sim.projectiles()[1];
        assert_eq!(second.ground_target(), Some(point));
        assert!(second.launch.unwrap().second);
    }

    #[test]
    fn charge_and_follow_up_are_hashed_and_checked_on_save() {
        let original = launch_with(Ground::Clear, 10, &paired());
        let mut cancelled = original.clone();
        cancelled.units[0].cancel_salvo();
        assert_ne!(original.state_hash(), cancelled.state_hash());
        assert!(cancelled.save_bytes().is_ok());
        for (left, wait, target) in [
            ([26, 0], 4, 2),
            ([24, 0], 4, 2),
            ([25, 0], 0, 2),
            ([25, 0], 5, 2),
            ([25, 0], 4, 3),
            ([25, 5], 4, 2),
        ] {
            let mut invalid = original.clone();
            let rack = invalid.units[0].rack.as_mut().unwrap();
            rack.left = left;
            rack.pending = Some(Pending { target, wait });
            assert_ne!(original.state_hash(), invalid.state_hash());
            assert!(invalid.save_bytes().is_err());
        }
        let mut single = launch_with(
            Ground::Clear,
            10,
            &paired()
                .replace("Number=2", "Number=1")
                .replace("Burst=2", "Burst=1"),
        );
        single.projectiles[0].launch.as_mut().unwrap().second = true;
        assert!(single.save_bytes().is_err());
    }
}
