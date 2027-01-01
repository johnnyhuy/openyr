use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerTimer {
    pub power: Power,
    pub owner: u8,
    pub left: u32,
    pub held: bool,
}

impl Powers {
    pub(crate) fn public_device(&self, b: &Building) -> bool {
        self.clocks.values().any(|c| c.public && c.grants(b))
    }

    pub(super) fn remember_devices(&mut self, buildings: &[Building]) {
        self.warnings.clear();
        for (&power, c) in &self.clocks {
            if !c.public {
                continue;
            }
            for b in buildings.iter().filter(|b| c.grants(b)) {
                self.warnings.push((power, b.owner));
            }
        }
        self.warnings.sort_unstable();
        self.warnings.dedup();
    }
}

impl Sim {
    /// Only the first standing device for an owner starts a public countdown.
    pub fn power_warnings(&self) -> &[(Power, u8)] {
        self.powers.as_ref().map_or(&[], |p| p.warnings.as_slice())
    }

    pub fn public_timers(&self) -> Vec<PowerTimer> {
        let mut timers = Vec::new();
        let Some(p) = &self.powers else { return timers };
        for (&power, c) in &p.clocks {
            if !c.public {
                continue;
            }
            let owners: BTreeSet<_> = self
                .buildings
                .iter()
                .filter(|b| c.grants(b))
                .map(|b| b.owner)
                .collect();
            for owner in owners {
                let left = c.ticks - c.elapsed.get(&owner).copied().unwrap_or_default();
                timers.push(PowerTimer {
                    power,
                    owner,
                    left,
                    held: left > 0 && self.power_paused(owner, c),
                });
            }
        }
        timers
    }

    pub(super) fn power_paused(&self, owner: u8, c: &Clock) -> bool {
        let (produced, drained) = self.power_of(owner);
        c.powered && (drained > produced || self.force_shield_blacked_out(owner))
    }
}
