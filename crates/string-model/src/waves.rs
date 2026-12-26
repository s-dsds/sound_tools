//! The string as two displacement waves in one ring of cells.
//!
//! Distances are counted in cells from the bridge: how far a wave travels in one sample. The wave
//! going out from the bridge and the one coming in to it never move in memory. Time does: at time
//! `t` the outgoing wave at distance `k` is cell `t - k`, the incoming one cell `t + k`. The bridge
//! turns the cell at `t` from incoming into outgoing in place. So a finger anywhere on the string
//! is two reads and two writes, however long the string is.
//!
//! The string's shape is the sum of both waves. A constant added to the one and taken from the
//! other changes nothing you can see or hear; the contacts use that to let go of the string
//! ([`Waves::shift_below`]).

use crate::pair::Pair;

/// Cells in the ring. Known when compiling, so no access needs a check.
pub(crate) const RING: usize = 16384;
/// Wraps an index.
pub(crate) const MASK: usize = RING - 1;

pub(crate) struct Waves {
    pub cells: Box<[Pair; RING]>,
    pub t: usize,
    /// Stretches (first and last cell) that a pickup watches, and what contacts within them put
    /// in during this sample: that motion does not come in over their ends.
    pub watched: [(usize, usize); WATCHED],
    pub pushed: [Pair; WATCHED],
    /// Range of all of them together.
    around: (usize, usize),
}

/// Most stretches a pickup watches.
pub(crate) const WATCHED: usize = 4;

impl Waves {
    pub fn new() -> Self {
        Self {
            cells: Box::new([Pair::ZERO; RING]),
            t: RING,
            watched: [(1, 0); WATCHED],
            pushed: [Pair::ZERO; WATCHED],
            around: (1, 0),
        }
    }

    #[inline(always)]
    pub fn out_at(&self, k: usize) -> usize {
        self.t.wrapping_sub(k) & MASK
    }
    #[inline(always)]
    pub fn in_at(&self, k: usize) -> usize {
        self.t.wrapping_add(k) & MASK
    }
    /// The wave going out from the bridge, at distance `k`.
    #[inline(always)]
    pub fn out(&self, k: usize) -> Pair {
        self.cells[self.out_at(k)]
    }
    /// The wave coming in to the bridge, at distance `k`.
    #[inline(always)]
    pub fn inc(&self, k: usize) -> Pair {
        self.cells[self.in_at(k)]
    }
    #[inline(always)]
    pub fn shape(&self, k: usize) -> Pair {
        self.out(k) + self.inc(k)
    }

    /// A contact at `k` adds what it has pushed so far to both waves, in this order, all contacts
    /// together: each `lay`s it on the wave going out, so that `shape` is where the string is;
    /// one after the other pushes further, on the same wave; and then each `pass`es all of its push
    /// on to the wave coming in. So they find the string where the others hold it, also where they
    /// share a cell. Two that do not see each other could feed each other.
    #[inline(always)]
    pub fn lay(&mut self, k: usize, add: Pair) {
        let i = self.out_at(k);
        self.cells[i] += add;
        if k > self.around.0 && k <= self.around.1 {
            for (w, p) in self.watched.iter().zip(&mut self.pushed) {
                if k > w.0 && k <= w.1 {
                    *p += add;
                }
            }
        }
    }
    #[inline(always)]
    pub fn pass(&mut self, k: usize, push: Pair) {
        let i = self.in_at(k);
        self.cells[i] += push;
        if k >= self.around.0 && k < self.around.1 {
            for (w, p) in self.watched.iter().zip(&mut self.pushed) {
                if k >= w.0 && k < w.1 {
                    *p += push;
                }
            }
        }
    }

    pub fn watch(&mut self, stretches: [(usize, usize); WATCHED]) {
        self.watched = stretches;
        let used = stretches.iter().filter(|w| w.1 >= w.0);
        self.around = used.fold((usize::MAX, 0), |a, w| (a.0.min(w.0), a.1.max(w.1)));
        self.pushed = [Pair::ZERO; WATCHED];
    }

    /// The outgoing wave between two cells.
    pub fn out_between(&self, k: f64) -> Pair {
        let i = k.floor();
        let f = k - i;
        self.out(i as usize) * (1.0 - f) + self.out(i as usize + 1) * f
    }

    /// Takes over what a contact at `k` had been adding to both waves, `push`, so the contact can
    /// go without the string noticing: waves on its bridge side are written as if it had never
    /// been there. Between samples only.
    pub fn shift_below(&mut self, k: usize, push: Pair) {
        self.shift(0, k, push);
    }

    /// The part of that between the cells `from` and `to`.
    pub fn shift(&mut self, from: usize, to: usize, push: Pair) {
        for j in from + 1..=to {
            let i = self.out_at(j);
            self.cells[i] += push;
        }
        for j in from..to {
            let i = self.in_at(j);
            self.cells[i] -= push;
        }
    }

    pub fn clear(&mut self) {
        self.cells.fill(Pair::ZERO);
        self.pushed = [Pair::ZERO; WATCHED];
        self.t = RING;
    }
}
