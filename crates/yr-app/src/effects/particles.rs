//! Keep emission positions on the match clock, including steps without a draw.
use super::{
    history::History,
    muzzle::{aloft, distance, Gun, Muzzles},
    DamageSmoke, Joint, Trail, MAX_SMOKE, MAX_TRAILS,
};
use crate::visibility::Sight;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use yr_assets::AssetFs;
use yr_formats::IniFile;
use yr_render::{LineTrail, SmokeProfile};
use yr_rules::{Rules, TechnoKind};
use yr_sim::{Event, Fix};

mod raised;
use raised::MissilePoints;
mod rocking;
pub(crate) use rocking::{combine_tilt, MAX_POSE_TILT};
pub(super) use rocking::{level, valid_pose_tilt};
use rocking::{Blast, Rock, MAX_ROCKS};

const INVALID: &str = "invalid saved particle or vehicle impact history";
type Point = (Fix, Fix);
// Leave room in the u16 save block when smoke, lines and impacts are all full.
const MAX_LAUNCHES: usize = 128;

mod launch;
pub use launch::TrailLaunch;

#[derive(Default)]
struct Faded(BTreeMap<Joint, Option<TrailLaunch>>);

impl Faded {
    fn advance(&mut self, t: &Trail) {
        let key = t.next();
        let launch = t.launch.map(|mut launch| {
            launch.travelled += distance(t.from, t.to);
            launch
        });
        self.0
            .entry(key)
            .and_modify(|v| *v = None)
            .or_insert(launch);
    }

