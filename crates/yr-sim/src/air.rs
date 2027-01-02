//! Fixed-wing aircraft, helipads, docking, ammunition reload and crashes (#1851).
//!
//! `Loco::Fly` units with an entry in `Air::flyers` carry a `Flight` state.
//! Older saves omit both `Sim::air` and `Unit::flight`, keeping their prior
//! bytes, hashes and movement. All maths stay in fixed point (`Fix`) and all
//! iteration follows ascending unit, building and dock slot order.

use crate::{
    blast::Profile,
    combat::types,
    hash::Hasher,
    native,
    save::{point, require, SaveError},
    terrain::Loco,
    walls, Building, Event, Fix, ShotOrigin, Sim, Unit, UnitSpec, OWNER_NEUTRAL,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use yr_rules::{Decimal, Rules, TechnoKind};

const MAX_DOCKS: usize = 64;
const MAX_OFFSET_LEPTONS: i32 = 32_768;
const MAX_AMMO: u16 = 1_000;
const MAX_RELOAD_TICKS: u32 = 100_000;
pub(crate) const MAX_FLIGHT_LEVEL: i32 = 10_000;
const DEFAULT_FLIGHT_LEVEL: i32 = 1_500;
const MAX_ROT: u8 = 127;
const DEFAULT_ROT: u8 = 3;
const MAX_REPAIR_STEP: i32 = 1_000;
/// Unmeasured slowdown multiplier relative to `[General] RepairRate=` so pad
/// repair is slower than a Service Depot.
const DOCK_REPAIR_SLOWDOWN: u64 = 4;

/// Unmeasured vertical climb rate for fixed-wing VTOL takeoff (leptons/tick).
pub(crate) const CLIMB_STEP: i32 = 100;
/// Unmeasured vertical descent rate for landing on a pad (leptons/tick).
pub(crate) const DESCENT_STEP: i32 = 100;
/// Unmeasured vertical fall rate for a crashing aircraft (leptons/tick).
pub(crate) const CRASH_DESCENT_STEP: i32 = 75;

/// Fixed-wing step distance in leptons/tick, matching the measured vehicle
/// timing scale (`(stored * 4 + 12) / 25`, 57 leptons/tick for `Speed=14`).
pub(crate) fn air_step_speed(speed: Fix) -> i32 {
    let stored = i64::from(speed.raw());
    if stored <= 0 {
        return 0;
    }
    ((stored * 4 + 12) / 25).max(1) as i32
}

/// Natural turning radius in leptons for `step` leptons/tick and `rot`
/// heading units/tick (`256 / (2 * pi) ~= 41`).
fn turn_radius(step: i32, rot: u8) -> i32 {
    let r = i64::from(step.max(1)) * 41 / i64::from(rot.max(1));
    (r as i32).max(256)
}

fn angle_diff(a: u8, b: u8) -> u8 {
    let d = b.wrapping_sub(a);
    d.min(d.wrapping_neg())
}

fn step_forward(
    pos: (Fix, Fix),
    facing: u8,
    step: i32,
    terrain: Option<&crate::TerrainGrid>,
) -> (Fix, Fix) {
    let (vx, vy) = facing_vec(facing);
    let move_axis = |v: i32| -> i32 {
        let prod = i64::from(step) * i64::from(v);
        if prod >= 0 {
            ((prod + 128) / 256) as i32
        } else {
            ((prod - 128) / 256) as i32
        }
    };
    let nx = Fix::from_raw(pos.0.raw().saturating_add(move_axis(vx)));
    let ny = Fix::from_raw(pos.1.raw().saturating_add(move_axis(vy)));
    if let Some(grid) = terrain {
        let (ox, oy) = grid.origin();
        let min_x = Fix::from_int(ox).raw();
        let min_y = Fix::from_int(oy).raw();
        let max_x = (Fix::from_int(ox + grid.width() as i32) - Fix::from_raw(1)).raw();
        let max_y = (Fix::from_int(oy + grid.height() as i32) - Fix::from_raw(1)).raw();
        (
            Fix::from_raw(nx.raw().clamp(min_x, max_x)),
            Fix::from_raw(ny.raw().clamp(min_y, max_y)),
        )
    } else {
        (nx, ny)
    }
}

fn steer_toward_point(
    facing: u8,
    pos: (Fix, Fix),
    dest: (Fix, Fix),
    step: i32,
    rot: u8,
    teardrop: bool,
) -> u8 {
    let dx = (dest.0 - pos.0).raw();
    let dy = (dest.1 - pos.1).raw();
    if dx == 0 && dy == 0 {
        return facing;
    }
    let bearing = native::facing(dx, dy);
    let err = angle_diff(facing, bearing);
    if teardrop && err > 16 {
        let r_eff = i64::from(turn_radius(step, rot) + 128);
        let sin_256 = i64::from(QUARTER_SIN[usize::from(err.min(128 - err))]);
        let dist2 = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
        let threshold = 2 * r_eff * sin_256;
        if dist2.saturating_mul(65_536) < threshold.saturating_mul(threshold) {
            return facing;
        }
    }
    crate::aim::heading_step(facing, bearing, rot)
}

/// Fixed-point sine for headings 0..=64 (0..=90 deg), scaled by 256.
const QUARTER_SIN: [i32; 65] = [
    0, 6, 13, 19, 25, 31, 38, 44, 50, 56, 62, 68, 74, 80, 86, 92, 98, 104, 109, 115, 121, 126, 132,
    137, 142, 147, 152, 157, 162, 167, 172, 177, 181, 185, 190, 194, 198, 202, 206, 209, 213, 216,
    220, 223, 226, 229, 231, 234, 237, 239, 241, 243, 245, 247, 248, 250, 251, 252, 253, 254, 255,
    255, 256, 256, 256,
];

/// Direction vector scaled by 256 matching `native::facing` (0 = -y, 64 = +x).
fn facing_vec(facing: u8) -> (i32, i32) {
    let q = facing / 64;
    let r = usize::from(facing % 64);
    let s = QUARTER_SIN[r];
    let c = QUARTER_SIN[64 - r];
    match q {
        0 => (s, -c),
        1 => (c, s),
        2 => (-s, c),
        _ => (-c, -s),
    }
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_i8(v: &i8) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !v
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pad {
    /// Lepton offsets `(dx, dy)` from the building centre for slots `0..len`.
    pub docks: Vec<(i32, i32)>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reloads: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Flyer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ammo: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_ammo: Option<u16>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub reload_ticks: u32,
    pub flight_level: i32,
    pub rot: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    pub airport_bound: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub fighter: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub landable: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub manual_reload: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub prevent_attack_move: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_passive_acquire: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ammo_pips: bool,
    /// Sorted matching pad building kinds from `Dock=`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub docks: Vec<u16>,
    /// Crash weapon profile (from `DeathWeapon`, else `Primary`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crash: Option<Profile>,
    /// Elite crash weapon profile when `DeathWeapon` is unset and `ElitePrimary` exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elite_crash: Option<Profile>,
}

impl Flyer {
    pub(crate) fn starting_ammo(&self) -> u16 {
        let Some(max) = self.max_ammo else {
            return 0;
        };
        match self.initial_ammo {
            Some(init) => init.min(max),
            None => max,
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Air {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub flyers: BTreeMap<u16, Flyer>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pads: BTreeMap<u16, Pad>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pad_aircraft: BTreeSet<u16>,
    /// Hit points healed per free dock repair interval on `UnitReload=yes` pads.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub repair_step: i32,
    /// Ticks between dock repair steps (unmeasured slowdown over `RepairRate`).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub repair_ticks: u32,
}

/// Live flight state for an aircraft unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    /// Rounds remaining. Zero when empty or for unlimited-ammo flyers.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub ammo: u16,
    /// Ticks remaining until one round reloads on a reloading pad.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub reload_left: u32,
    /// Ticks remaining until one free repair step while docked and damaged.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub repair_left: u32,
    /// Altitude above ground in leptons. Zero when docked or at impact.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub altitude: i32,
    /// Reserved `(pad_building_id, slot)` while alive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<(u32, u8)>,
    /// True once this aircraft belongs to a pad network (produced or docked).
    /// Prevents padless map props from crashing on tick 0.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pad_bound: bool,
    pub phase: FlightPhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlightPhase {
    Docked {
        pad: u32,
        slot: u8,
    },
    TakingOff,
    Airborne,
    Circling {
        centre: (Fix, Fix),
    },
    Returning {
        pad: u32,
        slot: u8,
    },
    Landing {
        pad: u32,
        slot: u8,
    },
    Falling {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        killer: Option<u32>,
        #[serde(default, skip_serializing_if = "is_zero_i8")]
        curve: i8,
    },
}

fn reload_ticks_from_rules(rules: &Rules) -> u32 {
    rules
        .globals
        .reload_rate
        .and_then(|rate| u64::try_from(rate.units()).ok())
        .and_then(|units| units.checked_mul(60 * 15))
        .and_then(|scaled| u32::try_from(scaled.div_ceil(1_000_000)).ok())
        .filter(|&ticks| (1..=MAX_RELOAD_TICKS).contains(&ticks))
        .unwrap_or(0)
}

fn dock_repair_from_rules(rules: &Rules) -> (i32, u32) {
    let step = rules
        .globals
        .repair_step
        .and_then(|s| i32::try_from(s).ok())
        .filter(|&s| (1..=MAX_REPAIR_STEP).contains(&s))
        .unwrap_or(0);
    let ticks = rules
        .globals
        .repair_rate
        .and_then(|rate| u64::try_from(rate.units()).ok())
        .and_then(|units| units.checked_mul(60 * 15 * DOCK_REPAIR_SLOWDOWN))
        .and_then(|scaled| u32::try_from(scaled.div_ceil(1_000_000)).ok())
        .filter(|&t| (1..=MAX_RELOAD_TICKS).contains(&t))
        .unwrap_or(0);
    if step > 0 && ticks > 0 {
        (step, ticks)
    } else {
        (0, 0)
    }
}

fn bounded_flight_level(value: Option<i64>) -> Option<i32> {
    value
        .and_then(|v| i32::try_from(v).ok())
        .filter(|&v| (1..=MAX_FLIGHT_LEVEL).contains(&v))
}

fn pad_point(b: &Building, pad: &Pad, slot: u8) -> (Fix, Fix) {
    let (cx, cy) = b.centre();
    let (dx, dy) = pad.docks.get(usize::from(slot)).copied().unwrap_or((0, 0));
    (cx + Fix::from_raw(dx), cy + Fix::from_raw(dy))
}

impl Air {
    pub(crate) fn empty(&self) -> bool {
        self.flyers.is_empty() && self.pads.is_empty() && self.pad_aircraft.is_empty()
    }

    pub(crate) fn load(kinds: &[String], rules: &Rules) -> Self {
        let resolved = types(kinds, rules);
        let mut pads = BTreeMap::new();
        let mut pad_ids_by_name: BTreeMap<String, u16> = BTreeMap::new();
        for &(kind, t) in &resolved {
            if t.kind != TechnoKind::Building || t.helipad != Some(true) {
                continue;
            }
            let count = t
                .number_of_docks
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0)
                .min(MAX_DOCKS);
            if count == 0 {
                continue;
            }
            let mut docks = Vec::with_capacity(count);
            for slot in 0..count {
                let offset = t
                    .art
                    .as_ref()
                    .and_then(|a| a.docking_offsets.get(&(slot as u8)).copied())
                    .filter(|&(x, y, _)| {
                        x.checked_abs().is_some_and(|a| a <= MAX_OFFSET_LEPTONS)
                            && y.checked_abs().is_some_and(|a| a <= MAX_OFFSET_LEPTONS)
                    })
                    .map_or((0, 0), |(x, y, _)| (x, y));
                docks.push(offset);
            }
            pads.insert(
                kind,
                Pad {
                    docks,
                    reloads: t.unit_reload == Some(true),
                },
            );
            pad_ids_by_name.insert(t.id.to_ascii_uppercase(), kind);
        }

        let default_flight_level =
            bounded_flight_level(rules.globals.flight_level).unwrap_or(DEFAULT_FLIGHT_LEVEL);
        let default_reload_ticks = reload_ticks_from_rules(rules);

        let mut flyers = BTreeMap::new();
        let mut flyer_ids_by_name: BTreeMap<String, u16> = BTreeMap::new();
        for &(kind, t) in &resolved {
            if t.kind != TechnoKind::Aircraft || !t.defined {
                continue;
            }
            // Skip bare fixture stubs that declare no flight, dock or ammo keys.
            let has_air_keys = t.airport_bound == Some(true)
                || t.fighter == Some(true)
                || t.landable == Some(true)
                || !t.dock.is_empty()
                || t.ammo.is_some()
                || t.flight_level.is_some()
                || t.prevent_attack_move == Some(true);
            if !has_air_keys {
                continue;
            }
            let max_ammo = t
                .ammo
                .and_then(|a| u16::try_from(a).ok())
                .filter(|&a| a > 0)
                .map(|a| a.min(MAX_AMMO));
            let initial_ammo = match (max_ammo, t.initial_ammo) {
                // Anything below the special -1 is an empty magazine.
                (Some(max), Some(init)) if init != -1 => {
                    let count = init.saturating_add(1).clamp(0, i64::from(max)) as u16;
                    Some(count)
                }
                _ => None,
            };
            let reload_ticks = if max_ammo.is_some() {
                default_reload_ticks
            } else {
                0
            };
            let flight_level = bounded_flight_level(t.flight_level).unwrap_or(default_flight_level);
            let rot = t
                .rot
                .and_then(|r| u8::try_from(r.clamp(1, i64::from(MAX_ROT))).ok())
                .unwrap_or(DEFAULT_ROT);
            let mut docks: Vec<u16> = t
                .dock
                .iter()
                .filter_map(|name| pad_ids_by_name.get(&name.to_ascii_uppercase()).copied())
                .collect();
            docks.sort_unstable();
            docks.dedup();
            let modifier = t.death_weapon_damage_modifier.unwrap_or(Decimal::ONE);
            let crash_weapon = t.death_weapon.as_deref().or(t.primary.as_deref());
            let crash = crash_weapon.and_then(|w| Profile::load_death(rules, w, modifier));
            let elite_crash = if t.death_weapon.is_none() {
                t.elite_primary
                    .as_deref()
                    .and_then(|w| Profile::load_death(rules, w, modifier))
            } else {
                None
            };
            flyers.insert(
                kind,
                Flyer {
                    max_ammo,
                    initial_ammo,
                    reload_ticks,
                    flight_level,
                    rot,
                    airport_bound: t.airport_bound == Some(true),
                    fighter: t.fighter == Some(true),
                    landable: t.landable == Some(true),
                    // ModEnc ManualReload: defaults to yes for aircraft.
                    manual_reload: t.manual_reload.unwrap_or(true),
                    prevent_attack_move: t.prevent_attack_move == Some(true),
                    no_passive_acquire: t.can_passive_acquire == Some(false),
                    ammo_pips: t
                        .pip_scale
                        .as_deref()
                        .is_some_and(|p| p.eq_ignore_ascii_case("Ammo"))
                        && max_ammo.is_some(),
                    docks,
                    crash,
                    elite_crash,
                },
            );
            flyer_ids_by_name.insert(t.id.to_ascii_uppercase(), kind);
        }

        let pad_aircraft: BTreeSet<u16> = rules
            .globals
            .pad_aircraft
            .iter()
            .filter_map(|name| flyer_ids_by_name.get(&name.to_ascii_uppercase()).copied())
            .collect();

        let (repair_step, repair_ticks) = dock_repair_from_rules(rules);

        Self {
            flyers,
            pads,
            pad_aircraft,
            repair_step,
            repair_ticks,
        }
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        if self.empty() {
            return;
        }
        h.write_u64(u64::from_be_bytes(*b"AIRRUL01"));
        h.write_u64(self.pads.len() as u64);
        for (&kind, p) in &self.pads {
            h.write_u64(kind.into());
            h.write_u64(p.reloads.into());
            h.write_u64(p.docks.len() as u64);
            for &(dx, dy) in &p.docks {
                h.write_i64(dx.into());
                h.write_i64(dy.into());
            }
        }
        h.write_u64(self.flyers.len() as u64);
        for (&kind, f) in &self.flyers {
            h.write_u64(kind.into());
            h.write_u64(f.max_ammo.map_or(0, u64::from));
            h.write_u64(f.initial_ammo.map_or(u64::MAX, u64::from));
            h.write_u64(f.reload_ticks.into());
            h.write_i64(f.flight_level.into());
            h.write_u64(f.rot.into());
            let flags = u64::from(f.airport_bound)
                | (u64::from(f.fighter) << 1)
                | (u64::from(f.landable) << 2)
                | (u64::from(f.manual_reload) << 3)
                | (u64::from(f.prevent_attack_move) << 4)
                | (u64::from(f.no_passive_acquire) << 5)
                | (u64::from(f.ammo_pips) << 6);
            h.write_u64(flags);
            h.write_u64(f.docks.len() as u64);
            for &pad_kind in &f.docks {
                h.write_u64(pad_kind.into());
            }
            h.write_u64(u64::from(f.crash.is_some()));
            if let Some(profile) = &f.crash {
                profile.hash_into(h);
            }
            h.write_u64(u64::from(f.elite_crash.is_some()));
            if let Some(profile) = &f.elite_crash {
                profile.hash_into(h);
            }
        }
        h.write_u64(self.pad_aircraft.len() as u64);
        for &kind in &self.pad_aircraft {
            h.write_u64(kind.into());
        }
        if self.repair_step > 0 || self.repair_ticks > 0 {
            h.write_u64(u64::from_be_bytes(*b"AIRREP01"));
            h.write_i64(self.repair_step.into());
            h.write_u64(self.repair_ticks.into());
        }
    }
}

impl Flight {
    /// Who shot it down, until it hits the ground.
    pub(crate) fn killer(&self) -> Option<u32> {
        match self.phase {
            FlightPhase::Falling { killer, .. } => killer,
            _ => None,
        }
    }

    pub(crate) fn hash(&self, h: &mut Hasher) {
        h.write_u64(u64::from_be_bytes(*b"AIRFLT01"));
        h.write_u64(self.ammo.into());
        h.write_u64(self.reload_left.into());
        if self.repair_left > 0 {
            h.write_u64(u64::from_be_bytes(*b"AIRREP02"));
            h.write_u64(self.repair_left.into());
        }
        h.write_i64(self.altitude.into());
        match self.home {
            Some((pad, slot)) => {
                h.write_u64(1);
                h.write_u64(pad.into());
                h.write_u64(slot.into());
            }
            None => h.write_u64(0),
        }
        h.write_u64(self.pad_bound.into());
        match self.phase {
            FlightPhase::Docked { pad, slot } => {
                h.write_u64(0);
                h.write_u64(pad.into());
                h.write_u64(slot.into());
            }
            FlightPhase::TakingOff => h.write_u64(1),
            FlightPhase::Airborne => h.write_u64(2),
            FlightPhase::Circling { centre } => {
                h.write_u64(3);
                h.write_i64(centre.0.raw().into());
                h.write_i64(centre.1.raw().into());
            }
            FlightPhase::Returning { pad, slot } => {
                h.write_u64(4);
                h.write_u64(pad.into());
                h.write_u64(slot.into());
            }
            FlightPhase::Landing { pad, slot } => {
                h.write_u64(5);
                h.write_u64(pad.into());
                h.write_u64(slot.into());
            }
            FlightPhase::Falling { killer, curve } => {
                h.write_u64(6);
                h.write_u64(killer.map_or(0, u64::from));
                h.write_i64(curve.into());
            }
        }
    }
}

impl Unit {
    pub fn flight(&self) -> Option<&Flight> {
        self.flight.as_deref()
    }

    pub fn altitude(&self) -> i32 {
        self.flight.as_ref().map_or(0, |f| f.altitude)
    }

    pub fn is_airborne(&self) -> bool {
        if self.loco != Loco::Fly {
            return false;
        }
        !matches!(
            self.flight.as_deref().map(|f| f.phase),
            Some(FlightPhase::Docked { .. })
        )
    }

    pub fn is_falling(&self) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|f| matches!(f.phase, FlightPhase::Falling { .. }))
    }

    pub fn is_docked(&self) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|f| matches!(f.phase, FlightPhase::Docked { .. }))
    }

    pub fn docked_pad(&self) -> Option<u32> {
        match self.flight.as_deref()?.phase {
            FlightPhase::Docked { pad, .. } => Some(pad),
            _ => None,
        }
    }

    /// Enter a falling crash when killed in mid-air. Returns true if the unit
    /// transitioned into `Falling` instead of dying immediately on the ground.
    pub(crate) fn begin_air_crash(&mut self, killer: Option<u32>) -> bool {
        let Some(f) = self.flight.as_deref_mut() else {
            return false;
        };
        if f.altitude <= 0 || matches!(f.phase, FlightPhase::Falling { .. }) {
            return false;
        }
        self.hp = 0;
        self.attack_ground = None;
        self.target = None;
        self.guard = None;
        self.path.clear();
        self.burst = None;
        self.kept = None;
        f.home = None;
        f.reload_left = 0;
        f.repair_left = 0;
        f.phase = FlightPhase::Falling { killer, curve: 1 };
        self.set_attack_target(None);
        true
    }
}

