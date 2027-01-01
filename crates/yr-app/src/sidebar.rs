//! Shared window/headless production panel and its matching hit boxes.

pub(crate) mod art;
mod controls;
pub(crate) mod credits;
pub use controls::{control_at, draw_controls, ServiceMode};
mod power;
mod scroll;
mod timers;
pub use scroll::View;
pub mod radar;
pub(crate) mod text;
pub use art::SidebarArt;
use text::Typeface;

pub use crate::session::BuildCategory as Category;
use crate::{match_config::GameSpeed, session::Session};
use font8x8::{UnicodeFonts, BASIC_FONTS, GREEK_FONTS, HIRAGANA_FONTS, LATIN_FONTS};

pub const WIDTH: u32 = 168;
const COLUMNS: [i32; 2] = [22, 85];
const TAB_TOP: i32 = 197;
// Estimated from the slow skirmish samples in docs/formats/sidebar.md.
const READY_PHASE_TICKS: u64 = 12;
const TOP: i32 = 228;
pub(crate) const SLOT_W: i32 = 60;
pub(crate) const SLOT_H: i32 = 48;
const GAP: i32 = 2;
const NAME_COLS: usize = text::MAX_CHARS;
const PANEL: [u8; 4] = [24, 26, 32, 255];
const TEXT: [u8; 4] = [232, 236, 240, 255];
const GOLD: [u8; 4] = [255, 220, 96, 255];

// Button spacing belongs to the panel. A missing optional sheet must not
// move the remaining controls or change which clicks they accept.
#[derive(Clone, Copy)]
struct Layout {
    tab_x: i32,
    tab_size: (u16, u16),
    tab_gap: i32,
    repair: (i32, i32),
    service_size: (u16, u16),
    pip_width: u16,
    text: [u8; 4],
}

impl Layout {
    const ALLIED: Self = Self {
        tab_x: 26,
        tab_size: (28, 27),
        tab_gap: 1,
        repair: (20, 166),
        service_size: (64, 31),
        pip_width: 12,
        text: [160, 208, 248, 255],
    };
    const SOVIET: Self = Self {
        tab_x: 20,
        tab_size: (32, 28),
        tab_gap: 0,
        repair: (33, 165),
        service_size: (52, 32),
        pip_width: 16,
        text: [248, 252, 0, 255],
    };

    fn tab(self, width: u32, category: Category) -> (i32, i32, i32, i32) {
        let (w, h) = self.tab_size;
        let index = Category::ALL.iter().position(|&c| c == category).unwrap() as i32;
        let x = width.saturating_sub(WIDTH) as i32 + self.tab_x;
        (
            x + index * (i32::from(w) + self.tab_gap),
            TAB_TOP,
            i32::from(w),
            i32::from(h),
        )
    }

    fn tab_at(self, width: u32, pos: (f64, f64)) -> Option<Category> {
        Category::ALL.into_iter().find(|&category| {
            let (x, y, w, h) = self.tab(width, category);
            contains((x, y), (w, h), pos)
        })
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self::ALLIED
    }
}

/// Use configured retail test data, or an optional standard home install.
#[cfg(test)]
fn retail_directory() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;

    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        return Some(path);
    }
    let path =
        PathBuf::from(std::env::var_os("HOME")?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    path.is_dir().then_some(path)
}

impl Category {
    pub const ALL: [Self; 4] = [
        Self::Structures,
        Self::Defences,
        Self::Infantry,
        Self::Vehicles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Structures => "Structures",
            Self::Defences => "Defences",
            Self::Infantry => "Infantry",
            Self::Vehicles => "Vehicles",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::Structures => "structures",
            Self::Defences => "defences",
            Self::Infantry => "infantry",
            Self::Vehicles => "vehicles",
        }
    }
}

/// Abilities scroll with production without changing any production index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Power(yr_sim::Power),
    Slot(usize),
}

/// Entries of one page, in display order. The shield comes first on the
/// Defences page while a lab stands. Other pages are production only.
pub fn entries(session: &Session, category: Category) -> impl Iterator<Item = Entry> + '_ {
    yr_sim::Power::CLICKABLE
        .iter()
        .copied()
        .filter(move |&power| {
            category == Category::Defences
                && (power != yr_sim::Power::Reveal
                    || session.sim.player_knowledge(yr_sim::OWNER_PLAYER).is_some())
                && session
                    .sim
                    .power_charge(yr_sim::OWNER_PLAYER, power)
                    .is_some()
        })
        .map(Entry::Power)
        .chain(slots(session, category).map(Entry::Slot))
}

