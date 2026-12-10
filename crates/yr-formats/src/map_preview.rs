//! Authored map thumbnail, from [Preview] and LZO [PreviewPack].
use crate::{
    bytes::Cursor,
    compress::{
        base64_decode_fragments, lzo1x_decompress, unpack_chunks_with_cancel, DecompressError,
    },
    ini::PARSE_CANCEL_LINES,
    IniFile, MapError,
};
#[derive(Debug, Clone)]
pub struct MapPreview {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}
impl MapPreview {
    pub fn parse(ini: &IniFile) -> Result<Option<Self>, MapError> {
        Self::parse_with_cancel(ini, &|| false)
    }

    /// Decode the thumbnail and stop between its text and compressed blocks.
    pub fn parse_with_cancel(
        ini: &IniFile,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Self>, MapError> {
        let Some(preview) = ini.section("Preview") else {
            return if ini.section("PreviewPack").is_some() {
                Err(MapError::MissingSection("Preview"))
            } else {
                Ok(None)
            };
        };
        let size = preview
            .get("Size")
            .ok_or(MapError::BadValue("Preview.Size"))?;
        if size.len() > 64 {
            return Err(MapError::BadValue("Preview.Size"));
        }
        let values = size
            .split(',')
            .map(|v| v.trim().parse::<i32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| MapError::BadValue("Preview.Size"))?;
        let [_, _, w, h] = values.as_slice() else {
            return Err(MapError::BadValue("Preview.Size"));
        };
        if !(1..=1024).contains(w) || !(1..=1024).contains(h) {
            return Err(MapError::BadValue("Preview.Size"));
        }
        let expected = (*w as usize)
            .checked_mul(*h as usize)
            .and_then(|v| v.checked_mul(3))
            .ok_or(MapError::BadValue("Preview.Size"))?;
        let section = ini
            .section("PreviewPack")
            .ok_or(MapError::MissingSection("PreviewPack"))?;
        let mut lines = Vec::new();
        let mut length = 0usize;
        for (index, (key, value)) in section.entries.iter().enumerate() {
            if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
                return Err(MapError::Pack("PreviewPack", DecompressError::Cancelled));
            }
            length = length
                .checked_add(value.len())
                .filter(|length| *length <= 8 * 1024 * 1024)
                .ok_or(MapError::BadValue("PreviewPack"))?;
            let number = key
                .parse::<u32>()
                .map_err(|_| MapError::BadValue("PreviewPack"))?;
            lines.push((number, value.as_str()));
        }
        lines.sort_by_key(|(number, _)| *number);
        for (index, pair) in lines.windows(2).enumerate() {
            if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
                return Err(MapError::Pack("PreviewPack", DecompressError::Cancelled));
            }
            if pair[0].0 == pair[1].0 {
                return Err(MapError::BadValue("PreviewPack"));
            }
        }
        let packed =
            base64_decode_fragments(lines.into_iter().map(|(_, line)| line), length, cancelled)
                .map_err(|e| MapError::Pack("PreviewPack", e))?;
        // Check every chunk range and the complete output size before decoding.
        let mut c = Cursor::new(&packed);
        let mut total = 0usize;
        while c.pos() < packed.len() {
            if cancelled() {
                return Err(MapError::Pack("PreviewPack", DecompressError::Cancelled));
            }
            let input = c.u16().ok_or(MapError::BadValue("PreviewPack"))? as usize;
            let output = c.u16().ok_or(MapError::BadValue("PreviewPack"))? as usize;
            if input == 0 || output == 0 {
                return Err(MapError::BadValue("PreviewPack"));
            }
            c.skip(input).ok_or(MapError::BadValue("PreviewPack"))?;
            total = total
                .checked_add(output)
                .filter(|n| *n <= expected)
                .ok_or(MapError::BadValue("PreviewPack"))?;
        }
        if total != expected {
            return Err(MapError::BadValue("PreviewPack"));
        }
        let rgb = unpack_chunks_with_cancel(&packed, lzo1x_decompress, expected, cancelled)
            .map_err(|e| MapError::Pack("PreviewPack", e))?;
        if rgb.len() != expected {
            return Err(MapError::BadValue("PreviewPack"));
        }
        Ok(Some(Self {
            width: *w as u32,
            height: *h as u32,
            rgb,
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_rgb_and_hostile_preview_headers_are_checked() {
        let valid = "[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1=EAAMAB0KFB4KFB4KFB4KFB4RAAA=\n";
        let image = MapPreview::parse(&IniFile::parse(valid)).unwrap().unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(image.rgb, [10, 20, 30].repeat(4));
        for size in [
            "0,0,-1,2",
            "0,0,4294967295,2",
            "0,0,1025,1",
            "0,0,1,1",
            "0,0,2",
            "0,0,0,0",
        ] {
            assert!(MapPreview::parse(&IniFile::parse(&valid.replace("0,0,2,2", size))).is_err());
        }
        for data in ["", "EAAMAB0=", "AAD//w==", "EAD//w==", "@@@@"] {
            assert!(MapPreview::parse(&IniFile::parse(
                &valid.replace("EAAMAB0KFB4KFB4KFB4KFB4RAAA=", data)
            ))
            .is_err());
        }
        assert!(MapPreview::parse(&IniFile::default()).unwrap().is_none());
    }

    #[test]
    fn thumbnail_base64_can_stop_before_its_chunks() {
        let payload = "EAAMAB0KFB4KFB4KFB4KFB4RAAA=";
        let (prefix, rest) = payload.split_at(4);
        let padded = format!(
            "{prefix}{}{rest}",
            " ".repeat(crate::compress::BASE64_CANCEL_BYTES)
        );
        let text = format!("[Preview]\nSize=0,0,2,2\n[PreviewPack]\n1={padded}\n");
        let ini = IniFile::parse(&text);
        let checks = std::cell::Cell::new(0);
        let error = MapPreview::parse_with_cancel(&ini, &|| {
            checks.set(checks.get() + 1);
            true
        })
        .unwrap_err();
        assert!(
            matches!(
                error,
                MapError::Pack("PreviewPack", DecompressError::Cancelled)
            ),
            "{error}"
        );
        assert_eq!(checks.get(), 1);
        let checks = std::cell::Cell::new(0);
        MapPreview::parse_with_cancel(&ini, &|| {
            checks.set(checks.get() + 1);
            false
        })
        .unwrap();
        assert_eq!(checks.get(), 3);
        let image = MapPreview::parse(&ini).unwrap().unwrap();
        assert_eq!(image.rgb, [10, 20, 30].repeat(4));
        println!(
            "Thumbnail base64 cancellation stopped before chunk decoding. Retry kept the pixels."
        );
    }

    #[test]
    fn thumbnail_fragments_cancel_during_collection_and_duplicate_checks() {
        use std::fmt::Write as _;

        let (first, second) = "EAAMAB0KFB4KFB4KFB4KFB4RAAA=".split_at(5);
        let mut text = format!("[Preview]\nSize=0,0,2,2\n[PreviewPack]\n2={second}\n1={first}\n");
        for number in 3..=128 {
            writeln!(&mut text, "{number}=").unwrap();
        }
        let ini = IniFile::parse(&text);
        for (stop_at, stage) in [(1, "fragment collection"), (3, "duplicate checks")] {
            let calls = std::cell::Cell::new(0);
            assert!(matches!(
                MapPreview::parse_with_cancel(&ini, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() >= stop_at
                }),
                Err(MapError::Pack("PreviewPack", DecompressError::Cancelled))
            ));
            assert_eq!(calls.get(), stop_at);
            println!("The thumbnail stopped during {stage}.");
        }
        let image = MapPreview::parse(&ini).unwrap().unwrap();
        assert_eq!(image.rgb, [10, 20, 30].repeat(4));
        text.push_str("01=\n");
        assert!(matches!(
            MapPreview::parse(&IniFile::parse(&text)),
            Err(MapError::BadValue("PreviewPack"))
        ));
        println!("Thumbnail retry kept its pixels and still rejected equivalent line numbers.");
    }
}
