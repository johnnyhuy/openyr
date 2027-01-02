//! Skirmish session setup (issue #14): turn a parsed retail map into a
//! running deterministic sim.
//!
//! Contents: the sim terrain grid for the map, the map's own pre-placed
//! structures/units as sim entities, a player starting force at the
//! first start waypoint, computer forces at the other starts and the
//! selected starting credits. Each participant uses their selected side's
//! starting composition. Legacy saves retain three computer guards. Short Game
//! counts structures and construction vehicles. Other matches include all units.

mod base_defences;
mod crates;
mod idle_miners;
mod opening;
#[cfg(test)]
mod roster_tests;

use crate::match_config::{
    Country, MatchConfig, Side, COLOR_NAMES, ROSTER_AIRCRAFT, ROSTER_BOMBERS, ROSTER_DIVERS,
    ROSTER_FLEET, ROSTER_FORTRESS, ROSTER_HOVER_TRANSPORTS, ROSTER_INFANTRY, ROSTER_MINDS,
    ROSTER_NAVAL, ROSTER_PARASITES, ROSTER_RADIATION, ROSTER_ROBOT, ROSTER_ROCKETS_AND_BOMBERS,
    ROSTER_VEHICLES, SECOND_COMPUTER,
};
use std::collections::{HashMap, HashSet};
use yr_assets::{AssetFs, Theater};
use yr_formats::MapFile;
use yr_rules::{Armor, Rules, TechnoKind};
use yr_sim::building::building_role;
use yr_sim::terrain::{Loco, TerrainGrid};
use yr_sim::{BuildingSpec, Command, Factory, Fix, Product, Role, Sim, UnitSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ongoing,
    Won,
    Lost,
}

/// Explicit front-menu overrides, outside the deterministic simulation payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartOptions {
    /// New sessions share the count; envelope-1/2 reconstruction keeps old guards.
    pub shared_forces: bool,
    pub credits: Option<i64>,
    pub units: Option<u16>,
}
impl Default for StartOptions {
    fn default() -> Self {
        Self {
            shared_forces: true,
            credits: None,
            units: None,
        }
    }
}
impl StartOptions {
    pub fn validate(self) -> Result<(), String> {
        if (!self.shared_forces && (self.credits.is_some() || self.units.is_some()))
            || self
                .credits
                .is_some_and(|v| !(0..=1_000_000_000).contains(&v))
            || self.units.is_some_and(|v| v > 4096)
        {
            return Err("Starting credits or unit count exceeds supported bounds".into());
        }
        Ok(())
    }
}

struct CivilianSite {
    id: u32,
    kind: u16,
    cell: (u16, u16),
    size: (u16, u16),
}

/// Presentation-only hover and wake metadata from `[General]` and types.
/// Never enters the simulation or the state hash.
#[derive(Clone, Default)]
pub(crate) struct HoverVisuals {
    pub height: i32,
    pub bob_ticks: f64,
    pub dampen: f64,
    pub wake: Option<String>,
    pub underwater: std::collections::BTreeSet<u16>,
}

impl HoverVisuals {
    fn load(rules: &Rules, kinds: &[String]) -> Self {
        let g = &rules.globals;
        let height = g.hover_height.unwrap_or(0).clamp(0, 4096) as i32;
        let bob_ticks = g
            .hover_bob
            .filter(|d| *d > yr_rules::Decimal::ZERO)
            .map_or(0.0, |d| (d.units() as f64 / 1_000_000.0) * 900.0);
        let dampen = g
            .hover_dampen
            .map_or(0.4, |d| (d.units() as f64 / 1_000_000.0).clamp(0.0, 1.0));
        let mut underwater = std::collections::BTreeSet::new();
        for (i, id) in kinds.iter().enumerate() {
            let Ok(kind) = u16::try_from(i) else {
                break;
            };
            let Some(t) = rules.techno(id) else {
                continue;
            };
            if t.underwater == Some(true) {
                underwater.insert(kind);
            }
        }
        Self {
            height,
            bob_ticks,
            dampen,
            wake: g.wake.clone(),
            underwater,
        }
    }
}

pub struct Session {
    /// Reconstructed presentation identity, excluded from saves/setup hashes.
    map_unit_houses: std::collections::BTreeMap<u32, (u16, String)>,
    /// Original civilian foundations survive a snapshot restore as map metadata.
    civilian_sites: Vec<CivilianSite>,
    /// The map's walls of a match in which they cannot be hurt.
    still_walls: Vec<((u16, u16), String, usize)>,
    pub match_config: MatchConfig,
    pub owner_colors: [[u8; 3]; 4],
    color_palette: [[u8; 3]; 8],
    pub start_options: StartOptions,
    pub sim: Sim,
    pub animations: crate::animation::UnitAnimations,
    pub(crate) powered_loops: crate::animation::power::PoweredLoops,
    pub(crate) sound_history: crate::audio::SoundHistory,
    pub particles: crate::effects::Particles,
    pub(crate) particle_sources: crate::effects::particles::Sources,
    pub(crate) blast_kinds: Vec<bool>,
    pub(crate) sink_kinds: Vec<bool>,
    pub(crate) effect_history: crate::effects::history::History,
    pub(crate) construction: crate::animation::construction::Construction,
    pub(crate) wind_ups: crate::animation::wind_up::WindUps,
    /// Tank Bunker wall transitions (`building_id -> (up, start_tick)`).
    pub(crate) bunker_walls: std::collections::BTreeMap<u32, (bool, u64)>,
    pub(crate) repairs: crate::animation::repair::Repairs,
    pub(crate) hover_visuals: HoverVisuals,
    /// IDs below this boundary existed before the first player order.
    pub(crate) initial_id_limit: u32,
    pub outcome: Outcome,
    had_enemy: bool,
    /// What the player's sidebar can queue, in slot order.
    pub buildables: Vec<Buildable>,
    /// Force Shield cameo as RGBA (w, h, pixels) when the art resolved.
    pub force_shield_cameo: Option<(u32, u32, Vec<u8>)>,
    pub(crate) device_alerts: std::collections::BTreeMap<(yr_sim::Power, u8), u64>,
    pub power_labels: std::collections::BTreeMap<yr_sim::Power, String>,
    pub power_cameos: std::collections::BTreeMap<yr_sim::Power, (u32, u32, Vec<u8>)>,
    pub curtain_color: Option<[u8; 3]>,
    pub force_shield_flash: crate::sidebar::ShieldFlash,
    pub sidebar_art: crate::sidebar::SidebarArt,
    pub(crate) credit_counter: crate::sidebar::credits::Counter,
    pub radar: crate::sidebar::radar::Radar,
    /// Whether explored ground outside current sight is dimmed and hides live contacts.
    pub explored_terrain_fog: bool,
    /// Blend the edges of unexplored and fogged cells when masks are present.
    pub blended_fog: bool,
    pub(crate) selection: Option<crate::selection::SelectionArt>,
    pub cursor_art: crate::cursor::Art,
    pub bomb_art: Option<crate::bombs::Art>,
    pub(crate) services: crate::service::Services,
    /// Rules ids by sim `kind` tag (units and buildings); the first
    /// entries are the sidebar slots, so a `Produce` kind indexes here too.
    pub kinds: Vec<String>,
    /// Kinds with `ReselectIfLimboed=yes`.
    pub(crate) reselected: std::collections::BTreeSet<u16>,
    /// Rules class at each sim kind tag, including the opponent's units.
    pub(crate) kind_classes: Vec<Option<TechnoKind>>,
    /// Keep setup constraints even when the live simulation is replaced on restore.
    pub(crate) building_ui: crate::selection::BuildingUi,
    pub(crate) transport_rules: Option<yr_sim::TransportRules>,
    pub(crate) engineer_rules: Option<yr_sim::EngineerRules>,
    pub(crate) garrison_rules: Vec<yr_sim::GarrisonType>,
    pub(crate) garrison_red: yr_rules::Decimal,
    pub(crate) garrison_fire: Option<yr_sim::GarrisonFireRules>,
    deployments: Vec<Deployment>,
    pub(crate) stances: HashMap<u16, yr_sim::FiringStance>,
    /// Generic prerequisite tokens (`POWER`, ...) and their buildings.
    prerequisite_groups: Vec<(String, Vec<String>)>,
    prerequisite_proc_alternates: Vec<String>,
    pub(crate) seed: u64,
    pub(crate) setup_hash: u64,
    /// Named installed map for menu loads; absent for unlabelled setup or paths.
    pub(crate) source_map: Option<String>,
}

struct Deployment {
    vehicle_kind: u16,
    building_kind: u16,
    building: BuildingSpec,
    vehicle: UnitSpec,
    /// `UndeploysInto=` names this vehicle, so D can pack the structure back up.
    packs: bool,
}

impl Deployment {
    fn load_all(rules: &Rules, kinds: &mut Vec<String>, side: Side) -> Vec<Self> {
        [
            (side.force()[0], side.buildings()[0], Role::ConstructionYard),
            (side.force()[1], side.buildings()[2], Role::Refinery),
        ]
        .into_iter()
        .filter_map(|(vehicle, building, role)| {
            Self::load_pair(rules, kinds, vehicle, building, role)
        })
        .collect()
    }

    fn load_pair(
        rules: &Rules,
        kinds: &mut Vec<String>,
        vehicle_id: &str,
        building_id: &str,
        expected_role: Role,
    ) -> Option<Self> {
        let vehicle = rules.techno(vehicle_id)?;
        if !vehicle.defined || vehicle.kind != TechnoKind::Vehicle {
            return None;
        }
        let building = rules.techno(building_id)?;
        if !building.defined
            || building.kind != TechnoKind::Building
            || building_role(building) != expected_role
        {
            return None;
        }
        let (w, h) = building.art.as_ref()?.foundation?;
        if w == 0 || h == 0 {
            return None;
        }
        if !vehicle
            .deploys_into
            .as_deref()
            .is_some_and(|target| target.eq_ignore_ascii_case(&building.id))
        {
            return None;
        }
        let vehicle_index = kinds
            .iter()
            .position(|id| id.eq_ignore_ascii_case(&vehicle.id))?;
        let vehicle_kind = u16::try_from(vehicle_index).ok()?;
        let building_index = kinds
            .iter()
            .position(|id| id.eq_ignore_ascii_case(&building.id))
            .unwrap_or(kinds.len());
        let building_kind = u16::try_from(building_index).ok()?;
        if building_index == kinds.len() {
            kinds.push(building.id.clone());
        }
        let packs = building
            .undeploys_into
            .as_deref()
            .is_some_and(|target| target.eq_ignore_ascii_case(&vehicle.id));
        Some(Self {
            vehicle_kind,
            building_kind,
            vehicle: unit_spec(rules, vehicle),
            packs,
            building: building_spec(rules, kinds, building, w, h),
        })
    }
}

/// One sidebar slot: a rules unit or structure the player can build.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Buildable {
    pub id: String,
    #[serde(skip)]
    pub name: String,
    /// Filtering never changes the production kind tag.
    #[serde(skip)]
    pub category: BuildCategory,
    #[serde(serialize_with = "serialize_setup_factory")]
    pub factory: Factory,
    pub cost: i64,
    /// Build time at full power in ticks (rules `BuildSpeed`).
    pub ticks: u32,
    /// Cameo as RGBA (w, h, pixels) when the art resolved.
    #[serde(skip)]
    pub cameo: Option<(u32, u32, Vec<u8>)>,
    /// Rules `Prerequisite=` tokens (type ids or generic groups).
    prerequisite: Vec<String>,
    /// Rules `PrerequisiteOverride=` tokens: owning any one suffices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prerequisite_override: Vec<String>,
    #[serde(serialize_with = "serialize_setup_product")]
    product: Product,
}

fn serialize_setup_factory<S: serde::Serializer>(
    factory: &Factory,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&factory.setup_host(), serializer)
}

fn serialize_setup_product<S: serde::Serializer>(
    product: &Product,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&product.without_weapon_source(), serializer)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BuildCategory {
    #[default]
    Structures,
    Defences,
    Infantry,
    Vehicles,
}

impl BuildCategory {
    fn from_techno(t: &yr_rules::TechnoType) -> Self {
        match t.kind {
            TechnoKind::Building
                if t.build_category
                    .as_deref()
                    .is_some_and(|c| c.eq_ignore_ascii_case("Combat")) =>
            {
                Self::Defences
            }
            TechnoKind::Building => Self::Structures,
            TechnoKind::Infantry => Self::Infantry,
            _ => Self::Vehicles,
        }
    }
}

impl Buildable {
    /// Footprint in cells for structures, `None` for units.
    pub fn footprint(&self) -> Option<(u16, u16)> {
        match self.product {
            Product::Building(b) => Some((b.w, b.h)),
            Product::Unit(_) => None,
        }
    }
}

/// The player's country. `[Countries]` lists Americans first, the
/// skirmish dialog's default; it decides `RequiredHouses=` and
/// `ForbiddenHouses=` (no sniper, Airforce Command instead of the
/// generic air pad).
pub const PLAYER_COUNTRY: &str = "Americans";

/// Baseline tick rate used to convert rule times into simulation ticks.
pub const TICKS_PER_SEC: u64 = 15;

const PLAYER: u8 = yr_sim::OWNER_PLAYER;
const ENEMY: u8 = yr_sim::OWNER_ENEMY;
const NEUTRAL: u8 = yr_sim::OWNER_NEUTRAL;
/// Ten cells is as far as `Sight` reaches. A higher value works like ten.
const MAX_RULES_SIGHT: i64 = 10;

/// Effective starts for `[Waypoints]` keys 0 through 7, in index order.
pub fn start_waypoints(map: &MapFile) -> Vec<(u16, u16)> {
    crate::frontend::start_points(&map.ini)
        .into_iter()
        .flatten()
        .collect()
}

fn armor_idx(rules_techno: &yr_rules::TechnoType) -> u8 {
    rules_techno
        .armor
        .and_then(|a| Armor::ALL.iter().position(|x| *x == a))
        .unwrap_or(0) as u8
}

fn vehicle_turn_rate(rules: &Rules, id: &str) -> u8 {
    rules
        .techno(id)
        .filter(|ty| ty.kind == TechnoKind::Vehicle)
        .and_then(|ty| ty.rot)
        .and_then(|rate| u8::try_from(rate).ok())
        .unwrap_or(0)
}

fn garrison_type(rules: &Rules, id: &str) -> yr_sim::GarrisonType {
    use yr_sim::GarrisonType;
    let Some(t) = rules.techno(id) else {
        return GarrisonType::Ineligible;
    };
    match t.kind {
        TechnoKind::Infantry if t.occupier == Some(true) => GarrisonType::Infantry,
        TechnoKind::Building if t.can_be_occupied == Some(true) => t
            .max_number_occupants
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| *n > 0)
            .map_or(GarrisonType::Ineligible, |n| {
                if t.civilian_garrison() {
                    GarrisonType::Building(n)
                } else {
                    GarrisonType::Bunker(n)
                }
            }),
        _ => GarrisonType::Ineligible,
    }
}

fn techno_loco(t: &yr_rules::TechnoType) -> Loco {
    match t.kind {
        TechnoKind::Infantry => Loco::Foot,
        TechnoKind::Aircraft => Loco::Fly,
        TechnoKind::Vehicle if t.is_hover_vehicle() => Loco::Hover,
        TechnoKind::Vehicle
            if t.naval == Some(true)
                && t.speed_type
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("Float")) =>
        {
            Loco::Ship
        }
        _ => Loco::Track,
    }
}

/// Keep the original stored budget for setup fingerprints and old saves.
/// The simulation applies the movement profile before terrain modifiers.
fn techno_speed(t: &yr_rules::TechnoType) -> Fix {
    Fix::from_raw((t.speed.unwrap_or(4) * 256 / 10) as i32)
}

fn cell_centre((x, y): StartCell) -> (Fix, Fix) {
    let centre = |v| Fix::from_int(i32::from(v)) + Fix::from_raw(128);
    (centre(x), centre(y))
}

fn place_unit(
    kinds: &mut Vec<String>,
    next_id: &mut u32,
    rules: &Rules,
    id: &str,
    (x, y): (Fix, Fix),
    owner: u8,
    commands: &mut Vec<Command>,
) -> Option<u32> {
    let t = rules.techno(id)?;
    let weapon = t
        .primary
        .as_deref()
        .and_then(|w| yr_sim::WeaponSpec::trigger(rules, w));
    let before = *next_id;
    *next_id += 1;
    commands.push(Command::Spawn {
        kind: intern(kinds, id),
        x,
        y,
        loco: techno_loco(t),
        speed: techno_speed(t),
        hp: t.strength.unwrap_or(100),
        armor: armor_idx(t),
        weapon,
    });
    commands.push(Command::AssignOwner { id: before, owner });
    Some(before)
}

/// Index of rules id `id` in the session kind table, appending it once.
fn intern(kinds: &mut Vec<String>, id: &str) -> u16 {
    let i = kinds.iter().position(|k| k == id).unwrap_or_else(|| {
        kinds.push(id.to_string());
        kinds.len() - 1
    });
    u16::try_from(i).unwrap_or(u16::MAX)
}

fn bounded_rate(value: i64) -> Option<u32> {
    u32::try_from(value)
        .ok()
        .filter(|n| (1..=10_000).contains(n))
}

/// Rules roster for a structure that releases slaves. Hostile counts and
/// rates are dropped instead of being copied into the sim.
fn slave_roster(
    rules: &Rules,
    kinds: &mut Vec<String>,
    building: &yr_rules::TechnoType,
) -> Option<yr_sim::SlaveSpec> {
    let slave_id = building.enslaves.as_deref()?;
    let count = u8::try_from(building.slaves_number?)
        .ok()
        .filter(|n| (1..=16).contains(n))?;
    let reload = bounded_rate(building.slave_reload_rate?)?;
    let regen = bounded_rate(building.slave_regen_rate?)?;
    let slave = rules.techno(slave_id)?;
    if !slave.defined || slave.kind != TechnoKind::Infantry || slave.slaved != Some(true) {
        return None;
    }
    let capacity = u8::try_from(slave.storage?)
        .ok()
        .filter(|n| (1..=yr_sim::HARVESTER_CAPACITY).contains(n))?;
    let gather_ticks = bounded_rate(slave.harvest_rate?)?;
    let mut unit = unit_spec(rules, slave);
    unit.role = Role::Harvester;
    Some(yr_sim::SlaveSpec {
        kind: intern(kinds, &slave.id),
        unit,
        count,
        reload,
        regen,
        capacity,
        gather_ticks,
    })
}

fn building_spec(
    rules: &Rules,
    kinds: &mut Vec<String>,
    t: &yr_rules::TechnoType,
    w: u8,
    h: u8,
) -> BuildingSpec {
    BuildingSpec {
        w: u16::from(w),
        h: u16::from(h),
        hp: t.strength.unwrap_or(500),
        armor: armor_idx(t),
        power: t.power.unwrap_or(0),
        role: building_role(t),
        adjacent: t.adjacent.unwrap_or(2).clamp(0, 255) as u8,
        base_normal: t.base_normal.unwrap_or(true),
        free_unit: None,
        slaves: slave_roster(rules, kinds, t),
        water_bound: t.water_bound == Some(true) || t.naval == Some(true),
    }
}

/// What the sim needs to spawn a unit of rules type `t`.
fn unit_spec(rules: &Rules, t: &yr_rules::TechnoType) -> UnitSpec {
    UnitSpec {
        loco: techno_loco(t),
        speed: techno_speed(t),
        hp: t.strength.unwrap_or(100),
        armor: armor_idx(t),
        weapon: t
            .primary
            .as_deref()
            .and_then(|w| yr_sim::WeaponSpec::trigger(rules, w)),
        role: if t.harvester == Some(true) {
            Role::Harvester
        } else {
            Role::Combat
        },
    }
}

/// Whether `t` is open to `country` under `RequiredHouses=`/`ForbiddenHouses=`.
fn house_allows(t: &yr_rules::TechnoType, country: &str) -> bool {
    let named = |list: &[String]| list.iter().any(|h| h.eq_ignore_ascii_case(country));
    (t.required_houses.is_empty() || named(&t.required_houses)) && !named(&t.forbidden_houses)
}

/// Validate the selected country's generated force.
/// Map-authored objects do not pass through this generated-force filter.
fn country_type<'a>(
    rules: &'a Rules,
    id: &str,
    kind: TechnoKind,
    country: Country,
) -> Result<&'a yr_rules::TechnoType, String> {
    let country = country.id();
    let t = rules
        .techno(id)
        .filter(|t| t.defined && t.kind == kind)
        .ok_or_else(|| format!("Skirmish setup requires the defined {kind:?} type {id}"))?;
    if !t.owner.iter().any(|h| h.eq_ignore_ascii_case(country)) || !house_allows(t, country) {
        return Err(format!("Skirmish setup requires {id} to allow {country}"));
    }
    Ok(t)
}

fn validate_country_setup(
    fs: &AssetFs,
    rules: &Rules,
    theater: Theater,
    country: Country,
) -> Result<(), String> {
    let side = country.side();
    for id in side.buildings() {
        let t = country_type(rules, id, TechnoKind::Building, country)?;
        let name = yr_render::building_shp_candidates(&t.image.to_ascii_uppercase(), theater)
            .into_iter()
            .find(|name| fs.read(name).is_some())
            .ok_or_else(|| format!("Skirmish setup requires {id} building art"))?;
        if !fs
            .read(&name)
            .and_then(|data| yr_formats::ShpFile::parse(data).ok())
            .is_some_and(|s| !s.frames.is_empty())
        {
            return Err(format!("Skirmish setup cannot decode {id} art {name}"));
        }
    }
    for id in side.force() {
        let t = country_type(
            rules,
            id,
            if id == side.force()[3] {
                TechnoKind::Infantry
            } else {
                TechnoKind::Vehicle
            },
            country,
        )?;
        let image = t.image.to_ascii_uppercase();
        let voxel = t.art.as_ref().is_some_and(|a| a.voxel);
        let name = format!("{image}.{}", if voxel { "VXL" } else { "SHP" });
        let data = fs
            .read(&name)
            .ok_or_else(|| format!("Skirmish setup requires {id} art {name}"))?;
        let valid = if voxel {
            yr_formats::VxlFile::parse(data).is_ok()
        } else {
            yr_formats::ShpFile::parse(data).is_ok_and(|s| !s.frames.is_empty())
        };
        if !valid {
            return Err(format!("Skirmish setup cannot decode {id} art {name}"));
        }
        if id == side.force()[1] {
            let refinery = side.buildings()[2];
            let gathers = t.harvester == Some(true)
                || t.deploys_into
                    .as_deref()
                    .is_some_and(|into| into.eq_ignore_ascii_case(refinery));
            if !gathers {
                return Err(format!(
                    "Skirmish setup requires {id} to harvest or deploy into {refinery}"
                ));
            }
        }
    }
    Ok(())
}

/// Retain one MCV and miner, then repeat four tanks and four infantry
/// when a map requests more than the retail ten-unit force.
fn starting_kind_for(side: Side, index: usize) -> &'static str {
    if side == Side::Allied {
        return starting_kind(index);
    }
    let force = side.force();
    match index {
        0 => force[0],
        1 => force[1],
        i if (i - 2) % 8 < 4 => force[2],
        _ => force[3],
    }
}

fn starting_kind(index: usize) -> &'static str {
    match index {
        0 => "AMCV",
        1 => "CMIN",
        i if (i - 2) % 8 < 4 => "MTNK",
        _ => "E1",
    }
}

fn starting_count(rules: &Rules, grid: &TerrainGrid) -> Result<usize, String> {
    let count = rules.skirmish.unit_count.unwrap_or(10);
    let cells = grid.width() * grid.height();
    usize::try_from(count)
        .ok()
        .filter(|&n| n <= cells)
        .ok_or_else(|| format!("Skirmish setup UnitCount={count} is outside this map's capacity"))
}

/// First passable cell at or after `start`, scanning expanding offsets.
fn free_cell(
    grid: &TerrainGrid,
    loco: Loco,
    start: (u16, u16),
    sim: &Sim,
    taken_cells: &[(u16, u16)],
) -> Option<(u16, u16)> {
    for r in 0..12i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let (x, y) = (i32::from(start.0) + dx, i32::from(start.1) + dy);
                if x < 0 || y < 0 || x > u16::MAX as i32 || y > u16::MAX as i32 {
                    continue;
                }
                let (x, y) = (x as u16, y as u16);
                if !grid.passable(loco, x, y) {
                    continue;
                }
                let taken = taken_cells.contains(&(x, y))
                    || sim
                        .units()
                        .iter()
                        .any(|u| u.x.to_int_floor() as u16 == x && u.y.to_int_floor() as u16 == y);
                if !taken {
                    return Some((x, y));
                }
            }
        }
    }
    None
}

struct BaseSpec<'a> {
    yard: &'a str,
    power_plant: &'a str,
    refinery: &'a str,
    extra: &'a [&'a str],
}

struct PlaceCtx<'a> {
    next_id: &'a mut u32,
    taken_cells: &'a mut Vec<(u16, u16)>,
    kinds: &'a mut Vec<String>,
    rules: &'a Rules,
    grid: &'a TerrainGrid,
}

fn place_base(
    ctx: &mut PlaceCtx,
    near: (u16, u16),
    owner: u8,
    spec: &BaseSpec,
    reserve_dock: bool,
    commands: &mut Vec<Command>,
) {
    let (rules, grid) = (ctx.rules, ctx.grid);
    let (next_id, taken_cells) = (&mut *ctx.next_id, &mut *ctx.taken_cells);
    let defs = [
        (spec.yard, Role::Combat),
        (spec.power_plant, Role::Combat),
        (spec.refinery, Role::Refinery),
    ];
    let mut placed: Vec<(String, Role)> = defs.iter().map(|(a, b)| (a.to_string(), *b)).collect();
    placed.extend(spec.extra.iter().map(|e| (e.to_string(), Role::Combat)));
    let mut worker_dock = None;
    for (id, role) in placed {
        let Some(t) = rules.techno(&id) else { continue };
        let role = match building_role(t) {
            Role::Combat => role,
            derived => derived,
        };
        let (fw, fh) = t
            .art
            .as_ref()
            .and_then(|a| a.foundation)
            .unwrap_or((2u8, 2u8));
        let (fw, fh) = (u16::from(fw), u16::from(fh));
        // Find a free footprint whose cells are all passable now.
        let mut spot = None;
        'scan: for r in 0..16i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    let (x, y) = (i32::from(near.0) + dx, i32::from(near.1) + dy);
                    let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                        continue;
                    };
                    if x.checked_add(fw.saturating_sub(1)).is_none()
                        || y.checked_add(fh.saturating_sub(1)).is_none()
                    {
                        continue;
                    }
                    let ok = (0..fh).all(|oy| {
                        (0..fw).all(|ox| {
                            grid.cell(x + ox, y + oy).is_some_and(|c| !c.building)
                                && !taken_cells.contains(&(x + ox, y + oy))
                        })
                    });
                    if ok {
                        spot = Some((x, y));
                        break 'scan;
                    }
                }
            }
        }
        let Some((x, y)) = spot else { continue };
        for oy in 0..fh {
            for ox in 0..fw {
                taken_cells.push((x + ox, y + oy));
            }
        }
        let building_id = *next_id;
        *next_id += 1;
        commands.push(Command::PlaceBuilding {
            kind: intern(ctx.kinds, &id),
            x,
            y,
            w: fw,
            h: fh,
            hp: t.strength.unwrap_or(500),
            armor: armor_idx(t),
            power: t.power.unwrap_or(0),
            owner,
            role,
        });
        if let Some(slaves) = slave_roster(rules, ctx.kinds, t) {
            worker_dock = Some((x, y, fw, fh));
            commands.push(Command::ArmSlaves {
                id: building_id,
                slaves,
            });
        }
    }
    // Leave one walkable entrance after all the base footprints are known.
    if let Some((x, y, w, h)) = worker_dock.filter(|_| reserve_dock) {
        for cy in y.saturating_sub(1)..=y.saturating_add(h) {
            for cx in x.saturating_sub(1)..=x.saturating_add(w) {
                if grid.passable(Loco::Foot, cx, cy) && !taken_cells.contains(&(cx, cy)) {
                    taken_cells.push((cx, cy));
                    return;
                }
            }
        }
    }
}

/// Load a session straight from a game dir + map name (window entry point).
/// Mirrors the retail test: map INI overrides merge into the rules.
pub fn load(gamedir: &str, map_name: &str, seed: u64) -> Result<Session, String> {
    load_with_options(gamedir, map_name, seed, StartOptions::default())
}

pub fn load_with_options(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
) -> Result<Session, String> {
    let config = if options.shared_forces {
        MatchConfig::default()
    } else {
        MatchConfig::implicit()
    };
    load_with_config(gamedir, map_name, seed, options, config)
}

pub fn load_with_config(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
) -> Result<Session, String> {
    load_with_config_and_cancel(gamedir, map_name, seed, options, config, &|| false)
}

/// Reconstruct a match while allowing rules parsing and terrain preparation to stop.
pub fn load_with_config_and_cancel(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
    cancelled: &dyn Fn() -> bool,
) -> Result<Session, String> {
    load_with_map_and_cancel(gamedir, map_name, seed, options, config, cancelled)
        .map(|loaded| loaded.session)
}

/// Session and the map inputs used to construct it.
pub struct LoadedSession {
    pub session: Session,
    pub assets: AssetFs,
    pub map: MapFile,
}

/// Keep the parsed map and mounted catalog for subsequent rendering.
pub fn load_with_map_and_cancel(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
    cancelled: &dyn Fn() -> bool,
) -> Result<LoadedSession, String> {
    load_with_map_and_rules(
        gamedir,
        map_name,
        seed,
        options,
        config,
        MatchRules::Current,
        cancelled,
    )
}

