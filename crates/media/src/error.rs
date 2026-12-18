use std::io;

/// Everything that can go wrong in `loupe-media`.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// The file does not look like what its kind says, or a required tag is missing.
    #[error("format error: {0}")]
    Format(String),
    #[error("JPEG decode error: {0}")]
    Decode(String),
    #[error("EXIF error: {0}")]
    Exif(String),
    /// The build lacks what this file needs (e.g. RAW decode without the `raw-decode` feature).
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The caller set the cancel flag.
    #[error("cancelled")]
    Cancelled,
}
