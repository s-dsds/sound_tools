//! Ten bands in short steps: where a sound is silent, and what gets in whose way.

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

/// The middles of the bands, in Hz: octaves.
pub const OCTAVES: [f64; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16_000.0];

/// Below this a step is silent, in dB.
const SILENT: f64 = -66.0;
/// The power of each octave every few hundredths of a second, as the mean of both sides.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// Seconds.
    step: f64,
    powers: Vec<[f32; 10]>,
}

impl Grid {
    pub fn of(channels: &[Vec<f32>], sample_rate: f64) -> Self {
        let Some(left) = channels.first() else { return Self::default() };
        let right = channels.get(1).unwrap_or(left);
        let frames = left.len().min(right.len());
        if frames == 0 || !(sample_rate > 0.0) {
            return Self::default();
        }
        let n = ((sample_rate / 14.0) as usize).next_power_of_two().clamp(256, 1 << 15);
        let hop = n / 4;
        let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
        let window: Vec<f32> = (0..n).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32).collect();
        let scale = 1.0 / (n as f64 * window.iter().map(|w| f64::from(*w).powi(2)).sum::<f64>());
        let edges: Vec<usize> = (0..=10)
            .map(|k| (OCTAVES[0] / 2f64.sqrt() * 2f64.powi(k) * n as f64 / sample_rate).round() as usize)
            .map(|bin| bin.clamp(1, n / 2))
            .collect();
        let (mut buffer, mut scratch) = (vec![Complex::default(); n], vec![Complex::default(); fft.get_inplace_scratch_len()]);
        let clean = |v: Option<&f32>| v.copied().filter(|v| v.is_finite()).unwrap_or(0.0);
        let powers = (0..frames.div_ceil(hop)).map(|k| {
            // The middle of the window is the middle of the step.
            let start = (k * hop + hop / 2) as isize - (n / 2) as isize;
            for (i, out) in buffer.iter_mut().enumerate() {
                let at = usize::try_from(start + i as isize).unwrap_or(usize::MAX);
                *out = Complex::new(clean(left.get(at)) * window[i], clean(right.get(at)) * window[i]);
            }
            fft.process_with_scratch(&mut buffer, &mut scratch);
            // Both sides in one transform: a bin and its mirror image hold the sum of their powers.
            let bin = |k: usize| f64::from(buffer[k].norm_sqr() + buffer[n - k].norm_sqr()) * 0.5 * scale;
            std::array::from_fn(|band| (edges[band]..edges[band + 1]).map(bin).sum::<f64>() as f32)
        });
        Self { step: hop as f64 / sample_rate, powers: powers.collect() }
    }

    fn level_at(&self, step: usize) -> f64 {
        super::level(self.powers[step].iter().map(|v| f64::from(*v)).sum())
    }

    fn range(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let step = |seconds: f64| ((seconds.max(0.0) / self.step.max(1e-9)).round() as usize).min(self.powers.len());
        let (from, to) = (step(from), step(to));
        from.min(to)..to
    }

    /// Whether anything sounds between two times.
    pub fn sounds(&self, from: f64, to: f64) -> bool {
        self.range(from, to).any(|step| self.level_at(step) > SILENT)
    }

    /// Silences of at least `shortest` seconds, as from and to.
    pub fn silences(&self, shortest: f64) -> Vec<(f64, f64)> {
        let mut found = Vec::new();
        let mut start = None;
        for step in 0..=self.powers.len() {
            let silent = step < self.powers.len() && self.level_at(step) <= SILENT;
            match (silent, start) {
                (true, None) => start = Some(step),
                (false, Some(from)) => {
                    if (step - from) as f64 * self.step >= shortest {
                        found.push((from as f64 * self.step, step as f64 * self.step));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        found
    }

    /// The octave in which two sounds are most in each other's way, and for what share of the time that the one that
    /// sounds less is there: both must have much of their sound in it and be about as loud at the same moments.
    pub fn clash(&self, other: &Self) -> Option<(usize, f64)> {
        let steps = self.powers.len().min(other.powers.len());
        let means = |grid: &Self| -> [f64; 10] {
            std::array::from_fn(|band| super::level(grid.powers[..steps].iter().map(|p| f64::from(p[band])).sum::<f64>() / steps.max(1) as f64))
        };
        let (mine, theirs) = (means(self), means(other));
        let top = |means: &[f64; 10]| means.iter().copied().fold(-200.0, f64::max);
        let (my_top, their_top) = (top(&mine), top(&theirs));
        let mut worst: Option<(usize, f64)> = None;
        for band in 0..10 {
            if mine[band] < my_top - 9.0 || theirs[band] < their_top - 9.0 {
                continue;
            }
            let level = |grid: &Self, step: usize| super::level(f64::from(grid.powers[step][band]));
            let loudest = |grid: &Self| (0..steps).map(|step| level(grid, step)).fold(-200.0, f64::max);
            let (my_floor, their_floor) = (loudest(self) - 20.0, loudest(other) - 20.0);
            let (mut mine_on, mut theirs_on, mut both) = (0usize, 0usize, 0usize);
            for step in 0..steps {
                let (a, b) = (level(self, step), level(other, step));
                let (here, there) = (a > my_floor.max(SILENT), b > their_floor.max(SILENT));
                mine_on += usize::from(here);
                theirs_on += usize::from(there);
                both += usize::from(here && there && (a - b).abs() < 6.0);
            }
            let share = both as f64 / mine_on.min(theirs_on).max(1) as f64;
            if share > worst.map_or(0.0, |worst| worst.1) {
                worst = Some((band, share));
            }
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{sine, RATE};
    use sample_ops::Sound;

    fn grid(sound: &Sound) -> Grid {
        Grid::of(&sound.channels, RATE)
    }

    #[test]
    fn a_tone_reads_its_level_in_its_octave() {
        let grid = grid(&sine(1000.0, -20.0, 1.0));
        let middle = grid.powers[grid.powers.len() / 2];
        assert!((super::super::level(middle[5].into()) + 20.0).abs() < 0.1);
        assert!(super::super::level(middle[2].into()) < -60.0);
    }

    #[test]
    fn silences_are_found_where_they_are() {
        let mut sound = sine(440.0, -20.0, 5.0);
        sound.channels.iter_mut().for_each(|channel| channel[96_000..144_000].fill(0.0));
        let silences = grid(&sound).silences(0.5);
        assert_eq!(silences.len(), 1, "{silences:?}");
        assert!((silences[0].0 - 2.0).abs() < 0.1 && (silences[0].1 - 3.0).abs() < 0.1);
        assert!(grid(&sound).silences(2.0).is_empty());
        assert!(grid(&sound).sounds(0.0, 1.0) && !grid(&sound).sounds(2.2, 2.8));
    }

    #[test]
    fn two_sounds_in_one_octave_at_once_are_in_each_others_way() {
        let (low, near, high) = (sine(55.0, -10.0, 4.0), sine(70.0, -12.0, 4.0), sine(440.0, -10.0, 4.0));
        let (band, share) = grid(&low).clash(&grid(&near)).unwrap();
        assert!(band == 1 && share > 0.9, "{band} {share}");
        assert!(grid(&low).clash(&grid(&high)).is_none());
        // One after the other they are not.
        let (mut first, mut second) = (low, near);
        first.channels.iter_mut().for_each(|channel| channel[96_000..].fill(0.0));
        second.channels.iter_mut().for_each(|channel| channel[..96_000].fill(0.0));
        assert!(grid(&first).clash(&grid(&second)).is_none_or(|(_, share)| share < 0.1));
    }

    #[test]
    fn nothing_and_scraps_do_no_harm() {
        for channels in [vec![], vec![vec![]], vec![vec![0.1; 3]], vec![vec![f32::NAN; 9000]]] {
            let grid = Grid::of(&channels, RATE);
            grid.silences(0.0);
            grid.clash(&grid);
        }
    }
}
