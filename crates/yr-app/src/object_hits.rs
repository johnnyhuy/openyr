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

// Allow for three drawables, callbacks in flight and a frame being drawn.
// Cap storage even if an occluded window stops reporting presentations.
const HISTORY: usize = 5;

#[derive(Default)]
struct Frame {
    number: u64,
    size: (u32, u32),
    camera: (Axis, Axis),
    ids: Vec<u32>,
    anchors: Vec<(u32, (f32, f32))>,
    captured: bool,
}

#[derive(Default)]
pub(super) struct ObjectHits {
    current: Frame,
    previous: VecDeque<Frame>,
    displayed: Arc<AtomicU64>,
    input: Option<usize>,
    #[cfg(any(test, target_os = "macos"))]
    submitted: u64,
}

#[cfg(any(test, target_os = "macos"))]
pub(super) struct Submission {
    number: u64,
    displayed: Arc<AtomicU64>,
}

#[cfg(any(test, target_os = "macos"))]
impl Submission {
    pub(super) fn presented(&self, time: f64) {
        // Metal reports zero for dropped drawables. Callbacks may arrive
        // out of order, but the FIFO swapchain displays frames in order.
        if time > 0. {
            self.displayed.fetch_max(self.number, Ordering::Relaxed);
        }
    }
}

impl ObjectHits {
    #[cfg(test)]
    pub(super) fn ids(&self) -> &[u32] {
        &self.current.ids
    }

    pub(super) fn begin(&mut self, size: (u32, u32), camera: (Axis, Axis)) -> &mut [u32] {
        if self.current.number != 0 {
            let shown = self.displayed.load(Ordering::Relaxed);
            let spare = if self.previous.front().is_some_and(|f| f.number < shown)
                || self.previous.len() == HISTORY
            {
                // Keep the visible map when pending frames are dropped.
                let index = usize::from(self.previous[0].number == shown);
                self.previous.remove(index).unwrap()
            } else {
                Frame::default()
            };
            self.previous
                .push_back(std::mem::replace(&mut self.current, spare));
        }
        let frame = &mut self.current;
        frame.number = 0;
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
        if self.current.number == 0 {
            self.remember_anchors(session);
            self.submitted += 1;
            self.current.number = self.submitted;
        }
        Submission {
            number: self.current.number,
            displayed: self.displayed.clone(),
        }
    }

    pub(super) fn render(&mut self, pixels: &pixels::Pixels<'_>, session: Option<&Session>) {
        #[cfg(target_os = "macos")]
        if let Some(session) = session {
            if !metal::render(pixels, self.submission(session)) {
                self.current.number = 0;
                self.previous.clear();
            }
            return;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = session;
        let _ = pixels.render();
    }

    // Pin one frame for the whole input event. A presentation during
    // order resolution must not mix a different camera into the same hit.
    fn begin_input(&mut self) {
        let shown = self.displayed.load(Ordering::Relaxed);
        self.input = self
            .previous
            .iter()
            .chain([&self.current])
            .position(|frame| shown != 0 && frame.number == shown);
    }

    fn frame(&self) -> &Frame {
        self.input
            .and_then(|i| self.previous.get(i))
            .unwrap_or(&self.current)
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

    pub(super) fn at(&self, app: &App, (x, y): (f64, f64)) -> Option<u32> {
        let frame = self.frame();
        if !self.matches_view(app)
            || !(0.0..f64::from(frame.size.0)).contains(&x)
            || !(0.0..f64::from(frame.size.1)).contains(&y)
        {
            return None;
        }
        let id = frame.ids[y as usize * frame.size.0 as usize + x as usize];
        (id != 0).then_some(id)
    }
}

impl App {
    pub(super) fn displayed_input(&mut self, event: impl FnOnce(&mut Self)) {
        self.object_hits.get_mut().begin_input();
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
