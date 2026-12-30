//! Physical-window input must belong to the drawn framebuffer before routing.
use super::*;
use crate::menu_flow::LIST_NAVIGATION_KEYS;
use yr_app::menu::{Layout, Page};

impl App {
    pub(super) fn check_click_before_event(&mut self, event: &WindowEvent) {
        if self.object_hits.get_mut().released_point().is_none() {
            return;
        }
        let check = match event {
            // Drawing checks for reports before and after submission.
            WindowEvent::RedrawRequested => return,
            // Hover leaves the release point intact. Leaving the
            // framebuffer cancels pointer tracking, so commit first.
            WindowEvent::CursorMoved { position, .. }
                if self.surface_ready
                    && self
                        .pointer_pixel((position.x, position.y))
                        .is_some_and(|p| self.pointer.active(self.camera_size(), p)) =>
            {
                ClickCheck::IfReady
            }
            // Commit before another input or a change to pointer tracking.
            WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::KeyboardInput { .. }
            | WindowEvent::ModifiersChanged(_)
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorEntered { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::Focused(_)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::CloseRequested => ClickCheck::BeforeInputOrTick,
            // Pressure, occlusion and other notifications need no click result.
            _ => ClickCheck::IfReady,
        };
        self.check_released_click(check);
    }

    pub(super) fn invalidate_pointer(&mut self) {
        self.pointer.inside = false;
        self.cursor = (-1.0, -1.0);
        self.last_cursor = self.cursor;
        self.cancel_pointer_action();
        self.view.dirty = true;
    }

    pub(super) fn pointer_moved(&mut self, physical: (f64, f64)) {
        if !self.surface_ready {
            return;
        }
        self.pointer_frame_moved(self.pointer_pixel(physical));
    }

    fn pointer_pixel(&self, physical: (f64, f64)) -> Option<(f64, f64)> {
        if !(physical.0 as f32).is_finite() || !(physical.1 as f32).is_finite() {
            None
        } else {
            self.pixels.as_ref().map_or(Some(physical), |pixels| {
                pixels
                    .window_pos_to_pixel((physical.0 as f32, physical.1 as f32))
                    .ok()
                    .map(|(x, y)| (x as f64, y as f64))
            })
        }
    }

    fn pointer_frame_moved(&mut self, mapped: Option<(f64, f64)>) {
        let Some(position) = mapped else {
            self.invalidate_pointer();
            return;
        };
        self.cursor = position;
        self.pointer.inside = self.pointer.focused;
        if !self.pointer.active(self.camera_size(), position) {
            self.invalidate_pointer();
            return;
        }
        let previous = self.last_cursor;
        self.last_cursor = position;
        self.camera.edge_armed = !self.menu.visible();
        self.view.dirty = true;
        self.sidebar_view.track_press(
            self.session.as_ref().and_then(|session| {
                sidebar::session_tab_at(self.camera_size().0, session, position)
            }),
        );
        if let Some(session) = &self.session {
            self.sidebar_view
                .track_scroll(session, self.camera_size(), position, Instant::now());
        }
        if self.menu.visible() {
            let size = self.camera_size();
            let layout = Layout::for_state(&self.menu, size.0, size.1);
            if let Some((x, y)) = layout.drag_local(position) {
                match self.menu.page {
                    Page::Skirmish if self.menu.front => self.menu.setup.drag_to(x),
                    Page::Options => self.drag_option_slider(x),
                    Page::ChooseMap => self.menu.maps.drag_to(y),
                    _ => {}
                }
            }
            return;
        }
        if let Some(origin) = self.left_down {
            self.left_dragged |= selection_box::exceeds_threshold(origin, position);
        }
        if self.radar_drag {
            if let Some(cell) = self.radar_target(position) {
                self.radar_pan(cell);
            }
        }
        if let Some(pressed) = self.right_down {
            // Activate from total press displacement, then follow event deltas.
            // The first pan includes motion accumulated inside the click threshold.
            let anchor = if self.right_panning {
                previous
            } else {
                pressed
            };
            let dx = position.0 - anchor.0;
            let dy = position.1 - anchor.1;
            if dx.abs() + dy.abs() > 2.0 {
                self.right_panning = true;
            }
            if self.right_panning {
                self.left_down = None;
                self.object_hits.get_mut().cancel_press();
                self.left_dragged = false;
                self.camera.drag(&mut self.view, dx, dy);
                self.bound_camera(self.camera_size());
            }
        }
    }

    pub(super) fn window_button_at(
        &mut self,
        now: Instant,
        state: ElementState,
        button: MouseButton,
    ) {
        #[cfg(target_os = "macos")]
        let (delivered, native) = if button == MouseButton::Left && state == ElementState::Pressed {
            (
                objc2_quartz_core::CACurrentMediaTime(),
                self.window
                    .as_deref()
                    .and_then(object_hits::metal::current_press),
            )
        } else {
            (0., None)
        };
        #[cfg(not(target_os = "macos"))]
        let (delivered, native) = (0., None);
        self.button_at_display_time(now, state, button, delivered, native);
    }

    pub(super) fn button_at_display_time(
        &mut self,
        now: Instant,
        state: ElementState,
        button: MouseButton,
        delivered: f64,
        native: Option<(f64, (f64, f64))>,
    ) {
        self.displayed_input(|app| {
            if app.surface_ready
                && app.pointer.active(app.camera_size(), app.cursor)
                && matches!(button, MouseButton::Left | MouseButton::Right)
                && !app.catch_up_before_order(now)
            {
                return;
            }
            let left_press = button == MouseButton::Left && state == ElementState::Pressed;
            let at = native
                .filter(|&(t, pos)| {
                    t > 0. && t <= delivered && app.pointer_pixel(pos) == Some(app.cursor)
                })
                .map_or(delivered, |(t, _)| t);
            // Repair, sale and placement act on button down. Use the
            // press frame for picking, keeping the current order clock.
            if left_press && (app.service_mode != ServiceMode::None || app.placing.is_some()) {
                app.object_hits.get_mut().use_press_frame(at, delivered);
            }
            app.pan_input_at(now, |app| app.pointer_button(state, button));
            if left_press {
                if let Some(point) = app.left_down {
                    app.object_hits
                        .get_mut()
                        .remember_press(point, at, delivered);
                }
            }
        });
    }

    pub(super) fn pointer_button(&mut self, state: ElementState, button: MouseButton) {
        if !self.surface_ready {
            return;
        }
        if !self.pointer.active(self.camera_size(), self.cursor) {
            self.invalidate_pointer();
            return;
        }
        if self.menu.visible() {
            self.route_menu_input(|app| app.menu_mouse(state, button));
            return;
        }
        if button == MouseButton::Left {
            self.sidebar_view.clear_press();
            self.view.dirty = true;
        }
        if state == ElementState::Pressed
            && matches!(button, MouseButton::Left | MouseButton::Right)
            && !self.in_sidebar(self.cursor)
            && self.keyboard_pan() != (0.0, 0.0)
        {
            // Keyboard panning owns world gestures even between redraws.
            self.cancel_pointer_action();
            self.view.dirty = true;
            return;
        }
        if state == ElementState::Pressed {
            if button == MouseButton::Right {
                self.cancel_pointer_action();
                self.view.dirty = true;
            } else if button == MouseButton::Left && self.right_down.is_some() {
                // A world right-click/pan owns the pointer until its release.
                return;
            }
        }
        if state == ElementState::Pressed
            && matches!(button, MouseButton::Left | MouseButton::Right)
        {
            self.interrupt_type_press();
        }
        match (button, state) {
            (MouseButton::Left, ElementState::Pressed) if self.in_sidebar(self.cursor) => {
                self.sidebar_left_press(self.camera_size());
            }
            (MouseButton::Right, ElementState::Pressed) if self.in_sidebar(self.cursor) => {
                self.sidebar_right_press(self.camera_size());
            }
            (MouseButton::Right, ElementState::Pressed)
                if self.service_mode != ServiceMode::None =>
            {
                self.order_feedback.clear();
                self.service_mode = ServiceMode::None;
                self.view.dirty = true;
            }
            (MouseButton::Right, ElementState::Pressed) if self.placing.is_some() => {
                self.order_feedback.clear();
                self.placing = None;
                self.view.dirty = true;
            }
            (MouseButton::Left, ElementState::Pressed) => self.left_press(),
            (MouseButton::Left, ElementState::Released) => self.left_release(),
            (MouseButton::Right, ElementState::Pressed) => {
                self.right_down = Some(self.cursor);
                self.right_panning = false;
            }
            (MouseButton::Right, ElementState::Released) => self.right_release(),
            _ => {}
        }
    }

    pub(super) fn pointer_wheel(&mut self, delta: MouseScrollDelta) {
        let size = self.camera_size();
        if !self.pointer.active(size, self.cursor) {
            return;
        }
        if self.menu.visible() {
            let layout = Layout::for_state(&self.menu, size.0, size.1);
            if layout.local(self.cursor).is_none() {
                return;
            }
            // The held thumb measures movement from its press position.
            if self.menu.page == Page::ChooseMap && self.menu.maps.drag.is_some() {
                return;
            }
            let y = match delta {
                MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                MouseScrollDelta::PixelDelta(p) => p.y / 50.0,
            };
            if !y.is_finite() || y == 0.0 {
                return;
            }
            let scroll = match self.menu.page {
                Page::ChooseMap => Some((self.menu.maps.top, self.menu.maps.last_top())),
                Page::Save | Page::Load | Page::Delete => {
                    Some((self.menu.scroll, self.menu.last_saved_list_top()))
                }
                Page::Message { .. } | Page::Confirm(_) => {
                    if self.menu.front {
                        yr_app::frontend::dialog_scroll_bounds(&self.front_art, &self.menu, size)
                    } else {
                        yr_app::menu::dialog_scroll_bounds(&self.menu_art, &self.menu, size)
                    }
                }
                _ => None,
            };
            let Some((before, last)) = scroll else {
                self.menu.wheel_remainder = 0.0;
                return;
            };
            let remainder = self.menu.wheel_remainder;
            let sum = remainder - y.clamp(-128.0, 128.0);
            // An outward fraction at either scroll boundary must not delay reversal.
            let sum = sum.clamp(-(before as f64), last as f64 - before as f64);
            if sum != remainder
                && matches!(self.menu.page, Page::ChooseMap | Page::Load | Page::Delete)
            {
                self.suppress_held_menu_keys(LIST_NAVIGATION_KEYS);
            }
            let whole = sum.trunc() as i32;
            self.menu.wheel_remainder = sum.fract();
            if whole != 0 {
                self.menu_scroll(whole);
            }
        } else {
            self.match_wheel(delta, size);
        }
    }
}

#[cfg(test)]
mod tests;
