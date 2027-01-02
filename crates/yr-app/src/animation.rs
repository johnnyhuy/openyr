//! Presentation clocks sampled from simulation state. Drawing a frame
//! never advances a clock or changes the simulation.

use std::collections::BTreeMap;
use yr_render::sprites::{InfantryAnimation, RepairAnimation};
use yr_sim::{Building, Fix, Projectile, Sim};

pub(crate) mod construction;
pub(crate) mod history;
pub(crate) mod power;
pub(crate) mod repair;
pub(crate) mod wind_up;

pub(crate) const BUILDING_START_RECORD: usize = 4 + 8;
pub(crate) type BuildingStarts = BTreeMap<u32, u64>;

fn read_building_starts(
    sim: &Sim,
    data: &[u8],
    cancelled: Option<&dyn Fn() -> bool>,
    invalid: &str,
    active: impl Fn(u32, u64) -> bool,
) -> Result<BuildingStarts, String> {
    let (rows, tail) = data.as_chunks::<BUILDING_START_RECORD>();
    if !tail.is_empty() || rows.len() > sim.buildings().len() {
        return Err(invalid.into());
    }
    let mut started = BuildingStarts::new();
    let mut last = 0;
    for (i, row) in rows.iter().enumerate() {
        if i.is_multiple_of(256) && cancelled.is_some_and(|f| f()) {
            return Err("Loading cancelled".into());
        }
        let id = u32::from_le_bytes(row[..4].try_into().unwrap());
        let tick = u64::from_le_bytes(row[4..].try_into().unwrap());
        if id <= last || !active(id, tick) {
            return Err(invalid.into());
        }
        started.insert(id, tick);
        last = id;
    }
    Ok(started)
}

// Simulation and save validation keep live buildings in ascending ID order.
fn live_building_clip<'a, T>(
    clips: &'a [Option<T>],
    sim: &'a Sim,
    id: u32,
    start: u64,
) -> Option<(&'a T, &'a Building, u64)> {
    let buildings = sim.buildings();
    let building = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
    let clip = clips.get(usize::from(building.kind))?.as_ref()?;
    Some((clip, building, sim.tick().checked_sub(start)?))
}

/// The occupied body can still use the neutral colour on the map and radar.
pub fn garrison_owner(sim: &Sim, building: &yr_sim::Building) -> Option<u8> {
    (!sim.occupants(building.id).is_empty()).then(|| sim.building_controller(building))
}

fn production_clock(sim: &Sim, building: &yr_sim::Building) -> Option<u64> {
    // A yard moves only when a placement succeeds. Queue progress
    // remains a sidebar concern even if both pages have work.
    if building.role == yr_sim::Role::ConstructionYard {
        return None;
    }
    let order = sim
        .production_of(building.owner)
        .iter()
        .find(|o| o.factory.role() == building.role)
        .filter(|o| !o.done())?;
    Some(order.progress.max(0) as u64 / 256)
}

/// Use the same host as the production queue, including player choices.
/// Use BuildingAnimations::for_session for placement and buildup clocks.
pub fn building_animation(
    sim: &Sim,
    building: &yr_sim::Building,
) -> yr_render::sprites::BuildingAnimation {
    let production = (|| {
        let host = sim.production_host(building.owner, building.role)?;
        if host.id != building.id {
            return None;
        }
        production_clock(sim, building)
    })();
    let (produced, drained) = sim.power_of(building.owner);
    yr_render::sprites::BuildingAnimation {
        cell: Some(building.cell),
        elapsed: sim.tick(),
        powered_elapsed: None,
        construction: None,
        garrison_owner: garrison_owner(sim, building),
        production,
        unloading: sim.refinery_unloading(building.id).map(u64::from),
        wind_up: sim.defence_wind_up_elapsed(building.id).map(u64::from),
        bunker_walls: sim
            .bunker_occupant(building.id)
            .map(|_| yr_render::sprites::BunkerWalls::Up(u64::MAX)),
        red_health: sim.red_health(building),
        damaged: i128::from(building.hp) * 2 <= i128::from(building.max_hp),
        powered: produced >= drained,
        shielded: sim.building_shield_ticks(building.id) > 0 && sim.curtain_ticks(building.id) == 0,
        turret_facing: sim.defence_facing(building.id).unwrap_or(0),
        repair: sim.repair_time(building.id).map(RepairAnimation::Working),
    }
}

/// Shared presentation inputs sampled once for one redraw. Rebuild even when
/// the tick is unchanged so editor/test mutations cannot leave stale state.
pub struct BuildingAnimations<'a> {
    sim: &'a Sim,
    session: Option<&'a crate::session::Session>,
    owners: BTreeMap<u8, BuildingOwner>,
    unloading: BTreeMap<u32, u64>,
}

