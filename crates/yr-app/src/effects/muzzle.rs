//! Firing points are in model-local leptons. Keep the ground anchor intact
//! for fog, terrain height and sorting, and move only the rendered pixels.
use super::{Joint, Trail, TrailLaunch};
use crate::{animation::ProjectileFrame, session::Session};
use std::collections::BTreeMap;
use yr_formats::IniFile;
use yr_rules::{Rules, TechnoType};
use yr_sim::Fix;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Slot {
    Primary,
    Secondary,
    Numbered(u8),
}

/// What an event or a saved shot says about the gun that fired. An elite
/// can have another weapon in the same slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gun {
    pub(crate) mode: Option<u8>,
    pub(crate) secondary: bool,
    pub(crate) elite: bool,
}

struct FiringPoints {
    weapon: String,
    source: u64,
    elite_missile: Option<u64>,
    offsets: Option<[[i16; 3]; 2]>,
}

#[derive(Default)]
pub(crate) struct Muzzles {
    ordinary: BTreeMap<(u16, Slot), FiringPoints>,
    /// Only the kinds whose elites carry something else.
    elite: BTreeMap<(u16, Slot), FiringPoints>,
    ordinary_windows: BTreeMap<u16, u64>,
    elite_window_sources: BTreeMap<u16, u64>,
    elite_windows: BTreeMap<u16, String>,
    /// Where a structure's drawn turret stands, from its foundation centre.
    turrets: BTreeMap<u16, (f32, f32)>,
    /// Passenger firing points (`AlternateFLH0..`) for open-topped carriers.
    alternate_flh: BTreeMap<u16, Vec<[i16; 3]>>,
}

fn coordinates(value: &str) -> Option<[i16; 3]> {
    let mut parts = value.split(',');
    let mut axis = || {
        parts
            .next()?
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| n.unsigned_abs() <= 4096)
    };
    let point = [axis()?, axis()?, axis()?];
    parts.next().is_none().then_some(point)
}

impl Muzzles {
    pub(crate) fn register(&mut self, kind: u16, t: &TechnoType, rules: &Rules, art: &IniFile) {
        Self::add(&mut self.ordinary, kind, t, rules, art);
        if let Some(section) = art.section(&t.image) {
            let mut alts = Vec::new();
            for index in 0..16u8 {
                let Some(point) = section
                    .get(&format!("AlternateFLH{index}"))
                    .and_then(coordinates)
                else {
                    break;
                };
                alts.push(point);
            }
            if !alts.is_empty() {
                self.alternate_flh.insert(kind, alts);
            }
        }
        if let Some(weapon) = t
            .occupy_weapon
            .as_deref()
            .or(t.primary.as_deref())
            .and_then(|id| rules.weapons.get(id))
        {
            self.ordinary_windows.insert(kind, weapon.source_id());
        }
        // The same choice of slots as the simulation. Installed art lists
        // elite firing points for three types, each equal to the usual one.
        let Some(t) = yr_sim::elite_type(rules, t) else {
            return;
        };
        Self::add(&mut self.elite, kind, &t, rules, art);
        if let Some(window) = t.occupy_weapon.or(t.primary) {
            if let Some(weapon) = rules.weapons.get(&window) {
                self.elite_window_sources.insert(kind, weapon.source_id());
            }
            self.elite_windows.insert(kind, window);
        }
    }

    fn add(
        table: &mut BTreeMap<(u16, Slot), FiringPoints>,
        kind: u16,
        t: &TechnoType,
        rules: &Rules,
        art: &IniFile,
    ) {
        let section = art.section(&t.image);
        let get = |name: &str| section.and_then(|s| s.get(name));
        let shift = get("SecondSpawnOffset").and_then(coordinates);
        let mut add = |slot, key: &str, weapon: Option<&str>| {
            let Some(weapon) = weapon.and_then(|id| rules.weapons.get(id)) else {
                return;
            };
            // Even a weapon without a configured muzzle can launch from a hillside.
            let offsets = get(key).and_then(coordinates).map(|first| {
                let [front, side, up] = first;
                let second = shift.map_or([front, -side, up], |delta| {
                    std::array::from_fn(|i| first[i] + delta[i])
                });
                [first, second]
            });
            table.insert(
                (kind, slot),
                FiringPoints {
                    weapon: weapon.id.clone(),
                    source: weapon.source_id(),
                    elite_missile: weapon.has_elite_missile().then(|| weapon.elite_source_id()),
                    offsets,
                },
            );
        };
        let primary = t.primary.as_deref();
        // An empty carrier can use the same weapon as its first gunner.
        let key = if get("PrimaryFireFLH").is_none()
            && primary.is_some_and(|name| {
                t.weapons
                    .get(&0)
                    .is_some_and(|id| id.eq_ignore_ascii_case(name))
            }) {
            "Weapon1FLH"
        } else {
            "PrimaryFireFLH"
        };
        add(Slot::Primary, key, primary);
        add(Slot::Secondary, "SecondaryFireFLH", t.secondary.as_deref());
        for (&mode, id) in &t.weapons {
            let key = format!("Weapon{}FLH", u16::from(mode) + 1);
            add(Slot::Numbered(mode), &key, Some(id));
        }
    }

    /// Fire every gun of this type from its turret.
    pub(super) fn mount_turret(&mut self, kind: u16, mount: Option<(f32, f32)>) {
        if let Some(mount) = mount {
            self.turrets.insert(kind, mount);
        }
    }

    fn turret_mount(&self, kind: u16) -> Option<(f32, f32)> {
        self.turrets.get(&kind).copied()
    }

    pub(crate) fn alternate_point(
        &self,
        carrier_kind: u16,
        facing: u8,
        slot: u8,
        tilt: [i8; 2],
    ) -> (f32, f32) {
        let Some(alts) = self
            .alternate_flh
            .get(&carrier_kind)
            .filter(|v| !v.is_empty())
        else {
            return (0., 0.);
        };
        let flh = alts[usize::from(slot) % alts.len()];
        yr_render::tilted_firing_offset(facing, flh, tilt)
    }

