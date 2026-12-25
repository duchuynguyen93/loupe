//! Bottom filmstrip: a horizontally scrolled row of thumbnails. Only the visible cells are
//! rendered (and loaded); the scroll offset is ours, so the visible range is a plain computation.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;
use loupe_core::ShotId;
use loupe_ui::theme;

use crate::viewer::{Img, Viewer};

/// Long side requested from `load_thumb`.
pub const THUMB_SIDE: u32 = 240;
/// Most thumbnails kept in memory; the least recently shown ones are evicted.
pub const MAX_THUMBS: usize = 300;

pub enum Thumb {
    Ready(Img),
    Failed,
}

/// Thumbnails by shot, evicted least-recently-touched first once over `MAX_THUMBS`.
#[derive(Default)]
pub struct ThumbCache {
    map: HashMap<ShotId, (Thumb, u64)>,
    tick: u64,
}

impl ThumbCache {
    pub fn contains(&self, id: ShotId) -> bool {
        self.map.contains_key(&id)
    }

    pub fn peek(&self, id: ShotId) -> Option<&Thumb> {
        self.map.get(&id).map(|(t, _)| t)
    }

    /// Mark these as just used (they are visible), so they outlive older entries.
    pub fn touch(&mut self, ids: &[ShotId]) {
        for id in ids {
            self.tick += 1;
            if let Some(e) = self.map.get_mut(id) {
                e.1 = self.tick;
            }
        }
    }

    /// Forget a failed load of `id`, so that it is tried again.
    pub fn forget_failed(&mut self, id: ShotId) {
        if matches!(self.map.get(&id), Some((Thumb::Failed, _))) {
            self.map.remove(&id);
        }
    }

    /// Add a thumbnail; returns the images to release: the one it replaces and those of the
    /// entries evicted to stay within the limit.
    pub fn insert(&mut self, id: ShotId, thumb: Thumb) -> Vec<Arc<RenderImage>> {
        self.tick += 1;
        let mut evicted = Vec::new();
        if let Some((Thumb::Ready(old), _)) = self.map.insert(id, (thumb, self.tick)) {
            evicted.push(old.image);
        }
        while self.map.len() > MAX_THUMBS {
            let Some(oldest) = self
                .map
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((Thumb::Ready(img), _)) = self.map.remove(&oldest) {
                evicted.push(img.image);
            }
        }
        evicted
    }

    /// Remove everything, returning the images to release.
    pub fn drain(&mut self) -> Vec<Arc<RenderImage>> {
        self.map
            .drain()
            .filter_map(|(_, (t, _))| match t {
                Thumb::Ready(img) => Some(img.image),
                Thumb::Failed => None,
            })
            .collect()
    }
}

fn pitch() -> f32 {
    f32::from(theme::THUMB_W) + f32::from(theme::THUMB_GAP)
}

impl Viewer {
    /// Cells overlapping the visible strip, widened by `margin` cells each side.
    pub fn strip_range(&self, window: &Window, margin: usize) -> Range<usize> {
        let width = f32::from(window.viewport_size().width);
        let pad = f32::from(theme::S8);
        let first = ((self.strip_scroll - pad) / pitch()).floor().max(0.0) as usize;
        let last = ((self.strip_scroll + width - pad) / pitch())
            .ceil()
            .max(0.0) as usize;
        let n = self.shots.len();
        first.saturating_sub(margin).min(n)..(last + margin).min(n)
    }

    fn max_strip_scroll(&self, window: &Window) -> f32 {
        let pad = f32::from(theme::S8);
        let content = pad * 2.0 + self.shots.len() as f32 * pitch() - f32::from(theme::THUMB_GAP);
        (content - f32::from(window.viewport_size().width)).max(0.0)
    }

    /// Scroll so the current shot is centred (clamped at both ends).
    pub fn center_strip(&mut self, window: &Window) {
        let pad = f32::from(theme::S8);
        let width = f32::from(window.viewport_size().width);
        let target =
            pad + self.nav.index() as f32 * pitch() + f32::from(theme::THUMB_W) / 2.0 - width / 2.0;
        self.strip_scroll = target.clamp(0.0, self.max_strip_scroll(window));
    }

