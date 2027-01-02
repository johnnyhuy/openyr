//! Shared voxel projection for map objects and live sprites.
//! Authored bounds and HVA poses place every part in model space.

use yr_assets::AssetFs;
use yr_formats::{hva::Transform, vpl::VoxelLightTable, IniFile, Palette, VxlFile};
use yr_rules::{TechnoKind, TechnoType};

pub(super) fn light_table(vfs: &AssetFs) -> Option<VoxelLightTable<'_>> {
    VoxelLightTable::parse(vfs.read("VOXELS.VPL")?)
}

mod directions;
mod lighting;
mod shadow;
pub(crate) use shadow::VehicleCoverage;

/// Body sampling is independent of whether a vehicle casts a shadow.
#[derive(Clone, Copy)]
pub(crate) enum VoxelStyle {
    Filtered,
    Missile { pitch: i8 },
    Vehicle { shadow: Option<usize> },
}

impl VoxelStyle {
    pub(crate) fn for_type(techno: &TechnoType, rules: &IniFile, art: &IniFile) -> Self {
        if !matches!(techno.kind, TechnoKind::Vehicle | TechnoKind::Aircraft) {
            return Self::Filtered;
        }
        let shadow = if rules
            .section(&techno.id)
            .and_then(|s| s.get_bool("NoShadow"))
            == Some(true)
        {
            None
        } else {
            match art.value(&techno.image, "ShadowIndex") {
                None => Some(0),
                Some(index) => index.trim().parse().ok(),
            }
        };
        Self::Vehicle { shadow }
    }

    pub(crate) fn shadow_limb(self) -> Option<usize> {
        match self {
            Self::Vehicle { shadow } => shadow,
            Self::Filtered | Self::Missile { .. } => None,
        }
    }
}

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

const MAX_SPRITE_SIDE: f32 = 512.0;

/// The heading byte runs clockwise from cell -Y. Model +X starts at
/// heading 64 and the camera adds another 32 before projecting.
pub(crate) fn unit_rotation(heading: u8) -> u16 {
    u16::from(heading.wrapping_sub(64 + 32))
}

/// Project forward, lateral and height from the firing pose into native
/// pixels. One cell occupies 256 leptons along either horizontal map axis.
pub fn firing_offset(facing: u8, offset: [i16; 3]) -> (f32, f32) {
    tilted_firing_offset(facing, offset, [0; 2])
}

/// Rise per horizontal cell in world units for one terrain level.
/// Derived from tile width, level height and the 30-degree camera elevation.
pub fn slope_rise_per_cell() -> f64 {
    let cell_world = f64::from(crate::HALF_W) * std::f64::consts::SQRT_2;
    let level_world = f64::from(crate::LEVEL_H) / f64::from(Projection::vertical_scale());
    level_world / cell_world
}

/// Apply the same map-axis lean as the barrel, in 1/256 radians.
pub fn tilted_firing_offset(facing: u8, offset: [i16; 3], tilt: [i8; 2]) -> (f32, f32) {
    let local = offset.map(|d| f32::from(d) * lepton());
    let projection = Projection::new(unit_rotation(facing));
    let point = if tilt == [0; 2] {
        local
    } else {
        lean(tilt, projection)(local)
    };
    let [x, y, _] = projection.apply(point);
    (x, y)
}

/// How many native pixels a point is drawn above the ground it is over, for
/// its height in leptons. The camera that turns a cell of 256 leptons into a
/// diamond of 60 by 30 pixels looks down at 30 degrees. A terrain level of 15
/// pixels is therefore about 104 leptons high.
pub fn lift(leptons: i32) -> f32 {
    leptons as f32 * lepton() * Projection::vertical_scale()
}

/// The length of a lepton in the units of a model, which the camera draws as
/// one pixel across the screen.
fn lepton() -> f32 {
    crate::HALF_W as f32 * std::f32::consts::SQRT_2 / 256.
}

impl VoxelModel {
    pub(crate) fn has_attachments(&self) -> bool {
        self.parts.len() > 1
    }

