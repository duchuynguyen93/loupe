//! The image stage: pure zoom/pan geometry (unit-tested) and the stage drawing.
//!
//! Model: `zoom = None` is fit; `Some(z)` shows `z` physical pixels per image pixel, so
//! `Some(1.0)` is 100% (one image px = one physical px, i.e. `1 / scale_factor` logical px).
//! Fit never upscales past 100%. The image is placed by its centre offset `pan` (logical px) from
//! the stage centre; the pan is clamped so the image edge never leaves the stage edge.
//! Fit is an explicit box, not `ObjectFit::Contain`, which crops portraits in gpui-pre 0.3.11.

use std::ops::{Add, Sub};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use loupe_media::{FullSource, ScreenSource};
use loupe_ui::theme::{self, Role, StyledExt};
use loupe_ui::{Button, ButtonKind, icon};

use crate::texts::{self, t};
use crate::viewer::{ScreenData, ScreenState, Viewer};

/// A 2D vector in logical pixels (or image pixels where noted).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

impl V2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn from_point(p: Point<Pixels>) -> Self {
        Self::new(f32::from(p.x), f32::from(p.y))
    }

    pub fn scaled(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }

    pub fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
}

impl Add for V2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for V2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

/// Stage size: the window minus the info panel (right) and the filmstrip (bottom) when shown.
pub fn stage_size(viewport: Size<Pixels>, panels: bool, info: bool) -> V2 {
    let w = f32::from(viewport.width)
        - if panels && info {
            f32::from(theme::INFO_W)
        } else {
            0.0
        };
    let h = f32::from(viewport.height)
        - if panels {
            f32::from(theme::FILMSTRIP_H)
        } else {
            0.0
        };
    V2::new(w.max(1.0), h.max(1.0))
}

/// Zoom at which the whole original fits the stage (never above 100%).
pub fn fit_zoom(orig: V2, stage: V2, scale: f32) -> f32 {
    if orig.x < 1.0 || orig.y < 1.0 {
        return 1.0;
    }
    (stage.x * scale / orig.x)
        .min(stage.y * scale / orig.y)
        .min(1.0)
}

/// Drawn size in logical px at zoom `z`.
fn drawn_size(orig: V2, z: f32, scale: f32) -> V2 {
    orig.scaled(z / scale)
}

/// Pan clamped so the image never leaves its own edge of the stage (and is centred when smaller).
pub fn clamp_pan(orig: V2, z: f32, pan: V2, stage: V2, scale: f32) -> V2 {
    let size = drawn_size(orig, z, scale);
    let max_x = ((size.x - stage.x) / 2.0).max(0.0);
    let max_y = ((size.y - stage.y) / 2.0).max(0.0);
    V2::new(pan.x.clamp(-max_x, max_x), pan.y.clamp(-max_y, max_y))
}

/// (left, top, width, height) of the drawn image in stage coordinates.
pub fn image_rect(orig: V2, z: f32, pan: V2, stage: V2, scale: f32) -> (f32, f32, f32, f32) {
    let size = drawn_size(orig, z, scale);
    let pan = clamp_pan(orig, z, pan, stage, scale);
    (
        (stage.x - size.x) / 2.0 + pan.x,
        (stage.y - size.y) / 2.0 + pan.y,
        size.x,
        size.y,
    )
}

/// Where `p` falls inside `rect` as a 0..1 fraction of its width and height.
pub fn fraction_at(p: V2, rect: (f32, f32, f32, f32)) -> V2 {
    let (l, t, w, h) = rect;
    V2::new(
        ((p.x - l) / w.max(1.0)).clamp(0.0, 1.0),
        ((p.y - t) / h.max(1.0)).clamp(0.0, 1.0),
    )
}

/// Pan that puts the image point `frac` under the stage point `anchor` at zoom `z`.
pub fn pan_for(orig: V2, z: f32, frac: V2, anchor: V2, stage: V2, scale: f32) -> V2 {
    let size = drawn_size(orig, z, scale);
    let pan = V2::new(
        anchor.x - frac.x * size.x - (stage.x - size.x) / 2.0,
        anchor.y - frac.y * size.y - (stage.y - size.y) / 2.0,
    );
    clamp_pan(orig, z, pan, stage, scale)
}

/// What the bottom-right pill says.
struct SourceLabel {
    text: &'static str,
    warn: bool,
    spinner: bool,
}

