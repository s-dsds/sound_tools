//! Room above the audio band for a curve that makes overtones: up to a multiple of the rate, through the
//! curve, and down again, with straight phase.

use crate::sinc::{dot, low_pass, Line};
use crate::Frame;

/// Half the length of each of the two filters, in frames.
const HALF: usize = 18;
/// How well what does not belong into the band is kept out, dB.
const STOP: f64 = 90.0;

/// Frames from input to output, if the curve in the middle takes half a step of the high rate.
pub const LATENCY: usize = 2 * HALF;

#[derive(Clone, Debug)]
pub struct Oversampler {
    ratio: usize,
    /// For each step between two frames the taps that find it, oldest first.
    up: Box<[f64]>,
    down: Box<[f64]>,
    low: [Line; 2],
    high: [Line; 2],
}

impl Oversampler {
    pub fn new(sample_rate: f64) -> Self {
        let ratio = match sample_rate {
            r if r <= 50_000.0 => 8,
            r if r <= 100_000.0 => 4,
            _ => 2,
        };
        let cutoff = 0.5 / ratio as f64;
        let span = 2 * HALF + 1;
        let whole = low_pass(ratio * 2 * HALF + 1, cutoff, STOP);
        let mut up = vec![0.0; ratio * span];
        for (i, tap) in whole.iter().enumerate() {
            up[(i % ratio) * span + span - 1 - i / ratio] = tap * ratio as f64;
        }
        // One tap less: the half step this is early makes room for the half step the curve is late.
        let down = low_pass(ratio * 2 * HALF, cutoff, STOP);
        let long = down.len();
        Self {
            ratio,
            up: up.into(),
            down: down.into(),
            low: [Line::new(span), Line::new(span)],
            high: [Line::new(long), Line::new(long)],
        }
    }

    /// One frame in, one out; `curve` sees every step in between.
    #[inline]
    pub fn run(&mut self, x: Frame, mut curve: impl FnMut(Frame) -> Frame) -> Frame {
        (0..2).for_each(|ch| self.low[ch].push(x[ch]));
        let mut out = [0.0; 2];
        for (step, taps) in self.up.chunks_exact(2 * HALF + 1).enumerate().take(self.ratio) {
            let y = curve([dot(taps, self.low[0].last()), dot(taps, self.low[1].last())]);
            (0..2).for_each(|ch| self.high[ch].push(y[ch]));
            if step == 0 {
                out = std::array::from_fn(|ch| dot(&self.down, self.high[ch].last()));
            }
        }
        out
    }

    pub fn clear(&mut self) {
        self.low.iter_mut().chain(&mut self.high).for_each(Line::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn what_goes_through_comes_out_as_it_was_and_as_late_as_it_says() {
        for (rate, top) in [(44_100.0, 18_000.0), (48_000.0, 20_000.0), (96_000.0, 20_000.0), (192_000.0, 20_000.0)] {
            let mut over = Oversampler::new(rate);
            let wave = |i: f64| 0.5 * (TAU * top * i / rate).sin() + 0.3 * (TAU * 500.0 * i / rate).sin();
            let mut last = 0.0;
            for i in 0..2000 {
                // A curve that does nothing but take its half step.
                let y = over.run([wave(i as f64), 0.0], |v| {
                    let y = 0.5 * (v[0] + last);
                    last = v[0];
                    [y, 0.0]
                });
                if i > 200 {
                    let want = wave((i - LATENCY) as f64);
                    assert!((y[0] - want).abs() < 0.02, "{rate}: {} at {i}, not {want}", y[0]);
                }
            }
        }
    }
}