    /// Bound the initial pose at every heading before removing a map unit
    /// from the background. Include the ground anchor in the model bounds.
    pub(crate) fn fits_unit_sprite(&self) -> bool {
        let mut min = [0.0_f32; 3];
        let mut max = [0.0_f32; 3];
        let mut visible = false;
        for part in &self.parts {
            for limb in &part.vxl.limbs {
                let Some(m) = pose(part, limb, 0) else {
                    continue;
                };
                for voxel in &limb.voxels {
                    let Some(p) = model_point(limb, &m, voxel) else {
                        continue;
                    };
                    visible = true;
                    for axis in 0..3 {
                        min[axis] = min[axis].min(p[axis]);
                        max[axis] = max[axis].max(p[axis]);
                    }
                }
            }
        }
        // No ground-plane rotation spans more than the box diagonal.
        // The camera halves ground depth and projects height at cos(30).
        // Allow four pixels for the raster border and two for rounding.
        let span = (max[0] - min[0]).hypot(max[1] - min[1]);
        let height = span * 0.5 + (max[2] - min[2]) * Projection::vertical_scale();
        visible && span.max(height) <= MAX_SPRITE_SIDE - 6.0
    }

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
        Self::load_variant(vfs, image, 0)
    }

    /// Load a structure's voxel turret (`TurretAnim=`) and optional barrel.
    pub(crate) fn load_building_turret(
        vfs: &AssetFs,
        anim: &str,
        building_image: &str,
    ) -> Option<Self> {
        let load = |stem: &str| {
            let vxl = VxlFile::parse(vfs.read(&format!("{stem}.VXL"))?).ok()?;
            let hva = vfs
                .read(&format!("{stem}.HVA"))
                .and_then(|data| yr_formats::HvaFile::parse(data).ok());
            Some(Part::new(vxl, hva))
        };
        let has_voxels = |part: &Part| {
            part.vxl.limbs.iter().any(|limb| {
                let Some(m) = pose(part, limb, 0) else {
                    return false;
                };
                limb.voxels
                    .iter()
                    .any(|voxel| model_point(limb, &m, voxel).is_some())
            })
        };
        let anim = anim.to_ascii_uppercase();
        let building_image = building_image.to_ascii_uppercase();
        let mut turret = load(&anim)?;
        let mut candidates = vec![format!("{anim}BARL")];
        if let Some(stem) = anim.strip_suffix("TUR") {
            if !stem.is_empty() {
                candidates.push(format!("{stem}BARL"));
            }
        }
        let image_barl = format!("{building_image}BARL");
        if !candidates.contains(&image_barl) {
            candidates.push(image_barl);
        }
        for stem in &candidates {
            let Some(barrel) = load(stem).filter(has_voxels) else {
                continue;
            };
            let mut armed = Self {
                parts: vec![turret, barrel],
            };
            if armed.fits_unit_sprite() {
                return Some(armed);
            }
            turret = armed.parts.swap_remove(0);
        }
        let model = Self {
            parts: vec![turret],
        };
        model.fits_unit_sprite().then_some(model)
    }

    /// Conservative horizontal and vertical pixel reach from the model origin
    /// across every facing, for shroud culling without decoding frames.
    pub(crate) fn bounding_reach(&self) -> (u32, u32) {
        let mut max_r = 0.0_f32;
        let mut max_z = 0.0_f32;
        for part in &self.parts {
            for limb in &part.vxl.limbs {
                let Some(m) = pose(part, limb, 0) else {
                    continue;
                };
                for voxel in &limb.voxels {
                    let Some([x, y, z]) = model_point(limb, &m, voxel) else {
                        continue;
                    };
                    max_r = max_r.max(x.hypot(y));
                    max_z = max_z.max(z.abs());
                }
            }
        }
        let rx = (max_r + 4.0).ceil().min(MAX_SPRITE_SIDE) as u32;
        let ry = (max_r * 0.5 + max_z * Projection::vertical_scale() + 4.0)
            .ceil()
            .min(MAX_SPRITE_SIDE) as u32;
        (rx, ry)
    }

    pub(crate) fn load_variant(vfs: &AssetFs, image: &str, variant: u8) -> Option<Self> {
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
        if variant != 0 {
            if let Some(top) = load(&format!("TUR{variant}")).filter(|part| {
                part.vxl.limbs.iter().any(|limb| {
                    let Some(m) = pose(part, limb, 0) else {
                        return false;
                    };
                    limb.voxels
                        .iter()
                        .any(|voxel| model_point(limb, &m, voxel).is_some())
                })
            }) {
                parts.push(top);
                parts.extend(load(&format!("BARL{variant}")).or_else(|| load("BARL")));
                let model = Self { parts };
                if model.fits_unit_sprite() {
                    return Some(model);
                }
                parts = model.parts;
                parts.truncate(1);
            }
        }
        // A missing or unusable optional attachment keeps the original set.
        parts.extend(["TUR", "BARL"].into_iter().filter_map(load));
        Some(Self { parts })
    }
}

