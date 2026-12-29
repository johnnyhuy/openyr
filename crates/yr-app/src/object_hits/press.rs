//! Metal can report a display change after the button goes down. Resolve
//! the click on release or before the next input or simulation tick.
use super::{ClickCheck, Frame, Input, ObjectHits};
use crate::selection_box::SLOP;

pub(super) struct Press {
    at: f64,
    delivered: f64,
    candidates: Vec<Frame>,
    released: Option<(f64, f64)>,
}

impl Press {
    #[cfg(any(test, target_os = "macos"))]
    fn pending_edge(&self, point: (f64, f64)) -> bool {
        let Some((index, time)) = self
            .candidates
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, f)| f.presented_at().map(|t| (i, t)))
        else {
            return false;
        };
        // A later presentation already brackets the press. A drawable
        // acquired after button down cannot have been visible either.
        if time > self.at {
            return false;
        }
        let body = self.candidates[index].body_at(point);
        self.candidates[index + 1..].iter().any(|f| {
            f.body_at(point) != body
                && f.report
                    .as_ref()
                    .is_some_and(|report| super::pending_drawables::pending_at(report, self.at))
        })
    }

    #[cfg(not(any(test, target_os = "macos")))]
    fn pending_edge(&self, _point: (f64, f64)) -> bool {
        false
    }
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
            released: None,
        });
    }

    pub(crate) fn released_point(&self) -> Option<(f64, f64)> {
        self.press.as_ref()?.released
    }

    /// Return false while a drawable can still change this click.
    pub(crate) fn resolve_press(&mut self, point: (f64, f64), check: ClickCheck) -> bool {
        let Some(mut press) = self.press.take() else {
            return true;
        };
        #[cfg(any(test, target_os = "macos"))]
        super::pending_drawables::read_presented_times();
        if matches!(check, ClickCheck::IfReady) && press.pending_edge(point) {
            press.released = Some(point);
            self.press = Some(press);
            return false;
        }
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
        true
    }

    pub(crate) fn cancel_press(&mut self) {
        self.press = None;
    }
}
