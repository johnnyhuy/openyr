//! Bounded, one-shot retail effect canvases. Playback never advances on draw.

use crate::sprites::Sprite;
use std::collections::{HashMap, VecDeque};
use std::num::NonZeroU64;
use yr_assets::AssetFs;
use yr_formats::{IniFile, IniSection, Palette, ShpFile};

const MAX_CACHED_FRAMES: usize = 64;
const MAX_CACHED_CLIPS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamageSmokeSpec {
    pub particle: String,
    pub interval: u64,
    pub cap: usize,
}

pub(crate) fn damage_smoke_spec(
    rules: &IniFile,
    kind: &str,
    hp: i64,
    max_hp: i64,
) -> Option<DamageSmokeSpec> {
    let threshold = yr_rules::condition_yellow(rules)?;
    if !emits(threshold, hp, max_hp) {
        return None;
    }
    smoke_system(rules, kind)
}

fn emits(threshold: yr_rules::Decimal, hp: i64, max_hp: i64) -> bool {
    hp > 0
        && max_hp > 0
        && i128::from(hp) * 1_000_000 <= i128::from(max_hp) * i128::from(threshold.units())
}

/// Timing and emission rules for advancing a match without a sprite cache.
pub struct SmokeProfile {
    pub spec: DamageSmokeSpec,
    threshold: yr_rules::Decimal,
    frames: u64,
    advance: u64,
}

impl SmokeProfile {
    pub fn load(fs: &AssetFs, rules: &IniFile, kind: &str) -> Option<Self> {
        let threshold = yr_rules::condition_yellow(rules)?;
        let spec = smoke_system(rules, kind)?;
        let clip = Clip::load_smoke(fs, rules, &spec.particle)?;
        Some(Self {
            spec,
            threshold,
            frames: (clip.end - clip.start) as u64,
            advance: clip.delay.get(),
        })
    }

    pub fn emits(&self, hp: i64, max_hp: i64, tick: u64) -> bool {
        tick.is_multiple_of(self.spec.interval) && emits(self.threshold, hp, max_hp)
    }

    pub fn alive(&self, age: u64) -> bool {
        smoke_phase(age, self.advance) < self.frames
    }
}

fn smoke_system(rules: &IniFile, kind: &str) -> Option<DamageSmokeSpec> {
    let systems: Vec<_> = rules
        .value(kind, "DamageParticleSystems")?
        .split(',')
        .map(str::trim)
        .take(33)
        .collect();
    if systems.len() > 32 {
        return None;
    }
    systems.into_iter().find_map(|name| {
        if !safe_name(name) {
            return None;
        }
        let system = rules.section(name)?;
        if !system.get("BehavesLike")?.eq_ignore_ascii_case("Smoke")
            || system.get_bool("Spawns") != Some(true)
        {
            return None;
        }
        let particle = system.get("HoldsWhat")?;
        let frames: u64 = system.get("SpawnFrames")?.parse().ok()?;
        let cap: usize = system.get("ParticleCap")?.parse().ok()?;
        if !safe_name(particle) || !(1..=240).contains(&frames) || !(1..=64).contains(&cap) {
            return None;
        }
        Some(DamageSmokeSpec {
            particle: particle.to_ascii_uppercase(),
            interval: frames.div_ceil(4),
            cap,
        })
    })
}

/// An animation or its sound in each damage band. Keep missing entries
/// in place so a silent or invalid band cannot shift the later ones.
pub struct ImpactList<T>(Vec<Option<T>>);

impl<T> ImpactList<T> {
    pub fn load<'a>(
        section: &'a IniSection,
        mut resolve: impl FnMut(&'a str) -> Option<T>,
    ) -> Option<Self> {
        if section.get_bool("EMEffect") == Some(true) {
            return None;
        }
        let mut entries = Vec::new();
        for name in section.get("AnimList")?.split(',').map(str::trim) {
            if entries.len() == 128 {
                return None;
            }
            entries.push(if safe_name(name) { resolve(name) } else { None });
        }
        entries.iter().any(Option::is_some).then_some(Self(entries))
    }