/// Compatibility entry point for callers selecting the original SplitMix profile.
pub fn load_with_map_and_kernels(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
    legacy_kernels: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<LoadedSession, String> {
    let rules = if legacy_kernels {
        MatchRules::SplitMix
    } else {
        MatchRules::Current
    };
    load_with_map_and_rules(gamedir, map_name, seed, options, config, rules, cancelled)
}

/// Rebuild the selected setup, retaining the previous simulation rules for a restart.
pub fn load_with_map_and_rules(
    gamedir: &str,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
    setup: impl Into<SetupMode>,
    cancelled: &dyn Fn() -> bool,
) -> Result<LoadedSession, String> {
    let mode = setup.into();
    let loaded = load_with_setup(
        || {
            AssetFs::open_with_cancel(std::path::Path::new(gamedir), cancelled)
                .map_err(|e| e.to_string())
        },
        map_name,
        seed,
        options,
        config,
        mode,
        cancelled,
    )?;
    if let Some(hash) = mode.saved_setup {
        if loaded.session.setup_hash != hash {
            return Err("The map or rules changed since this match started".into());
        }
    }
    Ok(loaded)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MatchRules {
    Current,
    InstantDeployment,
    CalibratedTurns,
    UnscaledTurns,
    InstantTurns,
    SplitMix,
}

/// The starting positions are fingerprinted. Factory exit rules are
/// stored in the terrain payload and must be carried separately on restart.
#[derive(Clone, Copy)]
pub struct SetupMode {
    rules: MatchRules,
    saved_setup: Option<u64>,
    measured_steering: bool,
    crushing: bool,
    omni_crushing: bool,
    nearest_refinery: bool,
    explosions: bool,
    veterancy: bool,
    rank_bonuses: bool,
    elite_weapons: bool,
    elite_missiles: bool,
    charge_turrets: bool,
    gattlings: bool,
    defence_gattlings: bool,
    defence_turns: bool,
    vehicle_aim: bool,
    build_limits: bool,
    split_shots: bool,
    base_defences: bool,
    idle_miners: bool,
    stuck_structures: bool,
    prism_support: bool,
    tesla_charge: bool,
    reachable_ore: bool,
    defence_wind_up: bool,
    depot_repairs: bool,
    naval: bool,
    fleet: bool,
    diving: bool,
    rocket_aim: bool,
    parasites: bool,
    air: bool,
    attack_move_ranges: bool,
    stationary_guards: bool,
    passing_fire: bool,
    unit_orders: bool,
    open_topped: bool,
    tank_bunkers: bool,
    suicide_rules: bool,
    ground_fire: bool,
    support_buildings: bool,
    mind_control: bool,
    vision: bool,
    demolitions: bool,
    walls: bool,
    wall_shots: bool,
    radiation: bool,
    hover: bool,
    powered: bool,
    vehicle_transports: bool,
    scores: bool,
    force_shield: bool,
    powers: Option<bool>,
    walk_out: bool,
    roll_out: bool,
}

impl From<MatchRules> for SetupMode {
    fn from(rules: MatchRules) -> Self {
        Self {
            rules,
            saved_setup: None,
            measured_steering: true,
            crushing: true,
            omni_crushing: true,
            nearest_refinery: true,
            explosions: true,
            veterancy: true,
            rank_bonuses: true,
            elite_weapons: true,
            elite_missiles: true,
            charge_turrets: true,
            gattlings: true,
            defence_gattlings: true,
            defence_turns: true,
            vehicle_aim: true,
            build_limits: true,
            split_shots: true,
            base_defences: true,
            idle_miners: true,
            stuck_structures: true,
            prism_support: true,
            tesla_charge: true,
            reachable_ore: true,
            defence_wind_up: true,
            depot_repairs: true,
            naval: true,
            fleet: true,
            diving: true,
            rocket_aim: true,
            parasites: true,
            air: true,
            attack_move_ranges: true,
            stationary_guards: true,
            passing_fire: true,
            unit_orders: true,
            open_topped: true,
            tank_bunkers: true,
            suicide_rules: true,
            ground_fire: true,
            support_buildings: true,
            mind_control: true,
            vision: true,
            demolitions: true,
            walls: true,
            wall_shots: true,
            radiation: true,
            hover: true,
            powered: true,
            vehicle_transports: true,
            scores: true,
            force_shield: true,
            powers: Some(true),
            walk_out: true,
            roll_out: true,
        }
    }
}

impl SetupMode {
    pub fn with_superweapons(mut self, enabled: bool) -> Self {
        self.force_shield = enabled;
        self.powers = self.powers.map(|_| enabled);
        self
    }

    pub fn superweapons_enabled(&self) -> bool {
        self.powers.unwrap_or(self.force_shield)
    }

    pub fn without_radiation(mut self) -> Self {
        self.radiation = false;
        self
    }

    /// The setup of a saved match. Its walls decide the list of kinds and
    /// where the starting units stand, so the save has to name them.
    pub(crate) fn saved(hash: u64, walls: bool) -> Self {
        Self {
            saved_setup: Some(hash),
            walls,
            ..MatchRules::Current.into()
        }
    }
}

pub(crate) fn load_with_setup(
    open_assets: impl FnOnce() -> Result<AssetFs, String>,
    map_name: &str,
    seed: u64,
    options: StartOptions,
    config: MatchConfig,
    mode: SetupMode,
    cancelled: &dyn Fn() -> bool,
) -> Result<LoadedSession, String> {
    options.validate()?;
    config.validate()?;
    if !options.shared_forces && config != MatchConfig::implicit() {
        return Err("Legacy starting forces cannot use participant overrides".into());
    }
    let mut fs = open_assets()?;
    let raw = fs.read_map_with_cancel(map_name, cancelled)?;
    let map = MapFile::parse_with_cancel(&String::from_utf8_lossy(&raw), cancelled)
        .map_err(|e| e.to_string())?;
    let rules_ini = fs
        .read_ini_with_cancel("RULESMD.INI", cancelled)?
        .ok_or("rulesmd.ini not found")?
        .merge_with_cancel(&map.ini, cancelled)
        .map_err(|error| error.to_string())?;
    let art_ini = fs
        .read_ini_with_cancel("ARTMD.INI", cancelled)?
        .ok_or("artmd.ini not found")?;
    let mut rules = Rules::load_with_cancel(&rules_ini, &art_ini, cancelled)?;
    if let Some(credits) = options.credits {
        rules.skirmish.money = Some(credits);
    }
    if let Some(units) = options.units {
        rules.skirmish.unit_count = Some(i64::from(units));
    }
    let overlay_types = yr_render::type_list(&rules_ini, "OverlayTypes");
    let addon_vehicles = fs
        .addon_ini_patch("RULESMD.INI")
        .map_or_else(HashSet::new, |patch| addon_vehicle_ids(patch, &map.ini));
    let empty = HashSet::new();
    let profile = MatchSetup {
        seed,
        match_rules: mode.rules,
        measured_steering: mode.measured_steering,
        crushing: mode.crushing,
        omni_crushing: mode.omni_crushing,
        nearest_refinery: mode.nearest_refinery,
        explosions: mode.explosions,
        veterancy: mode.veterancy,
        rank_bonuses: mode.rank_bonuses,
        elite_weapons: mode.elite_weapons,
        elite_missiles: mode.elite_missiles,
        charge_turrets: mode.charge_turrets,
        gattlings: mode.gattlings,
        defence_gattlings: mode.defence_gattlings,
        defence_turns: mode.defence_turns,
        vehicle_aim: mode.vehicle_aim,
        build_limits: mode.build_limits,
        split_shots: mode.split_shots,
        base_defences: mode.base_defences,
        idle_miners: mode.idle_miners,
        stuck_structures: mode.stuck_structures,
        prism_support: mode.prism_support,
        tesla_charge: mode.tesla_charge,
        reachable_ore: mode.reachable_ore,
        defence_wind_up: mode.defence_wind_up,
        depot_repairs: mode.depot_repairs,
        naval: mode.naval,
        fleet: mode.fleet,
        diving: mode.diving,
        rocket_aim: mode.rocket_aim,
        parasites: mode.parasites,
        air: mode.air,
        attack_move_ranges: mode.attack_move_ranges,
        stationary_guards: mode.stationary_guards,
        passing_fire: mode.passing_fire,
        unit_orders: mode.unit_orders,
        open_topped: mode.open_topped,
        tank_bunkers: mode.tank_bunkers,
        suicide_rules: mode.suicide_rules,
        ground_fire: mode.ground_fire,
        support_buildings: mode.support_buildings,
        mind_control: mode.mind_control,
        vision: mode.vision,
        demolitions: mode.demolitions,
        walls: mode.walls,
        wall_shots: mode.wall_shots,
        radiation: mode.radiation,
        hover: mode.hover,
        powered: mode.powered,
        vehicle_transports: mode.vehicle_transports,
        scores: mode.scores,
        force_shield: mode.force_shield,
        powers: mode.powers,
        walk_out: mode.walk_out,
        roll_out: mode.roll_out,
        legacy_auto_starts: false,
        layout: opening::Layout::Varied { scatter: true },
        legacy_terrain: false,
        shared_forces: options.shared_forces,
        engineer_slots: true,
        config: &config,
        addon_vehicles: &addon_vehicles,
        pack: &addon_vehicles,
        rules_ini: Some(&rules_ini),
        art_ini: &art_ini,
    };
    // Remember cancellation without asking the loader for another progress
    // checkpoint after it has already stopped.
    let stopped = std::cell::Cell::new(false);
    let check_cancelled = || {
        let stop = cancelled();
        stopped.set(stop);
        stop
    };
    let mut build = |profile| {
        setup_profile(
            &mut fs,
            &map,
            &rules,
            &overlay_types,
            profile,
            &check_cancelled,
        )
    };
    let mut session = build(profile);
    let saved_setup = mode.saved_setup;
    // Spawn coordinates are part of the setup hash. Try the previous
    // ring and infantry layouts before the older terrain and yard rules.
    let mismatch = |candidate: &Result<Session, String>| {
        !stopped.get()
            && saved_setup
                .is_some_and(|hash| !candidate.as_ref().is_ok_and(|s| s.setup_hash == hash))
    };
    let mut layouts = vec![(profile.layout, false)];
    if options.shared_forces && config.mobile_start {
        layouts.extend(
            [
                opening::Layout::Varied { scatter: false },
                opening::Layout::Field,
                opening::Layout::Grouped,
                opening::Layout::Separate,
            ]
            .map(|layout| (layout, false)),
        );
    }
    if options.shared_forces {
        layouts.push((opening::Layout::Separate, true));
    }
    // A save made before an add-on vehicle was installed lists none of it.
    let packs = [
        Some(&addon_vehicles),
        (!addon_vehicles.is_empty()).then_some(&empty),
    ];
    let retries = packs.into_iter().flatten().flat_map(|addon_vehicles| {
        layouts
            .iter()
            .map(move |&(layout, legacy_terrain)| MatchSetup {
                layout,
                legacy_terrain,
                addon_vehicles,
                ..profile
            })
    });
    // The first of them is built already.
    for retry in retries.skip(1) {
        if !mismatch(&session) {
            break;
        }
        session = build(retry);
    }
    let profile = MatchSetup {
        layout: opening::Layout::Separate,
        legacy_terrain: true,
        ..profile
    };
    if let Some(hash) = saved_setup.filter(|_| mismatch(&session)) {
        let aliased_automatic_starts = config.second_computer.is_none()
            && config.players.iter().all(|player| player.start.is_none())
            && matches!(start_waypoints(&map).as_slice(), [first, second, ..] if first == second);
        // Earlier matches can omit the reserved dock, use SplitMix or predate
        // installed sidebar additions. Only aliased Auto starts need the old
        // start assignment. Accept a candidate only on an exact setup key.
        // The infantry catalogue sets the numeric kind tags for the entire
        // match. Retry the old list only when its exact setup hash is requested.
        let candidates = [
            Some((MatchRules::Current, &addon_vehicles, true)),
            Some((MatchRules::Current, &addon_vehicles, false)),
            (!addon_vehicles.is_empty()).then_some((MatchRules::Current, &empty, true)),
            (!addon_vehicles.is_empty()).then_some((MatchRules::Current, &empty, false)),
            Some((MatchRules::InstantTurns, &addon_vehicles, false)),
            (!addon_vehicles.is_empty()).then_some((MatchRules::InstantTurns, &empty, false)),
            Some((MatchRules::SplitMix, &addon_vehicles, false)),
            (!addon_vehicles.is_empty()).then_some((MatchRules::SplitMix, &empty, false)),
        ];
        // Do not retry a cancelled load as an older movement profile.
        let start_policies = [(false, session.is_ok()), (true, aliased_automatic_starts)]
            .into_iter()
            .filter_map(|(legacy, supported)| supported.then_some(legacy));
        'compatibility: for legacy_auto_starts in start_policies {
            for (match_rules, addon_vehicles, engineer_slots) in candidates
                .into_iter()
                .flatten()
                // Older mobile matches centred the vehicle on the reserved
                // yard even when the waypoint itself was clear beside ore.
                .skip(usize::from(!legacy_auto_starts && !config.mobile_start))
            {
                match setup_profile(
                    &mut fs,
                    &map,
                    &rules,
                    &overlay_types,
                    MatchSetup {
                        match_rules,
                        legacy_auto_starts,
                        layout: opening::Layout::LegacyYard,
                        addon_vehicles,
                        engineer_slots,
                        ..profile
                    },
                    cancelled,
                ) {
                    Ok(candidate) if hash == candidate.setup_hash => {
                        session = Ok(candidate);
                        break 'compatibility;
                    }
                    Err(error) if !aliased_automatic_starts || cancelled() => return Err(error),
                    _ => {}
                }
            }
        }
    }
    let mut session = session?;
    session.start_options = options;
    if crate::snapshot::valid_map_reference(map_name) && fs.read(map_name).is_some() {
        session.source_map = Some(map_name.to_owned());
    }
    Ok(LoadedSession {
        session,
        assets: fs,
        map,
    })
}

fn addon_vehicle_ids(patch: &yr_formats::IniFile, map: &yr_formats::IniFile) -> HashSet<String> {
    let Some(list) = patch.section("VehicleTypes") else {
        return HashSet::new();
    };
    let by_key = |section: &yr_formats::IniSection| {
        section
            .entries
            .iter()
            .map(|(key, value)| (key.to_ascii_uppercase(), value.trim().to_ascii_uppercase()))
            .collect::<HashMap<_, _>>()
    };
    let map_entries = map
        .section("VehicleTypes")
        .map_or_else(HashMap::new, by_key);
    by_key(list)
        .into_iter()
        .filter(|(key, id)| {
            map_entries
                .get(key)
                .is_none_or(|replacement| replacement == id)
        })
        .filter_map(|(_, id)| yr_rules::value::parse_ref(&id))
        .collect()
}

/// Build a session for `map` on the opened install.
pub fn setup(
    fs: &mut AssetFs,
    map: &MapFile,
    rules: &Rules,
    overlay_types: &[String],
    seed: u64,
) -> Result<Session, String> {
    let art_ini = fs.read_ini("ARTMD.INI").unwrap_or_default();
    setup_profile(
        fs,
        map,
        rules,
        overlay_types,
        MatchSetup {
            seed,
            match_rules: MatchRules::Current,
            measured_steering: true,
            crushing: true,
            omni_crushing: true,
            nearest_refinery: true,
            explosions: true,
            veterancy: true,
            rank_bonuses: true,
            elite_weapons: true,
            elite_missiles: true,
            charge_turrets: true,
            gattlings: true,
            defence_gattlings: true,
            defence_turns: true,
            vehicle_aim: true,
            build_limits: true,
            split_shots: true,
            base_defences: true,
            idle_miners: true,
            stuck_structures: true,
            prism_support: true,
            tesla_charge: true,
            reachable_ore: true,
            defence_wind_up: true,
            depot_repairs: true,
            naval: true,
            fleet: true,
            diving: true,
            rocket_aim: true,
            parasites: true,
            air: true,
            attack_move_ranges: true,
            stationary_guards: true,
            passing_fire: true,
            unit_orders: true,
            open_topped: true,
            tank_bunkers: true,
            suicide_rules: true,
            ground_fire: true,
            support_buildings: true,
            mind_control: true,
            vision: true,
            demolitions: true,
            walls: true,
            wall_shots: true,
            radiation: true,
            hover: true,
            powered: true,
            vehicle_transports: true,
            scores: true,
            force_shield: true,
            powers: Some(true),
            walk_out: true,
            roll_out: true,
            legacy_auto_starts: false,
            layout: opening::Layout::Varied { scatter: true },
            legacy_terrain: false,
            shared_forces: true,
            engineer_slots: true,
            config: &MatchConfig::default(),
            addon_vehicles: &HashSet::new(),
            pack: &HashSet::new(),
            rules_ini: None,
            art_ini: &art_ini,
        },
        &|| false,
    )
}

type StartCell = (u16, u16);

fn free_for_all_starts(
    config: &MatchConfig,
    authored: [Option<StartCell>; 8],
    grid: &TerrainGrid,
) -> Result<[Option<StartCell>; 3], String> {
    let authored = crate::frontend::passable_start_points(authored, grid);
    let mut starts = [None; 3];
    for (slot, (_, player)) in config.participants().enumerate() {
        if let Some(index) = player.start {
            let cell = authored[usize::from(index)]
                .ok_or("The selected starting position is missing or impassable")?;
            if starts.contains(&Some(cell)) {
                return Err("Choose different starting positions".into());
            }
            starts[slot] = Some(cell);
        }
    }
    for slot in 0..starts.len() {
        if starts[slot].is_none() {
            starts[slot] = Some(
                authored
                    .into_iter()
                    .flatten()
                    .find(|&cell| !starts.contains(&Some(cell)))
                    .ok_or("Free-for-all requires three distinct passable starting positions")?,
            );
        }
    }
    Ok(starts)
}

fn match_starts(
    config: &MatchConfig,
    map: &MapFile,
    grid: &TerrainGrid,
    legacy_auto_starts: bool,
) -> Result<[Option<StartCell>; 3], String> {
    let authored = crate::frontend::start_points(&map.ini);
    if config.second_computer.is_some() {
        return free_for_all_starts(config, authored, grid);
    }
    let mut waypoints = authored.into_iter().flatten();
    let chosen =
        |owner: usize, fallback: Option<(u16, u16)>| -> Result<Option<(u16, u16)>, String> {
            match config.players[owner].start {
                Some(index) => authored[usize::from(index)].map(Some).ok_or_else(|| {
                    "The selected starting position is missing from this map".into()
                }),
                None => Ok(fallback),
            }
        };
    let enemy_explicit = config.players[1]
        .start
        .and_then(|i| authored[usize::from(i)]);
    let player_default = waypoints.clone().find(|&cell| Some(cell) != enemy_explicit);
    let player_at = chosen(0, player_default)?.unwrap_or((10, 10));
    let enemy_default = if legacy_auto_starts {
        waypoints.nth(1)
    } else {
        waypoints.find(|&cell| cell != player_at)
    };
    let enemy_at = chosen(1, enemy_default)?;
    if !legacy_auto_starts && enemy_at == Some(player_at) {
        return Err("Choose different starting positions".into());
    }
    Ok([Some(player_at), enemy_at, None])
}

#[derive(Clone, Copy)]
struct MatchSetup<'a> {
    seed: u64,
    match_rules: MatchRules,
    measured_steering: bool,
    crushing: bool,
    omni_crushing: bool,
    nearest_refinery: bool,
    explosions: bool,
    veterancy: bool,
    rank_bonuses: bool,
    elite_weapons: bool,
    elite_missiles: bool,
    charge_turrets: bool,
    gattlings: bool,
    defence_gattlings: bool,
    defence_turns: bool,
    vehicle_aim: bool,
    build_limits: bool,
    split_shots: bool,
    base_defences: bool,
    idle_miners: bool,
    stuck_structures: bool,
    prism_support: bool,
    tesla_charge: bool,
    reachable_ore: bool,
    defence_wind_up: bool,
    depot_repairs: bool,
    naval: bool,
    fleet: bool,
    diving: bool,
    rocket_aim: bool,
    parasites: bool,
    air: bool,
    attack_move_ranges: bool,
    stationary_guards: bool,
    passing_fire: bool,
    unit_orders: bool,
    open_topped: bool,
    tank_bunkers: bool,
    suicide_rules: bool,
    ground_fire: bool,
    support_buildings: bool,
    mind_control: bool,
    vision: bool,
    demolitions: bool,
    walls: bool,
    wall_shots: bool,
    radiation: bool,
    hover: bool,
    powered: bool,
    vehicle_transports: bool,
    scores: bool,
    force_shield: bool,
    powers: Option<bool>,
    walk_out: bool,
    roll_out: bool,
    legacy_auto_starts: bool,
    layout: opening::Layout,
    legacy_terrain: bool,
    shared_forces: bool,
    engineer_slots: bool,
    config: &'a MatchConfig,
    addon_vehicles: &'a HashSet<String>,
    /// Every vehicle of the pack, even in a match that lists none of them.
    pack: &'a HashSet<String>,
    rules_ini: Option<&'a yr_formats::IniFile>,
    art_ini: &'a yr_formats::IniFile,
}

