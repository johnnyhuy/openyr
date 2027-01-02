//! Ground projection shared by map objects and cached vehicle sprites.
use super::{model_point, pose, Projection, VoxelModel, MAX_SPRITE_SIDE};

impl VoxelModel {
    /// The shadow follows one posed limb of the main model. Separate
    /// attachments do not extend it. See the measurements in docs/formats/vxl.md.
    pub(crate) fn shadow_pixels(
        &self,
        facing: u16,
        frames: &[usize],
        index: Option<usize>,
        tilt: [i8; 2],
    ) -> impl Iterator<Item = [i32; 2]> + Clone + '_ {
        let projection = Projection::new(facing);
        let source = index.and_then(|index| {
            let body = self.parts.first()?;
            let limb = body.vxl.limbs.get(index)?;
            let transform = pose(body, limb, frames.first().copied().unwrap_or(0))?;
            Some((limb, transform))
        });
        source.into_iter().flat_map(move |(limb, transform)| {
            limb.voxels.iter().filter_map(move |voxel| {
                if voxel.color == 0 {
                    return None;
                }
                let [x, y, z] = model_point(limb, &transform, voxel)?;
                let pixel = if tilt == [0; 2] {
                    let [u, v, _] = projection.apply([x, y, 0.]);
                    // The light direction stays fixed on screen as the unit turns.
                    [(u + z * 0.25).floor() + 1., v.floor()]
                } else {
                    // Cast the sun offset along the sloped ground plane so the
                    // shadow stays on the slope for both leaning and hover hulls.
                    let shift = z * 0.25 * std::f32::consts::FRAC_1_SQRT_2;
                    let dx = shift * (projection.cos - projection.sin);
                    let dy = -shift * (projection.cos + projection.sin);
                    let ground = super::lean(tilt, projection)([x + dx, y + dy, 0.]);
                    let [u, v, _] = projection.apply(ground);
                    [u.floor() + 1., v.floor()]
                };
                pixel
                    .iter()
                    .all(|n| n.abs() < MAX_SPRITE_SIDE)
                    .then(|| pixel.map(|n| n as i32))
            })
        })
    }
}

/// In the preview, bodies and shadows share one raster in painter order.
/// Keep the previous scenery layering wherever no vehicle is involved.
#[derive(Default)]
pub(crate) struct VehicleCoverage {
    // Each pair covers 64 pixels. The first mask records any object and
    // the second records vehicle bodies and their visible shadows.
    words: Vec<(u64, u64)>,
}

impl VehicleCoverage {
    pub(crate) fn reserve(&mut self, pixels: usize) -> Result<(), String> {
        let count = pixels.div_ceil(64);
        self.words
            .try_reserve_exact(count)
            .map_err(|e| format!("cannot allocate vehicle coverage: {e}"))?;
        self.words.resize(count, (0, 0));
        Ok(())
    }

    pub(crate) fn vehicle_body(&mut self, pixel: usize) {
        if let Some((objects, vehicles)) = self.words.get_mut(pixel / 64) {
            let bit = 1 << (pixel % 64);
            *objects |= bit;
            *vehicles |= bit;
        }
    }

    pub(crate) fn vehicle_shadow(&mut self, pixel: usize) -> bool {
        if self.words[pixel / 64].0 & (1 << (pixel % 64)) != 0 {
            return false;
        }
        self.vehicle_body(pixel);
        true
    }

    pub(crate) fn other_body(&mut self, pixel: usize) {
        if let Some((objects, _)) = self.words.get_mut(pixel / 64) {
            *objects |= 1 << (pixel % 64);
        }
    }

    pub(crate) fn other_shadow(&mut self, pixel: usize) -> bool {
        self.other_body(pixel);
        self.words
            .get(pixel / 64)
            .is_none_or(|(_, vehicles)| vehicles & (1 << (pixel % 64)) == 0)
    }
}

#[test]
fn vehicle_shadows_respect_bodies_and_preserve_scenery_overlaps() {
    let mut mask = VehicleCoverage::default();
    mask.reserve(65).unwrap();
    mask.other_body(0);
    assert!(mask.other_shadow(0));
    assert!(mask.other_shadow(0));
    assert!(!mask.vehicle_shadow(0));
    mask.vehicle_body(63);
    assert!(!mask.other_shadow(63));
    assert!(!mask.vehicle_shadow(63));
    assert!(mask.vehicle_shadow(64));
    assert!(!mask.other_shadow(64));
    assert!(!mask.vehicle_shadow(64));
}