/// Original session slots, in display order. Never reindex production ids.
pub fn slots(session: &Session, category: Category) -> impl Iterator<Item = usize> + '_ {
    session
        .buildables
        .iter()
        .enumerate()
        .filter_map(move |(slot, b)| {
            (b.category == category && session.slot_visible(slot)).then_some(slot)
        })
}

/// Native-pixel geometry, also used by window input and proof tests.
pub fn slot_origin(width: u32, index: usize) -> (i32, i32) {
    (
        width.saturating_sub(WIDTH) as i32 + COLUMNS[index % 2],
        TOP + (index / 2) as i32 * (SLOT_H + GAP),
    )
}

/// The shield button shows while the player owns a standing lab, as
/// the first entry of the Defences page.
pub fn force_shield_visible(session: &Session) -> bool {
    session.sim.force_shield_enabled() && session.sim.has_force_shield_lab(yr_sim::OWNER_PLAYER)
}

pub fn power_at(
    width: u32,
    height: u32,
    session: &Session,
    view: impl Into<View>,
    pos: (f64, f64),
) -> Option<yr_sim::Power> {
    view.into()
        .visible_entries(session, height)
        .find_map(|(i, entry)| {
            let Entry::Power(power) = entry else {
                return None;
            };
            contains(slot_origin(width, i), (SLOT_W, SLOT_H), pos).then_some(power)
        })
}

/// A white border marks the button while the player is targeting, at
/// whatever position the Defences list has scrolled it to.
pub fn draw_power_target(
    power: yr_sim::Power,
    frame: &mut [u8],
    width: u32,
    height: u32,
    session: &Session,
    view: impl Into<View>,
) {
    let Some((i, _)) = view
        .into()
        .visible_entries(session, height)
        .find(|(_, entry)| *entry == Entry::Power(power))
    else {
        return;
    };
    let mut canvas = Canvas {
        frame,
        width,
        height,
        face: Typeface(session.sidebar_art.font.as_ref()),
    };
    let (sx, sy) = slot_origin(width, i);
    canvas.rect((sx, sy), (SLOT_W, 1), TEXT);
    canvas.rect((sx, sy + SLOT_H - 1), (SLOT_W, 1), TEXT);
    canvas.rect((sx, sy), (1, SLOT_H), TEXT);
    canvas.rect((sx + SLOT_W - 1, sy), (1, SLOT_H), TEXT);
}

pub fn tab_origin(width: u32, category: Category) -> (i32, i32) {
    let (x, y, _, _) = Layout::ALLIED.tab(width, category);
    (x, y)
}

fn contains((x, y): (i32, i32), (w, h): (i32, i32), pos: (f64, f64)) -> bool {
    pos.0 >= f64::from(x)
        && pos.0 < f64::from(x + w)
        && pos.1 >= f64::from(y)
        && pos.1 < f64::from(y + h)
}

pub fn tab_at(width: u32, pos: (f64, f64)) -> Option<Category> {
    Layout::ALLIED.tab_at(width, pos)
}

/// Mobile openings unlock tabs with the first visible order in each category.
/// Queued orders remain reachable even after losing their factory. The
/// shield button alone unlocks the Defences tab.
pub fn tab_enabled(session: &Session, category: Category) -> bool {
    !session.match_config.mobile_start || entries(session, category).next().is_some()
}

pub fn session_tab_at(width: u32, session: &Session, pos: (f64, f64)) -> Option<Category> {
    session
        .sidebar_art
        .layout
        .tab_at(width, pos)
        .filter(|&tab| tab_enabled(session, tab))
}

pub fn slot_at(
    width: u32,
    height: u32,
    session: &Session,
    view: impl Into<View>,
    pos: (f64, f64),
) -> Option<usize> {
    if !contains((0, 0), (width as i32, height as i32), pos) {
        return None;
    }
    view.into()
        .visible_entries(session, height)
        .find_map(|(i, entry)| {
            let Entry::Slot(slot) = entry else {
                return None;
            };
            contains(slot_origin(width, i), (SLOT_W, SLOT_H), pos).then_some(slot)
        })
}

/// How long a charged Force Shield has flashed its sidebar tab.
/// This is presentation only and is not saved, so loading starts it again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShieldFlash {
    /// `FlashSidebarTabFrames`. Without it the tab flashes until the shot.
    frames: Option<i64>,
    ticks: i64,
}

impl ShieldFlash {
    pub fn new(frames: Option<i64>) -> Self {
        Self { frames, ticks: 0 }
    }

    pub(crate) fn advance(&mut self, ready: bool) {
        self.ticks = if ready { self.ticks + 1 } else { 0 };
    }

    fn on(&self) -> bool {
        self.frames.is_none_or(|n| self.ticks.max(1) <= n)
    }
}

