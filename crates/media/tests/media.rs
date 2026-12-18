use std::path::{Path, PathBuf};

use loupe_media::{
    FileKind, MediaError, decode_jpeg, find_preview, jpeg_dimensions, jpeg_orientation, kind_of,
    read_info, read_preview_bytes,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// name, kind, preview offset, preview len, preview size, original size, model, lens
#[allow(clippy::type_complexity, reason = "test table")]
const CASES: &[(
    &str,
    FileKind,
    u64,
    u64,
    (u32, u32),
    (u32, u32),
    &str,
    Option<&str>,
)] = &[
    (
        "a7r2.ARW",
        FileKind::Arw,
        146082,
        581688,
        (1616, 1080),
        (7952, 5304),
        "ILCE-7RM2",
        Some("FE 24-70mm F2.8 GM"),
    ),
    (
        "rx1r2.ARW",
        FileKind::Arw,
        138914,
        272953,
        (1616, 1080),
        (7952, 5304),
        "DSC-RX1RM2",
        None,
    ),
    (
        "rx10m3.ARW",
        FileKind::Arw,
        138914,
        773103,
        (1616, 1080),
        (5472, 3648),
        "DSC-RX10M3",
        None,
    ),
    (
        "rx100m3.ARW",
        FileKind::Arw,
        137378,
        607280,
        (1616, 1080),
        (5472, 3648),
        "DSC-RX100M3",
        None,
    ),
    (
        "x100f.RAF",
        FileKind::Raf,
        148,
        859861,
        (1920, 1280),
        (6000, 4000),
        "X100F",
        None,
    ),
    (
        "xt2.RAF",
        FileKind::Raf,
        148,
        870725,
        (1920, 1280),
        (6000, 4000),
        "X-T2",
        Some("XF35mmF1.4 R"),
    ),
];

#[test]
fn kind_by_magic_and_extension() {
    for c in CASES {
        assert_eq!(kind_of(&fixture(c.0)), c.1, "{}", c.0);
    }
    // Missing file: extension fallback.
    assert_eq!(kind_of(Path::new("nope/x.arw")), FileKind::Arw);
    assert_eq!(kind_of(Path::new("nope/x.RAF")), FileKind::Raf);
    assert_eq!(kind_of(Path::new("nope/x.JPG")), FileKind::Jpeg);
    assert_eq!(kind_of(Path::new("nope/x.txt")), FileKind::Other);
}

#[test]
fn preview_offsets_and_bytes() {
    for c in CASES {
        let p = fixture(c.0);
        let found = find_preview(&p).unwrap();
        assert_eq!((found.offset, found.len), (c.2, c.3), "{}", c.0);
        let bytes = read_preview_bytes(&p).unwrap();
        assert_eq!(bytes.len() as u64, c.3);
        assert_eq!(&bytes[..2], &[0xFF, 0xD8]);
        assert_eq!(&bytes[bytes.len() - 2..], &[0xFF, 0xD9], "{}", c.0);
    }
}

#[test]
fn decode_full_and_scaled() {
    for c in CASES {
        let bytes = read_preview_bytes(&fixture(c.0)).unwrap();
        assert_eq!(jpeg_dimensions(&bytes).unwrap(), c.4);
        let full = decode_jpeg(&bytes, None).unwrap();
        assert_eq!((full.width, full.height), c.4, "{}", c.0);
        assert_eq!(full.data.len(), (full.width * full.height * 4) as usize);
        assert!(full.data.chunks(4).take(1000).all(|p| p[3] == 255));

        let thumb = decode_jpeg(&bytes, Some(320)).unwrap();
        let long = thumb.width.max(thumb.height);
        assert!(
            (320..640).contains(&long),
            "{}: thumb long side {long}",
            c.0
        );
        assert_eq!(thumb.data.len(), (thumb.width * thumb.height * 4) as usize);

        // Asking for more than the image has falls back to full size.
        let big = decode_jpeg(&bytes, Some(5000)).unwrap();
        assert_eq!((big.width, big.height), c.4);
    }
}

#[test]
fn exif_info() {
    for c in CASES {
        let info = read_info(&fixture(c.0)).unwrap();
        assert_eq!(info.model.as_deref(), Some(c.6), "{}", c.0);
        assert_eq!(info.lens.as_deref(), c.7, "{}", c.0);
        assert_eq!(
            (info.width, info.height),
            (Some(c.5.0), Some(c.5.1)),
            "{}",
            c.0
        );
        assert_eq!(info.orientation, 1);
        assert!(info.iso.is_some() && info.aperture.is_some() && info.exposure.is_some());
        assert!(
            info.taken_at
                .as_deref()
                .is_some_and(|t| t.len() == 19 && t.as_bytes()[4] == b'-')
        );
    }
    let a7 = read_info(&fixture("a7r2.ARW")).unwrap();
    assert_eq!(a7.exposure.as_deref(), Some("1/6"));
    assert_eq!(a7.taken_at.as_deref(), Some("2017-04-06 18:44:38"));
    assert_eq!(a7.focal_35mm, Some(51));
}

#[test]
fn plain_jpeg_roundtrip() {
    // Write a preview out as a standalone .jpg: kind, preview range and info must work on it.
    let bytes = read_preview_bytes(&fixture("xt2.RAF")).unwrap();
    let dir = std::env::temp_dir().join(format!("loupe-media-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plain.jpg");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(kind_of(&path), FileKind::Jpeg);
    let found = find_preview(&path).unwrap();
    assert_eq!((found.offset, found.len), (0, bytes.len() as u64));
    let info = read_info(&path).unwrap();
    assert_eq!(info.model.as_deref(), Some("X-T2"));
    assert_eq!((info.width, info.height), (Some(1920), Some(1280)));
    assert_eq!(jpeg_orientation(&bytes).to_exif(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn broken_files_error_cleanly() {
    let dir = std::env::temp_dir().join(format!("loupe-media-broken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // TIFF header whose IFD offset points past the end of the file.
    let bad = dir.join("bad.ARW");
    std::fs::write(&bad, b"II*\0\xFF\xFF\xFF\x7F").unwrap();
    assert!(matches!(
        find_preview(&bad),
        Err(MediaError::Io(_) | MediaError::Format(_))
    ));
    // RAF whose JPEG range lies outside the file.
    let mut raf = vec![0u8; 200];
    raf[..16].copy_from_slice(b"FUJIFILMCCD-RAW ");
    raf[84..88].copy_from_slice(&1000u32.to_be_bytes());
    raf[88..92].copy_from_slice(&50u32.to_be_bytes());
    let bad = dir.join("bad.RAF");
    std::fs::write(&bad, &raf).unwrap();
    assert!(matches!(find_preview(&bad), Err(MediaError::Format(_))));
    assert!(decode_jpeg(b"not a jpeg", None).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
