//! Folder scan: list the files, keep the photos, group RAW+JPG into shots. Runs on a
//! background thread; no GPUI here.

use std::path::{Path, PathBuf};

use loupe_core::{EntryKind, FileEntry, Shot, group};
use loupe_media::{FileKind, kind_of};

/// Photos of `dir` (non-recursive) as shots in natural order. Unreadable folders give no shots.
pub fn scan_folder(dir: &Path) -> Vec<Shot> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let entries = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter_map(|path| {
            let kind = match kind_of(&path) {
                FileKind::Arw | FileKind::Raf => EntryKind::Raw,
                FileKind::Jpeg => EntryKind::Jpeg,
                FileKind::Other => return None,
            };
            Some(FileEntry { path, kind })
        })
        .collect();
    group(entries)
}

/// Where to start in a scanned folder when the user opened `file`: the shot that owns it (as
/// RAW or JPG), else the shot with the same case-insensitive stem. 0 when nothing matches.
pub fn start_index(shots: &[Shot], file: &Path) -> usize {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    shots
        .iter()
        .position(|s| s.files().any(|p| p == file))
        .or_else(|| shots.iter().position(|s| s.stem.to_lowercase() == stem))
        .unwrap_or(0)
}

/// What the user pointed us at.
#[derive(Clone, Debug)]
pub struct Target {
    pub folder: PathBuf,
    /// Set when a file (not a folder) was opened.
    pub file: Option<PathBuf>,
}

/// Split a path from the command line, a drop or the picker into folder + optional file.
pub fn target_of(path: &Path) -> Option<Target> {
    if path.is_dir() {
        return Some(Target {
            folder: path.to_path_buf(),
            file: None,
        });
    }
    if path.is_file() {
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        return Some(Target {
            folder: folder.map_or_else(|| PathBuf::from("."), Path::to_path_buf),
            file: Some(path.to_path_buf()),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(dir: &str, stem: &str, raw: Option<&str>, jpeg: Option<&str>) -> Shot {
        Shot {
            id: loupe_core::ShotId(0),
            dir: PathBuf::from(dir),
            stem: stem.into(),
            raw: raw.map(PathBuf::from),
            jpeg: jpeg.map(PathBuf::from),
        }
    }

    #[test]
    fn start_matches_raw_or_jpeg_path() {
        let shots = vec![
            shot("/a", "A", Some("/a/A.ARW"), None),
            shot("/a", "B", Some("/a/B.ARW"), Some("/a/B.JPG")),
        ];
        assert_eq!(start_index(&shots, Path::new("/a/B.JPG")), 1);
        assert_eq!(start_index(&shots, Path::new("/a/B.ARW")), 1);
        assert_eq!(start_index(&shots, Path::new("/a/b.jpg")), 1);
        assert_eq!(start_index(&shots, Path::new("/a/zzz.jpg")), 0);
    }
}
