//! The current owners of intact sites receive periodic health on the field.
use super::*;
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SiteBenefit {
    Hospital,
    MachineShop,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recovery {
    period: NonZeroU32,
    amount: NonZeroU32,
    sources: BTreeMap<u16, NonZeroU32>,
    recipients: BTreeSet<u16>,
}

fn positive(n: Option<i64>) -> Option<NonZeroU32> {
    NonZeroU32::new(u32::try_from(n?).ok()?)
}

impl Recovery {
    pub(super) fn load(
        benefit: SiteBenefit,
        rules: &Rules,
        kinds: &[String],
        sites: &BTreeMap<u16, Site>,
    ) -> Option<Self> {
        let g = &rules.globals;
        let (class, frames, amount) = match benefit {
            SiteBenefit::Hospital => (
                TechnoKind::Infantry,
                g.self_heal_infantry_frames,
                g.self_heal_infantry_amount,
            ),
            SiteBenefit::MachineShop => (
                TechnoKind::Vehicle,
                g.self_heal_unit_frames,
                g.self_heal_unit_amount,
            ),
        };
        let period = positive(frames)?;
        let amount = positive(amount)?;
        let mut sources = BTreeMap::new();
        let mut recipients = BTreeSet::new();
        for (i, name) in kinds.iter().enumerate() {
            let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(name)) else {
                continue;
            };
            if t.kind == class {
                recipients.insert(kind);
            }
            if sites.get(&kind).is_some_and(|site| site.capture) {
                let grant = match benefit {
                    SiteBenefit::Hospital => t.infantry_gain_self_heal,
                    SiteBenefit::MachineShop => t.units_gain_self_heal,
                };
                if let Some(value) = positive(grant) {
                    sources.insert(kind, value);
                }
            }
        }
        (!sources.is_empty() && !recipients.is_empty()).then_some(Self {
            period,
            amount,
            sources,
            recipients,
        })
    }

    pub(super) fn valid(&self, rules: &EngineerRules) -> bool {
        !self.sources.is_empty()
            && !self.recipients.is_empty()
            && self
                .sources
                .keys()
                .all(|k| rules.sites.get(k).is_some_and(|site| site.capture))
            && self.recipients.iter().all(|k| !rules.sites.contains_key(k))
    }

    pub(super) fn hash(&self, h: &mut Hasher) {
        h.write_u64(self.period.get().into());
        h.write_u64(self.amount.get().into());
        h.write_u64(self.sources.len() as u64);
        for (&kind, grant) in &self.sources {
            h.write_u64(kind.into());
            h.write_u64(grant.get().into());
        }
        h.write_u64(self.recipients.len() as u64);
        for &kind in &self.recipients {
            h.write_u64(kind.into());
        }
    }

    fn grant(&self, b: &Building) -> Option<i64> {
        if b.owner == OWNER_NEUTRAL || b.hp <= 0 {
            return None;
        }
        self.sources
            .get(&b.kind)
            .map(|gain| i64::from(gain.get()).saturating_mul(i64::from(self.amount.get())))
    }
}

impl Sim {
    /// The benefit stays visible when the unit reaches full health.
    pub fn site_benefit(&self, unit: &Unit) -> Option<SiteBenefit> {
        if unit.hp <= 0 || unit.owner == OWNER_NEUTRAL {
            return None;
        }
        self.engineer_rules()?
            .recovery
            .iter()
            .find_map(|(&benefit, r)| {
                (r.recipients.contains(&unit.kind)
                    && self
                        .buildings
                        .iter()
                        .any(|b| b.owner == unit.owner && r.grant(b).is_some()))
                .then_some(benefit)
            })
    }

    pub(crate) fn recovery_phase(&mut self) {
        let Some(rules) = &self.engineers.rules else {
            return;
        };
        for r in rules.recovery.values() {
            // Sharing the match clock preserves the phase across a save.
            if !(self.tick + 1).is_multiple_of(u64::from(r.period.get())) {
                continue;
            }
            let mut amounts = [0i64; 256];
            for b in &self.buildings {
                if let Some(grant) = r.grant(b) {
                    let total = &mut amounts[usize::from(b.owner)];
                    *total = total.saturating_add(grant);
                }
            }
            for unit in &mut self.units {
                let gain = amounts[usize::from(unit.owner)];
                if gain > 0
                    && unit.hp > 0
                    && unit.hp < unit.max_hp
                    && r.recipients.contains(&unit.kind)
                {
                    unit.hp = unit.hp.saturating_add(gain).min(unit.max_hp);
                }
            }
        }
    }
}
