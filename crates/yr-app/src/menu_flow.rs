use super::*;
use yr_app::menu::{Effect, Intent, Layout, Page};
mod loading;
use crate::keyboard_input::OPTIONS_ADJUSTMENT_KEYS;
use crate::preferences_storage;
pub(super) use loading::LoadKind;

pub(super) const LIST_NAVIGATION_KEYS: &[KeyCode] = &[
    KeyCode::ArrowDown,
    KeyCode::ArrowUp,
    KeyCode::PageDown,
    KeyCode::PageUp,
    KeyCode::Home,
    KeyCode::End,
];

pub(super) enum LoadProgress {
    Status(yr_app::menu::LoadStatus),
    Preview(Box<yr_app::frontend::Preview>),
}

pub(super) enum Prepared {
    Match {
        session: Box<Session>,
        map: yr_render::RenderedMap,
        map_name: String,
        save_path: Option<PathBuf>,
        boundary_masks: Option<yr_render::BoundaryMasks>,
        sprites: Option<Box<std::cell::RefCell<yr_render::sprites::SpriteBank>>>,
        audio: Result<Option<Box<yr_app::audio::PreparedMatchAudio>>, String>,
    },
    Preview(yr_app::frontend::Preview),
}
pub(super) struct LoadJob {
    pub(super) receiver: std::sync::mpsc::Receiver<Result<Prepared, String>>,
    pub(super) cancelled: bool,
    pub(super) back: Page,
    progress: std::sync::mpsc::Receiver<LoadProgress>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    next: Option<loading::LoadRequest>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    #[serde(default)]
    settings: yr_app::menu::options::Settings,
    muted: bool,
    zoom: u16,
    #[serde(default)]
    edge_scroll: bool,
}

impl App {
    fn save_directory(&self) -> &std::path::Path {
        self.save_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."))
    }
    pub(super) fn escape_command_or_pause(&mut self) {
        self.order_feedback.clear();
        self.cancel_pointer_action();
        self.suppress_held_keys();
        self.shift = false;
        self.control = false;
        if self.service_mode != ServiceMode::None {
            self.service_mode = ServiceMode::None;
        } else if self.aiming_power.is_some() {
            self.aiming_power = None;
        } else if self.placing.take().is_some() {
        } else if self.attack_move {
            self.attack_move = false;
        } else {
            self.open_menu(Page::Pause);
        }
        self.view.dirty = true;
    }
    pub(super) fn reset_menu_clock(&mut self) {
        if let Some(session) = &mut self.session {
            session.animations.restart_interval();
        }
        self.accum = Duration::ZERO;
        self.order_elapsed = Duration::ZERO;
        self.last_tick = Instant::now();
        self.view.dirty = true;
    }
    fn clear_menu_input(&mut self) {
        self.groups.interrupt();
        self.interrupt_type_press();
        self.order_feedback.clear();
        self.cancel_pointer_action();
        self.suppress_held_keys();
        self.shift = false;
        self.control = false;
        self.end_click_modes();
    }
    pub(super) fn open_menu(&mut self, page: Page) {
        self.object_hits = Default::default();
        self.clear_menu_input();
        if page != Page::Loading {
            if let Some(job) = &mut self.load_job {
                job.cancel();
            }
        }
        self.menu.zoom = (self.view.zoom * 100.0).round().clamp(25.0, 400.0) as u16;
        let save_list = matches!(page, Page::Save | Page::Load | Page::Delete);
        if save_list || matches!(page, Page::Main | Page::Pause) {
            if let Err(error) = self.prepare_save_menu(save_list) {
                self.menu.message(
                    error,
                    if self.menu.front {
                        Page::SinglePlayer
                    } else {
                        Page::Pause
                    },
                );
                self.reset_menu_clock();
                return;
            }
        }
        self.menu.set(page);
        self.reset_menu_clock();
    }
    fn prepare_save_menu(&mut self, read_catalog: bool) -> Result<(), String> {
        if self.menu.save_slot_path.take().is_some() {
            self.menu.name.clear();
        }
        self.menu.slots.clear();
        self.menu.selected = None;
        self.menu.scroll = 0;
        if read_catalog {
            self.menu.slots = yr_app::menu::slots(self.save_directory())?;
        }
        if self.menu.name.is_empty() {
            self.menu.name = format!(
                "Match {}",
                self.session.as_ref().map_or(0, |s| s.sim.tick())
            );
        }
        Ok(())
    }

    fn redraw_elapsed(&self, sample: Instant) -> Duration {
        sample
            .saturating_duration_since(self.last_tick)
            .min(Duration::from_millis(250))
    }

