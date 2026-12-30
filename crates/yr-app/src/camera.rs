//! Native camera policy; timing and bounds are independent of simulation state.

use super::*;
use yr_app::cursor::{Direction, Kind};

const SPEED: f64 = 600.0;
const EDGE: f64 = 12.0;
const MAX_FRAME: Duration = Duration::from_millis(100);

/// Hold a pointer drag in screen pixels. Converting every step back to
/// map coordinates loses the half-pixel ties of the original projection.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Axis {
    base: f64,
    zoom: f32,
    drag: f64,
}

impl Default for Axis {
    fn default() -> Self {
        Self::new(0., 1.)
    }
}

impl Axis {
    pub(super) fn new(base: f64, zoom: f32) -> Self {
        Self {
            base,
            zoom,
            drag: 0.,
        }
    }

    pub(super) fn project(self, point: f32) -> f64 {
        // Preserve the original half-pixel ties of directly positioned views.
        let screen = if f64::from(self.base as f32) == self.base {
            f64::from((point - self.base as f32) * self.zoom)
        } else {
            (f64::from(point) - self.base) * f64::from(self.zoom)
        };
        screen + self.drag
    }

    pub(super) fn map_at(self, pixel: f64) -> f64 {
        self.base + (pixel - self.drag) / f64::from(self.zoom)
    }

    fn pan(self, step: f64) -> Self {
        if step == 0. {
            self
        } else {
            Self::new(self.map_at(0.) + step, self.zoom)
        }
    }

    fn for_view(self, current: f32, zoom: f32) -> Self {
        // Direct positioning can replace either axis independently.
        let origin = self.map_at(0.);
        if origin as f32 != current {
            Self::new(f64::from(current), zoom)
        } else if self.zoom != zoom {
            Self::new(origin, zoom)
        } else {
            self
        }
    }
}

#[derive(Default)]
pub(super) struct Input {
    frame_at: Option<Instant>,
    panned_before_redraw: Duration,
    pending_pan: Option<PanInput>,
    // Keep fractions smaller than the spacing between distant f32 map coordinates.
    pan_position: (Axis, Axis),
    pub(super) edge_armed: bool,
    pub(super) follow: Option<u32>,
}

#[derive(Clone, Copy)]
struct PanInput {
    sample: Instant,
    period: Duration,
    direction: (f32, f32),
    from_corner: bool,
}

struct CornerPan {
    position: (Axis, Axis),
    direction: (f32, f32),
    remaining: Duration,
}

impl CornerPan {
    fn continues(&self, before: (f32, f32), after: (f32, f32)) -> bool {
        // At the corner neither axis is free. The new input still sees the
        // previous draw's bounds, so either outward edge can continue the pan.
        if self.direction == (0., 0.) {
            after == (before.0, 0.) || after == (0., before.1)
        } else {
            after == self.direction
        }
    }
}

impl Input {
    // A drag or recentre replaces the old view. Only the current step
    // can move the camera from its new position.
    fn discard_pan_input(&mut self) {
        if let Some(pan) = self.pending_pan.take() {
            self.start_pan_at(pan.sample - pan.period);
        }
    }

    fn start_pan_at(&mut self, start: Instant) {
        if let Some(last) = &mut self.frame_at {
            *last = (*last).max(start);
        }
    }

    fn remaining(&self, now: Instant) -> Duration {
        let budget = MAX_FRAME.saturating_sub(self.panned_before_redraw);
        self.frame_at.map_or(Duration::ZERO, |last| {
            now.saturating_duration_since(last).min(budget)
        })
    }

    fn elapsed(&mut self, now: Instant) -> Duration {
        let elapsed = self.remaining(now);
        self.frame_at = Some(now);
        self.panned_before_redraw = Duration::ZERO;
        elapsed
    }

    pub(super) fn projection(&self, view: &View) -> (Axis, Axis) {
        (
            self.pan_position.0.for_view(view.cam_x, view.zoom),
            self.pan_position.1.for_view(view.cam_y, view.zoom),
        )
    }

    pub(super) fn screen_point(&self, view: &View, point: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.projection(view);
        (x.project(point.0) as f32, y.project(point.1) as f32)
    }

    pub(super) fn origin(&self, view: &View) -> (f64, f64) {
        let (x, y) = self.projection(view);
        (x.map_at(0.), y.map_at(0.))
    }

    fn set_axes(&mut self, view: &mut View, x: Axis, y: Axis) {
        self.pan_position = (x, y);
        view.cam_x = x.map_at(0.) as f32;
        view.cam_y = y.map_at(0.) as f32;
    }

    pub(super) fn reset_pan_position(&mut self, view: &View) {
        self.discard_pan_input();
        self.pan_position = (
            Axis::new(f64::from(view.cam_x), view.zoom),
            Axis::new(f64::from(view.cam_y), view.zoom),
        );
    }