struct PadEntry {
    id: u32,
    kind: u16,
    owner: u8,
    centre: (Fix, Fix),
    reloads: bool,
    docks_len: u8,
    taken_mask: u64,
}

impl PadEntry {
    #[inline]
    fn slot_mask(docks_len: u8) -> u64 {
        if docks_len == 0 {
            0
        } else {
            u64::MAX >> (64 - u32::from(docks_len.min(64)))
        }
    }

    #[inline]
    fn first_free(&self) -> Option<u8> {
        let free = (!self.taken_mask) & Self::slot_mask(self.docks_len);
        (free != 0).then(|| free.trailing_zeros() as u8)
    }
}

struct PadIndex {
    /// Alive, non-packing helipads in ascending building id order.
    pads: Vec<PadEntry>,
}

impl PadIndex {
    fn build(air: &Air, buildings: &[Building], units: &[Unit]) -> Self {
        let mut pads = Vec::new();
        for b in buildings {
            if b.hp <= 0 || b.packing.is_some() {
                continue;
            }
            let Some(spec) = air.pads.get(&b.kind) else {
                continue;
            };
            pads.push(PadEntry {
                id: b.id,
                kind: b.kind,
                owner: b.owner,
                centre: b.centre(),
                reloads: spec.reloads,
                docks_len: spec.docks.len().min(MAX_DOCKS) as u8,
                taken_mask: 0,
            });
        }
        if !pads.is_empty() {
            let mut mark = |pad: u32, slot: u8| {
                if usize::from(slot) < MAX_DOCKS {
                    if let Ok(idx) = pads.binary_search_by_key(&pad, |p| p.id) {
                        pads[idx].taken_mask |= 1u64 << slot;
                    }
                }
            };
            for u in units {
                if u.hp <= 0 {
                    continue;
                }
                let Some(f) = u.flight.as_deref() else {
                    continue;
                };
                if let Some((pad, slot)) = f.home {
                    mark(pad, slot);
                }
                if let FlightPhase::Docked { pad, slot }
                | FlightPhase::Returning { pad, slot }
                | FlightPhase::Landing { pad, slot } = f.phase
                {
                    mark(pad, slot);
                }
            }
        }
        Self { pads }
    }

