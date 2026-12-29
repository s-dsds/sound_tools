//! Room above the audio band for whatever makes overtones: up to a multiple of the rate and down
//! again, with straight phase. What makes its sound at the high rate itself needs only [`Down`].

use std::f64::consts::PI;

/// Half the length of each filter, in frames of the low rate.
const HALF: usize = 18;
/// How well what does not belong into the band is kept out, dB.
const STOP: f64 = 90.0;

/// The multiple that leaves room enough for a [`crate::clip::Clip`]: 8 at the usual rates.
pub fn ratio_for(sample_rate: f64) -> usize {
    match sample_rate {
        r if r < 80_000.0 => 8,
        r if r < 160_000.0 => 4,
        _ => 2,
    }
}

/// The modified Bessel function the Kaiser window is made of.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-17 {
        term *= (0.5 * x / k).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// `len` taps of a low-pass that is half way down at `cutoff` (in cycles per sample), with a sum of 1.
fn low_pass(len: usize, cutoff: f64) -> Vec<f64> {
    let middle = 0.5 * (len - 1) as f64;
    let beta = 0.1102 * (STOP - 8.7);
    let mut taps: Vec<f64> = (0..len)
        .map(|i| {
            let x = i as f64 - middle;
            let edge = x / (middle + 1.0);
            let window = bessel(beta * (1.0 - edge * edge).sqrt()) / bessel(beta);
            let turn = 2.0 * PI * cutoff * x;
            window * if turn == 0.0 { 1.0 } else { turn.sin() / turn }
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps
}

/// The sum of the products, in lanes a compiler can work on side by side.
#[inline]
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut lanes = [0.0; 4];
    let (a4, b4) = (a.chunks_exact(4), b.chunks_exact(4));
    let rest: f64 = a4.remainder().iter().zip(b4.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a4.zip(b4) {
        for i in 0..4 {
            lanes[i] += a[i] * b[i];
        }
    }
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]) + rest
}

/// The last values, oldest first, always in one piece.
#[derive(Clone, Debug)]
struct Line {
    twice: Box<[f64]>,
    len: usize,
    at: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        Self { twice: vec![0.0; 2 * len].into(), len, at: 0 }
    }

    #[inline]
    fn push(&mut self, x: f64) {
        self.twice[self.at] = x;
        self.twice[self.at + self.len] = x;
        self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
    }

    #[inline]
    fn last(&self) -> &[f64] {
        &self.twice[self.at..self.at + self.len]
    }

    fn copy(&mut self, from: &Line) {
        if self.len == from.len {
            self.twice.copy_from_slice(&from.twice);
            self.at = from.at;
        }
    }
}

/// From the high rate down to the low one.
#[derive(Clone, Debug)]
pub struct Down {
    ratio: usize,
    taps: Box<[f64]>,
    line: Line,
}

impl Down {
    /// Frames of the low rate from input to output, if a [`crate::clip::Clip`] on the way takes its
    /// half step of the high rate.
    pub const LATENCY: usize = HALF;

    pub fn new(ratio: usize) -> Self {
        let ratio = ratio.max(1);
        // One tap less than would be even: that is half a step early, and the clipper half a step late.
        let len = ratio * 2 * HALF;
        Self { ratio, taps: low_pass(len, 0.5 / ratio as f64).into(), line: Line::new(len) }
    }

    pub fn ratio(&self) -> usize {
        self.ratio
    }

    /// The frame that begins with the first of `steps`, which are as many as the ratio says.
    #[inline]
    pub fn run(&mut self, steps: &[f64]) -> f64 {
        let mut out = 0.0;
        for (i, x) in steps.iter().enumerate() {
            self.line.push(*x);
            if i == 0 {
                out = dot(&self.taps, self.line.last());
            }
        }
        out
    }

    pub fn reset(&mut self) {
        self.line.twice.fill(0.0);
    }
}

/// Up, through a curve, and down again.
#[derive(Clone, Debug)]
pub struct Oversampler {
    /// For each step between two frames the taps that find it, oldest first.
    up: Box<[f64]>,
    line: Line,
    down: Down,
}

impl Oversampler {
    /// Frames from input to output, if the curve in the middle takes half a step of the high rate.
    pub const LATENCY: usize = 2 * HALF;

    pub fn new(ratio: usize) -> Self {
        Self::rounding(ratio, 0.5)
    }

    /// The same, but on the way up it lets less through: half way down at `cutoff`, in cycles per
    /// frame, whole to 0.08 under it and gone 0.08 over it. For sources that already run at a
    /// multiple of the host's rate: what lies above hearing there, and what has folded up there,
    /// would come down into the band in the curve.
    pub fn rounding(ratio: usize, cutoff: f64) -> Self {
        let ratio = ratio.max(1);
        let span = 2 * HALF + 1;
        let whole = low_pass(ratio * 2 * HALF + 1, cutoff.clamp(0.0, 0.5) / ratio as f64);
        let mut up = vec![0.0; ratio * span];
        for (i, tap) in whole.iter().enumerate() {
            up[(i % ratio) * span + span - 1 - i / ratio] = tap * ratio as f64;
        }
        Self { up: up.into(), line: Line::new(span), down: Down::new(ratio) }
    }

