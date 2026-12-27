//! The gain stage: a clipper, and the filter's drive after it, at four times the sample rate.
//!
//! What a clipper adds above the highest frequency there is would fold back as a rumble unrelated to
//! the note. Here the signal is brought to four times its rate, clipped with first-order
//! antiderivative antialiasing (each output is the clipper's mean over the step from one sample to the
//! next: Parker, Zavalishin and Le Bivic, DAFx 2016), and filtered on the way back down.
//!
//! The filters are linear-phase, so what comes out is [`LATENCY`] frames late, and the voice makes up
//! for that by reading its sample as much ahead. It costs something, so a voice uses it only once
//! something is to be clipped; it can begin in the middle of a sound without a seam, from the last
//! frames, which [`Shaper::note`] remembers.

use crate::instrument::Clip;
use crate::reader::{kaiser, sinc};
use std::sync::OnceLock;

const TIMES: usize = 4;
/// Frames of input that one output of the first filter draws on.
const SPAN: usize = 21;
/// Taps of either filter at the high rate, an odd number, so its delay is a whole number of steps.
const TAPS: usize = TIMES * (SPAN - 1) + 1;
/// Frames the output is late: half of each filter.
pub const LATENCY: usize = (TAPS - 1) / TIMES;
const KAISER_BETA: f64 = 7.0;
/// Frames of input remembered: enough to work out all the second filter draws on.
const PAST: usize = 2 * SPAN;
const HIGH: usize = TIMES * SPAN;

struct Taps {
    /// For each of the four steps in a frame, the weights of the last [`SPAN`] frames, oldest first.
    up: [[f32; SPAN]; TIMES],
    /// Oldest first; nothing for the last three steps.
    down: [f32; HIGH],
}

fn taps() -> &'static Taps {
    static TABLE: OnceLock<Taps> = OnceLock::new();
    TABLE.get_or_init(|| {
        let half = (TAPS / 2) as f64;
        let kernel = |early: f64| -> Vec<f64> {
            let tap = |i: usize| i as f64 - half + early;
            (0..TAPS).map(|i| sinc(tap(i) / TIMES as f64) * kaiser(tap(i) / (half + 1.0), KAISER_BETA)).collect()
        };
        // The clipper's mean between two steps is half a step late: the first filter is that much early.
        let first = kernel(0.5);
        let mut up = [[0.0f32; SPAN]; TIMES];
        for (step, row) in up.iter_mut().enumerate() {
            // Tap `k` of the kernel meets the input of `k` steps ago, which is a frame every fourth step.
            let weight = |age: usize| first.get(age * TIMES + step).copied().unwrap_or(0.0);
            let sum: f64 = (0..SPAN).map(weight).sum();
            for (age, w) in row.iter_mut().rev().enumerate() {
                *w = (weight(age) / sum) as f32;
            }
        }
        let second = kernel(0.0);
        let sum: f64 = second.iter().sum();
        let mut down = [0.0f32; HIGH];
        for (k, w) in second.iter().enumerate() {
            // Seen from the first of the four steps, which is the one in time with the frame.
            down[HIGH - TIMES - k] = (w / sum) as f32;
        }
        Taps { up, down }
    })
}

/// The last `N` numbers, always in one piece: each is written twice.
#[derive(Clone, Copy, Debug)]
struct Ring<const N: usize, const TWICE: usize> {
    data: [f32; TWICE],
    at: usize,
}

impl<const N: usize, const TWICE: usize> Ring<N, TWICE> {
    const EMPTY: Self = Self { data: [0.0; TWICE], at: 0 };

    #[inline]
    fn push(&mut self, x: f32) {
        self.data[self.at] = x;
        self.data[self.at + N] = x;
        self.at = if self.at + 1 == N { 0 } else { self.at + 1 };
    }

    /// Oldest first.
    #[inline]
    fn all(&self) -> &[f32] {
        &self.data[self.at..self.at + N]
    }
}

#[derive(Clone, Copy, Debug)]
struct Side {
    past: Ring<PAST, { 2 * PAST }>,
    high: Ring<HIGH, { 2 * HIGH }>,
    /// The clipper's last input, and its antiderivative there.
    last: f64,
    area: f64,
}

/// What is done to the signal between the filters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub clip: Clip,
    /// Gain into the filter's soft saturation, as a factor; 1 or less is none.
    pub drive: f32,
}

impl Shape {
    /// Whether it changes a signal of this gain at all.
    pub fn is_needed(&self, gain: f32) -> bool {
        self.drive > 1.0
            || match self.clip {
                Clip::Off => false,
                Clip::Soft => gain > 0.0,
                // Full scale goes through as it is. The margin is for what a reader overshoots.
                Clip::Hard | Clip::Fold => gain > 1.001,
            }
    }
}