#[derive(Default)]
struct BuildingOwner {
    power: (i64, i64),
    hosts: Vec<(yr_sim::Role, u32, Option<u64>)>,
}

impl<'a> BuildingAnimations<'a> {
    pub fn new(sim: &'a Sim) -> Self {
        let mut owners: BTreeMap<u8, BuildingOwner> = BTreeMap::new();
        let mut unloading = BTreeMap::new();
        for b in sim.buildings() {
            let owner = owners.entry(b.owner).or_insert_with(|| BuildingOwner {
                power: sim.power_of(b.owner),
                ..Default::default()
            });
            if b.role == yr_sim::Role::Refinery {
                if let Some(elapsed) = sim.refinery_unloading(b.id) {
                    unloading.insert(b.id, u64::from(elapsed));
                }
            }
            // Role has six variants, so this search stays bounded as bases grow.
            if !owner.hosts.iter().any(|h| h.0 == b.role) {
                let host = if b.factory().is_some() {
                    sim.production_host(b.owner, b.role).unwrap_or(b)
                } else {
                    b
                };
                let production = production_clock(sim, host);
                owner.hosts.push((host.role, host.id, production));
            }
        }
        Self {
            sim,
            owners,
            unloading,
            session: None,
        }
    }

    pub fn for_session(session: &'a crate::session::Session) -> Self {
        Self {
            session: Some(session),
            ..Self::new(&session.sim)
        }
    }

    pub fn get(&self, b: &yr_sim::Building) -> yr_render::sprites::BuildingAnimation {
        let owner = self.owners.get(&b.owner);
        let host = owner.and_then(|o| o.hosts.iter().find(|h| h.0 == b.role && h.1 == b.id));
        yr_render::sprites::BuildingAnimation {
            cell: Some(b.cell),
            elapsed: self.sim.tick(),
            powered_elapsed: self.session.and_then(|s| s.powered_loops.get(b.id)),
            construction: self.session.and_then(|s| s.construction_frame(b)),
            garrison_owner: garrison_owner(self.sim, b),
            production: if b.role == yr_sim::Role::ConstructionYard {
                self.session
                    .and_then(|s| s.construction.placement_age(b, self.sim.tick()))
            } else {
                host.and_then(|h| h.2)
            },
            unloading: self.unloading.get(&b.id).copied(),
            wind_up: self.session.map_or_else(
                || self.sim.defence_wind_up_elapsed(b.id).map(u64::from),
                |s| s.wind_ups.age(b, self.sim),
            ),
            bunker_walls: self.session.map_or_else(
                || {
                    self.sim
                        .bunker_occupant(b.id)
                        .map(|_| yr_render::sprites::BunkerWalls::Up(u64::MAX))
                },
                |s| s.bunker_walls_state(b),
            ),
            red_health: self.sim.red_health(b),
            damaged: i128::from(b.hp) * 2 <= i128::from(b.max_hp),
            powered: owner.is_none_or(|o| o.power.0 >= o.power.1),
            shielded: self.sim.building_shield_ticks(b.id) > 0 && self.sim.curtain_ticks(b.id) == 0,
            turret_facing: {
                let aim = self.sim.defence_facing(b.id).unwrap_or(0);
                self.session
                    .map_or(aim, |s| s.animations.gun_pose(b.id, aim))
            },
            repair: self.session.map_or_else(
                || self.sim.repair_time(b.id).map(RepairAnimation::Working),
                |s| s.repairs.state(b.id, self.sim),
            ),
        }
    }
}

fn blend_heading(from: u8, to: u8, phase: f32) -> u8 {
    // Match Unit::turn_towards. A clockwise half turn needs positive 128.
    let clockwise = i16::from(to.wrapping_sub(from));
    let arc = if clockwise > 128 {
        clockwise - 256
    } else {
        clockwise
    };
    let step = (f32::from(arc) * phase).round() as i16;
    (i16::from(from) + step) as u8
}

/// A gun that turns is drawn at 64 headings, so that a crowd of them finds
/// most of its pictures again. At rest it is drawn at its exact heading.
fn sweep_heading(from: u8, to: u8, phase: f32) -> u8 {
    if from == to {
        return to;
    }
    blend_heading(from, to, phase).wrapping_add(2) & !3
}

