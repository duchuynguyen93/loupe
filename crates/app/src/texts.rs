//! Every UI string lives here, in two languages (Vietnamese default, English).
//!
//! Static strings are declared once in `strings!` with BOTH versions: a missing translation does
//! not match the macro and fails the build. The current language is a global: `render` calls
//! `texts::t().name`, switching language redraws at once.

use std::sync::atomic::{AtomicU8, Ordering};

pub const APP_NAME: &str = "Loupe";
/// Placeholder for a missing value.
pub const NO_DATA: &str = "—";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Vi
    }
}

pub fn set_lang(l: Lang) {
    LANG.store(u8::from(l == Lang::En), Ordering::Relaxed);
}

macro_rules! strings {
    ($($name:ident: $vi:expr, $en:expr;)*) => {
        /// Static strings of one language.
        pub struct Texts {
            $(pub $name: &'static str,)*
        }

        const VI: Texts = Texts { $($name: $vi,)* };
        const EN: Texts = Texts { $($name: $en,)* };

        #[cfg(test)]
        fn all_fields(t: &Texts) -> Vec<(&'static str, &'static str)> {
            vec![$((stringify!($name), t.$name),)*]
        }
    };
}

/// Strings of the current language.
pub fn t() -> &'static Texts {
    match lang() {
        Lang::Vi => &VI,
        Lang::En => &EN,
    }
}

strings! {
    open_folder: "Mở thư mục", "Open folder";
    empty_hint: "hoặc kéo thả ảnh vào đây", "or drop photos here";
    empty_tagline: "Xem và lọc ảnh RAW tức thì", "Instant RAW viewer and culler";
    scanning: "Đang quét thư mục…", "Scanning folder…";
    no_photos: "Không có ảnh trong thư mục này", "No photos in this folder";
    loading: "Đang nạp…", "Loading…";
    src_preview: "Preview", "Preview";
    src_jpeg: "JPG", "JPG";
    src_paired_jpeg: "JPG đi kèm", "Paired JPG";
    src_raw: "RAW", "RAW";
    src_raw_loading: "RAW đang giải mã…", "Decoding RAW…";
    src_jpeg_loading: "Đang nạp ảnh gốc…", "Loading full image…";
    src_xtrans: "RAW X-Trans: kém nét, đừng kiểm nét", "RAW X-Trans: soft, don't judge focus";
    src_full_failed: "Không nạp được ảnh gốc", "Full image failed to load";
    error_title: "Không đọc được ảnh", "Can't read this photo";
    info_title: "Thông tin", "Info";
    info_camera: "Máy", "Camera";
    info_lens: "Ống kính", "Lens";
    info_focal: "Tiêu cự", "Focal length";
    info_aperture: "Khẩu độ", "Aperture";
    info_shutter: "Tốc độ", "Shutter";
    info_iso: "ISO", "ISO";
    info_bias: "Bù sáng", "Exposure comp.";
    info_date: "Ngày giờ", "Date taken";
    info_size: "Kích thước", "Size";
    info_files: "Tệp", "Files";
    shortcuts_hint: "←/→ lướt  ·  Z phóng 100%  ·  I thông tin  ·  Tab ẩn panel  ·  F toàn màn hình",
        "←/→ browse  ·  Z 100%  ·  I info  ·  Tab hide panels  ·  F fullscreen";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_string_is_filled_in_both_languages() {
        for (vi, en) in all_fields(&VI).into_iter().zip(all_fields(&EN)) {
            assert!(!vi.1.is_empty(), "vi {} is empty", vi.0);
            assert!(!en.1.is_empty(), "en {} is empty", en.0);
        }
    }
}
