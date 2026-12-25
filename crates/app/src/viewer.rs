//! The viewer entity: folder, navigation, caches, zoom state and input handling. Background
//! jobs live in `jobs.rs`, drawing in `stage.rs`, `info_panel.rs` and `filmstrip.rs`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use loupe_core::{FullSlot, Navigator, Shot, ShotId};
use loupe_media::{Bgra, FullSource, ScreenSource, ShotInfo};

use crate::filmstrip::ThumbCache;
use crate::mem;
use crate::scan;
use crate::stage::{self, V2};
use crate::texts::{self, t};

/// Long side of the screen-size image.
pub const SCREEN_MAX_SIDE: u32 = 2560;
/// Stay this long on a shot before its full image is requested.
const DWELL: Duration = Duration::from_millis(300);
/// Pointer travel (px) after which a press becomes a pan instead of a click.
const DRAG_THRESHOLD: f32 = 4.0;
/// Wheel zoom speed: factor per pixel of scroll.
const WHEEL_ZOOM: f32 = 0.004;
/// Largest zoom (4x the original pixels).
pub const MAX_ZOOM: f32 = 4.0;

/// A decoded image uploaded (lazily) as a GPUI texture.
#[derive(Clone)]
pub struct Img {
    pub image: Arc<RenderImage>,
    pub w: u32,
    pub h: u32,
}

impl Img {
    /// Wraps BGRA bytes. `image::Frame` is typed RGBA but GPUI reads the bytes as BGRA.
    pub fn from_bgra(b: Bgra) -> Option<Self> {
        let (w, h) = (b.width, b.height);
        let buf = image::RgbaImage::from_raw(w, h, b.data)?;
        Some(Self {
            image: Arc::new(RenderImage::new(vec![image::Frame::new(buf)])),
            w,
            h,
        })
    }

    /// Copies the pixels back out (only for the RAW tone match, which needs the preview).
    pub fn to_bgra(&self) -> Bgra {
        Bgra {
            width: self.w,
            height: self.h,
            data: self.image.as_bytes(0).unwrap_or_default().to_vec(),
        }
    }
}

/// A screen-size image with what the viewer shows about it.
pub struct ScreenData {
    pub img: Img,
    /// Original size in display orientation (falls back to the image's own size).
    pub orig: (u32, u32),
    pub source: ScreenSource,
    pub info: ShotInfo,
}

pub enum ScreenState {
    Ready(ScreenData),
    Failed(String),
}

/// The full-resolution image of the current shot.
pub struct FullData {
    pub id: ShotId,
    pub img: Img,
    pub source: FullSource,
}

/// A mouse press on the stage, to tell a click from a drag.
struct Press {
    start: V2,
    last: V2,
    dragging: bool,
}

/// Hidden CLI switches (see README "Debug flags").
#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub debug_footprint: bool,
    pub start_zoom100: bool,
    pub start_index: Option<usize>,
    pub show_info: bool,
}

pub struct Viewer {
    pub focus: FocusHandle,
    pub shots: Vec<Shot>,
    pub nav: Navigator,
    pub scanning: bool,
    /// Message on the empty state (e.g. "no photos in this folder").
    pub notice: Option<&'static str>,
    scan_epoch: u64,
    pub screens: HashMap<ShotId, ScreenState>,
    pub screen_loading: HashSet<ShotId>,
    pub full: Option<FullData>,
    pub full_slot: FullSlot<ShotId>,
    /// Cancel flag of the running full job.
    pub full_cancel: Option<Arc<AtomicBool>>,
    pub full_failed: bool,
    pub dwell: Option<Task<()>>,
    pub dwell_elapsed: bool,
    pub thumbs: ThumbCache,
    pub thumb_loading: HashSet<ShotId>,
    pub strip_scroll: f32,
    /// `None` = fit; `Some(z)` = z physical px per image px (1.0 = 100%).
    pub zoom: Option<f32>,
    /// Offset of the image centre from the stage centre, in logical px.
    pub pan: V2,
    press: Option<Press>,
    mouse: Option<V2>,
    pub show_panels: bool,
    pub show_info: bool,
    pub flags: Flags,
    pending_start_zoom: bool,
    nav_count: u64,
}