pub fn ready_categories(session: &Session) -> impl Iterator<Item = Category> + '_ {
    // `FlashSidebarTabFrames` limits how long a charged shield flashes its tab.
    let shield = (session.force_shield_flash.on()
        && session.sim.force_shield_ready(yr_sim::OWNER_PLAYER))
    .then_some(Category::Defences);
    shield.into_iter().chain(
        session
            .ready_structures()
            .filter_map(|slot| session.buildables.get(slot).map(|b| b.category)),
    )
}

/// Full-power duration, rounded up to the next tenth of a second.
pub fn duration(ticks: u32) -> String {
    duration_at_speed(ticks, GameSpeed::Normal)
}

fn duration_at_speed(ticks: u32, speed: GameSpeed) -> String {
    let tenths = (u64::from(ticks) * 10).div_ceil(u64::from(speed.ticks_per_second()));
    if tenths.is_multiple_of(10) {
        format!("{}s", tenths / 10)
    } else {
        format!("{}.{:01}s", tenths / 10, tenths % 10)
    }
}

/// Queue progress selects authored angular coverage, never a redraw clock.
fn clock_phase(done: i64, total: i64, frames: usize) -> usize {
    if total <= 0 || frames == 0 {
        return 0;
    }
    if done >= total || frames < 2 {
        return 0;
    }
    // Frame 0 is clear. Frames 1..54 progressively uncover the cameo.
    1 + (i128::from(done.max(0)) * (frames - 1) as i128 / i128::from(total)) as usize
}

/// A power entry at one list position. The production clock covers
/// the cameo while it charges, and the Ready label shows when charged.
fn draw_power_entry(
    power: yr_sim::Power,
    canvas: &mut Canvas<'_>,
    session: &Session,
    art: &SidebarArt,
    (sx, sy): (i32, i32),
) {
    let cameo = if power == yr_sim::Power::Shield {
        session.force_shield_cameo.as_ref()
    } else {
        session.power_cameos.get(&power)
    };
    if let Some((w, h, pixels)) = cameo {
        for y in 0..(*h).min(SLOT_H as u32) {
            for x in 0..(*w).min(SLOT_W as u32) {
                let at = ((y * w + x) * 4) as usize;
                if pixels[at + 3] != 0 {
                    canvas.pixel(
                        sx + x as i32,
                        sy + y as i32,
                        [pixels[at], pixels[at + 1], pixels[at + 2], 255],
                    );
                }
            }
        }
    } else {
        // Authored fallback, so the button reads without installed art.
        canvas.rect((sx, sy), (SLOT_W, SLOT_H), [36, 64, 96, 255]);
        canvas.rect((sx, sy), (SLOT_W, 1), GOLD);
        canvas.rect((sx, sy + SLOT_H - 1), (SLOT_W, 1), GOLD);
        canvas.rect((sx, sy), (1, SLOT_H), GOLD);
        canvas.rect((sx + SLOT_W - 1, sy), (1, SLOT_H), GOLD);
        canvas.text(
            (sx + 22, sy + 20),
            match power {
                yr_sim::Power::Shield => "FS",
                yr_sim::Power::Reveal => "PR",
                yr_sim::Power::Curtain => "IC",
                _ => "?",
            },
            GOLD,
            2,
        );
    }
    let Some((charged, recharge)) = session.sim.power_charge(yr_sim::OWNER_PLAYER, power) else {
        return;
    };
    let held = session.sim.power_held(yr_sim::OWNER_PLAYER, power);
    if charged == recharge {
        let label = if held { "On Hold" } else { "Ready" };
        let w = canvas.face.width(label);
        let x = sx + (SLOT_W - w) / 2;
        let h = canvas.face.line_height() + 2;
        canvas.label_background((x - 2).max(sx), sy, (w + 5).min(SLOT_W), h);
        canvas.text((x, sy + 1), label, art.layout.text, 7);
    } else if recharge > 0 {
        let phase = clock_phase(i64::from(charged), i64::from(recharge), art.clock.len());
        if let (Some(indices), Some(palette)) = (art.clock.get(phase), &art.clock_palette) {
            for (p, &index) in indices.iter().enumerate() {
                if index != 0 {
                    canvas.blend(
                        sx + p as i32 % SLOT_W,
                        sy + p as i32 / SLOT_W,
                        palette.rgba(index),
                    );
                }
            }
        } else {
            let filled = i64::from(SLOT_W) * i64::from(charged) / i64::from(recharge);
            canvas.rect((sx, sy + SLOT_H - 4), (filled as i32, 3), GOLD);
        }
    }
}