    fn attach(self, trails: &mut [Trail]) {
        if self.0.is_empty() {
            return;
        }

        // Neither a merge nor a fork identifies a unique continuation.
        let mut unique = BTreeMap::new();
        for (i, t) in trails.iter().enumerate() {
            let key = t.start().predecessor(&self.0);
            if let Some(Some(launch)) = self.0.get(&key) {
                unique
                    .entry(key)
                    .and_modify(|v| *v = None)
                    .or_insert(Some((i, *launch)));
            }
        }
        for (i, launch) in unique.into_values().flatten() {
            if !trails[i].raised() {
                trails[i].launch.get_or_insert(launch);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    Never,
    Driving,
    Always,
}

/// What slopes and blasts do to a voxel vehicle, by its `Locomotor`. Its
/// shadow lies on the slope in any case. ModEnc says that the original game
/// ignores `IsTilter`. See `docs/formats/vxl.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Handling {
    leans: When,
    rocks: When,
}

impl Handling {
    /// Nothing for sprites and for types that fly.
    fn for_vehicle(t: &yr_rules::TechnoType, ini: &IniFile, art: &IniFile) -> Option<Self> {
        if t.kind != TechnoKind::Vehicle {
            return None;
        }
        let section = ini.section(&t.id);
        let image = section
            .and_then(|s| s.get("Image"))
            .filter(|s| !s.is_empty())
            .unwrap_or(&t.image);
        let voxel = art
            .section(image)
            .and_then(|s| s.get_bool("Voxel"))
            .unwrap_or_else(|| t.art.as_ref().is_some_and(|a| a.voxel));
        if !voxel {
            return None;
        }
        const DRIVE: &str = "{4A582741-9839-11d1-B709-00A024DDAFD1}";
        const HOVER: &str = "{4A582742-9839-11d1-B709-00A024DDAFD1}";
        const TUNNEL: &str = "{4A582743-9839-11d1-B709-00A024DDAFD1}";
        const WALK: &str = "{4A582744-9839-11d1-B709-00A024DDAFD1}";
        const DROP_POD: &str = "{4A582745-9839-11d1-B709-00A024DDAFD1}";
        const FLY: &str = "{4A582746-9839-11d1-B709-00A024DDAFD1}";
        const TELEPORT: &str = "{4A582747-9839-11d1-B709-00A024DDAFD1}";
        const MECH: &str = "{55D141B8-DB94-11d1-AC98-006008055BB5}";
        const JUMPJET: &str = "{92612C46-F71F-11d1-AC9F-006008055BB5}";
        const SHIP: &str = "{2BEA74E1-7CCA-11d3-BE14-00104B62A16C}";
        const ROCKET: &str = "{B7B49766-E576-11d3-9BD9-00104B972FE8}";

        let loco = section
            .and_then(|s| s.get("Locomotor"))
            .map(str::trim)
            .unwrap_or(TELEPORT);
        let teleporter = section.and_then(|s| s.get_bool("Teleporter")) == Some(true);
        let is = |ids: &[&str]| ids.iter().any(|id| loco.eq_ignore_ascii_case(id));
        let (leans, rocks) = if is(&[DRIVE, TUNNEL, SHIP]) {
            (When::Always, When::Always)
        } else if is(&[HOVER]) {
            (When::Never, When::Always)
        } else if is(&[JUMPJET]) || is(&[MECH, WALK]) && !teleporter {
            (When::Never, When::Never)
        } else if is(&[FLY, DROP_POD, ROCKET]) {
            return None;
        } else if teleporter && !is(&[MECH, WALK]) {
            // A missing or unknown locomotor counts as Teleport.
            (When::Driving, When::Driving)
        } else {
            (When::Never, When::Driving)
        };
        Some(Self { leans, rocks })
    }
}

#[derive(Default)]
pub(crate) struct Sources {
    pub(crate) curtain: Option<PowerEffect>,
    pub(crate) deflect: Option<PowerEffect>,
    pub(crate) muzzles: super::muzzle::Muzzles,
    raised_lines: bool,
    pub(super) flights: BTreeMap<u64, super::muzzle::Flight>,
    weights: BTreeMap<u16, f64>,
    handling: BTreeMap<u16, Handling>,
    rockers: BTreeMap<u64, Blast>,
    reports: BTreeMap<u64, yr_render::ImpactList<String>>,
    fire_reports: BTreeMap<u64, String>,
    open_topped_flashes: BTreeMap<u64, String>,
    launch_sounds: BTreeMap<u64, String>,
    destruction: BTreeMap<u16, (u64, i64)>,
    direct: f64,
    smoke: BTreeMap<u16, SmokeProfile>,
    pub(super) trails: BTreeMap<u64, LineTrail>,
    beams: BTreeMap<u64, yr_render::BeamStyle>,
    /// Where on a firing Prism Tower the beams of its helpers arrive.
    prism_support: Option<(f32, f32)>,
    /// `(normal, damaged)` `Report=` cues for each building's `SpecialAnim`.
    wind_up_reports: BTreeMap<u16, (Option<String>, Option<String>)>,
    /// Impact `Report=` cue for an `Explodes=yes` type's `DeathWeapon` warhead.
    death_reports: BTreeMap<u16, String>,
    /// `[CombatDamage] ControlledAnimationType`.
    pub(crate) controlled_animation: Option<String>,
    /// `[CombatDamage] MindControlAttackLineFrames`.
    pub(crate) mind_line_frames: u64,
    /// The blast of a bomb: the `IvanWarhead` animation for `IvanDamage`.
    pub(crate) bomb: Option<PowerEffect>,
    /// `[CombatDamage] IvanIconFlickerRate`.
    pub(crate) bomb_flicker: u64,
    pub(crate) crates: yr_rules::CrateRules,
}

pub(crate) struct PowerEffect {
    pub name: String,
    pub report: Option<String>,
}

impl PowerEffect {
    fn new(name: Option<&str>, art: &IniFile) -> Option<Self> {
        let name = name?;
        let report = art
            .value(name, "Report")
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(str::to_owned);
        Some(Self {
            name: name.to_owned(),
            report,
        })
    }
}

impl Sources {
    /// Lean of the body and of the shadow in map axes, in 1/256 radians. The
    /// body adds `rock`, what a blast does to it at this moment.
    pub(crate) fn unit_tilts(
        &self,
        grid: Option<&yr_sim::TerrainGrid>,
        (kind, pos, altitude): (u16, (f32, f32), i32),
        driving: bool,
        rock: [i8; 2],
    ) -> ([i8; 2], [i8; 2]) {
        let Some(handling) = self.handling.get(&kind) else {
            return ([0; 2], [0; 2]);
        };
        let applies = |when| match when {
            When::Never => false,
            When::Driving => driving,
            When::Always => true,
        };
        let pick = |yes: bool, tilt| if yes { tilt } else { [0; 2] };
        let ground = crate::interaction::ground_slope_tilt(grid, pos);
        let lean = pick(altitude <= 0 && applies(handling.leans), ground);
        let rock = pick(applies(handling.rocks), rock);
        (combine_tilt(lean, rock), ground)
    }

    pub(crate) fn beam(&self, source: u64) -> Option<yr_render::BeamStyle> {
        self.beams.get(&source).copied()
    }

    pub(crate) fn open_topped_flash(&self, source: u64) -> Option<&str> {
        self.open_topped_flashes.get(&source).map(String::as_str)
    }

    /// Screen offset of the end of a beam from a helping Prism Tower.
    pub(crate) fn prism_support(&self) -> (f32, f32) {
        self.prism_support.unwrap_or_default()
    }

    pub(crate) fn launch_sound(&self, source: u64) -> Option<&str> {
        self.launch_sounds.get(&source).map(String::as_str)
    }

    pub(crate) fn impact_report(&self, origin: yr_sim::ShotOrigin) -> Option<&str> {
        self.reports
            .get(&origin.weapon?)?
            .get(origin.damage)
            .map(String::as_str)
    }

    /// The weapon's own `Report=`, which split shots play at their target.
    pub(crate) fn weapon_report(&self, origin: yr_sim::ShotOrigin) -> Option<&str> {
        self.fire_reports.get(&origin.weapon?).map(String::as_str)
    }

    pub(crate) fn register_wind_up_report(
        &mut self,
        kind: u16,
        t: &yr_rules::TechnoType,
        art: &IniFile,
    ) {
        if t.kind != TechnoKind::Building {
            return;
        }
        let Some(section) = t.art.as_ref().and_then(|a| art.section(&a.section)) else {
            return;
        };
        let report = |key: &str| {
            let anim = section.get(key)?;
            let name = art.value(anim, "Report")?.trim();
            (!name.is_empty() && name.len() <= 128).then(|| name.to_owned())
        };
        let normal = report("SpecialAnim");
        let damaged = report("SpecialAnimDamaged");
        if normal.is_some() || damaged.is_some() {
            self.wind_up_reports.insert(kind, (normal, damaged));
        }
    }

    pub(crate) fn wind_up_report(&self, kind: u16, damaged: bool) -> Option<&str> {
        let (normal, broken) = self.wind_up_reports.get(&kind)?;
        if damaged {
            broken.as_deref().or(normal.as_deref())
        } else {
            normal.as_deref()
        }
    }

    pub(crate) fn death_weapon_report(&self, kind: u16) -> Option<&str> {
        self.death_reports.get(&kind).map(String::as_str)
    }

    pub(crate) fn trail(
        &self,
        source: u64,
        shooter: Option<u32>,
        from: Point,
        to: Point,
        born: u64,
    ) -> Option<Trail> {
        if from == to {
            return None;
        }
        Some(Trail {
            impact_target: None,
            end_altitude: 0,
            shooter,
            launch: None,
            offsets: Default::default(),
            source,
            from,
            to,
            born,
            style: *self.trails.get(&source)?,
        })
    }

    pub(crate) fn load(
        fs: &AssetFs,
        rules: &Rules,
        ini: &IniFile,
        art: &IniFile,
        kinds: &[String],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut out = Self {
            curtain: PowerEffect::new(rules.globals.iron_curtain_invoke_anim.as_deref(), art),
            deflect: PowerEffect::new(rules.globals.weapon_nullify_anim.as_deref(), art),
            direct: ini
                .section("AudioVisual")
                .and_then(|s| s.get_f64("DirectRockingCoefficient"))
                .filter(|v| v.is_finite() && *v >= 0.)
                .unwrap_or(1.),
            prism_support: (rules.globals.prism_support_height)
                .and_then(|height| i16::try_from(height).ok())
                .filter(|height| height.unsigned_abs() <= 4096)
                .map(|height| yr_render::firing_offset(0, [0, 0, height])),
            controlled_animation: rules.globals.controlled_animation_type.clone(),
            mind_line_frames: (rules.globals.mind_control_attack_line_frames)
                .and_then(|frames| u64::try_from(frames).ok())
                .unwrap_or(0),
            bomb: (rules.globals.ivan_warhead.as_deref())
                .zip(rules.globals.ivan_damage)
                .and_then(|(warhead, damage)| {
                    let names = yr_render::ImpactList::load(ini.section(warhead)?, Some)?;
                    PowerEffect::new(names.get(damage).copied(), art)
                }),
            bomb_flicker: (rules.globals.ivan_icon_flicker_rate)
                .and_then(|frames| u64::try_from(frames).ok())
                .unwrap_or(0),
            crates: rules.crates.clone(),
            ..Self::default()
        };
        for (i, id) in kinds.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Particle setup cancelled".into());
            }
            if let (Ok(kind), Some(t)) = (u16::try_from(i), rules.techno(id)) {
                out.muzzles.register(kind, t, rules, art);
                out.muzzles
                    .mount_turret(kind, yr_render::building_turret_mount(fs, t));
                if let Some(blast) = rocking::destruction(t, ini, rules) {
                    out.destruction.insert(kind, blast);
                }
                out.register_wind_up_report(kind, t, art);
                if t.explodes == Some(true) {
                    if let Some(report) = t
                        .death_weapon
                        .as_deref()
                        .and_then(|w| rules.weapons.get(w))
                        .and_then(|w| {
                            let damage = w.damage.filter(|&d| d > 0)?;
                            let scaled = t
                                .death_weapon_damage_modifier
                                .unwrap_or(yr_rules::Decimal::ONE)
                                .mul_int(damage);
                            let wh = ini.section(w.impact_warhead()?)?;
                            yr_render::ImpactList::load(wh, |name| {
                                let report = art.value(name, "Report")?.trim();
                                (!report.is_empty() && report.len() <= 128)
                                    .then(|| report.to_owned())
                            })?
                            .get(scaled)
                            .cloned()
                        })
                    {
                        out.death_reports.insert(kind, report);
                    }
                }
            }
            if let Some(t) = rules.techno(id).filter(|t| t.kind == TechnoKind::Vehicle) {
                if let Ok(kind) = u16::try_from(i) {
                    if let Some(handling) = Handling::for_vehicle(t, ini, art) {
                        out.handling.insert(kind, handling);
                        // A weight of -1 switches rocking off.
                        let weight = ini.section(id).and_then(|s| s.get_f64("Weight"));
                        if handling.rocks != When::Never && weight != Some(-1.) {
                            let weight = weight.filter(|v| v.is_finite() && *v > 0.);
                            out.weights.insert(kind, weight.unwrap_or(1.));
                        }
                    }
                    if let Some(profile) = SmokeProfile::load(fs, ini, id) {
                        out.smoke.insert(kind, profile);
                    }
                }
            }
        }
        let palette = fs.read("PALETTE.PAL").and_then(yr_formats::Palette::parse);
        for (i, w) in rules.weapons.iter().enumerate() {
            if i.is_multiple_of(64) && cancelled() {
                return Err("Particle setup cancelled".into());
            }
            for elite in [false, true] {
                if elite && !w.has_elite_missile() {
                    continue;
                }
                let source = w.source_id_for(elite);
                if !rules
                    .weapon_for_source(source)
                    .is_some_and(|(found, flag)| std::ptr::eq(found, w) && flag == elite)
                {
                    continue;
                }
                if let Some(flight) = &w.missile {
                    if let Some(name) = ini
                        .value(&flight.aircraft, "AuxSound1")
                        .map(str::trim)
                        .filter(|name| !name.is_empty() && name.len() <= 128)
                    {
                        out.launch_sounds.insert(source, name.to_owned());
                    }
                    out.flights
                        .insert(source, super::muzzle::Flight::new(flight));
                }
                // The payload can differ from the invisible launcher order.
                if let Some(reports) = w
                    .impact_warhead_for(elite)
                    .and_then(|id| ini.section(id))
                    .and_then(|wh| {
                        yr_render::ImpactList::load(wh, |name| {
                            let report = art.value(name, "Report")?.trim();
                            (!report.is_empty() && report.len() <= 128).then(|| report.to_owned())
                        })
                    })
                {
                    out.reports.insert(source, reports);
                }
                if let Some(blast) = Blast::load(w, ini, rules, elite) {
                    out.rockers.insert(source, blast);
                }
                if let Some(style) = LineTrail::for_weapon(rules, art, w) {
                    out.raised_lines |= w.missile.is_some();
                    out.trails.insert(source, style);
                }
                if !elite {
                    if let Some(name) = w.report.first().filter(|n| !n.is_empty()) {
                        out.fire_reports.insert(source, name.clone());
                    }
                    if let Some(anim) = w.open_topped_anim.as_deref().filter(|n| !n.is_empty()) {
                        out.open_topped_flashes.insert(source, anim.to_owned());
                    }
                    if let Some(style) =
                        yr_render::BeamStyle::for_weapon(rules, ini, w, palette.as_ref())
                    {
                        out.beams.insert(source, style);
                    }
                }
            }
        }
        out.destruction
            .retain(|_, (key, _)| out.rockers.contains_key(key));
        Ok(out)
    }
}

