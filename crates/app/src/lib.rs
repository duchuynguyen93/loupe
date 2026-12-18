//! Loupe application crate: the window, the viewer and its caches. `main.rs` only calls [`run`].

#![recursion_limit = "512"]

mod filmstrip;
mod info_panel;
mod jobs;
mod mem;
mod scan;
mod stage;
mod texts;
mod viewer;

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;
use loupe_ui::theme;

use crate::texts::{APP_NAME, Lang};
use crate::viewer::{Flags, Viewer};

const DEFAULT_SIZE: (f32, f32) = (1400.0, 900.0);
const MIN_SIZE: (f32, f32) = (800.0, 500.0);
/// `--auto-cycle` polls this often for the current screen image.
const CYCLE_POLL: Duration = Duration::from_millis(30);
/// ... and gives up waiting for one after this many polls.
const CYCLE_MAX_WAIT: u32 = 30;
/// Embedded font (Inter, OFL; see `assets/fonts/OFL-Inter.txt`).
const INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");

/// Command line: an optional file or folder plus the hidden developer flags
/// (see README "Debug flags").
#[derive(Default)]
struct Args {
    target: Option<PathBuf>,
    auto_cycle: Option<u32>,
    lang: Option<Lang>,
    flags: Flags,
}

fn parse_args(args: impl Iterator<Item = String>) -> Args {
    let mut out = Args::default();
    let mut it = args;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--auto-cycle" => out.auto_cycle = it.next().and_then(|n| n.parse().ok()),
            "--debug-footprint" => out.flags.debug_footprint = true,
            "--start-zoom100" => out.flags.start_zoom100 = true,
            "--start-index" => out.flags.start_index = it.next().and_then(|n| n.parse().ok()),
            "--show-info" => out.flags.show_info = true,
            "--lang" => {
                out.lang = match it.next().as_deref() {
                    Some("en") => Some(Lang::En),
                    Some("vi") => Some(Lang::Vi),
                    _ => None,
                };
            }
            _ if !a.starts_with("--") && out.target.is_none() => {
                out.target = Some(PathBuf::from(a))
            }
            _ => {}
        }
    }
    out
}

fn load_fonts(cx: &mut App) {
    // A failure only means GPUI falls back to the system font.
    let _ = cx
        .text_system()
        .add_fonts(vec![std::borrow::Cow::Borrowed(INTER)]);
}

/// Drive `--auto-cycle`: step forward `total` times, waiting for each screen image, then quit.
fn auto_cycle(window: AnyWindowHandle, view: Entity<Viewer>, total: u32, cx: &mut App) {
    mem::debug_log(&format!(
        "auto-cycle {total}: start {}",
        mem::footprint_line()
    ));
    cx.spawn(async move |cx| {
        let (mut done, mut waited) = (0, 0);
        while done < total {
            cx.background_executor().timer(CYCLE_POLL).await;
            let stepped = cx
                .update_window(window, |_, window, cx| {
                    view.update(cx, |this, cx| {
                        let ready = this.current_settled() || waited >= CYCLE_MAX_WAIT;
                        if ready {
                            this.cycle_step(window, cx);
                        }
                        ready
                    })
                })
                .unwrap_or(true);
            if stepped {
                done += 1;
                waited = 0;
            } else {
                waited += 1;
            }
        }
        mem::debug_log(&format!("auto-cycle done: {}", mem::footprint_line()));
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// Entry point called by `main`.
pub fn run() {
    let args = parse_args(std::env::args().skip(1));
    if let Some(lang) = args.lang {
        texts::set_lang(lang);
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            load_fonts(cx);
            theme::apply(cx, theme::Scheme::Dark);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_NAME.into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
                ..Default::default()
            };
            let flags = args.flags.clone();
            let target = args.target.clone();
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| Viewer::new(flags, cx));
                view.update(cx, |this, cx| {
                    this.focus.focus(window, cx);
                    if let Some(path) = &target {
                        this.open_path(path, window, cx);
                    }
                });
                view
            });
            let Ok((window, view)) = opened else {
                mem::debug_log("cannot open the window");
                cx.quit();
                return;
            };
            cx.activate(true);
            if let Some(total) = args.auto_cycle {
                auto_cycle(window, view, total, cx);
            }
        });
}