fn setup_profile(
    fs: &mut AssetFs,
    map: &MapFile,
    rules: &Rules,
    overlay_types: &[String],
    MatchSetup {
        seed,
        match_rules,
        measured_steering,
        crushing,
        omni_crushing,
        nearest_refinery,
        explosions,
        veterancy,
        rank_bonuses,
        elite_weapons,
        elite_missiles,
        charge_turrets,
        gattlings,
        defence_gattlings,
        defence_turns,
        vehicle_aim,
        build_limits,
        split_shots,
        base_defences,
        idle_miners,
        stuck_structures,
        prism_support,
        tesla_charge,
        reachable_ore,
        defence_wind_up,
        depot_repairs,
        naval,
        fleet,
        diving,
        rocket_aim,
        parasites,
        air,
        attack_move_ranges,
        stationary_guards,
        passing_fire,
        unit_orders,
        open_topped,
        tank_bunkers,
        suicide_rules,
        ground_fire,
        support_buildings,
        mind_control,
        vision,
        demolitions,
        walls,
        wall_shots,
        radiation,
        hover,
        powered,
        vehicle_transports,
        scores,
        force_shield,
        powers,
        walk_out,
        roll_out,
        legacy_auto_starts,
        layout,
        legacy_terrain,
        shared_forces,
        engineer_slots,
        config,
        addon_vehicles,
        pack,
        rules_ini,
        art_ini,
    }: MatchSetup<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Session, String> {
    let theater = Theater::from_map_name(&map.theater).ok_or("unknown theater")?;
    fs.set_theater_with_cancel(theater, cancelled)
        .map_err(|error| error.to_string())?;
    config.validate()?;
    for (_, player) in config.participants() {
        validate_country_setup(fs, rules, theater, player.country)?;
    }
    let mut grid =
        yr_render::build_terrain_with_cancel(fs, map, overlay_types, theater, cancelled)?;
    let walls_enabled = walls && shared_forces && match_rules == MatchRules::Current;
    let mut map_walls: Vec<((u16, u16), String, usize)> = (map.overlay.iter().enumerate())
        .filter(|&(_, &o)| o != yr_formats::map::NO_OVERLAY)
        .filter_map(|(i, &o)| {
            let name = overlay_types.get(usize::from(o))?;
            (rules.techno(name)?.wall == Some(true)).then_some(())?;
            let cell = ((i % 512) as u16, (i / 512) as u16);
            Some((cell, name.clone(), usize::from(map.overlay_data[i])))
        })
        .collect();
    if walls_enabled {
        // The terrain knows some walls by their name only. Without the rest a
        // starting unit could stand in a fence.
        for &((x, y), _, _) in &map_walls {
            grid.set_overlay(x, y, yr_sim::terrain::Overlay::Wall);
        }
    }
    if shared_forces && match_rules == MatchRules::Current && !legacy_terrain {
        grid.configure_land_with_exits(&rules.globals.land, walk_out, roll_out);
    }
    let starts = match_starts(config, map, &grid, legacy_auto_starts)?;
    let player_at = starts[0].expect("the human always has a starting position");
    let free_for_all = config.second_computer.is_some();
    let target_count = starting_count(rules, &grid)?;
    let field = shared_forces
        && matches!(
            match_rules,
            MatchRules::Current | MatchRules::InstantDeployment
        );
    let use_turn_rates = !matches!(match_rules, MatchRules::InstantTurns | MatchRules::SplitMix);
    let mut sim = if match_rules == MatchRules::SplitMix {
        Sim::new_with_legacy_kernels(seed)
    } else {
        Sim::new(seed)
    };
    if let (Some(min), Some(max)) = (
        rules.globals.min_low_power_production_speed,
        rules.globals.max_low_power_production_speed,
    ) {
        let to_fix = |d: yr_rules::Decimal| Fix::from_raw((d.units() * 256 / 1_000_000) as i32);
        sim.set_low_power_speeds(to_fix(min), to_fix(max));
    }
    sim.set_terrain(grid.clone());
    sim.set_credits(rules.skirmish.money.unwrap_or(10_000));

    let player_side = config.players[0].country.side();
    let [yard, power_plant, refinery, war_factory, barracks] = player_side.buildings();
    let names = crate::localization::SidebarNames::load_with_cancel(fs, cancelled)?;
    let extras = CatalogExtras {
        addon_vehicles,
        engineers: engineer_slots && field,
        roster: config.roster,
        walls: walls_enabled,
    };
    let (buildables, mut kinds) = catalog_buildables(
        fs,
        Some(&names),
        rules,
        Some(yard),
        config.players[0].country,
        extras,
        cancelled,
    )?;
    let mut computers = Vec::new();
    for ((owner, player), start) in config.participants().zip(starts).skip(1) {
        let side = player.country.side();
        let (catalog, computer_kinds) = catalog_buildables(
            fs,
            None,
            rules,
            Some(side.buildings()[0]),
            player.country,
            extras,
            cancelled,
        )?;
        for id in &computer_kinds {
            intern(&mut kinds, id);
        }
        computers.push((owner, side, start, catalog));
    }
    let mut cmds: Vec<Command> = Vec::new();
    let mut next_id = sim.next_id_peek();
    let mut taken_cells: Vec<(u16, u16)> = Vec::new();
    let check_placement = |checkpoint: bool| {
        if checkpoint && cancelled() {
            return Err("Initial match placement cancelled");
        }
        Ok(())
    };
    // Map's own pre-placed objects (neutral unless owned otherwise).
    for (index, obj) in map.structures.iter().enumerate() {
        check_placement(index.is_multiple_of(64))?;
        let Some(t) = rules.techno(&obj.kind) else {
            continue;
        };
        next_id += 1;
        let (fw, fh) = t
            .art
            .as_ref()
            .and_then(|a| a.foundation)
            .unwrap_or((1u8, 1u8));
        let (fw, fh) = (u16::from(fw), u16::from(fh));
        if free_for_all || config.mobile_start {
            taken_cells.extend((0..fh).flat_map(|dy| {
                (0..fw).filter_map(move |dx| obj.x.checked_add(dx).zip(obj.y.checked_add(dy)))
            }));
        }
        cmds.push(Command::PlaceMapBuilding {
            kind: intern(&mut kinds, &obj.kind),
            x: obj.x,
            y: obj.y,
            spec: BuildingSpec {
                w: fw,
                h: fh,
                hp: t.strength.unwrap_or(500),
                armor: armor_idx(t),
                power: t.power.unwrap_or(0),
                role: Role::Combat,
                adjacent: 0,
                base_normal: true,
                free_unit: None,
                slaves: None,
                water_bound: false,
            },
            health: obj.health,
            owner: NEUTRAL,
        });
    }
    let afloat = naval && shared_forces && match_rules == MatchRules::Current;
    let hovering = hover && shared_forces && match_rules == MatchRules::Current;
    let mut map_unit_houses = std::collections::BTreeMap::new();
    for (index, obj) in map
        .units
        .iter()
        .chain(&map.infantry)
        .chain(&map.aircraft)
        .enumerate()
    {
        check_placement(index.is_multiple_of(64))?;
        let mut extra = Vec::new();
        if let Some(id) = place_unit(
            &mut kinds,
            &mut next_id,
            rules,
            &obj.kind,
            cell_centre((obj.x, obj.y)),
            NEUTRAL,
            &mut extra,
        ) {
            map_unit_houses.insert(id, (intern(&mut kinds, &obj.kind), obj.owner.clone()));
            // Older matches put ships and hovercraft down as vehicles on land.
            for command in extra.iter_mut() {
                if let Command::Spawn { loco, .. } = command {
                    if (!afloat && *loco == Loco::Ship) || (!hovering && *loco == Loco::Hover) {
                        *loco = Loco::Track;
                    }
                }
            }
            extra.push(Command::SetMapUnitHealth {
                id,
                health: obj.health,
            });
            extra.push(Command::SetMapUnitFacing {
                id,
                facing: obj.initial_facing(),
            });
        }
        cmds.extend(extra);
        taken_cells.push((obj.x, obj.y));
    }
    let openings = if config.mobile_start {
        let starts = std::iter::once((PLAYER, player_side, player_at)).chain(
            computers
                .iter()
                .filter_map(|&(owner, side, cell, _)| Some((owner, side, cell?))),
        );
        opening::place_forces(
            &mut PlaceCtx {
                next_id: &mut next_id,
                taken_cells: &mut taken_cells,
                kinds: &mut kinds,
                rules,
                grid: &grid,
            },
            starts,
            layout,
            seed,
            target_count,
            &mut cmds,
            cancelled,
        )?
    } else {
        // Neutral spawns queued above use predicted ids; owner assignment is
        // inside place_unit via next_id_peek. Starting forces:
        {
            check_placement(true)?;
            let mut ctx = PlaceCtx {
                next_id: &mut next_id,
                taken_cells: &mut taken_cells,
                kinds: &mut kinds,
                rules,
                grid: &grid,
            };
            place_base(
                &mut ctx,
                player_at,
                PLAYER,
                &BaseSpec {
                    yard,
                    power_plant,
                    refinery,
                    extra: &[war_factory, barracks],
                },
                use_turn_rates,
                &mut cmds,
            );
        }
        for index in 0..target_count {
            check_placement(true)?;
            let id = starting_kind_for(player_side, index);
            let loco = rules.techno(id).map(techno_loco).unwrap_or(Loco::Track);
            let Some(cell) = free_cell(&grid, loco, player_at, &sim, &taken_cells) else {
                return Err(format!(
                    "Skirmish setup cannot place all {target_count} starting units near waypoint 0"
                ));
            };
            taken_cells.push(cell);
            let mut extra = Vec::new();
            let uid = place_unit(
                &mut kinds,
                &mut next_id,
                rules,
                id,
                cell_centre(cell),
                PLAYER,
                &mut extra,
            );
            cmds.extend(extra);
            if let Some(uid) = uid.filter(|_| {
                id == player_side.force()[1]
                    && rules.techno(id).and_then(|t| t.harvester) == Some(true)
            }) {
                cmds.push(Command::AssignRole {
                    id: uid,
                    role: Role::Harvester,
                });
            }
        }
        for (owner, enemy_side, enemy_at, _) in &computers {
            let Some(enemy_at) = *enemy_at else { continue };
            check_placement(true)?;
            let enemy_side = *enemy_side;
            let enemy_base = enemy_side.buildings();
            {
                let mut ctx = PlaceCtx {
                    next_id: &mut next_id,
                    taken_cells: &mut taken_cells,
                    kinds: &mut kinds,
                    rules,
                    grid: &grid,
                };
                place_base(
                    &mut ctx,
                    enemy_at,
                    *owner,
                    &BaseSpec {
                        yard: enemy_base[0],
                        power_plant: enemy_base[1],
                        refinery: enemy_base[2],
                        extra: &enemy_base[3..],
                    },
                    use_turn_rates,
                    &mut cmds,
                );
            }
            {
                let count = if shared_forces { target_count } else { 3 };
                for index in 0..count {
                    check_placement(true)?;
                    let id = if shared_forces {
                        starting_kind_for(enemy_side, index)
                    } else {
                        "MTNK"
                    };
                    let loco = rules.techno(id).map(techno_loco).unwrap_or(Loco::Track);
                    let Some(cell) = free_cell(&grid, loco, enemy_at, &sim, &taken_cells) else {
                        if !shared_forces {
                            break;
                        }
                        return Err(format!("Skirmish setup cannot place all {count} computer starting units near ({}, {})", enemy_at.0, enemy_at.1));
                    };
                    taken_cells.push(cell);
                    let mut extra = Vec::new();
                    let uid = place_unit(
                        &mut kinds,
                        &mut next_id,
                        rules,
                        id,
                        cell_centre(cell),
                        *owner,
                        &mut extra,
                    );
                    cmds.extend(extra);
                    if let Some(unit) = uid.filter(|_| {
                        id == enemy_side.force()[1]
                            && rules.techno(id).and_then(|t| t.harvester) == Some(true)
                    }) {
                        cmds.push(Command::AssignRole {
                            id: unit,
                            role: Role::Harvester,
                        });
                    }
                }
            }
        }
        Vec::new()
    };
    check_placement(true)?;
    sim.step(&cmds);
    if free_for_all
        && !config.mobile_start
        && config.participants().any(|(owner, _)| {
            !sim.buildings()
                .iter()
                .any(|b| b.owner == owner && b.role == Role::ConstructionYard)
        })
    {
        return Err("Free-for-all requires room for a construction yard at each start".into());
    }
    let mut catalogs = Vec::new();
    let mut controllers: Vec<_> = computers
        .into_iter()
        .filter(|(_, _, start, _)| start.is_some())
        .map(|(owner, side, _, catalog)| {
            sim.set_credits_of(owner, rules.skirmish.money.unwrap_or(10_000));
            let opening = openings.iter().find(|b| b.owner == owner).map(|b| &b.yard);
            let controller = computer_controller(owner, side, &catalog, rules, &mut kinds, opening);
            catalogs.push(catalog);
            controller
        })
        .collect();
    install_computers(&mut sim, &controllers)?;
    let had_enemy = !controllers.is_empty();
    if walls_enabled {
        // Intern wall overlay targets and any pre-placed map walls before
        // fingerprinting so kinds stays aligned across saves while older
        // matches (walls == false) keep their exact kind list and setup key.
        let existing_kinds: Vec<String> = kinds.clone();
        for name in &existing_kinds {
            if let Some(overlay) = rules
                .techno(name)
                .filter(|t| t.wall == Some(true))
                .and_then(|t| t.art.as_ref())
                .and_then(|a| a.to_overlay.as_deref())
            {
                intern(&mut kinds, overlay);
            }
        }
        for (_, name, _) in &map_walls {
            intern(&mut kinds, name);
        }
    }
    let setup_hash = setup_fingerprint(
        &sim,
        &buildables,
        &kinds,
        &rules.globals.prerequisite_groups,
    )?;
    // A match without a starting yard or refinery may need extra kinds. Append
    // them after hashing the initial setup so existing saves keep their keys.
    let mut deployments = Deployment::load_all(rules, &mut kinds, player_side);
    // Arm after the fingerprint. Earlier saves still match this setup, and an
    // unarmed payload keeps loading. New matches store the team in the sim.
    // Team production is offered here too, so the setup key stays on the
    // generic build list.
    if let Some(ini) = fs.read_ini_with_cancel("AIMD.INI", cancelled)? {
        if cancelled() {
            return Err("Loading cancelled".into());
        }
        let ai = yr_rules::AiData::load(&ini);
        if let Some(team) = allied_bombard_team(&ai, rules, &mut kinds) {
            for (controller, catalog) in controllers.iter_mut().zip(&catalogs) {
                supply_team_builds(controller, &team, catalog, rules, &kinds);
                controller.set_attack_team(team.clone());
            }
            install_computers(&mut sim, &controllers)?;
        }
    }
    // Saves name the crates in their settings, so older ones list none of this.
    let crates = (config.crates && shared_forces && match_rules == MatchRules::Current)
        .then(|| crates::add(rules, config, map, pack, &mut kinds, &mut deployments));
    // Resolve the complete kind table once, including deploys and AI production.
    let stances = kinds
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            let kind = u16::try_from(index).ok()?;
            Some((kind, yr_sim::FiringStance::from_rules(rules, name, kind)?))
        })
        .collect();
    sim.configure_launchers(&kinds, rules);
    if shared_forces && match_rules == MatchRules::Current {
        sim.configure_minimum_ranges(&kinds, rules);
        sim.configure_bursts(&kinds, rules);
        sim.configure_target_rules(&kinds, rules);
        sim.configure_defences(&kinds, rules);
        if crushing {
            sim.configure_crushing(&kinds, rules);
        }
        if omni_crushing {
            sim.configure_omni_crushing(&kinds, rules);
        }
        if explosions {
            sim.configure_explosions(&kinds, rules);
        }
        if veterancy {
            sim.configure_veterancy(&kinds, rules);
            // Part one of #1785 saved ranks without any bonuses.
            if rank_bonuses {
                sim.configure_rank_bonuses(&kinds, rules);
            }
        }
        if let Some(enabled) = powers {
            sim.configure_powers(&kinds, rules, enabled);
        }
        if force_shield {
            sim.configure_force_shield(&kinds, rules);
        }
    }
    if use_turn_rates {
        let rates = kinds
            .iter()
            .map(|id| vehicle_turn_rate(rules, id))
            .collect();
        if match_rules == MatchRules::UnscaledTurns {
            sim.set_vehicle_turn_rates(Some(rates));
        } else if field {
            sim.set_field_timing(rates);
            if match_rules == MatchRules::Current {
                if measured_steering {
                    sim.enable_measured_steering();
                }
                if nearest_refinery {
                    sim.enable_nearest_refinery();
                }
                sim.enable_yard_turns(openings.iter().map(|opening| opening.vehicle_id));
                sim.configure_turrets(&kinds, rules);
                // Vehicles of older matches point their guns at once.
                if vehicle_aim {
                    sim.configure_vehicle_aim(rules);
                }
            }
        } else {
            sim.set_calibrated_vehicle_timing(rates);
        }
    }
    if field {
        sim.configure_garrisons_with_health(
            kinds.iter().map(|id| garrison_type(rules, id)).collect(),
            rules
                .globals
                .condition_red
                .unwrap_or(yr_rules::Decimal::QUARTER),
        );
        sim.configure_garrison_fire(&kinds, rules);
        sim.configure_transports(&kinds, rules);
        if engineer_slots {
            sim.configure_engineers(&kinds, rules);
        }
    }
    if shared_forces && match_rules == MatchRules::Current {
        sim.configure_blasts(&kinds, rules);
        // After the fingerprint, so older saves still find their setup.
        if charge_turrets {
            sim.configure_charge_turrets(&kinds, rules);
        }
        // Matches that began before this keep towers firing alone.
        if prism_support {
            sim.configure_prism_support(&kinds, rules);
        }
        // Matches that began before this keep troopers hurting their coil.
        if tesla_charge {
            sim.configure_overpower(&kinds, rules);
        }
        // Older matches kept a gattling at its first weapon.
        if gattlings {
            sim.configure_gattlings(&kinds, rules);
        }
        // A cannon needs its stages, so its gun comes with them. A match
        // saved before this has no such gun and keeps the cannon silent.
        if defence_gattlings {
            sim.configure_defence_gattlings(&kinds, rules);
        }
        // Older matches left the computer's base undefended.
        if base_defences {
            base_defences::arm(&mut sim, &mut controllers, &catalogs, rules, &kinds, config)?;
        }
        // Older matches left the computer's miner standing at its base. A
        // computer needs this even when it has no defence plan.
        if idle_miners {
            for controller in &mut controllers {
                controller.set_idle_miners(true);
            }
            install_computers(&mut sim, &controllers)?;
        }
        // Older matches chose ore by distance alone, even when a nearer
        // patch could not be reached.
        if reachable_ore {
            sim.enable_reachable_ore();
        }
        // Older matches left a finished structure waiting forever without room.
        if stuck_structures && !controllers.is_empty() {
            for controller in &mut controllers {
                controller.set_stuck_structures(true);
            }
            install_computers(&mut sim, &controllers)?;
        }
        // In older matches these weapons hit for their printed damage and
        // Psychic Towers do nothing.
        if mind_control {
            sim.configure_mind_control(&kinds, rules);
        }
        // In older matches C4 infantry only shoot and bombs do plain damage.
        if demolitions {
            sim.configure_demolitions(&kinds, rules);
        }
        // Older matches had no buildable or destructible wall overlay table.
        if walls {
            sim.configure_walls(&kinds, rules);
            if wall_shots {
                sim.configure_wall_shots(rules);
            }
            for ((x, y), name, data) in map_walls.drain(..) {
                let kind = kinds.iter().position(|k| k.eq_ignore_ascii_case(&name));
                if let Some(kind) = kind.and_then(|i| u16::try_from(i).ok()) {
                    sim.place_map_wall(x, y, kind, data as u8);
                }
            }
        }
        // Once every gun is in the table. Guns of older matches jump.
        if defence_turns {
            sim.configure_defence_turns(&kinds, rules);
        }
        // Older matches fired Prism Towers and Tesla Coils at once.
        if defence_wind_up {
            sim.configure_defence_wind_ups(&kinds, rules);
        }
        // In older matches a repair depot only took off a Terror Drone.
        if depot_repairs {
            sim.configure_depots(&kinds, rules);
        }
        // Older matches had no naval/land targeting table.
        if naval {
            sim.configure_naval(&kinds, rules);
        }
        // Older matches held fire under way and sent missiles after
        // their target.
        if fleet {
            sim.configure_fleet(&kinds, rules);
        }
        // Older matches keep every submarine in sight. After the naval rules.
        if diving {
            sim.configure_diving(&kinds, rules);
        }
        // Older matches had the rocket of a V3 follow its target.
        if rocket_aim {
            sim.configure_rocket_aim(&kinds, rules);
        }
        // Older matches had dogs and drones firing ordinary shots.
        if parasites {
            sim.configure_parasites(&kinds, rules);
        }
        // Older matches had no airfield or aircraft flight rules.
        if air {
            sim.configure_air(&kinds, rules);
        }
        if attack_move_ranges {
            sim.configure_attack_move_ranges(&kinds, rules);
        }
        if stationary_guards {
            sim.configure_stationary_guards(&kinds, rules);
        }
        if passing_fire {
            sim.configure_passing_fire(&kinds, rules);
        }
        if unit_orders {
            sim.configure_unit_orders(&kinds, rules);
        }
        if open_topped {
            sim.configure_open_topped(&kinds, rules);
        }
        if tank_bunkers {
            sim.configure_tank_bunkers(&kinds, rules);
        }
        // Older matches left support buildings standing idle.
        if support_buildings {
            sim.configure_support(&kinds, rules);
        }
        // Part two of #1785 saved ranks that kept the ordinary weapons.
        if elite_weapons {
            sim.configure_elite_weapons(&kinds, rules);
        }
        // Matches that began before #1804 keep single-target hits.
        if split_shots {
            sim.configure_split_shots(&kinds, rules);
        }
        // Saves before #1803 can already have elite weapons and no elite
        // missile payloads.
        if elite_missiles {
            sim.configure_elite_missiles(&kinds, rules);
        }
        if build_limits {
            sim.configure_build_limits(&kinds, rules);
        }
        // Older matches kept passive target acquisition and non-suicide shots.
        if suicide_rules {
            sim.configure_suicides(&kinds, rules);
        }
        if ground_fire {
            sim.enable_ground_fire();
        }
        // Older matches had no radiation sites, radiation immunity, repeating
        // area-fire deployment or unconditional self-healing.
        if radiation {
            sim.configure_radiation(&kinds, rules);
        }
        // Older matches had no hover physics or powered-unit control centres.
        if hover {
            sim.configure_hover(&kinds, rules);
        }
        if powered {
            sim.configure_powered(&kinds, rules);
        }
        // Older matches keep infantry-only ground transports.
        if vehicle_transports {
            sim.configure_vehicle_transports(&kinds, rules);
        }
        if scores {
            sim.configure_scores(&kinds, rules);
        }
        if let Some(crates) = crates {
            sim.configure_crates(&kinds, rules, crates);
        }
    }
    let sight: Vec<_> = kinds
        .iter()
        .map(|id| rules.techno(id).and_then(|ty| ty.sight))
        .collect();
    if sight.iter().any(Option::is_some) {
        use yr_sim::exploration::SightGeometry;
        let geometry = if match_rules == MatchRules::Current {
            SightGeometry::BuildingOrigin
        } else {
            SightGeometry::Circular
        };
        sim.enable_exploration_with_geometry(
            sight
                .into_iter()
                .map(|n| n.unwrap_or(0).clamp(0, MAX_RULES_SIGHT) as u8)
                .collect(),
            geometry,
        );
        // Older matches left Spy Satellites, Gap Generators and Psychic Sensors passive.
        if shared_forces && match_rules == MatchRules::Current && vision {
            sim.configure_vision(&kinds, rules);
        }
    }
    let fallback_rules;
    let merged_rules = match rules_ini {
        Some(ini) => ini,
        None => {
            fallback_rules = fs
                .read_ini_with_cancel("RULESMD.INI", cancelled)?
                .unwrap_or_default()
                .merge_with_cancel(&map.ini, cancelled)
                .map_err(|error| error.to_string())?;
            &fallback_rules
        }
    };
    let color_palette =
        std::array::from_fn(|i| yr_render::named_color(merged_rules, COLOR_NAMES[i]));
    let owner_colors = participant_colors(config, &color_palette);
    let general = merged_rules.section("General");
    let mut radar = crate::sidebar::radar::Radar::load(fs, map, rules, owner_colors, cancelled)?;
    radar.reset(&sim, &kinds);
    let power_labels = rules
        .superweapons
        .iter()
        .filter_map(|sw| Some((yr_sim::Power::from_rules(sw)?, names.power_label(sw))))
        .collect();
    let mut power_cameos = std::collections::BTreeMap::new();
    for &power in yr_sim::Power::CLICKABLE {
        if power == yr_sim::Power::Shield {
            continue;
        }
        let image = kinds
            .iter()
            .filter_map(|name| rules.buildings.get(name)?.super_weapon.as_ref())
            .filter_map(|id| rules.superweapons.get(id))
            .find(|sw| yr_sim::Power::from_rules(sw) == Some(power))
            .and_then(|sw| sw.sidebar_image.as_deref());
        if let Some(cameo) = load_power_cameo(fs, image, cancelled)? {
            power_cameos.insert(power, cameo);
        }
    }
    let force_shield_cameo = if force_shield {
        load_force_shield_cameo(fs, rules, &kinds, cancelled)?
    } else {
        None
    };
    Ok(Session {
        still_walls: map_walls,
        credit_counter: crate::sidebar::credits::Counter::initial(&sim, config.mobile_start),
        animations: Default::default(),
        sound_history: Default::default(),
        effect_history: Default::default(),
        blast_kinds: kinds
            .iter()
            .map(|id| {
                merged_rules.value(id, "Explosion").is_some_and(|names| {
                    yr_render::sprites::building_explosion_names(names)
                        .next()
                        .is_some()
                })
            })
            .collect(),
        sink_kinds: kinds
            .iter()
            .map(|id| crate::sinking::sinks(merged_rules, id))
            .collect(),
        particles: Default::default(),
        particle_sources: crate::effects::particles::Sources::load(
            fs,
            rules,
            merged_rules,
            art_ini,
            &kinds,
            cancelled,
        )?,
        powered_loops: crate::animation::power::PoweredLoops::new(&sim, rules, art_ini, &kinds),
        construction: crate::animation::construction::Construction::load(
            fs, rules, art_ini, &kinds, cancelled,
        )?,
        wind_ups: crate::animation::wind_up::WindUps::load(fs, rules, art_ini, &kinds, cancelled)?,
        bunker_walls: std::collections::BTreeMap::new(),
        repairs: Default::default(),
        hover_visuals: HoverVisuals::load(rules, &kinds),
        initial_id_limit: sim.next_id_peek(),
        building_ui: crate::selection::BuildingUi::load(fs, rules, &map.ini, &kinds, &names),
        transport_rules: sim.transport_rules().cloned(),
        engineer_rules: sim.engineer_rules().cloned(),
        garrison_rules: sim.garrison_types().to_vec(),
        garrison_fire: sim.garrison_fire_rules().cloned(),
        garrison_red: sim.condition_red(),
        // These neutral map hosts cannot be sold, captured or packed. Their
        // absence from the saved building table is enough to identify a loss.
        civilian_sites: sim
            .buildings()
            .iter()
            .filter(|b| {
                b.owner == NEUTRAL
                    && rules.techno(&kinds[usize::from(b.kind)]).is_some_and(|t| {
                        t.civilian_garrison()
                            && t.capturable != Some(true)
                            && t.invisible_in_game != Some(true)
                    })
            })
            .map(|b| CivilianSite {
                id: b.id,
                kind: b.kind,
                cell: b.cell,
                size: b.size,
            })
            .collect(),
        map_unit_houses,
        match_config: config.clone(),
        owner_colors,
        color_palette,
        start_options: StartOptions::default(),
        radar,
        explored_terrain_fog: map
            .ini
            .section("SpecialFlags")
            .and_then(|section| section.get_bool("FogOfWar"))
            .or(rules.skirmish.fog_of_war)
            .or_else(|| general.and_then(|section| section.get_bool("FogOfWar")))
            .unwrap_or(true),
        blended_fog: general
            .and_then(|section| section.get_bool("BlendedFog"))
            .unwrap_or(true),
        services: crate::service::Services::load(rules),
        sim,
        outcome: Outcome::Ongoing,
        had_enemy,
        buildables,
        force_shield_cameo,
        device_alerts: Default::default(),
        power_labels,
        power_cameos,
        curtain_color: rules
            .globals
            .iron_curtain_color
            .and_then(|i| {
                rules
                    .globals
                    .color_add
                    .get(usize::try_from(i).ok()?)
                    .copied()
                    .flatten()
            })
            .map(yr_render::color_add_rgb),
        force_shield_flash: crate::sidebar::ShieldFlash::new(
            force_shield_type(rules, &kinds).and_then(|sw| sw.flash_sidebar_tab_frames),
        ),
        deployments,
        stances,
        sidebar_art: crate::sidebar::SidebarArt::load_for_side_with_cancel(
            fs,
            player_side,
            cancelled,
        )?,
        selection: crate::selection::SelectionArt::load(fs),
        cursor_art: crate::cursor::Art::load_with_cancel(fs, cancelled)?,
        bomb_art: crate::bombs::Art::load(fs),
        reselected: (0..)
            .zip(&kinds)
            .filter(|(_, id)| {
                rules
                    .techno(id)
                    .is_some_and(|t| t.reselect_if_limboed == Some(true))
            })
            .map(|(kind, _)| kind)
            .collect(),
        kind_classes: kinds
            .iter()
            .map(|id| rules.techno(id).map(|t| t.kind))
            .collect(),
        kinds,
        prerequisite_groups: rules.globals.prerequisite_groups.clone(),
        prerequisite_proc_alternates: rules.globals.prerequisite_proc_alternates.clone(),
        seed,
        setup_hash,
        source_map: None,
    })
}

fn proc_alternate_kinds(rules: &Rules, kinds: &[String]) -> Vec<u16> {
    kinds
        .iter()
        .enumerate()
        .filter(|(_, id)| {
            rules
                .globals
                .prerequisite_proc_alternates
                .iter()
                .any(|alternate| alternate.eq_ignore_ascii_case(id))
        })
        .map(|(index, _)| index as u16)
        .collect()
}

fn computer_controller(
    owner: u8,
    enemy_side: Side,
    enemy_buildables: &[Buildable],
    rules: &Rules,
    kinds: &mut Vec<String>,
    opening: Option<&Deployment>,
) -> yr_sim::ai::SkirmishAi {
    let enemy_base = enemy_side.buildings();
    // Resolve the computer country's factory types and prerequisite groups
    // once; decisions live in yr-sim.
    let proc_alternates = proc_alternate_kinds(rules, kinds);
    let mut choices = Vec::new();
    for id in [
        enemy_side.force()[2],
        enemy_side.force()[3],
        enemy_base[1],
        enemy_base[2],
        enemy_base[3],
        enemy_base[4],
    ] {
        let Some(b) = enemy_buildables.iter().find(|b| b.id == id) else {
            continue;
        };
        let kind = intern(kinds, &b.id);
        let mut choice = ai_choice(b, kind, rules, kinds, &proc_alternates);
        // A mobile start has no miner. Resolve the refinery's free unit in
        // the shared kind table since the enemy catalogue uses local slots.
        if opening.is_some() && id == enemy_base[2] {
            if let Product::Building(spec) = &mut choice.product {
                spec.free_unit = rules
                    .techno(id)
                    .and_then(|t| t.free_unit.as_deref())
                    .and_then(|unit| rules.techno(unit))
                    .map(|t| (intern(kinds, &t.id), unit_spec(rules, t)));
            }
        }
        choices.push(choice);
    }
    let mut controller = yr_sim::ai::SkirmishAi::new(owner, PLAYER, choices);
    if let Some(yard) = opening {
        controller.set_opening_yard(yard.vehicle_kind, yard.building_kind, yard.building);
    }
    controller
}

fn ai_choice(
    buildable: &Buildable,
    kind: u16,
    rules: &Rules,
    kinds: &mut Vec<String>,
    proc_alternates: &[u16],
) -> yr_sim::ai::AiBuild {
    let prerequisites = buildable
        .prerequisite
        .iter()
        .map(|token| prerequisite_kinds(rules, kinds, token))
        .collect();
    let mut product = buildable.product;
    // Prebuilt bases already have an income source.
    if let Product::Building(spec) = &mut product {
        spec.free_unit = None;
        if let Some(techno) = rules.techno(&buildable.id) {
            spec.slaves = slave_roster(rules, kinds, techno);
        }
    }
    let unit_prerequisites = buildable
        .prerequisite
        .iter()
        .enumerate()
        .filter(|(_, token)| !proc_alternates.is_empty() && token.eq_ignore_ascii_case("PROC"))
        .map(|(index, _)| (index, proc_alternates.to_vec()))
        .collect();
    yr_sim::ai::AiBuild {
        factory: buildable.factory,
        kind,
        product,
        cost: buildable.cost,
        ticks: buildable.ticks,
        prerequisites,
        unit_prerequisites,
    }
}

fn prerequisite_kinds(rules: &Rules, kinds: &[String], token: &str) -> Vec<u16> {
    let group = rules
        .globals
        .prerequisite_groups
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(token))
        .map(|(_, ids)| ids);
    kinds
        .iter()
        .enumerate()
        .filter(|(_, id)| {
            group.map_or_else(
                || token.eq_ignore_ascii_case(id),
                |ids| ids.iter().any(|group_id| group_id.eq_ignore_ascii_case(id)),
            )
        })
        .map(|(index, _)| index as u16)
        .collect()
}

/// Offer the attack team's members and the buildings that unlock them.
/// Choices already on the controller stay put. New kind strings are not
/// appended, so the setup fingerprint keeps its table.
struct TeamSupply<'a> {
    controller: &'a mut yr_sim::ai::SkirmishAi,
    catalog: &'a [Buildable],
    rules: &'a Rules,
    kinds: &'a [String],
    proc_alternates: &'a [u16],
    seen: HashSet<String>,
}

impl TeamSupply<'_> {
    /// Walk prerequisites before the build that needs them. Depth is a
    /// fixed cap, not a size taken from a file.
    fn offer(&mut self, id: &str, depth: u8) {
        if depth > 8 || !self.seen.insert(id.to_ascii_uppercase()) {
            return;
        }
        let Some(index) = self
            .catalog
            .iter()
            .position(|buildable| buildable.id.eq_ignore_ascii_case(id))
        else {
            return;
        };
        let tokens = self.catalog[index].prerequisite.clone();
        for token in &tokens {
            if let Some(next) = first_catalog_id(self.rules, self.catalog, token) {
                self.offer(&next, depth + 1);
            }
        }
        let buildable = &self.catalog[index];
        let Some(kind) = self.kinds.iter().position(|known| known == &buildable.id) else {
            return;
        };
        let Ok(kind) = u16::try_from(kind) else {
            return;
        };
        let mut staged = self.kinds.to_vec();
        let before = staged.len();
        let mut choice = ai_choice(
            buildable,
            kind,
            self.rules,
            &mut staged,
            self.proc_alternates,
        );
        if staged.len() != before {
            if let Product::Building(spec) = &mut choice.product {
                spec.slaves = None;
            }
        }
        self.controller.offer_build(choice);
    }
}

fn supply_team_builds(
    controller: &mut yr_sim::ai::SkirmishAi,
    team: &yr_sim::ai::AttackTeam,
    catalog: &[Buildable],
    rules: &Rules,
    kinds: &[String],
) {
    let proc_alternates = proc_alternate_kinds(rules, kinds);
    let mut supply = TeamSupply {
        controller,
        catalog,
        rules,
        kinds,
        proc_alternates: &proc_alternates,
        seen: HashSet::new(),
    };
    for kind in team.member_kinds() {
        let Some(id) = kinds.get(usize::from(kind)) else {
            continue;
        };
        let id = id.clone();
        supply.offer(&id, 0);
    }
}

/// The first building in a prerequisite group that this catalog can build.
/// A direct type id is used when the token is not a group.
fn first_catalog_id(rules: &Rules, catalog: &[Buildable], token: &str) -> Option<String> {
    let grouped = rules.prerequisite_group(token);
    let candidates: Vec<&str> = match grouped {
        Some(ids) => ids.iter().map(String::as_str).collect(),
        None => vec![token],
    };
    candidates
        .into_iter()
        .find(|id| {
            catalog
                .iter()
                .any(|buildable| buildable.id.eq_ignore_ascii_case(id))
        })
        .map(str::to_string)
}

fn install_computers(sim: &mut Sim, controllers: &[yr_sim::ai::SkirmishAi]) -> Result<(), String> {
    match controllers {
        [] => {
            sim.set_ai(None);
            Ok(())
        }
        [only] => {
            sim.set_ai(Some(only.clone()));
            Ok(())
        }
        [first, second, ..] => sim
            .set_free_for_all_ai([first.clone(), second.clone()])
            .map_err(str::to_string),
    }
}

const BOMBARD_TEAM_ID: &str = "0A6E452C-G";

/// Allied Bombard from a parsed `AIMD.INI`. `None` leaves the opponent unarmed.
/// Member counts and script lines are quotas, never allocation sizes.
fn allied_bombard_team(
    ai: &yr_rules::AiData,
    rules: &Rules,
    kinds: &mut Vec<String>,
) -> Option<yr_sim::ai::AttackTeam> {
    let team = ai.teams.get(BOMBARD_TEAM_ID)?;
    if team.name.as_deref() != Some("Allied Bombard - E1") {
        return None;
    }
    let force = ai.task_forces.get(team.task_force.as_deref()?)?;
    let script = ai.scripts.get(team.script.as_deref()?)?;
    let max = u64::try_from(team.max.filter(|value| (1..=8).contains(value))?).ok()?;
    let gather = i32::try_from(
        rules
            .globals
            .ai_safe_distance
            .filter(|value| (1..=64).contains(value))?,
    )
    .ok()?;
    if !(1..=5).contains(&force.members.len()) || !(1..=32).contains(&script.steps.len()) {
        return None;
    }
    let mut slots: Vec<_> = force.members.iter().collect();
    slots.sort_by_key(|member| member.index);
    let mut members = Vec::with_capacity(slots.len());
    let mut total = 0u32;
    for member in slots {
        let count = u16::try_from(member.count).ok()?;
        if !(1..=20).contains(&count) || rules.techno(&member.kind).is_none() {
            return None;
        }
        total = total.checked_add(u32::from(count))?;
        if total > 20 {
            return None;
        }
        members.push((member.kind.clone(), count));
    }
    let mut lines: Vec<_> = script.steps.iter().collect();
    lines.sort_by_key(|step| step.index);
    let steps: Vec<(i64, i64)> = lines
        .iter()
        .map(|step| (step.action, step.argument))
        .collect();
    let defenses = bombard_defense_ids(rules);
    if kinds
        .len()
        .saturating_add(members.len())
        .saturating_add(defenses.len())
        > usize::from(u16::MAX)
    {
        return None;
    }
    let mut staged = kinds.clone();
    let member_kinds: Vec<(u16, u16)> = members
        .iter()
        .map(|(id, count)| (intern(&mut staged, id), *count))
        .collect();
    let defense_kinds: Vec<u16> = defenses.iter().map(|id| intern(&mut staged, id)).collect();
    if member_kinds.iter().any(|(kind, _)| *kind == u16::MAX) || defense_kinds.contains(&u16::MAX) {
        return None;
    }
    let mut armed =
        yr_sim::ai::AttackTeam::try_new(&member_kinds, max, &steps, &defense_kinds, gather).ok()?;
    if let Some(weight) =
        bombard_weight(ai, rules).filter(|weight| weight.minimum <= weight.maximum)
    {
        // Bounds were checked. A later failure would be a programming error.
        armed
            .set_trigger_weight(
                weight.starting,
                weight.minimum,
                weight.maximum,
                weight.success_delta,
                weight.failure_delta,
                weight.track_record,
            )
            .expect("attack team weight bounds are ordered");
    }
    *kinds = staged;
    Some(armed)
}

/// Buildings with `BaseNormal=no` that are not walls, in rules order.
/// Action 7 targets this list. The first 32 fit the sim bound.
fn bombard_defense_ids(rules: &Rules) -> Vec<String> {
    let mut ids = Vec::new();
    for building in rules.buildings.iter() {
        if building.base_normal == Some(false) && building.wall != Some(true) {
            ids.push(building.id.clone());
            if ids.len() == 32 {
                break;
            }
        }
    }
    ids
}

