//! Retail mouse canvases. Hotspots/cadence are documented in formats/cursors.md.

use crate::match_config::GameSpeed;
use std::ops::Range;
use yr_assets::AssetFs;
use yr_formats::{Palette, ShpFile};

const WIDTH: usize = 55;
const HEIGHT: usize = 43;
const LOAD_CANCELLED: &str = "Loading cancelled";

/// Screen directions in the clockwise order of retail scroll canvases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Direction {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

impl Direction {
    pub const ALL: [Self; 8] = [
        Self::North,
        Self::NorthEast,
        Self::East,
        Self::SouthEast,
        Self::South,
        Self::SouthWest,
        Self::West,
        Self::NorthWest,
    ];

    pub fn axes(self) -> (i8, i8) {
        match self {
            Self::North => (0, -1),
            Self::NorthEast => (1, -1),
            Self::East => (1, 0),
            Self::SouthEast => (1, 1),
            Self::South => (0, 1),
            Self::SouthWest => (-1, 1),
            Self::West => (-1, 0),
            Self::NorthWest => (-1, -1),
        }
    }

    pub fn from_axes(x: i8, y: i8) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.axes() == (x, y))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pointer,
    Select,
    Move,
    Blocked,
    Attack,
    AttackMove,
    Harvest,
    Enter,
    NoEnter,
    Deploy,
    Evacuate,
    NoDeploy,
    EngineerRepair,
    Repair,
    NoRepair,
    NoVehicleRepair,
    Sell,
    NoSell,
    ForceShield,
    NoForceShield,
    /// A C4 charge on a building.
    Demolish,
    /// A Crazy Ivan's bomb.
    IvanBomb,
    /// An Engineer removing a bomb.
    Disarm,
    Guard,
    /// True when both requested camera axes are blocked.
    Scroll(Direction, bool),
}

impl Kind {
    pub const ALL: [Self; 40] = [
        Self::Pointer,
        Self::Select,
        Self::Move,
        Self::Blocked,
        Self::Attack,
        Self::AttackMove,
        Self::Harvest,
        Self::Enter,
        Self::NoEnter,
        Self::Deploy,
        Self::Evacuate,
        Self::NoDeploy,
        Self::EngineerRepair,
        Self::Repair,
        Self::NoRepair,
        Self::NoVehicleRepair,
        Self::Sell,
        Self::NoSell,
        Self::ForceShield,
        Self::NoForceShield,
        Self::Demolish,
        Self::IvanBomb,
        Self::Disarm,
        Self::Guard,
        Self::Scroll(Direction::North, false),
        Self::Scroll(Direction::NorthEast, false),
        Self::Scroll(Direction::East, false),
        Self::Scroll(Direction::SouthEast, false),
        Self::Scroll(Direction::South, false),
        Self::Scroll(Direction::SouthWest, false),
        Self::Scroll(Direction::West, false),
        Self::Scroll(Direction::NorthWest, false),
        Self::Scroll(Direction::North, true),
        Self::Scroll(Direction::NorthEast, true),
        Self::Scroll(Direction::East, true),
        Self::Scroll(Direction::SouthEast, true),
        Self::Scroll(Direction::South, true),
        Self::Scroll(Direction::SouthWest, true),
        Self::Scroll(Direction::West, true),
        Self::Scroll(Direction::NorthWest, true),
    ];

    pub fn frames(self) -> (usize, usize) {
        match self {
            Self::Pointer => (0, 1),
            Self::Select => (18, 13),
            Self::Enter => (89, 10),
            Self::NoEnter | Self::NoVehicleRepair => (99, 1),
            Self::Deploy | Self::Evacuate => (110, 9),
            Self::NoDeploy => (119, 1),
            Self::Move => (31, 10),
            Self::Blocked => (41, 1),
            Self::Attack => (53, 5),
            Self::AttackMove => (404, 9),
            Self::Harvest => (90, 9),
            Self::EngineerRepair => (150, 20),
            Self::Repair => (170, 20),
            Self::NoRepair => (190, 1),
            Self::Sell => (129, 10),
            Self::NoSell => (149, 1),
            // Ares MouseCursors.txt: ForceShield (450, 10, interval 4, centre)
            // and NoForceShield (460, 10, interval 4, centre) in MOUSE.SHA.
            Self::ForceShield => (450, 10),
            Self::NoForceShield => (460, 10),
            // Sabotage, IvanBomb and Disarm, from the same list.
            Self::Demolish => (309, 10),
            Self::IvanBomb => (204, 5),
            Self::Disarm => (369, 15),
            // The shield of the installed sheet. See docs/formats/cursors.md.
            Self::Guard => (394, 10),
            Self::Scroll(direction, blocked) => {
                (2 + direction as usize + usize::from(blocked) * 8, 1)
            }
        }
    }

