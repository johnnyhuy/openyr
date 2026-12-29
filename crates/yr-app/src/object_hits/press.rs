//! Metal can report a display change after the button goes down. Resolve
//! the click on release or before the next input or simulation tick.
use super::{App, ClickCheck, Frame, Input, ObjectHits};
use crate::selection_box::SLOP;

pub(super) struct Press {
    at: f64,
    delivered: f64,
    candidates: Vec<Frame>,
    released: Option<(f64, f64)>,
}

impl Press {
    fn visible(&self, at: f64) -> Option<usize> {
        self.candidates
            .iter()
            .rposition(|f| f.presented_at().is_some_and(|t| t <= at))
    }

    #[cfg(any(test, target_os = "macos"))]
    fn pending_target(&self, app: &App, point: (f64, f64)) -> bool {
        let visible = self.visible(self.at);
        // The oldest retained frame can still be pending. Compare it with
        // the delivery fallback that would otherwise receive this click.
        let hits = app.object_hits.borrow();
        let shown = visible
            .or_else(|| self.visible(self.delivered))
            .map_or_else(|| hits.frame(), |index| &self.candidates[index]);
        let body = shown.body_at(point);
        let mut ground = None;
        let start = visible.map_or(0, |index| index + 1);
        for frame in &self.candidates[start..] {
            if frame
                .report
                .as_ref()
                .is_some_and(|report| super::pending_drawables::pending_at(report, self.at))
            {
                if frame.body_at(point) != body {
                    return true;
                }
                // A pan can change the ground cell. A moving unit can
                // also enter or leave it without covering this pixel.
                if body.is_none() || app.attack_move_requested() {
                    let before = ground.get_or_insert_with(|| shown.ground_target(app, point));
                    if *before != frame.ground_target(app, point) {
                        return true;
                    }
                }
            }
            // A report after the press rules out later maps. Check this
            // map first because a repeat can report before its first draw.
            if frame.presented_at().is_some() {
                break;
            }
        }
        false
    }

    #[cfg(not(any(test, target_os = "macos")))]
    fn pending_target(&self, _app: &App, _point: (f64, f64)) -> bool {
        false
    }
}

#[cfg(any(test, target_os = "macos"))]
#[derive(PartialEq)]
enum GroundTarget {
    Friendly(u32),
    Cell {
        cell: (i32, i32),
        enemy: Option<u32>,
    },
}

impl Frame {
    #[cfg(any(test, target_os = "macos"))]
    fn ground_target(&self, app: &App, point: (f64, f64)) -> Option<GroundTarget> {
        let ground = app.map_to_cell(App::map_point(self.camera, point))?;
        let sight = app.session.as_ref()?.sight();
        let positions = super::UnitPositions::Drawn(&self.anchors);
        if !app.attack_move_requested() {
            if let Some(id) = positions.nearest_in_cell(sight, ground, true) {
                return Some(GroundTarget::Friendly(id));
            }
        }
        Some(GroundTarget::Cell {
            cell: (ground.0.floor() as i32, ground.1.floor() as i32),
            enemy: positions.nearest_in_cell(sight, ground, false),
        })
    }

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

    pub(crate) fn cancel_press(&mut self) {
        self.press = None;
    }
}

impl App {
    /// Return false while a drawable can still change this click.
    pub(crate) fn resolve_press(&mut self, point: (f64, f64), check: ClickCheck) -> bool {
        let Some(mut press) = self.object_hits.get_mut().press.take() else {
            return true;
        };
        #[cfg(any(test, target_os = "macos"))]
        super::pending_drawables::read_presented_times();
        if matches!(check, ClickCheck::IfReady) && press.pending_target(self, point) {
            press.released = Some(point);
            self.object_hits.get_mut().press = Some(press);
            return false;
        }
        // If the native press predates our retained maps, fall back to
        // the frame at delivery. A later redraw can already be visible.
        if let Some(i) = press
            .visible(press.at)
            .or_else(|| press.visible(press.delivered))
        {
            self.object_hits.get_mut().input = Some(Input::Click(press.candidates.swap_remove(i)));
        }
        true
    }
}
