//! A shell has no drawn segments to carry its firing point. Follow its
//! visible steps without adding a line or retaining every past position.
use super::{Sight, INVALID};
use crate::effects::{muzzle::distance, particles::Sources, TrailLaunch};
use std::collections::BTreeMap;
use yr_sim::{Event, Fix, Projectile, Sim};

// The cue list and these indices share a u16 byte budget.
pub(super) const MAX_SHELLS: usize = 128;
type Point = (Fix, Fix);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key(u32, u64, Point);

impl Key {
    fn body(p: &Projectile) -> Option<Self> {
        let shot = p.origin?;
        p.launch
            .is_none()
            .then_some(Self(shot.shooter, shot.weapon?, (p.x, p.y)))
    }
}

struct Shell {
    launch: TrailLaunch,
    // A live redraw can use the same last leg as a lined round. The
    // optional leg is transient and never changes the save format.
    leg: Option<(u64, Point)>,
}

impl Shell {
    fn advance(&mut self, from: Point, step: f32) {
        let TrailLaunch(_, _, _, _, _, travelled, _) = &mut self.launch;
        let age = self.leg.map_or_else(
            || (*travelled / step).round() as u64,
            |(age, _)| age.saturating_add(1),
        );
        self.leg = Some((age, from));
        *travelled += step;
    }
}

impl From<TrailLaunch> for Shell {
    fn from(launch: TrailLaunch) -> Self {
        Self { launch, leg: None }
    }
}

#[derive(Default)]
pub(in crate::effects) struct Shells(BTreeMap<Key, Shell>);

impl Shells {
    pub(in crate::effects) fn launch(&self, p: &Projectile) -> Option<TrailLaunch> {
        Some(self.0.get(&Key::body(p)?)?.launch)
    }

    pub(in crate::effects) fn leg(&self, p: &Projectile) -> Option<(u64, Point)> {
        self.0.get(&Key::body(p)?)?.leg
    }

    pub(super) fn retain_visible(&mut self, sight: Sight<'_>, sources: &Sources) {
        self.0.retain(|Key(_, source, (x, y)), shell| {
            sight.point(*x, *y)
                && !sources.trails.contains_key(source)
                && !sources.flights.contains_key(source)
                && shell.launch.matches(&sources.muzzles, *source)
        });
    }

    pub(super) fn update(&mut self, sight: Sight<'_>, sources: &Sources, events: &[Event]) {
        let sim = sight.sim;
        if sim.projectiles().is_empty() {
            self.0.clear();
            return;
        }
        let mut previous = std::mem::take(&mut self.0);
        for event in events {
            let Event::Fired {
                shooter,
                mode,
                secondary,
                follow_up,
                ..
            } = *event
            else {
                continue;
            };
            let Some((kind, facing, pos)) = super::firing_pose(sim, shooter) else {
                continue;
            };
            let Some(weapon) = sources.muzzles.source(kind, mode, secondary) else {
                continue;
            };
            if sources.trails.contains_key(&weapon) || sources.flights.contains_key(&weapon) {
                continue;
            }
            let key = Key(shooter, weapon, pos);
            let launch = TrailLaunch(kind, facing, mode, secondary, follow_up, 0., None)
                .at(sim.terrain(), pos);
            // A returning round and a new one may occupy the same point.
            if previous.insert(key, launch.into()).is_some() {
                previous.remove(&key);
            }
        }
        if previous.is_empty() {
            return;
        }
        let mut moved = BTreeMap::new();
        for event in events {
            let Event::ProjectileMoved {
                from,
                to,
                origin: Some(shot),
            } = *event
            else {
                continue;
            };
            let Some(source) = shot.weapon else { continue };
            let Some(mut shell) = previous.remove(&Key(shot.shooter, source, from)) else {
                continue;
            };
            if !sight.point(from.0, from.1) || !sight.point(to.0, to.1) {
                continue;
            }
            let step = distance(from, to);
            if step == 0. {
                continue;
            }
            shell.advance(from, step);
            moved
                .entry(Key(shot.shooter, source, to))
                .and_modify(|path| *path = None)
                .or_insert(Some(shell));
        }
        // Ignore hits and ambiguous continuations. An endpoint alone
        // cannot distinguish two coincident rounds from the same gun.
        for p in sim.projectiles() {
            let Some(key) = Key::body(p) else { continue };
            if let Some(Some(shell)) = moved.remove(&key) {
                if self.0.len() < MAX_SHELLS {
                    self.0.insert(key, shell);
                }
            } else {
                self.0.remove(&key);
            }
        }
    }

