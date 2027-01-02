//! Live-object sprites for the window: retail art for sim units and
//! buildings, decoded once per (type, frame, house colour) into RGBA
//! with straight alpha. Shadows are kept as half-alpha black so the
//! blitter halves whatever terrain lies underneath, matching the static
//! map renderer's shadow pass.

pub use crate::buildings::{
    has_powered_loop, BuildingAnimation, BunkerWalls, ConstructionClip, PlacementClip,
    RepairAnimation, WindUpClip,
};
use crate::buildings::{BuildingArt, Layer, Overlay, TurretArt};
use crate::check_render_cancel;
use std::collections::{HashMap, HashSet, VecDeque};
use yr_assets::{AssetFs, Theater};
use yr_formats::{IniFile, MapFile, Palette, ShpFile};
use yr_rules::{Rules, TechnoKind};

#[cfg(test)]
mod cache_tests;
mod charge;
#[cfg(test)]
mod charge_tests;
mod decoded_cache;
mod model_cache;
mod passenger;
#[cfg(test)]
mod turret_tests;
use decoded_cache::DecodedCache;

/// Alpha value marking a shadow pixel (darken the destination by half).
pub const SHADOW_ALPHA: u8 = 128;

/// Presentation state sampled after a simulation tick. These clocks do
/// not change the simulation or advance when the window redraws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InfantryAnimation {
    pub stance: Option<yr_sim::InfantryPhase>,
    pub moving: bool,
    /// Ticks since movement started or stopped.
    pub elapsed: u64,
    /// Ticks since the most recent shot, if one has been observed.
    pub since_shot: Option<u64>,
    /// Ticks since this soldier was called on to cheer.
    pub since_cheer: Option<u64>,
}

/// Ticks a stationary unit stands before the next idle gesture.
/// `gamemd.exe` does not store 90 in the sequence delay table. The
/// gesture itself uses that table. This gap is only the wait between them.
const IDLE_WAIT_TICKS: u64 = 90;

/// Logic ticks between frames for one infantry sequence.
///
/// `gamemd.exe` reads the low byte at `0x7eaf7f + index * 4` when a
/// sequence starts (`0x51da27`) and stores it as the timer duration at
/// object `+0x108`. The names are the table at `0x8255c8`. A zero
/// duration is a single held frame. Walk is 6, FireUp is 3, Idle1 is 1,
/// Idle2 and Die1 are 3, Die2 is 1.
fn sequence_delay(name: &str) -> u64 {
    match name {
        "Deploy" | "Undeploy" | "DeployedFire" => 1,
        "Walk" => 6,
        // No delay of `Cheer` has been read yet, so it goes at the pace of
        // the slower idle gesture.
        "FireUp" | "Idle2" | "Die1" | "Cheer" => 3,
        "Down" | "Crawl" | "Up" | "FireProne" | "Idle1" | "Die2" => 1,
        _ => 0,
    }
}
const MAX_BUILDING_DEFINITIONS: usize = 128;

#[derive(Debug, Clone, Copy)]
struct Sequence {
    start: usize,
    count: usize,
    stride: usize,
    delay: u64,
}

impl Sequence {
    fn parse(value: &str, delay: u64) -> Option<Self> {
        let mut fields = value.split(',').map(str::trim);
        let start = fields.next()?.parse().ok()?;
        let count = fields.next()?.parse().ok()?;
        let stride = fields.next()?.parse().ok()?;
        (count > 0).then_some(Self {
            start,
            count,
            stride,
            delay,
        })
    }

    fn frame(self, facing: usize, elapsed: u64, body_frames: usize) -> Option<usize> {
        // Check the whole sequence, including every facing, before using
        // any of it. Malformed INI values must never select a shadow.
        let end = self
            .start
            .checked_add(self.stride.checked_mul(7)?)?
            .checked_add(self.count)?;
        if end > body_frames {
            return None;
        }
        let phase = elapsed.checked_div(self.delay).unwrap_or(0) % self.count as u64;
        self.start
            .checked_add(self.stride.checked_mul(facing)?)?
            .checked_add(phase as usize)
    }

    fn duration(self) -> u64 {
        (self.count as u64).saturating_mul(self.delay)
    }

    fn once(self, facing: usize, elapsed: u64, body_frames: usize) -> Option<usize> {
        (elapsed < self.duration())
            .then(|| self.frame(facing, elapsed, body_frames))
            .flatten()
    }
}

pub(crate) struct InfantrySequences {
    body_frames: usize,
    ready: Option<Sequence>,
    walk: Option<Sequence>,
    fire: Option<Sequence>,
    deploy: Option<Sequence>,
    deployed: Option<Sequence>,
    deployed_fire: Option<Sequence>,
    pack: Option<Sequence>,
    idle: [Option<Sequence>; 2],
    cheer: Option<Sequence>,
    death: [Option<Sequence>; 2],
}

impl InfantrySequences {
    fn frame(&self, octant: u8, animation: InfantryAnimation) -> usize {
        let facing = infantry_stand_frame(octant);
        let ready = self
            .ready
            .and_then(|s| s.frame(facing, 0, self.body_frames))
            .unwrap_or(if facing < self.body_frames { facing } else { 0 });
        if let Some(phase) = animation.stance {
            use yr_sim::InfantryPhase::*;
            let once = |seq: Option<Sequence>, age| seq?.once(facing, age, self.body_frames);
            return match phase {
                Deploying(t) => once(self.deploy, u64::from(t)),
                Packing(t) => once(self.pack, u64::from(t)),
                Deployed => animation
                    .since_shot
                    .and_then(|age| once(self.deployed_fire, age))
                    .or_else(|| self.deployed?.frame(facing, 0, self.body_frames)),
            }
            .unwrap_or(ready);
        }
        let (sequence, elapsed) = if animation.moving {
            (self.walk, animation.elapsed)
        } else if let Some(age) = animation
            .since_shot
            .filter(|age| self.fire.is_some_and(|s| *age < s.duration()))
        {
            (self.fire, age)
        } else if let Some(age) = animation
            .since_cheer
            .filter(|age| self.cheer.is_some_and(|s| *age < s.duration()))
        {
            (self.cheer, age)
        } else {
            // Play the two non-directional idle gestures occasionally,
            // returning to the current facing between gestures.
            let cycle = animation.elapsed / IDLE_WAIT_TICKS;
            let age = animation.elapsed % IDLE_WAIT_TICKS;
            let idle = self.idle[(cycle % 2) as usize];
            if cycle == 0 || !idle.is_some_and(|s| age < s.duration()) {
                return ready;
            }
            (idle, age)
        };
        sequence
            .and_then(|s| s.frame(facing, elapsed, self.body_frames))
            .unwrap_or(ready)
    }
}

pub(crate) fn load_infantry_sequences(
    vfs: &AssetFs,
    rules: &Rules,
    art_ini: &IniFile,
    cancelled: &dyn Fn() -> bool,
) -> Result<HashMap<String, InfantrySequences>, String> {
    let mut infantry = HashMap::new();
    for t in rules.infantry.iter() {
        check_render_cancel(cancelled)?;
        let Some(section) = t.art.as_ref().and_then(|a| art_ini.section(&a.section)) else {
            continue;
        };
        let Some(sequence) = section.get("Sequence").and_then(|s| art_ini.section(s)) else {
            continue;
        };
        let Some(shp) = vfs
            .read(&format!("{}.SHP", t.image))
            .and_then(|b| ShpFile::parse(b).ok())
        else {
            continue;
        };
        if shp.width == 0
            || shp.height == 0
            || shp.width > 256
            || shp.height > 256
            || shp.frames.len() > 4096
            || shp.frames.len() % 2 != 0
        {
            continue;
        }
        let read = |key| {
            sequence
                .get(key)
                .and_then(|value| Sequence::parse(value, sequence_delay(key)))
        };
        infantry.insert(
            t.id.to_ascii_uppercase(),
            InfantrySequences {
                body_frames: shp.frames.len() / 2,
                ready: read("Ready"),
                walk: read("Walk"),
                fire: read("FireUp"),
                deploy: read("Deploy"),
                deployed: read("Deployed"),
                deployed_fire: read("DeployedFire"),
                pack: read("Undeploy"),
                idle: [read("Idle1"), read("Idle2")],
                cheer: read("Cheer"),
                death: [read("Die1"), read("Die2")],
            },
        );
    }
    Ok(infantry)
}

pub(crate) fn standing_frame(sequences: Option<&InfantrySequences>, facing: u8) -> usize {
    let octant = screen_octant(facing);
    sequences.map_or_else(
        || infantry_stand_frame(octant),
        |s| s.frame(octant, InfantryAnimation::default()),
    )
}

/// Match/background eligibility uses the same native unit files and direction
/// frames as live decoding. Check once per map type, before omitting baked art.
pub(crate) fn map_unit_kinds(
    vfs: &AssetFs,
    rules: &Rules,
    infantry: &HashMap<String, InfantrySequences>,
    map: &MapFile,
    cancelled: &dyn Fn() -> bool,
) -> Result<HashSet<String>, String> {
    let mut kinds = HashSet::new();
    for obj in map.units.iter().chain(&map.infantry).chain(&map.aircraft) {
        check_render_cancel(cancelled)?;
        kinds.insert(obj.kind.to_ascii_uppercase());
    }
    let is_live = |id: &str| {
        let Some(t) = rules.techno(id) else {
            return false;
        };
        if t.kind == TechnoKind::Building {
            return false;
        }
        if t.art.as_ref().is_some_and(|a| a.voxel) {
            let Some(model) = crate::voxels::VoxelModel::load(vfs, &t.image.to_ascii_uppercase())
            else {
                return false;
            };
            return model.fits_unit_sprite();
        }
        // Theater-only unit files are not yet resolved by the live SHP path.
        if t.art.as_ref().is_some_and(|a| a.theater) {
            return false;
        }
        let Some(shp) = vfs
            .read(&format!("{}.SHP", t.image))
            .and_then(|data| ShpFile::parse(data).ok())
        else {
            return false;
        };
        if shp.width == 0
            || shp.height == 0
            || shp.width > 512
            || shp.height > 512
            || shp.frames.is_empty()
            || shp.frames.len() > 4096
        {
            return false;
        }
        (0..8).all(|octant| {
            let requested = standing_frame(infantry.get(id), octant * 32);
            let frame = if requested < shp.frames.len() / 2 {
                requested
            } else {
                0
            };
            shp.decode_frame_canvas(frame).is_ok()
                && (shp.frames.len() < 2
                    || shp
                        .decode_frame_canvas(frame + shp.frames.len() / 2)
                        .is_ok())
        })
    };
    let mut live = HashSet::new();
    for id in kinds {
        check_render_cancel(cancelled)?;
        if is_live(&id) {
            live.insert(id);
        }
    }
    Ok(live)
}

