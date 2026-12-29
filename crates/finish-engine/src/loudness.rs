//! Loudness after ITU-R BS.1770 while it plays: of the last three seconds, the loudest of these, and of all
//! since the start with the two gates that leave out silence. Memory does not grow with time.

use crate::Frame;
use strip_engine::filter::{Curve, Kind, Svf};
use strip_engine::loudness::{weight, SILENCE};

/// The two filters of the recommendation, as in `strip_engine::loudness`.
const HEAD: Curve = Curve { kind: Kind::HighShelf, freq: 1499.2, q: 0.7072, gain: 4.0 };
const EAR: Curve = Curve { kind: Kind::HighPass, freq: 38.135, q: 0.5003, gain: 0.0 };
/// Seconds between two looks at the power.
const STEP: f64 = 0.1;
/// Steps in three seconds, and in a block of the gates.
const SHORT: usize = 30;
const BLOCK: usize = 4;
/// Blocks are counted by loudness, from the first gate up, ten to a decibel.
const GATE: f64 = -70.0;
const FINE: f64 = 10.0;
const HEIGHTS: usize = 900;

#[derive(Clone, Debug)]
pub struct Loudness {
    head: Svf,
    ear: Svf,
    offset: f64,
    step: usize,
    done: usize,
    sum: f64,
    last: [f64; SHORT],
    /// Steps since the start.
    steps: u64,
    short: f64,
    loudest: f64,
    /// For each height how many blocks were that loud, and their power together.
    heights: Box<[(u64, f64)]>,
    all: f64,
}

impl Loudness {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            head: Svf::new(&HEAD, sample_rate),
            ear: Svf::new(&EAR, sample_rate),
            offset: -weight(997.0, sample_rate),
            step: ((STEP * sample_rate).round() as usize).max(1),
            done: 0,
            sum: 0.0,
            last: [0.0; SHORT],
            steps: 0,
            short: SILENCE,
            loudest: SILENCE,
            heights: vec![(0, 0.0); HEIGHTS].into(),
            all: SILENCE,
        }
    }

    fn of(&self, power: f64) -> f64 {
        if power > 1e-12 { self.offset + 10.0 * power.log10() } else { SILENCE }
    }

    /// Mean of the last `n` steps.
    fn mean(&self, n: usize) -> f64 {
        (1..=n as u64).map(|i| self.last[((self.steps - i) % SHORT as u64) as usize]).sum::<f64>() / n as f64
    }

    fn over(&self, height: usize) -> f64 {
        let (n, power) = self.heights[height.min(HEIGHTS)..].iter().fold((0, 0.0), |(n, p), h| (n + h.0, p + h.1));
        if n > 0 { self.of(power / n as f64) } else { SILENCE }
    }

    pub fn feed(&mut self, x: &[Frame]) {
        let (head, ear) = (self.head.at(0), self.ear.at(0));
        for x in x {
            let y = self.head.step(&head, *x);
            let y = self.ear.step(&ear, y);
            self.sum += y[0] * y[0] + y[1] * y[1];
            self.done += 1;
            if self.done == self.step {
                self.last[(self.steps % SHORT as u64) as usize] = self.sum / self.step as f64;
                self.steps += 1;
                (self.sum, self.done) = (0.0, 0);
                self.look();
            }
        }
        self.head.flush();
        self.ear.flush();
    }

    fn look(&mut self) {
        self.short = self.of(self.mean(SHORT.min(self.steps as usize)));
        if self.steps >= SHORT as u64 {
            self.loudest = self.loudest.max(self.short);
        }
        if self.steps >= BLOCK as u64 {
            let power = self.mean(BLOCK);
            let height = (self.of(power) - GATE) * FINE;
            if height > 0.0 {
                let h = &mut self.heights[(height as usize).min(HEIGHTS - 1)];
                (h.0, h.1) = (h.0 + 1, h.1 + power);
            }
            let loose = self.over(0);
            self.all = self.over(((loose - 10.0 - GATE) * FINE).round().max(0.0) as usize);
        }
    }

    /// Of the last three seconds, LUFS, or [`SILENCE`].
    pub fn short_term(&self) -> f64 {
        self.short
    }

    /// The loudest three seconds since the start.
    pub fn loudest(&self) -> f64 {
        self.loudest
    }

    /// Of everything since the start.
    pub fn integrated(&self) -> f64 {
        self.all
    }

    /// Begins anew.
    pub fn clear(&mut self) {
        self.head.clear();
        self.ear.clear();
        (self.sum, self.done, self.steps) = (0.0, 0, 0);
        self.last = [0.0; SHORT];
        self.heights.fill((0, 0.0));
        (self.short, self.loudest, self.all) = (SILENCE, SILENCE, SILENCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_the_meter_for_whole_recordings_reads() {
        let rate = 48_000.0;
        let mut seed = 5u64;
        let x: Vec<f32> = (0..30 * 48_000usize)
            .map(|i| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                let noise = (seed >> 33) as f64 / (1u64 << 30) as f64 - 1.0;
                // Loud, quiet, nearly silent, middling.
                (noise * [0.4, 0.01, 0.0001, 0.1][i / 48_000 / 3 % 4]) as f32
            })
            .collect();
        let mut meter = Loudness::new(rate);
        for x in x.chunks(16) {
            let frames: Vec<Frame> = x.iter().map(|x| [f64::from(*x), 0.5 * f64::from(*x)]).collect();
            meter.feed(&frames);
        }
        let half: Vec<f32> = x.iter().map(|x| 0.5 * x).collect();
        let whole = strip_engine::loudness::integrated(&x, &half, rate);
        assert!((meter.integrated() - whole).abs() < 0.05, "{} and {whole}", meter.integrated());
        let first = strip_engine::loudness::integrated(&x[..3 * 48_000], &half[..3 * 48_000], rate);
        assert!((meter.loudest() - first).abs() < 0.1, "{} and {first}", meter.loudest());
        meter.clear();
        assert_eq!((meter.integrated(), meter.loudest(), meter.short_term()), (SILENCE, SILENCE, SILENCE));
    }
}
