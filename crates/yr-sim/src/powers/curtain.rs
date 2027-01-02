use super::*;
use crate::{terrain::Loco, Unit};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Curtain {
    duration: u32,
    radius: u8,
}

impl Curtain {
    pub(super) fn resolve(rules: &Rules, sw: &SuperWeaponType) -> Option<Self> {
        let duration = u32::try_from(rules.globals.iron_curtain_duration?).ok()?;
        // Use the integer part of the targeting range as a square half-width.
        let radius = u8::try_from(sw.range?.units().checked_div(1_000_000)?).ok()?;
        let field = Self { duration, radius };
        field.valid().then_some(field)
    }
    fn valid(self) -> bool {
        (1..=MAX_TICKS).contains(&self.duration)
            && (1..=crate::exploration::MAX_SIGHT).contains(&self.radius)
    }
}

impl Powers {
    pub(crate) fn covers(&self, id: u32) -> bool {
        self.cover.contains_key(&id)
    }

    pub(super) fn hash_curtain(&self, h: &mut Hasher) {
        if let Some(rule) = self.curtain {
            h.write_u64(u64::from_be_bytes(*b"CURTAIN1"));
            h.write_u64(rule.duration.into());
            h.write_u64(rule.radius.into());
            h.write_u64(self.cover.len() as u64);
            for (&id, &ticks) in &self.cover {
                h.write_u64(id.into());
                h.write_u64(ticks.into());
            }
        }
    }

    pub(super) fn validate_curtain(&self, s: &Sim) -> Result<(), SaveError> {
        require(
            self.curtain.is_some() == self.clocks.contains_key(&Power::Curtain),
            "missing curtain rules",
        )?;
        if let Some(rule) = self.curtain {
            require(
                rule.valid()
                    && self.cover.iter().all(|(&id, &left)| {
                        (1..=rule.duration).contains(&left) && eligible(&s.units, &s.buildings, id)
                    }),
                "invalid curtain cover",
            )
        } else {
            require(self.cover.is_empty(), "cover without curtain")
        }
    }

    pub(super) fn keep_live_cover(&mut self, s: &Sim) {
        self.cover
            .retain(|&id, _| eligible(&s.units, &s.buildings, id));
    }
}

fn eligible(units: &[Unit], buildings: &[Building], id: u32) -> bool {
    units.binary_search_by_key(&id, |u| u.id).is_ok_and(|i| {
        units[i].hp > 0 && matches!(units[i].loco, Loco::Track | Loco::Ship | Loco::Hover)
    }) || buildings
        .binary_search_by_key(&id, |b| b.id)
        .is_ok_and(|i| buildings[i].hp > 0)
}

impl Sim {
    pub fn curtain_ticks(&self, id: u32) -> u32 {
        self.powers
            .as_ref()
            .and_then(|p| p.cover.get(&id))
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn invoke_curtain(&mut self, owner: u8, cell: (u16, u16)) {
        let Some(p) = &mut self.powers else { return };
        let Some(rule) = p.curtain else { return };
        let r = i32::from(rule.radius);
        for b in &self.buildings {
            if b.hp > 0 && crate::force_shield::footprint_in_radius(b, cell, r) {
                p.cover.insert(b.id, rule.duration);
            }
        }
        let mut covered = Vec::new();
        for u in &mut self.units {
            let (x, y) = crate::garrison::cell(u);
            if u.hp <= 0 || x.abs_diff(cell.0).max(y.abs_diff(cell.1)) > u16::from(rule.radius) {
                continue;
            }
            match u.loco {
                Loco::Foot => Self::damage_unit(&mut self.events, u, u.hp, None),
                Loco::Track | Loco::Ship | Loco::Hover => {
                    p.cover.insert(u.id, rule.duration);
                    covered.push(u.id);
                }
                Loco::Fly => {}
            }
        }
        // Whatever hides in a covered vehicle is destroyed.
        for id in covered {
            if let Some(hidden) = self.cure(id) {
                self.count_kill_by(owner, hidden);
            }
        }
        self.reap_dead();
    }
}
