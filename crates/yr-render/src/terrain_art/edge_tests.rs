use super::tests::{cell, diamond};
use super::*;
use yr_formats::IniFile;

fn fixture() -> (TileSetIndex, Vec<(String, Vec<u8>)>) {
    let ini = "[General]\nPaveTile=1\nClearToPaveLat=2\nMiscPaveTile=3\n\
         [TileSet0000]\nFileName=Clear\nTilesInSet=1\n\
         [TileSet0001]\nFileName=Floor\nTilesInSet=1\n\
         [TileSet0002]\nFileName=Rim\nTilesInSet=16\n\
         [TileSet0003]\nFileName=Trim\nTilesInSet=1\n";
    let index = TileSetIndex::parse(&IniFile::parse(ini), "tem").unwrap();
    let mut files: Vec<_> = index
        .files
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut file = diamond(1 + i as u8);
            // Visual transitions can differ from the simulation terrain.
            if i == 1 {
                file[61] = 14;
            }
            (name.clone(), file)
        })
        .collect();
    files.push(("TEMPERATMD.INI".into(), ini.as_bytes().to_vec()));
    (index, files)
}

fn cross(mask: u8) -> [IsoTile; 5] {
    let mut cells = [cell(1, 1), cell(1, 0), cell(2, 1), cell(1, 2), cell(0, 1)];
    cells[0].tile = Some(1);
    for (i, neighbour) in cells[1..].iter_mut().enumerate() {
        if mask & (1 << i) == 0 {
            neighbour.tile = Some([1, 7, 18, 1][i]);
        }
    }
    cells
}

#[test]
fn ground_choice_recalculates_every_edge_from_the_original_neighbours() {
    let (index, files) = fixture();
    let fs = AssetFs::from_files(files);
    for mask in 0..16 {
        let mut cells = cross(mask);
        for source in [1, 12] {
            cells[0].tile = Some(source);
            let art = TerrainArt::load(&fs, &index, &cells, &|| false).unwrap();
            let expected = if mask == 0 { 2 } else { 3 + mask };
            assert_eq!(
                art.at(cells[0]).unwrap().1.pixels[0],
                expected,
                "mask {mask}"
            );
            if cells[3].tile == Some(18) {
                assert_eq!(art.at(cells[3]).unwrap().1.pixels[0], 19);
            }
        }
    }
}

#[test]
fn ground_choice_falls_back_on_incomplete_or_incompatible_edges() {
    let (index, files) = fixture();
    let cells = cross(15);
    let read = |files, cells: &[IsoTile], budget| {
        let fs = AssetFs::from_files(files);
        let art = TerrainArt::load_with_budget(&fs, &index, cells, &|| false, budget).unwrap();
        art.at(cells[0]).unwrap().1.pixels[0]
    };
    assert_eq!(read(files.clone(), &cells[..4], OPTIONAL_BYTES), 2);
    assert_eq!(read(files.clone(), &cells, 0), 2);
    let mut gap = cells;
    gap[1].level = 1;
    assert_eq!(read(files.clone(), &gap, OPTIONAL_BYTES), 2);
    for (id, byte, value) in [(1, 62, 1), (17, 62, 1), (17, 60, 1), (17, 72, 0)] {
        let mut wrong = files.clone();
        wrong[id].1[byte] = value;
        assert_eq!(read(wrong, &cells, OPTIONAL_BYTES), 2);
    }
    let mut duplicate = cells.to_vec();
    duplicate.push(cells[2]);
    assert_eq!(read(files.clone(), &duplicate, OPTIONAL_BYTES), 2);
    let mut missing = files;
    missing.remove(17);
    assert_eq!(read(missing, &cells, OPTIONAL_BYTES), 2);
}

#[test]
fn ground_choice_keeps_simulation_terrain_and_overlays_under_edges() {
    use yr_assets::Theater;
    use yr_sim::terrain::{Ground, Overlay};

    let (index, files) = fixture();
    let mut fs = AssetFs::from_files(files);
    let mut map = yr_formats::MapFile::parse(
        "[Map]\nTheater=TEMPERATE\nSize=0,0,16,16\nLocalSize=0,0,16,16\n[IsoMapPack5]\n1=CAAEABUAAAAAEQAA\n",
    ).unwrap();
    map.tiles = cross(15).to_vec();
    map.overlay[513] = 0;
    let art = TerrainArt::load(&fs, &index, &map.tiles, &|| false).unwrap();
    assert_eq!(art.at(map.tiles[0]).unwrap().1.terrain_type, 13);
    let grid = crate::build_terrain(&mut fs, &map, &["WALL".into()], Theater::Temperate).unwrap();
    let centre = grid.cell(1, 1).unwrap();
    assert_eq!(
        (centre.ground, centre.overlay),
        (Ground::Rough, Overlay::Wall)
    );
}
