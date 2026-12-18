//! Tone matching of a RAW development onto the camera's embedded preview, by histogram matching.
//!
//! The two images are NOT pixel-aligned (compact Sony bodies correct distortion and crop in the
//! camera JPEG), so only value distributions are compared, never pixel pairs.

use rayon::prelude::*;

use crate::Bgra;

/// How the matching curves are derived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneMode {
    /// One curve from the luminance histograms, applied identically to B, G and R (no colour cast).
    Luma,
    /// Independent curve per channel (also matches the preview's colour balance).
    PerChannel,
}

/// Sampling stride of the RAW image in x and y.
const RAW_STEP: usize = 4;
/// Fraction (in tenths) of each side ignored: vignetting and crop differences live there.
const BORDER_TENTHS: usize = 1;

type Hist = [u64; 256];

/// Histograms of B, G, R and Rec.709 luma over the inner 80% of the image, sampled every `step` px.
fn histograms(img: &Bgra, step: usize) -> [Hist; 4] {
    let mut h = [[0u64; 256]; 4];
    let (w, ht) = (img.width as usize, img.height as usize);
    let (x0, x1) = (w * BORDER_TENTHS / 10, w - w * BORDER_TENTHS / 10);
    let (y0, y1) = (ht * BORDER_TENTHS / 10, ht - ht * BORDER_TENTHS / 10);
    for y in (y0..y1).step_by(step) {
        let row = &img.data[y * w * 4..(y + 1) * w * 4];
        for x in (x0..x1).step_by(step) {
            let (b, g, r) = (row[x * 4], row[x * 4 + 1], row[x * 4 + 2]);
            h[0][usize::from(b)] += 1;
            h[1][usize::from(g)] += 1;
            h[2][usize::from(r)] += 1;
            h[3][luma(b, g, r)] += 1;
        }
    }
    h
}

/// Rec.709 luma of 8-bit values, rounded.
fn luma(b: u8, g: u8, r: u8) -> usize {
    (2126 * usize::from(r) + 7152 * usize::from(g) + 722 * usize::from(b) + 5000) / 10000
}

/// Mid-point CDF (times two, in sample counts) per level: `2 * below + count`.
fn mid2(h: &Hist) -> [u64; 256] {
    let mut out = [0u64; 256];
    let mut below = 0u64;
    for (o, &c) in out.iter_mut().zip(h) {
        *o = 2 * below + c;
        below += c;
    }
    out
}

/// Monotonic LUT sending each `src` level to the `dst` level at the same mid-point CDF.
#[allow(
    clippy::cast_possible_truncation,
    reason = "level index is at most 255"
)]
fn match_cdf(src: &Hist, dst: &Hist) -> [u8; 256] {
    let (ts, td): (u64, u64) = (src.iter().sum(), dst.iter().sum());
    let mut lut: [u8; 256] = std::array::from_fn(|i| i as u8);
    if ts == 0 || td == 0 {
        return lut;
    }
    let (ms, md) = (mid2(src), mid2(dst));
    let mut u = 0usize;
    for v in 0..256 {
        // Smallest dst level whose mid-point CDF reaches the src level's: md[u]/td >= ms[v]/ts.
        while u < 255 && u128::from(md[u]) * u128::from(ts) < u128::from(ms[v]) * u128::from(td) {
            u += 1;
        }
        lut[v] = u as u8;
    }
    // Cumulative max: levels with an empty histogram bin never make the curve go backwards.
    for i in 1..256 {
        lut[i] = lut[i].max(lut[i - 1]);
    }
    lut
}

/// Builds 3 LUTs (index 0 = B, 1 = G, 2 = R; u8 -> u8, monotonic) mapping `raw`'s distribution
/// onto `preview`'s. `raw` is sampled on a grid for speed; the outer 10% border of both images
/// is ignored.
#[must_use]
pub fn tone_luts(raw: &Bgra, preview: &Bgra, mode: ToneMode) -> [[u8; 256]; 3] {
    let hr = histograms(raw, RAW_STEP);
    // The preview is small (about 2 MP), so every pixel of it is used.
    let hp = histograms(preview, 1);
    match mode {
        ToneMode::Luma => {
            let l = match_cdf(&hr[3], &hp[3]);
            [l, l, l]
        }
        ToneMode::PerChannel => std::array::from_fn(|c| match_cdf(&hr[c], &hp[c])),
    }
}

