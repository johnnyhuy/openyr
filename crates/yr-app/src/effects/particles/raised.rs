//! Line segments follow the visible missile at both ends of a simulation step.
//! Retain the offsets after the missile turns, lands or leaves sight.
use super::{Point, Sources, Trail};
use crate::session::Session;
use std::collections::BTreeMap;

type Offset = (f32, f32);

#[derive(Clone, Copy)]
struct Sample {
    offset: Offset,
    launch: yr_sim::Launch,
}

#[derive(Default)]
pub(crate) struct MissilePoints(BTreeMap<(u64, u32, Point), Option<Sample>>);

impl Session {
    pub(crate) fn missile_points(&self) -> MissilePoints {
        let mut points = MissilePoints::default();
        let sources = &self.particle_sources;
        if !sources.raised_lines {
            return points;
        }
        for p in self.sim.projectiles() {
            let Some(origin) = p.origin else { continue };
            let Some(source) = origin.weapon else {
                continue;
            };
            let Some(launch) = p.launch.filter(|l| l.remaining == 0) else {
                continue;
            };
            if !sources.trails.contains_key(&source) {
                continue;
            }
            let Some(shot) = self.projectile_sample(p, None) else {
                continue;
            };
            points
                .0
                .entry((source, origin.shooter, shot.position))
                .and_modify(|v| {
                    // Never borrow the height of a different round at a crossing.
                    if v.is_some_and(|prev| prev.offset != shot.offset) {
                        *v = None;
                    }
                })
                .or_insert(Some(Sample {
                    offset: shot.offset,
                    launch,
                }));
        }
        points
    }
}

impl Trail {
    pub(in crate::effects) fn raised(&self) -> bool {
        self.offsets != [(0., 0.); 2]
    }

    // The two extra pairs fit in the space of one more ordinary segment.
    pub(super) fn slots(&self) -> usize {
        1 + usize::from(self.raised())
    }

    pub(super) fn place_missile_line(
        &mut self,
        sources: &Sources,
        grid: Option<&yr_sim::TerrainGrid>,
        before: &MissilePoints,
        after: &MissilePoints,
    ) -> bool {
        let Some(shooter) = self.shooter else {
            return false;
        };
        let from = before.0.get(&(self.source, shooter, self.from));
        let to = after.0.get(&(self.source, shooter, self.to));
        match (from, to) {
            (Some(Some(start)), Some(Some(end))) => self.offsets = [start.offset, end.offset],
            // With no launch delay the first horizontal step can happen on
            // the firing tick. The second missile has its own firing point.
            (None, Some(Some(end))) if end.launch.start == self.from => {
                let launch_cell = (
                    end.launch.start.0.raw() as f32 / 256.0,
                    end.launch.start.1.raw() as f32 / 256.0,
                );
                let (tilt, _) =
                    sources.unit_tilts(grid, (end.launch.kind, launch_cell, 0), false, [0; 2]);
                let start = sources.flights[&self.source].departure(
                    &sources.muzzles,
                    end.launch,
                    self.source,
                    tilt,
                );
                self.offsets = [start, end.offset];
            }
            // The missile no longer exists at contact.
            (Some(Some(start)), None) => self.offsets[0] = start.offset,
            // No flight profile in an older match.
            (None, None) => {}
            _ => return false,
        }
        true
    }
}

pub(super) fn valid(points: [Offset; 2]) -> bool {
    // Launch offsets and altitude are bounded by the rules reader. Include
    // the full terrain elevation range in the vertical displacement.
    points
        .into_iter()
        .all(|(x, y)| x.abs() <= 2048. && y.abs() <= 6144.)
}