pub fn draw(
    frame: &mut [u8],
    width: u32,
    height: u32,
    session: &Session,
    view: impl Into<View>,
    placing: Option<usize>,
) {
    let view = view.into();
    let mut canvas = Canvas {
        frame,
        width,
        height,
        face: Typeface(session.sidebar_art.font.as_ref()),
    };
    timers::draw(&mut canvas, session);
    let x0 = width.saturating_sub(WIDTH) as i32;
    let art = &session.sidebar_art;
    canvas.rect((x0, 0), (WIDTH as i32, height as i32), PANEL);
    for (image, y) in [(&art.credits, 0), (&art.top, 16), (&art.header, 158)] {
        if let Some(image) = image {
            canvas.image((x0, y), image);
        }
    }
    controls::paint(&mut canvas, session, ServiceMode::None);
    session.radar.draw(&mut canvas, session);
    let credits = session.displayed_credits().to_string();
    let cx = x0 + (WIDTH as i32 - canvas.face.width(&credits)) / 2;
    let credit_y = if canvas.face.0.is_some() { 2 } else { 4 };
    canvas.text((cx, credit_y), &credits, art.layout.text, 18);

    // SIDE2 includes the row gap and the left power channel.
    for y in (TOP - 1..height as i32).step_by((SLOT_H + GAP) as usize) {
        if let Some(image) = &art.row {
            canvas.image((x0, y), image);
        }
    }
    if let Some(image) = &art.bottom {
        canvas.image((x0, height as i32 - 26), image);
    }
    power::draw(&mut canvas, session);
    // Sample the match clock, so pausing, saving and extra redraws do
    // not advance the ready indicator.
    let flash = session.sim.tick() / READY_PHASE_TICKS % 2 == 1;
    for (i, tab) in Category::ALL.into_iter().enumerate() {
        let (x, y, w, h) = art.layout.tab(width, tab);
        let enabled = tab_enabled(session, tab);
        let phase = if enabled {
            view.tab_frame(tab, flash && ready_categories(session).any(|c| c == tab))
        } else {
            2
        };
        if let Some(image) = art.tabs[i].get(phase) {
            canvas.image((x, y), image);
        } else {
            let highlighted = phase == 1 || phase >= 3;
            canvas.rect((x, y), (w, h), if highlighted { GOLD } else { PANEL });
            if enabled {
                canvas.text((x + 10, y + 10), &i.to_string(), TEXT, 1);
            }
            if phase >= 3 {
                canvas.rect((x, y), (w, 2), [0, 0, 0, 255]);
                canvas.rect((x, y), (2, h), [0, 0, 0, 255]);
            }
        }
    }
    for (i, entry) in view.visible_entries(session, height) {
        let (sx, sy) = slot_origin(width, i);
        if let Entry::Power(power) = entry {
            draw_power_entry(power, &mut canvas, session, art, (sx, sy));
            continue;
        }
        let Entry::Slot(slot) = entry else { continue };
        let buildable = &session.buildables[slot];
        if let Some((w, h, pixels)) = &buildable.cameo {
            for y in 0..(*h).min(SLOT_H as u32) {
                for x in 0..(*w).min(SLOT_W as u32) {
                    let at = ((y * w + x) * 4) as usize;
                    if pixels[at + 3] != 0 {
                        canvas.pixel(
                            sx + x as i32,
                            sy + y as i32,
                            [pixels[at], pixels[at + 1], pixels[at + 2], 255],
                        );
                    }
                }
            }
        }
        let (count, head) = session.slot_status(slot);
        // Keep paid orders visible. Only competing icons on this page dim.
        if let Some((done, total)) = head.filter(|(_, total)| *total > 0) {
            let phase = clock_phase(done, total, art.clock.len());
            if let (Some(indices), Some(palette)) = (art.clock.get(phase), &art.clock_palette) {
                for (p, &index) in indices.iter().enumerate() {
                    if index != 0 {
                        canvas.blend(
                            sx + p as i32 % SLOT_W,
                            sy + p as i32 / SLOT_W,
                            palette.rgba(index),
                        );
                    }
                }
            }
        } else if buildable.factory.yard_queue_full(session.sim.production()) {
            for y in sy..sy + SLOT_H {
                for x in sx..sx + SLOT_W {
                    canvas.blend(x, y, [0; 4]);
                }
            }
        } else if !session.slot_available(slot) {
            canvas.shade((sx, sy), (SLOT_W, SLOT_H));
        }
        if count > 0 && buildable.footprint().is_none() {
            let y = if canvas.face.0.is_some() {
                sy - 2
            } else {
                sy + 2
            };
            canvas.text((sx + 2, y), &count.to_string(), TEXT, 6);
        }
        let status = match session.slot_head(slot) {
            Some(o) if o.factory.uses_yard() && o.done() => Some(if session.slot_ready(slot) {
                "Ready"
            } else {
                "No Yard"
            }),
            Some(o) if o.held => Some("On Hold"),
            _ => None,
        };
        if let Some(label) = status {
            let w = canvas.face.width(label);
            let x = sx + (SLOT_W - w) / 2;
            let h = canvas.face.line_height() + 2;
            let y = sy
                + if count > 0 && buildable.footprint().is_none() {
                    h
                } else {
                    0
                };
            canvas.label_background((x - 2).max(sx), y, (w + 5).min(SLOT_W), h);
            canvas.text((x, y + 1), label, art.layout.text, 7);
        }
        if placing == Some(slot) {
            canvas.rect((sx, sy), (SLOT_W, 1), TEXT);
            canvas.rect((sx, sy + SLOT_H - 1), (SLOT_W, 1), TEXT);
            canvas.rect((sx, sy), (1, SLOT_H), TEXT);
            canvas.rect((sx + SLOT_W - 1, sy), (1, SLOT_H), TEXT);
        }
    }
    view.draw_buttons(&mut canvas, session);
}

