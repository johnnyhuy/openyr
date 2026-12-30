use super::*;
use yr_sim::{terrain::Loco, Fix, GarrisonType, TerrainGrid};

fn office(fs: &AssetFs, map: &str, person: &str) -> Session {
    let mut s = hall();
    let names = SidebarNames::load_with_cancel(fs, &|| false).unwrap();
    let map = IniFile::parse(map);
    let mut base = IniFile::parse(&format!(
        "[BuildingTypes]\n0=HALL\n[HALL]\nStrength=256\n[InfantryTypes]\n0=GUEST\n[GUEST]\nOccupier=yes\nOccupyPip={person}\n"
    ));
    base.merge_from(&map);
    let rules = Rules::load(&base, &IniFile::parse("[HALL]\nFoundation=4x4\nHeight=6\n"));
    s.building_ui = BuildingUi::load(fs, &rules, &map, &["HALL".into(), "GUEST".into()], &names);
    s.sim.set_terrain(TerrainGrid::new(0, 0, 16, 16));
    s.sim
        .configure_garrisons(vec![GarrisonType::Building(2), GarrisonType::Infantry]);
    s
}

fn enter(s: &mut Session, row: i32) {
    let id = s.sim.next_id_peek();
    let building = s.sim.buildings()[0].id;
    s.sim.step(&[
        Command::Spawn {
            kind: 1,
            x: Fix::from_int(3),
            y: Fix::from_int(row),
            loco: Loco::Foot,
            speed: Fix::ONE,
            hp: 100,
            armor: 0,
            weapon: None,
        },
        Command::AssignOwner {
            id,
            owner: OWNER_PLAYER,
        },
        Command::EnterBuilding { id, building },
    ]);
}

#[test]
fn occupant_map_section_controls_only_its_own_marker() {
    let fs = AssetFs::from_files(vec![]);
    for (map, index) in [
        ("", 11),
        ("[OTHER]\nSight=18\n", 11),
        ("[guest]\nSight=18\n", 1),
        ("[Guest]\nSight=18\nOccupyPip=PersonBlue\n", 11),
        ("[Guest]\nOccupyPip=personRED\n", 10),
    ] {
        let s = office(&fs, map, "PersonBlue");
        assert_eq!(s.building_ui.kinds[1].occupant_frame, index, "{map}");
    }
}

#[test]
fn occupant_marks_keep_their_size_and_clip_at_the_sidebar() {
    let s = office(&AssetFs::from_files(vec![]), "", "PersonBlue");
    let b = &s.sim.buildings()[0];
    let world = (SIZE.0 - WIDTH) as usize;
    let empty = [76, 82, 91, 255];
    for zoom in [0.5, 1., 2.] {
        // Align the first mark two pixels inside the world. The remaining
        // column and the entire second mark would cross the sidebar.
        let centre = (world as f32 - 5. + 120. * zoom, 220.);
        let pixels = draw(&s, b, centre, zoom, false);
        for y in 211..219 {
            for x in world - 3..world + 8 {
                let visible = (world - 2..world).contains(&x) && (212..218).contains(&y);
                assert_eq!(at(&pixels, x, y), if visible { empty } else { BLANK });
            }
        }
    }
}

#[test]
fn retail_occupant_icons_overlap_at_the_ground_edge() {
    let dir = crate::retail_directory();
    if !dir.is_dir() {
        return;
    }
    let fs = AssetFs::open(&dir).unwrap();
    let pips = ShpFile::parse(fs.read("PIPS.SHP").unwrap()).unwrap();
    let palette = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
    for (person, map, filled) in [
        ("PersonBlue", "", 11),
        ("PersonBlue", "[GUEST]\nSight=18\n", 1),
        (
            "PersonBlue",
            "[GUEST]\nSight=18\nOccupyPip=PersonBlue\n",
            11,
        ),
        ("PersonRed", "", 10),
        ("PersonPurple", "", 12),
    ] {
        let mut s = office(&fs, map, person);
        for n in 0..=2 {
            if n > 0 {
                enter(&mut s, 3 + n as i32);
            }
            let b = &s.sim.buildings()[0];
            assert_eq!(s.sim.occupants(b.id).len(), n);
            // The 4x4 foundation is centred at (240,220). Read the full
            // source canvases, including clear pixels outside both slots.
            let mut row = [[BLANK; 20]; 18];
            for i in 0..2 {
                let frame = pips
                    .decode_frame_canvas(if i < n { filled } else { 6 })
                    .unwrap();
                for (k, pixel) in frame.into_iter().enumerate() {
                    if pixel != 0 {
                        row[k / 16 + 2 * i][k % 16 + 4 * i] = palette.rgba(pixel);
                    }
                }
            }
            for selected in [false, true] {
                let pixels = draw(&s, b, (240., 220.), 1., selected);
                for (j, line) in row.iter().enumerate() {
                    for (i, c) in line.iter().enumerate() {
                        assert_eq!(
                            at(&pixels, 118 + i, 211 + j),
                            *c,
                            "{person} {map} occupied {n} at {i},{j}"
                        );
                    }
                }
            }
        }
    }
}
