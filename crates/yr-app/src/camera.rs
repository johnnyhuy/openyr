//! Native camera policy; timing and bounds are independent of simulation state.

use super::*;
use yr_app::cursor::{Direction, Kind};

const SPEED: f64 = 600.0;
const EDGE: f64 = 12.0;
const MAX_FRAME: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Input {
    frame_at: Option<Instant>,
    // Keep fractions smaller than the spacing between distant f32 map coordinates.
    pan_position: (f64, f64),
    pub(super) edge_armed: bool,
    pub(super) follow: Option<u32>,
}

impl Input {
    fn elapsed(&mut self, now: Instant) -> Duration {
        self.frame_at.replace(now).map_or(Duration::ZERO, |last| {
            now.saturating_duration_since(last).min(MAX_FRAME)
        })
    }

    pub(super) fn origin(&self, view: &View) -> (f64, f64) {
        // A directly positioned view can move either axis independently.
        let axis = |last: f64, current: f32| {
            if last as f32 == current {
                last
            } else {
                f64::from(current)
            }
        };
        (
            axis(self.pan_position.0, view.cam_x),
            axis(self.pan_position.1, view.cam_y),
        )
    }

    pub(super) fn reset_pan_position(&mut self, view: &View) {
        self.pan_position = (f64::from(view.cam_x), f64::from(view.cam_y));
    }

    fn pan(&mut self, view: &mut View, direction: (f32, f32), elapsed: Duration) {
        let (dx, dy) = (f64::from(direction.0), f64::from(direction.1));
        let length = dx.hypot(dy);
        if length > 0.0 && !elapsed.is_zero() {
            let step = SPEED * elapsed.as_secs_f64() / (f64::from(view.zoom) * length);
            let (x, y) = self.origin(view);
            self.pan_position = (x + dx * step, y + dy * step);
            view.cam_x = self.pan_position.0 as f32;
            view.cam_y = self.pan_position.1 as f32;
            view.dirty = true;
        }
    }

    fn constrain(&mut self, view: &mut View, map: &yr_render::RenderedMap, viewport: (u32, u32)) {
        let before = self.origin(view);
        let (spare_x, spare_y) = view.scroll_space(map, viewport);
        let clamp = |position: f64, spare: f64| {
            if spare <= 0.0 {
                spare * 0.5
            } else {
                position.clamp(0.0, spare)
            }
        };
        let position = (clamp(before.0, spare_x), clamp(before.1, spare_y));
        self.pan_position = position;
        view.cam_x = position.0 as f32;
        view.cam_y = position.1 as f32;
        view.dirty |= before != position;
    }

    fn available_scroll(
        &self,
        view: &View,
        requested: Direction,
        map: &yr_render::RenderedMap,
        viewport: (u32, u32),
    ) -> Option<Direction> {
        let (x, y) = requested.axes();
        let (px, py) = self.origin(view);
        let (spare_x, spare_y) = view.scroll_space(map, viewport);
        let axis = |direction: i8, position: f64, limit: f64| {
            if limit <= 0.0
                || direction < 0 && position <= 0.0
                || direction > 0 && position >= limit
            {
                0
            } else {
                direction
            }
        };
        Direction::from_axes(axis(x, px, spare_x), axis(y, py, spare_y))
    }
}

// Keep the existing half-pixel ties for directly positioned views. During a
// pan, round only after projecting the full origin into screen coordinates.
pub(super) fn project(point: f32, origin: f64, zoom: f32) -> f64 {
    if f64::from(origin as f32) == origin {
        f64::from((point - origin as f32) * zoom)
    } else {
        (f64::from(point) - origin) * f64::from(zoom)
    }
}

impl View {
    fn scroll_space(&self, map: &yr_render::RenderedMap, viewport: (u32, u32)) -> (f64, f64) {
        (
            f64::from(map.width as f32 - viewport.0 as f32 / self.zoom),
            f64::from(map.height as f32 - viewport.1 as f32 / self.zoom),
        )
    }
}

fn edge_direction(cursor: (f64, f64), viewport: (u32, u32)) -> (f32, f32) {
    let (x, y) = cursor;
    let (w, h) = (f64::from(viewport.0), f64::from(viewport.1));
    if !x.is_finite()
        || !y.is_finite()
        || x < 0.0
        || y < 0.0
        || x >= w
        || y >= h
        || w < EDGE * 2.0
        || h < EDGE * 2.0
    {
        return (0.0, 0.0);
    }
    let axis = |p: f64, size: f64| {
        if p < EDGE {
            -1.0
        } else if p >= size - EDGE {
            1.0
        } else {
            0.0
        }
    };
    (axis(x, w), axis(y, h))
}

