//! Keyboard event routing shared by the native window and input regressions.
use super::*;
use crate::menu_flow::LIST_NAVIGATION_KEYS;
use yr_app::menu::{setup::Field, Page};

pub(super) const OPTIONS_ADJUSTMENT_KEYS: &[KeyCode] = &[
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Home,
    KeyCode::End,
];
const SKIRMISH_ADJUSTMENT_KEYS: &[KeyCode] = &[
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::Home,
    KeyCode::End,
];

impl App {
    pub(super) fn modifiers_changed(&mut self, modifiers: winit::keyboard::ModifiersState) {
        self.modifiers_changed_at(Instant::now(), modifiers);
    }

    pub(super) fn modifiers_changed_at(
        &mut self,
        now: Instant,
        modifiers: winit::keyboard::ModifiersState,
    ) {
        let desktop_was_active = self.super_key || self.alt_key;
        let control_was_active = self.control;
        self.shift = modifiers.shift_key();
        self.control = modifiers.control_key();
        self.super_key = modifiers.super_key();
        self.alt_key = modifiers.alt_key();
        let desktop_started = !desktop_was_active && (self.super_key || self.alt_key);
        if !self.menu.visible() && desktop_started {
            // Clearing an arrow can hand the pan to a different screen edge
            // without another key event. Start that direction on this step.
            self.pan_input_at(now, Self::suppress_held_keys);
            self.view.dirty = true;
        }
        // A tap of a modifier between system repeats still interrupts the adjustment.
        let adjustment_keys: &[KeyCode] = match self.menu.page {
            Page::Options if desktop_started || (!control_was_active && self.control) => {
                OPTIONS_ADJUSTMENT_KEYS
            }
            Page::Skirmish if desktop_started && self.skirmish_value_focused() => {
                SKIRMISH_ADJUSTMENT_KEYS
            }
            _ => &[],
        };
        self.suppress_held_menu_keys(adjustment_keys);
    }

    pub(super) fn suppress_held_menu_keys(&mut self, keys: &[KeyCode]) {
        self.suppressed_keys.extend(
            keys.iter()
                .copied()
                .filter(|code| self.held_keys.contains(code)),
        );
    }

    fn skirmish_value_focused(&self) -> bool {
        self.menu.front
            && self.menu.page == Page::Skirmish
            && (self.menu.setup.popup.is_some()
                || self
                    .menu
                    .setup
                    .focus
                    .is_some_and(|field| !matches!(field, Field::Name(_))))
    }

    /// Repeat events from an earlier input surface need a release or fresh press.
    pub(super) fn suppress_held_keys(&mut self) {
        self.suppressed_keys.extend(self.held_keys.iter().copied());
        self.suppressed_keys.extend(self.keys.drain());
    }

    pub(super) fn route_menu_input(&mut self, input: impl FnOnce(&mut Self)) {
        let page = self.menu.page.clone();
        let popup = self.menu.setup.popup.map(|popup| popup.field);
        let focus = self.menu.focus;
        let setup_focus = self.menu.setup.focus;
        let list_focus = self.menu.maps.list_focus;
        let dragging_slider = self.menu.slider_drag.is_some() || self.menu.setup.drag.is_some();
        input(self);
        let grabbed_slider =
            !dragging_slider && (self.menu.slider_drag.is_some() || self.menu.setup.drag.is_some());
        if self.menu.page != page || self.menu.setup.popup.map(|popup| popup.field) != popup {
            self.suppress_held_keys();
        } else if page == Page::Options && (self.menu.focus != focus || grabbed_slider) {
            self.suppress_held_menu_keys(OPTIONS_ADJUSTMENT_KEYS);
        } else if page == Page::Skirmish
            && self.menu.front
            && (self.menu.setup.focus != setup_focus || grabbed_slider)
        {
            self.suppress_held_menu_keys(SKIRMISH_ADJUSTMENT_KEYS);
        } else if page == Page::ChooseMap && self.menu.maps.list_focus != list_focus {
            self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
        }
    }

    pub(super) fn window_key_at(
        &mut self,
        now: Instant,
        physical_key: PhysicalKey,
        state: ElementState,
        text: Option<&str>,
        repeat: bool,
        is_synthetic: bool,
    ) {
        self.displayed_input(|app| {
            if let PhysicalKey::Code(code) = physical_key {
                if state == ElementState::Pressed
                    && !repeat
                    && !is_synthetic
                    && app.pointer.focused
                    && app.is_unit_order_key(code)
                    && !app.catch_up_before_order(now)
                {
                    return;
                }
            }
            app.pan_input_at(now, |app| {
                app.keyboard_input_at(now, physical_key, state, text, repeat, is_synthetic);
            })
        });
    }

    #[cfg(test)]
    pub(super) fn keyboard_input(
        &mut self,
        physical_key: PhysicalKey,
        state: ElementState,
        text: Option<&str>,
        repeat: bool,
        is_synthetic: bool,
    ) {
        self.keyboard_input_at(
            Instant::now(),
            physical_key,
            state,
            text,
            repeat,
            is_synthetic,
        );
    }

