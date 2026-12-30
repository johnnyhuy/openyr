//! A frame's body pixels, ground anchors and projection travel together.
use super::{camera::Axis, App};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use yr_app::{
    interaction::{PointerHit, UnitPositions},
    session::Session,
};

#[cfg(target_os = "macos")]
pub(super) mod metal;
#[cfg(any(test, target_os = "macos"))]
pub(super) mod pending_drawables;
mod press;

pub(super) enum ClickCheck {
    IfReady,
    BeforeInputOrTick,
}

// The longest queued presses measured in #1645 waited eight draws.
const HISTORY: usize = 8;

#[derive(Default)]
struct Frame {
    report: Option<Submission>,
    size: (u32, u32),
    camera: (Axis, Axis),
    origin: (u32, u32),
    stride: usize,
    ids: Vec<u32>,
    anchors: Vec<(u32, (f32, f32))>,
    captured: bool,
}

#[derive(Default)]
pub(super) struct ObjectHits {
    current: Frame,
    previous: VecDeque<Frame>,
    input: Option<Input>,
    press: Option<press::Press>,
}

enum Input {
    Draw(usize),
    Click(Frame),
}

// Keep a report with its own drawable. A newer callback can arrive first.
#[derive(Clone)]
pub(super) struct Submission(Arc<AtomicU64>);

impl Default for Submission {
    fn default() -> Self {
        Self(Arc::new(AtomicU64::new(f64::INFINITY.to_bits())))
    }
}

impl Submission {
    fn presented_at(&self) -> Option<f64> {
        let time = f64::from_bits(self.0.load(Ordering::Relaxed));
        time.is_finite().then_some(time)
    }

    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn presented(&self, time: f64) {
        if time.is_finite() && time > 0. {
            // A redraw can present the same map again. Positive finite
            // times sort in the same order as their unsigned bits.
            self.0.fetch_min(time.to_bits(), Ordering::Relaxed);
        }
    }
}

impl Frame {
    fn body_at(&self, (x, y): (f64, f64)) -> Option<u32> {
        if !(0.0..f64::from(self.size.0)).contains(&x)
            || !(0.0..f64::from(self.size.1)).contains(&y)
        {
            return None;
        }
        let x = (x as u32).checked_sub(self.origin.0)? as usize;
        let y = (y as u32).checked_sub(self.origin.1)? as usize;
        if x >= self.stride {
            return None;
        }
        let id = *self.ids.get(y * self.stride + x)?;
        (id != 0).then_some(id)
    }

    fn presented_at(&self) -> Option<f64> {
        self.report.as_ref()?.presented_at()
    }
}

impl ObjectHits {
    #[cfg(test)]
    pub(super) fn ids(&self) -> &[u32] {
        &self.current.ids
    }

    pub(super) fn begin(&mut self, size: (u32, u32), camera: (Axis, Axis)) -> &mut [u32] {
        if self.current.report.is_some() {
            let spare = if self.previous.len() == HISTORY {
                // Keep the visible map when pending frames are dropped.
                let index = usize::from(self.displayed() == Some(0));
                self.previous.remove(index).unwrap()
            } else {
                Frame::default()
            };
            self.previous
                .push_back(std::mem::replace(&mut self.current, spare));
        }
        let frame = &mut self.current;
        frame.report = None;
        frame.stride = size.0 as usize;
        frame.size = size;
        frame.camera = camera;
        frame.captured = false;
        frame.ids.clear();
        frame.ids.resize(size.0 as usize * size.1 as usize, 0);
        &mut frame.ids
    }

    pub(super) fn remember_anchors(&mut self, session: &Session) {
        let frame = &mut self.current;
        if frame.ids.is_empty() || frame.captured {
            return;
        }
        let sight = session.sight();
        frame.anchors.clear();
        frame.anchors.extend(
            session
                .sim
                .units()
                .iter()
                .filter(|u| u.hp > 0 && sight.unit(u))
                .map(|u| (u.id, session.animations.pose(u).0)),
        );
        frame.captured = true;
    }

    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn submission(&mut self, session: &Session) -> Submission {
        self.remember_anchors(session);
        self.current.report.get_or_insert_default().clone()
    }