/// The clippers. Full scale is 1.
fn clip(clip: Clip, x: f64) -> f64 {
    match clip {
        Clip::Off => x,
        Clip::Hard => x.clamp(-1.0, 1.0),
        Clip::Soft => x / (1.0 + x * x).sqrt(),
        Clip::Fold => {
            let u = (x + 1.0).rem_euclid(4.0);
            if u < 2.0 {
                u - 1.0
            } else {
                3.0 - u
            }
        }
    }
}

/// Their antiderivatives.
fn area(clip: Clip, x: f64) -> f64 {
    match clip {
        Clip::Off => 0.5 * x * x,
        Clip::Hard => {
            if x.abs() <= 1.0 {
                0.5 * x * x
            } else {
                x.abs() - 0.5
            }
        }
        Clip::Soft => (1.0 + x * x).sqrt(),
        Clip::Fold => {
            let u = (x + 1.0).rem_euclid(4.0);
            if u < 2.0 {
                0.5 * u * u - u
            } else {
                3.0 * u - 0.5 * u * u - 4.0
            }
        }
    }
}

/// The curve of `clip` at `x`, for drawing.
pub fn curve(kind: Clip, x: f32) -> f32 {
    clip(kind, f64::from(x)) as f32
}

/// One voice's gain stage, two channels.
#[derive(Clone, Copy, Debug)]
pub struct Shaper {
    sides: [Side; 2],
    on: bool,
}

impl Default for Shaper {
    fn default() -> Self {
        // Makes the tables now rather than on the audio thread.
        taps();
        Self { sides: [Side { past: Ring::EMPTY, high: Ring::EMPTY, last: 0.0, area: 0.0 }; 2], on: false }
    }
}

