//! Metal can report a display change after the button goes down. Resolve
//! the click on release, when more of the presentation times are available.
use super::{Frame, Input, ObjectHits};
use crate::selection_box::SLOP;

pub(super) struct Press {
    at: f64,
    delivered: f64,
    candidates: Vec<Frame>,
}

impl Frame {
    // A click can drift by a few pixels. A larger motion becomes a drag.
    // Save just this square so a long press never pins a full-size ID map.
    fn around(&self, (x, y): (u32, u32)) -> Self {
        let left = x.saturating_sub(SLOP);
        let top = y.saturating_sub(SLOP);
        let right = x.saturating_add(SLOP + 1).min(self.size.0);
        let bottom = y.saturating_add(SLOP + 1).min(self.size.1);
        let stride = (right - left) as usize;
        let mut ids = Vec::with_capacity(stride * (bottom - top) as usize);
        for row in top..bottom {
            let offset = row as usize * self.stride + left as usize;
            ids.extend_from_slice(&self.ids[offset..offset + stride]);
        }
        Self {
            report: self.report.clone(),
            size: self.size,
            camera: self.camera,
            origin: (left, top),
            stride,
            ids,
            anchors: self.anchors.clone(),
            captured: self.captured,
        }
    }
}

impl ObjectHits {
    pub(crate) fn remember_press(&mut self, (x, y): (f64, f64), at: f64, delivered: f64) {
        self.press = None;
        if at <= 0. || self.current.report.is_none() {
            return;
        }
        let point = (x as u32, y as u32);
        let candidates = self
            .previous
            .iter()
            .chain([&self.current])
            .filter(|f| point.0 < f.size.0 && point.1 < f.size.1)
            .map(|f| f.around(point))
            .collect();
        self.press = Some(Press {
            at,
            delivered,
            candidates,
        });
    }

    pub(crate) fn resolve_press(&mut self) {
        let Some(mut press) = self.press.take() else {
            return;
        };
        #[cfg(any(test, target_os = "macos"))]
        super::pending_drawables::read_presented_times();
        // If the native press predates our retained maps, fall back to
        // the frame at delivery. A later redraw can already be visible.
        let visible = |at| {
            press
                .candidates
                .iter()
                .rposition(|f| f.presented_at().is_some_and(|t| t <= at))
        };
        if let Some(i) = visible(press.at).or_else(|| visible(press.delivered)) {
            self.input = Some(Input::Click(press.candidates.swap_remove(i)));
        }
    }

    pub(crate) fn cancel_press(&mut self) {
        self.press = None;
    }
}
