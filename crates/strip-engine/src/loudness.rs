//! Loudness after ITU-R BS.1770: the sound through two filters that stand for head and ear, its power, and
//! for a whole recording two gates that leave out the silence.

use crate::filter::{Curve, Kind, Svf};
use crate::Frame;

/// The two filters of the recommendation, as the analog ones whose digital form at 48 kHz is its table: a
/// shelf of 4 dB for the head, and a high-pass for the ear.
const HEAD: Curve = Curve { kind: Kind::HighShelf, freq: 1499.2, q: 0.7072, gain: 4.0 };
const EAR: Curve = Curve { kind: Kind::HighPass, freq: 38.135, q: 0.5003, gain: 0.0 };
/// Where a full-scale sine in one channel is -3.01 LKFS, by definition.
const REFERENCE: f64 = 997.0;
/// Shown for silence.
pub const SILENCE: f64 = -120.0;

/// Seconds between two looks at the power.
const STEP: f64 = 0.1;
/// Steps in a short-term window: three seconds.
const SHORT: usize = 30;

/// The sound as the ear weighs it.
#[derive(Clone, Copy, Debug)]
struct Weighting {
    head: Svf,
    ear: Svf,
    /// Added to the power in dB.
    offset: f64,
}

/// How many dB the ear hears a frequency louder than it is.
pub fn weight(freq: f64, sample_rate: f64) -> f64 {
    HEAD.db_at(freq, sample_rate) + EAR.db_at(freq, sample_rate)
}

impl Weighting {
    fn new(sample_rate: f64) -> Self {
        Self { head: Svf::new(&HEAD, sample_rate), ear: Svf::new(&EAR, sample_rate), offset: -weight(REFERENCE, sample_rate) }
    }

    /// The power of a frame, both channels together.
    #[inline]
    fn next(&mut self, x: Frame) -> f64 {
        let (head, ear) = (self.head.at(0), self.ear.at(0));
        let y = self.head.step(&head, x);
        let y = self.ear.step(&ear, y);
        y[0] * y[0] + y[1] * y[1]
    }

    fn loudness(&self, power: f64) -> f64 {
        if power > 1e-12 {
            self.offset + 10.0 * power.log10()
        } else {
            SILENCE
        }
    }
}

/// Short-term loudness while playing: of the last three seconds, renewed ten times a second.
#[derive(Clone, Debug)]
pub struct Meter {
    weighting: Weighting,
    step: usize,
    done: usize,
    sum: f64,
    last: [f64; SHORT],
    at: usize,
    filled: usize,
    short: f64,
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            weighting: Weighting::new(sample_rate),
            step: ((STEP * sample_rate).round() as usize).max(1),
            done: 0,
            sum: 0.0,
            last: [0.0; SHORT],
            at: 0,
            filled: 0,
            short: SILENCE,
        }
    }

    pub fn feed(&mut self, x: &[Frame]) {
        for x in x {
            self.sum += self.weighting.next(*x);
            self.done += 1;
            if self.done == self.step {
                self.last[self.at] = self.sum / self.step as f64;
                self.at = (self.at + 1) % SHORT;
                self.filled = (self.filled + 1).min(SHORT);
                (self.sum, self.done) = (0.0, 0);
                let power = self.last.iter().sum::<f64>() / self.filled as f64;
                self.short = self.weighting.loudness(power);
            }
        }
        self.weighting.head.flush();
        self.weighting.ear.flush();
    }

    /// LUFS, or [`SILENCE`].
    pub fn short_term(&self) -> f64 {
        self.short
    }

    pub fn clear(&mut self) {
        self.weighting.head.clear();
        self.weighting.ear.clear();
        (self.sum, self.done, self.last, self.at, self.filled, self.short) = (0.0, 0, [0.0; SHORT], 0, 0, SILENCE);
    }
}

