//! Building layers resolved from retail art data. Playback is presentation
//! state only; no animation clock changes the simulation.

use std::num::NonZeroU64;
use yr_assets::{AssetFs, Theater};
use yr_formats::{IniFile, IniSection, ShpFile};

/// Building canvases are centred on the top vertex of the first tile.
/// The live blitter takes the tile centre, half a tile below that vertex.
pub(crate) const CANVAS_OFFSET: (i32, i32) = (0, -crate::HALF_H);

/// Screen offset from a building's foundation centre (`b.centre()`) to its
/// turret mount origin, in native pixels. A structure whose turret cannot be
/// drawn has no mount, so its shots keep leaving from the centre.
pub fn building_turret_mount(vfs: &AssetFs, techno: &yr_rules::TechnoType) -> Option<(f32, f32)> {
    let turret = techno.turret.as_ref().filter(|turret| turret.is_voxel)?;
    load_turret(vfs, &techno.image, turret)?;
    let foundation = techno
        .art
        .as_ref()
        .and_then(|art| art.foundation)
        .unwrap_or((1, 1));
    let dcx = (f32::from(foundation.0.max(1)) - 1.0) * 0.5;
    let dcy = (f32::from(foundation.1.max(1)) - 1.0) * 0.5;
    let centre_x = (dcx - dcy) * crate::HALF_W as f32;
    let centre_y = (dcx + dcy) * crate::HALF_H as f32;
    Some((
        (CANVAS_OFFSET.0 + turret.x) as f32 - centre_x,
        (CANVAS_OFFSET.1 + turret.y) as f32 - centre_y,
    ))
}

/// Wall state for a Tank Bunker (`SpecialAnim` through `SpecialAnimFour`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BunkerWalls {
    /// Walls rising around an entering vehicle, holding on the final frame.
    Up(u64),
    /// Walls lowering after the vehicle left or died inside, playing once.
    Down(u64),
}

/// State sampled from the simulation when a building is drawn.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuildingAnimation {
    /// Foundation origin for light sampling. Detached art has no map cell.
    pub cell: Option<(u16, u16)>,
    pub elapsed: u64,
    /// Local clock for loops that pause when the owner loses power.
    pub powered_elapsed: Option<u64>,
    /// Body frame within the one-shot construction sheet, before normal layers.
    pub construction: Option<usize>,
    /// Elapsed ticks since the yard placed a structure, or whole ticks
    /// of queue progress for other factories. Absent when idle.
    pub production: Option<u64>,
    /// Elapsed ticks of the current harvester unloading operation.
    pub unloading: Option<u64>,
    /// Elapsed ticks of the current `IsAnimDelayedFire=yes` wind-up clip.
    pub wind_up: Option<u64>,
    /// Tank Bunker wall raise/lower clock.
    pub bunker_walls: Option<BunkerWalls>,
    /// Team colour comes from infantry already inside the building.
    pub garrison_owner: Option<u8>,
    /// Civilian garrison exteriors switch in the red health band.
    pub red_health: bool,
    pub damaged: bool,
    pub powered: bool,
    /// True while Force Shield protection covers the building.
    pub shielded: bool,
    /// Aimed direction for a structure's turret (sim convention: 0 is cell -Y, clockwise).
    pub turret_facing: u8,
    /// A repair dock at work, or closing up afterwards.
    pub repair: Option<RepairAnimation>,
}

/// How long a repair dock has been working, or has been done, in ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairAnimation {
    Working(u64),
    Closing(u64),
}

#[derive(Clone)]
pub(crate) struct Layer {
    pub file: String,
    size: (u16, u16),
    pub offset: (i32, i32),
    pub shadow: bool,
    pub frames: usize,
    pub clip: Clip,
    pub powered: bool,
    pub reverse: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Clip {
    start: usize,
    end: usize,
    delay: NonZeroU64,
}

impl Clip {
    fn parse(section: &IniSection, frames: usize) -> Option<Self> {
        let number = |key, default| match section.get(key) {
            Some(value) => value.parse::<usize>().ok(),
            None => Some(default),
        };
        let start = number("LoopStart", number("Start", 0)?)?;
        let end = number("LoopEnd", frames)?;
        let delay = crate::anim_clock::frame_delay(section.get("Rate"))?;
        (start < end && end <= frames).then_some(Self { start, end, delay })
    }

