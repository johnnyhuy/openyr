//! Settings presented by the retail 800x600 Options dialog.
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Scroll,
    Music,
    Sound,
    Voice,
}

impl Slider {
    pub fn rect(self) -> (i32, i32, i32, i32) {
        match self {
            Self::Scroll => (357, 330, 181, 22),
            Self::Music => (123, 470, 79, 22),
            Self::Sound => (269, 470, 79, 22),
            Self::Voice => (416, 470, 79, 22),
        }
    }

    pub fn max(self) -> u8 {
        if self == Self::Scroll {
            6
        } else {
            10
        }
    }

    pub fn thumb(self, value: u8) -> i32 {
        let (x, _, width, _) = self.rect();
        x + 1 + (i32::from(value) * (width - super::setup::THUMB_WIDTH - 2)) / i32::from(self.max())
    }

    pub fn value_at(self, x: i32) -> u8 {
        let (left, _, width, _) = self.rect();
        let travel = width - super::setup::THUMB_WIDTH - 2;
        let offset = x.saturating_sub(left + 1).clamp(0, travel);
        ((offset * i32::from(self.max()) + travel / 2) / travel) as u8
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackKey {
    #[default]
    A,
    G,
    I,
    O,
    U,
    Y,
}

impl AttackKey {
    // These physical letters are available for the Attack Move binding.
    pub fn from_code(code: KeyCode) -> Option<Self> {
        match code {
            KeyCode::KeyA => Some(Self::A),
            KeyCode::KeyG => Some(Self::G),
            KeyCode::KeyI => Some(Self::I),
            KeyCode::KeyO => Some(Self::O),
            KeyCode::KeyU => Some(Self::U),
            KeyCode::KeyY => Some(Self::Y),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::G => "G",
            Self::I => "I",
            Self::O => "O",
            Self::U => "U",
            Self::Y => "Y",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub volume: [u8; 3],
    pub scroll: u8,
    pub tooltips: bool,
    pub attack_key: AttackKey,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: [10; 3],
            scroll: 3,
            tooltips: true,
            attack_key: AttackKey::A,
        }
    }
}

impl Settings {
    pub fn value_mut(&mut self, field: Slider) -> &mut u8 {
        match field {
            Slider::Scroll => &mut self.scroll,
            Slider::Music => &mut self.volume[0],
            Slider::Sound => &mut self.volume[1],
            Slider::Voice => &mut self.volume[2],
        }
    }
}
