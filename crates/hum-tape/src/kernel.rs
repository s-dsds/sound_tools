//! Reading a sound between its frames: a windowed sinc from a table.
//!
//! 64 frames take part in each value, more when the sound is played faster, so that what would fold back is taken
//! out. The table holds the weights for 512 places between two frames; between them it is read along straight lines.
//! The largest error, measured with full-scale sines: -113 dB up to 18 kHz in a sound at 44.1 kHz, and as little is
//! left of what would fold back. At 20 kHz the level is 1.6 dB lower. The tests at the end of this file hold it to that.

use std::f64::consts::PI;

/// Zero crossings of the sinc on each side.
const HALF: usize = 32;
const PLACES: usize = 512;
/// The -6 dB point as a part of the lower of the two Nyquist frequencies.
const CUTOFF: f64 = 0.94;
/// Shape of the Kaiser window: about -115 dB beyond the transition band.
const BETA: f64 = 12.0;
/// Values are summed up in this many lanes, for the compiler to make one instruction of.
const LANES: usize = 8;

pub(crate) struct Kernel {
    /// Frames on each side of the place that is read.
    half: usize,
    places: usize,
    /// `places + 1` rows of `2 * half` weights.
    rows: Vec<f32>,
}

impl Kernel {
    /// For a sound that is played at `speed` frames per frame.
    pub fn new(speed: f64) -> Self {
        let stretch = stretch(speed);
        let half = ((HALF as f64 * stretch).ceil() as usize).next_multiple_of(LANES / 2);
        // A wide kernel changes slowly, and needs fewer places.
        let places = ((PLACES as f64 / stretch).ceil() as usize).max(16);
        let mut rows = Vec::with_capacity((places + 1) * 2 * half);
        for place in 0..=places {
            let fraction = place as f64 / places as f64;
            let weight = |tap: usize| {
                let x = (tap as f64 - (half as f64 - 1.0) - fraction) / stretch;
                sinc(x * CUTOFF) * kaiser(x / HALF as f64)
            };
            // Each row adds up to one: a constant stays exactly as loud.
            let sum: f64 = (0..2 * half).map(weight).sum();
            rows.extend((0..2 * half).map(|tap| (weight(tap) / sum) as f32));
        }
        Self { half, places, rows }
    }

    pub fn half(&self) -> usize {
        self.half
    }

    /// The value `fraction` (0 to 1) after the middle, from the `2 * half` frames around it.
    pub fn at(&self, frames: &[f32], fraction: f64) -> f32 {
        let width = 2 * self.half;
        let place = fraction * self.places as f64;
        let row = (place as usize).min(self.places - 1);
        let between = (place - row as f64) as f32;
        let (first, second) = self.rows[row * width..(row + 2) * width].split_at(width);
        let mut sums = ([0.0f32; LANES], [0.0f32; LANES]);
        let rows = first.chunks_exact(LANES).zip(second.chunks_exact(LANES));
        for (frames, (first, second)) in frames[..width].chunks_exact(LANES).zip(rows) {
            for lane in 0..LANES {
                sums.0[lane] += frames[lane] * first[lane];
                sums.1[lane] += frames[lane] * second[lane];
            }
        }
        let (first, second) = (sums.0.iter().sum::<f32>(), sums.1.iter().sum::<f32>());
        first + (second - first) * between
    }
}

/// How many times wider the kernel is than for a sound at its own speed. Speeds with the same one share a kernel.
pub(crate) fn stretch(speed: f64) -> f64 {
    speed.max(1.0)
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The window, over -1 to 1.
fn kaiser(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        return 0.0;
    }
    bessel(BETA * (1.0 - x * x).sqrt()) / bessel(BETA)
}

/// The modified Bessel function of the first kind and order zero, by its series.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-17 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a sine of `cycles` per frame of the sound at `speed`; the largest value and the largest error.
    fn play(cycles: f64, speed: f64) -> (f64, f64) {
        let kernel = Kernel::new(speed);
        let sine = |x: f64| (2.0 * PI * cycles * x).sin();
        let sound: Vec<f32> = (0..20_000).map(|i| sine(i as f64) as f32).collect();
        let (mut peak, mut error) = (0.0f64, 0.0f64);
        for i in 0..1000 {
            let x = 5000.0 + i as f64 * speed;
            let first = x.floor() as usize - (kernel.half() - 1);
            let value = f64::from(kernel.at(&sound[first..], x.fract()));
            peak = peak.max(value.abs());
            error = error.max((value - sine(x)).abs());
        }
        (peak, error)
    }

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    #[test]
    fn sines_come_out_as_they_are_up_to_the_transition_band() {
        let from_44k = 44_100.0 / 48_000.0;
        for (hz, rate, speed) in [
            (1000.0, 44_100.0, from_44k),
            (5000.0, 44_100.0, from_44k),
            (10_000.0, 44_100.0, from_44k),
            (15_000.0, 44_100.0, from_44k),
            (18_000.0, 44_100.0, from_44k),
            (1000.0, 48_000.0, 0.5),
            (8000.0, 48_000.0, 0.7491),
            (5000.0, 48_000.0, 2.0),
            (2000.0, 48_000.0, 4.0),
        ] {
            let error = db(play(hz / rate, speed).1);
            println!("{hz} Hz at speed {speed:.3}: error {error:.1} dB");
            assert!(error < -113.0, "{hz} Hz at {speed}: {error:.1} dB");
        }
        let highest = db(play(20_000.0 / 44_100.0, from_44k).0);
        println!("20000 Hz at speed {from_44k:.3}: level {highest:.2} dB");
        assert!((-2.0..0.0).contains(&highest));
    }

    #[test]
    fn what_would_fold_back_is_taken_out() {
        // 15 kHz played twice as fast would be 30 kHz, which a rate of 48 kHz cannot hold.
        for (hz, speed) in [(15_000.0, 2.0), (22_000.0, 1.3), (8000.0, 4.0)] {
            let peak = db(play(hz / 48_000.0, speed).0);
            println!("{hz} Hz at speed {speed}: {peak:.1} dB left");
            assert!(peak < -113.0, "{hz} Hz at {speed}: {peak:.1} dB");
        }
    }

    #[test]
    fn a_constant_stays_exactly_as_loud() {
        for speed in [0.3, 1.0, 1.7, 9.0] {
            let kernel = Kernel::new(speed);
            let ones = vec![1.0; 2 * kernel.half()];
            for i in 0..=1000 {
                assert!((kernel.at(&ones, f64::from(i) / 1000.0) - 1.0).abs() < 1e-6);
            }
        }
    }
}
