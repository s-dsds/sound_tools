//! The tail: sixteen long delay lines, each feeding all of them. Their lengths are prime numbers of frames and
//! wander a little, so that no tone stands still.

use crate::glide::Glide;
use crate::kind::{frames, scale, KINDS, LONGEST, SIZES};
use crate::loss::{Decay, Gains, BANDS};
use crate::past::{prime, Past};
use crate::{Rows, GRID};
use std::array::from_fn;
use std::f64::consts::TAU;

pub const LINES: usize = 16;
type Lanes = [f64; LINES];

/// How far a line wanders to each side, ms, with Movement all the way up.
pub const WANDER: f64 = 0.35;
/// Hz, the slowest and the fastest.
const PACES: [f64; 2] = [0.3, 0.9];
/// Seconds of each pole that round off another size.
const LAG: f64 = 0.05;
/// Points a wandering line is read with.
const POINTS: usize = 6;
/// What goes into each line.
const FEED: f64 = 0.25;

/// Signs for getting in and out, none of them a row of the mixing matrix, left and right with nothing in common.
const IN: [Lanes; 2] = [
    [1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0],
    [1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0],
];
const OUT: [Lanes; 2] = [
    [1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
    [1.0, -1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0],
];

pub struct Lines {
    sr: f64,
    past: Vec<Past>,
    /// Which lengths they are heading for.
    set: Option<(usize, f64)>,
    goal: Lanes,
    length: [Glide; LINES],
    /// Slow circles, and how far each turns in a grid.
    circles: [[f64; 2]; LINES],
    turns: [[f64; 2]; LINES],
    /// How far they wander, frames.
    wander: Glide,
    /// Frames from writing to reading, at the start of the grid and at its end.
    reads: [Lanes; 2],
    /// Low, middle and high of one round: at the start of the grid and per frame.
    gains: [[Lanes; 3]; 2],
    decay: Option<Decay>,
    poles: [f64; 2],
    under: [Lanes; 2],
    /// The highest value written since it was last asked for.
    peak: f64,
}

fn lengths(kind: usize, size: f64, sr: f64) -> Lanes {
    let (from, by) = (KINDS[kind].shortest, scale(size) * 1e-3 * sr);
    from_fn(|k| prime((from * (LONGEST / from).powf(k as f64 / (LINES - 1) as f64) * by) as usize) as f64)
}

/// Seconds of all lines together.
pub fn total(kind: usize, size: f64, sr: f64) -> f64 {
    lengths(kind, size, sr).iter().sum::<f64>() / sr
}

impl Lines {
    pub fn new(sr: f64) -> Self {
        Self {
            sr,
            past: (0..LINES).map(|_| Past::new(frames(LONGEST * SIZES[1] + 2.0 * WANDER, sr) + 128)).collect(),
            set: None,
            goal: [0.0; LINES],
            length: [Glide::new(LAG, sr); LINES],
            circles: from_fn(start),
            turns: from_fn(|k| {
                let hz = PACES[0] + (PACES[1] - PACES[0]) * ((k * 7) % LINES) as f64 / (LINES - 1) as f64;
                let angle = TAU * hz * GRID as f64 / sr;
                [angle.cos(), angle.sin()]
            }),
            wander: Glide::new(LAG, sr),
            reads: [[0.0; LINES]; 2],
            gains: [[[0.0; LINES]; 3]; 2],
            decay: None,
            poles: [0.0; 2],
            under: [[0.0; LINES]; 2],
            peak: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.past.iter_mut().for_each(Past::clear);
        self.under = [[0.0; LINES]; 2];
        self.circles = from_fn(start);
        self.peak = 0.0;
    }

    /// Everything as the next [`Self::tick`] says, at once.
    pub fn fresh(&mut self) {
        (self.set, self.decay) = (None, None);
    }

    fn sum(&self) -> f64 {
        self.length.iter().map(Glide::now).sum()
    }

    /// The power per frame with which the tail of one impulse on each side would begin.
    pub fn start(&self) -> f64 {
        2.0 * FEED * FEED * (LINES * LINES) as f64 / self.sum()
    }

    /// Power of the tail in each octave, for an input of power 1 on both sides.
    pub fn power(&self, decay: &Decay) -> [f64; BANDS.len()] {
        BANDS.map(|hz| {
            let of = |l: &Glide| decay.power(&decay.gains(l.now() / self.sr), hz, self.sr);
            let round = self.length.iter().map(of).sum::<f64>() / LINES as f64;
            2.0 * FEED * FEED * LINES as f64 * round / (1.0 - round)
        })
    }

    /// The next grid begins. `movement` is 0 to 1; without `turn` the lines stand still. True if what
    /// [`Self::power`] says has changed.
    pub fn tick(&mut self, kind: usize, size: f64, decay: &Decay, movement: f64, turn: bool) -> bool {
        let first = self.set.is_none();
        if self.set != Some((kind, size)) {
            self.set = Some((kind, size));
            self.goal = lengths(kind, size, self.sr);
        }
        let mut moved = first;
        let wander = movement * WANDER * 1e-3 * self.sr;
        if first {
            self.length.iter_mut().zip(self.goal).for_each(|(l, goal)| l.snap(goal));
            self.wander.snap(wander);
        } else {
            for (l, goal) in self.length.iter_mut().zip(self.goal) {
                let was = l.now();
                l.tick(goal);
                moved |= l.now() != was;
            }
            self.wander.tick(wander);
        }
        if turn {
            for (c, t) in self.circles.iter_mut().zip(&self.turns) {
                let to = [c[0] * t[0] - c[1] * t[1], c[1] * t[0] + c[0] * t[1]];
                // The length of the hand is kept at 1.
                let keep = 1.5 - 0.5 * (to[0] * to[0] + to[1] * to[1]);
                *c = to.map(|v| v * keep);
            }
        }
        let to = from_fn(|k| self.length[k].now() + self.wander.now() * (1.0 + self.circles[k][1]));
        self.reads = [if first { to } else { self.reads[1] }, to];

        let [gains, steps] = &mut self.gains;
        for (gain, step) in gains.iter_mut().flatten().zip(steps.iter_mut().flatten()) {
            *gain += *step * GRID as f64;
            *step = 0.0;
        }
        if moved || self.decay != Some(*decay) {
            moved = true;
            let at_once = self.decay.is_none();
            self.decay = Some(*decay);
            self.poles = decay.poles(self.sr);
            for k in 0..LINES {
                let Gains { low, mid, high } = decay.gains(self.length[k].now() / self.sr);
                for (i, to) in [low - mid, mid, high - mid].into_iter().enumerate() {
                    if at_once {
                        self.gains[0][i][k] = to;
                    } else {
                        self.gains[1][i][k] = (to - self.gains[0][i][k]) / GRID as f64;
                    }
                }
            }
        }
        self.under.iter_mut().flatten().filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
        moved
    }

    /// `x` goes in, `out` is overwritten with the tail.
    pub fn run(&mut self, at: usize, n: usize, x: &Rows, out: &mut Rows) {
        let mut rows = [[0.0; GRID]; LINES];
        for (k, row) in rows.iter_mut().enumerate() {
            read(&self.past[k], self.reads[0][k], (self.reads[1][k] - self.reads[0][k]) / GRID as f64, at, &mut row[..n]);
        }
        let ([low, mid, high], [dl, dm, dh]) = (&self.gains[0], &self.gains[1]);
        let [first, second] = &mut self.under;
        for i in 0..n {
            let time = (at + i + 1) as f64;
            let v: Lanes = from_fn(|k| rows[k][i]);
            let y: Lanes = from_fn(|k| {
                let a = (v[k] - first[k]) * self.poles[0];
                let bottom = first[k] + a;
                first[k] = bottom + a;
                let b = (v[k] - second[k]) * self.poles[1];
                let under = second[k] + b;
                second[k] = under + b;
                (mid[k] + dm[k] * time) * v[k] + (low[k] + dl[k] * time) * bottom + (high[k] + dh[k] * time) * (v[k] - under)
            });
            (0..LINES).for_each(|k| rows[k][i] = y[k]);
        }
        for (out, signs) in out.iter_mut().zip(&OUT) {
            out[..n].fill(0.0);
            for (row, sign) in rows.iter().zip(signs) {
                out[..n].iter_mut().zip(row).for_each(|(o, x)| *o += x * sign);
            }
        }
        hadamard(&mut rows, n);
        for (k, (past, row)) in self.past.iter_mut().zip(&mut rows).enumerate() {
            for i in 0..n {
                row[i] = row[i] * 0.25 + (IN[0][k] * x[0][i] + IN[1][k] * x[1][i]) * FEED;
                self.peak = self.peak.max(row[i].abs());
            }
            past.push(&row[..n]);
        }
    }

    pub fn loudest(&mut self) -> f64 {
        std::mem::take(&mut self.peak)
    }
}

fn start(k: usize) -> [f64; 2] {
    let angle = TAU * 0.383 * k as f64;
    [angle.cos(), angle.sin()]
}

/// Reads a line `from` frames back, `step` more in every frame after the grid's first.
#[inline]
fn read(past: &Past, from: f64, step: f64, at: usize, to: &mut [f64]) {
    let n = to.len();
    let ago = |i: usize| from + step * (at + i + 1) as f64;
    // The point just before the place that is read, counted back from the frame that reads it.
    let before = |ago: f64| ago.ceil() as usize;
    if step == 0.0 && from.fract() == 0.0 {
        to.copy_from_slice(past.row(from as usize, n));
        return;
    }
    let (first, last) = (before(ago(0)), before(ago(n - 1)));
    if first == last {
        // The whole piece lies between the same neighbours.
        let x = past.row(first + 2, n + POINTS - 1);
        let mut c = [[0.0; GRID]; POINTS];
        for i in 0..n {
            let w = weights(first as f64 - ago(i));
            (0..POINTS).for_each(|p| c[p][i] = w[p]);
        }
        for (p, c) in c.iter().enumerate() {
            to.iter_mut().zip(c).zip(&x[p..]).for_each(|((y, c), x)| *y += c * x);
        }
        return;
    }
    for (i, y) in to.iter_mut().enumerate() {
        let ago = ago(i);
        let b = before(ago);
        let w = weights(b as f64 - ago);
        *y = past.row(b + 2 - i, POINTS).iter().zip(w).map(|(x, w)| x * w).sum();
    }
}

/// Weights of six points in a row for a place `t` (0 to 1) after the third of them.
#[inline(always)]
fn weights(t: f64) -> [f64; POINTS] {
    let (a, b, c, d, e, f) = (t + 2.0, t + 1.0, t, t - 1.0, t - 2.0, t - 3.0);
    let (ab, cd, ef) = (a * b, c * d, e * f);
    [
        -b * cd * ef / 120.0,
        a * cd * ef / 24.0,
        -ab * d * ef / 12.0,
        ab * c * ef / 12.0,
        -ab * cd * f / 24.0,
        ab * cd * e / 120.0,
    ]
}

/// Mixes the lines, a row of frames at a time. Four times too loud.
#[inline(always)]
fn hadamard(rows: &mut [[f64; GRID]; LINES], n: usize) {
    let mut h = 1;
    while h < LINES {
        for i in (0..LINES).step_by(2 * h) {
            for j in i..i + h {
                let (head, tail) = rows.split_at_mut(j + h);
                for (a, b) in head[j][..n].iter_mut().zip(&mut tail[0][..n]) {
                    (*a, *b) = (*a + *b, *a - *b);
                }
            }
        }
        h *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weights_of_a_place_add_up_and_follow_a_curve() {
        for t in [0.0, 0.3, 0.5, 1.0] {
            let w = weights(t);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            // Exact for any polynomial of the fifth degree.
            let of = |x: f64| x.powi(5) - 2.0 * x.powi(3) + x;
            let got: f64 = w.iter().enumerate().map(|(i, w)| w * of(i as f64 - 2.0)).sum();
            assert!((got - of(t)).abs() < 1e-10, "{t}: {got}");
        }
    }

    #[test]
    fn a_line_is_read_where_it_says_in_pieces_of_any_size() {
        let mut past = Past::new(400);
        let wave = |t: f64| (0.2 * t).sin();
        let x: Vec<f64> = (0..400).map(|i| wave(f64::from(i))).collect();
        past.push(&x);
        for (from, step) in [(100.0, 0.0), (100.4, 0.0), (100.4, 0.01), (100.2, 0.3), (99.9, -0.2), (100.5, 0.1)] {
            let mut whole = [0.0; GRID];
            read(&past, from, step, 0, &mut whole);
            for (i, y) in whole.iter().enumerate() {
                let t = 400.0 + i as f64 - from - step * (i + 1) as f64;
                assert!((y - wave(t)).abs() < 2e-5, "{from} {step} at {i}: {y}, not {}", wave(t));
            }
        }
    }

    #[test]
    fn all_lines_together_last_more_than_a_second_except_in_the_smallest_sizes() {
        for kind in 0..4 {
            assert!(total(kind, 0.5, 48_000.0) > 1.1, "{}", total(kind, 0.5, 48_000.0));
            assert!(total(kind, 0.0, 48_000.0) > 0.85, "{}", total(kind, 0.0, 48_000.0));
        }
    }
}
