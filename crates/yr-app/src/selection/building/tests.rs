use super::*;
use crate::session::save_tests::fresh;
use yr_formats::IniFile;
use yr_sim::{Command, Role, OWNER_PLAYER};

mod occupants;

const SIZE: (u32, u32) = (640, 360);
const BLANK: Colour = [0; 4];

fn scene(fs: &AssetFs, height: u8) -> Session {
    let mut session = hall();
    let names = SidebarNames::load_with_cancel(fs, &|| false).unwrap();
    let rules = Rules::load(
        &IniFile::parse("[BuildingTypes]\n0=HALL\n[HALL]\nStrength=256\n"),
        &IniFile::parse(&format!("[HALL]\nFoundation=4x4\nHeight={height}\n")),
    );
    session.building_ui =
        BuildingUi::load(fs, &rules, &IniFile::parse(""), &["HALL".into()], &names);
    session
}

fn hall() -> Session {
    let mut session = fresh("Scout", 100, None);
    session.sim.step(&[Command::PlaceBuilding {
        kind: 0,
        x: 4,
        y: 4,
        w: 4,
        h: 4,
        hp: 256,
        armor: 0,
        power: 0,
        owner: OWNER_PLAYER,
        role: Role::Combat,
    }]);
    session
}

fn draw(session: &Session, b: &Building, centre: (f32, f32), zoom: f32, selected: bool) -> Vec<u8> {
    let mut pixels = vec![0; (SIZE.0 * SIZE.1 * 4) as usize];
    session.draw_building_status(&mut pixels, SIZE, b, centre, zoom, selected);
    pixels
}

fn at(frame: &[u8], x: usize, y: usize) -> Colour {
    frame.as_chunks::<4>().0[y * SIZE.0 as usize + x]
}

#[test]
fn retail_building_health_matches_overlapping_pips_at_both_ends_and_through_damage() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let pips = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    // First tile vertex at (240,200). Each tuple includes the observed top
    // left of the first cropped pip and the number of occupied slots.
    for (w, h, height, hp, total, filled, colour, x, y) in [
        (4, 4, 4, 256, 30, 30, 1, 122, 199),
        (4, 4, 6, 256, 30, 30, 1, 122, 169),
        (5, 3, 4, 256, 22, 22, 1, 152, 184),
        (3, 2, 4, 256, 15, 15, 1, 182, 169),
        (3, 3, 6, 64, 22, 5, 4, 152, 154),
        (3, 3, 6, 65, 22, 5, 2, 152, 154),
        (2, 2, 3, 128, 15, 7, 2, 182, 184),
        (2, 2, 3, 129, 15, 7, 1, 182, 184),
        (2, 2, 3, 1, 15, 1, 4, 182, 184),
        (2, 2, 3, 0, 15, 0, 4, 182, 184),
    ] {
        let s = scene(&fs, height);
        let mut b = s.sim.buildings()[0].clone();
        b.size = (w, h);
        b.hp = hp;
        let centre = (
            240.0 + (f32::from(w) - f32::from(h)) * 15.,
            200. + f32::from(w + h) * 7.5,
        );
        let mut expected = vec![BLANK; (SIZE.0 * SIZE.1) as usize];
        // Read the uncropped source independently, in painter order.
        for i in 0..total {
            let frame = pips
                .decode_frame_canvas(if i < filled { colour } else { 0 })
                .unwrap();
            let slot = total - 1 - i;
            for (n, index) in frame.into_iter().enumerate().filter(|(_, k)| *k != 0) {
                let px = x + slot * 4 + n % 16 - 3;
                let py = y - slot * 2 + n / 16 - 5;
                expected[py * SIZE.0 as usize + px] = palette.rgba(index);
            }
        }
        let hover = draw(&s, &b, centre, 1., false);
        let select = draw(&s, &b, centre, 1., true);
        for (n, &c) in expected.iter().enumerate() {
            let (x, y) = (n % SIZE.0 as usize, n / SIZE.0 as usize);
            assert_eq!(
                at(&hover, x, y),
                c,
                "hover {w}x{h} height {height} hp {hp} at {x},{y}"
            );
            if c != BLANK {
                assert_eq!(at(&select, x, y), c, "selected {w}x{h} at {x},{y}");
            }
        }
    }
}

