use super::appearance::van_bank;
use crate::{blit_sprite, SpritePass};
use yr_render::sprites::{Sprite, SpriteCanvas, UnitAppearance};

const SIDE: u32 = 80;

fn padded(s: &Sprite) -> Sprite {
    let w = s.w + 2;
    let h = s.h + 2;
    let mut rgba = vec![0; (w * h * 4) as usize];
    for (y, row) in s.rgba.chunks_exact(s.w as usize * 4).enumerate() {
        let start = ((y + 1) * w as usize + 1) * 4;
        rgba[start..start + row.len()].copy_from_slice(row);
    }
    Sprite {
        w,
        h,
        rgba,
        ax: s.ax + 1,
        ay: s.ay + 1,
    }
}

#[derive(PartialEq)]
struct Draw {
    rgba: Vec<u8>,
    shadows: Vec<bool>,
    ids: Vec<u32>,
}

fn draw(canvas: SpriteCanvas<'_>, (x, y): (f32, f32), zoom: f32) -> Draw {
    let len = (SIDE * SIDE) as usize;
    let mut rgba = [124, 158, 138, 255].repeat(len);
    let mut shadows = vec![false; len];
    let mut ids = vec![0; len];
    for pass in [
        SpritePass::Shadow(&mut shadows),
        SpritePass::Object(&mut ids, 42, None),
    ] {
        blit_sprite(&mut rgba, SIDE, SIDE, canvas, x, y, zoom, pass);
    }
    Draw { rgba, shadows, ids }
}

#[test]
fn turning_vehicle_crop_preserves_body_shadow_and_pick_pixels() {
    let mut bank = van_bank();
    let unit = UnitAppearance {
        kind: "MTNK",
        passenger: Some("E1"),
        empty_rack: false,
        tilt: [0; 2],
        shadow_tilt: [0; 2],
        turret: None,
        charge: None,
    };
    let mut crops = std::collections::BTreeSet::new();
    let mut poses = Vec::new();
    let mut cases = 0;
    for step in 0..32 {
        let canvas = bank
            .unit_canvas_in_cell(unit, step * 8, [70, 130, 240], Default::default(), 7, None)
            .unwrap();
        let SpriteCanvas::Projected(s) = canvas else {
            panic!("expected a projected van")
        };
        crops.insert((s.ax, s.ay));
        let border = padded(s);
        for zoom in [1.1, 0.5, 1.0 / 1.1, 1.0, 1.5, 2.0] {
            for at in [(40., 40.), (0., 40.), (79., 40.), (40., 0.), (40., 79.)] {
                let tight = draw(canvas, at, zoom);
                let extra = draw(SpriteCanvas::Projected(&border), at, zoom);
                let detail = || {
                    format!(
                        "step {step} zoom {zoom} anchor {at:?} crop ({},{})",
                        s.ax, s.ay
                    )
                };
                assert!(tight.ids == extra.ids, "pick IDs at {}", detail());
                assert!(tight.shadows == extra.shadows, "shadow at {}", detail());
                assert!(tight.rgba == extra.rgba, "RGBA at {}", detail());
                if zoom == 1. {
                    assert!(
                        tight == draw(SpriteCanvas::Sheet(s), at, zoom),
                        "native {}",
                        detail()
                    );
                }
                if zoom == 1.1 && at == (40., 40.) {
                    assert!(tight.ids.contains(&42) && tight.shadows.contains(&true));
                    poses.push(tight.rgba);
                }
                cases += 1;
            }
        }
    }
    assert!(crops.len() > 1);
    assert!(
        poses[0] != poses[8],
        "a quarter turn must still change the body"
    );
    println!("{cases} matching crops, {} distinct offsets", crops.len());
}