/// Approximate the balance of entries and shots around the field centre.
/// Preserve the nearest on-screen balance for hosts beyond either edge.
pub(super) fn field_pan(x: f32, width: u32) -> f32 {
    if width == 0 || !x.is_finite() {
        return 0.0;
    }
    (2.0 * x / width as f32 - 1.0).clamp(-1.0, 1.0) * 0.78
}

impl App {
    pub(super) fn keyboard_pan(&self) -> (f32, f32) {
        let held = |key| i32::from(self.keys.contains(&key));
        (
            (held(KeyCode::ArrowRight) - held(KeyCode::ArrowLeft)) as f32,
            (held(KeyCode::ArrowDown) - held(KeyCode::ArrowUp)) as f32,
        )
    }

    pub(super) fn camera_size(&self) -> (u32, u32) {
        self.pixels.as_ref().map_or(self.frame_size, |p| {
            (p.texture().width(), p.texture().height())
        })
    }

    pub(super) fn bound_camera(&mut self, size: (u32, u32)) {
        if let Some(map) = &self.map {
            self.camera.constrain(
                &mut self.view,
                map,
                (size.0.saturating_sub(SIDEBAR_W), size.1),
            );
        }
    }

    pub(super) fn zoom_camera(&mut self, zoom: f32) {
        self.cancel_pointer_action();
        self.view.zoom = zoom.clamp(0.25, 4.0);
        self.bound_camera(self.camera_size());
        self.view.dirty = true;
    }

    /// The same guarded, bounds-aware intent drives both cursor and panning.
    pub(super) fn edge_scroll(&self, size: (u32, u32)) -> Option<(Direction, bool)> {
        if !self.menu.edge_scroll
            || self.sidebar_view.pointer_pressed()
            || self.menu.visible()
            || !self.camera.edge_armed
            || !self.pointer.inside
            || !self.pointer.focused
            || self.left_down.is_some()
            || self.right_down.is_some()
            || self.right_panning
            || self.radar_drag
            || self.keys.iter().any(|k| {
                matches!(
                    k,
                    KeyCode::ArrowLeft
                        | KeyCode::ArrowRight
                        | KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                )
            })
            || !self
                .session
                .as_ref()
                .is_some_and(|s| s.outcome == Outcome::Ongoing)
        {
            return None;
        }
        let viewport = (size.0.saturating_sub(SIDEBAR_W), size.1);
        let (x, y) = edge_direction(self.cursor, viewport);
        let requested = Direction::from_axes(x as i8, y as i8)?;
        let available =
            self.camera
                .available_scroll(&self.view, requested, self.map.as_ref()?, viewport);
        Some((available.unwrap_or(requested), available.is_none()))
    }

    pub(super) fn edge_cursor(&self, size: (u32, u32)) -> Option<Kind> {
        self.edge_scroll(size)
            .map(|(direction, blocked)| Kind::Scroll(direction, blocked))
    }

    /// Shared redraw handler. A delayed frame never catches up with a large pan.
    pub(super) fn update_camera(&mut self, now: Instant, size: (u32, u32)) {
        let elapsed = self.camera.elapsed(now);
        self.bound_camera(size);
        if self.menu.visible()
            || !self.pointer.focused
            || !self
                .session
                .as_ref()
                .is_some_and(|s| s.outcome == Outcome::Ongoing)
        {
            self.camera.follow = None;
            return;
        }
        let keyboard = self.keyboard_pan();
        let direction = if keyboard != (0.0, 0.0) {
            self.cancel_world_pointer_action();
            keyboard
        } else if let Some((direction, blocked)) = self.edge_scroll(size) {
            self.camera.follow = None;
            let (x, y) = direction.axes();
            if blocked {
                (0.0, 0.0)
            } else {
                (f32::from(x), f32::from(y))
            }
        } else {
            (0.0, 0.0)
        };
        self.camera.pan(
            &mut self.view,
            direction,
            elapsed.mul_f32((f32::from(self.menu.settings.scroll) + 1.0) / 4.0),
        );
        self.bound_camera(size);
        self.follow_camera(size);
    }
}

#[cfg(test)]
mod tests;