    /// The delivered damage before armour selects a 25-point band.
    pub fn get(&self, damage: i64) -> Option<&T> {
        if damage <= 0 {
            return None;
        }
        let index = usize::try_from(damage / 25).ok()?.min(self.0.len() - 1);
        self.0[index].as_ref()
    }
}

pub(crate) fn impact_name(section: &IniSection, damage: i64) -> Option<String> {
    ImpactList::load(section, Some)?
        .get(damage)
        .map(|name| name.to_string())
}

struct Clip {
    file: String,
    start: usize,
    end: usize,
    loop_start: usize,
    loop_end: usize,
    loop_count: u64,
    delay: NonZeroU64,
    /// Smoke steps on the first behaviour tick and uses StateAIAdvance.
    particle: bool,
    alpha: u8,
}

/// Source-frame offset for an even particle stamp whose residue is 0.
///
/// Smoke behaviour at `0x62c344` steps when
/// `(stamp + MaxEC - lifetime) % (StateAIAdvance + (stamp & 1))` is 0,
/// then decrements the remaining life. An even stamp uses
/// `StateAIAdvance` itself. Residue 0 steps on the first behaviour tick
/// and again every `StateAIAdvance` ticks after that. Age 0 is the
/// emission sample, before that tick.
pub(crate) fn smoke_phase(age: u64, advance: u64) -> u64 {
    age.checked_sub(1)
        .and_then(|elapsed| elapsed.checked_div(advance))
        .map(|steps| steps + 1)
        .unwrap_or(0)
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Clip {
    /// Only a clip that somebody else ends may loop without one.
    fn load(fs: &AssetFs, art: &IniFile, name: &str, endless: bool) -> Option<Self> {
        if !safe_name(name) {
            return None;
        }
        let section = art.section(name);
        let image = section.and_then(|s| s.get("Image")).unwrap_or(name);
        if !safe_name(image) {
            return None;
        }
        let file = format!("{image}.SHP");
        let shp = ShpFile::parse(fs.read(&file)?).ok()?;
        // Optional effects cannot allocate arbitrary canvases or populate
        // a cache from hostile header counts. Parsing also bounds by bytes.
        if shp.width == 0
            || shp.height == 0
            || shp.width > 512
            || shp.height > 512
            || shp.frames.len() > 256
        {
            return None;
        }
        let number = |key, default| match section.and_then(|s| s.get(key)) {
            Some(v) => v.parse::<u64>().ok(),
            None => Some(default),
        };
        // Flaming infantry have eight running groups before their collapse,
        // followed by a separate half-sheet. Only present the collapse here;
        // original running motion and its transition still need observation.
        let (first, limit) = if section.and_then(|s| s.get_bool("IsFlamingGuy")) == Some(true) {
            let running = usize::try_from(number("RunningFrames", 0)?).ok()?;
            let first = running.checked_mul(8)?;
            let limit = shp.frames.len() / 2;
            if running == 0 || shp.frames.len() % 2 != 0 || first >= limit {
                return None;
            }
            (first, limit)
        } else {
            (0, shp.frames.len())
        };
        let start = usize::try_from(number("Start", first as u64)?).ok()?;
        let end = usize::try_from(number("End", limit as u64)?).ok()?;
        let loop_start = usize::try_from(number("LoopStart", start as u64)?).ok()?;
        let loop_end = usize::try_from(number("LoopEnd", end as u64)?).ok()?;
        let forever = section.and_then(|s| s.get("LoopCount")) == Some("-1");
        let loop_count = if endless && forever {
            u64::MAX
        } else {
            number("LoopCount", 1).filter(|count| (1..=1024).contains(count))?
        };
        let delay = crate::anim_clock::frame_delay(section.and_then(|s| s.get("Rate")))?;
        let translucent = section
            .and_then(|s| s.get_bool("Translucent"))
            .unwrap_or(false);
        let transparency = number("Translucency", if translucent { 50 } else { 0 })?;
        if start < first
            || start >= end
            || end > limit
            || loop_start < start
            || loop_start >= loop_end
            || loop_end > end
            || transparency > 100
        {
            return None;
        }
        Some(Self {
            file,
            start,
            end,
            loop_start,
            loop_end,
            loop_count,
            delay,
            particle: false,
            alpha: (255 * (100 - transparency) / 100) as u8,
        })
    }

    fn frame(&self, ticks: u64) -> Option<usize> {
        let phase = if self.particle {
            u128::from(smoke_phase(ticks, self.delay.get()))
        } else {
            u128::from(ticks / self.delay)
        };
        let prefix = (self.loop_start - self.start) as u128;
        if phase < prefix {
            return Some(self.start + phase as usize);
        }
        let phase = phase - prefix;
        let span = (self.loop_end - self.loop_start) as u128;
        let repeated = span * u128::from(self.loop_count);
        if phase < repeated {
            return Some(self.loop_start + (phase % span) as usize);
        }
        let tail = phase - repeated;
        (tail < (self.end - self.loop_end) as u128).then(|| self.loop_end + tail as usize)
    }

    fn load_smoke(fs: &AssetFs, rules: &IniFile, name: &str) -> Option<Self> {
        if !safe_name(name) {
            return None;
        }
        let section = rules.section(name)?;
        if !section.get("BehavesLike")?.eq_ignore_ascii_case("Smoke")
            || section.get_bool("DeleteOnStateLimit") != Some(true)
        {
            return None;
        }
        let image = section.get("Image")?;
        if !safe_name(image) {
            return None;
        }
        let file = format!("{image}.SHP");
        let shp = ShpFile::parse(fs.read(&file)?).ok()?;
        let number = |key, default| match section.get(key) {
            Some(v) => v.parse::<u64>().ok(),
            None => Some(default),
        };
        let start = usize::try_from(number("StartFrame", 0)?).ok()?;
        let end = usize::try_from(number("EndStateAI", 0)?).ok()?;
        let advance = number("StateAIAdvance", 0)?;
        let transparency = number("Translucency", 0)?;
        if shp.width == 0
            || shp.height == 0
            || shp.width > 512
            || shp.height > 512
            || shp.frames.len() > 256
            || start >= end
            || end > shp.frames.len()
            || !(1..=240).contains(&advance)
            || transparency > 100
        {
            return None;
        }
        Some(Self {
            file,
            start,
            end,
            loop_start: start,
            loop_end: end,
            loop_count: 1,
            delay: NonZeroU64::new(advance)?,
            particle: true,
            alpha: (255 * (100 - transparency) / 100) as u8,
        })
    }
}

#[derive(Default)]
pub(crate) struct Effects {
    clips: HashMap<String, Option<Clip>>,
    clip_order: VecDeque<String>,
    frames: HashMap<(String, usize), Option<Sprite>>,
    order: VecDeque<(String, usize)>,
}

impl Effects {
    fn cached_clip(&mut self, key: String, load: impl FnOnce() -> Option<Clip>) -> Option<&Clip> {
        if !self.clips.contains_key(&key) {
            // Missing optional art participates in FIFO eviction too, so a
            // full history cannot permanently suppress later valid effects.
            if self.clips.len() >= MAX_CACHED_CLIPS {
                if let Some(old) = self.clip_order.pop_front() {
                    self.clips.remove(&old);
                }
            }
            self.clip_order.push_back(key.clone());
            self.clips.insert(key.clone(), load());
        }
        self.clips.get(&key)?.as_ref()
    }

    fn clip(&mut self, fs: &AssetFs, art: &IniFile, name: &str) -> Option<&Clip> {
        if !safe_name(name) {
            return None;
        }
        self.cached_clip(name.into(), || Clip::load(fs, art, name, false))
    }

    pub fn alive(&mut self, fs: &AssetFs, art: &IniFile, name: &str, ticks: u64) -> bool {
        self.clip(fs, art, name)
            .and_then(|c| c.frame(ticks))
            .is_some()
    }

    pub fn get(&mut self, fs: &AssetFs, art: &IniFile, name: &str, ticks: u64) -> Option<&Sprite> {
        let clip = self.clip(fs, art, name)?;
        let frame = clip.frame(ticks)?;
        let file = clip.file.clone();
        let alpha = clip.alpha;
        self.sprite(fs, name, frame, &file, alpha)
    }

    /// A clip that lasts as long as its cause, such as mind control.
    pub fn lasting(
        &mut self,
        fs: &AssetFs,
        art: &IniFile,
        name: &str,
        ticks: u64,
    ) -> Option<&Sprite> {
        let clip = (self.cached_clip(format!("lasting:{name}"), || {
            Clip::load(fs, art, name, true)
        }))?;
        let frame = clip.frame(ticks)?;
        let file = clip.file.clone();
        let alpha = clip.alpha;
        self.sprite(fs, name, frame, &file, alpha)
    }

    // The observed window has a bright core. Preserve the palette intensity
    // unless the clip specifies an explicit transparency percentage.
    pub fn window(
        &mut self,
        fs: &AssetFs,
        art: &IniFile,
        name: &str,
        ticks: u64,
    ) -> Option<&Sprite> {
        let clip = self.clip(fs, art, name)?;
        let frame = clip.frame(ticks)?;
        let file = clip.file.clone();
        let alpha = if art.value(name, "Translucency").is_some() {
            clip.alpha
        } else {
            255
        };
        self.sprite(fs, &format!("window:{name}"), frame, &file, alpha)
    }

    fn smoke_clip(&mut self, fs: &AssetFs, rules: &IniFile, name: &str) -> Option<&Clip> {
        if !safe_name(name) {
            return None;
        }
        // Particle names cannot alias animation names with different clocks.
        self.cached_clip(format!("smoke:{name}"), || {
            Clip::load_smoke(fs, rules, name)
        })
    }

    pub fn smoke_alive(&mut self, fs: &AssetFs, rules: &IniFile, name: &str, age: u64) -> bool {
        self.smoke_clip(fs, rules, name)
            .and_then(|c| c.frame(age))
            .is_some()
    }

    pub fn smoke(
        &mut self,
        fs: &AssetFs,
        rules: &IniFile,
        name: &str,
        age: u64,
    ) -> Option<&Sprite> {
        let clip = self.smoke_clip(fs, rules, name)?;
        let frame = clip.frame(age)?;
        let file = clip.file.clone();
        let alpha = clip.alpha;
        self.sprite(fs, &format!("smoke:{name}"), frame, &file, alpha)
    }

    fn sprite(
        &mut self,
        fs: &AssetFs,
        name: &str,
        frame: usize,
        file: &str,
        alpha: u8,
    ) -> Option<&Sprite> {
        let key = (name.to_string(), frame);
        if !self.frames.contains_key(&key) {
            let sprite = (|| {
                let pal = Palette::parse(fs.read("ANIM.PAL")?)?;
                let shp = ShpFile::parse(fs.read(file)?).ok()?;
                let rgba = shp
                    .decode_frame_canvas(frame)
                    .ok()?
                    .into_iter()
                    .flat_map(|index| {
                        if index == 0 {
                            [0; 4]
                        } else {
                            let [r, g, b, _] = pal.rgba(index);
                            [r, g, b, alpha]
                        }
                    })
                    .collect();
                Some(Sprite {
                    w: u32::from(shp.width),
                    h: u32::from(shp.height),
                    ax: i32::from(shp.width) / 2,
                    ay: i32::from(shp.height) / 2,
                    rgba,
                })
            })();
            if self.frames.len() >= MAX_CACHED_FRAMES {
                if let Some(old) = self.order.pop_front() {
                    self.frames.remove(&old);
                }
            }
            self.order.push_back(key.clone());
            self.frames.insert(key.clone(), sprite);
        }
        self.frames.get(&key)?.as_ref()
    }
}

#[cfg(test)]
mod tests;