impl Viewer {
    fn source_label(&self, d: &ScreenData, showing_full: bool, wants_full: bool) -> SourceLabel {
        let plain = |text| SourceLabel {
            text,
            warn: false,
            spinner: false,
        };
        if showing_full && let Some(f) = &self.full {
            return match f.source {
                FullSource::PairedJpeg => plain(t().src_paired_jpeg),
                FullSource::Jpeg => plain(t().src_jpeg),
                FullSource::Raw => plain(t().src_raw),
                FullSource::RawXTrans => SourceLabel {
                    text: t().src_xtrans,
                    warn: true,
                    spinner: false,
                },
            };
        }
        if wants_full {
            if self.full_failed {
                return SourceLabel {
                    text: t().src_full_failed,
                    warn: true,
                    spinner: false,
                };
            }
            let has_jpeg = self.current_shot().is_some_and(|s| s.jpeg.is_some());
            return SourceLabel {
                text: if has_jpeg {
                    t().src_jpeg_loading
                } else {
                    t().src_raw_loading
                },
                warn: false,
                spinner: true,
            };
        }
        plain(match d.source {
            ScreenSource::EmbeddedPreview => t().src_preview,
            ScreenSource::Jpeg => t().src_jpeg,
        })
    }

    /// The stage: image, overlays and handlers (or the empty / error / loading states).
    pub fn render_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let base = div()
            .id("stage")
            .flex_1()
            .relative()
            .overflow_hidden()
            .bg(theme::image_bg());
        let el = self.stage_handlers(base, cx);
        if self.shots.is_empty() {
            return el.child(self.empty_state(cx));
        }
        let stage = stage_size(window.viewport_size(), self.show_panels, self.show_info);
        let scale = window.scale_factor();
        let name = self
            .current_shot()
            .and_then(|s| s.primary().file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let counter = format!("{} / {}", self.nav.index() + 1, self.nav.len());
        match self.current_screen() {
            None => el.child(centered_note(t().loading)),
            Some(ScreenState::Failed(msg)) => {
                let tile = error_tile(msg, &name);
                el.child(tile).child(left_pill(&name, &counter, None))
            }
            Some(ScreenState::Ready(d)) => {
                let orig = V2::new(d.orig.0 as f32, d.orig.1 as f32);
                let fit = fit_zoom(orig, stage, scale);
                let z = self.zoom.unwrap_or(fit);
                let (left, top, w, h) = image_rect(orig, z, self.pan, stage, scale);
                let wants_full = self.zoom.is_some_and(|z| z >= 0.999);
                let cur = self.current_shot().map(|s| s.id);
                let full = self
                    .full
                    .as_ref()
                    .filter(|f| wants_full && Some(f.id) == cur);
                let showing_full = full.is_some();
                let source =
                    ImageSource::Render(Arc::clone(&full.map_or(&d.img, |f| &f.img).image));
                let label = self.source_label(d, showing_full, wants_full);
                let zoom_text = self.zoom.map(|z| format!("{:.0}%", z * 100.0));
                el.child(
                    img(source)
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(w))
                        .h(px(h)),
                )
                .child(left_pill(&name, &counter, zoom_text.as_deref()))
                .child(source_pill(&label))
            }
        }
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> Div {
        let col = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::S12);
        if self.scanning {
            return col.child(
                div()
                    .text_role(Role::Body)
                    .text_color(theme::on_hud_muted())
                    .child(t().scanning),
            );
        }
        col.child(icon("folder-open", theme::ICON_XL, theme::on_hud_muted()))
            .child(
                div()
                    .text_role(Role::PageTitle)
                    .text_color(theme::on_hud())
                    .child(texts::APP_NAME),
            )
            .child(
                div()
                    .text_role(Role::Body)
                    .text_color(theme::on_hud_muted())
                    .child(t().empty_tagline),
            )
            .child(
                div().mt(theme::S8).child(
                    Button::new("open-folder", t().open_folder)
                        .kind(ButtonKind::Primary)
                        .height(theme::H32)
                        .icon("folder-open")
                        .on_click(cx.listener(|this, _, window, cx| this.prompt_open(window, cx))),
                ),
            )
            .child(
                div()
                    .text_role(Role::Caption)
                    .text_color(theme::on_hud_muted())
                    .child(t().empty_hint),
            )
            .when_some(self.notice, |d, n| {
                d.child(
                    div()
                        .text_role(Role::Caption)
                        .text_color(theme::hud_warn())
                        .child(n),
                )
            })
            .child(
                div()
                    .mt(theme::S24)
                    .text_role(Role::Caption)
                    .text_color(theme::on_hud_muted())
                    .child(t().shortcuts_hint),
            )
    }
}

fn centered_note(text: &'static str) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_role(Role::Body)
        .text_color(theme::on_hud_muted())
        .child(text)
}

fn pill() -> Div {
    div()
        .absolute()
        .bottom(theme::HUD_MARGIN)
        .h(theme::PILL_H)
        .px(theme::S12)
        .flex()
        .flex_row()
        .items_center()
        .gap(theme::S8)
        .rounded(theme::R_FULL)
        .bg(theme::hud())
        .text_size(px(12.0))
}

/// File name, `12 / 340` and the zoom percentage (when zoomed), bottom-left.
fn left_pill(name: &str, counter: &str, zoom: Option<&str>) -> Div {
    pill()
        .left(theme::HUD_MARGIN)
        .text_color(theme::on_hud())
        .child(name.to_owned())
        .child(
            div()
                .text_color(theme::on_hud_muted())
                .child(counter.to_owned()),
        )
        .when_some(zoom, |d, z| {
            d.child(div().text_color(theme::on_hud_muted()).child(z.to_owned()))
        })
}

