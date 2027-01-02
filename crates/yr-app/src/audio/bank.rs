//! Retail sound definitions and lazily decoded PCM, owned by the app thread.

use super::mixer::{Bus, EffectLimit, EffectPriority, Playback};
use crate::match_config::Side;
use std::collections::BTreeMap;
use std::sync::Arc;
use yr_assets::AssetFs;
use yr_formats::audio::{
    decode_wav_with_cancel, parse_bag_index_with_cancel, AudFile, AudioError, BagEntry, Pcm,
};
use yr_formats::{CsfError, CsfFile, IniFile, MixArchive};

struct Bank {
    container: Option<String>,
    bag_range: std::ops::Range<usize>,
    entries: Vec<BagEntry>,
}

#[derive(Clone)]
pub struct Cue {
    pub event: String,
    pub sample: String,
    pub playback: Playback,
}

#[derive(Clone)]
pub(super) struct MatchTheme {
    pub index: usize,
    pub name: String,
    pub sample: String,
}

pub struct SoundBank {
    fs: AssetFs,
    pub rules: IniFile,
    pub(super) condition_yellow: yr_rules::Decimal,
    sounds: IniFile,
    /// Typed sound data supplies event settings and their defaults.
    sound_data: yr_rules::SoundData,
    eva: IniFile,
    eva_side: Side,
    themes: IniFile,
    csf: Option<CsfFile>,
    banks: Vec<Bank>,
    cache: BTreeMap<String, Option<Arc<Pcm>>>,
    pub(super) history: super::SoundHistory,
}

pub fn read_ini(fs: &AssetFs, name: &str) -> IniFile {
    fs.read_ini(name).unwrap_or_default()
}

fn tokens(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
}

fn playable(pcm: &Pcm) -> bool {
    matches!(pcm.channels, 1 | 2)
        && (1..=192_000).contains(&pcm.sample_rate)
        && !pcm.samples.is_empty()
        && pcm.samples.len().is_multiple_of(usize::from(pcm.channels))
}

impl SoundBank {
    pub fn new(fs: AssetFs, map: &str, side: Side) -> Self {
        let mut rules = read_ini(&fs, "RULESMD.INI");
        if let Ok(bytes) = fs.read_map(map) {
            rules.merge_from(&IniFile::parse(&String::from_utf8_lossy(&bytes)));
        }
        Self::with_rules_and_cancel(fs, rules, side, &|| false)
            .expect("sound bank preparation without cancellation")
    }

    pub(super) fn with_rules_and_cancel(
        fs: AssetFs,
        rules: IniFile,
        side: Side,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        let mut banks = Vec::new();
        let read_index = |idx| match parse_bag_index_with_cancel(idx, cancelled) {
            Ok(entries) => Ok(Some(entries)),
            Err(AudioError::Cancelled) => Err("Loading cancelled"),
            Err(_) => Ok(None),
        };
        // The VFS winner covers loose overrides and expansion archives.
        // Only pair files from the same source, never an IDX with another BAG.
        if fs
            .locate("AUDIO.IDX")
            .zip(fs.locate("AUDIO.BAG"))
            .is_some_and(|(a, b)| a.source == b.source)
        {
            if let (Some(idx), Some(bag)) = (fs.read("AUDIO.IDX"), fs.read("AUDIO.BAG")) {
                if let Some(entries) = read_index(idx)? {
                    banks.push(Bank {
                        container: None,
                        bag_range: 0..bag.len(),
                        entries,
                    });
                }
            }
        }
        // Both banks are needed: YR's bank does not contain all RA2 voices.
        for container in ["AUDIOMD.MIX", "AUDIO.MIX"] {
            let Some(bytes) = fs.read(container) else {
                continue;
            };
            let Ok(mix) = MixArchive::parse(bytes) else {
                continue;
            };
            let (Some(idx), Some(bag)) = (mix.get("AUDIO.IDX"), mix.get("AUDIO.BAG")) else {
                continue;
            };
            let Some(entries) = read_index(idx)? else {
                continue;
            };
            let start = bag.as_ptr() as usize - bytes.as_ptr() as usize;
            banks.push(Bank {
                container: Some(container.into()),
                bag_range: start..start + bag.len(),
                entries,
            });
        }
        let read = |name| {
            fs.read_ini_with_cancel(name, cancelled)
                .map(Option::unwrap_or_default)
        };
        let sounds = read("SOUNDMD.INI")?;
        let sound_data = yr_rules::SoundData::load_with_cancel(&sounds, cancelled)?;
        let eva = read("EVAMD.INI")?;
        let themes = read("THEMEMD.INI")?;
        let csf = match fs
            .read("RA2MD.CSF")
            .map(|bytes| CsfFile::parse_with_cancel(bytes, cancelled))
        {
            Some(Ok(table)) => Some(table),
            Some(Err(CsfError::Cancelled)) => return Err("Loading cancelled".into()),
            _ => None,
        };
        Ok(Self {
            sounds,
            sound_data,
            eva,
            eva_side: side,
            themes,
            csf,
            fs,
            condition_yellow: yr_rules::condition_yellow(&rules).unwrap_or(yr_rules::Decimal::HALF),
            rules,
            banks,
            cache: BTreeMap::new(),
            history: Default::default(),
        })
    }

    /// File WAV/AUD first, then YR and RA2 sound banks. Failed lookups are
    /// cached too, so absent samples stay silent without repeated decoding.
    pub fn sample(&mut self, name: &str) -> Option<Arc<Pcm>> {
        let name = name.trim_start_matches('$');
        let key = name.to_ascii_uppercase();
        if let Some(hit) = self.cache.get(&key) {
            return hit.clone();
        }
        let decoded = self.decode(name).map(Arc::new);
        self.cache.insert(key, decoded.clone());
        decoded
    }

    fn decode(&self, name: &str) -> Option<Pcm> {
        self.decode_with_cancel(name, &|| false)
            .expect("audio decoding without cancellation")
    }

