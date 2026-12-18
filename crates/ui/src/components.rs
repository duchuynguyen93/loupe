// Copied from duchuynguyen93/timbre @7f21409 (MIT), adapted for Loupe.
//! Shared components. Each is a `RenderOnce` with explicit inputs; none reads app state.

mod button;
mod parts;

pub use button::{Button, ButtonKind};
pub use parts::{Handler, icon};
