// Copied from duchuynguyen93/timbre @7f21409 (MIT), adapted for Loupe.
//! Small shared pieces: icons.

use gpui_kit::prelude::*;
use gpui_kit::*;

pub type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// SVG icon by name (`icons/<name>.svg` in the app's asset bundle; Loupe uses gpui-kit's Lucide set).
pub fn icon(name: &str, size: Pixels, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(size)
        .flex_none()
        .text_color(color)
}