    pub fn ratio(&self) -> usize {
        self.down.ratio
    }

    /// One frame in, one out; `curve` sees every step in between.
    #[inline]
    pub fn run(&mut self, x: f64, mut curve: impl FnMut(f64) -> f64) -> f64 {
        self.line.push(x);
        let mut out = 0.0;
        for (step, taps) in self.up.chunks_exact(2 * HALF + 1).enumerate() {
            self.down.line.push(curve(dot(taps, self.line.last())));
            if step == 0 {
                out = dot(&self.down.taps, self.down.line.last());
            }
        }
        out
    }

    /// Goes on from where `other`, of the same ratio, is now. Does not allocate.
    pub fn follow(&mut self, other: &Self) {
        self.line.copy(&other.line);
        self.down.line.copy(&other.down.line);
    }

    pub fn reset(&mut self) {
        self.line.twice.fill(0.0);
        self.down.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Takes the half step a clipper takes.
    fn late() -> impl FnMut(f64) -> f64 {
        let mut last = 0.0;
        move |x| 0.5 * (x + std::mem::replace(&mut last, x))
    }

    #[test]
    fn what_goes_through_comes_out_as_it_was_and_as_late_as_it_says() {
        for (rate, top) in [(44_100.0, 18_000.0), (48_000.0, 20_000.0), (96_000.0, 20_000.0), (192_000.0, 20_000.0)] {
            let mut over = Oversampler::new(ratio_for(rate));
            let mut curve = late();
            let wave = |i: f64| 0.5 * (TAU * top * i / rate).sin() + 0.3 * (TAU * 500.0 * i / rate).sin();
            for i in 0..2000 {
                let y = over.run(wave(i as f64), &mut curve);
                if i > 200 {
                    let want = wave((i - Oversampler::LATENCY) as f64);
                    assert!((y - want).abs() < 0.02, "{rate}: {y} at {i}, not {want}");
                }
            }
        }
    }

    #[test]
    fn down_keeps_the_band_and_stops_what_would_fold_into_it() {
        let gone = (-200.0, -88.0);
        for (hz, (least, most)) in
            [(1000.0, (-0.01, 0.01)), (20_000.0, (-0.05, 0.05)), (28_000.0, gone), (47_000.0, gone), (150_000.0, gone)]
        {
            let mut down = Down::new(8);
            let mut power = 0.0;
            for i in 0..4800usize {
                let steps: [f64; 8] = std::array::from_fn(|n| (TAU * hz * (8 * i + n) as f64 / 384_000.0).sin());
                let y = down.run(&steps);
                if i >= 480 {
                    power += y * y / 4320.0;
                }
            }
            let db = 10.0 * (2.0 * power).log10();
            assert!((least..=most).contains(&db), "{hz} Hz: {db}");
        }
    }

    #[test]
    fn down_is_as_late_as_it_says() {
        let mut down = Down::new(8);
        let mut curve = late();
        for i in 0..1000usize {
            let steps: [f64; 8] = std::array::from_fn(|n| curve((TAU * 5000.0 * (8 * i + n) as f64 / 384_000.0).sin()));
            let y = down.run(&steps);
            if i > 100 {
                let want = (TAU * 5000.0 * (i - Down::LATENCY) as f64 / 48_000.0).sin();
                assert!((y - want).abs() < 0.001, "{y}, not {want}");
            }
        }
    }

    #[test]
    fn a_rounding_one_leaves_out_what_is_above_hearing() {
        let level = |hz: f64| {
            let mut over = Oversampler::rounding(4, 0.29);
            let y: Vec<f64> = (0..4800).map(|i| over.run((TAU * hz * f64::from(i) / 96_000.0).sin(), |x| x)).collect();
            10.0 * (2.0 * y[480..].iter().map(|y| y * y).sum::<f64>() / 4320.0).log10()
        };
        assert!(level(20_000.0).abs() < 0.05 && level(36_000.0) < -85.0, "{} {}", level(20_000.0), level(36_000.0));
    }

    #[test]
    fn one_that_follows_another_goes_on_like_it() {
        let (mut one, mut two) = (Oversampler::new(4), Oversampler::new(4));
        let wave = |i: usize| (0.7 * i as f64).sin();
        (0..77).for_each(|i| _ = one.run(wave(i), |x| x));
        (0..30).for_each(|_| _ = two.run(0.3, |x| x));
        two.follow(&one);
        assert!((77..200).all(|i| one.run(wave(i), |x| x) == two.run(wave(i), |x| x)));
    }

    #[test]
    fn silence_and_a_reset_give_nothing() {
        let mut over = Oversampler::new(4);
        assert!((0..50).map(|_| over.run(1.0, |x| x)).any(|y| y != 0.0));
        over.reset();
        assert!((0..100).all(|_| over.run(0.0, |x| x) == 0.0));
    }
}