/// Localized details remain available without widening the retail cameo grid.
pub fn draw_tooltip(
    frame: &mut [u8],
    width: u32,
    height: u32,
    session: &Session,
    view: impl Into<View>,
    cursor: (f64, f64),
) {
    let view: View = view.into();
    let face = Typeface(session.sidebar_art.font.as_ref());
    let text_width = width.saturating_sub(12) as i32;
    let line_height = face.line_height();
    let line_limit = (height.saturating_sub(8) as i32 / line_height) as usize;
    let mut lines = Vec::new();
    let mut add_lines = |text: &str| lines.extend(face.tooltip_lines(text, text_width));
    if power::contains(width, height, cursor) {
        for line in power::tooltip(session.sim.power()) {
            add_lines(&line);
        }
    } else if let Some(power) = power_at(width, height, session, view, cursor) {
        add_lines(
            session
                .power_labels
                .get(&power)
                .map_or("Power", String::as_str),
        );
        add_lines(if session.sim.power_ready(yr_sim::OWNER_PLAYER, power) {
            "Ready"
        } else {
            "Charging"
        });
    } else if let Some(slot) = slot_at(width, height, session, view, cursor) {
        let buildable = &session.buildables[slot];
        add_lines(&buildable.name);
        add_lines(&format!(
            "${} {}",
            session
                .sim
                .support_cost(yr_sim::OWNER_PLAYER, buildable.factory, buildable.cost),
            duration_at_speed(buildable.ticks, session.match_config.speed)
        ));
        if let Some(head) = session.slot_head(slot).filter(|o| !o.done()) {
            if head.held {
                add_lines("Left-click to resume");
                add_lines("Right-click to cancel");
            } else {
                add_lines("Right-click to hold");
            }
        }
    }
    lines.truncate(line_limit);
    let Some(w) = lines.iter().map(|line| face.width(line)).max() else {
        return;
    };
    let w = w + 12;
    let h = lines.len() as i32 * line_height + 8;
    let x = (width.saturating_sub(WIDTH) as i32 - w - 4).max(0);
    let y = (cursor.1 as i32).clamp(0, (height as i32 - h).max(0));
    let mut canvas = Canvas {
        frame,
        width,
        height,
        face: Typeface(session.sidebar_art.font.as_ref()),
    };
    canvas.rect((x, y), (w, h), GOLD);
    canvas.rect((x + 1, y + 1), (w - 2, h - 2), [0, 0, 0, 255]);
    for (i, line) in lines.iter().enumerate() {
        let top = if face.0.is_some() { 1 } else { 5 };
        canvas.text(
            (x + 6, y + top + i as i32 * line_height),
            line,
            GOLD,
            NAME_COLS,
        );
    }
}

fn fallback_glyph(ch: char) -> Option<[u8; 8]> {
    BASIC_FONTS
        .get(ch)
        .or_else(|| LATIN_FONTS.get(ch))
        .or_else(|| GREEK_FONTS.get(ch))
        .or_else(|| HIRAGANA_FONTS.get(ch))
}

pub(crate) struct Canvas<'a> {
    pub(crate) frame: &'a mut [u8],
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) face: Typeface<'a>,
}

/// Return the visible destination and the number of source pixels clipped off the start.
fn clipped_axis(origin: i32, length: u32, limit: u32) -> (std::ops::Range<usize>, usize) {
    let start = (origin.max(0) as u32).min(limit);
    let skip = origin.min(0).unsigned_abs();
    let count = length.saturating_sub(skip).min(limit - start);
    (start as usize..(start + count) as usize, skip as usize)
}

