# Loupe

A fast photo viewer and culler for photographers (Windows 11 + macOS). Opens RAW files (Sony ARW, Fujifilm RAF)
instantly through their embedded JPEG, lets you rate / label / pick / reject from the keyboard and writes the result
to XMP sidecars that Lightroom and Capture One read.

**[User guide](docs/USER_GUIDE.md)**

Status: **M1b** (viewer UI: browse, zoom, EXIF, filmstrip). Rating, XMP, grid and compare come later; see `docs/plans/v1.md`.

## Layout

- `crates/core` pure model (marks, XMP, filters), no I/O toward the OS
- `crates/media` embedded-preview extraction, JPEG decode to BGRA, EXIF
- `crates/ui` theme tokens + button/icon (copied from Timbre, MIT)
- `crates/app` the `loupe` app: window, viewer, caches, texts (Vietnamese default, English)
- `crates/bench` `loupe-bench`, a CLI that times the above on a folder of real photos

## Using it

`loupe [file-or-folder]`, drop a file/folder on the window, or Ctrl/Cmd+O to pick a folder. RAW+JPG pairs with the same
name are one shot. At 100% the paired JPG is used, else the RAW is decoded in the background (Fuji X-Trans RAW is
soft: use a paired JPG to check focus).

| Key | Action |
|---|---|
| Left / Right, Home / End | previous / next, first / last shot (zoom resets to fit) |
| Z, Space, click | toggle fit and 100% (at the pointer) |
| mouse wheel | zoom between fit and 400% at the pointer; drag pans |
| I | info (EXIF) panel |
| Tab | hide / show the filmstrip and info panel |
| F, Esc | fullscreen, leave fullscreen |
| Ctrl/Cmd+O | open folder |

## Debug flags

`--debug-footprint` (log memory every 25 navigations, macOS), `--auto-cycle N` (step N shots then quit),
`--start-index N`, `--start-zoom100`, `--show-info`, `--lang en|vi`.

## Build

```
cargo test --workspace
cargo run -p loupe-app --release -- <dir>
cargo run -p loupe-bench --release -- <dir> [--verify]
```

`--verify` compares against `exiftool` (must be on `PATH`).

## License

MIT, see `LICENSE`.
