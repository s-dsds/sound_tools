//! The tail of a space: sixteen delay lines that feed each other.
//!
//! What makes a small room of this kind sound like a pipe is that its few short loops have few tones
//! to ring at, far apart. So the lines here are long whatever the size of the room (0.4 to 1 s in all,
//! which gives as many tones per hertz), and it is the crowd in front of them ([`crate::early`]) that
//! makes it dense from the start. Their lengths wander a little, so that no tone stands still.
//!
//! Everything is worked on in rows: sixteen frames of one line, or sixteen lines of one frame.

use crate::grid::{Past, GRID};
use std::array::from_fn;
use std::f64::consts::TAU;

pub(crate) const LINES: usize = 16;
type Lanes = [f32; LINES];

/// Lengths in ms at a scale of 1, with no simple ratios between them.
const LENGTHS: [f64; LINES] = [
    21.31, 23.87, 26.21, 28.57, 31.79, 34.37, 37.61, 40.19, 43.27, 46.93, 50.33, 54.11, 57.73, 61.43, 65.89, 70.27,
];
/// Hz at which they wander, first to last line.
const WANDER: [f64; 2] = [0.31, 0.97];
/// Signs for getting in and out, bent so that none of them is a row of the mixing matrix.
const IN: [Lanes; 2] = [
    [1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0],
    [1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0],
];
const OUT: [Lanes; 2] = [
    [1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
    [1.0, -1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0],
];

/// What a tail is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Decay {
    /// Seconds to lose 60 dB, at the bottom and at the top.
    pub low: f64,
    pub high: f64,
    /// Between them, Hz.
    pub corner: f64,
}

/// Where a line is read, over one step.
#[derive(Clone, Copy, Default)]
struct Read {
    whole: usize,
    part: f32,
    step: f32,
}

/// `SPREAD` allpasses in every line make it dispersive, as steel is.
pub(crate) struct Late<const SPREAD: usize> {
    sr: f64,
    lines: Vec<Past>,
    /// Lengths in frames: those faded out, and those faded in.
    lengths: [[f64; LINES]; 2],
    reads: [[Read; LINES]; 2],
    /// Slow circles, and how far each turns in a step.
    circles: [[f64; 2]; LINES],
    turns: [f64; LINES],
    wander: f64,
    dull: Lanes,
    pole: f32,
    /// Gains of a round for what got past the loss of highs and for everything: at the start of the
    /// step, and what they gain per frame.
    gains: [[Lanes; 2]; 2],
    spread: [[Lanes; 2]; SPREAD],
    bend: [f32; SPREAD],
    /// Seconds the allpasses hold the middle notes.
    held: f64,
    /// Gain that makes up for how long it rings: at the start of the step, and per frame.
    level: [f32; 2],
    peak: f32,
}

impl<const SPREAD: usize> Late<SPREAD> {
    /// `longest`: the largest scale. `wander`: ms. `bends`: Hz above which each allpass lets go.
    pub fn new(longest: f64, wander: f64, bends: [f64; SPREAD], sr: f64) -> Self {
        let frames = |ms: f64| (ms * 1e-3 * sr) as usize + GRID;
        Self {
            sr,
            lines: LENGTHS.iter().map(|ms| Past::new(frames(ms * longest + wander) + 4)).collect(),
            lengths: [[100.0; LINES]; 2],
            reads: [[Read::default(); LINES]; 2],
            circles: from_fn(|k| [(TAU * 0.383 * k as f64).cos(), (TAU * 0.383 * k as f64).sin()]),
            turns: from_fn(|k| {
                TAU * (WANDER[0] + (WANDER[1] - WANDER[0]) * ((k * 7) % LINES) as f64 / LINES as f64) * GRID as f64 / sr
            }),
            wander: wander * 1e-3 * sr,
            dull: [0.0; LINES],
            pole: 1.0,
            gains: [[[0.0; LINES]; 2]; 2],
            spread: [[[0.0; LINES]; 2]; SPREAD],
            bend: bends.map(|hz| {
                let g = (std::f64::consts::PI * hz / sr).tan();
                ((g - 1.0) / (g + 1.0)) as f32
            }),
            held: bends.iter().map(|hz| 2.0 / (TAU * hz) / (1.0 + (700.0 / hz).powi(2))).sum(),
            level: [0.0; 2],
            peak: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Past::clear);
        self.dull = [0.0; LINES];
        self.spread = [[[0.0; LINES]; 2]; SPREAD];
    }

    /// Puts the wandering back to its start.
    pub fn rewind(&mut self) {
        self.circles = from_fn(|k| [(TAU * 0.383 * k as f64).cos(), (TAU * 0.383 * k as f64).sin()]);
    }

    /// Other lengths are to fade in now, or be there at once.
    pub fn resize(&mut self, scale: f64, fresh: bool) {
        let to = LENGTHS.map(|ms| (ms * scale * 1e-3 * self.sr).max((GRID + 2) as f64 + self.wander));
        self.lengths = [if fresh { to } else { self.lengths[1] }, to];
    }

