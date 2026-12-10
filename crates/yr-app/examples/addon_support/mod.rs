use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn install(
    gamedir: &Path,
    name: &str,
    rules: &str,
    art: &str,
    write_assets: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    if !fs::metadata(gamedir)?.is_dir() {
        return Err(io::Error::other("expected an existing game directory"));
    }
    let parent = gamedir.join("addons");
    fs::create_dir_all(&parent)?;
    let dir = parent.join(name);
    fs::create_dir(&dir)?;
    let write = || {
        let assets = dir.join("assets");
        fs::create_dir(&assets)?;
        fs::write(dir.join("rulesmd.ini"), rules)?;
        fs::write(dir.join("artmd.ini"), art)?;
        write_assets(&assets)
    };
    if let Err(error) = write() {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(dir)
}

pub type Hull = [&'static [u8; 17]; 17];

pub fn write_vehicle(
    assets: &Path,
    id: &str,
    cameo: &str,
    hull: &Hull,
    cameo_background: u8,
) -> io::Result<()> {
    fs::write(assets.join(format!("{id}.SHP")), vehicle_sprite(hull))?;
    fs::write(
        assets.join(format!("{cameo}.SHP")),
        cameo_sprite(hull, cameo_background),
    )
}

fn hull_colour(pixel: u8) -> u8 {
    match pixel {
        b'=' => 4,
        b'O' => 23,
        b'#' => 27,
        b'+' => 31,
        _ => 0,
    }
}

fn cameo_sprite(hull: &Hull, background: u8) -> Vec<u8> {
    const WIDTH: u16 = 60;
    const HEIGHT: u16 = 48;
    let width = usize::from(WIDTH);
    let mut frame = vec![background; width * usize::from(HEIGHT)];
    for (y, row) in hull.iter().enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            let colour = hull_colour(*pixel);
            if colour != 0 {
                let offset = (7 + y * 2) * width + 13 + x * 2;
                frame[offset..offset + 2].fill(colour);
                frame[offset + width..offset + width + 2].fill(colour);
            }
        }
    }
    shp(WIDTH, HEIGHT, &[frame])
}

fn vehicle_sprite(hull: &Hull) -> Vec<u8> {
    const SIZE: u16 = 25;
    const FACING: [(i32, i32); 8] = [
        (256, 0),
        (181, 181),
        (0, 256),
        (-181, 181),
        (-256, 0),
        (-181, -181),
        (0, -256),
        (181, -181),
    ];
    let mut frames = Vec::new();
    for (cos, sin) in FACING {
        let mut pixels = Vec::new();
        for y in -12..=12 {
            for x in -12..=12 {
                let source_x = (cos * x - sin * y + 128).div_euclid(256) + 8;
                let source_y = (sin * x + cos * y + 128).div_euclid(256) + 8;
                pixels.push(
                    hull.get(source_y as usize)
                        .and_then(|row| row.get(source_x as usize))
                        .copied()
                        .map_or(0, hull_colour),
                );
            }
        }
        frames.push(pixels);
    }
    let shadows: Vec<_> = frames
        .iter()
        .map(|frame| frame.iter().map(|&pixel| u8::from(pixel != 0)).collect())
        .collect();
    frames.extend(shadows);
    shp(SIZE, SIZE, &frames)
}

pub fn shp(width: u16, height: u16, frames: &[Vec<u8>]) -> Vec<u8> {
    let mut data = Vec::new();
    let count = u16::try_from(frames.len()).expect("demo frame count fits u16");
    for field in [0, width, height, count] {
        data.extend(field.to_le_bytes());
    }
    let mut offset = 8 + 24 * u32::from(count);
    for pixels in frames {
        for field in [0, 0, width, height] {
            data.extend(field.to_le_bytes());
        }
        data.extend(1u32.to_le_bytes());
        data.extend([0; 8]);
        data.extend(offset.to_le_bytes());
        offset += u32::try_from(pixels.len()).expect("demo frame length fits u32");
    }
    for pixels in frames {
        data.extend(pixels);
    }
    data
}
