//! Window visibility and bounded logical framebuffer sizes.
use super::*;

pub(super) fn frame_for_surface(physical: (u32, u32), scale: f64) -> Option<(u32, u32)> {
    if physical.0 == 0 || physical.1 == 0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let axis = |pixels: u32, maximum: u32| {
        ((f64::from(pixels) / scale).floor() as u32).clamp(1, pixels.min(maximum))
    };
    Some((axis(physical.0, WIN_W), axis(physical.1, WIN_H)))
}

impl App {
    pub(super) fn can_redraw(&self) -> bool {
        self.surface_ready && !self.occluded
    }

    pub(super) fn request_redraw(&self) {
        if self.can_redraw() {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    pub(super) fn set_occluded(&mut self, occluded: bool) {
        if self.occluded == occluded {
            return;
        }
        self.occluded = occluded;
        if !occluded {
            // The match and menu clocks keep running while covered.
            self.view.dirty = true;
            self.request_redraw();
        }
    }

    pub(super) fn resize_window(&mut self, physical: (u32, u32), scale: f64) -> Result<(), String> {
        self.surface_ready = false;
        self.object_hits = Default::default();
        self.order_feedback.clear();
        self.invalidate_pointer();
        let Some(frame) = frame_for_surface(physical, scale) else {
            return Ok(());
        };
        if let Some(pixels) = &mut self.pixels {
            pixels
                .resize_surface(physical.0, physical.1)
                .map_err(|e| e.to_string())?;
            if (pixels.texture().width(), pixels.texture().height()) != frame {
                pixels
                    .resize_buffer(frame.0, frame.1)
                    .map_err(|e| e.to_string())?;
            }
        }
        self.frame_size = frame;
        self.surface_ready = true;
        self.view.dirty = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