    pub(super) fn drag(&mut self, view: &mut View, dx: f64, dy: f64) {
        self.discard_pan_input();
        let (mut x, mut y) = self.projection(view);
        x.drag += dx;
        y.drag += dy;
        self.set_axes(view, x, y);
    }

    fn pan(&mut self, view: &mut View, direction: (f32, f32), elapsed: Duration) {
        let (dx, dy) = (f64::from(direction.0), f64::from(direction.1));
        let length = dx.hypot(dy);
        if length > 0.0 && !elapsed.is_zero() {
            let step = SPEED * elapsed.as_secs_f64() / (f64::from(view.zoom) * length);
            let (x, y) = self.projection(view);
            self.set_axes(view, x.pan(dx * step), y.pan(dy * step));
            view.dirty = true;
        }
    }

    fn constrain(&mut self, view: &mut View, map: &yr_render::RenderedMap, viewport: (u32, u32)) {
        let (x, y) = self.projection(view);
        let (spare_x, spare_y) = view.scroll_space(map, viewport);
        let clamp = |axis: Axis, spare: f64| {
            let position = axis.map_at(0.);
            let bounded = if spare <= 0.0 {
                spare * 0.5
            } else {
                position.clamp(0.0, spare)
            };
            // Discard overscroll only on the blocked axis. The first
            // reverse step must move away from the edge immediately.
            if bounded == position {
                axis
            } else {
                Axis::new(bounded, view.zoom)
            }
        };
        let (next_x, next_y) = (clamp(x, spare_x), clamp(y, spare_y));
        self.set_axes(view, next_x, next_y);
        view.dirty |= x != next_x || y != next_y;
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

    fn can_pan(&self) -> bool {
        !self.menu.visible()
            && self.pointer.focused
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.outcome == Outcome::Ongoing)
    }

    fn scroll_rate(&self) -> f32 {
        (f32::from(self.menu.settings.scroll) + 1.0) / 4.0
    }

    // Zoom input ends edge scrolling even at a zoom limit. A held arrow
    // only needs its earlier steps applied when the scale changes.
    fn pan_before_zoom(&mut self, now: Instant, zoom: f32) {
        if !self.can_pan() {
            return;
        }
        let Some((sample, period)) = self
            .due_frame(now)
            .filter(|(sample, _)| *sample > self.next_frame)
        else {
            return;
        };
        let edge = self.edge_pan(self.camera_size());
        let direction = match edge {
            Some(direction) => direction,
            None if zoom != self.view.zoom => self.keyboard_pan(),
            None => return,
        };
        self.pan_missed_steps(sample, period, direction, edge.is_some());
    }

    // Input may have advanced the match while a redraw was queued. Carry
    // a held pan through the same steps, leaving new input for its own step.
    pub(super) fn pan_before_queued_redraw(&mut self) {
        let Some(mut pan) = self.camera.pending_pan else {
            return;
        };
        if !self.can_pan() || self.camera.follow.is_some() {
            return;
        }
        // A later pointer event can already belong to another display step.
        pan.sample = pan
            .sample
            .min(self.last_tick + self.order_elapsed + pan.period);
        self.resolve_pan_input(pan, true);
    }

    fn pan_missed_steps(
        &mut self,
        sample: Instant,
        period: Duration,
        direction: (f32, f32),
        edge: bool,
    ) {
        let elapsed = self.camera.remaining(sample);
        let missed = elapsed.saturating_sub(period);
        if missed.is_zero() || direction == (0., 0.) {
            return;
        }
        let size = self.camera_size();
        self.bound_camera(size);
        let corner = if edge {
            self.missed_corner_pan(size, direction, elapsed, period)
        } else {
            None
        };
        let remaining = if let Some(pan) = corner {
            let (x, y) = pan.position;
            self.camera.set_axes(&mut self.view, x, y);
            pan.remaining
        } else {
            let travel = missed.mul_f32(self.scroll_rate());
            self.camera.pan(&mut self.view, direction, travel);
            self.bound_camera(size);
            period
        };
        self.camera.frame_at = Some(sample - remaining);
        self.camera.panned_before_redraw += elapsed - remaining;
    }

    pub(super) fn zoom_camera(&mut self, zoom: f32) {
        self.zoom_camera_at(Instant::now(), zoom);
    }

