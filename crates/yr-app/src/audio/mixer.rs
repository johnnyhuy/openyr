//! Bounded PCM mixer shared by the device callback and headless proof runs.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Weak};
use yr_formats::audio::Pcm;

pub(super) const MAX_VOICES: usize = 32;
const MAX_EVA: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Music,
    Selection,
    Response,
    Eva,
    Effect,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum EffectPriority {
    Low,
    #[default]
    Normal,
    High,
    Critical,
}

/// Simultaneous copies allowed for one event in the scene's sound bank.
#[derive(Clone, Copy)]
pub struct EffectLimit {
    pub event_index: usize,
    pub max_voices: usize,
}

const PLAYING: u8 = 0;
const STOPPED: u8 = 1;
const CANCELLED: u8 = 2;

/// Only an observed stop may play a closing clip. When a unit disappears
/// or a scene is discarded, dropping the handle silences the whole voice.
pub(super) struct MovementSound(Arc<AtomicU8>);

impl MovementSound {
    pub(super) fn stop(&self) {
        self.0.store(STOPPED, Ordering::Relaxed);
    }
}

impl Drop for MovementSound {
    fn drop(&mut self) {
        let _ = self
            .0
            .compare_exchange(PLAYING, CANCELLED, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// Movement clips can outlast the trip or overlap the next departure.
/// Only live clips keep the source alive. The callback reads one atomic
/// value without locking or looking up a unit in the simulation.
#[derive(Default)]
pub(super) struct MovementPan(Weak<AtomicU32>);

impl MovementPan {
    pub(super) fn attach(&mut self, sequence: &mut Sequence) {
        let source = self.0.upgrade().unwrap_or_default();
        self.0 = Arc::downgrade(&source);
        sequence.source = Some(source);
    }

    pub(super) fn update(&self, position: impl FnOnce() -> f32) {
        if let Some(source) = self.0.upgrade() {
            let pan = position();
            if pan.is_finite() {
                source.store(pan.to_bits(), Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Sequence {
    source: Option<Arc<AtomicU32>>,
    pub(super) attack: Option<Arc<Pcm>>,
    pub(super) decay: Option<Arc<Pcm>>,
    movement: Option<Arc<AtomicU8>>,
}

impl Sequence {
    pub(super) fn start_loop(&mut self) -> MovementSound {
        let state = Arc::new(AtomicU8::new(PLAYING));
        self.movement = Some(state.clone());
        MovementSound(state)
    }
}

#[derive(Clone)]
pub struct Playback {
    pub pcm: Arc<Pcm>,
    /// Source frames consumed per second for this voice.
    pub playback_rate: u32,
    pub bus: Bus,
    pub gain: f32,
    /// Report this selection when music reaches its end instead of looping.
    pub music_end: Option<u64>,
    pub effect_priority: EffectPriority,
    pub effect_limit: Option<EffectLimit>,
    pub delay_ms: u16,
    /// Signed attenuation of the opposite speaker. Positive favours the right.
    pub pan: f32,
    pub sequence: Sequence,
}

struct Voice {
    sound: Playback,
    balance: [f32; 2],
    /// Source frame position multiplied by the output sample rate.
    phase: u64,
    delay_frames: u64,
    started: bool,
    after_attack: Option<(Arc<Pcm>, u32)>,
}

fn stereo_balance(pan: f32) -> [f32; 2] {
    let pan = pan.clamp(-1.0, 1.0);
    [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)]
}

impl Voice {
    fn new(mut sound: Playback, delay_frames: u64) -> Self {
        let after_attack = sound.sequence.attack.take().map(|intro| {
            let rate = scaled_rate(&sound, &intro);
            (
                std::mem::replace(&mut sound.pcm, intro),
                std::mem::replace(&mut sound.playback_rate, rate),
            )
        });
        Self {
            balance: stereo_balance(sound.pan),
            sound,
            phase: 0,
            delay_frames,
            started: false,
            after_attack,
        }
    }

    fn continue_sequence(&mut self) -> bool {
        if let Some((pcm, rate)) = self.after_attack.take() {
            self.sound.pcm = pcm;
            self.sound.playback_rate = rate;
        } else if let Some(decay) = self.sound.sequence.decay.take() {
            self.sound.playback_rate = scaled_rate(&self.sound, &decay);
            self.sound.pcm = decay;
        } else {
            return false;
        }
        self.phase = 0;
        true
    }

    fn audible(&mut self) -> bool {
        let Some(status) = &self.sound.sequence.movement else {
            return true;
        };
        match status.load(Ordering::Relaxed) {
            PLAYING => true,
            STOPPED if self.started => {
                self.sound.sequence.movement = None;
                self.after_attack = None;
                self.continue_sequence()
            }
            _ => false,
        }
    }
}

fn scaled_rate(sound: &Playback, clip: &Pcm) -> u32 {
    let rate = u64::from(sound.playback_rate) * u64::from(clip.sample_rate)
        / u64::from(sound.pcm.sample_rate);
    rate.clamp(1, u64::from(u32::MAX)) as u32
}

fn valid_pcm(pcm: &Pcm) -> bool {
    matches!(pcm.channels, 1 | 2)
        && pcm.sample_rate != 0
        && !pcm.samples.is_empty()
        && pcm.samples.len().is_multiple_of(usize::from(pcm.channels))
}

pub struct Mixer {
    rate: u32,
    volumes: [f32; 3],
    voices: Vec<Voice>,
    eva: VecDeque<Playback>,
    music_end: Option<u64>,
}

impl Mixer {
    pub fn new(rate: u32) -> Self {
        assert!(rate > 0);
        Self {
            rate,
            volumes: [1.0; 3],
            voices: Vec::with_capacity(MAX_VOICES),
            eva: VecDeque::with_capacity(MAX_EVA),
            music_end: None,
        }
    }

    pub fn set_volumes(&mut self, levels: [u8; 3]) {
        self.volumes = levels.map(|v| f32::from(v.min(10)) / 10.0);
    }

    pub fn play(&mut self, sound: Playback) {
        if !valid_pcm(&sound.pcm)
            || sound.playback_rate == 0
            || sound
                .sequence
                .attack
                .iter()
                .chain(&sound.sequence.decay)
                .any(|pcm| !valid_pcm(pcm))
            || !sound.gain.is_finite()
            || !sound.pan.is_finite()
        {
            return;
        }
        match sound.bus {
            // An order may start while the unit is still acknowledging selection.
            Bus::Music | Bus::Response => self.voices.retain(|v| v.sound.bus != sound.bus),
            Bus::Eva if self.voices.iter().any(|v| v.sound.bus == Bus::Eva) => {
                if self.eva.len() < MAX_EVA {
                    self.eva.push_back(sound);
                }
                return;
            }
            _ => {}
        }
        if let Some(limit) = sound.effect_limit {
            let active = self
                .voices
                .iter()
                .filter(|voice| {
                    voice
                        .sound
                        .effect_limit
                        .is_some_and(|playing| playing.event_index == limit.event_index)
                })
                .count();
            if active >= limit.max_voices {
                return;
            }
        }
        if self.voices.len() == MAX_VOICES {
            // Evict an effect first. A large selection must leave room for
            // music, order replies and announcements even without effects.
            let Some((i, victim)) = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.sound.bus == Bus::Effect)
                .min_by_key(|(_, v)| v.sound.effect_priority)
                .or_else(|| {
                    if matches!(sound.bus, Bus::Effect | Bus::Selection) {
                        return None;
                    }
                    self.voices
                        .iter()
                        .enumerate()
                        .find(|(_, v)| v.sound.bus == Bus::Selection)
                })
            else {
                return;
            };
            if sound.bus == Bus::Effect && sound.effect_priority < victim.sound.effect_priority {
                return;
            }
            self.voices.remove(i);
        }
        let delay_frames = u64::from(sound.delay_ms) * u64::from(self.rate) / 1000;
        self.voices.push(Voice::new(sound, delay_frames));
    }

    /// One stereo output frame, with linear sample-rate conversion. A mono
    /// source feeds both speakers. Untagged music loops and EVA lines play serially.
    pub fn next_frame(&mut self) -> [f32; 2] {
        let mut out = [0.0; 2];
        for v in &mut self.voices {
            if !v.audible() {
                v.phase = u64::MAX;
                continue;
            }
            let pcm = &v.sound.pcm;
            let channels = usize::from(pcm.channels);
            let frames = pcm.samples.len() / channels;
            let end = frames as u64 * u64::from(self.rate);
            if v.phase >= end {
                continue;
            }
            if v.delay_frames > 0 {
                v.delay_frames -= 1;
                continue;
            }
            v.started = true;
            let looping = (v.after_attack.is_none() && v.sound.sequence.movement.is_some())
                || (v.sound.bus == Bus::Music && v.sound.music_end.is_none());
            let at = (v.phase / u64::from(self.rate)) as usize;
            let next = if at + 1 < frames {
                at + 1
            } else if looping {
                0
            } else {
                at
            };
            let fraction = (v.phase % u64::from(self.rate)) as f32 / self.rate as f32;
            let level = match v.sound.bus {
                Bus::Music => 0.18 * self.volumes[0],
                Bus::Selection | Bus::Response => 0.8 * self.volumes[1],
                Bus::Eva => 0.8 * self.volumes[2],
                Bus::Effect => 0.5 * self.volumes[1],
            } * v.sound.gain.clamp(0.0, 1.0);
            let balance = v
                .sound
                .sequence
                .source
                .as_ref()
                .map_or(v.balance, |source| {
                    stereo_balance(f32::from_bits(source.load(Ordering::Relaxed)))
                });
            for (channel, output) in out.iter_mut().enumerate() {
                let c = channel.min(channels - 1);
                let a = f32::from(pcm.samples[at * channels + c]);
                let b = f32::from(pcm.samples[next * channels + c]);
                *output += (a + (b - a) * fraction) / 32768.0 * level * balance[channel];
            }
            v.phase += u64::from(v.sound.playback_rate);
            if looping {
                v.phase %= end;
            } else if v.phase >= end && v.continue_sequence() {
                continue;
            } else if v.phase >= end && v.sound.bus == Bus::Music {
                self.music_end = v.sound.music_end;
            } else if v.sound.bus == Bus::Eva && v.phase >= end {
                if let Some(queued) = self.eva.pop_front() {
                    *v = Voice::new(queued, 0);
                }
            }
        }
        self.voices.retain(|v| {
            v.phase
                < (v.sound.pcm.samples.len() / usize::from(v.sound.pcm.channels)) as u64
                    * u64::from(self.rate)
        });
        out.map(|s| s.clamp(-1.0, 1.0))
    }

    pub fn take_music_end(&mut self) -> Option<u64> {
        self.music_end.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_preserves_the_near_speaker_and_rejects_invalid_pan() {
        for (pan, expected) in [
            (0.0, [0.25, 0.25]),
            (-0.25, [0.25, 0.1875]),
            (0.5, [0.125, 0.25]),
            (2.0, [0.0, 0.25]),
            (f32::NAN, [0.0, 0.0]),
        ] {
            let mut mixer = Mixer::new(22050);
            mixer.set_volumes([0, 10, 0]);
            let mut effect = sound(Bus::Effect, 22050, 1, vec![16384]);
            effect.pan = pan;
            mixer.play(effect);
            assert_eq!(mixer.next_frame(), expected);
        }
    }

    fn sound(bus: Bus, rate: u32, channels: u16, samples: Vec<i16>) -> Playback {
        Playback {
            playback_rate: rate,
            pcm: Arc::new(Pcm {
                sample_rate: rate,
                channels,
                samples,
            }),
            bus,
            gain: 1.0,
            music_end: None,
            effect_priority: EffectPriority::Normal,
            effect_limit: None,
            delay_ms: 0,
            pan: 0.0,
            sequence: Default::default(),
        }
    }

    #[test]
    fn resamples_and_preserves_stereo_then_ends() {
        let mut m = Mixer::new(4);
        m.play(sound(Bus::Effect, 2, 2, vec![0, 16000, 16000, 0]));
        assert_eq!(m.next_frame(), [0.0, 8000.0 / 32768.0]);
        assert_eq!(m.next_frame(), [4000.0 / 32768.0; 2]);
        assert_eq!(m.next_frame(), [8000.0 / 32768.0, 0.0]);
        assert_eq!(m.next_frame(), [8000.0 / 32768.0, 0.0]);
        assert_eq!(m.next_frame(), [0.0; 2]);
    }

    #[test]
    fn settings_adjust_already_playing_music_effects_and_speech_independently() {
        for (bus, channel) in [
            (Bus::Music, 0),
            (Bus::Effect, 1),
            (Bus::Selection, 1),
            (Bus::Response, 1),
            (Bus::Eva, 2),
        ] {
            let mut mixer = Mixer::new(4);
            mixer.play(sound(bus, 4, 1, vec![12000; 4]));
            let reference = mixer.next_frame();
            let mut levels = [10; 3];
            levels[channel] = 0;
            mixer.set_volumes(levels);
            assert_eq!(mixer.next_frame(), [0.0; 2]);
            levels[channel] = 5;
            mixer.set_volumes(levels);
            assert_eq!(mixer.next_frame(), reference.map(|s| s * 0.5));
        }
    }

    #[test]
    fn music_wraps_and_mono_fills_both_channels() {
        let mut m = Mixer::new(2);
        m.play(sound(Bus::Music, 2, 1, vec![10000, -10000]));
        let a = m.next_frame();
        let b = m.next_frame();
        assert_eq!(a[0], a[1]);
        assert!(a[0] > 0.0 && b[0] < 0.0);
        assert_eq!(m.next_frame(), a);
        assert_eq!(m.next_frame(), b);
    }

    #[test]
    fn tagged_music_reports_only_the_natural_end_of_its_selection() {
        let mut mixer = Mixer::new(4);
        let mut track = sound(Bus::Music, 2, 1, vec![10000, -10000]);
        track.music_end = Some(1);
        mixer.play(track.clone());
        assert!(mixer.next_frame()[0] > 0.0);
        assert_eq!(mixer.take_music_end(), None);

        track.music_end = Some(2);
        mixer.play(track);
        assert!(mixer.next_frame()[0] > 0.0);
        assert_eq!(mixer.next_frame(), [0.0; 2]);
        let last = mixer.next_frame();
        assert!(last[0] < 0.0);
        assert_eq!(mixer.take_music_end(), None);
        assert_eq!(mixer.next_frame(), last);
        assert_eq!(mixer.take_music_end(), Some(2));
        assert_eq!(mixer.next_frame(), [0.0; 2]);
        assert_eq!(mixer.take_music_end(), None);
    }

    #[test]
    fn voices_are_bounded_responses_replace_and_eva_queues() {
        let mut m = Mixer::new(1);
        for _ in 0..1000 {
            m.play(sound(Bus::Effect, 1, 1, vec![32767]));
        }
        assert_eq!(m.voices.len(), MAX_VOICES);
        assert_eq!(m.next_frame(), [1.0; 2]);
        for _ in 0..2 {
            m.play(sound(Bus::Response, 1, 1, vec![1000]));
        }
        assert_eq!(m.voices.len(), 1);
        for _ in 0..100 {
            m.play(sound(Bus::Eva, 1, 1, vec![2000]));
        }
        assert_eq!(m.eva.len(), MAX_EVA);
        assert_eq!(
            m.voices.iter().filter(|v| v.sound.bus == Bus::Eva).count(),
            1
        );
        for _ in 0..9 {
            assert!(m.next_frame()[0] > 0.0);
        }
        assert_eq!(m.next_frame(), [0.0; 2]);
    }

    #[test]
    fn protected_buses_displace_the_oldest_of_equal_priority_effects() {
        let mut mixer = Mixer::new(1);
        for id in 0..MAX_VOICES {
            let mut effect = sound(Bus::Effect, 1, 1, vec![id as i16]);
            effect.effect_priority = EffectPriority::Critical;
            mixer.play(effect);
        }
        let mut peer = sound(Bus::Effect, 1, 1, vec![32]);
        peer.effect_priority = EffectPriority::Critical;
        mixer.play(peer);
        for bus in [Bus::Music, Bus::Selection, Bus::Response, Bus::Eva] {
            mixer.play(sound(bus, 1, 1, vec![0]));
        }
        mixer.play(sound(Bus::Effect, 1, 1, vec![-1]));
        let effects: Vec<_> = mixer
            .voices
            .iter()
            .filter(|v| v.sound.bus == Bus::Effect)
            .map(|v| v.sound.pcm.samples[0])
            .collect();
        assert_eq!(effects, (5..=32).collect::<Vec<_>>());
        assert_eq!(mixer.voices.len(), MAX_VOICES);
    }

    #[test]
    fn an_order_and_an_announcement_can_interrupt_a_full_selection_chorus() {
        let mut mixer = Mixer::new(1);
        for _ in 0..MAX_VOICES {
            mixer.play(sound(Bus::Selection, 1, 1, vec![100]));
        }
        for bus in [Bus::Response, Bus::Eva, Bus::Music] {
            mixer.play(sound(bus, 1, 1, vec![100]));
            assert!(mixer.voices.iter().any(|v| v.sound.bus == bus));
        }
        assert_eq!(mixer.voices.len(), MAX_VOICES);
        assert_eq!(
            mixer
                .voices
                .iter()
                .filter(|v| v.sound.bus == Bus::Selection)
                .count(),
            MAX_VOICES - 3
        );
    }

    #[test]
    fn eva_keeps_submission_order_when_a_line_arrives_between_frames() {
        let mut mixer = Mixer::new(1);
        let line = |value| sound(Bus::Eva, 1, 1, vec![value]);
        let output = |value: i16| [f32::from(value) / 32768.0 * 0.8; 2];

        mixer.play(line(1000));
        mixer.play(line(2000));
        assert_eq!(mixer.next_frame(), output(1000));
        mixer.play(line(3000));
        assert_eq!(mixer.next_frame(), output(2000), "oldest queued line");
        assert_eq!(mixer.next_frame(), output(3000), "new arrival");
        assert_eq!(mixer.next_frame(), [0.0; 2]);
    }

    #[test]
    fn invalid_pcm_is_silent() {
        let mut m = Mixer::new(44100);
        for (rate, channels, data) in [
            (0, 1, vec![1]),
            (1, 0, vec![1]),
            (1, 2, vec![1]),
            (1, 1, vec![]),
        ] {
            m.play(sound(Bus::Effect, rate, channels, data));
        }
        assert_eq!(m.next_frame(), [0.0; 2]);
    }
}
