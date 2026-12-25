# Loupe user guide

Loupe is a fast photo viewer for photographers (Windows 11 and macOS). This guide matches milestone
**M1b**: browsing, zoom, EXIF and filmstrip. Rating, labels, XMP sidecars, grid and compare are **not
available yet**.

## Get it

**There is no release yet**, so there is no installer and no download on the Releases page.

- **Windows:** open [Actions → build](https://github.com/duchuynguyen93/loupe/actions/workflows/build.yml),
  pick a recent successful run on `main` and download the `loupe-windows` artifact. You must be
  signed in to GitHub, and artifacts are kept for only 7 days. Unzip it and run `loupe.exe`
  (the other files in it are developer tools). The exe is not code-signed: if SmartScreen appears,
  click **More info → Run anyway**.
- **From source (Windows or macOS):** install Rust through rustup (the version is pinned in
  `rust-toolchain.toml`), then run:

  ```
  cargo run -p loupe-app --release -- <folder>
  ```

There is nothing to install.

## Open photos

- Press **Ctrl+O** (**Cmd+O** on macOS) and pick a folder.
- Or drop a file or a folder onto the window.
- Or start it with a path: `loupe <file-or-folder>`. Opening a file shows its folder, starting at
  that file.

Loupe reads **Sony ARW, Fujifilm RAF and JPEG**. It lists one folder at a time, without subfolders.
A RAW and a JPG with the same name count as one shot.

## Look at photos

- Move with the arrow keys, or click a thumbnail in the filmstrip.
- Click the photo (or press Z or Space) to switch between fit and 100% at the pointer. The mouse
  wheel zooms from fit up to 400%, and dragging pans.
- Press **I** for the EXIF panel (camera, lens, focal length, aperture, shutter, ISO, exposure
  compensation, date, size, files).

RAW files open through their embedded JPEG, so browsing is instant. At 100% Loupe uses the paired JPG
if there is one; otherwise it decodes the RAW in the background. Fuji X-Trans RAW looks soft: use a
paired JPG to judge focus.

## Keyboard

| Key | Action |
|---|---|
| Left / Right | previous / next shot (zoom resets to fit) |
| Home / End | first / last shot |
| Z, Space | toggle fit and 100% |
| I | info (EXIF) panel |
| Tab | hide or show the filmstrip and info panel |
| F | fullscreen on or off |
| Esc | leave fullscreen |
| Ctrl+O (Cmd+O) | open folder |

## Language

The interface is **Vietnamese by default**. For English, start it with `loupe --lang en`.

## Your files and data

Loupe only reads your photos; this version writes no sidecars, settings or log files.

## Update and remove

There is no built-in updater: get a newer artifact, or pull and build again. To remove Loupe, delete
the exe (or the source folder).

## Questions and problems

**There is nothing to download on the Releases page.** Correct, see "Get it".

**The artifact link is gone.** Artifacts expire after 7 days. Use a newer run or build from source.

**"No photos in this folder".** Only ARW, RAF and JPEG files directly inside the folder are listed.
Subfolders are not searched.

**"Can't read this photo".** The file may be damaged, or a RAW variant Loupe cannot read. Check that
it opens in another program.

**The photo looks soft at 100%.** On Fuji X-Trans RAW this is expected. Shoot RAW+JPG and Loupe uses
the JPG at 100%.

**I cannot rate or reject photos.** Not implemented yet.
