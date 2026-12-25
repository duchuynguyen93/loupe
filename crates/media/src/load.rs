//! Loading photos for display: screen-size image, thumbnail and full resolution. Works on plain
//! paths (a RAW and/or a JPEG of the same shot); every image comes back already oriented.

use std::fs::File;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::decode::{Bgra, decode_jpeg};
use crate::error::MediaError;
use crate::exif::{ShotInfo, exif_thumbnail, jpeg_orientation, read_info};
use crate::kind::{FileKind, kind_of};
use crate::orient::{Orientation, apply_orientation};
use crate::preview::read_preview_bytes;

/// Thumbnails from the EXIF IFD1 are used only when their long side is at least this.
const MIN_EXIF_THUMB_SIDE: u32 = 160;
/// Prefix of a JPEG read when looking for its EXIF thumbnail (APP1 is at most 64 KiB).
const JPEG_HEAD: u64 = 512 << 10;

/// Where a [`Screen`] image came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenSource {
    /// The JPEG embedded in the RAW (not scaled).
    EmbeddedPreview,
    /// A JPEG file, DCT-scaled so its long side is at least `max_side`.
    Jpeg,
}

/// Image for fitting the window, plus what the viewer shows about it.
#[derive(Clone, Debug)]
pub struct Screen {
    pub bgra: Bgra,
    pub source: ScreenSource,
    /// Size of the original image in display orientation (swapped for EXIF orientations 5..8).
    pub orig_w: Option<u32>,
    pub orig_h: Option<u32>,
    pub info: ShotInfo,
}

/// Which file a [`Full`] image was decoded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullSource {
    /// The JPEG that sits next to a RAW.
    PairedJpeg,
    /// A JPEG-only shot.
    Jpeg,
    /// RAW developed by us (Bayer), tone-matched to the preview.
    Raw,
    /// RAW developed by us from an X-Trans sensor (RAF): softer than the camera JPEG.
    RawXTrans,
}

/// Full-resolution image.
#[derive(Clone, Debug)]
pub struct Full {
    pub bgra: Bgra,
    pub source: FullSource,
}

fn check(cancel: &AtomicBool) -> Result<(), MediaError> {
    if cancel.load(Ordering::Relaxed) {
        Err(MediaError::Cancelled)
    } else {
        Ok(())
    }
}

/// Run a load, turning a decoder panic into an error. Callers run on background threads where
/// an unwinding panic would hang the job or abort the app.
fn guarded<T>(job: impl FnOnce() -> Result<T, MediaError>) -> Result<T, MediaError> {
    catch_unwind(AssertUnwindSafe(job))
        .unwrap_or_else(|_| Err(MediaError::Decode("decoder panicked on this file".into())))
}

fn read_all(path: &Path) -> Result<Vec<u8>, MediaError> {
    Ok(std::fs::read(path)?)
}

fn read_head(path: &Path, max: u64) -> Result<Vec<u8>, MediaError> {
    let mut buf = Vec::new();
    File::open(path)?.take(max).read_to_end(&mut buf)?;
    Ok(buf)
}

fn no_source() -> MediaError {
    MediaError::Format("shot has neither RAW nor JPEG".into())
}

/// Load the image used to fit the window. With a RAW this is the embedded preview, undecoded
/// beyond JPEG (never scaled), oriented by the RAW's EXIF (the preview JPEG has none of its own).
/// Without one the JPEG is DCT-scaled to a long side of at least `max_side` and oriented by its EXIF.
///
/// # Errors
/// I/O, format or decode errors from the file; `Format` when both paths are `None`.
pub fn load_screen(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    max_side: u32,
) -> Result<Screen, MediaError> {
    guarded(|| screen_unguarded(raw, jpeg, max_side))
}

fn screen_unguarded(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    max_side: u32,
) -> Result<Screen, MediaError> {
    let (bgra, source, info) = if let Some(raw) = raw {
        let info = read_info(raw)?;
        let img = decode_jpeg(&read_preview_bytes(raw)?, None)?;
        (img, ScreenSource::EmbeddedPreview, info)
    } else if let Some(jpeg) = jpeg {
        let info = read_info(jpeg)?;
        let img = decode_jpeg(&read_all(jpeg)?, Some(max_side))?;
        (img, ScreenSource::Jpeg, info)
    } else {
        return Err(no_source());
    };
    let (orig_w, orig_h) = oriented_size(&info);
    let bgra = apply_orientation(bgra, Orientation::from_exif(info.orientation));
    Ok(Screen {
        bgra,
        source,
        orig_w,
        orig_h,
        info,
    })
}

fn oriented_size(info: &ShotInfo) -> (Option<u32>, Option<u32>) {
    if (5..=8).contains(&info.orientation) {
        (info.height, info.width)
    } else {
        (info.width, info.height)
    }
}