struct BombardWeight {
    starting: yr_rules::Decimal,
    minimum: yr_rules::Decimal,
    maximum: yr_rules::Decimal,
    success_delta: i64,
    failure_delta: i64,
    track_record: yr_rules::Decimal,
}

fn bombard_weight(ai: &yr_rules::AiData, rules: &Rules) -> Option<BombardWeight> {
    let trigger = ai
        .triggers
        .iter()
        .find(|trigger| trigger.team.eq_ignore_ascii_case(BOMBARD_TEAM_ID))?;
    Some(BombardWeight {
        starting: trigger.starting_weight?,
        minimum: trigger.minimum_weight?,
        maximum: trigger.maximum_weight?,
        success_delta: rules.globals.ai_trigger_success_weight_delta?,
        failure_delta: rules.globals.ai_trigger_failure_weight_delta?,
        track_record: rules.globals.ai_trigger_track_record_coefficient?,
    })
}

fn participant_colors(config: &MatchConfig, palette: &[[u8; 3]; 8]) -> [[u8; 3]; 4] {
    let mut colors = [[170; 3]; 4];
    for (owner, player) in config.participants() {
        colors[usize::from(owner)] = palette[usize::from(player.color)];
    }
    colors
}

fn setup_fingerprint(
    sim: &Sim,
    buildables: &[Buildable],
    kinds: &[String],
    groups: &[(String, Vec<String>)],
) -> Result<u64, String> {
    let description =
        serde_json::to_vec(&(buildables, kinds, groups)).map_err(|e| e.to_string())?;
    Ok(crate::snapshot::fingerprint(
        sim.setup_fingerprint_bytes()
            .map_err(|e| e.to_string())?
            .iter()
            .chain(description.iter())
            .copied(),
    ))
}

/// Build time in ticks: `Cost * BuildSpeed` minutes per 1000 credits at
/// 15 ticks/s (900 ticks per minute); exact integer maths on the decimal.
pub fn build_ticks(cost: i64, build_speed_units: i64) -> u32 {
    let product = i128::from(cost.max(0)) * i128::from(build_speed_units);
    let ticks = product.saturating_mul(900) / (1000 * 1_000_000);
    ticks.clamp(1, i128::from(u32::MAX)) as u32
}

/// Build time for `Wall=yes` structures: scales `build_ticks` by positive
/// `[General] WallBuildSpeedCoefficient=` (a multiplier to build time).
pub fn wall_build_ticks(
    cost: i64,
    build_speed_units: i64,
    coefficient: Option<yr_rules::Decimal>,
) -> u32 {
    let Some(coeff) = coefficient.filter(|d| d.units() > 0) else {
        return build_ticks(cost, build_speed_units);
    };
    let product =
        i128::from(cost.max(0)) * i128::from(build_speed_units) * i128::from(coeff.units());
    let ticks = product.saturating_mul(900) / (1000 * 1_000_000 * 1_000_000);
    ticks.clamp(1, i128::from(u32::MAX)) as u32
}

#[derive(Clone, Copy)]
struct CatalogExtras<'a> {
    addon_vehicles: &'a HashSet<String>,
    engineers: bool,
    roster: u8,
    walls: bool,
}

/// Sidebar slots and the session kind table they start. Add-on vehicles
/// follow the built-in slots, then engineers, then the vehicles that the
/// match's roster adds. Structures are every `[BuildingTypes]` entry
/// the player's side can build: `Prerequisite=` names the side's construction
/// yard (how YR gates side ownership), `TechLevel=` within the skirmish
/// level, open to the selected country, with a cost and a `Foundation=`.
/// Walls, water-bound shipyards and the yard itself (deployed from an
/// MCV) are left out. Slot `i` is kind tag `i`; free units (refinery
/// harvesters) are interned after the slots. Only the player catalog receives
/// sidebar names and cameo art.
fn catalog_buildables(
    fs: &AssetFs,
    names: Option<&crate::localization::SidebarNames>,
    rules: &Rules,
    yard: Option<&str>,
    country: Country,
    CatalogExtras {
        addon_vehicles,
        engineers,
        roster,
        walls,
    }: CatalogExtras<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<Buildable>, Vec<String>), &'static str> {
    let check_batch = |index: usize| {
        if index.is_multiple_of(16) && cancelled() {
            return Err("Loading cancelled");
        }
        Ok(())
    };
    let side = country.side();
    let country = country.id();
    let speed = rules.globals.build_speed.map_or(700_000, |d| d.units());
    let tech_level = rules.skirmish.tech_level.unwrap_or(10);
    let palette = names.and_then(|_| {
        ["CAMEO.PAL", "CAMEOMD.PAL"]
            .iter()
            .find_map(|n| fs.read(n).and_then(yr_formats::Palette::parse))
    });
    let mut out = Vec::new();
    let mut free_units: Vec<(usize, String)> = Vec::new();
    let units = side
        .vehicles()
        .iter()
        .map(|&id| (id, Factory::Vehicle, true))
        .chain(
            side.infantry()
                .iter()
                .map(|&id| (id, Factory::Infantry, true)),
        );
    let wall_gated = |t: &yr_rules::TechnoType| {
        let Some(yard) = yard else {
            return false;
        };
        if t.prerequisite.iter().any(|p| p.eq_ignore_ascii_case(yard)) {
            return true;
        }
        !t.prerequisite.is_empty()
            && t.prerequisite.iter().any(|p| {
                rules
                    .buildings
                    .get(p)
                    .is_some_and(|b| b.prerequisite.iter().any(|q| q.eq_ignore_ascii_case(yard)))
            })
    };
    let structures = rules.buildings.iter().map(|t| {
        let gated = if t.wall == Some(true) {
            walls && wall_gated(t)
        } else {
            yard.is_some_and(|y| t.prerequisite.iter().any(|p| p.eq_ignore_ascii_case(y)))
        };
        let eligible = gated
            && t.tech_level.is_some_and(|l| (1..=tech_level).contains(&l))
            && t.water_bound != Some(true)
            && t.naval != Some(true)
            && t.construction_yard != Some(true);
        (t.id.as_str(), Factory::Building, eligible)
    });
    let in_pack = |t: &yr_rules::TechnoType| addon_vehicles.contains(&t.id.to_ascii_uppercase());
    let open_vehicle = |t: &yr_rules::TechnoType| {
        t.defined
            && t.owner
                .iter()
                .any(|owner| owner.eq_ignore_ascii_case(country))
            && t.tech_level
                .is_some_and(|level| (1..=tech_level).contains(&level))
            && t.cost.is_some_and(|cost| cost >= 0)
            && rules
                .techno(&t.id)
                .is_some_and(|kind| kind.kind == TechnoKind::Vehicle)
            && !side
                .vehicles()
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&t.id))
    };
    let pack_vehicles = rules.vehicles.iter().map(|t| {
        let eligible = in_pack(t) && open_vehicle(t);
        (t.id.as_str(), Factory::Vehicle, eligible)
    });
    // Last, so every slot of an older list keeps its number. A pack that
    // also lists one of these has already given it a slot.
    let added = ROSTER_VEHICLES
        .iter()
        .filter(|_| roster >= 1)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = !in_pack(t) && open_vehicle(t);
            (t.id.as_str(), Factory::Vehicle, eligible)
        });
    let open_infantry = |t: &yr_rules::TechnoType| {
        // A specialist already has a slot.
        t.defined
            && t.kind == TechnoKind::Infantry
            && !(engineers && t.engineer == Some(true))
            && t.owner
                .iter()
                .any(|owner| owner.eq_ignore_ascii_case(country))
            && t.tech_level
                .is_some_and(|level| (1..=tech_level).contains(&level))
            && t.cost
                .is_some_and(|cost| (0..=i64::from(i32::MAX)).contains(&cost))
    };
    let added_infantry = ROSTER_INFANTRY
        .iter()
        .filter(|_| roster >= 2)
        .filter_map(|id| rules.techno(id))
        .map(|t| (t.id.as_str(), Factory::Infantry, open_infantry(t)));
    let added_ordnance = ROSTER_ROCKETS_AND_BOMBERS
        .iter()
        .filter(|_| roster >= 3)
        .filter_map(|id| rules.techno(id))
        .map(|t| match t.kind {
            TechnoKind::Vehicle => {
                let eligible = !in_pack(t) && open_vehicle(t);
                (t.id.as_str(), Factory::Vehicle, eligible)
            }
            TechnoKind::Infantry => {
                let eligible = open_infantry(t)
                    && !side
                        .infantry()
                        .iter()
                        .any(|id| id.eq_ignore_ascii_case(&t.id));
                (t.id.as_str(), Factory::Infantry, eligible)
            }
            _ => (t.id.as_str(), Factory::Vehicle, false),
        });
    let added_minds = ROSTER_MINDS
        .iter()
        .filter(|_| roster >= 4)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            if t.kind == TechnoKind::Infantry {
                (t.id.as_str(), Factory::Infantry, open_infantry(t))
            } else {
                let eligible = !in_pack(t) && open_vehicle(t);
                (t.id.as_str(), Factory::Vehicle, eligible)
            }
        });
    // A map without water withdraws the shipyards and says nothing of the
    // ships, which could then never be built.
    let yard_open = |t: &yr_rules::TechnoType| {
        (t.prerequisite.iter())
            .filter_map(|id| rules.techno(id))
            .filter(|yard| yard.naval == Some(true) || yard.water_bound == Some(true))
            .all(|yard| {
                yard.tech_level
                    .is_some_and(|level| (1..=tech_level).contains(&level))
            })
    };
    let added_naval = ROSTER_NAVAL
        .iter()
        .filter(|_| roster >= 5)
        .filter_map(|id| rules.techno(id))
        .map(|t| match t.kind {
            TechnoKind::Building => {
                let gated =
                    yard.is_some_and(|y| t.prerequisite.iter().any(|p| p.eq_ignore_ascii_case(y)));
                let eligible = gated
                    && t.tech_level.is_some_and(|l| (1..=tech_level).contains(&l))
                    && t.wall != Some(true)
                    && t.construction_yard != Some(true)
                    && (t.water_bound == Some(true) || t.naval == Some(true));
                (t.id.as_str(), Factory::Building, eligible)
            }
            TechnoKind::Vehicle => {
                let eligible = !in_pack(t) && open_vehicle(t) && yard_open(t);
                let factory = if t.naval == Some(true) {
                    Factory::Naval
                } else {
                    Factory::Vehicle
                };
                (t.id.as_str(), factory, eligible)
            }
            _ => (t.id.as_str(), Factory::Vehicle, false),
        });
    let added_bombers = ROSTER_BOMBERS
        .iter()
        .filter(|_| roster >= 6)
        .filter_map(|id| rules.techno(id))
        .map(|t| (t.id.as_str(), Factory::Infantry, open_infantry(t)));
    let added_parasites = ROSTER_PARASITES
        .iter()
        .filter(|_| roster >= 7)
        .filter_map(|id| rules.techno(id))
        .map(|t| match t.kind {
            TechnoKind::Infantry => (t.id.as_str(), Factory::Infantry, open_infantry(t)),
            _ => {
                let eligible = !in_pack(t) && open_vehicle(t);
                (t.id.as_str(), Factory::Vehicle, eligible)
            }
        });
    let added_aircraft = ROSTER_AIRCRAFT
        .iter()
        .filter(|_| roster >= 8)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = t.defined
                && t.kind == TechnoKind::Aircraft
                && t.owner
                    .iter()
                    .any(|owner| owner.eq_ignore_ascii_case(country))
                && t.tech_level
                    .is_some_and(|level| (1..=tech_level).contains(&level))
                && t.cost
                    .is_some_and(|cost| (0..=i64::from(i32::MAX)).contains(&cost));
            (t.id.as_str(), Factory::Aircraft, eligible)
        });
    let added_fleet = ROSTER_FLEET
        .iter()
        .filter(|_| roster >= 9)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = t.naval == Some(true) && !in_pack(t) && open_vehicle(t) && yard_open(t);
            (t.id.as_str(), Factory::Naval, eligible)
        });
    let added_radiation = ROSTER_RADIATION
        .iter()
        .filter(|_| roster >= 10)
        .filter_map(|id| rules.techno(id))
        .map(|t| (t.id.as_str(), Factory::Infantry, open_infantry(t)));
    let added_fortress = ROSTER_FORTRESS
        .iter()
        .filter(|_| roster >= 11)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = !in_pack(t) && open_vehicle(t);
            (t.id.as_str(), Factory::Vehicle, eligible)
        });
    let added_divers = ROSTER_DIVERS
        .iter()
        .filter(|_| roster >= 12)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = t.naval == Some(true) && !in_pack(t) && open_vehicle(t) && yard_open(t);
            (t.id.as_str(), Factory::Naval, eligible)
        });
    let added_robot = ROSTER_ROBOT
        .iter()
        .filter(|_| roster >= 13)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = !in_pack(t) && open_vehicle(t);
            (t.id.as_str(), Factory::Vehicle, eligible)
        });
    let added_hover_transports = ROSTER_HOVER_TRANSPORTS
        .iter()
        .filter(|_| roster >= 14)
        .filter_map(|id| rules.techno(id))
        .map(|t| {
            let eligible = t.naval == Some(true) && !in_pack(t) && open_vehicle(t) && yard_open(t);
            (t.id.as_str(), Factory::Naval, eligible)
        });
    let specialists = rules
        .infantry
        .iter()
        .filter(|t| engineers && t.engineer == Some(true))
        .map(|t| {
            let eligible = t.defined
                && !side.infantry().contains(&t.id.as_str())
                && t.tech_level.is_some_and(|v| (1..=tech_level).contains(&v))
                && t.cost
                    .is_some_and(|cost| (0..=i64::from(i32::MAX)).contains(&cost))
                && t.owner.iter().any(|o| o.eq_ignore_ascii_case(country));
            (t.id.as_str(), Factory::Infantry, eligible)
        });
    for (index, (id, factory, eligible)) in units
        .chain(structures)
        .chain(pack_vehicles)
        .chain(specialists)
        .chain(added)
        .chain(added_infantry)
        .chain(added_ordnance)
        .chain(added_minds)
        .chain(added_naval)
        .chain(added_bombers)
        .chain(added_parasites)
        .chain(added_aircraft)
        .chain(added_fleet)
        .chain(added_radiation)
        .chain(added_fortress)
        .chain(added_divers)
        .chain(added_robot)
        .chain(added_hover_transports)
        .enumerate()
    {
        check_batch(index)?;
        if !eligible {
            continue;
        }
        let Some(t) = rules.techno(id) else { continue };
        let Some(cost) = t.cost else { continue };
        if !house_allows(t, country) {
            continue;
        }
        let category = BuildCategory::from_techno(t);
        let factory = if category == BuildCategory::Defences {
            Factory::Defence
        } else {
            factory
        };
        let product = if factory.uses_yard() {
            let Some((w, h)) = t.art.as_ref().and_then(|a| a.foundation) else {
                continue;
            };
            if let Some(free) = &t.free_unit {
                free_units.push((out.len(), free.clone()));
            }
            let mut spec = building_spec(rules, &mut Vec::new(), t, w, h);
            // Older rosters recorded Factory=AircraftType structures as Combat.
            if roster < 8 && spec.role == Role::Airfield {
                spec.role = Role::Combat;
            }
            Product::Building(spec)
        } else {
            Product::Unit(unit_spec(rules, t))
        };
        let cameo = t
            .art
            .as_ref()
            .and_then(|a| a.cameo.as_deref())
            .zip(palette.as_ref())
            .and_then(|(name, pal)| fs.read(&format!("{name}.SHP")).map(|data| (data, pal)));
        let cameo = match cameo.map(|(data, pal)| decode_cameo(data, pal, cancelled)) {
            Some(Ok(image)) => Some(image),
            Some(Err(yr_formats::ShpError::Cancelled)) => return Err("Loading cancelled"),
            _ => None,
        };
        out.push(Buildable {
            id: id.to_owned(),
            name: names.map_or_else(|| id.to_owned(), |names| names.name(t)),
            category,
            factory,
            cost,
            ticks: if t.wall == Some(true) {
                wall_build_ticks(cost, speed, rules.globals.wall_build_speed_coefficient)
            } else {
                build_ticks(cost, speed)
            },
            cameo,
            prerequisite: t.prerequisite.clone(),
            // An older list keeps the rule it was made with, and its setup key.
            prerequisite_override: if roster >= 2 {
                t.prerequisite_override.clone()
            } else {
                Vec::new()
            },
            product,
        });
    }
    let mut kinds: Vec<String> = out.iter().map(|b| b.id.clone()).collect();
    for (index, (slot, id)) in free_units.into_iter().enumerate() {
        check_batch(index)?;
        let Some(t) = rules.techno(&id) else { continue };
        let tag = intern(&mut kinds, &id);
        if let Product::Building(spec) = &mut out[slot].product {
            spec.free_unit = Some((tag, unit_spec(rules, t)));
        }
    }
    for (index, buildable) in out.iter_mut().enumerate() {
        check_batch(index)?;
        let id = buildable.id.clone();
        let Some(t) = rules.techno(&id) else { continue };
        if let Product::Building(spec) = &mut buildable.product {
            spec.slaves = slave_roster(rules, &mut kinds, t);
        }
    }
    if cancelled() {
        return Err("Loading cancelled");
    }
    Ok((out, kinds))
}

/// The Force Shield superweapon that a building of this match grants.
fn force_shield_type<'a>(
    rules: &'a Rules,
    kinds: &[String],
) -> Option<&'a yr_rules::SuperWeaponType> {
    kinds
        .iter()
        .filter_map(|name| rules.techno(name))
        .filter_map(|t| t.super_weapon.as_deref())
        .filter_map(|id| rules.superweapons.get(id))
        .find(|sw| sw.kind.as_deref() == Some("ForceShield"))
}

/// The Force Shield cameo named by the superweapon's `SidebarImage=`,
/// decoded through the same cameo path as the production slots.
fn load_force_shield_cameo(
    fs: &AssetFs,
    rules: &Rules,
    kinds: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let image = force_shield_type(rules, kinds).and_then(|sw| sw.sidebar_image.as_deref());
    load_power_cameo(fs, image, cancelled)
}

fn load_power_cameo(
    fs: &AssetFs,
    image: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let Some(image) = image else { return Ok(None) };
    let palette = ["CAMEO.PAL", "CAMEOMD.PAL"]
        .iter()
        .find_map(|name| fs.read(name).and_then(yr_formats::Palette::parse));
    let (Some(palette), Some(data)) = (palette, fs.read(&format!("{image}.SHP"))) else {
        return Ok(None);
    };
    match decode_cameo(data, &palette, cancelled) {
        Ok(image) => Ok(Some(image)),
        Err(yr_formats::ShpError::Cancelled) => Err("Loading cancelled".into()),
        Err(_) => Ok(None),
    }
}

/// First frame of a cameo SHP clipped to the sidebar slot (index 0 clear).
fn decode_cameo(
    data: &[u8],
    pal: &yr_formats::Palette,
    cancelled: &dyn Fn() -> bool,
) -> Result<(u32, u32, Vec<u8>), yr_formats::ShpError> {
    let shp = yr_formats::ShpFile::parse(data)?;
    let max_width = crate::sidebar::SLOT_W as u16;
    let max_height = crate::sidebar::SLOT_H as u16;
    let idx = shp.decode_frame_canvas_cropped_with_cancel(0, max_width, max_height, cancelled)?;
    let rgba = idx
        .iter()
        .flat_map(|&i| if i == 0 { [0, 0, 0, 0] } else { pal.rgba(i) })
        .collect();
    Ok((
        u32::from(shp.width.min(max_width)),
        u32::from(shp.height.min(max_height)),
        rgba,
    ))
}

impl Session {
    /// Only expose an empty site when its entire footprint is known. Otherwise
    /// hiding debris under a replacement could reveal unseen construction.
    pub fn cleared_civilian_sites(&self) -> impl Iterator<Item = (&str, (u16, u16))> {
        let sight = self.sight();
        let mut live = self.sim.buildings().iter().peekable();
        self.civilian_sites.iter().filter_map(move |site| {
            // Both lists retain simulation ID order.
            while live.peek().is_some_and(|b| b.id < site.id) {
                live.next();
            }
            if live.peek().is_some_and(|b| b.id == site.id) {
                return None;
            }
            let terrain = self.sim.terrain()?;
            for dy in 0..site.size.1 {
                for dx in 0..site.size.0 {
                    let x = site.cell.0.checked_add(dx)?;
                    let y = site.cell.1.checked_add(dy)?;
                    if !sight.cell(i32::from(x), i32::from(y)) || terrain.cell(x, y)?.building {
                        return None;
                    }
                }
            }
            Some((self.kinds.get(usize::from(site.kind))?.as_str(), site.cell))
        })
    }

    pub fn construction_frame(&self, building: &yr_sim::Building) -> Option<usize> {
        self.construction.frame(building, self.sim.tick())
    }

    fn sample_units(&mut self) {
        self.animations.update_with_sight(
            crate::visibility::Sight::new(&self.sim, self.explored_terrain_fog)
                .with_hover(self.hover_visuals.height),
        );
    }

    pub fn unit_indicator(&self, kind: u16) -> Option<&crate::selection::Indicator> {
        let class = self
            .kind_classes
            .get(usize::from(kind))
            .copied()
            .flatten()?;
        self.selection.as_ref()?.for_class(class)
    }

    fn deployment_for_kind(&self, kind: u16) -> Option<&Deployment> {
        self.deployments
            .iter()
            .find(|deployment| deployment.vehicle_kind == kind)
    }

    pub fn supports_deployment(&self, kind: u16) -> bool {
        self.deployment_for_kind(kind).is_some() || self.stance(kind).is_some()
    }

    /// How this type of soldier deploys. Only a match with mind control has
    /// the weapons that go off around one.
    pub(crate) fn stance(&self, kind: u16) -> Option<yr_sim::FiringStance> {
        (self.stances.get(&kind).copied()).or_else(|| self.sim.area_stance(kind))
    }

    pub fn deploy(&self, id: u32) -> Option<Command> {
        let unit = self.sim.units().iter().find(|u| u.id == id)?;
        if let Some(spec) = self.stance(unit.kind) {
            return unit.stance_order(spec);
        }
        let deployment = self.deployment_for_kind(unit.kind)?;
        self.sim
            .can_deploy(id, deployment.vehicle_kind, &deployment.building)
            .then_some(Command::Deploy {
                id,
                vehicle_kind: deployment.vehicle_kind,
                building_kind: deployment.building_kind,
                building: deployment.building,
            })
    }

    fn packing_vehicle(&self, kind: u16) -> Option<&Deployment> {
        self.deployments
            .iter()
            .find(|d| d.packs && d.building_kind == kind)
    }

    pub(crate) fn valid_packing_order(&self, yard: &yr_sim::Building, tick: u64) -> bool {
        let Some(order) = &yard.packing else {
            return true;
        };
        self.packing_vehicle(yard.kind).is_some_and(|deployment| {
            deployment.vehicle_kind == order.vehicle_kind
                && deployment.vehicle == order.vehicle
                && self.construction.frame(yard, tick).is_some()
        })
    }

    pub(crate) fn movable_yard(&self, id: u32) -> bool {
        self.match_config.mcv_repacks
            && self.sim.buildings().iter().any(|b| {
                b.id == id
                    && b.hp > 0
                    && b.owner == PLAYER
                    && b.role == Role::ConstructionYard
                    && self.packing_vehicle(b.kind).is_some()
            })
    }

    /// Pack a selected deployed structure back into its vehicle.
    pub fn undeploy(&self, id: u32) -> Option<Command> {
        self.pack_order(id, None)
    }

    pub(crate) fn pack_order(&self, id: u32, destination: Option<(u16, u16)>) -> Option<Command> {
        let building = self.sim.buildings().iter().find(|b| b.id == id)?;
        let yard = building.role == Role::ConstructionYard;
        if (yard && !self.match_config.mcv_repacks) || (!yard && destination.is_some()) {
            return None;
        }
        let deployment = self.packing_vehicle(building.kind)?;
        let ready = match destination {
            // A cursor over shroud must not reveal hidden occupants. The
            // simulation checks the actual route before releasing the yard.
            Some((x, y)) if !self.sight().cell(i32::from(x), i32::from(y)) => {
                self.sim
                    .can_undeploy(id, building.kind, &deployment.vehicle)
                    && self.sim.terrain().is_some_and(|g| {
                        g.passable_ignoring_buildings(deployment.vehicle.loco, x, y)
                    })
            }
            Some(goal) => self.sight().routes().can_relocate_yard(
                id,
                building.kind,
                &deployment.vehicle,
                goal,
            ),
            None => self
                .sim
                .can_undeploy(id, building.kind, &deployment.vehicle),
        };
        ready.then_some(Command::Undeploy {
            id,
            building_kind: building.kind,
            vehicle_kind: deployment.vehicle_kind,
            vehicle: deployment.vehicle,
            packing_ticks: if yard && self.sim.uses_yard_turns() {
                self.construction.packing_ticks(building, self.sim.tick())
            } else {
                0
            },
            destination,
        })
    }

    /// Original map-house identity follows a unit id through movement/load.
    /// Never apply it to a different kind occupying a caller-supplied id.
    pub fn map_unit_house(&self, unit: &yr_sim::Unit) -> Option<&str> {
        self.map_unit_houses
            .get(&unit.id)
            .filter(|(kind, _)| *kind == unit.kind)
            .map(|(_, house)| house.as_str())
    }
    pub fn apply_match_config(&mut self, config: MatchConfig) -> Result<(), String> {
        config.validate()?;
        self.owner_colors = participant_colors(&config, &self.color_palette);
        self.radar.set_colors(self.owner_colors);
        self.match_config = config;
        Ok(())
    }
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Presentation-only hover lift in leptons (height + bob). Zero when
    /// deactivated, non-hover, or in matches without hover rules.
    pub fn hover_lift(&self, u: &yr_sim::Unit) -> i32 {
        if u.loco != Loco::Hover
            || self.sim.is_deactivated(u.id)
            || !self.sim.uses_hover_rules()
            || self.hover_visuals.height <= 0
        {
            return 0;
        }
        let base = f64::from(self.hover_visuals.height);
        if self.hover_visuals.bob_ticks <= 0.0 {
            return self.hover_visuals.height;
        }
        let amp = (base * (1.0 - self.hover_visuals.dampen).clamp(0.1, 1.0) * 0.25).round();
        let t = self.sim.tick() as f64 + f64::from(self.animations.phase());
        let phase = (u.id as f64) * 1.7;
        let offset = amp * (std::f64::consts::TAU * t / self.hover_visuals.bob_ticks + phase).sin();
        (base + offset).round().max(0.0) as i32
    }

    /// How high to draw a unit above the ground it is over, in leptons.
    pub fn drawn_altitude(&self, u: &yr_sim::Unit) -> i32 {
        match u.altitude() {
            0 => self.hover_lift(u),
            altitude => altitude,
        }
    }

    pub fn wake_anim(&self) -> Option<&str> {
        self.hover_visuals.wake.as_deref()
    }

    pub fn shows_wake(&self, u: &yr_sim::Unit) -> bool {
        matches!(u.loco, Loco::Hover | Loco::Ship)
            && !self.sim.is_deactivated(u.id)
            && !self.hover_visuals.underwater.contains(&u.kind)
    }

    /// Keep the original starting positions as well as the simulation timing.
    pub fn restart_mode(&self) -> SetupMode {
        let rules = if self.sim.uses_legacy_kernels() {
            MatchRules::SplitMix
        } else if self.sim.vehicle_turn_rates().is_none() {
            MatchRules::InstantTurns
        } else if self.sim.uses_yard_turns() {
            return SetupMode {
                measured_steering: self.sim.uses_measured_steering(),
                crushing: self.sim.crushes_infantry(),
                omni_crushing: self.sim.crushes_with_omni_crushers(),
                nearest_refinery: self.sim.uses_nearest_refinery(),
                explosions: self.sim.explodes_on_death(),
                veterancy: self.sim.promotes_units(),
                rank_bonuses: self.sim.grants_rank_bonuses(),
                elite_weapons: self.sim.arms_elites(),
                elite_missiles: self.sim.arms_elite_missiles(),
                charge_turrets: self.sim.arms_charge_turrets(),
                gattlings: self.sim.spins_gattlings(),
                defence_gattlings: self.sim.spins_defence_gattlings(),
                defence_turns: self.sim.turns_defences(),
                vehicle_aim: self.sim.aims_vehicles(),
                build_limits: self.sim.enforces_build_limits(),
                split_shots: self.sim.splits_shots(),
                base_defences: self.sim.plans_base_defences(),
                idle_miners: self.sim.sends_idle_miners(),
                stuck_structures: self.sim.gives_up_stuck_structures(),
                prism_support: self.sim.lends_prism_support(),
                tesla_charge: self.sim.charges_coils(),
                reachable_ore: self.sim.uses_reachable_ore(),
                defence_wind_up: self.sim.winds_up_defences(),
                depot_repairs: self.sim.repairs_units(),
                naval: self.sim.uses_naval_rules(),
                fleet: self.sim.uses_fleet_rules(),
                diving: self.sim.uses_diving(),
                rocket_aim: self.sim.aims_rockets_at_cells(),
                parasites: self.sim.has_parasites(),
                air: self.sim.uses_air_rules(),
                attack_move_ranges: self.sim.uses_attack_move_ranges(),
                stationary_guards: self.sim.uses_stationary_guards(),
                passing_fire: self.sim.uses_passing_fire(),
                unit_orders: self.sim.uses_unit_orders(),
                open_topped: self.sim.uses_open_topped(),
                tank_bunkers: self.sim.uses_tank_bunkers(),
                suicide_rules: self.sim.has_suicide_rules(),
                ground_fire: self.sim.uses_ground_fire(),
                support_buildings: self.sim.has_support(),
                mind_control: self.sim.controls_minds(),
                vision: self.sim.has_vision(),
                demolitions: self.sim.has_demolitions(),
                wall_shots: self.sim.walls_stop_shots(),
                radiation: self.sim.uses_radiation(),
                hover: self.sim.uses_hover_rules(),
                powered: self.sim.uses_powered_units(),
                vehicle_transports: self.sim.uses_vehicle_transports(),
                scores: self.sim.tally(PLAYER).is_some(),
                force_shield: self.sim.force_shield_enabled(),
                powers: self.sim.power_profile(),
                walk_out: self.sim.terrain().is_some_and(TerrainGrid::walks_from_door),
                roll_out: self
                    .sim
                    .terrain()
                    .is_some_and(TerrainGrid::rolls_from_factory),
                ..SetupMode::saved(self.setup_hash, self.sim.has_walls())
            };
        } else if self.sim.uses_field_timing() {
            MatchRules::InstantDeployment
        } else if self.sim.calibrated_vehicle_timing() {
            MatchRules::CalibratedTurns
        } else {
            MatchRules::UnscaledTurns
        };
        let mut mode: SetupMode = rules.into();
        mode.force_shield = self.sim.force_shield_enabled();
        mode.powers = self.sim.power_profile();
        mode
    }

