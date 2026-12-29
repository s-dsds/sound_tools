//! Two hands that take turns, and strokes that wait for their moment.

use crate::keys::Act;

/// Strokes on one piece closer together than this are taken by both hands in turn, seconds.
const QUICK: f64 = 0.16;
/// How much softer the left hand is, how much it is the left one (it lands elsewhere) and how late it may be (seconds).
const SOFTER: f32 = 0.06;
const APART: f32 = 1.0;
const LATE: f32 = 0.003;

/// One stroke, ready to be played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub act: Act,
    /// 0..=1.
    pub velocity: f32,
    /// 0 for the right hand, up to 1 for the left.
    pub aside: f32,
    pub seed: u32,
}

/// Which hand had the last stroke on a piece, and when.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hand {
    last: Option<u64>,
    left: bool,
}

impl Hand {
    /// The next stroke, at frame `now`: how much of its force is left, how far aside and how many seconds late it
    /// lands. `amount` 0 is a machine with one arm; `die` is 0..1.
    pub fn next(&mut self, now: u64, rate: f64, amount: f32, die: f32) -> (f32, f32, f64) {
        let quick = self.last.is_some_and(|last| (now.saturating_sub(last) as f64) < QUICK * rate);
        self.left = quick && !self.left;
        self.last = Some(now);
        if self.left {
            (1.0 - SOFTER * amount, APART * amount, f64::from(LATE * amount * die))
        } else {
            (1.0, 0.0, 0.0)
        }
    }
}

/// Strokes most at once.
const ROOM: usize = 64;

/// Strokes that are still to come.
pub struct Waiting {
    list: [Option<(u64, u32, Stroke)>; ROOM],
    count: u32,
}

impl Default for Waiting {
    fn default() -> Self {
        Self { list: [None; ROOM], count: 0 }
    }
}

impl Waiting {
    /// Puts a stroke at a frame; false if there is no room, and it should be played now.
    pub fn put(&mut self, at: u64, stroke: Stroke) -> bool {
        let Some(free) = self.list.iter_mut().find(|s| s.is_none()) else { return false };
        *free = Some((at, self.count, stroke));
        self.count = self.count.wrapping_add(1);
        true
    }

    /// When the next one is due.
    pub fn next(&self) -> Option<u64> {
        self.list.iter().flatten().map(|s| s.0).min()
    }

    /// One that is due at `now`, in the order they were put in.
    pub fn due(&mut self, now: u64) -> Option<Stroke> {
        let first = self.list.iter_mut().filter(|s| s.is_some_and(|s| s.0 <= now)).min_by_key(|s| s.map(|s| (s.0, s.1)))?;
        first.take().map(|s| s.2)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_strokes_alternate_and_the_first_after_a_rest_is_the_right_hand() {
        let mut hand = Hand::default();
        let frames = |ms: u64| ms * 48;
        let lefts = [0, 100, 200, 300, 460, 560].map(|ms| hand.next(frames(ms), 48_000.0, 1.0, 0.5).1 > 0.0);
        assert_eq!(lefts, [false, true, false, true, false, true]);
        let mut hand = Hand::default();
        hand.next(0, 48_000.0, 0.0, 0.5);
        assert_eq!(hand.next(frames(100), 48_000.0, 0.0, 0.5), (1.0, 0.0, 0.0), "one arm");
    }

    #[test]
    fn strokes_come_in_their_order() {
        let mut waiting = Waiting::default();
        let stroke = |seed| Stroke { act: Act::Snap, velocity: 1.0, aside: 0.0, seed };
        for (at, seed) in [(20, 1), (10, 2), (10, 3)] {
            assert!(waiting.put(at, stroke(seed)));
        }
        assert_eq!(waiting.next(), Some(10));
        assert_eq!(waiting.due(9), None);
        let order: Vec<u32> = std::iter::from_fn(|| waiting.due(20)).map(|s| s.seed).collect();
        assert_eq!(order, [2, 3, 1]);
        assert!((0..64).all(|i| waiting.put(i, stroke(0))) && !waiting.put(0, stroke(0)));
    }
}
