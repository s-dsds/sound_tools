//! What stands before the tail: the cloud of single reflections, and the all-passes on the way into the lines.
//! There are two of these; another kind or size is set up in the one that rests, and faded in.

use crate::kind::{frames, Kind, Tap, KINDS, LONGEST_DIFFUSER, LONGEST_SPREAD, MOST_TAPS, SIZES, SMEAR, STRETCHES};
use crate::loss::{Decay, Shelves, BANDS};
use crate::past::{prime, Allpass, Past};
use crate::{gain, Rows, GRID};

#[derive(Clone, Copy)]
struct Hit {
    tap: Tap,
    /// Frames after the direct sound.
    ago: usize,
    /// Level at the start of the grid, and what it gains per frame.
    level: f64,
    step: f64,
}

pub struct Front {
    sr: f64,
    kind: usize,
    size: f64,
    hits: [Vec<Hit>; 2],
    shelves: [[Shelves; 2]; STRETCHES],
    poles: [f64; 2],
    /// Lows and highs that one stretch of time leaves, against the middle.
    tone: [f64; 2],
    smear: [[Allpass; 4]; 2],
    diffuse: [[Allpass; 4]; 2],
    /// Some level is on its way.
    moving: bool,
}

/// Room for the past that the cloud looks at: hundreds of places in it, so it is kept small.
pub fn past(sr: f64) -> [Past<f32>; 2] {
    std::array::from_fn(|_| Past::new(frames(LONGEST_SPREAD * SIZES[1], sr) + 2 * GRID))
}

impl Front {
    pub fn new(sr: f64) -> Self {
        let row = |ms: f64, g: f64| std::array::from_fn(|_| std::array::from_fn(|_| Allpass::new(prime(frames(ms, sr)), g)));
        let mut front = Self {
            sr,
            kind: 0,
            size: 0.5,
            hits: std::array::from_fn(|_| Vec::with_capacity(MOST_TAPS)),
            shelves: Default::default(),
            poles: [0.0; 2],
            tone: [1.0; 2],
            smear: row(SMEAR[0][3], 0.6),
            diffuse: row(LONGEST_DIFFUSER, 0.62),
            moving: false,
        };
        front.tune(0, 0.5);
        front
    }

