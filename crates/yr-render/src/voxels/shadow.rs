//! Ground projection shared by map objects and cached vehicle sprites.
use super::{model_point, pose, Projection, VoxelModel, MAX_SPRITE_SIDE};
use yr_formats::IniFile;
use yr_rules::{TechnoKind, TechnoType};

pub(crate) fn vehicle_shadow_limb(
    techno: &TechnoType,
    rules: &IniFile,
    art: &IniFile,
) -> Option<usize> {
    if techno.kind != TechnoKind::Vehicle
        || rules
            .section(&techno.id)
            .and_then(|s| s.get_bool("NoShadow"))
            == Some(true)
    {
        return None;
    }
    match art.value(&techno.image, "ShadowIndex") {
        None => Some(0),
        Some(index) => index.trim().parse().ok(),
    }
}

impl VoxelModel {
    /// The shadow follows one posed limb of the main model. Separate
    /// attachments do not extend it. See the measurements in docs/formats/vxl.md.
    pub(crate) fn shadow_pixels(
        &self,
        facing: u16,
        frames: &[usize],
        index: Option<usize>,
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
                let [u, v, _] = projection.apply([x, y, 0.]);
                // The light direction stays fixed on screen as the unit turns.
                let pixel = [(u + z * 0.25).floor() + 1., v.floor()];
                pixel
                    .iter()
                    .all(|n| n.abs() < MAX_SPRITE_SIDE)
                    .then(|| pixel.map(|n| n as i32))
            })
        })
    }
}
