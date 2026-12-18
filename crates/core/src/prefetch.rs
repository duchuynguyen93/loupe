use crate::nav::Direction;

/// How many shots ahead (in the browsing direction) are kept warm.
const AHEAD: usize = 3;
/// How many shots behind are kept warm.
const BEHIND: usize = 1;

/// Indices to keep decoded, in priority order: the current shot, up to 3 ahead in `dir`, then 1
/// behind. Clipped to `0..len`, no duplicates. The returned set IS the keep-set: anything outside
/// it should be evicted. Empty when `len` is 0; an out-of-range `idx` is clamped.
#[must_use]
pub fn prefetch_plan(idx: usize, dir: Direction, len: usize) -> Vec<usize> {
    if len == 0 {
        return Vec::new();
    }
    let idx = idx.min(len - 1);
    let mut plan = vec![idx];
    let step = |k: usize, forward: bool| {
        if forward {
            idx.checked_add(k).filter(|&i| i < len)
        } else {
            idx.checked_sub(k)
        }
    };
    let fwd = dir == Direction::Forward;
    plan.extend((1..=AHEAD).map_while(|k| step(k, fwd)));
    plan.extend((1..=BEHIND).map_while(|k| step(k, !fwd)));
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Backward, Forward};

    #[test]
    fn middle_forward() {
        assert_eq!(prefetch_plan(5, Forward, 20), [5, 6, 7, 8, 4]);
    }

    #[test]
    fn middle_backward() {
        assert_eq!(prefetch_plan(5, Backward, 20), [5, 4, 3, 2, 6]);
    }

    #[test]
    fn clipped_at_ends() {
        assert_eq!(prefetch_plan(0, Forward, 20), [0, 1, 2, 3]);
        assert_eq!(prefetch_plan(0, Backward, 20), [0, 1]);
        assert_eq!(prefetch_plan(19, Forward, 20), [19, 18]);
        assert_eq!(prefetch_plan(19, Backward, 20), [19, 18, 17, 16]);
        assert_eq!(prefetch_plan(18, Forward, 20), [18, 19, 17]);
    }

    #[test]
    fn small_lists() {
        assert!(prefetch_plan(0, Forward, 0).is_empty());
        assert_eq!(prefetch_plan(0, Forward, 1), [0]);
        assert_eq!(prefetch_plan(1, Forward, 2), [1, 0]);
        assert_eq!(prefetch_plan(0, Forward, 3), [0, 1, 2]);
        assert_eq!(prefetch_plan(1, Backward, 4), [1, 0, 2]);
        assert_eq!(prefetch_plan(2, Forward, 5), [2, 3, 4, 1]);
    }

    #[test]
    fn unique_and_in_range_for_all_small_cases() {
        for len in 0..=8 {
            for idx in 0..len {
                for dir in [Forward, Backward] {
                    let plan = prefetch_plan(idx, dir, len);
                    assert_eq!(plan[0], idx);
                    assert!(plan.len() <= 5);
                    let mut sorted = plan.clone();
                    sorted.sort_unstable();
                    sorted.dedup();
                    assert_eq!(sorted.len(), plan.len(), "{idx} {dir:?} {len}");
                    assert!(plan.iter().all(|&i| i < len));
                }
            }
        }
    }

    #[test]
    fn out_of_range_idx_is_clamped() {
        assert_eq!(prefetch_plan(99, Forward, 3), [2, 1]);
    }
}