    /// Delayed-fire `SpecialAnim` clips name an inclusive `End=` instead of
    /// `LoopEnd=`. Other building clips keep `Clip::parse` unchanged.
    fn parse_wind_up(section: &IniSection, frames: usize) -> Option<Self> {
        let number = |key, default| match section.get(key) {
            Some(value) => value.parse::<usize>().ok(),
            None => Some(default),
        };
        let start = number("LoopStart", number("Start", 0)?)?;
        let end = match section.get("LoopEnd") {
            Some(value) => value.parse::<usize>().ok()?,
            None => match section.get("End") {
                Some(value) => value.parse::<usize>().ok()?.checked_add(1)?,
                None => frames,
            },
        };
        let delay = crate::anim_clock::frame_delay(section.get("Rate"))?;
        (start < end && end <= frames).then_some(Self { start, end, delay })
    }

    /// Tank Bunker wall clips start at `Start=` (even when `LoopStart=` marks
    /// the final held frame) and end at `LoopEnd=` (exclusive) or `End=`
    /// (inclusive).
    fn parse_bunker_wall(section: &IniSection, frames: usize) -> Option<Self> {
        let number = |key, default| match section.get(key) {
            Some(value) => value.parse::<usize>().ok(),
            None => Some(default),
        };
        let start = number("Start", 0)?;
        let end = match section.get("LoopEnd") {
            Some(value) => value.parse::<usize>().ok()?,
            None => match section.get("End") {
                Some(value) => value.parse::<usize>().ok()?.checked_add(1)?,
                None => frames,
            },
        };
        let delay = crate::anim_clock::frame_delay(section.get("Rate"))?;
        (start < end && end <= frames).then_some(Self { start, end, delay })
    }

    /// A clip played once, as a repair dock opens and closes. Without
    /// `LoopEnd=`, `End=` counts frames from `Start=`, as the installed art
    /// says beside `GADEPT_A`. Where `End=` is past a `Start=` above zero,
    /// the two are the first and last frames counted from one, which is how
    /// the tech outpost's clips fit their sheets.
    fn parse_once(section: &IniSection, frames: usize) -> Option<Self> {
        let number = |key, default| match section.get(key) {
            Some(value) => value.parse::<usize>().ok(),
            None => Some(default),
        };
        let start = number("LoopStart", number("Start", 0)?)?;
        let (start, end) = match (section.get("LoopEnd"), section.get("End")) {
            (Some(value), _) => (start, value.parse().ok()?),
            (None, Some(value)) => {
                let end = value.parse::<usize>().ok()?;
                if 0 < start && start < end {
                    (start - 1, end)
                } else {
                    (start, start.checked_add(end)?)
                }
            }
            (None, None) => (start, frames),
        };
        let delay = crate::anim_clock::frame_delay(section.get("Rate"))?;
        (start < end && end <= frames).then_some(Self { start, end, delay })
    }

    pub fn duration(self) -> u64 {
        ((self.end - self.start) as u64).saturating_mul(self.delay.get())
    }

    pub fn frame(self, ticks: u64) -> usize {
        let phase = (ticks / self.delay) % (self.end - self.start) as u64;
        self.start + phase as usize
    }

    pub fn frame_once(self, ticks: u64) -> Option<usize> {
        let phase = ticks / self.delay;
        (phase < (self.end - self.start) as u64).then(|| self.start + phase as usize)
    }

    /// Play once from `start` to `end - 1` and hold on the final frame.
    pub fn frame_hold(self, ticks: u64) -> usize {
        let last = (self.end - self.start - 1) as u64;
        let phase = (ticks / self.delay).min(last);
        self.start + phase as usize
    }

