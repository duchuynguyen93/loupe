//! Right-hand EXIF panel (toggled with `I`).

use gpui_kit::prelude::*;
use gpui_kit::*;
use loupe_media::ShotInfo;
use loupe_ui::theme::{self, Role, StyledExt};

use crate::texts::{NO_DATA, t};
use crate::viewer::{ScreenState, Viewer};

/// `f/2.8`, `f/4` (no trailing `.0`).
fn aperture(a: f32) -> String {
    if (a - a.round()).abs() < 0.05 {
        format!("f/{a:.0}")
    } else {
        format!("f/{a:.1}")
    }
}

/// `+0.7 EV`, `0 EV`, `-1.3 EV`.
fn bias(b: f32) -> String {
    if b.abs() < 0.05 {
        "0 EV".to_owned()
    } else {
        format!("{b:+.1} EV")
    }
}

fn focal(info: &ShotInfo) -> Option<String> {
    let mm = info.focal_mm?;
    Some(match info.focal_35mm {
        Some(eq) => format!("{mm:.0} mm ({eq} mm)"),
        None => format!("{mm:.0} mm"),
    })
}

/// `Sony ILCE-7RM2`: the model, prefixed by the make unless it already starts with it.
fn camera(info: &ShotInfo) -> Option<String> {
    match (info.make.as_deref(), info.model.as_deref()) {
        (Some(make), Some(model)) if model.to_lowercase().starts_with(&make.to_lowercase()) => {
            Some(model.to_owned())
        }
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (None, Some(m)) => Some(m.to_owned()),
        (Some(m), None) => Some(m.to_owned()),
        (None, None) => None,
    }
}

fn size_text(w: u32, h: u32) -> String {
    format!("{w} × {h} ({:.1} MP)", f64::from(w) * f64::from(h) / 1e6)
}

fn row(label: &'static str, value: Option<String>) -> Div {
    div()
        .flex()
        .flex_row()
        .gap(theme::S8)
        .child(
            div()
                .w(theme::INFO_LABEL_W)
                .flex_none()
                .text_role(Role::Caption)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(Role::Body)
                .text_size(px(13.0))
                .child(value.unwrap_or_else(|| NO_DATA.to_owned())),
        )
}

impl Viewer {
    pub fn render_info(&self, _cx: &mut Context<Self>) -> Div {
        let tx = t();
        let (info, orig) = match self.current_screen() {
            Some(ScreenState::Ready(d)) => (Some(&d.info), Some(d.orig)),
            _ => (None, None),
        };
        let files = self.current_shot().map(|s| {
            s.files()
                .filter_map(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\n")
        });
        div()
            .flex_none()
            .w(theme::INFO_W)
            .h_full()
            .p(theme::S16)
            .flex()
            .flex_col()
            .gap(theme::S12)
            .overflow_hidden()
            .bg(theme::card())
            .border_l_1()
            .border_color(theme::line())
            .child(div().text_role(Role::CardHeading).child(tx.info_title))
            .child(row(tx.info_camera, info.and_then(camera)))
            .child(row(tx.info_lens, info.and_then(|i| i.lens.clone())))
            .child(row(tx.info_focal, info.and_then(focal)))
            .child(row(
                tx.info_aperture,
                info.and_then(|i| i.aperture).map(aperture),
            ))
            .child(row(
                tx.info_shutter,
                info.and_then(|i| i.exposure.as_ref())
                    .map(|e| format!("{e} s")),
            ))
            .child(row(
                tx.info_iso,
                info.and_then(|i| i.iso).map(|v| v.to_string()),
            ))
            .child(row(
                tx.info_bias,
                info.and_then(|i| i.exposure_bias).map(bias),
            ))
            .child(row(tx.info_date, info.and_then(|i| i.taken_at.clone())))
            .child(row(tx.info_size, orig.map(|(w, h)| size_text(w, h))))
            .child(row(tx.info_files, files))
    }
}

#[cfg(test)]
mod tests {
    use super::{ShotInfo, aperture, bias, camera, size_text};

    #[test]
    fn formats() {
        assert_eq!(aperture(4.0), "f/4");
        assert_eq!(aperture(2.8), "f/2.8");
        assert_eq!(bias(0.0), "0 EV");
        assert_eq!(bias(0.7), "+0.7 EV");
        assert_eq!(bias(-1.3), "-1.3 EV");
        assert_eq!(size_text(6000, 4000), "6000 × 4000 (24.0 MP)");
    }

    #[test]
    fn camera_name_is_not_doubled() {
        let info = |make: &str, model: &str| ShotInfo {
            make: Some(make.into()),
            model: Some(model.into()),
            ..ShotInfo::default()
        };
        assert_eq!(
            camera(&info("SONY", "ILCE-7RM2")).as_deref(),
            Some("SONY ILCE-7RM2")
        );
        assert_eq!(
            camera(&info("FUJIFILM", "FUJIFILM X100F")).as_deref(),
            Some("FUJIFILM X100F")
        );
    }
}