/// Colour inputs for one pose. A lighting table resolves a vehicle's
/// surface to a palette index before applying the team shade and cell light.
pub(crate) struct VoxelPaint<'a> {
    pub(crate) tilt: [i8; 2],
    pub(crate) shadow_tilt: [i8; 2],
    pub(crate) turret: Option<u16>,
    /// Leave the body out, so that no part of its shadow is hidden.
    pub(crate) shadow_only: bool,
    /// Leptons that a sinking ship has gone down. What is below the surface
    /// is not drawn, and neither is a shadow.
    pub(crate) sunk: u16,
    pub(crate) tint: Option<[u8; 3]>,
    palette: &'a Palette,
    remap: Option<[u8; 3]>,
    style: VoxelStyle,
    table: Option<VoxelLightTable<'a>>,
    indexed: Option<crate::colours::IndexedColours<'a>>,
    light: Option<&'a crate::MapLighting>,
}

impl<'a> VoxelPaint<'a> {
    pub(crate) fn plain(palette: &'a Palette, remap: Option<[u8; 3]>, style: VoxelStyle) -> Self {
        Self {
            palette,
            remap,
            style,
            tilt: [0; 2],
            shadow_tilt: [0; 2],
            turret: None,
            shadow_only: false,
            sunk: 0,
            tint: None,
            table: None,
            indexed: None,
            light: None,
        }
    }

    pub(crate) fn with_lighting(
        mut self,
        table: Option<VoxelLightTable<'a>>,
        light: Option<&'a crate::MapLighting>,
        houses: &crate::colours::HouseRamps,
    ) -> Self {
        self.table = table;
        self.light = None;
        self.indexed = None;
        if table.is_some() && matches!(self.style, VoxelStyle::Vehicle { .. }) {
            self.indexed = Some(crate::colours::IndexedColours::new(
                self.palette,
                light,
                self.remap.map(|rgb| houses.shades(rgb)),
            ));
        } else {
            // Geometry-based shading still needs the map light after shading.
            self.light = light;
        }
        self
    }

    fn colour(&self, index: u8, brightness: u8) -> [u8; 4] {
        match &self.indexed {
            Some(colours) => colours.rgba(index),
            None => lighting::shade(
                crate::remap_rgba(self.palette, index, self.remap),
                brightness,
            ),
        }
    }
}

#[cfg(test)]
pub(crate) fn sprite(
    model: &VoxelModel,
    facing: u16,
    pal: &Palette,
    remap: [u8; 3],
) -> Option<crate::sprites::Sprite> {
    animated_sprite(
        model,
        facing,
        &[],
        VoxelPaint::plain(pal, Some(remap), VoxelStyle::Filtered),
    )
}

/// Ownerless bodies keep the authored palette without a house remap.
pub(crate) fn animated_sprite_unremapped(
    model: &VoxelModel,
    facing: u16,
    pitch: i8,
    frames: &[usize],
    pal: &Palette,
) -> Option<(crate::sprites::Sprite, [f32; 2])> {
    sprite_with_nose(
        model,
        facing,
        frames,
        VoxelPaint::plain(pal, None, VoxelStyle::Missile { pitch }),
    )
}

/// Size live sprites from their projected pixels, keeping the model origin
/// as the anchor. Bounds are capped before allocation for loose/modded data.
pub(crate) fn animated_sprite(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    paint: VoxelPaint<'_>,
) -> Option<crate::sprites::Sprite> {
    sprite_with_nose(model, facing, frames, paint).map(|(sprite, _)| sprite)
}

