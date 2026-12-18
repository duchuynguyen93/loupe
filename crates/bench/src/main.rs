//! `loupe-bench <dir> [--verify]`: times preview open, JPEG decode, thumb decode and EXIF on every
//! ARW/RAF/JPG in a folder. `--verify` compares against `exiftool` (byte-exact preview + EXIF fields).
//! `--load` instead times the M1 loaders (`load_screen`, `load_thumb`, `load_full`) per RAW/JPG shot.
//! `--raw` also times full RAW decode; `--raw-png <outdir>` (implies `--raw`) writes preview-vs-RAW PNGs.

#![allow(clippy::print_stdout, reason = "CLI tool, the table is the output")]
#![allow(clippy::print_stderr, reason = "CLI tool")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use std::sync::atomic::AtomicBool;

use loupe_media::{
    Bgra, FileKind, ShotInfo, ToneMode, apply_luts, decode_jpeg, decode_raw_full, find_preview,
    kind_of, load_full, load_screen, load_thumb, read_info, read_preview_bytes, tone_luts,
};

const THUMB_SIDE: u32 = 320;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let mut dir = None;
    let mut verify = false;
    let mut raw = false;
    let mut load = false;
    let mut raw_png: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--verify" => verify = true,
            "--raw" => raw = true,
            "--load" => load = true,
            "--raw-png" => {
                raw = true;
                raw_png = args.next().map(PathBuf::from);
                if raw_png.is_none() {
                    eprintln!("--raw-png needs an output directory");
                    std::process::exit(2);
                }
            }
            _ => dir = Some(PathBuf::from(a)),
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: loupe-bench <dir> [--verify] [--raw] [--raw-png <outdir>] [--load]");
        std::process::exit(2);
    };
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_file() && kind_of(p) != FileKind::Other)
            .collect(),
        Err(e) => {
            eprintln!("cannot read {}: {e}", dir.display());
            std::process::exit(1);
        }
    };
    files.sort();
    if load {
        std::process::exit(load_section(&files));
    }

    println!(
        "{:<22} {:<5} {:>10} {:>9} {:>9} {:>9} {:>8} {:>11}  {:<14} lens",
        "file",
        "kind",
        "preview B",
        "open ms",
        "full ms",
        "thumb ms",
        "exif ms",
        "original",
        "model"
    );
    let mut failures = 0;
    for path in &files {
        if let Err(e) = bench_one(path, verify) {
            println!("{:<22} ERROR {e}", name_of(path));
            failures += 1;
        }
    }
    match peak_rss_mb() {
        Some(mb) => println!("peak RSS: {mb:.0} MB"),
        None => println!("peak RSS: n/a"),
    }
    if raw {
        failures += raw_section(&files, raw_png.as_deref());
    }
    if failures > 0 {
        std::process::exit(1);
    }
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn bench_one(path: &Path, verify: bool) -> Result<(), String> {
    let kind = kind_of(path);
    let t = Instant::now();
    let found = find_preview(path).map_err(|e| e.to_string())?;
    let bytes = read_preview_bytes(path).map_err(|e| e.to_string())?;
    let open = ms(t);

    let t = Instant::now();
    let full = decode_jpeg(&bytes, None).map_err(|e| e.to_string())?;
    let full_ms = ms(t);

    let t = Instant::now();
    let thumb = decode_jpeg(&bytes, Some(THUMB_SIDE)).map_err(|e| e.to_string())?;
    let thumb_ms = ms(t);

    let t = Instant::now();
    let info = read_info(path).map_err(|e| e.to_string())?;
    let exif_ms = ms(t);

    let orig = match (info.width, info.height) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => "?".into(),
    };
    println!(
        "{:<22} {:<5} {:>10} {:>9.1} {:>9.1} {:>9.1} {:>8.1} {:>11}  {:<14} {}",
        name_of(path),
        format!("{kind:?}"),
        found.len,
        open,
        full_ms,
        thumb_ms,
        exif_ms,
        orig,
        info.model.as_deref().unwrap_or("?"),
        info.lens.as_deref().unwrap_or("-"),
    );
    println!(
        "    preview {}x{} @{}, thumb {}x{}",
        full.width, full.height, found.offset, thumb.width, thumb.height
    );
    if verify {
        verify_one(path, kind, &bytes, &info);
    }
    Ok(())
}

