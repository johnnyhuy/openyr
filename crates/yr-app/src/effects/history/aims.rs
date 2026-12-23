//! Shots in view can outlive the scout that saw their destination. Keep
//! one last observation per target while a visible shot is still inbound.
use super::{super::particles::valid_point, Fix, Session, Sight, INVALID};
use std::collections::BTreeMap;
use yr_sim::{Event, Projectile};

type Point = (Fix, Fix);
pub(super) type Record = (u32, Point);
// Shared u16 byte budget with the effect cues and shell origins.
pub(super) const MAX_AIMS: usize = 64;
pub(super) const MAX_LEGS: usize = 32;

#[derive(Default)]
pub(super) struct Aims {
    targets: Vec<Record>,
    // Index in the ordered projectile list and start of its last visible leg.
    pub(super) legs: Vec<Record>,
}

#[derive(Clone, Copy)]
pub(crate) struct Course {
    pub endpoint: Point,
    pub observed_step: Option<Point>,
}

fn passed(from: Point, to: Point, aim: Point) -> bool {
    // A step towards a fixed point can stop along either axis but cannot
    // cross it. Once it does, predicting towards the old point reverses it.
    let crossed = |start: Fix, end: Fix, goal: Fix| {
        (start < end && goal < end) || (end < start && end < goal)
    };
    from != to && (to == aim || crossed(from.0, to.0, aim.0) || crossed(from.1, to.1, aim.1))
}

fn visible(sight: Sight<'_>, shot: &Projectile) -> bool {
    shot.origin.and_then(|o| o.weapon).is_some() && sight.point(shot.x, shot.y)
}

impl Session {
    pub(crate) fn flight_course(&self, shot: &Projectile) -> Option<Course> {
        let id = shot.target_id();
        let sight = self.sight();
        if let Some(endpoint) = sight.target_position(id) {
            return Some(Course {
                endpoint,
                observed_step: None,
            });
        }
        let aims = &self.effect_history.aims;
        let endpoint = aims.position(id)?;
        let observed_step = aims.legs.iter().find_map(|&(i, from)| {
            let p = self.sim.projectiles().get(i as usize)?;
            (p.origin == shot.origin
                && p.target_id() == id
                && (p.x, p.y) == (shot.x, shot.y)
                && sight.point(from.0, from.1))
            .then(|| (shot.x - from.0, shot.y - from.1))
        });
        Some(Course {
            endpoint,
            observed_step,
        })
    }
}

impl Aims {
    fn position(&self, id: u32) -> Option<Point> {
        let i = self.targets.binary_search_by_key(&id, |v| v.0).ok()?;
        Some(self.targets[i].1)
    }

    // Capture before commands move the target or remove a spotter. Sort by
    // target so a volley shares one observation and one record in the save.
    pub(super) fn observe(&mut self, sight: Sight<'_>) {
        if sight.sim.exploration_sight().is_none() {
            return;
        }
        for p in sight.sim.projectiles() {
            let id = p.target_id();
            if self.targets.len() == MAX_AIMS {
                break;
            }
            if !visible(sight, p) {
                continue;
            }
            if let Err(i) = self.targets.binary_search_by_key(&id, |v| v.0) {
                if let Some(point) = sight.target_position(id) {
                    self.targets.insert(i, (id, point));
                }
            }
        }
    }

    // Visible targets need no history. For lost targets keep only those
    // still tracked by a shot in view. Reuse the buffer across ticks.
    fn retain_hidden(&mut self, sight: Sight<'_>) {
        self.targets.retain(|&(id, _)| {
            sight.target_position(id).is_none()
                && sight
                    .sim
                    .projectiles()
                    .iter()
                    .any(|p| p.target_id() == id && visible(sight, p))
        });
    }

