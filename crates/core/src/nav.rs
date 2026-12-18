/// Browsing direction, used to decide which neighbours to prefetch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Forward,
    Backward,
}

/// Position in a list of `len` shots. Does not wrap at the ends and remembers the last direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Navigator {
    len: usize,
    idx: usize,
    dir: Direction,
}

impl Navigator {
    /// `start` is clamped into the list. An empty list is allowed (index 0, every move is a no-op).
    #[must_use]
    pub fn new(len: usize, start: usize) -> Self {
        Self {
            len,
            idx: start.min(len.saturating_sub(1)),
            dir: Direction::Forward,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn index(&self) -> usize {
        self.idx
    }

    #[must_use]
    pub fn direction(&self) -> Direction {
        self.dir
    }

    #[allow(
        clippy::should_implement_trait,
        reason = "a cursor move that reports whether it moved, not an iterator"
    )]
    /// Step forward and remember the direction. Returns whether the index changed.
    pub fn next(&mut self) -> bool {
        self.dir = Direction::Forward;
        if self.idx + 1 < self.len {
            self.idx += 1;
            true
        } else {
            false
        }
    }

    /// Step backward and remember the direction. Returns whether the index changed.
    pub fn prev(&mut self) -> bool {
        self.dir = Direction::Backward;
        if self.idx > 0 {
            self.idx -= 1;
            true
        } else {
            false
        }
    }

    pub fn first(&mut self) -> bool {
        self.goto(0)
    }

    pub fn last(&mut self) -> bool {
        self.goto(self.len.saturating_sub(1))
    }

    /// Jump to `i` (ignored when out of range). The direction follows the jump.
    pub fn goto(&mut self, i: usize) -> bool {
        if i >= self.len || i == self.idx {
            return false;
        }
        self.dir = if i > self.idx {
            Direction::Forward
        } else {
            Direction::Backward
        };
        self.idx = i;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_wrap_at_ends() {
        let mut n = Navigator::new(3, 0);
        assert!(!n.prev());
        assert_eq!(n.index(), 0);
        assert!(n.next() && n.next());
        assert!(!n.next());
        assert_eq!(n.index(), 2);
        assert!(n.prev());
        assert_eq!(n.index(), 1);
    }

    #[test]
    fn direction_follows_moves() {
        let mut n = Navigator::new(10, 5);
        assert_eq!(n.direction(), Direction::Forward);
        n.prev();
        assert_eq!(n.direction(), Direction::Backward);
        n.next();
        assert_eq!(n.direction(), Direction::Forward);
        n.goto(1);
        assert_eq!(n.direction(), Direction::Backward);
        n.goto(8);
        assert_eq!(n.direction(), Direction::Forward);
        n.first();
        assert_eq!((n.index(), n.direction()), (0, Direction::Backward));
        n.last();
        assert_eq!((n.index(), n.direction()), (9, Direction::Forward));
    }

    #[test]
    fn blocked_move_still_sets_direction() {
        let mut n = Navigator::new(2, 0);
        assert!(!n.prev());
        assert_eq!(n.direction(), Direction::Backward);
    }

    #[test]
    fn goto_out_of_range_and_same() {
        let mut n = Navigator::new(4, 2);
        assert!(!n.goto(4));
        assert!(!n.goto(2));
        assert_eq!(n.index(), 2);
        assert!(n.goto(3));
    }

    #[test]
    fn start_is_clamped() {
        assert_eq!(Navigator::new(3, 99).index(), 2);
    }

    #[test]
    fn empty_is_safe() {
        let mut n = Navigator::new(0, 5);
        assert!(n.is_empty());
        assert!(!n.next() && !n.prev() && !n.first() && !n.last() && !n.goto(0));
        assert_eq!(n.index(), 0);
    }

    #[test]
    fn single_item() {
        let mut n = Navigator::new(1, 0);
        assert!(!n.next() && !n.prev() && !n.first() && !n.last());
    }
}
