//! Mutate only normal indices, then measure shading before and after rasterisation.

use super::*;
use crate::retail_support::install_dir;
use yr_assets::Theater;

#[test]
fn retail_vehicle_normal_indices_change_shading_without_moving_pixels() {
    let Some(dir) = install_dir() else { return };
    let root = dir.to_str().unwrap();
    let name = "XMP29U2.MAP";
    let (mut fs, map) = crate::load_map_with_cancel(root, name, &|| false).unwrap();
    let theater = Theater::from_map_name(&map.theater).unwrap();
    fs.set_theater(theater);
    let mut ini = fs.read_ini("RULESMD.INI").unwrap();
    ini.merge_from(&map.ini);
    let art = fs.read_ini("ARTMD.INI").unwrap();
    let rules = yr_rules::Rules::load(&ini, &art);
    let palette = Palette::parse(fs.read(theater.unit_palette()).unwrap()).unwrap();
    let table = light_table(&fs).unwrap();
    let houses = crate::colours::HouseRamps::from_rules(&ini);
    let gold = crate::named_color(&ini, "Gold");
    let mut lights = crate::lighting::ObjectLights::for_map(&map, &ini, &|| false).unwrap();
    let cell = (69, 24);
    let level = lights.vehicle_level(TechnoKind::Vehicle, cell);
    let mut bank = crate::sprites::SpriteBank::open(root, name).unwrap();
    for (id, hull_only) in [
        ("MTNK", true),
        ("MTNK", false),
        ("AMCV", false),
        ("HTNK", false),
    ] {
        let techno = rules.techno(id).unwrap();
        if id == "MTNK" {
            assert_eq!(techno.image, "GTNK");
        }
        let style = VoxelStyle::for_type(techno, &ini, &art);
        let load = || {
            let mut model = VoxelModel::load(&fs, &techno.image).unwrap();
            if hull_only {
                model.parts.truncate(1);
            }
            model
        };
        let model = load();
        let mut altered = load();
        let mut modes = std::collections::BTreeSet::new();
        for part in &mut altered.parts {
            for limb in &mut part.vxl.limbs {
                modes.insert(limb.normals_mode);
                for v in &mut limb.voxels {
                    v.normal = u8::from(v.normal == 0);
                }
            }
        }
        if id == "HTNK" {
            assert_eq!(modes, [2, 4].into());
        }
        let frames = model.frames_at(0);
        let mut indices = 0;
        let mut points = 0;
        let mut colours = 0;
        let mut opaque = 0;
        for heading in (0..=255u8).step_by(8) {
            let facing = unit_rotation(heading);
            let project =
                |m| projected_points(m, facing, &frames, Some(table), style, [0; 2], None).points;
            let a = project(&model);
            let b = project(&altered);
            assert_eq!(a.len(), b.len());
            let mut changed = 0;
            for ((p, i, v), (q, j, w)) in a.iter().zip(&b) {
                assert_eq!((p, v), (q, w));
                changed += usize::from(i != j);
            }
            assert!(changed > 0);
            indices += changed;
            points += a.len();
            let sprite = |m| {
                animated_sprite(
                    m,
                    facing,
                    &frames,
                    VoxelPaint::plain(&palette, Some(gold), style).with_lighting(
                        Some(table),
                        lights.at_level(TechnoKind::Vehicle, level),
                        &houses,
                    ),
                )
                .unwrap()
            };
            let a = sprite(&model);
            let b = sprite(&altered);
            let bounds = |s: &crate::sprites::Sprite| (s.w, s.h, s.ax, s.ay);
            assert_eq!(bounds(&a), bounds(&b));
            if !hull_only {
                let live = bank
                    .get_animated_in_cell(id, heading, gold, Default::default(), 0, Some(cell))
                    .unwrap();
                assert_eq!(bounds(&a), bounds(live));
                assert_eq!(a.rgba, live.rgba);
            }
            let mut changed = 0;
            for (p, q) in a
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.rgba.as_chunks::<4>().0)
            {
                assert_eq!(p[3], q[3]);
                if p[3] == 255 {
                    opaque += 1;
                    changed += usize::from(p != q);
                } else {
                    assert_eq!(p, q);
                }
            }
            assert!(changed > 0, "{id} heading {heading}");
            colours += changed;
        }
        println!("{} hull_only={hull_only}, 32 views, {indices}/{points} lit indices, {colours}/{opaque} body pixels changed", techno.image);
    }
}