fn sprite_with_nose(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    paint: VoxelPaint<'_>,
) -> Option<(crate::sprites::Sprite, [f32; 2])> {
    let mut projected = projected_points(
        model,
        facing,
        frames,
        paint.table,
        paint.style,
        paint.tilt,
        paint.turret,
    );
    if paint.sunk > 0 {
        projected.sink(paint.sunk);
    }
    if projected.points.is_empty() {
        return None;
    }
    let mut min = [0.0_f32; 2];
    let mut max = [0.0_f32; 2];
    for (p, _, _) in &projected.points {
        for axis in 0..2 {
            min[axis] = min[axis].min(p[axis].floor() - 1.);
            max[axis] = max[axis].max(p[axis].ceil() + 2.);
        }
    }
    let casts = paint.style.shadow_limb().filter(|_| paint.sunk == 0);
    let shadow: Vec<_> = model
        .shadow_pixels(facing, frames, casts, paint.shadow_tilt)
        .collect();
    // A large or elevated custom model must never lose its body to a shadow.
    let (mut lo, mut hi) = (min, max);
    for pixel in &shadow {
        for i in 0..2 {
            lo[i] = lo[i].min(pixel[i] as f32);
            hi[i] = hi[i].max(pixel[i] as f32);
        }
    }
    if (0..2).all(|i| hi[i] - lo[i] + 1. <= MAX_SPRITE_SIDE) {
        (min, max) = (lo, hi);
    }
    let [w, h] = std::array::from_fn(|i| max[i] - min[i] + 1.);
    if w > MAX_SPRITE_SIDE || h > MAX_SPRITE_SIDE {
        return None;
    }
    let nose = match paint.style {
        VoxelStyle::Missile { pitch } => projected.nose(facing, pitch),
        _ => [0.; 2],
    };
    let (w, h, ax, ay) = (w as u32, h as u32, -min[0] as i32, -min[1] as i32);
    let mut rgba = vec![0; w as usize * h as usize * 4];
    if !paint.shadow_only {
        raster(
            &mut rgba,
            w as usize,
            h as usize,
            ax,
            ay,
            projected,
            paint,
            |_, _, _| {},
        );
    }
    for [dx, dy] in shadow {
        let (x, y) = ((ax + dx) as u32, (ay + dy) as u32);
        if x < w && y < h {
            let alpha = &mut rgba[((y * w + x) * 4 + 3) as usize];
            if *alpha == 0 {
                *alpha = crate::sprites::SHADOW_ALPHA;
            }
        }
    }
    Some((crate::sprites::Sprite { w, h, ax, ay, rgba }, nose))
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
    transform_point(m, local)
}

fn transform_point(m: &Transform, local: [f32; 3]) -> Option<[f32; 3]> {
    let point = m.map(|row| row[0] * local[0] + row[1] * local[1] + row[2] * local[2] + row[3]);
    point.iter().all(|v| v.is_finite()).then_some(point)
}

/// Fixed orthographic camera: 45 degree azimuth, 30 degree elevation.
/// One model unit keeps the same pixel scale across parts and facings.
#[derive(Clone, Copy)]
struct Projection {
    sin: f32,
    cos: f32,
    vertical: f32,
}

impl Projection {
    fn vertical_scale() -> f32 {
        3.0_f32.sqrt() / 2.0
    }

    fn new(facing: u16) -> Self {
        let ang = f32::from((facing % 256 + 32) % 256) * (std::f32::consts::TAU / 256.0);
        let (sin, cos) = ang.sin_cos();
        Self {
            sin,
            cos,
            vertical: Self::vertical_scale(),
        }
    }

    fn apply(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (rx, ry) = (x * self.cos - y * self.sin, x * self.sin + y * self.cos);
        let horizontal = (rx + ry) * std::f32::consts::FRAC_1_SQRT_2;
        [
            (rx - ry) * std::f32::consts::FRAC_1_SQRT_2,
            horizontal * 0.5 - z * self.vertical,
            horizontal * self.vertical + z * 0.5,
        ]
    }
}

#[cfg(test)]
fn project(point: [f32; 3], facing: u16) -> [f32; 3] {
    Projection::new(facing).apply(point)
}

/// Draw the combined body/turret/barrel with one ground anchor and one
/// depth ordering. Static objects use frame zero. Live sprites select
/// their per-part frames separately and share the same sampling rules.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_voxel(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    model: &VoxelModel,
    facing: u16,
    paint: VoxelPaint<'_>,
    on_pixel: impl FnMut(usize, usize, [u8; 4]),
) {
    raster(
        rgba,
        w,
        h,
        cx,
        cy,
        projected_points(
            model,
            facing,
            &[],
            paint.table,
            paint.style,
            paint.tilt,
            paint.turret,
        ),
        paint,
        on_pixel,
    );
}

type Point = ([f32; 3], u8, u8);

struct Projected {
    points: Vec<Point>,
    phase: [f64; 2],
}

impl Projected {
    /// Lower the model through the ground plane and drop what is below it.
    fn sink(&mut self, leptons: u16) {
        let down = f32::from(leptons) * lepton();
        let vertical = Projection::vertical_scale();
        self.points.retain_mut(|([_, y, depth], _, _)| {
            // Undo the camera's pitch to read the height in the model.
            if *depth * 0.5 - *y * vertical < down {
                return false;
            }
            *y += down * vertical;
            *depth -= down * 0.5;
            true
        });
    }

