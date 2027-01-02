//! Modal in-match UI. Asset observations and limits: formats/menus.md.

mod art;
pub(crate) mod confirmation;
pub use confirmation::scroll_confirmation;
mod draw;
pub mod maps;
pub(crate) mod message;
pub mod options;
pub mod setup;
use crate::sidebar::text::Typeface;
pub use art::Art;
pub(crate) use draw::draw_saved_list;
pub use draw::{draw, draw_for_session};
pub use message::{dialog_scroll_bounds, scroll_message};
use std::{borrow::Cow, ffi::OsStr, path::PathBuf};

pub(crate) const FRONT_FOLDER_PICKER_AVAILABLE: bool = cfg!(target_os = "macos");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Closed,
    Main,
    SinglePlayer,
    Skirmish,
    ChooseMap,
    Exit,
    Pause,
    Save,
    Load,
    Delete,
    Controls,
    Options,
    Keyboard,
    Abort,
    Confirm(Intent),
    Loading,
    /// A match that kept no counts ends on a card.
    Result(bool),
    Score,
    Message {
        text: String,
        back: Box<Page>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Save(PathBuf),
    Load(PathBuf),
    QuickLoad(PathBuf),
    Delete(PathBuf),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LoadStage {
    Waiting,
    Preview,
    #[default]
    Session,
    Terrain,
    Artwork,
    Audio,
}

impl LoadStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Finishing the cancelled load...",
            Self::Preview => "Loading map preview...",
            Self::Session => "Preparing the match...",
            Self::Terrain => "Loading terrain...",
            Self::Artwork => "Loading unit and building artwork...",
            Self::Audio => "Preparing audio...",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadStatus {
    pub name: String,
    pub stage: LoadStage,
    pub map_name: String,
    pub battle: bool,
    pub reuse_front_preview: bool,
    pub config: crate::match_config::MatchConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    SinglePlayer,
    Internet,
    Network,
    Movies,
    Campaign,
    Skirmish,
    MainMenu,
    Start,
    ChooseMap,
    UseMap,
    GenerateMap,
    Folder,
    Keyboard,
    Tooltips,
    Slider(options::Slider),
    NewKey,
    AssignKey,
    ResetKeys,
    Controls,
    Load,
    Save,
    Delete,
    Abort,
    Resume,
    Back,
    Quit,
    Restart,
    Continue,
    Mute,
    ZoomOut,
    ZoomIn,
    EdgeScroll,
    NextTrack,
    Accept,
    Decline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    SaveSettings,
    Resume,
    OpenSaveList(Page),
    RequestSave,
    RequestLoad,
    RequestDelete,
    Restart,
    Quit,
    Mute,
    Zoom(i16),
    EdgeScroll,
    NextTrack,
    Commit(Intent),
    CancelLoad,
    MainMenu,
    PrepareSkirmish,
    StartMatch,
    ChooseFolder,
    OpenMapChooser,
    UseMap,
    CancelMap,
}

const SAVED_LIST_TOP: i32 = 150;
const SAVED_ROW_HEIGHT: i32 = 24;
const SAVED_LIST_ROWS: usize = 10;

#[derive(Debug, Clone)]
pub struct Slot {
    pub name: String,
    pub path: PathBuf,
}

impl Slot {
    pub(crate) fn list_label(&self, face: Typeface<'_>, width: i32) -> String {
        const CHAR_LIMIT: usize = 48;
        const MARKER: &str = "..";

        // The stored name is the bounded editor value. Fit the listed filename.
        let name = self
            .path
            .file_stem()
            .map_or(Cow::Borrowed(self.name.as_str()), OsStr::to_string_lossy);
        if name.chars().nth(CHAR_LIMIT).is_none() && face.width(&name) <= width {
            return name.into_owned();
        }
        if face.width(MARKER) > width {
            return String::new();
        }

        let available = width - 2 * face.advance('.');
        let suffix = name
            .char_indices()
            .rev()
            .take(CHAR_LIMIT - MARKER.len())
            .map(|(start, _)| &name[start..])
            .take_while(|suffix| face.width(suffix) <= available)
            .last()
            .unwrap_or_default();
        format!("{MARKER}{suffix}")
    }
}

#[derive(Debug, Clone)]
pub struct ShellTransition {
    start: u64,
    from: [Option<Button>; 9],
    to: [Option<Button>; 9],
}

impl ShellTransition {
    pub fn new(start: u64, from: [Option<Button>; 9], to: [Option<Button>; 9]) -> Self {
        Self { start, from, to }
    }

    pub fn frame(&self, row: usize, now: u64) -> Option<usize> {
        let old = self.from[row];
        let new = self.to[row];
        if old == new {
            return None;
        }
        let elapsed = usize::try_from(now.saturating_sub(self.start)).ok()?;
        // Tray frames 5..10 withdraw the switch. Cover frames 16..11 close the bay.
        const OUT: [usize; 6] = [5, 6, 7, 8, 9, 10];
        const IN: [usize; 6] = [10, 9, 8, 7, 6, 5];
        const OPEN: [usize; 6] = [11, 12, 13, 14, 15, 16];
        const CLOSE: [usize; 6] = [16, 15, 14, 13, 12, 11];
        let first = if old.is_some() { OUT } else { OPEN };
        let second = if new.is_some() { IN } else { CLOSE };
        if elapsed < first.len() {
            first.get(elapsed).copied()
        } else {
            second.get(elapsed - first.len()).copied()
        }
    }
}

#[derive(Debug, Clone)]
pub struct State {
    pub front: bool,
    pub page: Page,
    pub name: String,
    pub name_selected: bool,
    /// Exact listed Save target, retained only while its label has not been edited.
    pub save_slot_path: Option<PathBuf>,
    /// Delete keeps its caller through confirmation and the result dialog.
    pub delete_from_load: bool,
    pub slots: Vec<Slot>,
    pub selected: Option<usize>,
    pub focus: usize,
    pub keyboard_focus: bool,
    pub scroll: usize,
    pub message_scroll: usize,
    /// Transient fractional rows from native menu wheel input.
    pub wheel_remainder: f64,
    pub pressed: Option<Button>,
    /// Front-shell presentation clock only; never included in match saves.
    pub transition: Option<ShellTransition>,
    pub activation: Option<(Button, u64)>,
    pub settings: options::Settings,
    pub slider_drag: Option<(options::Slider, i32)>,
    pub awaiting_key: bool,
    pub proposed_key: Option<options::AttackKey>,
    pub reserved_key: bool,
    pub muted: bool,
    pub zoom: u16,
    pub edge_scroll: bool,
    pub music_track: Option<String>,
    pub map_name: String,
    pub maps: maps::MapList,
    pub setup: setup::Setup,
    pub heading_refreshed: bool,
    pub loading: LoadStatus,
    pub score: crate::frontend::score::Screen,
}

impl Default for State {
    fn default() -> Self {
        Self {
            front: false,
            page: Page::Closed,
            name: String::new(),
            name_selected: false,
            save_slot_path: None,
            delete_from_load: false,
            slots: Vec::new(),
            selected: None,
            focus: 0,
            keyboard_focus: false,
            scroll: 0,
            message_scroll: 0,
            wheel_remainder: 0.0,
            pressed: None,
            transition: None,
            activation: None,
            settings: Default::default(),
            slider_drag: None,
            awaiting_key: false,
            proposed_key: None,
            reserved_key: false,
            muted: false,
            zoom: 100,
            edge_scroll: false,
            music_track: None,
            map_name: "EB1.MMX".into(),
            maps: Default::default(),
            setup: Default::default(),
            heading_refreshed: false,
            loading: LoadStatus::default(),
            score: Default::default(),
        }
    }
}

impl State {
    pub fn visible(&self) -> bool {
        self.page != Page::Closed
    }
    pub fn set(&mut self, page: Page) {
        let keep_save_slot = match (&self.page, &page) {
            (Page::Save, Page::Confirm(Intent::Save(path)))
            | (Page::Confirm(Intent::Save(path)), Page::Save) => {
                self.save_slot_path.as_ref() == Some(path)
            }
            _ => false,
        };
        if !keep_save_slot && self.save_slot_path.take().is_some() {
            self.selected = None;
            self.name.clear();
        }
        self.name_selected = false;
        self.heading_refreshed = self.page == Page::ChooseMap && page == Page::Skirmish;
        self.transition = None;
        self.page = page;
        self.slider_drag = None;
        self.awaiting_key = false;
        self.proposed_key = None;
        self.reserved_key = false;
        self.message_scroll = 0;
        self.wheel_remainder = 0.0;
        self.focus = 0;
        self.keyboard_focus = false;
        match self.page {
            Page::SinglePlayer => self.focus = 1,
            Page::Score => self.focus = 2,
            _ => {}
        }
        self.pressed = None;
        self.activation = None;
        self.setup.focus = None;
        self.setup.drag = None;
        self.setup.popup = None;
        self.setup.name_selected = false;
    }
    pub fn shell_rows(&self) -> [Option<Button>; 9] {
        let mut rows = [None; 9];
        let layout = Layout::for_state(self, 800, 600);
        if self.front && layout.front && !layout.battle_loading {
            for (i, (button, _)) in self.buttons().into_iter().enumerate() {
                let (x, y, _, _) = layout.button(i, button);
                if x == 644 && (199..=535).contains(&y) {
                    rows[((y - 199) / 42) as usize] = Some(button);
                }
            }
        }
        rows
    }

    pub fn refresh_heading(&mut self) {
        if self.front && matches!(self.page, Page::Skirmish | Page::ChooseMap) {
            self.heading_refreshed = true;
        }
    }
    pub fn message(&mut self, text: String, back: Page) {
        self.set(Page::Message {
            text,
            back: Box::new(back),
        });
    }
    pub fn buttons(&self) -> Vec<(Button, bool)> {
        use Button::*;
        match &self.page {
            Page::Closed => Vec::new(),
            Page::Main => vec![
                (SinglePlayer, true),
                (Internet, false),
                (Network, false),
                (Movies, false),
                (Controls, true),
                (Quit, true),
            ],
            Page::SinglePlayer => vec![
                (Campaign, false),
                (Load, true),
                (Skirmish, true),
                (MainMenu, true),
            ],
            Page::Skirmish => vec![
                (Start, self.setup.config.validate().is_ok()),
                (ChooseMap, !self.maps.entries.is_empty()),
                (Back, true),
            ],
            Page::ChooseMap => vec![
                (
                    UseMap,
                    self.maps.ready == Some(self.maps.selected)
                        && self.maps.selected < self.maps.entries.len(),
                ),
                (GenerateMap, false),
                (Back, true),
            ],
            Page::Exit => vec![(Accept, true), (Decline, true)],
            Page::Pause => vec![
                (Controls, true),
                (Load, true),
                (Save, true),
                (Delete, true),
                (Abort, true),
                (Resume, true),
            ],
            Page::Save => vec![
                (
                    Save,
                    if self.save_slot_path.is_some() {
                        self.selected_save_path().is_some()
                    } else {
                        save_name(&self.name).is_some()
                    },
                ),
                (Back, true),
            ],
            Page::Load => vec![
                (Load, self.selected.is_some_and(|i| i < self.slots.len())),
                (Delete, true),
                (Back, true),
            ],
            Page::Delete => vec![
                (Delete, self.selected.is_some_and(|i| i < self.slots.len())),
                (Back, true),
            ],
            Page::Options => vec![
                (Keyboard, true),
                (Network, false),
                (Controls, true),
                (Tooltips, true),
                (Slider(options::Slider::Scroll), true),
                (Slider(options::Slider::Music), true),
                (Slider(options::Slider::Sound), true),
                (Slider(options::Slider::Voice), true),
                (Back, true),
            ],
            Page::Keyboard => vec![
                (NewKey, true),
                (AssignKey, self.proposed_key.is_some()),
                (ResetKeys, true),
                (Back, true),
            ],
            Page::Controls => {
                let mut controls = vec![
                    (Mute, true),
                    (ZoomOut, self.zoom > 25),
                    (ZoomIn, self.zoom < 400),
                    (EdgeScroll, true),
                ];
                if self.front {
                    controls.push((Folder, FRONT_FOLDER_PICKER_AVAILABLE));
                } else if self.music_track.is_some() {
                    controls.push((NextTrack, true));
                }
                controls.push((Back, true));
                controls
            }
            Page::Abort => vec![
                (Quit, true),
                (Restart, true),
                (MainMenu, true),
                (Resume, true),
            ],
            Page::Result(_) => vec![(Restart, true), (MainMenu, true), (Quit, true)],
            Page::Score => vec![(Restart, true), (Quit, true), (Continue, true)],
            Page::Confirm(_) => vec![(Accept, true), (Decline, true)],
            Page::Loading => vec![(Back, true)],
            Page::Message { .. } => vec![(Back, true)],
        }
    }
    pub fn navigate(&mut self, delta: i32) {
        self.name_selected = false;
        self.setup.name_selected = false;
        let buttons = self.buttons();
        let had_focus = self.keyboard_focus
            || (self.front
                && match self.page {
                    Page::Skirmish => self.setup.focus.is_some(),
                    // A mouse grab gives the slider arrow-key focus without drawing the cue.
                    Page::Options => {
                        matches!(buttons.get(self.focus), Some((Button::Slider(_), true)))
                    }
                    _ => false,
                });
        self.keyboard_focus = true;
        if self.front && self.page == Page::Skirmish {
            let mut stops: Vec<_> = self
                .setup
                .active_fields()
                .into_iter()
                .map(|field| (Some(field), 0))
                .collect();
            stops.extend(
                buttons
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (_, on))| on.then_some((None, i))),
            );
            let current = (
                self.setup.focus,
                if self.setup.focus.is_some() {
                    0
                } else {
                    self.focus
                },
            );
            let at = stops.iter().position(|s| *s == current).unwrap_or(0);
            let next = if had_focus {
                (at as i64 + i64::from(delta)).rem_euclid(stops.len() as i64) as usize
            } else if delta >= 0 {
                0
            } else {
                stops.len() - 1
            };
            (self.setup.focus, self.focus) = stops[next];
            return;
        }
        if self.page == Page::ChooseMap {
            let mut stops = vec![None];
            stops.extend(
                buttons
                    .iter()
                    .enumerate()
                    .filter_map(|(i, (_, enabled))| enabled.then_some(Some(i))),
            );
            let current = if self.maps.list_focus {
                None
            } else {
                Some(self.focus)
            };
            let at = stops.iter().position(|stop| *stop == current).unwrap_or(0);
            let next = (at as i64 + i64::from(delta)).rem_euclid(stops.len() as i64) as usize;
            self.maps.list_focus = stops[next].is_none();
            if let Some(index) = stops[next] {
                self.focus = index;
            }
            return;
        }
        let n = buttons.len();
        if n == 0 {
            return;
        }
        if self.front
            && matches!(
                self.page,
                Page::Main | Page::SinglePlayer | Page::Options | Page::Keyboard
            )
            && !had_focus
        {
            let first = if delta >= 0 {
                buttons.iter().position(|button| button.1)
            } else {
                buttons.iter().rposition(|button| button.1)
            };
            if let Some(index) = first {
                self.focus = index;
            }
            return;
        }
        for _ in 0..n {
            self.focus = (self.focus as i32 + delta).rem_euclid(n as i32) as usize;
            if buttons[self.focus].1 {
                break;
            }
        }
    }
    /// Native bounded press sequence; exact original cadence remains uncalibrated.
    pub fn button_phase(&self, button: Button, phase: u64, hovered: bool) -> usize {
        if hovered && self.pressed == Some(button) {
            return 4;
        }
        if let Some((id, at)) = self.activation {
            if id == button {
                match phase.saturating_sub(at) {
                    0 => return 4,
                    1 => return 3,
                    _ => {}
                }
            }
        }
        if hovered {
            3
        } else {
            2
        }
    }

    pub fn press_button(&mut self, button: Option<Button>) {
        self.pressed = button;
        self.activation = None;
    }

    /// Enabled activation is shared by mouse/keyboard native dispatch.
    pub fn activate_feedback(&mut self, button: Button, phase: u64) -> Option<Effect> {
        if matches!(button, Button::Slider(_))
            || !self
                .buttons()
                .iter()
                .any(|&(id, enabled)| id == button && enabled)
        {
            return None;
        }
        let page = std::mem::discriminant(&self.page);
        let effect = self.activate(button);
        self.activation = (page == std::mem::discriminant(&self.page)
            && self
                .buttons()
                .iter()
                .any(|&(id, enabled)| id == button && enabled))
        .then_some((button, phase));
        Some(effect)
    }

    pub fn activate(&mut self, button: Button) -> Effect {
        if !self
            .buttons()
            .iter()
            .any(|&(id, enabled)| id == button && enabled)
        {
            return Effect::None;
        }
        use Button::*;
        let effect = match (&self.page, button) {
            (Page::Main, SinglePlayer) => {
                self.set(Page::SinglePlayer);
                Effect::None
            }
            (Page::Main, Controls) => {
                self.set(Page::Options);
                Effect::None
            }
            (Page::Options, Controls) => {
                self.set(Page::Controls);
                Effect::None
            }
            (Page::Options, Keyboard) => {
                self.set(Page::Keyboard);
                Effect::None
            }
            (Page::Options, Tooltips) => {
                self.settings.tooltips = !self.settings.tooltips;
                Effect::SaveSettings
            }
            (Page::Keyboard, NewKey) => {
                // A mouse-opened capture owns the next keyboard activation too.
                self.focus = 0;
                self.awaiting_key = true;
                self.proposed_key = None;
                self.reserved_key = false;
                Effect::None
            }
            (Page::Keyboard, AssignKey) => {
                if let Some(key) = self.proposed_key.take() {
                    self.settings.attack_key = key;
                    // Assign is now disabled. Return focus to New Key.
                    self.focus = 0;
                }
                Effect::SaveSettings
            }
            (Page::Keyboard, ResetKeys) => {
                let focus = self.keyboard_focus.then_some(self.focus);
                self.settings.attack_key = Default::default();
                self.set(Page::Keyboard);
                if let Some(focus) = focus {
                    self.focus = focus;
                    self.keyboard_focus = true;
                }
                Effect::SaveSettings
            }
            (Page::Keyboard | Page::Controls, Back) if self.front => {
                self.set(Page::Options);
                Effect::None
            }
            (Page::Main, Quit) => {
                self.set(Page::Exit);
                Effect::None
            }
            (Page::Exit, Accept) => Effect::Quit,
            (Page::Exit, Decline) => {
                self.set(Page::Main);
                Effect::None
            }
            (Page::SinglePlayer, Skirmish) => Effect::PrepareSkirmish,
            (Page::SinglePlayer, MainMenu) => {
                self.set(Page::Main);
                Effect::None
            }
            (Page::Skirmish, Start) => Effect::StartMatch,
            (Page::Skirmish, ChooseMap) => Effect::OpenMapChooser,
            (Page::ChooseMap, UseMap) => Effect::UseMap,
            (Page::ChooseMap, Back) => Effect::CancelMap,
            (Page::Skirmish, Back) => {
                self.set(Page::SinglePlayer);
                Effect::None
            }
            (Page::Controls, Folder) => Effect::ChooseFolder,
            (Page::Abort | Page::Result(_), MainMenu) | (Page::Score, Continue) => Effect::MainMenu,
            (Page::Pause, Controls) => {
                self.set(Page::Controls);
                Effect::None
            }
            (Page::SinglePlayer | Page::Pause, Load) => Effect::OpenSaveList(Page::Load),
            (Page::Pause, Save) => Effect::OpenSaveList(Page::Save),
            (Page::Pause | Page::Load, Delete) => {
                self.delete_from_load = self.page == Page::Load;
                Effect::OpenSaveList(Page::Delete)
            }
            (Page::Pause, Abort) => {
                self.set(Page::Abort);
                Effect::None
            }
            (Page::Save, Save) => Effect::RequestSave,
            (Page::Load, Load) => Effect::RequestLoad,
            (Page::Delete, Delete) => Effect::RequestDelete,
            (Page::Controls, Mute) => Effect::Mute,
            (Page::Controls, ZoomOut) => Effect::Zoom(-25),
            (Page::Controls, ZoomIn) => Effect::Zoom(25),
            (Page::Controls, EdgeScroll) => Effect::EdgeScroll,
            (Page::Controls, NextTrack) => Effect::NextTrack,
            (Page::Abort | Page::Result(_) | Page::Score, Quit) => Effect::Quit,
            (Page::Abort | Page::Result(_) | Page::Score, Restart) => Effect::Restart,
            (Page::Pause | Page::Abort, Resume) => {
                self.set(Page::Closed);
                Effect::Resume
            }
            (Page::Confirm(intent), Accept) => Effect::Commit(intent.clone()),
            (Page::Confirm(intent), Decline) => {
                let (page, effect) = match intent {
                    Intent::Save(_) => (Page::Save, Effect::None),
                    Intent::Load(_) => (Page::Load, Effect::None),
                    Intent::QuickLoad(_) => (Page::Closed, Effect::Resume),
                    Intent::Delete(_) => (Page::Delete, Effect::None),
                };
                self.set(page);
                effect
            }
            (Page::Message { back, .. }, Back) => {
                let back = *back.clone();
                self.set(back);
                Effect::None
            }
            (Page::Loading, Back) => Effect::CancelLoad,
            (Page::Delete, Back) if self.front || self.delete_from_load => {
                Effect::OpenSaveList(Page::Load)
            }
            (_, Back) => {
                self.set(if self.front {
                    if self.page == Page::Load {
                        Page::SinglePlayer
                    } else {
                        Page::Main
                    }
                } else {
                    Page::Pause
                });
                Effect::None
            }
            _ => Effect::None,
        };
        self.pressed = None;
        effect
    }
    pub fn escape(&mut self) -> Effect {
        match self.page {
            Page::Keyboard if self.awaiting_key => {
                self.awaiting_key = false;
                Effect::None
            }
            Page::Closed | Page::Result(_) | Page::Score => Effect::None,
            Page::Main => self.activate(Button::Quit),
            Page::Exit => self.activate(Button::Decline),
            Page::SinglePlayer => self.activate(Button::MainMenu),
            Page::Pause | Page::Abort => self.activate(Button::Resume),
            Page::Confirm(_) => self.activate(Button::Decline),
            _ => self.activate(Button::Back),
        }
    }
    pub fn text(&mut self, text: &str) {
        if self.page != Page::Save {
            return;
        }
        for ch in text
            .chars()
            .filter(|ch| !ch.is_control() && !matches!(ch, '/' | '\\' | ':'))
        {
            if self.name_selected {
                self.name.clear();
                self.name_selected = false;
            }
            if self.name.chars().count() >= 48 {
                break;
            }
            self.name.push(ch);
            self.save_slot_path = None;
            self.selected = None;
        }
    }
    /// An unchanged label identifies its listed path, never a reconstructed name.
    pub fn selected_save_path(&self) -> Option<&std::path::Path> {
        let path = self.save_slot_path.as_deref()?;
        self.selected
            .and_then(|index| self.slots.get(index))
            .filter(|slot| slot.path == path && slot.name == self.name)
            .map(|slot| slot.path.as_path())
    }
    pub fn select_slot(&mut self, index: usize) {
        if let Some(slot) = self.slots.get(index) {
            self.selected = Some(index);
            self.focus = 0;
            if self.page == Page::Save {
                self.name_selected = false;
                self.name = slot.name.clone();
                self.save_slot_path = Some(slot.path.clone());
            }
        }
    }
    pub fn backspace_name(&mut self) {
        if self.page == Page::Save {
            let changed = if self.name_selected {
                let changed = !self.name.is_empty();
                self.name.clear();
                changed
            } else {
                self.name.pop().is_some()
            };
            if changed {
                self.save_slot_path = None;
                self.selected = None;
            }
            self.name_selected = false;
        }
    }
    pub fn navigate_slot(&mut self, delta: i32) {
        if self.slots.is_empty() {
            return;
        }
        let index = self
            .selected
            .map_or(self.scroll, |i| i.saturating_add_signed(delta as isize))
            .min(self.slots.len() - 1);
        self.select_slot(index);
        if index < self.scroll {
            self.scroll = index;
        }
        if index >= self.scroll + SAVED_LIST_ROWS {
            self.scroll = index + 1 - SAVED_LIST_ROWS;
        }
    }
    pub fn last_saved_list_top(&self) -> usize {
        self.slots.len().saturating_sub(SAVED_LIST_ROWS)
    }
    pub fn scroll_by(&mut self, delta: i32) {
        if self.page == Page::ChooseMap {
            self.maps.scroll(delta);
            return;
        }
        self.scroll =
            (self.scroll as i32 + delta).clamp(0, self.last_saved_list_top() as i32) as usize;
    }
}

