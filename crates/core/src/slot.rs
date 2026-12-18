/// One running job plus at most one pending request, keyed by `K` (e.g. the shot id).
///
/// The newest request wins: a request made while a job runs replaces any older pending one. The
/// slot does not know what is still wanted; when a job ends the caller compares the finished key
/// with the shot currently shown and drops stale results itself.
#[derive(Clone, Copy, Debug)]
pub struct FullSlot<K: Copy + Eq> {
    running: Option<K>,
    pending: Option<K>,
}

impl<K: Copy + Eq> Default for FullSlot<K> {
    fn default() -> Self {
        Self {
            running: None,
            pending: None,
        }
    }
}

impl<K: Copy + Eq> FullSlot<K> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask for a job on `k`. `Some(k)`: nothing was running, the caller must start it now.
    /// `None`: it is already running or pending, or it was queued as the single pending request
    /// (replacing an older one). Asking again for the running key drops a stale pending request
    /// so the job already in flight is the newest wish.
    pub fn request(&mut self, k: K) -> Option<K> {
        match self.running {
            None => {
                self.running = Some(k);
                self.pending = None;
                Some(k)
            }
            Some(r) if r == k => {
                self.pending = None;
                None
            }
            Some(_) => {
                self.pending = Some(k);
                None
            }
        }
    }

    /// Job `k` ended (success, error or cancelled). Returns the pending key to start next, which
    /// then counts as running. A `k` that is not the running job is ignored.
    pub fn finished(&mut self, k: K) -> Option<K> {
        if self.running != Some(k) {
            return None;
        }
        self.running = self.pending.take();
        self.running
    }

    /// Forget the pending request (the running job is not touched).
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }

    #[must_use]
    pub fn running(&self) -> Option<K> {
        self.running
    }

    #[must_use]
    pub fn pending(&self) -> Option<K> {
        self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_while_idle_starts() {
        let mut s = FullSlot::new();
        assert_eq!(s.request(1), Some(1));
        assert_eq!((s.running(), s.pending()), (Some(1), None));
    }

    #[test]
    fn request_while_running_queues_newest() {
        let mut s = FullSlot::new();
        s.request(1);
        assert_eq!(s.request(2), None);
        assert_eq!(s.request(3), None);
        assert_eq!((s.running(), s.pending()), (Some(1), Some(3)));
    }

    #[test]
    fn same_key_twice_is_noop() {
        let mut s = FullSlot::new();
        s.request(1);
        assert_eq!(s.request(1), None);
        s.request(2);
        assert_eq!(s.request(2), None);
        assert_eq!((s.running(), s.pending()), (Some(1), Some(2)));
    }

    #[test]
    fn requesting_running_key_drops_stale_pending() {
        let mut s = FullSlot::new();
        s.request(1);
        s.request(2);
        assert_eq!(s.request(1), None);
        assert_eq!(s.pending(), None);
        assert_eq!(s.finished(1), None);
        assert_eq!(s.running(), None);
    }

    #[test]
    fn finished_promotes_pending() {
        let mut s = FullSlot::new();
        s.request(1);
        s.request(2);
        assert_eq!(s.finished(1), Some(2));
        assert_eq!((s.running(), s.pending()), (Some(2), None));
        assert_eq!(s.finished(2), None);
        assert_eq!(s.running(), None);
        assert_eq!(s.request(9), Some(9));
    }

    #[test]
    fn finished_with_no_pending_goes_idle() {
        let mut s = FullSlot::new();
        s.request(1);
        assert_eq!(s.finished(1), None);
        assert_eq!(s.running(), None);
    }

    #[test]
    fn finished_for_unknown_key_is_ignored() {
        let mut s = FullSlot::new();
        s.request(1);
        s.request(2);
        assert_eq!(s.finished(7), None);
        assert_eq!((s.running(), s.pending()), (Some(1), Some(2)));
    }

    #[test]
    fn cancel_pending_keeps_running() {
        let mut s = FullSlot::new();
        s.request(1);
        s.request(2);
        s.cancel_pending();
        assert_eq!((s.running(), s.pending()), (Some(1), None));
        assert_eq!(s.finished(1), None);
    }
}