    fn pad_point(
        &self,
        air: &Air,
        owner: u8,
        docks: &[u16],
        pad_id: u32,
        slot: u8,
    ) -> Option<((Fix, Fix), bool)> {
        let idx = self.pads.binary_search_by_key(&pad_id, |p| p.id).ok()?;
        let entry = &self.pads[idx];
        if entry.owner != owner || !docks.contains(&entry.kind) {
            return None;
        }
        let spec = air.pads.get(&entry.kind)?;
        let &(dx, dy) = spec.docks.get(usize::from(slot))?;
        Some((
            (
                entry.centre.0 + Fix::from_raw(dx),
                entry.centre.1 + Fix::from_raw(dy),
            ),
            entry.reloads,
        ))
    }

    fn find_free(&self, owner: u8, docks: &[u16]) -> Option<(u32, u8)> {
        for p in &self.pads {
            if p.owner == owner && docks.contains(&p.kind) {
                if let Some(slot) = p.first_free() {
                    return Some((p.id, slot));
                }
            }
        }
        None
    }

    fn claim(&mut self, pad_id: u32, slot: u8) {
        if usize::from(slot) < MAX_DOCKS {
            if let Ok(idx) = self.pads.binary_search_by_key(&pad_id, |p| p.id) {
                self.pads[idx].taken_mask |= 1u64 << slot;
            }
        }
    }

    fn release(&mut self, pad_id: u32, slot: u8) {
        if usize::from(slot) < MAX_DOCKS {
            if let Ok(idx) = self.pads.binary_search_by_key(&pad_id, |p| p.id) {
                self.pads[idx].taken_mask &= !(1u64 << slot);
            }
        }
    }
}

struct ReturnOutcome {
    crashed: bool,
    grounded_dead: bool,
}

fn target_is_alive(units: &[Unit], buildings: &[Building], id: u32) -> bool {
    if let Ok(i) = units.binary_search_by_key(&id, |u| u.id) {
        return units[i].hp > 0;
    }
    if let Ok(i) = buildings.binary_search_by_key(&id, |b| b.id) {
        return buildings[i].hp > 0 && buildings[i].packing.is_none();
    }
    false
}

fn step_falling_unit(
    u: &mut Unit,
    flyer: &Flyer,
    speed: Fix,
    curve: i8,
    terrain: Option<&crate::TerrainGrid>,
) {
    if flyer.fighter && curve != 0 {
        let delta = i16::from(curve) * i16::from(flyer.rot);
        u.facing = (i16::from(u.facing) + delta).rem_euclid(256) as u8;
    }
    let step = air_step_speed(speed);
    if step > 0 {
        (u.x, u.y) = step_forward((u.x, u.y), u.facing, step, terrain);
    }
    if let Some(f) = u.flight.as_deref_mut() {
        f.altitude = (f.altitude - CRASH_DESCENT_STEP).max(0);
    }
}

fn begin_return_indexed(
    u: &mut Unit,
    air: &Air,
    flyer: &Flyer,
    current_home: Option<(u32, u8)>,
    index: &mut PadIndex,
    events: &mut Vec<Event>,
) -> ReturnOutcome {
    let unit_id = u.id;
    let owner = u.owner;
    let pos = (u.x, u.y);
    // `current_home` is already reserved exclusively for `u` when valid.
    let chosen = current_home
        .filter(|&(pad, slot)| {
            index
                .pad_point(air, owner, &flyer.docks, pad, slot)
                .is_some()
        })
        .or_else(|| index.find_free(owner, &flyer.docks));
    if let Some((pad, slot)) = chosen {
        if let Some((old_pad, old_slot)) = current_home {
            if (old_pad, old_slot) != (pad, slot) {
                index.release(old_pad, old_slot);
            }
        }
        index.claim(pad, slot);
        let (dest, _) = index
            .pad_point(air, owner, &flyer.docks, pad, slot)
            .unwrap();
        if let Some(f) = u.flight.as_deref_mut() {
            f.home = Some((pad, slot));
            f.pad_bound = true;
            if (u.x, u.y) == dest {
                u.target = None;
                f.phase = if f.altitude == 0 {
                    FlightPhase::Docked { pad, slot }
                } else {
                    FlightPhase::Landing { pad, slot }
                };
            } else {
                u.target = Some(dest);
                f.phase = FlightPhase::Returning { pad, slot };
            }
        }
        ReturnOutcome {
            crashed: false,
            grounded_dead: false,
        }
    } else if flyer.airport_bound && u.flight.as_deref().is_some_and(|f| f.pad_bound) {
        if let Some((old_pad, old_slot)) = current_home {
            index.release(old_pad, old_slot);
        }
        let kind = u.kind;
        let (x, y) = (u.x, u.y);
        if u.begin_air_crash(None) {
            events.push(Event::AirCrashing {
                id: unit_id,
                kind,
                owner,
                x,
                y,
            });
            ReturnOutcome {
                crashed: true,
                grounded_dead: false,
            }
        } else {
            let facing = u.facing;
            u.hp = 0;
            u.flight = None;
            events.push(Event::FatalHit {
                target: unit_id,
                kind,
                owner,
                facing,
                x,
                y,
                origin: None,
            });
            ReturnOutcome {
                crashed: false,
                grounded_dead: true,
            }
        }
    } else {
        if let Some((old_pad, old_slot)) = current_home {
            index.release(old_pad, old_slot);
        }
        u.target = None;
        if let Some(f) = u.flight.as_deref_mut() {
            f.home = None;
            f.phase = FlightPhase::Circling { centre: pos };
        }
        ReturnOutcome {
            crashed: false,
            grounded_dead: false,
        }
    }
}