// Five raw SHP frames. A second point overlaps the next icon so drawing
// in the opposite order changes the result even for a full strip.
fn authored(missing_red: bool) -> AssetFs {
    let mut sheet = Vec::new();
    for v in [0u16, 16, 16, 5] {
        sheet.extend(v.to_le_bytes());
    }
    for n in 0..5 {
        for v in [3u16, 5, 10, 7] {
            sheet.extend(v.to_le_bytes());
        }
        sheet.extend(1u32.to_le_bytes());
        sheet.extend([0; 8]);
        sheet.extend((128u32 + n * 70).to_le_bytes());
    }
    for n in 1..=5 {
        let mut pixels = [0; 70];
        pixels[20] = 6;
        pixels[4] = n;
        sheet.extend(pixels);
    }
    if missing_red {
        sheet.pop();
    }
    let mut palette = vec![0; 768];
    for i in 1..=6 {
        palette[i * 3] = i as u8 * 8;
    }
    AssetFs::from_files(vec![
        ("PIPS.SHP".into(), sheet),
        ("PALETTE.PAL".into(), palette),
    ])
}

#[test]
fn building_health_keeps_native_steps_and_clips_to_the_world() {
    let fs = authored(false);
    let pal = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    let s = scene(&fs, 1);
    assert!(s.building_ui.occupant_icons[6..]
        .iter()
        .all(Option::is_none));
    let mut b = s.sim.buildings()[0].clone();
    b.size = (1, 1);
    b.hp = 128;
    for (zoom, slots) in [(0.1, 1), (0.5, 3), (1., 7), (2., 15)] {
        let frame = draw(&s, &b, (230., 230.), zoom, false);
        let left = 230 - (30. * zoom).round() as usize;
        let top = 230 - (15. * zoom).round() as usize;
        let fill = (slots / 2).max(1);
        for i in 0..slots {
            let index = if i < slots - fill { 1 } else { 3 };
            assert_eq!(
                at(&frame, left + 6 + 4 * i, top - 1 - 2 * i),
                pal.rgba(index)
            );
        }
        assert_eq!(at(&frame, left + 2, top + 1), pal.rgba(6));
        assert_eq!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|c| **c != BLANK)
                .count(),
            slots + 1
        );
    }
    let tall = scene(&fs, 6);
    let mut building = tall.sim.buildings()[0].clone();
    building.role = Role::ConstructionYard;
    let roof = draw(&tall, &building, (240., 260.), 1., true);
    assert_eq!(at(&roof, 210, 125), [255; 4]);
    assert_eq!(at(&roof, 209, 126), BLANK);
    assert_eq!(at(&roof, 120, 192), [255; 4]);
    assert_eq!(at(&roof, 120, 193), BLANK);
    assert_eq!(at(&roof, 180, 140), BLANK);
    let world = (SIZE.0 - WIDTH) as usize;
    for centre in [(world as f32 + 8., 220.), (9., 20.)] {
        let frame = draw(&s, &b, centre, 1., true);
        assert!(frame.iter().any(|&c| c != 0));
        for row in frame.as_chunks::<{ SIZE.0 as usize * 4 }>().0 {
            assert!(row[world * 4..].iter().all(|&b| b == 0));
        }
    }
    let fallback = scene(&authored(true), 1);
    let absent = scene(&AssetFs::from_files(vec![]), 1);
    let plain = draw(&fallback, &b, (230., 230.), 1., false);
    assert_eq!(plain, draw(&absent, &b, (230., 230.), 1., false));
    assert!(plain.as_chunks::<4>().0.contains(&[255, 238, 74, 255]));
}