    /// Play once in reverse from `end - 1` down to `start`, then disappear.
    pub fn frame_reverse_once(self, ticks: u64) -> Option<usize> {
        let count = (self.end - self.start) as u64;
        let phase = ticks / self.delay;
        (phase < count).then(|| self.end - 1 - phase as usize)
    }
}

pub(crate) struct Overlay {
    normal: Option<Layer>,
    damaged: Option<Layer>,
    garrisoned: Option<Box<Layer>>,
}

impl Overlay {
    pub fn layers(&self, animation: BuildingAnimation) -> impl Iterator<Item = &Layer> {
        let occupied = self
            .garrisoned
            .as_deref()
            .filter(|_| animation.garrison_owner.is_some());
        let damaged = self.damaged.as_ref().filter(|_| animation.damaged);
        occupied.or(damaged).into_iter().chain(self.normal.iter())
    }
}

#[derive(Clone)]
pub(crate) struct TurretArt {
    pub anim: String,
    pub image: String,
    pub offset: (i32, i32),
    pub behind_base: bool,
    pub reach: (u32, u32),
}

pub(crate) struct BunkerWallArt {
    pub front_up: Overlay,
    pub back_up: Overlay,
    pub front_down: Overlay,
    pub back_down: Overlay,
}

pub(crate) struct BuildingArt {
    pub base: Layer,
    pub construction: Option<Layer>,
    pub bib: Option<Layer>,
    pub active: Vec<Overlay>,
    pub idle: [Overlay; 2],
    pub production: Overlay,
    pub special: Overlay,
    pub bunker_walls: Option<BunkerWallArt>,
    /// `SpecialAnim`, `Two` and `Three` of a repair dock: open, work, close.
    pub repair: [Overlay; 3],
    pub shell: [Overlay; 3],
    pub roof: Overlay,
    pub turret: Option<TurretArt>,
}

#[derive(Clone, Copy)]
enum Playback {
    State,
    Construction,
    Animated,
    WindUp,
    BunkerWall,
    Once,
}

const ACTIVE: [&str; 4] = [
    "ActiveAnim",
    "ActiveAnimTwo",
    "ActiveAnimThree",
    "ActiveAnimFour",
];
const IDLE: [&str; 2] = ["IdleAnim", "IdleAnimTwo"];

/// Sessions can advance building clocks without a renderer or decoded sprites.
pub fn has_powered_loop(section: &IniSection) -> bool {
    ACTIVE.into_iter().chain(IDLE).any(|key| {
        section.get_bool(&format!("{key}Powered")) == Some(true)
            && ["", "Damaged", "Garrisoned"]
                .iter()
                .any(|suffix| section.get(&format!("{key}{suffix}")).is_some())
    })
}

impl BuildingArt {
    /// Maximum reach either side of the ground anchor, in native pixels.
    /// Include normal attachments without decoding their frames.
    pub fn idle_extent(&self) -> (u32, u32) {
        let layers = self
            .shell
            .iter()
            .chain([&self.roof])
            .chain(&self.active)
            .chain(&self.idle);
        let reach =
            |offset: i32, length: u16| offset.unsigned_abs() + u32::from(length).div_ceil(2);
        let mut extent = std::iter::once(&self.base)
            .chain(&self.bib)
            .chain(layers.filter_map(|layer| layer.normal.as_ref()))
            .fold((0, 0), |(x, y), layer| {
                (
                    x.max(reach(layer.offset.0, layer.size.0)),
                    y.max(reach(layer.offset.1, layer.size.1)),
                )
            });
        if let Some(turret) = &self.turret {
            extent.0 = extent.0.max(
                turret
                    .offset
                    .0
                    .unsigned_abs()
                    .saturating_add(turret.reach.0),
            );
            extent.1 = extent.1.max(
                turret
                    .offset
                    .1
                    .unsigned_abs()
                    .saturating_add(turret.reach.1),
            );
        }
        extent
    }