fn verify_one(path: &Path, kind: FileKind, bytes: &[u8], info: &ShotInfo) {
    if matches!(kind, FileKind::Arw | FileKind::Raf) {
        match Command::new("exiftool")
            .args(["-b", "-PreviewImage"])
            .arg(path)
            .output()
        {
            Ok(out) if out.stdout == bytes => {
                println!("    verify preview: IDENTICAL ({} B)", bytes.len())
            }
            Ok(out) => println!(
                "    verify preview: MISMATCH (ours {} B, exiftool {} B)",
                bytes.len(),
                out.stdout.len()
            ),
            Err(e) => println!("    verify preview: exiftool failed: {e}"),
        }
    }
    let out = Command::new("exiftool")
        .args([
            "-n",
            "-s",
            "-T",
            "-Model",
            "-LensModel",
            "-FocalLength",
            "-FocalLengthIn35mmFormat",
            "-FNumber",
            "-ExposureTime",
            "-ISO",
            "-ExposureCompensation",
            "-DateTimeOriginal",
            "-Orientation",
            "-ExifImageWidth",
            "-ExifImageHeight",
            "-ImageSize",
        ])
        .arg(path)
        .output();
    let Ok(out) = out else {
        println!("    verify exif: exiftool failed to start");
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let f: Vec<&str> = text.trim_end_matches('\n').split('\t').collect();
    if f.len() < 13 {
        println!("    verify exif: unexpected exiftool output {text:?}");
        return;
    }
    let num = |s: &str| s.parse::<f64>().ok();
    let close = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 0.01,
        (None, None) => true,
        _ => false,
    };
    let opt = |s: &str| (s != "-").then(|| s.to_owned());
    let exp_ours = info.exposure.as_deref().map(|s| match s.split_once('/') {
        Some((n, d)) => n.parse::<f64>().unwrap_or(0.0) / d.parse::<f64>().unwrap_or(1.0),
        None => s.parse().unwrap_or(0.0),
    });
    let exp_theirs = num(f[5]);
    // RAF: the composite ImageSize is the cropped sensor size; others: the EXIF pixel size.
    let size_theirs = if kind == FileKind::Raf || f[10] == "-" {
        f[12].replace(' ', "x")
    } else {
        format!("{}x{}", f[10], f[11])
    };
    let size_ours = match (info.width, info.height) {
        (Some(w), Some(h)) => Some(format!("{w}x{h}")),
        _ => None,
    };
    let checks: Vec<(&str, bool, String, String)> = vec![
        (
            "Model",
            info.model == opt(f[0]),
            fmt(&info.model),
            f[0].into(),
        ),
        ("Lens", info.lens == opt(f[1]), fmt(&info.lens), f[1].into()),
        (
            "FocalLength",
            close(info.focal_mm.map(f64::from), num(f[2])),
            fmt(&info.focal_mm),
            f[2].into(),
        ),
        (
            "Focal35",
            close(info.focal_35mm.map(f64::from), num(f[3])),
            fmt(&info.focal_35mm),
            f[3].into(),
        ),
        (
            "FNumber",
            close(info.aperture.map(f64::from), num(f[4])),
            fmt(&info.aperture),
            f[4].into(),
        ),
        (
            "Exposure",
            match (exp_ours, exp_theirs) {
                (Some(a), Some(b)) => (a - b).abs() / b.max(1e-9) < 0.05,
                (None, None) => true,
                _ => false,
            },
            fmt(&info.exposure),
            f[5].into(),
        ),
        (
            "ISO",
            close(info.iso.map(f64::from), num(f[6])),
            fmt(&info.iso),
            f[6].into(),
        ),
        (
            "ExpBias",
            close(info.exposure_bias.map(f64::from), num(f[7])),
            fmt(&info.exposure_bias),
            f[7].into(),
        ),
        (
            "DateTime",
            info.taken_at.as_deref().map(|s| s.replace('-', ":")) == opt(f[8]),
            fmt(&info.taken_at),
            f[8].into(),
        ),
        (
            "Orientation",
            u32::from(info.orientation) == f[9].parse().unwrap_or(1),
            info.orientation.to_string(),
            f[9].into(),
        ),
        (
            "Size",
            size_ours.as_deref() == Some(size_theirs.as_str()),
            fmt(&size_ours),
            size_theirs,
        ),
    ];
    for (name, ok, ours, theirs) in checks {
        println!(
            "    verify {name:<11} {}  ours={ours} exiftool={theirs}",
            if ok { "match   " } else { "MISMATCH" }
        );
    }
}