    // Projection preserves lengths in three dimensions. Use depth as well
    // as screen position to find the front of a foreshortened body. Average
    // the front plane so a blunt nose does not alternate between corners.
    fn nose(&self, facing: u16, pitch: i8) -> [f32; 2] {
        let (sin, cos) = f32::from(pitch).to_radians().sin_cos();
        let axis = Projection::new(facing).apply([cos, 0., sin]);
        let along = |p: &[f32; 3]| p[0] * axis[0] + p[1] * axis[1] + p[2] * axis[2];
        let front = self
            .points
            .iter()
            .map(|(p, _, _)| along(p))
            .fold(0., f32::max);
        if !(0.0..=MAX_SPRITE_SIDE).contains(&front) || front == 0. {
            return [0.; 2];
        }
        let mut count = 0.;
        let mut centre = [0.; 2];
        for (p, _, _) in &self.points {
            if along(p) >= front - 0.001 {
                count += 1.;
                for i in 0..2 {
                    centre[i] += (p[i] - centre[i]) / count;
                }
            }
        }
        centre
    }

    fn fixed(points: Vec<Point>) -> Self {
        Self {
            points,
            phase: [0.375; 2],
        }
    }
}

/// Pull towards the nearest sample by at most a quarter pixel. Fade the
/// correction back to zero as two adjacent samples become equally close.
fn sample_correction(distance: f64) -> f64 {
    let d = distance - distance.round();
    let limit = (1. - 2. * d.abs()).clamp(0., 0.25);
    d.clamp(-limit, limit)
}

impl Projection {
    /// The first body limb sets one sampling grid for the whole assembly.
    /// Only rasterisation uses this offset. Bounds and depth keep the
    /// continuous coordinates, including for independently posed parts.
    fn vehicle_phase(
        self,
        facing: u16,
        limb: &yr_formats::vxl::VxlLimb,
        pose: &Transform,
    ) -> Option<[f64; 2]> {
        if limb.voxels.is_empty()
            || limb.size.contains(&0)
            || !limb.scale.is_finite()
            || limb.scale <= 0.
        {
            return None;
        }
        let mut centre = [0.; 3];
        for (axis, component) in centre.iter_mut().enumerate() {
            let (lo, hi) = (limb.min_bounds[axis], limb.max_bounds[axis]);
            if !lo.is_finite() || !hi.is_finite() || hi <= lo {
                return None;
            }
            *component = lo.midpoint(hi);
        }
        let p = transform_point(pose, centre)?;
        // Measurements are one eighth-turn apart. Interpolate only the
        // sampling offset so a turn never snaps the body to a new grid.
        let step = facing % 32;
        if step == 0 {
            return self.phase_at(p);
        }
        let start = facing % 256 - step;
        let a = Self::new(start).phase_at(p)?;
        let b = Self::new(start + 32).phase_at(p)?;
        let t = f64::from(step) / 32.;
        Some(std::array::from_fn(|i| a[i] + t * (b[i] - a[i])))
    }

    fn phase_at(self, p: [f32; 3]) -> Option<[f64; 2]> {
        let [x, y, _] = self.apply(p);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        // The horizontal target varies continuously from a whole pixel
        // on a diagonal to half a pixel along a screen axis.
        let target = f64::from((self.sin * self.cos).abs());
        const BIAS: f64 = 3. / 16.;
        Some([
            (BIAS + sample_correction(target - BIAS - f64::from(x))).max(0.),
            0.5 + sample_correction(BIAS - 0.5 - f64::from(y)),
        ])
    }
}

// The impulse is in map coordinates. Rotate its axis back into model space,
// then apply the same rigid rotation to every limb and attachment. Keep the
// ground anchor, shadow and surface sampling phase on the untilted chassis.
fn tilted(mut pose: Transform, tilt: [i8; 2], projection: Projection) -> Transform {
    if tilt == [0, 0] {
        return pose;
    }
    let rotate = lean(tilt, projection);
    for col in 0..4 {
        [pose[0][col], pose[1][col], pose[2][col]] =
            rotate([pose[0][col], pose[1][col], pose[2][col]]);
    }
    pose
}