    fn decode_with_cancel(
        &self,
        name: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Pcm>, AudioError> {
        let has_ext = name.contains('.');
        for file in if has_ext {
            vec![name.to_string()]
        } else {
            vec![format!("{name}.WAV"), format!("{name}.AUD")]
        } {
            if let Some(data) = self.fs.read(&file) {
                let decoded = if data.starts_with(b"RIFF") {
                    decode_wav_with_cancel(data, cancelled)
                } else {
                    AudFile::decode_with_cancel(data, cancelled)
                };
                match decoded {
                    Ok(pcm) if playable(&pcm) => return Ok(Some(pcm)),
                    Err(error @ AudioError::Cancelled) => return Err(error),
                    _ => {}
                }
            }
        }
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        for bank in &self.banks {
            let Some(entry) = bank
                .entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(stem))
            else {
                continue;
            };
            let Some(data) = self
                .fs
                .read(bank.container.as_deref().unwrap_or("AUDIO.BAG"))
            else {
                return Ok(None);
            };
            let Some(bag) = data.get(bank.bag_range.clone()) else {
                continue;
            };
            match entry.decode_with_cancel(bag, cancelled) {
                Ok(pcm) if playable(&pcm) => return Ok(Some(pcm)),
                Err(error @ AudioError::Cancelled) => return Err(error),
                _ => {}
            }
        }
        Ok(None)
    }

    fn effect_priority(&self, event: &str) -> EffectPriority {
        let declared = self
            .sound_data
            .events
            .get(event)
            .and_then(|e| e.priority.as_deref());
        [declared, self.sound_data.defaults.priority.as_deref()]
            .into_iter()
            .flatten()
            .find_map(|value| {
                [
                    ("low", EffectPriority::Low),
                    ("normal", EffectPriority::Normal),
                    ("high", EffectPriority::High),
                    ("critical", EffectPriority::Critical),
                ]
                .into_iter()
                .find(|(name, _)| value.eq_ignore_ascii_case(name))
                .map(|(_, priority)| priority)
            })
            .unwrap_or_default()
    }

    pub(super) fn effect_limit(&self, event: &str) -> Option<EffectLimit> {
        let definition = self.sound_data.events.get(event)?;
        let max_voices = [definition.limit, self.sound_data.defaults.limit]
            .into_iter()
            .flatten()
            .find_map(|value| usize::try_from(value).ok())?;
        Some(EffectLimit {
            event_index: definition.index,
            max_voices,
        })
    }

    fn playback_rate(&mut self, event: &str, sample_rate: u32) -> u32 {
        let shifted = |delta: i64| {
            let hz = (i128::from(sample_rate) * (100 + i128::from(delta))) / 100;
            u32::try_from(hz).ok().filter(|&hz| hz > 0)
        };
        let declared = self.sound_data.events.get(event).and_then(|e| e.fshift);
        for (low, high) in [declared, self.sound_data.defaults.fshift]
            .into_iter()
            .flatten()
        {
            if low > high {
                continue;
            }
            if let (Some(min), Some(max)) = (shifted(low), shifted(high)) {
                if min == max {
                    return min;
                }
                // Both endpoint rates fit in u32, so the percentage span
                // is at most 100 * u32::MAX even for a 1 Hz sample.
                let steps = (high - low) as u64 + 1;
                let delta = low + self.history.pitch_rng.below(steps) as i64;
                return shifted(delta).unwrap_or(sample_rate);
            }
        }
        sample_rate
    }

