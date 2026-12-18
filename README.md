# Loupe

A fast photo viewer and culler for photographers (Windows 11 + macOS). Opens RAW files (Sony ARW, Fujifilm RAF)
instantly through their embedded JPEG, lets you rate / label / pick / reject from the keyboard and writes the result
to XMP sidecars that Lightroom and Capture One read.

Status: **M0** (foundation + measurements). There is no app yet; see `docs/plans/v1.md`.

## Layout

- `crates/core` pure model (marks, XMP, filters), no I/O toward the OS
- `crates/media` embedded-preview extraction, JPEG decode to BGRA, EXIF
- `crates/bench` `loupe-bench`, a CLI that times the above on a folder of real photos

## Build

```
cargo test --workspace
cargo run -p loupe-bench --release -- <dir> [--verify]
```

`--verify` compares against `exiftool` (must be on `PATH`).

## License

MIT, see `LICENSE`.
