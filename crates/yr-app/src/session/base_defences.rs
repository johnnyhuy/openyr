//! The defences each computer of a new match plans, from its side's list.
//! This runs after the setup fingerprint, so older saves keep their key.
use super::{install_computers, proc_alternate_kinds, Buildable, TeamSupply};
use crate::match_config::{MatchConfig, Side};
use std::collections::HashSet;
use yr_rules::Rules;
use yr_sim::{
    ai::{BasePlan, SkirmishAi},
    Factory, Sim,
};

/// A match has no difficulty yet, so a computer plays at the middle one.
const NORMAL: usize = 1;

/// Offer the listed defences that can fire here, and what they need, then
/// give each computer its plan.
pub(super) fn arm(
    sim: &mut Sim,
    controllers: &mut [SkirmishAi],
    catalogs: &[Vec<Buildable>],
    rules: &Rules,
    kinds: &[String],
    config: &MatchConfig,
) -> Result<(), String> {
    let lists = &rules.globals.base_defences;
    let proc_alternates = proc_alternate_kinds(rules, kinds);
    for (controller, catalog) in controllers.iter_mut().zip(catalogs) {
        let owner = controller.owner();
        let Some((_, player)) = config.participants().find(|(id, _)| *id == owner) else {
            continue;
        };
        let side = match player.country.side() {
            Side::Allied => &lists.allied,
            Side::Soviet => &lists.soviet,
            Side::Yuri => &lists.third,
        };
        let before: Vec<_> = controller.offered().collect();
        let useful = |id: &&String| {
            (kinds.iter().position(|kind| kind.eq_ignore_ascii_case(id)))
                .and_then(|kind| u16::try_from(kind).ok())
                .is_some_and(|kind| sim.defence_needs_crew(kind).is_some())
        };
        let mut supply = TeamSupply {
            controller,
            catalog,
            rules,
            kinds,
            proc_alternates: &proc_alternates,
            seen: HashSet::new(),
        };
        for id in side.buildings.iter().filter(useful) {
            supply.offer(id, 0);
        }
        let added: Vec<_> = (controller.offered())
            .filter(|offer| offer.0 == Factory::Building && !before.contains(offer))
            .map(|(_, kind)| kind)
            .collect();
        let plan = BasePlan::load(sim, controller, kinds, rules, side, NORMAL);
        controller.set_base_plan(plan.map(|plan| plan.unlock_with(added)));
    }
    install_computers(sim, controllers)
}

#[cfg(test)]
mod tests;
