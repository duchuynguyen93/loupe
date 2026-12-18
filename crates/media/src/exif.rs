//! EXIF via `kamadak-exif` (pure Rust, BSD-2-Clause). ARW is TIFF-based and parsed from a file
//! prefix; RAF carries full EXIF inside its embedded JPEG; JPEG is read directly.

use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use exif::{Exif, In, Reader, Tag, Value};

use crate::decode::jpeg_dimensions;
use crate::error::MediaError;
use crate::kind::{FileKind, RAF_MAGIC, kind_of};
use crate::orient::Orientation;
use crate::preview::{find_preview, read_range};

/// Shooting data shown in the EXIF panel and used by library search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotInfo {
    pub make: Option<String>,
    pub model: Option<String>,
    pub lens: Option<String>,
    pub focal_mm: Option<f32>,
    pub focal_35mm: Option<u32>,
    pub aperture: Option<f32>,
    /// Shutter speed as text, e.g. `1/250` or `2`.
    pub exposure: Option<String>,
    pub iso: Option<u32>,
    pub exposure_bias: Option<f32>,
    /// `YYYY-MM-DD HH:MM:SS`, camera local time.
    pub taken_at: Option<String>,
    /// Size of the original image, not of the embedded preview.
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// EXIF Orientation 1..=8 (1 when absent).
    pub orientation: u16,
}

/// Bytes of an ARW prefix to parse. Sony keeps IFD0 + ExifIFD + MakerNote within the first MBs.
const ARW_PREFIX: u64 = 4 << 20;
const ARW_PREFIX_RETRY: u64 = 32 << 20;
/// A JPEG's EXIF lives in APP1 right after SOI (<= 64 KiB per segment); header scan needs a bit more.
const JPEG_PREFIX: u64 = 512 << 10;

/// Read shooting info without loading the whole file.
pub fn read_info(path: &Path) -> Result<ShotInfo, MediaError> {
    let mut file = File::open(path)?;
    match kind_of(path) {
        FileKind::Arw => {
            // A body that keeps EXIF past the first MBs gets one retry with a larger prefix.
            let exif = match Reader::new().read_raw(read_prefix(&mut file, ARW_PREFIX)?) {
                Ok(exif) => exif,
                Err(_) => Reader::new()
                    .read_raw(read_prefix(&mut file, ARW_PREFIX_RETRY)?)
                    .map_err(exif_err)?,
            };
            Ok(info_from_exif(&exif))
        }
        FileKind::Raf => {
            let jpeg = find_preview(path)?;
            let head = read_range(&mut file, jpeg.offset, jpeg.len.min(JPEG_PREFIX))?;
            let mut info = info_from_exif(&exif_from_jpeg(&head)?);
            // The EXIF inside the RAF's JPEG describes the preview; take the real size from the RAF header.
            let (w, h) = raf_cropped_size(&mut file)?;
            info.width = w;
            info.height = h;
            Ok(info)
        }
        FileKind::Jpeg => {
            let head = read_prefix(&mut file, JPEG_PREFIX)?;
            let mut info = info_from_exif(&exif_from_jpeg(&head)?);
            if info.width.is_none() || info.height.is_none() {
                let (w, h) = jpeg_dimensions(&head)?;
                info.width = Some(w);
                info.height = Some(h);
            }
            Ok(info)
        }
        FileKind::Other => Err(MediaError::Format("unsupported file kind".into())),
    }
}

/// Orientation stored in the EXIF of a JPEG byte slice (`Normal` when absent or unreadable).
pub fn jpeg_orientation(bytes: &[u8]) -> Orientation {
    exif_from_jpeg(bytes)
        .ok()
        .and_then(|e| uint(&e, Tag::Orientation))
        .map_or(Orientation::Normal, |v| Orientation::from_exif(v as u16))
}

fn read_prefix(file: &mut File, max: u64) -> Result<Vec<u8>, MediaError> {
    let mut buf = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.take(max).read_to_end(&mut buf)?;
    Ok(buf)
}

fn exif_err(e: exif::Error) -> MediaError {
    MediaError::Exif(e.to_string())
}

fn exif_from_jpeg(bytes: &[u8]) -> Result<Exif, MediaError> {
    Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .map_err(exif_err)
}

