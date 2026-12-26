//! What gets where it is to go without a kink on the way.

use crate::pair::Pair;

/// Seconds in which a finger is laid down without a sound of its own.
pub(crate) const LAID: f64 = 0.005;

/// Followers in a row: it starts slowly, whatever it was doing, and arrives slowly.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ease {
    stages: [f64; 4],
}

impl Ease {
    pub fn at(v: f64) -> Self {
        Self { stages: [v; 4] }
    }
    pub fn now(&self) -> f64 {
        self.stages[3]
    }
    pub fn is_at(&self, v: f64) -> bool {
        self.stages.iter().all(|s| *s == v)
    }
    /// One step towards `v`: each stage goes the part `follow` of the way that is left to it.
    pub fn go(&mut self, v: f64, follow: f64) {
        let mut to = v;
        for s in &mut self.stages {
            *s += (to - *s) * follow;
            to = *s;
        }
        if self.stages.iter().all(|s| (s - v).abs() < 0.01) {
            *self = Self::at(v);
        }
    }
}

/// A finger on its way down to the board, with the string under it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Landing {
    /// How far the string was from there: at rest, and on top of that because it swings, with where that
    /// was going (per sample).
    pub off: Pair,
    pub swing: Pair,
    pub speed: Pair,
    /// 0..=1, and its step per sample; from -1 it is on its way up first, and then down.
    pub done: f64,
    pub step: f64,
}

impl Landing {
    /// Something that is `off` and goes on by `speed` a sample is to be gone in `samples`. The first of them
    /// is the next one.
    pub fn from(off: Pair, speed: Pair, samples: f64) -> Self {
        Self { off: Pair::ZERO, swing: off + speed, speed, done: 0.0, step: 1.0 / samples.max(2.0) }
    }
    /// How far it still is.
    #[inline(always)]
    pub fn now(&self) -> Pair {
        let y = self.off * (0.5 + 0.5 * (std::f64::consts::PI * self.done).cos());
        if self.swing == Pair::ZERO {
            return y;
        }
        // Goes on as it was going, and is as smooth where it begins and ends as a soft tip makes it.
        let x = self.done;
        let (x2, x3) = (x * x, x * x * x);
        let speed = self.speed * (1.0 / self.step);
        y + self.swing * (1.0 - x3 * (10.0 - 15.0 * x + 6.0 * x2)) + speed * (x - x3 * (6.0 - 8.0 * x + 3.0 * x2))
    }
    /// One sample; `None` once it is there.
    #[inline(always)]
    pub fn next(self) -> Option<Self> {
        let done = self.done + self.step;
        if done < 1.0 { Some(Self { done, ..self }) } else { None }
    }
}
