# M0 part A results (2026-12-18)

Scope: workspace scaffold, embedded-preview extraction, EXIF, `loupe-bench`. Not covered here: RAW full decode
(M0 step 4) and the GPUI spike (step 6).

## Crates

| Crate | Version | License | Use |
|---|---|---|---|
| `zune-jpeg` | 0.5.17 | MIT OR Apache-2.0 OR Zlib | JPEG decode, BGRA output, DCT-scaled decode (`decode_scaled_into`, `JpegScale` 1/8..7/8) |
| `zune-core` | 0.5.5 | MIT OR Apache-2.0 OR Zlib | `ColorSpace::BGRA`, `DecoderOptions` |
| `kamadak-exif` | 0.6.2 | BSD-2-Clause | EXIF (the one EXIF crate; `nom-exif` was not needed) |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | errors |
| `libc` (bench, unix only) | 0.2.191 | MIT OR Apache-2.0 | `getrusage` for peak RSS |

No crate has a C/C++ build script. Parsers for ARW (TIFF IFD0/IFD1) and RAF (header) are hand-written.

Why kamadak-exif is enough: it parses ARW directly (`Reader::read_raw` on the first 4 MB of the file, so an 86 MB ARW
costs ~2 ms), and RAF/JPG through the JPEG container. All fields matched exiftool on all 11 files, so the plan's
fallback to `nom-exif` was not needed.

## Decisions

- RAF original size comes from the RAF CFA header (record 0x0111, `height, width` u16), because the EXIF inside the
  RAF's JPEG describes the 1920x1280 preview. Matches exiftool `ImageSize` (6000x4000, the cropped size).
- ARW original size is `PixelXDimension/PixelYDimension` (7952x5304); exiftool's raw `ImageSize` (8000x5320 on A7R II)
  includes sensor margins and is not what the app shows.
- Scaled decode picks the smallest of 1/8, 1/4, 3/8, 1/2, 5/8, 3/4, 7/8 whose long side is still `>= max_side`
  (so a 320 px thumb of a 1616x1080 preview is 404x270; of a 6000x4000 JPG is 750x500).