fn lean(tilt: [i8; 2], projection: Projection) -> impl Fn([f32; 3]) -> [f32; 3] {
    let [x, y] = tilt.map(f32::from);
    let length = x.hypot(y);
    let dx = (x * projection.cos + y * projection.sin) / length;
    let dy = (y * projection.cos - x * projection.sin) / length;
    let (sin, cos) = (length / 256.).sin_cos();
    move |[x, y, z]| {
        let along = dx * x + dy * y;
        let shift = (cos - 1.) * along + sin * z;
        [x + dx * shift, y + dy * shift, cos * z - sin * along]
    }
}

// Model +X points towards the nose. Rotate the full authored pose,
// including limb translations, about the model origin before camera yaw.
fn pitched(mut pose: Transform, pitch: i8) -> Transform {
    if pitch != 0 {
        let (sin, cos) = f32::from(pitch).to_radians().sin_cos();
        for col in 0..4 {
            let (x, z) = (pose[0][col], pose[2][col]);
            pose[0][col] = x * cos - z * sin;
            pose[2][col] = x * sin + z * cos;
        }
    }
    pose
}

fn projected_points(
    model: &VoxelModel,
    facing: u16,
    frames: &[usize],
    table: Option<VoxelLightTable<'_>>,
    style: VoxelStyle,
    tilt: [i8; 2],
    turret: Option<u16>,
) -> Projected {
    let mut projected = Projected::fixed(Vec::new());
    let hull = Projection::new(facing);
    let top = turret.map(Projection::new).unwrap_or(hull);
    for (i, part) in model.parts.iter().enumerate() {
        let projection = if i == 0 { hull } else { top };
        for (limb_index, limb) in part.vxl.limbs.iter().enumerate() {
            let Some(m) = pose(part, limb, frames.get(i).copied().unwrap_or(0)) else {
                continue;
            };
            if i == 0 && limb_index == 0 && matches!(style, VoxelStyle::Vehicle { .. }) {
                if let Some(phase) = projection.vehicle_phase(facing, limb, &m) {
                    projected.phase = phase;
                }
            }
            let m = match style {
                VoxelStyle::Missile { pitch } => pitched(m, pitch),
                _ => tilted(m, tilt, projection),
            };
            let light = lighting::Lighting::new(&m, projection);
            let mut rows = lighting::VehicleRows::new(&light, style, limb.normals_mode);
            for (voxel_index, v) in limb.voxels.iter().enumerate() {
                let Some(p) = model_point(limb, &m, v) else {
                    continue;
                };
                let p = projection.apply(p);
                if p.iter().all(|v| v.is_finite()) {
                    let normal = part.normals[limb_index][voxel_index];
                    let (index, brightness) = match table {
                        Some(table) => {
                            let index = match rows.get(v.normal) {
                                Some(row) => table.rows()[row][usize::from(v.color)],
                                None => light.lit_index(v.color, normal, table),
                            };
                            (index, 255)
                        }
                        None => (v.color, light.brightness(normal)),
                    };
                    projected.points.push((p, index, brightness));
                }
            }
        }
    }
    projected
}

