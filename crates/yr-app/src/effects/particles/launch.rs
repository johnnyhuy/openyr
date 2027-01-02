//! A firing pose stays with the visible flight after the vehicle moves,
//! turns, settles or disappears.
use super::{elevation, level, valid_tilt, Gun, Muzzles, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Record", into = "Record")]
pub struct TrailLaunch {
    pub(in crate::effects) kind: u16,
    pub(in crate::effects) facing: u8,
    pub(in crate::effects) mode: Option<u8>,
    pub(in crate::effects) secondary: bool,
    pub(in crate::effects) elite: bool,
    pub(in crate::effects) follow_up: bool,
    pub(in crate::effects) travelled: f32,
    pub(in crate::effects) height: u32,
    pub(in crate::effects) tilt: [i8; 2],
}

impl TrailLaunch {
    pub(in crate::effects) fn matches(&self, muzzles: &Muzzles, weapon: u64) -> bool {
        muzzles.matches(self.kind, self.gun(), weapon)
    }

    pub(in crate::effects) fn gun(&self) -> Gun {
        Gun {
            mode: self.mode,
            secondary: self.secondary,
            elite: self.elite,
        }
    }

    pub(in crate::effects) fn at_altitude(
        mut self,
        grid: Option<&yr_sim::TerrainGrid>,
        position: Point,
        altitude: i32,
    ) -> Self {
        self.height = elevation(grid, position).saturating_add(altitude.max(0) as u32);
        self
    }

    pub(in crate::effects) fn valid_pose(&self) -> bool {
        // A cell at the maximum level can still have a rising ramp.
        self.height <= 256 * 256 && valid_tilt(self.tilt)
    }
}

// Both histories have a u16 byte budget. Combining the flags makes even a
// pair of negative angles fit in the space of a level record. An elite shot
// always uses that form, so the level one keeps the shape it had.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Record {
    Level(
        u16,
        u8,
        Option<u8>,
        bool,
        bool,
        f32,
        #[serde(default, skip_serializing_if = "Option::is_none")] Option<u32>,
    ),
    Tilted(u16, u8, Option<u8>, u8, f32, u32, [i8; 2]),
}

impl From<TrailLaunch> for Record {
    fn from(launch: TrailLaunch) -> Self {
        let TrailLaunch {
            kind,
            facing,
            mode,
            secondary,
            elite,
            follow_up,
            travelled,
            height,
            tilt,
        } = launch;
        if level(&tilt) && !elite {
            Self::Level(
                kind,
                facing,
                mode,
                secondary,
                follow_up,
                travelled,
                (height != 0).then_some(height),
            )
        } else {
            let flags = u8::from(secondary) | (u8::from(follow_up) << 1) | (u8::from(elite) << 2);
            Self::Tilted(kind, facing, mode, flags, travelled, height, tilt)
        }
    }
}

impl TryFrom<Record> for TrailLaunch {
    type Error = &'static str;

    fn try_from(record: Record) -> Result<Self, Self::Error> {
        Ok(match record {
            Record::Level(kind, facing, mode, secondary, follow_up, travelled, height) => Self {
                kind,
                facing,
                mode,
                secondary,
                elite: false,
                follow_up,
                travelled,
                height: height.unwrap_or_default(),
                tilt: [0; 2],
            },
            Record::Tilted(kind, facing, mode, flags, travelled, height, tilt) => {
                let elite = flags & 4 != 0;
                if flags > 7 || (level(&tilt) && !elite) {
                    return Err(super::INVALID);
                }
                Self {
                    kind,
                    facing,
                    mode,
                    secondary: flags & 1 != 0,
                    elite,
                    follow_up: flags & 2 != 0,
                    travelled,
                    height,
                    tilt,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_launches_keep_their_shape_and_others_preserve_every_flag() {
        for (row, height) in [
            ("[5,64,null,false,false,0.0]", 0),
            ("[5,64,null,false,false,0.0,768]", 768),
        ] {
            let mut launch: TrailLaunch = serde_json::from_str(row).unwrap();
            assert_eq!((launch.height, launch.tilt), (height, [0; 2]));
            assert_eq!(serde_json::to_string(&launch).unwrap(), row);
            // Only an elite one can be level in the longer form.
            for (flags, tilt) in (0..8)
                .map(|flags| (flags, [-45, 45]))
                .chain((4..8).map(|flags| (flags, [0; 2])))
            {
                launch.tilt = tilt;
                launch.secondary = flags & 1 != 0;
                launch.follow_up = flags & 2 != 0;
                launch.elite = flags & 4 != 0;
                let data = serde_json::to_vec(&launch).unwrap();
                assert_eq!(
                    serde_json::from_slice::<TrailLaunch>(&data).unwrap(),
                    launch
                );
            }
        }
        for bad in [
            "[5,64,null,8,0.0,768,[0,44]]",
            "[5,64,null,3,0.0,768,[0,0]]",
        ] {
            assert!(serde_json::from_str::<TrailLaunch>(bad).is_err());
        }
    }
}