    fn keyboard_input_at(
        &mut self,
        now: Instant,
        physical_key: PhysicalKey,
        state: ElementState,
        text: Option<&str>,
        repeat: bool,
        is_synthetic: bool,
    ) {
        let PhysicalKey::Code(code) = physical_key else {
            return;
        };
        // Focus synchronization must never become a new menu action or order.
        // Releases still clear held keys after focus loss or a modal transition.
        if state == ElementState::Released {
            let pan_was_idle = self.keyboard_pan() == (0.0, 0.0);
            self.held_keys.remove(&code);
            self.keys.remove(&code);
            self.suppressed_keys.remove(&code);
            if pan_was_idle && self.keyboard_pan() != (0.0, 0.0) {
                // Releasing an opposing arrow can resume pan before the next redraw.
                self.cancel_world_pointer_action();
                self.view.dirty = true;
            }
            return;
        }
        if is_synthetic || !self.pointer.focused {
            self.suppressed_keys.insert(code);
            return;
        }
        if repeat && self.suppressed_keys.contains(&code) {
            return;
        }
        self.suppressed_keys.remove(&code);
        // A different deliberate key ends a consecutive type-selection pair.
        if code != KeyCode::KeyT && !repeat {
            self.interrupt_type_press();
        }
        self.held_keys.insert(code);
        if self.menu.visible() {
            let setup_key = self.skirmish_value_focused()
                && (SKIRMISH_ADJUSTMENT_KEYS.contains(&code)
                    || (code == KeyCode::Space
                        && (self.menu.setup.popup.is_some()
                            || self.menu.setup.focus.is_some_and(|field| !field.slider()))));
            let desktop_chord = (self.alt_key || self.super_key)
                && (matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) || setup_key);
            let hotkey_capture = self.menu.page == Page::Keyboard && self.menu.awaiting_key;
            let guarded_modifier_press = (self.menu.pressed.is_some()
                || self.menu.slider_drag.is_some()
                || self.menu.setup.drag.is_some()
                || self.menu.maps.drag.is_some()
                || hotkey_capture)
                && matches!(
                    code,
                    KeyCode::AltLeft
                        | KeyCode::AltRight
                        | KeyCode::SuperLeft
                        | KeyCode::SuperRight
                        | KeyCode::ControlLeft
                        | KeyCode::ControlRight
                        | KeyCode::ShiftLeft
                        | KeyCode::ShiftRight
                );
            let control_slider_chord = self.menu.front
                && self.menu.page == Page::Skirmish
                && self.menu.setup.drag.is_some()
                && self.control
                && SKIRMISH_ADJUSTMENT_KEYS.contains(&code);
            // A modifier key event can arrive before the modifier-state update.
            if desktop_chord || guarded_modifier_press || control_slider_chord {
                self.suppressed_keys.insert(code);
                return;
            }
            self.route_menu_input(|app| app.menu_key_code(code, text, repeat));
            return;
        }
        // Menu editors own text and Command shortcuts; desktop chords stay out of world input.
        if self.super_key || self.alt_key {
            self.keys.remove(&code);
            self.suppressed_keys.insert(code);
            if !repeat {
                self.groups.interrupt();
                self.interrupt_type_press();
            }
            self.view.dirty = true;
            return;
        }
        // Time double presses and feedback from the same event as order catch-up.
        if self.group_key(code, state, repeat, now)
            || self.type_select_key(code, state, repeat, now)
            || self.select_all_key(code, repeat, now)
            || self.next_unit_key(code, repeat, now)
            || self.follow_key(code, repeat, now)
            || self.base_key(code, repeat, now)
            || self.sidebar_key(code, repeat)
            || self.unit_order_key(code, state, repeat, now)
        {
            return;
        }
        self.groups.interrupt();
        let newly_held = self.keys.insert(code);
        match code {
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown
                if newly_held =>
            {
                // Releases can arrive before the redraw that pans the camera.
                self.cancel_pointer_action();
            }
            KeyCode::Escape if !repeat => {
                self.escape_command_or_pause();
            }
            KeyCode::Space if !repeat && !self.shift && !self.control => {
                self.jump_to_base_attack();
            }
            KeyCode::Equal => self.zoom_camera_at(now, self.view.zoom * 1.2),
            KeyCode::Minus => self.zoom_camera_at(now, self.view.zoom / 1.2),
            key if !repeat
                && yr_app::menu::options::AttackKey::from_code(key)
                    == Some(self.menu.settings.attack_key) =>
            {
                self.order_feedback.clear();
                self.cancel_pointer_action();
                self.end_sidebar_modes();
                self.attack_move = true;
            }
            KeyCode::KeyK if !repeat => self.toggle_service(ServiceMode::Repair),
            KeyCode::KeyL if !repeat => self.toggle_service(ServiceMode::Sell),
            KeyCode::KeyM if !repeat => {
                self.apply_menu_effect(yr_app::menu::Effect::Mute);
            }
            KeyCode::F5 if !repeat => self.save_menu_path(self.save_path.clone()),
            KeyCode::F9 if !repeat => {
                self.open_menu(yr_app::menu::Page::Confirm(
                    yr_app::menu::Intent::QuickLoad(self.save_path.clone()),
                ));
            }
            _ => {}
        }
        self.view.dirty = true;
    }
}

#[cfg(test)]
mod tests;