    pub fn load(
        vfs: &AssetFs,
        ini: &IniFile,
        image: &str,
        section: &str,
        theater: Theater,
        turret: Option<&yr_rules::BuildingTurret>,
    ) -> Option<Self> {
        let section = ini.section(section)?;
        let offset = CANVAS_OFFSET;
        let base = load_layer(vfs, ini, image, theater, offset, true, Playback::State)?;
        let bib = section
            .get("BibShape")
            .and_then(|name| load_layer(vfs, ini, name, theater, offset, true, Playback::State));
        let overlay = |key: &str, playback| load_overlay(vfs, ini, section, theater, key, playback);
        let turret = turret
            .filter(|t| t.is_voxel)
            .and_then(|t| load_turret(vfs, image, t));
        let special_playback = if section.get_bool("IsAnimDelayedFire") == Some(true) {
            Playback::WindUp
        } else {
            Playback::Animated
        };
        let bunker_walls = section.get("SpecialAnimTwo").map(|_| BunkerWallArt {
            front_up: overlay("SpecialAnim", Playback::BunkerWall),
            back_up: overlay("SpecialAnimTwo", Playback::BunkerWall),
            front_down: overlay("SpecialAnimThree", Playback::BunkerWall),
            back_down: overlay("SpecialAnimFour", Playback::BunkerWall),
        });
        Some(Self {
            base,
            construction: construction_layer(vfs, ini, section, theater, offset),
            bib,
            active: ACTIVE
                .iter()
                .map(|key| overlay(key, Playback::Animated))
                .collect(),
            idle: IDLE.map(|key| overlay(key, Playback::Animated)),
            production: overlay("ProductionAnim", Playback::Animated),
            special: overlay("SpecialAnim", special_playback),
            bunker_walls,
            // Only depots and shipyards set the repair clock that draws these.
            repair: [
                ("SpecialAnim", Playback::Once),
                ("SpecialAnimTwo", Playback::Animated),
                ("SpecialAnimThree", Playback::Once),
            ]
            .map(|(key, playback)| overlay(key, playback)),
            // The hull covers the interior but passes under the arch.
            shell: ["UnderDoorAnim", "UnderRoofDoorAnim", "RoofDeployingAnim"]
                .map(|key| overlay(key, Playback::State)),
            roof: overlay("DeployingAnim", Playback::State),
            turret,
        })
    }
}

fn load_turret(vfs: &AssetFs, image: &str, turret: &yr_rules::BuildingTurret) -> Option<TurretArt> {
    let offset = (
        CANVAS_OFFSET.0.checked_add(turret.x)?,
        CANVAS_OFFSET.1.checked_add(turret.y)?,
    );
    let model = crate::voxels::VoxelModel::load_building_turret(vfs, &turret.anim, image)?;
    Some(TurretArt {
        anim: turret.anim.to_ascii_uppercase(),
        image: image.to_ascii_uppercase(),
        offset,
        behind_base: turret.z_adjust > 0,
        reach: model.bounding_reach(),
    })
}

fn load_overlay(
    vfs: &AssetFs,
    ini: &IniFile,
    section: &IniSection,
    theater: Theater,
    key: &str,
    playback: Playback,
) -> Overlay {
    let offset = CANVAS_OFFSET;
    let load = |name: &str| {
        let coord = |axis| match section.get(&format!("{key}{axis}")) {
            Some(v) => v.parse::<i32>().ok(),
            None => Some(0),
        };
        let offset = (
            offset.0.checked_add(coord("X")?)?,
            offset.1.checked_add(coord("Y")?)?,
        );
        let shadow = ini
            .section(name)
            .and_then(|s| s.get_bool("Shadow"))
            .unwrap_or(false);
        let mut layer = load_layer(vfs, ini, name, theater, offset, shadow, playback)?;
        layer.powered = section.get_bool(&format!("{key}Powered")).unwrap_or(false);
        Some(layer)
    };
    Overlay {
        normal: section.get(key).and_then(load),
        damaged: section.get(&format!("{key}Damaged")).and_then(load),
        garrisoned: section
            .get(&format!("{key}Garrisoned"))
            .and_then(load)
            .map(Box::new),
    }
}

/// The placement clock uses the same validated ranges as the sprite bank.
/// No decoded frames are needed when a session runs without a renderer.
pub struct PlacementClip {
    normal: Option<Clip>,
    damaged: Option<Clip>,
}

impl PlacementClip {
    pub fn load(vfs: &AssetFs, rules: &yr_rules::Rules, ini: &IniFile, id: &str) -> Option<Self> {
        let building = rules.buildings.get(id)?;
        if building.construction_yard != Some(true) {
            return None;
        }
        let section = ini.section(&building.art.as_ref()?.section)?;
        let overlay = load_overlay(
            vfs,
            ini,
            section,
            vfs.theater()?,
            "ProductionAnim",
            Playback::Animated,
        );
        let normal = overlay.normal.map(|layer| layer.clip);
        let damaged = overlay.damaged.map(|layer| layer.clip);
        normal.or(damaged)?;
        Some(Self { normal, damaged })
    }

    pub fn playing(&self, age: u64, damaged: bool) -> bool {
        self.damaged
            .filter(|_| damaged)
            .or(self.normal)
            .and_then(|clip| clip.frame_once(age))
            .is_some()
    }
}

/// One-shot `SpecialAnim` range and delay for a delayed-fire defence site.
pub struct WindUpClip {
    normal: Option<Clip>,
    damaged: Option<Clip>,
}

impl WindUpClip {
    pub fn load(vfs: &AssetFs, rules: &yr_rules::Rules, ini: &IniFile, id: &str) -> Option<Self> {
        let building = rules.buildings.get(id)?;
        let art = building.art.as_ref().filter(|a| a.anim_delayed_fire)?;
        let section = ini.section(&art.section)?;
        let overlay = load_overlay(
            vfs,
            ini,
            section,
            vfs.theater()?,
            "SpecialAnim",
            Playback::WindUp,
        );
        let normal = overlay.normal.map(|layer| layer.clip);
        let damaged = overlay.damaged.map(|layer| layer.clip);
        normal.or(damaged)?;
        Some(Self { normal, damaged })
    }

