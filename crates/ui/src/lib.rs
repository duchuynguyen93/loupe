// Copied from duchuynguyen93/timbre @7f21409 (MIT), adapted for Loupe.
//! loupe-ui: design tokens and the few shared components of Loupe.
//!
//! Rule: every colour, font size, radius and spacing lives in [`theme`]; components are
//! `RenderOnce` and take explicit inputs. Missing a style? Add a variant here, do not draw it in `loupe`.

#![recursion_limit = "256"]

pub mod components;
pub mod theme;

pub use components::*;