/// A single filename component, never a path. Keep the generated save beside
/// the app's selected save path; atomic replacement remains in snapshot.rs.
pub fn save_name(name: &str) -> Option<String> {
    if name.chars().any(char::is_control) {
        return None;
    }
    let name = name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.chars().count() > 48
        || name
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '/' | '\\' | ':'))
    {
        return None;
    }
    Some(format!("{name}.oyrsave"))
}

/// Stable bounded listing. Symlinks and unrelated files are not menu slots.
pub fn slots(dir: &std::path::Path) -> Result<Vec<Slot>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut slots = Vec::new();
    for entry in entries.take(4096) {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().is_ok_and(|t| t.is_file())
            || entry.path().extension().is_none_or(|e| e != "oyrsave")
        {
            continue;
        }
        let name = entry
            .path()
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(48)
            .collect();
        slots.push(Slot {
            name,
            path: entry.path(),
        });
    }
    slots.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(slots)
}

#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub origin: (f64, f64),
    pub front: bool,
    battle_loading: bool,
    score: bool,
}
impl Layout {
    pub fn new(width: u32, height: u32) -> Self {
        let (w, h) = if width >= 1024 && height >= 768 {
            (1024, 768)
        } else if width >= 800 && height >= 600 {
            (800, 600)
        } else {
            (640, 480)
        };
        let scale = (f64::from(width) / f64::from(w))
            .min(f64::from(height) / f64::from(h))
            .min(1.0);
        Self {
            front: false,
            battle_loading: false,
            score: false,
            width: w,
            height: h,
            scale,
            origin: (
                (f64::from(width) - f64::from(w) * scale) / 2.0,
                (f64::from(height) - f64::from(h) * scale) / 2.0,
            ),
        }
    }
    pub fn for_state(state: &State, width: u32, height: u32) -> Self {
        let battle_loading = state.page == Page::Loading && state.loading.battle;
        let score = state.page == Page::Score;
        if !state.front && !battle_loading && !score {
            return Self::new(width, height);
        }
        let scale = (f64::from(width) / 800.0)
            .min(f64::from(height) / 600.0)
            .min(1.0);
        Self {
            width: 800,
            height: 600,
            scale,
            origin: (
                (f64::from(width) - 800.0 * scale) / 2.0,
                (f64::from(height) - 600.0 * scale) / 2.0,
            ),
            front: true,
            battle_loading,
            score,
        }
    }
    pub fn local(self, pos: (f64, f64)) -> Option<(i32, i32)> {
        let (x, y) = self.drag_local(pos)?;
        (x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height).then_some((x, y))
    }

