//! Integrated loudness of a stereo sound, after recommendation ITU-R BS.1770.
//!
//! The sound is weighted by two filters: a shelf for what the head does to a sound, and a high-pass. Its power is taken
//! over blocks of 400 ms that begin every 100 ms. Blocks below -70 are left out, then those more than 10 below the
//! loudness of the rest; what remains gives the result.

/// What is said of silence.
pub(crate) const SILENCE: f32 = -120.0;

const ABSOLUTE_GATE: f64 = -70.0;
const RELATIVE_GATE: f64 = -10.0;
/// Of 100 ms each, in a block.
const HOPS: usize = 4;

/// The recommendation's tables: b0, b1, b2, a1, a2 at 48 kHz.
const SHELF: [f64; 5] = [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585];
const HIGH_PASS: [f64; 5] = [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621];

fn loudness_of(power: f64) -> f64 {
    -0.691 + 10.0 * power.log10()
}

#[derive(Clone, Copy)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    memory: [f64; 2],
}

impl Filter {
    /// The filter of a table at another rate. The tables stem from filters in continuous time, mapped so that a
    /// frequency f lands at tan(pi f / rate): they are mapped back and out again, with the filter's own frequency kept.
    fn new([b0, b1, b2, a1, a2]: [f64; 5], sample_rate: f64) -> Self {
        let back = |c0: f64, c1: f64, c2: f64| [c0 + c1 + c2, 2.0 * (c0 - c2), c0 - c1 + c2];
        let (b, a) = (back(b0, b1, b2), back(1.0, a1, a2));
        let own = (a[0] / a[2]).sqrt();
        let scale = own / (own.atan() * 48_000.0 / sample_rate).tan();
        let out = |c: [f64; 3]| {
            let (c0, c1, c2) = (c[0], c[1] * scale, c[2] * scale * scale);
            [c0 + c1 + c2, 2.0 * (c0 - c2), c0 - c1 + c2]
        };
        let (b, a) = (out(b), out(a));
        Self { b: b.map(|b| b / a[0]), a: [a[1] / a[0], a[2] / a[0]], memory: [0.0; 2] }
    }

    fn next(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.memory[0];
        self.memory[0] = self.b[1] * x - self.a[0] * y + self.memory[1];
        self.memory[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    /// Forgets what is far too quiet to matter. In a silence the filter would fade on into numbers so small that the
    /// processor takes many times as long over each.
    fn settle(&mut self) {
        for memory in self.memory.iter_mut().filter(|memory| memory.abs() < 1e-30) {
            *memory = 0.0;
        }
    }
}

/// Fed with a sound piece by piece.
pub(crate) struct Meter {
    filters: [[Filter; 2]; 2],
    hop: usize,
    /// Of the hop that is being filled: frames, and the sum of squares of both sides.
    filled: usize,
    sum: f64,
    /// Sums of the hops before it.
    hops: Vec<f64>,
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        let filters = [Filter::new(SHELF, sample_rate), Filter::new(HIGH_PASS, sample_rate)];
        let hop = (sample_rate / 10.0).round().max(1.0) as usize;
        Self { filters: [filters; 2], hop, filled: 0, sum: 0.0, hops: Vec::new() }
    }

    pub fn feed(&mut self, left: &[f32], right: &[f32]) {
        for (left, right) in left.iter().zip(right) {
            for (filters, x) in self.filters.iter_mut().zip([*left, *right]) {
                let y = filters.iter_mut().fold(f64::from(x), |x, filter| filter.next(x));
                self.sum += y * y;
            }
            self.filled += 1;
            if self.filled == self.hop {
                self.hops.push(std::mem::take(&mut self.sum));
                self.filled = 0;
                self.filters.iter_mut().flatten().for_each(Filter::settle);
            }
        }
    }

    pub fn integrated(&self) -> f32 {
        let frames = (HOPS * self.hop) as f64;
        let mut blocks: Vec<f64> = self.hops.windows(HOPS).map(|hops| hops.iter().sum::<f64>() / frames).collect();
        if blocks.is_empty() {
            // Shorter than one block: the recommendation has no answer, the plain loudness of it all is the nearest.
            let frames = self.hops.len() * self.hop + self.filled;
            blocks.push((self.hops.iter().sum::<f64>() + self.sum) / frames.max(1) as f64);
        }
        let mean = |blocks: &[f64]| blocks.iter().sum::<f64>() / blocks.len() as f64;
        blocks.retain(|power| loudness_of(*power) > ABSOLUTE_GATE);
        if blocks.is_empty() {
            return SILENCE;
        }
        let gate = loudness_of(mean(&blocks)) + RELATIVE_GATE;
        blocks.retain(|power| loudness_of(*power) > gate);
        loudness_of(mean(&blocks)) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine of 1 kHz with these levels in dB for so many seconds each.
    fn measure(rate: f64, left: bool, right: bool, parts: &[(f64, f64)]) -> f32 {
        let mut meter = Meter::new(rate);
        let mut frame = 0;
        for (level, seconds) in parts {
            let gain = 10f64.powf(level / 20.0);
            let sine: Vec<f32> = (0..(seconds * rate) as usize)
                .map(|n| (gain * (std::f64::consts::TAU * 1000.0 * (frame + n) as f64 / rate).sin()) as f32)
                .collect();
            frame += sine.len();
            let silence = vec![0.0; sine.len()];
            meter.feed(if left { &sine } else { &silence }, if right { &sine } else { &silence });
        }
        meter.integrated()
    }

    fn assert_near(loudness: f32, expected: f32) {
        assert!((loudness - expected).abs() < 0.1, "{loudness} instead of {expected}");
    }

    #[test]
    fn a_full_sine_on_one_side_measures_minus_three() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            assert_near(measure(rate, true, false, &[(0.0, 3.0)]), -3.01);
            assert_near(measure(rate, false, true, &[(0.0, 3.0)]), -3.01);
        }
    }