    /// Finish the missed steps before routing an order. Reserve the current
    /// display period for the redraw, including when the gap was capped.
    pub(super) fn catch_up_before_order(&mut self, now: Instant) -> bool {
        if self.menu.visible() || self.session.is_none() {
            return true;
        }
        let Some((sample, period)) = self.due_frame(now) else {
            return true;
        };
        let elapsed = self.redraw_elapsed(sample).saturating_sub(period);
        if sample > self.next_frame && elapsed > self.order_elapsed {
            let delta = elapsed - self.order_elapsed;
            self.order_elapsed = elapsed;
            self.advance_match_time(delta);
        }
        // A result screen opened during catch-up must not receive the event.
        !self.menu.visible()
    }

    pub(super) fn advance_clock(&mut self, now: Instant) -> bool {
        let elapsed = self.redraw_elapsed(now).saturating_sub(self.order_elapsed);
        self.order_elapsed = Duration::ZERO;
        self.last_tick = now;
        self.advance_match_time(elapsed)
    }

    fn advance_match_time(&mut self, elapsed: Duration) -> bool {
        const ONE_TICK: Duration = Duration::from_secs(1);
        let Some(session) = self.session.as_ref().filter(|_| !self.menu.visible()) else {
            self.accum = Duration::ZERO;
            return false;
        };
        self.accum += elapsed * session.match_config.speed.ticks_per_second();
        let mut stepped = false;
        while let Some(session) = &self.session {
            if session.outcome != Outcome::Ongoing {
                self.open_result();
                break;
            }
            if self.accum < ONE_TICK {
                break;
            }
            if !stepped && !self.order_elapsed.is_zero() {
                self.object_hits.get_mut().remember_anchors(session);
            }
            self.accum -= ONE_TICK;
            self.tick_session();
            stepped = true;
        }
        stepped
    }
    /// The match is over. The shell art left with the menu, so read it again.
    fn open_result(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let Some(screen) = yr_app::frontend::score::Screen::of(session) else {
            self.open_menu(Page::Result(session.outcome == Outcome::Won));
            return;
        };
        let side = session.match_config.players[0].country.side();
        let tick = session.sim.tick();
        match yr_assets::AssetFs::open(std::path::Path::new(&self.gamedir)) {
            Ok(assets) => {
                self.front_art = yr_app::frontend::Art::load_with_score(&assets, side);
            }
            Err(error) => eprintln!("OpenYR: score screen art unavailable ({error})"),
        }
        if let Some(audio) = &mut self.audio {
            audio.score_theme(tick);
        }
        self.menu.score = screen;
        self.open_menu(Page::Score);
    }

    fn activate_menu_button(&mut self, button: yr_app::menu::Button) {
        let previous = self
            .menu
            .front
            .then(|| (self.menu.page.clone(), self.menu.shell_rows()));
        let Some(effect) = self.menu.activate_feedback(button, self.front_phase) else {
            return;
        };
        if !self.menu.muted {
            if let Some(audio) = &mut self.audio {
                audio.menu_click(self.front_phase);
            }
        }
        self.apply_menu_effect(effect);
        self.animate_shell_change(previous);
    }

    fn animate_shell_change(
        &mut self,
        previous: Option<(Page, [Option<yr_app::menu::Button>; 9])>,
    ) {
        if let Some((page, rows)) = previous {
            if self.menu.front && self.menu.page != page {
                self.menu.transition = Some(yr_app::menu::ShellTransition::new(
                    self.front_phase,
                    rows,
                    self.menu.shell_rows(),
                ));
            }
        }
    }

    fn escape_menu(&mut self) {
        let previous = self
            .menu
            .front
            .then(|| (self.menu.page.clone(), self.menu.shell_rows()));
        let effect = self.menu.escape();
        self.apply_menu_effect(effect);
        self.animate_shell_change(previous);
    }

    fn set_option_slider(&mut self, slider: yr_app::menu::options::Slider, value: u8) {
        let old = self.menu.settings.value_mut(slider);
        if *old != value {
            *old = value;
            self.apply_menu_effect(Effect::SaveSettings);
            self.view.dirty = true;
        }
    }

    pub(super) fn drag_option_slider(&mut self, x: i32) {
        if let Some((slider, grab)) = self.menu.slider_drag {
            self.set_option_slider(slider, slider.value_at(x.saturating_sub(grab)));
        }
    }