    pub(crate) fn point(
        &self,
        kind: u16,
        facing: u8,
        gun: Gun,
        follow_up: bool,
        tilt: [i8; 2],
    ) -> Option<(u64, (f32, f32))> {
        let points = self.mount(kind, gun)?;
        let base = points.offsets.map(|pair| {
            yr_render::tilted_firing_offset(facing, pair[usize::from(follow_up)], tilt)
        });
        let offset = match (base, self.turret_mount(kind)) {
            (Some((x, y)), Some((mx, my))) => (x + mx, y + my),
            (Some(p), None) => p,
            (None, Some(m)) => m,
            (None, None) => return None,
        };
        Some((points.source, offset))
    }

    fn missile_mount(&self, launch: yr_sim::Launch, source: u64, tilt: [i8; 2]) -> (f32, f32) {
        [false, true]
            .into_iter()
            .find_map(|secondary| {
                let gun = Gun {
                    mode: None,
                    secondary,
                    elite: launch.elite,
                };
                let points = self.mount(launch.kind, gun)?;
                (points.source == source || points.elite_missile == Some(source)).then(|| {
                    points.offsets.map_or((0., 0.), |offsets| {
                        yr_render::tilted_firing_offset(
                            launch.facing,
                            offsets[usize::from(launch.second)],
                            tilt,
                        )
                    })
                })
            })
            .unwrap_or((0., 0.))
    }

    fn mount(&self, kind: u16, gun: Gun) -> Option<&FiringPoints> {
        let slot = match (gun.mode, gun.secondary) {
            (Some(i), false) => Slot::Numbered(i),
            (None, true) => Slot::Secondary,
            (None, false) => Slot::Primary,
            (Some(_), true) => return None,
        };
        (self.elite.get(&(kind, slot)))
            .filter(|_| gun.elite)
            .or_else(|| self.ordinary.get(&(kind, slot)))
    }

    pub(super) fn source(&self, kind: u16, gun: Gun) -> Option<u64> {
        Some(self.mount(kind, gun)?.source)
    }

    pub(super) fn matches(&self, kind: u16, gun: Gun, source: u64) -> bool {
        self.mount(kind, gun)
            .is_some_and(|p| p.source == source || p.elite_missile == Some(source))
    }

    pub(super) fn window_source(&self, kind: u16, elite: bool) -> Option<u64> {
        self.elite_window_sources
            .get(&kind)
            .filter(|_| elite)
            .or_else(|| self.ordinary_windows.get(&kind))
            .copied()
    }

    /// The weapon of an elite shot. An ordinary one is named by its type.
    pub(crate) fn elite_weapon(&self, kind: u16, gun: Gun) -> Option<&str> {
        if !gun.elite {
            return None;
        }
        Some(&self.mount(kind, gun)?.weapon)
    }

    pub(crate) fn elite_window(&self, kind: u16, elite: bool) -> Option<&str> {
        (self.elite_windows.get(&kind))
            .filter(|_| elite)
            .map(String::as_str)
    }
}

type Position = (Fix, Fix);

/// Store launch elevation in 256ths of a terrain level so inclined
/// launch points round-trip exactly, even after the first trail has faded.
pub(super) fn elevation(grid: Option<&yr_sim::TerrainGrid>, p: Position) -> u32 {
    let cell = (p.0.raw() as f32 / 256., p.1.raw() as f32 / 256.);
    (crate::interaction::ground_height(grid, cell) * 256.) as u32
}

/// The elevation of something this many leptons above the ground.
pub(super) fn aloft(grid: Option<&yr_sim::TerrainGrid>, p: Position, altitude: i32) -> u32 {
    let climb = yr_render::lift(altitude.max(0)) / HEIGHT_SCALE;
    elevation(grid, p).saturating_add(climb.round() as u32)
}

pub(super) fn distance(a: Position, b: Position) -> f32 {
    let delta = |x: Fix, y: Fix| (i64::from(x.raw()) - i64::from(y.raw())) as f32;
    delta(a.0, b.0).hypot(delta(a.1, b.1))
}

// Elevations are stored in 256ths of a level. One level lifts the
// ground by 15 native pixels.
const HEIGHT_SCALE: f32 = 15. / 256.;

/// The compositor already subtracts the local terrain lift. Replace that
/// lift with the grade between the two endpoints, preserving any weapon arc.
fn grade(start: u32, end: u32, beneath: u32, remaining: f32) -> f32 {
    let lift = end as f32 + (start as f32 - end as f32) * remaining;
    (beneath as f32 - lift) * HEIGHT_SCALE
}

#[derive(Clone, Copy)]
pub(super) struct Flight {
    rise: u16,
    altitude: u16,
    pitch: Option<[f32; 2]>,
}

impl Flight {
    pub(super) fn new(profile: &yr_rules::Missile) -> Self {
        Self {
            rise: profile.rise,
            altitude: profile.altitude,
            pitch: profile.pitch.map(|pair| {
                pair.map(|v| 90. * v.units() as f32 / yr_rules::Decimal::ONE.units() as f32)
            }),
        }
    }

    pub(super) fn departure(
        self,
        muzzles: &Muzzles,
        launch: yr_sim::Launch,
        source: u64,
        tilt: [i8; 2],
    ) -> (f32, f32) {
        let start = muzzles.missile_mount(launch, source, tilt);
        (
            start.0,
            self.peak(-yr_render::firing_offset(0, [0, 0, 1]).1),
        )
    }

    fn peak(self, lift: f32) -> f32 {
        -f32::from(self.altitude) * lift
    }

