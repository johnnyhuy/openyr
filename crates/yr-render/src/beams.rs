//! Resolved weapon beam styles from rules and `PALETTE.PAL`.

use yr_formats::{IniFile, Palette};
use yr_rules::{Rules, WeaponType};

pub const DEFAULT_LASER_DURATION: u64 = 10;
pub const MAX_LASER_DURATION: u64 = 600;
/// Provisional lifetime until compared with the original game.
pub const ELECTRIC_BOLT_DURATION: u64 = 15;
pub const RAD_BEAM_DURATION: u64 = 15;
pub const RAD_BEAM_AMPLITUDE_LEPTONS: u16 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserColor {
    House,
    Fixed { inner: [u8; 3], outer: [u8; 3] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeamStyle {
    Laser {
        duration: u64,
        color: LaserColor,
        outer_spread: [u8; 3],
    },
    ElectricBolt {
        primary: [u8; 3],
        core: [u8; 3],
        duration: u64,
    },
    RadBeam {
        color: [u8; 3],
        duration: u64,
        amplitude: u16,
    },
}

/// Deterministic mixer for presentation-only beam variation. Never uses the
/// simulation's random number stream.
pub fn beam_hash(tick: u64, shooter: u32, salt: u64) -> u64 {
    let mut x = tick
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(u64::from(shooter).wrapping_mul(0xbf58_476d_1ce4_e5b9))
        .wrapping_add(salt.wrapping_mul(0x94d0_49bb_1331_11eb));
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl BeamStyle {
    pub fn for_weapon(
        rules: &Rules,
        ini: &IniFile,
        weapon: &WeaponType,
        palette: Option<&Palette>,
    ) -> Option<Self> {
        if !weapon.defined {
            return None;
        }
        let section = ini.section(&weapon.id)?;
        if weapon.is_laser == Some(true) {
            let duration = if section.get("LaserDuration").is_some() {
                let raw = weapon.laser_duration?;
                let ticks = u64::try_from(raw).ok()?;
                if !(1..=MAX_LASER_DURATION).contains(&ticks) {
                    return None;
                }
                ticks
            } else {
                DEFAULT_LASER_DURATION
            };
            if section.get("IsHouseColor").is_some() && weapon.is_house_color.is_none() {
                return None;
            }
            let outer_spread = if section.get("LaserOuterSpread").is_some() {
                weapon.laser_outer_spread?
            } else {
                [0, 0, 0]
            };
            let color = if weapon.is_house_color == Some(true) {
                LaserColor::House
            } else {
                let inner = weapon.laser_inner_color?;
                let outer = if section.get("LaserOuterColor").is_some() {
                    weapon.laser_outer_color?
                } else {
                    [0, 0, 0]
                };
                if inner == [0, 0, 0] && outer == [0, 0, 0] && outer_spread == [0, 0, 0] {
                    return None;
                }
                LaserColor::Fixed { inner, outer }
            };
            return Some(Self::Laser {
                duration,
                color,
                outer_spread,
            });
        }
        if weapon.is_electric_bolt == Some(true) {
            if section.get("IsAlternateColor").is_some() && weapon.is_alternate_color.is_none() {
                return None;
            }
            let palette = palette?;
            let primary_index = if weapon.is_alternate_color == Some(true) {
                5
            } else {
                10
            };
            let [pr, pg, pb, _] = palette.rgba(primary_index);
            let [cr, cg, cb, _] = palette.rgba(15);
            let primary = [pr, pg, pb];
            let core = [cr, cg, cb];
            if primary == [0, 0, 0] && core == [0, 0, 0] {
                return None;
            }
            return Some(Self::ElectricBolt {
                primary,
                core,
                duration: ELECTRIC_BOLT_DURATION,
            });
        }
        if weapon.is_rad_beam == Some(true) {
            let warhead = rules.warheads.get(weapon.warhead.as_deref()?)?;
            if !warhead.defined {
                return None;
            }
            if ini
                .section(&warhead.id)
                .and_then(|s| s.get("Temporal"))
                .is_some()
                && warhead.temporal.is_none()
            {
                return None;
            }
            let color = if warhead.temporal == Some(true) {
                rules.globals.chrono_beam_color?
            } else {
                rules.globals.rad_color?
            };
            if color == [0, 0, 0] {
                return None;
            }
            return Some(Self::RadBeam {
                color,
                duration: RAD_BEAM_DURATION,
                amplitude: RAD_BEAM_AMPLITUDE_LEPTONS,
            });
        }
        None
    }

    pub fn duration(self) -> u64 {
        match self {
            Self::Laser { duration, .. }
            | Self::ElectricBolt { duration, .. }
            | Self::RadBeam { duration, .. } => duration,
        }
    }

    pub fn alive(self, age: u64) -> bool {
        age < self.duration()
    }

    /// Resolve inner and outer colours for a laser on this tick and shooter.
    pub fn laser_colors(
        self,
        house_color: [u8; 3],
        tick: u64,
        shooter: u32,
    ) -> Option<([u8; 3], [u8; 3])> {
        let Self::Laser {
            color,
            outer_spread,
            ..
        } = self
        else {
            return None;
        };
        let (inner, base_outer) = match color {
            LaserColor::House => (house_color, house_color.map(|c| c / 2)),
            LaserColor::Fixed { inner, outer } => (inner, outer),
        };
        let outer = std::array::from_fn(|channel| {
            let limit = outer_spread[channel];
            if limit == 0 {
                return base_outer[channel];
            }
            let offset = (beam_hash(tick, shooter, channel as u64) % (u64::from(limit) + 1)) as u8;
            base_outer[channel].saturating_add(offset)
        });
        Some((inner, outer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yr_assets::AssetFs;

    fn sample_palette() -> Palette {
        let mut raw = [0u8; 768];
        // Index 5: yellow (63, 63, 21) -> [255, 255, 85]
        raw[5 * 3..5 * 3 + 3].copy_from_slice(&[63, 63, 21]);
        // Index 10: blue (20, 20, 63) -> [81, 81, 255]
        raw[10 * 3..10 * 3 + 3].copy_from_slice(&[20, 20, 63]);
        // Index 15: white (63, 63, 63) -> [255, 255, 255]
        raw[15 * 3..15 * 3 + 3].copy_from_slice(&[63, 63, 63]);
        Palette::parse(&raw).unwrap()
    }

    fn resolve(ini_text: &str, weapon: &str, pal: Option<&Palette>) -> Option<BeamStyle> {
        let ini = IniFile::parse(ini_text);
        let rules = Rules::load(&ini, &IniFile::default());
        let w = rules.weapons.get(weapon)?;
        BeamStyle::for_weapon(&rules, &ini, w, pal)
    }

    #[test]
    fn resolves_lasers_bolts_and_rad_beams_with_defaults() {
        let pal = sample_palette();
        let text = "\
[VehicleTypes]
0=U
[U]
WeaponCount=6
Weapon1=DefaultLaser
Weapon2=FixedLaser
Weapon3=BoltNormal
Weapon4=BoltAlt
Weapon5=RadGun
Weapon6=ChronoGun
[DefaultLaser]
IsLaser=yes
IsHouseColor=yes
[FixedLaser]
IsLaser=yes
LaserDuration=15
LaserInnerColor=255,0,0
LaserOuterColor=0,0,0
LaserOuterSpread=20,40,40
[BoltNormal]
IsElectricBolt=yes
[BoltAlt]
IsElectricBolt=yes
IsAlternateColor=yes
[RadGun]
IsRadBeam=yes
Warhead=RadWH
[ChronoGun]
IsRadBeam=yes
Warhead=ChronoWH
[RadWH]
[ChronoWH]
Temporal=yes
[Radiation]
RadColor=0,255,0
[AudioVisual]
ChronoBeamColor=128,200,255
";
        let default_laser = resolve(text, "DefaultLaser", Some(&pal)).unwrap();
        assert_eq!(
            default_laser,
            BeamStyle::Laser {
                duration: DEFAULT_LASER_DURATION,
                color: LaserColor::House,
                outer_spread: [0, 0, 0],
            }
        );
        assert!(default_laser.alive(0));
        assert!(default_laser.alive(9));
        assert!(!default_laser.alive(10));
        assert_eq!(
            default_laser.laser_colors([40, 120, 240], 7, 3),
            Some(([40, 120, 240], [20, 60, 120]))
        );

        let fixed = resolve(text, "FixedLaser", Some(&pal)).unwrap();
        assert_eq!(
            fixed,
            BeamStyle::Laser {
                duration: 15,
                color: LaserColor::Fixed {
                    inner: [255, 0, 0],
                    outer: [0, 0, 0],
                },
                outer_spread: [20, 40, 40],
            }
        );
        let (inner_a, outer_a) = fixed.laser_colors([0; 3], 10, 1).unwrap();
        let (inner_b, outer_b) = fixed.laser_colors([0; 3], 10, 1).unwrap();
        assert_eq!(inner_a, [255, 0, 0]);
        assert_eq!((inner_a, outer_a), (inner_b, outer_b));
        assert!(outer_a[0] <= 20 && outer_a[1] <= 40 && outer_a[2] <= 40);
        // Different ticks or shooters vary deterministically within spread bounds.
        let varied = (10..30).any(|t| fixed.laser_colors([0; 3], t, 1).unwrap().1 != outer_a);
        assert!(varied, "outer spread should vary across ticks");

        assert_eq!(
            resolve(text, "BoltNormal", Some(&pal)),
            Some(BeamStyle::ElectricBolt {
                primary: [81, 81, 255],
                core: [255, 255, 255],
                duration: ELECTRIC_BOLT_DURATION,
            })
        );
        assert_eq!(
            resolve(text, "BoltAlt", Some(&pal)),
            Some(BeamStyle::ElectricBolt {
                primary: [255, 255, 85],
                core: [255, 255, 255],
                duration: ELECTRIC_BOLT_DURATION,
            })
        );
        assert_eq!(
            resolve(text, "RadGun", Some(&pal)),
            Some(BeamStyle::RadBeam {
                color: [0, 255, 0],
                duration: RAD_BEAM_DURATION,
                amplitude: RAD_BEAM_AMPLITUDE_LEPTONS,
            })
        );
        assert_eq!(
            resolve(text, "ChronoGun", Some(&pal)),
            Some(BeamStyle::RadBeam {
                color: [128, 200, 255],
                duration: RAD_BEAM_DURATION,
                amplitude: RAD_BEAM_AMPLITUDE_LEPTONS,
            })
        );
    }

    #[test]
    fn rejects_missing_or_hostile_beam_rules() {
        let pal = sample_palette();
        let black_pal = Palette::parse(&[0u8; 768]).unwrap();
        let wrap = |body: &str, globals: &str| {
            format!("[VehicleTypes]\n0=U\n[U]\nPrimary=W\n[W]\n{body}\n{globals}")
        };
        let cases = [
            // Missing or bad laser duration
            ("IsLaser=yes\nIsHouseColor=yes\nLaserDuration=0", ""),
            ("IsLaser=yes\nIsHouseColor=yes\nLaserDuration=-5", ""),
            ("IsLaser=yes\nIsHouseColor=yes\nLaserDuration=601", ""),
            ("IsLaser=yes\nIsHouseColor=yes\nLaserDuration=abc", ""),
            // Missing or bad laser colours
            ("IsLaser=yes", ""),
            ("IsLaser=yes\nLaserInnerColor=256,0,0", ""),
            (
                "IsLaser=yes\nLaserInnerColor=255,0,0\nLaserOuterColor=-1,0,0",
                "",
            ),
            (
                "IsLaser=yes\nLaserInnerColor=255,0,0\nLaserOuterSpread=1,2",
                "",
            ),
            ("IsLaser=yes\nIsHouseColor=maybe", ""),
            (
                "IsLaser=yes\nLaserInnerColor=0,0,0\nLaserOuterColor=0,0,0",
                "",
            ),
            // Bad bolt fields
            ("IsElectricBolt=yes\nIsAlternateColor=maybe", ""),
            // Missing or bad rad beam fields
            ("IsRadBeam=yes", "[Radiation]\nRadColor=0,255,0"),
            (
                "IsRadBeam=yes\nWarhead=MissingWH",
                "[Radiation]\nRadColor=0,255,0",
            ),
            (
                "IsRadBeam=yes\nWarhead=WH\n[WH]\nTemporal=maybe",
                "[Radiation]\nRadColor=0,255,0",
            ),
            ("IsRadBeam=yes\nWarhead=WH\n[WH]", ""),
            (
                "IsRadBeam=yes\nWarhead=WH\n[WH]",
                "[Radiation]\nRadColor=0,0,0",
            ),
            (
                "IsRadBeam=yes\nWarhead=WH\n[WH]\nTemporal=yes",
                "[Radiation]\nRadColor=0,255,0",
            ),
            (
                "IsRadBeam=yes\nWarhead=WH\n[WH]\nTemporal=yes",
                "[AudioVisual]\nChronoBeamColor=999,0,0",
            ),
            // Excluded beam kinds draw nothing here
            ("IsMagBeam=yes", "[AudioVisual]\nMagnaBeamColor=255,200,255"),
            ("IsSonic=yes", ""),
        ];
        for (body, globals) in cases {
            let text = wrap(body, globals);
            assert_eq!(resolve(&text, "W", Some(&pal)), None, "case: {body}");
        }
        // Electric bolt without PALETTE.PAL or with all-black entries draws nothing.
        let bolt = wrap("IsElectricBolt=yes", "");
        assert_eq!(resolve(&bolt, "W", None), None);
        assert_eq!(resolve(&bolt, "W", Some(&black_pal)), None);
    }

    #[test]
    fn retail_buildable_beam_weapons_resolve_colours_and_durations() {
        let Some(dir) = crate::retail_support::install_dir() else {
            eprintln!("skip: retail install not present");
            return;
        };
        let fs = AssetFs::open(&dir).unwrap();
        let ini = fs.read_ini("RULESMD.INI").unwrap();
        let art = fs.read_ini("ARTMD.INI").unwrap();
        let rules = Rules::load(&ini, &art);
        let pal = Palette::parse(fs.read("PALETTE.PAL").unwrap()).unwrap();
        let mut found = Vec::new();
        for t in rules.technos() {
            let buildable =
                !t.owner.is_empty() && t.tech_level.is_some_and(|level| (0..=10).contains(&level));
            if !buildable {
                continue;
            }
            for weapon_id in t.all_weapons() {
                let Some(w) = rules.weapons.get(weapon_id) else {
                    continue;
                };
                if w.is_laser == Some(true)
                    || w.is_electric_bolt == Some(true)
                    || w.is_rad_beam == Some(true)
                {
                    let style = BeamStyle::for_weapon(&rules, &ini, w, Some(&pal))
                        .unwrap_or_else(|| panic!("{}/{} must resolve", t.id, w.id));
                    found.push((t.id.clone(), w.id.clone(), style));
                }
            }
        }
        for (techno, weapon, style) in &found {
            println!("{techno:8} {weapon:18} {style:?}");
        }
        let expected = [
            (
                "SHK",
                "ElectricBolt",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "SHK",
                "AssaultBolt",
                BeamStyle::ElectricBolt {
                    primary: [255, 255, 85],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "SHK",
                "ElectricBoltE",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "DESO",
                "RadBeamWeapon",
                BeamStyle::RadBeam {
                    color: [0, 255, 0],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "DESO",
                "RadBeamWeaponE",
                BeamStyle::RadBeam {
                    color: [0, 255, 0],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "CLEG",
                "NeutronRifle",
                BeamStyle::RadBeam {
                    color: [128, 200, 255],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "CLEG",
                "NeutronRifleE",
                BeamStyle::RadBeam {
                    color: [128, 200, 255],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "TTNK",
                "TankBolt",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "TTNK",
                "TankBoltE",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "SREF",
                "Comet",
                BeamStyle::Laser {
                    duration: 15,
                    color: LaserColor::House,
                    outer_spread: [0, 0, 0],
                },
            ),
            (
                "SREF",
                "SuperComet",
                BeamStyle::Laser {
                    duration: 15,
                    color: LaserColor::House,
                    outer_spread: [0, 0, 0],
                },
            ),
            (
                "FV",
                "CRElectricBolt",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "FV",
                "CRRadBeamWeapon",
                BeamStyle::RadBeam {
                    color: [0, 255, 0],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "FV",
                "CRNeutronRifle",
                BeamStyle::RadBeam {
                    color: [128, 200, 255],
                    duration: 15,
                    amplitude: 40,
                },
            ),
            (
                "FV",
                "CowShot",
                BeamStyle::Laser {
                    duration: 15,
                    color: LaserColor::Fixed {
                        inner: [216, 0, 184],
                        outer: [80, 0, 88],
                    },
                    outer_spread: [0, 0, 0],
                },
            ),
            (
                "TESLA",
                "CoilBolt",
                BeamStyle::ElectricBolt {
                    primary: [81, 81, 255],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "TESLA",
                "OPCoilBolt",
                BeamStyle::ElectricBolt {
                    primary: [255, 255, 85],
                    core: [255, 255, 255],
                    duration: ELECTRIC_BOLT_DURATION,
                },
            ),
            (
                "ATESLA",
                "PrismShot",
                BeamStyle::Laser {
                    duration: 15,
                    color: LaserColor::House,
                    outer_spread: [0, 0, 0],
                },
            ),
            (
                "ATESLA",
                "PrismSupport",
                BeamStyle::Laser {
                    duration: 15,
                    color: LaserColor::House,
                    outer_spread: [0, 0, 0],
                },
            ),
        ];
        let actual: Vec<_> = found
            .iter()
            .map(|(t, w, s)| (t.as_str(), w.as_str(), *s))
            .collect();
        assert_eq!(actual, expected);
    }
}