fn fmt<T: std::fmt::Display>(v: &Option<T>) -> String {
    v.as_ref().map_or_else(|| "-".into(), ToString::to_string)
}

#[cfg(unix)]
fn peak_rss_mb() -> Option<f64> {
    let mut slot = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: `getrusage` fully initialises the struct behind the pointer when it returns 0.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, slot.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    // SAFETY: rc == 0 above, so the struct is initialised.
    let usage = unsafe { slot.assume_init() };
    let raw = usage.ru_maxrss as f64;
    // macOS reports bytes, Linux kilobytes.
    Some(if cfg!(target_os = "macos") {
        raw / 1048576.0
    } else {
        raw / 1024.0
    })
}

#[cfg(not(unix))]
fn peak_rss_mb() -> Option<f64> {
    None
}

/// Times `decode_raw_full` on every ARW/RAF and optionally writes comparison PNGs.
/// Returns the number of failures.
fn raw_section(files: &[PathBuf], png_dir: Option<&Path>) -> u32 {
    println!();
    println!(
        "{:<52} {:>9} {:>11} {:>7} {:>10}",
        "raw file", "full ms", "size", "MP", "RSS MB"
    );
    if let Some(d) = png_dir
        && let Err(e) = std::fs::create_dir_all(d)
    {
        eprintln!("cannot create {}: {e}", d.display());
        return 1;
    }
    let cancel = AtomicBool::new(false);
    let mut failures = 0;
    for path in files {
        if !matches!(kind_of(path), FileKind::Arw | FileKind::Raf) {
            continue;
        }
        let t = Instant::now();
        let img = match decode_raw_full(path, &cancel) {
            Ok(i) => i,
            Err(e) => {
                println!("{:<52} ERROR {e}", name_of(path));
                failures += 1;
                continue;
            }
        };
        let took = ms(t);
        println!(
            "{:<52} {:>9.0} {:>11} {:>7.1} {:>10}",
            name_of(path),
            took,
            format!("{}x{}", img.width, img.height),
            f64::from(img.width) * f64::from(img.height) / 1e6,
            peak_rss_mb().map_or_else(|| "n/a".into(), |m| format!("{m:.0}")),
        );
        if let Some(dir) = png_dir
            && let Err(e) = write_pngs(path, &img, dir, files)
        {
            println!("    png error: {e}");
            failures += 1;
        }
    }
    failures
}

fn to_rgba_image(img: &Bgra) -> Result<image::RgbaImage, String> {
    let mut rgba = img.data.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    image::RgbaImage::from_raw(img.width, img.height, rgba)
        .ok_or("bad buffer size")
        .map_err(String::from)
}

/// Downscales `img` to `w` x `h`.
fn shrink(img: &Bgra, w: u32, h: u32) -> Result<image::RgbaImage, String> {
    Ok(image::imageops::resize(
        &to_rgba_image(img)?,
        w,
        h,
        image::imageops::FilterType::Triangle,
    ))
}