    fn angle(self, lift: f32, travelled: f32, remaining: Option<f32>, ground_rise: f32) -> i8 {
        let Some([initial, raised]) = self.pitch else {
            return 0;
        };
        let Some(left) = remaining.filter(|_| travelled > 0.) else {
            return (initial + (raised - initial) * lift).round() as i8;
        };
        // Altitude above the line between the endpoints is h * (1 - p^2).
        // Add the slope of that line before taking the angle of the tangent.
        // Ease out of the launch pose by the midpoint even for short shots.
        let length = travelled + left;
        let height = f32::from(self.altitude);
        let gradient = (ground_rise - 2. * height * (travelled / length)) / length;
        let tangent = gradient.atan().to_degrees();
        let turn = (travelled / height.max(1.).min(length * 0.5)).min(1.);
        let blend = turn * turn * (3. - 2. * turn);
        (raised + (tangent - raised) * blend).round() as i8
    }
}

// Limit prediction to the opening of a flight. On longer runs the
// ordinary homing sample takes over once the first step has been shared.
pub(super) const LAUNCH_TICKS: u64 = 16;

struct LineEnd {
    born: Option<u64>,
    trail: usize,
    path: Option<usize>,
}

struct Path {
    release_shift: (f32, f32),
    clipped: Option<f32>,
    origin: (f32, f32),
    length: f32,
    start: u32,
    end: u32,
}

impl Path {
    fn from_launch(launch: TrailLaunch, muzzles: &Muzzles, weapon: u64) -> Option<Self> {
        let TrailLaunch {
            kind,
            facing,
            follow_up,
            travelled: length,
            height,
            tilt,
            ..
        } = launch;
        let mount = muzzles.mount(kind, launch.gun())?;
        if !muzzles.matches(kind, launch.gun(), weapon) {
            return None;
        }
        let base = mount.offsets.map_or((0., 0.), |pair| {
            yr_render::tilted_firing_offset(facing, pair[usize::from(follow_up)], tilt)
        });
        let origin = muzzles
            .turret_mount(kind)
            .map_or(base, |(mx, my)| (base.0 + mx, base.1 + my));
        Some(Self {
            release_shift: (0., 0.),
            clipped: None,
            origin,
            length,
            start: height,
            end: 0,
        })
    }

    fn offset(&self, travelled: f32, beneath: u32) -> (f32, f32) {
        let portion = 1. - (travelled / self.length).clamp(0., 1.);
        (
            self.release_shift.0 + portion * self.origin.0,
            self.release_shift.1
                + portion * self.origin.1
                + grade(self.start, self.end, beneath, portion),
        )
    }
}

fn point_along(from: Position, to: Position, advance: f32) -> Position {
    let length = distance(from, to);
    if advance >= length {
        return to;
    }
    let fraction = f64::from(advance) / f64::from(length);
    let sample = |a: Fix, b: Fix| {
        let delta = f64::from(b.raw()) - f64::from(a.raw());
        Fix::from_raw((f64::from(a.raw()) + delta * fraction).round() as i32)
    };
    (sample(from.0, to.0), sample(from.1, to.1))
}

// The shot can reach the visible aim but will miss a retreating
// target. Share the remaining travel without touching the aim early.
fn pursuit_advance(
    here: Position,
    old: Position,
    aim: Position,
    projected: Position,
    stride: f32,
) -> f32 {
    let leg = distance(here, aim);
    // If the shot has passed the old aim, the last draw already held
    // back. Its half step covered about (stride + leg) / 2. Subtract
    // the outstanding distance before sharing the next two intervals.
    let held = if leg < distance(old, aim) {
        (stride - leg).max(0.) * 0.5
    } else {
        0.
    };
    ((distance(here, projected) - held) * 0.5).clamp(0., (leg - 1.).max(0.))
}

fn bearing(facing: u8) -> (i32, i32) {
    let angle = f32::from(facing) * std::f32::consts::TAU / 256.;
    (
        (angle.sin() * 256.).round() as i32,
        (-angle.cos() * 256.).round() as i32,
    )
}

impl Session {
    /// For an untrailed round, only reuse a firing pose if the observed
    /// distance and the endpoint agree. Discard ambiguous or turning paths.
    fn shell_leg(
        &self,
        p: &yr_sim::Projectile,
        launch: TrailLaunch,
        aim: Position,
    ) -> Option<(u64, Position)> {
        self.animations.display_phase()?;
        let mut legs = self
            .effect_history
            .shell_starts(self.sim.tick(), launch)
            .filter_map(|(age, start)| {
                if !self.sight().point(start.0, start.1) {
                    return None;
                }
                let mut probe = *p;
                let mut at = start;
                let mut length = 0.;
                for i in 0..=age {
                    (probe.x, probe.y) = at;
                    let (dx, dy) = self.sim.projectile_motion_towards(&probe, aim);
                    let next = (probe.x + dx, probe.y + dy);
                    length += distance(at, next);
                    if i == age && next == (p.x, p.y) && length == launch.travelled {
                        return Some((age, at));
                    }
                    at = next;
                }
                None
            });
        let leg = legs.next()?;
        legs.next().is_none().then_some(leg)
    }

    // A short stride into a cell centre need not mean a slower target.
    // Estimate the next step from visible poses without reading its orders.
    fn contact_aim(&self, [prior, old, aim]: [Position; 3]) -> Position {
        let shift =
            |from: Position, to: Position| (aim.0 + (to.0 - from.0), aim.1 + (to.1 - from.1));
        let projected = shift(old, aim);
        if self.sim.terrain().is_none() {
            return projected;
        }
        let centre = |p: Fix| Fix::from_int(p.to_int_floor()) + Fix::from_raw(128);
        let waypoint = (centre(aim.0), centre(aim.1));
        if waypoint == aim {
            let full = shift(prior, old);
            return if point_along(aim, full, distance(old, aim)) == projected {
                full
            } else {
                projected
            };
        }
        // Timed routes can spend the rest of a stride on a straight
        // grid leg. An off-axis approach must turn at the centre.
        let dx = aim.0.raw().abs_diff(old.0.raw());
        let dy = aim.1.raw().abs_diff(old.1.raw());
        if self.sim.vehicle_turn_rates().is_some() && (dx == 0 || dy == 0 || dx == dy) {
            return projected;
        }
        if point_along(aim, projected, distance(aim, waypoint)) == waypoint {
            return waypoint;
        }
        projected
    }

