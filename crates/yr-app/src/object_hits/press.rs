//! Metal can report a display change after the button goes down. Resolve
//! building orders on press and other clicks on release. A disputed
//! target can wait until the next input or simulation tick.
use super::{App, Click, ClickCheck, Frame, Input, ObjectHits};
use crate::selection_box::SLOP;

pub(super) struct Press {
    at: f64,
    delivered: f64,
    candidates: Vec<Frame>,
    pending: Option<Click>,
}

impl Press {
    fn visible(&self, at: f64) -> Option<usize> {
        self.candidates
            .iter()
            .rposition(|f| f.presented_at().is_some_and(|t| t <= at))
    }

    fn fallback(&self, click: Click) -> Option<usize> {
        self.visible(self.delivered).or_else(|| match click {
            Click::Release(_) => None,
            // With no report at all, keep the draw that was current
            // at button down. A newer redraw cannot redirect this order.
            Click::Service(..) | Click::Place(..) | Click::Power(..) => {
                self.candidates.len().checked_sub(1)
            }
        })
    }

    #[cfg(any(test, target_os = "macos"))]
    fn pending_target(&self, app: &App, click: Click) -> bool {
        let visible = self.visible(self.at);
        // The oldest retained frame can still be pending. Compare it with
        // the delivery fallback that would otherwise receive this click.
        let hits = app.object_hits.borrow();
        let shown = visible
            .or_else(|| self.fallback(click))
            .map_or_else(|| hits.frame(), |index| &self.candidates[index]);
        let mut target = None;
        let start = visible.map_or(0, |index| index + 1);
        for frame in &self.candidates[start..] {
            if frame
                .report
                .as_ref()
                .is_some_and(|report| super::pending_drawables::pending_at(report, self.at))
            {
                let before = target.get_or_insert_with(|| shown.click_target(app, click));
                if *before != frame.click_target(app, click) {
                    return true;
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
    fn pending_target(&self, _app: &App, _click: Click) -> bool {
        false
    }
}

#[cfg(any(test, target_os = "macos"))]
#[derive(PartialEq)]
enum GroundTarget {
    Building(u32),
    Site((u16, u16)),
    Friendly(u32),
    Cell {
        cell: (i32, i32),
        enemy: Option<u32>,
    },
}

impl Frame {
    #[cfg(any(test, target_os = "macos"))]
    fn click_target(&self, app: &App, click: Click) -> (Option<u32>, Option<GroundTarget>) {
        // A normal click on a painted unit needs only its ID. Attack
        // moves also need the cell. Services and placement use their
        // own building or site, regardless of units passing the pixel.
        let body = match click {
            Click::Release(point) => self.body_at(point),
            _ => None,
        };
        if body.is_some() && !app.attack_move_requested() {
            return (body, None);
        }
        (body, self.ground_target(app, click))
    }

    #[cfg(any(test, target_os = "macos"))]
    fn ground_target(&self, app: &App, click: Click) -> Option<GroundTarget> {
        let session = app.session.as_ref()?;
        let ground_at = |point| app.map_to_cell(App::map_point(self.camera, point));
        let cell = |(x, y): (f32, f32)| (x.floor() as i32, y.floor() as i32);
        let building_at = |point| {
            self.body_at(point)
                .and_then(|id| app.foundation_point(id))
                .or_else(|| ground_at(point))
        };
        let ground = match click {
            Click::Service(point, mode) => {
                return mode
                    .target(session, cell(building_at(point)?))
                    .map(GroundTarget::Building);
            }
            Click::Power(point, power) => {
                return crate::power_site(session, power, building_at(point)?)
                    .map(GroundTarget::Site);
            }
            Click::Place(point, slot) => {
                return session
                    .placement_origin(slot, cell(ground_at(point)?))
                    .map(GroundTarget::Site);
            }
            Click::Release(point) => ground_at(point)?,
        };
        let sight = session.sight();
        let positions = super::UnitPositions::Drawn(&self.anchors);
        if !app.attack_move_requested() {
            if let Some(id) = positions.nearest_in_cell(sight, ground, true) {
                return Some(GroundTarget::Friendly(id));
            }
        }
        Some(GroundTarget::Cell {
            cell: cell(ground),
            enemy: positions.nearest_in_cell(sight, ground, false),
        })
    }

    // A click can drift by a few pixels. A larger motion becomes a drag.
    // Save just this square so a long press never pins a full-size ID map.
    fn around(&self, (x, y): (u32, u32), building: bool) -> Self {
        // Building orders are fixed at button down. They never need
        // neighbouring pixels or the positions of moving units.
        let radius = if building { 0 } else { SLOP };
        let left = x.saturating_sub(radius);
        let top = y.saturating_sub(radius);
        let right = x.saturating_add(radius + 1).min(self.size.0);
        let bottom = y.saturating_add(radius + 1).min(self.size.1);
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
            anchors: if building {
                Vec::new()
            } else {
                self.anchors.clone()
            },
            captured: self.captured && !building,
        }
    }
}

impl ObjectHits {
    pub(crate) fn remember_press(
        &mut self,
        (x, y): (f64, f64),
        at: f64,
        delivered: f64,
        building: bool,
    ) {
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
            .map(|f| f.around(point, building))
            .collect();
        self.press = Some(Press {
            at,
            delivered,
            candidates,
            pending: None,
        });
    }

    pub(crate) fn pending_click(&self) -> Option<Click> {
        self.press.as_ref()?.pending
    }

    #[cfg(test)]
    pub(crate) fn released_point(&self) -> Option<(f64, f64)> {
        match self.pending_click()? {
            Click::Release(point) => Some(point),
            _ => None,
        }
    }

    pub(crate) fn cancel_press(&mut self) {
        self.press = None;
    }
}

impl App {
    /// Return false while a drawable can still change this click.
    pub(crate) fn resolve_press(&mut self, click: Click, check: ClickCheck) -> bool {
        let Some(mut press) = self.object_hits.get_mut().press.take() else {
            return true;
        };
        #[cfg(any(test, target_os = "macos"))]
        super::pending_drawables::read_presented_times();
        if matches!(check, ClickCheck::IfReady) && press.pending_target(self, click) {
            press.pending = Some(click);
            self.object_hits.get_mut().press = Some(press);
            return false;
        }
        // If the native press predates our retained maps, fall back to
        // the frame at delivery. A later redraw can already be visible.
        if let Some(i) = press.visible(press.at).or_else(|| press.fallback(click)) {
            self.object_hits.get_mut().input = Some(Input::Click(press.candidates.swap_remove(i)));
        }
        true
    }
}