struct Observation {
    stance: Option<yr_sim::InfantryPhase>,
    vehicle: Option<u16>,
    owner: u8,
    on_foot: bool,
    prior: [(Fix, Fix); 2],
    from: ((Fix, Fix), u8),
    weapon_from: u8,
    weapon_facing: u8,
    facing: u8,
    visible: bool,
    position: (Fix, Fix),
    altitude: i32,
    shots: u32,
    moving: bool,
    driving: bool,
    changed_at: u64,
    fired_at: Option<u64>,
    seen_at: u64,
}

/// The gun of a structure that turns towards its targets.
struct GunView {
    from: u8,
    facing: u8,
    visible: bool,
    seen_at: u64,
}

#[derive(Default)]
pub struct UnitAnimations {
    units: BTreeMap<u32, Observation>,
    guns: BTreeMap<u32, GunView>,
    phase: Option<f32>,
    interval_start: f32,
    has_motion: bool,
    tick: Option<u64>,
    /// When the player's soldiers began to cheer.
    cheered: Option<u64>,
}

/// A display sample. The short line up to the body never enters saved history.
pub struct ProjectileFrame {
    /// Degrees above the horizontal. Only voxel missiles use this.
    pub pitch: i8,
    /// Move the anchor from the launch origin to the model nose.
    pub nose_fraction: f32,
    pub offset: (f32, f32),
    pub source: u64,
    pub position: (Fix, Fix),
    pub motion: Option<(i32, i32)>,
    pub tip: Option<crate::effects::Trail>,
    pub(crate) course: Option<crate::effects::history::Course>,
}

impl crate::session::Session {
    /// Both an incoming shot and its impact can move on an otherwise still map.
    pub fn present_motion(&mut self, fraction: f32) -> bool {
        if !self.animations.has_motion {
            let sight = self.sight();
            self.animations.has_motion =
                self.particles.is_rocking()
                    || self.sim.projectiles().iter().any(|p| {
                        p.origin.is_some_and(|o| o.weapon.is_some()) && sight.point(p.x, p.y)
                    });
        }
        self.animations.present(fraction)
    }

    /// Use the same clamped homing step as the heading. A turn on the next
    /// tick replaces this estimate. Only the simulation can deliver a hit.
    pub fn projectile_frame(&self, p: &Projectile) -> Option<ProjectileFrame> {
        let mut shot = self.projectile_sample(p, self.animations.phase)?;
        if p.launch.is_some() {
            if let Some(tip) = &mut shot.tip {
                tip.offsets = [self.projectile_sample(p, None)?.offset, shot.offset];
            }
        }
        Some(shot)
    }

    pub(crate) fn projectile_sample(
        &self,
        p: &Projectile,
        phase: Option<f32>,
    ) -> Option<ProjectileFrame> {
        let origin = p.origin?;
        let source = origin.weapon?;
        let sight = self.sight();
        if !sight.point(p.x, p.y) {
            return None;
        }
        // A passed aim still gives a range estimate for the height and
        // firing offset. Only the observed leg may supply its direction.
        let course = self.flight_course(p);
        let motion = course.map(|c| {
            c.observed_step
                .unwrap_or_else(|| self.sim.projectile_motion_towards(p, c.endpoint))
        });
        let from = (p.x, p.y);
        let mut position = from;
        if let (Some(phase), Some((dx, dy))) = (phase, motion) {
            let travel =
                |d: Fix| Fix::from_raw((f64::from(d.raw()) * f64::from(phase)).round() as i32);
            let to = (p.x + travel(dx), p.y + travel(dy));
            if sight.point(to.0, to.1) && sight.point(p.x + dx, p.y + dy) {
                position = to;
            }
        }
        let tip = self.particle_sources.trail(
            source,
            Some(origin.shooter),
            from,
            position,
            self.sim.tick(),
        );
        let mut shot = ProjectileFrame {
            course,
            pitch: 0,
            nose_fraction: 0.,
            offset: (0., 0.),
            source,
            position,
            motion: motion.map(|(x, y)| (x.raw(), y.raw())),
            tip,
        };
        if let Some(launch) = p.launch {
            self.place_missile(launch, phase.unwrap_or(0.), &mut shot)?;
        } else {
            self.place_shell(p, &mut shot);
        }
        Some(shot)
    }

    /// Lean of the body and of the shadow in map axes, in 1/256 radians.
    pub fn vehicle_tilts(&self, u: &yr_sim::Unit) -> ([i8; 2], [i8; 2]) {
        let phase = self.animations.phase.unwrap_or(0.);
        let altitude = if u.is_falling() {
            u.altitude().max(1)
        } else {
            u.altitude()
        };
        self.particle_sources.unit_tilts(
            self.sim.terrain(),
            (u.kind, self.animations.pose(u).0, altitude),
            self.animations.is_driving(u.id),
            self.particles.vehicle_tilt(u.id, self.sim.tick(), phase),
        )
    }