/// 4 panels at preview size: preview | raw | raw + Luma tone match | raw + PerChannel tone match.
/// Also times tone matching (LUT build + apply) on the full-size image.
fn write_pngs(path: &Path, raw: &Bgra, dir: &Path, files: &[PathBuf]) -> Result<(), String> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = read_preview_bytes(path).map_err(|e| e.to_string())?;
    let preview = decode_jpeg(&bytes, None).map_err(|e| e.to_string())?;

    let mut timings = Vec::new();
    let mut panels = vec![
        to_rgba_image(&preview)?,
        shrink(raw, preview.width, preview.height)?,
    ];
    for (name, mode) in [
        ("luma", ToneMode::Luma),
        ("per-channel", ToneMode::PerChannel),
    ] {
        // Time on a full-size copy (the copy itself is not timed).
        let mut full = raw.clone();
        let t = Instant::now();
        let luts = tone_luts(&full, &preview, mode);
        let luts_ms = ms(t);
        let t = Instant::now();
        apply_luts(&mut full, &luts);
        timings.push(format!(
            "{name}: luts {luts_ms:.0} ms + apply {:.0} ms",
            ms(t)
        ));
        panels.push(shrink(&full, preview.width, preview.height)?);
    }
    println!("    tone {}", timings.join(", "));
    let mut canvas = image::RgbaImage::new(preview.width * 4, preview.height);
    for (i, p) in (0i64..).zip(&panels) {
        image::imageops::replace(&mut canvas, p, i * i64::from(preview.width), 0);
    }
    let out = dir.join(format!("{stem}_preview-vs-raw.png"));
    canvas.save(&out).map_err(|e| e.to_string())?;
    println!("    wrote {}", out.display());

    // 100% centre crop: rawler (Luma tone match) next to Apple's decode, if `<stem>_apple.png`
    // was put in the output dir (made with `sips`).
    let apple_path = dir.join(format!("{stem}_apple.png"));
    if apple_path.exists() {
        let apple = image::open(&apple_path)
            .map_err(|e| e.to_string())?
            .to_rgba8();
        let mut toned = raw.clone();
        let luts = tone_luts(&toned, &preview, ToneMode::Luma);
        apply_luts(&mut toned, &luts);
        let mine = to_rgba_image(&toned)?;
        let (cw, ch) = (
            1000.min(mine.width()).min(apple.width()),
            700.min(mine.height()).min(apple.height()),
        );
        let crop = |im: &image::RgbaImage| {
            image::imageops::crop_imm(im, (im.width() - cw) / 2, (im.height() - ch) / 2, cw, ch)
                .to_image()
        };
        let mut canvas = image::RgbaImage::new(cw * 2, ch);
        image::imageops::replace(&mut canvas, &crop(&mine), 0, 0);
        image::imageops::replace(&mut canvas, &crop(&apple), i64::from(cw), 0);
        let out = dir.join(format!("{stem}_crop100_rawler-vs-apple.png"));
        canvas.save(&out).map_err(|e| e.to_string())?;
        println!(
            "    wrote {} (rawler {}x{}, apple {}x{})",
            out.display(),
            mine.width(),
            mine.height(),
            apple.width(),
            apple.height()
        );
    }

    // 100% crop next to the paired JPG (same stem, .JPG/.jpg), if there is one.
    let pair = files.iter().find(|p| {
        kind_of(p) == FileKind::Jpeg
            && p.file_stem() == path.file_stem()
            && p.parent() == path.parent()
    });
    if let Some(jpg_path) = pair {
        let jpg_bytes = std::fs::read(jpg_path).map_err(|e| e.to_string())?;
        let jpg = decode_jpeg(&jpg_bytes, None).map_err(|e| e.to_string())?;
        let (cw, ch) = (
            1000.min(raw.width).min(jpg.width),
            700.min(raw.height).min(jpg.height),
        );
        let crop = |img: &Bgra| -> Result<image::RgbaImage, String> {
            let full = to_rgba_image(img)?;
            Ok(image::imageops::crop_imm(
                &full,
                (img.width - cw) / 2,
                (img.height - ch) / 2,
                cw,
                ch,
            )
            .to_image())
        };
        let (a, b) = (crop(raw)?, crop(&jpg)?);
        let mut canvas = image::RgbaImage::new(cw * 2, ch);
        image::imageops::replace(&mut canvas, &a, 0, 0);
        image::imageops::replace(&mut canvas, &b, i64::from(cw), 0);
        let out = dir.join(format!("{stem}_crop100_raw-vs-jpg.png"));
        canvas.save(&out).map_err(|e| e.to_string())?;
        println!(
            "    wrote {} (raw {}x{}, jpg {}x{})",
            out.display(),
            raw.width,
            raw.height,
            jpg.width,
            jpg.height
        );
    }
    Ok(())
}

