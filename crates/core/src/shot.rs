use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// What a listed file is, as far as grouping cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Raw,
    Jpeg,
}

/// One photo file found by the folder scan. Unknown files never reach core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub kind: EntryKind,
}

/// Identity of a shot within a session (hash of directory + lowercase stem, independent of the
/// position in the list).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShotId(pub u64);

/// A RAW and/or JPEG with the same stem in the same directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub id: ShotId,
    pub dir: PathBuf,
    /// Stem of the primary file, original case.
    pub stem: String,
    pub raw: Option<PathBuf>,
    pub jpeg: Option<PathBuf>,
}

impl Shot {
    /// The RAW when present, else the JPEG.
    ///
    /// A hand-made shot with neither file falls back to `dir`; [`group`] never builds one.
    #[must_use]
    pub fn primary(&self) -> &Path {
        self.raw
            .as_deref()
            .or(self.jpeg.as_deref())
            .unwrap_or(&self.dir)
    }

    /// Every file of the shot: RAW first, then JPEG.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.raw
            .iter()
            .chain(self.jpeg.iter())
            .map(PathBuf::as_path)
    }
}

fn dir_of(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn id_of(dir: &Path, lower_stem: &str) -> ShotId {
    let mut h = DefaultHasher::new();
    dir.hash(&mut h);
    lower_stem.hash(&mut h);
    ShotId(h.finish())
}

/// Keep the lexicographically smallest path so the pick does not depend on input order.
fn keep_smaller(slot: &mut Option<PathBuf>, path: PathBuf) {
    if slot.as_ref().is_none_or(|old| path < *old) {
        *slot = Some(path);
    }
}

/// Pair RAW and JPEG by (directory, stem compared case-insensitively) and sort naturally by stem
/// (`DSC9` < `DSC10`, case-insensitive), ties broken by the primary file's full path.
///
/// Duplicates of the same kind and stem (`A.ARW` + `A.arw`, `A.jpg` + `A.jpeg`) collapse to the
/// one with the smallest path. Nothing is logged: core has no logging.
#[must_use]
pub fn group(entries: Vec<FileEntry>) -> Vec<Shot> {
    let mut map: HashMap<(PathBuf, String), Shot> = HashMap::new();
    for FileEntry { path, kind } in entries {
        let dir = dir_of(&path);
        let lower = stem_of(&path).to_lowercase();
        let shot = map
            .entry((dir.clone(), lower.clone()))
            .or_insert_with(|| Shot {
                id: id_of(&dir, &lower),
                dir,
                stem: String::new(),
                raw: None,
                jpeg: None,
            });
        match kind {
            EntryKind::Raw => keep_smaller(&mut shot.raw, path),
            EntryKind::Jpeg => keep_smaller(&mut shot.jpeg, path),
        }
    }
    let mut shots: Vec<Shot> = map.into_values().collect();
    for s in &mut shots {
        s.stem = stem_of(s.primary());
    }
    shots.sort_by(|a, b| natural_cmp(&a.stem, &b.stem).then_with(|| a.primary().cmp(b.primary())));
    shots
}

/// Case-insensitive natural order: digit runs compare by numeric value.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (nx, ny) = (take_digits(&mut a), take_digits(&mut b));
                let (tx, ty) = (nx.trim_start_matches('0'), ny.trim_start_matches('0'));
                let ord = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn take_digits(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut s = String::new();
    while let Some(c) = it.next_if(char::is_ascii_digit) {
        s.push(c);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(path: &str, kind: EntryKind) -> FileEntry {
        FileEntry {
            path: PathBuf::from(path),
            kind,
        }
    }
    fn raw(p: &str) -> FileEntry {
        e(p, EntryKind::Raw)
    }
    fn jpg(p: &str) -> FileEntry {
        e(p, EntryKind::Jpeg)
    }
    fn stems(shots: &[Shot]) -> Vec<&str> {
        shots.iter().map(|s| s.stem.as_str()).collect()
    }

    #[test]
    fn pairs_raw_and_jpeg() {
        let shots = group(vec![jpg("/a/DSC1.JPG"), raw("/a/DSC1.ARW")]);
        assert_eq!(shots.len(), 1);
        let s = &shots[0];
        assert_eq!(s.raw.as_deref(), Some(Path::new("/a/DSC1.ARW")));
        assert_eq!(s.jpeg.as_deref(), Some(Path::new("/a/DSC1.JPG")));
        assert_eq!(s.primary(), Path::new("/a/DSC1.ARW"));
        assert_eq!(s.dir, Path::new("/a"));
        assert_eq!(s.stem, "DSC1");
        assert_eq!(s.files().count(), 2);
    }

    #[test]
    fn pairing_ignores_case() {
        let shots = group(vec![raw("/a/dsc1.arw"), jpg("/a/DSC1.jpg")]);
        assert_eq!(shots.len(), 1);
        assert!(shots[0].raw.is_some() && shots[0].jpeg.is_some());
    }

    #[test]
    fn jpeg_only_and_raw_only() {
        let shots = group(vec![jpg("/a/J.jpg"), raw("/a/R.raf")]);
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].primary(), Path::new("/a/J.jpg"));
        assert!(shots[0].raw.is_none());
        assert_eq!(shots[1].primary(), Path::new("/a/R.raf"));
        assert!(shots[1].jpeg.is_none());
    }

    #[test]
    fn same_stem_in_different_dirs_stays_apart() {
        let shots = group(vec![raw("/a/X1.ARW"), jpg("/b/X1.JPG"), raw("/b/X1.ARW")]);
        assert_eq!(shots.len(), 2);
        assert_eq!(shots[0].dir, Path::new("/a"));
        assert!(shots[0].jpeg.is_none());
        assert_eq!(shots[1].dir, Path::new("/b"));
        assert!(shots[1].jpeg.is_some());
        assert_ne!(shots[0].id, shots[1].id);
    }

    #[test]
    fn natural_order() {
        let shots = group(vec![
            raw("/a/dsc11.arw"),
            raw("/a/DSC10.ARW"),
            raw("/a/DSC9.ARW"),
            raw("/a/DSC2.ARW"),
            raw("/a/DSC002b.ARW"),
        ]);
        assert_eq!(stems(&shots), ["DSC2", "DSC002b", "DSC9", "DSC10", "dsc11"]);
    }

    #[test]
    fn ties_break_by_path() {
        let shots = group(vec![raw("/b/X.ARW"), raw("/a/X.ARW")]);
        assert_eq!(shots[0].dir, Path::new("/a"));
        assert_eq!(shots[1].dir, Path::new("/b"));
    }

    #[test]
    fn duplicate_raws_keep_smallest_path_in_any_order() {
        let one = group(vec![raw("/a/A.arw"), raw("/a/A.ARW")]);
        let two = group(vec![raw("/a/A.ARW"), raw("/a/A.arw")]);
        assert_eq!(one, two);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].raw.as_deref(), Some(Path::new("/a/A.ARW")));
    }

    #[test]
    fn id_is_independent_of_position_and_case() {
        let a = group(vec![raw("/a/Z.ARW"), raw("/a/B.ARW")]);
        let b = group(vec![raw("/a/B.ARW")]);
        let id_b = |v: &[Shot]| v.iter().find(|s| s.stem == "B").map(|s| s.id);
        assert_eq!(id_b(&a), id_b(&b));
        assert_eq!(group(vec![raw("/a/b.arw")])[0].id, b[0].id);
    }

    #[test]
    fn empty_input() {
        assert!(group(Vec::new()).is_empty());
    }
}
