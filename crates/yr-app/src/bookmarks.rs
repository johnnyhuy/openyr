//! F1 to F4 go to a place on the map and Ctrl with them stores it. The places
//! belong to the player at the screen, so a save does not hold them.
use super::*;

#[derive(Default)]
pub(super) struct Bookmarks([Option<(f32, f32)>; 4]);

fn slot(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::F1 => Some(0),
        KeyCode::F2 => Some(1),
        KeyCode::F3 => Some(2),
        KeyCode::F4 => Some(3),
        _ => None,
    }
}

impl App {
    /// Whether the keys of a running match may move the camera now.
    fn can_navigate(&self, repeat: bool) -> bool {
        !repeat
            && self.pointer.focused
            && self.map.is_some()
            && (self.session.as_ref()).is_some_and(|s| s.outcome == Outcome::Ongoing)
    }

    pub(super) fn bookmark_key(&mut self, code: KeyCode, repeat: bool, now: Instant) -> bool {
        let Some(index) = slot(code) else {
            return false;
        };
        if !self.can_navigate(repeat) || self.shift {
            return true;
        }
        let size = self.camera_size();
        // The middle of the view, so that a zoom in between does not matter.
        let half = |zoom: f32| {
            let width = size.0.saturating_sub(SIDEBAR_W) as f32;
            (width / (2.0 * zoom), size.1 as f32 / (2.0 * zoom))
        };
        let (dx, dy) = half(self.view.zoom);
        self.groups.interrupt();
        let text = if self.control {
            self.bookmarks.0[index] = Some((self.view.cam_x + dx, self.view.cam_y + dy));
            format!("View {} stored", index + 1)
        } else if let Some((x, y)) = self.bookmarks.0[index] {
            self.cancel_pointer_action();
            self.camera.follow = None;
            (self.view.cam_x, self.view.cam_y) = (x - dx, y - dy);
            self.camera.reset_pan_position(&self.view);
            self.bound_camera(size);
            format!("View {}", index + 1)
        } else {
            format!("View {} is empty", index + 1)
        };
        self.order_feedback.loaded(text, now);
        self.view.dirty = true;
        true
    }

    /// Space shows what the radar marked last, and then what came before.
    pub(super) fn radar_mark_key(&mut self, code: KeyCode, repeat: bool, now: Instant) -> bool {
        if code != KeyCode::Space || self.shift || self.control {
            return false;
        }
        if !self.can_navigate(repeat) {
            return true;
        }
        self.groups.interrupt();
        match (self.session.as_mut()).and_then(|s| s.radar.next_mark()) {
            Some(cell) => {
                self.cancel_pointer_action();
                let size = self.camera_size();
                self.center_world_at(cell, (size.0.saturating_sub(SIDEBAR_W), size.1));
                self.bound_camera(size);
            }
            None => (self.order_feedback).loaded("No radar events".into(), now),
        }
        self.view.dirty = true;
        true
    }
}
