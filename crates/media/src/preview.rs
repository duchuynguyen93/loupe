//! Locate and read the JPEG embedded in a RAW file. Only headers are read to find it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::MediaError;
use crate::kind::{FileKind, RAF_MAGIC, kind_of};

/// Byte range of a JPEG inside a file (the whole file for plain JPEGs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedJpeg {
    pub offset: u64,
    pub len: u64,
}

const TAG_JPEG_OFFSET: u16 = 0x0201;
const TAG_JPEG_LEN: u16 = 0x0202;
const MAX_IFD_ENTRIES: u16 = 512;

/// Find the embedded JPEG. ARW: IFD0 `PreviewImageStart/Length`, falling back to the IFD1
/// thumbnail. RAF: big-endian offset/length in the file header. JPEG: the file itself.
pub fn find_preview(path: &Path) -> Result<EmbeddedJpeg, MediaError> {
    let mut file = File::open(path)?;
    let file_len = file.metadata()?.len();
    let found = match kind_of(path) {
        FileKind::Arw => find_arw(&mut file)?,
        FileKind::Raf => find_raf(&mut file)?,
        FileKind::Jpeg => EmbeddedJpeg {
            offset: 0,
            len: file_len,
        },
        FileKind::Other => return Err(MediaError::Format("unsupported file kind".into())),
    };
    validate(&mut file, file_len, found)?;
    Ok(found)
}

/// Read the embedded JPEG bytes.
pub fn read_preview_bytes(path: &Path) -> Result<Vec<u8>, MediaError> {
    let found = find_preview(path)?;
    let mut file = File::open(path)?;
    read_range(&mut file, found.offset, found.len)
}

pub(crate) fn read_range(file: &mut File, offset: u64, len: u64) -> Result<Vec<u8>, MediaError> {
    let len =
        usize::try_from(len).map_err(|_too_big| MediaError::Format("range too large".into()))?;
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

fn validate(file: &mut File, file_len: u64, jpeg: EmbeddedJpeg) -> Result<(), MediaError> {
    let end = jpeg.offset.checked_add(jpeg.len);
    if jpeg.len < 4 || end.is_none_or(|e| e > file_len) {
        return Err(MediaError::Format("preview range outside file".into()));
    }
    let mut soi = [0u8; 2];
    file.seek(SeekFrom::Start(jpeg.offset))?;
    file.read_exact(&mut soi)?;
    if soi != [0xFF, 0xD8] {
        return Err(MediaError::Format("preview does not start with SOI".into()));
    }
    Ok(())
}

fn find_raf(file: &mut File) -> Result<EmbeddedJpeg, MediaError> {
    let mut head = [0u8; 92];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    if &head[..16] != RAF_MAGIC {
        return Err(MediaError::Format("not a RAF file".into()));
    }
    Ok(EmbeddedJpeg {
        offset: u64::from(be_u32(&head[84..88])),
        len: u64::from(be_u32(&head[88..92])),
    })
}

fn be_u32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

#[derive(Clone, Copy)]
struct Endian(bool); // true = little

impl Endian {
    fn u16(self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        if self.0 {
            u16::from_le_bytes(a)
        } else {
            u16::from_be_bytes(a)
        }
    }
    fn u32(self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        if self.0 {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        }
    }
}

fn find_arw(file: &mut File) -> Result<EmbeddedJpeg, MediaError> {
    let mut head = [0u8; 8];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut head)?;
    let en = match &head[..4] {
        b"II*\0" => Endian(true),
        b"MM\0*" => Endian(false),
        _ => return Err(MediaError::Format("not a TIFF file".into())),
    };
    let mut ifd = u64::from(en.u32(&head[4..8]));
    // IFD0 first, then the IFD it links to (IFD1, the thumbnail).
    for _ in 0..2 {
        if ifd == 0 {
            break;
        }
        let (jpeg, next) = read_ifd(file, en, ifd)?;
        if let Some(j) = jpeg {
            return Ok(j);
        }
        ifd = next;
    }
    Err(MediaError::Format("no embedded JPEG in IFD0/IFD1".into()))
}

/// Returns the JPEG range if the IFD has both tags, and the offset of the next IFD.
fn read_ifd(
    file: &mut File,
    en: Endian,
    offset: u64,
) -> Result<(Option<EmbeddedJpeg>, u64), MediaError> {
    file.seek(SeekFrom::Start(offset))?;
    let mut cnt = [0u8; 2];
    file.read_exact(&mut cnt)?;
    let count = en.u16(&cnt);
    if count == 0 || count > MAX_IFD_ENTRIES {
        return Err(MediaError::Format("implausible IFD entry count".into()));
    }
    let mut buf = vec![0u8; usize::from(count) * 12 + 4];
    file.read_exact(&mut buf)?;
    let (mut start, mut len) = (None, None);
    for entry in buf[..usize::from(count) * 12].as_chunks::<12>().0 {
        // Both tags are a single LONG (or SHORT) stored inline in the value field.
        let value = match en.u16(&entry[2..4]) {
            3 => u64::from(en.u16(&entry[8..10])),
            _ => u64::from(en.u32(&entry[8..12])),
        };
        match en.u16(&entry[0..2]) {
            TAG_JPEG_OFFSET => start = Some(value),
            TAG_JPEG_LEN => len = Some(value),
            _ => {}
        }
    }
    let next = u64::from(en.u32(&buf[usize::from(count) * 12..]));
    let jpeg = match (start, len) {
        (Some(offset), Some(len)) => Some(EmbeddedJpeg { offset, len }),
        _ => None,
    };
    Ok((jpeg, next))
}