#[derive(Default)]
pub struct Particles {
    pub smoke: Vec<DamageSmoke>,
    pub trails: Vec<Trail>,
    rocks: BTreeMap<u32, Rock>,
    last_tick: Option<u64>,
}

pub(super) fn valid_point((x, y): Point) -> bool {
    u16::try_from(x.to_int_floor()).is_ok() && u16::try_from(y.to_int_floor()).is_ok()
}

fn visible(sight: Sight<'_>, p: Point) -> bool {
    valid_point(p) && sight.point(p.0, p.1)
}

impl Particles {
    #[cfg(test)]
    pub(crate) fn update(&mut self, sources: &Sources, sight: Sight<'_>, events: &[Event]) {
        self.update_with_missiles(
            sources,
            sight,
            events,
            &MissilePoints::default(),
            &MissilePoints::default(),
        );
    }

    pub(crate) fn update_with_missiles(
        &mut self,
        sources: &Sources,
        sight: Sight<'_>,
        events: &[Event],
        before: &MissilePoints,
        after: &MissilePoints,
    ) {
        let tick = sight.sim.tick();
        if self.last_tick == Some(tick) {
            return;
        }
        self.last_tick = Some(tick);
        self.update_rocking(sources, sight, events);
        self.smoke.retain(|p| {
            tick.checked_sub(p.born).is_some_and(|age| {
                sources
                    .smoke
                    .get(&p.kind)
                    .is_some_and(|profile| profile.alive(age))
            }) && visible(sight, (p.x, p.y))
        });
        let mut faded = Faded::default();
        let mut used = 0;
        self.trails.retain(|t| {
            if !visible(sight, t.from) || !visible(sight, t.to) {
                return false;
            }
            if t.color(tick).is_some() {
                used += t.slots();
                return true;
            }
            faded.advance(t);
            false
        });
        for unit in sight.sim.units().iter().filter(|u| u.hp < u.max_hp) {
            let Some(profile) = sources.smoke.get(&unit.kind) else {
                continue;
            };
            if !profile.emits(unit.hp, unit.max_hp, tick)
                || !visible(sight, (unit.x, unit.y))
                || sight.concealed(unit.id)
                || self.smoke.iter().filter(|p| p.emitter == unit.id).count() >= profile.spec.cap
            {
                continue;
            }
            if self.smoke.len() == MAX_SMOKE {
                self.smoke.remove(0);
            }
            self.smoke.push(DamageSmoke {
                emitter: unit.id,
                kind: unit.kind,
                particle: profile.spec.particle.clone(),
                x: unit.x,
                y: unit.y,
                born: tick,
            });
        }
        for event in events {
            let Event::ProjectileMoved {
                from,
                to,
                origin:
                    Some(yr_sim::ShotOrigin {
                        weapon: Some(source),
                        shooter,
                        ..
                    }),
            } = *event
            else {
                continue;
            };
            let Some(mut trail) = sources.trail(source, Some(shooter), from, to, tick) else {
                continue;
            };
            if !visible(sight, from) || !visible(sight, to) {
                continue;
            }
            if sources.raised_lines
                && sources.flights.contains_key(&source)
                && !trail.place_missile_line(sources, sight.sim.terrain(), before, after)
            {
                continue;
            }
            used += trail.slots();
            while used > MAX_TRAILS {
                let dropped = self.trails.remove(0);
                used -= dropped.slots();
                if dropped.born < tick {
                    faded.advance(&dropped);
                }
            }
            self.trails.push(trail);
        }
        faded.attach(&mut self.trails);
        self.mark_arrivals(tick, Some(sight), events);
    }

