//! M0 spike: can GPUI show a 42 MP image, toggle fit/100%, pan, and browse a folder without leaking?
//!
//! `cargo run -p loupe-app --release --example big_image_spike -- <file-or-dir> [--auto-cycle N] [--start-100] [--no-drop] [--full-jpeg]`
//!
//! Keys: Z/Space fit <-> 100%, drag to pan, Left/Right browse previews of the folder.
//! A single RAW file argument also decodes the RAW fully on a background thread and swaps it in.

#![allow(clippy::print_stderr, reason = "spike logs to stderr")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::*;
use loupe_media::{
    Bgra, FileKind, Orientation, apply_orientation, decode_jpeg, decode_raw_full, kind_of,
    read_info, read_preview_bytes,
};

const PREVIEW_MAX_SIDE: u32 = 2560;
const KEEP_RADIUS: usize = 2;

/// `--no-drop`: skip `cx.drop_image` on eviction (control for the memory test).
static NO_DROP: AtomicBool = AtomicBool::new(false);
/// `--full-jpeg`: decode JPEGs at full size instead of `PREVIEW_MAX_SIDE` (stresses ~96 MB textures).
static FULL_JPEG: AtomicBool = AtomicBool::new(false);

/// EXIF orientation of the file itself (the embedded Sony preview JPEG carries none).
fn orientation_of(path: &Path) -> Orientation {
    read_info(path).map_or(Orientation::Normal, |i| {
        Orientation::from_exif(i.orientation)
    })
}

struct Args {
    target: PathBuf,
    auto_cycle: Option<u32>,
    start_100: bool,
}

fn parse_args() -> Args {
    let mut target = None;
    let mut auto_cycle = None;
    let mut start_100 = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--auto-cycle" => auto_cycle = it.next().and_then(|n| n.parse().ok()),
            "--start-100" => start_100 = true,
            "--no-drop" => NO_DROP.store(true, Ordering::Relaxed),
            "--full-jpeg" => FULL_JPEG.store(true, Ordering::Relaxed),
            _ => target = Some(PathBuf::from(a)),
        }
    }
    let Some(target) = target else {
        eprintln!("usage: big_image_spike <file-or-dir> [--auto-cycle N] [--start-100]");
        std::process::exit(2);
    };
    Args {
        target,
        auto_cycle,
        start_100,
    }
}