/// One decoded object image in native (scale 1) pixels.
pub struct Sprite {
    pub w: u32,
    pub h: u32,
    /// RGBA8; alpha 0 is clear, [`SHADOW_ALPHA`] is a ground shadow.
    /// Other alpha values are body coverage; voxel antialiasing reserves 128.
    pub rgba: Vec<u8>,
    /// Sprite pixel that sits on the object's anchor: the cell centre for
    /// units, the centre of the top-left footprint cell for buildings.
    pub ax: i32,
    pub ay: i32,
}

/// A sheet keeps its canvas between frames. A projected model is cropped
/// to the current pose, so only its ground anchor is stable across turns.
#[derive(Clone, Copy)]
pub enum SpriteCanvas<'a> {
    Sheet(&'a Sprite),
    Projected(&'a Sprite),
}

impl<'a> From<&'a Sprite> for SpriteCanvas<'a> {
    fn from(sprite: &'a Sprite) -> Self {
        Self::Sheet(sprite)
    }
}

/// Ground art is drawn before every object's body. Body and active
/// overlays remain together in the building's footprint order.
pub struct BuildingSprites<'a> {
    pub bib: Option<&'a Sprite>,
    pub layers: Vec<&'a Sprite>,
    /// The first layer above a vehicle on the factory ramp or a repair dock.
    pub roof_start: Option<usize>,
    /// Index in `layers` of a projected voxel turret, if any.
    pub turret_index: Option<usize>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TurretSpriteKey {
    anim: String,
    image: String,
    facing: u8,
    remap: [u8; 3],
    offset: (i32, i32),
    light_level: Option<u16>,
    tint: Option<[u8; 3]>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct LayerKey {
    light_level: Option<u16>,
    file: String,
    frame: usize,
    shadow: bool,
    remap: [u8; 3],
    offset: (i32, i32),
    tint: Option<[u8; 3]>,
    /// Painted with the colours of the ground.
    ground: bool,
}

/// How a voxel model stands. See [`UnitAppearance`] for the tilts.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Pose {
    heading: u8,
    tilt: [i8; 2],
    shadow_tilt: [i8; 2],
    turret: Option<u8>,
    /// Leptons below the surface of the water.
    sunk: u16,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum SpriteFrame {
    Shp(usize),
    Voxel {
        pose: Pose,
        variant: model_cache::ModelVariant,
        poses: Vec<usize>,
    },
}

/// Without house colours the picture holds only the shadow.
type SpriteKey = (String, SpriteFrame, Option<[u8; 3]>, Option<u16>);

/// Art available before a map structure becomes a live contact.
#[derive(Clone, Copy)]
pub struct MapStructure {
    pub color: [u8; 3],
    pub idle_extent: (u32, u32),
}

/// Reload ticks left and the reload length for a charge turret's models.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChargeReload {
    pub left: u32,
    pub reload: u32,
}

/// Visible unit type and the first passenger already inside it.
#[derive(Clone, Copy)]
pub struct UnitAppearance<'a> {
    pub kind: &'a str,
    pub empty_rack: bool,
    pub passenger: Option<&'a str>,
    /// Horizontal tilt vector in map axes, in units of 1/256 radian.
    pub tilt: [i8; 2],
    /// Ground slope tilt for the projected shadow, in units of 1/256 radian.
    pub shadow_tilt: [i8; 2],
    /// Absolute bearing for separate turret and barrel parts.
    pub turret: Option<u8>,
    /// Present when the simulation has a reload for this unit.
    pub charge: Option<ChargeReload>,
}

/// Lazily decoded sprites for one map's theater.
pub struct SpriteBank {
    vfs: AssetFs,
    rules: Rules,
    rules_ini: IniFile,
    art_ini: IniFile,
    theater: Theater,
    unit_pal: Palette,
    ground_pal: Palette,
    houses: crate::colours::HouseRamps,
    lights: crate::lighting::ObjectLights,
    infantry: HashMap<String, InfantrySequences>,
    cache: DecodedCache<SpriteKey>,
    voxels: model_cache::ModelCache,
    passenger_art: passenger::PassengerArt,
    charge_art: charge::ChargeArt,
    buildings: HashMap<String, Option<BuildingArt>>,
    building_order: VecDeque<String>,
    wall_files: HashMap<String, Option<String>>,
    map_structures: HashMap<(String, u16, u16), MapStructure>,
    map_unit_kinds: HashSet<String>,
    layers: DecodedCache<LayerKey>,
    turrets: DecodedCache<TurretSpriteKey>,
    effects: crate::effects::Effects,
    projectiles: crate::projectiles::Projectiles,
}

/// Read the same bounded list when recording a lost building and rendering it.
/// Repeated names retain their weight in the selection.
pub fn building_explosion_names(list: &str) -> impl Iterator<Item = &str> {
    list.split(',')
        .take(32)
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.len() <= 64)
}

impl SpriteBank {
    /// Open the install and resolve the map's theater and rules (map INI
    /// overrides merged, as in game).
    pub fn open(gamedir: &str, map_name: &str) -> Result<SpriteBank, String> {
        Self::open_with_cancel(gamedir, map_name, &|| false)
    }