    pub(super) fn render(&mut self, pixels: &pixels::Pixels<'_>, session: Option<&Session>) {
        #[cfg(target_os = "macos")]
        if let Some(session) = session {
            if !metal::render(pixels, self.submission(session)) {
                self.current.report = None;
                // A completed gesture owns its saved press maps even if
                // submission of a subsequent redraw fails.
                if self.released_point().is_none() {
                    self.press = None;
                }
                self.previous.clear();
            }
            return;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = session;
        let _ = pixels.render();
    }

    // FIFO presentation order is independent of callback arrival order.
    fn displayed(&self) -> Option<usize> {
        self.displayed_at(f64::INFINITY)
    }

    fn displayed_at(&self, at: f64) -> Option<usize> {
        let visible = |frame: &Frame| frame.presented_at().is_some_and(|time| time <= at);
        if visible(&self.current) {
            Some(self.previous.len())
        } else {
            self.previous.iter().rposition(visible)
        }
    }

    pub(super) fn use_press_frame(&mut self, at: f64, delivered: f64) {
        #[cfg(any(test, target_os = "macos"))]
        pending_drawables::read_presented_times();
        if let Some(index) = self
            .displayed_at(at)
            .or_else(|| self.displayed_at(delivered))
        {
            self.input = Some(Input::Draw(index));
        }
    }

    fn frame(&self) -> &Frame {
        match &self.input {
            Some(Input::Click(pick)) => pick,
            Some(Input::Draw(i)) => self.previous.get(*i).unwrap_or(&self.current),
            None => &self.current,
        }
    }

    fn matches_view(&self, app: &App) -> bool {
        let frame = self.frame();
        frame.size == app.camera_size()
            && (self.input.is_some() || frame.camera == app.camera.projection(&app.view))
    }

    pub(super) fn positions<'a>(&'a self, app: &App, session: &'a Session) -> UnitPositions<'a> {
        let frame = self.frame();
        if frame.captured && self.matches_view(app) {
            UnitPositions::Drawn(&frame.anchors)
        } else {
            UnitPositions::Animated(&session.animations)
        }
    }

    pub(super) fn at(&self, app: &App, point: (f64, f64)) -> Option<u32> {
        if !self.matches_view(app) {
            return None;
        }
        self.frame().body_at(point)
    }
}

impl App {
    pub(super) fn displayed_input(&mut self, event: impl FnOnce(&mut Self)) {
        // Use one camera throughout an event, even during catch-up.
        let hits = self.object_hits.get_mut();
        hits.input = hits.displayed().map(Input::Draw);
        event(self);
        self.object_hits.get_mut().input = None;
    }

    pub(super) fn input_projection(&self) -> (Axis, Axis) {
        let hits = self.object_hits.borrow();
        if hits.input.is_some() && hits.matches_view(self) {
            hits.frame().camera
        } else {
            self.camera.projection(&self.view)
        }
    }

    pub(super) fn order_point(&self, pos: (f64, f64)) -> Option<PointerHit> {
        let body = self.object_hits.borrow().at(self, pos);
        if let Some(ground) = body.and_then(|id| self.foundation_point(id)) {
            return Some(ground.into());
        }
        // Keep the real ground destination for services and attack-move.
        // The order resolver rechecks the painted ID against live units and sight.
        let ground = self
            .window_to_cell(pos)
            .filter(|(x, y)| x.is_finite() && y.is_finite())?;
        Some(PointerHit { ground, unit: body })
    }

    #[cfg(test)]
    pub(super) fn building_point(&self, pos: (f64, f64)) -> Option<(f32, f32)> {
        self.foundation_point(self.object_hits.borrow().at(self, pos)?)
    }

    /// Route a roof hit through a currently visible foundation cell.
    fn foundation_point(&self, id: u32) -> Option<(f32, f32)> {
        let session = self.session.as_ref()?;
        let buildings = session.sim.buildings();
        let b = &buildings[buildings.binary_search_by_key(&id, |b| b.id).ok()?];
        let sight = session.sight();
        if b.hp <= 0 || !sight.building(b) {
            return None;
        }
        for dy in 0..b.size.1 {
            for dx in 0..b.size.0 {
                let x = i32::from(b.cell.0) + i32::from(dx);
                let y = i32::from(b.cell.1) + i32::from(dy);
                if sight.cell(x, y) {
                    return Some((x as f32 + 0.5, y as f32 + 0.5));
                }
            }
        }
        None
    }
}