/// Source indicator, bottom-right.
fn source_pill(label: &SourceLabel) -> Div {
    let color = if label.warn {
        theme::hud_warn()
    } else {
        theme::on_hud()
    };
    pill()
        .right(theme::HUD_MARGIN)
        .text_color(color)
        .when(label.spinner, |d| d.child(spinner(color)))
        .child(label.text)
}

fn spinner(color: Hsla) -> impl IntoElement {
    icon("loader-circle", theme::ICON_S, color).with_animation(
        "source-spinner",
        Animation::new(Duration::from_millis(900)).repeat(),
        |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
    )
}

/// Inline error tile: icon, message and the file name.
fn error_tile(msg: &str, name: &str) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(theme::TILE_W)
                .p(theme::S24)
                .flex()
                .flex_col()
                .items_center()
                .gap(theme::S8)
                .rounded(theme::R12)
                .bg(theme::hud())
                .child(icon("triangle-alert", theme::ICON_XL, theme::hud_danger()))
                .child(
                    div()
                        .text_role(Role::DialogTitle)
                        .text_color(theme::on_hud())
                        .child(t().error_title),
                )
                .child(
                    div()
                        .text_role(Role::Caption)
                        .text_color(theme::on_hud_muted())
                        .child(msg.to_owned()),
                )
                .child(
                    div()
                        .text_role(Role::Mono)
                        .text_color(theme::on_hud())
                        .child(name.to_owned()),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::{V2, clamp_pan, fit_zoom, fraction_at, image_rect, pan_for};

    const ORIG: V2 = V2::new(6000.0, 4000.0);
    const STAGE: V2 = V2::new(1400.0, 800.0);

    #[test]
    fn fit_fits_the_binding_axis_and_never_upscales() {
        // retina: 2800x1600 physical stage, 6000x4000 image -> height binds: 0.4
        assert!((fit_zoom(ORIG, STAGE, 2.0) - 0.4).abs() < 1e-6);
        assert_eq!(fit_zoom(V2::new(800.0, 600.0), STAGE, 1.0), 1.0);
    }

    #[test]
    fn portrait_fit_is_bound_by_height() {
        let z = fit_zoom(V2::new(4000.0, 6000.0), STAGE, 1.0);
        assert!((z - 800.0 / 6000.0).abs() < 1e-6);
    }

    #[test]
    fn fit_rect_is_centred_and_inside_the_stage() {
        let z = fit_zoom(ORIG, STAGE, 2.0);
        let (l, t, w, h) = image_rect(ORIG, z, V2::default(), STAGE, 2.0);
        assert!((w - 1200.0).abs() < 1e-3 && (h - 800.0).abs() < 1e-3);
        assert!((l - 100.0).abs() < 1e-3 && t.abs() < 1e-3);
    }

    #[test]
    fn pan_is_clamped_to_the_image_edge() {
        let c = clamp_pan(ORIG, 1.0, V2::new(1e6, -1e6), STAGE, 2.0);
        // drawn 3000x2000 logical; max pan = (3000-1400)/2 and (2000-800)/2
        assert_eq!((c.x, c.y), (800.0, -600.0));
        // smaller than the stage on both axes -> no pan
        let c = clamp_pan(ORIG, 0.2, V2::new(50.0, 50.0), STAGE, 2.0);
        assert_eq!((c.x, c.y), (0.0, 0.0));
    }

    #[test]
    fn zoom_keeps_the_anchored_image_point_in_place() {
        let anchor = V2::new(300.0, 200.0);
        let z0 = fit_zoom(ORIG, STAGE, 2.0);
        let frac = fraction_at(anchor, image_rect(ORIG, z0, V2::default(), STAGE, 2.0));
        let pan = pan_for(ORIG, 1.0, frac, anchor, STAGE, 2.0);
        let (l, t, w, h) = image_rect(ORIG, 1.0, pan, STAGE, 2.0);
        assert!((l + frac.x * w - anchor.x).abs() < 1e-2);
        assert!((t + frac.y * h - anchor.y).abs() < 1e-2);
    }

    #[test]
    fn click_at_the_centre_gives_no_pan() {
        let pan = pan_for(
            ORIG,
            1.0,
            V2::new(0.5, 0.5),
            V2::new(700.0, 400.0),
            STAGE,
            2.0,
        );
        assert_eq!((pan.x, pan.y), (0.0, 0.0));
    }

    #[test]
    fn click_near_an_edge_is_clamped_not_lost() {
        // image point at the far left, anchored in the stage centre: wants a huge +pan, clamped.
        let pan = pan_for(
            ORIG,
            1.0,
            V2::new(0.0, 0.5),
            V2::new(700.0, 400.0),
            STAGE,
            2.0,
        );
        assert_eq!(pan.x, 800.0);
    }
}
