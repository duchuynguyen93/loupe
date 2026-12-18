//! Media layer of Loupe: embedded-preview extraction (ARW/RAF/JPEG), JPEG decode to BGRA with
//! DCT-scaled decoding, EXIF orientation and shooting info. No GPUI, no OS calls.

mod decode;
mod error;
mod exif;
mod kind;
mod load;
mod orient;
mod preview;
#[cfg(feature = "raw-decode")]
mod raw;
#[cfg(feature = "raw-decode")]
mod tone;

pub use decode::{Bgra, decode_jpeg, jpeg_dimensions};
pub use error::MediaError;
pub use exif::{ShotInfo, jpeg_orientation, read_info};
pub use kind::{FileKind, kind_of};
pub use load::{Full, FullSource, Screen, ScreenSource, load_full, load_screen, load_thumb};
pub use orient::{Orientation, apply_orientation};
pub use preview::{EmbeddedJpeg, find_preview, read_preview_bytes};
#[cfg(feature = "raw-decode")]
pub use raw::decode_raw_full;
#[cfg(feature = "raw-decode")]
pub use tone::{ToneMode, apply_luts, tone_luts};
