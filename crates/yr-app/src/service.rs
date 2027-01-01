//! Resolve structure services from the merged retail and map rules.

use std::collections::BTreeMap;
use yr_rules::{Decimal, Rules};
use yr_sim::{Command, RepairSpec, OWNER_PLAYER};

#[derive(Default)]
pub(crate) struct Services {
    types: BTreeMap<String, (i64, bool, bool)>,
    repair: Option<RepairSpec>,
    refund: Option<Decimal>,
    /// Structures whose own `Soylent` replaces the share of their cost.
    fixed: BTreeMap<String, i64>,
}

impl Services {
    pub fn load(rules: &Rules) -> Self {
        let globals = &rules.globals;
        let repair = (|| {
            let rate = globals.repair_rate?.units();
            let interval = u32::try_from(
                (i128::from(rate) * 60 * i128::from(crate::session::TICKS_PER_SEC) + 999_999)
                    / 1_000_000,
            )
            .ok()?;
            let percent = globals.repair_percent?;
            let step = globals.repair_step?;
            (rate > 0
                && interval > 0
                && (0..=1_000_000).contains(&percent.units())
                && (1..=i64::from(i32::MAX)).contains(&step))
            .then_some(RepairSpec {
                cost: 0,
                percent,
                step,
                interval,
            })
        })();
        Self {
            types: rules
                .buildings
                .iter()
                .filter_map(|t| {
                    let cost = t.cost?;
                    (0..=i64::from(i32::MAX)).contains(&cost).then(|| {
                        (
                            t.id.to_ascii_uppercase(),
                            (
                                cost,
                                t.repairable != Some(false) && t.click_repairable != Some(false),
                                t.unsellable != Some(true),
                            ),
                        )
                    })
                })
                .collect(),
            repair,
            refund: globals
                .refund_percent
                .filter(|d| (0..=1_000_000).contains(&d.units())),
            fixed: rules
                .buildings
                .iter()
                .filter_map(|t| {
                    let value = t.soylent?;
                    (1..=i64::from(i32::MAX))
                        .contains(&value)
                        .then(|| (t.id.to_ascii_uppercase(), value))
                })
                .collect(),
        }
    }

    /// What selling `kind` pays, as an amount and the share of it.
    fn sale(&self, kind: &str) -> Option<(i64, Decimal)> {
        let kind = kind.to_ascii_uppercase();
        let &(cost, _, allowed) = self.types.get(&kind)?;
        if !allowed {
            return None;
        }
        match self.fixed.get(&kind) {
            Some(&value) => Some((value, Decimal::ONE)),
            None => Some((cost, self.refund?)),
        }
    }
}

impl crate::session::Session {
    fn own_structure(&self, id: u32) -> Option<&str> {
        let building = self
            .sim
            .buildings()
            .iter()
            .find(|b| b.id == id && b.owner == OWNER_PLAYER && b.hp > 0)?;
        self.kinds
            .get(usize::from(building.kind))
            .map(String::as_str)
    }

    /// Toggle the wrench job on a live owned structure. Full health is a no-op.
    pub fn repair(&self, id: u32) -> Option<Command> {
        if self.sim.repairing(id) {
            return Some(Command::Repair { id, spec: None });
        }
        let kind = self.own_structure(id)?.to_ascii_uppercase();
        let &(cost, allowed, _) = self.services.types.get(&kind)?;
        let building = self.sim.buildings().iter().find(|b| b.id == id)?;
        if !allowed || building.hp >= building.max_hp {
            return None;
        }
        let mut spec = self.services.repair?;
        spec.cost = cost;
        Some(Command::Repair {
            id,
            spec: Some(spec),
        })
    }

    pub fn sell(&self, id: u32) -> Option<Command> {
        let (cost, percent) = self.services.sale(self.own_structure(id)?)?;
        Some(Command::Sell { id, cost, percent })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_formats::IniFile;

    #[test]
    fn map_flags_and_hostile_repair_globals_are_respected() {
        let mut ini = IniFile::parse("[General]\nRefundPercent=50%\nRepairPercent=15%\nRepairRate=.016\nRepairStep=8\n[BuildingTypes]\n0=A\n1=B\n2=C\n[A]\nCost=101\n[B]\nCost=900\nRepairable=no\n[C]\nCost=100\nClickRepairable=no\nUnsellable=yes");
        let rules = Rules::load(&ini, &IniFile::default());
        let services = Services::load(&rules);
        assert_eq!(services.types["A"], (101, true, true));
        assert_eq!(services.types["B"], (900, false, true));
        assert_eq!(services.types["C"], (100, false, false));
        assert_eq!(services.repair.unwrap().interval, 15);
        ini.merge_from(&IniFile::parse(
            "[General]\nRepairRate=-1\nRefundPercent=200%\n[A]\nClickRepairable=no\nUnsellable=yes",
        ));
        let services = Services::load(&Rules::load(&ini, &IniFile::default()));
        assert_eq!(services.types["A"], (101, false, false));
        assert!(services.repair.is_none());
        assert!(services.refund.is_none());
    }

    #[test]
    fn a_structure_with_its_own_refund_pays_that_instead_of_a_share() {
        let ini = IniFile::parse("[General]\nRefundPercent=50%\n[BuildingTypes]\n0=REFN\n1=POWR\n2=ZERO\n3=KEEP\n[REFN]\nCost=2000\nSoylent=300\n[POWR]\nCost=800\n[ZERO]\nCost=600\nSoylent=0\n[KEEP]\nCost=900\nSoylent=500\nUnsellable=yes");
        let services = Services::load(&Rules::load(&ini, &IniFile::default()));
        assert_eq!(services.sale("refn"), Some((300, Decimal::ONE)));
        assert_eq!(services.sale("POWR"), Some((800, Decimal::HALF)));
        assert_eq!(services.sale("ZERO"), Some((600, Decimal::HALF)));
        assert_eq!(services.sale("KEEP"), None);
    }
}
