use super::*;

// Shift the view, then crop away the extra margin. The same visible
// pixels should have the same colours and click targets in both draws.
fn edge_pan(projected: bool, zoom: f32, at: (f64, f64)) {
    let (mut app, id) = timed_route(120);
    app.selected.clear();
    app.pending.clear();
    app.pointer.inside = false;
    if !projected {
        app.sprites = Some(std::cell::RefCell::new(shuttle_bank()));
    }
    let map = app.map.as_ref().unwrap();
    let (x, y) = map.cell_to_px(14.5, 19.5);
    app.view.zoom = zoom;
    let mut terrain = crate::terrain_frame::TerrainFrame::default();
    let mut frame = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    let mut crop = |pad: usize, step: f64| {
        app.view.cam_x = x;
        app.view.cam_y = y;
        app.camera.reset_pan_position(&app.view);
        let offset = pad as f64 + step;
        app.camera.drag(&mut app.view, at.0 + offset, at.1 + offset);
        app.draw_frame(&mut frame, SIZE.0, SIZE.1, app.last_tick, &mut terrain);
        let hits = app.object_hits.borrow();
        let mut pixels = Vec::with_capacity(64 * 64);
        for row in pad..pad + 64 {
            let start = row * SIZE.0 as usize + pad;
            for i in start..start + 64 {
                pixels.push((frame.as_chunks::<4>().0[i], hits.ids()[i]));
            }
        }
        assert!(pixels.iter().any(|&(_, hit)| hit == id));
        pixels
    };

    for step in [-1., -0.25, 0., 0.25, 1., 0., -1.] {
        let visible = crop(0, step);
        let padded = crop(64, step);
        for (i, (pixel, expected)) in visible.iter().zip(padded).enumerate() {
            assert_eq!(
                *pixel,
                expected,
                "zoom {zoom} at {at:?} step {step}, pixel ({}, {})",
                i % 64,
                i / 64
            );
        }
    }
}

#[test]
fn shuttle_colour_and_picking_follow_the_camera_across_the_sheet_edge() {
    // A 21 by 13 sheet has offsets (10, 6). Both scale to half pixels.
    edge_pan(false, 1.25, (12., 7.));
    edge_pan(false, 1.25, (12., 32.));
    edge_pan(false, 1.25, (32., 7.));
    edge_pan(false, 1., (10., 6.));
}

#[test]
fn projected_vehicle_follows_the_camera_as_the_pivot_leaves_the_viewport() {
    for zoom in [1.5, 1.] {
        edge_pan(true, zoom, (-0.5, 32.));
        edge_pan(true, zoom, (32., -0.5));
    }
}
