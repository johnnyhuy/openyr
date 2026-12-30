//! Shared voxel projection for map objects and live sprites.
//! Authored bounds and HVA poses place every part in model space.

use yr_assets::AssetFs;
use yr_formats::vpl::VoxelLightTable;

pub(super) fn light_table(vfs: &AssetFs) -> Option<VoxelLightTable<'_>> {
    VoxelLightTable::parse(vfs.read("VOXELS.VPL")?)
}
use yr_formats::{hva::Transform, Palette, VxlFile};

mod lighting;

struct Part {
    vxl: VxlFile,
    hva: Option<yr_formats::HvaFile>,
    normals: Vec<Vec<[f32; 3]>>,
}

impl Part {
    fn new(vxl: VxlFile, hva: Option<yr_formats::HvaFile>) -> Self {
        let normals = vxl.limbs.iter().map(lighting::surface_normals).collect();
        Self { vxl, hva, normals }
    }
}

pub(crate) struct VoxelModel {
    parts: Vec<Part>,
}

/// Presentation cadence at 15 ticks/s, pending the Wine comparison.
const HVA_FRAME_TICKS: u64 = 2;

/// How far a firing barrel slides back along its authored forward axis.
/// Retail tank barrels such as `MTNKBARL` ship a single rest pose, so the
/// kick is not an extra HVA frame. The distance is a presentation choice.
const BARREL_RECOIL: f32 = 6.;

/// Ticks the barrel stays back after a shot. The match drawer uses this
/// with the weapon cooldown; it does not change when the sim fires.
pub const BARREL_RECOIL_TICKS: u32 = 4;

/// Hull and turret can yaw apart. The barrel, when the model has one,
/// shares the turret yaw and slides back while `recoil` is set.
#[derive(Clone, Copy)]
pub(crate) struct SectionAim {
    pub body: u16,
    pub turret: u16,
    pub recoil: bool,
}

impl SectionAim {
    pub(crate) fn aligned(facing: u16) -> Self {
        let step = u16::from(voxel_facing_step(facing as u8));
        Self {
            body: step,
            turret: step,
            recoil: false,
        }
    }
}

impl VoxelModel {
    /// Heap capacities retained by parsed parts, geometry, normals and HVA poses.
    /// Allocator bookkeeping and temporary parsing/projection storage are separate.
    pub(crate) fn retained_bytes(&self) -> usize {
        fn capacity<T>(v: &Vec<T>) -> usize {
            v.capacity().saturating_mul(std::mem::size_of::<T>())
        }
        let mut bytes = capacity(&self.parts);
        for part in &self.parts {
            bytes = bytes.saturating_add(capacity(&part.vxl.limbs));
            for limb in &part.vxl.limbs {
                bytes = bytes
                    .saturating_add(limb.name.capacity())
                    .saturating_add(capacity(&limb.voxels));
            }
            bytes = bytes.saturating_add(capacity(&part.normals));
            for normals in &part.normals {
                bytes = bytes.saturating_add(capacity(normals));
            }
            if let Some(hva) = &part.hva {
                bytes = bytes
                    .saturating_add(hva.name.capacity())
                    .saturating_add(capacity(&hva.limbs))
                    .saturating_add(capacity(&hva.frames));
                for name in &hva.limbs {
                    bytes = bytes.saturating_add(name.capacity());
                }
                for frame in &hva.frames {
                    bytes = bytes.saturating_add(capacity(frame));
                }
            }
        }
        bytes
    }

    /// Resolve each part independently. Attachment lengths need not match
    /// the body, and no common period or allocation depends on a clock.
    pub(crate) fn frames_at(&self, tick: u64) -> Vec<usize> {
        self.parts
            .iter()
            .map(|p| {
                let count = p.hva.as_ref().map_or(1, |h| h.frames.len()).max(1);
                ((tick / HVA_FRAME_TICKS) % count as u64) as usize
            })
            .collect()
    }

    pub(crate) fn load(vfs: &AssetFs, image: &str) -> Option<Self> {
        let load = |suffix: &str| {
            let stem = format!("{image}{suffix}");
            let vxl = VxlFile::parse(vfs.read(&format!("{stem}.VXL"))?).ok()?;
            let hva = vfs
                .read(&format!("{stem}.HVA"))
                .and_then(|data| yr_formats::HvaFile::parse(data).ok());
            Some(Part::new(vxl, hva))
        };
        let body = load("")?;
        let mut parts = vec![body];
        parts.extend(["TUR", "BARL"].into_iter().filter_map(load));
        Some(Self { parts })
    }
}

/// Size live sprites from their projected pixels, keeping the model origin
/// as the anchor. Bounds are capped before allocation for loose/modded data.
#[cfg(test)]
pub(crate) fn sprite(
    model: &VoxelModel,
    facing: u16,
    pal: &Palette,
    remap: [u8; 3],
) -> Option<crate::sprites::Sprite> {
    animated_sprite(model, facing, &[], pal, remap, None)
}

