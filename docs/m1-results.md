# M1a results (2026-12-18)

Scope: `loupe-core` model (grouping, navigator, prefetch plan, `FullSlot`) and `loupe-media::load`
(`load_screen`, `load_thumb`, `load_full`). All images come back already oriented. No UI yet (M1b).

Bench: `loupe-bench <dir> --load` (release, M1 Pro, warm file cache). Shots are grouped by lowercase stem.
Screen long side requested: 2560, thumb: 320 (the bench constant; the plan's 240 behaves the same).
`user_*` are the author's own files (not published); `sample_*` are CC0 files from raw.pixls.us.

## `load_*` per shot

| shot | screen ms | screen source | screen px | original | thumb ms | thumb px | full ms | full source | full px |
|---|---:|---|---|---|---:|---|---:|---|---|
| sample_RAF_1 (X-Trans) | 11.5 | EmbeddedPreview | 1920x1280 | 6000x4000 | 9.3 | 480x320 | 394.5 | RawXTrans | 6000x4000 |
| sample_RAF_2 (X-Trans) | 10.5 | EmbeddedPreview | 1920x1280 | 6000x4000 | 9.1 | 480x320 | 446.3 | RawXTrans | 6000x4000 |
| sample_ARW_42MP | 10.6 | EmbeddedPreview | 1616x1080 | 7952x5304 | 7.3 | 404x270 | 534.0 | Raw | 7952x5304 |
| sample_ARW_20MP_a | 11.1 | EmbeddedPreview | 1616x1080 | 5472x3648 | 7.7 | 404x270 | 217.2 | Raw | 5472x3648 |
| sample_ARW_20MP_b | 10.8 | EmbeddedPreview | 1616x1080 | 5472x3648 | 8.1 | 404x270 | 215.8 | Raw | 5472x3648 |
| user_RX1RII.ARW | 11.8 | EmbeddedPreview | 1616x1080 | 7952x5304 | 8.5 | 404x270 | 513.0 | Raw | 7952x5304 |
| user_X100F_b (RAF + JPG) | 10.8 | EmbeddedPreview | 1920x1280 | 6000x4000 | 9.0 | 480x320 | 153.6 | **PairedJpeg** | 6000x4000 |
| user_JPG_a (JPG only) | 189.2 | Jpeg | 3000x2000 | 6000x4000 | 0.3 | 160x120 | 140.4 | Jpeg | 6000x4000 |
| user_JPG_b (JPG only) | 191.5 | Jpeg | 3000x2000 | 6000x4000 | 0.4 | 160x120 | 138.7 | Jpeg | 6000x4000 |
| rotated_6 (ARW + JPG, EXIF 6) | 13.8 | EmbeddedPreview | **1080x1616** | 3648x5472 | 7.7 | **270x404** | 313.5 | PairedJpeg | **4000x6000** |
| rotated_8 (ARW + JPG, EXIF 8) | 14.7 | EmbeddedPreview | **1080x1616** | 3648x5472 | 7.4 | **270x404** | 300.2 | PairedJpeg | **4000x6000** |

Peak RSS of the process: 1963 MB (RAW folder), 1581 MB (`shutter-test`), 233 MB (rotated, JPEG only).
Rotated files come out portrait (w < h) in screen, thumb and full.

## Notes

- RAW `load_full` develops 24 MP in 0.2-0.45 s and 42 MP in about 0.5 s; one job at a time keeps the peak near 2 GB.
- JPG-only thumb: the camera's EXIF IFD1 thumbnail is 160x120, which passes the `>= 160` rule, so it is used
  (0.3 ms). It is small for a 240 px grid cell; if M1b wants sharper thumbs, raise the threshold (a one-line
  constant) to fall back to the scaled decode.
- JPG-only `load_screen` takes about 190 ms for a 24 MP JPG: DCT-scaled decode to 3000x2000 plus reading the
  whole 14 MB file. That is slower than the full decode (140 ms, no scaling), so the zune scaled path is not
  a win at 1/2 scale. It still returns less data (12 MB vs 96 MB BGRA). Worth revisiting if browsing JPG-only
  folders feels slow.
- Thumbnail path covered by unit tests with synthetic JPEGs (EXIF IFD1 thumbnail used / too small / absent);
  `load_full` RAW is covered by this bench run only (fixtures are truncated).


# M1b results (2026-12-18)

## Built
`crates/ui` (theme tokens incl. `image_bg`, button, icon; copied from Timbre @7f21409), `crates/app` (lib `loupe`):
`viewer.rs` (state, open, input), `jobs.rs` (screen/full/thumb jobs), `stage.rs` (zoom geometry + drawing),
`filmstrip.rs` (own scroll offset, only visible cells rendered, LRU 300 thumbs), `info_panel.rs`, `scan.rs`,
`texts.rs` (vi/en), `mem.rs`. Icons come from gpui-kit's bundled Lucide set; Inter is embedded (OFL).
- Screen cache = exactly `prefetch_plan`, max 2 loads in flight, stale results dropped, evicted -> `cx.drop_image`.
- Full: 300 ms dwell, `FullSlot`, one image held, cancel flag on navigation, late results for the current shot accepted.
- Fit never upscales beyond 100%; fit box is explicit. Zoom resets to fit on navigation.
- Thumbs load only when no screen load is in flight (lower priority), max 2 at once.

## Keys
Left/Right/Home/End, Z/Space/click (100% at pointer), wheel zoom, drag pan, I, Tab, F, Esc, Ctrl/Cmd+O.

## Verification
- fmt, clippy `-D warnings`, `cargo test --workspace`, Windows cross-check: see the hand-off report.
- Footprint, `--auto-cycle 200 --debug-footprint` on a 34-file RAW folder (macOS `phys_footprint`):
  start 18 MB, nav 25: 329, 50: 457, 100: 593, 150: 620, 200: 620 MB. Flat after step 100.
  CAVEAT: the Mac was at the lock screen during the run, so frames were probably not drawn and GPU textures not
  uploaded; the GPU side of the check is not proven.
- Screenshots: NOT taken. The Mac session was locked (screencapture returned a black frame, then the login
  screen), so no window could be captured. Nothing about the on-screen look is verified.

## Known issues
- Tab / key handling, wheel direction, click-vs-drag and drag-and-drop were not exercised by a human.
- A paired-JPG/RAW full load starts after every 300 ms dwell even in fit mode (as specified); a 42 MP RAW costs
  ~0.5 s CPU and up to ~2 GB transient memory each time.
