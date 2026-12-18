use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Container kind of a photo file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Arw,
    Raf,
    Jpeg,
    Other,
}

pub(crate) const RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";

/// Classify by magic bytes first. A little-endian TIFF header is shared by many RAW formats,
/// so it counts as ARW only together with the `.arw` extension. Unreadable files fall back to
/// the extension alone.
pub fn kind_of(path: &Path) -> FileKind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mut head = [0u8; 16];
    let read = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    if read >= 16 && &head == RAF_MAGIC {
        return FileKind::Raf;
    }
    if read >= 3 && head[..3] == [0xFF, 0xD8, 0xFF] {
        return FileKind::Jpeg;
    }
    if read >= 4 && head[..4] == *b"II*\0" && ext == "arw" {
        return FileKind::Arw;
    }
    if read == 0 {
        return match ext.as_str() {
            "arw" => FileKind::Arw,
            "raf" => FileKind::Raf,
            "jpg" | "jpeg" => FileKind::Jpeg,
            _ => FileKind::Other,
        };
    }
    FileKind::Other
}
