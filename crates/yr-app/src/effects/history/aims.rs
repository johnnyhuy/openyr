//! Shots in view can outlive the scout that saw their destination. Keep
//! one last observation per target while a visible shot is still inbound.
use super::{Fix, Session, Sight, INVALID};
use yr_sim::Projectile;

type Point = (Fix, Fix);
pub(super) type Record = (u32, Point);
// Shared u16 byte budget with the effect cues and shell origins.
pub(super) const MAX_AIMS: usize = 64;

#[derive(Default)]
pub(super) struct Aims(Vec<Record>);

fn visible(sight: Sight<'_>, shot: &Projectile) -> bool {
    shot.origin.and_then(|o| o.weapon).is_some() && sight.point(shot.x, shot.y)
}

impl Session {
    pub(crate) fn flight_target(&self, id: u32) -> Option<Point> {
        self.sight()
            .target_position(id)
            .or_else(|| self.effect_history.aims.position(id))
    }
}

impl Aims {
    fn position(&self, id: u32) -> Option<Point> {
        let i = self.0.binary_search_by_key(&id, |v| v.0).ok()?;
        Some(self.0[i].1)
    }

    // Capture before commands move the target or remove a spotter. Sort by
    // target so a volley shares one observation and one record in the save.
    pub(super) fn observe(&mut self, sight: Sight<'_>) {
        if sight.sim.exploration_sight().is_none() {
            return;
        }
        for p in sight.sim.projectiles() {
            let id = p.target_id();
            if self.0.len() == MAX_AIMS {
                break;
            }
            if !visible(sight, p) {
                continue;
            }
            if let Err(i) = self.0.binary_search_by_key(&id, |v| v.0) {
                if let Some(point) = sight.target_position(id) {
                    self.0.insert(i, (id, point));
                }
            }
        }
    }

    // Visible targets need no history. For lost targets keep only those
    // still tracked by a shot in view. Reuse the buffer across ticks.
    pub(super) fn retain_hidden(&mut self, sight: Sight<'_>) {
        self.0.retain(|&(id, _)| {
            sight.target_position(id).is_none()
                && sight
                    .sim
                    .projectiles()
                    .iter()
                    .any(|p| p.target_id() == id && visible(sight, p))
        });
    }

    pub(super) fn save(&self) -> Vec<Record> {
        self.0.clone()
    }

    pub(super) fn restore(sight: Sight<'_>, saved: Vec<Record>) -> Result<Self, String> {
        if saved.len() > MAX_AIMS {
            return Err(INVALID.into());
        }
        let mut last = 0;
        for &(id, (x, y)) in &saved {
            let valid = |v: Fix| u16::try_from(v.to_int_floor()).is_ok();
            if id <= last
                || id >= sight.sim.next_id_peek()
                || !valid(x)
                || !valid(y)
                || !sight
                    .sim
                    .projectiles()
                    .iter()
                    .any(|p| p.target_id() == id && p.origin.and_then(|o| o.weapon).is_some())
            {
                return Err(INVALID.into());
            }
            last = id;
        }
        let mut out = Self(saved);
        out.retain_hidden(sight);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_sim::{Command, Sim, TerrainGrid, WeaponSpec, OWNER_ENEMY, OWNER_PLAYER};

    #[test]
    fn simultaneous_shots_share_a_bounded_validated_observation() {
        let mut sim = Sim::new(7);
        sim.set_terrain(TerrainGrid::new(0, 0, 20, 10));
        let gun = WeaponSpec {
            source: Some(7),
            damage: 25,
            rof_ticks: 16,
            range: Fix::from_int(10),
            projectile_speed: Fix::ONE,
            verses: [yr_rules::Decimal::ONE; 11],
        };
        let spawn = |x, weapon| Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ONE,
            loco: yr_sim::terrain::Loco::Track,
            speed: Fix::ZERO,
            hp: 100,
            armor: 0,
            weapon,
        };
        sim.step(&[
            spawn(1, Some(gun)),
            spawn(2, Some(gun)),
            spawn(9, None),
            spawn(10, None),
            Command::AssignOwner {
                id: 1,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 2,
                owner: OWNER_PLAYER,
            },
            Command::AssignOwner {
                id: 3,
                owner: OWNER_ENEMY,
            },
            Command::AssignOwner {
                id: 4,
                owner: OWNER_PLAYER,
            },
            Command::Attack { id: 1, target: 3 },
            Command::Attack { id: 2, target: 3 },
        ]);
        assert_eq!(sim.projectiles().len(), 2);
        sim.enable_exploration(vec![3]);
        let mut aims = Aims::default();
        let before = Sight::new(&sim, true);
        let good = (3, before.target_position(3).unwrap());
        aims.observe(before);
        sim.step(&[Command::Remove { id: 4 }]);
        let sight = Sight::new(&sim, true);
        assert!(sight.target_position(3).is_none());
        aims.retain_hidden(sight);
        assert_eq!(aims.save(), vec![good]);
        assert_eq!(
            Aims::restore(sight, aims.save()).unwrap().save(),
            vec![good]
        );
        for bad in [
            vec![good; MAX_AIMS + 1],
            vec![good, good],
            vec![(0, good.1)],
            vec![(1, good.1)],
            vec![(u32::MAX, good.1)],
            vec![(3, (Fix::from_raw(-1), Fix::ONE))],
            vec![(3, (Fix::ONE, Fix::from_raw(0x1000000)))],
        ] {
            assert!(Aims::restore(sight, bad).is_err());
        }
        sim.enable_exploration(vec![12]);
        assert!(Aims::restore(Sight::new(&sim, true), vec![good])
            .unwrap()
            .save()
            .is_empty());
    }
}