#[allow(clippy::too_many_arguments)]
fn raster(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    projected: Projected,
    paint: VoxelPaint<'_>,
    mut on_pixel: impl FnMut(usize, usize, [u8; 4]),
) {
    if w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return;
    }
    let Projected { mut points, phase } = projected;
    let vehicle = matches!(paint.style, VoxelStyle::Vehicle { .. });
    if !vehicle {
        // Overlapping stamps still need back-to-front order on the sample grid.
        points.sort_by(|a, b| a.0[2].total_cmp(&b.0[2]));
    }
    let points: Vec<_> = points
        .into_iter()
        .filter_map(|([x, y, depth], color, brightness)| {
            let (px, py) = (f64::from(cx) + f64::from(x), f64::from(cy) + f64::from(y));
            let color = paint.colour(color, brightness);
            (px.is_finite()
                && py.is_finite()
                && px >= -2.
                && py >= -2.
                && px < w as f64
                && py < h as f64
                && color[3] != 0)
                .then_some((px, py, color, depth))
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
    if vehicle {
        // One sample per pixel. Keep full depth precision and let the later
        // part win ties, just as drawing in stable depth order would.
        let mut pixels = vec![(f32::NEG_INFINITY, [0u8; 4]); width * height];
        for (px, py, color, depth) in points {
            let x = (px + phase[0]).floor();
            let y = (py + phase[1]).floor();
            if x >= left as f64 && y >= top as f64 && x < right as f64 && y < bottom as f64 {
                let pixel = &mut pixels[(y as usize - top) * width + x as usize - left];
                if !depth.total_cmp(&pixel.0).is_lt() {
                    *pixel = (depth, color);
                }
            }
        }
        for (i, (_, pixel)) in pixels.into_iter().enumerate() {
            if pixel[3] == 0 {
                continue;
            }
            let source = apply_tint(crate::lighting::lit(paint.light, pixel), paint.tint);
            let (x, y) = (left + i % width, top + i / width);
            let at = (y * w + x) * 4;
            rgba[at..at + 4].copy_from_slice(&source);
            on_pixel(x, y, source);
        }
        return;
    }
    let (sw, sh) = (width * 2, height * 2);
    let mut samples = vec![[0_u8; 4]; sw * sh];
    for (px, py, color, _) in points {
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
            // Prefer the lower-right covered sample for the unit colour.
            // Keep the coverage estimate independent of that choice. Ownerless
            // effects retain their filtered colours.
            let mut surface = [0; 4];
            let mut sum = [0u32; 3];
            let mut covered = 0_u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let c = samples[(y * 2 + dy) * sw + x * 2 + dx];
                    if c[3] != 0 {
                        covered += 1;
                        if paint.remap.is_some() {
                            surface = c;
                        } else {
                            for i in 0..3 {
                                sum[i] += u32::from(c[i]);
                            }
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
            if paint.remap.is_none() {
                surface[..3].copy_from_slice(&sum.map(|v| ((v + covered / 2) / covered) as u8));
            }
            surface[3] = alpha as u8;
            let source = apply_tint(crate::lighting::lit(paint.light, surface), paint.tint);
            let (x, y) = (left + x, top + y);
            let at = (y * w + x) * 4;
            blend_pixel(&mut rgba[at..at + 4], source);
            on_pixel(x, y, source);
        }
    }
}

fn apply_tint(mut rgba: [u8; 4], tint: Option<[u8; 3]>) -> [u8; 4] {
    if let Some([r, g, b]) = tint {
        rgba[0] = rgba[0].saturating_add(r);
        rgba[1] = rgba[1].saturating_add(g);
        rgba[2] = rgba[2].saturating_add(b);
    }
    rgba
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

    #[test]
    fn firing_point_tracks_barrel_translation_at_every_heading() {
        let offset = [150_i16, -35, 80];
        let mut barrel = IDENTITY;
        for (row, d) in barrel.iter_mut().zip(offset) {
            row[3] = f32::from(d) * (30. * 2_f32.sqrt() / 256.);
        }
        for facing in 0..=255 {
            let projection = Projection::new(unit_rotation(facing));
            for tilt in [[0, 0], [44, 0], [-16, 51], [0, -64]] {
                let pose = tilted(barrel, tilt, projection);
                let [x, y, _] = projection.apply(pose.map(|row| row[3]));
                assert_eq!(tilted_firing_offset(facing, offset, tilt), (x, y));
            }
        }
    }

    #[test]
    fn planes_are_drawn_and_cast_shadows_as_vehicles_do() {
        let rules = IniFile::parse(
            "[VehicleTypes]\n0=TANK\n[AircraftTypes]\n0=PLANE\n1=SPY\n2=ROCKET\n\
             [BuildingTypes]\n0=GUN\n[TANK]\nStrength=1\n[PLANE]\nStrength=1\n\
             [SPY]\nStrength=1\n[ROCKET]\nNoShadow=yes\n[GUN]\nStrength=1\n",
        );
        let art = IniFile::parse("[SPY]\nVoxel=yes\nShadowIndex=3\n");
        let types = yr_rules::Rules::load(&rules, &art);
        let style = |id| VoxelStyle::for_type(types.techno(id).unwrap(), &rules, &art);
        for (id, limb) in [
            ("TANK", Some(0)),
            ("PLANE", Some(0)),
            ("SPY", Some(3)),
            ("ROCKET", None),
        ] {
            assert!(matches!(style(id), VoxelStyle::Vehicle { shadow } if shadow == limb));
        }
        assert!(matches!(style("GUN"), VoxelStyle::Filtered));
    }

    #[test]
    fn a_height_is_lifted_as_a_model_part_at_that_height_is() {
        for leptons in [0_i16, 1, 104, 120, 1500] {
            for facing in [0, 37, 128, 255] {
                let (_, y) = firing_offset(facing, [0, 0, leptons]);
                assert!((lift(leptons.into()) + y).abs() < 0.001);
            }
        }
        // A level of terrain is 15 pixels and a plane flies at 1500 leptons.
        assert!((15. / lift(1) - 104.5).abs() < 0.1);
        assert!((lift(1500) - 215.3).abs() < 0.1);
    }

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
                    VoxelPaint::plain(&pal, Some([220, 30, 30]), VoxelStyle::Filtered),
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
    fn projected_nose_follows_the_foremost_plane_across_headings_and_pitch() {
        for facing in 0..256 {
            for pitch in [-90i8, -35, 0, 27, 90] {
                let (sin, cos) = f32::from(pitch).to_radians().sin_cos();
                let points =
                    [[20., -2., 0.], [20., 2., 0.], [0., 0., 0.], [18., 0., 8.]].map(|[x, y, z]| {
                        (
                            project([cos * x - sin * z, y, sin * x + cos * z], facing),
                            1,
                            0,
                        )
                    });
                let nose = Projected::fixed(points.to_vec()).nose(facing, pitch);
                let expected = project([cos * 20., 0., sin * 20.], facing);
                for i in 0..2 {
                    assert!((nose[i] - expected[i]).abs() < 0.001);
                }
            }
        }
        for end in [-1., 0., MAX_SPRITE_SIDE + 1.] {
            let p = Projected::fixed(vec![(project([end, 0., 0.], 0), 1, 0)]);
            assert_eq!(p.nose(0, 0), [0.; 2]);
        }
    }

    #[test]
    fn unit_headings_project_the_model_axis_along_the_cell_direction() {
        for heading in 0..=u8::MAX {
            let angle = f64::from(heading) * std::f64::consts::TAU / 256.0;
            let (dx, dy) = (angle.sin(), -angle.cos());
            let [x, y, _] = project([1., 0., 0.], unit_rotation(heading));
            let scale = std::f64::consts::FRAC_1_SQRT_2;
            assert!((f64::from(x) - (dx - dy) * scale).abs() < 1e-6, "{heading}");
            assert!(
                (f64::from(y) - (dx + dy) * scale / 2.).abs() < 1e-6,
                "{heading}"
            );
        }
    }

    #[test]
    fn unit_headings_check_the_whole_initial_pose_before_omitting_baked_art() {
        let mut model = VoxelModel {
            parts: vec![part(vec![limb("body")])],
        };
        assert!(model.fits_unit_sprite());
        // Each axis fits alone, but rotating this offset point can exceed 512.
        model.parts[0].vxl.limbs[0].transform[0][3] = 400.;
        model.parts[0].vxl.limbs[0].transform[1][3] = 400.;
        assert!(!model.fits_unit_sprite());
        model.parts.push(part(vec![limb("other")]));
        model.parts[0].vxl.limbs[0].transform = IDENTITY;
        model.parts[1].vxl.limbs[0].transform[2][3] = 600.;
        assert!(!model.fits_unit_sprite());
        model.parts.truncate(1);
        model.parts[0].vxl.limbs[0].voxels.clear();
        assert!(!model.fits_unit_sprite());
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
        // Facing 224 cancels the camera's +32 rotation.
        close(
            project([1., 1., 0.], 224),
            [0., std::f32::consts::FRAC_1_SQRT_2, 1.5_f32.sqrt()],
        );
        close(project([0., 0., 2.], 224), [0., -3.0_f32.sqrt(), 1.]);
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
        // Move along the view ray. Same screen position, greater depth.
        near.transform[0][3] = 6.0_f32.sqrt();
        near.transform[1][3] = 6.0_f32.sqrt();
        near.transform[2][3] = 2.;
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
            224,
            VoxelPaint::plain(&pal, None, VoxelStyle::Filtered),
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
            VoxelPaint::plain(&pal, None, VoxelStyle::Filtered),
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
            VoxelPaint::plain(&pal, None, VoxelStyle::Filtered),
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
            Projected::fixed(points.clone()),
            VoxelPaint::plain(&pal, remap, VoxelStyle::Filtered),
            |_, _, _| {},
        );
        let mut unlit = vec![0; shaded.len()];
        raster(
            &mut unlit,
            10,
            6,
            0,
            0,
            Projected::fixed(points.into_iter().map(|(p, c, _)| (p, c, 255)).collect()),
            VoxelPaint::plain(&pal, remap, VoxelStyle::Filtered),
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
            assert!(
                model.fits_unit_sprite(),
                "{id} must remain eligible for live drawing"
            );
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
                    VoxelPaint::plain(&pal, Some([220, 30, 30]), VoxelStyle::Filtered),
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

#[cfg(test)]
mod normal_tests;