pub(crate) fn animated_sprite(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    pal: &Palette,
    remap: [u8; 3],
    table: Option<VoxelLightTable<'_>>,
) -> Option<crate::sprites::Sprite> {
    animated_sprite_remap(
        model,
        SectionAim::aligned(facing),
        frames,
        pal,
        Some(remap),
        table,
    )
}

/// Ownerless bodies (projectiles) keep their authored palette colours;
/// the remap range is not tinted toward any house.
pub(crate) fn animated_sprite_unremapped(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    pal: &Palette,
) -> Option<crate::sprites::Sprite> {
    animated_sprite_remap(model, SectionAim::aligned(facing), frames, pal, None, None)
}

pub(crate) fn animated_aimed(
    model: &VoxelModel,
    aim: SectionAim,
    frames: &[usize],
    pal: &Palette,
    remap: [u8; 3],
    table: Option<VoxelLightTable<'_>>,
) -> Option<crate::sprites::Sprite> {
    animated_sprite_remap(model, aim, frames, pal, Some(remap), table)
}

fn animated_sprite_remap(
    model: &VoxelModel,
    aim: SectionAim,
    frames: &[usize],
    pal: &Palette,
    remap: Option<[u8; 3]>,
    table: Option<VoxelLightTable<'_>>,
) -> Option<crate::sprites::Sprite> {
    let points = projected_points_aimed(model, aim, frames, table);
    if points.is_empty() {
        return None;
    }
    let mut min = [0.0_f32; 2];
    let mut max = [0.0_f32; 2];
    for (p, _, _) in &points {
        for axis in 0..2 {
            min[axis] = min[axis].min(p[axis].floor() - 1.);
            max[axis] = max[axis].max(p[axis].ceil() + 2.);
        }
    }
    let [w, h] = std::array::from_fn(|i| max[i] - min[i] + 1.);
    if w > 512. || h > 512. {
        return None;
    }
    let (w, h, ax, ay) = (w as u32, h as u32, -min[0] as i32, -min[1] as i32);
    let mut rgba = vec![0; w as usize * h as usize * 4];
    raster(
        &mut rgba,
        w as usize,
        h as usize,
        ax,
        ay,
        points,
        pal,
        remap,
        |_, _, _| {},
    );
    Some(crate::sprites::Sprite { w, h, ax, ay, rgba })
}

fn finite_transform(m: &Transform) -> bool {
    m.iter().flatten().all(|v| v.is_finite())
}

/// HVA translation is in source units; VXL base translation is already
/// scaled. HVA replaces the base pose. See the retail ROBO measurements
/// in docs/formats/vxl.md.
fn pose(part: &Part, limb: &yr_formats::vxl::VxlLimb, frame: usize) -> Option<Transform> {
    let hva = part.hva.as_ref().and_then(|h| {
        let index = h
            .limbs
            .iter()
            .position(|n| n.eq_ignore_ascii_case(&limb.name))?;
        h.frames.get(frame)?.get(index).copied()
    });
    if let Some(mut m) = hva.filter(finite_transform) {
        for row in &mut m {
            row[3] *= limb.scale;
        }
        if finite_transform(&m) {
            return Some(m);
        }
    }
    finite_transform(&limb.transform).then_some(limb.transform)
}

fn model_point(
    limb: &yr_formats::vxl::VxlLimb,
    m: &Transform,
    v: &yr_formats::vxl::Voxel,
) -> Option<[f32; 3]> {
    if !limb.scale.is_finite() || limb.scale <= 0.0 || limb.size.contains(&0) {
        return None;
    }
    let mut local = [0.0; 3];
    for (axis, index) in [v.x, v.y, v.z].into_iter().enumerate() {
        let (min, max) = (limb.min_bounds[axis], limb.max_bounds[axis]);
        if !min.is_finite() || !max.is_finite() || max <= min || index >= limb.size[axis] {
            return None;
        }
        // Sample voxel centres inside the limb's authored box.
        local[axis] = min + (f32::from(index) + 0.5) * (max - min) / f32::from(limb.size[axis]);
    }
    let point = m.map(|row| row[0] * local[0] + row[1] * local[1] + row[2] * local[2] + row[3]);
    point.iter().all(|v| v.is_finite()).then_some(point)
}

/// The voxel renderer draws one of 32 headings. An 8-bit facing is the
/// high byte of the 16-bit heading, and the original rounds that to the
/// nearest 5-bit step: `((facing >> 2) + 1) >> 1`, masked to 0..31.
pub(crate) fn voxel_facing_step(facing: u8) -> u8 {
    ((((u32::from(facing) >> 2) + 1) >> 1) & 31) as u8
}

