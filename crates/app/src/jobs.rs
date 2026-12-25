//! Background loading for the viewer: screen images (prefetch plan), the single full-resolution
//! job and filmstrip thumbnails. Decoding happens on the background executor; results are applied
//! on the UI thread, where textures are created and evicted (`cx.drop_image`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::*;
use loupe_core::{Shot, ShotId, prefetch_plan};
use loupe_media::{Bgra, Full, MediaError, Screen, load_full, load_screen, load_thumb};

use crate::filmstrip::{THUMB_SIDE, Thumb};
use crate::mem;
use crate::viewer::{FullData, Img, SCREEN_MAX_SIDE, ScreenData, ScreenState, Viewer};

/// At most this many screen loads run at once.
const MAX_SCREEN_JOBS: usize = 2;
/// At most this many thumbnail loads run at once.
const MAX_THUMB_JOBS: usize = 2;

impl Viewer {
    /// Ids to keep decoded, current shot first (the prefetch plan).
    fn plan_ids(&self) -> Vec<ShotId> {
        prefetch_plan(self.nav.index(), self.nav.direction(), self.shots.len())
            .into_iter()
            .filter_map(|i| self.shots.get(i).map(|s| s.id))
            .collect()
    }

    /// Evict screens outside the plan, then start loads in priority order up to the job limit.
    pub fn pump_screens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.plan_ids();
        let evict: Vec<ShotId> = self
            .screens
            .keys()
            .filter(|k| !ids.contains(k))
            .copied()
            .collect();
        for k in evict {
            if let Some(ScreenState::Ready(d)) = self.screens.remove(&k) {
                cx.drop_image(d.img.image, Some(window));
            }
        }
        for id in ids {
            if self.screens.contains_key(&id) || self.screen_loading.contains(&id) {
                continue;
            }
            if self.screen_loading.len() >= MAX_SCREEN_JOBS {
                break;
            }
            if let Some(shot) = self.shots.iter().find(|s| s.id == id).cloned() {
                self.start_screen(shot, window, cx);
            }
        }
    }

    fn start_screen(&mut self, shot: Shot, window: &mut Window, cx: &mut Context<Self>) {
        self.screen_loading.insert(shot.id);
        let id = shot.id;
        let task = cx.background_executor().spawn(async move {
            load_screen(shot.raw.as_deref(), shot.jpeg.as_deref(), SCREEN_MAX_SIDE)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.screen_done(id, result, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn screen_done(
        &mut self,
        id: ShotId,
        result: Result<Screen, MediaError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.screen_loading.remove(&id);
        // A result for a shot that left the plan (or the folder) while decoding is dropped; it
        // was never uploaded, so there is nothing to release.
        if self.plan_ids().contains(&id) {
            let state = match result {
                Ok(s) => Self::screen_state(s),
                Err(e) => ScreenState::Failed(e.to_string()),
            };
            // A job from before the folder was reopened may have filled this id already.
            if let Some(ScreenState::Ready(old)) = self.screens.insert(id, state) {
                cx.drop_image(old.img.image, Some(window));
            }
        }
        if self.current_shot().is_some_and(|s| s.id == id) {
            self.apply_start_zoom(window);
            self.maybe_request_full(window, cx);
        }
        self.pump_screens(window, cx);
        self.pump_thumbs(window, cx);
        cx.notify();
    }

    fn screen_state(s: Screen) -> ScreenState {
        let (w, h) = (s.bgra.width, s.bgra.height);
        let Some(img) = Img::from_bgra(s.bgra) else {
            return ScreenState::Failed("bad image buffer".into());
        };
        ScreenState::Ready(ScreenData {
            img,
            orig: (s.orig_w.unwrap_or(w), s.orig_h.unwrap_or(h)),
            source: s.source,
            info: s.info,
        })
    }

    // ---- full resolution ----

    /// Ask for the full image of the current shot once the dwell time has passed.
    pub fn maybe_request_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dwell_elapsed || self.full.is_some() || self.full_failed {
            return;
        }
        let Some(id) = self.current_shot().map(|s| s.id) else {
            return;
        };
        if !matches!(self.screens.get(&id), Some(ScreenState::Ready(_))) {
            return;
        }
        if let Some(k) = self.full_slot.request(id)
            && !self.start_full(k, window, cx)
        {
            self.full_slot.finished(k);
        }
    }

    /// Start the full job for `id` (already marked running in the slot). False when it cannot run.
    fn start_full(&mut self, id: ShotId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(shot) = self.shots.iter().find(|s| s.id == id).cloned() else {
            return false;
        };
        let Some(ScreenState::Ready(screen)) = self.screens.get(&id) else {
            return false;
        };
        // Only a RAW-only shot needs the preview (tone match); skip the copy otherwise.
        let preview = if shot.jpeg.is_none() {
            screen.img.to_bgra()
        } else {
            Bgra {
                width: 0,
                height: 0,
                data: Vec::new(),
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.full_cancel = Some(Arc::clone(&cancel));
        let task = cx.background_executor().spawn(async move {
            load_full(shot.raw.as_deref(), shot.jpeg.as_deref(), &preview, &cancel)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.full_done(id, result, window, cx);
            })
            .ok();
        })
        .detach();
        true
    }

    fn full_done(
        &mut self,
        id: ShotId,
        result: Result<Full, MediaError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.full_cancel = None;
        let is_current = self.current_shot().is_some_and(|s| s.id == id);
        // A late result for a shot that is still current is accepted even if its cancel flag was
        // set on the way (the user came back); anything else is dropped (never uploaded).
        match result {
            Ok(full) if is_current => match Img::from_bgra(full.bgra) {
                Some(img) => {
                    let new = FullData {
                        id,
                        img,
                        source: full.source,
                    };
                    if let Some(old) = self.full.replace(new) {
                        cx.drop_image(old.img.image, Some(window));
                    }
                }
                None => self.full_failed = true,
            },
            Err(MediaError::Cancelled) | Ok(_) => {}
            Err(e) if is_current => {
                self.full_failed = true;
                mem::debug_log(&format!("full image failed: {e}"));
            }
            Err(_) => {}
        }
        // Chain: start the pending request if it is still current, else skip it.
        let mut next = self.full_slot.finished(id);
        while let Some(k) = next {
            let current = self.current_shot().is_some_and(|s| s.id == k);
            if current && self.start_full(k, window, cx) {
                break;
            }
            next = self.full_slot.finished(k);
        }
        // The current shot may still want one (cancelled job, or we came back to it).
        self.maybe_request_full(window, cx);
        cx.notify();
    }

    /// Flag the running full job as cancelled (it may still finish; its result is then judged).
    pub fn cancel_full(&mut self) {
        if let Some(c) = &self.full_cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Release the held full image and its texture.
    pub fn drop_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.full.take() {
            cx.drop_image(f.img.image, Some(window));
        }
    }

    // ---- thumbnails ----

    /// Load thumbnails for the visible filmstrip cells (nearest to the current shot first), after
    /// the screen loads are done (they have priority).
    pub fn pump_thumbs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_panels || self.shots.is_empty() {
            return;
        }
        let range = self.strip_range(window, 2);
        let ids: Vec<ShotId> = range
            .clone()
            .filter_map(|i| self.shots.get(i).map(|s| s.id))
            .collect();
        self.thumbs.touch(&ids);
        if !self.screen_loading.is_empty() {
            return;
        }
        let cur = self.nav.index();
        let mut wanted: Vec<usize> = range.collect();
        wanted.sort_by_key(|i| i.abs_diff(cur));
        for i in wanted {
            if self.thumb_loading.len() >= MAX_THUMB_JOBS {
                break;
            }
            let Some(shot) = self.shots.get(i).cloned() else {
                continue;
            };
            if self.thumbs.contains(shot.id) || self.thumb_loading.contains(&shot.id) {
                continue;
            }
            self.start_thumb(shot, window, cx);
        }
    }

    fn start_thumb(&mut self, shot: Shot, window: &mut Window, cx: &mut Context<Self>) {
        let id = shot.id;
        self.thumb_loading.insert(id);
        let task = cx.background_executor().spawn(async move {
            load_thumb(shot.raw.as_deref(), shot.jpeg.as_deref(), THUMB_SIDE)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.thumb_loading.remove(&id);
                // Results for a shot of a folder that was closed meanwhile are dropped.
                if this.shots.iter().any(|s| s.id == id) {
                    let thumb = result
                        .ok()
                        .and_then(Img::from_bgra)
                        .map_or(Thumb::Failed, Thumb::Ready);
                    for old in this.thumbs.insert(id, thumb) {
                        cx.drop_image(old, Some(window));
                    }
                }
                this.pump_thumbs(window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
