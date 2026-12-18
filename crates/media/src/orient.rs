use crate::decode::Bgra;

/// EXIF Orientation 1..=8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Normal,
    FlipH,
    Rotate180,
    FlipV,
    Transpose,
    Rotate90Cw,
    Transverse,
    Rotate270Cw,
}

impl Orientation {
    /// Unknown values map to `Normal`.
    pub fn from_exif(v: u16) -> Self {
        match v {
            2 => Self::FlipH,
            3 => Self::Rotate180,
            4 => Self::FlipV,
            5 => Self::Transpose,
            6 => Self::Rotate90Cw,
            7 => Self::Transverse,
            8 => Self::Rotate270Cw,
            _ => Self::Normal,
        }
    }

    pub fn to_exif(self) -> u16 {
        match self {
            Self::Normal => 1,
            Self::FlipH => 2,
            Self::Rotate180 => 3,
            Self::FlipV => 4,
            Self::Transpose => 5,
            Self::Rotate90Cw => 6,
            Self::Transverse => 7,
            Self::Rotate270Cw => 8,
        }
    }

    fn swaps_axes(self) -> bool {
        matches!(
            self,
            Self::Transpose | Self::Rotate90Cw | Self::Transverse | Self::Rotate270Cw
        )
    }
}

/// Return the image as it should be displayed for the given orientation.
pub fn apply_orientation(img: Bgra, o: Orientation) -> Bgra {
    if o == Orientation::Normal {
        return img;
    }
    let (w, h) = (img.width as usize, img.height as usize);
    let (dw, dh) = if o.swaps_axes() { (h, w) } else { (w, h) };
    let mut out = vec![0u8; img.data.len()];
    for dy in 0..dh {
        for dx in 0..dw {
            let (sx, sy) = match o {
                Orientation::Normal => (dx, dy),
                Orientation::FlipH => (w - 1 - dx, dy),
                Orientation::Rotate180 => (w - 1 - dx, h - 1 - dy),
                Orientation::FlipV => (dx, h - 1 - dy),
                Orientation::Transpose => (dy, dx),
                Orientation::Rotate90Cw => (dy, h - 1 - dx),
                Orientation::Transverse => (w - 1 - dy, h - 1 - dx),
                Orientation::Rotate270Cw => (w - 1 - dy, dx),
            };
            let s = (sy * w + sx) * 4;
            let d = (dy * dw + dx) * 4;
            out[d..d + 4].copy_from_slice(&img.data[s..s + 4]);
        }
    }
    Bgra {
        width: dw as u32,
        height: dh as u32,
        data: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3x2 image, pixel value = index 0..6 in the first byte.
    fn sample() -> Bgra {
        let mut data = Vec::new();
        for i in 0..6u8 {
            data.extend_from_slice(&[i, 0, 0, 255]);
        }
        Bgra {
            width: 3,
            height: 2,
            data,
        }
    }

    fn ids(img: &Bgra) -> Vec<u8> {
        img.data.chunks(4).map(|p| p[0]).collect()
    }

    #[test]
    fn all_orientations() {
        // Source layout:  0 1 2
        //                 3 4 5
        let cases: [(u16, (u32, u32), [u8; 6]); 8] = [
            (1, (3, 2), [0, 1, 2, 3, 4, 5]),
            (2, (3, 2), [2, 1, 0, 5, 4, 3]),
            (3, (3, 2), [5, 4, 3, 2, 1, 0]),
            (4, (3, 2), [3, 4, 5, 0, 1, 2]),
            (5, (2, 3), [0, 3, 1, 4, 2, 5]),
            (6, (2, 3), [3, 0, 4, 1, 5, 2]),
            (7, (2, 3), [5, 2, 4, 1, 3, 0]),
            (8, (2, 3), [2, 5, 1, 4, 0, 3]),
        ];
        for (code, (w, h), expect) in cases {
            let out = apply_orientation(sample(), Orientation::from_exif(code));
            assert_eq!((out.width, out.height), (w, h), "dims for {code}");
            assert_eq!(ids(&out), expect, "pixels for {code}");
        }
    }

    #[test]
    fn exif_roundtrip() {
        for v in 1..=8 {
            assert_eq!(Orientation::from_exif(v).to_exif(), v);
        }
        assert_eq!(Orientation::from_exif(99), Orientation::Normal);
    }
}