/// Retail camera. Column-major, pure rotation, no scale. The bits are the
/// view matrix the game builds at startup (rotate X by the table pitch,
/// then Z by the table yaw). A guessed 30-degree camera does not match it.
const VOXEL_CAMERA: [f32; 12] = [
    f32::from_bits(0x3f35_4bfb),
    f32::from_bits(0xbeb4_d24b),
    f32::from_bits(0x3f1c_80e9),
    f32::from_bits(0x3f34_bdcf),
    f32::from_bits(0x3eb5_6087),
    f32::from_bits(0xbf1c_fc05),
    f32::from_bits(0x0000_0000),
    f32::from_bits(0x3f5d_ab76),
    f32::from_bits(0x3f00_0e82),
    f32::from_bits(0x0000_0000),
    f32::from_bits(0x0000_0000),
    f32::from_bits(0x0000_0000),
];

/// Yaw a model point about Z by one of the 32 voxel steps, then apply the
/// shared camera. The step index is offset by 8, which is how the facing
/// table is read. Turret and barrel use their own step so they spin on the
/// hull instead of orbiting it.
pub(super) fn project_step([x, y, z]: [f32; 3], step: u8) -> [f32; 3] {
    let ang = (f32::from(step) - 8.0) * (std::f32::consts::TAU / 32.0);
    let (sin, cos) = ang.sin_cos();
    let (x, y) = (x * cos + y * sin, y * cos - x * sin);
    let m = VOXEL_CAMERA;
    [
        m[0] * x + m[3] * y + m[6] * z,
        m[1] * x + m[4] * y + m[7] * z,
        m[2] * x + m[5] * y + m[8] * z,
    ]
}

#[cfg(test)]
fn project(point: [f32; 3], facing: u16) -> [f32; 3] {
    project_step(point, voxel_facing_step(facing as u8))
}

/// Draw the combined body/turret/barrel with one ground anchor and one
/// depth ordering. Subpixel samples retain coverage in the projected grid;
/// geometry-derived lighting approximates surface shading. Static map objects use
/// frame zero; live sprites select their per-part frames separately.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_voxel(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    model: &VoxelModel,
    facing: u16,
    pal: &Palette,
    remap: Option<[u8; 3]>,
    table: Option<VoxelLightTable<'_>>,
    on_pixel: impl FnMut(usize, usize, [u8; 4]),
) {
    raster(
        rgba,
        w,
        h,
        cx,
        cy,
        projected_points(model, facing, &[], table),
        pal,
        remap,
        on_pixel,
    );
}

type Point = ([f32; 3], u8, u8);

fn projected_points(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    table: Option<VoxelLightTable<'_>>,
) -> Vec<Point> {
    let step = u16::from(voxel_facing_step(facing as u8));
    projected_points_aimed(
        model,
        SectionAim {
            body: step,
            turret: step,
            recoil: false,
        },
        frames,
        table,
    )
}

fn projected_points_aimed(
    model: &VoxelModel,
    aim: SectionAim,
    frames: &[usize],
    table: Option<VoxelLightTable<'_>>,
) -> Vec<Point> {
    let mut points = Vec::new();
    // `aim` already stores the 32-step. Quantizing again would collapse it.
    let body = (aim.body as u8) & 31;
    let turret = (aim.turret as u8) & 31;
    // Body, then the optional TUR and BARL files. Only the barrel slides.
    let barrel = model.parts.len() >= 3;
    for (i, part) in model.parts.iter().enumerate() {
        let step = if i == 0 { body } else { turret };
        for (limb_index, limb) in part.vxl.limbs.iter().enumerate() {
            let Some(m) = pose(part, limb, frames.get(i).copied().unwrap_or(0)) else {
                continue;
            };
            let light = lighting::Lighting::new(&m, step);
            for (voxel_index, v) in limb.voxels.iter().enumerate() {
                let Some(mut p) = model_point(limb, &m, v) else {
                    continue;
                };
                if barrel && i + 1 == model.parts.len() && aim.recoil {
                    p[0] -= BARREL_RECOIL;
                }
                let p = project_step(p, step);
                if p.iter().all(|v| v.is_finite()) {
                    let normal = part.normals[limb_index][voxel_index];
                    let (index, brightness) = match table {
                        Some(table) => (light.lit_index(v.color, normal, table), 255),
                        None => (v.color, light.brightness(normal)),
                    };
                    points.push((p, index, brightness));
                }
            }
        }
    }
    points
}