impl Canvas<'_> {
    pub(crate) fn pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height {
            let at = ((y as u32 * self.width + x as u32) * 4) as usize;
            self.frame[at..at + 4].copy_from_slice(&color);
        }
    }

    // The observed 16-bit panel rounds each half down in RGB565 before
    // adding it to the other half. Zero indices never reach this blend.
    fn blend(&mut self, x: i32, y: i32, tint: [u8; 4]) {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return;
        }
        let at = ((y as u32 * self.width + x as u32) * 4) as usize;
        for (c, mask) in [0xf0, 0xf8, 0xf0].into_iter().enumerate() {
            let dst = &mut self.frame[at + c];
            *dst = ((*dst & mask) >> 1) + ((tint[c] & mask) >> 1);
        }
    }

    fn label_background(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for py in y.max(0)..(y + h).min(self.height as i32) {
            for px in x.max(0)..(x + w).min(self.width as i32) {
                let at = ((py as u32 * self.width + px as u32) * 4) as usize;
                for (c, mask) in [0xf8, 0xfc, 0xf8].into_iter().enumerate() {
                    let dst = &mut self.frame[at + c];
                    *dst = ((u16::from(*dst & mask) * 5 / 16) as u8) & mask;
                }
            }
        }
    }

    pub(crate) fn image(&mut self, (x, y): (i32, i32), image: &art::Image) {
        let (xs, skip_x) = clipped_axis(x, image.width, self.width);
        let (ys, skip_y) = clipped_axis(y, image.height, self.height);
        if xs.is_empty() || ys.is_empty() {
            return;
        }
        let pixels = image.pixels.as_chunks::<4>().0;
        let frame = self.frame.as_chunks_mut::<4>().0;
        for (dy, source) in ys.zip(pixels.chunks(image.width as usize).skip(skip_y)) {
            let start = dy * self.width as usize + xs.start;
            let row = &mut frame[start..start + xs.len()];
            for (out, rgba) in row.iter_mut().zip(source.iter().skip(skip_x)) {
                if rgba[3] != 0 {
                    *out = *rgba;
                }
            }
        }
    }

    pub(crate) fn rect(&mut self, (x, y): (i32, i32), (w, h): (i32, i32), color: [u8; 4]) {
        let (xs, _) = clipped_axis(x, w.max(0) as u32, self.width);
        if xs.is_empty() {
            return;
        }
        let (ys, _) = clipped_axis(y, h.max(0) as u32, self.height);
        let frame = self.frame.as_chunks_mut::<4>().0;
        for dy in ys {
            let start = dy * self.width as usize + xs.start;
            frame[start..start + xs.len()].fill(color);
        }
    }

    pub(crate) fn shade(&mut self, (x, y): (i32, i32), (w, h): (i32, i32)) {
        for py in y.max(0)..(y + h).min(self.height as i32) {
            for px in x.max(0)..(x + w).min(self.width as i32) {
                let at = ((py as u32 * self.width + px as u32) * 4) as usize;
                for c in &mut self.frame[at..at + 3] {
                    *c /= 3;
                }
            }
        }
    }

    pub(crate) fn text(&mut self, (x, y): (i32, i32), text: &str, color: [u8; 4], columns: usize) {
        let mut dx = x;
        for ch in text.chars().take(columns) {
            if let Some(glyph) = self.face.glyph(ch) {
                for row in 0..glyph.height {
                    for col in 0..u32::from(glyph.width) {
                        if glyph.pixel(col, row) {
                            self.pixel(dx + col as i32, y + row as i32, color);
                        }
                    }
                }
            } else {
                let glyph = fallback_glyph(ch).unwrap_or_else(|| BASIC_FONTS.get('?').unwrap());
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..8 {
                        if bits & (1 << col) != 0 {
                            self.pixel(dx + col, y + row as i32, color);
                        }
                    }
                }
            }
            dx += self.face.advance(ch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_canvas_rows_preserve_source_stride_and_transparency() {
        let mut image = art::Image {
            width: 5,
            height: 4,
            pixels: (0..20)
                .flat_map(|i| [i, 50, 100, [0, 1, 128, 255][i as usize % 4]])
                .collect(),
        };
        let origins = [
            (0, 0),
            (1, 2),
            (-2, -1),
            (-1, 1),
            (2, -3),
            (4, 3),
            (-5, -4),
            (i32::MIN, 1),
            (i32::MAX, 0),
            (0, i32::MAX),
        ];
        for available in [80, 67, 0] {
            image.pixels.truncate(available);
            for size in [(0, 4), (5, 0), (1, 1), (3, 2), (8, 7)] {
                for origin in origins {
                    check_canvas_rows(&image, origin, size);
                }
            }
        }
    }

    fn check_canvas_rows(image: &art::Image, (x, y): (i32, i32), (w, h): (u32, u32)) {
        let fill = [7, 12, 19, 53];
        let mut actual = vec![77; (w * h * 4) as usize];
        let mut expected = actual.clone();
        let mut canvas = Canvas {
            frame: &mut actual,
            width: w,
            height: h,
            face: Typeface(None),
        };
        for paint_image in [false, true] {
            if paint_image {
                canvas.image((x, y), image);
            } else {
                canvas.rect((x, y), (5, 4), fill);
            }
            // Look up each destination pixel independently of the clipped spans.
            for dy in 0..h {
                for dx in 0..w {
                    let u = i64::from(dx) - i64::from(x);
                    let v = i64::from(dy) - i64::from(y);
                    if !(0..5).contains(&u) || !(0..4).contains(&v) {
                        continue;
                    }
                    let src = ((v * 5 + u) * 4) as usize;
                    let dst = ((dy * w + dx) * 4) as usize;
                    let rgba = image.pixels.get(src..src + 4);
                    if !paint_image {
                        expected[dst..dst + 4].copy_from_slice(&fill);
                    } else if let Some(pixel) = rgba.filter(|p| p[3] != 0) {
                        expected[dst..dst + 4].copy_from_slice(pixel);
                    }
                }
            }
            assert_eq!(canvas.frame, expected, "{w}x{h} at {x},{y}");
        }
        canvas.rect((0, 0), (-1, 4), fill);
        canvas.rect((0, 0), (3, 0), fill);
        assert_eq!(canvas.frame, expected);
    }

    #[test]
    fn native_tab_and_cameo_geometry_excludes_gutters() {
        for width in [WIDTH, 1280] {
            let x = f64::from(width - WIDTH);
            for (i, category) in Category::ALL.into_iter().enumerate() {
                for pos in [
                    (26.0 + i as f64 * 29.0, 197.0),
                    (53.0 + i as f64 * 29.0, 223.0),
                ] {
                    assert_eq!(tab_at(width, (x + pos.0, pos.1)), Some(category));
                }
            }
            for pos in [
                (25.0, 197.0),
                (54.0, 197.0),
                (83.0, 197.0),
                (112.0, 197.0),
                (141.0, 197.0),
                (26.0, 196.0),
                (26.0, 224.0),
            ] {
                assert_eq!(tab_at(width, (x + pos.0, pos.1)), None);
            }
            assert_eq!(slot_origin(width, 0), (x as i32 + 22, 228));
            assert_eq!(slot_origin(width, 1), (x as i32 + 85, 228));
            assert_eq!(slot_origin(width, 2), (x as i32 + 22, 278));
        }
    }

    #[test]
    fn clock_is_bounded_by_actual_progress_including_extreme_values() {
        assert_eq!(clock_phase(0, 100, 55), 1);
        assert_eq!(clock_phase(25, 100, 55), 14);
        assert_eq!(clock_phase(50, 100, 55), 28);
        assert_eq!(clock_phase(100, 100, 55), 0);
        assert_eq!(clock_phase(i64::MIN, i64::MAX, 55), 1);
        assert_eq!(clock_phase(i64::MAX, i64::MAX, 55), 0);
        assert_eq!(clock_phase(10, 0, 55), 0);
        assert_eq!(clock_phase(0, 100, 0), 0);
    }

    #[test]
    fn full_power_duration_rounding_is_bounded() {
        assert_eq!(duration(441), "29.4s");
        assert_eq!(duration(1), "0.1s");
        assert_eq!(duration(u32::MAX), "286331153s");
    }

    #[test]
    fn selected_speed_changes_the_shared_production_tooltip() {
        let (width, height) = (640, 480);
        let (x, y) = slot_origin(width, 0);
        let cursor = (f64::from(x + 10), f64::from(y + 10));
        let mut session = crate::session::save_tests::fresh("GI", 200, None);
        session.buildables[0].ticks = 441;
        let mut previous = None;
        for (speed, estimate) in [
            (GameSpeed::Slow, "44.1s"),
            (GameSpeed::Normal, "29.4s"),
            (GameSpeed::Fast, "14.7s"),
            (GameSpeed::VeryFast, "7.4s"),
        ] {
            session.match_config.speed = speed;
            let before = crate::snapshot::encode(&session).unwrap();
            assert_eq!(
                duration_at_speed(session.buildables[0].ticks, speed),
                estimate
            );
            let mut frame = vec![0; (width * height * 4) as usize];
            draw(
                &mut frame,
                width,
                height,
                &session,
                Category::Infantry,
                None,
            );
            draw_tooltip(
                &mut frame,
                width,
                height,
                &session,
                Category::Infantry,
                cursor,
            );
            assert_ne!(previous.as_ref(), Some(&frame));
            if let Some(dir) = std::env::var_os("OPENYR_SPEED_TOOLTIP_PROOF") {
                let path = std::path::PathBuf::from(dir).join(format!("{}.png", speed.label()));
                std::fs::write(path, yr_render::png::encode_rgba(width, height, &frame)).unwrap();
            }
            assert_eq!(crate::snapshot::encode(&session).unwrap(), before);
            previous = Some(frame);
            println!("{speed:?} displays {estimate} for 441 production ticks.");
        }
    }

    #[test]
    fn build_limit_dims_icon_blocks_click_and_hides_zero_or_exhausted_negative_slots() {
        let (width, height) = (640, 480);
        let cameo = Some((
            SLOT_W as u32,
            SLOT_H as u32,
            vec![240u8; (SLOT_W * SLOT_H * 4) as usize],
        ));
        let make = |limit: &str| {
            let mut s = crate::session::save_tests::fresh("Hero", 200, cameo.clone());
            s.sim.set_terrain(yr_sim::TerrainGrid::new(0, 0, 16, 16));
            s.sim.set_credits(10_000);
            s.sim.step(&[yr_sim::Command::PlaceBuilding {
                kind: 99,
                x: 4,
                y: 4,
                w: 3,
                h: 2,
                hp: 500,
                armor: 0,
                power: 500,
                owner: yr_sim::OWNER_PLAYER,
                role: yr_sim::Role::Barracks,
            }]);
            let rules = yr_rules::Rules::load(
                &yr_formats::IniFile::parse(&format!(
                    "[InfantryTypes]\n0=E1\n[E1]\nCost=200\nBuildLimit={limit}\n"
                )),
                &Default::default(),
            );
            s.sim.configure_build_limits(&s.kinds, &rules);
            s
        };
        let centre_pixel = |s: &Session| {
            let mut frame = vec![0u8; (width * height * 4) as usize];
            draw(&mut frame, width, height, s, Category::Infantry, None);
            let (sx, sy) = slot_origin(width, 0);
            let at = (((sy + SLOT_H / 2) as u32 * width + (sx + SLOT_W / 2) as u32) * 4) as usize;
            frame[at]
        };

        // Positive limit 1: bright before, dark and unclickable while standing, bright after loss.
        let mut s = make("1");
        assert!(s.slot_visible(0));
        assert!(s.slot_available(0));
        assert_eq!(centre_pixel(&s), 240);
        let first = s
            .production_click(0, false, &[])
            .expect("first click queues");
        assert!(
            s.production_click(0, false, &[first]).is_none(),
            "second click in same tick refused"
        );
        s.step(&[first]);
        for _ in 0..12 {
            s.step(&[]);
        }
        let hero_id = s
            .sim
            .units()
            .iter()
            .find(|u| u.owner == yr_sim::OWNER_PLAYER && u.kind == 0)
            .expect("hero spawned")
            .id;
        assert!(s.slot_visible(0), "positive limit keeps icon visible");
        assert!(!s.slot_available(0), "positive limit dims icon");
        assert_eq!(centre_pixel(&s), 80, "icon pixels shaded dark at limit");
        assert!(s.produce(0).is_none());
        assert!(s.production_click(0, false, &[]).is_none());

        s.step(&[yr_sim::Command::Destroy { id: hero_id }]);
        assert!(s.slot_available(0));
        assert_eq!(centre_pixel(&s), 240, "icon brightens when lost");
        assert!(s.production_click(0, false, &[]).is_some());

        // Zero limit: never shown and cannot be hit or ordered.
        let zero = make("0");
        let (sx, sy) = slot_origin(width, 0);
        let pos = (f64::from(sx + 10), f64::from(sy + 10));
        assert!(!zero.slot_visible(0));
        assert_eq!(slot_at(width, height, &zero, Category::Infantry, pos), None);
        assert!(zero.produce(0).is_none());

        // Negative limit -1: visible until built, then disappears permanently.
        let mut neg = make("-1");
        assert!(neg.slot_visible(0));
        let cmd = neg.production_click(0, false, &[]).unwrap();
        neg.step(&[cmd]);
        assert!(neg.slot_visible(0), "stays visible while building");
        for _ in 0..12 {
            neg.step(&[]);
        }
        assert!(!neg.slot_visible(0), "disappears once match cap is built");
        assert_eq!(slot_at(width, height, &neg, Category::Infantry, pos), None);
        let id = neg.sim.units()[0].id;
        neg.step(&[yr_sim::Command::Destroy { id }]);
        assert!(!neg.slot_visible(0), "stays hidden after loss");
    }
}