    // The simulation already saves the ordered list of surviving shots.
    // Store only the index and the information needed to project the body.
    pub(super) fn save(&self, sim: &Sim) -> Vec<(u32, TrailLaunch)> {
        if self.0.is_empty() {
            return Vec::new();
        }
        sim.projectiles()
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((u32::try_from(i).ok()?, self.launch(p)?)))
            .collect()
    }

    pub(super) fn restore(
        sim: &Sim,
        kinds: usize,
        saved: Vec<(u32, TrailLaunch)>,
    ) -> Result<Self, String> {
        if saved.is_empty() || saved.len() > MAX_SHELLS {
            return Err(INVALID.into());
        }
        let count = saved.len();
        let mut last = None;
        let mut out = Self::default();
        for (i, launch) in saved {
            let key = sim
                .projectiles()
                .get(i as usize)
                .and_then(Key::body)
                .ok_or(INVALID)?;
            let TrailLaunch(kind, _, mode, secondary, follow_up, travelled, _) = launch;
            if !launch.valid_height()
                || last.is_some_and(|j| i <= j)
                || usize::from(kind) >= kinds
                || mode.is_some_and(|m| m >= 64 || secondary)
                || (follow_up && !sim.has_projectile_burst(kind, mode, secondary))
                || !travelled.is_finite()
                || travelled <= 0.
                || travelled > sim.tick() as f32 * 24_000_000.
                || out.0.insert(key, launch.into()).is_some()
            {
                return Err(INVALID.into());
            }
            last = Some(i);
        }
        // Reject an index that would give the same launch to another body.
        if out.save(sim).len() != count {
            return Err(INVALID.into());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_sim::{Command, WeaponSpec};

    #[test]
    fn shell_display_age_stays_at_its_limit_after_another_step() {
        let launch = TrailLaunch(0, 64, None, false, false, 256., None);
        let (from, next) = ((Fix::ZERO, Fix::ZERO), (Fix::ONE, Fix::ZERO));
        let mut shell = Shell::from(launch);
        shell.advance(from, 256.);
        assert_eq!(shell.leg, Some((1, from)));
        shell.leg = Some((u64::MAX, from));
        shell.advance(next, 256.);
        assert_eq!(shell.leg, Some((u64::MAX, next)));
        assert_eq!(shell.launch.5, 768.);
    }

    #[test]
    fn saved_shells_require_distinct_live_rounds_and_bounded_launches() {
        let mut sim = Sim::new(42);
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
        let gun = WeaponSpec {
            source: Some(7),
            damage: 25,
            rof_ticks: 16,
            range: Fix::from_int(8),
            projectile_speed: Fix::ONE,
            verses: [yr_rules::Decimal::ONE; 11],
        };
        sim.step(&[
            spawn(1, Some(gun)),
            spawn(6, None),
            Command::Attack { id: 1, target: 2 },
        ]);
        assert_eq!(sim.projectiles().len(), 1);
        let good = TrailLaunch(0, 64, None, false, false, 256., None);
        let restored = Shells::restore(&sim, 1, vec![(0, good)]).unwrap();
        assert_eq!(restored.save(&sim).len(), 1);
        for bad in [
            vec![],
            vec![(1, good)],
            vec![(0, good); 2],
            vec![(0, good); MAX_SHELLS + 1],
            vec![(0, TrailLaunch(1, 64, None, false, false, 256., None))],
            vec![(0, TrailLaunch(0, 64, Some(64), false, false, 256., None))],
            vec![(0, TrailLaunch(0, 64, Some(1), true, false, 256., None))],
            vec![(0, TrailLaunch(0, 64, None, false, true, 256., None))],
            vec![(0, TrailLaunch(0, 64, None, false, false, 256., Some(65537)))],
            vec![(0, TrailLaunch(0, 64, None, false, false, f32::NAN, None))],
            vec![(0, TrailLaunch(0, 64, None, false, false, 0., None))],
            vec![(0, TrailLaunch(0, 64, None, false, false, f32::MAX, None))],
        ] {
            assert!(Shells::restore(&sim, 1, bad).is_err());
        }
    }
}
