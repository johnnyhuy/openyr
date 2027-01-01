//! `ReselectIfLimboed=yes`: a selected dog or drone leaves the map to leap,
//! and is the player's pick again once it is back.
use crate::session::Session;
use std::collections::BTreeSet;
use yr_sim::OWNER_PLAYER;

#[derive(Default, Debug)]
pub struct Limboed {
    /// Selected when they left the map.
    waiting: BTreeSet<u32>,
    /// The selection as it was last left, to notice the player changing it.
    left: BTreeSet<u32>,
}

impl Limboed {
    /// Drop from `selected` what `keep` refuses, as every tick does, and put
    /// back what has returned. A new choice by the player forgets the rest.
    pub fn prune(
        &mut self,
        session: &Session,
        selected: &mut BTreeSet<u32>,
        keep: impl Fn(u32) -> bool,
    ) {
        if *selected != self.left {
            self.waiting.clear();
        }
        let sim = &session.sim;
        let leapt = (sim.parasite_units())
            .filter(|u| selected.contains(&u.id) && session.reselected.contains(&u.kind));
        self.waiting.extend(leapt.map(|u| u.id));
        selected.retain(|&id| keep(id));
        self.waiting.retain(|&id| {
            if sim.parasite_units().any(|u| u.id == id) {
                return true;
            }
            let back = (sim.units().iter()).any(|u| u.id == id && u.owner == OWNER_PLAYER);
            if back && keep(id) {
                selected.insert(id);
            }
            false
        });
        self.left.clone_from(selected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::save_tests::drone_and_tank;
    use yr_sim::{Command, OWNER_ENEMY};

    fn prune(limbo: &mut Limboed, session: &Session, selected: &mut BTreeSet<u32>) {
        let units = session.sim.units();
        limbo.prune(session, selected, |id| units.iter().any(|u| u.id == id));
    }

    /// The drone is selected and inside the tank, which is then destroyed.
    fn leap_and_return(meanwhile: impl Fn(&mut BTreeSet<u32>)) -> BTreeSet<u32> {
        let mut session = drone_and_tank(OWNER_PLAYER, OWNER_ENEMY);
        session.reselected.insert(0);
        let mut limbo = Limboed::default();
        let mut selected = BTreeSet::from([1]);
        prune(&mut limbo, &session, &mut selected);
        for _ in 0..10 {
            session.step(&[]);
            prune(&mut limbo, &session, &mut selected);
        }
        assert_eq!(session.sim.parasite_in(2), Some(1));
        assert!(selected.is_empty(), "nothing on the map to select");
        meanwhile(&mut selected);
        prune(&mut limbo, &session, &mut selected);
        session.step(&[Command::Destroy { id: 2 }]);
        prune(&mut limbo, &session, &mut selected);
        selected
    }

    #[test]
    fn a_selected_drone_is_selected_again_when_it_comes_out() {
        assert_eq!(leap_and_return(|_| {}), BTreeSet::from([1]));
    }

    #[test]
    fn a_new_choice_by_the_player_is_left_alone() {
        let chosen = leap_and_return(|selected| {
            selected.insert(2);
        });
        assert_eq!(chosen, BTreeSet::new());
    }
}