    /// Two rounds can arrive together, even from the same launcher.
    /// Match the whole last leg and leave ambiguous segments at their site.
    fn mark_arrivals(&mut self, tick: u64, sight: Option<Sight<'_>>, events: &[Event]) {
        if self.trails.last().is_none_or(|t| t.born != tick)
            || !events.iter().any(|e| {
                matches!(
                    e,
                    Event::Impact {
                        flight_from: Some(_),
                        ..
                    }
                )
            })
        {
            return;
        }
        let mut legs = BTreeMap::new();
        for (i, trail) in self
            .trails
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, t)| t.born == tick)
        {
            let key = (trail.shooter, trail.source, trail.from, trail.to);
            legs.entry(key).and_modify(|v| *v = None).or_insert(Some(i));
        }
        for event in events {
            if let Event::Impact {
                target,
                x,
                y,
                flight_from: Some(from),
                origin:
                    Some(yr_sim::ShotOrigin {
                        shooter,
                        weapon: Some(source),
                        ..
                    }),
            } = *event
            {
                let key = (Some(shooter), source, from, (x, y));
                if let Some(Some(i)) = legs.get(&key) {
                    self.trails[*i].impact_target = Some(target);
                    if target != 0 {
                        if let Some(sight) = sight {
                            let units = sight.sim.units();
                            if let Ok(u) = units.binary_search_by_key(&target, |u| u.id) {
                                self.trails[*i].end_altitude = sight.altitude(&units[u]);
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn remember_launches(
        &mut self,
        history: &History,
        sources: &Sources,
        grid: Option<&yr_sim::TerrainGrid>,
        since: u64,
    ) {
        let mut count = self.trails.iter().filter(|t| t.launch.is_some()).count();
        for t in self.trails.iter_mut().rev().take_while(|t| t.born >= since) {
            if count == MAX_LAUNCHES {
                break;
            }
            if t.launch.is_none() && !t.raised() {
                t.launch = history.trail_launch(&sources.muzzles, t, grid);
                count += usize::from(t.launch.is_some());
            }
        }
    }

    pub(crate) fn encode(&self, sight: Sight<'_>) -> Result<Vec<u8>, String> {
        if self.last_tick != Some(sight.sim.tick())
            || (self.smoke.is_empty() && self.trails.is_empty() && self.rocks.is_empty())
        {
            return Ok(Vec::new());
        }
        let smoke = self
            .smoke
            .iter()
            .filter(|p| visible(sight, (p.x, p.y)))
            .map(|p| Puff(p.born, p.emitter, p.kind, (p.x, p.y)))
            .collect::<Vec<_>>();
        let mut previous = 0;
        let trails = self
            .trails
            .iter()
            .filter(|t| visible(sight, t.from) && visible(sight, t.to))
            .map(|t| {
                let start = match t.shooter {
                    Some(id) if t.raised() => Emission::Raised(
                        t.born.checked_sub(previous).ok_or(INVALID)?,
                        id,
                        t.offsets,
                    ),
                    Some(id) if t.end_altitude > 0 => Emission::AirEnd(
                        t.born.checked_sub(previous).ok_or(INVALID)?,
                        id,
                        t.end_altitude,
                    ),
                    Some(id) => Emission::Shot(t.born.checked_sub(previous).ok_or(INVALID)?, id),
                    None => Emission::Legacy(t.born),
                };
                previous = t.born;
                Ok(Segment(start, t.source, t.from, t.to, t.launch))
            })
            .collect::<Result<Vec<_>, &str>>()?;
        let rocks: Vec<_> = self
            .rocks
            .values()
            .copied()
            .filter(|r| r.visible(sight))
            .collect();
        if smoke.is_empty() && trails.is_empty() && rocks.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::to_vec(&Saved(smoke, trails, rocks)).map_err(|e| e.to_string())
    }

    pub(crate) fn decode(
        bytes: &[u8],
        sources: &Sources,
        sight: Sight<'_>,
        kinds: usize,
    ) -> Result<Self, String> {
        let mut out = Self::default();
        if bytes.is_empty() {
            return Ok(out);
        }
        let Saved(smoke, trails, rocks) = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if smoke.len() > MAX_SMOKE
            || trails.len() > MAX_TRAILS
            || rocks.len() > MAX_ROCKS
            || (smoke.is_empty() && trails.is_empty() && rocks.is_empty())
        {
            return Err(INVALID.into());
        }
        let tick = sight.sim.tick();
        let mut last = (0, 0);
        let mut counts = BTreeMap::new();
        for Puff(born, emitter, kind, (x, y)) in smoke {
            if born == 0
                || born > tick
                || (born, emitter) <= last
                || emitter == 0
                || emitter >= sight.sim.next_id_peek()
                || usize::from(kind) >= kinds
                || !valid_point((x, y))
            {
                return Err(INVALID.into());
            }
            last = (born, emitter);
            let Some(profile) = sources.smoke.get(&kind) else {
                continue;
            };
            let count = counts.entry(emitter).or_insert(0);
            if *count >= profile.spec.cap
                || !profile.alive(tick - born)
                || !born.is_multiple_of(profile.spec.interval)
                || !visible(sight, (x, y))
            {
                continue;
            }
            *count += 1;
            out.smoke.push(DamageSmoke {
                born,
                emitter,
                kind,
                x,
                y,
                particle: profile.spec.particle.clone(),
            });
        }
        let mut last = 0u64;
        let mut launches = 0;
        let mut used = trails.len();
        for Segment(start, source, from, to, launch) in trails {
            let mut offsets = [(0., 0.); 2];
            let mut end_altitude = 0;
            if let Emission::Raised(_, _, points) = start {
                used += 1;
                if used > MAX_TRAILS || launch.is_some() || !raised::valid(points) {
                    return Err(INVALID.into());
                }
                offsets = points;
            }
            let (born, shooter) = match start {
                Emission::Legacy(born) => (born, None),
                Emission::Shot(delta, id) | Emission::Raised(delta, id, _) => {
                    if id == 0 || id >= sight.sim.next_id_peek() || (last != 0 && delta >= 255) {
                        return Err(INVALID.into());
                    }
                    (last.checked_add(delta).ok_or(INVALID)?, Some(id))
                }
                Emission::AirEnd(delta, id, alt) => {
                    if id == 0
                        || id >= sight.sim.next_id_peek()
                        || (last != 0 && delta >= 255)
                        || !(1..=10_000).contains(&alt)
                    {
                        return Err(INVALID.into());
                    }
                    end_altitude = alt;
                    (last.checked_add(delta).ok_or(INVALID)?, Some(id))
                }
            };
            if let Some(record) = launch {
                let TrailLaunch {
                    kind,
                    mode,
                    secondary,
                    elite,
                    travelled,
                    ..
                } = record;
                launches += 1;
                if !record.valid_pose() || launches > MAX_LAUNCHES
                    || usize::from(kind) >= kinds
                    || (secondary && mode.is_some())
                    || (elite && !sight.sim.arms_elites())
                    || !travelled.is_finite()
                    || travelled < 0.
                    // The largest legal single step spans the diagonal of
                    // the entire u16 cell domain, in 256ths of a cell.
                    || travelled > born.saturating_sub(1) as f32 * 24_000_000.
                {
                    return Err(INVALID.into());
                }
            }
            if born == 0
                || born > tick
                || born < last
                || from == to
                || !valid_point(from)
                || !valid_point(to)
            {
                return Err(INVALID.into());
            }
            last = born;
            let Some(mut trail) = sources.trail(source, shooter, from, to, born) else {
                continue;
            };
            if trail.color(tick).is_some() && visible(sight, from) && visible(sight, to) {
                if sources.flights.contains_key(&source) {
                    trail.offsets = offsets;
                }
                trail.end_altitude = end_altitude;
                trail.launch = launch.filter(|a| a.matches(&sources.muzzles, source));
                out.trails.push(trail);
            }
        }
        let mut previous = 0;
        for rock in rocks {
            if rock.id <= previous {
                return Err(INVALID.into());
            }
            previous = rock.id;
            if rock.restore(sources, sight)? {
                out.rocks.insert(rock.id, rock);
            }
        }
        out.last_tick = Some(tick);
        Ok(out)
    }
}

// Only the emission data travels with the save. The installed rules and art
// supply the particle names, colours, fade rates and lifetimes on load.
#[derive(Serialize, Deserialize)]
struct Saved(
    Vec<Puff>,
    Vec<Segment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] Vec<Rock>,
);
#[derive(Serialize, Deserialize)]
struct Puff(u64, u32, u16, Point);
// New records give the tick advance since the previous visible segment,
// starting from zero. After the first record it always fits in one byte
// because every line has faded by age 255.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Emission {
    Legacy(u64),
    Shot(u64, u32),
    Raised(u64, u32, [(f32, f32); 2]),
    AirEnd(u64, u32, i32),
}

#[derive(Serialize, Deserialize)]
struct Segment(
    Emission,
    u64,
    Point,
    Point,
    #[serde(default, skip_serializing_if = "Option::is_none")] Option<TrailLaunch>,
);

#[cfg(test)]
mod tests;