    /// Prepare the live sprite bank with cancellation between object art checks.
    pub fn open_with_cancel(
        gamedir: &str,
        map_name: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SpriteBank, String> {
        let (vfs, map) = crate::load_map_with_cancel(gamedir, map_name, cancelled)?;
        Self::from_parsed_map_with_cancel(vfs, &map, cancelled)
    }

    /// Prepare live art using an already loaded map and asset catalog.
    pub fn from_parsed_map_with_cancel(
        mut vfs: AssetFs,
        map: &MapFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SpriteBank, String> {
        check_render_cancel(cancelled)?;
        let theater = Theater::from_map_name(&map.theater)
            .ok_or_else(|| format!("unknown theater {}", map.theater))?;
        if vfs.theater() != Some(theater) {
            vfs.set_theater_with_cancel(theater, cancelled)
                .map_err(|error| error.to_string())?;
        }
        let pal = vfs
            .read(theater.palette())
            .and_then(Palette::parse)
            .ok_or("theater palette not found")?;
        let unit_pal = vfs
            .read(theater.unit_palette())
            .and_then(Palette::parse)
            .unwrap_or_else(|| pal.clone());
        let rules_ini = vfs
            .read_ini_with_cancel("RULESMD.INI", cancelled)?
            .ok_or("rulesmd.ini not found")?
            .merge_with_cancel(&map.ini, cancelled)
            .map_err(|error| error.to_string())?;
        let art_ini = vfs
            .read_ini_with_cancel("ARTMD.INI", cancelled)?
            .ok_or("artmd.ini not found")?;
        let rules = Rules::load_with_cancel(&rules_ini, &art_ini, cancelled)?;
        // Map-house identity is presentation metadata. Session intentionally
        // groups pre-placed structures under the neutral simulation owner.
        let mut map_structures = HashMap::new();
        for obj in &map.structures {
            check_render_cancel(cancelled)?;
            if crate::hidden_structure(&rules_ini, obj) {
                continue;
            }
            if let Some(art) = crate::live_building_art(&vfs, &rules, &art_ini, &obj.kind, theater)
            {
                map_structures.insert(
                    (obj.kind.to_ascii_uppercase(), obj.x, obj.y),
                    MapStructure {
                        color: crate::house_color(&rules_ini, &obj.owner),
                        idle_extent: art.idle_extent(),
                    },
                );
            }
        }
        let infantry = load_infantry_sequences(&vfs, &rules, &art_ini, cancelled)?;
        let map_unit_kinds = map_unit_kinds(&vfs, &rules, &infantry, map, cancelled)?;
        check_render_cancel(cancelled)?;
        Ok(SpriteBank {
            passenger_art: passenger::PassengerArt::load(&rules, &rules_ini, cancelled)?,
            charge_art: charge::ChargeArt::load(&rules, &rules_ini, cancelled)?,
            vfs,
            rules,
            houses: crate::colours::HouseRamps::from_rules(&rules_ini),
            lights: crate::lighting::ObjectLights::for_map(map, &rules_ini, cancelled)?,
            rules_ini,
            art_ini,
            theater,
            unit_pal,
            ground_pal: pal,
            infantry,
            cache: DecodedCache::for_headings(),
            voxels: Default::default(),
            buildings: HashMap::new(),
            building_order: VecDeque::new(),
            wall_files: HashMap::new(),
            map_structures,
            map_unit_kinds,
            layers: DecodedCache::default(),
            turrets: DecodedCache::for_headings(),
            effects: Default::default(),
            projectiles: Default::default(),
        })
    }

    /// This map type passed the shared live-art preflight.
    pub fn supports_map_unit(&self, kind: &str) -> bool {
        self.map_unit_kinds.contains(&kind.to_ascii_uppercase())
    }

    /// RGB house colour of a rules house/country section (`Color=`).
    pub fn house_color(&self, house: &str) -> [u8; 3] {
        crate::house_color(&self.rules_ini, house)
    }

    /// Original map-house colour for a pre-placed structure, without adding
    /// house names or rendering state to the simulation/save format.
    pub fn map_structure_color(&self, kind: &str, cell: (u16, u16)) -> Option<[u8; 3]> {
        self.map_structure(kind, cell).map(|s| s.color)
    }

    pub fn map_structure(&self, kind: &str, cell: (u16, u16)) -> Option<MapStructure> {
        self.map_structures
            .get(&(kind.to_ascii_uppercase(), cell.0, cell.1))
            .copied()
    }

    /// Occupant effects use building art offsets, in pixels from the building anchor.
    pub fn occupant_effect(
        &self,
        building: &str,
        infantry: &str,
        slot: u8,
    ) -> Option<(String, (i16, i16))> {
        let weapon = self
            .rules_ini
            .value(infantry, "OccupyWeapon")
            .or_else(|| self.rules_ini.value(infantry, "Primary"))?;
        self.window_flash(building, weapon, slot)
    }

    /// The same for a weapon the caller has already chosen.
    pub fn window_flash(
        &self,
        building: &str,
        weapon: &str,
        slot: u8,
    ) -> Option<(String, (i16, i16))> {
        let clip = self.rules_ini.value(weapon, "OccupantAnim")?.trim();
        Some((clip.to_owned(), self.occupant_offset(building, slot)?))
    }

    /// Native pixels from the building anchor, even for weapons without a flash.
    pub fn occupant_offset(&self, building: &str, slot: u8) -> Option<(i16, i16)> {
        let image = &self.rules.techno(building)?.image;
        let pair = self.art_ini.value(image, &format!("MuzzleFlash{slot}"))?;
        let (x, y) = pair.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }

    pub fn muzzle_effect(&self, kind: &str, facing: u8) -> Option<String> {
        self.muzzle_effect_for_mode(kind, facing, None, false)
    }

    pub fn muzzle_effect_for_mode(
        &self,
        kind: &str,
        facing: u8,
        mode: Option<u8>,
        secondary: bool,
    ) -> Option<String> {
        let weapon = match mode {
            None if secondary => self.rules_ini.value(kind, "Secondary")?,
            Some(mode) => self
                .rules_ini
                .value(kind, &format!("Weapon{}", u16::from(mode) + 1))?,
            None => self.rules_ini.value(kind, "Primary")?,
        };
        self.weapon_flash(weapon, facing)
    }

    /// The muzzle clip of a weapon the caller has already chosen.
    pub fn weapon_flash(&self, weapon: &str, facing: u8) -> Option<String> {
        let names: Vec<_> = self
            .rules_ini
            .value(weapon, "Anim")?
            .split(',')
            .map(str::trim)
            .take(9)
            .collect();
        let index = if names.len() == 8 {
            usize::from(screen_octant(facing))
        } else {
            0
        };
        names
            .get(index)
            .filter(|n| !n.is_empty())
            .map(|n| n.to_string())
    }

    pub fn destruction_effect(&self, kind: &str) -> Option<String> {
        self.rules_ini
            .value(kind, "Explosion")?
            .split(',')
            .next()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
    }

    /// Impact animation for a type's `Explodes=yes` `DeathWeapon`, when its
    /// warhead declares an `AnimList=`.
    pub fn death_weapon_effect(&self, kind: &str) -> Option<String> {
        let t = self.rules.techno(kind)?;
        if t.explodes != Some(true) {
            return None;
        }
        let weapon = self.rules.weapons.get(t.death_weapon.as_deref()?)?;
        let damage = weapon.damage.filter(|&d| d > 0)?;
        let scaled = t
            .death_weapon_damage_modifier
            .unwrap_or(yr_rules::Decimal::ONE)
            .mul_int(damage);
        if scaled <= 0 {
            return None;
        }
        let warhead = self.rules_ini.section(weapon.impact_warhead()?)?;
        crate::effects::impact_name(warhead, scaled)
    }

    /// Keep each playable entry, including repeated names used as weights.
    pub fn building_explosions(&mut self, kind: &str) -> Vec<String> {
        let Some(list) = self.rules_ini.value(kind, "Explosion") else {
            return Vec::new();
        };
        let mut clips: Vec<_> = building_explosion_names(list).map(str::to_owned).collect();
        clips.retain(|name| self.effect_alive(name, 0));
        clips
    }

    /// Resolve the actual fired weapon, never the victim's type or current owner.
    pub fn impact_effect(&self, source: u64, damage: i64) -> Option<String> {
        crate::effects::impact_name(self.fired_warhead(source)?, damage)
    }

    fn fired_warhead(&self, source: u64) -> Option<&yr_formats::IniSection> {
        fired_warhead_section(&self.rules, &self.rules_ini, source)
    }

    /// Resolve supported death selectors from the actual lethal weapon.
    pub fn infantry_death_sequence(&mut self, kind: &str, source: u64) -> Option<u8> {
        let sequence = self.fired_warhead(source)?.get("InfDeath")?.parse().ok()?;
        self.infantry_death_alive(kind, sequence, 0)
            .then_some(sequence)
    }

    fn special_infantry_death(&self, kind: &str, sequence: u8) -> Option<&str> {
        // Explicit retail selectors choose generic human death art.
        // Non-human death behavior is separate.
        if self.rules.techno(kind)?.kind != TechnoKind::Infantry
            || self.rules_ini.section(kind)?.get_bool("NotHuman") == Some(true)
        {
            return None;
        }
        match sequence {
            3 => self.rules_ini.section("General")?.get("InfantryExplode"),
            4 => self.rules_ini.section("General")?.get("FlamingInfantry"),
            5 => Some("ELECTRO"),
            6 => self.rules_ini.section("General")?.get("InfantryHeadPop"),
            7 => Some("NUKEDIE"),
            8 => self.rules_ini.section("General")?.get("InfantryVirus"),
            9 => self.rules_ini.section("General")?.get("InfantryMutate"),
            10 => self.rules_ini.section("General")?.get("InfantryBrute"),
            _ => None,
        }
    }

    fn infantry_death_frame(
        &self,
        kind: &str,
        sequence: u8,
        facing: u8,
        age: u64,
    ) -> Option<usize> {
        let index = usize::from(sequence.checked_sub(1)?);
        let data = self.infantry.get(&kind.to_ascii_uppercase())?;
        data.death.get(index).copied().flatten()?.once(
            infantry_stand_frame(screen_octant(facing)),
            age,
            data.body_frames,
        )
    }

    pub fn infantry_death_alive(&mut self, kind: &str, sequence: u8, age: u64) -> bool {
        if let Some(name) = self
            .special_infantry_death(kind, sequence)
            .map(str::to_owned)
        {
            self.effect_alive(&name, age)
        } else {
            self.infantry_death_frame(kind, sequence, 0, age).is_some()
        }
    }

    /// Ordinary body/shadow art uses house color; special art uses ANIM.PAL.
    pub fn get_infantry_death(
        &mut self,
        kind: &str,
        sequence: u8,
        facing: u8,
        remap: [u8; 3],
        age: u64,
    ) -> Option<&Sprite> {
        if let Some(name) = self
            .special_infantry_death(kind, sequence)
            .map(str::to_owned)
        {
            return self.get_effect(&name, age);
        }
        let frame = self.infantry_death_frame(kind, sequence, facing, age)?;
        self.cached_sheet(kind.to_ascii_uppercase(), frame, Some(remap), None)
    }

    pub fn effect_alive(&mut self, name: &str, ticks: u64) -> bool {
        self.effects.alive(&self.vfs, &self.art_ini, name, ticks)
    }

    /// Configured `[General] ForceShieldInvokeAnim` name, if present.
    pub fn force_shield_invoke_anim(&self) -> Option<&str> {
        self.rules.globals.force_shield_invoke_anim.as_deref()
    }

    /// A frame of a clip that plays until its cause ends.
    pub fn get_lasting_effect(&mut self, name: &str, ticks: u64) -> Option<&Sprite> {
        self.effects.lasting(&self.vfs, &self.art_ini, name, ticks)
    }

    pub fn get_window_effect(&mut self, name: &str, ticks: u64) -> Option<&Sprite> {
        self.effects.window(&self.vfs, &self.art_ini, name, ticks)
    }

    pub fn get_effect(&mut self, name: &str, ticks: u64) -> Option<&Sprite> {
        self.effects.get(&self.vfs, &self.art_ini, name, ticks)
    }

    /// Initial vehicle-only subset of explicit damage particle systems.
    pub fn damage_smoke(
        &mut self,
        kind: &str,
        hp: i64,
        max_hp: i64,
    ) -> Option<crate::DamageSmokeSpec> {
        if self.rules.techno(kind)?.kind != TechnoKind::Vehicle {
            return None;
        }
        let spec = crate::effects::damage_smoke_spec(&self.rules_ini, kind, hp, max_hp)?;
        self.damage_smoke_alive(&spec.particle, 0).then_some(spec)
    }

    pub fn damage_smoke_alive(&mut self, particle: &str, age: u64) -> bool {
        self.effects
            .smoke_alive(&self.vfs, &self.rules_ini, particle, age)
    }

    pub fn get_damage_smoke(&mut self, particle: &str, age: u64) -> Option<&Sprite> {
        self.effects
            .smoke(&self.vfs, &self.rules_ini, particle, age)
    }

    /// Static projectile art from the retained fired weapon identity.
    pub fn get_projectile(&mut self, source: u64) -> Option<&Sprite> {
        self.get_projectile_directed(source, None)
    }

    /// Optional explicit trail data follows the saved fired weapon identity.
    pub fn projectile_line_trail(&self, source: u64) -> Option<crate::LineTrail> {
        crate::LineTrail::load(self.projectile_art(source)?)
    }

    /// Optional particle art resolves independently of supported body classes.
    pub fn projectile_trailer(&self, source: u64) -> Option<crate::ProjectileTrailer> {
        crate::ProjectileTrailer::load(self.projectile_art(source)?)
    }

    fn projectile_art(&self, source: u64) -> Option<&yr_formats::IniSection> {
        let (weapon, _) = self.rules.weapon_for_source(source)?;
        crate::projectiles::projectile_art(&self.rules, &self.art_ini, weapon)
    }

    /// Optional directional art uses the authoritative next flight step in leptons.
    pub fn get_projectile_directed(
        &mut self,
        source: u64,
        motion: Option<(i32, i32)>,
    ) -> Option<&Sprite> {
        self.get_projectile_directed_at(source, motion, 0)
    }

    pub fn get_projectile_directed_at(
        &mut self,
        source: u64,
        motion: Option<(i32, i32)>,
        tick: u64,
    ) -> Option<&Sprite> {
        self.get_projectile_posed_at(source, motion, 0, tick)
            .map(|(s, _)| s)
    }

    /// Pitch is measured in degrees above the horizontal and applies
    /// only to voxel bodies. The second result is the projected nose relative
    /// to the sprite origin. Sprite sheets return a zero displacement.
    pub fn get_projectile_posed_at(
        &mut self,
        source: u64,
        motion: Option<(i32, i32)>,
        pitch: i8,
        tick: u64,
    ) -> Option<(&Sprite, [f32; 2])> {
        self.projectiles.get_posed_at(
            &self.vfs,
            &self.rules,
            &self.art_ini,
            &self.unit_pal,
            source,
            motion,
            pitch,
            tick,
        )
    }

    fn cache_building(&mut self, id: &str) {
        if !self.buildings.contains_key(id) {
            let art =
                crate::live_building_art(&self.vfs, &self.rules, &self.art_ini, id, self.theater);
            // Bound positive and negative definition history independently of
            // decoded layers. Hits retain FIFO order; evicted art can reload.
            if self.buildings.len() >= MAX_BUILDING_DEFINITIONS {
                if let Some(old) = self.building_order.pop_front() {
                    self.buildings.remove(&old);
                }
            }
            self.building_order.push_back(id.to_owned());
            self.buildings.insert(id.to_owned(), art);
        }
    }

    fn cache_layer(&mut self, key: &LayerKey, protected: &[&LayerKey]) -> bool {
        if let Some(sprite) = self.layers.get(key) {
            return sprite.is_some();
        }
        let sprite = self.decode_shp(
            &key.file,
            key.frame,
            key.shadow,
            Some(key.remap),
            key.offset,
            self.lights.building(key.light_level),
            key.tint,
            if key.ground {
                &self.ground_pal
            } else {
                &self.unit_pal
            },
        );
        // Cache pressure can omit a valid frame without triggering fallback.
        let decoded = sprite.is_some();
        self.layers.insert(key.clone(), sprite, protected);
        decoded && (!protected.is_empty() || self.layers.contains_key(key))
    }

    /// Return just the fourth body and its shadow. Never substitute a live
    /// building, bib or animation for a missing or damaged debris frame.
    pub fn map_rubble(&mut self, kind: &str, cell: (u16, u16)) -> Option<&Sprite> {
        let remap = self.map_structure_color(kind, cell)?;
        let id = kind.to_ascii_uppercase();
        if !self.rules.buildings.get(&id)?.civilian_garrison()
            || self.rules_ini.section(&id)?.get_bool("LeaveRubble") != Some(true)
        {
            return None;
        }
        self.cache_building(&id);
        let base = &self.buildings.get(&id)?.as_ref()?.base;
        if base.frames != 4 {
            return None;
        }
        let key = LayerKey {
            light_level: self.lights.building_level(cell),
            file: base.file.clone(),
            frame: 3,
            shadow: base.shadow,
            remap,
            offset: base.offset,
            tint: None,
            ground: false,
        };
        self.cache_layer(&key, &[]);
        self.layers.get(&key)?.as_ref()
    }

    /// Live wall overlay frame (body + shadow, unit palette, local lighting,
    /// no house-colour remap) for `id` at `cell`.
    pub fn wall_sprite(&mut self, id: &str, frame: usize, cell: (u16, u16)) -> Option<&Sprite> {
        self.overlay_sprite(id, frame, cell, false)
    }

    /// A drop crate at `cell`. ModEnc's `Crate` page says that it is centred
    /// like a building. Its art uses the palette of the ground.
    pub fn crate_sprite(&mut self, id: &str, cell: (u16, u16)) -> Option<&Sprite> {
        self.overlay_sprite(id, 0, cell, true)
    }

    fn overlay_sprite(
        &mut self,
        id: &str,
        frame: usize,
        cell: (u16, u16),
        ground: bool,
    ) -> Option<&Sprite> {
        let key_id = id.to_ascii_uppercase();
        let file = self
            .wall_files
            .entry(key_id.clone())
            .or_insert_with(|| {
                crate::wall_shp_candidates(&self.art_ini, &key_id, self.theater)
                    .into_iter()
                    .find(|name| {
                        self.vfs
                            .read(name)
                            .and_then(|bytes| ShpFile::parse(bytes).ok())
                            .is_some()
                    })
            })
            .clone()?;
        let key = LayerKey {
            light_level: self.lights.building_level(cell),
            file,
            frame,
            shadow: true,
            remap: [128, 128, 128],
            offset: crate::buildings::CANVAS_OFFSET,
            tint: None,
            ground,
        };
        self.cache_layer(&key, &[]);
        self.layers.get(&key)?.as_ref()
    }

    /// Retail building body, bib and animation overlays. Cache
    /// individual frames so unrelated overlay periods cannot multiply
    /// into an unbounded cache of composite images.
    pub fn get_building(
        &mut self,
        id: &str,
        remap: [u8; 3],
        animation: BuildingAnimation,
    ) -> Option<BuildingSprites<'_>> {
        self.get_building_with_ramp(id, remap, animation, false)
    }

    /// Open the gate only while the departing vehicle is visible.
    pub fn get_building_with_ramp(
        &mut self,
        id: &str,
        remap: [u8; 3],
        mut animation: BuildingAnimation,
        open: bool,
    ) -> Option<BuildingSprites<'_>> {
        let id = id.to_ascii_uppercase();
        self.cache_building(&id);
        let art = self.buildings.get(&id)?.as_ref()?;
        if self
            .rules
            .buildings
            .get(&id)
            .is_some_and(|ty| ty.civilian_garrison())
        {
            animation.damaged = animation.red_health;
        }
        let light_level = animation
            .cell
            .and_then(|cell| self.lights.building_level(cell));
        let tint = animation
            .shielded
            .then(|| {
                self.rules
                    .force_shield_color_add()
                    .map(crate::colours::color_add_rgb)
            })
            .flatten()
            .filter(|&rgb| rgb != [0, 0, 0]);
        let key = |layer: &Layer, frame| LayerKey {
            light_level,
            file: layer.file.clone(),
            frame,
            shadow: layer.shadow,
            remap,
            offset: layer.offset,
            tint,
            ground: false,
        };
        let bib_key = |layer: &Layer, frame| LayerKey {
            tint: None,
            ..key(layer, frame)
        };
        let construction = animation
            .construction
            .zip(art.construction.as_ref())
            .filter(|(frame, layer)| *frame < layer.frames)
            .map(|(frame, layer)| key(layer, frame));
        let overlay_keys = |overlay: &Overlay, frame: &dyn Fn(&Layer) -> Option<usize>| {
            let mut candidates = overlay.layers(animation);
            let preferred = candidates.next()?;
            // An ended one-shot clip suppresses the attachment altogether.
            let first = key(preferred, frame(preferred)?);
            let fallback = candidates
                .next()
                .and_then(|layer| frame(layer).map(|phase| key(layer, phase)));
            Some((first, fallback))
        };
        let state_frame = |layer: &Layer| usize::from(animation.damaged).min(layer.frames - 1);
        let state_keys = |layer: &Layer| {
            let frame = state_frame(layer);
            [Some(key(layer, frame)), (frame != 0).then(|| key(layer, 0))]
        };
        // Civilian fourth frames can be rubble even without LeaveRubble
        // (CARUS02G in snow). Only buildable hosts use a damaged variant.
        let occupied = animation.garrison_owner.is_some() && art.base.frames >= 3;
        let occupied_damage = occupied
            && animation.damaged
            && art.base.frames >= 4
            && self.rules_ini.section(&id).is_some_and(|rules| {
                rules.get_i64("TechLevel").is_some_and(|level| level >= 0)
                    && !rules.get_bool("LeaveRubble").unwrap_or(false)
            });
        let base_keys = [
            occupied_damage.then(|| key(&art.base, 3)),
            occupied.then(|| key(&art.base, 2)),
        ];
        let health_keys = state_keys(&art.base);
        let bib_keys = art.bib.as_ref().map(|layer| {
            let frame = state_frame(layer);
            [
                Some(bib_key(layer, frame)),
                (frame != 0).then(|| bib_key(layer, 0)),
            ]
        });
        // Factory shells are health states, not looping clips. Retail
        // Allied roof art has two body frames despite a LoopEnd of 9.
        // UnderDoorAnim contains the exposed floor and inner door.
        // At rest the closed side covers it. The arch stays above both.
        let [door, interior, side] = &art.shell;
        let shell = if open {
            [interior, side, door]
        } else {
            [door, interior, side]
        };
        let mut keys: Vec<_> = shell
            .into_iter()
            .filter_map(|overlay| overlay_keys(overlay, &|layer| Some(state_frame(layer))))
            .collect();
        let roof = overlay_keys(&art.roof, &|layer| Some(state_frame(layer)));
        let mut roof_key = roof.as_ref().map(|_| keys.len());
        keys.extend(roof);
        let phase = |layer: &Layer, ticks| {
            layer.clip.frame(if layer.powered && !animation.powered {
                0
            } else {
                ticks
            })
        };
        // Active attachments keep running during work. Idle attachments
        // return when work finishes. Only explicit powered loops pause.
        let looping = |overlay: &Overlay| {
            overlay_keys(overlay, &|layer| {
                Some(match (layer.powered, animation.powered_elapsed) {
                    (true, Some(ticks)) => layer.clip.frame(ticks),
                    _ => phase(layer, animation.elapsed),
                })
            })
        };
        let wind_up = animation.wind_up.and_then(|elapsed| {
            overlay_keys(&art.special, &|layer| layer.clip.frame_once(elapsed))
        });
        let active = if wind_up.is_some() {
            art.active.get(1..).unwrap_or(&[])
        } else {
            &art.active[..]
        };
        keys.extend(active.iter().filter_map(looping));
        let repair = animation.repair.and_then(|state| {
            let [open, work, close] = &art.repair;
            let once =
                |overlay: &Overlay, age| overlay_keys(overlay, &|layer| layer.clip.frame_once(age));
            match state {
                RepairAnimation::Working(age) => {
                    let opening = open.layers(animation).next();
                    let opening = opening.map_or(0, |layer| layer.clip.duration());
                    match age.checked_sub(opening) {
                        None => once(open, age),
                        Some(age) => overlay_keys(work, &|layer| Some(layer.clip.frame(age))),
                    }
                }
                RepairAnimation::Closing(age) => once(close, age),
            }
        });
        if animation.production.is_none()
            && animation.unloading.is_none()
            && wind_up.is_none()
            && repair.is_none()
        {
            keys.extend(art.idle.iter().filter_map(looping));
        }
        if let Some(progress) = animation.production {
            keys.extend(overlay_keys(&art.production, &|layer| {
                Some(phase(layer, progress))
            }));
        }
        // The dock's arm works over the vehicle.
        let arm_key = repair.as_ref().map(|_| keys.len());
        keys.extend(repair);
        if let Some(special) = wind_up {
            keys.push(special);
        } else if let Some(elapsed) = animation.unloading {
            keys.extend(overlay_keys(&art.special, &|layer| {
                layer.clip.frame_once(elapsed)
            }));
        } else if let Some((walls, bunker)) = animation.bunker_walls.zip(art.bunker_walls.as_ref())
        {
            let (back, front) = match walls {
                BunkerWalls::Up(elapsed) => (
                    overlay_keys(&bunker.back_up, &|layer| {
                        Some(layer.clip.frame_hold(elapsed))
                    }),
                    overlay_keys(&bunker.front_up, &|layer| {
                        Some(layer.clip.frame_hold(elapsed))
                    }),
                ),
                BunkerWalls::Down(elapsed) => {
                    let pick = |layer: &Layer| {
                        if layer.reverse {
                            layer.clip.frame_reverse_once(elapsed)
                        } else {
                            layer.clip.frame_once(elapsed)
                        }
                    };
                    (
                        overlay_keys(&bunker.back_down, &pick),
                        overlay_keys(&bunker.front_down, &pick),
                    )
                }
            };
            keys.extend(back);
            if let Some(front) = front {
                roof_key = roof_key.or(Some(keys.len()));
                keys.push(front);
            }
        }
        let turret = art.turret.clone();
        // Reserve the base first, then retain every earlier layer in this
        // request. Later optional layers cannot evict the parent or each other.
        // A construction frame replaces the finished bib, roof and attachments.
        // An unreadable frame falls through to the ordinary layers.
        if let Some(k) = construction.filter(|k| self.cache_layer(k, &[])) {
            return Some(BuildingSprites {
                bib: None,
                roof_start: None,
                turret_index: None,
                layers: vec![self.layers.get(&k)?.as_ref()?],
            });
        }
        let base = base_keys
            .iter()
            .chain(&health_keys)
            .flatten()
            .find(|key| self.cache_layer(key, &[]))?;
        let mut selected = vec![base];
        let mut roof_start = None;
        for (index, (preferred, fallback)) in keys.iter().enumerate() {
            let mut candidates = std::iter::once(preferred).chain(fallback.as_ref());
            if let Some(key) = candidates.find(|key| self.cache_layer(key, &selected)) {
                if roof_start.is_none() && (roof_key == Some(index) || arm_key == Some(index)) {
                    roof_start = Some(selected.len());
                }
                selected.push(key);
            }
        }
        let bib = bib_keys.as_ref().and_then(|keys| {
            keys.iter()
                .flatten()
                .find(|key| self.cache_layer(key, &selected))
        });
        let turret_key = turret.as_ref().and_then(|spec| {
            self.cache_building_turret(spec, animation.turret_facing, remap, light_level, tint)
                .map(|key| (key, spec.behind_base))
        });
        // A missing base must still trigger the caller's fallback marker.
        self.layers.get(base)?.as_ref()?;
        let mut layers: Vec<_> = selected
            .into_iter()
            .filter_map(|key| self.layers.get(key)?.as_ref())
            .collect();
        let mut turret_index = None;
        if let Some((key, behind_base)) = turret_key {
            if let Some(sprite) = self.turrets.get(&key).and_then(Option::as_ref) {
                if behind_base {
                    layers.insert(0, sprite);
                    turret_index = Some(0);
                    if let Some(start) = &mut roof_start {
                        *start += 1;
                    }
                } else {
                    turret_index = Some(layers.len());
                    layers.push(sprite);
                }
            }
        }
        Some(BuildingSprites {
            bib: bib.and_then(|key| self.layers.get(key)?.as_ref()),
            roof_start,
            turret_index,
            layers,
        })
    }