    // Forecast the time to contact from visible motion. The rendered
    // heading still follows the observed target, never a future position.
    fn launch_end(
        &self,
        mut probe: yr_sim::Projectile,
        track: [Position; 3],
        age: u64,
    ) -> Option<Position> {
        let [_, old, aim] = track;
        let here = (probe.x, probe.y);
        let (dx, dy) = self.sim.projectile_motion_towards(&probe, aim);
        let next = (probe.x + dx, probe.y + dy);
        if !self.sight().point(next.0, next.1) {
            return None;
        }
        if next == aim && old != aim {
            let projected = self.contact_aim(track);
            let (dx, dy) = self.sim.projectile_motion_towards(&probe, projected);
            let towards = (probe.x + dx, probe.y + dy);
            if towards != projected {
                let leg = distance(here, aim);
                // The last forecast endpoint is also the next start
                // when the firing cue expires. Use the same split for both.
                let advance = if age < LAUNCH_TICKS - 1 {
                    leg * 0.5
                } else {
                    pursuit_advance(here, old, aim, projected, distance(here, towards))
                };
                return Some(point_along(here, aim, advance));
            }
        }
        if next == aim || age >= LAUNCH_TICKS {
            return Some(next);
        }
        let stride = distance(here, next);
        // A short move into a cell centre can bring a distant target
        // inside the forecast for just one tick. Once cruising, keep
        // the full step if the continuing target is still out of reach.
        if age >= LAUNCH_TICKS / 2 && old != aim {
            let full = self.contact_aim(track);
            if distance(aim, full) > distance(old, aim)
                && distance(here, full) > distance(here, aim)
            {
                let left = Fix::from_int((LAUNCH_TICKS - age) as i32);
                let far = (
                    aim.0 + (full.0 - aim.0) * left,
                    aim.1 + (full.1 - aim.1) * left,
                );
                if distance(here, far) > stride * (LAUNCH_TICKS - age) as f32 {
                    return Some(next);
                }
            }
        }
        let drift = (aim.0 - old.0, aim.1 - old.1);
        let mut target = aim;
        for tick in age + 1..=LAUNCH_TICKS {
            let from = (probe.x, probe.y);
            let last = target;
            target.0 += drift.0;
            target.1 += drift.1;
            let (dx, dy) = self.sim.projectile_motion_towards(&probe, target);
            probe.x += dx;
            probe.y += dy;
            // The impact starts at the previous pose. Count a step that
            // reaches it even if the target then moves just out of range.
            // Otherwise the forecast adds a tick and the body stalls.
            if (probe.x, probe.y) == target || (old != aim && distance(from, last) <= stride) {
                if tick == age + 1 {
                    return Some(aim);
                }
                let mut finish = distance(from, last);
                if old != aim {
                    // A turn can remove the last interval. Share at least
                    // half a step to limit the surge on early contact.
                    finish = finish.max(stride * 0.5);
                }
                let advance = finish * (age + 1) as f32 / tick as f32;
                return Some(point_along(here, next, advance));
            }
        }
        // Long flights catch up in eight ticks. Keep a usable endpoint
        // after that, even when a turn brings contact back inside the window.
        let portion = (age + 1) as f32 / (LAUNCH_TICKS / 2) as f32;
        Some(point_along(here, next, stride * portion))
    }

    fn launch_sample(
        &self,
        p: &yr_sim::Projectile,
        aim: Position,
        age: u64,
        previous: Position,
    ) -> Option<(Position, bool)> {
        let phase = self.animations.display_phase()?;
        let sight = self.sight();
        let track = self.animations.target_track(p.target_id());
        let fixed_aim = p.ground_target().filter(|&(x, y)| sight.point(x, y));
        if (age >= LAUNCH_TICKS && track.is_none())
            || !sight.point(previous.0, previous.1)
            || fixed_aim.or_else(|| sight.projectile_target(p.target_id()).map(|(p, _)| p))? != aim
        {
            return None;
        }
        let here = (p.x, p.y);
        let [earlier, prior, old] = track.unwrap_or([aim; 3]);
        let start = if age == 0 {
            previous
        } else {
            let mut probe = *p;
            (probe.x, probe.y) = previous;
            self.launch_end(probe, [earlier, prior, old], age - 1)?
        };
        let end = self.launch_end(*p, [prior, old, aim], age)?;
        let first = distance(start, here);
        let travelled = phase * (first + distance(here, end));
        let on_line = travelled <= first;
        let at = if track.is_some() {
            // The previous prediction can sit beside the new course.
            // Visiting the saved point first can pull a turning shot back.
            point_along(start, end, phase * distance(start, end))
        } else if on_line {
            point_along(start, here, travelled)
        } else {
            point_along(here, end, travelled - first)
        };
        sight.point(at.0, at.1).then_some((at, on_line))
    }

    // The first displayed step starts on the moving gun. Its displacement
    // reaches zero at the end of the tick, independently of flight distance.
    fn release_shift(&self, shooter: Option<u32>, site: Position) -> (f32, f32) {
        let world = (site.0.raw() as f32 / 256., site.1.raw() as f32 / 256.);
        let pose = super::unit_position(Some(self), self.sim.tick(), shooter, site);
        if pose == world {
            return (0., 0.);
        }
        let height = |cell| crate::interaction::ground_height(self.sim.terrain(), cell);
        let (dx, dy) = (pose.0 - world.0, pose.1 - world.1);
        (
            (dx - dy) * 30.,
            (dx + dy - (height(pose) - height(world))) * 15.,
        )
    }