    fn ticks_per_frame(self, speed: GameSpeed) -> u64 {
        match self {
            // These actions advance about 15 times per second, at most once
            // per tick on slower settings. See docs/formats/cursors.md.
            Self::Move
            | Self::Select
            | Self::Enter
            | Self::Deploy
            | Self::Evacuate
            | Self::ForceShield
            | Self::NoForceShield
            | Self::Demolish
            | Self::IvanBomb
            | Self::Disarm
            | Self::Guard => u64::from(speed.ticks_per_second().div_ceil(15)),
            _ => 2,
        }
    }

    pub fn frame(self, tick: u64) -> usize {
        self.frame_at_speed(tick, GameSpeed::default())
    }

    fn frame_at_speed(self, tick: u64, speed: GameSpeed) -> usize {
        let (first, count) = self.frames();
        first + (tick / self.ticks_per_frame(speed) % count as u64) as usize
    }

    pub fn hotspot(self) -> (i32, i32) {
        if let Self::Scroll(direction, _) = self {
            // Native inward placement keeps the whole canvas visible at an
            // edge. Original scroll hotspots still require observation.
            let (x, y) = direction.axes();
            (27 + i32::from(x) * 27, 21 + i32::from(y) * 21)
        } else if self == Self::Pointer {
            (0, 0)
        } else {
            (27, 21)
        }
    }
}

#[derive(Default)]
pub struct Art {
    frames: Vec<Vec<u8>>,
}

struct CursorClip {
    origin: (i64, i64),
    columns: Range<usize>,
    rows: Range<usize>,
}

impl CursorClip {
    fn new((width, height): (u32, u32), (px, py): (f64, f64), kind: Kind) -> Option<Self> {
        if !(0.0..f64::from(width)).contains(&px) || !(0.0..f64::from(height)).contains(&py) {
            return None;
        }
        let (hotspot_x, hotspot_y) = kind.hotspot();
        let x = px.floor() as i64 - i64::from(hotspot_x);
        let y = py.floor() as i64 - i64::from(hotspot_y);
        Some(Self {
            origin: (x, y),
            columns: (-x).max(0) as usize..(i64::from(width) - x).min(WIDTH as i64) as usize,
            rows: (-y).max(0) as usize..(i64::from(height) - y).min(HEIGHT as i64) as usize,
        })
    }
}

enum DecodeError {
    Invalid,
    Cancelled,
}

impl Art {
    pub fn load(fs: &AssetFs) -> Self {
        Self::load_with_cancel(fs, &|| false).expect("cursor loading without cancellation")
    }

    pub(crate) fn load_with_cancel(
        fs: &AssetFs,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, &'static str> {
        if cancelled() {
            return Err(LOAD_CANCELLED);
        }
        // Yuri's Revenge extends RA2's sheet under a different extension.
        let data = fs.read("MOUSE.SHA").or_else(|| fs.read("MOUSE.SHP"));
        let palette = fs.read("MOUSEPAL.PAL");
        let decoded = data
            .zip(palette)
            .map_or(Err(DecodeError::Invalid), |(data, pal)| {
                Self::decode(data, pal, cancelled)
            });
        match decoded {
            Ok(art) => Ok(art),
            Err(DecodeError::Cancelled) => Err(LOAD_CANCELLED),
            Err(DecodeError::Invalid) => {
                if cancelled() {
                    return Err(LOAD_CANCELLED);
                }
                eprintln!("OpenYR: cursor art unavailable; keeping the system pointer");
                Ok(Self::default())
            }
        }
    }