- Output is BGRA (checked: mean B/G/R of the X-T2 preview equals PIL's mean R/G/B reversed).
- `kind_of`: RAF and JPEG by magic; a little-endian TIFF header counts as ARW only together with the `.arw`
  extension (DNG/CR2 share that header). Unreadable files fall back to the extension.
- Fixtures: 6 truncated CC0 files from raw.pixls.us (4.4 MB total) in `crates/media/tests/fixtures/`.

Naming: `user_*` files are the author's own photos (not published): `user_RX1RII.ARW` = RX1R II ARW, 42 MP uncompressed;
`user_X100F_a/b` = X100F JPG / JPG+RAF pair, 24 MP; `user_XT2.JPG` = X-T2 JPG, 24 MP.

## Bench: `~/Pictures/shutter-test` (real files, release build, M1 Pro, warm file cache)

```
file                   kind   preview B   open ms   full ms  thumb ms  exif ms    original  model          lens
user_RX1RII.ARW           Arw       829500       1.1      12.1      13.0      2.8   7952x5304  DSC-RX1RM2     -
    preview 1616x1080 @140962, thumb 404x270
    verify preview: IDENTICAL (829500 B)
    verify Model       match     ours=DSC-RX1RM2 exiftool=DSC-RX1RM2
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=35 exiftool=35
    verify Focal35     match     ours=35 exiftool=35
    verify FNumber     match     ours=6.3 exiftool=6.3
    verify Exposure    match     ours=1/1600 exiftool=0.000625
    verify ISO         match     ours=200 exiftool=200
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2018-12-04 09:11:03 exiftool=2018:12:04 09:11:03
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=7952x5304 exiftool=7952x5304
user_X100F_a.JPG           Jpeg    14131213       5.0     144.6     115.1      0.2   6000x4000  X100F          -
    preview 6000x4000 @0, thumb 750x500
    verify Model       match     ours=X100F exiftool=X100F
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=23 exiftool=23
    verify Focal35     match     ours=- exiftool=-
    verify FNumber     match     ours=8 exiftool=8
    verify Exposure    match     ours=1/100 exiftool=0.01
    verify ISO         match     ours=1600 exiftool=1600
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2017-07-07 18:18:39 exiftool=2017:07:07 18:18:39
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
user_X100F_b.JPG           Jpeg    14833873       4.6     147.0     116.7      0.3   6000x4000  X100F          -
    preview 6000x4000 @0, thumb 750x500
    verify Model       match     ours=X100F exiftool=X100F
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=23 exiftool=23
    verify Focal35     match     ours=- exiftool=-
    verify FNumber     match     ours=2 exiftool=2
    verify Exposure    match     ours=1/450 exiftool=0.002222222222
    verify ISO         match     ours=200 exiftool=200
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2018-02-11 08:16:14 exiftool=2018:02:11 08:16:14
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
user_X100F_b.RAF           Raf       896387       1.5       9.3       8.5      0.4   6000x4000  X100F          -
    preview 1920x1280 @148, thumb 480x320
    verify preview: IDENTICAL (896387 B)
    verify Model       match     ours=X100F exiftool=X100F
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=23 exiftool=23
    verify Focal35     match     ours=- exiftool=-
    verify FNumber     match     ours=2 exiftool=2
    verify Exposure    match     ours=1/450 exiftool=0.002222222222
    verify ISO         match     ours=200 exiftool=200
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2018-02-11 08:16:14 exiftool=2018:02:11 08:16:14
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
user_XT2.JPG           Jpeg    14761544       5.2     132.3     111.2      0.2   6000x4000  X-T2           XF10-24mmF4 R OIS
    preview 6000x4000 @0, thumb 750x500
    verify Model       match     ours=X-T2 exiftool=X-T2
    verify Lens        match     ours=XF10-24mmF4 R OIS exiftool=XF10-24mmF4 R OIS
    verify FocalLength match     ours=24 exiftool=24
    verify Focal35     match     ours=36 exiftool=36
    verify FNumber     match     ours=7.1 exiftool=7.1
    verify Exposure    match     ours=1/8000 exiftool=0.000125
    verify ISO         match     ours=2500 exiftool=2500
    verify ExpBias     match     ours=-0.67 exiftool=-0.67
    verify DateTime    match     ours=2018-03-03 10:10:37 exiftool=2018:03:03 10:10:37
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
peak RSS: 140 MB
```

## Bench: `~/Pictures/loupe-samples` (full raw.pixls.us files, CC0; sources in `SOURCES.txt` next to them)

```
file                   kind   preview B   open ms   full ms  thumb ms  exif ms    original  model          lens
20170114_173532_TFW04723.RAF Raf       870725       0.4       9.8       8.6      0.3   6000x4000  X-T2           XF35mmF1.4 R
    preview 1920x1280 @148, thumb 480x320
    verify preview: IDENTICAL (870725 B)
    verify Model       match     ours=X-T2 exiftool=X-T2
    verify Lens        match     ours=XF35mmF1.4 R exiftool=XF35mmF1.4 R
    verify FocalLength match     ours=35 exiftool=35
    verify Focal35     match     ours=53 exiftool=53
    verify FNumber     match     ours=2.8 exiftool=2.8
    verify Exposure    match     ours=1/20 exiftool=0.05
    verify ISO         match     ours=200 exiftool=200
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2017-01-14 17:35:32 exiftool=2017:01:14 17:35:32
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
DSC00734.ARW           Arw       607280       1.5       6.7       6.5      2.1   5472x3648  DSC-RX100M3    -
    preview 1616x1080 @137378, thumb 404x270
    verify preview: IDENTICAL (607280 B)
    verify Model       match     ours=DSC-RX100M3 exiftool=DSC-RX100M3
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=8.8 exiftool=8.8
    verify Focal35     match     ours=24 exiftool=24
    verify FNumber     match     ours=2.8 exiftool=2.8
    verify Exposure    match     ours=1/500 exiftool=0.002
    verify ISO         match     ours=125 exiftool=125
    verify ExpBias     match     ours=0.7 exiftool=0.7
    verify DateTime    match     ours=2017-12-29 12:06:21 exiftool=2017:12:29 12:06:21
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=5472x3648 exiftool=5472x3648
DSCF5760_x100f_lossless_compressed_raw_Temple.RAF Raf       859861       1.3       8.7       8.8      0.5   6000x4000  X100F          -
    preview 1920x1280 @148, thumb 480x320
    verify preview: IDENTICAL (859861 B)
    verify Model       match     ours=X100F exiftool=X100F
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=23 exiftool=23
    verify Focal35     match     ours=- exiftool=-
    verify FNumber     match     ours=5.6 exiftool=5.6
    verify Exposure    match     ours=1/120 exiftool=0.008333333333
    verify ISO         match     ours=200 exiftool=200
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2017-11-09 09:33:52 exiftool=2017:11:09 09:33:52
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=6000x4000 exiftool=6000x4000
RAW_SONY_RX10M3.ARW    Arw       773103       1.5       8.4       7.5      1.8   5472x3648  DSC-RX10M3     -
    preview 1616x1080 @138914, thumb 404x270
    verify preview: IDENTICAL (773103 B)
    verify Model       match     ours=DSC-RX10M3 exiftool=DSC-RX10M3
    verify Lens        match     ours=- exiftool=-
    verify FocalLength match     ours=12.33 exiftool=12.33
    verify Focal35     match     ours=34 exiftool=34
    verify FNumber     match     ours=2.8 exiftool=2.8
    verify Exposure    match     ours=1/200 exiftool=0.005
    verify ISO         match     ours=100 exiftool=100
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2017-02-19 15:24:50 exiftool=2017:02:19 15:24:50
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=5472x3648 exiftool=5472x3648
a7r2_14-bit-compressed.ARW Arw       581688       1.4       7.1       6.2      2.0   7952x5304  ILCE-7RM2      FE 24-70mm F2.8 GM
    preview 1616x1080 @146082, thumb 404x270
    verify preview: IDENTICAL (581688 B)
    verify Model       match     ours=ILCE-7RM2 exiftool=ILCE-7RM2
    verify Lens        match     ours=FE 24-70mm F2.8 GM exiftool=FE 24-70mm F2.8 GM
    verify FocalLength match     ours=51 exiftool=51
    verify Focal35     match     ours=51 exiftool=51
    verify FNumber     match     ours=13 exiftool=13
    verify Exposure    match     ours=1/6 exiftool=0.1666666667
    verify ISO         match     ours=100 exiftool=100
    verify ExpBias     match     ours=0 exiftool=0
    verify DateTime    match     ours=2017-04-06 18:44:38 exiftool=2017:04:06 18:44:38
    verify Orientation match     ours=1 exiftool=1
    verify Size        match     ours=7952x5304 exiftool=7952x5304
peak RSS: 32 MB
```

Columns: `open ms` = find preview + read bytes; `full ms` = decode the whole preview; `thumb ms` = scaled decode to
>= 320 px; `exif ms` = `read_info`.

## exiftool verification

- Preview bytes: **byte-identical** to `exiftool -b -PreviewImage` on the 7 full-size ARW/RAF files (2 user files: 1 ARW
  and 1 RAF; 5 downloaded samples), and on the 6 truncated fixtures during development).
