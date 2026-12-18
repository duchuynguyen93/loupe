//! Full RAW decode through rawler (LGPL-2.1): decode, demosaic (Bayer PPG / X-Trans bilinear),
//! white balance, camera colour matrix, crop and sRGB gamma, then 8-bit BGRA.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rawler::imgop::develop::{Intermediate, RawDevelop};

use crate::{Bgra, MediaError};

fn check(cancel: &AtomicBool) -> Result<(), MediaError> {
    if cancel.load(Ordering::Relaxed) {
        Err(MediaError::Cancelled)
    } else {
        Ok(())
    }
}

/// Decodes a RAW file (ARW, RAF, ...) to a fully developed 8-bit sRGB image at its cropped
/// resolution. EXIF orientation is NOT applied. `cancel` is polled between the heavy stages
/// (file decode, develop, conversion), not inside them.
///
/// # Errors
/// `Cancelled` if `cancel` was set, `Decode` if rawler fails or panics on the file.
pub fn decode_raw_full(path: &Path, cancel: &AtomicBool) -> Result<Bgra, MediaError> {
    check(cancel)?;
    // rawler's develop path still contains `todo!()`/`unimplemented!()` for exotic sensors; turn a
    // panic into an error instead of killing the decode thread.
    let result = catch_unwind(AssertUnwindSafe(|| {
        let raw = rawler::decode_file(path).map_err(|e| MediaError::Decode(e.to_string()))?;
        check(cancel)?;
        let developed = RawDevelop::default()
            .develop_intermediate(&raw)
            .map_err(|e| MediaError::Decode(e.to_string()))?;
        drop(raw);
        check(cancel)?;
        to_bgra(developed)
    }));
    result.unwrap_or_else(|_| Err(MediaError::Decode("rawler panicked on this file".into())))
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "f32 in 0..1 scaled to u8; image sides fit u32"
)]
fn to_bgra(developed: Intermediate) -> Result<Bgra, MediaError> {
    let quant = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let (w, h) = (developed.dim().w, developed.dim().h);
    let mut data = Vec::with_capacity(w * h * 4);
    match developed {
        Intermediate::ThreeColor(px) => {
            for [r, g, b] in &px.data {
                data.extend_from_slice(&[quant(*b), quant(*g), quant(*r), 255]);
            }
        }
        Intermediate::FourColor(px) => {
            for [r, g, b, _] in &px.data {
                data.extend_from_slice(&[quant(*b), quant(*g), quant(*r), 255]);
            }
        }
        Intermediate::Monochrome(px) => {
            for v in &px.data {
                let q = quant(*v);
                data.extend_from_slice(&[q, q, q, 255]);
            }
        }
    }
    Ok(Bgra {
        width: u32::try_from(w).map_err(|e| MediaError::Format(format!("image too wide: {e}")))?,
        height: u32::try_from(h).map_err(|e| MediaError::Format(format!("image too tall: {e}")))?,
        data,
    })
}