    fn decode(
        data: &[u8],
        palette: &[u8],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, DecodeError> {
        let shp = ShpFile::parse(data).map_err(|_| DecodeError::Invalid)?;
        // Bound total decoded UI memory before allocating any canvases.
        if (usize::from(shp.width), usize::from(shp.height)) != (WIDTH, HEIGHT)
            || !matches!(shp.frames.len(), 450 | 517)
        {
            return Err(DecodeError::Invalid);
        }
        let palette = Palette::parse(palette).ok_or(DecodeError::Invalid)?;
        let mut frames = Vec::with_capacity(shp.frames.len());
        for i in 0..shp.frames.len() {
            if i % 16 == 0 && cancelled() {
                return Err(DecodeError::Cancelled);
            }
            let indices = shp
                .decode_frame_canvas(i)
                .map_err(|_| DecodeError::Invalid)?;
            frames.push(
                indices
                    .into_iter()
                    .flat_map(|index| {
                        if index == 0 {
                            [0; 4]
                        } else {
                            palette.rgba(index)
                        }
                    })
                    .collect(),
            );
        }
        if cancelled() {
            return Err(DecodeError::Cancelled);
        }
        Ok(Self { frames })
    }

    pub fn available(&self) -> bool {
        !self.frames.is_empty()
    }

    pub fn has_visible_frame(
        &self,
        size: (u32, u32),
        pos: (f64, f64),
        kind: Kind,
        tick: u64,
        speed: GameSpeed,
    ) -> bool {
        let Some(clip) = CursorClip::new(size, pos, kind) else {
            return false;
        };
        let Some(image) = self.frames.get(kind.frame_at_speed(tick, speed)) else {
            return false;
        };
        let pixels = image.as_chunks::<4>().0;
        clip.rows.into_iter().any(|row| {
            let offset = row * WIDTH;
            pixels[offset + clip.columns.start..offset + clip.columns.end]
                .iter()
                .any(|pixel| pixel[3] != 0)
        })
    }

    /// UI pixels and hotspot coordinates never pass through the map zoom.
    pub fn draw(&self, frame: &mut [u8], size: (u32, u32), pos: (f64, f64), kind: Kind, tick: u64) {
        self.draw_at_speed(frame, size, pos, kind, tick, GameSpeed::default());
    }

    pub fn draw_at_speed(
        &self,
        frame: &mut [u8],
        size: (u32, u32),
        pos: (f64, f64),
        kind: Kind,
        tick: u64,
        speed: GameSpeed,
    ) {
        let (width, height) = size;
        let Some(bytes) = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return;
        };
        if bytes != frame.len() {
            return;
        }
        let Some(clip) = CursorClip::new(size, pos, kind) else {
            return;
        };
        let Some(image) = self.frames.get(kind.frame_at_speed(tick, speed)) else {
            return;
        };
        let pixels = image.as_chunks::<4>().0;
        let (x, y) = clip.origin;
        for row in clip.rows {
            let dest_row = (y + row as i64) as usize * width as usize;
            for column in clip.columns.clone() {
                let source = pixels[row * WIDTH + column];
                if source[3] != 0 {
                    let at = (dest_row + (x + column as i64) as usize) * 4;
                    frame[at..at + 4].copy_from_slice(&source);
                }
            }
        }
    }
}

/// Per-window pointer ownership. Leaving/focus loss always restores the OS cursor.
#[derive(Default)]
pub struct Presence {
    pub inside: bool,
    pub focused: bool,
}
impl Presence {
    pub fn custom(&self, art: &Art, size: (u32, u32), pos: (f64, f64)) -> bool {
        self.active(size, pos) && art.available()
    }
    /// Shared ownership gate for custom drawing and pointer input.
    pub fn active(&self, size: (u32, u32), pos: (f64, f64)) -> bool {
        self.inside
            && self.focused
            && pos.0.is_finite()
            && pos.1.is_finite()
            && pos.0 >= 0.0
            && pos.1 >= 0.0
            && pos.0 < f64::from(size.0)
            && pos.1 < f64::from(size.1)
    }
}

#[cfg(test)]
mod tests;
