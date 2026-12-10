use super::addon_support::{self, shp, Hull};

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

const HULL: Hull = [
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
    addon_support::install(gamedir, "patchcrawler", RULES, ART, |assets| {
        addon_support::write_vehicle(assets, VEHICLE, "OYRPCICON", &HULL, 2)?;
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
    })
}