    pub fn playing(&self, age: u64, damaged: bool) -> bool {
        self.damaged
            .filter(|_| damaged)
            .or(self.normal)
            .and_then(|clip| clip.frame_once(age))
            .is_some()
    }
}

fn construction_layer(
    vfs: &AssetFs,
    ini: &IniFile,
    section: &IniSection,
    theater: Theater,
    offset: (i32, i32),
) -> Option<Layer> {
    let name = section.get("Buildup")?.trim();
    if name.is_empty() {
        return None;
    }
    load_layer(
        vfs,
        ini,
        name,
        theater,
        offset,
        true,
        Playback::Construction,
    )
}

/// Construction sheets pair each body frame with a shadow in the second half.
/// Keep just the playback range and delay in the session, never the pixels.
#[derive(Clone, Copy)]
pub struct ConstructionClip(Clip);

impl ConstructionClip {
    pub fn load(vfs: &AssetFs, rules: &yr_rules::Rules, ini: &IniFile, id: &str) -> Option<Self> {
        let minutes = rules.globals.buildup_time?.units();
        if minutes <= 0 {
            return None;
        }
        let building = rules.buildings.get(id)?;
        let section = ini.section(&building.art.as_ref()?.section)?;
        let layer = construction_layer(vfs, ini, section, vfs.theater()?, (0, 0))?;
        // Estimate delay from the full SHP count, including shadow entries.
        // Using just the bodies doubles the observed Yuri yard duration.
        let ticks = u64::try_from(i128::from(minutes) * 900 / 1_000_000).ok()?;
        let entries = 2 * layer.frames as u64;
        let delay = NonZeroU64::new(ticks / entries).unwrap_or(NonZeroU64::MIN);
        Some(Self(Clip {
            delay,
            ..layer.clip
        }))
    }

    pub fn frame(self, age: u64) -> Option<usize> {
        self.0.frame_once(age)
    }