/// Decode at full resolution. Prefers the JPEG (the camera's own rendering); otherwise develops
/// the RAW and tone-matches it onto `preview` (the oriented screen image; matching compares value
/// distributions only, so that is fine). `cancel` is polled between stages.
///
/// A RAW decode peaks around 2 GB of memory for a 42 MP file, so the caller must run at most one
/// `load_full` at a time.
///
/// # Errors
/// `Cancelled`, I/O or decode errors; `Unsupported` for a RAW-only shot in a build without the
/// `raw-decode` feature; `Format` when both paths are `None`.
pub fn load_full(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    preview: &Bgra,
    cancel: &AtomicBool,
) -> Result<Full, MediaError> {
    guarded(|| full_unguarded(raw, jpeg, preview, cancel))
}

fn full_unguarded(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    preview: &Bgra,
    cancel: &AtomicBool,
) -> Result<Full, MediaError> {
    check(cancel)?;
    if let Some(jpeg) = jpeg {
        let bytes = read_all(jpeg)?;
        check(cancel)?;
        let img = decode_jpeg(&bytes, None)?;
        check(cancel)?;
        let source = if raw.is_some() {
            FullSource::PairedJpeg
        } else {
            FullSource::Jpeg
        };
        return Ok(Full {
            bgra: apply_orientation(img, jpeg_orientation(&bytes)),
            source,
        });
    }
    let raw = raw.ok_or_else(no_source)?;
    full_from_raw(raw, preview, cancel)
}

#[cfg(feature = "raw-decode")]
fn full_from_raw(raw: &Path, preview: &Bgra, cancel: &AtomicBool) -> Result<Full, MediaError> {
    use crate::raw::decode_raw_full;
    use crate::tone::{ToneMode, apply_luts, tone_luts};

    let mut img = decode_raw_full(raw, cancel)?;
    check(cancel)?;
    let luts = tone_luts(&img, preview, ToneMode::Luma);
    apply_luts(&mut img, &luts);
    check(cancel)?;
    let orientation = Orientation::from_exif(read_info(raw)?.orientation);
    let source = if kind_of(raw) == FileKind::Raf {
        FullSource::RawXTrans
    } else {
        FullSource::Raw
    };
    Ok(Full {
        bgra: apply_orientation(img, orientation),
        source,
    })
}

#[cfg(not(feature = "raw-decode"))]
fn full_from_raw(_raw: &Path, _preview: &Bgra, _cancel: &AtomicBool) -> Result<Full, MediaError> {
    Err(MediaError::Unsupported("RAW decode (feature `raw-decode`)"))
}

/// Load a thumbnail with a long side of about `max_side` (never below it unless the source is
/// smaller). RAW: the embedded preview, DCT-scaled. JPEG: the EXIF IFD1 thumbnail when its long
/// side is at least 160 px, else a DCT-scaled decode.
///
/// # Errors
/// I/O, format or decode errors; `Format` when both paths are `None`.
pub fn load_thumb(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    max_side: u32,
) -> Result<Bgra, MediaError> {
    guarded(|| thumb_unguarded(raw, jpeg, max_side))
}