    /// A new step. `news`: how it is to die away, if that or the lengths have changed; `arrived`: how far
    /// the newest lengths have faded in.
    pub fn steer(&mut self, news: Option<&Decay>, arrived: f64, fresh: bool) {
        let was = self.circles;
        for (circle, turn) in self.circles.iter_mut().zip(self.turns) {
            // This way of turning a vector keeps its length for ever.
            circle[0] -= turn * circle[1];
            circle[1] += turn * circle[0];
        }
        for (reads, lengths) in self.reads.iter_mut().zip(&self.lengths) {
            for (k, (read, length)) in reads.iter_mut().zip(lengths).enumerate() {
                let (from, to) = (length + self.wander * was[k][0], length + self.wander * self.circles[k][0]);
                let whole = from as usize;
                *read = Read { whole, part: (from - whole as f64) as f32, step: ((to - from) / GRID as f64) as f32 };
            }
        }
        for k in 0..LINES {
            for gain in 0..2 {
                self.gains[0][gain][k] += self.gains[1][gain][k] * GRID as f32;
            }
        }
        self.level[0] += self.level[1] * GRID as f32;
        (self.gains[1], self.level[1]) = ([[0.0; LINES]; 2], 0.0);
        let Some(d) = news else { return };
        let g = (std::f64::consts::PI * d.corner.min(0.45 * self.sr) / self.sr).tan();
        self.pole = (2.0 * g / (1.0 + g)).min(1.0) as f32;
        let mut round = 0.0;
        for k in 0..LINES {
            let length = self.lengths[0][k] + (self.lengths[1][k] - self.lengths[0][k]) * arrived;
            let seconds = length / self.sr + self.held;
            // -60 dB per decay is a factor of e to the -6.9.
            let [low, high] = [d.low, d.high].map(|t| (-6.9078 * seconds / t).exp());
            round += low * low / LINES as f64;
            for (gain, to) in [low - high, high].into_iter().enumerate() {
                if fresh {
                    self.gains[0][gain][k] = to as f32;
                }
                self.gains[1][gain][k] = (to as f32 - self.gains[0][gain][k]) * (1.0 / GRID as f32);
            }
        }
        // A tail that goes round more often is louder; this makes the sum of it one, for a sound that is the
        // same on both sides.
        let to = (0.5 * (1.0 - round)).max(1e-7).sqrt() as f32;
        let from = if fresh { to } else { self.level[0] };
        self.level = [from, (to - from) * (1.0 / GRID as f32)];
    }

    /// `x` goes in, `out` is overwritten with the tail. `share`: how far the newest lengths have faded
    /// in at each frame, or None once they have.
    #[inline(always)]
    pub fn run(&mut self, at: usize, n: usize, x: &[[f32; GRID]; 2], share: Option<&[f32; GRID]>, out: &mut [[f32; GRID]; 2]) {
        let time: [f32; GRID] = from_fn(|i| (at + 1 + i) as f32);
        let mut rows = [[0.0f32; GRID]; LINES];
        for (k, row) in rows.iter_mut().enumerate() {
            let read = |set: usize, to: &mut [f32]| {
                let r = &self.reads[set][k];
                // The older neighbour first. A step moves far less than a sample, so the two stay the same.
                let x = &self.lines[k].row(r.whole + 1, n + 1)[..n + 1];
                for i in 0..n {
                    to[i] = x[i + 1] + (x[i] - x[i + 1]) * (r.part + r.step * time[i]);
                }
            };
            read(1, &mut row[..n]);
            if let Some(share) = share {
                let mut was = [0.0f32; GRID];
                read(0, &mut was[..n]);
                for i in 0..n {
                    row[i] = was[i] + (row[i] - was[i]) * share[i];
                }
            }
        }
        let ([a, b], [da, db]) = (&self.gains[0], &self.gains[1]);
        for i in 0..n {
            let mut v: Lanes = from_fn(|k| rows[k][i]);
            for k in 0..LINES {
                self.dull[k] += (v[k] - self.dull[k]) * self.pole;
                v[k] = (a[k] + da[k] * time[i]) * self.dull[k] + (b[k] + db[k] * time[i]) * v[k];
            }
            for (bend, [x, y]) in self.bend.iter().zip(&mut self.spread) {
                for k in 0..LINES {
                    let to = (v[k] - y[k]) * bend + x[k];
                    x[k] = v[k];
                    y[k] = to;
                    v[k] = to;
                }
            }
            for k in 0..LINES {
                rows[k][i] = v[k];
            }
        }
        for (out, signs) in out.iter_mut().zip(&OUT) {
            out[..n].fill(0.0);
            for (row, sign) in rows.iter().zip(signs) {
                out[..n].iter_mut().zip(row).for_each(|(o, x)| *o += x * sign);
            }
            for (o, time) in out[..n].iter_mut().zip(&time) {
                *o *= self.level[0] + self.level[1] * time;
            }
        }
        hadamard(&mut rows, n);
        let mut peak = self.peak;
        for (k, (line, row)) in self.lines.iter_mut().zip(&mut rows).enumerate() {
            for i in 0..n {
                // Both sides reach every line; nothing here can run away, whatever comes in.
                let v = row[i] * 0.25 + (IN[0][k] * x[0][i] + IN[1][k] * x[1][i]) * 0.25;
                row[i] = v.clamp(-64.0, 64.0);
                peak = peak.max(row[i].abs());
            }
            line.push(&row[..n]);
        }
        self.peak = peak;
    }

    /// The loudest value written since this was last asked.
    pub fn loudest(&mut self) -> f64 {
        f64::from(std::mem::take(&mut self.peak))
    }

    pub fn flush(&mut self) {
        for v in self.dull.iter_mut().chain(self.spread.iter_mut().flatten().flatten()) {
            if !(v.abs() > 1e-15) {
                *v = 0.0;
            }
        }
    }
}

/// Mixes the lines, a row of frames at a time. Four times too loud.
#[inline(always)]
fn hadamard(rows: &mut [[f32; GRID]; LINES], n: usize) {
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