/// Cropped (visible) raw size from the RAF CFA header (offset/len at header bytes 92/96): a u32 BE
/// record count, then records `tag u16, len u16, data`. Record 0x0111 holds `height, width` as u16.
fn raf_cropped_size(file: &mut File) -> Result<(Option<u32>, Option<u32>), MediaError> {
    let mut head = [0u8; 100];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    let off = u64::from(be32(&head[92..96]));
    let len = u64::from(be32(&head[96..100]));
    if &head[..16] != RAF_MAGIC || off == 0 || !(8..=1 << 20).contains(&len) {
        return Ok((None, None));
    }
    let cfa = read_range(file, off, len)?;
    let mut pos = 4;
    while pos + 4 <= cfa.len() {
        let tag = u16::from_be_bytes([cfa[pos], cfa[pos + 1]]);
        let size = usize::from(u16::from_be_bytes([cfa[pos + 2], cfa[pos + 3]]));
        let data = cfa.get(pos + 4..pos + 4 + size).unwrap_or_default();
        if tag == 0x0111 && data.len() >= 4 {
            let h = u32::from(u16::from_be_bytes([data[0], data[1]]));
            let w = u32::from(u16::from_be_bytes([data[2], data[3]]));
            return Ok((Some(w), Some(h)));
        }
        pos += 4 + size;
    }
    Ok((None, None))
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn ascii(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    match &field.value {
        Value::Ascii(parts) => {
            let s = String::from_utf8_lossy(parts.first()?)
                .trim_matches(['\0', ' '])
                .to_owned();
            (!s.is_empty()).then_some(s)
        }
        _ => None,
    }
}

fn uint(exif: &Exif, tag: Tag) -> Option<u32> {
    exif.get_field(tag, In::PRIMARY)?.value.get_uint(0)
}

fn rational(exif: &Exif, tag: Tag) -> Option<f64> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        Value::SRational(v) => v.first().filter(|r| r.denom != 0).map(|r| r.to_f64()),
        _ => None,
    }
}

fn exposure_text(secs: f64) -> String {
    if secs <= 0.0 {
        return "0".into();
    }
    if secs < 0.25 {
        return format!("1/{}", (1.0 / secs).round());
    }
    let s = format!("{secs:.1}");
    s.strip_suffix(".0").unwrap_or(&s).to_owned()
}

/// `2018:02:11 08:16:14` -> `2018-02-11 08:16:14`.
fn datetime_text(raw: &str) -> String {
    let mut chars: Vec<char> = raw.chars().collect();
    for i in [4, 7] {
        if chars.get(i) == Some(&':') {
            chars[i] = '-';
        }
    }
    chars.into_iter().collect()
}

fn info_from_exif(exif: &Exif) -> ShotInfo {
    ShotInfo {
        make: ascii(exif, Tag::Make),
        model: ascii(exif, Tag::Model),
        lens: ascii(exif, Tag::LensModel),
        focal_mm: rational(exif, Tag::FocalLength).map(|v| v as f32),
        focal_35mm: uint(exif, Tag::FocalLengthIn35mmFilm).filter(|&v| v > 0),
        aperture: rational(exif, Tag::FNumber).map(|v| v as f32),
        exposure: rational(exif, Tag::ExposureTime).map(exposure_text),
        iso: uint(exif, Tag::PhotographicSensitivity),
        exposure_bias: rational(exif, Tag::ExposureBiasValue).map(|v| v as f32),
        taken_at: ascii(exif, Tag::DateTimeOriginal).map(|s| datetime_text(&s)),
        width: uint(exif, Tag::PixelXDimension),
        height: uint(exif, Tag::PixelYDimension),
        orientation: uint(exif, Tag::Orientation).map_or(1, |v| v as u16),
    }
}

/// The IFD1 (EXIF) thumbnail JPEG of a JPEG prefix, if the file carries one.
pub(crate) fn exif_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let exif = exif_from_jpeg(bytes).ok()?;
    let get = |tag| exif.get_field(tag, In::THUMBNAIL)?.value.get_uint(0);
    let start = usize::try_from(get(Tag::JPEGInterchangeFormat)?).ok()?;
    let len = usize::try_from(get(Tag::JPEGInterchangeFormatLength)?).ok()?;
    // Offsets are relative to the TIFF header, which is where `buf()` starts.
    let end = start.checked_add(len)?;
    exif.buf().get(start..end).map(<[u8]>::to_vec)
}
