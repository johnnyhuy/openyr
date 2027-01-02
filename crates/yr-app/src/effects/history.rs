//! Keep recent visual cues even when advancing a match without a sprite bank.
//! Rebuild clips from the current art without sending events back through the sim.
use super::{
    muzzle::Gun, muzzle_flash, window_flash, Effect, EffectScene, Foundation, InfantryDeath,
    MAX_EFFECTS,
};
use crate::{animation::UnitAnimations, session::Session, sinking::Wreck, visibility::Sight};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use yr_render::sprites::SpriteBank;
use yr_sim::{Building, Event, Fix, Sim};

mod aims;
pub(crate) use aims::Course;
pub(super) use aims::ARC_TICKS;
mod shells;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WithFlights<C> {
    cues: C,
    shells: Vec<(u32, super::TrailLaunch)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aims: Vec<aims::Record>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aim_altitudes: Vec<(u32, i32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    legs: Vec<aims::Record>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    arcs: Vec<aims::ArcRecord>,
}

const MAX_ALTITUDE: i32 = 10_000;

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

const HISTORY_TICKS: u64 = 120;
const INVALID: &str = "invalid saved effect history";

#[derive(Default)]
pub(crate) struct History {
    cues: VecDeque<Cue>,
    pub(super) shells: shells::Shells,
    aims: aims::Aims,
    // Reuse the allocation between steps. Only destroyed sites enter a save.
    previous: Vec<Site>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Site<K = u16> {
    pub(super) id: u32,
    pub(super) kind: K,
    pub(super) foundation: Foundation,
}

impl From<&Building> for Site {
    fn from(b: &Building) -> Self {
        Self {
            id: b.id,
            kind: b.kind,
            foundation: foundation(b),
        }
    }
}

impl Site {
    fn valid(self, sim: &Sim, seen: u64) -> bool {
        let f = self.foundation;
        let Some(x) = f.cell.0.checked_add(f.size.0.saturating_sub(1)) else {
            return false;
        };
        let Some(y) = f.cell.1.checked_add(f.size.1.saturating_sub(1)) else {
            return false;
        };
        seen != 0
            && f.area() > 0
            && (f.area() >= 64 || seen >> f.area() == 0)
            && building(sim, self.id).is_none()
            && sim
                .units()
                .binary_search_by_key(&self.id, |u| u.id)
                .is_err()
            && sim.terrain().is_none_or(|grid| {
                grid.local_index(f.cell.0, f.cell.1).is_some() && grid.local_index(x, y).is_some()
            })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cue {
    born: u64,
    x: Fix,
    y: Fix,
    source: Source,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Source {
    Window {
        building: u32,
        kind: u16,
        slot: u8,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        elite: bool,
    },
    Unit {
        kind: u16,
        facing: u8,
        #[serde(default, skip_serializing_if = "super::particles::level")]
        tilt: [i8; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        site: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<u8>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secondary: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follow_up: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        elite: bool,
        #[serde(default, skip_serializing_if = "is_zero_i32")]
        altitude: i32,
    },
    VehicleDestroyed {
        kind: u16,
    },
    ShipSunk {
        kind: u16,
        owner: u8,
        facing: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turret: Option<u8>,
    },
    BuildingDestroyed {
        site: Site,
        seen: u64,
    },
    InfantryDeath {
        kind: u16,
        owner: u8,
        facing: u8,
        weapon: u64,
    },
    Impact {
        target: u32,
        weapon: u64,
        damage: i64,
        #[serde(default, skip_serializing_if = "is_zero_i32")]
        altitude: i32,
    },
}

fn building(sim: &Sim, id: u32) -> Option<&Building> {
    let buildings = sim.buildings();
    Some(&buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?])
}

/// The muzzle, trail and untrailed body share one firing pose, including flight altitude.
fn firing_pose(sight: Sight<'_>, id: u32) -> Option<(u16, u8, (Fix, Fix), i32)> {
    let sim = sight.sim;
    let units = sim.units();
    let unit = units.binary_search_by_key(&id, |u| u.id);
    // A dog that leaps has left the map by the time its shot is seen.
    if let Some(u) = unit.ok().map(|i| &units[i]).or_else(|| sim.leaper(id)) {
        let altitude = sight.altitude(u);
        return Some((u.kind, u.weapon_facing(), (u.x, u.y), altitude));
    }
    let b = building(sim, id)?;
    Some((b.kind, sim.defence_facing(id)?, b.centre(), 0))
}

fn target_altitude(sight: Sight<'_>, previous: &UnitAnimations, target: u32) -> i32 {
    if target == 0 {
        return 0;
    }
    let units = sight.sim.units();
    if let Ok(i) = units.binary_search_by_key(&target, |u| u.id) {
        return sight.altitude(&units[i]);
    }
    previous.last_altitude(target)
}

fn foundation(b: &Building) -> Foundation {
    Foundation {
        cell: b.cell,
        size: b.size,
    }
}

pub(super) fn unit_tilt_at_tick(
    sim: &Sim,
    (previous, particles): (&UnitAnimations, &super::Particles),
    sources: &super::particles::Sources,
    shooter: u32,
    kind: u16,
    pos: (Fix, Fix),
    altitude: i32,
) -> [i8; 2] {
    let rock = particles.vehicle_tilt(shooter, sim.tick(), 0.);
    if sim.defence_facing(shooter).is_some() {
        return rock;
    }
    let cell = (pos.0.raw() as f32 / 256.0, pos.1.raw() as f32 / 256.0);
    let driving = previous.is_driving_step(shooter, pos);
    sources
        .unit_tilts(sim.terrain(), (kind, cell, altitude), driving, rock)
        .0
}

impl Cue {
    fn observe(
        sight: Sight<'_>,
        previous: (&UnitAnimations, &super::Particles),
        sources: &super::particles::Sources,
        sites: &[Site],
        air_crashes: &std::collections::BTreeMap<u32, (u16, Fix, Fix)>,
        event: &Event,
    ) -> Option<Self> {
        let sim = sight.sim;
        let (previous, particles) = previous;
        let site_before = |id| {
            sites
                .binary_search_by_key(&id, |s| s.id)
                .ok()
                .map(|i| sites[i])
        };
        let (x, y, source) = match *event {
            Event::GarrisonFired {
                building: id,
                kind,
                slot,
                elite,
                ..
            } => {
                let (x, y) = building(sim, id)
                    .map(Building::centre)
                    .or_else(|| site_before(id).map(|s| s.foundation.centre()))?;
                (
                    x,
                    y,
                    Source::Window {
                        building: id,
                        kind,
                        slot,
                        elite,
                    },
                )
            }
            Event::Fired {
                shooter,
                mode,
                secondary,
                follow_up,
                elite,
                ..
            } => {
                // A muzzle flash would show where a hidden boat lies. Its
                // torpedo is drawn from the projectile all the same.
                if sight.concealed(shooter) {
                    return None;
                }
                let (kind, facing, (x, y), altitude) = firing_pose(sight, shooter)?;
                (
                    x,
                    y,
                    Source::Unit {
                        kind,
                        facing,
                        tilt: unit_tilt_at_tick(
                            sim,
                            (previous, particles),
                            sources,
                            shooter,
                            kind,
                            (x, y),
                            altitude,
                        ),
                        site: sim.defence_facing(shooter).map(|_| shooter),
                        mode,
                        secondary,
                        follow_up,
                        elite,
                        altitude,
                    },
                )
            }
            Event::Died { id } => {
                if let Some(site) = site_before(id) {
                    let seen = site.foundation.visible_samples(sight);
                    let (x, y) = site.foundation.centre();
                    (x, y, Source::BuildingDestroyed { site, seen })
                } else if let Some(&(kind, x, y)) = air_crashes.get(&id) {
                    (x, y, Source::VehicleDestroyed { kind })
                } else {
                    let (kind, x, y) = previous.last_vehicle(id)?;
                    let source = match previous.last_bearing(id) {
                        Some((owner, facing, gun)) if sight.sinks(kind, x, y) => Source::ShipSunk {
                            kind,
                            owner,
                            facing,
                            turret: (gun != facing).then_some(gun),
                        },
                        _ => Source::VehicleDestroyed { kind },
                    };
                    (x, y, source)
                }
            }
            Event::FatalHit {
                target,
                kind,
                owner,
                facing,
                x,
                y,
                origin: Some(origin),
            } if previous.was_on_foot(target) => (
                x,
                y,
                Source::InfantryDeath {
                    kind,
                    owner,
                    facing,
                    weapon: origin.weapon?,
                },
            ),
            Event::Impact {
                target,
                x,
                y,
                origin: Some(origin),
                ..
            } if origin.damage > 0 => (
                x,
                y,
                Source::Impact {
                    target,
                    weapon: origin.weapon?,
                    damage: origin.damage,
                    altitude: target_altitude(sight, previous, target),
                },
            ),
            _ => return None,
        };
        Some(Self {
            born: sim.tick(),
            x,
            y,
            source,
        })
    }

    fn valid(&self, sim: &Sim, kinds: usize) -> bool {
        let valid_id = |id| id > 0 && id < sim.next_id_peek();
        self.born > 0
            && sim
                .tick()
                .checked_sub(self.born)
                .is_some_and(|age| age < HISTORY_TICKS)
            && u16::try_from(self.x.to_int_floor()).is_ok()
            && u16::try_from(self.y.to_int_floor()).is_ok()
            && match self.source {
                Source::Window {
                    building: id,
                    kind,
                    slot,
                    elite,
                } => {
                    valid_id(id)
                        && (!elite || sim.arms_elites())
                        && usize::from(kind) < kinds
                        && building(sim, id).is_none_or(|b| {
                            b.centre() == (self.x, self.y)
                                && sim
                                    .garrison_capacity(b)
                                    .is_some_and(|cap| usize::from(slot) < cap)
                        })
                }
                Source::Unit {
                    kind,
                    tilt,
                    site,
                    mode,
                    secondary,
                    follow_up,
                    elite,
                    altitude,
                    ..
                } => {
                    usize::from(kind) < kinds
                        && (0..=MAX_ALTITUDE).contains(&altitude)
                        && (!elite || sim.arms_elites())
                        && super::particles::valid_pose_tilt(tilt)
                        && site.is_none_or(|id| {
                            tilt == [0; 2]
                                && altitude == 0
                                && valid_id(id)
                                && (!secondary || sim.defence_uses_secondary(kind))
                                && !elite
                                && (!follow_up
                                    || sim.has_projectile_burst(kind, mode, false, elite))
                                && building(sim, id).is_none_or(|b| {
                                    b.kind == kind && b.centre() == (self.x, self.y)
                                })
                        })
                        && mode.is_none_or(|m| {
                            !secondary
                                && m < 64
                                && (!follow_up
                                    || sim.has_projectile_burst(kind, mode, false, elite))
                        })
                }
                Source::VehicleDestroyed { kind } | Source::InfantryDeath { kind, .. } => {
                    usize::from(kind) < kinds
                }
                Source::ShipSunk {
                    kind,
                    turret,
                    facing,
                    ..
                } => {
                    usize::from(kind) < kinds
                        && turret != Some(facing)
                        && crate::visibility::on_water(sim.terrain(), self.x, self.y)
                }
                Source::BuildingDestroyed { site, seen } => {
                    valid_id(site.id)
                        && usize::from(site.kind) < kinds
                        && site.valid(sim, seen)
                        && site.foundation.centre() == (self.x, self.y)
                }
                Source::Impact {
                    target,
                    damage,
                    altitude,
                    ..
                } => {
                    target < sim.next_id_peek()
                        && damage > 0
                        && (0..=MAX_ALTITUDE).contains(&altitude)
                }
            }
    }

    fn visible(&self, sight: Sight<'_>) -> bool {
        match self.source {
            Source::BuildingDestroyed { seen, .. } => seen != 0,
            Source::InfantryDeath {
                owner: yr_sim::OWNER_PLAYER,
                ..
            } => true,
            _ => sight.point(self.x, self.y),
        }
    }

    fn resolve(&self, session: &Session, bank: &mut SpriteBank) -> Option<Effect> {
        let sim = &session.sim;
        let kind_name = |kind| session.kinds.get(usize::from(kind)).map(String::as_str);
        let host = |id| {
            building(sim, id)
                .map(Site::from)
                .or_else(|| session.effect_history.lost_site(id))
        };
        let mut offset = (0., 0.);
        let (name, window, foundation) = match self.source {
            Source::BuildingDestroyed { .. }
            | Source::InfantryDeath { .. }
            | Source::ShipSunk { .. } => return None,
            Source::Window {
                building: id,
                kind,
                slot,
                elite,
            } => {
                let b = host(id)?;
                let site = kind_name(b.kind)?;
                let (name, offset) = window_flash(session, bank, site, (kind, elite), slot)?;
                (name, Some(offset), Some(b.foundation))
            }
            Source::Unit {
                kind,
                facing,
                tilt,
                site,
                mode,
                secondary,
                follow_up,
                elite,
                altitude,
            } => {
                let gun = Gun {
                    mode,
                    secondary,
                    elite,
                };
                offset = session
                    .particle_sources
                    .muzzles
                    .point(kind, facing, gun, follow_up, tilt)
                    .map_or((0., 0.), |(_, p)| p);
                offset.1 += super::altitude_offset_y(altitude);
                (
                    muzzle_flash(session, bank, kind, facing, gun)?,
                    None,
                    site.and_then(host).map(|s| s.foundation),
                )
            }
            Source::VehicleDestroyed { kind } => {
                (bank.destruction_effect(kind_name(kind)?)?, None, None)
            }
            Source::Impact {
                target,
                weapon,
                damage,
                altitude,
            } => {
                offset.1 += super::altitude_offset_y(altitude);
                (
                    bank.impact_effect(weapon, damage)?,
                    None,
                    (target != 0)
                        .then(|| host(target).map(|s| s.foundation))
                        .flatten(),
                )
            }
        };
        bank.effect_alive(&name, sim.tick().checked_sub(self.born)?)
            .then_some(Effect {
                shooter: None,
                impact_target: match self.source {
                    Source::Impact { target, .. } if target != 0 => Some(target),
                    _ => None,
                },
                offset,
                name,
                window,
                x: self.x,
                y: self.y,
                born: self.born,
                foundation,
            })
    }
}

impl History {
    pub(crate) fn remember(&mut self, sight: Sight<'_>) {
        self.aims.observe(sight);
        self.previous.clear();
        self.previous.extend(
            (sight.sim.buildings().iter())
                .filter(|b| !sight.hidden_building(b))
                .map(Site::from),
        );
    }

    fn lost_site(&self, id: u32) -> Option<Site> {
        self.cues.iter().rev().find_map(|cue| match cue.source {
            Source::BuildingDestroyed { site, .. } if site.id == id => Some(site),
            _ => None,
        })
    }

    pub(crate) fn update(
        &mut self,
        sight: Sight<'_>,
        previous: (&UnitAnimations, &super::Particles),
        kinds: usize,
        blast_kinds: &[bool],
        first_event: usize,
        sources: &super::particles::Sources,
    ) {
        let sim = sight.sim;
        self.aims.update(sight, &sim.events()[first_event..]);
        self.shells
            .update(sight, sources, previous, &sim.events()[first_event..]);
        while self
            .cues
            .front()
            .is_some_and(|cue| sim.tick().saturating_sub(cue.born) >= HISTORY_TICKS)
        {
            self.cues.pop_front();
        }
        let mut air_crashes = std::collections::BTreeMap::new();
        for event in &sim.events()[first_event..] {
            if let Event::AirCrashed { id, kind, x, y } = *event {
                air_crashes.insert(id, (kind, x, y));
            }
        }
        for event in &sim.events()[first_event..] {
            self.observe(
                sight,
                previous,
                sources,
                kinds,
                blast_kinds,
                &air_crashes,
                event,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn observe(
        &mut self,
        sight: Sight<'_>,
        previous: (&UnitAnimations, &super::Particles),
        sources: &super::particles::Sources,
        kinds: usize,
        blast_kinds: &[bool],
        air_crashes: &std::collections::BTreeMap<u32, (u16, Fix, Fix)>,
        event: &Event,
    ) {
        let Some(cue) = Cue::observe(sight, previous, sources, &self.previous, air_crashes, event)
        else {
            return;
        };
        // A building without an explosion list only needs its old footprint
        // while a window flash or impact still refers to it.
        if let Source::BuildingDestroyed { site, .. } = cue.source {
            let blast = blast_kinds
                .get(usize::from(site.kind))
                .copied()
                .unwrap_or(false);
            let referenced = |other: &Cue| match other.source {
                Source::Window { building: id, .. } | Source::Impact { target: id, .. } => {
                    id == site.id
                }
                _ => false,
            };
            if !blast && !self.cues.iter().any(referenced) {
                return;
            }
        }
        if cue.visible(sight) && cue.valid(sight.sim, kinds) {
            if self.cues.len() == MAX_EFFECTS {
                self.cues.pop_front();
            }
            self.cues.push_back(cue);
        }
    }

    fn recent(&self, tick: u64) -> impl Iterator<Item = &Cue> {
        self.cues.iter().filter(move |cue| {
            tick.checked_sub(cue.born)
                .is_some_and(|age| age < HISTORY_TICKS)
        })
    }

    /// The ships that have not gone under yet.
    pub(crate) fn wrecks(&self, tick: u64) -> impl Iterator<Item = Wreck> + '_ {
        self.recent(tick)
            .filter(move |cue| tick - cue.born < crate::sinking::TICKS)
            .filter_map(|cue| match cue.source {
                Source::ShipSunk {
                    kind,
                    owner,
                    facing,
                    turret,
                } => Some(Wreck {
                    kind,
                    owner,
                    facing,
                    turret,
                    x: cue.x,
                    y: cue.y,
                    born: cue.born,
                }),
                _ => None,
            })
    }

    // Older readers reject unknown cue variants even if the clip has ended.
    pub(crate) fn required_version(&self, tick: u64) -> u32 {
        self.recent(tick)
            .map(|cue| match cue.source {
                Source::BuildingDestroyed { .. } | Source::InfantryDeath { .. } => 14,
                Source::VehicleDestroyed { .. } | Source::ShipSunk { .. } => 13,
                _ => 9,
            })
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn encode(&self, sim: &Sim) -> Result<Vec<u8>, String> {
        let cues: Vec<_> = self.recent(sim.tick()).collect();
        let shells = self.shells.save(sim);
        let aims = self.aims.save();
        let aim_altitudes = self.aims.save_altitudes();
        if !shells.is_empty()
            || !aims.is_empty()
            || !aim_altitudes.is_empty()
            || !self.aims.arcs.is_empty()
        {
            return serde_json::to_vec(&WithFlights {
                cues,
                shells,
                aims,
                aim_altitudes,
                legs: self.aims.legs.clone(),
                arcs: self.aims.arcs.clone(),
            })
            .map_err(|e| e.to_string());
        }
        if cues.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::to_vec(&cues).map_err(|e| e.to_string())
    }

    pub(crate) fn decode(
        bytes: &[u8],
        sight: Sight<'_>,
        sources: &super::particles::Sources,
        kinds: usize,
    ) -> Result<Self, String> {
        let sim = sight.sim;
        if bytes.is_empty() {
            return Ok(Self::default());
        }
        let (cues, mut shells, aims) = if bytes.first() == Some(&b'{') {
            let saved: WithFlights<VecDeque<Cue>> =
                serde_json::from_slice(bytes).map_err(|_| INVALID)?;
            let shells =
                if saved.shells.is_empty() && (!saved.aims.is_empty() || !saved.arcs.is_empty()) {
                    shells::Shells::default()
                } else {
                    shells::Shells::restore(sim, kinds, saved.shells)?
                };
            let mut aims = aims::Aims::restore(sight, saved.aims, saved.legs)?;
            aims.restore_altitudes(saved.aim_altitudes)?;
            aims.restore_arcs(sight, saved.arcs)?;
            (saved.cues, shells, aims)
        } else {
            let cues: VecDeque<Cue> = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
            if cues.is_empty() {
                return Err(INVALID.into());
            }
            (cues, shells::Shells::default(), aims::Aims::default())
        };
        let mut last = 0;
        if cues.len() > MAX_EFFECTS {
            return Err(INVALID.into());
        }
        let mut lost = std::collections::BTreeSet::new();
        for cue in &cues {
            if let Source::BuildingDestroyed { site, .. } = cue.source {
                if !lost.insert(site.id) {
                    return Err(INVALID.into());
                }
            }
            if cue.born < last || !cue.valid(sim, kinds) {
                return Err(INVALID.into());
            }
            last = cue.born;
        }
        shells.retain_visible(sight, sources);
        Ok(Self {
            cues,
            shells,
            aims,
            previous: Vec::new(),
        })
    }
}

impl History {
    pub(super) fn fired_at(&self, tick: u64, point: (Fix, Fix)) -> bool {
        let first = self.cues.partition_point(|c| c.born < tick);
        self.cues
            .range(first..)
            .take_while(|c| c.born == tick)
            .any(|c| (c.x, c.y) == point && matches!(c.source, Source::Unit { .. }))
    }

    /// Only try recent poses from this gun. A shell has a saved path
    /// length but no line recording its previous position.
    pub(super) fn shell_starts(
        &self,
        tick: u64,
        launch: super::TrailLaunch,
    ) -> impl Iterator<Item = (u64, (Fix, Fix))> + '_ {
        let super::TrailLaunch {
            kind,
            facing,
            follow_up,
            tilt,
            ..
        } = launch;
        let gun = launch.gun();
        self.cues
            .iter()
            .rev()
            .take_while(move |cue| tick.saturating_sub(cue.born) < super::muzzle::LAUNCH_TICKS)
            .filter_map(move |cue| {
                let Source::Unit {
                    kind: k,
                    facing: f,
                    tilt: t,
                    mode: m,
                    secondary: s,
                    follow_up: b,
                    elite: e,
                    ..
                } = cue.source
                else {
                    return None;
                };
                let fired = Gun {
                    mode: m,
                    secondary: s,
                    elite: e,
                };
                ((kind, facing, gun, follow_up, tilt) == (k, f, fired, b, t))
                    .then_some((tick - cue.born, (cue.x, cue.y)))
            })
    }

    /// A later segment can cross the same cell. Match on the firing tick
    /// and weapon as well, and leave ambiguous launches at ground level.
    pub(super) fn trail_launch(
        &self,
        muzzles: &super::muzzle::Muzzles,
        trail: &super::Trail,
        grid: Option<&yr_sim::TerrainGrid>,
    ) -> Option<super::TrailLaunch> {
        let cues = &self.cues;
        let start = cues.partition_point(|cue| cue.born < trail.born);
        let mut matches = cues
            .range(start..)
            .take_while(|c| c.born == trail.born)
            .filter_map(|cue| {
                let Source::Unit {
                    kind,
                    facing,
                    tilt,
                    mode,
                    secondary,
                    follow_up,
                    elite,
                    altitude,
                    ..
                } = cue.source
                else {
                    return None;
                };
                if (cue.x, cue.y) != trail.from {
                    return None;
                }
                let launch = super::TrailLaunch {
                    kind,
                    facing,
                    mode,
                    secondary,
                    elite,
                    follow_up,
                    travelled: 0.,
                    height: 0,
                    tilt,
                };
                launch
                    .matches(muzzles, trail.source)
                    .then(|| launch.at_altitude(grid, trail.from, altitude))
            });
        let launch = matches.next()?;
        matches.next().is_none().then_some(launch)
    }
}

impl EffectScene {
    pub fn resume(session: &Session, bank: &mut SpriteBank) -> Self {
        let mut scene = Self::default();
        let now = session.sim.tick();
        let sight = session.sight();
        for cue in session
            .effect_history
            .recent(now)
            .filter(|c| c.visible(sight))
        {
            match cue.source {
                Source::BuildingDestroyed { site, seen } => {
                    let Some(kind) = session.kinds.get(usize::from(site.kind)) else {
                        continue;
                    };
                    let visible = seen & site.foundation.visible_samples(sight);
                    scene.building_blasts(
                        Site {
                            id: site.id,
                            kind: kind.as_str(),
                            foundation: site.foundation,
                        },
                        cue.born,
                        now,
                        visible,
                        bank,
                    );
                }
                Source::InfantryDeath {
                    kind,
                    owner,
                    facing,
                    weapon,
                } => {
                    let Some(kind) = session.kinds.get(usize::from(kind)) else {
                        continue;
                    };
                    let Some(sequence) = bank.infantry_death_sequence(kind, weapon) else {
                        continue;
                    };
                    if bank.infantry_death_alive(kind, sequence, now - cue.born) {
                        scene.deaths.push(InfantryDeath {
                            kind: kind.clone(),
                            owner,
                            facing,
                            sequence,
                            x: cue.x,
                            y: cue.y,
                            born: cue.born,
                        });
                    }
                }
                _ => {
                    if let Some(effect) = cue.resolve(session, bank) {
                        scene.push(bank, effect);
                    }
                }
            }
        }
        scene
    }
}

#[cfg(test)]
mod tests;
