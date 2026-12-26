//! A firing pose stays with the visible flight after the vehicle moves,
//! turns, settles or disappears.
use super::{elevation, level, valid_tilt, Muzzles, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Record", into = "Record")]
pub struct TrailLaunch {
    pub(in crate::effects) kind: u16,
    pub(in crate::effects) facing: u8,
    pub(in crate::effects) mode: Option<u8>,
    pub(in crate::effects) secondary: bool,
    pub(in crate::effects) follow_up: bool,
    pub(in crate::effects) travelled: f32,
    pub(in crate::effects) height: u32,
    pub(in crate::effects) tilt: [i8; 2],
}

impl TrailLaunch {
    pub(in crate::effects) fn matches(&self, muzzles: &Muzzles, weapon: u64) -> bool {
        muzzles.source(self.kind, self.mode, self.secondary) == Some(weapon)
    }

    pub(in crate::effects) fn at(
        mut self,
        grid: Option<&yr_sim::TerrainGrid>,
        position: Point,
    ) -> Self {
        self.height = elevation(grid, position);
        self
    }

    pub(in crate::effects) fn valid_pose(&self) -> bool {
        // A cell at the maximum level can still have a rising ramp.
        self.height <= 256 * 256 && valid_tilt(self.tilt)
    }
}

// Both histories have a u16 byte budget. Combining the two flags makes
// even a pair of negative angles fit in the space of a level record.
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
            follow_up,
            travelled,
            height,
            tilt,
        } = launch;
        if level(&tilt) {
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
            let flags = u8::from(secondary) | (u8::from(follow_up) << 1);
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
                follow_up,
                travelled,
                height: height.unwrap_or_default(),
                tilt: [0; 2],
            },
            Record::Tilted(kind, facing, mode, flags, travelled, height, tilt) => {
                if flags > 3 || level(&tilt) {
                    return Err(super::INVALID);
                }
                Self {
                    kind,
                    facing,
                    mode,
                    secondary: flags & 1 != 0,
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
    fn level_launches_keep_their_shape_and_tilted_launches_preserve_both_flags() {
        for (row, height) in [
            ("[5,64,null,false,false,0.0]", 0),
            ("[5,64,null,false,false,0.0,768]", 768),
        ] {
            let mut launch: TrailLaunch = serde_json::from_str(row).unwrap();
            assert_eq!((launch.height, launch.tilt), (height, [0; 2]));
            assert_eq!(serde_json::to_string(&launch).unwrap(), row);
            launch.tilt = [-45, 45];
            for flags in 0..4 {
                launch.secondary = flags & 1 != 0;
                launch.follow_up = flags & 2 != 0;
                let data = serde_json::to_vec(&launch).unwrap();
                assert_eq!(
                    serde_json::from_slice::<TrailLaunch>(&data).unwrap(),
                    launch
                );
            }
        }
        for bad in [
            "[5,64,null,4,0.0,768,[0,44]]",
            "[5,64,null,3,0.0,768,[0,0]]",
        ] {
            assert!(serde_json::from_str::<TrailLaunch>(bad).is_err());
        }
    }
}