/// RAW and/or JPEG files of one shot (same directory, same lowercase stem).
#[derive(Default)]
struct BenchShot {
    raw: Option<PathBuf>,
    jpeg: Option<PathBuf>,
}

const SCREEN_SIDE: u32 = 2560;

/// `--load`: time the three loaders per shot. Returns the number of failures.
fn load_section(files: &[PathBuf]) -> i32 {
    let mut shots: BTreeMap<String, BenchShot> = BTreeMap::new();
    for p in files {
        let key = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let shot = shots.entry(key).or_default();
        if kind_of(p) == FileKind::Jpeg {
            shot.jpeg = Some(p.clone());
        } else {
            shot.raw = Some(p.clone());
        }
    }
    println!(
        "{:<44} {:>9} {:<16} {:>10} {:>11} {:>8} {:>10} {:>9} {:<10} {:>10}",
        "shot",
        "screen ms",
        "source",
        "screen px",
        "original",
        "thumb ms",
        "thumb px",
        "full ms",
        "source",
        "full px"
    );
    let cancel = AtomicBool::new(false);
    let mut failures = 0;
    for shot in shots.values() {
        let (raw, jpeg) = (shot.raw.as_deref(), shot.jpeg.as_deref());
        let label = match (raw, jpeg) {
            (Some(r), Some(j)) => format!("{} + {}", name_of(r), name_of(j)),
            (Some(p), None) | (None, Some(p)) => name_of(p),
            (None, None) => continue,
        };
        let t = Instant::now();
        let screen = match load_screen(raw, jpeg, SCREEN_SIDE) {
            Ok(s) => s,
            Err(e) => {
                println!("{label:<44} screen ERROR {e}");
                failures += 1;
                continue;
            }
        };
        let screen_ms = ms(t);
        let t = Instant::now();
        let thumb = load_thumb(raw, jpeg, THUMB_SIDE);
        let thumb_ms = ms(t);
        let t = Instant::now();
        let full = load_full(raw, jpeg, &screen.bgra, &cancel);
        let full_ms = ms(t);
        let px = |b: &Bgra| format!("{}x{}", b.width, b.height);
        let orig = match (screen.orig_w, screen.orig_h) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            _ => "?".into(),
        };
        let (thumb_px, thumb_err) = match &thumb {
            Ok(b) => (px(b), None),
            Err(e) => ("-".into(), Some(e.to_string())),
        };
        let (full_src, full_px, full_err) = match &full {
            Ok(f) => (format!("{:?}", f.source), px(&f.bgra), None),
            Err(e) => ("-".into(), "-".into(), Some(e.to_string())),
        };
        println!(
            "{label:<44} {screen_ms:>9.1} {:<16} {:>10} {orig:>11} {thumb_ms:>8.1} {thumb_px:>10} {full_ms:>9.1} {full_src:<10} {full_px:>10}",
            format!("{:?}", screen.source),
            px(&screen.bgra),
        );
        for e in [thumb_err, full_err].into_iter().flatten() {
            println!("    ERROR {e}");
            failures += 1;
        }
    }
    match peak_rss_mb() {
        Some(mb) => println!("peak RSS: {mb:.0} MB"),
        None => println!("peak RSS: n/a"),
    }
    failures
}
