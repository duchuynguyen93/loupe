use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::{DecoderOptions, JpegScale};
use zune_jpeg::JpegDecoder;

use crate::error::MediaError;

/// Decoded image: BGRA8, tightly packed (`width * 4` bytes per row), alpha always 255.
#[derive(Clone, Debug)]
pub struct Bgra {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Reduced-IDCT scales, smallest first.
const SCALES: [JpegScale; 7] = [
    JpegScale::Eighth,
    JpegScale::Quarter,
    JpegScale::ThreeEighths,
    JpegScale::Half,
    JpegScale::FiveEighths,
    JpegScale::ThreeQuarters,
    JpegScale::SevenEighths,
];

fn err(e: impl std::fmt::Debug) -> MediaError {
    MediaError::Decode(format!("{e:?}"))
}

/// Decode a JPEG to BGRA. With `max_side`, uses the smallest n/8 DCT scale whose long side is
/// still `>= max_side` (no resize afterwards); a JPEG already smaller than that decodes at full size.
pub fn decode_jpeg(bytes: &[u8], max_side: Option<u32>) -> Result<Bgra, MediaError> {
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);
    let mut dec = JpegDecoder::new_with_options(ZCursor::new(bytes), opts);
    dec.decode_headers().map_err(err)?;
    let scale = max_side.and_then(|want| {
        SCALES.into_iter().find(|&s| {
            dec.scaled_dimensions(s)
                .is_some_and(|(w, h)| w.max(h) >= want as usize)
        })
    });
    if let Some(scale) = scale {
        let (w, h) = dec
            .scaled_dimensions(scale)
            .ok_or_else(|| MediaError::Decode("no scaled dimensions".into()))?;
        let size = dec
            .scaled_output_buffer_size(scale)
            .ok_or_else(|| MediaError::Decode("no scaled buffer size".into()))?;
        let mut data = vec![0u8; size];
        dec.decode_scaled_into(scale, &mut data).map_err(err)?;
        return Ok(Bgra {
            width: w as u32,
            height: h as u32,
            data,
        });
    }
    let data = dec.decode().map_err(err)?;
    let (w, h) = dec
        .output_dimensions()
        .ok_or_else(|| MediaError::Decode("no dimensions".into()))?;
    Ok(Bgra {
        width: w as u32,
        height: h as u32,
        data,
    })
}

/// Pixel size of a JPEG from its headers only.
pub fn jpeg_dimensions(bytes: &[u8]) -> Result<(u32, u32), MediaError> {
    let mut dec = JpegDecoder::new(ZCursor::new(bytes));
    dec.decode_headers().map_err(err)?;
    let info = dec
        .info()
        .ok_or_else(|| MediaError::Decode("no dimensions".into()))?;
    Ok((u32::from(info.width), u32::from(info.height)))
}
