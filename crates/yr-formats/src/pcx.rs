//! PCX reader (ZSoft v5, RLE): loading screens, menu art, briefing images.
//!
//! Spec with evidence: `docs/formats/pcx.md`. Retail ships two flavours:
//! 8-bit paletted (palette trailer `0x0C` + 768 bytes of 8-bit RGB) and
//! 24-bit as three 8-bit planes (R, G, B) per scanline.

use crate::bytes::Cursor;

const HEADER_LEN: usize = 128;
const PALETTE_TRAILER: usize = 769;
const MAX_IMAGE_PIXELS: usize = 4096 * 4096;
const MAX_RASTER_BYTES: usize = 3 * MAX_IMAGE_PIXELS;

#[derive(Debug, PartialEq, Eq)]
pub enum PcxError {
    BadHeader,
    Unsupported { bits: u8, planes: u8 },
    ImageTooLarge,
    Truncated,
    MissingPalette,
    InvalidRun,
}

impl std::fmt::Display for PcxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PcxError::BadHeader => write!(f, "not a PCX file"),
            PcxError::Unsupported { bits, planes } => {
                write!(f, "unsupported PCX layout: {bits} bpp x {planes} planes")
            }
            PcxError::ImageTooLarge => write!(f, "PCX image exceeds the decoded size limit"),
            PcxError::Truncated => write!(f, "truncated PCX data"),
            PcxError::MissingPalette => write!(f, "8-bit PCX without palette trailer"),
            PcxError::InvalidRun => write!(f, "PCX run exceeds the declared image"),
        }
    }
}