    fn place_round(
        &self,
        p: &yr_sim::Projectile,
        shot: &mut ProjectileFrame,
        (target, end_altitude): (Position, i32),
        path: Option<&mut Path>,
        mut leg: Option<&mut Trail>,
        launch: Option<(u64, Position)>,
    ) {
        let from = (p.x, p.y);
        let mut behind = None;
        let mut shift = (0., 0.);
        if let Some((at, on_line)) =
            launch.and_then(|(age, prev)| self.launch_sample(p, target, age, prev))
        {
            if let Some((0, site)) = launch {
                shift = self.release_shift(p.origin.map(|o| o.shooter), site);
            }
            shot.position = at;
            if on_line {
                behind = Some(distance(at, from));
                shot.tip = None;
                if let Some(line) = leg.as_deref_mut() {
                    line.to = at;
                }
            } else {
                shot.tip = self.particle_sources.trail(
                    shot.source,
                    p.origin.map(|o| o.shooter),
                    from,
                    at,
                    self.sim.tick(),
                );
            }
        }
        let Some(path) = path else {
            // A ground line can survive missing mount metadata.
            if shift != (0., 0.) {
                shot.offset = shift;
                for segment in leg.into_iter().chain(&mut shot.tip) {
                    segment.offsets = [shift; 2];
                }
            }
            return;
        };
        path.release_shift = shift;
        let height = |p| elevation(self.sim.terrain(), p);
        let travelled = path.length;
        path.length += distance(from, target);
        path.end = aloft(self.sim.terrain(), target, end_altitude);
        path.clipped = behind.map(|d| (travelled - d).max(0.));
        // The visible range also controls the muzzle displacement.
        // Interpolate that range to avoid a second jump in screen space.
        if let Some((phase, previous, old)) = launch.and_then(|(age, prev)| {
            let phase = self.animations.display_phase()?;
            let [_, _, old] = self.animations.target_track(p.target_id())?;
            (age > 0 && self.sight().point(prev.0, prev.1)).then_some((phase, prev, old))
        }) {
            let before = (travelled - distance(previous, from)).max(0.);
            path.clipped = behind.map(|_| before + distance(previous, shot.position));
            let prior = before + distance(previous, old);
            path.length += (prior - path.length) * (1. - phase);
        }
        let along = path
            .clipped
            .unwrap_or_else(|| travelled + distance(from, shot.position));
        shot.offset = path.offset(along, height(shot.position));
        if let Some(tip) = &mut shot.tip {
            tip.offsets = [path.offset(travelled, height(from)), shot.offset];
        }
    }

    pub(crate) fn place_shell(&self, p: &yr_sim::Projectile, shot: &mut ProjectileFrame) {
        let launch = self.effect_history.shells.launch(p);
        let Some(course) = shot.course else {
            // A directional sheet still needs a heading. Use the firing
            // bearing or one unambiguous visible leg, never an unseen turn.
            shot.motion = launch.map(|l| bearing(l.facing)).or_else(|| {
                let shooter = p.origin?.shooter;
                let mut legs = self
                    .particles
                    .trails
                    .iter()
                    .rev()
                    .take_while(|t| t.born == self.sim.tick())
                    .filter(|t| {
                        t.source == shot.source
                            && t.shooter == Some(shooter)
                            && t.to == (p.x, p.y)
                            && self.sight().point(t.from.0, t.from.1)
                    });
                let last = legs.next()?;
                legs.next()
                    .is_none()
                    .then(|| ((p.x - last.from.0).raw(), (p.y - last.from.1).raw()))
            });
            return;
        };
        let to = course.endpoint;
        if let Some(mut path) = launch.and_then(|launch| {
            Path::from_launch(launch, &self.particle_sources.muzzles, shot.source)
        }) {
            let leg = self
                .effect_history
                .shells
                .leg(p)
                .or_else(|| launch.and_then(|l| self.shell_leg(p, l, to)));
            self.place_round(
                p,
                shot,
                (to, course.end_altitude),
                Some(&mut path),
                None,
                leg,
            );
        }
    }

    /// The horizontal step and arrival remain authoritative. Only the sprite rises.
    pub(crate) fn place_missile(
        &self,
        launch: yr_sim::Launch,
        phase: f32,
        shot: &mut ProjectileFrame,
    ) -> Option<()> {
        let target = shot.course.map(|c| c.endpoint);
        let step = shot.motion;
        let sources = &self.particle_sources;
        let flight = *sources.flights.get(&shot.source)?;
        let rise = flight.rise;
        if launch.remaining > rise {
            return None;
        }
        let launch_cell = (
            launch.start.0.raw() as f32 / 256.0,
            launch.start.1.raw() as f32 / 256.0,
        );
        let (launch_tilt, _) = sources.unit_tilts(
            self.sim.terrain(),
            (launch.kind, launch_cell, 0),
            false,
            [0; 2],
        );
        let start = sources
            .muzzles
            .missile_mount(launch, shot.source, launch_tilt);
        // Early steps can round to zero on one or both axes. Aim along the
        // remaining path when visible so rounding cannot flick the body.
        if launch.has_motor()
            && launch.remaining == 0
            && shot.course.and_then(|c| c.observed_step).is_none()
        {
            if let Some(to) = target {
                let aim = (
                    (to.0 - shot.position.0).raw(),
                    (to.1 - shot.position.1).raw(),
                );
                if aim != (0, 0) {
                    shot.motion = Some(aim);
                }
            }
        }
        if launch.remaining > 0
            || shot.motion.is_none()
            || (launch.has_motor() && shot.motion == Some((0, 0)))
        {
            shot.motion = Some(bearing(launch.facing));
        }
        let lift = if rise == 0 {
            1.
        } else {
            ((f32::from(rise - launch.remaining) + phase) / f32::from(rise)).min(1.)
        };
        let lift_per_lepton = -yr_render::firing_offset(0, [0, 0, 1]).1;
        let peak = flight.peak(lift_per_lepton);
        // A smooth top joins vertical lift to the descending arc.
        let lift = lift * (2. - lift);
        let travelled = distance(launch.start, shot.position);
        let arc = |target: Option<Position>| {
            let remaining = target.map(|to| distance(shot.position, to));
            let fraction = remaining.map_or(1., |left| {
                if travelled == 0. {
                    1.
                } else {
                    left / (left + travelled)
                }
            });
            let mut offset = (
                start.0 * fraction,
                (start.1 + (peak - start.1) * lift) * fraction * (2. - fraction),
            );
            let mut ground_rise = 0.;
            if let Some(to) = target {
                let grid = self.sim.terrain();
                let from = elevation(grid, launch.start);
                let end = aloft(grid, to, shot.course.map_or(0, |c| c.end_altitude));
                offset.1 += grade(from, end, elevation(grid, shot.position), fraction);
                ground_rise = (end as f32 - from as f32) * HEIGHT_SCALE / lift_per_lepton;
            }
            let pitch = flight.angle(lift, travelled, remaining, ground_rise);
            let nose = if flight.pitch.is_some() {
                1. - fraction
            } else {
                0.
            };
            (offset, pitch, nose)
        };
        (shot.offset, shot.pitch, shot.nose_fraction) = arc(target);
        let Some(course) = shot.course else {
            return Some(());
        };
        let Some((previous, age)) = course.previous_arc else {
            return Some(());
        };
        // Sample both arcs at the same visible position. Shorten the
        // transition for a near hit so the nose still reaches it.
        let left = distance(shot.position, course.endpoint);
        let speed = step.map_or(0., |(x, y)| (x as f32).hypot(y as f32));
        let elapsed = f32::from(age) + phase;
        let duration = f32::from(super::history::ARC_TICKS).min(elapsed + left / speed.max(1.));
        if elapsed < duration {
            let t = elapsed / duration;
            let weight = t * t * (3. - 2. * t);
            let blend = |a: f32, b: f32| a + (b - a) * weight;
            let (offset, pitch, nose) = arc(Some(previous));
            shot.offset = (
                blend(offset.0, shot.offset.0),
                blend(offset.1, shot.offset.1),
            );
            shot.pitch = blend(f32::from(pitch), f32::from(shot.pitch)).round() as i8;
            shot.nose_fraction = blend(nose, shot.nose_fraction);
        }
        Some(())
    }

