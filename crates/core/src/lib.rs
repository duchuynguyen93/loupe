//! Pure model of Loupe: marks (rating, label, flag), XMP merge/write, filters. No OS I/O, no GPUI.
//! M2 fills this in; for now only the mark types exist.

/// Pick/reject state of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flag {
    #[default]
    None,
    Pick,
    Reject,
}