    pub fn render_filmstrip(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pad = f32::from(theme::S8);
        let cell_h = f32::from(theme::FILMSTRIP_H) - pad * 2.0;
        let inner_w = f32::from(theme::THUMB_W) - f32::from(theme::THUMB_BORDER) * 2.0;
        let inner_h = cell_h - f32::from(theme::THUMB_BORDER) * 2.0;
        let current = self.nav.index();
        let mut strip = div()
            .id("filmstrip")
            .relative()
            .flex_none()
            .w_full()
            .h(theme::FILMSTRIP_H)
            .overflow_hidden()
            .bg(theme::card())
            .border_t_1()
            .border_color(theme::line())
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                let d = ev.delta.pixel_delta(px(20.0));
                let max = this.max_strip_scroll(window);
                this.strip_scroll =
                    (this.strip_scroll - f32::from(d.x) - f32::from(d.y)).clamp(0.0, max);
                this.pump_thumbs(window, cx);
                cx.notify();
            }));
        for i in self.strip_range(window, 1) {
            let Some(shot) = self.shots.get(i) else {
                continue;
            };
            let x = pad + i as f32 * pitch() - self.strip_scroll;
            let border = if i == current {
                theme::accent()
            } else {
                theme::card()
            };
            let mut cell = div()
                .id(("thumb", i))
                .absolute()
                .left(px(x))
                .top(theme::S8)
                .w(theme::THUMB_W)
                .h(px(cell_h))
                .rounded(theme::R4)
                .overflow_hidden()
                .bg(theme::surface())
                .border_2()
                .border_color(border)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.goto(i, window, cx)));
            if let Some(Thumb::Ready(t)) = self.thumbs.peek(shot.id) {
                let k = (inner_w / t.w as f32).min(inner_h / t.h as f32);
                cell = cell.child(
                    img(ImageSource::Render(Arc::clone(&t.image)))
                        .w(px(t.w as f32 * k))
                        .h(px(t.h as f32 * k)),
                );
            }
            strip = strip.child(cell);
        }
        strip
    }
}

#[cfg(test)]
mod tests {
    use super::{Img, MAX_THUMBS, Thumb, ThumbCache};
    use loupe_core::ShotId;

    fn img() -> Img {
        Img::from_bgra(loupe_media::Bgra {
            width: 1,
            height: 1,
            data: vec![0; 4],
        })
        .expect("1x1 buffer")
    }

    #[test]
    fn evicts_least_recently_touched_over_the_limit() {
        let mut c = ThumbCache::default();
        for i in 0..MAX_THUMBS as u64 {
            assert!(c.insert(ShotId(i), Thumb::Ready(img())).is_empty());
        }
        // Touch the oldest so the next-oldest is the victim.
        c.touch(&[ShotId(0)]);
        let evicted = c.insert(ShotId(9999), Thumb::Ready(img()));
        assert_eq!(evicted.len(), 1);
        assert!(c.contains(ShotId(0)));
        assert!(!c.contains(ShotId(1)));
        assert!(c.contains(ShotId(9999)));
    }

    #[test]
    fn replacing_returns_the_old_image() {
        let mut c = ThumbCache::default();
        assert!(c.insert(ShotId(1), Thumb::Ready(img())).is_empty());
        assert_eq!(c.insert(ShotId(1), Thumb::Ready(img())).len(), 1);
        assert_eq!(c.insert(ShotId(1), Thumb::Failed).len(), 1);
        assert!(c.insert(ShotId(1), Thumb::Ready(img())).is_empty());
    }

    #[test]
    fn only_failed_entries_are_forgotten() {
        let mut c = ThumbCache::default();
        c.insert(ShotId(1), Thumb::Failed);
        c.insert(ShotId(2), Thumb::Ready(img()));
        c.forget_failed(ShotId(1));
        c.forget_failed(ShotId(2));
        assert!(!c.contains(ShotId(1)));
        assert!(c.contains(ShotId(2)));
    }

    #[test]
    fn failed_entries_evict_without_an_image() {
        let mut c = ThumbCache::default();
        c.insert(ShotId(0), Thumb::Failed);
        for i in 1..=MAX_THUMBS as u64 {
            c.insert(ShotId(i), Thumb::Ready(img()));
        }
        assert!(!c.contains(ShotId(0)));
        assert_eq!(c.drain().len(), MAX_THUMBS);
    }
}