    pub fn vehicle_tilt(&self, id: u32) -> [i8; 2] {
        let units = self.sim.units();
        if let Ok(index) = units.binary_search_by_key(&id, |u| u.id) {
            return self.vehicle_tilts(&units[index]).0;
        }
        self.particles
            .vehicle_tilt(id, self.sim.tick(), self.animations.phase.unwrap_or(0.))
    }

    /// Lean of a body on this tick, also of one that fired and died on it.
    pub(crate) fn vehicle_tilt_at(
        &self,
        id: u32,
        kind: u16,
        pos: (Fix, Fix),
        altitude: i32,
    ) -> [i8; 2] {
        let cell = (pos.0.raw() as f32 / 256.0, pos.1.raw() as f32 / 256.0);
        self.particle_sources
            .unit_tilts(
                self.sim.terrain(),
                (kind, cell, altitude),
                self.animations.is_driving(id),
                self.particles.vehicle_tilt(id, self.sim.tick(), 0.),
            )
            .0
    }
}

impl UnitAnimations {
    /// Sample once per tick, including once before the first step to
    /// establish starting positions. Dead units release their clocks.
    pub fn update(&mut self, sim: &Sim) {
        self.update_with_sight(crate::visibility::Sight::new(sim, true));
    }

    pub(crate) fn phase(&self) -> f32 {
        self.phase.unwrap_or(0.0)
    }

    pub fn update_with_sight(&mut self, sight: crate::visibility::Sight<'_>) {
        let sim = sight.sim;
        let tick = sim.tick();
        if self.tick == Some(tick) {
            return;
        }
        let consecutive = self.tick.is_some_and(|t| t.checked_add(1) == Some(tick));
        self.tick = Some(tick);
        self.cheered = sim.cheered();
        self.phase = None;
        self.interval_start = 0.;
        self.has_motion = false;
        for u in sim.units() {
            let position = (u.x, u.y);
            let visible = sight.unit(u);
            let previous = self.units.entry(u.id).or_insert(Observation {
                on_foot: u.loco == yr_sim::terrain::Loco::Foot,
                vehicle: matches!(
                    u.loco,
                    yr_sim::terrain::Loco::Track
                        | yr_sim::terrain::Loco::Ship
                        | yr_sim::terrain::Loco::Fly
                        | yr_sim::terrain::Loco::Hover
                )
                .then_some(u.kind),
                owner: u.owner,
                prior: [position; 2],
                from: (position, u.facing),
                weapon_from: u.weapon_facing(),
                weapon_facing: u.weapon_facing(),
                facing: u.facing,
                visible,
                position,
                altitude: sight.altitude(u),
                shots: u.shots,
                stance: u.infantry_phase(),
                moving: false,
                driving: false,
                changed_at: tick,
                fired_at: None,
                seen_at: tick,
            });
            // Never draw a trail from a hidden cell or across a discontinuity.
            let continuous = consecutive
                && visible
                && previous.visible
                && previous.position.0.raw().abs_diff(u.x.raw()) <= 512
                && previous.position.1.raw().abs_diff(u.y.raw()) <= 512;
            previous.prior = if continuous {
                [previous.prior[1], previous.from.0]
            } else {
                [position; 2]
            };
            previous.from = if continuous {
                (previous.position, previous.facing)
            } else {
                (position, u.facing)
            };
            // A fixed gun uses the body heading. On release it must already
            // face the shot, even when the position is still interpolating.
            let fired = previous.shots != u.shots;
            if fired && !sim.has_turret(u) {
                previous.from.1 = u.facing;
            }
            self.has_motion |= previous.from != (position, u.facing);
            // At release the barrel must already meet the flash. During
            // tracking and recentering it can turn between displayed ticks.
            previous.weapon_from = if continuous && !fired {
                previous.weapon_facing
            } else {
                u.weapon_facing()
            };
            previous.weapon_facing = u.weapon_facing();
            self.has_motion |= previous.weapon_from != previous.weapon_facing;
            previous.facing = u.facing;
            previous.owner = u.owner;
            previous.visible = visible;
            previous.seen_at = tick;
            let moving = position != previous.position;
            previous.driving = continuous && moving;
            if moving != previous.moving {
                previous.moving = moving;
                previous.changed_at = tick;
            }
            if previous.stance != u.infantry_phase() {
                previous.stance = u.infantry_phase();
                previous.fired_at = None;
                previous.changed_at = tick;
            }
            if fired {
                previous.fired_at = Some(tick);
            }
            previous.position = position;
            previous.altitude = sight.altitude(u);
            previous.shots = u.shots;
        }
        // Prune once after observing live IDs, without rescanning the army
        // for every retained clock. Survivors keep their action phases.
        self.units.retain(|_, state| state.seen_at == tick);
        for b in sim.buildings().iter().filter(|b| sim.turns_defence(b)) {
            let facing = sim.defence_facing(b.id).unwrap_or(0);
            let visible = sight.building(b);
            let gun = self.guns.entry(b.id).or_insert(GunView {
                from: facing,
                facing,
                visible,
                seen_at: tick,
            });
            gun.from = if consecutive && visible && gun.visible {
                gun.facing
            } else {
                facing
            };
            gun.facing = facing;
            gun.visible = visible;
            gun.seen_at = tick;
        }
        self.guns.retain(|_, gun| gun.seen_at == tick);
    }