    pub(super) fn zoom_camera_at(&mut self, now: Instant, zoom: f32) {
        self.finish_pan_input();
        let zoom = zoom.clamp(0.25, 4.0);
        self.pan_before_zoom(now, zoom);
        self.cancel_pointer_action();
        self.view.zoom = zoom;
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

    fn edge_pan(&self, size: (u32, u32)) -> Option<(f32, f32)> {
        let (direction, blocked) = self.edge_scroll(size)?;
        if blocked {
            return Some((0., 0.));
        }
        let (x, y) = direction.axes();
        Some((f32::from(x), f32::from(y)))
    }

    // Preview the skipped steps without moving the view. A corner can
    // become a straight edge before the next input reaches the window.
    fn missed_corner_pan(
        &self,
        size: (u32, u32),
        mut direction: (f32, f32),
        mut elapsed: Duration,
        period: Duration,
    ) -> Option<CornerPan> {
        if direction.0 == 0. || direction.1 == 0. || elapsed <= period {
            return None;
        }
        let requested = Direction::from_axes(direction.0 as i8, direction.1 as i8)?;
        let map = self.map.as_ref()?;
        let viewport = (size.0.saturating_sub(SIDEBAR_W), size.1);
        let mut view = View { ..self.view };
        let mut camera = Input {
            pan_position: self.camera.pan_position,
            ..Input::default()
        };
        // Keep a full current period for the redraw. When the 100 ms cap
        // ends inside a display period, the leftover belongs to the last
        // missed step rather than the zoomed redraw.
        elapsed -= period;
        let rate = self.scroll_rate();
        while !elapsed.is_zero() {
            let slice = elapsed.min(period);
            camera.pan(&mut view, direction, slice.mul_f32(rate));
            camera.constrain(&mut view, map, viewport);
            elapsed -= slice;
            let (x, y) = camera
                .available_scroll(&view, requested, map, viewport)
                .map(Direction::axes)
                .unwrap_or_default();
            direction = (f32::from(x), f32::from(y));
        }
        Some(CornerPan {
            position: camera.pan_position,
            direction,
            remaining: period,
        })
    }

    /// A new pan starts on the display step that received the input.
    /// Continuing in the same direction keeps the full elapsed time, even
    /// when an arrow key takes over from the edge.
    pub(super) fn pan_input_at(&mut self, now: Instant, input: impl FnOnce(&mut Self)) {
        let Some((sample, period)) = self
            .due_frame(now)
            .filter(|(sample, _)| *sample > self.next_frame && !self.menu.visible())
        else {
            input(self);
            return;
        };
        // Compare the direction at the start of the step with the final
        // input. A brief detour within the step never reached the screen.
        if let Some(pan) = &self.camera.pending_pan {
            if pan.sample == sample {
                input(self);
                return;
            }
            self.finish_pan_input();
        }
        let edge = self.edge_pan(self.camera_size());
        self.camera.pending_pan = Some(PanInput {
            sample,
            period,
            direction: edge.unwrap_or_else(|| self.keyboard_pan()),
            from_corner: edge.is_some_and(|(x, y)| x != 0. && y != 0.),
        });
        input(self);
    }

    fn finish_pan_input(&mut self) {
        if let Some(pan) = self.camera.pending_pan.take() {
            self.resolve_pan_input(pan, false);
        }
    }

    fn resolve_pan_input(&mut self, pan: PanInput, queued: bool) {
        let PanInput {
            sample,
            period,
            direction,
            from_corner,
        } = pan;
        let size = self.camera_size();
        let edge = self.edge_pan(size);
        let after = edge.unwrap_or_else(|| self.keyboard_pan());
        // Only a pointer in a corner can lose one axis during missed steps.
        // A diagonal held on the keyboard keeps both axes.
        if direction == after && (!from_corner || edge.is_some()) {
            if queued {
                self.pan_missed_steps(sample, period, direction, from_corner);
            }
            return;
        }
        if from_corner && after != (0., 0.) {
            let elapsed = self.camera.remaining(sample);
            if let Some(pan) = self
                .missed_corner_pan(size, direction, elapsed, period)
                .filter(|pan| pan.continues(direction, after))
            {
                let (x, y) = pan.position;
                self.camera.set_axes(&mut self.view, x, y);
                self.view.dirty = true;
                self.camera.frame_at = Some(sample - pan.remaining);
                self.camera.panned_before_redraw += elapsed - pan.remaining;
                return;
            }
        }
        // The final direction may still change before the scheduled sample.
        if !queued {
            self.camera.start_pan_at(sample - period);
        }
    }

    /// Shared redraw handler. A delayed frame never catches up with a large pan.
    pub(super) fn update_camera(&mut self, now: Instant, size: (u32, u32)) {
        self.finish_pan_input();
        let mut elapsed = self.camera.elapsed(now);
        self.bound_camera(size);
        if !self.can_pan() {
            self.camera.follow = None;
            return;
        }
        let speed = self.scroll_rate();
        let keyboard = self.keyboard_pan();
        let direction = if keyboard != (0.0, 0.0) {
            self.cancel_world_pointer_action();
            keyboard
        } else if let Some(mut direction) = self.edge_pan(size) {
            self.camera.follow = None;
            if let Some(pan) = self.missed_corner_pan(size, direction, elapsed, self.display_period)
            {
                let (x, y) = pan.position;
                self.camera.set_axes(&mut self.view, x, y);
                self.view.dirty = true;
                elapsed = pan.remaining;
                direction = pan.direction;
            }
            direction
        } else {
            (0.0, 0.0)
        };
        self.camera
            .pan(&mut self.view, direction, elapsed.mul_f32(speed));
        self.bound_camera(size);
        self.follow_camera(size);
    }
}

#[cfg(test)]
mod tests;