    #[test]
    fn a_sine_on_both_sides_measures_its_level() {
        for rate in [44_100.0, 48_000.0, 88_200.0] {
            assert_near(measure(rate, true, true, &[(-23.0, 20.0)]), -23.0);
            assert_near(measure(rate, true, true, &[(-33.0, 20.0)]), -33.0);
        }
    }

    #[test]
    fn quiet_parts_do_not_count() {
        assert_near(measure(48_000.0, true, true, &[(-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0)]), -23.0);
        let parts = [(-72.0, 10.0), (-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0), (-72.0, 10.0)];
        assert_near(measure(48_000.0, true, true, &parts), -23.0);
        assert_near(measure(48_000.0, true, true, &[(-26.0, 20.0), (-20.0, 20.1), (-26.0, 20.0)]), -23.0);
    }

    #[test]
    fn silence_and_nothing_at_all_are_very_quiet() {
        assert_eq!(Meter::new(48_000.0).integrated(), SILENCE);
        assert_eq!(measure(48_000.0, false, false, &[(0.0, 1.0)]), SILENCE);
        assert_eq!(measure(48_000.0, true, true, &[(-75.0, 1.0)]), SILENCE);
    }

    #[test]
    fn a_long_silence_after_a_sound_costs_no_more_than_the_sound() {
        let mut meter = Meter::new(48_000.0);
        meter.feed(&[0.5; 4_800], &[-0.5; 4_800]);
        for _ in 0..3_000 {
            meter.feed(&[0.0; 480], &[0.0; 480]);
            let numbers = || meter.filters.iter().flatten().flat_map(|filter| filter.memory);
            assert!(!numbers().any(|number| number.is_subnormal()), "{:?}", numbers().collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_sound_shorter_than_a_block_has_the_loudness_of_all_of_it() {
        assert_near(measure(48_000.0, true, true, &[(-23.0, 0.25)]), -23.0);
    }

    #[test]
    fn at_48_khz_the_filters_are_those_of_the_tables() {
        for table in [SHELF, HIGH_PASS] {
            let filter = Filter::new(table, 48_000.0);
            for (found, wanted) in filter.b.iter().chain(&filter.a).zip(table) {
                assert!((found - wanted).abs() < 1e-9, "{found} instead of {wanted}");
            }
        }
    }

    #[test]
    fn the_shelf_keeps_its_shape_at_other_rates() {
        // The share of a sine that comes through, once the filter has settled.
        let gain = |rate: f64, frequency: f64| {
            let mut filter = Filter::new(SHELF, rate);
            let out: Vec<f64> =
                (0..rate as usize).map(|n| filter.next((std::f64::consts::TAU * frequency * n as f64 / rate).sin())).collect();
            let settled = &out[out.len() / 2..];
            10.0 * (2.0 * settled.iter().map(|y| y * y).sum::<f64>() / settled.len() as f64).log10()
        };
        for frequency in [100.0, 1_000.0, 1_500.0, 2_500.0, 8_000.0] {
            let (there, here) = (gain(48_000.0, frequency), gain(96_000.0, frequency));
            assert!((there - here).abs() < 0.05, "{frequency} Hz: {there} dB and {here} dB");
        }
    }
}