    /// As with a vehicle, the barrel must already meet the flash when a
    /// shot leaves. The events are those of the tick last observed.
    pub(crate) fn release_guns(&mut self, events: &[yr_sim::Event]) {
        for event in events {
            if let yr_sim::Event::Fired { shooter, .. } = event {
                if let Some(gun) = self.guns.get_mut(shooter) {
                    gun.from = gun.facing;
                }
            }
        }
    }

    /// Displayed heading of a structure's gun that now points at `aim`.
    pub fn gun_pose(&self, id: u32, aim: u8) -> u8 {
        self.phase
            .zip(self.guns.get(&id))
            .map_or(aim, |(phase, gun)| sweep_heading(gun.from, aim, phase))
    }

    /// When the clock restarts mid-tick, interpolate only the remaining
    /// distance and turn. The next simulation step resets this fraction.
    pub fn restart_interval(&mut self) {
        self.interval_start = self.phase.unwrap_or(0.);
    }

    /// Live redraws share the same fractional tick for art, picking and follow.
    /// Headless snapshots use the exact simulation pose until this is called.
    pub fn present(&mut self, fraction: f32) -> bool {
        let phase = self.interval_start + (1. - self.interval_start) * fraction.clamp(0., 1.);
        // A shot can stop the sweep of a gun after the tick was observed.
        let moving = self.has_motion || self.guns.values().any(|gun| gun.from != gun.facing);
        moving && self.phase.replace(phase) != Some(phase)
    }

    /// Two strides per forecast, including the one from the previous tick.
    /// Sight gaps clear the whole track.
    pub(crate) fn target_track(&self, id: u32) -> Option<[(Fix, Fix); 3]> {
        let unit = self.units.get(&id)?;
        (unit.visible && (unit.prior[1] != unit.from.0 || unit.from.0 != unit.position))
            .then_some([unit.prior[0], unit.prior[1], unit.from.0])
    }

    pub(crate) fn display_phase(&self) -> Option<f32> {
        self.phase
    }

    pub fn pose(&self, u: &yr_sim::Unit) -> ((f32, f32), u8) {
        let current = (u.x.raw() as f32 / 256.0, u.y.raw() as f32 / 256.0);
        let Some((phase, state)) = self.phase.zip(self.units.get(&u.id)) else {
            return (current, u.facing);
        };
        let ((x, y), facing) = state.from;
        let blend = |before: Fix, after: f32| {
            let start = before.raw() as f32 / 256.0;
            start + (after - start) * phase
        };
        let heading = blend_heading(facing, u.facing, phase);
        ((blend(x, current.0), blend(y, current.1)), heading)
    }

    pub fn turret_pose(&self, u: &yr_sim::Unit) -> Option<u8> {
        let aim = u.weapon_facing();
        let Some((phase, state)) = self.phase.zip(self.units.get(&u.id)) else {
            return (aim != u.facing).then_some(aim);
        };
        // Share the hull transform only if both ends of the turn agree.
        if aim == u.facing && state.weapon_from == state.from.1 {
            return None;
        }
        Some(sweep_heading(state.weapon_from, aim, phase))
    }

    /// The headings a vehicle is drawn at. Each pair of hull and gun has its
    /// own picture, so a hull that turns under a gun moves in steps as well.
    pub fn drawn_headings(&self, u: &yr_sim::Unit) -> (u8, Option<u8>) {
        let turret = self.turret_pose(u);
        let moving = self.phase.zip(self.units.get(&u.id));
        let hull = match moving.filter(|_| turret.is_some()) {
            Some((phase, state)) => sweep_heading(state.from.1, u.facing, phase),
            None => self.pose(u).1,
        };
        (hull, turret)
    }