    /// Project an active framebuffer position for a control that owns the drag.
    pub fn drag_local(self, pos: (f64, f64)) -> Option<(i32, i32)> {
        if self.scale <= 0.0 {
            return None;
        }
        let x = (pos.0 - self.origin.0) / self.scale;
        let y = (pos.1 - self.origin.1) / self.scale;
        (x.is_finite() && y.is_finite()).then_some((x.floor() as i32, y.floor() as i32))
    }
    pub fn button(self, index: usize, button: Button) -> (i32, i32, i32, i32) {
        if self.battle_loading {
            return (16, 568, 160, 25);
        }
        if self.front {
            match button {
                Button::Slider(field) => return field.rect(),
                Button::Tooltips => return (140, 306, 196, 18),
                Button::NewKey => return (96, 398, 187, 24),
                Button::AssignKey => return (336, 398, 126, 25),
                Button::ResetKeys => return (336, 452, 126, 25),
                _ => {}
            }
            let bottom = match button {
                Button::Quit => !self.score,
                Button::MainMenu | Button::Back | Button::Continue => true,
                _ => false,
            };
            let y = if bottom {
                535
            } else if matches!(button, Button::Start | Button::GenerateMap) {
                241
            } else if button == Button::ChooseMap {
                283
            } else {
                199 + index as i32 * 42
            };
            return (644, y, 156, 42);
        }
        let y = if matches!(button, Button::Resume | Button::Back) {
            self.height as i32 - 65
        } else {
            228 + index as i32 * 25
        };
        (self.width as i32 - 168 + 23, y, 125, 25)
    }
    pub fn hit(self, state: &State, pos: (f64, f64)) -> Option<Button> {
        let p = self.local(pos)?;
        state
            .buttons()
            .iter()
            .enumerate()
            .find_map(|(i, &(id, enabled))| {
                let (x, y, w, h) = self.button(i, id);
                (enabled && p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h).then_some(id)
            })
    }
    pub fn slot(self, state: &State, pos: (f64, f64)) -> Option<usize> {
        if !matches!(state.page, Page::Save | Page::Load | Page::Delete) {
            return None;
        }
        let (x, y) = self.local(pos)?;
        let bottom = SAVED_LIST_TOP + SAVED_LIST_ROWS as i32 * SAVED_ROW_HEIGHT;
        if x < 40 || x >= self.width as i32 - 208 || !(SAVED_LIST_TOP..bottom).contains(&y) {
            return None;
        }
        let index = state.scroll + ((y - SAVED_LIST_TOP) / SAVED_ROW_HEIGHT) as usize;
        (index < state.slots.len()).then_some(index)
    }
}

#[cfg(test)]
mod tests;