    fn sound_sample(
        &mut self,
        event: &str,
        grouped: bool,
        sequence: &mut super::mixer::Sequence,
    ) -> Option<(String, Arc<Pcm>)> {
        let section = self.sounds.section(event)?;
        let mut samples: Vec<String> = tokens(section.get("Sounds")?)
            .map(|s| s.trim_start_matches('$').to_owned())
            .collect();
        let random = section
            .get("Control")
            .or_else(|| self.sounds.value("Defaults", "Control"))
            .is_some_and(|control| {
                tokens(control).any(|token| token.eq_ignore_ascii_case("random"))
            });
        if grouped {
            let definition = self.sound_data.events.get(event)?;
            let count = |token: &str, size: Option<i64>| {
                if definition
                    .control
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(token))
                {
                    usize::try_from(size.unwrap_or(1)).ok()
                } else {
                    Some(0)
                }
            };
            let start = count("attack", definition.attack)?;
            let end = samples
                .len()
                .checked_sub(count("decay", definition.decay)?)?;
            if start >= end {
                return None;
            }
            if start > 0 || end < samples.len() {
                let closing = samples.split_off(end);
                let body = samples.split_off(start);
                let selected = self.choose(event, body, random)?;
                sequence.attack = self
                    .choose(&format!("{event}/attack"), samples, random)
                    .map(|(_, pcm)| pcm);
                sequence.decay = self
                    .choose(&format!("{event}/decay"), closing, random)
                    .map(|(_, pcm)| pcm);
                return Some(selected);
            }
        }
        self.choose(event, samples, random)
    }

    fn choose(
        &mut self,
        event: &str,
        mut samples: Vec<String>,
        random: bool,
    ) -> Option<(String, Arc<Pcm>)> {
        if random {
            // Draw without replacement within one request so a broken sample can be skipped.
            while samples.len() > 1 {
                let index = self.history.sample_rng.below(samples.len() as u64) as usize;
                let sample = samples.swap_remove(index);
                if let Some(pcm) = self.sample(&sample) {
                    return Some((sample, pcm));
                }
            }
            let sample = samples.pop()?;
            return self.sample(&sample).map(|pcm| (sample, pcm));
        }

        if samples.is_empty() {
            return None;
        }
        let key = event.to_ascii_uppercase();
        let start = self.history.ordered.get(&key).copied().unwrap_or(0) % samples.len();
        for index in (start..samples.len()).chain(0..start) {
            if let Some(pcm) = self.sample(&samples[index]) {
                self.history.ordered.insert(key, index + 1);
                return Some((samples.swap_remove(index), pcm));
            }
        }
        None
    }

    pub(super) fn movement(
        &mut self,
        kind: &str,
        handle: &mut Option<super::mixer::MovementSound>,
        action: super::MovementCue,
    ) -> Option<Cue> {
        let name = self.rules.value(kind, "MoveSound")?.to_owned();
        let definition = self.sound_data.events.get(&name)?;
        let has = |token: &str| {
            definition
                .control
                .iter()
                .any(|c| c.eq_ignore_ascii_case(token))
        };
        let repeat = has("loop");
        if action == super::MovementCue::Resume && !repeat {
            return None;
        }
        let delay = definition
            .delay_ms
            .filter(|&(lo, hi)| has("predelay") && lo >= 0 && lo <= hi && hi <= 10000);
        let mut cue = self.make_cue(&name, Bus::Effect, repeat)?;
        if let Some((low, high)) = delay {
            cue.playback.delay_ms =
                low as u16 + self.history.sample_rng.below((high - low + 1) as u64) as u16;
        }
        if repeat {
            if action == super::MovementCue::Resume {
                cue.playback.sequence.attack = None;
            }
            *handle = Some(cue.playback.sequence.start_loop());
        }
        Some(cue)
    }

    pub fn cue(&mut self, event: &str, bus: Bus) -> Option<Cue> {
        self.make_cue(event, bus, false)
    }

    /// An effect that sounds until its handle is dropped.
    pub(super) fn sustained(&mut self, event: &str) -> Option<(Cue, super::mixer::MovementSound)> {
        let mut cue = self.make_cue(event, Bus::Effect, true)?;
        let handle = cue.playback.sequence.start_loop();
        Some((cue, handle))
    }

    fn make_cue(&mut self, event: &str, bus: Bus, sustain: bool) -> Option<Cue> {
        let mut sequence = super::mixer::Sequence::default();
        let (sample, pcm, gain) = if bus == Bus::Eva {
            let name = self
                .eva
                .value(
                    event,
                    match self.eva_side {
                        Side::Allied => "Allied",
                        Side::Soviet => "Russian",
                        Side::Yuri => "Yuri",
                    },
                )
                .map(str::to_string)
                .or_else(|| {
                    self.csf
                        .as_ref()?
                        .entries
                        .iter()
                        .find(|e| e.label.eq_ignore_ascii_case(event))?
                        .sound
                        .clone()
                })?;
            let pcm = self.sample(&name)?;
            (name, pcm, 1.0)
        } else {
            let (sample, pcm) = self.sound_sample(
                event,
                sustain || matches!(bus, Bus::Selection | Bus::Response),
                &mut sequence,
            )?;
            // Retail `Volume=` is a percentage in the range 0..100.
            // `[Defaults]` supplies the value for every event that does
            // not declare its own.
            let gain = self
                .sound_data
                .volume(event)
                .map_or(1.0, |percent| (percent.clamp(0, 100) as f32) / 100.0);
            (sample, pcm, gain)
        };
        Some(Cue {
            event: event.into(),
            sample,
            playback: Playback {
                playback_rate: if matches!(bus, Bus::Effect | Bus::Selection | Bus::Response) {
                    self.playback_rate(event, pcm.sample_rate)
                } else {
                    pcm.sample_rate
                },
                pcm,
                bus,
                gain,
                music_end: None,
                effect_priority: self.effect_priority(event),
                delay_ms: 0,
                pan: 0.0,
                sequence,
                effect_limit: if matches!(bus, Bus::Effect | Bus::Selection) {
                    self.effect_limit(event)
                } else {
                    None
                },
            },
        })
    }

    /// The first playable match theme in the declared order.
    pub fn theme(&self) -> Option<Cue> {
        self.theme_after(None).map(|(_, cue)| cue)
    }

    pub(super) fn theme_after(&self, current: Option<&MatchTheme>) -> Option<(MatchTheme, Cue)> {
        self.theme_after_with_cancel(current, &|| false)
            .expect("theme selection without cancellation")
    }

    pub(super) fn theme_after_with_cancel(
        &self,
        current: Option<&MatchTheme>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(MatchTheme, Cue)>, AudioError> {
        let Some(themes) = self.themes.section("Themes") else {
            return Ok(None);
        };
        let entries = &themes.entries;
        let start = current.map_or(0, |track| track.index + 1);
        let count = entries.len().saturating_sub(usize::from(current.is_some()));
        for (index, (_, id)) in entries.iter().enumerate().cycle().skip(start).take(count) {
            if cancelled() {
                return Err(AudioError::Cancelled);
            }
            let Some(theme) = self.themes.section(id) else {
                continue;
            };
            if id.eq_ignore_ascii_case("Intro")
                || id.eq_ignore_ascii_case("Loading")
                || theme.get_bool("Normal") == Some(false)
            {
                continue;
            }
            let sample = theme.get("Sound").unwrap_or(id);
            if current.is_some_and(|track| track.sample.eq_ignore_ascii_case(sample)) {
                continue;
            }
            // Keep long tracks out of the effect cache. Retain only the
            // selected and upcoming music and bounded output commands.
            let Some(pcm) = self.decode_with_cancel(sample.trim_start_matches('$'), cancelled)?
            else {
                continue;
            };
            let pcm = Arc::new(pcm);
            let selection = MatchTheme {
                index,
                name: theme
                    .get("Name")
                    .and_then(|label| self.csf.as_ref()?.get(label))
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or(id)
                    .to_owned(),
                sample: sample.to_owned(),
            };
            let cue = Cue {
                event: "Theme".into(),
                sample: selection.sample.clone(),
                playback: Playback {
                    playback_rate: pcm.sample_rate,
                    pcm,
                    bus: Bus::Music,
                    gain: 1.0,
                    music_end: None,
                    effect_priority: EffectPriority::Normal,
                    effect_limit: None,
                    delay_ms: 0,
                    pan: 0.0,
                    sequence: Default::default(),
                },
            };
            return Ok(Some((selection, cue)));
        }
        Ok(None)
    }

    pub fn menu_theme(&mut self) -> Option<Cue> {
        self.shell_theme("Intro", "MenuTheme")
    }

    /// The theme after a match, and whether it starts over.
    pub(super) fn score_theme(&mut self) -> Option<(Cue, bool)> {
        let repeats = self.themes.section("SCORE")?.get_bool("Repeat") == Some(true);
        Some((self.shell_theme("SCORE", "ScoreTheme")?, repeats))
    }

    fn shell_theme(&mut self, section: &str, event: &str) -> Option<Cue> {
        let sample = self.themes.section(section)?.get("Sound")?.to_string();
        let pcm = self.sample(&sample)?;
        Some(Cue {
            event: event.into(),
            sample,
            playback: Playback {
                playback_rate: pcm.sample_rate,
                pcm,
                bus: Bus::Music,
                gain: 1.0,
                music_end: None,
                effect_priority: EffectPriority::Normal,
                effect_limit: None,
                delay_ms: 0,
                pan: 0.0,
                sequence: Default::default(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_formats::audio::encode_wav;

    #[test]
    fn match_csf_cancels_and_retries_with_sidebar_theme_and_voice_names() {
        use std::cell::Cell;

        let mut table = b" FSC".to_vec();
        for field in [3u32, 3, 130, 0, 0] {
            table.extend(field.to_le_bytes());
        }
        for (label, count, value, sound) in [
            ("NAME:GI", 128u32, "Local infantry", None),
            ("THEME:Start", 1, "Local opening", None),
            ("VOX:Notice", 1, "Local notice", Some("tone")),
        ] {
            table.extend(b" LBL");
            table.extend(count.to_le_bytes());
            table.extend((label.len() as u32).to_le_bytes());
            table.extend(label.as_bytes());
            table.extend(if sound.is_some() { b"WRTS" } else { b" RTS" });
            table.extend((value.encode_utf16().count() as u32).to_le_bytes());
            for unit in value.encode_utf16() {
                table.extend((!unit).to_le_bytes());
            }
            if let Some(sound) = sound {
                table.extend((sound.len() as u32).to_le_bytes());
                table.extend(sound.as_bytes());
            }
            for _ in 1..count {
                table.extend(b"NRTS");
            }
        }
        let pcm = Pcm {
            sample_rate: 22_050,
            channels: 1,
            samples: vec![25, -25],
        };
        let assets = || {
            AssetFs::from_files(vec![
                ("RA2MD.CSF".into(), table.clone()),
                (
                    "THEMEMD.INI".into(),
                    b"[Themes]\n0=First\n[First]\nSound=tone\nName=THEME:Start\n".to_vec(),
                ),
                ("tone.wav".into(), encode_wav(&pcm).unwrap()),
            ])
        };
        let checks = Cell::new(0);
        let stop_after = |limit| {
            checks.set(checks.get() + 1);
            checks.get() == limit
        };
        let fs = assets();
        let names = crate::localization::SidebarNames::load_with_cancel(&fs, &|| stop_after(2));
        assert!(matches!(names, Err("Loading cancelled")));
        assert_eq!(checks.replace(0), 2);
        // Sound registry entry and completion precede the CSF checkpoints.
        let bank = SoundBank::with_rules_and_cancel(fs, IniFile::default(), Side::Allied, &|| {
            stop_after(4)
        });
        assert!(matches!(bank, Err(error) if error == "Loading cancelled"));
        assert_eq!(checks.get(), 4);

        let rules = yr_rules::Rules::load(
            &IniFile::parse("[InfantryTypes]\n0=E1\n[E1]\nUIName=Name:GI\n"),
            &IniFile::default(),
        );
        let fs = assets();
        let names = crate::localization::SidebarNames::load_with_cancel(&fs, &|| false).unwrap();
        assert_eq!(names.name(rules.techno("E1").unwrap()), "Local infantry");
        let mut bank =
            SoundBank::with_rules_and_cancel(fs, IniFile::default(), Side::Allied, &|| false)
                .unwrap();
        let (track, cue) = bank.theme_after(None).unwrap();
        assert_eq!(track.name, "Local opening");
        assert_eq!(*cue.playback.pcm, pcm);
        assert_eq!(*bank.cue("vox:notice", Bus::Eva).unwrap().playback.pcm, pcm);
        println!("Cancelled sidebar and sound-bank CSF parsing during a multi-value label. Retries preserved the first sidebar name, localized theme, and EVA PCM.");
    }

    #[test]
    fn match_sound_metadata_cancels_and_retry_preserves_registry_and_cues() {
        use std::{cell::Cell, fmt::Write};

        let mut sounds = String::from("[SoundList]\n0=Obsolete\n0=Select\n1=select\n2=Missing\n");
        for index in 3..131 {
            writeln!(sounds, "{index}=Effect{index}").unwrap();
        }
        sounds.push_str(
            "[Defaults]\nVolume=80\n[select]\nSounds=click\nVolume=71\n[Extra]\nSounds=click\n",
        );
        let pcm = Pcm {
            sample_rate: 22_050,
            channels: 1,
            samples: vec![100, -100],
        };
        let wave = encode_wav(&pcm).unwrap();
        let assets = || {
            AssetFs::from_files(vec![
                ("SOUNDMD.INI".into(), sounds.as_bytes().to_vec()),
                ("EVAMD.INI".into(), b"[Ready]\nAllied=click\n".to_vec()),
                (
                    "THEMEMD.INI".into(),
                    b"[Themes]\n0=First\n[First]\nSound=click\n".to_vec(),
                ),
                ("click.wav".into(), wave.clone()),
            ])
        };
        for (stop, expected) in [(1, "INI parsing cancelled"), (8, yr_rules::LOAD_CANCELLED)] {
            let checks = Cell::new(0);
            let result = SoundBank::with_rules_and_cancel(
                assets(),
                IniFile::default(),
                Side::Allied,
                &|| {
                    checks.set(checks.get() + 1);
                    // The eighth check is in typed event registration.
                    checks.get() == stop
                },
            );
            assert_eq!(result.err().as_deref(), Some(expected));
            assert_eq!(checks.get(), stop);
        }

        let mut retry =
            SoundBank::with_rules_and_cancel(assets(), IniFile::default(), Side::Allied, &|| false)
                .unwrap();
        let events = &retry.sound_data.events;
        assert_eq!(events.len(), 131);
        assert_eq!(events.get("Select").unwrap().index, 0);
        assert_eq!(events.get("Missing").unwrap().index, 2);
        assert_eq!(events.get("Effect130").unwrap().index, 130);
        assert_eq!(events.iter().last().unwrap().id, "Extra");
        assert_eq!(events.get("Extra").unwrap().index, 131);
        assert!(events.get("Obsolete").is_none());
        assert!(!events.get("Missing").unwrap().defined);
        assert!(retry
            .sound_data
            .issues
            .iter()
            .any(|i| i.message == "index 0 reused; last value wins"));
        assert!(retry
            .sound_data
            .issues
            .iter()
            .any(|i| i.message == "select listed twice; first kept"));
        let select = retry.cue("Select", Bus::Effect).unwrap();
        assert_eq!(select.playback.gain, 0.71);
        assert_eq!(*select.playback.pcm, pcm);
        assert_eq!(retry.cue("Extra", Bus::Effect).unwrap().playback.gain, 0.8);
        assert_eq!(*retry.cue("Ready", Bus::Eva).unwrap().playback.pcm, pcm);
        assert_eq!(*retry.theme().unwrap().playback.pcm, pcm);
        println!("Cancelled sound INI parsing and typed registration. Retry preserved all 131 event IDs, index gaps, cue defaults and opening PCM.");
    }

    #[test]
    fn opening_aud_decode_cancels_between_chunks_and_retries_with_exact_pcm() {
        use std::cell::Cell;

        let mut aud = 22_050u16.to_le_bytes().to_vec();
        aud.extend(27u32.to_le_bytes()); // Three 8-byte chunk headers and one byte each.
        aud.extend(12u32.to_le_bytes());
        aud.extend([2, 99]);
        for _ in 0..3 {
            aud.extend(1u16.to_le_bytes());
            aud.extend(4u16.to_le_bytes());
            aud.extend(0xDEAFu32.to_le_bytes());
            aud.push(0x11);
        }
        let upcoming = Pcm {
            sample_rate: 22_050,
            channels: 1,
            samples: vec![1000, -1000],
        };
        let fs = AssetFs::from_files(vec![
            (
                "THEMEMD.INI".into(),
                b"[Themes]\n0=Bad\n1=First\n2=Next\n[Bad]\nSound=broken.aud\n[First]\nSound=first.aud\n[Next]\nSound=next.wav\n"
                    .to_vec(),
            ),
            ("broken.aud".into(), vec![0]),
            ("first.aud".into(), aud),
            ("next.wav".into(), encode_wav(&upcoming).unwrap()),
        ]);
        let bank = SoundBank::new(fs, "", Side::Allied);
        let checks = Cell::new(0);
        let stopped = bank.theme_after_with_cancel(None, &|| {
            checks.set(checks.get() + 1);
            // Two candidate checks, two AUD entries and the first decoded chunk.
            checks.get() == 5
        });
        assert!(matches!(stopped, Err(AudioError::Cancelled)));
        assert_eq!(checks.get(), 5);

        let (first, cue) = bank
            .theme_after_with_cancel(None, &|| false)
            .unwrap()
            .unwrap();
        assert_eq!(first.sample, "first.aud");
        assert_eq!(
            *cue.playback.pcm,
            Pcm {
                sample_rate: 22_050,
                channels: 1,
                samples: vec![2, 4, 6, 8, 10, 12],
            }
        );
        let (next, cue) = bank
            .theme_after_with_cancel(Some(&first), &|| false)
            .unwrap()
            .unwrap();
        assert_eq!(next.sample, "next.wav");
        assert_eq!(*cue.playback.pcm, upcoming);
        println!("Cancelled after the first AUD chunk. Retry skipped the malformed track and reproduced the AUD and WAV PCM in theme order.");
    }

    #[test]
    fn opening_wav_and_bank_decodes_cancel_and_retry_with_exact_pcm() {
        use std::cell::Cell;

        let wav_pcm = Pcm {
            sample_rate: 22_050,
            channels: 2,
            samples: (0..=i16::MAX)
                .flat_map(|sample| [sample, -sample])
                .collect(),
        };
        let mut bag = Vec::new();
        for predictor in [101i16, -201] {
            bag.extend(predictor.to_le_bytes());
            bag.extend([0; 6]);
        }
        let mut index = b"GABA".to_vec();
        index.extend([2u32, 1].into_iter().flat_map(u32::to_le_bytes));
        let mut name = [0; 16];
        name[..4].copy_from_slice(b"NEXT");
        index.extend(name);
        index.extend(
            [0u32, bag.len() as u32, 22_050, 12, 8]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        let bank = SoundBank::new(
            AssetFs::from_files(vec![
                (
                    "THEMEMD.INI".into(),
                    b"[Themes]\n0=First\n1=Next\n[First]\nSound=first.wav\n[Next]\nSound=next\n"
                        .to_vec(),
                ),
                ("first.wav".into(), encode_wav(&wav_pcm).unwrap()),
                ("AUDIO.IDX".into(), index),
                ("AUDIO.BAG".into(), bag),
            ]),
            "",
            Side::Allied,
        );
        let cancel_after = |track, expected_checks| {
            let checks = Cell::new(0);
            let result = bank.theme_after_with_cancel(track, &|| {
                checks.set(checks.get() + 1);
                checks.get() == expected_checks
            });
            assert!(matches!(result, Err(AudioError::Cancelled)));
            assert_eq!(checks.get(), expected_checks);
        };
        // Theme lookup, WAV entry and both RIFF chunks precede the first PCM batch.
        cancel_after(None, 5);
        let (first, cue) = bank.theme_after(None).unwrap();
        assert_eq!((first.index, first.sample.as_str()), (0, "first.wav"));
        assert_eq!(*cue.playback.pcm, wav_pcm);

        // Theme lookup and BAG entry precede the first IMA block.
        cancel_after(Some(&first), 3);
        let (next, cue) = bank.theme_after(Some(&first)).unwrap();
        assert_eq!((next.index, next.sample.as_str()), (1, "next"));
        assert_eq!(
            *cue.playback.pcm,
            Pcm {
                sample_rate: 22_050,
                channels: 1,
                samples: [[101; 9], [-201; 9]].concat(),
            }
        );
        println!("Cancelled during WAV PCM conversion and bank IMA decoding. Both retries reproduced every sample in theme order.");
    }

    #[test]
    fn pitch_belongs_to_each_voice_even_when_the_sample_is_shared() {
        let wave = encode_wav(&Pcm {
            sample_rate: 1000,
            channels: 1,
            samples: vec![8000, 16000, 24000, 32000],
        })
        .unwrap();
        let ini = concat!(
            "[Defaults]\nFShift=-50\n",
            "[Slow]\nSounds=tone\n",
            "[Fast]\nSounds=tone\nFShift=100 100\n",
            "[Reversed]\nSounds=tone\nFShift=5 -5\n",
            "[Zero]\nSounds=tone\nFShift=-100\n",
            "[Overflow]\nSounds=tone\nFShift=9223372036854775807\n",
        );
        let fs = AssetFs::from_files(vec![
            ("SOUNDMD.INI".into(), ini.as_bytes().to_vec()),
            ("tone.wav".into(), wave),
        ]);
        let mut bank = SoundBank::new(fs, "", Side::Allied);
        let slow = bank.cue("Slow", Bus::Effect).unwrap().playback;
        let fast = bank.cue("Fast", Bus::Effect).unwrap().playback;
        assert!(Arc::ptr_eq(&slow.pcm, &fast.pcm));
        assert_eq!(
            (slow.pcm.sample_rate, slow.playback_rate, fast.playback_rate),
            (1000, 500, 2000)
        );
        for name in ["Reversed", "Zero", "Overflow"] {
            assert_eq!(
                bank.cue(name, Bus::Response)
                    .unwrap()
                    .playback
                    .playback_rate,
                500
            );
        }
        let mut mixer = crate::audio::mixer::Mixer::new(1000);
        mixer.play(fast);
        mixer.play(slow);
        let output: Vec<_> = (0..9).map(|_| mixer.next_frame()[0]).collect();
        assert_eq!(
            output,
            [16000., 36000., 16000., 20000., 24000., 28000., 32000., 32000., 0.]
                .map(|x| x / 65536.)
        );
    }

    #[test]
    fn effect_limits_count_event_variants_and_release_finished_voices() {
        use crate::audio::mixer::Mixer;

        let wave = |samples| {
            encode_wav(&Pcm {
                sample_rate: 22050,
                channels: 1,
                samples,
            })
            .unwrap()
        };
        let fs = AssetFs::from_files(vec![
            (
                "SOUNDMD.INI".into(),
                b"[Defaults]\nLimit=1\n[Report]\nSounds=a b\nLimit=2\n[Impact]\nSounds=b\n"
                    .to_vec(),
            ),
            ("a.wav".into(), wave(vec![1000])),
            ("b.wav".into(), wave(vec![2000; 3])),
        ]);
        let mut bank = SoundBank::new(fs, "map", Side::Allied);
        let mut mixer = Mixer::new(22050);
        let mut play = |mixer: &mut Mixer, event| {
            mixer.play(bank.cue(event, Bus::Effect).unwrap().playback);
        };
        let output = |sum: i16| [f32::from(sum) / 65536.0; 2];

        play(&mut mixer, "Report"); // a
        play(&mut mixer, "report"); // b
        play(&mut mixer, "REPORT"); // a exceeds the event limit
        play(&mut mixer, "Impact"); // same b, independent event
        play(&mut mixer, "Impact"); // exceeds the default limit
        assert_eq!(mixer.next_frame(), output(5000));

        play(&mut mixer, "Report"); // b replaces the finished a
        assert_eq!(mixer.next_frame(), output(6000));
        assert_eq!(mixer.next_frame(), output(6000));
        assert_eq!(mixer.next_frame(), output(2000));
        assert_eq!(mixer.next_frame(), output(0));
    }

    #[test]
    fn full_mixer_preserves_higher_priority_effects() {
        use crate::audio::mixer::Mixer;

        let mut files = vec![(
            "SOUNDMD.INI".into(),
            b"[Defaults]\nPriority=high\n[Alarm]\nSounds=alarm\nPriority=CrItIcAl\n\
              [Report]\nSounds=report\n[Ambient]\nSounds=ambient\nPriority=low\n\
              [Impact]\nSounds=impact\nPriority=normal\n[Unknown]\nSounds=report\nPriority=unknown\n"
                .to_vec(),
        )];
        for (name, value) in [
            ("alarm", 100),
            ("report", 10),
            ("ambient", 1),
            ("impact", 2),
        ] {
            let wave = encode_wav(&Pcm {
                sample_rate: 22050,
                channels: 1,
                samples: vec![value; 8],
            })
            .unwrap();
            files.push((format!("{name}.wav"), wave));
        }
        let mut bank = SoundBank::new(AssetFs::from_files(files), "", Side::Allied);
        let mut mixer = Mixer::new(22050);
        let mut play = |mixer: &mut Mixer, event| {
            mixer.play(bank.cue(event, Bus::Effect).unwrap().playback);
        };
        let frame = |sum: i16| [f32::from(sum) / 65536.0; 2];

        play(&mut mixer, "Alarm");
        play(&mut mixer, "Ambient");
        for _ in 0..30 {
            play(&mut mixer, "Report");
        }
        assert_eq!(mixer.next_frame(), frame(401));
        play(&mut mixer, "Impact");
        assert_eq!(
            mixer.next_frame(),
            frame(402),
            "replace the lowest priority"
        );
        play(&mut mixer, "Ambient");
        assert_eq!(
            mixer.next_frame(),
            frame(402),
            "drop a lower-priority arrival"
        );
        play(&mut mixer, "Unknown");
        assert_eq!(mixer.next_frame(), frame(410), "use the configured default");
        play(&mut mixer, "Impact");
        assert_eq!(
            mixer.next_frame(),
            frame(410),
            "all remaining effects outrank Impact"
        );
    }

    #[test]
    fn random_control_draws_from_playable_samples_and_ordered_overrides_still_cycle() {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![100],
        })
        .unwrap();
        let definitions = concat!(
            "[Defaults]\nControl=interrupt RaNdOm\n",
            "[Voice]\nSounds=missing $a broken $b\n",
            "[Ordered]\nControl=interrupt\nSounds=a b\n",
            "[Empty]\nSounds=missing broken\n",
        );
        let fs = AssetFs::from_files(vec![
            ("SOUNDMD.INI".into(), definitions.as_bytes().to_vec()),
            ("a.wav".into(), wav.clone()),
            ("b.wav".into(), wav),
            ("broken.wav".into(), vec![0]),
        ]);
        let mut bank = SoundBank::new(fs, "", Side::Allied);
        assert!(bank.cue("Empty", Bus::Effect).is_none());
        let draws: Vec<_> = (0..32)
            .map(|_| bank.cue("Voice", Bus::Response).unwrap().sample)
            .collect();
        assert!(draws.iter().all(|s| s == "a" || s == "b"));
        assert!(draws.iter().any(|s| s == "a") && draws.iter().any(|s| s == "b"));
        assert!(draws.windows(2).any(|pair| pair[0] == pair[1]));
        for expected in ["a", "b", "a", "b"] {
            assert_eq!(bank.cue("Ordered", Bus::Effect).unwrap().sample, expected);
        }
    }

    #[test]
    fn definitions_strip_dollar_cycle_samples_and_apply_volume() {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![100, -100],
        })
        .unwrap();
        let fs = AssetFs::from_files(vec![
            (
                "SOUNDMD.INI".into(),
                b"[Defaults]\nVolume=80\n\n[Select]\nSounds=missing $a, invalid $b missing\nVolume=85\n\n\
                  [Quiet]\nSounds=a\n"
                    .to_vec(),
            ),
            ("EVAMD.INI".into(), b"[EVA_UnitReady]\nAllied=a\n".to_vec()),
            ("a.wav".into(), wav.clone()),
            ("b.wav".into(), wav),
            ("invalid.wav".into(), vec![0]),
        ]);
        let mut bank = SoundBank::new(fs, "map", Side::Allied);
        let a = bank.cue("Select", Bus::Response).unwrap();
        assert_eq!(a.sample, "a");
        assert_eq!(a.playback.gain, 0.85);
        assert_eq!(bank.cue("Select", Bus::Response).unwrap().sample, "b");
        assert_eq!(bank.cue("Select", Bus::Response).unwrap().sample, "a");
        assert_eq!(bank.cue("Select", Bus::Response).unwrap().sample, "b");
        assert!(Arc::ptr_eq(&a.playback.pcm, &bank.sample("A").unwrap()));
        // An event without its own volume uses the retail default.
        assert_eq!(bank.cue("Quiet", Bus::Effect).unwrap().playback.gain, 0.8);
        assert!(bank.cue("absent", Bus::Effect).is_none());
        assert!(bank.sample("missing").is_none());
        assert_eq!(bank.cue("EVA_UnitReady", Bus::Eva).unwrap().sample, "a");
    }

    #[test]
    fn eva_side_selects_distinct_pcm_for_every_supported_country() {
        use crate::match_config::Country;
        let pcm = |sample| {
            encode_wav(&Pcm {
                sample_rate: 22050,
                channels: 1,
                samples: vec![sample, -sample],
            })
            .unwrap()
        };
        for (country, expected, samples) in [
            (Country::America, "allied", [100, -100]),
            (Country::Korea, "allied", [100, -100]),
            (Country::France, "allied", [100, -100]),
            (Country::Germany, "allied", [100, -100]),
            (Country::Britain, "allied", [100, -100]),
            (Country::Russia, "soviet", [200, -200]),
            (Country::Cuba, "soviet", [200, -200]),
            (Country::Libya, "soviet", [200, -200]),
            (Country::Iraq, "soviet", [200, -200]),
            (Country::Yuri, "yuri", [300, -300]),
        ] {
            let fs = AssetFs::from_files(vec![
                (
                    "EVAMD.INI".into(),
                    b"[EVA_Training]\nAllied=allied\nRussian=soviet\nYuri=yuri\n".to_vec(),
                ),
                (
                    "SOUNDMD.INI".into(),
                    b"[Click]\nSounds=click\nVolume=50\n".to_vec(),
                ),
                ("allied.wav".into(), pcm(100)),
                ("soviet.wav".into(), pcm(200)),
                ("yuri.wav".into(), pcm(300)),
                ("click.wav".into(), pcm(400)),
            ]);
            let mut bank = SoundBank::new(fs, "map", country.side());
            let cue = bank.cue("eva_training", Bus::Eva).unwrap();
            assert_eq!(cue.sample, expected, "{country:?}");
            assert_eq!(cue.playback.pcm.samples, samples, "{country:?}");
            assert_eq!(cue.playback.bus, Bus::Eva);
            assert_eq!(cue.playback.gain, 1.0);
            let click = bank.cue("Click", Bus::Effect).unwrap();
            assert_eq!(click.playback.pcm.samples, [400, -400]);
            assert_eq!(click.playback.gain, 0.5);
        }
    }

    #[test]
    fn eva_missing_side_stays_silent_and_csf_fallback_remains_explicit() {
        let wav = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![100, -100],
        })
        .unwrap();
        for (side, definition) in [
            (Side::Allied, "Russian=available"),
            (Side::Soviet, "Allied=available"),
            (Side::Yuri, "Allied=available"),
        ] {
            let fs = AssetFs::from_files(vec![
                (
                    "EVAMD.INI".into(),
                    format!(
                        "[MissingSide]\n{definition}\n[Broken]\nAllied=absent\nRussian=absent\n"
                    )
                    .into_bytes(),
                ),
                ("available.wav".into(), wav.clone()),
            ]);
            let mut bank = SoundBank::new(fs, "map", side);
            assert!(bank.cue("MissingSide", Bus::Eva).is_none());
            assert!(bank.cue("Broken", Bus::Eva).is_none());
            assert!(bank.cue("MissingEvent", Bus::Eva).is_none());
            bank.csf = Some(CsfFile {
                version: 3,
                entries: vec![yr_formats::csf::CsfEntry {
                    label: "VOX:Notice".into(),
                    value: Some("Notice".into()),
                    sound: Some("available".into()),
                }],
            });
            let cue = bank.cue("vox:notice", Bus::Eva).unwrap();
            assert_eq!(cue.sample, "available");
            assert_eq!(cue.playback.pcm.samples, [100, -100]);
            assert!(bank.cue("MissingSide", Bus::Eva).is_none());
        }
    }

    fn mix(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.iter().map(|(_, b)| b.len()).sum::<usize>() as u32).to_le_bytes());
        let mut offset = 0u32;
        for (name, bytes) in files {
            out.extend(yr_formats::mix_id(name).to_le_bytes());
            out.extend(offset.to_le_bytes());
            out.extend((bytes.len() as u32).to_le_bytes());
            offset += bytes.len() as u32;
        }
        for (_, bytes) in files {
            out.extend(bytes);
        }
        out
    }

    fn bank_archive(name: &str, sample: i16, rate: u32) -> Vec<u8> {
        let mut idx = b"GABA".to_vec();
        idx.extend(2u32.to_le_bytes());
        idx.extend(1u32.to_le_bytes());
        let mut stem = [0; 16];
        stem[..name.len()].copy_from_slice(name.as_bytes());
        idx.extend(stem);
        for field in [0u32, 2, rate, 6, 0] {
            idx.extend(field.to_le_bytes());
        }
        mix(&[
            ("AUDIO.IDX", idx),
            ("AUDIO.BAG", sample.to_le_bytes().to_vec()),
        ])
    }

    #[test]
    fn sound_bank_index_cancels_between_batches_and_preserves_retry_pcm() {
        use std::cell::Cell;

        let mut index = b"GABA".to_vec();
        index.extend(2u32.to_le_bytes());
        index.extend(130u32.to_le_bytes());
        let mut bag = Vec::new();
        for i in 0..130u32 {
            let sample_name = format!("effect{}", if i == 129 { 0 } else { i });
            let mut name = [0; 16];
            name[..sample_name.len()].copy_from_slice(sample_name.as_bytes());
            index.extend(name);
            for field in [i * 2, 2, 22_050, 6, 0] {
                index.extend(field.to_le_bytes());
            }
            bag.extend((i as i16 + 1).to_le_bytes());
        }
        for loose in [true, false] {
            let assets = || {
                let mut files = vec![(
                    "LANGUAGE.MIX".into(),
                    mix(&[("AUDIO.MIX", bank_archive("legacy", -1, 22_050))]),
                )];
                if loose {
                    files.push(("AUDIO.IDX".into(), index.clone()));
                    files.push(("AUDIO.BAG".into(), bag.clone()));
                } else {
                    let archive = mix(&[("AUDIO.IDX", index.clone()), ("AUDIO.BAG", bag.clone())]);
                    files.push(("LANGMD.MIX".into(), mix(&[("AUDIOMD.MIX", archive)])));
                    files.push(("AUDIO.IDX".into(), b"GABA".to_vec()));
                    files.push(("AUDIO.BAG".into(), vec![0, 0]));
                }
                AssetFs::from_files(files)
            };
            let checks = Cell::new(0);
            let stop = if loose { 2 } else { 3 };
            let result = SoundBank::with_rules_and_cancel(
                assets(),
                IniFile::default(),
                Side::Allied,
                &|| {
                    checks.set(checks.get() + 1);
                    // The archived route first rejects the malformed loose index.
                    checks.get() == stop
                },
            );
            assert_eq!(result.err().as_deref(), Some("Loading cancelled"));
            assert_eq!(checks.get(), stop);

            let mut retry = SoundBank::with_rules_and_cancel(
                assets(),
                IniFile::default(),
                Side::Allied,
                &|| false,
            )
            .unwrap();
            assert_eq!(retry.banks[0].entries.len(), 130);
            assert_eq!(retry.sample("EFFECT0").unwrap().samples, [1]);
            assert_eq!(retry.sample("effect128").unwrap().samples, [129]);
            assert_eq!(retry.sample("legacy").unwrap().samples, [-1]);
        }
        println!("Cancelled loose and archived sound indexes after 64 entries. Retries preserved 130 entries, first duplicate lookup and exact PCM.");
    }

    #[test]
    fn bank_indices_stay_paired_and_incomplete_loose_override_does_not_hide_ra2() {
        let fs = AssetFs::from_files(vec![
            (
                "LANGMD.MIX".into(),
                mix(&[("AUDIOMD.MIX", bank_archive("shared", 200, 22050))]),
            ),
            (
                "LANGUAGE.MIX".into(),
                mix(&[("AUDIO.MIX", bank_archive("legacy", 100, 22050))]),
            ),
            // This loose index must not be paired with the archive's bag.
            ("AUDIO.IDX".into(), b"corrupt loose override".to_vec()),
        ]);
        let mut bank = SoundBank::new(fs, "map", Side::Allied);
        assert_eq!(bank.sample("shared").unwrap().samples, [200]);
        assert_eq!(bank.sample("legacy").unwrap().samples, [100]);
        assert!(bank.sample("absent").is_none());
    }

    #[test]
    fn sample_uses_the_first_playable_source_and_caches_it() {
        for (wav_rate, samples, yr_rate, expected) in [
            (192_000, vec![300], 22_050, 300),
            (192_001, vec![300], 22_050, 200),
            (22_050, vec![], 22_050, 200),
            (192_001, vec![300], 0, 100),
        ] {
            let wav = encode_wav(&Pcm {
                sample_rate: wav_rate,
                channels: 1,
                samples,
            })
            .unwrap();
            let fs = AssetFs::from_files(vec![
                ("shared.WAV".into(), wav),
                (
                    "LANGMD.MIX".into(),
                    mix(&[("AUDIOMD.MIX", bank_archive("shared", 200, yr_rate))]),
                ),
                (
                    "LANGUAGE.MIX".into(),
                    mix(&[("AUDIO.MIX", bank_archive("shared", 100, 22_050))]),
                ),
            ]);
            let mut bank = SoundBank::new(fs, "map", Side::Allied);
            let pcm = bank.sample("shared").expect("playable copy");
            assert_eq!(pcm.samples, [expected]);
            assert!(Arc::ptr_eq(&pcm, &bank.sample("SHARED").unwrap()));
        }
    }

    #[test]
    fn malformed_loose_wav_falls_back_to_the_paired_sound_bank() {
        let valid = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![100, -100],
        })
        .unwrap();
        for (field, bytes) in [
            (4, 0u32.to_le_bytes().to_vec()),
            (4, u32::MAX.to_le_bytes().to_vec()),
            (40, 3u32.to_le_bytes().to_vec()),
        ] {
            let mut malformed = valid.clone();
            malformed[field..field + bytes.len()].copy_from_slice(&bytes);
            let fs = AssetFs::from_files(vec![
                ("shared.WAV".into(), malformed.clone()),
                ("valid.WAV".into(), valid.clone()),
                ("missing.WAV".into(), malformed),
                (
                    "LANGMD.MIX".into(),
                    mix(&[("AUDIOMD.MIX", bank_archive("shared", 200, 22050))]),
                ),
            ]);
            let mut bank = SoundBank::new(fs, "map", Side::Allied);
            let sample = bank.sample("shared").unwrap();
            assert_eq!(sample.samples, [200]);
            assert!(Arc::ptr_eq(&sample, &bank.sample("SHARED").unwrap()));
            assert_eq!(bank.sample("valid").unwrap().samples, [100, -100]);
            assert!(bank.sample("missing").is_none());
            assert!(bank.sample("missing").is_none());
        }
    }
    #[test]
    fn playlist_titles_use_the_declared_translation_and_fall_back_to_the_section_id() {
        let wave = encode_wav(&Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: vec![100],
        })
        .unwrap();
        let themes = concat!(
            "[Themes]\n1=FirstTrack\n2=SecondTrack\n",
            "[FirstTrack]\nName=Theme:First\nSound=warm\n",
            "[SecondTrack]\nSound=cool\n",
        );
        let fs = AssetFs::from_files(vec![
            ("THEMEMD.INI".into(), themes.as_bytes().to_vec()),
            ("warm.wav".into(), wave.clone()),
            ("cool.wav".into(), wave),
        ]);
        let mut bank = SoundBank::new(fs, "", Side::Allied);
        assert_eq!(bank.theme_after(None).unwrap().0.name, "FirstTrack");
        for (label, value, expected) in [
            ("theme:first", Some("First Track"), "First Track"),
            ("theme:other", Some("Other Track"), "FirstTrack"),
            ("theme:first", Some("  "), "FirstTrack"),
            ("theme:first", None, "FirstTrack"),
        ] {
            bank.csf = Some(CsfFile {
                version: 3,
                entries: vec![yr_formats::CsfEntry {
                    label: label.into(),
                    value: value.map(str::to_owned),
                    sound: None,
                }],
            });
            let (first, cue) = bank.theme_after(None).unwrap();
            assert_eq!(first.name, expected);
            assert_eq!(cue.sample, "warm");
            let (next, cue) = bank.theme_after(Some(&first)).unwrap();
            assert_eq!(next.name, "SecondTrack");
            assert_eq!(cue.sample, "cool");
        }
    }

    #[test]
    fn retail_menu_uses_the_declared_intro_theme_even_when_not_in_the_normal_playlist() {
        let dir = crate::audio::retail_directory();
        if !dir.is_dir() {
            return;
        }
        let fs = AssetFs::open(&dir).unwrap();
        let themes = read_ini(&fs, "THEMEMD.INI");
        let intro = themes.section("INTRO").unwrap();
        assert_eq!(intro.get_bool("Normal"), Some(false));
        let sample = intro.get("Sound").unwrap().to_string();
        let mut bank = SoundBank::new(fs, "", Side::Allied);
        let cue = bank.menu_theme().unwrap();
        assert_eq!(cue.sample, sample);
        assert_eq!(cue.playback.bus, Bus::Music);
        assert!(!cue.playback.pcm.samples.is_empty());
    }
}
