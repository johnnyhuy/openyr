use super::addon_support::{self, shp, Hull};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const SKIMMER: &str = "OYRSKIM";
pub const LEVEE: &str = "OYRLEVEE";

const CAMEO_BACKGROUND: u8 = 176;

const RULES: &str = r#"[VehicleTypes]
9902=OYRSKIM
9903=OYRLEVEE

[OYRSKIM]
Name=Silt Skimmer
Strength=235
Cost=550
Speed=10
Sight=8
Armor=light
Owner=Americans
TechLevel=2
Prerequisite=GAWEAP
Primary=OYRSkimBurst

[OYRLEVEE]
Name=Levee Carrier
Strength=400
Cost=1050
Speed=4
Sight=7
Armor=heavy
Owner=Americans
TechLevel=2
Prerequisite=GAWEAP
Primary=OYRLeveeShell

[OYRSkimBurst]
Damage=32
ROF=30
Range=4.5
Speed=55
Projectile=OYRTideShot
Warhead=OYRSkimWH

[OYRLeveeShell]
Damage=95
ROF=72
Range=8
Speed=32
Projectile=OYRTideShot
Warhead=OYRLeveeWH

[OYRTideShot]
Image=OYRTIDES

[OYRSkimWH]
Verses=110%,110%,105%,100%,80%,60%,65%,55%,45%,100%,100%

[OYRLeveeWH]
Verses=35%,40%,45%,60%,85%,100%,100%,110%,110%,100%,100%
"#;

const ART: &str = "[OYRSKIM]\nVoxel=no\nCameo=OYRSKICO\n\n\
[OYRLEVEE]\nVoxel=no\nCameo=OYRLVICO\n";

const SKIMMER_HULL: Hull = [
    b"........+........",
    b".......O+O.......",
    b".......O#O.......",
    b"..=...OO#OO...=..",
    b"..=..OO###OO..=..",
    b"..=..O##+##O..=..",
    b".==.OO#+++OO.==..",
    b".===O##+++OO===..",
    b".===O###O###O===.",
    b".==OO#######OO==.",
    b".==O#OOOOOOO#O==.",
    b".==O#O.....O#O==.",
    b"..=OOO.....OOO=..",
    b"...==.......==...",
    b"....=.......=....",
    b".................",
    b".................",
];

const LEVEE_HULL: Hull = [
    b".....+..+..+.....",
    b".....O..O..O.....",
    b".....#..#..#.....",
    b"..==.O..O..O.==..",
    b".===OOOOOOOOO===.",
    b".===O#O#O#O#O===.",
    b".===O#O#O#O#O===.",
    b".===OOOOOOOOO===.",
    b".===OO#####OO===.",
    b".===O#+++++#O===.",
    b".===O#+++++#O===.",
    b".===OO#####OO===.",
    b".===OOOOOOOOO===.",
    b".===OO+OOO+OO===.",
    b"..==============.",
    b"...============..",
    b".................",
];

pub fn install(gamedir: &Path) -> io::Result<PathBuf> {
    addon_support::install(gamedir, "tideline", RULES, ART, |assets| {
        addon_support::write_vehicle(assets, SKIMMER, "OYRSKICO", &SKIMMER_HULL, CAMEO_BACKGROUND)?;
        addon_support::write_vehicle(assets, LEVEE, "OYRLVICO", &LEVEE_HULL, CAMEO_BACKGROUND)?;
        fs::write(
            assets.join("OYRTIDES.SHP"),
            shp(3, 3, &[vec![0, 27, 0, 27, 31, 27, 0, 27, 0]]),
        )
    })
}
