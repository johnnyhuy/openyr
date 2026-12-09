use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const VEHICLE: &str = "OYRPC";

const RULES: &str = r#"[VehicleTypes]
9901=OYRPC

[OYRPC]
Name=Patchcrawler
Strength=450
Cost=400
Speed=7
Sight=8
Armor=light
Owner=Americans
TechLevel=2
Prerequisite=GAWEAP
Primary=OYRPulse

[OYRPulse]
Damage=73
ROF=24
Range=8
Speed=48
Projectile=OYRPulseBolt
Warhead=OYRPulseWH

[OYRPulseBolt]
Image=OYRBOLT

[OYRPulseWH]
Verses=100%,100%,100%,100%,100%,100%,100%,100%,100%,100%,100%
"#;

const ART: &str = "[OYRPC]\nVoxel=no\nCameo=OYRPCICON\n";

const HULL: [&[u8; 17]; 17] = [
    b".......O.O.......",
    b".......O.O.......",
    b".......O.O.......",
    b"......OOOOO......",
    b"....==OO#OO==....",
    b"...==O#####O==...",
    b"..===O#OOO#O===..",
    b"..===O#O+O#O===..",
    b"..===O#O+O#O===..",
    b"..===O#OOO#O===..",
    b"..===O#####O===..",
    b"..===OOOOOOO===..",
    b"..===OO#O#OO===..",
    b"...===O+O+O===...",
    b"....==OOOOO==....",
    b".....=======.....",
    b".................",
];

pub fn install(gamedir: &Path) -> io::Result<PathBuf> {
    if !fs::metadata(gamedir)?.is_dir() {
        return Err(io::Error::other("expected an existing game directory"));
    }
    let parent = gamedir.join("addons");
    fs::create_dir_all(&parent)?;
    let dir = parent.join("patchcrawler");
    fs::create_dir(&dir)?;
    let write = || {
        let assets = dir.join("assets");
        fs::create_dir(&assets)?;
        fs::write(dir.join("rulesmd.ini"), RULES)?;
        fs::write(dir.join("artmd.ini"), ART)?;
        fs::write(assets.join(format!("{VEHICLE}.SHP")), vehicle_sprite())?;
        fs::write(assets.join("OYRPCICON.SHP"), cameo_sprite())?;
        fs::write(
            assets.join("OYRBOLT.SHP"),
            shp(
                5,
                5,
                &[vec![
                    0, 0, 27, 0, 0, 0, 28, 29, 28, 0, 27, 29, 31, 29, 27, 0, 28, 29, 28, 0, 0, 0,
                    27, 0, 0,
                ]],
            ),
        )
    };
    if let Err(error) = write() {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(dir)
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

fn cameo_sprite() -> Vec<u8> {
    const WIDTH: u16 = 60;
    const HEIGHT: u16 = 48;
    let width = usize::from(WIDTH);
    let mut frame = vec![2; width * usize::from(HEIGHT)];
    for (y, row) in HULL.iter().enumerate() {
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

fn vehicle_sprite() -> Vec<u8> {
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
                    HULL.get(source_y as usize)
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

fn shp(width: u16, height: u16, frames: &[Vec<u8>]) -> Vec<u8> {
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
