//! Selection-only ground overlays, outside the object pick map.
use crate::order_feedback::draw_world_line;
use std::f32::consts::{SQRT_2, TAU};
use yr_app::selection::RangeIndicator;

const SECTORS: u32 = 96;
const COLOR: [u8; 4] = [80, 255, 144, 255];

pub(super) fn draw(
    frame: &mut [u8],
    size: (u32, u32),
    centre: (f32, f32),
    scale: f32,
    profile: RangeIndicator,
    tick: u64,
) {
    // The isometric basis maps a one-cell circle to these two semi-axes.
    // Use the selected structure's ground height for the whole indicator.
    let rx = 30.0 * SQRT_2 * scale * profile.radius_cells;
    let ry = rx * 0.5;
    let at = |n: u32, fraction: f32| {
        let angle = n as f32 * TAU / SECTORS as f32;
        let (sin, cos) = angle.sin_cos();
        (
            centre.0 + fraction * rx * cos,
            centre.1 + fraction * ry * sin,
        )
    };
    let radii: &[f32] = if profile.concentric {
        &[1.0, 0.5]
    } else {
        &[1.0]
    };
    for &radius in radii {
        let mut previous = at(0, radius);
        for n in 1..=SECTORS {
            let next = at(n % SECTORS, radius);
            draw_world_line(frame, size, previous, next, COLOR, None);
            previous = next;
        }
    }
    if !profile.concentric {
        let direction = ((tick / 4) % u64::from(SECTORS)) as u32;
        draw_world_line(frame, size, centre, at(direction, 1.0), COLOR, None);
    }
}
