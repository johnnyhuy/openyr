//! Borrowed colour lookup rows from retail VOXELS.VPL.

use crate::bytes::Cursor;

#[derive(Clone, Copy)]
pub struct VoxelLightTable<'a>(&'a [[u8; 256]; 32]);

impl<'a> VoxelLightTable<'a> {
    /// The supported YR layout has a four-word header, an RGB palette and
    /// 32 complete rows. Only the standard unit remap range is supported.
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        let mut header = Cursor::new(bytes);
        let remap = (header.u32()?, header.u32()?);
        let levels = header.u32()?;
        if remap != (16, 31) || levels != 32 {
            return None;
        }
        let (rows, rest) = bytes.get(16 + 768..)?.as_chunks::<256>();
        if !rest.is_empty() {
            return None;
        }
        Some(Self(rows.try_into().ok()?))
    }

    pub fn rows(&self) -> &[[u8; 256]; 32] {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_header_and_complete_rows_before_lookup() {
        let mut bytes = vec![0; 16 + 768 + 32 * 256];
        bytes[..12].copy_from_slice(&[16, 0, 0, 0, 31, 0, 0, 0, 32, 0, 0, 0]);
        *bytes.last_mut().unwrap() = 71;
        assert_eq!(VoxelLightTable::parse(&bytes).unwrap().rows()[31][255], 71);
        for size in [0, 11, 16, 783, 784, bytes.len() - 256, bytes.len() - 1] {
            assert!(VoxelLightTable::parse(&bytes[..size]).is_none());
        }
        for word in [0, 4, 8] {
            let mut invalid = bytes.clone();
            invalid[word..word + 4].fill(255);
            assert!(VoxelLightTable::parse(&invalid).is_none());
        }
    }
}