    pub fn cell(&self, u: &yr_sim::Unit) -> (i32, i32) {
        let ((x, y), _) = self.pose(u);
        (x.floor() as i32, y.floor() as i32)
    }

    pub(crate) fn is_driving(&self, id: u32) -> bool {
        self.units.get(&id).is_some_and(|u| u.driving)
    }

    /// Check whether `pos` on the current tick is a continuous drive step from
    /// the previously observed position (before `sample_units` advances).
    pub(crate) fn is_driving_step(&self, id: u32, pos: (Fix, Fix)) -> bool {
        self.units.get(&id).is_some_and(|prev| {
            prev.visible
                && pos != prev.position
                && prev.position.0.raw().abs_diff(pos.0.raw()) <= 512
                && prev.position.1.raw().abs_diff(pos.1.raw()) <= 512
        })
    }

    pub(crate) fn was_on_foot(&self, id: u32) -> bool {
        self.units.get(&id).is_some_and(|u| u.on_foot)
    }

    /// Read the visible vehicle pose before a destruction event releases it.
    pub(crate) fn last_vehicle(&self, id: u32) -> Option<(u16, Fix, Fix)> {
        let state = self.units.get(&id).filter(|u| u.visible)?;
        Some((state.vehicle?, state.position.0, state.position.1))
    }

    /// Whose the vehicle was, and where its hull and its gun pointed.
    pub(crate) fn last_bearing(&self, id: u32) -> Option<(u8, u8, u8)> {
        let state = self.units.get(&id)?;
        Some((state.owner, state.facing, state.weapon_facing))
    }

    pub(crate) fn last_altitude(&self, id: u32) -> i32 {
        self.units.get(&id).map_or(0, |u| u.altitude)
    }