- Fields (Model, LensModel, FocalLength, FocalLengthIn35mmFormat, FNumber, ExposureTime, ISO, ExposureCompensation,
  DateTimeOriginal, Orientation, original size): **0 mismatches** over all 10 files of both folders (`grep -c MISMATCH`
  = 0 for both runs). Cameras covered: A7R II, RX1R II (user ARW), RX10 III, RX100 III, X-T2 (RAF + JPG), X100F (RAF + JPG).
- Lens is `-` (absent in EXIF) for the RX1R II, RX10 III, RX100 III and X100F, same as exiftool (fixed lenses).
  Fuji X100F `FocalLengthIn35mmFormat` is also absent in both.
- Exposure is compared numerically (ours `1/250` vs exiftool `0.004`) with 5% tolerance.

## Notes

- Opening a RAW preview costs 0.4-1.8 ms; the cost of a 1616x1080 / 1920x1280 full preview decode is 7-14 ms; 320 px
  thumb 6-13 ms. Plain 24 MP JPGs are the slow case: ~115 ms for a 1/8 thumb (entropy decoding dominates),
  ~145 ms full. Thumbnails of JPG-only shots will be the bottleneck of the grid, not RAW previews.
- Peak RSS: 32 MB for the samples folder, 140 MB for shutter-test (14 MB JPGs + 24 MP decode).
- Windows: `cargo check --workspace --target x86_64-pc-windows-msvc` passes; the bench prints `peak RSS: n/a` there.
- Not tested: portrait (Orientation 6/8) files, none of the samples is rotated. Orientation transforms are covered by a
  unit test on a synthetic 3x2 image.