    fn can_build(&self, slot: usize) -> bool {
        let Some(b) = self.buildables.get(slot) else {
            return false;
        };
        self.sim
            .buildings()
            .iter()
            .any(|h| h.owner == PLAYER && h.role == b.factory.role() && h.packing.is_none())
            && self.prerequisites_met(slot)
    }

    /// Show newly unlocked icons and keep existing orders reachable for cancellation.
    pub(crate) fn slot_visible(&self, slot: usize) -> bool {
        if u16::try_from(slot).is_ok_and(|kind| {
            !self.sim.power_build_allowed(kind) || self.sim.build_limit_hides(PLAYER, kind)
        }) {
            return false;
        }
        !self.match_config.mobile_start
            || self.can_build(slot)
            || self
                .sim
                .production()
                .iter()
                .any(|o| usize::from(o.kind) == slot)
    }

    /// Presentation only. Affordability and spending always use the simulation.
    pub fn displayed_credits(&self) -> i64 {
        self.credit_counter.value(self.sim.credits())
    }

    /// Payment is gradual. A dim slot can still be queued with insufficient credits.
    pub fn slot_available(&self, slot: usize) -> bool {
        self.slot_ready(slot)
            || self.buildables.get(slot).is_some_and(|b| {
                self.sim.credits() >= self.sim.support_cost(PLAYER, b.factory, b.cost)
                    && self.can_build(slot)
                    && u16::try_from(slot).is_ok_and(|kind| {
                        self.sim.within_build_limit(PLAYER, kind)
                            && (b.factory != Factory::Aircraft
                                || !self.sim.uses_air_rules()
                                || self.sim.free_aircraft_docks(PLAYER, kind) > 0)
                    })
            })
    }

    /// Queue sidebar slot `slot`. `None` when out of range, when its
    /// prerequisites are missing, or its yard queue already has an order.
    pub fn produce(&self, slot: usize) -> Option<Command> {
        self.produce_after(slot, &self.sim.queue_preview(&[]))
    }

    fn produce_after(&self, slot: usize, preview: &yr_sim::QueuePreview<'_>) -> Option<Command> {
        let b = self.buildables.get(slot)?;
        let kind = u16::try_from(slot).ok()?;
        // An override can open a slot whose factory is not among its needs.
        let open = if self.match_config.mobile_start
            || !b.prerequisite_override.is_empty()
            || b.factory == Factory::Aircraft
        {
            self.can_build(slot)
        } else {
            self.prerequisites_met(slot)
        };
        if !open {
            return None;
        }
        if b.factory.yard_queue_full(preview.queue())
            || !preview.within_limit(kind)
            || (b.factory == Factory::Aircraft
                && self.sim.uses_air_rules()
                && self
                    .sim
                    .free_aircraft_docks_with_queue(PLAYER, kind, preview.queue())
                    == 0)
        {
            return None;
        }
        Some(Command::Produce {
            factory: b.factory,
            kind,
            product: b.product,
            cost: b.cost,
            ticks: b.ticks,
        })
    }

    /// Whether the player owns what slot `slot`'s `Prerequisite=` asks
    /// for: each token is a type id or a generic group (`POWER` is any
    /// of `PrerequisitePower=`), matched against the player's buildings.
    /// PROC also accepts a live unit explicitly listed as its alternate.
    pub fn prerequisites_met(&self, slot: usize) -> bool {
        let Some(b) = self.buildables.get(slot) else {
            return false;
        };
        let owned: Vec<&str> = self
            .sim
            .buildings()
            .iter()
            .filter(|h| h.owner == PLAYER)
            .filter_map(|h| self.kinds.get(usize::from(h.kind)).map(String::as_str))
            .collect();
        let has_token = |token: &String| {
            let group = self
                .prerequisite_groups
                .iter()
                .find(|(t, _)| t.eq_ignore_ascii_case(token))
                .map(|(_, ids)| ids.as_slice());
            let has_building = owned.iter().any(|id| match group {
                Some(ids) => ids.iter().any(|g| g.eq_ignore_ascii_case(id)),
                None => token.eq_ignore_ascii_case(id),
            });
            has_building
                || (token.eq_ignore_ascii_case("PROC")
                    && !self.prerequisite_proc_alternates.is_empty()
                    && self.sim.units().iter().any(|unit| {
                        unit.owner == PLAYER
                            && unit.hp > 0
                            && self.kinds.get(usize::from(unit.kind)).is_some_and(|id| {
                                self.prerequisite_proc_alternates
                                    .iter()
                                    .any(|alternate| alternate.eq_ignore_ascii_case(id))
                            })
                    }))
        };
        b.prerequisite_override.iter().any(has_token) || b.prerequisite.iter().all(has_token)
    }

    fn has_placement_yard(&self) -> bool {
        self.sim
            .production_host(PLAYER, Role::ConstructionYard)
            .is_some()
    }

    fn placement_ready(&self, order: &yr_sim::BuildOrder) -> bool {
        order.factory.uses_yard() && order.done() && self.has_placement_yard()
    }

    /// Placeable orders in issue order. Paid work waits for a replacement yard.
    pub fn ready_structures(&self) -> impl Iterator<Item = usize> + '_ {
        self.sim
            .production()
            .iter()
            .filter(|o| self.placement_ready(o))
            .map(|o| usize::from(o.kind))
    }

    /// The headless demonstration picks one placement at a time.
    pub fn ready_structure(&self) -> Option<usize> {
        self.ready_structures().next()
    }

    pub fn slot_ready(&self, slot: usize) -> bool {
        self.slot_head(slot)
            .is_some_and(|o| self.placement_ready(o))
    }

    /// Top-left footprint cell for slot `slot` with the cursor over map
    /// cell `cell`: the footprint centres on the cursor (the cursor cell
    /// is the top-left one for 1- and 2-cell sides).
    pub fn placement_origin(&self, slot: usize, cell: (i32, i32)) -> Option<(u16, u16)> {
        let (w, h) = self.buildables.get(slot)?.footprint()?;
        let x = cell.0 - (i32::from(w) - 1) / 2;
        let y = cell.1 - (i32::from(h) - 1) / 2;
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }

    /// Whether slot `slot`'s structure may stand with its top-left cell at
    /// `origin` (the sim's own placement rules, for the ghost preview).
    pub fn can_place(&self, slot: usize, origin: (u16, u16)) -> bool {
        match self.buildables.get(slot).map(|b| b.product) {
            Some(Product::Building(spec)) => {
                self.has_placement_yard()
                    && u16::try_from(slot).is_ok_and(|kind| {
                        (self.sim).can_place_kind(PLAYER, kind, &spec, origin.0, origin.1)
                    })
            }
            _ => false,
        }
    }

    /// The cell, type and frame of every wall to draw. Matches from before
    /// walls could be hurt draw the map's own as they are.
    pub fn drawn_walls(&self) -> Vec<((u16, u16), &str, usize)> {
        let live = self.sim.walls().into_iter();
        (self
            .still_walls
            .iter()
            .map(|(cell, id, frame)| (*cell, id.as_str(), *frame)))
        .chain(live.filter_map(|w| {
            let id = self.kinds.get(usize::from(w.kind))?;
            Some((w.cell, id.as_str(), w.frame))
        }))
        .collect()
    }

    /// The cell and type of every crate to draw.
    pub fn drawn_crates(&self) -> Vec<((u16, u16), &str)> {
        let rules = &self.particle_sources.crates;
        (self.sim.crates())
            .filter_map(|(cell, afloat)| {
                let image = if afloat {
                    &rules.water_image
                } else {
                    &rules.image
                };
                Some((cell, image.as_deref()?))
            })
            .collect()
    }

    /// Whether slot `slot` produces a wall overlay.
    pub fn is_wall_slot(&self, slot: usize) -> bool {
        u16::try_from(slot).is_ok_and(|kind| self.sim.is_wall_kind(kind))
    }

    /// Cells occupied if wall `slot` is placed at `origin`, including any
    /// unobstructed straight-line fill up to `GuardRange`.
    pub fn wall_line_cells(&self, slot: usize, origin: (u16, u16)) -> Vec<(u16, u16)> {
        let Ok(kind) = u16::try_from(slot) else {
            return Vec::new();
        };
        self.sim.wall_line_cells(kind, origin)
    }

    /// Place the finished structure of slot `slot` at `origin`; `None`
    /// when that slot is unfinished or the spot is invalid.
    pub fn place(&self, slot: usize, origin: (u16, u16)) -> Option<Command> {
        if !self.slot_ready(slot) || !self.can_place(slot, origin) {
            return None;
        }
        Some(Command::PlaceProduced {
            kind: u16::try_from(slot).ok()?,
            x: origin.0,
            y: origin.1,
        })
    }

    /// The current factory head for this slot, if any.
    pub fn slot_head(&self, slot: usize) -> Option<&yr_sim::BuildOrder> {
        let b = self.buildables.get(slot)?;
        self.sim
            .production()
            .iter()
            .find(|o| o.factory == b.factory)
            .filter(|o| usize::from(o.kind) == slot)
    }

    /// Manual production controls: left resumes held work before queuing;
    /// right suspends the unfinished head, then cancels on a second click.
    /// Waiting types and ready structures can be cancelled immediately.
    pub fn production_click(
        &self,
        slot: usize,
        right: bool,
        pending: &[Command],
    ) -> Option<Command> {
        let b = self.buildables.get(slot)?;
        let preview = self.sim.queue_preview(pending);
        if let Some(head) = preview
            .queue()
            .iter()
            .find(|o| o.factory == b.factory)
            .filter(|o| usize::from(o.kind) == slot && !o.done())
        {
            if head.held != right {
                return Some(Command::HoldProduce {
                    factory: head.factory,
                    kind: head.kind,
                    held: right,
                });
            }
        }
        if right {
            self.cancel(slot)
        } else {
            self.produce_after(slot, &preview)
        }
    }

    /// Cancel a held head, otherwise the newest matching queued build.
    pub fn cancel(&self, slot: usize) -> Option<Command> {
        let b = self.buildables.get(slot)?;
        Some(Command::CancelProduce {
            factory: b.factory,
            kind: u16::try_from(slot).ok()?,
        })
    }

    /// Queued count of `slot` and, when it heads its factory queue, the
    /// build progress as (done, total).
    pub fn slot_status(&self, slot: usize) -> (usize, Option<(i64, i64)>) {
        let queue = self.sim.production();
        let count = queue.iter().filter(|o| usize::from(o.kind) == slot).count();
        let head = self.slot_head(slot).map(yr_sim::BuildOrder::fraction);
        (count, head)
    }

    /// Advance the match and re-judge win/lose on owned entities.
    pub fn step(&mut self, commands: &[Command]) {
        self.sample_units();
        let before = self.missile_points();
        let height = self.hover_visuals.height;
        self.effect_history.remember(
            crate::visibility::Sight::new(&self.sim, self.explored_terrain_fog)
                .with_buildings(&self.building_ui)
                .with_hover(height),
        );
        let first_event = self.sim.events().len();
        let displayed = self.displayed_credits();
        self.sim
            .step_with_player_sight(commands, self.sight().policy);
        let tick = self.sim.tick();
        self.device_alerts.retain(|_, until| *until > tick);
        for &device in self.sim.power_warnings() {
            self.device_alerts.insert(
                device,
                tick.saturating_add(3 * u64::from(self.match_config.speed.ticks_per_second())),
            );
        }
        self.credit_counter.advance(displayed, self.sim.credits());
        self.force_shield_flash
            .advance(self.sim.force_shield_ready(PLAYER));
        self.construction.update(&self.sim, first_event);
        self.wind_ups.update(&self.sim, first_event);
        self.update_bunker_walls(first_event);
        self.repairs.update(&self.sim);
        self.powered_loops.update(&self.sim);
        let sight = crate::visibility::Sight::new(&self.sim, self.explored_terrain_fog)
            .with_hover(self.hover_visuals.height)
            .with_sinking(&self.sink_kinds);
        self.effect_history.update(
            sight,
            (&self.animations, &self.particles),
            self.kinds.len(),
            &self.blast_kinds,
            first_event,
            &self.particle_sources,
        );
        let after = self.missile_points();
        self.particles.update_with_missiles(
            &self.particle_sources,
            sight,
            &self.sim.events()[first_event..],
            &before,
            &after,
        );
        self.particles.remember_launches(
            &self.effect_history,
            &self.particle_sources,
            self.sim.terrain(),
            self.sim.tick(),
        );
        self.sample_units();
        self.animations
            .release_guns(&self.sim.events()[first_event..]);
        self.radar.update(&self.sim, &self.kinds, first_event);
        if self.outcome != Outcome::Ongoing {
            return;
        }
        let player_alive = self.is_alive(PLAYER);
        let enemy_alive = self.is_alive(ENEMY)
            || (self.match_config.second_computer.is_some() && self.is_alive(SECOND_COMPUTER));
        if !player_alive {
            self.outcome = Outcome::Lost;
        } else if self.had_enemy && !enemy_alive {
            self.outcome = Outcome::Won;
        }
    }

    /// Whether this side still has what keeps it in the match.
    pub(crate) fn is_alive(&self, owner: u8) -> bool {
        self.sim.buildings().iter().any(|b| b.owner == owner)
            || (!self.match_config.short_game
                && (self.sim.has_occupants(owner)
                    || self.sim.parasite_units().any(|u| u.owner == owner)))
            || self.sim.units().iter().any(|u| {
                u.owner == owner
                    && u.hp > 0
                    && (!self.match_config.short_game
                        || self.kinds.get(usize::from(u.kind)).is_some_and(|kind| {
                            [Side::Allied, Side::Soviet, Side::Yuri]
                                .iter()
                                .any(|side| kind == side.force()[0])
                        }))
            })
    }

    pub(crate) fn update_bunker_walls(&mut self, first_event: usize) {
        let tick = self.sim.tick();
        for event in &self.sim.events()[first_event..] {
            if let yr_sim::Event::BunkerWalls { building, up, .. } = *event {
                self.bunker_walls.insert(building, (up, tick));
            }
        }
        let buildings = self.sim.buildings();
        self.bunker_walls
            .retain(|&id, _| buildings.binary_search_by_key(&id, |b| b.id).is_ok());
    }

    pub(crate) fn sync_bunker_walls(&mut self) {
        self.bunker_walls.clear();
        for b in self.sim.buildings() {
            if self.sim.bunker_occupant(b.id).is_some() {
                self.bunker_walls.insert(b.id, (true, u64::MAX));
            }
        }
    }

    pub(crate) fn bunker_walls_state(
        &self,
        b: &yr_sim::Building,
    ) -> Option<yr_render::sprites::BunkerWalls> {
        let tick = self.sim.tick();
        match self.bunker_walls.get(&b.id).copied() {
            Some((true, start)) => {
                let age = if start == u64::MAX {
                    u64::MAX
                } else {
                    tick.saturating_sub(start)
                };
                Some(yr_render::sprites::BunkerWalls::Up(age))
            }
            Some((false, start)) => Some(yr_render::sprites::BunkerWalls::Down(
                tick.saturating_sub(start),
            )),
            None => self
                .sim
                .bunker_occupant(b.id)
                .map(|_| yr_render::sprites::BunkerWalls::Up(u64::MAX)),
        }
    }
}

#[cfg(test)]
mod starting_force_tests {
    use super::*;

    #[test]
    fn vehicle_turn_rates_use_merged_rules_and_ignore_invalid_values() {
        let mut ini = IniFile::parse(
            "[VehicleTypes]\n0=CAR\n1=BUGGY\n2=TRUCK\n3=VAN\n[InfantryTypes]\n0=FOOT\n\
             [CAR]\nROT=5\n[BUGGY]\nROT=-1\n[TRUCK]\nROT=256\n[VAN]\nSpeed=6\n[FOOT]\nROT=8",
        );
        ini.merge_from(&IniFile::parse("[CAR]\nROT=9\n"));
        let rules = Rules::load(&ini, &IniFile::parse(""));
        assert_eq!(vehicle_turn_rate(&rules, "CAR"), 9);
        for id in ["BUGGY", "TRUCK", "VAN", "FOOT", "UNKNOWN"] {
            assert_eq!(vehicle_turn_rate(&rules, id), 0, "{id}");
        }
    }

    #[test]
    fn production_catalog_cancels_inside_cameo_rows_and_skipped_candidates() {
        use std::{cell::Cell, fmt::Write};

        let mut source =
            "[VehicleTypes]\n0=MTNK\n[MTNK]\nCost=100\nName=Tank\n[BuildingTypes]\n".to_owned();
        for i in 0..48 {
            writeln!(source, "{i}=Unavailable{i}").unwrap();
        }
        let rules = Rules::load(
            &IniFile::parse(&source),
            &IniFile::parse("[MTNK]\nCameo=ICON\n"),
        );
        let mut shp = Vec::new();
        for value in [0u16, 2, 80, 1, 0, 0, 2, 80] {
            shp.extend(value.to_le_bytes());
        }
        shp.extend(3u32.to_le_bytes());
        shp.extend([0; 8]);
        shp.extend(32u32.to_le_bytes());
        shp.extend([5, 0, 1, 0, 1].repeat(80));
        let mut pal = vec![0; 768];
        pal[3..6].copy_from_slice(&[10, 20, 30]);
        let fs = AssetFs::from_files(vec![("CAMEO.PAL".into(), pal), ("ICON.SHP".into(), shp)]);
        let names = crate::localization::SidebarNames::load_with_cancel(&fs, &|| false).unwrap();
        let addons = HashSet::new();
        let build = |sidebar, cancelled: &dyn Fn() -> bool| {
            catalog_buildables(
                &fs,
                sidebar,
                &rules,
                None,
                Country::America,
                CatalogExtras {
                    addon_vehicles: &addons,
                    engineers: true,
                    roster: 0,
                    walls: false,
                },
                cancelled,
            )
        };
        let checks = Cell::new(0);
        let after = |count| {
            checks.set(checks.get() + 1);
            checks.get() == count
        };
        assert!(matches!(
            build(None, &|| after(4)),
            Err("Loading cancelled")
        ));
        assert_eq!(checks.get(), 4);
        checks.set(0);
        // One catalog check and one initial decode check precede row 16.
        assert!(matches!(
            build(Some(&names), &|| after(3)),
            Err("Loading cancelled")
        ));
        assert_eq!(checks.get(), 3);

        let (player, player_kinds) = build(Some(&names), &|| false).unwrap();
        let (computer, computer_kinds) = build(None, &|| false).unwrap();
        assert_eq!(player_kinds, ["MTNK"]);
        assert_eq!(computer_kinds, player_kinds);
        assert_eq!(player[0].name, "Tank");
        assert_eq!(
            player[0].cameo,
            Some((2, 48, [40, 81, 121, 255, 0, 0, 0, 0].repeat(48)))
        );
        assert!(computer[0].cameo.is_none());
        let sim = Sim::new(42);
        assert_eq!(
            setup_fingerprint(&sim, &player, &player_kinds, &[]).unwrap(),
            setup_fingerprint(&sim, &computer, &computer_kinds, &[]).unwrap(),
        );
        println!("Cancelled at the first cameo row checkpoint. Retry kept exact sidebar pixels and the same setup fingerprint.");
    }