impl Viewer {
    pub fn new(flags: Flags, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            shots: Vec::new(),
            nav: Navigator::new(0, 0),
            scanning: false,
            notice: None,
            scan_epoch: 0,
            screens: HashMap::new(),
            screen_loading: HashSet::new(),
            full: None,
            full_slot: FullSlot::new(),
            full_cancel: None,
            full_failed: false,
            dwell: None,
            dwell_elapsed: false,
            thumbs: ThumbCache::default(),
            thumb_loading: HashSet::new(),
            strip_scroll: 0.0,
            zoom: None,
            pan: V2::default(),
            press: None,
            mouse: None,
            show_panels: true,
            show_info: flags.show_info,
            pending_start_zoom: flags.start_zoom100,
            nav_count: 0,
            flags,
        }
    }

    pub fn current_shot(&self) -> Option<&Shot> {
        self.shots.get(self.nav.index())
    }

    pub fn current_screen(&self) -> Option<&ScreenState> {
        self.screens.get(&self.current_shot()?.id)
    }

    /// True once the current shot has either a screen image or an error.
    pub fn current_settled(&self) -> bool {
        self.current_screen().is_some()
    }

    // ---- opening ----

    /// Open a folder, or the folder of a file and start at that file.
    pub fn open_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = scan::target_of(path) else {
            self.notice = Some(t().no_photos);
            cx.notify();
            return;
        };
        self.scan_epoch += 1;
        let epoch = self.scan_epoch;
        self.scanning = true;
        self.notice = None;
        cx.notify();
        let folder = target.folder.clone();
        let task = cx
            .background_executor()
            .spawn(async move { scan::scan_folder(&folder) });
        cx.spawn_in(window, async move |this, cx| {
            let shots = task.await;
            this.update_in(cx, |this, window, cx| {
                if this.scan_epoch == epoch {
                    this.finish_open(shots, target.file.as_deref(), window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn finish_open(
        &mut self,
        shots: Vec<Shot>,
        file: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.release_all(window, cx);
        let start = match (file, self.flags.start_index.take()) {
            (_, Some(i)) => i,
            (Some(f), None) => scan::start_index(&shots, f),
            (None, None) => 0,
        };
        self.notice = shots.is_empty().then(|| t().no_photos);
        self.nav = Navigator::new(shots.len(), start);
        self.shots = shots;
        self.scanning = false;
        self.focus.focus(window, cx);
        self.on_navigated(window, cx);
    }

    /// Drop every texture and forget the folder.
    fn release_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_full();
        self.drop_full(window, cx);
        for (_, state) in self.screens.drain() {
            if let ScreenState::Ready(d) = state {
                cx.drop_image(d.img.image, Some(window));
            }
        }
        for image in self.thumbs.drain() {
            cx.drop_image(image, Some(window));
        }
        self.screen_loading.clear();
        self.thumb_loading.clear();
        self.strip_scroll = 0.0;
    }

    /// Ctrl/Cmd+O.
    pub fn prompt_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| this.open_path(&path, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    // ---- navigation ----

    /// Everything that follows a change of the current shot (or a freshly opened folder).
    pub fn on_navigated(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_full();
        self.full_slot.cancel_pending();
        self.drop_full(window, cx);
        self.full_failed = false;
        self.dwell_elapsed = false;
        self.zoom = None;
        self.pan = V2::default();
        self.dwell = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DWELL).await;
            this.update_in(cx, |this, window, cx| {
                this.dwell_elapsed = true;
                this.maybe_request_full(window, cx);
            })
            .ok();
        }));
        self.center_strip(window);
        self.retry_failed();
        self.pump_screens(window, cx);
        self.pump_thumbs(window, cx);
        self.update_title(window);
        self.nav_count += 1;
        if self.flags.debug_footprint && self.nav_count.is_multiple_of(25) {
            mem::debug_log(&format!(
                "nav {}: {}",
                self.nav_count,
                mem::footprint_line()
            ));
        }
        cx.notify();
    }

    /// Selecting a shot whose load failed tries again: the file may have been still copying.
    fn retry_failed(&mut self) {
        let Some(id) = self.current_shot().map(|s| s.id) else {
            return;
        };
        if matches!(self.screens.get(&id), Some(ScreenState::Failed(_))) {
            self.screens.remove(&id);
        }
        self.thumbs.forget_failed(id);
    }

    fn update_title(&self, window: &mut Window) {
        let title = self.current_shot().map_or_else(
            || texts::APP_NAME.to_owned(),
            |s| {
                let name = s
                    .primary()
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("{name} — {}", texts::APP_NAME)
            },
        );
        window.set_window_title(&title);
    }

    /// Run a navigator move and refresh when it moved.
    pub fn step(
        &mut self,
        f: impl FnOnce(&mut Navigator) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if f(&mut self.nav) {
            self.on_navigated(window, cx);
        }
    }

    /// One `--auto-cycle` step: next shot, wrapping to the first at the end.
    pub fn cycle_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step(|n| n.next() || n.first(), window, cx);
    }

    // ---- zoom and pan ----

    fn stage_size(&self, window: &Window) -> V2 {
        stage::stage_size(window.viewport_size(), self.show_panels, self.show_info)
    }

    /// Original size of the current shot as drawn at 100%, in image px.
    pub fn orig_size(&self) -> Option<V2> {
        match self.current_screen()? {
            ScreenState::Ready(d) => Some(V2::new(d.orig.0 as f32, d.orig.1 as f32)),
            ScreenState::Failed(_) => None,
        }
    }

    /// Toggle fit <-> 100% centred on `at` (stage coordinates), or the stage centre.
    fn toggle_zoom(&mut self, at: Option<V2>, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(orig), scale) = (self.orig_size(), window.scale_factor()) else {
            return;
        };
        let stage = self.stage_size(window);
        let fit = stage::fit_zoom(orig, stage, scale);
        if self.zoom.is_some() {
            self.zoom = None;
            self.pan = V2::default();
        } else if fit < 1.0 {
            let at = at.unwrap_or_else(|| stage.scaled(0.5));
            self.zoom_to(1.0, at, window);
        }
        cx.notify();
    }

    /// Set zoom `z`, keeping the image point under `anchor` (stage coordinates) in place.
    fn zoom_to(&mut self, z: f32, anchor: V2, window: &Window) {
        let (Some(orig), scale) = (self.orig_size(), window.scale_factor()) else {
            return;
        };
        let stage = self.stage_size(window);
        let fit = stage::fit_zoom(orig, stage, scale);
        let z0 = self.zoom.unwrap_or(fit);
        let frac = stage::fraction_at(anchor, stage::image_rect(orig, z0, self.pan, stage, scale));
        let z = z.clamp(fit, MAX_ZOOM);
        if z <= fit + 1e-4 {
            self.zoom = None;
            self.pan = V2::default();
        } else {
            self.zoom = Some(z);
            self.pan = stage::pan_for(orig, z, frac, anchor, stage, scale);
        }
    }

    fn wheel_zoom(&mut self, dy: f32, at: V2, window: &Window, cx: &mut Context<Self>) {
        let (Some(orig), scale) = (self.orig_size(), window.scale_factor()) else {
            return;
        };
        let fit = stage::fit_zoom(orig, self.stage_size(window), scale);
        let z = self.zoom.unwrap_or(fit) * (dy * WHEEL_ZOOM).clamp(-0.5, 0.5).exp();
        self.zoom_to(z, at, window);
        cx.notify();
    }

    fn drag(&mut self, to: V2, window: &Window, cx: &mut Context<Self>) {
        let Some(press) = &mut self.press else { return };
        let delta = to - press.last;
        if !press.dragging && (to - press.start).len() > DRAG_THRESHOLD {
            press.dragging = true;
        }
        press.last = to;
        if !press.dragging || self.zoom.is_none() {
            return;
        }
        if let (Some(orig), Some(z)) = (self.orig_size(), self.zoom) {
            let pan = self.pan + delta;
            self.pan =
                stage::clamp_pan(orig, z, pan, self.stage_size(window), window.scale_factor());
            cx.notify();
        }
    }

    /// A screen image of the current shot just arrived: apply `--start-zoom100` once.
    pub fn apply_start_zoom(&mut self, window: &Window) {
        if self.pending_start_zoom && self.orig_size().is_some() {
            self.pending_start_zoom = false;
            let centre = self.stage_size(window).scaled(0.5);
            self.zoom_to(1.0, centre, window);
        }
    }

    // ---- input ----

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.secondary(cx) {
            if k.key == "o" {
                self.prompt_open(window, cx);
            }
            return;
        }
        match k.key.as_str() {
            "right" => self.step(Navigator::next, window, cx),
            "left" => self.step(Navigator::prev, window, cx),
            "home" => self.step(Navigator::first, window, cx),
            "end" => self.step(Navigator::last, window, cx),
            "z" | "space" => self.toggle_zoom(self.mouse_in_stage(window), window, cx),
            "i" => {
                self.show_info = !self.show_info;
                self.after_layout_change(window, cx);
            }
            "tab" => {
                self.show_panels = !self.show_panels;
                self.after_layout_change(window, cx);
            }
            "f" => window.toggle_fullscreen(),
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            _ => {}
        }
    }

    fn mouse_in_stage(&self, window: &Window) -> Option<V2> {
        let stage = self.stage_size(window);
        self.mouse
            .filter(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= stage.x && p.y <= stage.y)
    }

    /// Panels shown/hidden: the stage size changed, so re-clamp the pan.
    fn after_layout_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some(orig), Some(z)) = (self.orig_size(), self.zoom) {
            let stage = self.stage_size(window);
            self.pan = stage::clamp_pan(orig, z, self.pan, stage, window.scale_factor());
        }
        self.center_strip(window);
        self.pump_thumbs(window, cx);
        cx.notify();
    }

    fn on_drop_paths(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = paths.paths().first() {
            self.open_path(p, window, cx);
        }
    }

    pub fn goto(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i != self.nav.index() {
            self.step(|n| n.goto(i), window, cx);
            return;
        }
        // Clicking the current cell again only retries what failed.
        self.retry_failed();
        self.full_failed = false;
        self.pump_screens(window, cx);
        self.pump_thumbs(window, cx);
        self.maybe_request_full(window, cx);
        cx.notify();
    }

    /// Image-covered stage plus panels, wired to input.
    fn root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let stage = self.render_stage(window, cx);
        let main = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .child(stage)
            .when(self.show_panels && self.show_info, |d| {
                d.child(self.render_info(cx))
            });
        div()
            .id("loupe")
            .size_full()
            .flex()
            .flex_col()
            .bg(loupe_ui::theme::frame())
            .font_family(loupe_ui::theme::FONT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.on_key(ev, window, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.on_drop_paths(paths, window, cx);
            }))
            .child(main)
            .when(self.show_panels && !self.shots.is_empty(), |d| {
                d.child(self.render_filmstrip(window, cx))
            })
    }

    /// Mouse + wheel handlers for the stage element.
    pub fn stage_handlers(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, _| {
                let p = V2::from_point(ev.position);
                this.press = Some(Press {
                    start: p,
                    last: p,
                    dragging: false,
                });
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
            let p = V2::from_point(ev.position);
            this.mouse = Some(p);
            if ev.pressed_button == Some(MouseButton::Left) {
                this.drag(p, window, cx);
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseUpEvent, window, cx| {
                if let Some(press) = this.press.take()
                    && !press.dragging
                {
                    this.toggle_zoom(Some(V2::from_point(ev.position)), window, cx);
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _: &MouseUpEvent, _, _| this.press = None),
        )
        .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
            let dy = f32::from(ev.delta.pixel_delta(px(20.0)).y);
            this.wheel_zoom(dy, V2::from_point(ev.position), window, cx);
        }))
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.root(window, cx)
    }
}