impl Shaper {
    pub fn reset(&mut self) {
        for side in &mut self.sides {
            *side = Side { past: Ring::EMPTY, high: Ring::EMPTY, last: 0.0, area: 0.0 };
        }
        self.on = false;
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Remembers a frame that did not go through [`Shaper::run`].
    #[inline]
    pub fn note(&mut self, channel: usize, x: f32) {
        self.sides[channel].past.push(x);
    }

    /// Switches it on. From here on [`Shaper::run`] gives what went in [`LATENCY`] frames before; the
    /// caller feeds it as many frames first and drops what comes out.
    pub fn begin(&mut self, shape: &Shape) {
        self.on = true;
        let taps = taps();
        for side in &mut self.sides {
            let mut past = [0.0f32; PAST];
            past.copy_from_slice(side.past.all());
            // The clipper starts from the first step it is given.
            side.last = f64::from(dot(&taps.up[0], &past[..SPAN]));
            side.area = area(shape.clip, side.last);
            for end in SPAN..=PAST {
                side.shape(&past[end - SPAN..end], shape, taps);
            }
        }
    }

    /// The next frame of one channel.
    #[inline]
    pub fn run(&mut self, channel: usize, x: f32, shape: &Shape) -> f32 {
        let taps = taps();
        let side = &mut self.sides[channel];
        side.past.push(x);
        let mut recent = [0.0f32; SPAN];
        recent.copy_from_slice(&side.past.all()[PAST - SPAN..]);
        side.shape(&recent, shape, taps);
        dot(&taps.down, side.high.all())
    }
}

impl Side {
    /// Four steps of the high rate, from the frames they draw on.
    #[inline]
    fn shape(&mut self, recent: &[f32], shape: &Shape, taps: &Taps) {
        for row in &taps.up {
            let x = f64::from(dot(row, recent));
            let area = area(shape.clip, x);
            let step = x - self.last;
            let mut y = if step.abs() < 1e-6 { clip(shape.clip, 0.5 * (x + self.last)) } else { (area - self.area) / step };
            (self.last, self.area) = (x, area);
            if shape.drive > 1.0 {
                let d = f64::from(shape.drive);
                // Full scale stays full scale.
                y = clip(Clip::Soft, d * y) * (1.0 + d * d).sqrt() / d;
            }
            self.high.push(y as f32);
        }
    }
}

/// In lanes of four, which the compiler turns into vector code.
#[inline(always)]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 4];
    let (ca, cb) = (a.chunks_exact(4), b.chunks_exact(4));
    let rest: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in ca.zip(cb) {
        for k in 0..4 {
            lanes[k] += a[k] * b[k];
        }
    }
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]) + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f64 = 48_000.0;

    fn hard(drive: f32) -> Shape {
        Shape { clip: Clip::Hard, drive }
    }

    fn through(x: &[f32], shape: &Shape) -> Vec<f32> {
        let mut shaper = Shaper::default();
        shaper.begin(shape);
        let mut out: Vec<f32> = x.iter().chain(&[0.0; LATENCY]).map(|v| shaper.run(0, *v, shape)).collect();
        out.drain(..LATENCY);
        out
    }

    fn sine(hz: f64, level: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (level * (TAU * hz * i as f64 / SR).sin()) as f32).collect()
    }

    /// The level of `x` at `hz`, over whole cycles of it.
    fn level_at(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (TAU * i as f64 / x.len() as f64).cos();
            let p = TAU * hz * i as f64 / SR;
            re += w * f64::from(*v) * p.cos();
            im += w * f64::from(*v) * p.sin();
        }
        4.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    #[test]
    fn below_full_scale_nothing_changes_but_the_delay_which_is_whole() {
        for hz in [60.0, 1000.0, 9000.0] {
            let x = sine(hz, 0.9, 4800);
            let y = through(&x, &hard(1.0));
            let worst = x[100..4700].iter().zip(&y[100..4700]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(worst < 0.02 * (hz / 9000.0) as f32 + 1e-3, "{hz}: {worst}");
        }
    }

    #[test]
    fn hard_clipping_flattens_at_full_scale() {
        let y = through(&sine(100.0, 20.0, 9600), &hard(1.0));
        let peak = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rms = (y[1000..9000].iter().map(|v| v * v).sum::<f32>() / 8000.0).sqrt();
        assert!((0.99..1.25).contains(&peak), "but for the ripple of a band-limited edge: {peak}");
        assert!(rms > 0.95, "nearly a square wave: {rms}");
    }

    #[test]
    fn what_folds_back_is_far_below_what_a_plain_clipper_leaves() {
        // Harmonics of 5 kHz: the odd ones above 24 kHz come back at 23, 13, 3, 7 kHz ...
        let x = sine(5000.0, 10.0, 48_000);
        let plain: Vec<f32> = x.iter().map(|v| v.clamp(-1.0, 1.0)).collect();
        let y = through(&x, &hard(1.0));
        for hz in [13_000.0, 3000.0, 7000.0] {
            let (before, after) = (level_at(&plain[4800..43_200], hz), level_at(&y[4800..43_200], hz));
            assert!(after < 0.001 && before > 20.0 * after, "at {hz}: {before} became {after}");
        }
        assert!((level_at(&y[4800..43_200], 5000.0) - 1.27).abs() < 0.03, "the note itself stays");
        assert!((level_at(&y[4800..43_200], 15_000.0) - 0.42).abs() < 0.03, "and so do the harmonics that belong");
    }

    #[test]
    fn soft_bends_and_fold_goes_back() {
        assert!((curve(Clip::Soft, 1.0) - 0.7071).abs() < 1e-3 && curve(Clip::Soft, 50.0) > 0.999);
        assert_eq!([0.5, 1.0, 1.5, 3.0, 5.0].map(|x| curve(Clip::Fold, x)), [0.5, 1.0, 0.5, -1.0, 1.0]);
        assert_eq!(curve(Clip::Off, 7.0), 7.0);
        for kind in [Clip::Hard, Clip::Soft, Clip::Fold, Clip::Off] {
            for x in [-5.3, -1.0, -0.2, 0.0, 0.7, 1.9, 3.4] {
                let slope = (area(kind, x + 1e-4) - area(kind, x - 1e-4)) / 2e-4;
                assert!((slope - clip(kind, x)).abs() < 1e-3, "{kind:?} at {x}: {slope}");
            }
        }
    }

    #[test]
    fn switched_on_in_the_middle_it_goes_on_without_a_step() {
        let x = sine(700.0, 0.8, 2000);
        let mut shaper = Shaper::default();
        x[..1000].iter().for_each(|v| shaper.note(0, *v));
        shaper.begin(&hard(1.0));
        // Read ahead by as much as it is late.
        x[1000..1000 + LATENCY].iter().for_each(|v| {
            shaper.run(0, *v, &hard(1.0));
        });
        for i in 1000..1200 {
            let y = shaper.run(0, x[i + LATENCY], &hard(1.0));
            assert!((y - x[i]).abs() < 1e-3, "at {i}: {y} for {}", x[i]);
        }
    }

    #[test]
    fn drive_rounds_the_peaks_and_keeps_them_at_full_scale() {
        let rms = |x: &[f32]| (x[1000..9000].iter().map(|v| v * v).sum::<f32>() / 8000.0).sqrt();
        let x = sine(200.0, 1.0, 9600);
        let y = through(&x, &Shape { clip: Clip::Off, drive: 8.0 });
        assert!(rms(&y) > 1.2 * rms(&x) && y.iter().all(|v| v.abs() < 1.05));
    }

    #[test]
    fn it_is_needed_only_when_something_reaches_the_clipper() {
        assert!(!hard(1.0).is_needed(1.0) && hard(1.0).is_needed(1.2) && hard(2.0).is_needed(0.1));
        assert!(Shape { clip: Clip::Soft, drive: 1.0 }.is_needed(0.5) && !Shape { clip: Clip::Off, drive: 1.0 }.is_needed(60.0));
    }
}
