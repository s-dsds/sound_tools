//! The clockwork of the newer units. Each counts its own frames in steps of [`GRID`], and only looks
//! at its knobs at the start of a step: where the host cuts its blocks then changes no bit of the
//! sound, not even while a knob turns. (The older units glide over the block they are given.)

/// Frames between two looks at the knobs.
pub(crate) const GRID: usize = 16;

/// A unit that lives on the grid.
pub(crate) trait Steps {
    /// Frames of the current step that are done.
    fn clock(&mut self) -> &mut usize;
    /// A new step begins.
    fn steer(&mut self);
    /// Some frames within one step, `at` of which are done; both sides are equally long.
    fn piece(&mut self, at: usize, l: &mut [f32], r: &mut [f32]);

    /// Cuts what the host gives along the grid.
    fn steps(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let mut from = 0;
        while from < n {
            let at = *self.clock() % GRID;
            if at == 0 {
                self.steer();
            }
            let len = (GRID - at).min(n - from);
            self.piece(at, &mut l[from..from + len], &mut r[from..from + len]);
            *self.clock() = at + len;
            from += len;
        }
    }
}

/// Numbers on their way to where the knobs want them, a step at a time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glide<const N: usize> {
    /// At the start and at the end of the current step.
    pub was: [f64; N],
    pub now: [f64; N],
    share: f64,
    fresh: bool,
}

impl<const N: usize> Glide<N> {
    /// Goes about two thirds of the way in `seconds`.
    pub fn new(seconds: f64, sr: f64) -> Self {
        Self { was: [0.0; N], now: [0.0; N], share: 1.0 - (-(GRID as f64) / (seconds * sr)).exp(), fresh: true }
    }

    /// The next step is a jump.
    pub fn reset(&mut self) {
        self.fresh = true;
    }

    /// One step towards `to`. Whether anything moved.
    pub fn step(&mut self, to: &[f64; N]) -> bool {
        if std::mem::take(&mut self.fresh) {
            (self.was, self.now) = (*to, *to);
            return true;
        }
        self.was = self.now;
        let mut moved = false;
        for ((now, was), to) in self.now.iter_mut().zip(&self.was).zip(to) {
            *now += (to - *now) * self.share;
            if (to - *now).abs() <= 1e-5 * (1.0 + to.abs()) {
                *now = *to;
            }
            moved |= now != was;
        }
        moved
    }

    /// Number `i`, `at` frames into the step, and how much it changes per frame.
    #[inline(always)]
    pub fn line(&self, i: usize, at: usize) -> Ramp {
        Ramp::new(self.was[i], self.now[i], at)
    }
}

/// A straight line over a step. Every value is worked out from the start of the step, so cutting it in
/// two gives the same ones to the last bit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    from: f64,
    step: f64,
    first: i32,
}

impl Ramp {
    /// From one value to another over a whole step, `at` frames of which are done.
    #[inline(always)]
    pub fn new(from: f64, to: f64, at: usize) -> Self {
        Self { from, step: (to - from) * (1.0 / GRID as f64), first: at as i32 + 1 }
    }
    /// The value at frame `i` of the piece.
    #[inline(always)]
    pub fn at(self, i: usize) -> f64 {
        self.from + self.step * f64::from(self.first + i as i32)
    }
}

/// Frames at the end of a [`Past`] that repeat its start.
const SPARE: usize = GRID + 4;

/// One channel of what was. It hands out whole rows of neighbours, which the processor can work on four
/// at a time: that is what makes dozens of reflections cheap.
pub(crate) struct Past {
    buf: Vec<f32>,
    /// Where the next value goes.
    at: usize,
}

impl Past {
    /// Can be asked for rows that start up to `longest` frames back. Allocates; nothing else does.
    pub fn new(longest: usize) -> Self {
        Self { buf: vec![0.0; (longest + 2 * SPARE).next_power_of_two() + SPARE], at: 0 }
    }

    fn round(&self) -> usize {
        self.buf.len() - SPARE
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        self.at = 0;
    }

    /// At most [`GRID`] values. What has nearly died away, or is broken, becomes 0.
    #[inline(always)]
    pub fn push(&mut self, x: &[f32]) {
        let round = self.round();
        for x in x {
            let x = if x.abs() > 1e-15 && x.abs() < 1e6 { *x } else { 0.0 };
            self.buf[self.at] = x;
            if self.at < SPARE {
                self.buf[round + self.at] = x;
            }
            self.at = (self.at + 1) & (round - 1);
        }
    }

    /// `n` values in a row, the first of which was pushed `back` pushes ago (1: the newest).
    #[inline(always)]
    pub fn row(&self, back: usize, n: usize) -> &[f32] {
        let from = self.at.wrapping_sub(back) & (self.round() - 1);
        &self.buf[from..from + n]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_come_out_as_they_went_in_also_around_the_end() {
        let mut past = Past::new(60);
        let mut next = 0.0;
        for n in [1, 16, 7, 16, 3, 16, 16, 16, 16, 9, 16, 16, 16, 16, 16, 16, 16, 5].repeat(9) {
            let x: Vec<f32> = (0..n).map(|i| next + 1.0 + i as f32).collect();
            past.push(&x);
            next += n as f32;
            for back in [n, 30, 60] {
                let row: Vec<f32> = past.row(back, n).to_vec();
                let want: Vec<f32> = (0..n).map(|i| (next + 1.0 - back as f32 + i as f32).max(0.0)).collect();
                assert_eq!(row, want, "{n} from {back} back at {next}");
            }
        }
    }
}