/// Applies the LUTs from [`tone_luts`] in place (alpha untouched), in parallel.
pub fn apply_luts(img: &mut Bgra, luts: &[[u8; 256]; 3]) {
    // Chunk size is a multiple of 4 so no pixel is split.
    img.data.par_chunks_mut(4 * 16384).for_each(|chunk| {
        for px in chunk.as_chunks_mut::<4>().0 {
            px[0] = luts[0][usize::from(px[0])];
            px[1] = luts[1][usize::from(px[1])];
            px[2] = luts[2][usize::from(px[2])];
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic pseudo-noise so the histogram is smooth and spans the whole range.
    fn synthetic(w: u32, h: u32, tint: u8, f: impl Fn(u8) -> u8) -> Bgra {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        let mut s = 12345u32;
        for y in 0..h {
            for x in 0..w {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let base = ((x * 255 / w + y * 255 / h) / 2 + (s >> 28)).min(255) as u8;
                data.extend_from_slice(&[
                    f(base),
                    f(base.saturating_add(tint)),
                    f(base.saturating_sub(tint)),
                    255,
                ]);
            }
        }
        Bgra {
            width: w,
            height: h,
            data,
        }
    }

    fn monotonic(l: &[u8; 256]) -> bool {
        l.windows(2).all(|p| p[0] <= p[1])
    }

    #[test]
    fn identity_when_equal() {
        let img = synthetic(1024, 1024, 10, |v| v);
        for mode in [ToneMode::Luma, ToneMode::PerChannel] {
            let luts = tone_luts(&img, &img, mode);
            for lut in &luts {
                assert!(monotonic(lut));
            }
            // Only levels that occur in the image are meaningful.
            let hr = histograms(&img, RAW_STEP);
            for (c, lut) in luts.iter().enumerate() {
                let h = if mode == ToneMode::Luma {
                    &hr[3]
                } else {
                    &hr[c]
                };
                for v in 0..256 {
                    if h[v] > 0 {
                        assert!(
                            (i32::from(lut[v]) - v as i32).abs() <= 3,
                            "{mode:?} ch{c} level {v} -> {}",
                            lut[v]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn restores_gamma_darkened_copy() {
        // Neutral grey (tint 0): a per-channel gamma then equals a gamma on the luma.
        let preview = synthetic(1024, 1024, 0, |v| v);
        let dark = synthetic(1024, 1024, 0, |v| {
            (255.0 * (f64::from(v) / 255.0).powf(1.4)).round() as u8
        });
        let mut restored = dark.clone();
        let luts = tone_luts(&dark, &preview, ToneMode::Luma);
        assert!(monotonic(&luts[0]));
        apply_luts(&mut restored, &luts);
        // The LUT is built from the inner 80% only; judge it there (the corners hold levels the
        // histogram never saw, which is the intended trade-off of ignoring the border).
        let mut worst = 0i32;
        for y in 205..819usize {
            for x in 205..819usize {
                let o = (y * 1024 + x) * 4;
                let (a, b) = (&restored.data[o..o + 3], &preview.data[o..o + 3]);
                // Grey image: all channels equal, compare the luma anyway.
                let d = luma(a[0], a[1], a[2]) as i32 - luma(b[0], b[1], b[2]) as i32;
                worst = worst.max(d.abs());
            }
        }
        // Per-pixel noise is identical in both copies, so the luma error is the LUT error alone.
        assert!(worst <= 3, "worst luma error {worst}");
    }

    #[test]
    fn per_channel_luts_are_monotonic_and_alpha_untouched() {
        let preview = synthetic(256, 256, 10, |v| v);
        let dark = synthetic(256, 256, 10, |v| v / 2);
        let mut img = dark.clone();
        let luts = tone_luts(&dark, &preview, ToneMode::PerChannel);
        assert!(luts.iter().all(monotonic));
        apply_luts(&mut img, &luts);
        assert!(img.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