#[allow(clippy::too_many_arguments)]
fn raster(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    mut points: Vec<Point>,
    pal: &Palette,
    remap: Option<[u8; 3]>,
    mut on_pixel: impl FnMut(usize, usize, [u8; 4]),
) {
    if w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return;
    }
    points.sort_by(|a, b| a.0[2].total_cmp(&b.0[2]));
    let points: Vec<_> = points
        .into_iter()
        .filter_map(|([x, y, _], color, brightness)| {
            let (px, py) = (f64::from(cx) + f64::from(x), f64::from(cy) + f64::from(y));
            let color = lighting::shade(crate::remap_rgba(pal, color, remap), brightness);
            (px.is_finite()
                && py.is_finite()
                && px >= -2.
                && py >= -2.
                && px < w as f64
                && py < h as f64
                && color[3] != 0)
                .then_some((px, py, color))
        })
        .collect();
    if points.is_empty() {
        return;
    }
    let left = points
        .iter()
        .map(|p| (p.0 - 1.).floor())
        .fold(w as f64, f64::min)
        .max(0.) as usize;
    let top = points
        .iter()
        .map(|p| (p.1 - 1.).floor())
        .fold(h as f64, f64::min)
        .max(0.) as usize;
    let right = points
        .iter()
        .map(|p| (p.0 + 2.).ceil())
        .fold(0., f64::max)
        .min(w as f64) as usize;
    let bottom = points
        .iter()
        .map(|p| (p.1 + 2.).ceil())
        .fold(0., f64::max)
        .min(h as f64) as usize;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    // Allocate only the visible model footprint, never a supersampled map.
    if width == 0 || height == 0 || width > 512 || height > 512 {
        return;
    }
    let (sw, sh) = (width * 2, height * 2);
    let mut samples = vec![[0_u8; 4]; sw * sh];
    for (px, py, color) in points {
        let x = ((px - left as f64) * 2.).round() as i64 - 1;
        let y = ((py - top as f64) * 2.).round() as i64 - 1;
        // A 1.5-pixel footprint on a half-pixel grid replaces hard 2x2 stamps.
        for dy in 0..3 {
            for dx in 0..3 {
                let (Ok(x), Ok(y)) = (usize::try_from(x + dx), usize::try_from(y + dy)) else {
                    continue;
                };
                if x < sw && y < sh {
                    samples[y * sw + x] = color;
                }
            }
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0_u32; 3];
            let mut covered = 0_u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let c = samples[(y * 2 + dy) * sw + x * 2 + dx];
                    if c[3] != 0 {
                        covered += 1;
                        for i in 0..3 {
                            sum[i] += u32::from(c[i]);
                        }
                    }
                }
            }
            if covered == 0 {
                continue;
            }
            let mut alpha = (covered * 255 + 2) / 4;
            // Alpha 128 is the existing SHP ground-shadow marker. Reserve it;
            // half-covered voxel edges use 127 (less than 1/255 coverage error).
            if alpha == u32::from(crate::sprites::SHADOW_ALPHA) {
                alpha -= 1;
            }
            let [r, g, b] = sum.map(|value| ((value + covered / 2) / covered) as u8);
            let source = [r, g, b, alpha as u8];
            let (x, y) = (left + x, top + y);
            let at = (y * w + x) * 4;
            blend_pixel(&mut rgba[at..at + 4], source);
            on_pixel(x, y, source);
        }
    }
}

