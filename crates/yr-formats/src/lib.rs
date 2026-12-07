//! Pure parsers for Westwood Red Alert 2 / Yuri's Revenge file formats.
//!
//! No I/O and no platform code lives here: callers feed bytes in and get typed
//! data out. Format specs and evidence: `docs/formats/`.

pub mod audio;
pub mod bink;
mod bytes;
pub mod compress;
pub mod csf;
pub mod font;
pub mod hash;
pub mod hva;
pub mod ini;
pub mod map;
pub mod map_preview;
pub mod mix;
pub mod names;
pub mod pal;
pub mod pcx;
pub mod sha1;
pub mod shp;
pub mod tileset;
pub mod tmp;
pub mod vpl;
pub mod vxl;
pub mod wsa;

pub use audio::{AudFile, AudioError, BagEntry, Pcm};
pub use bink::{BinkError, BinkFile, BinkFrame, BinkTrack};
pub use csf::{CsfEntry, CsfError, CsfFile};
pub use font::{FontError, FontGlyph, UnicodeFont};
pub use hash::{crc32, mix_id, mix_id_td};
pub use hva::{HvaError, HvaFile};
pub use ini::{IniFile, IniSection};
pub use map::{IsoTile, MapError, MapFile, MapObject};
pub use map_preview::MapPreview;
pub use mix::{MixArchive, MixEntry, MixError, MixVersion};
pub use pal::Palette;
pub use pcx::{PcxError, PcxImage, PcxPixels};
pub use shp::{ShpError, ShpFile, ShpFrame};
pub use tileset::{TileSetError, TileSetIndex};
pub use tmp::{TmpError, TmpFile, TmpTile};
pub use vxl::{Voxel, VxlError, VxlFile, VxlLimb};
pub use wsa::{WsaError, WsaFile, WsaFrame};
