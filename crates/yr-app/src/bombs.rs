//! The fuse picture over everything that carries a bomb the player can see.
//! Art and timing: `docs/formats/rules.md` "C4 and Crazy Ivan".
use crate::session::Session;
use yr_assets::AssetFs;
use yr_formats::{Palette, ShpFile};
use yr_sim::OWNER_PLAYER;

/// `BOMBCURS.SHP` holds six pairs of frames, one for each sixth of the fuse.
const PICTURES: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    pub carrier: u32,
    pub frame: usize,
}

/// The two frames of a pair swap every `IvanIconFlickerRate=` ticks, and each
/// pair starts on its first frame.
fn frame(burnt: u32, fuse: u32, flicker: u64) -> usize {
    let (burnt, fuse) = (u64::from(burnt), u64::from(fuse.max(1)));
    let pictures = u64::from(PICTURES);
    let pair = (burnt * pictures / fuse).min(pictures - 1);
    let began = (pair * fuse).div_ceil(pictures);
    let phase = burnt
        .saturating_sub(began)
        .checked_div(flicker)
        .unwrap_or(0)
        % 2;
    (pair * 2 + phase) as usize
}

pub fn icons(session: &Session) -> Vec<Icon> {
    let flicker = session.particle_sources.bomb_flicker;
    (session.sim.bombs_seen_by(OWNER_PLAYER).into_iter())
        .filter(|mark| session.sight().contact(mark.carrier).is_some())
        .map(|mark| Icon {
            carrier: mark.carrier,
            frame: frame(mark.burnt, mark.fuse, flicker),
        })
        .collect()
}

/// The pictures, in the mouse palette they were drawn for.
pub struct Art {
    width: usize,
    frames: Vec<Vec<u8>>,
    palette: Palette,
}

impl Art {
    pub(crate) fn load(fs: &AssetFs) -> Option<Self> {
        let palette = Palette::parse(fs.read("MOUSEPAL.PAL")?)?;
        let sheet = ShpFile::parse(fs.read("BOMBCURS.SHP")?).ok()?;
        let width = usize::from(sheet.width);
        if !(1..=128).contains(&width) || !(1..=128).contains(&sheet.height) {
            return None;
        }
        let frames = (0..PICTURES as usize * 2)
            .map(|i| sheet.decode_frame_canvas(i).ok())
            .collect::<Option<_>>()?;
        Some(Self {
            width,
            frames,
            palette,
        })
    }

    /// Draw one frame centred on `centre`, `scale` screen pixels to a pixel.
    pub fn draw(
        &self,
        out: &mut [u8],
        (width, height): (u32, u32),
        frame: usize,
        (x, y): (f32, f32),
        scale: f32,
    ) {
        let Some(pixels) = self.frames.get(frame) else {
            return;
        };
        if !(x.is_finite() && y.is_finite() && scale.is_finite() && scale > 0.)
            || out.len() != width as usize * height as usize * 4
        {
            return;
        }
        let rows = pixels.len() / self.width;
        let (w, h) = (self.width as f32 * scale, rows as f32 * scale);
        let (left, top) = (x - w / 2., y - h / 2.);
        let span = |from: f32, len: f32, end: u32| {
            from.max(0.) as u32..(from + len).clamp(0., end as f32) as u32
        };
        for sy in span(top, h, height) {
            let row = (((sy as f32 + 0.5 - top) / scale) as usize).min(rows - 1);
            for sx in span(left, w, width) {
                let column = (((sx as f32 + 0.5 - left) / scale) as usize).min(self.width - 1);
                let index = pixels[row * self.width + column];
                if index != 0 {
                    let at = (sy as usize * width as usize + sx as usize) * 4;
                    out[at..at + 4].copy_from_slice(&self.palette.rgba(index));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_moves_on_with_the_fuse_and_flickers() {
        let at = |burnt| frame(burnt, 450, 8);
        assert_eq!([at(0), at(8), at(16)], [0, 1, 0]);
        // A sixth of the fuse is 75 ticks.
        assert_eq!([at(74), at(75), at(82), at(83)], [1, 2, 2, 3]);
        assert_eq!([at(150), at(158)], [4, 5]);
        // The last pair also serves a bomb that waits inside a carrier.
        assert_eq!([at(375), at(449), at(450)], [10, 11, 11]);
        assert_eq!(frame(100, 0, 0), 10);
    }
}