    pub(super) fn menu_mouse(&mut self, state: ElementState, button: MouseButton) {
        if !matches!(button, MouseButton::Left | MouseButton::Right) {
            return;
        }
        if state == ElementState::Pressed {
            self.menu.wheel_remainder = 0.0;
        }
        let size = self.camera_size();
        let layout = Layout::for_state(&self.menu, size.0, size.1);
        if self.menu.front && self.menu.page == Page::Skirmish && self.menu.setup.popup.is_some() {
            match (state, button) {
                (ElementState::Pressed, MouseButton::Left) => {
                    self.menu.setup.popup_hit(layout.local(self.cursor));
                }
                (ElementState::Pressed, MouseButton::Right) => self.menu.setup.popup = None,
                _ => return,
            }
            self.menu.pressed = None;
            self.reset_menu_clock();
            return;
        }
        if button == MouseButton::Left {
            match state {
                ElementState::Pressed => {
                    self.menu.awaiting_key = false;
                    self.menu.slider_drag = None;
                    self.menu.name_selected = false;
                    self.menu.keyboard_focus = false;
                    self.menu.press_button(layout.hit(&self.menu, self.cursor));
                    if self.menu.pressed.is_some() {
                        match self.menu.page {
                            Page::ChooseMap | Page::Load | Page::Delete => {
                                self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
                            }
                            Page::Loading | Page::Confirm(_) | Page::Message { .. } => {
                                self.suppress_held_keys();
                            }
                            _ => {}
                        }
                    }
                    if self.menu.page == Page::Options {
                        if let Some(index) = self
                            .menu
                            .buttons()
                            .iter()
                            .position(|&(button, _)| Some(button) == self.menu.pressed)
                        {
                            self.menu.focus = index;
                        }
                    }
                    if let Some(yr_app::menu::Button::Slider(slider)) = self.menu.pressed {
                        if let Some((x, _)) = layout.local(self.cursor) {
                            let thumb = slider.thumb(*self.menu.settings.value_mut(slider));
                            let offset = x - thumb;
                            let grab = if (0..12).contains(&offset) { offset } else { 6 };
                            self.menu.pressed = None;
                            self.menu.slider_drag = Some((slider, grab));
                            self.drag_option_slider(x);
                        }
                    }
                    if self.menu.front && self.menu.page == Page::Skirmish {
                        self.menu.setup.focus = None;
                        if let Some((x, y)) = layout.local(self.cursor) {
                            if let Some(field) = self.menu.setup.hit((x, y)) {
                                self.menu.setup.focus = Some(field);
                                self.menu.setup.press(field, x);
                                self.menu.pressed = None;
                            }
                        }
                    }
                    if self.menu.page == Page::ChooseMap {
                        if let Some(point) = layout.local(self.cursor) {
                            if let Some(index) = self.menu.maps.row_at(point) {
                                if self.menu.maps.select(index) {
                                    self.menu.refresh_heading();
                                }
                                self.menu.maps.list_focus = true;
                                self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
                            } else if (515..535).contains(&point.0) && (127..472).contains(&point.1)
                            {
                                self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
                                let (thumb_y, height) = self.menu.maps.thumb();
                                if point.1 < 150 {
                                    self.menu.maps.scroll(-1);
                                } else if point.1 >= 449 {
                                    self.menu.maps.scroll(1);
                                } else if point.1 < thumb_y {
                                    self.menu.maps.scroll(-18);
                                } else if point.1 >= thumb_y + height {
                                    self.menu.maps.scroll(18);
                                } else {
                                    self.menu.maps.drag = Some((point.1, self.menu.maps.top));
                                }
                            }
                        }
                        self.poll_map_chooser();
                    }
                    if self.menu.page == Page::Score {
                        let point = layout.local(self.cursor);
                        if let Some(row) = point.and_then(|p| self.menu.score.row_at(p)) {
                            self.menu.score.selected = row;
                        }
                    }
                    if let Some(index) = layout.slot(&self.menu, self.cursor) {
                        self.menu.select_slot(index);
                        if matches!(self.menu.page, Page::Load | Page::Delete) {
                            self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
                        }
                    }
                }
                ElementState::Released => {
                    self.menu.slider_drag = None;
                    self.menu.maps.drag = None;
                    self.menu.setup.drag = None;
                    let hit = layout.hit(&self.menu, self.cursor);
                    if let Some(button) = self.menu.pressed.take().filter(|b| Some(*b) == hit) {
                        self.activate_menu_button(button);
                    }
                }
            }
        } else if button == MouseButton::Right && state == ElementState::Pressed {
            self.escape_menu();
        }
        self.reset_menu_clock();
    }
    pub(super) fn menu_key_code(&mut self, code: KeyCode, text: Option<&str>, repeat: bool) {
        use yr_app::menu::Button;

        let enter = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter);
        if enter && repeat {
            return;
        }
        let message = matches!(self.menu.page, Page::Message { .. });
        let dialog_scroll = if message || matches!(self.menu.page, Page::Confirm(_)) {
            match code {
                KeyCode::ArrowDown if message => Some(1),
                KeyCode::ArrowUp if message => Some(-1),
                KeyCode::PageDown => Some(10),
                KeyCode::PageUp => Some(-10),
                KeyCode::Home => Some(i32::MIN),
                KeyCode::End => Some(i32::MAX),
                _ => None,
            }
        } else {
            None
        };
        let held_dismissal = matches!(
            (&self.menu.page, self.menu.pressed),
            (Page::Loading | Page::Message { .. }, Some(Button::Back))
                | (Page::Confirm(_), Some(Button::Decline))
        );
        // Unassigned keys leave a held dismissal active.
        if held_dismissal
            && !enter
            && !matches!(code, KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown)
            && (code != KeyCode::Escape || repeat)
            && dialog_scroll.is_none()
        {
            self.suppressed_keys.insert(code);
            return;
        }
        let shortcut = self.control || self.super_key;
        let options_slider = if self.menu.page == Page::Options {
            match self.menu.buttons().get(self.menu.focus) {
                Some((yr_app::menu::Button::Slider(field), _)) => Some(*field),
                _ => None,
            }
        } else {
            None
        };
        if options_slider.is_some()
            && (shortcut || self.alt_key)
            && OPTIONS_ADJUSTMENT_KEYS.contains(&code)
        {
            self.suppressed_keys.insert(code);
            return;
        }
        let inert_drag_key = (enter || code == KeyCode::Space)
            && match self.menu.page {
                Page::Options => self.menu.slider_drag.is_some(),
                Page::Skirmish if self.menu.front => self.menu.setup.drag.is_some(),
                _ => false,
            };
        if inert_drag_key {
            self.reset_menu_clock();
            return;
        }
        self.menu.wheel_remainder = 0.0;
        self.menu.pressed = None;
        self.menu.setup.drag = None;
        self.menu.maps.drag = None;
        self.menu.slider_drag = None;
        if self.menu.page == Page::Keyboard && self.menu.awaiting_key {
            self.suppressed_keys.insert(code);
            if !repeat && !shortcut && !self.alt_key && !self.shift {
                if code == KeyCode::Escape {
                    self.escape_menu();
                    return;
                }
                self.menu.proposed_key = yr_app::menu::options::AttackKey::from_code(code);
                self.menu.reserved_key = self.menu.proposed_key.is_none();
                self.menu.awaiting_key = false;
                if self.menu.proposed_key.is_some() {
                    self.menu.focus = 1;
                    self.menu.keyboard_focus = true;
                }
            }
            self.reset_menu_clock();
            return;
        }
        if let Some(field) = options_slider {
            let current = *self.menu.settings.value_mut(field);
            let value = match code {
                KeyCode::ArrowLeft => Some(current.saturating_sub(1)),
                KeyCode::ArrowRight => Some(current.saturating_add(1).min(field.max())),
                KeyCode::Home => Some(0),
                KeyCode::End => Some(field.max()),
                _ => None,
            };
            if let Some(value) = value {
                self.menu.keyboard_focus = true;
                self.set_option_slider(field, value);
                return;
            }
        }
        if self.menu.page == Page::Save && shortcut && code == KeyCode::KeyA {
            self.menu.name_selected = true;
            self.suppressed_keys.insert(code);
            self.reset_menu_clock();
            return;
        }
        if let Some(delta) = dialog_scroll {
            self.menu_scroll(delta);
            return;
        }
        if self.menu.front && self.menu.page == Page::Skirmish {
            use yr_app::menu::setup::Field;
            if self.menu.setup.popup.is_some() {
                match code {
                    KeyCode::Escape => self.menu.setup.popup = None,
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !repeat => {
                        self.menu.setup.popup_accept()
                    }
                    KeyCode::ArrowUp | KeyCode::ArrowLeft => self.menu.setup.popup_move(-1),
                    KeyCode::ArrowDown | KeyCode::ArrowRight => self.menu.setup.popup_move(1),
                    KeyCode::Home | KeyCode::End => {
                        self.menu.setup.popup_endpoint(code == KeyCode::End)
                    }
                    KeyCode::Tab => {
                        self.menu.setup.popup = None;
                        self.menu.navigate(if self.shift { -1 } else { 1 });
                    }
                    _ => {}
                }
                self.reset_menu_clock();
                return;
            }
            if let Some(field) = self.menu.setup.focus {
                if matches!(field, Field::Name(_)) {
                    if enter {
                        self.menu.navigate(1);
                        self.reset_menu_clock();
                        return;
                    }
                    if code == KeyCode::KeyA && shortcut {
                        self.menu.setup.name_selected = true;
                        self.suppressed_keys.insert(code);
                        self.reset_menu_clock();
                        return;
                    }
                    if code == KeyCode::Backspace && !shortcut {
                        self.menu.setup.edit_name(None);
                        self.reset_menu_clock();
                        return;
                    }
                    if !shortcut && text.is_some_and(|s| s.chars().any(|c| !c.is_control())) {
                        self.menu.setup.edit_name(text);
                        self.reset_menu_clock();
                        return;
                    }
                }
                if !matches!(field, Field::Name(_))
                    && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
                    && !repeat
                {
                    // Numeric sliders consume activation keys without changing their value.
                    if !field.slider() {
                        self.menu.setup.press(field, field.rect().0);
                    }
                    self.reset_menu_clock();
                    return;
                }
                let delta = match code {
                    KeyCode::ArrowLeft | KeyCode::ArrowDown => Some(-1),
                    KeyCode::ArrowRight | KeyCode::ArrowUp => Some(1),
                    KeyCode::Home => Some(i32::MIN),
                    KeyCode::End => Some(i32::MAX),
                    _ => None,
                };
                if let Some(delta) = delta {
                    self.menu.keyboard_focus = true;
                    self.menu.setup.adjust(field, delta);
                    self.reset_menu_clock();
                    return;
                }
            }
        }
        match code {
            KeyCode::Escape if !repeat => {
                self.escape_menu();
            }
            key if self.menu.page == Page::ChooseMap
                && self.menu.maps.list_focus
                && LIST_NAVIGATION_KEYS.contains(&key) =>
            {
                let delta = match key {
                    KeyCode::ArrowDown => 1,
                    KeyCode::ArrowUp => -1,
                    KeyCode::PageDown => 18,
                    KeyCode::PageUp => -18,
                    KeyCode::Home => -4096,
                    _ => 4096,
                };
                if self.menu.maps.move_selection(delta) {
                    self.menu.refresh_heading();
                }
                self.poll_map_chooser();
            }
            KeyCode::Enter | KeyCode::NumpadEnter
                if self.menu.page == Page::ChooseMap && self.menu.maps.list_focus =>
            {
                if self.menu.maps.error.is_some() {
                    self.menu.maps.select(self.menu.maps.selected);
                    self.poll_map_chooser();
                } else {
                    self.activate_menu_button(yr_app::menu::Button::UseMap);
                }
            }
            key if matches!(self.menu.page, Page::Load | Page::Delete)
                && LIST_NAVIGATION_KEYS.contains(&key) =>
            {
                let delta = match key {
                    KeyCode::ArrowDown => 1,
                    KeyCode::ArrowUp => -1,
                    KeyCode::PageDown => 10,
                    KeyCode::PageUp => -10,
                    KeyCode::Home => i32::MIN,
                    _ => i32::MAX,
                };
                if matches!(key, KeyCode::Home | KeyCode::End) {
                    self.menu.select_slot(0);
                }
                self.menu.navigate_slot(delta);
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight if self.menu.page == Page::Score => {
                let delta = if code == KeyCode::ArrowLeft { -1 } else { 1 };
                self.menu.score.select(delta);
            }
            KeyCode::Tab => self.menu.navigate(if self.shift { -1 } else { 1 }),
            KeyCode::ArrowDown => self.menu.navigate(1),
            KeyCode::ArrowUp => self.menu.navigate(-1),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some((button, _)) = self.menu.buttons().get(self.menu.focus).copied() {
                    self.activate_menu_button(button);
                }
            }
            KeyCode::Backspace if self.menu.page == Page::Save && !shortcut => {
                self.menu.backspace_name();
            }
            _ => {
                if let Some(text) = text.filter(|_| !shortcut) {
                    self.menu.text(text);
                }
            }
        }
        self.reset_menu_clock();
    }
    pub(super) fn menu_scroll(&mut self, delta: i32) {
        let size = self.camera_size();
        if !yr_app::frontend::scroll_confirmation(&self.front_art, &mut self.menu, size, delta)
            && !yr_app::menu::scroll_confirmation(&self.menu_art, &mut self.menu, size, delta)
            && !yr_app::frontend::scroll_message(&self.front_art, &mut self.menu, delta)
            && !yr_app::menu::scroll_message(&self.menu_art, &mut self.menu, size, delta)
        {
            self.menu.scroll_by(delta);
        }
        self.reset_menu_clock();
    }
    pub(super) fn apply_menu_effect(&mut self, effect: Effect) {
        match effect {
            Effect::None => {}
            Effect::SaveSettings => {
                if let Some(audio) = &mut self.audio {
                    audio.set_volumes(self.menu.settings.volume);
                }
                self.write_preferences();
            }
            Effect::MainMenu => self.enter_front(),
            Effect::PrepareSkirmish => self.start_front_preview(),
            Effect::StartMatch => self.start_menu_load(None),
            Effect::ChooseFolder => self.choose_front_directory(),
            Effect::OpenMapChooser => self.open_map_chooser(),
            Effect::UseMap => self.use_chosen_map(),
            Effect::CancelMap => self.cancel_map_chooser(),
            Effect::Resume => {
                self.cancel_pointer_action();
                self.suppress_held_keys();
                self.shift = false;
                self.control = false;
            }
            Effect::Quit => self.quit_requested = true,
            Effect::Restart => self.start_menu_load(None),
            Effect::OpenSaveList(page) => self.open_menu(page),
            Effect::RequestSave => {
                let path = if self.menu.save_slot_path.is_some() {
                    let selected = self.menu.selected_save_path().filter(|path| {
                        path.parent() == Some(self.save_directory())
                            && path
                                .extension()
                                .is_some_and(|extension| extension == "oyrsave")
                            && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
                    });
                    let Some(path) = selected.map(std::path::Path::to_path_buf) else {
                        // Never fall back from a stale selected identity to its display label.
                        self.recover_stale_save(
                            "The selected save is no longer a regular file in this save folder. Select a save again or enter a new name.",
                        );
                        self.reset_menu_clock();
                        return;
                    };
                    Some(path)
                } else {
                    yr_app::menu::save_name(&self.menu.name)
                        .map(|name| self.save_directory().join(name))
                };
                if let Some(path) = path {
                    if std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                        self.menu.set(Page::Confirm(Intent::Save(path)));
                    } else {
                        self.publish_menu_save(path, yr_app::snapshot::Publish::Create);
                    }
                }
            }
            Effect::RequestLoad => {
                if let Some(path) = self
                    .menu
                    .selected
                    .and_then(|i| self.menu.slots.get(i))
                    .map(|s| s.path.clone())
                {
                    self.menu.set(Page::Confirm(Intent::Load(path)));
                }
            }
            Effect::Commit(Intent::Save(path)) => {
                if std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                    self.save_menu_path(path);
                } else {
                    self.recover_stale_save(
                        "The overwrite target is no longer a regular file. Choose a save again or enter a new name.",
                    );
                }
            }
            Effect::Commit(Intent::Load(path) | Intent::QuickLoad(path)) => {
                self.start_menu_load(Some(path));
            }
            Effect::RequestDelete => {
                if let Some(slot) = self.menu.selected.and_then(|i| self.menu.slots.get(i)) {
                    self.menu
                        .set(Page::Confirm(Intent::Delete(slot.path.clone())));
                    // Deletion requires a deliberate confirmation instead of
                    // accepting a second press of the slot's default action.
                    self.menu.focus = 1;
                }
            }
            Effect::Commit(Intent::Delete(path)) => self.delete_menu_path(path),
            Effect::Mute => {
                self.menu.zoom = (self.view.zoom * 100.0).round().clamp(25.0, 400.0) as u16;
                self.menu.muted = !self.menu.muted;
                if let Some(audio) = &self.audio {
                    audio.set_muted(self.menu.muted);
                }
                self.write_preferences();
            }
            Effect::Zoom(delta) => {
                self.menu.zoom =
                    (i32::from(self.menu.zoom) + i32::from(delta)).clamp(25, 400) as u16;
                if self.menu.keyboard_focus
                    && self
                        .menu
                        .buttons()
                        .get(self.menu.focus)
                        .is_some_and(|&(_, enabled)| !enabled)
                {
                    // The opposite zoom control is next to the disabled one.
                    self.menu.navigate(if delta > 0 { -1 } else { 1 });
                }
                self.zoom_camera(f32::from(self.menu.zoom) / 100.0);
                self.write_preferences();
            }
            Effect::EdgeScroll => {
                self.menu.edge_scroll = !self.menu.edge_scroll;
                self.camera.edge_armed = false;
                self.write_preferences();
            }
            Effect::NextTrack => {
                if let (Some(audio), Some(session)) = (&mut self.audio, &self.session) {
                    if audio.next_theme(session.sim.tick()) {
                        self.menu.music_track = audio.theme_name().map(str::to_owned);
                    }
                }
            }
            Effect::CancelLoad => {
                if let Some(job) = &mut self.load_job {
                    job.cancel();
                }
                let back = self
                    .load_job
                    .as_ref()
                    .map_or(Page::Pause, |job| job.back.clone());
                self.menu.set(back);
            }
        }
        self.reset_menu_clock();
    }
    fn recover_stale_save(&mut self, message: &str) {
        let message = match self.prepare_save_menu(true) {
            Ok(()) => message.to_owned(),
            Err(error) => format!("{message}\n\nCould not refresh saves: {error}"),
        };
        self.menu.name.clear();
        self.menu.message(message, Page::Save);
    }
    fn delete_menu_path(&mut self, path: PathBuf) {
        let result = (|| {
            if path.parent() != Some(self.save_directory())
                || path.extension().is_none_or(|e| e != "oyrsave")
                || !self.menu.slots.iter().any(|s| s.path == path)
            {
                return Err("Select a saved match in the current save folder".to_string());
            }
            let metadata = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !metadata.is_file() {
                return Err("The selected save is no longer a regular file".to_string());
            }
            std::fs::remove_file(&path).map_err(|e| e.to_string())
        })();
        // Refresh even after failure: the selected file may have disappeared
        // or become a directory/symlink while confirmation was open.
        let refreshed = yr_app::menu::slots(self.save_directory());
        self.menu.slots.clear();
        let refresh_error = match refreshed {
            Ok(slots) => {
                self.menu.slots = slots;
                None
            }
            Err(error) => Some(error),
        };
        self.menu.selected = self
            .menu
            .selected
            .and_then(|i| (!self.menu.slots.is_empty()).then(|| i.min(self.menu.slots.len() - 1)));
        self.menu.scroll = self
            .menu
            .scroll
            .min(self.menu.slots.len().saturating_sub(10));
        let message = match (result, refresh_error) {
            (Ok(()), None) => "Saved match deleted".to_string(),
            (Ok(()), Some(error)) => {
                format!("Saved match deleted. Could not refresh saves: {error}")
            }
            (Err(error), _) => format!("Could not delete saved match: {error}"),
        };
        self.menu.message(message, Page::Delete);
    }
    pub(super) fn save_menu_path(&mut self, path: PathBuf) {
        self.publish_menu_save(path, yr_app::snapshot::Publish::Replace);
    }

    fn publish_menu_save(&mut self, path: PathBuf, publish: yr_app::snapshot::Publish) {
        let Some(session) = &self.session else {
            return;
        };
        let sounds = self.audio.as_ref().map(|scene| scene.sound_history());
        match yr_app::snapshot::save_with_audio(session, &path, publish, sounds) {
            Ok(()) => {
                self.save_path = path;
                if let Ok(slots) = yr_app::menu::slots(self.save_directory()) {
                    self.menu.slots = slots;
                }
                self.menu.selected = None;
                self.menu.scroll = 0;
                self.menu.message("Match saved".into(), Page::Pause);
            }
            Err(error) => {
                if !self.menu.visible() {
                    // F5 enters Save through this message. Keep the write error if
                    // the folder also prevents reading its catalog.
                    let _ = self.prepare_save_menu(true);
                }
                self.menu.message(error, Page::Save);
            }
        }
        self.clear_menu_input();
        self.reset_menu_clock();
    }
    pub(super) fn start_menu_load(&mut self, path: Option<PathBuf>) {
        self.start_load(LoadKind::Match(path));
    }
    pub(super) fn poll_menu_load(&mut self) {
        let Some(job) = self.load_job.as_ref() else {
            return;
        };
        while let Ok(progress) = job.progress.try_recv() {
            if !job.cancelled && self.menu.page == Page::Loading {
                match progress {
                    LoadProgress::Status(status) => self.menu.loading = status,
                    LoadProgress::Preview(preview) => self.loading_preview = Some(preview),
                }
                self.view.dirty = true;
            }
        }
        // Let mouse-up resolve Cancel before a completed load changes the page.
        if !job.cancelled
            && self.menu.page == Page::Loading
            && self.menu.pressed == Some(yr_app::menu::Button::Back)
        {
            return;
        }
        let result = match job.receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("The match loader stopped".into())
            }
        };
        let job = self.load_job.take().unwrap();
        self.loading_preview = None;
        let cancelled = job.cancelled;
        let back = job.back;
        if cancelled {
            if let Some(request) = job.next {
                self.spawn_load(request);
            }
            return;
        }
        match result {
            Ok(Prepared::Preview(preview)) => {
                self.menu.setup.update_profile(preview.setup);
                self.menu
                    .setup
                    .set_starts(&preview.starts, preview.free_for_all_starts);
                self.front_preview = Some(preview);
                self.menu.set(Page::Skirmish);
            }
            Ok(Prepared::Match {
                session,
                map,
                map_name,
                save_path,
                boundary_masks,
                sprites,
                audio,
            }) => {
                let restored = save_path.is_some();
                let fresh_front_match = self.menu.front && !restored;
                self.menu.front = false;
                self.front_audio_load.cancel();
                self.movie = None;
                self.front_preview = None;
                self.front_art = Default::default();
                if let Some(path) = save_path {
                    self.save_path = path;
                    self.menu.setup.options = session.start_options;
                    self.menu.setup.battle_teams = None;
                    self.menu.setup.inactive_computer = None;
                } else if fresh_front_match {
                    self.save_path = self.save_directory().join("quicksave.oyrsave");
                }
                self.menu.setup.config = session.match_config.clone();
                self.sidebar_view = Default::default();
                self.map = Some(map);
                self.boundary_masks = boundary_masks;
                self.menu.map_name = map_name.clone();
                self.map_name = map_name;
                self.sprites = sprites.map(|bank| *bank);
                self.install_session(*session);
                self.selected.clear();
                self.groups = Default::default();
                self.bookmarks = Default::default();
                self.type_press = None;
                self.order_feedback.clear();
                self.pending.clear();
                self.suppress_held_keys();
                self.shift = false;
                self.control = false;
                self.cancel_pointer_action();
                self.announced = false;
                if let Some(session) = &self.session {
                    match audio.and_then(|audio| {
                        audio
                            .map(|audio| {
                                audio.start(session, self.menu.settings.volume, self.menu.muted)
                            })
                            .transpose()
                    }) {
                        Ok(audio) => self.set_match_audio(audio),
                        Err(error) => {
                            eprintln!("OpenYR: audio unavailable ({error}); continuing silently");
                            self.set_match_audio(None);
                        }
                    }
                }
                self.center_match_view();
                self.menu.set(Page::Closed);
                if restored {
                    let text = yr_app::interaction::loaded_feedback_text(
                        self.session.as_ref().unwrap(),
                        &self.save_path,
                        self.camera_size().0,
                    );
                    self.order_feedback.loaded(text, Instant::now());
                }
            }
            Err(e)
                if self.menu.front
                    && back == Page::SinglePlayer
                    && !self.menu.maps.entries.is_empty() =>
            {
                self.prepare_map_chooser();
                self.menu.message(
                    format!("{e}\n\nReturn to choose another Battle map."),
                    Page::ChooseMap,
                );
            }
            Err(e) => self.menu.message(e, back),
        }
        self.suppress_held_keys();
        self.reset_menu_clock();
    }
    pub(super) fn read_preferences(&mut self) {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        let path = PathBuf::from(home).join("Library/Application Support/OpenYR/interface.json");
        self.read_preferences_file(path);
    }
    fn read_preferences_file(&mut self, path: PathBuf) {
        self.preferences_path = Some(path.clone());
        let result = (|| {
            let bytes = match preferences_storage::read(&path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            let preferences: Preferences =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if !(25..=400).contains(&preferences.zoom) {
                return Err("Invalid saved world zoom".into());
            }
            if preferences.settings.scroll > 6
                || preferences.settings.volume.iter().any(|&v| v > 10)
            {
                return Err("Invalid saved Options slider value".into());
            }
            Ok(Some(preferences))
        })();
        match result {
            Ok(Some(p)) => {
                self.menu.settings = p.settings;
                self.menu.muted = p.muted;
                self.menu.zoom = p.zoom;
                self.menu.edge_scroll = p.edge_scroll;
                self.view.zoom = f32::from(p.zoom) / 100.0;
            }
            Ok(None) => {}
            Err(e) => self.menu.message(e, Page::Pause),
        }
    }
    pub(super) fn set_match_audio(&mut self, mut audio: Option<yr_app::audio::AudioScene>) {
        if let Some(audio) = &mut audio {
            audio.set_volumes(self.menu.settings.volume);
            audio.set_muted(self.menu.muted);
        }
        self.menu.music_track = audio
            .as_ref()
            .and_then(yr_app::audio::AudioScene::theme_name)
            .map(str::to_owned);
        self.audio = audio;
    }

    pub(super) fn poll_match_music(&mut self) {
        if let (Some(audio), Some(session)) = (&mut self.audio, &self.session) {
            audio.poll_music(session.sim.tick());
            if self.menu.music_track.as_deref() != audio.theme_name() {
                self.menu.music_track = audio.theme_name().map(str::to_owned);
                self.view.dirty = true;
            }
        }
    }

    fn write_preferences(&mut self) {
        let Some(path) = &self.preferences_path else {
            return;
        };
        let result = (|| {
            let bytes = serde_json::to_vec(&Preferences {
                settings: self.menu.settings,
                muted: self.menu.muted,
                zoom: self.menu.zoom,
                edge_scroll: self.menu.edge_scroll,
            })
            .map_err(|e| e.to_string())?;
            preferences_storage::write(path, &bytes)
        })();
        if let Err(e) = result {
            self.open_menu(Page::Message {
                text: e,
                back: Box::new(match self.menu.page {
                    Page::Options | Page::Keyboard => self.menu.page.clone(),
                    _ => Page::Controls,
                }),
            });
        }
    }
}

// Explicit configuration must not silently skip retail flow assertions.
#[cfg(test)]
pub(super) fn retail_directory() -> PathBuf {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        path
    } else {
        PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join("Games/RA2YR/prefix/drive_c/Westwood/RA2")
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::Scratch;