fn thumb_unguarded(
    raw: Option<&Path>,
    jpeg: Option<&Path>,
    max_side: u32,
) -> Result<Bgra, MediaError> {
    if let Some(raw) = raw {
        let orientation = Orientation::from_exif(read_info(raw)?.orientation);
        let img = decode_jpeg(&read_preview_bytes(raw)?, Some(max_side))?;
        return Ok(apply_orientation(img, orientation));
    }
    let jpeg = jpeg.ok_or_else(no_source)?;
    let head = read_head(jpeg, JPEG_HEAD)?;
    let orientation = jpeg_orientation(&head);
    if let Some(thumb) = exif_thumbnail(&head).and_then(|t| decode_jpeg(&t, None).ok())
        && thumb.width.max(thumb.height) >= MIN_EXIF_THUMB_SIDE
    {
        return Ok(apply_orientation(thumb, orientation));
    }
    let img = decode_jpeg(&read_all(jpeg)?, Some(max_side))?;
    Ok(apply_orientation(img, orientation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jpeg_encoder::{ColorType, Encoder};

    fn solid_jpeg(w: u16, h: u16, rgb: [u8; 3]) -> Vec<u8> {
        let data: Vec<u8> = (0..usize::from(w) * usize::from(h))
            .flat_map(|_| rgb)
            .collect();
        let mut out = Vec::new();
        Encoder::new(&mut out, 90)
            .encode(&data, w, h, ColorType::Rgb)
            .unwrap();
        out
    }

    /// `main` JPEG with an APP1 carrying Orientation and (optionally) an IFD1 thumbnail.
    fn with_exif(main: &[u8], orientation: u16, thumb: Option<&[u8]>) -> Vec<u8> {
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        // IFD0: Orientation only, next IFD at 26 (or 0).
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&u32::from(orientation).to_le_bytes());
        tiff.extend_from_slice(&if thumb.is_some() { 26u32 } else { 0 }.to_le_bytes());
        if let Some(t) = thumb {
            // IFD1 (30 bytes) is followed by the thumbnail at offset 56.
            tiff.extend_from_slice(&2u16.to_le_bytes());
            for (tag, v) in [(0x0201u16, 56u32), (0x0202, t.len() as u32)] {
                tiff.extend_from_slice(&tag.to_le_bytes());
                tiff.extend_from_slice(&4u16.to_le_bytes());
                tiff.extend_from_slice(&1u32.to_le_bytes());
                tiff.extend_from_slice(&v.to_le_bytes());
            }
            tiff.extend_from_slice(&0u32.to_le_bytes());
            tiff.extend_from_slice(t);
        }
        let seg_len = u16::try_from(2 + 6 + tiff.len()).unwrap();
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&tiff);
        out.extend_from_slice(&main[2..]);
        out
    }

    fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("loupe-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn mean_bgr(img: &Bgra) -> [u32; 3] {
        let n = (img.width * img.height) as usize;
        let mut sum = [0usize; 3];
        for px in img.data.chunks(4) {
            for (s, v) in sum.iter_mut().zip(px) {
                *s += usize::from(*v);
            }
        }
        sum.map(|s| (s / n) as u32)
    }

    #[test]
    fn screen_swaps_orig_size_for_rotated_jpeg() {
        let main = solid_jpeg(64, 32, [200, 10, 10]);
        let p = write_temp("rot6.jpg", &with_exif(&main, 6, None));
        let s = load_screen(None, Some(&p), 2000).unwrap();
        assert_eq!(s.source, ScreenSource::Jpeg);
        assert_eq!((s.bgra.width, s.bgra.height), (32, 64));
        assert_eq!((s.orig_w, s.orig_h), (Some(32), Some(64)));
        assert_eq!(s.info.orientation, 6);
    }

    #[test]
    fn screen_keeps_orig_size_for_upright_jpeg() {
        let main = solid_jpeg(64, 32, [200, 10, 10]);
        let p = write_temp("rot1.jpg", &with_exif(&main, 1, None));
        let s = load_screen(None, Some(&p), 2000).unwrap();
        assert_eq!((s.bgra.width, s.bgra.height), (64, 32));
        assert_eq!((s.orig_w, s.orig_h), (Some(64), Some(32)));
    }

    #[test]
    fn thumb_uses_exif_thumbnail_when_big_enough() {
        // Red 640x320 main, blue 200x100 thumbnail, orientation 6.
        let main = solid_jpeg(640, 320, [255, 0, 0]);
        let thumb = solid_jpeg(200, 100, [0, 0, 255]);
        let p = write_temp("thumb_ok.jpg", &with_exif(&main, 6, Some(&thumb)));
        let img = load_thumb(None, Some(&p), 240).unwrap();
        assert_eq!((img.width, img.height), (100, 200));
        let [b, _, r] = mean_bgr(&img);
        assert!(
            b > 200 && r < 60,
            "expected the blue thumbnail, got b={b} r={r}"
        );
    }

    #[test]
    fn thumb_falls_back_when_exif_thumbnail_is_tiny() {
        let main = solid_jpeg(640, 320, [255, 0, 0]);
        let thumb = solid_jpeg(100, 50, [0, 0, 255]);
        let p = write_temp("thumb_tiny.jpg", &with_exif(&main, 1, Some(&thumb)));
        let img = load_thumb(None, Some(&p), 240).unwrap();
        // 3/8 scale: 240x120, the first n/8 step with a long side >= 240.
        assert_eq!((img.width, img.height), (240, 120));
        let [b, _, r] = mean_bgr(&img);
        assert!(
            r > 200 && b < 60,
            "expected the red main image, got b={b} r={r}"
        );
    }

    #[test]
    fn thumb_without_exif_thumbnail_decodes_scaled() {
        let main = solid_jpeg(640, 320, [255, 0, 0]);
        let p = write_temp("thumb_none.jpg", &with_exif(&main, 8, None));
        let img = load_thumb(None, Some(&p), 240).unwrap();
        assert_eq!((img.width, img.height), (120, 240));
    }

    #[test]
    fn full_jpeg_is_oriented_and_cancellable() {
        let main = solid_jpeg(64, 32, [0, 255, 0]);
        let p = write_temp("full.jpg", &with_exif(&main, 6, None));
        let preview = Bgra {
            width: 1,
            height: 1,
            data: vec![0, 0, 0, 255],
        };
        let cancel = AtomicBool::new(false);
        let f = load_full(None, Some(&p), &preview, &cancel).unwrap();
        assert_eq!(f.source, FullSource::Jpeg);
        assert_eq!((f.bgra.width, f.bgra.height), (32, 64));
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            load_full(None, Some(&p), &preview, &cancel),
            Err(MediaError::Cancelled)
        ));
    }

    #[test]
    fn a_panicking_load_becomes_an_error() {
        let r: Result<(), MediaError> = guarded(|| panic!("boom"));
        assert!(matches!(r, Err(MediaError::Decode(_))));
        assert!(matches!(guarded(|| Ok(1)), Ok(1)));
    }

    #[test]
    fn nothing_to_load_is_an_error() {
        assert!(load_screen(None, None, 100).is_err());
        assert!(load_thumb(None, None, 100).is_err());
    }
}
