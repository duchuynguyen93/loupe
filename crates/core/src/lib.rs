//! Pure model of Loupe: shots, navigation, prefetch planning, job slots, marks. No OS I/O, no GPUI.

mod nav;
mod prefetch;
mod shot;
mod slot;

pub use nav::{Direction, Navigator};
pub use prefetch::prefetch_plan;
pub use shot::{EntryKind, FileEntry, Shot, ShotId, group};
pub use slot::FullSlot;

/// Pick/reject state of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flag {
    #[default]
    None,
    Pick,
    Reject,
}