    pub fn kind(&self) -> &'static Kind {
        &KINDS[self.kind]
    }

    pub fn is(&self, kind: usize, size: f64) -> bool {
        self.kind == kind && self.size == size
    }

    /// Another space, from silence. Its levels come with [`Self::shape`].
    pub fn tune(&mut self, kind: usize, size: f64) {
        (self.kind, self.size) = (kind, size);
        let k = &KINDS[kind];
        let length = |ms: f64| prime((ms * 1e-3 * self.sr).round() as usize);
        for side in 0..2 {
            let sr = self.sr;
            self.hits[side].clear();
            self.hits[side].extend(
                // The first is far enough away at any rate to be read a grid at a time.
                k.taps(side, size).map(|tap| Hit { tap, ago: (tap.at * sr).round() as usize, level: 0.0, step: 0.0 }),
            );
            self.smear[side].iter_mut().zip(SMEAR[side]).for_each(|(a, ms)| a.tune(length(ms)));
            self.diffuse[side].iter_mut().zip(k.diffuse[side]).for_each(|(a, ms)| a.tune(length(ms)));
        }
        self.shelves = Default::default();
    }

    pub fn clear(&mut self) {
        self.smear.iter_mut().chain(&mut self.diffuse).flatten().for_each(Allpass::clear);
        self.shelves = Default::default();
    }

    /// The grid that begins ends with these levels. `start` is the power per frame that the tail would have at
    /// the start, `now`: at once.
    pub fn shape(&mut self, decay: &Decay, start: f64, now: bool) {
        let k = self.kind();
        let cell = k.cell * 1e-3 * crate::kind::scale(self.size) * self.sr;
        let level = gain(k.early) * (start * cell).sqrt();
        for hit in self.hits.iter_mut().flatten() {
            let to = level * hit.tap.shape * decay.gains(hit.tap.at).mid;
            if now {
                (hit.level, hit.step) = (to, 0.0);
            } else {
                hit.step = (to - hit.level) / GRID as f64;
            }
        }
        self.moving = !now;
        self.poles = decay.poles(self.sr);
        let left = decay.gains(k.stretch(self.size));
        self.tone = [left.low / left.mid, left.high / left.mid];
    }

    /// The levels have arrived; called when a grid is over.
    pub fn settle(&mut self) {
        if self.moving {
            for hit in self.hits.iter_mut().flatten() {
                hit.level += hit.step * GRID as f64;
                hit.step = 0.0;
            }
            self.moving = false;
        }
        self.shelves.iter_mut().flatten().for_each(Shelves::flush);
    }

    /// Power of the whole cloud in each octave, for an input of power 1 on both sides.
    pub fn power(&self, decay: &Decay) -> [f64; BANDS.len()] {
        let mut of = [0.0; STRETCHES];
        self.hits.iter().flatten().for_each(|h| of[h.tap.stretch] += 0.5 * (h.level + h.step * GRID as f64).powi(2));
        let mut left = decay.gains(self.kind().stretch(self.size));
        (left.low, left.high, left.mid) = (left.low / left.mid, left.high / left.mid, 1.0);
        BANDS.map(|hz| {
            let round = decay.power(&left, hz, self.sr);
            of.iter().rev().fold(0.0, |sum, p| sum * round + p)
        })
    }

    /// Adds the cloud to `early` and writes what goes into the lines to `into`, both as loud as `much` says.
    /// `past` holds the input up to the end of this piece.
    pub fn run(&mut self, at: usize, n: usize, past: &[Past<f32>; 2], much: &[f64; GRID], early: &mut Rows, into: &mut Rows) {
        for side in 0..2 {
            // The hits of one stretch; and all of the later ones.
            let mut hits = [0.0f32; GRID];
            let mut sum = [0.0; GRID];
            let mut last = STRETCHES - 1;
            // From the end to the start: each stretch passes through the losses of all that lie before it.
            for hit in self.hits[side].iter().rev() {
                while last > hit.tap.stretch {
                    let s = &mut self.shelves[last][side];
                    for (sum, hits) in sum[..n].iter_mut().zip(&mut hits) {
                        *sum = s.step(&self.poles, self.tone[0], self.tone[1], *sum + f64::from(*hits));
                        *hits = 0.0;
                    }
                    last -= 1;
                }
                let x = past[hit.tap.from].row(hit.ago + n, n);
                let level = hit.level as f32;
                if hit.step != 0.0 {
                    for (i, (y, x)) in hits[..n].iter_mut().zip(x).enumerate() {
                        *y += (hit.level + hit.step * (at + i + 1) as f64) as f32 * x;
                    }
                } else if let (Ok(y), Ok(x)) = (<&mut [f32; GRID]>::try_from(&mut hits[..n]), <&[f32; GRID]>::try_from(x)) {
                    y.iter_mut().zip(x).for_each(|(y, x)| *y += level * x);
                } else {
                    hits[..n].iter_mut().zip(x).for_each(|(y, x)| *y += level * x);
                }
            }
            sum.iter_mut().zip(hits).for_each(|(sum, hits)| *sum += f64::from(hits));
            self.smear[side].iter_mut().for_each(|a| a.run(&mut sum[..n]));
            let mut deep = [0.0; GRID];
            deep.iter_mut().zip(past[side].row(n, n)).for_each(|(y, x)| *y = f64::from(*x));
            self.diffuse[side].iter_mut().for_each(|a| a.run(&mut deep[..n]));
            for i in 0..n {
                early[side][i] += sum[i] * much[i];
                into[side][i] += deep[i] * much[i];
            }
        }
    }
}