---

# M0 part B results (2026-12-18)

## Step 4: RAW full decode (`loupe-media`, feature `raw-decode`, on by default)

`rawler 0.8.0` (LGPL-2.1, https://github.com/dnglab/dnglab). Pure Rust: `cargo tree -p loupe-media -e build,normal`
has no cc/cmake/bindgen/pkg-config/ring/rustls/ureq. Crates added by the feature: 143 unique in the media tree with
it vs 13 without = **130 added** (rawler pulls rayon, image, jxl-oxide, chrono, ...).

API used (all in `rawler-0.8.0/src`):
- `lib.rs: decode_file(path) -> RawImage` (decoders for ARW, RAF incl. X-Trans and compressed RAF).
- `imgop/develop.rs: RawDevelop::default().develop_intermediate(&RawImage) -> Intermediate`
  (`ThreeColor(Color2D<f32,3>)` for our cameras).
- Pipeline `RawDevelop` default steps: Rescale (black/white level) -> Demosaic -> FujiRotate -> CropActiveArea ->
  WhiteBalance (camera WB coeffs) -> Calibrate (camera colour matrix, D65 preferred, Bradford adaptation otherwise,
  to sRGB) -> CropDefault -> SRgb (sRGB gamma 2.4 piecewise). Output is f32 in 0..1.
- Demosaic: **Bayer = PPG** (`imgop/sensor/bayer/ppg.rs`), 4-colour Bayer = bilinear, **X-Trans = bilinear**
  (`XTransBilinearDemosaic`, `imgop/sensor/xtrans`). No tone curve, no baseline exposure, no sharpening, no film simulation.
- Multithreaded through rayon inside rawler (gamma, matrix, parts of demosaic).
- `loupe_media::decode_raw_full(path, &AtomicBool) -> Result<Bgra, MediaError>`: f32 -> u8 BGRA, cropped size,
  orientation NOT applied. Cancel is checked before decode, between decode and develop, and between develop and
  conversion only (rawler has no cancel hook inside a stage). Panics inside rawler (it still has `todo!()` /
  `unimplemented!()` for exotic sensors) are caught and returned as `MediaError::Decode`. New variant `MediaError::Cancelled`.

## `loupe-bench --raw [--raw-png <outdir>]` (release, M1 Pro)

| File | Camera | Size | MP | `decode_raw_full` ms | RSS after (MB, cumulative peak) |
|---|---|---|---|---|---|
| user_RX1RII.ARW (uncompressed) | RX1R II | 7952x5304 | 42.2 | 846 | 1429 |
| user_X100F_b.RAF (uncompressed) | X100F | 6000x4000 | 24.0 | 366 | 1685 |
| 20170114_173532_TFW04723.RAF | X-T2 | 6000x4000 | 24.0 | 384 | 899 |
| DSC00734.ARW | RX100 III | 5472x3648 | 20.0 | 200 | 1098 |
| DSCF5760_x100f_lossless_compressed_raw_Temple.RAF | X100F (lossless compressed) | 6000x4000 | 24.0 | 384 | 1119 |
| RAW_SONY_RX10M3.ARW | RX10 III | 5472x3648 | 20.0 | 187 | 1143 |
| a7r2_14-bit-compressed.ARW | A7R II (compressed) | 7952x5304 | 42.2 | 614 | 1996 |

(Two runs, one per folder, so RSS is the peak of that process so far.) All 7 decode; sizes equal the EXIF size
(cropped). Far under the 3 s target. **Peak memory is the issue: ~1-2 GB** during develop because rawler works in
f32 and clones the RawImage (42 MP: u16 -> f32 -> mono f32 -> RGB f32 = ~500 MB for the RGB alone). Output BGRA is 169 MB.
Only one decode at a time is affordable; cheaper memory would need our own staging (not done, out of scope).

Visual check (PNGs under the scratchpad, not in repo):
- Colour: neutral, no cast; WB and matrix look right on X100F (RAF) and the Sony files.
- The RAW render is **darker and flatter** than the camera JPEG/embedded preview (no tone curve / baseline exposure / film sim).
- **X-Trans 100% crop is clearly softer than the camera JPG** (`user_X100F_b_crop100_raw-vs-jpg.png`): bilinear X-Trans demosaic
  loses fine detail (stone texture, foliage). For zoom-100% on Fuji, a paired JPG is much better than this RAW decode.
  Bayer (Sony) with PPG not yet judged at 100% by eye.

Output files (kept outside the repo): `<stem>_preview-vs-raw.png` for each of the 7
RAWs (left preview, right RAW downscaled) and `user_X100F_b_crop100_raw-vs-jpg.png` (1000x700 centre, left RAW, right JPG).

## Step 6: GPUI spike (`crates/app/examples/big_image_spike.rs`)

- Window opened and worked on this Mac. `RenderImage::new(vec![image::Frame::new(RgbaImage)])` with our BGRA bytes shows
  correct colours (no swap). `img(ImageSource::Render(arc))`; fit = `size_full().object_fit(Contain)`; 100% = absolute
  `img` of `px/scale_factor` size with `left/top` from the pan vector, in an `overflow_hidden` container.
- **Atlas release API: `App::drop_image(&mut self, image: Arc<RenderImage>, current_window: Option<&mut Window>)`**
  (`gpui-pre-0.3.11/src/app.rs:3224`), which calls `Window::drop_image(&mut self, Arc<RenderImage>)`
  (`window.rs:5402`, removes every frame from `sprite_atlas`). Inside a view `cx.drop_image(img, Some(window))` works.
  Used on cache eviction (previews outside +-2) and when leaving an image with a full RAW decode.
- Background work: `cx.background_executor().spawn(..)` awaited inside `cx.spawn_in(window, async move |this, cx| ..)`,
  then `this.update_in(cx, ..)`. Works.
- 42 MP RAW (the user RX1R II ARW) decode in the app: 530 ms; swapped in over the preview; 100% shows the full-resolution image.
  Process RSS with the 42 MP image on screen: ~2.0 GB (decode transient + 169 MB CPU buffer + GPU copy).
- `--auto-cycle 200` RSS trace (previews only, +-2 cache, wrap-around):
  - `~/Pictures/loupe-samples` (6 files): start 99 MB; step 50/100/150/200 = 173 / 173 / 173 / 173 MB. Flat.
  - `~/Pictures/shutter-test` (5 files incl. 24 MP JPGs): start 187 MB; 377 / 377 / 377 / 377 MB. Flat.
- Not verified: pan smoothness by hand (no human at the keyboard; drag code is plain mouse-move deltas, redraw per move);
  EXIF orientation is not applied in the spike; `Z`/Space/arrow keys were exercised only through the auto-cycle path
  (arrows) and `--start-100`, not by real key presses.
- Screenshots (full-screen captures with a user photo and a terminal) are kept outside the repo.

## Step 7

fmt, `cargo test --workspace` (8 tests), clippy `-D warnings` and `cargo check --workspace --target x86_64-pc-windows-msvc`
(including `-p loupe-app --examples`) all pass. CI `build.yml` also builds `big_image_spike` and ships it with
`loupe-bench.exe` in the Windows artifact.

# Part C

## Tone match (`loupe-media::tone`, histogram matching, no pixel pairs)
`tone_luts` samples the RAW every 4th px (inner 80%) and the preview fully (inner 80%), matches mid-point CDFs, enforces
monotonic LUTs. Luma mode = one curve from Rec.709 luma applied to B, G, R. Timings on the full-size image (M1 Pro, release,
rayon apply):

| image | LUT build | apply |
|---|---|---|
| 42 MP (A7R II / user RX1R II) | 5 ms | 5 ms |
| 24 MP (X-Trans) | 4-5 ms | 3 ms |
| 20 MP | 3 ms | 2 ms |

Visual check on `*_preview-vs-raw.png` (4 panels: preview | raw | raw+Luma | raw+PerChannel): Luma lands very close to
the camera JPEG on the Sony files (sky, greens) with no cast. PerChannel also matches colour balance but on a Fuji JPG
(film simulation) it pulls a warm/olive cast into the RAW; Luma is the safer default.

## Sony sharpness at 100%
`user_RX1RII` and `a7r2_14-bit-compressed` 1:1 centre crops (1000x700), rawler + Luma tone vs macOS `sips` decode (both
7952x5304) produced as `*_crop100_rawler-vs-apple.png` (outside the repo, for visual judgement).

## Memory (200 auto-cycle steps, 40 files, cache radius 2, so eviction really happens)
`phys_footprint` via `proc_pid_rusage` (RSS in brackets), start -> end:

| run | start | step 100 | step 200 |
|---|---|---|---|
| RAW previews, drop | 71 MB (RSS 109) | 487 (460) | 363 (318) |
| RAW previews, `--no-drop` | 68 (107) | 1248 (1222) | 1886 (1860) |
| 24 MP JPEG full size, drop | 80 (115) | 934 (903) | 934 (904) |
| 24 MP JPEG full size, `--no-drop` | 115 (152) | 9083 (2855) | 17484 (2718) |

Both controls climb, so the metric can fail. With `drop_image` memory plateaus (and falls); without it the full-size run
reaches 17 GB of footprint while RSS stays near 3 GB (RSS is blind to compressed/GPU memory; use footprint).

## Orientation
Copies with `Orientation=6/8` (ARW from a CC0 sample, X100F JPG): `read_info` returns 6/6/8/8 (matches exiftool). The spike
applies the orientation from `read_info` to previews and the RAW full image; `rot6.ARW` shows upright in fit mode.
Finding: in gpui-pre 0.3.11 `img().size_full().object_fit(Contain)` shows a portrait image cropped (cover-like) in a
landscape window. The spike now computes the fit box by hand (absolute `img` with explicit size); the real viewer must too.

## Licenses (`cargo tree -e normal`, 581 unique crates)
MIT / Apache-2.0 / Zlib / BSD / Unicode-3.0 / Unlicense / 0BSD / CC0-1.0 (`notify`) / BSL-1.0 (`ryu`, dual with Apache-2.0)
dominate. Flags: `rawler` **LGPL-2.1** (expected, text in `LICENSES/LGPL-2.1.txt`); `option-ext` **MPL-2.0** (file-level
copyleft, unmodified, fine). No GPL/AGPL and no unknown licenses.

## Pre-publish hygiene
Current tree scrubbed of the author's photo names and scratch paths. Secret scan: gitleaks not installed; grep over
`git log -p --all` for key/secret/token/password/private-key found only a plan sentence about doing the scan. Only
`crates/media/tests/fixtures/*` (CC0 truncated raw.pixls.us files) are committed as images. Note: git history of earlier
commits still contains the author's photo file names in `docs/` (names only, no image data).