    fn cache_building_turret(
        &mut self,
        turret: &TurretArt,
        facing: u8,
        remap: [u8; 3],
        light_level: Option<u16>,
        tint: Option<[u8; 3]>,
    ) -> Option<TurretSpriteKey> {
        let key = TurretSpriteKey {
            anim: turret.anim.clone(),
            image: turret.image.clone(),
            facing,
            remap,
            offset: turret.offset,
            light_level,
            tint,
        };
        if !self.turrets.contains_key(&key) {
            let model_key = (
                format!("{}:{}", turret.anim, turret.image),
                model_cache::ModelVariant {
                    turret: 0,
                    empty_rack: false,
                    building_turret: true,
                },
            );
            let loaded = if self.voxels.contains_key(&model_key) {
                None
            } else {
                Some(crate::voxels::VoxelModel::load_building_turret(
                    &self.vfs,
                    &turret.anim,
                    &turret.image,
                ))
            };
            let model = loaded
                .as_ref()
                .or_else(|| self.voxels.get(&model_key))?
                .as_ref();
            let sprite = model.and_then(|model| {
                let mut paint = crate::voxels::VoxelPaint::plain(
                    &self.unit_pal,
                    Some(remap),
                    crate::voxels::VoxelStyle::Vehicle { shadow: None },
                )
                .with_lighting(
                    crate::voxels::light_table(&self.vfs),
                    self.lights.building(light_level),
                    &self.houses,
                );
                paint.tint = tint;
                let mut sprite = crate::voxels::animated_sprite(
                    model,
                    crate::voxels::unit_rotation(facing),
                    &[],
                    paint,
                )?;
                sprite.ax = sprite.ax.checked_sub(turret.offset.0)?;
                sprite.ay = sprite.ay.checked_sub(turret.offset.1)?;
                Some(sprite)
            });
            if let Some(loaded) = loaded {
                self.voxels.insert(model_key, loaded);
            }
            self.turrets.insert(key.clone(), sprite, &[]);
        }
        self.turrets
            .get(&key)
            .and_then(Option::as_ref)
            .is_some()
            .then_some(key)
    }