impl Sim {
    /// Install airfield and aircraft rules after the setup fingerprint.
    /// Existing map-placed aircraft of a known flyer kind receive initial flight state.
    pub fn configure_air(&mut self, kinds: &[String], rules: &Rules) {
        self.air = Air::load(kinds, rules);
        if self.air.empty() {
            return;
        }
        let ids: Vec<u32> = self
            .units
            .iter()
            .filter(|u| {
                u.loco == Loco::Fly
                    && u.hp > 0
                    && u.flight.is_none()
                    && self.air.flyers.contains_key(&u.kind)
            })
            .map(|u| u.id)
            .collect();
        for id in ids {
            let i = self.units.binary_search_by_key(&id, |u| u.id).unwrap();
            let (kind, owner, pos) = (self.units[i].kind, self.units[i].owner, {
                (self.units[i].x, self.units[i].y)
            });
            let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
                continue;
            };
            let ammo = flyer.starting_ammo();
            if let Some((pad_id, slot, dock_pos)) = self.matching_pad_at(owner, &flyer, pos) {
                let u = &mut self.units[i];
                (u.x, u.y) = dock_pos;
                u.flight = Some(Box::new(Flight {
                    ammo,
                    reload_left: 0,
                    repair_left: 0,
                    altitude: 0,
                    home: Some((pad_id, slot)),
                    pad_bound: true,
                    phase: FlightPhase::Docked { pad: pad_id, slot },
                }));
            } else if owner != OWNER_NEUTRAL {
                let home = self.find_free_dock(owner, &flyer, None);
                let u = &mut self.units[i];
                u.flight = Some(Box::new(Flight {
                    ammo,
                    reload_left: 0,
                    repair_left: 0,
                    altitude: flyer.flight_level,
                    home,
                    pad_bound: home.is_some(),
                    phase: FlightPhase::Circling { centre: pos },
                }));
            }
        }
    }

    pub fn uses_air_rules(&self) -> bool {
        !self.air.empty()
    }

    pub fn air_kinds_fit(&self, kinds: usize) -> bool {
        self.air.pads.keys().all(|&k| usize::from(k) < kinds)
            && self.air.flyers.iter().all(|(&k, f)| {
                usize::from(k) < kinds && f.docks.iter().all(|&d| usize::from(d) < kinds)
            })
            && self
                .air
                .pad_aircraft
                .iter()
                .all(|&k| usize::from(k) < kinds)
    }

    /// Remaining and maximum rounds for a finite-ammo aircraft.
    pub fn unit_ammo(&self, u: &Unit) -> Option<(u16, u16)> {
        let max = self.air.flyers.get(&u.kind)?.max_ammo?;
        let f = u.flight.as_deref()?;
        Some((f.ammo, max))
    }

    pub fn shows_ammo_pips(&self, kind: u16) -> bool {
        self.air.flyers.get(&kind).is_some_and(|f| f.ammo_pips)
    }

    pub fn prevents_attack_move(&self, kind: u16) -> bool {
        self.air
            .flyers
            .get(&kind)
            .is_some_and(|f| f.prevent_attack_move)
    }

    pub(crate) fn air_prevents_passive(&self, u: &Unit) -> bool {
        self.air
            .flyers
            .get(&u.kind)
            .is_some_and(|f| f.no_passive_acquire)
            || u.flight
                .as_deref()
                .is_some_and(|f| !matches!(f.phase, FlightPhase::Airborne))
    }

    /// Whether `u` is a flying aircraft that may be ordered to land on `b`.
    pub fn can_return_to_pad(&self, u: &Unit, b: &Building) -> bool {
        if u.hp <= 0 || b.hp <= 0 || b.packing.is_some() || u.owner != b.owner {
            return false;
        }
        let Some(flyer) = self.air.flyers.get(&u.kind) else {
            return false;
        };
        if !flyer.landable || !flyer.docks.contains(&b.kind) {
            return false;
        }
        let Some(f) = u.flight.as_deref() else {
            return false;
        };
        if matches!(
            f.phase,
            FlightPhase::Docked { .. } | FlightPhase::Falling { .. }
        ) {
            return false;
        }
        // Own reserved slot on this pad, or any unreserved slot on this pad.
        f.home.is_some_and(|(pad, _)| pad == b.id) || self.free_slot_on(b, Some(u.id)).is_some()
    }

    pub(crate) fn order_air_return(&mut self, id: u32, building: u32) -> bool {
        let Some(i) = self.units.iter().position(|u| u.id == id) else {
            return false;
        };
        let Some(b) = self
            .buildings
            .iter()
            .find(|b| b.id == building && b.hp > 0 && b.packing.is_none())
            .cloned()
        else {
            return false;
        };
        if !self.can_return_to_pad(&self.units[i], &b) {
            return false;
        }
        let slot = match self.units[i].flight.as_deref().and_then(|f| f.home) {
            Some((pad, slot)) if pad == b.id => slot,
            _ => match self.free_slot_on(&b, Some(id)) {
                Some(slot) => slot,
                None => return false,
            },
        };
        let Some(pad_spec) = self.air.pads.get(&b.kind) else {
            return false;
        };
        let dest = pad_point(&b, pad_spec, slot);
        let u = &mut self.units[i];
        u.set_attack_target(None);
        u.attack_ground = None;
        u.guard = None;
        u.path.clear();
        if let Some(f) = u.flight.as_deref_mut() {
            f.home = Some((b.id, slot));
            f.pad_bound = true;
            if (u.x, u.y) == dest {
                u.target = None;
                f.phase = if f.altitude == 0 {
                    FlightPhase::Docked { pad: b.id, slot }
                } else {
                    FlightPhase::Landing { pad: b.id, slot }
                };
            } else {
                u.target = Some(dest);
                f.phase = FlightPhase::Returning { pad: b.id, slot };
            }
        }
        true
    }

    pub(crate) fn air_has_ammo(&self, u: &Unit) -> bool {
        let Some(flyer) = self.air.flyers.get(&u.kind) else {
            return true;
        };
        let Some(f) = u.flight.as_deref() else {
            return true;
        };
        flyer.max_ammo.is_none() || f.ammo > 0
    }

    pub(crate) fn air_can_pursue(&self, u: &Unit) -> bool {
        match u.flight.as_deref() {
            None => true,
            Some(f) => matches!(f.phase, FlightPhase::Airborne),
        }
    }

    pub(crate) fn air_can_fire(&self, u: &Unit) -> bool {
        match u.flight.as_deref() {
            None => true,
            Some(f) => matches!(f.phase, FlightPhase::Airborne) && self.air_has_ammo(u),
        }
    }

    /// ModEnc Fighter: `Fighter=yes` skips the check that the aircraft faces
    /// its target. Non-fighters must turn within a firing cone before shooting.
    pub(crate) fn air_on_target(&self, u: &Unit, (dx, dy): (Fix, Fix)) -> bool {
        let Some(flyer) = self.air.flyers.get(&u.kind) else {
            return true;
        };
        if u.flight.is_none() || flyer.fighter || (dx, dy) == (Fix::ZERO, Fix::ZERO) {
            return true;
        }
        let bearing = native::facing(dx.raw(), dy.raw());
        angle_diff(u.facing, bearing) <= flyer.rot.max(crate::aim::TOLERANCE)
    }

    pub(crate) fn stop_air(&mut self, id: u32) {
        let Some(i) = self.units.iter().position(|u| u.id == id) else {
            return;
        };
        let kind = self.units[i].kind;
        let owner = self.units[i].owner;
        let pos = (self.units[i].x, self.units[i].y);
        let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
            return;
        };
        let Some(f) = self.units[i].flight.as_deref() else {
            return;
        };
        if matches!(
            f.phase,
            FlightPhase::Docked { .. } | FlightPhase::Falling { .. }
        ) {
            return;
        }
        let empty = flyer.max_ammo.is_some() && f.ammo == 0;
        let pad_bound = f.pad_bound;
        let home = f.home;
        let has_dock = home.is_some_and(|(pad, slot)| {
            self.pad_is_valid(owner, &flyer, pad, slot).is_some()
                && !self.slot_taken(pad, slot, Some(id))
        }) || self.find_free_dock(owner, &flyer, None).is_some();
        if flyer.airport_bound && pad_bound && (empty || !has_dock) {
            self.begin_return(i, owner, &flyer, home);
            return;
        }
        if let Some(f) = self.units[i].flight.as_deref_mut() {
            f.phase = FlightPhase::Circling { centre: pos };
        }
    }

    pub(crate) fn on_air_attack_ordered(&mut self, id: u32) {
        let Some(i) = self.units.iter().position(|u| u.id == id) else {
            return;
        };
        let u = &mut self.units[i];
        let Some(f) = u.flight.as_deref_mut() else {
            return;
        };
        match f.phase {
            FlightPhase::Docked { .. } => {
                // Takeoff happens in air_phase (or immediately if flight_level == 0).
            }
            FlightPhase::Circling { .. }
            | FlightPhase::Returning { .. }
            | FlightPhase::Landing { .. } => {
                f.phase = FlightPhase::Airborne;
            }
            FlightPhase::TakingOff | FlightPhase::Airborne | FlightPhase::Falling { .. } => {}
        }
    }

    pub(crate) fn on_air_move_ordered(&mut self, id: u32) {
        let Some(i) = self.units.iter().position(|u| u.id == id) else {
            return;
        };
        let u = &mut self.units[i];
        let Some(f) = u.flight.as_deref_mut() else {
            return;
        };
        match f.phase {
            FlightPhase::Docked { .. } => {}
            FlightPhase::Circling { .. }
            | FlightPhase::Returning { .. }
            | FlightPhase::Landing { .. } => {
                f.phase = FlightPhase::Airborne;
            }
            FlightPhase::TakingOff | FlightPhase::Airborne | FlightPhase::Falling { .. } => {}
        }
    }

    /// Called right after an aircraft fires a shot in `fire_phase`.
    pub(crate) fn on_air_fired(&mut self, i: usize, target_pos: Option<(Fix, Fix)>) {
        let kind = self.units[i].kind;
        let owner = self.units[i].owner;
        let Some(flyer) = self.air.flyers.get(&kind) else {
            return;
        };
        let has_max_ammo = flyer.max_ammo.is_some();
        let fighter = flyer.fighter;
        let airport_bound = flyer.airport_bound;
        let Some(f) = self.units[i].flight.as_deref_mut() else {
            return;
        };
        if has_max_ammo {
            f.ammo = f.ammo.saturating_sub(1);
        }
        let ammo_left = f.ammo;
        let home = f.home;
        let pad_bound = f.pad_bound;
        if fighter && (!has_max_ammo || ammo_left > 0) {
            // ModEnc Fighter: strafes without waiting on weapon ROF while ammo lasts.
            self.units[i].cooldown = 0;
        }
        if has_max_ammo && ammo_left == 0 {
            let u = &mut self.units[i];
            u.set_attack_target(None);
            u.attack_ground = None;
            if fighter {
                if let Some(over) = target_pos {
                    // ModEnc Fighter: strafe over the target before curving home.
                    u.target = Some(over);
                    return;
                }
            }
            u.target = None;
            if airport_bound && pad_bound {
                let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
                    return;
                };
                self.begin_return(i, owner, &flyer, home);
            } else {
                let pos = (self.units[i].x, self.units[i].y);
                if let Some(f) = self.units[i].flight.as_deref_mut() {
                    f.phase = FlightPhase::Circling { centre: pos };
                }
            }
        }
    }

    fn slot_taken(&self, pad_id: u32, slot: u8, ignore_unit: Option<u32>) -> bool {
        self.units.iter().any(|u| {
            if Some(u.id) == ignore_unit || u.hp <= 0 {
                return false;
            }
            u.flight.as_deref().is_some_and(|f| {
                f.home == Some((pad_id, slot))
                    || matches!(
                        f.phase,
                        FlightPhase::Docked { pad, slot: s }
                            | FlightPhase::Returning { pad, slot: s }
                            | FlightPhase::Landing { pad, slot: s }
                            if pad == pad_id && s == slot
                    )
            })
        })
    }

    fn free_slot_on(&self, b: &Building, ignore_unit: Option<u32>) -> Option<u8> {
        let pad = self.air.pads.get(&b.kind)?;
        (0..pad.docks.len() as u8).find(|&slot| !self.slot_taken(b.id, slot, ignore_unit))
    }

    fn matching_pad_at(
        &self,
        owner: u8,
        flyer: &Flyer,
        pos: (Fix, Fix),
    ) -> Option<(u32, u8, (Fix, Fix))> {
        for b in &self.buildings {
            if b.owner != owner
                || b.hp <= 0
                || b.packing.is_some()
                || !flyer.docks.contains(&b.kind)
            {
                continue;
            }
            let Some(pad) = self.air.pads.get(&b.kind) else {
                continue;
            };
            let in_footprint = pos.0 >= Fix::from_int(i32::from(b.cell.0))
                && pos.0 < Fix::from_int(i32::from(b.cell.0 + b.size.0))
                && pos.1 >= Fix::from_int(i32::from(b.cell.1))
                && pos.1 < Fix::from_int(i32::from(b.cell.1 + b.size.1));
            if !in_footprint {
                continue;
            }
            if let Some(slot) = self.free_slot_on(b, None) {
                return Some((b.id, slot, pad_point(b, pad, slot)));
            }
        }
        None
    }

    fn find_free_dock(
        &self,
        owner: u8,
        flyer: &Flyer,
        preferred_pad: Option<u32>,
    ) -> Option<(u32, u8)> {
        if let Some(pref) = preferred_pad {
            if let Ok(idx) = self.buildings.binary_search_by_key(&pref, |b| b.id) {
                let b = &self.buildings[idx];
                if b.owner == owner
                    && b.hp > 0
                    && b.packing.is_none()
                    && flyer.docks.contains(&b.kind)
                {
                    if let Some(slot) = self.free_slot_on(b, None) {
                        return Some((b.id, slot));
                    }
                }
            }
        }
        for b in &self.buildings {
            if b.owner != owner
                || b.hp <= 0
                || b.packing.is_some()
                || !flyer.docks.contains(&b.kind)
            {
                continue;
            }
            if let Some(slot) = self.free_slot_on(b, None) {
                return Some((b.id, slot));
            }
        }
        None
    }

    fn pad_is_valid(&self, owner: u8, flyer: &Flyer, pad_id: u32, slot: u8) -> Option<(Fix, Fix)> {
        let idx = self
            .buildings
            .binary_search_by_key(&pad_id, |b| b.id)
            .ok()?;
        let b = &self.buildings[idx];
        if b.owner != owner || b.hp <= 0 || b.packing.is_some() || !flyer.docks.contains(&b.kind) {
            return None;
        }
        let pad = self.air.pads.get(&b.kind)?;
        (usize::from(slot) < pad.docks.len()).then(|| pad_point(b, pad, slot))
    }

    pub fn has_free_pad_for(&self, owner: u8, kind: u16) -> bool {
        self.air
            .flyers
            .get(&kind)
            .is_some_and(|flyer| self.find_free_dock(owner, flyer, None).is_some())
    }

    pub fn free_aircraft_docks(&self, owner: u8, kind: u16) -> usize {
        self.free_aircraft_docks_with_queue(owner, kind, self.production_of(owner))
    }

    pub fn free_aircraft_docks_with_queue(
        &self,
        owner: u8,
        kind: u16,
        queue: &[crate::production::BuildOrder],
    ) -> usize {
        let Some(flyer) = self.air.flyers.get(&kind) else {
            return 0;
        };
        let mut free = 0usize;
        for b in &self.buildings {
            if b.owner != owner
                || b.hp <= 0
                || b.packing.is_some()
                || !flyer.docks.contains(&b.kind)
            {
                continue;
            }
            let Some(pad) = self.air.pads.get(&b.kind) else {
                continue;
            };
            for slot in 0..pad.docks.len() as u8 {
                if !self.slot_taken(b.id, slot, None) {
                    free += 1;
                }
            }
        }
        let queued =
            queue
                .iter()
                .filter(|o| {
                    o.factory == crate::Factory::Aircraft
                        && self.air.flyers.get(&o.kind).is_some_and(|other| {
                            other.docks.iter().any(|d| flyer.docks.contains(d))
                        })
                })
                .count();
        free.saturating_sub(queued)
    }

    /// Spawn a newly built aircraft onto a free dock of `preferred_pad` or
    /// another owned matching pad. Returns `None` when every dock is taken.
    pub(crate) fn spawn_docked(
        &mut self,
        owner: u8,
        kind: u16,
        spec: &UnitSpec,
        preferred_pad: u32,
    ) -> Option<u32> {
        let flyer = self.air.flyers.get(&kind)?.clone();
        let (pad_id, slot) = self.find_free_dock(owner, &flyer, Some(preferred_pad))?;
        let dock_pos = self.pad_is_valid(owner, &flyer, pad_id, slot)?;
        let cell = (
            dock_pos.0.to_int_floor().max(0) as u16,
            dock_pos.1.to_int_floor().max(0) as u16,
        );
        let id = self.spawn_owned(kind, spec, cell, owner);
        let u = self.units.last_mut().unwrap();
        debug_assert_eq!(u.id, id);
        (u.x, u.y) = dock_pos;
        u.flight = Some(Box::new(Flight {
            ammo: flyer.starting_ammo(),
            reload_left: 0,
            repair_left: 0,
            altitude: 0,
            home: Some((pad_id, slot)),
            pad_bound: true,
            phase: FlightPhase::Docked { pad: pad_id, slot },
        }));
        Some(id)
    }

    fn begin_return(
        &mut self,
        i: usize,
        owner: u8,
        flyer: &Flyer,
        current_home: Option<(u32, u8)>,
    ) {
        let unit_id = self.units[i].id;
        let pos = (self.units[i].x, self.units[i].y);
        let chosen = current_home
            .filter(|&(pad, slot)| {
                self.pad_is_valid(owner, flyer, pad, slot).is_some()
                    && !self.slot_taken(pad, slot, Some(unit_id))
            })
            .or_else(|| self.find_free_dock(owner, flyer, None));
        if let Some((pad, slot)) = chosen {
            let dest = self.pad_is_valid(owner, flyer, pad, slot).unwrap();
            let u = &mut self.units[i];
            if let Some(f) = u.flight.as_deref_mut() {
                f.home = Some((pad, slot));
                f.pad_bound = true;
                if (u.x, u.y) == dest {
                    u.target = None;
                    f.phase = if f.altitude == 0 {
                        FlightPhase::Docked { pad, slot }
                    } else {
                        FlightPhase::Landing { pad, slot }
                    };
                } else {
                    u.target = Some(dest);
                    f.phase = FlightPhase::Returning { pad, slot };
                }
            }
        } else if flyer.airport_bound
            && self.units[i].flight.as_deref().is_some_and(|f| f.pad_bound)
        {
            self.crash_unit(i, None);
        } else {
            let u = &mut self.units[i];
            u.target = None;
            if let Some(f) = u.flight.as_deref_mut() {
                f.home = None;
                f.phase = FlightPhase::Circling { centre: pos };
            }
        }
    }

    fn crash_unit(&mut self, i: usize, killer: Option<u32>) {
        let id = self.units[i].id;
        let kind = self.units[i].kind;
        let owner = self.units[i].owner;
        let (x, y) = (self.units[i].x, self.units[i].y);
        if self.units[i].begin_air_crash(killer) {
            self.events.push(Event::AirCrashing {
                id,
                kind,
                owner,
                x,
                y,
            });
            self.drop_attackers_of(id);
        } else {
            let facing = self.units[i].facing;
            self.units[i].hp = 0;
            self.units[i].flight = None;
            self.events.push(Event::FatalHit {
                target: id,
                kind,
                owner,
                facing,
                x,
                y,
                origin: None,
            });
        }
    }

    pub(crate) fn drop_attackers_of(&mut self, target: u32) {
        for other in &mut self.units {
            if other.attack == Some(target) {
                other.abandon_target();
            }
            if other.burst.is_some_and(|b| b.target() == target) {
                other.burst = None;
            }
        }
        let b_ids: Vec<u32> = self.buildings.iter().map(|b| b.id).collect();
        for bid in b_ids {
            self.defences.clear_target(bid, target);
        }
    }

    /// Clear unit/defence attack orders and pending bursts that can no longer
    /// hit `target` after it switched between docked (ground) and airborne.
    pub(crate) fn drop_incompatible_attackers(&mut self, target: u32) {
        let incompatible_units: Vec<u32> = self
            .units
            .iter()
            .filter(|u| {
                (u.attack == Some(target) || u.burst.is_some_and(|b| b.target() == target))
                    && !self.can_attack_target(u, target)
            })
            .map(|u| u.id)
            .collect();
        for id in incompatible_units {
            if let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) {
                if self.units[i].attack == Some(target) {
                    self.units[i].abandon_target();
                }
                if self.units[i].burst.is_some_and(|b| b.target() == target) {
                    self.units[i].burst = None;
                }
            }
        }
        let target_info = self.target_info(target);
        let incompatible_defences: Vec<u32> = self
            .buildings
            .iter()
            .filter(|b| {
                b.hp > 0
                    && self.defences.arms(b.kind)
                    && target_info.is_some_and(|t| {
                        !self.defences.can_fire_at_air_state(
                            b.kind,
                            &self.target_rules,
                            &self.gattlings,
                            t.class.air,
                        )
                    })
            })
            .map(|b| b.id)
            .collect();
        for bid in incompatible_defences {
            self.defences.clear_target(bid, target);
        }
    }

    /// Transfer aircraft parked on `pad_id` to `new_owner` when the airfield
    /// changes sides (engineer capture or mind control). Airborne planes stay
    /// with `old_owner`.
    pub(crate) fn transfer_airfield(&mut self, pad_id: u32, old_owner: u8, new_owner: u8) {
        if self.air.empty() || old_owner == new_owner {
            return;
        }
        let ids: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.hp > 0 && u.owner == old_owner && u.flight.is_some())
            .map(|u| u.id)
            .collect();
        for id in ids {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                continue;
            };
            let kind = self.units[i].kind;
            let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
                continue;
            };
            let Some(f) = self.units[i].flight.as_deref() else {
                continue;
            };
            let docked_here = matches!(f.phase, FlightPhase::Docked { pad, .. } if pad == pad_id);
            if docked_here {
                let u = &mut self.units[i];
                u.owner = new_owner;
                u.set_attack_target(None);
                u.attack_ground = None;
                u.target = None;
                u.guard = None;
                u.path.clear();
                u.burst = None;
                u.kept = None;
                if let Some(ai) = &mut self.ai {
                    ai.forget_unit(id);
                }
                self.settle_mind(id);
                self.drop_attackers_of(id);
                continue;
            }
            // Airborne planes stay with `old_owner`. Release home slot if it
            // belonged to the captured pad; redirect returning/landing planes
            // and crash idle circling planes that no longer have a free dock.
            let affected_pad = f.home.is_some_and(|(p, _)| p == pad_id)
                || matches!(
                    f.phase,
                    FlightPhase::Returning { pad, .. } | FlightPhase::Landing { pad, .. }
                        if pad == pad_id
                );
            if affected_pad {
                let phase = f.phase;
                let pad_bound = f.pad_bound;
                let free = self.find_free_dock(old_owner, &flyer, None);
                if let Some(fl) = self.units[i].flight.as_deref_mut() {
                    fl.home = free;
                }
                if matches!(
                    phase,
                    FlightPhase::Returning { .. } | FlightPhase::Landing { .. }
                ) || (matches!(phase, FlightPhase::Circling { .. })
                    && free.is_none()
                    && flyer.airport_bound
                    && pad_bound)
                {
                    self.begin_return(i, old_owner, &flyer, free);
                }
            }
        }
    }

    /// Release aircraft docked on, returning to, or bound to `pad_id` after it
    /// is destroyed or sold.
    pub(crate) fn release_airfield(&mut self, pad_id: u32, old_owner: u8, destroyed: bool) {
        if self.air.empty() {
            return;
        }
        let ids: Vec<u32> = self
            .units
            .iter()
            .filter(|u| u.hp > 0 && u.owner == old_owner && u.flight.is_some())
            .map(|u| u.id)
            .collect();
        let mut grounded_dead = false;
        for id in ids {
            let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
                continue;
            };
            let kind = self.units[i].kind;
            let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
                continue;
            };
            let Some(f) = self.units[i].flight.as_deref() else {
                continue;
            };
            let affected_pad = f.home.is_some_and(|(p, _)| p == pad_id)
                || matches!(
                    f.phase,
                    FlightPhase::Docked { pad, .. }
                        | FlightPhase::Returning { pad, .. }
                        | FlightPhase::Landing { pad, .. }
                        if pad == pad_id
                );
            let docked_here = matches!(f.phase, FlightPhase::Docked { pad, .. } if pad == pad_id);
            let pad_bound = f.pad_bound;

            if docked_here {
                let free = if destroyed {
                    None
                } else {
                    self.find_free_dock(old_owner, &flyer, None)
                };
                if destroyed || (free.is_none() && flyer.airport_bound && pad_bound) {
                    let u = &mut self.units[i];
                    let (ux, uy, ufacing) = (u.x, u.y, u.facing);
                    u.hp = 0;
                    u.flight = None;
                    self.events.push(Event::FatalHit {
                        target: id,
                        kind,
                        owner: old_owner,
                        facing: ufacing,
                        x: ux,
                        y: uy,
                        origin: None,
                    });
                    grounded_dead = true;
                } else {
                    let (ux, uy) = (self.units[i].x, self.units[i].y);
                    if let Some((new_pad, new_slot)) = free {
                        let dest = self
                            .pad_is_valid(old_owner, &flyer, new_pad, new_slot)
                            .unwrap();
                        let u = &mut self.units[i];
                        u.set_attack_target(None);
                        u.attack_ground = None;
                        u.target = Some(dest);
                        if let Some(fl) = u.flight.as_deref_mut() {
                            fl.home = Some((new_pad, new_slot));
                            fl.reload_left = 0;
                            fl.repair_left = 0;
                            fl.phase = FlightPhase::Returning {
                                pad: new_pad,
                                slot: new_slot,
                            };
                        }
                    } else {
                        let u = &mut self.units[i];
                        u.set_attack_target(None);
                        u.attack_ground = None;
                        u.target = None;
                        if let Some(fl) = u.flight.as_deref_mut() {
                            fl.home = None;
                            fl.reload_left = 0;
                            fl.repair_left = 0;
                            fl.phase = FlightPhase::TakingOff;
                        }
                    }
                    self.events.push(Event::AirTakeoff {
                        id,
                        kind,
                        x: ux,
                        y: uy,
                    });
                    self.drop_incompatible_attackers(id);
                }
                continue;
            }

            let phase = f.phase;
            if matches!(
                phase,
                FlightPhase::Returning { .. } | FlightPhase::Landing { .. }
            ) {
                if affected_pad {
                    let free = self.find_free_dock(old_owner, &flyer, None);
                    if let Some(fl) = self.units[i].flight.as_deref_mut() {
                        fl.home = free;
                    }
                    self.begin_return(i, old_owner, &flyer, free);
                    if self.units[i].flight.is_none() {
                        grounded_dead = true;
                    }
                }
                continue;
            }

            if affected_pad {
                let free = self.find_free_dock(old_owner, &flyer, None);
                if let Some(fl) = self.units[i].flight.as_deref_mut() {
                    fl.home = free;
                }
                if matches!(phase, FlightPhase::Circling { .. })
                    && free.is_none()
                    && flyer.airport_bound
                    && pad_bound
                {
                    self.begin_return(i, old_owner, &flyer, None);
                    if self.units[i].flight.is_none() {
                        grounded_dead = true;
                    }
                }
            }
        }
        // Destroyed buildings are already inside `reap_dead_with`, which reaps units next.
        if grounded_dead && !destroyed {
            self.reap_dead();
        }
    }

    /// Reconcile flight dock ownership when a unit changes sides.
    pub(crate) fn on_air_owner_changed(&mut self, id: u32) {
        if self.air.empty() {
            return;
        }
        let Ok(i) = self.units.binary_search_by_key(&id, |u| u.id) else {
            return;
        };
        let (kind, owner) = (self.units[i].kind, self.units[i].owner);
        let Some(flyer) = self.air.flyers.get(&kind).cloned() else {
            return;
        };
        let Some(f) = self.units[i].flight.as_deref() else {
            return;
        };
        if matches!(f.phase, FlightPhase::Falling { .. }) {
            return;
        }
        let old_phase = f.phase;
        let pad_bound = f.pad_bound;
        // One that the map put in the air never flies home, and must not
        // keep a dock from somebody who does.
        let free = (pad_bound)
            .then(|| self.find_free_dock(owner, &flyer, None))
            .flatten();
        if let Some(fl) = self.units[i].flight.as_deref_mut() {
            fl.home = free;
            fl.reload_left = 0;
            fl.repair_left = 0;
        }
        if matches!(old_phase, FlightPhase::Docked { .. }) {
            if let Some((new_pad, new_slot)) = free {
                let dest = self.pad_is_valid(owner, &flyer, new_pad, new_slot).unwrap();
                let (x, y) = (self.units[i].x, self.units[i].y);
                let u = &mut self.units[i];
                u.set_attack_target(None);
                u.attack_ground = None;
                u.target = Some(dest);
                if let Some(fl) = u.flight.as_deref_mut() {
                    fl.home = Some((new_pad, new_slot));
                    fl.pad_bound = true;
                    fl.phase = FlightPhase::Returning {
                        pad: new_pad,
                        slot: new_slot,
                    };
                }
                self.events.push(Event::AirTakeoff { id, kind, x, y });
                self.drop_incompatible_attackers(id);
            } else if flyer.airport_bound && pad_bound {
                self.crash_unit(i, None);
                self.reap_dead();
            } else {
                let (x, y) = (self.units[i].x, self.units[i].y);
                let u = &mut self.units[i];
                u.target = None;
                if let Some(fl) = u.flight.as_deref_mut() {
                    fl.phase = FlightPhase::TakingOff;
                }
                self.events.push(Event::AirTakeoff { id, kind, x, y });
                self.drop_incompatible_attackers(id);
            }
        } else if flyer.airport_bound && pad_bound && free.is_none() {
            self.crash_unit(i, None);
            if self.units[i].flight.is_none() {
                self.reap_dead();
            }
        } else if matches!(
            old_phase,
            FlightPhase::Returning { .. } | FlightPhase::Landing { .. }
        ) {
            self.begin_return(i, owner, &flyer, free);
        }
    }

    pub(crate) fn air_crash_profile(&self, kind: u16, elite: bool) -> Option<Profile> {
        let flyer = self.air.flyers.get(&kind)?;
        if elite {
            flyer.elite_crash.or(flyer.crash)
        } else {
            flyer.crash
        }
    }

    /// Resolve takeoff, altitude, circling, landing, reloading and crash impacts.
    pub(crate) fn air_phase(&mut self) {
        if self.air.empty() || !self.units.iter().any(|u| u.flight.is_some()) {
            return;
        }
        let mut index = PadIndex::build(&self.air, &self.buildings, &self.units);

        struct CrashImpact {
            id: u32,
            kind: u16,
            owner: u8,
            facing: u8,
            pos: (Fix, Fix),
            killer: Option<u32>,
        }
        let mut impacted: Vec<CrashImpact> = Vec::new();
        let mut air_state_changed: Vec<u32> = Vec::new();
        let mut drop_attackers: Vec<u32> = Vec::new();
        let mut grounded_dead = false;

        let air = &self.air;
        let terrain = self.terrain.as_ref();
        let (veterancy, crates) = (&self.veterancy, &self.crates);
        let buildings = &self.buildings;
        let units = &mut self.units;
        let events = &mut self.events;

        for i in 0..units.len() {
            let Some(flight) = units[i].flight.as_deref().copied() else {
                continue;
            };
            let id = units[i].id;
            let kind = units[i].kind;
            let owner = units[i].owner;
            let Some(flyer) = air.flyers.get(&kind) else {
                continue;
            };

            if let FlightPhase::Falling { killer, curve } = flight.phase {
                let speed = crates.speed(&units[i], veterancy.speed(&units[i]));
                step_falling_unit(&mut units[i], flyer, speed, curve, terrain);
                if units[i].altitude() == 0 {
                    let u = &units[i];
                    impacted.push(CrashImpact {
                        id: u.id,
                        kind: u.kind,
                        owner: u.owner,
                        facing: u.facing,
                        pos: (u.x, u.y),
                        killer,
                    });
                }
                continue;
            }

            // Validate reserved home slot against the single-pass pad index.
            let mut home = flight.home;
            if let Some((pad, slot)) = home {
                if index
                    .pad_point(air, owner, &flyer.docks, pad, slot)
                    .is_none()
                {
                    index.release(pad, slot);
                    home = None;
                    if let Some(f) = units[i].flight.as_deref_mut() {
                        f.home = None;
                    }
                }
            }
            if home.is_none() && flyer.airport_bound && flight.pad_bound {
                if let Some((pad, slot)) = index.find_free(owner, &flyer.docks) {
                    index.claim(pad, slot);
                    home = Some((pad, slot));
                    if let Some(f) = units[i].flight.as_deref_mut() {
                        f.home = Some((pad, slot));
                    }
                }
            }

            match flight.phase {
                FlightPhase::Docked { pad, slot } => {
                    let Some((dock_pos, pad_reloads)) =
                        index.pad_point(air, owner, &flyer.docks, pad, slot)
                    else {
                        let outcome = begin_return_indexed(
                            &mut units[i],
                            air,
                            flyer,
                            home,
                            &mut index,
                            events,
                        );
                        if outcome.crashed {
                            drop_attackers.push(id);
                        }
                        if outcome.grounded_dead {
                            grounded_dead = true;
                        }
                        continue;
                    };
                    let live_target = units[i]
                        .attack
                        .is_some_and(|t| target_is_alive(units, buildings, t));
                    let u = &mut units[i];
                    (u.x, u.y) = dock_pos;
                    if u.attack.is_some() && !live_target {
                        u.set_attack_target(None);
                    }
                    let wants_takeoff = ((live_target || u.attack_ground.is_some())
                        && (flyer.max_ammo.is_none() || flight.ammo > 0))
                        || u.target.is_some();
                    if wants_takeoff {
                        let (ux, uy) = (u.x, u.y);
                        if let Some(f) = u.flight.as_deref_mut() {
                            f.reload_left = 0;
                            f.repair_left = 0;
                            f.phase = FlightPhase::TakingOff;
                        }
                        events.push(Event::AirTakeoff {
                            id,
                            kind,
                            x: ux,
                            y: uy,
                        });
                        air_state_changed.push(id);
                        continue;
                    }
                    // On a UnitReload pad, repair damaged aircraft for free before reloading ammo.
                    if pad_reloads {
                        let damaged = u.hp < u.max_hp;
                        if damaged && air.repair_step > 0 && air.repair_ticks > 0 {
                            let step = i64::from(air.repair_step);
                            let period = air.repair_ticks;
                            if let Some(f) = u.flight.as_deref_mut() {
                                if f.repair_left == 0 {
                                    f.repair_left = period;
                                }
                                f.repair_left -= 1;
                                if f.repair_left == 0 {
                                    u.hp = (u.hp + step).min(u.max_hp);
                                    if u.hp < u.max_hp {
                                        f.repair_left = period;
                                    }
                                }
                            }
                            continue;
                        }
                        if let Some(f) = u.flight.as_deref_mut() {
                            f.repair_left = 0;
                        }
                        if let (Some(max), true) = (
                            flyer.max_ammo,
                            flyer.manual_reload && flyer.reload_ticks > 0,
                        ) {
                            if let Some(f) = u.flight.as_deref_mut() {
                                if f.ammo < max {
                                    if f.reload_left == 0 {
                                        f.reload_left = flyer.reload_ticks;
                                    }
                                    f.reload_left -= 1;
                                    if f.reload_left == 0 {
                                        f.ammo += 1;
                                        if f.ammo < max {
                                            f.reload_left = flyer.reload_ticks;
                                        }
                                    }
                                } else {
                                    f.reload_left = 0;
                                }
                            }
                        }
                    }
                }
                FlightPhase::TakingOff => {
                    let reached_cruise = {
                        let u = &mut units[i];
                        if let Some(f) = u.flight.as_deref_mut() {
                            f.altitude = (f.altitude + CLIMB_STEP).min(flyer.flight_level);
                            f.altitude >= flyer.flight_level
                        } else {
                            false
                        }
                    };
                    let has_order = {
                        let u = &units[i];
                        u.attack.is_some() || u.attack_ground.is_some() || u.target.is_some()
                    };
                    if !has_order && flyer.airport_bound && flight.pad_bound && home.is_none() {
                        let outcome = begin_return_indexed(
                            &mut units[i],
                            air,
                            flyer,
                            home,
                            &mut index,
                            events,
                        );
                        if outcome.crashed {
                            drop_attackers.push(id);
                        }
                        if outcome.grounded_dead {
                            grounded_dead = true;
                        }
                    } else if reached_cruise {
                        if has_order {
                            if let Some(f) = units[i].flight.as_deref_mut() {
                                f.phase = FlightPhase::Airborne;
                            }
                        } else {
                            let empty = flyer.max_ammo.is_some() && flight.ammo == 0;
                            if (empty || home.is_none()) && flyer.airport_bound && flight.pad_bound
                            {
                                let outcome = begin_return_indexed(
                                    &mut units[i],
                                    air,
                                    flyer,
                                    home,
                                    &mut index,
                                    events,
                                );
                                if outcome.crashed {
                                    drop_attackers.push(id);
                                }
                                if outcome.grounded_dead {
                                    grounded_dead = true;
                                }
                            } else {
                                let pos = (units[i].x, units[i].y);
                                if let Some(fl) = units[i].flight.as_deref_mut() {
                                    fl.phase = FlightPhase::Circling { centre: pos };
                                }
                            }
                        }
                    }
                }
                FlightPhase::Airborne => {
                    if let Some(f) = units[i].flight.as_deref_mut() {
                        if f.altitude < flyer.flight_level {
                            f.altitude = (f.altitude + CLIMB_STEP).min(flyer.flight_level);
                        }
                    }
                    let empty = flyer.max_ammo.is_some() && flight.ammo == 0;
                    let has_attack = units[i]
                        .attack
                        .is_some_and(|t| target_is_alive(units, buildings, t))
                        && !empty;
                    if units[i].attack.is_some() && !has_attack {
                        units[i].set_attack_target(None);
                        units[i].target = None;
                        if flyer.airport_bound && flight.pad_bound {
                            let outcome = begin_return_indexed(
                                &mut units[i],
                                air,
                                flyer,
                                home,
                                &mut index,
                                events,
                            );
                            if outcome.crashed {
                                drop_attackers.push(id);
                            }
                            if outcome.grounded_dead {
                                grounded_dead = true;
                            }
                        } else {
                            let pos = (units[i].x, units[i].y);
                            if let Some(f) = units[i].flight.as_deref_mut() {
                                f.phase = FlightPhase::Circling { centre: pos };
                            }
                        }
                    } else if units[i].attack.is_none()
                        && units[i].attack_ground.is_none()
                        && units[i].target.is_none()
                    {
                        if (empty || home.is_none()) && flyer.airport_bound && flight.pad_bound {
                            let outcome = begin_return_indexed(
                                &mut units[i],
                                air,
                                flyer,
                                home,
                                &mut index,
                                events,
                            );
                            if outcome.crashed {
                                drop_attackers.push(id);
                            }
                            if outcome.grounded_dead {
                                grounded_dead = true;
                            }
                        } else {
                            let pos = (units[i].x, units[i].y);
                            if let Some(f) = units[i].flight.as_deref_mut() {
                                f.phase = FlightPhase::Circling { centre: pos };
                            }
                        }
                    }
                }
                FlightPhase::Circling { .. } => {
                    if let Some(f) = units[i].flight.as_deref_mut() {
                        if f.altitude < flyer.flight_level {
                            f.altitude = (f.altitude + CLIMB_STEP).min(flyer.flight_level);
                        }
                    }
                    let empty = flyer.max_ammo.is_some() && flight.ammo == 0;
                    let u = &units[i];
                    let armed = (u.attack.is_some() || u.attack_ground.is_some()) && !empty;
                    if armed || u.target.is_some() {
                        if let Some(f) = units[i].flight.as_deref_mut() {
                            f.phase = FlightPhase::Airborne;
                        }
                        continue;
                    }
                    if (empty || home.is_none()) && flyer.airport_bound && flight.pad_bound {
                        let outcome = begin_return_indexed(
                            &mut units[i],
                            air,
                            flyer,
                            home,
                            &mut index,
                            events,
                        );
                        if outcome.crashed {
                            drop_attackers.push(id);
                        }
                        if outcome.grounded_dead {
                            grounded_dead = true;
                        }
                    }
                }
                FlightPhase::Returning { pad, slot } => {
                    if let Some(f) = units[i].flight.as_deref_mut() {
                        if f.altitude < flyer.flight_level {
                            f.altitude = (f.altitude + CLIMB_STEP).min(flyer.flight_level);
                        }
                    }
                    let Some((dest, _)) = index.pad_point(air, owner, &flyer.docks, pad, slot)
                    else {
                        let outcome = begin_return_indexed(
                            &mut units[i],
                            air,
                            flyer,
                            home,
                            &mut index,
                            events,
                        );
                        if outcome.crashed {
                            drop_attackers.push(id);
                        }
                        if outcome.grounded_dead {
                            grounded_dead = true;
                        }
                        continue;
                    };
                    let u = &mut units[i];
                    if (u.x, u.y) == dest {
                        u.target = None;
                        if let Some(f) = u.flight.as_deref_mut() {
                            f.phase = FlightPhase::Landing { pad, slot };
                        }
                        events.push(Event::AirLanding {
                            id,
                            kind,
                            x: dest.0,
                            y: dest.1,
                        });
                    } else {
                        u.target = Some(dest);
                    }
                }
                FlightPhase::Landing { pad, slot } => {
                    let Some((dest, pad_reloads)) =
                        index.pad_point(air, owner, &flyer.docks, pad, slot)
                    else {
                        let outcome = begin_return_indexed(
                            &mut units[i],
                            air,
                            flyer,
                            home,
                            &mut index,
                            events,
                        );
                        if outcome.crashed {
                            drop_attackers.push(id);
                        }
                        if outcome.grounded_dead {
                            grounded_dead = true;
                        }
                        continue;
                    };
                    let repair_ticks = if air.repair_step > 0 {
                        air.repair_ticks
                    } else {
                        0
                    };
                    let u = &mut units[i];
                    (u.x, u.y) = dest;
                    u.target = None;
                    if let Some(f) = u.flight.as_deref_mut() {
                        f.altitude = (f.altitude - DESCENT_STEP).max(0);
                        if f.altitude == 0 {
                            f.home = Some((pad, slot));
                            f.pad_bound = true;
                            f.phase = FlightPhase::Docked { pad, slot };
                            air_state_changed.push(id);
                            if pad_reloads && u.hp < u.max_hp && repair_ticks > 0 {
                                f.repair_left = repair_ticks;
                            } else if flyer.max_ammo.is_some_and(|m| f.ammo < m)
                                && pad_reloads
                                && flyer.manual_reload
                                && flyer.reload_ticks > 0
                            {
                                f.reload_left = flyer.reload_ticks;
                            }
                        }
                    }
                }
                FlightPhase::Falling { .. } => unreachable!(),
            }
        }

        for id in air_state_changed {
            self.drop_incompatible_attackers(id);
        }
        for id in drop_attackers {
            self.drop_attackers_of(id);
        }
        if grounded_dead {
            self.reap_dead();
        }

        // Resolve falling impacts in unit id order after stepping every flyer.
        for CrashImpact {
            id,
            kind,
            owner,
            facing,
            pos,
            killer,
        } in impacted
        {
            let elite = self
                .units
                .binary_search_by_key(&id, |u| u.id)
                .ok()
                .is_some_and(|idx| self.rank(&self.units[idx]) == crate::Rank::Elite);
            self.units.retain(|u| u.id != id);
            self.drop_attackers_of(id);
            self.demolition_death(id, kind, pos.0, pos.1);
            let seen = self.events.len();
            let origin = killer.map(|shooter| ShotOrigin {
                shooter,
                weapon: None,
                damage: 0,
            });
            self.events.push(Event::FatalHit {
                target: id,
                kind,
                owner,
                facing,
                x: pos.0,
                y: pos.1,
                origin,
            });
            self.events.push(Event::AirCrashed {
                id,
                kind,
                x: pos.0,
                y: pos.1,
            });
            if let Some(shooter) = killer {
                self.credit_kills(seen, shooter);
            }
            let profile = self.air_crash_profile(kind, elite);
            let elite = elite && self.air.flyers[&kind].elite_crash.is_some();
            let wall_hit = self.walls.crash(kind, elite);
            if let Some(profile) = profile {
                // Unit is already removed, so target 0 directs the blast onto ground objects.
                self.apply_profile(profile, 0, pos, None);
                if let Some((hit, damage)) = wall_hit {
                    self.blast_walls(profile, pos, hit, damage);
                }
            } else if let Some((cell, (hit, damage))) = walls::point_cell(pos).zip(wall_hit) {
                // A weapon that does not spread still hurts what it falls on.
                self.damage_wall_cell(cell, hit, damage);
            }
            self.count_lost(id, owner, kind);
            self.events.push(Event::Died { id });
            self.reap_dead();
        }
    }

    /// Fixed-wing horizontal flight step for `Airborne`, `Circling`, and
    /// `Returning` aircraft. Never stands still while airborne, turns at `ROT=`,
    /// uses a teardrop breakout when a waypoint or dock lies inside the turning
    /// circle, and settles onto the exact dock point on the final approach step.
    pub(crate) fn move_air_unit(&mut self, i: usize, terrain: Option<&crate::TerrainGrid>) {
        let Some(phase) = self.units[i].flight.as_deref().map(|f| f.phase) else {
            return;
        };
        let kind = self.units[i].kind;
        let rot = self.air.flyers.get(&kind).map_or(DEFAULT_ROT, |f| f.rot);
        let speed = self.top_speed(&self.units[i]);
        let step = air_step_speed(speed);
        if step <= 0 {
            return;
        }
        let near_edge = terrain.is_some_and(|g| {
            let (ox, oy) = g.origin();
            let margin = 2 * 256;
            let (px, py) = (self.units[i].x.raw(), self.units[i].y.raw());
            px <= ox * 256 + margin
                || py <= oy * 256 + margin
                || px >= (ox + g.width() as i32) * 256 - margin
                || py >= (oy + g.height() as i32) * 256 - margin
        });

        match phase {
            FlightPhase::Airborne => {
                let u = &mut self.units[i];
                let pos = (u.x, u.y);
                let has_attack = u.attack.is_some() || u.attack_ground.is_some();
                if let Some(dest) = u.target {
                    let teardrop = !has_attack && !near_edge;
                    u.facing = steer_toward_point(u.facing, pos, dest, step, rot, teardrop);
                    let next = step_forward(pos, u.facing, step, terrain);
                    (u.x, u.y) = next;
                    if !has_attack {
                        let dx = i64::from((dest.0 - next.0).raw());
                        let dy = i64::from((dest.1 - next.1).raw());
                        let arrive = i64::from(step.max(128));
                        if dx * dx + dy * dy <= arrive * arrive {
                            u.target = None;
                        }
                    }
                } else {
                    (u.x, u.y) = step_forward(pos, u.facing, step, terrain);
                }
            }
            FlightPhase::Circling { centre } => {
                let u = &mut self.units[i];
                let pos = (u.x, u.y);
                let radius = i64::from(turn_radius(step, rot));
                let rx = i64::from((pos.0 - centre.0).raw());
                let ry = i64::from((pos.1 - centre.1).raw());
                let dist = (rx * rx + ry * ry).isqrt();
                if dist > 0 {
                    let rad = native::facing(rx as i32, ry as i32);
                    let tangent = rad.wrapping_add(64);
                    let goal = if dist > radius {
                        let inward = ((dist - radius) * 48 / radius).clamp(0, 56) as u8;
                        tangent.wrapping_add(inward)
                    } else {
                        let outward = ((radius - dist) * 48 / radius).clamp(0, 48) as u8;
                        tangent.wrapping_sub(outward)
                    };
                    u.facing = crate::aim::heading_step(u.facing, goal, rot);
                }
                (u.x, u.y) = step_forward(pos, u.facing, step, terrain);
            }
            FlightPhase::Returning { .. } => {
                let u = &mut self.units[i];
                let pos = (u.x, u.y);
                let Some(dest) = u.target else {
                    (u.x, u.y) = step_forward(pos, u.facing, step, terrain);
                    return;
                };
                let dx = (dest.0 - pos.0).raw();
                let dy = (dest.1 - pos.1).raw();
                let d2 = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
                let bearing = if dx == 0 && dy == 0 {
                    u.facing
                } else {
                    native::facing(dx, dy)
                };
                let err = angle_diff(u.facing, bearing);
                let capture = i64::from(step.max(96));
                if d2 <= capture * capture && err <= 48 {
                    u.facing = crate::aim::heading_step(u.facing, bearing, rot);
                    (u.x, u.y) = dest;
                    return;
                }
                u.facing = steer_toward_point(u.facing, pos, dest, step, rot, !near_edge);
                let next = step_forward(pos, u.facing, step, terrain);
                let adx = i64::from((dest.0 - next.0).raw());
                let ady = i64::from((dest.1 - next.1).raw());
                let snap = i64::from(step / 2 + 16);
                if adx * adx + ady * ady <= snap * snap {
                    (u.x, u.y) = dest;
                } else {
                    (u.x, u.y) = next;
                }
            }
            FlightPhase::Docked { .. }
            | FlightPhase::TakingOff
            | FlightPhase::Landing { .. }
            | FlightPhase::Falling { .. } => {}
        }
    }

    pub(crate) fn validate_air(&self) -> Result<(), SaveError> {
        if self.air.empty() {
            require(
                self.units
                    .iter()
                    .chain(self.contained_units())
                    .all(|u| u.flight.is_none()),
                "flight state without air rules",
            )?;
            return Ok(());
        }
        require(
            !self.uses_legacy_kernels(),
            "invalid air rules on legacy sim",
        )?;
        for pad in self.air.pads.values() {
            require(
                (1..=MAX_DOCKS).contains(&pad.docks.len())
                    && pad.docks.iter().all(|&(dx, dy)| {
                        dx.checked_abs().is_some_and(|a| a <= MAX_OFFSET_LEPTONS)
                            && dy.checked_abs().is_some_and(|a| a <= MAX_OFFSET_LEPTONS)
                    }),
                "invalid helipad profile",
            )?;
        }
        for f in self.air.flyers.values() {
            require(
                f.max_ammo.is_none_or(|m| (1..=MAX_AMMO).contains(&m))
                    && f.initial_ammo
                        .is_none_or(|init| f.max_ammo.is_some_and(|m| init <= m))
                    && f.reload_ticks <= MAX_RELOAD_TICKS
                    && (1..=MAX_FLIGHT_LEVEL).contains(&f.flight_level)
                    && (1..=MAX_ROT).contains(&f.rot)
                    && f.docks.windows(2).all(|w| w[0] < w[1])
                    && f.docks.iter().all(|d| self.air.pads.contains_key(d))
                    && f.crash.as_ref().is_none_or(Profile::valid)
                    && f.elite_crash.as_ref().is_none_or(Profile::valid),
                "invalid aircraft profile",
            )?;
        }
        require(
            self.air
                .pad_aircraft
                .iter()
                .all(|k| self.air.flyers.contains_key(k)),
            "invalid pad aircraft list",
        )?;
        require(
            (self.air.repair_step == 0 && self.air.repair_ticks == 0)
                || ((1..=MAX_REPAIR_STEP).contains(&self.air.repair_step)
                    && (1..=MAX_RELOAD_TICKS).contains(&self.air.repair_ticks)),
            "invalid dock repair rules",
        )?;
        require(
            self.contained_units().all(|u| u.flight.is_none()),
            "contained unit cannot carry flight state",
        )?;
        let mut reserved: BTreeSet<(u32, u8)> = BTreeSet::new();
        for u in &self.units {
            let Some(fl) = u.flight.as_deref() else {
                continue;
            };
            let Some(spec) = self.air.flyers.get(&u.kind) else {
                return Err(SaveError("invalid save: unknown aircraft kind".into()));
            };
            require(
                u.loco == Loco::Fly
                    && (0..=spec.flight_level).contains(&fl.altitude)
                    && fl.ammo <= spec.max_ammo.unwrap_or(0)
                    && fl.reload_left <= spec.reload_ticks
                    && fl.repair_left <= self.air.repair_ticks
                    && (fl.reload_left == 0
                        || (matches!(fl.phase, FlightPhase::Docked { .. })
                            && spec.max_ammo.is_some_and(|m| fl.ammo < m)))
                    && (fl.repair_left == 0
                        || (matches!(fl.phase, FlightPhase::Docked { .. }) && u.hp < u.max_hp))
                    && (!spec.prevent_attack_move || u.guard.is_none()),
                "invalid aircraft flight state",
            )?;
            if let Some((pad, slot)) = fl.home {
                require(
                    !matches!(fl.phase, FlightPhase::Falling { .. })
                        && self.pad_is_valid(u.owner, spec, pad, slot).is_some()
                        && reserved.insert((pad, slot)),
                    "invalid or duplicate aircraft dock reservation",
                )?;
            }
            match fl.phase {
                FlightPhase::Docked { pad, slot } => {
                    let dock_pos = self.pad_is_valid(u.owner, spec, pad, slot);
                    require(
                        u.hp > 0
                            && fl.altitude == 0
                            && fl.home == Some((pad, slot))
                            && dock_pos == Some((u.x, u.y))
                            && u.target.is_none(),
                        "invalid docked aircraft",
                    )?;
                }
                FlightPhase::TakingOff => {
                    require(
                        u.hp > 0 && fl.altitude < spec.flight_level,
                        "invalid aircraft takeoff",
                    )?;
                }
                FlightPhase::Airborne => {
                    require(u.hp > 0, "invalid airborne aircraft")?;
                }
                FlightPhase::Circling { centre } => {
                    point(centre)?;
                    require(
                        u.hp > 0
                            && u.attack.is_none()
                            && u.attack_ground.is_none()
                            && u.target.is_none(),
                        "invalid circling aircraft",
                    )?;
                }
                FlightPhase::Returning { pad, slot } => {
                    require(
                        u.hp > 0
                            && fl.home == Some((pad, slot))
                            && self.pad_is_valid(u.owner, spec, pad, slot).is_some(),
                        "invalid returning aircraft",
                    )?;
                }
                FlightPhase::Landing { pad, slot } => {
                    let dock_pos = self.pad_is_valid(u.owner, spec, pad, slot);
                    require(
                        u.hp > 0
                            && fl.altitude > 0
                            && fl.home == Some((pad, slot))
                            && dock_pos == Some((u.x, u.y))
                            && u.target.is_none(),
                        "invalid landing aircraft",
                    )?;
                }
                FlightPhase::Falling { killer, curve } => {
                    require(
                        u.hp == 0
                            && fl.home.is_none()
                            && fl.altitude > 0
                            && u.attack.is_none()
                            && u.attack_ground.is_none()
                            && u.target.is_none()
                            && u.guard.is_none()
                            && (-1..=1).contains(&curve)
                            && killer.is_none_or(|k| k > 0 && k < self.next_id && k != u.id),
                        "invalid falling aircraft",
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