pub(crate) fn blend_pixel(dest: &mut [u8], source: [u8; 4]) {
    let alpha = u32::from(source[3]);
    let da = u32::from(dest[3]);
    let weight = alpha * 255 + da * (255 - alpha);
    for i in 0..3 {
        dest[i] = ((u32::from(source[i]) * alpha * 255
            + u32::from(dest[i]) * da * (255 - alpha)
            + weight / 2)
            / weight) as u8;
    }
    dest[3] = ((weight + 127) / 255) as u8;
    if dest[3] == crate::sprites::SHADOW_ALPHA {
        dest[3] -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retail_support::install_dir;
    use yr_formats::vxl::{Voxel, VxlLimb};
    const IDENTITY: Transform = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];

    fn limb(name: &str) -> VxlLimb {
        VxlLimb {
            name: name.into(),
            scale: 1. / 12.,
            transform: IDENTITY,
            min_bounds: [10., -2., 4.],
            max_bounds: [14., 2., 8.],
            size: [2, 2, 2],
            normals_mode: 4,
            voxels: vec![Voxel {
                x: 0,
                y: 0,
                z: 0,
                color: 42,
                normal: 0,
            }],
        }
    }

    fn part(limbs: Vec<VxlLimb>) -> Part {
        Part::new(
            VxlFile {
                palette: [0; 768],
                remap: (16, 31),
                limbs,
            },
            None,
        )
    }

    fn close(a: [f32; 3], b: [f32; 3]) {
        for (a, b) in a.into_iter().zip(b) {
            assert!((a - b).abs() < 0.0001, "{a} != {b}");
        }
    }

    #[test]
    fn turret_aim_leaves_the_hull_and_the_shot_slides_only_the_barrel() {
        let mut turret = limb("turret");
        turret.min_bounds = [0., 10., 8.];
        turret.max_bounds = [2., 14., 12.];
        let mut barrel = limb("barrel");
        barrel.min_bounds = [20., -1., 8.];
        barrel.max_bounds = [24., 1., 12.];
        let model = VoxelModel {
            parts: vec![
                part(vec![limb("body")]),
                part(vec![turret]),
                part(vec![barrel]),
            ],
        };
        let rest = projected_points_aimed(&model, SectionAim::aligned(0), &[], None);
        let aimed = projected_points_aimed(
            &model,
            SectionAim {
                body: 0,
                turret: 8,
                recoil: false,
            },
            &[],
            None,
        );
        let kicked = projected_points_aimed(
            &model,
            SectionAim {
                body: 0,
                turret: 0,
                recoil: true,
            },
            &[],
            None,
        );
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[0].0, aimed[0].0, "hull stays on the body heading");
        assert_ne!(rest[1].0, aimed[1].0, "turret yaws toward the target");
        assert_eq!(rest[0].0, kicked[0].0, "recoil does not shift the hull");
        assert_eq!(rest[1].0, kicked[1].0, "recoil does not shift the turret");
        assert_ne!(
            rest[2].0, kicked[2].0,
            "barrel slides back along its forward axis"
        );
    }

    #[test]
    fn authored_bounds_keep_barrel_forward_and_turret_above_hull() {
        let hull = limb("body");
        let mut barrel = limb("barrel");
        barrel.min_bounds = [20., -2., 14.];
        barrel.max_bounds = [24., 2., 18.];
        let v = &hull.voxels[0];
        close(model_point(&hull, &IDENTITY, v).unwrap(), [11., -1., 5.]);
        close(model_point(&barrel, &IDENTITY, v).unwrap(), [21., -1., 15.]);
    }

    #[test]
    fn hva_matches_limb_names_scales_translation_and_replaces_base() {
        let mut a = limb("body");
        a.transform[0][3] = 100.;
        let b = limb("barrel");
        let mut p = part(vec![a.clone(), b.clone()]);
        let rotated = [[0., -1., 0., 24.], [1., 0., 0., -12.], [0., 0., 1., 36.]];
        p.hva = Some(yr_formats::HvaFile {
            name: String::new(),
            limbs: vec!["BARREL".into(), "BODY".into()],
            frames: vec![vec![rotated, IDENTITY]],
        });
        close(
            model_point(&b, &pose(&p, &b, 0).unwrap(), &b.voxels[0]).unwrap(),
            [3., 10., 8.],
        );
        close(
            model_point(&a, &pose(&p, &a, 0).unwrap(), &a.voxels[0]).unwrap(),
            [11., -1., 5.],
        );
        // An unmatched limb retains its base, rather than using another limb's HVA.
        a.name = "missing".into();
        assert_eq!(pose(&p, &a, 0), Some(a.transform));
    }

    #[test]
    fn animation_wraps_each_part_and_keeps_invalid_frame_fallback_local() {
        let mut body = part(vec![limb("body")]);
        let mut second = IDENTITY;
        second[0][3] = 24.;
        body.hva = Some(yr_formats::HvaFile {
            name: String::new(),
            limbs: vec!["BODY".into()],
            frames: vec![vec![IDENTITY], vec![second]],
        });
        let mut turret = part(vec![limb("turret")]);
        let mut third = IDENTITY;
        third[1][3] = 48.;
        turret.hva = Some(yr_formats::HvaFile {
            name: String::new(),
            limbs: vec!["turret".into()],
            frames: vec![vec![IDENTITY], vec![second], vec![third]],
        });
        let mut model = VoxelModel {
            parts: vec![body, turret, part(vec![limb("barrel")])],
        };
        assert_eq!(model.frames_at(0), [0, 0, 0]);
        assert_eq!(model.frames_at(1), [0, 0, 0]);
        assert_eq!(model.frames_at(2), [1, 1, 0]);
        assert_eq!(model.frames_at(4), [0, 2, 0]);
        assert_eq!(model.frames_at(12), [0, 0, 0]);
        assert_eq!(model.frames_at(u64::MAX), [1, 1, 0]);
        let p = &model.parts[0];
        close(
            model_point(
                &p.vxl.limbs[0],
                &pose(p, &p.vxl.limbs[0], 1).unwrap(),
                &p.vxl.limbs[0].voxels[0],
            )
            .unwrap(),
            [13., -1., 5.],
        );
        // A bad later pose falls back only for that limb and frame.
        model.parts[0].hva.as_mut().unwrap().frames[1][0][0][0] = f32::NAN;
        let p = &model.parts[0];
        assert_eq!(pose(p, &p.vxl.limbs[0], 1), Some(IDENTITY));
        assert_eq!(pose(p, &p.vxl.limbs[0], usize::MAX), Some(IDENTITY));
        let p = &model.parts[1];
        assert_eq!(pose(p, &p.vxl.limbs[0], 2).unwrap()[1][3], 4.);
        model.parts[0].hva.as_mut().unwrap().frames.clear();
        assert_eq!(model.frames_at(u64::MAX)[0], 0);
    }

    #[test]
    fn retail_black_hawk_rotors_animate_around_a_fixed_fuselage() {
        let Some(dir) = install_dir() else {
            return;
        };
        let mut fs = AssetFs::open(&dir).unwrap();
        fs.set_theater(yr_assets::Theater::Temperate);
        let model = VoxelModel::load(&fs, "SHAD").unwrap();
        let part = &model.parts[0];
        let hva = part.hva.as_ref().unwrap();
        assert_eq!((hva.frames.len(), hva.limbs.len()), (2, 3));
        assert_eq!(hva.frames[0][2], hva.frames[1][2], "fuselage stays fixed");
        for rotor in &hva.frames[1][..2] {
            assert!((rotor[0][0] - 0.809017).abs() < 0.00001);
            assert!((rotor[0][1] - 0.587785).abs() < 0.00001);
        }
        let pal = Palette::parse(fs.read("UNITTEM.PAL").unwrap()).unwrap();
        let out = std::env::var_os("OPENYR_HVA_DUMP").map(std::path::PathBuf::from);
        if let Some(out) = &out {
            std::fs::create_dir_all(out).unwrap();
        }
        for facing in (0..256).step_by(32) {
            let mut images = Vec::new();
            for frame in 0..2 {
                // Independently turn the authored pose into a one-frame
                // model, then compare against live frame selection.
                let mut expected = VoxelModel::load(&fs, "SHAD").unwrap();
                let h = expected.parts[0].hva.as_mut().unwrap();
                h.frames = vec![h.frames[frame].clone()];
                let expected = sprite(&expected, facing, &pal, [220, 30, 30]).unwrap();
                let ticks = frame as u64 * HVA_FRAME_TICKS;
                let got = animated_sprite(
                    &model,
                    facing,
                    &model.frames_at(ticks),
                    &pal,
                    [220, 30, 30],
                    None,
                )
                .unwrap();
                assert_eq!(
                    (got.w, got.h, got.ax, got.ay, &got.rgba),
                    (
                        expected.w,
                        expected.h,
                        expected.ax,
                        expected.ay,
                        &expected.rgba
                    )
                );
                // Compare on a fixed ground canvas so changing bounds
                // cannot disguise anchor drift between rotor phases.
                let mut canvas = vec![0; 256 * 256 * 4];
                for y in 0..got.h as i32 {
                    for x in 0..got.w as i32 {
                        let (dx, dy) = (128 + x - got.ax, 128 + y - got.ay);
                        assert!((0..256).contains(&dx) && (0..256).contains(&dy));
                        let src = ((y as u32 * got.w + x as u32) * 4) as usize;
                        let dst = (dy as usize * 256 + dx as usize) * 4;
                        canvas[dst..dst + 4].copy_from_slice(&got.rgba[src..src + 4]);
                    }
                }
                if let Some(out) = &out {
                    std::fs::write(
                        out.join(format!("SHAD-{facing:03}-pose-{frame}.png")),
                        crate::png::encode_rgba(256, 256, &canvas),
                    )
                    .unwrap();
                }
                images.push(canvas);
            }
            assert_ne!(images[0], images[1], "rotors change at facing {facing}");
        }
        for id in ["MTNK", "CMIN", "ROBO"] {
            let model = VoxelModel::load(&fs, id).unwrap();
            assert_eq!(
                model.frames_at(0),
                model.frames_at(u64::MAX),
                "{id} stays static"
            );
        }
    }

    #[test]
    fn invalid_hva_falls_back_to_base_and_invalid_geometry_is_skipped() {
        let mut l = limb("body");
        let mut p = part(vec![l.clone()]);
        let mut m = IDENTITY;
        m[0][0] = f32::NAN;
        p.hva = Some(yr_formats::HvaFile {
            name: String::new(),
            limbs: vec!["body".into()],
            frames: vec![vec![m]],
        });
        assert_eq!(pose(&p, &l, 0), Some(IDENTITY));
        l.transform[0][0] = f32::INFINITY;
        assert!(pose(&p, &l, 0).is_none());
        for size in [[0, 2, 2], [2, 0, 2], [2, 2, 0]] {
            l.size = size;
            assert!(model_point(&l, &IDENTITY, &l.voxels[0]).is_none());
        }
        l = limb("body");
        l.max_bounds[0] = f32::NAN;
        assert!(model_point(&l, &IDENTITY, &l.voxels[0]).is_none());
        l = limb("body");
        l.max_bounds[1] = l.min_bounds[1];
        assert!(model_point(&l, &IDENTITY, &l.voxels[0]).is_none());
        l = limb("body");
        l.scale = -1.;
        assert!(model_point(&l, &IDENTITY, &l.voxels[0]).is_none());
    }

    #[test]
    fn fixed_camera_preserves_origin_size_and_wraps_extreme_facings() {
        for facing in [0, 32, 64, 128, 192, 255, u16::MAX] {
            close(project([0.; 3], facing), [0.; 3]);
            close(
                project([2., 4., 6.], facing),
                project([2., 4., 6.], facing % 256),
            );
            let a = project([2., 4., 6.], facing);
            close(project([4., 8., 12.], facing), a.map(|v| v * 2.));
        }
        let flat = project([1., 0., 0.], 0);
        let turned = project([1., 0., 0.], 64);
        assert!(flat[0].abs() + flat[1].abs() > 0.5);
        assert!((flat[0] - turned[0]).abs() + (flat[1] - turned[1]).abs() > 0.2);
    }

    #[test]
    fn raster_depth_uses_camera_distance_and_hostile_offsets_clip() {
        let mut far = limb("far");
        far.min_bounds = [0.; 3];
        far.max_bounds = [1.; 3];
        far.size = [1; 3];
        let mut near = far.clone();
        near.name = "near".into();
        near.voxels[0].color = 43;
        // Facing 60 is voxel step 8, whose yaw is zero, so a shift along
        // the camera's depth row keeps the screen position and changes depth.
        assert_eq!(voxel_facing_step(60), 8);
        near.transform[0][3] = VOXEL_CAMERA[2] * 4.;
        near.transform[1][3] = VOXEL_CAMERA[5] * 4.;
        near.transform[2][3] = VOXEL_CAMERA[8] * 4.;
        let mut pal = Palette::parse(&[0; 768]).unwrap();
        pal.entries[42] = (63, 0, 0);
        pal.entries[43] = (0, 63, 0);
        let mut model = VoxelModel {
            parts: vec![part(vec![near, far])],
        };
        let mut rgba = vec![0; 32 * 32 * 4];
        draw_voxel(
            &mut rgba,
            32,
            32,
            16,
            16,
            &model,
            60,
            &pal,
            None,
            None,
            |_, _, _| {},
        );
        assert!(rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p == &[0, 255, 0, 255]));
        assert!(!rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p == &[255, 0, 0, 255]));
        for l in &mut model.parts[0].vxl.limbs {
            l.transform[0][3] = f32::MAX;
        }
        rgba.fill(0);
        draw_voxel(
            &mut rgba,
            32,
            32,
            i32::MAX,
            i32::MIN,
            &model,
            u16::MAX,
            &pal,
            None,
            None,
            |_, _, _| {},
        );
        assert!(rgba.iter().all(|v| *v == 0));
        assert!(sprite(&model, 0, &pal, [255; 3]).is_none());
        for l in &mut model.parts[0].vxl.limbs {
            l.transform[0][3] = 1024.;
        }
        assert!(sprite(&model, 0, &pal, [255; 3]).is_none());
        draw_voxel(
            &mut [],
            32,
            32,
            16,
            16,
            &model,
            0,
            &pal,
            None,
            None,
            |_, _, _| {},
        );
    }

    #[test]
    fn raster_lights_palette_and_house_colours_without_changing_coverage() {
        let mut pal = Palette::parse(&[0; 768]).unwrap();
        pal.entries[24] = (33, 0, 0);
        pal.entries[42] = (63, 31, 15);
        let remap = Some([220, 30, 30]);
        let points = vec![([2., 2., 0.], 42, 158), ([6., 2., 0.], 24, 158)];
        let mut shaded = vec![0; 10 * 6 * 4];
        raster(
            &mut shaded,
            10,
            6,
            0,
            0,
            points.clone(),
            &pal,
            remap,
            |_, _, _| {},
        );
        let mut unlit = vec![0; shaded.len()];
        raster(
            &mut unlit,
            10,
            6,
            0,
            0,
            points.into_iter().map(|(p, c, _)| (p, c, 255)).collect(),
            &pal,
            remap,
            |_, _, _| {},
        );
        let expected = [[158, 77, 37, 255], [72, 10, 10, 255]];
        for (x, expected) in [2, 6].into_iter().zip(expected) {
            let at = (2 * 10 + x) * 4;
            assert_eq!(&shaded[at..at + 4], &expected);
        }
        for (lit, unlit) in shaded
            .as_chunks::<4>()
            .0
            .iter()
            .zip(unlit.as_chunks::<4>().0)
        {
            assert_eq!(lit[3], unlit[3]);
            assert!(lit[..3].iter().zip(&unlit[..3]).all(|(a, b)| a <= b));
        }
    }

    #[test]
    fn retail_poses_preserve_grizzly_attachments_and_robo_source_units() {
        let Some(dir) = install_dir() else {
            return;
        };
        let fs = AssetFs::open(&dir).unwrap();
        let model = VoxelModel::load(&fs, "MTNK").unwrap();
        assert_eq!(model.parts.len(), 3);
        let limits: Vec<_> = model
            .parts
            .iter()
            .map(|p| {
                let l = &p.vxl.limbs[0];
                assert_eq!(pose(p, l, 0), Some(IDENTITY));
                let points: Vec<_> = l
                    .voxels
                    .iter()
                    .map(|v| model_point(l, &IDENTITY, v).unwrap())
                    .collect();
                std::array::from_fn::<_, 3, _>(|i| {
                    points.iter().fold((f32::MAX, f32::MIN), |(min, max), p| {
                        (min.min(p[i]), max.max(p[i]))
                    })
                })
            })
            .collect();
        assert!(
            limits[2][0].0 > 7. && limits[2][0].1 > 33.,
            "barrel keeps forward offset: {limits:?}"
        );
        assert!(
            limits[1][2].1 > 27.8 && limits[0][2].1 < 14.,
            "turret keeps authored height: {limits:?}"
        );
        let robo = VoxelModel::load(&fs, "ROBO").unwrap();
        for l in &robo.parts[0].vxl.limbs {
            let m = pose(&robo.parts[0], l, 0).unwrap();
            for (row, base) in m.iter().zip(l.transform) {
                assert!((row[3] - base[3]).abs() < 0.00001);
            }
        }
        let bare = AssetFs::from_files(vec![
            ("MTNK.VXL".into(), fs.read("MTNK.VXL").unwrap().to_vec()),
            ("MTNKTUR.VXL".into(), b"invalid optional part".to_vec()),
            ("MTNK.HVA".into(), vec![255; 24]),
        ]);
        let fallback = VoxelModel::load(&bare, "MTNK").unwrap();
        assert_eq!(fallback.parts.len(), 1);
        assert_eq!(
            pose(&fallback.parts[0], &fallback.parts[0].vxl.limbs[0], 0),
            Some(IDENTITY)
        );
        assert!(VoxelModel::load(&bare, "missing").is_none());
        let pal = Palette::parse(fs.read("UNITTEM.PAL").unwrap()).unwrap();
        let out = std::env::var("OPENYR_VOXEL_DUMP").ok();
        if let Some(out) = &out {
            std::fs::create_dir_all(out).unwrap();
        }
        for id in ["MTNK", "HTNK", "CMIN", "ROBO", "SHAD", "ZEP"] {
            let model = VoxelModel::load(&fs, id).unwrap();
            for facing in (0..256).step_by(32) {
                let s = sprite(&model, facing, &pal, [220, 30, 30]).expect("bounded retail sprite");
                let mut expected = vec![0; 256 * 256 * 4];
                for y in 0..s.h {
                    for x in 0..s.w {
                        let pixel = &s.rgba[((y * s.w + x) * 4) as usize..][..4];
                        if pixel[3] == 0 {
                            continue;
                        }
                        // Fractional edge coverage may reach a canvas border;
                        // opaque body samples must retain the existing margin.
                        assert!(
                            pixel[3] < 255 || (x > 0 && y > 0 && x + 1 < s.w && y + 1 < s.h),
                            "{id} opaque sprite body clipped at {facing}"
                        );
                        let (dx, dy) = (x as i32 + 128 - s.ax, y as i32 + 128 - s.ay);
                        assert!((0..256).contains(&dx) && (0..256).contains(&dy));
                        let at = (dy as usize * 256 + dx as usize) * 4;
                        expected[at..at + 4].copy_from_slice(pixel);
                    }
                }
                let mut map = vec![0; 256 * 256 * 4];
                draw_voxel(
                    &mut map,
                    256,
                    256,
                    128,
                    128,
                    &model,
                    facing,
                    &pal,
                    Some([220, 30, 30]),
                    None,
                    |_, _, _| {},
                );
                assert_eq!(
                    map, expected,
                    "{id} sprite and map share ground anchor, facing {facing}"
                );
                if let Some(out) = &out {
                    std::fs::write(
                        format!("{out}/{id}-{facing:03}.png"),
                        crate::png::encode_rgba(256, 256, &map),
                    )
                    .unwrap();
                }
            }
        }
        let shad = VoxelModel::load(&fs, "SHAD").unwrap();
        assert_eq!(shad.parts[0].vxl.limbs.len(), 3);
        let p = &shad.parts[0];
        let rotor = &p.vxl.limbs[0];
        let m = pose(p, rotor, 0).unwrap();
        assert!(m[0][3] < -35. && m[2][3] > 28.);
        println!("retail MTNK body/turret/barrel limits {limits:?}; ROBO source translation matches VXL base; SHAD rotor offset {:?}",m.map(|r|r[3]));
    }
}

#[cfg(test)]
mod appearance_tests;

#[cfg(test)]
mod setup_tests;