/// Wraps BGRA bytes for GPUI. `image::Frame` is typed RGBA but GPUI reads the bytes as BGRA.
fn to_render_image(img: Bgra) -> Option<Arc<RenderImage>> {
    let buf = image::RgbaImage::from_raw(img.width, img.height, img.data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

fn load_preview(path: &Path) -> Option<(Bgra, String)> {
    let t = Instant::now();
    let bgra = if kind_of(path) == FileKind::Jpeg {
        let bytes = std::fs::read(path).ok()?;
        let max_side = (!FULL_JPEG.load(Ordering::Relaxed)).then_some(PREVIEW_MAX_SIDE);
        decode_jpeg(&bytes, max_side).ok()?
    } else {
        let bytes = read_preview_bytes(path).ok()?;
        decode_jpeg(&bytes, None).ok()?
    };
    let bgra = apply_orientation(bgra, orientation_of(path));
    let label = format!(
        "preview {}x{} in {:.0} ms",
        bgra.width,
        bgra.height,
        t.elapsed().as_secs_f64() * 1000.0
    );
    Some((bgra, label))
}

struct Shown {
    image: Arc<RenderImage>,
    width: u32,
    height: u32,
    label: String,
}

struct Spike {
    files: Vec<PathBuf>,
    idx: usize,
    previews: HashMap<usize, Shown>,
    loading: Vec<usize>,
    full: Option<(usize, Shown)>,
    full_cancel: Option<Arc<AtomicBool>>,
    zoom100: bool,
    pan: Point<f32>,
    drag_from: Option<Point<Pixels>>,
    focus: FocusHandle,
}

impl Shown {
    fn share(&self) -> Self {
        Self {
            image: Arc::clone(&self.image),
            width: self.width,
            height: self.height,
            label: self.label.clone(),
        }
    }
}

impl Spike {
    fn new(files: Vec<PathBuf>, idx: usize, start_100: bool, cx: &mut Context<Self>) -> Self {
        Self {
            files,
            idx,
            previews: HashMap::new(),
            loading: Vec::new(),
            full: None,
            full_cancel: None,
            zoom100: start_100,
            pan: point(0.0, 0.0),
            drag_from: None,
            focus: cx.focus_handle(),
        }
    }

    fn current(&self) -> Option<Shown> {
        if let Some((i, s)) = &self.full
            && *i == self.idx
        {
            return Some(s.share());
        }
        self.previews.get(&self.idx).map(Shown::share)
    }

    /// Indices within `KEEP_RADIUS` of the current one (wrapping), current first.
    fn wanted(&self) -> Vec<usize> {
        let n = self.files.len();
        let mut v = vec![self.idx];
        for k in 1..=KEEP_RADIUS.min(n.saturating_sub(1) / 2) {
            v.push((self.idx + k) % n);
            v.push((self.idx + n - k) % n);
        }
        v
    }

    /// Starts background preview decodes for the window around `idx` and evicts everything else.
    fn refresh_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.wanted();
        let evict: Vec<usize> = self
            .previews
            .keys()
            .copied()
            .filter(|k| !wanted.contains(k))
            .collect();
        for k in evict {
            if let Some(s) = self.previews.remove(&k) {
                // Frees the texture in the GPU sprite atlas (App::drop_image -> Window::drop_image).
                if !NO_DROP.load(Ordering::Relaxed) {
                    cx.drop_image(s.image, Some(window));
                }
            }
        }
        for i in wanted {
            if self.previews.contains_key(&i) || self.loading.contains(&i) {
                continue;
            }
            self.loading.push(i);
            let path = self.files[i].clone();
            let task = cx
                .background_executor()
                .spawn(async move { load_preview(&path) });
            cx.spawn_in(window, async move |this, cx| {
                let result = task.await;
                this.update_in(cx, |this, window, cx| {
                    this.loading.retain(|l| *l != i);
                    // Drop the result if it left the window while decoding.
                    if this.wanted().contains(&i)
                        && let Some((bgra, label)) = result
                    {
                        let (width, height) = (bgra.width, bgra.height);
                        if let Some(image) = to_render_image(bgra) {
                            this.previews.insert(
                                i,
                                Shown {
                                    image,
                                    width,
                                    height,
                                    label,
                                },
                            );
                        }
                    }
                    this.refresh_window(window, cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn drop_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.full_cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        if let Some((_, s)) = self.full.take() {
            cx.drop_image(s.image, Some(window));
        }
    }

    fn request_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let i = self.idx;
        let path = self.files[i].clone();
        if kind_of(&path) == FileKind::Jpeg
            || self.full.as_ref().is_some_and(|(j, _)| *j == i)
            || self.full_cancel.is_some()
        {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.full_cancel = Some(Arc::clone(&cancel));
        let task = cx.background_executor().spawn(async move {
            let t = Instant::now();
            let r = decode_raw_full(&path, &cancel)
                .map(|img| apply_orientation(img, orientation_of(&path)));
            (r, t.elapsed().as_secs_f64() * 1000.0)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, took) = task.await;
            this.update_in(cx, |this, _window, cx| {
                this.full_cancel = None;
                match result {
                    Ok(bgra) => {
                        let (width, height) = (bgra.width, bgra.height);
                        let label = format!("RAW {width}x{height} in {took:.0} ms");
                        eprintln!("{label}");
                        if this.idx == i
                            && let Some(image) = to_render_image(bgra)
                        {
                            this.full = Some((
                                i,
                                Shown {
                                    image,
                                    width,
                                    height,
                                    label,
                                },
                            ));
                        }
                    }
                    Err(e) => eprintln!("RAW decode failed: {e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.files.len();
        self.drop_full(window, cx);
        self.idx = (self.idx.wrapping_add_signed(delta) + n) % n;
        self.pan = point(0.0, 0.0);
        self.refresh_window(window, cx);
        cx.notify();
    }

    fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom100 = !self.zoom100;
        self.pan = point(0.0, 0.0);
        if self.zoom100 {
            self.request_full(window, cx);
        }
        cx.notify();
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.current();
        let name = self
            .files
            .get(self.idx)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let caption = shown
            .as_ref()
            .map_or_else(|| "loading...".to_string(), |s| s.label.clone());
        window.set_window_title(&format!("{name} - {caption}"));

        let scale = window.scale_factor();
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));

        let mut stage = div().size_full().relative().overflow_hidden();
        if let Some(s) = shown {
            let source = ImageSource::Render(Arc::clone(&s.image));
            if self.zoom100 {
                // 1 image px = 1 physical px.
                let (w, h) = (s.width as f32 / scale, s.height as f32 / scale);
                let max_pan_x = ((w - vw) / 2.0).max(0.0);
                let max_pan_y = ((h - vh) / 2.0).max(0.0);
                self.pan.x = self.pan.x.clamp(-max_pan_x, max_pan_x);
                self.pan.y = self.pan.y.clamp(-max_pan_y, max_pan_y);
                let left = (vw - w) / 2.0 + self.pan.x;
                let top = (vh - h) / 2.0 + self.pan.y;
                stage = stage.child(
                    img(source)
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w))
                        .h(px(h)),
                );
            } else {
                // Explicit fit box: `size_full` + `ObjectFit::Contain` renders a portrait image
                // cover-style (cropped) in a landscape window in gpui-pre 0.3.11.
                let k = (vw / s.width as f32).min(vh / s.height as f32);
                let (w, h) = (s.width as f32 * k, s.height as f32 * k);
                stage = stage.child(
                    img(source)
                        .absolute()
                        .left(px((vw - w) / 2.0))
                        .top(px((vh - h) / 2.0))
                        .w(px(w))
                        .h(px(h)),
                );
            }
        }
        stage = stage.child(
            div()
                .absolute()
                .left(px(10.0))
                .bottom(px(8.0))
                .text_size(px(13.0))
                .text_color(rgb(0xcccccc))
                .child(format!(
                    "{name}  |  {caption}  |  {}  |  {}/{}",
                    if self.zoom100 { "100%" } else { "fit" },
                    self.idx + 1,
                    self.files.len()
                )),
        );

        div()
            .id("spike")
            .size_full()
            .bg(rgb(0x111111))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                match ev.keystroke.key.as_str() {
                    "z" | "space" => this.toggle_zoom(window, cx),
                    "right" => this.step(1, window, cx),
                    "left" => this.step(-1, window, cx),
                    _ => {}
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, _| {
                    this.drag_from = Some(ev.position);
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left)
                    && let Some(from) = this.drag_from
                {
                    this.pan.x += f32::from(ev.position.x - from.x);
                    this.pan.y += f32::from(ev.position.y - from.y);
                    this.drag_from = Some(ev.position);
                    if this.zoom100 {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| {
                    this.drag_from = None;
                }),
            )
            .child(stage)
    }
}

fn list_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file() && kind_of(p) != FileKind::Other)
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn rss_mb() -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024)
}

/// macOS `phys_footprint` (includes GPU/IOSurface memory that RSS can miss), in MB.
#[cfg(target_os = "macos")]
fn footprint_mb() -> Option<u64> {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: `proc_pid_rusage` writes a `rusage_info_v2` through the pointer when it returns 0;
    // the pointer cast matches the C API (`rusage_info_t` is `void *`).
    let rc = unsafe {
        libc::proc_pid_rusage(
            std::process::id().cast_signed(),
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast(),
        )
    };
    if rc != 0 {
        return None;
    }
    // SAFETY: rc == 0, so the struct is initialised.
    let info = unsafe { info.assume_init() };
    Some(info.ri_phys_footprint / 1_048_576)
}

#[cfg(not(target_os = "macos"))]
fn footprint_mb() -> Option<u64> {
    None
}

fn mem_line() -> String {
    format!(
        "RSS {} MB, footprint {} MB",
        rss_mb().unwrap_or(0),
        footprint_mb().unwrap_or(0)
    )
}

fn main() {
    let args = parse_args();
    let (files, idx, single_raw) = if args.target.is_dir() {
        (list_files(&args.target), 0, false)
    } else {
        let dir = args
            .target
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let files = list_files(&dir);
        let idx = files.iter().position(|p| *p == args.target).unwrap_or(0);
        let raw = matches!(kind_of(&args.target), FileKind::Arw | FileKind::Raf);
        (files, idx, raw)
    };
    if files.is_empty() {
        eprintln!("no images found");
        std::process::exit(1);
    }
    let auto_cycle = args.auto_cycle;
    let start_100 = args.start_100;

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1400.0), px(900.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Loupe spike".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            let view = cx.new(|cx| Spike::new(files, idx, start_100, cx));
            view.update(cx, |this, cx| {
                this.focus.focus(window, cx);
                this.refresh_window(window, cx);
                if single_raw {
                    this.request_full(window, cx);
                }
            });
            view
        });
        let Ok((window, view)) = opened else {
            eprintln!("cannot open window");
            cx.quit();
            return;
        };
        cx.activate(true);
        if let Some(total) = auto_cycle {
            eprintln!("auto-cycle {total}: start {}", mem_line());
            cx.spawn(async move |cx| {
                let mut done = 0;
                let mut waited = 0;
                while done < total {
                    cx.background_executor()
                        .timer(Duration::from_millis(30))
                        .await;
                    let ready = cx
                        .update_window(window, |_, window, cx| {
                            view.update(cx, |this, cx| {
                                let ok = this.previews.contains_key(&this.idx) || waited >= 30;
                                if ok {
                                    this.step(1, window, cx);
                                }
                                ok
                            })
                        })
                        .unwrap_or(true);
                    if ready {
                        done += 1;
                        waited = 0;
                        if done % 25 == 0 {
                            eprintln!("step {done}: {}", mem_line());
                        }
                    } else {
                        waited += 1;
                    }
                }
                eprintln!("auto-cycle done: {}", mem_line());
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
}
