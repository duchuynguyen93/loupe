use std::path::{Path, PathBuf};

use loupe_media::{ScreenSource, load_screen, load_thumb};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

type Size = (u32, u32);

/// name, expected preview size, original size
const CASES: &[(&str, Size, Size)] = &[
    ("a7r2.ARW", (1616, 1080), (7952, 5304)),
    ("rx1r2.ARW", (1616, 1080), (7952, 5304)),
    ("rx10m3.ARW", (1616, 1080), (5472, 3648)),
    ("rx100m3.ARW", (1616, 1080), (5472, 3648)),
    ("x100f.RAF", (1920, 1280), (6000, 4000)),
    ("xt2.RAF", (1920, 1280), (6000, 4000)),
];

#[test]
fn screen_of_every_fixture_is_the_embedded_preview() {
    for &(name, size, orig) in CASES {
        let p = fixture(name);
        let s = load_screen(Some(&p), None, 2560).unwrap();
        assert_eq!(s.source, ScreenSource::EmbeddedPreview, "{name}");
        assert_eq!((s.bgra.width, s.bgra.height), size, "{name}");
        assert_eq!((s.orig_w, s.orig_h), (Some(orig.0), Some(orig.1)), "{name}");
        assert_eq!(s.bgra.data.len(), (size.0 * size.1 * 4) as usize);
    }
}

#[test]
fn thumb_of_every_fixture_is_scaled_preview() {
    for &(name, size, _) in CASES {
        let t = load_thumb(Some(&fixture(name)), None, 240).unwrap();
        assert!(t.width.max(t.height) >= 240, "{name}");
        assert!(t.width < size.0, "{name} was not DCT-scaled");
    }
}