    // Only an unambiguous, observed step can contradict a remembered aim.
    // A second release from the same launcher need not have passed it yet.
    pub(super) fn update(&mut self, sight: Sight<'_>, events: &[Event]) {
        self.retain_hidden(sight);
        self.legs.clear();
        if self.targets.is_empty() {
            return;
        }
        let mut arrivals = BTreeMap::new();
        for event in events {
            let Event::ProjectileMoved {
                from,
                to,
                origin: Some(origin),
            } = *event
            else {
                continue;
            };
            let Some(weapon) = origin.weapon else {
                continue;
            };
            arrivals
                .entry((origin.shooter, weapon, to))
                .and_modify(|leg| *leg = None)
                .or_insert(Some(from));
        }
        for (i, p) in sight.sim.projectiles().iter().enumerate() {
            let Some(aim) = self.position(p.target_id()) else {
                continue;
            };
            let Some(yr_sim::ShotOrigin {
                shooter,
                weapon: Some(weapon),
                ..
            }) = p.origin
            else {
                continue;
            };
            let to = (p.x, p.y);
            let Some(Some(from)) = arrivals.get(&(shooter, weapon, to)).copied() else {
                continue;
            };
            if passed(from, to, aim)
                && valid_point(from)
                && sight.point(from.0, from.1)
                && sight.point(to.0, to.1)
            {
                self.legs.push((i as u32, from));
                if self.legs.len() == MAX_LEGS {
                    break;
                }
            }
        }
    }

    pub(super) fn save(&self) -> Vec<Record> {
        self.targets.clone()
    }

    pub(super) fn restore(
        sight: Sight<'_>,
        saved: Vec<Record>,
        legs: Vec<Record>,
    ) -> Result<Self, String> {
        if saved.len() > MAX_AIMS || legs.len() > MAX_LEGS {
            return Err(INVALID.into());
        }
        let mut last = 0;
        for &(id, (x, y)) in &saved {
            if id <= last
                || id >= sight.sim.next_id_peek()
                || !valid_point((x, y))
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
        let mut out = Self {
            targets: saved,
            legs: Vec::new(),
        };
        let mut previous = None;
        for (i, from) in legs {
            let p = sight.sim.projectiles().get(i as usize).ok_or(INVALID)?;
            let aim = out.position(p.target_id()).ok_or(INVALID)?;
            if previous.is_some_and(|last| last >= i)
                || p.origin.and_then(|o| o.weapon).is_none()
                || !valid_point(from)
                || !passed(from, (p.x, p.y), aim)
            {
                return Err(INVALID.into());
            }
            previous = Some(i);
            if visible(sight, p)
                && sight.point(from.0, from.1)
                && sight.target_position(p.target_id()).is_none()
            {
                out.legs.push((i, from));
            }
        }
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
            Aims::restore(sight, aims.save(), vec![]).unwrap().save(),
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
            assert!(Aims::restore(sight, bad, vec![]).is_err());
        }
        // Same destination, but only the leading shot has passed the last
        // observed position. The other one must keep its own bearing.
        let rounds = sim.projectiles();
        let old = (3, (rounds[0].x + Fix::from_raw(64), rounds[0].y));
        let mut observations = Aims::restore(sight, vec![old], vec![]).unwrap();
        let legs: Vec<_> = rounds
            .iter()
            .map(|p| Event::ProjectileMoved {
                from: (p.x - Fix::ONE, p.y),
                to: (p.x, p.y),
                origin: p.origin,
            })
            .collect();
        observations.update(sight, &legs);
        let from = (rounds[1].x - Fix::ONE, rounds[1].y);
        let saved = vec![(1, from)];
        assert_eq!(observations.legs, saved);
        let restored = Aims::restore(sight, vec![old], saved.clone()).unwrap();
        assert_eq!(restored.legs, saved);
        for bad in [
            vec![(1, from); MAX_LEGS + 1],
            vec![(1, from); 2],
            vec![(0, from)],
            vec![(2, from)],
            vec![(1, (Fix::from_raw(-1), from.1))],
            vec![(1, (rounds[1].x, rounds[1].y))],
        ] {
            assert!(Aims::restore(sight, vec![old], bad).is_err());
        }
        let mut ambiguous = legs.clone();
        ambiguous.push(legs[1]);
        observations.update(sight, &ambiguous);
        assert!(observations.legs.is_empty());
        sim.enable_exploration(vec![12]);
        assert!(Aims::restore(Sight::new(&sim, true), vec![good], vec![])
            .unwrap()
            .save()
            .is_empty());
    }
}