/// The integrated loudness of a whole recording, LUFS: blocks of 0.4 s, each a quarter after the last, and
/// only those above -70 LUFS and no more than 10 LU under the mean of these.
pub fn integrated(left: &[f32], right: &[f32], sample_rate: f64) -> f64 {
    let mut weighting = Weighting::new(sample_rate);
    let step = ((STEP * sample_rate).round() as usize).max(1);
    let frames: Vec<Frame> = left.iter().zip(right).map(|(l, r)| [f64::from(*l), f64::from(*r)]).collect();
    let steps: Vec<f64> = frames.chunks_exact(step).map(|x| x.iter().map(|x| weighting.next(*x)).sum::<f64>() / step as f64).collect();
    let blocks: Vec<f64> = steps.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect();
    let mean_over = |gate: f64| {
        let (sum, n) = blocks.iter().filter(|p| weighting.loudness(**p) > gate).fold((0.0, 0), |(s, n), p| (s + p, n + 1));
        if n > 0 { weighting.loudness(sum / f64::from(n)) } else { SILENCE }
    };
    let loose = mean_over(-70.0);
    if loose > -70.0 {
        mean_over(loose - 10.0)
    } else {
        SILENCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn sine(freq: f64, level: f64, seconds: f64, rate: f64) -> Vec<f32> {
        let a = 10f64.powf(level / 20.0);
        (0..(seconds * rate) as usize).map(|i| (a * (TAU * freq * i as f64 / rate).sin()) as f32).collect()
    }

    #[test]
    fn known_signals_read_what_the_recommendation_says() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let one = sine(997.0, 0.0, 5.0, rate);
            let none = vec![0.0; one.len()];
            let l = integrated(&one, &none, rate);
            assert!((l + 3.01).abs() < 0.02, "a full-scale sine on one side: {l}");
            // Both sides at -23 dB: -23 LUFS.
            let both = sine(1000.0, -23.0, 5.0, rate);
            let l = integrated(&both, &both, rate);
            assert!((l + 23.0).abs() < 0.05, "{l}");
            let mut meter = Meter::new(rate);
            let frames: Vec<Frame> = both.iter().map(|x| [f64::from(*x); 2]).collect();
            frames.chunks(16).for_each(|x| meter.feed(x));
            assert!((meter.short_term() + 23.0).abs() < 0.05, "{}", meter.short_term());
        }
    }

    #[test]
    fn the_weighting_is_the_table_of_the_recommendation() {
        // The two sections as printed in BS.1770 for 48 kHz.
        let section = |b: [f64; 3], a: [f64; 2], freq: f64| {
            let w = TAU * freq / 48_000.0;
            let power = |c: [f64; 3]| {
                let (re, im) = (c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos(), c[1] * w.sin() + c[2] * (2.0 * w).sin());
                re * re + im * im
            };
            10.0 * (power(b) / power([1.0, a[0], a[1]])).log10()
        };
        for freq in [25.0, 50.0, 100.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 18_000.0] {
            let table = section([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585], freq)
                + section([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621], freq);
            let ours = weight(freq, 48_000.0) + 0.691 - weight(REFERENCE, 48_000.0);
            assert!((table - ours).abs() < 0.03, "{freq}: {ours:.3}, not {table:.3}");
        }
    }

    #[test]
    fn silence_and_quiet_stretches_do_not_count() {
        let rate = 48_000.0;
        let mut x = sine(1000.0, -20.0, 10.0, rate);
        let whole = integrated(&x, &x, rate);
        x.extend(sine(1000.0, -50.0, 10.0, rate));
        x.extend(vec![0.0; 480_000]);
        let l = integrated(&x, &x, rate);
        assert!((l - whole).abs() < 0.2, "{l}, alone {whole}");
        assert_eq!(integrated(&x[960_000..], &x[960_000..], rate), SILENCE);
    }

    #[test]
    fn the_running_meter_forgets_after_three_seconds() {
        let mut meter = Meter::new(48_000.0);
        assert_eq!(meter.short_term(), SILENCE);
        let loud: Vec<Frame> = sine(1000.0, -10.0, 1.0, 48_000.0).iter().map(|x| [f64::from(*x); 2]).collect();
        meter.feed(&loud);
        assert!((meter.short_term() + 10.0).abs() < 0.1);
        meter.feed(&vec![[0.0; 2]; 2 * 48_000]);
        assert!((meter.short_term() + 14.8).abs() < 0.1, "a second of three: {}", meter.short_term());
        meter.feed(&vec![[0.0; 2]; 48_000 + 4800]);
        assert!(meter.short_term() < -80.0);
    }
}