    /// Sprite for rules type `id` facing `facing` (sim convention: 0 is
    /// map north / cell -y, clockwise in 256ths), remapped to `remap`.
    /// Only sprite sheets use screen octants. `None` when the art
    /// does not resolve (callers fall back to a marker).
    pub fn get(&mut self, id: &str, facing: u8, remap: [u8; 3]) -> Option<&Sprite> {
        self.get_animated(id, facing, remap, InfantryAnimation::default())
    }

    /// Draw the retail infantry sequence for this tick's observed action.
    /// Voxel models use frame zero when no absolute tick is supplied.
    pub fn get_animated(
        &mut self,
        id: &str,
        facing: u8,
        remap: [u8; 3],
        animation: InfantryAnimation,
    ) -> Option<&Sprite> {
        self.get_animated_at(id, facing, remap, animation, 0)
    }

    /// Draw infantry actions and authored voxel poses at a completed sim
    /// tick. Repeated redraws select the same pose; movement does not
    /// restart rotor clocks. The clock does not change simulation state.
    pub fn get_animated_at(
        &mut self,
        id: &str,
        facing: u8,
        remap: [u8; 3],
        animation: InfantryAnimation,
        tick: u64,
    ) -> Option<&Sprite> {
        self.get_animated_in_cell(id, facing, remap, animation, tick, None)
    }

    /// Sample the displayed ground cell before looking up a cached pose.
    /// Callers without a map position use the class lighting alone.
    pub fn get_animated_in_cell(
        &mut self,
        id: &str,
        facing: u8,
        remap: [u8; 3],
        animation: InfantryAnimation,
        tick: u64,
        cell: Option<(u16, u16)>,
    ) -> Option<&Sprite> {
        self.get_unit_in_cell(
            UnitAppearance {
                kind: id,
                passenger: None,
                empty_rack: false,
                tilt: [0; 2],
                shadow_tilt: [0; 2],
                turret: None,
                charge: None,
            },
            facing,
            remap,
            animation,
            tick,
            cell,
        )
    }

    /// Use the displayed passenger for both the shadow and the body.
    pub fn get_unit_in_cell(
        &mut self,
        unit: UnitAppearance<'_>,
        facing: u8,
        remap: [u8; 3],
        animation: InfantryAnimation,
        tick: u64,
        cell: Option<(u16, u16)>,
    ) -> Option<&Sprite> {
        match self.unit_canvas_in_cell(unit, facing, remap, animation, tick, cell)? {
            SpriteCanvas::Sheet(sprite) | SpriteCanvas::Projected(sprite) => Some(sprite),
        }
    }

