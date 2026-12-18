//! Sound choices live outside the simulation and its random streams.
use std::collections::BTreeMap;
use yr_sim::Rng;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundHistory {
    pub(super) pitch_rng: Rng,
    pub(super) sample_rng: Rng,
    pub(super) ordered: BTreeMap<String, usize>,
}

impl Default for SoundHistory {
    fn default() -> Self {
        Self {
            pitch_rng: Rng::new(0),
            sample_rng: Rng::new(1),
            ordered: BTreeMap::new(),
        }
    }
}

impl SoundHistory {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, &'static str> {
        if self == &Self::default() {
            return Ok(Vec::new());
        }
        const LIMIT: &str = "sound history exceeds the match save limit";
        let mut out = self.pitch_rng.state().to_le_bytes().to_vec();
        out.extend(self.sample_rng.state().to_le_bytes());
        for (event, &next) in &self.ordered {
            let len = u16::try_from(event.len()).map_err(|_| LIMIT)?;
            let index = u32::try_from(next).map_err(|_| LIMIT)?;
            if out.len() + 6 + event.len() > usize::from(u16::MAX) {
                return Err(LIMIT);
            }
            out.extend(len.to_le_bytes());
            out.extend(index.to_le_bytes());
            out.extend(event.as_bytes());
        }
        Ok(out)
    }

    pub(crate) fn decode(mut bytes: &[u8]) -> Option<Self> {
        let (pitch, tail) = bytes.split_first_chunk::<8>()?;
        let (samples, tail) = tail.split_first_chunk::<8>()?;
        let mut history = Self {
            pitch_rng: Rng::new(u64::from_le_bytes(*pitch)),
            sample_rng: Rng::new(u64::from_le_bytes(*samples)),
            ordered: BTreeMap::new(),
        };
        bytes = tail;
        while !bytes.is_empty() {
            let (len, tail) = bytes.split_first_chunk::<2>()?;
            let (index, tail) = tail.split_first_chunk::<4>()?;
            let (name, tail) = tail.split_at_checked(usize::from(u16::from_le_bytes(*len)))?;
            let key = std::str::from_utf8(name).ok()?;
            let next = u32::from_le_bytes(*index);
            if next == 0
                || key.is_empty()
                || name.iter().any(u8::is_ascii_lowercase)
                || history
                    .ordered
                    .last_key_value()
                    .is_some_and(|(last, _)| last.as_str() >= key)
            {
                return None;
            }
            history.ordered.insert(key.to_owned(), next as usize);
            bytes = tail;
        }
        (history != Self::default()).then_some(history)
    }
}