    /// Interpolate the launch displacement over connected visible segments.
    /// The last segment reaches the impact unshifted. Only frame-local
    /// copies get offsets, so a saved flight can be redrawn with fresh art.
    pub fn flight_layer(&self) -> (Vec<ProjectileFrame>, Vec<Trail>) {
        let height = |p| elevation(self.sim.terrain(), p);
        let mut trails = self.particles.trails.clone();
        let mut paths: Vec<Path> = Vec::new();
        let mut ends = BTreeMap::<Joint, Option<LineEnd>>::new();
        let mut legs = Vec::new();
        let tick = self.sim.tick();
        for (i, t) in trails.iter().enumerate() {
            if t.raised() {
                continue;
            }
            let (path, born) = if let Some(launch) = t.launch.and_then(|launch| {
                Path::from_launch(launch, &self.particle_sources.muzzles, t.source)
            }) {
                // A fading line carries the distance of the dropped
                // steps. Recover its age in constant-speed steps, so the
                // body does not skip ahead when the first segment expires.
                let step = distance(t.from, t.to);
                let prior = (launch.length / step).round() as u64;
                let born = t.born.checked_sub(prior);
                paths.push(launch);
                (Some(paths.len() - 1), born)
            } else if let Some(end) = ends.remove(&t.start().predecessor(&ends)).flatten() {
                (end.path, end.born)
            } else if self.animations.display_phase().is_some()
                && tick.saturating_sub(t.born) < LAUNCH_TICKS
                && t.shooter.is_some()
                && self.effect_history.fired_at(t.born, t.from)
            {
                // The observed ground line survives missing mount metadata.
                (None, Some(t.born))
            } else if t.born == tick && self.animations.display_phase().is_some() {
                // Even after the firing cue expires the last visible leg
                // can join a turn at ordinary cruising speed.
                (None, None)
            } else {
                continue;
            };
            if let Some(id) = path {
                let start = paths[id].length;
                paths[id].length += distance(t.from, t.to);
                paths[id].end = aloft(self.sim.terrain(), t.to, t.end_altitude);
                legs.push((i, id, start, paths[id].length));
            }
            // Two shots from the same launcher can still be ambiguous.
            ends.entry(t.next())
                .and_modify(|id| *id = None)
                .or_insert(Some(LineEnd {
                    trail: i,
                    path,
                    born,
                }));
        }
        let mut shots = Vec::new();
        for p in self.sim.projectiles() {
            let Some(mut shot) = self.projectile_frame(p) else {
                continue;
            };
            if p.launch.is_some() {
                shots.push(shot);
                continue;
            }
            let from = (p.x, p.y);
            let key = Joint(
                tick.saturating_add(1),
                shot.source,
                from,
                p.origin.map(|o| o.shooter),
            )
            .predecessor(&ends);
            if let Some((end, course)) = ends.remove(&key).flatten().zip(shot.course) {
                let launch = Some((
                    end.born.map_or(LAUNCH_TICKS + 1, |born| tick - born),
                    trails[end.trail].from,
                ));
                self.place_round(
                    p,
                    &mut shot,
                    (course.endpoint, course.end_altitude),
                    end.path.map(|id| &mut paths[id]),
                    Some(&mut trails[end.trail]),
                    launch,
                );
            }
            shots.push(shot);
        }
        for (i, id, start, end) in legs {
            let leg = &mut trails[i];
            let end = if leg.born == tick {
                paths[id].clipped.unwrap_or(end)
            } else {
                end
            };
            leg.offsets = [
                paths[id].offset(start, height(leg.from)),
                paths[id].offset(end, height(leg.to)),
            ];
            // A shot that arrived immediately has no surviving body to place.
            if leg.born == tick && start == 0. && leg.impact_target.is_some() {
                let (dx, dy) = self.release_shift(leg.shooter, leg.from);
                leg.offsets[0].0 += dx;
                leg.offsets[0].1 += dy;
            }
        }
        trails.retain(|t| t.from != t.to);
        (shots, trails)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn gun(mode: Option<u8>, secondary: bool) -> Gun {
        Gun {
            mode,
            secondary,
            elite: false,
        }
    }

    #[test]
    fn a_shot_ends_as_high_as_its_target_is_drawn() {
        let at = (Fix::from_int(3), Fix::from_int(4));
        for altitude in [0, 120, 1500] {
            let pixels = aloft(None, at, altitude) as f32 * HEIGHT_SCALE;
            assert!((pixels - yr_render::lift(altitude)).abs() < 0.05);
        }
        assert_eq!(aloft(None, at, -5), elevation(None, at));
    }

    #[test]
    fn firing_point_uses_the_resolved_image_and_exact_weapon_slot() {
        let ini = IniFile::parse("[VehicleTypes]\n0=A\n1=B\n[A]\nImage=BODY\nWeaponCount=3\nPrimary=W\nSecondary=S\nWeapon1=W\nWeapon3=T\n[B]\nImage=OTHER\nWeaponCount=1\nPrimary=S\nWeapon1=W\n[W]\nDamage=1\n[S]\nDamage=2\n[T]\nDamage=3\n");
        let art = IniFile::parse("[BODY]\nWeapon1FLH=256, 0, 0\nSecondaryFireFLH=0,-256,0\nWeapon3FLH=0,0,256\n[OTHER]\nWeapon1FLH=40,50,60\n");
        let rules = Rules::load(&ini, &art);
        let mut bank = Muzzles::default();
        bank.register(0, rules.techno("A").unwrap(), &rules, &art);
        bank.register(1, rules.techno("B").unwrap(), &rules, &art);
        let check = |slot, secondary, name, (x, y): (f32, f32)| {
            let (weapon, (dx, dy)) = bank
                .point(0, 64, gun(slot, secondary), false, [0; 2])
                .unwrap();
            assert_eq!(weapon, rules.weapons.get(name).unwrap().source_id());
            assert!((dx - x).abs() < 0.01 && (dy - y).abs() < 0.01);
        };
        check(None, false, "W", (30., 15.));
        check(Some(0), false, "W", (30., 15.));
        check(None, true, "S", (30., -15.));
        check(Some(2), false, "T", (0., -36.742));
        assert!(bank
            .point(0, 64, gun(Some(1), false), false, [0; 2])
            .is_none());
        assert!(bank
            .point(0, 64, gun(Some(0), true), false, [0; 2])
            .is_none());
        assert!(bank.point(1, 64, gun(None, false), false, [0; 2]).is_none());
    }

    #[test]
    fn a_charge_turret_muzzle_uses_the_weapon_one_point() {
        const RULES: &str = "[VehicleTypes]\n0=SREF\n[SREF]\nWeaponCount=1\n\
            Weapon1=Comet\nEliteWeapon1=SuperComet\nIsChargeTurret=yes\n\
            [Comet]\nDamage=100\nROF=100\nRange=10\nProjectile=LargeCometP\n\
            Warhead=CometWH\nIsLaser=true\n\
            [SuperComet]\nDamage=150\nROF=100\nRange=10\nProjectile=SuperCometP\n\
            Warhead=CometWH\nIsLaser=true\n\
            [LargeCometP]\nInviso=yes\n[SuperCometP]\nInviso=yes\n[CometWH]\n";
        let ini = IniFile::parse(RULES);
        let art = IniFile::parse(
            "[SREF]\nWeapon1FLH=48,0,184\nPrimaryFireFLH=999,999,999\n\
             SecondaryFireFLH=1,2,3\n",
        );
        let rules = Rules::load(&ini, &art);
        let mut bank = Muzzles::default();
        bank.register(0, rules.techno("SREF").unwrap(), &rules, &art);
        for (elite, name) in [(false, "Comet"), (true, "SuperComet")] {
            let gun = Gun {
                mode: Some(0),
                secondary: false,
                elite,
            };
            let (weapon, point) = bank.point(0, 64, gun, false, [0; 2]).unwrap();
            assert_eq!(weapon, rules.weapons.get(name).unwrap().source_id());
            let expected = yr_render::tilted_firing_offset(64, [48, 0, 184], [0; 2]);
            assert!(
                (point.0 - expected.0).abs() < 0.01 && (point.1 - expected.1).abs() < 0.01,
                "{point:?} != {expected:?}"
            );
            assert_eq!(
                bank.source(0, gun),
                Some(rules.weapons.get(name).unwrap().source_id())
            );
        }
        // There is no plain primary mount to borrow PrimaryFireFLH from.
        assert!(bank
            .point(
                0,
                64,
                Gun {
                    mode: None,
                    secondary: false,
                    elite: false,
                },
                false,
                [0; 2],
            )
            .is_none());
    }

    #[test]
    fn paired_muzzles_rotate_the_second_offset_in_model_coordinates() {
        let ini = IniFile::parse(
            "[VehicleTypes]\n0=A\n1=B\n[A]\nPrimary=W\n[B]\nSecondary=W\n[W]\nDamage=1",
        );
        let art = IniFile::parse("[A]\nPrimaryFireFLH=120,40,70\n[B]\nSecondaryFireFLH=10,15,-20\nSecondSpawnOffset=-60,2,3");
        let rules = Rules::load(&ini, &art);
        let mut bank = Muzzles::default();
        bank.register(0, rules.techno("A").unwrap(), &rules, &art);
        bank.register(1, rules.techno("B").unwrap(), &rules, &art);
        for facing in (0..=255).step_by(32) {
            for (kind, first, second) in [
                (0, [120, 40, 70], [120, -40, 70]),
                (1, [10, 15, -20], [-50, 17, -17]),
            ] {
                for (next, offset) in [(false, first), (true, second)] {
                    let (_, got) = bank
                        .point(kind, facing, gun(None, kind == 1), next, [0; 2])
                        .unwrap();
                    assert_eq!(got, yr_render::firing_offset(facing, offset));
                }
            }
        }
    }

    #[test]
    fn retail_line_launchers_use_their_own_slots_or_the_ground_anchor() {
        let dir = crate::retail_directory();
        if !dir.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let fs = yr_assets::AssetFs::open(&dir).unwrap();
        let ini = fs.read_ini("RULESMD.INI").unwrap();
        let art = fs.read_ini("ARTMD.INI").unwrap();
        let rules = Rules::load(&ini, &art);
        // Worked out by hand from each `Foundation`, `TurretAnimX` and
        // `TurretAnimY`: the canvas centre sits half a cell (15 pixels) above
        // the first cell, and each further cell moves the centre 30 across
        // and 15 down, half of that per side.
        let mounts = BTreeMap::from([
            ("NALASR", (0., -5.)),
            ("NASAM", (0., -15.)),
            ("GTGCAN", (3., -2.)),
            ("NAFLAK", (0., -13.)),
            ("YAGGUN", (0., 0.)),
            ("YAREFN", (-25., -15.)),
            ("CAOUTP", (-45., -38.5)),
            ("CAEAST02", (0., -75.)),
        ]);
        let mut bank = Muzzles::default();
        let mut checked = 0;
        for (kind, t) in rules.technos().enumerate() {
            let kind = u16::try_from(kind).unwrap();
            bank.register(kind, t, &rules, &art);
            let turret_mount = mounts.get(t.id.as_str()).copied();
            let found = yr_render::building_turret_mount(&fs, t);
            assert_eq!(found, turret_mount, "{} turret mount", t.id);
            bank.mount_turret(kind, found);
            let named = [
                (None, false, t.primary.as_ref(), "PrimaryFireFLH".to_owned()),
                (
                    None,
                    true,
                    t.secondary.as_ref(),
                    "SecondaryFireFLH".to_owned(),
                ),
            ];
            let numbered = t.weapons.iter().map(|(&n, id)| {
                (
                    Some(n),
                    false,
                    Some(id),
                    format!("Weapon{}FLH", u16::from(n) + 1),
                )
            });
            for (mode, secondary, name, field) in named.into_iter().chain(numbered) {
                let Some(weapon) = name.and_then(|id| rules.weapons.get(id)) else {
                    continue;
                };
                let sheet = weapon
                    .projectile
                    .as_ref()
                    .and_then(|id| rules.projectiles.get(id))
                    .and_then(|p| p.image.as_ref())
                    .and_then(|id| art.section(id));
                if sheet.and_then(|s| s.get_bool("UseLineTrail")) != Some(true) {
                    continue;
                }
                let field = if t.id == "FV" && field == "PrimaryFireFLH" {
                    "Weapon1FLH"
                } else {
                    &field
                };
                let offset = art.value(&t.image, field).map(|v| coordinates(v).unwrap());
                for facing in (0..=255u8).step_by(32) {
                    let expected = match (offset, turret_mount) {
                        (Some(p), Some((mx, my))) => {
                            let (x, y) = yr_render::firing_offset(facing, p);
                            Some((weapon.source_id(), (x + mx, y + my)))
                        }
                        (Some(p), None) => {
                            Some((weapon.source_id(), yr_render::firing_offset(facing, p)))
                        }
                        (None, Some(m)) => Some((weapon.source_id(), m)),
                        (None, None) => None,
                    };
                    assert_eq!(
                        bank.point(kind, facing, gun(mode, secondary), false, [0; 2]),
                        expected,
                        "{} {field} {} at {facing}",
                        t.id,
                        weapon.id
                    );
                }
                println!("{} {field} {} {offset:?}", t.id, weapon.id);
                checked += 1;
            }
        }
        assert!(checked >= 17, "only {checked} slots with line art");
    }

    #[test]
    fn elite_missile_mount_and_line_trail_keep_the_elite_source() {
        const RULES: &str = "[VehicleTypes]\n0=V3\n[V3]\nPrimary=Launch\nSpawns=Package\n\
            [AircraftTypes]\n0=Package\n[Package]\nMissileSpawn=yes\nSpeed=15\nImage=ROCKET\n\
            [Launch]\nSpawner=yes\nDamage=1\nROF=150\nRange=18\nProjectile=Order\nWarhead=Special\n\
            [Order]\nInviso=yes\n[General]\nPodRocketType=Package\nPodRocketDamage=200\n\
            PodRocketEliteDamage=400\n[CombatDamage]\nPodWarhead=WH\nPodEliteWarhead=EWH\n\
            [WH]\nCellSpread=1\n[EWH]\nCellSpread=2\n[Special]\n";
        const ART: &str = "[V3]\nPrimaryFireFLH=100,0,50\n[ROCKET]\nUseLineTrail=yes\n\
             LineTrailColor=255,0,0\nLineTrailColorDecrement=10\n";
        let ini = IniFile::parse(RULES);
        let art = IniFile::parse(ART);
        let rules = Rules::load(&ini, &art);
        let mut muzzles = Muzzles::default();
        muzzles.register(0, rules.techno("V3").unwrap(), &rules, &art);
        let weapon = rules.weapons.get("Launch").unwrap();
        let elite = weapon.source_id_for(true);
        assert_ne!(elite, weapon.source_id());
        let launch: yr_sim::Launch = serde_json::from_value(serde_json::json!({
            "kind": 0,
            "facing": 64,
            "start": [0, 0],
            "remaining": 0,
            "elite": true,
        }))
        .unwrap();
        let expected = yr_render::firing_offset(64, [100, 0, 50]);
        assert_ne!(expected.0, 0.);
        assert_eq!(muzzles.missile_mount(launch, elite, [0; 2]), expected);
        let trail = TrailLaunch {
            kind: 0,
            facing: 64,
            mode: None,
            secondary: false,
            elite: true,
            follow_up: false,
            travelled: 0.,
            height: 0,
            tilt: [0; 2],
        };
        let path = Path::from_launch(trail, &muzzles, elite).expect("elite line trail start");
        assert!((path.origin.0 - expected.0).abs() < 0.01);
        assert!((path.origin.1 - expected.1).abs() < 0.01);
    }

    #[test]
    fn malformed_points_do_not_move_art() {
        for input in [
            "",
            "1,2",
            "1,,2",
            "3.5,1,2",
            "1,2,3,4",
            "0,0,-32768",
            "4097,0,0",
            "1,1,999999999",
        ] {
            assert_eq!(coordinates(input), None, "{input}");
        }
    }
}