impl std::error::Error for PcxError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PcxPixels {
    /// Palette indices (`width * height`) with an 8-bit RGB palette.
    Indexed {
        indices: Vec<u8>,
        palette: Box<[[u8; 3]; 256]>,
    },
    /// Packed RGB (`width * height * 3`).
    Rgb(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PcxImage {
    pub width: u32,
    pub height: u32,
    pub pixels: PcxPixels,
}

impl PcxImage {
    pub fn parse(data: &[u8]) -> Result<Self, PcxError> {
        let mut c = Cursor::new(data);
        let header = c.take(HEADER_LEN).ok_or(PcxError::BadHeader)?;
        let (manufacturer, encoding, bits) = (header[0], header[2], header[3]);
        if manufacturer != 0x0A || encoding != 1 {
            return Err(PcxError::BadHeader);
        }
        let mut h = Cursor::at(header, 4);
        let (x0, y0, x1, y1) = (h.u16(), h.u16(), h.u16(), h.u16());
        let (x0, y0, x1, y1) = (
            x0.unwrap_or(0),
            y0.unwrap_or(0),
            x1.unwrap_or(0),
            y1.unwrap_or(0),
        );
        if x1 < x0 || y1 < y0 {
            return Err(PcxError::BadHeader);
        }
        let planes = header[65];
        let bytes_per_line = u16::from_le_bytes([header[66], header[67]]) as usize;
        let (width, height) = (usize::from(x1 - x0) + 1, usize::from(y1 - y0) + 1);
        if bits != 8 || !(planes == 1 || planes == 3) {
            return Err(PcxError::Unsupported { bits, planes });
        }
        if bytes_per_line < width {
            return Err(PcxError::BadHeader);
        }

        let pixel_count = width
            .checked_mul(height)
            .filter(|&count| count <= MAX_IMAGE_PIXELS)
            .ok_or(PcxError::ImageTooLarge)?;
        // RLE runs may cross scanline/plane boundaries, so decode the whole
        // stream into one buffer of `bytes_per_line * planes * height`.
        let stride = bytes_per_line * usize::from(planes);
        let raster_len = stride
            .checked_mul(height)
            .filter(|&bytes| bytes <= MAX_RASTER_BYTES)
            .ok_or(PcxError::ImageTooLarge)?;
        let body_end = if planes == 1 {
            data.len()
                .checked_sub(PALETTE_TRAILER)
                .ok_or(PcxError::MissingPalette)?
        } else {
            data.len()
        };
        let body = data.get(HEADER_LEN..body_end).ok_or(PcxError::Truncated)?;
        // RLE expands at most 63 bytes per 2 input bytes; reject headers
        // claiming more before allocating.
        if raster_len > body.len().saturating_mul(32) {
            return Err(PcxError::Truncated);
        }
        let mut raw = vec![0u8; raster_len];
        unrle(body, &mut raw)?;

        let pixels = if planes == 1 {
            let trailer = &data[body_end..];
            if trailer[0] != 0x0C {
                return Err(PcxError::MissingPalette);
            }
            let mut palette = Box::new([[0u8; 3]; 256]);
            for (dst, src) in palette.iter_mut().zip(trailer[1..].as_chunks::<3>().0) {
                *dst = [src[0], src[1], src[2]];
            }
            let mut indices = Vec::with_capacity(pixel_count);
            for row in raw.chunks_exact(stride) {
                indices.extend_from_slice(&row[..width]);
            }
            PcxPixels::Indexed { indices, palette }
        } else {
            let mut rgb = Vec::with_capacity(pixel_count * 3);
            for row in raw.chunks_exact(stride) {
                let (r, rest) = row.split_at(bytes_per_line);
                let (g, b) = rest.split_at(bytes_per_line);
                for x in 0..width {
                    rgb.extend_from_slice(&[r[x], g[x], b[x]]);
                }
            }
            PcxPixels::Rgb(rgb)
        };
        Ok(PcxImage {
            width: width as u32,
            height: height as u32,
            pixels,
        })
    }

    /// Expand to RGBA8 (fully opaque).
    pub fn to_rgba(&self) -> Vec<u8> {
        match &self.pixels {
            PcxPixels::Indexed { indices, palette } => indices
                .iter()
                .flat_map(|&i| {
                    let [r, g, b] = palette[i as usize];
                    [r, g, b, 255]
                })
                .collect(),
            PcxPixels::Rgb(rgb) => rgb
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
        }
    }
}

/// PCX RLE: a byte with the top two bits set is a run of `b & 0x3F` copies of
/// the next byte; anything else is a literal.
fn unrle(src: &[u8], out: &mut [u8]) -> Result<(), PcxError> {
    let mut i = 0;
    let mut o = 0;
    while o < out.len() {
        let b = *src.get(i).ok_or(PcxError::Truncated)?;
        i += 1;
        if b >= 0xC0 {
            let n = usize::from(b & 0x3F);
            let v = *src.get(i).ok_or(PcxError::Truncated)?;
            i += 1;
            if n > out.len() - o {
                return Err(PcxError::InvalidRun);
            }
            let end = o + n;
            out[o..end].fill(v);
            o = end;
        } else {
            out[o] = b;
            o += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(w: u16, h: u16, planes: u8, bpl: u16) -> Vec<u8> {
        let mut d = vec![0u8; HEADER_LEN];
        d[..4].copy_from_slice(&[0x0A, 5, 1, 8]);
        d[8..10].copy_from_slice(&(w - 1).to_le_bytes());
        d[10..12].copy_from_slice(&(h - 1).to_le_bytes());
        d[65] = planes;
        d[66..68].copy_from_slice(&bpl.to_le_bytes());
        d
    }

    #[test]
    fn paletted_with_runs_and_padding() {
        // 3x2 image, bytes_per_line 4 (one pad byte per row).
        let mut d = header(3, 2, 1, 4);
        d.extend([0xC3, 7, 0]); // row 0: 7 7 7 | pad 0
        d.extend([1, 0xC2, 9, 0]); // row 1: 1 9 9 | pad 0
        d.push(0x0C);
        let mut pal = vec![0u8; 768];
        pal[7 * 3..7 * 3 + 3].copy_from_slice(&[10, 20, 30]);
        d.extend(pal);
        let img = PcxImage::parse(&d).unwrap();
        assert_eq!((img.width, img.height), (3, 2));
        let PcxPixels::Indexed { indices, palette } = &img.pixels else {
            panic!("expected indexed");
        };
        assert_eq!(indices, &vec![7, 7, 7, 1, 9, 9]);
        assert_eq!(palette[7], [10, 20, 30]);
        assert_eq!(&img.to_rgba()[..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn rgb_planes() {
        let mut d = header(2, 1, 3, 2);
        d.extend([1, 2, 3, 4, 5, 6]); // R plane, G plane, B plane
        let img = PcxImage::parse(&d).unwrap();
        assert_eq!(img.pixels, PcxPixels::Rgb(vec![1, 3, 5, 2, 4, 6]));
    }

    #[test]
    fn pcx_rejects_runs_beyond_the_declared_image() {
        for planes in [1, 3] {
            let mut data = header(1, 1, planes, 1);
            data.extend([0xC0 | (planes + 1), 7]);
            if planes == 1 {
                data.push(0x0C);
                data.extend([0; 768]);
            }
            assert_eq!(PcxImage::parse(&data).unwrap_err(), PcxError::InvalidRun);
        }
    }

    #[test]
    fn pcx_run_boundaries_preserve_exact_runs_and_cross_row_padding() {
        for n in 1..=63u8 {
            for remaining in 1..=63usize {
                let mut output = vec![0; 1 + remaining];
                let result = unrle(&[3, 0xC0 | n, 7], &mut output);
                match usize::from(n).cmp(&remaining) {
                    std::cmp::Ordering::Greater => assert_eq!(result, Err(PcxError::InvalidRun)),
                    std::cmp::Ordering::Less => assert_eq!(result, Err(PcxError::Truncated)),
                    std::cmp::Ordering::Equal => {
                        result.unwrap();
                        assert_eq!(output[0], 3);
                        assert!(output[1..].iter().all(|&b| b == 7));
                    }
                }
            }
            assert_eq!(unrle(&[0xC0 | n], &mut [0]), Err(PcxError::Truncated));
        }
        for planes in [1, 3] {
            // A single run spans row padding and, for RGB, plane boundaries.
            let mut data = header(1, 2, planes, 2);
            data.extend([0xC0 | (4 * planes), 7]);
            if planes == 1 {
                data.push(0x0C);
                data.extend([0; 768]);
            }
            let image = PcxImage::parse(&data).unwrap();
            assert_eq!((image.width, image.height), (1, 2));
            match image.pixels {
                PcxPixels::Indexed { indices, .. } => assert_eq!(indices, [7; 2]),
                PcxPixels::Rgb(rgb) => assert_eq!(rgb, [7; 6]),
            }
        }
        println!("PCX: all 3,969 final-run capacities checked; exact runs and padded cross-row/plane runs decode without clipping.");
    }

    #[test]
    fn pcx_rejects_oversized_complete_images() {
        let width = 4096u16;
        let encoded = |height| {
            let decoded = usize::from(width) * usize::from(height);
            let mut data = header(width, height, 1, width);
            for _ in 0..decoded / 63 {
                data.extend([0xFF, 7]);
            }
            if !decoded.is_multiple_of(63) {
                data.extend([0xC0 | (decoded % 63) as u8, 7]);
            }
            data.push(0x0C);
            data.extend([0; 768]);
            data
        };
        let image = PcxImage::parse(&encoded(4096)).unwrap();
        let PcxPixels::Indexed { indices, .. } = image.pixels else {
            panic!("expected indexed pixels");
        };
        assert_eq!(indices.len(), 4096 * 4096);
        assert!(indices.iter().all(|&index| index == 7));
        assert_eq!(
            PcxImage::parse(&encoded(4097)),
            Err(PcxError::ImageTooLarge)
        );
        println!("PCX: a complete 4096 x 4096 image decoded exactly, and a complete image with one extra row was rejected.");
    }

    #[test]
    fn pcx_checks_padded_raster_size_independently_of_canvas() {
        let data = header(1, 1024, 3, 16384);
        assert_eq!(PcxImage::parse(&data), Err(PcxError::Truncated));
        let data = header(1, 1025, 3, 16384);
        assert_eq!(PcxImage::parse(&data), Err(PcxError::ImageTooLarge));
        println!("PCX: the 48 MiB padded raster reached the payload check, and one more row was rejected before decoding.");
    }

    #[test]
    fn hostile_dimensions_rejected_before_allocating() {
        // 65535 x 65536 x 3 planes claimed by a 130-byte file.
        let mut d = header(u16::MAX, u16::MAX, 3, u16::MAX);
        d[10..12].copy_from_slice(&u16::MAX.to_le_bytes());
        d.extend([0xC1, 0]);
        assert_eq!(PcxImage::parse(&d).unwrap_err(), PcxError::ImageTooLarge);
    }

    #[test]
    fn rejects_truncated_and_foreign() {
        let mut d = header(4, 4, 3, 4);
        d.extend([0xC5, 1]);
        assert_eq!(PcxImage::parse(&d).unwrap_err(), PcxError::Truncated);
        assert_eq!(
            PcxImage::parse(&[0u8; 200]).unwrap_err(),
            PcxError::BadHeader
        );
    }
}