    pub fn duration_ticks(self) -> Option<u32> {
        let count = (self.0.end - self.0.start) as u64;
        u32::try_from(count.checked_mul(self.0.delay.get())?).ok()
    }
}

fn load_layer(
    vfs: &AssetFs,
    ini: &IniFile,
    name: &str,
    theater: Theater,
    offset: (i32, i32),
    shadow: bool,
    playback: Playback,
) -> Option<Layer> {
    let section = ini.section(name);
    let image = section.and_then(|s| s.get("Image")).unwrap_or(name);
    let file = crate::building_shp_candidates(&image.to_ascii_uppercase(), theater)
        .into_iter()
        .find(|file| vfs.read(file).is_some())?;
    let shp = ShpFile::parse(vfs.read(&file)?).ok()?;
    if matches!(playback, Playback::Construction) && !shp.frames.len().is_multiple_of(2) {
        return None;
    }
    // Some flag clips use every frame for colour. Other attachments keep
    // their shadow half even when the game does not draw it.
    let full_clip = !shadow
        && matches!(
            playback,
            Playback::Animated | Playback::WindUp | Playback::BunkerWall | Playback::Once
        )
        && section
            .and_then(|s| s.get("LoopEnd"))
            .and_then(|v| v.parse::<usize>().ok())
            == Some(shp.frames.len());
    let frames = if full_clip {
        shp.frames.len()
    } else {
        shp.frames.len() / 2
    };
    if frames == 0 {
        return None;
    }
    // Static body/shell sheets select health states from the actual SHP.
    // Their unused loop metadata can claim frames absent from retail art.
    let clip = match (section, playback) {
        (Some(section), Playback::Animated) => Clip::parse(section, frames)?,
        (Some(section), Playback::WindUp) => Clip::parse_wind_up(section, frames)?,
        (Some(section), Playback::BunkerWall) => Clip::parse_bunker_wall(section, frames)?,
        (Some(section), Playback::Once) => Clip::parse_once(section, frames)?,
        _ => Clip {
            start: 0,
            end: frames,
            delay: NonZeroU64::MIN,
        },
    };
    let reverse = section.and_then(|s| s.get_bool("Reverse")) == Some(true);
    Some(Layer {
        file,
        size: (shp.width, shp.height),
        offset,
        shadow,
        frames,
        clip,
        powered: false,
        reverse,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_uses_exclusive_end_and_bounded_integer_clock() {
        let ini = IniFile::parse("[A]\nStart=3\nLoopStart=3\nLoopEnd=6\nRate=200\n");
        let clip = Clip::parse(ini.section("A").unwrap(), 6).unwrap();
        assert_eq!(
            [0, 3, 4, 7, 8, 11, 12].map(|t| clip.frame(t)),
            [3, 3, 4, 4, 5, 5, 3]
        );
        assert!((3..6).contains(&clip.frame(u64::MAX)));
        let ini = IniFile::parse(&format!("[A]\nRate={}\n", u64::MAX));
        let clip = Clip::parse(ini.section("A").unwrap(), 6).unwrap();
        assert_eq!(clip.frame(3), 3);
        assert!(clip.frame(u64::MAX) < 6);
        let ini = IniFile::parse("[A]\nLoopEnd=6");
        let clip = Clip::parse(ini.section("A").unwrap(), 6).unwrap();
        assert_eq!(clip.frame(1), 1);
        println!("Rate=200 holds four ticks. Missing Rate uses the one-tick delay.");
    }

    #[test]
    fn hostile_clips_are_rejected() {
        for value in [
            "LoopStart=-1",
            "LoopStart=6",
            "LoopEnd=7",
            "LoopEnd=0",
            "Rate=0",
            "Rate=-1",
            "LoopStart=oops",
            "Start=oops",
            "LoopEnd=18446744073709551616",
        ] {
            let ini = IniFile::parse(&format!("[A]\n{value}\n"));
            assert!(
                Clip::parse(ini.section("A").unwrap(), 6).is_none(),
                "{value}"
            );
        }
    }

    #[test]
    fn one_shot_stops_at_the_exclusive_end() {
        let ini = IniFile::parse("[A]\nLoopStart=3\nLoopEnd=6\nRate=225\n");
        let clip = Clip::parse(ini.section("A").unwrap(), 6).unwrap();
        assert_eq!(
            [0, 3, 4, 8, 11, 12].map(|t| clip.frame_once(t)),
            [Some(3), Some(3), Some(4), Some(5), Some(5), None]
        );
        assert_eq!(clip.frame_once(u64::MAX), None);
    }

    #[test]
    fn a_dock_clip_played_once_reads_end_as_a_count() {
        let once = |text: &str, frames| {
            let ini = IniFile::parse(&format!("[A]\n{text}\n"));
            Clip::parse_once(ini.section("A").unwrap(), frames).map(|c| (c.start, c.end))
        };
        assert_eq!(once("Start=0\nEnd=10", 20), Some((0, 10)));
        assert_eq!(once("Start=10\nEnd=10", 20), Some((10, 20)));
        assert_eq!(once("Start=29\nEnd=21", 100), Some((29, 50)));
        // Numbered from one, as the Outpost's arm is.
        assert_eq!(once("Start=1\nEnd=10", 20), Some((0, 10)));
        assert_eq!(once("Start=11\nEnd=20", 20), Some((10, 20)));
        // A range past the sheet is not cut to fit.
        assert_eq!(once("Start=0\nEnd=21", 20), None);
        assert_eq!(once("Start=11\nEnd=21", 20), None);
        assert_eq!(
            once("Start=1\nLoopStart=1\nLoopEnd=6\nEnd=2", 36),
            Some((1, 6))
        );
        assert_eq!(once("Start=3", 8), Some((3, 8)));
        for bad in [
            "Start=8",
            "Start=8\nEnd=2",
            "Start=5\nEnd=0",
            "End=oops",
            "LoopEnd=9",
        ] {
            assert_eq!(once(bad, 8), None, "{bad}");
        }
        let ini = IniFile::parse("[A]\nStart=2\nEnd=6\nRate=200\n");
        let clip = Clip::parse_once(ini.section("A").unwrap(), 8).unwrap();
        assert_eq!(clip.duration(), 20);
    }

    #[test]
    fn clip_parse_ignores_end_and_wind_up_clip_reads_inclusive_end() {
        // Ordinary building clips ignore End=. Installed service depots name an
        // End= at or before their Start=.
        let ordinary = IniFile::parse(
            "[DEPOTD]\nStart=10\nEnd=10\nRate=200\n\
             [NADEPT]\nStart=50\nEnd=22\nRate=400\n",
        );
        let depot = Clip::parse(ordinary.section("DEPOTD").unwrap(), 20).unwrap();
        assert_eq!((depot.start, depot.end), (10, 20));
        let nadept = Clip::parse(ordinary.section("NADEPT").unwrap(), 100).unwrap();
        assert_eq!((nadept.start, nadept.end), (50, 100));

        // Wind-up clips read End= as the inclusive last frame when LoopEnd is absent.
        let ini = IniFile::parse(
            "[NORMAL]\nStart=0\nEnd=9\nRate=300\n\
             [DAMAGED]\nStart=10\nEnd=19\nRate=300\n\
             [BOTH]\nStart=0\nEnd=9\nLoopEnd=4\nRate=300\n",
        );
        let normal = Clip::parse_wind_up(ini.section("NORMAL").unwrap(), 20).unwrap();
        assert_eq!(normal.frame_once(0), Some(0));
        assert_eq!(normal.frame_once(2), Some(0));
        assert_eq!(normal.frame_once(3), Some(1));
        assert_eq!(normal.frame_once(27), Some(9));
        assert_eq!(normal.frame_once(29), Some(9));
        assert_eq!(normal.frame_once(30), None);
        let damaged = Clip::parse_wind_up(ini.section("DAMAGED").unwrap(), 20).unwrap();
        assert_eq!(damaged.frame_once(0), Some(10));
        assert_eq!(damaged.frame_once(29), Some(19));
        assert_eq!(damaged.frame_once(30), None);
        let both = Clip::parse_wind_up(ini.section("BOTH").unwrap(), 20).unwrap();
        assert_eq!(both.frame_once(9), Some(3));
        assert_eq!(both.frame_once(12), None);
        for bad in [
            "Start=0\nEnd=20",
            "Start=10\nEnd=9",
            "Start=0\nEnd=-1",
            "Start=0\nEnd=oops",
            &format!("Start=0\nEnd={}", usize::MAX),
        ] {
            let ini = IniFile::parse(&format!("[BAD]\n{bad}\n"));
            assert!(
                Clip::parse_wind_up(ini.section("BAD").unwrap(), 20).is_none(),
                "{bad}"
            );
        }
    }

    #[test]
    fn bunker_wall_clips_rise_to_hold_and_lower_in_reverse() {
        let ini = IniFile::parse(
            "[UP]\nStart=0\nLoopStart=9\nLoopEnd=10\nRate=220\n\
             [UPD]\nStart=10\nLoopStart=19\nLoopEnd=20\nRate=220\n\
             [DOWN]\nStart=0\nEnd=9\nReverse=yes\nRate=440\n\
             [DOWND]\nStart=10\nEnd=19\nReverse=yes\nRate=440\n",
        );
        let up = Clip::parse_bunker_wall(ini.section("UP").unwrap(), 20).unwrap();
        assert_eq!((up.start, up.end), (0, 10));
        assert_eq!(up.frame_hold(0), 0);
        assert_eq!(up.frame_hold(u64::MAX), 9);

        let upd = Clip::parse_bunker_wall(ini.section("UPD").unwrap(), 20).unwrap();
        assert_eq!((upd.start, upd.end), (10, 20));
        assert_eq!(upd.frame_hold(0), 10);
        assert_eq!(upd.frame_hold(u64::MAX), 19);

        let down = Clip::parse_bunker_wall(ini.section("DOWN").unwrap(), 20).unwrap();
        assert_eq!((down.start, down.end), (0, 10));
        assert_eq!(down.frame_reverse_once(0), Some(9));
        let delay = down.delay.get();
        assert_eq!(down.frame_reverse_once(9 * delay), Some(0));
        assert_eq!(down.frame_reverse_once(10 * delay), None);

        let downd = Clip::parse_bunker_wall(ini.section("DOWND").unwrap(), 20).unwrap();
        assert_eq!(downd.frame_reverse_once(0), Some(19));
        assert_eq!(downd.frame_reverse_once(9 * downd.delay.get()), Some(10));
        assert_eq!(downd.frame_reverse_once(10 * downd.delay.get()), None);

        for bad in ["Start=0\nEnd=20", "Start=10\nEnd=9", "Start=0\nLoopEnd=21"] {
            let bad_ini = IniFile::parse(&format!("[BAD]\n{bad}\n"));
            assert!(
                Clip::parse_bunker_wall(bad_ini.section("BAD").unwrap(), 20).is_none(),
                "{bad}"
            );
        }
    }

    #[test]
    fn only_the_wind_up_clips_of_the_installed_buildings_read_end() {
        let Some(dir) = crate::retail_support::install_dir() else {
            eprintln!("skip: retail install not present");
            return;
        };
        let mut fs = AssetFs::open(&dir).expect("retail install opens");
        let art = fs.read_ini("ARTMD.INI").expect("ARTMD.INI");
        let rules = yr_rules::Rules::load(&fs.read_ini("RULESMD.INI").expect("RULESMD.INI"), &art);
        let (mut plain, mut wind_ups) = (0, 0);
        for theater in Theater::ALL {
            fs.set_theater(theater);
            for b in rules.buildings.iter() {
                let Some(section) = b.art.as_ref().map(|a| a.section.as_str()) else {
                    continue;
                };
                let Some(loaded) =
                    BuildingArt::load(&fs, &art, &b.image, section, theater, b.turret.as_ref())
                else {
                    continue;
                };
                let winds_up = ["ATESLA", "TESLA"].contains(&b.id.as_str());
                let slots = ACTIVE
                    .iter()
                    .zip(&loaded.active)
                    .chain(IDLE.iter().zip(&loaded.idle))
                    .chain([
                        (&"ProductionAnim", &loaded.production),
                        (&"SpecialAnim", &loaded.special),
                    ]);
                for (slot, overlay) in slots {
                    for (variant, layer) in [
                        ("", overlay.normal.as_ref()),
                        ("Damaged", overlay.damaged.as_ref()),
                        ("Garrisoned", overlay.garrisoned.as_deref()),
                    ] {
                        let Some(layer) = layer else { continue };
                        let key = format!("{slot}{variant}");
                        let name = art.value(section, &key).unwrap();
                        let case = format!("{} {key} {theater:?}", b.id);
                        let clip = (layer.clip.start, layer.clip.end, layer.clip.delay.get());
                        if winds_up && *slot == "SpecialAnim" {
                            let first = if variant.is_empty() { 0 } else { 10 };
                            assert_eq!(clip, (first, first + 10, 3), "{case}");
                            wind_ups += 1;
                        } else if art.value(name, "End").is_some()
                            && art.value(name, "LoopEnd").is_none()
                        {
                            // `End` is there, and the clip still runs to the end of the sheet.
                            assert_eq!(layer.clip.end, layer.frames, "{case}");
                            plain += 1;
                        }
                    }
                }
            }
        }
        println!("{plain} clips with End run to the end of the sheet");
        assert_eq!(wind_ups, Theater::ALL.len() * 4);
        assert!(plain > 0);
    }

    #[test]
    fn the_damaged_outpost_repair_clips_cover_the_two_ten_frame_sequences() {
        // CTOUTP_A.SHP and CTOUTP_C.SHP have 40 frames, so 20 colour
        // frames: frames 0..9 and 10..19 are the two ten-frame arm sequences.
        // CAOUTP_A is Start=1 End=10 and CAOUTP_AD is Start=11 End=20.
        let once = |text: &str| {
            let ini = IniFile::parse(&format!("[A]\n{text}\nRate=200\n"));
            Clip::parse_once(ini.section("A").unwrap(), 20).map(|c| (c.start, c.end))
        };
        assert_eq!(once("Start=1\nEnd=10"), Some((0, 10)), "normal open");
        assert_eq!(once("Start=11\nEnd=20"), Some((10, 20)), "damaged open");
    }

    #[test]
    fn the_loaded_damaged_outpost_repair_arm_uses_its_damaged_art() {
        let Some(dir) = crate::retail_support::install_dir() else {
            return;
        };
        let mut fs = AssetFs::open(&dir).expect("retail install opens");
        fs.set_theater(Theater::Temperate);
        let art = fs.read_ini("ARTMD.INI").expect("ARTMD.INI");
        let rules = yr_rules::Rules::load(&fs.read_ini("RULESMD.INI").expect("RULESMD.INI"), &art);
        let b = rules
            .buildings
            .iter()
            .find(|b| b.id == "CAOUTP")
            .expect("CAOUTP");
        let section = b.art.as_ref().unwrap().section.as_str();
        let loaded = BuildingArt::load(
            &fs,
            &art,
            &b.image,
            section,
            Theater::Temperate,
            b.turret.as_ref(),
        )
        .expect("CAOUTP art");
        for (slot, overlay) in [
            ("SpecialAnim", &loaded.repair[0]),
            ("SpecialAnimThree", &loaded.repair[2]),
        ] {
            let normal = overlay.normal.as_ref().expect("normal layer");
            let damaged = overlay
                .damaged
                .as_ref()
                .unwrap_or_else(|| panic!("CAOUTP damaged {slot} arm layer is missing"));
            assert_eq!(
                (normal.clip.start, normal.clip.end),
                (0, 10),
                "CAOUTP normal {slot}"
            );
            assert_eq!(
                (damaged.clip.start, damaged.clip.end),
                (10, 20),
                "CAOUTP damaged {slot}"
            );
        }
    }
}