    /// Preserve the source canvas when scaling a unit in the match window.
    pub fn unit_canvas_in_cell(
        &mut self,
        unit: UnitAppearance<'_>,
        facing: u8,
        remap: [u8; 3],
        animation: InfantryAnimation,
        tick: u64,
        cell: Option<(u16, u16)>,
    ) -> Option<SpriteCanvas<'_>> {
        self.canvas(unit, (facing, 0), Some(remap), animation, tick, cell)
    }

    /// The whole shadow of a unit that is in the air, including what its
    /// body hides when it stands on the ground.
    pub fn shadow_canvas(
        &mut self,
        unit: UnitAppearance<'_>,
        facing: u8,
        animation: InfantryAnimation,
        tick: u64,
    ) -> Option<SpriteCanvas<'_>> {
        self.canvas(unit, (facing, 0), None, animation, tick, None)
    }

    /// A voxel model that has gone this many leptons down, without the part
    /// that is under the surface. Nothing is left once all of it is.
    pub fn sinking_canvas(
        &mut self,
        unit: UnitAppearance<'_>,
        pose: (u8, u16),
        remap: [u8; 3],
        animation: InfantryAnimation,
        tick: u64,
        cell: Option<(u16, u16)>,
    ) -> Option<SpriteCanvas<'_>> {
        self.canvas(unit, pose, Some(remap), animation, tick, cell)
    }

    fn canvas(
        &mut self,
        unit: UnitAppearance<'_>,
        (facing, sunk): (u8, u16),
        remap: Option<[u8; 3]>,
        animation: InfantryAnimation,
        tick: u64,
        cell: Option<(u16, u16)>,
    ) -> Option<SpriteCanvas<'_>> {
        let id = unit.kind.to_ascii_uppercase();
        let techno = self.rules.techno(&id);
        let level = cell.and_then(|cell| self.lights.vehicle_level(techno?.kind, cell));
        if let Some(t) = techno.filter(|t| t.art.as_ref().is_some_and(|a| a.voxel)) {
            let turret = self
                .charge_art
                .variant(&id, unit.charge)
                .unwrap_or_else(|| self.passenger_art.variant(&id, unit.passenger));
            let variant = model_cache::ModelVariant {
                turret,
                empty_rack: t.no_spawn_alt && unit.empty_rack,
                building_turret: false,
            };
            return self
                .voxel_sprite(
                    (id, variant),
                    Pose {
                        heading: facing,
                        tilt: unit.tilt,
                        shadow_tilt: unit.shadow_tilt,
                        turret: unit.turret,
                        sunk,
                    },
                    remap,
                    tick,
                    level,
                )
                .map(SpriteCanvas::Projected);
        }
        let frame = if techno.is_some_and(|t| t.kind == TechnoKind::Building) {
            0
        } else {
            let octant = screen_octant(facing);
            self.infantry.get(&id).map_or_else(
                || infantry_stand_frame(octant),
                |s| s.frame(octant, animation),
            )
        };
        self.cached_sheet(id, frame, remap, level)
            .map(SpriteCanvas::Sheet)
    }

    fn voxel_sprite(
        &mut self,
        model_key: model_cache::ModelKey,
        mut pose: Pose,
        remap: Option<[u8; 3]>,
        tick: u64,
        level: Option<u16>,
    ) -> Option<&Sprite> {
        // A model larger than the retention budget serves this request locally.
        // It must not become a cached failure or hide otherwise valid art.
        let (id, variant) = (&model_key.0, model_key.1);
        let loaded = if self.voxels.contains_key(&model_key) {
            None
        } else {
            let image = self.rules.techno(id)?.image.to_ascii_uppercase();
            let empty = if variant.empty_rack {
                crate::voxels::VoxelModel::load(&self.vfs, &format!("{image}WO"))
                    .filter(|model| model.fits_unit_sprite())
            } else {
                None
            };
            Some(empty.or_else(|| {
                crate::voxels::VoxelModel::load_variant(&self.vfs, &image, variant.turret)
            }))
        };
        let model = loaded
            .as_ref()
            .or_else(|| self.voxels.get(&model_key))?
            .as_ref();
        let Some(model) = model else {
            if let Some(loaded) = loaded {
                self.voxels.insert(model_key, loaded);
            }
            return None;
        };
        let techno = self.rules.techno(id)?;
        let style = crate::voxels::VoxelStyle::for_type(techno, &self.rules_ini, &self.art_ini);
        let body = remap.is_some();
        pose.turret =
            (pose.turret).filter(|&aim| body && aim != pose.heading && model.has_attachments());
        let mut poses = model.frames_at(tick);
        if !body {
            // Attachments cast no shadow.
            poses.truncate(1);
            pose.tilt = [0; 2];
        }
        if style.shadow_limb().is_none() {
            pose.shadow_tilt = [0; 2];
        }
        let key = (
            id.clone(),
            SpriteFrame::Voxel {
                pose,
                variant,
                poses: poses.clone(),
            },
            remap,
            level,
        );
        if !self.cache.contains_key(&key) {
            let sprite = self.render_voxel(model, techno, style, pose, &poses, remap, level);
            self.cache.insert(key.clone(), sprite, &[]);
        }
        if let Some(loaded) = loaded {
            self.voxels.insert(model_key, loaded);
        }
        self.cache.get(&key).and_then(Option::as_ref)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_voxel(
        &self,
        model: &crate::voxels::VoxelModel,
        techno: &yr_rules::TechnoType,
        style: crate::voxels::VoxelStyle,
        pose: Pose,
        poses: &[usize],
        remap: Option<[u8; 3]>,
        level: Option<u16>,
    ) -> Option<Sprite> {
        let mut paint = crate::voxels::VoxelPaint::plain(&self.unit_pal, remap, style)
            .with_lighting(
                crate::voxels::light_table(&self.vfs),
                self.lights.at_level(techno.kind, level),
                &self.houses,
            );
        paint.shadow_only = remap.is_none();
        paint.tilt = pose.tilt;
        paint.sunk = pose.sunk;
        paint.shadow_tilt = pose.shadow_tilt;
        paint.turret = pose.turret.map(crate::voxels::unit_rotation);
        let facing = crate::voxels::unit_rotation(pose.heading);
        crate::voxels::animated_sprite(model, facing, poses, paint)
    }

    // Resolved frame keys and retained RGBA capacity bound history independently
    // of elapsed ticks, remap churn and sparse SHP canvas dimensions.
    fn cached_sheet(
        &mut self,
        id: String,
        frame: usize,
        remap: Option<[u8; 3]>,
        level: Option<u16>,
    ) -> Option<&Sprite> {
        let key = (id.clone(), SpriteFrame::Shp(frame), remap, level);
        if !self.cache.contains_key(&key) {
            let sprite = self.decode_sheet(&id, frame, remap, level);
            self.cache.insert(key.clone(), sprite, &[]);
        }
        self.cache.get(&key).and_then(Option::as_ref)
    }

    fn decode_sheet(
        &self,
        id: &str,
        frame: usize,
        remap: Option<[u8; 3]>,
        level: Option<u16>,
    ) -> Option<Sprite> {
        let t = self.rules.techno(id)?;
        let image = t.image.to_ascii_uppercase();
        let (file, frame, offset) = if t.kind == TechnoKind::Building {
            let file = crate::building_shp_candidates(&image, self.theater)
                .into_iter()
                .find(|f| self.vfs.read(f).is_some())?;
            (file, 0, crate::buildings::CANVAS_OFFSET)
        } else {
            let file = format!("{image}.SHP");
            self.vfs.read(&file)?;
            (file, frame, (0, 0))
        };
        self.decode_shp(
            &file,
            frame,
            true,
            remap,
            offset,
            self.lights.at_level(t.kind, level),
            None,
            &self.unit_pal,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn decode_shp(
        &self,
        file: &str,
        frame: usize,
        shadow: bool,
        remap: Option<[u8; 3]>,
        offset: (i32, i32),
        light: Option<&crate::MapLighting>,
        tint: Option<[u8; 3]>,
        palette: &Palette,
    ) -> Option<Sprite> {
        let shp = ShpFile::parse(self.vfs.read(file)?).ok()?;
        let body_frames = if shadow {
            shp.frames.len() / 2
        } else {
            shp.frames.len()
        };
        let frame = if frame < body_frames { frame } else { 0 };
        let canvas = shp.decode_frame_canvas(frame).ok()?;
        let (w, h) = (usize::from(shp.width), usize::from(shp.height));
        let mut rgba = vec![0u8; w * h * 4];
        if shadow && shp.frames.len() >= 2 {
            let shadow_frame = frame + shp.frames.len() / 2;
            if let Some(shadow) = (shadow_frame < shp.frames.len())
                .then(|| shp.decode_frame_canvas(shadow_frame).ok())
                .flatten()
            {
                for (p, &i) in shadow.iter().enumerate() {
                    if i != 0 {
                        rgba[p * 4..p * 4 + 4].copy_from_slice(&[0, 0, 0, SHADOW_ALPHA]);
                    }
                }
            }
        }
        let shades = remap.map(|remap| self.houses.shades(remap));
        let colours = crate::colours::IndexedColours::new(palette, light, shades);
        // Without house colours only the shadow is wanted.
        let body = canvas.iter().enumerate().filter(|_| remap.is_some());
        for (p, &i) in body {
            if i != 0 {
                let mut pixel = colours.rgba(i);
                if let Some([r, g, b]) = tint {
                    pixel[0] = pixel[0].saturating_add(r);
                    pixel[1] = pixel[1].saturating_add(g);
                    pixel[2] = pixel[2].saturating_add(b);
                }
                rgba[p * 4..p * 4 + 4].copy_from_slice(&pixel);
            }
        }
        Some(Sprite {
            w: w as u32,
            h: h as u32,
            rgba,
            ax: (w as i32 / 2).checked_sub(offset.0)?,
            ay: (h as i32 / 2).checked_sub(offset.1)?,
        })
    }
}

fn fired_warhead_section<'a>(
    rules: &yr_rules::Rules,
    rules_ini: &'a IniFile,
    source: u64,
) -> Option<&'a yr_formats::IniSection> {
    if let Some((weapon, elite)) = rules.weapon_for_source(source) {
        let warhead = weapon.impact_warhead_for(elite)?;
        return rules_ini.section(warhead);
    }
    if rules.rad_site_source_id() == Some(source) {
        let warhead = rules.globals.rad_site_warhead.as_deref()?;
        return rules_ini.section(warhead);
    }
    None
}

/// Screen octant (0 = up, clockwise) of a sim facing. Sim facing 0 is
/// cell -y, which projects to screen up-right; the cell direction is
/// projected through the iso transform before quantising.
pub fn screen_octant(facing: u8) -> u8 {
    let ang = (f32::from(facing) - 64.0) * std::f32::consts::TAU / 256.0;
    let (s, c) = ang.sin_cos();
    let (sx, sy) = ((c - s) * 30.0, (c + s) * 15.0);
    let a = sx.atan2(-sy).rem_euclid(std::f32::consts::TAU);
    ((a / (std::f32::consts::TAU / 8.0)).round() as u8) % 8
}