    #[test]
    fn pack_catalogue_keeps_effective_eligible_vehicles_after_builtin_slots() {
        let mut rules = IniFile::parse(
            "[VehicleTypes]\n0=MTNK\n1=RETAIL\n[MTNK]\nCost=100\n[RETAIL]\nCost=100\n",
        );
        let patch = IniFile::parse(
            "[VehicleTypes]\n0=MTNK\n10=old\n10=FIRST\n11=MASKED\n12=SECOND\n13=FOREIGN\n14=LOCKED\n15=BANNED\n16=MISSING\n17=BADPRICE\n\
             [FIRST]\nOwner=americans\nTechLevel=2\nCost=90\n\
             [SECOND]\nOwner=Americans\nTechLevel=10\nCost=200\n\
             [FOREIGN]\nOwner=British\nTechLevel=2\nCost=100\n\
             [LOCKED]\nOwner=Americans\nTechLevel=11\nCost=100\n\
             [BANNED]\nOwner=Americans\nForbiddenHouses=Americans\nTechLevel=2\nCost=100\n\
             [BADPRICE]\nOwner=Americans\nTechLevel=2\nCost=-10\n\
             [MASKED]\nOwner=Americans\nTechLevel=2\nCost=100\n",
        );
        let map = IniFile::parse(
            "[VehicleTypes]\n11=LOCAL\n18=MASKED\n[LOCAL]\nOwner=Americans\nTechLevel=2\nCost=100\n",
        );
        rules.merge_from(&patch);
        rules.merge_from(&map);
        let addon_ids = addon_vehicle_ids(&patch, &map);
        let rules = Rules::load(&rules, &IniFile::parse(""));
        let fs = AssetFs::from_files(Vec::new());
        let names = crate::localization::SidebarNames::load_with_cancel(&fs, &|| false).unwrap();
        let (slots, kinds) = catalog_buildables(
            &fs,
            Some(&names),
            &rules,
            None,
            Country::America,
            CatalogExtras {
                addon_vehicles: &addon_ids,
                engineers: true,
                roster: 0,
                walls: false,
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(kinds, ["MTNK", "FIRST", "SECOND"]);
        assert!(slots.iter().all(|slot| slot.factory == Factory::Vehicle));
        let (_, kinds) = catalog_buildables(
            &fs,
            Some(&names),
            &rules,
            None,
            Country::America,
            CatalogExtras {
                addon_vehicles: &HashSet::new(),
                engineers: true,
                roster: 0,
                walls: false,
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(kinds, ["MTNK"]);
        assert_eq!(build_ticks(i64::MAX, i64::MAX), u32::MAX);
    }

    #[test]
    fn free_for_all_reserves_explicit_starts_and_skips_duplicate_missing_and_impassable_cells() {
        let grid = TerrainGrid::from_tiles(
            0,
            0,
            10,
            10,
            [
                (2, 2, 0, 0, 0),
                (3, 3, 0, 0, 0),
                (5, 5, 0, 0, 0),
                (6, 6, 0, 9, 0),
            ]
            .into_iter(),
        );
        let mut config = MatchConfig::free_for_all();
        config.second_computer.as_mut().unwrap().start = Some(3);
        let mut authored = [
            Some((4, 4)),
            Some((3, 3)),
            Some((3, 3)),
            Some((2, 2)),
            None,
            Some((5, 5)),
            Some((6, 6)),
            None,
        ];
        assert_eq!(
            free_for_all_starts(&config, authored, &grid).unwrap(),
            [Some((3, 3)), Some((5, 5)), Some((2, 2))]
        );
        config.players[0].start = Some(1);
        config.players[1].start = Some(2);
        assert!(free_for_all_starts(&config, authored, &grid).is_err());
        config.players[1].start = Some(0);
        assert!(free_for_all_starts(&config, authored, &grid).is_err());
        config.players[1].start = Some(6);
        assert!(free_for_all_starts(&config, authored, &grid).is_err());
        config.players[1].start = None;
        authored[5] = None;
        assert!(free_for_all_starts(&config, authored, &grid).is_err());
    }

    #[test]
    fn retail_free_for_all_starts_reloads_and_requires_both_opponents_to_lose() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let directory = directory.to_str().unwrap();
        let map_name = "XMP26S6.MAP";
        let options = StartOptions {
            credits: Some(7_500),
            units: Some(4),
            ..StartOptions::default()
        };
        let config = MatchConfig::free_for_all();
        let mut session =
            load_with_config(directory, map_name, 42, options, config.clone()).unwrap();
        let owners = [PLAYER, ENEMY, SECOND_COMPUTER];
        let yards = owners.map(|owner| {
            assert_eq!(session.sim.credits_of(owner), 7_500);
            assert_eq!(
                session
                    .sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == owner)
                    .count(),
                4
            );
            let yard = session
                .sim
                .buildings()
                .iter()
                .find(|b| b.owner == owner && b.role == Role::ConstructionYard)
                .unwrap();
            assert_eq!(
                session.sim.cell_knowledge(owner, yard.cell.0, yard.cell.1),
                Some(yr_sim::exploration::CellKnowledge::Visible)
            );
            yard.cell
        });
        assert_ne!(yards[0], yards[1]);
        assert_ne!(yards[0], yards[2]);
        assert_ne!(yards[1], yards[2]);
        assert_ne!(
            session.owner_colors[usize::from(ENEMY)],
            session.owner_colors[usize::from(SECOND_COMPUTER)]
        );
        let initial = crate::snapshot::encode(&session).unwrap();
        assert_eq!(&initial[8..12], &5u32.to_le_bytes());
        crate::snapshot::restore(&mut session, &initial).unwrap();
        assert!(crate::snapshot::encode(&session).unwrap() == initial);
        for _ in 0..180 {
            session.step(&[]);
        }
        assert!(session.sim.credits_of(ENEMY) < 7_500);
        assert!(session.sim.credits_of(SECOND_COMPUTER) < 7_500);
        assert_eq!(session.outcome, Outcome::Ongoing);
        let save = crate::snapshot::encode(&session).unwrap();
        assert_eq!(&save[8..12], &6u32.to_le_bytes());
        assert_eq!(
            save[37], 5,
            "the activity record retains the three-player profile"
        );

        let path = std::env::temp_dir().join(format!(
            "openyr-free-for-all-{}.oyrsave",
            std::process::id()
        ));
        crate::snapshot::save(&session, &path).unwrap();
        let (mut restored, restored_map) =
            crate::snapshot::load_from_menu(directory, "EB1.MMX", &path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(restored_map, map_name);
        assert_eq!(restored.match_config, config);
        assert_eq!(crate::snapshot::encode(&restored).unwrap(), save);

        for (defeated, expected) in [(ENEMY, Outcome::Ongoing), (SECOND_COMPUTER, Outcome::Won)] {
            let commands: Vec<_> = session
                .sim
                .buildings()
                .iter()
                .filter(|b| b.owner == defeated)
                .map(|b| Command::Destroy { id: b.id })
                .chain(
                    session
                        .sim
                        .units()
                        .iter()
                        .filter(|u| u.owner == defeated)
                        .map(|u| Command::Destroy { id: u.id }),
                )
                .collect();
            assert!(!commands.is_empty());
            session.step(&commands);
            restored.step(&commands);
            assert_eq!(restored.sim.state_hash(), session.sim.state_hash());
            assert_eq!(session.outcome, expected);
            assert_eq!(restored.outcome, expected);
        }
        println!("Three yards at {yards:?}. Save restored exactly. First defeat left the match ongoing, second yielded Won.");
    }
    use yr_formats::IniFile;

    #[test]
    fn generated_country_checks_owner_required_forbidden_and_kind() {
        let make = |fields: &str| {
            Rules::load(
                &IniFile::parse(&format!("[VehicleTypes]\n0=AMCV\n[AMCV]\n{fields}")),
                &IniFile::parse(""),
            )
        };
        for fields in [
            "Owner=Russians",
            "Owner=Americans\nRequiredHouses=British",
            "Owner=Americans\nForbiddenHouses=Americans",
            "",
        ] {
            assert!(
                country_type(&make(fields), "AMCV", TechnoKind::Vehicle, Country::America).is_err(),
                "{fields}"
            );
        }
        let allowed = make("Owner=americans\nRequiredHouses=AMERICANS\nForbiddenHouses=British");
        assert!(country_type(&allowed, "AMCV", TechnoKind::Vehicle, Country::America).is_ok());
        assert!(country_type(&allowed, "AMCV", TechnoKind::Infantry, Country::America).is_err());
        assert!(country_type(&allowed, "SMCV", TechnoKind::Vehicle, Country::America).is_err());
        let undefined = Rules::load(
            &IniFile::parse("[VehicleTypes]\n0=AMCV"),
            &IniFile::parse(""),
        );
        assert!(country_type(&undefined, "AMCV", TechnoKind::Vehicle, Country::America).is_err());
    }

    #[test]
    fn configured_force_counts_include_zero_and_more_than_ten() {
        let grid = TerrainGrid::new(0, 0, 10, 10);
        for count in [0, 1, 2, 6, 10, 11, 18, 100] {
            let mut rules = Rules::load(&IniFile::parse(""), &IniFile::parse(""));
            rules.skirmish.unit_count = Some(count);
            let count = starting_count(&rules, &grid).unwrap();
            let force: Vec<_> = (0..count).map(starting_kind).collect();
            assert_eq!(force.len(), count);
            assert_eq!(
                force.iter().filter(|&&id| id == "AMCV").count(),
                usize::from(count > 0)
            );
            assert_eq!(
                force.iter().filter(|&&id| id == "CMIN").count(),
                usize::from(count > 1)
            );
            if count == 10 {
                assert_eq!(
                    force,
                    ["AMCV", "CMIN", "MTNK", "MTNK", "MTNK", "MTNK", "E1", "E1", "E1", "E1"]
                );
            }
        }
        for count in [-1, 101, i64::MAX] {
            let mut rules = Rules::load(&IniFile::parse(""), &IniFile::parse(""));
            rules.skirmish.unit_count = Some(count);
            assert!(starting_count(&rules, &grid).is_err());
        }
    }
}

#[cfg(test)]
pub(crate) mod save_tests {
    use super::*;

    pub(crate) fn fresh(name: &str, cost: i64, cameo: Option<(u32, u32, Vec<u8>)>) -> Session {
        let sim = Sim::new(42);
        let buildables = vec![Buildable {
            id: "E1".into(),
            name: name.into(),
            category: BuildCategory::Infantry,
            factory: Factory::Infantry,
            cost,
            ticks: 10,
            cameo,
            prerequisite: Vec::new(),
            prerequisite_override: Vec::new(),
            product: Product::Unit(UnitSpec {
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
                role: Role::Combat,
            }),
        }];
        let kinds = vec!["E1".into()];
        let setup_hash = setup_fingerprint(&sim, &buildables, &kinds, &[]).unwrap();
        Session {
            still_walls: Vec::new(),
            credit_counter: Default::default(),
            animations: Default::default(),
            sound_history: Default::default(),
            blast_kinds: vec![false; kinds.len()],
            sink_kinds: vec![false; kinds.len()],
            effect_history: Default::default(),
            particles: Default::default(),
            particle_sources: Default::default(),
            powered_loops: Default::default(),
            construction: Default::default(),
            wind_ups: Default::default(),
            bunker_walls: Default::default(),
            repairs: Default::default(),
            hover_visuals: Default::default(),
            initial_id_limit: sim.next_id_peek(),
            civilian_sites: Vec::new(),
            building_ui: Default::default(),
            transport_rules: None,
            engineer_rules: None,
            garrison_rules: Vec::new(),
            garrison_fire: None,
            garrison_red: yr_rules::Decimal::QUARTER,
            map_unit_houses: Default::default(),
            match_config: MatchConfig::default(),
            owner_colors: [[170; 3]; 4],
            color_palette: [[170; 3]; 8],
            start_options: StartOptions::default(),
            sim,
            outcome: Outcome::Ongoing,
            had_enemy: false,
            buildables,
            force_shield_cameo: None,
            device_alerts: Default::default(),
            power_labels: Default::default(),
            power_cameos: Default::default(),
            curtain_color: None,
            force_shield_flash: Default::default(),
            deployments: Vec::new(),
            stances: HashMap::new(),
            sidebar_art: Default::default(),
            radar: Default::default(),
            explored_terrain_fog: true,
            blended_fog: true,
            selection: None,
            cursor_art: Default::default(),
            bomb_art: None,
            services: Default::default(),
            reselected: Default::default(),
            kind_classes: vec![None; kinds.len()],
            kinds,
            prerequisite_groups: Vec::new(),
            prerequisite_proc_alternates: Vec::new(),
            seed: 42,
            setup_hash,
            source_map: None,
        }
    }

    #[test]
    fn restarting_keeps_the_saved_steering_profile() {
        assert!(SetupMode::from(MatchRules::Current).measured_steering);
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.enable_measured_steering();
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_measured_steering(), current);
            assert_eq!(restored.restart_mode().measured_steering, current);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_crushing_profile() {
        let current = SetupMode::from(MatchRules::Current);
        assert!(current.crushing && current.omni_crushing);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[InfantryTypes]\n0=GI\n[VehicleTypes]\n0=MTNK\n[GI]\nCost=200\n[MTNK]\nCrusher=yes\nOmniCrusher=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for (crush, omni) in [(false, false), (true, false), (false, true), (true, true)] {
            session.sim.configure_crushing(&[], &rules);
            if crush {
                session
                    .sim
                    .configure_crushing(&["GI".into(), "MTNK".into()], &rules);
            }
            if omni {
                session
                    .sim
                    .configure_omni_crushing(&["GI".into(), "MTNK".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.crushes_infantry(), crush);
            assert_eq!(restored.restart_mode().crushing, crush);
            assert_eq!(restored.sim.crushes_with_omni_crushers(), omni);
            assert_eq!(restored.restart_mode().omni_crushing, omni);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_veterancy_rules() {
        assert!(SetupMode::from(MatchRules::Current).veterancy);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nVeteranRatio=3.0\nVeteranCap=2\n[InfantryTypes]\n0=GI\n[GI]\nCost=200\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_veterancy(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.promotes_units(), current);
            assert_eq!(restored.restart_mode().veterancy, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_rank_bonuses() {
        assert!(SetupMode::from(MatchRules::Current).rank_bonuses);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nVeteranRatio=3.0\nVeteranCap=2\nVeteranCombat=1.1\n\
                 [InfantryTypes]\n0=GI\n[GI]\nCost=200\nVeteranAbilities=FIREPOWER\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_veterancy(&["GI".into()], &rules);
        for current in [false, true] {
            if current {
                session.sim.configure_rank_bonuses(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert!(restored.sim.promotes_units());
            assert_eq!(restored.sim.grants_rank_bonuses(), current);
            assert_eq!(restored.restart_mode().rank_bonuses, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_a_gattling_that_never_spins_up() {
        assert!(SetupMode::from(MatchRules::Current).gattlings);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=GI\n[GI]\nPrimary=Gun\nIsGattling=yes\nWeaponCount=1\n\
                 Weapon1=Gun\nWeaponStages=1\nStage1=9\nRateUp=1\n\
                 [Gun]\nDamage=8\nROF=20\nRange=4\nWarhead=AP\n[AP]\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_gattlings(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.spins_gattlings(), current);
            assert_eq!(restored.restart_mode().gattlings, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_a_cannon_that_never_fires() {
        assert!(SetupMode::from(MatchRules::Current).defence_gattlings);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GI\n[GI]\nPowered=yes\nIsGattling=yes\nWeaponCount=2\n\
                 Weapon1=Gun\nWeapon2=GunA\nWeaponStages=1\nStage1=9\nRateUp=1\n\
                 [Gun]\nDamage=8\nROF=20\nRange=4\nProjectile=Low\nWarhead=AP\n\
                 [GunA]\nDamage=8\nROF=20\nRange=4\nProjectile=High\nWarhead=AP\n\
                 [Low]\nInviso=yes\n[High]\nInviso=yes\nAA=yes\nAG=no\n[AP]\nBullets=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_target_rules(&["GI".into()], &rules);
                session.sim.configure_gattlings(&["GI".into()], &rules);
                session
                    .sim
                    .configure_defence_gattlings(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.spins_defence_gattlings(), current);
            assert_eq!(restored.restart_mode().defence_gattlings, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_guns_that_jump() {
        assert!(SetupMode::from(MatchRules::Current).defence_turns);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GI\n[GI]\nPrimary=Gun\nROT=8\n\
                 [Gun]\nDamage=8\nROF=20\nRange=4\nProjectile=Shot\nWarhead=AP\n\
                 [Shot]\nInviso=yes\n[AP]\nBullets=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_target_rules(&["GI".into()], &rules);
        session.sim.configure_defences(&["GI".into()], &rules);
        for current in [false, true] {
            if current {
                session.sim.configure_defence_turns(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.turns_defences(), current);
            assert_eq!(restored.restart_mode().defence_turns, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_an_older_match_does_not_add_the_cannon_stages() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let root = directory.to_str().unwrap();
        let mut config = MatchConfig::default();
        config.players[0].country = Country::Yuri;
        let older_mode = SetupMode {
            defence_gattlings: false,
            ..MatchRules::Current.into()
        };
        let older = load_with_map_and_rules(
            root,
            "XMP29U2.MAP",
            7,
            StartOptions::default(),
            config.clone(),
            older_mode,
            &|| false,
        )
        .unwrap()
        .session;
        assert!(older.kinds.iter().any(|kind| kind == "YAGGUN"));
        assert!(older.kinds.iter().any(|kind| kind == "YTNK"));
        assert!(!older.sim.spins_defence_gattlings());
        // The stage table of the older match holds the tank and no cannon.
        // That is the state the starting commit wrote, so a restart must
        // reproduce it byte for byte.
        let bytes = older.sim.save_bytes().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        let stages = json["gattlings"].as_object().unwrap();
        let key = |name: &str| {
            older
                .kinds
                .iter()
                .position(|k| k == name)
                .unwrap()
                .to_string()
        };
        assert!(stages.contains_key(&key("YTNK")), "{stages:?}");
        assert!(!stages.contains_key(&key("YAGGUN")), "{stages:?}");
        let path = std::env::temp_dir().join(format!(
            "openyr-cannon-older-{}.oyrsave",
            std::process::id()
        ));
        crate::snapshot::save(&older, &path).unwrap();
        let loaded = crate::snapshot::load(root, "XMP29U2.MAP", &path).unwrap();
        let mode = loaded.restart_mode();
        assert!(!mode.defence_gattlings);
        // One flag alone changed, so the guns of this match turn.
        assert!(mode.defence_turns);
        let restarted = load_with_map_and_rules(
            root,
            "XMP29U2.MAP",
            7,
            StartOptions::default(),
            config,
            mode,
            &|| false,
        )
        .unwrap()
        .session;
        assert_eq!(restarted.sim.state_hash(), older.sim.state_hash());
        assert_eq!(restarted.sim.save_bytes().unwrap(), bytes);
    }

    #[test]
    fn restarting_keeps_vehicles_that_point_at_once() {
        assert!(SetupMode::from(MatchRules::Current).vehicle_aim);
        let rules = Rules::load(
            &yr_formats::IniFile::parse("[VehicleTypes]\n0=GI\n[GI]\nPrimary=Gun\nROT=5\n[Gun]\n"),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_measured_steering();
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_vehicle_aim(&rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.aims_vehicles(), current);
            assert_eq!(restored.restart_mode().vehicle_aim, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn a_save_with_other_weapons_without_aim_is_refused() {
        let session = |omni: Option<&str>| {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_measured_steering();
            session.sim.enable_yard_turns([]);
            if let Some(omni) = omni {
                let text = "[VehicleTypes]\n0=GI\n[GI]\nPrimary=Gun\nROT=5\n[Gun]\n";
                let ini = yr_formats::IniFile::parse(&format!("{text}{omni}"));
                let rules = Rules::load(&ini, &Default::default());
                session.sim.configure_vehicle_aim(&rules);
            }
            session
        };
        let (none, aims, omni) = (None, Some(""), Some("OmniFire=yes\n"));
        for (saved, setup, fits) in [
            (aims, aims, true),
            (omni, omni, true),
            (omni, aims, false),
            (aims, omni, false),
            // An older save has no list, and an older setup cannot tell.
            (none, omni, true),
            (omni, none, true),
        ] {
            let bytes = crate::snapshot::encode(&session(saved)).unwrap();
            let mut restored = session(setup);
            let result = crate::snapshot::restore(&mut restored, &bytes);
            assert_eq!(result.is_ok(), fits, "{saved:?} {setup:?} {result:?}");
            if let Err(error) = result {
                assert!(error.contains("without aim"), "{error}");
            }
        }
    }

    #[test]
    fn restarting_an_older_match_does_not_add_the_gun_turns() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let root = directory.to_str().unwrap();
        let mut config = MatchConfig::default();
        config.players[0].country = Country::Yuri;
        let start = |mode| {
            load_with_map_and_rules(
                root,
                "XMP29U2.MAP",
                7,
                StartOptions::default(),
                config.clone(),
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let current = SetupMode::from(MatchRules::Current);
        let older = start(SetupMode {
            defence_turns: false,
            ..current
        });
        assert!(!older.sim.turns_defences());
        // Every other rule of a new match is on, and the guns have no rate.
        let bytes = older.sim.save_bytes().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes[12..]).unwrap();
        let guns = json["defences"]["guns"].as_object().unwrap();
        assert!(guns.len() > 5);
        assert!(guns.values().all(|gun| gun.get("rot").is_none()));
        let path =
            std::env::temp_dir().join(format!("openyr-turns-older-{}.oyrsave", std::process::id()));
        crate::snapshot::save(&older, &path).unwrap();
        let mode = (crate::snapshot::load(root, "XMP29U2.MAP", &path).unwrap()).restart_mode();
        std::fs::remove_file(&path).unwrap();
        assert!(!mode.defence_turns && mode.defence_gattlings);
        let restarted = start(mode);
        assert_eq!(restarted.sim.state_hash(), older.sim.state_hash());
        assert_eq!(restarted.sim.save_bytes().unwrap(), bytes);
        assert_ne!(start(current).sim.state_hash(), older.sim.state_hash());
    }

    #[test]
    fn restarting_an_older_match_does_not_add_the_vehicle_aim() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let root = directory.to_str().unwrap();
        let start = |mode| {
            let (options, config) = (StartOptions::default(), MatchConfig::default());
            load_with_map_and_rules(root, "XMP29U2.MAP", 7, options, config, mode, &|| false)
                .unwrap()
                .session
        };
        let current = SetupMode::from(MatchRules::Current);
        let older = start(SetupMode {
            vehicle_aim: false,
            ..current
        });
        assert!(!older.sim.aims_vehicles() && older.sim.turns_defences());
        let bytes = older.sim.save_bytes().unwrap();
        let name = format!("openyr-aim-older-{}.oyrsave", std::process::id());
        let path = std::env::temp_dir().join(name);
        crate::snapshot::save(&older, &path).unwrap();
        let mode = (crate::snapshot::load(root, "XMP29U2.MAP", &path).unwrap()).restart_mode();
        std::fs::remove_file(&path).unwrap();
        assert!(!mode.vehicle_aim && mode.defence_turns);
        assert_eq!(start(mode).sim.save_bytes().unwrap(), bytes);
        let current = start(current);
        assert!(current.sim.aims_vehicles());
        // Older saves are matched to their setup by this key.
        assert_eq!(current.setup_hash, older.setup_hash);
    }

    #[test]
    fn restarting_keeps_the_saved_elite_weapons() {
        assert!(SetupMode::from(MatchRules::Current).elite_weapons);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nVeteranRatio=3.0\nVeteranCap=2\n[InfantryTypes]\n0=GI\n\
                 [GI]\nCost=200\nPrimary=Gun\nElitePrimary=GunE\n\
                 [Gun]\nDamage=8\nROF=20\nRange=4\nWarhead=AP\n\
                 [GunE]\nDamage=20\nROF=20\nRange=4\nWarhead=AP\n[AP]\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_veterancy(&["GI".into()], &rules);
        for current in [false, true] {
            if current {
                session.sim.configure_elite_weapons(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert!(restored.sim.promotes_units());
            assert_eq!(restored.sim.arms_elites(), current);
            assert_eq!(restored.restart_mode().elite_weapons, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_elite_missiles() {
        assert!(SetupMode::from(MatchRules::Current).elite_missiles);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nVeteranRatio=3.0\nVeteranCap=2\nMissileType=Missile\n\
                 MissileDamage=200\nMissileEliteDamage=250\n[InfantryTypes]\n0=GI\n\
                 [AircraftTypes]\n0=Missile\n[GI]\nCost=200\nPrimary=Gun\nElitePrimary=GunE\n\
                 Secondary=Launch\nSpawns=Missile\n[Gun]\nDamage=8\nROF=20\nRange=4\nWarhead=AP\n\
                 [GunE]\nDamage=20\nROF=20\nRange=4\nWarhead=AP\n[Launch]\nDamage=1\nROF=50\n\
                 Range=20\nSpawner=yes\nWarhead=Special\nProjectile=Order\n[Order]\nInviso=yes\n\
                 [Missile]\nMissileSpawn=yes\nSpeed=20\n[CombatDamage]\n\
                 MissileWarhead=MissileWH\nMissileEliteWarhead=MissileEWH\n\
                 [MissileWH]\nCellSpread=1.5\nPercentAtMax=.25\n\
                 [MissileEWH]\nCellSpread=3\nPercentAtMax=.5\n[AP]\n[Special]\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_launchers(&["GI".into()], &rules);
        session.sim.configure_veterancy(&["GI".into()], &rules);
        let launch = rules.weapons.get("Launch").unwrap();
        for current in [false, true] {
            session.sim.configure_elite_weapons(&["GI".into()], &rules);
            if current {
                session.sim.configure_elite_missiles(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert!(restored.sim.arms_elites());
            assert_eq!(restored.sim.arms_elite_missiles(), current);
            assert!(restored.restart_mode().elite_weapons);
            assert_eq!(restored.restart_mode().elite_missiles, current);
            let expected = if current {
                launch.source_id_for(true)
            } else {
                launch.source_id()
            };
            assert_eq!(restored.sim.missile_source(0, true, true), Some(expected));
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn a_save_from_before_elite_missiles_keeps_every_byte() {
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nVeteranRatio=3.0\nVeteranCap=2\nMissileType=Missile\n\
                 MissileDamage=200\nMissileEliteDamage=250\n[InfantryTypes]\n0=GI\n\
                 [AircraftTypes]\n0=Missile\n[GI]\nCost=200\nPrimary=Gun\nElitePrimary=GunE\n\
                 Secondary=Launch\nSpawns=Missile\n[Gun]\nDamage=8\nROF=20\nRange=4\nWarhead=AP\n\
                 [GunE]\nDamage=20\nROF=20\nRange=4\nWarhead=AP\n[Launch]\nDamage=1\nROF=50\n\
                 Range=20\nSpawner=yes\nWarhead=Special\nProjectile=Order\n[Order]\nInviso=yes\n\
                 [Missile]\nMissileSpawn=yes\nSpeed=20\n[CombatDamage]\n\
                 MissileWarhead=MissileWH\nMissileEliteWarhead=MissileEWH\n\
                 [MissileWH]\nCellSpread=1.5\nPercentAtMax=.25\n\
                 [MissileEWH]\nCellSpread=3\nPercentAtMax=.5\n[AP]\n[Special]\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        // b510ba8d wrote roster 1; pin that list so the byte hash stays exact.
        session.match_config.roster = 1;
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_veterancy(&["GI".into()], &rules);
        session.sim.configure_elite_weapons(&["GI".into()], &rules);
        let saved = crate::snapshot::encode(&session).unwrap();
        // The bytes and FNV-1a hash measured at b510ba8d for this authored
        // save, which already contains elite weapons but no elite missiles.
        assert_eq!(saved.len(), 6853);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in &saved {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        assert_eq!(hash, 0x510c_f35c_49e1_b61b);
        let mut restored = fresh("GI", 200, None);
        crate::snapshot::restore(&mut restored, &saved).unwrap();
        assert!(restored.sim.arms_elites());
        assert!(!restored.sim.arms_elite_missiles());
        assert!(restored.restart_mode().elite_weapons);
        assert!(!restored.restart_mode().elite_missiles);
        assert_eq!(
            restored.sim.missile_source(0, true, true),
            Some(rules.weapons.get("Launch").unwrap().source_id())
        );
        assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
    }

    #[test]
    fn restarting_keeps_the_saved_charge_turrets() {
        assert!(SetupMode::from(MatchRules::Current).charge_turrets);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=SREF\n[SREF]\nCost=1200\nWeaponCount=1\n\
                 Weapon1=Comet\nEliteWeapon1=SuperComet\nIsChargeTurret=yes\n\
                 [Comet]\nDamage=100\nROF=100\nRange=10\nWarhead=AP\n\
                 [SuperComet]\nDamage=150\nROF=100\nRange=10\nWarhead=AP\n[AP]\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_charge_turrets(&["SREF".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.arms_charge_turrets(), current);
            assert_eq!(restored.restart_mode().charge_turrets, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn charge_turrets_leave_the_setup_key_alone() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |charge_turrets| {
            let mode = SetupMode {
                charge_turrets,
                ..MatchRules::Current.into()
            };
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                MatchConfig::implicit(),
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let [older, current] = [false, true].map(load);
        assert!(current.kinds.iter().any(|kind| kind == "SREF"));
        assert!(current.sim.arms_charge_turrets());
        assert!(!older.sim.arms_charge_turrets());
        // Older saves are matched to their setup by this key.
        assert_eq!(current.setup_hash, older.setup_hash);
    }

    #[test]
    fn restarting_keeps_the_saved_build_limits() {
        assert!(SetupMode::from(MatchRules::Current).build_limits);
        let rules = Rules::load(
            &yr_formats::IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\nBuildLimit=1\n"),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_build_limits(&["E1".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.enforces_build_limits(), current);
            assert_eq!(restored.restart_mode().build_limits, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn build_limits_leave_the_setup_key_alone() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |build_limits| {
            let mode = SetupMode {
                build_limits,
                ..MatchRules::Current.into()
            };
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                MatchConfig::implicit(),
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let [older, current] = [false, true].map(load);
        assert!(current.sim.enforces_build_limits());
        assert!(!older.sim.enforces_build_limits());
        assert_eq!(current.setup_hash, older.setup_hash);
    }

    #[test]
    fn restarting_keeps_the_saved_split_shots() {
        assert!(SetupMode::from(MatchRules::Current).split_shots);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=SREF\n[SREF]\nPrimary=Comet\n[Comet]\nDamage=100\nROF=100\nRange=10\nProjectile=LargeCometP\nWarhead=CometWH\n[CometFragment]\nDamage=30\nRange=3\nProjectile=SmallCometP\nWarhead=CometWH\n[LargeCometP]\nInviso=yes\nShrapnelWeapon=CometFragment\nShrapnelCount=5\n[SmallCometP]\nInviso=yes\n[CometWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_split_shots(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.splits_shots(), current);
            assert_eq!(restored.restart_mode().split_shots, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_prism_support() {
        assert!(SetupMode::from(MatchRules::Current).prism_support);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Tower\n[General]\nPrismType=Tower\nPrismSupportModifier=150%\nPrismSupportMax=8\nPrismSupportDelay=45\n[Tower]\nPrimary=Shot\nSecondary=Support\n[Shot]\nDamage=100\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsLaser=yes\n[Support]\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=Dummy\nIsLaser=yes\n[BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n[Dummy]\nVerses=0%,0%,0%,0%,0%,0%,0%,0%,0%,0%,0%",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_prism_support(&["Tower".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.lends_prism_support(), current);
            assert_eq!(restored.restart_mode().prism_support, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_support_buildings() {
        assert!(SetupMode::from(MatchRules::Current).support_buildings);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nPurifierBonus=.25\n[BuildingTypes]\n0=Purifier\n[Purifier]\nOrePurifier=yes",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_support(&["Purifier".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_support(), current);
            assert_eq!(restored.restart_mode().support_buildings, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_walls() {
        assert!(SetupMode::from(MatchRules::Current).walls);
        assert_eq!(
            wall_build_ticks(100, 700_000, yr_rules::Decimal::parse("3.0")),
            189
        );
        assert_eq!(wall_build_ticks(100, 700_000, None), 63);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GAWALL\n[GAWALL]\nWall=yes\nStrength=300\nArmor=concrete\nGuardRange=5\n",
            ),
            &yr_formats::IniFile::parse(
                "[GAWALL]\nFoundation=1x1\nToOverlay=GAWALL\nDamageLevels=3\nNewTheater=yes\n",
            ),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_walls(&["GAWALL".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_walls(), current);
            assert_eq!(restored.restart_mode().walls, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn starting_units_keep_off_a_fence_whatever_its_name() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let mut fs = AssetFs::open(&directory).unwrap();
        let raw = fs.read("EB1.MMX").unwrap().to_vec();
        let mut map = MapFile::parse(&String::from_utf8_lossy(&raw)).unwrap();
        let mut ini = fs.read_ini("RULESMD.INI").unwrap();
        ini.merge_from(&map.ini);
        let overlays = yr_render::type_list(&ini, "OverlayTypes");
        let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
        // No part of this name tells the terrain that it is a wall.
        let fence = overlays.iter().position(|id| id == "CAFNCB").unwrap();
        let mut start = |map: &MapFile| {
            let session = setup(&mut fs, map, &rules, &overlays, 5).unwrap();
            (session.sim.units().iter())
                .map(|u| (u.x.to_int_floor(), u.y.to_int_floor()))
                .collect::<Vec<_>>()
        };
        let before = start(&map);
        // The map places the first two itself.
        let fenced = &before[2..5];
        for &(x, y) in fenced {
            let index = y as usize * 512 + x as usize;
            map.overlay[index] = fence.try_into().unwrap();
            map.overlay_data[index] = 0;
        }
        let after = start(&map);
        assert_eq!(after.len(), before.len());
        assert!(fenced.iter().all(|cell| !after.contains(cell)));
    }

    #[test]
    fn an_older_match_still_draws_the_walls_of_its_map() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let root = directory.to_str().unwrap();
        let load = |walls| {
            let mode = SetupMode {
                walls,
                ..MatchRules::Current.into()
            };
            let (options, config) = (StartOptions::default(), MatchConfig::default());
            load_with_map_and_rules(root, "XMP29U2.MAP", 7, options, config, mode, &|| false)
                .unwrap()
                .session
        };
        let (older, current) = (load(false), load(true));
        assert!(!older.sim.has_walls());
        assert!(older.sim.walls().is_empty());
        let drawn = |session: &Session| {
            (session.drawn_walls().into_iter())
                .map(|(cell, id, _)| (cell, id.to_owned()))
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert!(!drawn(&older).is_empty());
        assert_eq!(drawn(&older), drawn(&current));
        assert_eq!(current.drawn_walls().len(), current.sim.walls().len());
        let grid = current.sim.terrain().unwrap();
        for ((x, y), id) in drawn(&current) {
            assert!(!grid.passable(yr_sim::terrain::Loco::Foot, x, y), "{id}");
        }
        // The older match loads from its save as it was.
        let saved = crate::snapshot::encode(&older).unwrap();
        let path = std::env::temp_dir().join(format!("openyr-walls-{}", std::process::id()));
        crate::snapshot::save(&older, &path).unwrap();
        let loaded = crate::snapshot::load(root, "XMP29U2.MAP", &path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(!loaded.restart_mode().walls);
        assert_eq!(drawn(&loaded), drawn(&older));
        assert_eq!(crate::snapshot::encode(&loaded).unwrap(), saved);
    }

    #[test]
    fn installed_crushers_flatten_fences_and_only_the_fortress_takes_walls() {
        use yr_sim::terrain::Loco;
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let fs = AssetFs::open(&directory).unwrap();
        let ini = fs.read_ini("RULESMD.INI").unwrap();
        let rules = Rules::load(&ini, &fs.read_ini("ARTMD.INI").unwrap());
        let fences = ["GASAND", "CAFNCB", "CAFNCW", "CAFNCP"];
        let walls = ["GAWALL", "NAWALL", "GAFWLL", "CAKRMW"];
        let tanks = ["MTNK", "HTNK", "LTNK", "CMIN", "HARV", "AMCV"];
        let kinds: Vec<String> = (fences.iter().chain(&walls).chain(&tanks))
            .chain(&["BFRT", "FV", "E1"])
            .map(|id| id.to_string())
            .collect();
        let kind_of = |id: &str| kinds.iter().position(|k| k == id).unwrap() as u16;
        let centre = |c: u16| Fix::from_int(c.into()) + Fix::from_raw(128);
        // A closed line across the map, so nobody can drive around it.
        let gets_through = |wall: &str, unit: &str| {
            let mut sim = yr_sim::Sim::new(3);
            sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 8, 3));
            sim.set_field_timing(vec![10; kinds.len()]);
            sim.configure_walls(&kinds, &rules);
            (0..3).for_each(|y| sim.place_map_wall(3, y, kind_of(wall), 0));
            assert_eq!(sim.walls().len(), 3, "{wall}");
            sim.step(&[Command::Spawn {
                kind: kind_of(unit),
                x: centre(1),
                y: centre(1),
                loco: if unit == "E1" {
                    Loco::Foot
                } else {
                    Loco::Track
                },
                speed: Fix::from_raw(64),
                hp: 100,
                armor: 0,
                weapon: None,
            }]);
            sim.step(&[Command::Move {
                id: 1,
                x: centre(6),
                y: centre(1),
            }]);
            (0..300).for_each(|_| sim.step(&[]));
            let through = sim.units()[0].x == centre(6);
            assert_eq!(sim.wall_at((3, 1)).is_none(), through, "{unit} over {wall}");
            through
        };
        for wall in fences.iter().chain(&walls) {
            let fence = fences.contains(wall);
            for unit in tanks {
                assert_eq!(gets_through(wall, unit), fence, "{unit} over {wall}");
            }
            assert!(gets_through(wall, "BFRT"), "{wall}");
            assert!(
                !gets_through(wall, "FV") && !gets_through(wall, "E1"),
                "{wall}"
            );
            let sound = ini.value(wall, "CrushSound").unwrap_or_default();
            assert_eq!(
                sound.starts_with("WallCrush"),
                fence || *wall == "CAKRMW",
                "{wall}"
            );
        }
    }

    #[test]
    fn restarting_keeps_the_saved_tesla_charge() {
        assert!(SetupMode::from(MatchRules::Current).tesla_charge);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Coil\n[InfantryTypes]\n0=Trooper\n[Coil]\nPrimary=Bolt\nSecondary=OPBolt\nOverpowerable=yes\n[Trooper]\nPrimary=TroopBolt\nSecondary=Assault\n[Bolt]\nDamage=200\nROF=80\nRange=7\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[OPBolt]\nDamage=300\nROF=80\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[TroopBolt]\nDamage=50\nROF=60\nRange=4\nProjectile=BeamP\nWarhead=BeamWH\nIsElectricBolt=yes\n[Assault]\nDamage=10\nROF=25\nRange=1.83\nProjectile=BeamP\nWarhead=AssaultWH\nIsElectricBolt=yes\n[BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n[AssaultWH]\nElectricAssault=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_overpower(&["Coil".into(), "Trooper".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.charges_coils(), current);
            assert_eq!(restored.restart_mode().tesla_charge, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_wall_shots() {
        assert!(SetupMode::from(MatchRules::Current).wall_shots);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GAWALL\n[InfantryTypes]\n0=GI\n\
                 [GAWALL]\nWall=yes\nStrength=300\nArmor=concrete\n\
                 [GI]\nPrimary=M60\n[M60]\nDamage=15\nROF=10\nRange=4\nSpeed=100\nProjectile=InvisoLow\nWarhead=SA\n\
                 [InvisoLow]\nInviso=yes\nSubjectToWalls=yes\n\
                 [SA]\nBullets=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
            ),
            &yr_formats::IniFile::parse("[GAWALL]\nToOverlay=GAWALL\nDamageLevels=3\n"),
        );
        let mut session = fresh("GI", 200, None);
        session.kinds = vec!["GAWALL".into(), "GI".into()];
        session.sim.set_field_timing(vec![5, 0]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_walls(&session.kinds, &rules);
        for current in [false, true] {
            if current {
                session.sim.configure_wall_shots(&rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            restored.kinds = session.kinds.clone();
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.walls_stop_shots(), current);
            assert_eq!(restored.restart_mode().wall_shots, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
        // Older match rules without yard turns restart outside MatchRules::Current,
        // where setup_profile never configures walls or wall shots.
        let older = fresh("GI", 200, None);
        assert!(!older.sim.walls_stop_shots());
        assert!(older.restart_mode().rules != MatchRules::Current);
    }

    #[test]
    fn restarting_keeps_the_saved_radiation() {
        assert!(SetupMode::from(MatchRules::Current).radiation);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[Radiation]\n\
                 RadDurationMultiple=1\nRadApplicationDelay=16\nRadLevelMax=500\n\
                 RadLevelDelay=90\nRadLightDelay=90\nRadLevelFactor=0.2\n\
                 RadLightFactor=0.1\nRadTintFactor=1.0\nRadColor=0,255,0\n\
                 RadSiteWarhead=RadSite\n\
                 [Warheads]\n0=RadSite\n\
                 [RadSite]\nRadiation=yes\nVerses=100%,100%,100%,50%,10%,10%,0%,0%,0%,100%,100%\n\
                 [InfantryTypes]\n0=DESO\n\
                 [DESO]\nImmuneToRadiation=yes\nSelfHealing=yes\n",
            ),
            &yr_formats::IniFile::default(),
        );
        let mut session = fresh("DESO", 150, None);
        session.kinds = vec!["DESO".into()];
        session.sim.set_field_timing(vec![0]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_radiation(&session.kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("DESO", 150, None);
            restored.kinds = session.kinds.clone();
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_radiation(), current);
            assert_eq!(restored.restart_mode().radiation, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
        let older = fresh("DESO", 150, None);
        assert!(!older.sim.uses_radiation());
        assert!(older.restart_mode().rules != MatchRules::Current);
    }

    #[test]
    fn restarting_keeps_open_topped_and_tank_bunkers() {
        assert!(SetupMode::from(MatchRules::Current).open_topped);
        assert!(SetupMode::from(MatchRules::Current).tank_bunkers);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[CombatDamage]\nOpenToppedRangeBonus=2\nOpenToppedDamageMultiplier=1.2\n\
                 BunkerDamageMultiplier=1.3\nBunkerROFMultiplier=1.3\nBunkerWeaponRangeBonus=2\n\
                 [VehicleTypes]\n0=BFRT\n1=MTNK\n\
                 [BuildingTypes]\n0=NATBNK\n\
                 [InfantryTypes]\n0=GI\n\
                 [BFRT]\nOpenTopped=yes\nPassengers=5\nSizeLimit=2\n\
                 [MTNK]\nTurret=yes\nPrimary=Gun\n\
                 [NATBNK]\nBunker=yes\n\
                 [GI]\nSize=1\nPrimary=Gun\n\
                 [Gun]\nDamage=15\nROF=10\nRange=5\nProjectile=P\nWarhead=W\n\
                 [P]\nInviso=yes\n\
                 [W]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let kinds = vec!["BFRT".into(), "MTNK".into(), "NATBNK".into(), "GI".into()];
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_transports(&kinds, &rules);
        let transport_rules = session.sim.transport_rules().cloned();
        session.transport_rules = transport_rules.clone();
        for current in [false, true] {
            if current {
                session.sim.configure_open_topped(&kinds, &rules);
                session.sim.configure_tank_bunkers(&kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            restored.sim.set_field_timing(vec![5]);
            restored.sim.enable_yard_turns([]);
            restored.transport_rules = transport_rules.clone();
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_open_topped(), current);
            assert_eq!(restored.sim.uses_tank_bunkers(), current);
            assert_eq!(restored.restart_mode().open_topped, current);
            assert_eq!(restored.restart_mode().tank_bunkers, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_hover_and_powered_rules() {
        let mode = SetupMode::from(MatchRules::Current);
        assert!(mode.hover);
        assert!(mode.powered);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nHoverHeight=120\nHoverDampen=40%\nHoverBob=.04\n\
                 HoverBoost=150%\nHoverAcceleration=.02\nHoverBrake=.03\n\
                 [Clear]\nHover=50%\n[Water]\nHover=100%\n[Beach]\nHover=75%\n\
                 [BuildingTypes]\n0=GAROBO\n[VehicleTypes]\n0=ROBO\n\
                 [GAROBO]\nPowered=true\nTogglePower=yes\nPowersUnit=ROBO\n\
                 [ROBO]\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 PoweredUnit=yes\nAccelerates=false\n",
            ),
            &Default::default(),
        );
        let kinds = vec!["GAROBO".into(), "ROBO".into()];
        let mut session = fresh("ROBO", 600, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_hover(&kinds, &rules);
                session.sim.configure_powered(&kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("ROBO", 600, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_hover_rules(), current);
            assert_eq!(restored.sim.uses_powered_units(), current);
            assert_eq!(restored.restart_mode().hover, current);
            assert_eq!(restored.restart_mode().powered, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_vehicle_transports() {
        let mode = SetupMode::from(MatchRules::Current);
        assert!(mode.vehicle_transports);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=LCRF\n1=MTNK\n\
                 [LCRF]\nNaval=yes\nSpeedType=Hover\n\
                 Locomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 MovementZone=Amphibious\nPassengers=12\nSizeLimit=6\nSize=16\n\
                 [MTNK]\nSize=3\n",
            ),
            &Default::default(),
        );
        let kinds = vec!["LCRF".into(), "MTNK".into()];
        let mut session = fresh("LCRF", 900, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_vehicle_transports(&kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("LCRF", 900, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_vehicle_transports(), current);
            assert_eq!(restored.restart_mode().vehicle_transports, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_counts_or_their_absence() {
        assert!(SetupMode::from(MatchRules::Current).scores);
        let rules = Rules::load(
            &yr_formats::IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nCost=200\n"),
            &Default::default(),
        );
        let mut session = fresh("E1", 900, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_scores(&["E1".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("E1", 900, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.tally(PLAYER).is_some(), current);
            assert_eq!(restored.restart_mode().scores, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn hover_lift_bobs_without_changing_the_hash() {
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nHoverHeight=120\nHoverDampen=40%\nHoverBob=.04\n\
                 HoverBoost=150%\nHoverAcceleration=.02\nHoverBrake=.03\nWake=WAKE1\n\
                 [Clear]\nHover=50%\n[Water]\nHover=100%\n[Beach]\nHover=75%\n\
                 [BuildingTypes]\n0=GAROBO\n1=GAPOWR\n\
                 [VehicleTypes]\n0=ROBO\n\
                 [GAROBO]\nPowered=true\nTogglePower=yes\nPowersUnit=ROBO\nPower=-100\n\
                 [GAPOWR]\nPower=200\n\
                 [ROBO]\nSpeedType=Hover\nLocomotor={4A582742-9839-11d1-B709-00A024DDAFD1}\n\
                 PoweredUnit=yes\n",
            ),
            &Default::default(),
        );
        let kinds: Vec<String> = ["GAROBO", "GAPOWR", "ROBO"].map(Into::into).to_vec();
        let mut session = fresh("ROBO", 600, None);
        session.kinds = kinds.clone();
        session.hover_visuals = HoverVisuals::load(&rules, &kinds);
        session.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
        session.sim.set_field_timing(vec![0, 0, 5]);
        session.sim.enable_yard_turns([]);
        session.sim.configure_hover(&kinds, &rules);
        session.sim.configure_powered(&kinds, &rules);
        session.sim.step(&[
            Command::PlaceBuilding {
                kind: 1,
                x: 1,
                y: 1,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: 200,
                owner: yr_sim::OWNER_PLAYER,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: 0,
                x: 4,
                y: 1,
                w: 2,
                h: 2,
                hp: 500,
                armor: 0,
                power: -100,
                owner: yr_sim::OWNER_PLAYER,
                role: Role::Combat,
            },
            Command::Spawn {
                kind: 2,
                x: Fix::from_int(6) + Fix::from_raw(128),
                y: Fix::from_int(6) + Fix::from_raw(128),
                loco: Loco::Hover,
                speed: Fix::from_raw(256),
                hp: 180,
                armor: 4,
                weapon: None,
            },
        ]);
        let robo_id = session.sim.units().iter().find(|u| u.kind == 2).unwrap().id;
        session.step(&[Command::AssignOwner {
            id: robo_id,
            owner: yr_sim::OWNER_PLAYER,
        }]);
        assert_eq!(session.wake_anim(), Some("WAKE1"));
        let mut lifts = std::collections::BTreeSet::new();
        for _ in 0..20 {
            let hash_before = session.sim.state_hash();
            let u = session
                .sim
                .units()
                .iter()
                .find(|u| u.id == robo_id)
                .unwrap();
            let lift = session.hover_lift(u);
            assert!(lift > 0, "powered ROBO hovers above ground");
            assert_eq!(session.drawn_altitude(u), lift, "what is drawn on it");
            assert_eq!(session.sight().altitude(u), 120, "where shots strike");
            lifts.insert(lift);
            assert_eq!(
                session.sim.state_hash(),
                hash_before,
                "bobbing must not alter simulation hash"
            );
            session.step(&[]);
        }
        assert!(lifts.len() > 3, "hover bob must oscillate over time");
        // Without its centre it stands on the ground.
        let ctrl_id = session
            .sim
            .buildings()
            .iter()
            .find(|b| b.kind == 0)
            .unwrap()
            .id;
        session.step(&[Command::Destroy { id: ctrl_id }]);
        assert!(session.sim.is_deactivated(robo_id));
        let u = session
            .sim
            .units()
            .iter()
            .find(|u| u.id == robo_id)
            .unwrap();
        assert_eq!(session.hover_lift(u), 0, "deactivated ROBO drops to ground");
        assert_eq!(session.drawn_altitude(u), 0);
        assert_eq!(session.sight().altitude(u), 0);
    }

    #[test]
    fn restarting_keeps_the_saved_defence_wind_up() {
        assert!(SetupMode::from(MatchRules::Current).defence_wind_up);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Tower\n[Tower]\nPrimary=Shot\n[Shot]\nDamage=100\nROF=45\nRange=8\nProjectile=BeamP\nWarhead=BeamWH\nIsLaser=yes\n[BeamP]\nInviso=yes\n[BeamWH]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &yr_formats::IniFile::parse("[Tower]\nIsAnimDelayedFire=yes\nDelayedFireDelay=28\n"),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session
            .sim
            .configure_target_rules(&["Tower".into()], &rules);
        session.sim.configure_defences(&["Tower".into()], &rules);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_defence_wind_ups(&["Tower".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.winds_up_defences(), current);
            assert_eq!(restored.restart_mode().defence_wind_up, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_whether_depots_repair() {
        assert!(SetupMode::from(MatchRules::Current).depot_repairs);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[General]\nRepairStep=8\nURepairRate=.016\nRepairPercent=15%\n\
                 [BuildingTypes]\n0=Depot\n[Depot]\nUnitRepair=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_depots(&["Depot".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.repairs_units(), current);
            assert_eq!(restored.restart_mode().depot_repairs, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_naval_rules() {
        assert!(SetupMode::from(MatchRules::Current).naval);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Sub\n[Sub]\nNaval=yes\nUnderwater=yes\nNavalTargeting=5\nLandTargeting=1\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("Sub", 600, None);
        session.sim.set_field_timing(vec![2]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_naval(&["Sub".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("Sub", 600, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_naval_rules(), current);
            assert_eq!(restored.restart_mode().naval, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_whether_submarines_dive() {
        assert!(SetupMode::from(MatchRules::Current).diving);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Sub\n[Sub]\nUnderwater=yes\nCloakable=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("Sub", 600, None);
        session.sim.set_field_timing(vec![2]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_diving(&["Sub".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("Sub", 600, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_diving(), current);
            assert_eq!(restored.restart_mode().diving, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_fleet_rules() {
        assert!(SetupMode::from(MatchRules::Current).fleet);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Boat\n[Boat]\nNaval=yes\nOpportunityFire=yes\nPrimary=Gun\n\
                 [Gun]\nDamage=1\nOmniFire=yes\nRange=4\nROF=5\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("Boat", 600, None);
        session.sim.set_field_timing(vec![2]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_fleet(&["Boat".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("Boat", 600, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_fleet_rules(), current);
            assert_eq!(restored.restart_mode().fleet, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_where_rockets_aim() {
        assert!(SetupMode::from(MatchRules::Current).rocket_aim);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]\n0=Truck\n[AircraftTypes]\n0=Package\n\
                 [Truck]\nPrimary=Launch\nSpawns=Package\nSpawnsNumber=1\nSpawnRegenRate=25\n\
                 SpawnReloadRate=4\n[Launch]\nDamage=1\nROF=60\nRange=8\nProjectile=Shot\n\
                 Spawner=yes\nWarhead=Hit\n[Package]\nMissileSpawn=yes\nSpeed=32\n\
                 [Shot]\nInviso=yes\n[General]\nTestType=Package\nTestDamage=70\n\
                 TestPauseFrames=2\nTestTiltFrames=3\n[CombatDamage]\nTestWarhead=Hit\n\
                 [Hit]\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n",
            ),
            &Default::default(),
        );
        let kinds = ["Truck".to_string()];
        for current in [false, true] {
            let mut session = fresh("Truck", 600, None);
            session.sim.set_field_timing(vec![2]);
            session.sim.enable_yard_turns([]);
            session.sim.configure_launchers(&kinds, &rules);
            if current {
                session.sim.configure_rocket_aim(&kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("Truck", 600, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.restart_mode().rocket_aim, current);
            assert!(!restored.restart_mode().fleet);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_charges_and_bombs() {
        assert!(SetupMode::from(MatchRules::Current).demolitions);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[InfantryTypes]\n0=Seal\n[Seal]\nC4=yes\n[Warheads]\n0=Blow\n[Blow]\n\
                 [CombatDamage]\nC4Delay=.03\nC4Warhead=Blow\n",
            ),
            &yr_formats::IniFile::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_demolitions(&["Seal".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_demolitions(), current);
            assert_eq!(restored.restart_mode().demolitions, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    pub(crate) const DRONES: &str = "[VehicleTypes]\n0=Drone\n1=Tank\n[Drone]\n\
         Primary=Jump\nReselectIfLimboed=yes\nParasiteable=no\n[Tank]\n[Jump]\nDamage=20\n\
         ROF=9\nRange=2\nProjectile=P\nSpeed=30\nWarhead=Host\nLimboLaunch=yes\n[P]\nArm=0\n\
         [Host]\nParasite=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

    pub(crate) fn drones() -> Rules {
        Rules::load(
            &yr_formats::IniFile::parse(DRONES),
            &yr_formats::IniFile::default(),
        )
    }

    /// A drone and the tank beside it that it has been told to enter, with
    /// the ids 1 and 2.
    pub(crate) fn drone_and_tank(drone_side: u8, tank_side: u8) -> Session {
        let rules = drones();
        let mut session = fresh("GI", 200, None);
        session.sim = Sim::new(1);
        let kinds = ["Drone".to_string(), "Tank".to_string()];
        session.sim.configure_parasites(&kinds, &rules);
        session.kinds = kinds.to_vec();
        let spawn = |kind: u16, x| Command::Spawn {
            kind,
            x: Fix::from_int(x),
            y: Fix::from_int(5),
            loco: Loco::Track,
            speed: Fix::ZERO,
            hp: 1000,
            armor: 0,
            weapon: (kind == 0)
                .then(|| yr_sim::WeaponSpec::from_rules(&rules, "Jump"))
                .flatten(),
        };
        session.step(&[
            spawn(0, 5),
            Command::AssignOwner {
                id: 1,
                owner: drone_side,
            },
            spawn(1, 6),
            Command::AssignOwner {
                id: 2,
                owner: tank_side,
            },
        ]);
        session.step(&[Command::Attack { id: 1, target: 2 }]);
        session
    }

    #[test]
    fn restarting_keeps_the_saved_parasite_rules() {
        let mode = SetupMode::from(MatchRules::Current);
        assert!(mode.parasites && mode.attack_move_ranges);
        let rules = drones();
        let kinds = ["Drone".into()];
        for (parasites, limited) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_yard_turns([]);
            if parasites {
                session.sim.configure_parasites(&kinds, &rules);
            }
            if limited {
                session.sim.configure_attack_move_ranges(&kinds, &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_parasites(), parasites);
            assert_eq!(restored.restart_mode().parasites, parasites);
            assert_eq!(restored.sim.uses_attack_move_ranges(), limited);
            assert_eq!(restored.restart_mode().attack_move_ranges, limited);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_air_rules() {
        assert!(SetupMode::from(MatchRules::Current).air);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=Pad\n[AircraftTypes]\n0=Jet\n\
                 [Pad]\nHelipad=yes\nNumberOfDocks=4\nUnitReload=yes\n\
                 [Jet]\nAirportBound=yes\nDock=Pad\nAmmo=1\nLandable=yes\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("Jet", 150, None);
        session.kinds = vec!["Jet".into(), "Pad".into()];
        session.sim.set_field_timing(vec![2, 0]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_air(&["Jet".into(), "Pad".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            if !current {
                assert!(!saved.windows(5).any(|w| w == b"\"air\""));
            }
            let mut restored = fresh("Jet", 150, None);
            restored.kinds = vec!["Jet".into(), "Pad".into()];
            restored.sim.set_field_timing(vec![2, 0]);
            restored.sim.enable_yard_turns([]);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_air_rules(), current);
            assert_eq!(restored.restart_mode().air, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }

        // Load a real pre-planes roster-7 save (air: false, GAAIRC as Combat, no ORCA/BEAG)
        // through snapshot::load and verify restart keeps air rules off.
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            return;
        }
        let root = directory.to_str().unwrap();
        let mode = SetupMode {
            air: false,
            ..MatchRules::Current.into()
        };
        let mut config = MatchConfig {
            roster: 7,
            ..Default::default()
        };
        config.players[0].country = Country::Germany;
        let pre_air = load_with_setup(
            || AssetFs::open(&directory).map_err(|e| e.to_string()),
            "EB1.MMX",
            17,
            StartOptions::default(),
            config,
            mode,
            &|| false,
        )
        .unwrap()
        .session;
        assert!(!pre_air.sim.uses_air_rules());
        assert!(pre_air
            .buildables
            .iter()
            .all(|b| b.id != "ORCA" && b.id != "BEAG"));
        let path =
            std::env::temp_dir().join(format!("openyr-pre-air-{}.oyrsave", std::process::id()));
        crate::snapshot::save(&pre_air, &path).unwrap();
        let loaded = crate::snapshot::load(root, "EB1.MMX", &path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(!loaded.sim.uses_air_rules());
        assert!(!loaded.restart_mode().air);
        assert_eq!(loaded.match_config.roster, 7);
        assert_eq!(loaded.sim.state_hash(), pre_air.sim.state_hash());
        assert_eq!(
            crate::snapshot::encode(&loaded).unwrap(),
            crate::snapshot::encode(&pre_air).unwrap()
        );
        let restarted = load_with_map_and_rules(
            root,
            "EB1.MMX",
            loaded.seed(),
            loaded.start_options,
            loaded.match_config.clone(),
            loaded.restart_mode(),
            &|| false,
        )
        .unwrap()
        .session;
        assert!(!restarted.sim.uses_air_rules());
        assert_eq!(restarted.setup_hash, pre_air.setup_hash);
    }

    #[test]
    fn restarting_keeps_stationary_guard_rules() {
        assert!(SetupMode::from(MatchRules::Current).stationary_guards);
        let rules = Rules::load(
            &yr_formats::IniFile::parse("[VehicleTypes]\n0=Guard\n[Guard]\nCanApproachTarget=no\n"),
            &Default::default(),
        );
        for enabled in [false, true] {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_yard_turns([]);
            if enabled {
                session
                    .sim
                    .configure_stationary_guards(&["Guard".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.restart_mode().stationary_guards, enabled);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_whether_tanks_fire_on_their_way() {
        assert!(SetupMode::from(MatchRules::Current).passing_fire);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[VehicleTypes]
0=Tank
[Tank]
OpportunityFire=yes
Primary=Gun
[Gun]
Damage=1
",
            ),
            &Default::default(),
        );
        for enabled in [false, true] {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_yard_turns([]);
            if enabled {
                session.sim.configure_passing_fire(&["Tank".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.restart_mode().passing_fire, enabled);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_whether_units_guard_scatter_and_cheer() {
        assert!(SetupMode::from(MatchRules::Current).unit_orders);
        let rules = Rules::load(&Default::default(), &Default::default());
        for enabled in [false, true] {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_yard_turns([]);
            if enabled {
                session.sim.configure_unit_orders(&["GI".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.restart_mode().unit_orders, enabled);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn charges_and_bombs_leave_the_setup_key_alone() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |demolitions| {
            let mode = SetupMode {
                demolitions,
                ..MatchRules::Current.into()
            };
            let mut config = MatchConfig::default();
            config.players[0].country = Country::Russia;
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                config,
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let [older, current] = [false, true].map(load);
        assert!(current.sim.has_demolitions());
        assert!(!older.sim.has_demolitions());
        // Older saves are matched to their setup by this key.
        assert_eq!(current.setup_hash, older.setup_hash);
    }

    /// In a long game a side lives as long as it has a unit, also one that
    /// is inside an enemy vehicle.
    #[test]
    fn a_drone_inside_a_vehicle_keeps_its_side_in_a_long_game() {
        for (side, other) in [(PLAYER, ENEMY), (ENEMY, PLAYER)] {
            let mut session = drone_and_tank(side, other);
            session.match_config.short_game = false;
            session.had_enemy = true;
            for _ in 0..10 {
                session.step(&[]);
            }
            assert_eq!(session.sim.parasite_in(2), Some(1));
            assert_eq!(session.outcome, Outcome::Ongoing);
        }
    }

    const MINDS: &str = "[InfantryTypes]\n0=Yuri\n1=Man\n[Yuri]\nPrimary=Ray\n[Man]\n\
         [Ray]\nDamage=1\nROF=10\nRange=8\nProjectile=P\nWarhead=W\n[P]\nInviso=yes\n\
         [W]\nMindControl=yes\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%\n";

    fn minds() -> Rules {
        Rules::load(
            &yr_formats::IniFile::parse(MINDS),
            &yr_formats::IniFile::default(),
        )
    }

    #[test]
    fn restarting_keeps_the_saved_mind_control() {
        assert!(SetupMode::from(MatchRules::Current).mind_control);
        let rules = minds();
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_mind_control(&["Yuri".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.controls_minds(), current);
            assert_eq!(restored.restart_mode().mind_control, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    /// The side that gives the orders owns the unit, also when it is the
    /// last one of the other side.
    #[test]
    fn the_last_unit_of_a_side_under_control_ends_the_match() {
        let rules = minds();
        for (side, other, outcome) in [
            (PLAYER, ENEMY, Outcome::Won),
            (ENEMY, PLAYER, Outcome::Lost),
        ] {
            let mut session = fresh("GI", 200, None);
            session.match_config.short_game = false;
            session.had_enemy = true;
            session.sim = Sim::new(1);
            let kinds = ["Yuri".to_string(), "Man".to_string()];
            session.sim.configure_mind_control(&kinds, &rules);
            let spawn = |kind: u16, x| Command::Spawn {
                kind,
                x: Fix::from_int(x),
                y: Fix::from_int(5),
                loco: Loco::Foot,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: (kind == 0)
                    .then(|| yr_sim::WeaponSpec::from_rules(&rules, "Ray"))
                    .flatten(),
            };
            // The victim first, far away, so that both sides exist.
            session.step(&[
                spawn(1, 30),
                Command::AssignOwner {
                    id: 1,
                    owner: other,
                },
                spawn(0, 5),
                Command::AssignOwner { id: 2, owner: side },
            ]);
            assert_eq!(session.outcome, Outcome::Ongoing);
            session.step(&[Command::Attack { id: 2, target: 1 }]);
            for _ in 0..200 {
                if session.sim.mind_controller(1).is_some() {
                    break;
                }
                assert_eq!(session.outcome, Outcome::Ongoing);
                session.step(&[]);
            }
            assert_eq!(session.sim.mind_controller(1), Some(2));
            assert_eq!(session.outcome, outcome);
        }
    }

    #[test]
    fn mind_control_leaves_the_setup_key_alone() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |mind_control| {
            let mode = SetupMode {
                mind_control,
                ..MatchRules::Current.into()
            };
            let mut config = MatchConfig::default();
            config.players[0].country = Country::Yuri;
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                config,
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let [older, current] = [false, true].map(load);
        assert!(current.sim.controls_minds());
        assert!(!older.sim.controls_minds());
        // Older saves are matched to their setup by this key.
        assert_eq!(current.setup_hash, older.setup_hash);
        // A Yuri Prime of an older match cannot deploy.
        let kind = |s: &Session| {
            let i = s.kinds.iter().position(|k| k == "YURIPR").unwrap();
            s.supports_deployment(i as u16)
        };
        assert_eq!((kind(&older), kind(&current)), (false, true));
    }

    #[test]
    fn restarting_keeps_the_saved_suicide_rules() {
        let current = SetupMode::from(MatchRules::Current);
        assert!(current.suicide_rules && current.ground_fire);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[InfantryTypes]\n0=Bomber\n[Bomber]\nPrimary=Bomb\nCanPassiveAquire=no\nCanRetaliate=no\n\
                 [Bomb]\nDamage=225\nROF=10\nRange=1.5\nProjectile=Invis\nWarhead=Boom\nSuicide=yes\n\
                 [Invis]\nInviso=yes\n[Boom]\nCellSpread=2\nPercentAtMax=.5\nVerses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &yr_formats::IniFile::default(),
        );
        for (suicide, ground_fire) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut session = fresh("GI", 200, None);
            session.sim.set_field_timing(vec![5]);
            session.sim.enable_yard_turns([]);
            if ground_fire {
                session.sim.enable_ground_fire();
            }
            if suicide {
                session.sim.configure_suicides(&["Bomber".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_suicide_rules(), suicide);
            assert_eq!(restored.sim.uses_ground_fire(), ground_fire);
            assert_eq!(restored.restart_mode().suicide_rules, suicide);
            assert_eq!(restored.restart_mode().ground_fire, ground_fire);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn split_shots_leave_the_setup_key_alone() {
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |split_shots| {
            let mode = SetupMode {
                split_shots,
                ..MatchRules::Current.into()
            };
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                MatchConfig::implicit(),
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let [older, current] = [false, true].map(load);
        assert!(current.sim.splits_shots());
        assert!(!older.sim.splits_shots());
        // Older saves are matched to their setup by this key.
        assert_eq!(current.setup_hash, older.setup_hash);
    }

    #[test]
    fn stuck_structures_leave_the_setup_key_alone_and_restart_keeps_them() {
        assert!(SetupMode::from(MatchRules::Current).stuck_structures);
        let directory = crate::retail_directory();
        if !directory.is_dir() {
            eprintln!("skip: retail install not present");
            return;
        }
        let load = |base_defences, stuck_structures| {
            let mode = SetupMode {
                base_defences,
                stuck_structures,
                ..MatchRules::Current.into()
            };
            load_with_setup(
                || AssetFs::open(&directory).map_err(|e| e.to_string()),
                "EB1.MMX",
                11,
                StartOptions::default(),
                MatchConfig::default(),
                mode,
                &|| false,
            )
            .unwrap()
            .session
        };
        let mut keys = Vec::new();
        for (base_defences, stuck_structures) in [(true, false), (false, true), (true, true)] {
            let mut session = load(base_defences, stuck_structures);
            assert_eq!(session.sim.plans_base_defences(), base_defences);
            assert_eq!(session.sim.gives_up_stuck_structures(), stuck_structures);
            for _ in 0..60 {
                session.step(&[]);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            assert_eq!(
                String::from_utf8_lossy(&saved).contains("\"stuck_builds\""),
                stuck_structures
            );
            for host_stuck in [false, true] {
                let mut restored = load(base_defences, host_stuck);
                crate::snapshot::restore(&mut restored, &saved).unwrap();
                assert_eq!(restored.sim.gives_up_stuck_structures(), stuck_structures);
                assert_eq!(restored.restart_mode().stuck_structures, stuck_structures);
                assert_eq!(restored.restart_mode().base_defences, base_defences);
                assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
            }
            keys.push((session.setup_hash, session.kinds.clone()));
        }
        assert_eq!(keys[0], keys[2]);
    }

    #[test]
    fn reachable_ore_leaves_the_setup_key_alone_and_restart_keeps_it() {
        assert!(SetupMode::from(MatchRules::Current).reachable_ore);
        let load = |reachable_ore| {
            let mode = SetupMode {
                reachable_ore,
                ..MatchRules::Current.into()
            };
            let directory = crate::retail_directory();
            if !directory.is_dir() {
                return None;
            }
            Some(
                load_with_setup(
                    || AssetFs::open(&directory).map_err(|e| e.to_string()),
                    "EB1.MMX",
                    11,
                    StartOptions::default(),
                    MatchConfig::default(),
                    mode,
                    &|| false,
                )
                .unwrap()
                .session,
            )
        };
        let (Some(mut current), Some(mut older)) = (load(true), load(false)) else {
            eprintln!("skip: retail install not present");
            return;
        };
        assert!(current.sim.uses_reachable_ore());
        assert!(!older.sim.uses_reachable_ore());
        assert_eq!(current.setup_hash, older.setup_hash);
        for _ in 0..60 {
            current.step(&[]);
            older.step(&[]);
        }
        let saved = crate::snapshot::encode(&current).unwrap();
        assert!(String::from_utf8_lossy(&saved).contains("\"reachable_ore\":true"));
        let older_saved = crate::snapshot::encode(&older).unwrap();
        assert!(!String::from_utf8_lossy(&older_saved).contains("reachable_ore"));
        crate::snapshot::restore(&mut older, &saved).unwrap();
        assert!(older.sim.uses_reachable_ore());
        assert!(older.restart_mode().reachable_ore);
        assert_eq!(crate::snapshot::encode(&older).unwrap(), saved);
    }

    #[test]
    fn restarting_keeps_the_saved_nearest_refinery_rule() {
        assert!(SetupMode::from(MatchRules::Current).nearest_refinery);
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.enable_nearest_refinery();
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.uses_nearest_refinery(), current);
            assert_eq!(restored.restart_mode().nearest_refinery, current);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_explosion_profile() {
        assert!(SetupMode::from(MatchRules::Current).explosions);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=BARREL\n[BARREL]\nExplodes=yes\nDeathWeapon=Burst\n\
                 [Burst]\nDamage=80\nWarhead=Boom\n[Boom]\nCellSpread=2\nPercentAtMax=.5\n\
                 Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session.sim.configure_explosions(&["BARREL".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.explodes_on_death(), current);
            assert_eq!(restored.restart_mode().explosions, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn restarting_keeps_the_saved_powers_profile() {
        for yard in [false, true] {
            for profile in [None, Some(false), Some(true)] {
                let mut session = fresh("GI", 200, None);
                if yard {
                    session.sim.set_field_timing(vec![5]);
                    session.sim.enable_yard_turns([]);
                }
                if let Some(enabled) = profile {
                    session
                        .sim
                        .configure_powers(&[], &Rules::default(), enabled);
                }
                let saved = crate::snapshot::encode(&session).unwrap();
                let mut restored = fresh("GI", 200, None);
                crate::snapshot::restore(&mut restored, &saved).unwrap();
                assert_eq!(restored.restart_mode().powers, profile);
                assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
            }
        }
    }

    #[test]
    fn restarting_keeps_the_saved_force_shield_profile() {
        assert!(SetupMode::from(MatchRules::Current).force_shield);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GATECH\n[GATECH]\nSuperWeapon=ForceShieldSpecial\n\
                 [ForceShieldSpecial]\nType=ForceShield\nRechargeTime=5\nIsPowered=true\n\
                 [General]\nForceShieldRadius=4\nForceShieldDuration=500\n\
                 ForceShieldBlackoutDuration=1000\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        for current in [false, true] {
            if current {
                session
                    .sim
                    .configure_force_shield(&["GATECH".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.force_shield_enabled(), current);
            assert_eq!(restored.restart_mode().force_shield, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn superweapons_off_survives_a_save_and_a_restart() {
        assert!(SetupMode::from(MatchRules::Current).force_shield);
        assert!(
            !SetupMode::from(MatchRules::Current)
                .with_superweapons(false)
                .force_shield
        );
        // A match started with the shield off has no table, so its save
        // and its restart mode both stay off.
        let mut session = fresh("GI", 200, None);
        session.sim.set_field_timing(vec![5]);
        let saved = crate::snapshot::encode(&session).unwrap();
        let mut restored = fresh("GI", 200, None);
        crate::snapshot::restore(&mut restored, &saved).unwrap();
        assert!(!restored.sim.force_shield_enabled());
        assert!(!restored.restart_mode().force_shield);
        assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        // An old save made before the choice existed encodes the same
        // after a restore, because its config defaults the choice on and
        // omits it again.
        assert!(restored.match_config.superweapons);
    }

    #[test]
    fn restarting_keeps_the_saved_vision_rules() {
        assert!(SetupMode::from(MatchRules::Current).vision);
        let rules = Rules::load(
            &yr_formats::IniFile::parse(
                "[BuildingTypes]\n0=GASPYSAT\n[GASPYSAT]\nSpySat=yes\nSight=5\n",
            ),
            &Default::default(),
        );
        let mut session = fresh("GI", 200, None);
        session.sim.set_terrain(TerrainGrid::new(0, 0, 8, 8));
        session.sim.set_field_timing(vec![5]);
        session.sim.enable_yard_turns([]);
        session.sim.enable_exploration_with_geometry(
            vec![5],
            yr_sim::exploration::SightGeometry::BuildingOrigin,
        );
        for current in [false, true] {
            if current {
                session.sim.configure_vision(&["GASPYSAT".into()], &rules);
            }
            let saved = crate::snapshot::encode(&session).unwrap();
            let mut restored = fresh("GI", 200, None);
            crate::snapshot::restore(&mut restored, &saved).unwrap();
            assert_eq!(restored.sim.has_vision(), current);
            assert_eq!(restored.restart_mode().vision, current);
            assert_eq!(crate::snapshot::encode(&restored).unwrap(), saved);
        }
    }

    #[test]
    fn map_unit_identity_is_reconstructed_presentation_only() {
        let mut session = fresh("GI", 200, None);
        session.sim.step(&[Command::Spawn {
            kind: 0,
            x: Fix::ONE,
            y: Fix::ONE,
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        }]);
        let before = crate::snapshot::encode(&session).unwrap();
        let setup = session.setup_hash;
        session
            .map_unit_houses
            .insert(1, (0, "FixtureHouse".into()));
        assert_eq!(
            session.map_unit_house(&session.sim.units()[0]),
            Some("FixtureHouse")
        );
        let mut wrong_kind = session.sim.units()[0].clone();
        wrong_kind.kind = 1;
        assert_eq!(session.map_unit_house(&wrong_kind), None);
        assert_eq!(crate::snapshot::encode(&session).unwrap(), before);
        assert_eq!(session.setup_hash, setup);
        session.map_unit_houses.clear();
        assert_eq!(crate::snapshot::encode(&session).unwrap(), before);
        println!("Original map-house identity changes neither encoded match bytes nor setup keys, and rejects mismatched unit kinds.");
    }

    #[test]
    fn map_unit_facing_old_match_compatibility_is_explicit() {
        let make = |facing: Option<u8>| {
            let mut session = fresh("GI", 200, None);
            let mut commands = vec![Command::Spawn {
                kind: 0,
                x: Fix::from_int(2),
                y: Fix::from_int(3),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            }];
            if let Some(facing) = facing {
                commands.push(Command::SetMapUnitFacing { id: 1, facing });
            }
            session.sim.step(&commands);
            session.setup_hash =
                setup_fingerprint(&session.sim, &session.buildables, &session.kinds, &[]).unwrap();
            session
        };
        let old = make(None);
        assert_eq!(old.sim.units()[0].facing, 128);
        let bytes = crate::snapshot::encode(&old).unwrap();
        let mut unchanged = make(Some(128));
        crate::snapshot::restore(&mut unchanged, &bytes).unwrap();
        assert_eq!(crate::snapshot::encode(&unchanged).unwrap(), bytes);
        let mut changed = make(Some(0));
        let before = crate::snapshot::encode(&changed).unwrap();
        assert!(crate::snapshot::restore(&mut changed, &bytes)
            .unwrap_err()
            .contains("map, rules or engine setup"));
        assert_eq!(crate::snapshot::encode(&changed).unwrap(), before);
        let raw = old.sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&raw).unwrap();
        assert_eq!(restored.units()[0].facing, 128);
        assert_eq!(restored.save_bytes().unwrap(), raw);
        let mut current = make(Some(128));
        let mut control = make(None);
        current.sim.step(&[Command::SetMapUnitFacing {
            id: u32::MAX,
            facing: 0,
        }]);
        control.sim.step(&[]);
        assert_eq!(
            current.sim.save_bytes().unwrap(),
            control.sim.save_bytes().unwrap()
        );
        println!("Facing compatibility: ordinary spawns stay 128; unchanged setup accepts old bytes, changed setup rejects without mutation; raw old heading remains 128 and missing-id initialization is a no-op.");
    }

    #[test]
    fn map_unit_health_save_compatibility_preserves_unaffected_matches() {
        let make = |corrected, health: u16| {
            let mut session = fresh("GI", 200, None);
            let mut commands = vec![Command::Spawn {
                kind: 0,
                x: Fix::from_int(2),
                y: Fix::from_int(3),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            }];
            if corrected {
                commands.push(Command::SetMapUnitHealth { id: 1, health });
            }
            session.sim.step(&commands);
            session.setup_hash =
                setup_fingerprint(&session.sim, &session.buildables, &session.kinds, &[]).unwrap();
            session
        };
        let old = make(false, 128);
        let bytes = crate::snapshot::encode(&old).unwrap();
        let mut unaffected = make(true, 256);
        crate::snapshot::restore(&mut unaffected, &bytes).unwrap();
        assert_eq!(crate::snapshot::encode(&unaffected).unwrap(), bytes);
        let mut affected = make(true, 128);
        let before = crate::snapshot::encode(&affected).unwrap();
        assert!(crate::snapshot::restore(&mut affected, &bytes)
            .unwrap_err()
            .contains("map, rules or engine setup"));
        assert_eq!(crate::snapshot::encode(&affected).unwrap(), before);
        let raw = old.sim.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&raw).unwrap().save_bytes().unwrap(),
            raw
        );
        assert_eq!(
            (old.sim.units()[0].hp, old.sim.units()[0].max_hp),
            (100, 100)
        );
        println!("Unit-health compatibility: unaffected prior matches accepted exactly; affected setup keys reject without replacement; old raw 100/100 unit snapshots remain unchanged.");
    }

    #[test]
    fn map_health_setup_change_rejects_affected_matches_without_rewriting() {
        let make = |corrected, health: u16| {
            let mut session = fresh("GI", 200, None);
            let hp = 100 * i64::from(health.max(1)) / 256;
            let spec = BuildingSpec {
                w: 1,
                h: 1,
                hp: 100,
                armor: 0,
                power: 0,
                role: Role::Combat,
                adjacent: 0,
                base_normal: true,
                free_unit: None,
                slaves: None,
                water_bound: false,
            };
            session.sim.step(&[if corrected {
                Command::PlaceMapBuilding {
                    kind: 0,
                    x: 2,
                    y: 3,
                    spec,
                    health,
                    owner: NEUTRAL,
                }
            } else {
                Command::PlaceBuilding {
                    kind: 0,
                    x: 2,
                    y: 3,
                    w: 1,
                    h: 1,
                    hp,
                    armor: 0,
                    power: 0,
                    owner: NEUTRAL,
                    role: Role::Combat,
                }
            }]);
            session.setup_hash =
                setup_fingerprint(&session.sim, &session.buildables, &session.kinds, &[]).unwrap();
            session
        };
        let prior_full = crate::snapshot::encode(&make(false, 256u16)).unwrap();
        let mut current_full = make(true, 256);
        crate::snapshot::restore(&mut current_full, &prior_full).unwrap();
        assert_eq!(crate::snapshot::encode(&current_full).unwrap(), prior_full);

        let prior_half = make(false, 128);
        let bytes = crate::snapshot::encode(&prior_half).unwrap();
        let mut current_half = make(true, 128);
        let before = crate::snapshot::encode(&current_half).unwrap();
        assert!(crate::snapshot::restore(&mut current_half, &bytes)
            .unwrap_err()
            .contains("map, rules or engine setup"));
        assert_eq!(crate::snapshot::encode(&current_half).unwrap(), before);
        // Raw snapshots retain exactly what was saved, including the old maximum.
        let old_sim = prior_half.sim.save_bytes().unwrap();
        let restored = Sim::from_save_bytes(&old_sim).unwrap();
        assert_eq!(
            (restored.buildings()[0].hp, restored.buildings()[0].max_hp),
            (50, 50)
        );
        assert_eq!(restored.save_bytes().unwrap(), old_sim);
        println!("Map-health compatibility: full-health old match accepted byte-for-byte; affected old match rejected without replacement; raw old sim retains 50/50 without migration.");
    }

    #[test]
    fn saved_map_metadata_preserves_legacy_payload_and_gameplay_hashes() {
        let mut original = fresh("GI", 200, None);
        original.start_options.shared_forces = false;
        original.match_config = MatchConfig::implicit();
        let legacy = crate::snapshot::encode(&original).unwrap();
        let state_hash = original.sim.state_hash();
        let setup_hash = original.setup_hash;
        original.source_map = Some("XMP29U2.MAP".into());
        let named = crate::snapshot::encode(&original).unwrap();
        assert_eq!(original.sim.state_hash(), state_hash);
        assert_eq!(original.setup_hash, setup_hash);
        assert_eq!(&legacy[12..37], &named[12..37]);
        assert_eq!(&legacy[37..], &named[39 + "XMP29U2.MAP".len()..]);
        let mut restored = fresh("GI", 200, None);
        crate::snapshot::restore(&mut restored, &legacy).unwrap();
        assert_eq!(crate::snapshot::encode(&restored).unwrap(), legacy);
        crate::snapshot::restore(&mut restored, &named).unwrap();
        assert_eq!(crate::snapshot::encode(&restored).unwrap(), named);
    }

    #[test]
    fn localized_labels_and_new_cameos_load_but_changed_gameplay_rejects() {
        let original = fresh("GI", 200, None);
        let bytes = crate::snapshot::encode(&original).unwrap();
        let mut localized = fresh("Localized infantry", 200, Some((1, 1, vec![255; 4])));
        localized.buildables[0].category = BuildCategory::Vehicles;
        localized.setup_hash =
            setup_fingerprint(&localized.sim, &localized.buildables, &localized.kinds, &[])
                .unwrap();
        crate::snapshot::restore(&mut localized, &bytes)
            .expect("presentation changes are compatible");
        assert_eq!(original.sim.state_hash(), localized.sim.state_hash());
        assert_eq!(localized.buildables[0].name, "Localized infantry");
        let mut rebalanced = fresh("GI", 250, None);
        assert!(crate::snapshot::restore(&mut rebalanced, &bytes)
            .unwrap_err()
            .contains("map, rules or engine setup"));
    }

    #[test]
    fn cropped_cameos_keep_sidebar_pixels_and_save_bytes() {
        let authored_cameo = |width, height, x, y| {
            let mut bytes = Vec::new();
            for field in [0u16, width, height, 1, x, y, 5, 3] {
                bytes.extend(field.to_le_bytes());
            }
            bytes.extend(1u32.to_le_bytes());
            bytes.extend([0; 8]);
            bytes.extend(32u32.to_le_bytes());
            bytes.extend([1, 0, 2, 1, 2, 2, 1, 0, 2, 1, 1, 2, 1, 2, 1]);
            bytes
        };
        let mut colors = [0; 768];
        colors[3..9].copy_from_slice(&[10, 20, 30, 1, 2, 3]);
        let palette = yr_formats::Palette::parse(&colors).unwrap();
        let bytes = authored_cameo(64, 50, 57, 46);
        let indices = yr_formats::ShpFile::parse(&bytes)
            .unwrap()
            .decode_frame_canvas(0)
            .unwrap();
        let full = indices
            .into_iter()
            .flat_map(|i| if i == 0 { [0; 4] } else { palette.rgba(i) })
            .collect();
        let crop = decode_cameo(&bytes, &palette, &|| false).unwrap();
        assert_eq!((crop.0, crop.1, crop.2.len()), (60, 48, 11_520));
        let bottom_row = (47 * 60 + 57) * 4;
        assert_eq!(
            &crop.2[bottom_row..],
            &[4, 8, 12, 255, 40, 81, 121, 255, 0, 0, 0, 0],
        );
        let outside =
            decode_cameo(&authored_cameo(4096, 4096, 4000, 4000), &palette, &|| false).unwrap();
        assert_eq!(outside, (60, 48, vec![0; 11_520]));

        let original = fresh("GI", 200, Some((64, 50, full)));
        let mut cropped = fresh("GI", 200, Some(crop));
        let draw = |session| {
            let mut frame = vec![0; 640 * 480 * 4];
            crate::sidebar::draw(&mut frame, 640, 480, session, BuildCategory::Infantry, None);
            frame
        };
        let expected = draw(&original);
        let (slot_x, slot_y) = crate::sidebar::slot_origin(640, 0);
        let icon = ((slot_y as usize + 46) * 640 + slot_x as usize + 57) * 4;
        assert_ne!(&expected[icon..icon + 4], &expected[icon + 4..icon + 8]);
        assert_eq!(draw(&cropped), expected);
        let save = crate::snapshot::encode(&original).unwrap();
        assert_eq!(crate::snapshot::encode(&cropped).unwrap(), save);
        crate::snapshot::restore(&mut cropped, &save).unwrap();
        assert_eq!(crate::snapshot::encode(&cropped).unwrap(), save);
        println!("Cameo cache limited to 11,520 RGBA bytes for a 4096x4096 canvas. Sidebar pixels and complete save bytes match the full-canvas path.");
    }

    #[test]
    fn sparse_terrain_changes_setup_keys_and_rejects_old_rectangular_matches() {
        let make = |sparse| {
            let mut session = fresh("GI", 200, None);
            session.sim.set_terrain(if sparse {
                TerrainGrid::from_tiles(0, 0, 2, 2, [(1, 1, 0, 13, 0)].into_iter())
            } else {
                TerrainGrid::new(0, 0, 2, 2)
            });
            session.setup_hash =
                setup_fingerprint(&session.sim, &session.buildables, &session.kinds, &[]).unwrap();
            session
        };
        let permissive = make(false);
        let mut current = make(true);
        assert_ne!(current.setup_hash, permissive.setup_hash);
        let before = current.sim.state_hash();
        assert!(crate::snapshot::restore(
            &mut current,
            &crate::snapshot::encode(&permissive).unwrap()
        )
        .is_err());
        assert_eq!(current.sim.state_hash(), before);
        let mut restored = make(true);
        crate::snapshot::restore(&mut restored, &crate::snapshot::encode(&current).unwrap())
            .unwrap();
        assert_eq!(restored.sim.state_hash(), before);
        assert!(restored.sim.terrain().unwrap().cell(0, 0).is_none());
    }

    #[test]
    fn setup_free_cells_skip_sparse_holes() {
        let grid = TerrainGrid::from_tiles(0, 0, 4, 4, [(2, 2, 0, 13, 0)].into_iter());
        assert_eq!(
            free_cell(&grid, Loco::Track, (1, 1), &Sim::new(42), &[]),
            Some((2, 2))
        );
        assert_eq!(
            free_cell(&grid, Loco::Fly, (1, 1), &Sim::new(42), &[(2, 2)]),
            None
        );
    }

    #[test]
    fn building_tab_uses_buildcat_instead_of_weapon_or_power() {
        let ini = yr_formats::IniFile::parse("[BuildingTypes]\n0=TOWER\n1=POWER\n2=UNKNOWN\n[TOWER]\nBuildCat=cOmBaT\n[POWER]\nBuildCat=Power\n[UNKNOWN]\nPrimary=Gun\n");
        let rules = Rules::load(&ini, &yr_formats::IniFile::default());
        assert_eq!(
            BuildCategory::from_techno(rules.techno("TOWER").unwrap()),
            BuildCategory::Defences
        );
        assert_eq!(
            BuildCategory::from_techno(rules.techno("POWER").unwrap()),
            BuildCategory::Structures
        );
        assert_eq!(
            BuildCategory::from_techno(rules.techno("UNKNOWN").unwrap()),
            BuildCategory::Structures
        );
    }
}

#[cfg(test)]
mod allied_bombard_session {
    use super::*;

    fn rules(body: &str) -> Rules {
        Rules::load(
            &yr_formats::IniFile::parse(body),
            &yr_formats::IniFile::parse(""),
        )
    }

    fn aimd(members: &str, script: &str, weights: &str) -> yr_rules::AiData {
        yr_rules::AiData::load(&yr_formats::IniFile::parse(&format!(
            "\
[TaskForces]
0=TF
[ScriptTypes]
0=SCR
[TeamTypes]
0={id}
[AITriggerTypes]
TRIG=Allied Bombard - E1,{id},<all>,8,1,GATECH,0100,{weights}
[{id}]
Name=Allied Bombard - E1
Max=1
Script=SCR
TaskForce=TF
[TF]
Name=2 Prism Tanks
{members}
[SCR]
Name=General Base Defense Attack
{script}
",
            id = BOMBARD_TEAM_ID,
        )))
    }

    fn general() -> &'static str {
        "\
[General]
AISafeDistance=6
AITriggerSuccessWeightDelta=20
AITriggerFailureWeightDelta=-50
AITriggerTrackRecordCoefficient=1
[VehicleTypes]
0=SREF
[SREF]
Strength=150
"
    }

    #[test]
    fn allied_bombard_session_arms_the_script_and_skips_walls() {
        let parsed = rules(&format!(
            "{}\
[BuildingTypes]
0=GAWALL
1=GATECH
[GAWALL]
BaseNormal=no
Wall=yes
[GATECH]
BaseNormal=no
",
            general()
        ));
        let ai = aimd(
            "0=2,SREF",
            "0=0,7",
            "50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        let mut kinds = vec!["KEEP".into()];
        let team = allied_bombard_team(&ai, &parsed, &mut kinds).expect("armed");
        assert_eq!(kinds[0], "KEEP");
        assert!(kinds.iter().any(|id| id == "SREF"));
        assert!(kinds.iter().any(|id| id == "GATECH"));
        assert!(!kinds.iter().any(|id| id == "GAWALL"));
        assert_eq!(
            team.trigger_weight(),
            Some((yr_rules::Decimal::from_int(50), 0, 0))
        );

        let gate = kinds.iter().position(|id| id == "GATECH").unwrap() as u16;
        let tank = kinds.iter().position(|id| id == "SREF").unwrap() as u16;
        let mut sim = Sim::new(3);
        let mut ai_player = yr_sim::ai::SkirmishAi::new(ENEMY, PLAYER, Vec::new());
        ai_player.set_attack_team(team);
        sim.set_ai(Some(ai_player));
        let wall_id = sim.next_id_peek();
        let gate_id = wall_id + 1;
        let first = gate_id + 1;
        let second = first + 1;
        sim.step(&[
            Command::PlaceBuilding {
                kind: 9,
                x: 12,
                y: 10,
                w: 1,
                h: 1,
                hp: 200,
                armor: 0,
                power: 0,
                owner: PLAYER,
                role: Role::Combat,
            },
            Command::PlaceBuilding {
                kind: gate,
                x: 20,
                y: 10,
                w: 2,
                h: 2,
                hp: 400,
                armor: 0,
                power: 0,
                owner: PLAYER,
                role: Role::Combat,
            },
            Command::Spawn {
                kind: tank,
                x: Fix::from_int(8) + Fix::from_raw(128),
                y: Fix::from_int(10) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::from_int(1),
                hp: 150,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: first,
                owner: ENEMY,
            },
            Command::Spawn {
                kind: tank,
                x: Fix::from_int(9) + Fix::from_raw(128),
                y: Fix::from_int(10) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::from_int(1),
                hp: 150,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: second,
                owner: ENEMY,
            },
        ]);
        let armed = sim.ai().unwrap().attack_team().unwrap();
        assert_eq!(armed.member_ids(), &[first, second]);
        assert_eq!(armed.step_index(), 0);
        assert_eq!(sim.ai().unwrap().groups_sent(), 0);
        for id in [first, second] {
            assert_eq!(
                sim.units()
                    .iter()
                    .find(|unit| unit.id == id)
                    .unwrap()
                    .attack,
                Some(gate_id)
            );
        }
        let saved = sim.save_bytes().unwrap();
        assert_eq!(
            Sim::from_save_bytes(&saved).unwrap().save_bytes().unwrap(),
            saved
        );
        println!(
            "Allied Bombard armed at weight 50, ignored the nearer wall {wall_id}, and attacked defense {gate_id}."
        );
    }

    #[test]
    fn allied_bombard_session_rejects_hostile_shapes_without_growing_kinds() {
        let body = format!(
            "{}\
[BuildingTypes]
0=GATECH
[GATECH]
BaseNormal=no
",
            general()
        );
        let parsed = rules(&body);
        let mut kinds = vec!["KEEP".into()];
        let wide = aimd(
            "0=21,SREF",
            "0=54,0",
            "50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        assert!(allied_bombard_team(&wide, &parsed, &mut kinds).is_none());
        let huge = aimd(
            "0=999999,SREF",
            "0=54,0",
            "50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        assert!(allied_bombard_team(&huge, &parsed, &mut kinds).is_none());
        let far = rules(&body.replace("AISafeDistance=6", "AISafeDistance=65"));
        let near = rules(&body.replace("AISafeDistance=6", "AISafeDistance=0"));
        let ok = aimd(
            "0=2,SREF",
            "0=54,0",
            "50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        assert!(allied_bombard_team(&ok, &far, &mut kinds).is_none());
        assert!(allied_bombard_team(&ok, &near, &mut kinds).is_none());
        // The loader keeps the retail id. A different display name must not arm.
        let renamed_ai = yr_rules::AiData::load(&yr_formats::IniFile::parse(&format!(
            "\
[TaskForces]
0=TF
[ScriptTypes]
0=SCR
[TeamTypes]
0={id}
[{id}]
Name=Not Bombard
Max=1
Script=SCR
TaskForce=TF
[TF]
0=2,SREF
[SCR]
0=54,0
",
            id = BOMBARD_TEAM_ID,
        )));
        assert!(allied_bombard_team(&renamed_ai, &parsed, &mut kinds).is_none());
        let inverted = aimd(
            "0=2,SREF",
            "0=54,0",
            "50.000000,50.000000,10.000000,1,0,1,0,<none>,0,0,0",
        );
        let team = allied_bombard_team(&inverted, &parsed, &mut kinds).expect("script still arms");
        assert!(team.trigger_weight().is_none());
        assert_eq!(kinds, ["KEEP", "SREF", "GATECH"]);
        println!("Hostile counts, distances and a renamed team left the kind table unchanged until a valid script armed.");
    }

    #[test]
    fn allied_bombard_session_caps_defense_kinds_at_thirty_two() {
        let mut body = format!("{}\n[BuildingTypes]\n", general());
        for index in 0..33 {
            body.push_str(&format!("{index}=D{index:02}\n"));
        }
        for index in 0..33 {
            body.push_str(&format!("[D{index:02}]\nBaseNormal=no\n"));
        }
        let parsed = rules(&body);
        let ai = aimd(
            "0=2,SREF",
            "0=0,7",
            "nope,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        let mut kinds = Vec::new();
        let team = allied_bombard_team(&ai, &parsed, &mut kinds).expect("capped list still arms");
        assert!(team.trigger_weight().is_none());
        assert!(kinds.iter().any(|id| id == "D00"));
        assert!(kinds.iter().any(|id| id == "D31"));
        assert!(!kinds.iter().any(|id| id == "D32"));
        let mut sim = Sim::new(1);
        let mut ai_player = yr_sim::ai::SkirmishAi::new(ENEMY, PLAYER, Vec::new());
        ai_player.set_attack_team(team);
        sim.set_ai(Some(ai_player));
        let building = sim.next_id_peek();
        let first = building + 1;
        let second = first + 1;
        sim.step(&[
            Command::PlaceBuilding {
                kind: 400,
                x: 4,
                y: 4,
                w: 1,
                h: 1,
                hp: 100,
                armor: 0,
                power: 0,
                owner: PLAYER,
                role: Role::Combat,
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(2) + Fix::from_raw(128),
                y: Fix::from_int(4) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: first,
                owner: ENEMY,
            },
            Command::Spawn {
                kind: 0,
                x: Fix::from_int(3) + Fix::from_raw(128),
                y: Fix::from_int(4) + Fix::from_raw(128),
                loco: Loco::Track,
                speed: Fix::ONE,
                hp: 100,
                armor: 0,
                weapon: None,
            },
            Command::AssignOwner {
                id: second,
                owner: ENEMY,
            },
        ]);
        let armed = sim.ai().unwrap().attack_team().unwrap();
        assert_eq!(armed.step_index(), 1, "the 33rd defense is not a quarry");
        assert!(sim
            .units()
            .iter()
            .filter(|unit| unit.owner == ENEMY)
            .all(|unit| unit.attack.is_none()));
        println!("Defense list stopped at 32. Building D32 was not interned and was not attacked.");
    }

    fn slot(id: &str, factory: Factory, prerequisite: &[&str], product: Product) -> Buildable {
        Buildable {
            id: id.to_string(),
            name: id.to_string(),
            category: BuildCategory::Structures,
            factory,
            cost: 100,
            ticks: 10,
            cameo: None,
            prerequisite: prerequisite
                .iter()
                .map(|token| (*token).to_string())
                .collect(),
            prerequisite_override: Vec::new(),
            product,
        }
    }

    fn plain_unit() -> Product {
        Product::Unit(UnitSpec {
            loco: Loco::Track,
            speed: Fix::from_raw(128),
            hp: 100,
            armor: 0,
            weapon: None,
            role: Role::Combat,
        })
    }

    fn plain_building() -> Product {
        Product::Building(BuildingSpec {
            w: 2,
            h: 2,
            hp: 500,
            armor: 0,
            power: 0,
            role: Role::Combat,
            adjacent: 2,
            base_normal: true,
            free_unit: None,
            slaves: None,
            water_bound: false,
        })
    }

    #[test]
    fn allied_bombard_session_offers_radar_lab_and_prism_tank_without_new_kinds() {
        let parsed = rules(
            "\
[General]
AISafeDistance=6
AITriggerSuccessWeightDelta=20
AITriggerFailureWeightDelta=-50
AITriggerTrackRecordCoefficient=1
PrerequisiteRadar=GAAIRC,AMRADR
PrerequisitePower=GAPOWR
PrerequisiteProc=GAREFN
[VehicleTypes]
0=SREF
1=MTNK
[BuildingTypes]
0=GAWEAP
1=GAPOWR
2=GAREFN
3=GAPILE
4=GACNST
5=AMRADR
6=GATECH
[GAWEAP]
Prerequisite=PROC,GAPILE,GACNST
Factory=UnitType
[GAPOWR]
Prerequisite=GACNST
[GAREFN]
Prerequisite=POWER,GACNST
[GAPILE]
Prerequisite=GACNST
[GACNST]
ConstructionYard=yes
[AMRADR]
Prerequisite=GAREFN,GACNST
[GATECH]
Prerequisite=GAWEAP,RADAR,GACNST
[SREF]
Prerequisite=GAWEAP,GATECH
Strength=150
[MTNK]
Strength=300
",
        );
        let ai = aimd(
            "0=2,SREF",
            "0=54,0",
            "50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0",
        );
        let mut kinds = [
            "MTNK", "E1", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE", "GACNST", "AMRADR", "GATECH",
            "SREF",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        let before = kinds.clone();
        let team = allied_bombard_team(&ai, &parsed, &mut kinds).expect("armed");
        assert_eq!(kinds, before, "the kind table stays on the fingerprint");
        let catalog = vec![
            slot("MTNK", Factory::Vehicle, &["GAWEAP"], plain_unit()),
            slot(
                "GAWEAP",
                Factory::Building,
                &["PROC", "GAPILE", "GACNST"],
                plain_building(),
            ),
            slot("GAPOWR", Factory::Building, &["GACNST"], plain_building()),
            slot(
                "GAREFN",
                Factory::Building,
                &["POWER", "GACNST"],
                plain_building(),
            ),
            slot("GAPILE", Factory::Building, &["GACNST"], plain_building()),
            slot(
                "AMRADR",
                Factory::Building,
                &["GAREFN", "GACNST"],
                plain_building(),
            ),
            slot(
                "GATECH",
                Factory::Building,
                &["GAWEAP", "RADAR", "GACNST"],
                plain_building(),
            ),
            slot(
                "SREF",
                Factory::Vehicle,
                &["GAWEAP", "GATECH"],
                plain_unit(),
            ),
        ];
        let mut controller = yr_sim::ai::SkirmishAi::new(ENEMY, PLAYER, Vec::new());
        for id in ["MTNK", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE"] {
            let buildable = catalog.iter().find(|slot| slot.id == id).unwrap();
            let kind = kinds.iter().position(|known| known == id).unwrap() as u16;
            controller.offer_build(ai_choice(buildable, kind, &parsed, &mut kinds, &[]));
        }
        assert_eq!(kinds, before);
        supply_team_builds(&mut controller, &team, &catalog, &parsed, &kinds);
        assert_eq!(kinds, before);
        let names: Vec<_> = controller
            .offered()
            .map(|(_, kind)| kinds[usize::from(kind)].clone())
            .collect();
        assert_eq!(
            names,
            ["MTNK", "GAPOWR", "GAREFN", "GAWEAP", "GAPILE", "AMRADR", "GATECH", "SREF"]
        );
        println!(
            "Allied Bombard offered AMRADR, GATECH and SREF after the generic list. The kind table stayed at {} entries.",
            kinds.len()
        );
    }
}