    pub fn get(&self, id: u32) -> InfantryAnimation {
        let Some(state) = self.units.get(&id) else {
            return InfantryAnimation::default();
        };
        let tick = self.tick.unwrap_or(0);
        InfantryAnimation {
            stance: state.stance,
            moving: state.moving,
            elapsed: tick.saturating_sub(state.changed_at),
            since_shot: state.fired_at.map(|t| tick.saturating_sub(t)),
            since_cheer: (self.cheered)
                .filter(|_| state.owner == yr_sim::OWNER_PLAYER)
                .map(|at| tick.saturating_sub(at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_sim::{Command, WeaponSpec};

    #[test]
    fn neither_yard_queue_moves_the_crane_during_payment_stalls_or_ready() {
        use yr_sim::{BuildingSpec, Factory, Product, Role, OWNER_ENEMY, OWNER_PLAYER};
        let mut sim = Sim::new(4);
        let yard = |x, owner| Command::PlaceBuilding {
            kind: 0,
            x,
            y: 0,
            w: 2,
            h: 2,
            hp: 1000,
            armor: 0,
            power: 0,
            owner,
            role: Role::ConstructionYard,
        };
        let spec = BuildingSpec {
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: 200,
            role: Role::Combat,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        };
        sim.step(&[
            yard(0, OWNER_PLAYER),
            yard(4, OWNER_PLAYER),
            yard(8, OWNER_ENEMY),
            Command::Produce {
                factory: Factory::Building,
                kind: 1,
                product: Product::Building(spec),
                cost: 100,
                ticks: 4,
            },
        ]);
        assert_eq!(
            building_animation(&sim, &sim.buildings()[0]).production,
            None
        );
        assert_eq!(
            building_animation(&sim, &sim.buildings()[1]).production,
            None
        );
        assert_eq!(
            building_animation(&sim, &sim.buildings()[2]).production,
            None
        );
        sim.set_credits(50);
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(
            building_animation(&sim, &sim.buildings()[0]).production,
            None
        );
        sim.step(&[]);
        assert_eq!(
            building_animation(&sim, &sim.buildings()[0]).production,
            None
        );
        let hash = sim.state_hash();
        for _ in 0..10 {
            building_animation(&sim, &sim.buildings()[0]);
        }
        assert_eq!(sim.state_hash(), hash);
        sim.set_credits(50);
        sim.step(&[]);
        sim.step(&[]);
        assert!(sim.production()[0].done());
        assert_eq!(
            building_animation(&sim, &sim.buildings()[0]).production,
            None
        );
        // A finished order stays at the front as the other page starts.
        sim.set_credits(100);
        sim.step(&[Command::Produce {
            factory: Factory::Defence,
            kind: 2,
            product: Product::Building(spec),
            cost: 100,
            ticks: 4,
        }]);
        let first = &sim.buildings()[0];
        assert_eq!(building_animation(&sim, first).production, None);
        assert_eq!(BuildingAnimations::new(&sim).get(first).production, None);
        let mut damaged = sim.buildings()[0].clone();
        damaged.hp = 500;
        assert!(building_animation(&sim, &damaged).damaged);
        damaged.hp = 501;
        assert!(!building_animation(&sim, &damaged).damaged);
    }

    fn spawn(x: i32, weapon: Option<WeaponSpec>) -> Command {
        Command::Spawn {
            kind: 0,
            x: Fix::from_int(x),
            y: Fix::ZERO,
            loco: yr_sim::terrain::Loco::Foot,
            speed: Fix::from_raw(128),
            hp: 1000,
            armor: 0,
            weapon,
        }
    }

    #[test]
    fn displayed_half_turn_matches_eight_steering_steps() {
        let mut sim = Sim::new(42);
        sim.set_vehicle_turn_rates(Some(vec![16]));
        let mut vehicle = spawn(0, None);
        let Command::Spawn { loco, .. } = &mut vehicle else {
            unreachable!()
        };
        *loco = yr_sim::terrain::Loco::Track;
        sim.step(&[vehicle, Command::SetMapUnitFacing { id: 1, facing: 192 }]);
        let order = Command::Move {
            id: 1,
            x: Fix::from_int(5),
            y: Fix::ZERO,
        };
        for step in 1..=8 {
            sim.step(if step == 1 {
                std::slice::from_ref(&order)
            } else {
                &[]
            });
            assert_eq!(
                blend_heading(192, 64, step as f32 / 8.),
                sim.units()[0].facing
            );
        }
    }

    #[test]
    fn display_turns_follow_the_short_arc_with_clockwise_ties() {
        for from in 0..=u8::MAX {
            for to in 0..=u8::MAX {
                let clockwise = to.wrapping_sub(from);
                let counter = from.wrapping_sub(to);
                let distance = clockwise.min(counter);
                for step in 0u8..=8 {
                    let phase = f32::from(step) / 8.;
                    let drawn = blend_heading(from, to, phase);
                    let travelled = if clockwise <= counter {
                        drawn.wrapping_sub(from)
                    } else {
                        from.wrapping_sub(drawn)
                    };
                    let expected = (u16::from(distance) * u16::from(step) + 4) / 8;
                    assert_eq!(u16::from(travelled), expected, "{from} to {to} at {phase}");
                }
            }
        }
    }

    #[test]
    fn live_turn_crosses_zero_on_the_short_arc_and_skipped_ticks_snap() {
        let mut sim = Sim::new(1);
        let mut animation = UnitAnimations::default();
        sim.step(&[
            spawn(0, None),
            Command::SetMapUnitFacing { id: 1, facing: 248 },
        ]);
        animation.update(&sim);
        sim.step(&[Command::SetMapUnitFacing { id: 1, facing: 8 }]);
        animation.update(&sim);
        assert_eq!(animation.pose(&sim.units()[0]).1, 8);
        for (fraction, facing) in [(0.25, 252), (0.5, 0), (0.75, 4)] {
            assert!(animation.present(fraction));
            assert_eq!(animation.pose(&sim.units()[0]).1, facing);
        }
        sim.step(&[]);
        sim.step(&[Command::SetMapUnitFacing { id: 1, facing: 64 }]);
        animation.update(&sim);
        assert!(!animation.present(0.25));
        assert_eq!(animation.pose(&sim.units()[0]).1, 64);
    }

    #[test]
    fn movement_uses_positions_and_freezes_between_sim_ticks() {
        let mut sim = Sim::new(1);
        sim.step(&[spawn(0, None)]);
        let mut animation = UnitAnimations::default();
        animation.update(&sim);
        sim.step(&[Command::Move {
            id: 1,
            x: Fix::from_int(2),
            y: Fix::ZERO,
        }]);
        animation.update(&sim);
        assert!(animation.get(1).moving);
        sim.step(&[]);
        animation.update(&sim);
        assert_eq!(animation.get(1).elapsed, 1);
        let frozen = animation.get(1);
        for _ in 0..10 {
            animation.update(&sim);
            assert_eq!(animation.get(1), frozen);
        }
        sim.step(&[Command::Stop { id: 1 }]);
        animation.update(&sim);
        assert!(!animation.get(1).moving);
        assert_eq!(animation.get(1).elapsed, 0);
        // A move order with zero speed must remain standing.
        let mut immobile = Sim::new(2);
        let mut command = spawn(0, None);
        if let Command::Spawn { speed, .. } = &mut command {
            *speed = Fix::ZERO;
        }
        immobile.step(&[command]);
        let mut animation = UnitAnimations::default();
        animation.update(&immobile);
        immobile.step(&[Command::Move {
            id: 1,
            x: Fix::from_int(4),
            y: Fix::ZERO,
        }]);
        animation.update(&immobile);
        assert!(!animation.get(1).moving);
    }

    #[test]
    fn shots_restart_the_clip_and_dead_units_release_their_clocks() {
        let mut sim = Sim::new(3);
        sim.step(&[
            spawn(
                0,
                Some(WeaponSpec {
                    source: None,
                    damage: 1,
                    rof_ticks: 4,
                    range: Fix::from_int(10),
                    projectile_speed: Fix::ZERO,
                    verses: [yr_rules::Decimal::ONE; 11],
                }),
            ),
            spawn(2, None),
        ]);
        let mut animation = UnitAnimations::default();
        animation.update(&sim);
        sim.step(&[Command::Attack { id: 1, target: 2 }]);
        animation.update(&sim);
        assert_eq!(animation.get(1).since_shot, Some(0));
        sim.step(&[]);
        animation.update(&sim);
        assert_eq!(animation.get(1).since_shot, Some(1));
        for _ in 0..3 {
            sim.step(&[]);
            animation.update(&sim);
        }
        assert_eq!(animation.get(1).since_shot, Some(0));
        sim.step(&[Command::Remove { id: 1 }]);
        animation.update(&sim);
        assert!(!animation.units.contains_key(&1));
    }

    #[test]
    fn army_churn_preserves_survivor_phases_and_releases_removed_clocks() {
        let mut sim = Sim::new(7);
        sim.step(&(0..256).map(|x| spawn(x, None)).collect::<Vec<_>>());
        let mut animation = UnitAnimations::default();
        animation.update(&sim);
        sim.step(&[Command::Move {
            id: 1,
            x: Fix::from_int(-100),
            y: Fix::ZERO,
        }]);
        animation.update(&sim);
        assert!(animation.get(1).moving);

        for cycle in 0..8 {
            let removed: Vec<_> = sim.units()[192..].iter().map(|u| u.id).collect();
            let first_new = sim.next_id_peek();
            let commands: Vec<_> = removed
                .iter()
                .map(|&id| Command::Remove { id })
                .chain((0..64).map(|x| spawn(256 + cycle * 64 + x, None)))
                .collect();
            sim.step(&commands);
            let saved = sim.save_bytes().unwrap();
            animation.update(&sim);
            assert_eq!(animation.units.len(), 256);
            assert_eq!(animation.get(1).elapsed, sim.tick() - 2);
            assert!(animation.get(1).moving);
            assert_eq!(animation.get(2).elapsed, sim.tick() - 1);
            for id in removed {
                assert!(!animation.units.contains_key(&id));
                assert_eq!(animation.get(id), InfantryAnimation::default());
            }
            for id in first_new..sim.next_id_peek() {
                assert_eq!(animation.get(id), InfantryAnimation::default());
                assert!(animation.units.contains_key(&id));
            }
            let observed: Vec<_> = sim.units().iter().map(|u| animation.get(u.id)).collect();
            for _ in 0..4 {
                animation.update(&sim);
                assert_eq!(
                    sim.units()
                        .iter()
                        .map(|u| animation.get(u.id))
                        .collect::<Vec<_>>(),
                    observed
                );
            }
            assert_eq!(sim.save_bytes().unwrap(), saved);
        }
        let removed: Vec<_> = sim
            .units()
            .iter()
            .map(|u| Command::Remove { id: u.id })
            .collect();
        sim.step(&removed);
        animation.update(&sim);
        assert!(animation.units.is_empty());
    }

    #[test]
    #[ignore = "manual animation-clock scaling probe; timings are not a CI assertion"]
    fn animation_clock_scaling_probe() {
        use std::{hint::black_box, time::Instant};
        for count in [512, 2048, 8192] {
            let mut sim = Sim::new(7);
            sim.step(&(0..count).map(|x| spawn(x, None)).collect::<Vec<_>>());
            let mut animation = UnitAnimations::default();
            animation.update(&sim);
            let mut elapsed = std::time::Duration::ZERO;
            for _ in 0..48 {
                sim.step(&[]);
                let start = Instant::now();
                animation.update(black_box(&sim));
                elapsed += start.elapsed();
                black_box(animation.get(1));
            }
            println!(
                "{count} units: {:.1} us/update (48 ticks)",
                elapsed.as_secs_f64() * 1e6 / 48.0
            );
        }
    }
}

#[cfg(test)]
mod building_tests;