/// Standing frame for a screen octant. Infantry SHPs store their "Ready"
/// sequence as 8 facings, counter-clockwise from screen up
/// (observed on E1/GGI; see docs/formats/shp.md).
fn infantry_stand_frame(octant: u8) -> usize {
    usize::from((8 - octant) % 8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retail_support::install_dir;

    #[test]
    fn retail_electrocution_requires_a_human_victim_and_explicit_lethal_selector() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        let source = bank.rules.weapons.get("ElectricBolt").unwrap().source_id();
        for kind in ["E1", "GGI", "SHK"] {
            assert_eq!(bank.infantry_death_sequence(kind, source), Some(5));
        }
        for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
            assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
            assert!(bank
                .get_infantry_death(kind, 5, 0, [255, 0, 0], 0)
                .is_none());
        }
        let first = bank
            .get_infantry_death("E1", 5, 0, [255, 0, 0], 0)
            .unwrap()
            .rgba
            .clone();
        let other = bank
            .get_infantry_death("GGI", 5, 128, [0, 0, 255], 0)
            .unwrap();
        assert!(
            first == other.rgba,
            "generic death ignores facing and house remap"
        );
        assert!(bank.infantry_death_alive("E1", 5, 26));
        assert!(!bank.infantry_death_alive("E1", 5, 27));
        assert!(!bank.infantry_death_alive("E1", 5, u64::MAX));
        assert_eq!(bank.infantry_death_sequence("E1", 0), None);
        for selector in [0, 11, u8::MAX] {
            assert!(bank
                .get_infantry_death("E1", selector, 0, [0; 3], 0)
                .is_none());
        }
        // Optional art failure suppresses only the special death, even if
        // its source is known. It never substitutes a standing infantry.
        bank.art_ini = IniFile::parse("[ELECTRO]\nImage=../../unsafe");
        bank.effects = Default::default();
        assert_eq!(bank.infantry_death_sequence("E1", source), None);
        assert!(bank.get_infantry_death("E1", 5, 0, [0; 3], 0).is_none());
        assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
    }

    #[test]
    fn retail_virus_deaths_use_general_art_for_human_lethal_hits() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["Virusgun", "VirusgunE"] {
            let source = bank.rules.weapons.get(weapon).unwrap().source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(8));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 8, 0, [0; 3], 0).is_none());
            }
        }
        let first = bank
            .get_infantry_death("E1", 8, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 8, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic Virus death ignores facing and house remap"
        );
        assert!(bank.infantry_death_alive("E1", 8, 34));
        assert!(!bank.infantry_death_alive("E1", 8, 35));
        assert!(!bank.infantry_death_alive("E1", 8, u64::MAX));
        assert_eq!(bank.infantry_death_sequence("E1", 0), None);
        let source = bank.rules.weapons.get("Virusgun").unwrap().source_id();
        let original = bank.rules_ini.clone();
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nInfantryVirus=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(bank.get_infantry_death("E1", 8, 0, [0; 3], 8).unwrap().rgba == expected);
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nInfantryVirus={invalid}"
            )));
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
        }
        bank.rules_ini = original;
        for malformed in ["[VIRUSD]\nImage=../../unsafe", "[VIRUSD]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 8, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_head_pop_uses_general_art_for_human_lethal_hits() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["PsiWave", "SuperPsiWave", "CRSuperMindBlast"] {
            let source = bank.rules.weapons.get(weapon).expect(weapon).source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(6));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 6, 0, [0; 3], 0).is_none());
            }
        }
        let first = bank
            .get_infantry_death("E1", 6, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 6, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic head pop ignores facing and remap"
        );
        assert!(bank.infantry_death_alive("E1", 6, 29));
        assert!(!bank.infantry_death_alive("E1", 6, 30));
        assert!(!bank.infantry_death_alive("E1", 6, u64::MAX));
        let source = bank.rules.weapons.get("PsiWave").unwrap().source_id();
        let original = bank.rules_ini.clone();
        // The general setting is authoritative, including optional overrides.
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nInfantryHeadPop=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(bank.get_infantry_death("E1", 6, 0, [0; 3], 8).unwrap().rgba == expected);
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nInfantryHeadPop={invalid}"
            )));
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
        }
        bank.rules_ini = original;
        for malformed in ["[YURIDIE]\nImage=../../unsafe", "[YURIDIE]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 6, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_explosion_deaths_use_general_art_for_human_lethal_hits() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["105mm", "120mm", "120mmx", "SonicZap"] {
            let source = bank.rules.weapons.get(weapon).expect(weapon).source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(3));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 3, 0, [0; 3], 0).is_none());
            }
        }
        let first = bank
            .get_infantry_death("E1", 3, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 3, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic explosion ignores facing and remap"
        );
        assert!(bank.infantry_death_alive("E1", 3, 12));
        assert!(!bank.infantry_death_alive("E1", 3, 13));
        assert!(!bank.infantry_death_alive("E1", 3, u64::MAX));
        let source = bank.rules.weapons.get("105mm").unwrap().source_id();
        let original = bank.rules_ini.clone();
        // The general setting is authoritative, including optional overrides.
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nInfantryExplode=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(bank.get_infantry_death("E1", 3, 0, [0; 3], 8).unwrap().rgba == expected);
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nInfantryExplode={invalid}"
            )));
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
        }
        bank.rules_ini = original.clone();
        bank.rules_ini
            .sections
            .iter_mut()
            .find(|section| section.name.eq_ignore_ascii_case("General"))
            .unwrap()
            .entries
            .retain(|(key, _)| !key.eq_ignore_ascii_case("InfantryExplode"));
        assert_eq!(bank.infantry_death_sequence("E1", source), None);
        assert!(bank.get_infantry_death("E1", 3, 0, [0; 3], 0).is_none());
        bank.rules_ini = original;
        for malformed in ["[S_BANG34]\nImage=../../unsafe", "[S_BANG34]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 3, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_burn_deaths_use_general_art_for_human_lethal_hits() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["PsychicJab", "PsychicJabE", "MirageGun", "MirageGunE"] {
            let source = bank.rules.weapons.get(weapon).expect(weapon).source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(4));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 4, 0, [0; 3], 0).is_none());
            }
        }
        let first = bank
            .get_infantry_death("E1", 4, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 4, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic burn collapse ignores facing and remap"
        );
        assert!(bank.infantry_death_alive("E1", 4, 59));
        assert!(!bank.infantry_death_alive("E1", 4, 60));
        assert!(!bank.infantry_death_alive("E1", 4, u64::MAX));
        let source = bank.rules.weapons.get("PsychicJab").unwrap().source_id();
        let original = bank.rules_ini.clone();
        // The general setting is authoritative, including optional overrides.
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nFlamingInfantry=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(bank.get_infantry_death("E1", 4, 0, [0; 3], 8).unwrap().rgba == expected);
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nFlamingInfantry={invalid}"
            )));
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
        }
        bank.rules_ini = original.clone();
        bank.rules_ini
            .sections
            .iter_mut()
            .find(|section| section.name.eq_ignore_ascii_case("General"))
            .unwrap()
            .entries
            .retain(|(key, _)| !key.eq_ignore_ascii_case("FlamingInfantry"));
        assert_eq!(bank.infantry_death_sequence("E1", source), None);
        assert!(bank.get_infantry_death("E1", 4, 0, [0; 3], 0).is_none());
        bank.rules_ini = original;
        for malformed in ["[FLAMEGUY]\nImage=../../unsafe", "[FLAMEGUY]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 4, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_brute_smash_uses_general_art_for_human_lethal_hits() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["Punch", "PunchE", "Smash", "TRexInfBite"] {
            let source = bank.rules.weapons.get(weapon).expect(weapon).source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(10));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 10, 0, [0; 3], 0).is_none());
            }
        }
        let first = bank
            .get_infantry_death("E1", 10, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 10, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic Brute smash ignores facing and remap"
        );
        assert!(bank.infantry_death_alive("E1", 10, 59));
        assert!(!bank.infantry_death_alive("E1", 10, 60));
        assert!(!bank.infantry_death_alive("E1", 10, u64::MAX));
        let source = bank.rules.weapons.get("Punch").unwrap().source_id();
        let original = bank.rules_ini.clone();
        // The general setting is authoritative, including optional overrides.
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nInfantryBrute=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(
            bank.get_infantry_death("E1", 10, 0, [0; 3], 8)
                .unwrap()
                .rgba
                == expected
        );
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nInfantryBrute={invalid}"
            )));
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
        }
        bank.rules_ini = original.clone();
        bank.rules_ini
            .sections
            .iter_mut()
            .find(|section| section.name.eq_ignore_ascii_case("General"))
            .unwrap()
            .entries
            .retain(|(key, _)| !key.eq_ignore_ascii_case("InfantryBrute"));
        assert_eq!(bank.infantry_death_sequence("E1", source), None);
        assert!(bank.get_infantry_death("E1", 10, 0, [0; 3], 0).is_none());
        bank.rules_ini = original;
        for malformed in ["[BRUTDIE]\nImage=../../unsafe", "[BRUTDIE]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 10, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_mutate_deaths_use_general_art_for_human_victims() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        // No retail weapon section carries the Mutate warheads; only the
        // Genetic Mutator superweapon uses them, and it is not simulated.
        // Selector resolution is exercised directly here.
        for kind in ["E1", "GGI", "SHK"] {
            assert!(
                bank.get_infantry_death(kind, 9, 0, [0; 3], 0).is_some(),
                "{kind}"
            );
            assert!(bank.infantry_death_alive(kind, 9, 0), "{kind}");
        }
        for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
            assert_eq!(bank.infantry_death_sequence(kind, 0), None, "{kind}");
            assert!(
                bank.get_infantry_death(kind, 9, 0, [0; 3], 0).is_none(),
                "{kind}"
            );
            assert!(!bank.infantry_death_alive(kind, 9, 0), "{kind}");
        }
        let first = bank
            .get_infantry_death("E1", 9, 0, [255, 0, 0], 8)
            .unwrap()
            .rgba
            .clone();
        assert!(
            first
                == bank
                    .get_infantry_death("GGI", 9, 128, [0, 0, 255], 8)
                    .unwrap()
                    .rgba,
            "generic Mutate death ignores facing and remap"
        );
        assert!(bank.infantry_death_alive("E1", 9, 59));
        assert!(!bank.infantry_death_alive("E1", 9, 60));
        assert!(!bank.infantry_death_alive("E1", 9, u64::MAX));
        let original = bank.rules_ini.clone();
        // The general setting is authoritative, including optional overrides.
        bank.rules_ini
            .merge_from(&IniFile::parse("[General]\nInfantryMutate=ELECTRO"));
        let expected = bank.get_effect("ELECTRO", 8).unwrap().rgba.clone();
        assert!(bank.get_infantry_death("E1", 9, 0, [0; 3], 8).unwrap().rgba == expected);
        for invalid in ["", "MISSING", "../../unsafe"] {
            bank.rules_ini = original.clone();
            bank.rules_ini.merge_from(&IniFile::parse(&format!(
                "[General]\nInfantryMutate={invalid}"
            )));
            assert!(bank.get_infantry_death("E1", 9, 0, [0; 3], 0).is_none());
            assert!(!bank.infantry_death_alive("E1", 9, 0));
        }
        bank.rules_ini = original.clone();
        bank.rules_ini
            .sections
            .iter_mut()
            .find(|section| section.name.eq_ignore_ascii_case("General"))
            .unwrap()
            .entries
            .retain(|(key, _)| !key.eq_ignore_ascii_case("InfantryMutate"));
        assert!(bank.get_infantry_death("E1", 9, 0, [0; 3], 0).is_none());
        assert!(!bank.infantry_death_alive("E1", 9, 0));
        bank.rules_ini = original;
        for malformed in ["[GENDEATH]\nImage=../../unsafe", "[GENDEATH]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert!(bank.get_infantry_death("E1", 9, 0, [0; 3], 0).is_none());
            assert!(!bank.infantry_death_alive("E1", 9, 0));
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn retail_nuke_melt_requires_a_human_victim_and_explicit_lethal_selector() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        for weapon in ["RadBeamWeapon", "RadEruptionWeapon", "DiskLaser"] {
            let source = bank.rules.weapons.get(weapon).expect(weapon).source_id();
            for kind in ["E1", "GGI", "SHK"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), Some(7));
            }
            for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
                assert_eq!(bank.infantry_death_sequence(kind, source), None, "{kind}");
                assert!(bank.get_infantry_death(kind, 7, 0, [0; 3], 0).is_none());
            }
        }
        let rad_source = bank.rules.rad_site_source_id().unwrap();
        for kind in ["E1", "GGI", "SHK"] {
            assert_eq!(bank.infantry_death_sequence(kind, rad_source), Some(7));
        }
        for kind in ["DOG", "COW", "MTNK", "SHAD", "GAPOWR", "MISSING"] {
            assert_eq!(
                bank.infantry_death_sequence(kind, rad_source),
                None,
                "{kind}"
            );
        }
        let first = bank
            .get_infantry_death("E1", 7, 0, [255, 0, 0], 0)
            .unwrap()
            .rgba
            .clone();
        let other = bank
            .get_infantry_death("GGI", 7, 128, [0, 0, 255], 0)
            .unwrap();
        assert!(first == other.rgba, "generic melt ignores facing and remap");
        assert!(bank.infantry_death_alive("E1", 7, 59));
        assert!(!bank.infantry_death_alive("E1", 7, 60));
        assert!(!bank.infantry_death_alive("E1", 7, u64::MAX));
        let source = bank.rules.weapons.get("RadBeamWeapon").unwrap().source_id();
        for malformed in ["[NUKEDIE]\nImage=../../unsafe", "[NUKEDIE]\nRate=0"] {
            bank.art_ini = IniFile::parse(malformed);
            bank.effects = Default::default();
            assert_eq!(bank.infantry_death_sequence("E1", source), None);
            assert!(bank.get_infantry_death("E1", 7, 0, [0; 3], 0).is_none());
            assert!(bank.get_infantry_death("E1", 1, 0, [0; 3], 0).is_some());
        }
    }

    #[test]
    fn rad_site_warhead_source_resolves_melt_death_for_humans_only() {
        let rules_ini = IniFile::parse(
            "[Radiation]\nRadSiteWarhead=FalloutWH\n\
             [Warheads]\n0=FalloutWH\n\
             [FalloutWH]\nInfDeath=7\nRadiation=yes\n",
        );
        let rules = yr_rules::Rules::load(&rules_ini, &IniFile::parse(""));
        let source = rules.rad_site_source_id().unwrap();
        let section = fired_warhead_section(&rules, &rules_ini, source).unwrap();
        assert_eq!(section.get("InfDeath"), Some("7"));
        assert!(fired_warhead_section(&rules, &rules_ini, source ^ 1).is_none());
    }

    #[test]
    fn retail_unit_headings_keep_adjacent_poses_distinct_in_the_cache() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        let remap = bank.house_color("Americans");
        for kind in ["MTNK", "HTNK", "CMIN", "SHAD"] {
            let mut images = HashSet::new();
            for heading in [255, 0, 1, 4, 16, 31, 32, 33, 63, 64, 65, 127, 128, 129] {
                let unit = bank.get(kind, heading, remap).unwrap();
                assert!(
                    images.insert((unit.w, unit.h, unit.ax, unit.ay, unit.rgba.clone())),
                    "{kind} repeated a pose at {heading}"
                );
            }
            println!(
                "{kind} drew {} distinct headings including 255, 0 and 1.",
                images.len()
            );
        }
    }

    #[test]
    fn retail_voxel_cache_uses_resolved_poses_and_stays_bounded() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut bank = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        bank.cache = DecodedCache::with_limits(512, 128 << 20);
        let remap = [220, 30, 30];
        let idle = InfantryAnimation::default();
        let signature = |s: &Sprite| (s.w, s.h, s.ax, s.ay, s.rgba.clone());
        let first = signature(bank.get_animated_at("SHAD", 0, remap, idle, 0).unwrap());
        assert_eq!(
            signature(bank.get_animated_at("SHAD", 0, remap, idle, 1).unwrap()),
            first
        );
        let second = signature(bank.get_animated_at("SHAD", 0, remap, idle, 2).unwrap());
        assert_ne!(first, second);
        let moving = InfantryAnimation {
            stance: None,
            moving: true,
            elapsed: 123,
            since_shot: Some(0),
            since_cheer: None,
        };
        assert_eq!(
            signature(bank.get_animated_at("SHAD", 0, remap, moving, 2).unwrap()),
            second
        );
        for tick in [4, 100, 100_000] {
            assert_eq!(
                signature(bank.get_animated_at("SHAD", 0, remap, idle, tick).unwrap()),
                first
            );
        }
        assert_eq!(
            signature(
                bank.get_animated_at("SHAD", 0, remap, idle, u64::MAX)
                    .unwrap()
            ),
            second
        );
        assert_eq!(
            bank.cache.len(),
            2,
            "ticks and actions do not grow pose cache"
        );
        assert_eq!(bank.voxels.len(), 1, "model is parsed once per type");
        let mut rebuilt = SpriteBank::open(dir.to_str().unwrap(), "EB1.MMX").unwrap();
        assert_eq!(
            signature(rebuilt.get_animated_at("SHAD", 0, remap, idle, 2).unwrap()),
            second,
            "rebuilding presentation at a saved tick keeps the phase"
        );
        let tank = signature(bank.get_animated_at("MTNK", 0, remap, idle, 0).unwrap());
        assert_eq!(
            signature(
                bank.get_animated_at("MTNK", 0, remap, idle, u64::MAX)
                    .unwrap()
            ),
            tank
        );
        assert_eq!(bank.cache.len(), 3, "static tank has one pose");
        for color in 0..512 + 1 {
            let remap = [color as u8, (color / 256) as u8, 0];
            assert!(bank.get("E1", 0, remap).is_some());
        }
        assert_eq!(bank.cache.len(), 512);
        assert_eq!(bank.cache.stats().2, 512);
        assert_eq!(
            signature(bank.get_animated_at("SHAD", 0, remap, idle, 0).unwrap()),
            first,
            "evicted pose rebuilds identically"
        );
        assert_eq!(bank.cache.len(), 512);
    }

    fn sequences() -> InfantrySequences {
        InfantrySequences {
            body_frames: 400,
            deploy: None,
            deployed: None,
            deployed_fire: None,
            pack: None,
            ready: Sequence::parse("0,1,1", sequence_delay("Ready")),
            walk: Sequence::parse("8,6,6", sequence_delay("Walk")),
            fire: Sequence::parse("164,6,6", sequence_delay("FireUp")),
            idle: [
                Sequence::parse("56,15,0,S", sequence_delay("Idle1")),
                Sequence::parse("71,15,0,E", sequence_delay("Idle2")),
            ],
            cheer: Sequence::parse("364,8,0,E", sequence_delay("Cheer")),
            death: [
                Sequence::parse("134,15,0", sequence_delay("Die1")),
                Sequence::parse("149,15,0", sequence_delay("Die2")),
            ],
        }
    }

    #[test]
    fn sequences_select_action_facing_and_phase() {
        let s = sequences();
        for octant in 0..8 {
            let facing = infantry_stand_frame(octant);
            assert_eq!(s.frame(octant, InfantryAnimation::default()), facing);
            for phase in 0..6 {
                let animation = InfantryAnimation {
                    stance: None,
                    moving: true,
                    elapsed: phase * sequence_delay("Walk"),
                    since_shot: Some(0),
                    since_cheer: None,
                };
                assert_eq!(s.frame(octant, animation), 8 + facing * 6 + phase as usize);
                let animation = InfantryAnimation {
                    stance: None,
                    moving: false,
                    elapsed: 0,
                    since_shot: Some(phase * sequence_delay("FireUp")),
                    since_cheer: None,
                };
                assert_eq!(
                    s.frame(octant, animation),
                    164 + facing * 6 + phase as usize
                );
            }
            // A completed fire clip returns to ready even if the target
            // is still in range; walking takes priority over firing.
            assert_eq!(
                s.frame(
                    octant,
                    InfantryAnimation {
                        since_shot: Some(6 * sequence_delay("FireUp")),
                        ..Default::default()
                    }
                ),
                facing
            );
            assert_eq!(
                s.frame(
                    octant,
                    InfantryAnimation {
                        elapsed: 90,
                        ..Default::default()
                    }
                ),
                71
            );
            assert_eq!(
                s.frame(
                    octant,
                    InfantryAnimation {
                        elapsed: 180,
                        ..Default::default()
                    }
                ),
                56
            );
            assert_eq!(
                s.frame(
                    octant,
                    InfantryAnimation {
                        elapsed: 210,
                        ..Default::default()
                    }
                ),
                facing
            );
        }
    }

    /// A cheer is played once. Moving and firing come before it, and it comes
    /// before the idle gestures.
    #[test]
    fn a_soldier_cheers_once_when_it_has_nothing_else_to_do() {
        let s = sequences();
        let at = |age, moving, since_shot| {
            s.frame(
                2,
                InfantryAnimation {
                    moving,
                    elapsed: 2 * IDLE_WAIT_TICKS,
                    since_shot,
                    since_cheer: Some(age),
                    ..Default::default()
                },
            )
        };
        let shown: Vec<_> = (0..24).map(|age| at(age, false, None)).collect();
        let expected: Vec<_> = (0..24).map(|age| 364 + age / 3).collect();
        assert_eq!(shown, expected);
        assert_eq!(at(24, false, None), 56, "the idle gesture goes on");
        assert!((8..56).contains(&at(0, true, None)));
        assert!((164..212).contains(&at(0, false, Some(0))));
    }

    #[test]
    fn hostile_sequences_fall_back_without_addressing_shadows() {
        for value in ["0,0,0", "-1,6,6", "8,no,6", "8,6", "8,6,-1"] {
            assert!(Sequence::parse(value, 6).is_none(), "{value}");
        }
        for value in [
            format!("{},6,6", usize::MAX),
            format!("8,{},6", usize::MAX),
            format!("8,6,{}", usize::MAX),
            "399,2,0".to_string(),
            "360,6,6".to_string(),
        ] {
            let mut s = sequences();
            s.walk = Sequence::parse(&value, sequence_delay("Walk"));
            s.fire = s.walk;
            for octant in 0..8 {
                let ready = infantry_stand_frame(octant);
                assert_eq!(
                    s.frame(
                        octant,
                        InfantryAnimation {
                            stance: None,
                            moving: true,
                            elapsed: u64::MAX,
                            since_shot: None,
                            since_cheer: None,
                        }
                    ),
                    ready,
                    "{value}"
                );
                assert_eq!(
                    s.frame(
                        octant,
                        InfantryAnimation {
                            since_shot: Some(0),
                            ..Default::default()
                        }
                    ),
                    ready,
                    "{value}"
                );
            }
        }
        let s = sequences();
        let frame = s.frame(
            7,
            InfantryAnimation {
                stance: None,
                moving: true,
                elapsed: u64::MAX,
                since_shot: None,
                since_cheer: None,
            },
        );
        assert!(
            (14..20).contains(&frame),
            "large clocks wrap within the walk sequence"
        );
    }

    #[test]
    fn death_sequences_play_once_and_reject_entire_invalid_ranges() {
        for value in ["134,15,0", "164,6,6"] {
            let sequence = Sequence::parse(value, sequence_delay("Die1")).unwrap();
            for facing in 0..8 {
                assert!(sequence
                    .once(facing, sequence.duration() - 1, 400)
                    .is_some());
                assert!(sequence.once(facing, sequence.duration(), 400).is_none());
                assert!(sequence.once(facing, u64::MAX, 400).is_none());
            }
        }
        for value in [
            format!("{},15,0", usize::MAX),
            format!("134,{},0", usize::MAX),
            format!("134,15,{}", usize::MAX),
            "399,2,0".into(),
            "360,6,6".into(),
        ] {
            let sequence = Sequence::parse(&value, sequence_delay("Walk")).unwrap();
            assert!(sequence.once(0, 0, 400).is_none(), "{value}");
        }
    }

    #[test]
    fn octants_follow_the_iso_projection() {
        // Arrange / Act / Assert: cell -y (sim 0) is screen up-right,
        // cell +x (64) down-right, +y (128) down-left, -x (192) up-left.
        assert_eq!(screen_octant(0), 1);
        assert_eq!(screen_octant(64), 3);
        assert_eq!(screen_octant(128), 5);
        assert_eq!(screen_octant(192), 7);
        // Diagonal (+x, -y) is screen right.
        assert_eq!(screen_octant(32), 2);
    }
}
