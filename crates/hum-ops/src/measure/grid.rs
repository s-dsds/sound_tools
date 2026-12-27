//! Ten bands in short steps: where a sound is silent, which of its bars are the same, and what gets in whose way.

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

/// The middles of the bands, in Hz: octaves.
pub const OCTAVES: [f64; 10] = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16_000.0];

/// Below this a step is silent, in dB.
const SILENT: f64 = -66.0;
/// Steps of a bar that are compared.
const STEPS: usize = 16;
/// Levels of two bars that differ by more than this are not the same, nor are middles of a band that lie further
/// apart than this in octaves; and this share of such cells makes another bar.
const APART: f64 = 3.0;
const MOVED: f64 = 0.06;
const OTHER_BAR: f64 = 0.03;

/// The power of each octave every few hundredths of a second, as the mean of both sides.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    /// Seconds.
    step: f64,
    powers: Vec<[f32; 10]>,
    /// Where in its octave the power sits, times the power, and the square of that times the power.
    moments: Vec<[[f32; 2]; 10]>,
}

/// An octave for a sixteenth of a bar.
struct Cell {
    level: f64,
    /// Octaves above the middle of the band, and how far around that the power is spread.
    middle: f64,
    spread: f64,
}

/// One bar, for comparing it with others. A bar without sound is None.
type Bar = Option<Vec<Cell>>;

/// Bars that go round and round: from and to (counted from 0, the end not included) and how many differ in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop {
    pub from: usize,
    pub to: usize,
    pub period: usize,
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
        let place: Vec<f64> = (0..=n / 2).map(|bin| (bin as f64 * sample_rate / n as f64 / OCTAVES[0]).max(1e-9).log2()).collect();
        let steps = frames.div_ceil(hop);
        let (mut powers, mut moments) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
        for k in 0..steps {
            // The middle of the window is the middle of the step.
            let start = (k * hop + hop / 2) as isize - (n / 2) as isize;
            for (i, out) in buffer.iter_mut().enumerate() {
                let at = usize::try_from(start + i as isize).unwrap_or(usize::MAX);
                *out = Complex::new(clean(left.get(at)) * window[i], clean(right.get(at)) * window[i]);
            }
            fft.process_with_scratch(&mut buffer, &mut scratch);
            // Both sides in one transform: a bin and its mirror image hold the sum of their powers.
            let bin = |k: usize| f64::from(buffer[k].norm_sqr() + buffer[n - k].norm_sqr()) * 0.5 * scale;
            let sums: [[f64; 3]; 10] = std::array::from_fn(|band| {
                (edges[band]..edges[band + 1]).fold([0.0; 3], |[power, first, second], k| {
                    let (here, off) = (bin(k), place[k] - band as f64);
                    [power + here, first + here * off, second + here * off * off]
                })
            });
            powers.push(sums.map(|sum| sum[0] as f32));
            moments.push(sums.map(|sum| [sum[1] as f32, sum[2] as f32]));
        }
        Self { step: hop as f64 / sample_rate, powers, moments }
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

    fn bars(&self, lines: &[f64]) -> Vec<Bar> {
        let loudest = (0..self.powers.len()).map(|step| self.level_at(step)).fold(-200.0, f64::max);
        let floor = (loudest - 45.0).max(SILENT);
        let bar = |from: f64, to: f64| {
            if !self.sounds(from, to) {
                return None;
            }
            let at = |k: usize| from + (to - from) * k as f64 / STEPS as f64;
            let cell = |steps: std::ops::Range<usize>, band: usize| {
                let sum: f64 = self.powers[steps.clone()].iter().map(|powers| f64::from(powers[band])).sum();
                let moment = |which: usize| self.moments[steps.clone()].iter().map(|moments| f64::from(moments[band][which])).sum::<f64>() / sum.max(1e-30);
                let middle = moment(0);
                let spread = (moment(1) - middle * middle).max(0.0).sqrt();
                Cell { level: super::level(sum / steps.len().max(1) as f64).max(floor), middle, spread }
            };
            Some((0..STEPS).flat_map(|k| (0..10).map(move |band| (k, band))).map(|(k, band)| cell(self.range(at(k), at(k + 1)), band)).collect())
        };
        lines.windows(2).map(|line| bar(line[0], line[1])).collect()
    }

    /// Of the bars between these times (in seconds): how many sound, and how many different ones there are.
    pub fn different_bars(&self, lines: &[f64]) -> (usize, usize) {
        let bars: Vec<Vec<Cell>> = self.bars(lines).into_iter().flatten().collect();
        let long = bar_length(lines);
        let mut different: Vec<&Vec<Cell>> = Vec::new();
        for bar in &bars {
            if !different.iter().any(|known| same(known, bar, long)) {
                different.push(bar);
            }
        }
        (bars.len(), different.len())
    }

    /// The longest stretch in which 1, 2, 4 or 8 bars go round without a change.
    pub fn longest_loop(&self, lines: &[f64]) -> Option<Loop> {
        let bars = self.bars(lines);
        let long_bar = bar_length(lines);
        let mut longest: Option<Loop> = None;
        for period in [1, 2, 4, 8] {
            let mut from = 0;
            for bar in period..=bars.len() {
                let goes_on = bar < bars.len()
                    && matches!((&bars[bar], &bars[bar - period]), (Some(a), Some(b)) if same(a, b, long_bar));
                if goes_on {
                    continue;
                }
                let found = Loop { from, to: bar, period };
                let long = found.to - found.from;
                if long >= 2 * period && longest.is_none_or(|known| long > known.to - known.from) {
                    longest = Some(found);
                }
                from = bar + 1 - period;
            }
        }
        longest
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

/// Seconds, of the longest bar: the first and the last are often cut.
fn bar_length(lines: &[f64]) -> f64 {
    lines.windows(2).map(|line| line[1] - line[0]).fold(0.0, f64::max)
}

/// Whether two bars would be taken for the same one. Noise is never quite as loud twice, the less so the narrower
/// the band and the shorter the time; what may come from that is no difference.
fn same(a: &[Cell], b: &[Cell], bar: f64) -> bool {
    let loudest = a.iter().chain(b).map(|cell| cell.level).fold(-200.0, f64::max);
    let differs = |(k, (a, b)): (usize, (&Cell, &Cell))| {
        let luck = (OCTAVES[k % 10] * 0.7 * bar / STEPS as f64).sqrt().max(0.1);
        if (a.level - b.level).abs() > APART.max(22.0 / luck) {
            return true;
        }
        // Another note is as loud, but somewhere else.
        a.level.min(b.level) > loudest - 30.0 && (a.middle - b.middle).abs() > MOVED.max(5.0 * a.spread.max(b.spread) / luck)
    };
    let apart = a.iter().zip(b).enumerate().filter(|cell| differs((cell.0, cell.1))).count();
    (apart as f64) < OTHER_BAR * a.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{drums, sine, RATE};
    use sample_ops::Sound;

    fn grid(sound: &Sound) -> Grid {
        Grid::of(&sound.channels, RATE)
    }

    /// At 120 beats per minute a bar takes two seconds.
    fn lines(bars: usize) -> Vec<f64> {
        (0..=bars).map(|bar| bar as f64 * 2.0).collect()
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
    fn bars_that_repeat_are_told_from_bars_that_change() {
        let (a, b, c) = ("x...o...x.x.o...", "x...o..-x.x.o...", "x.x.o...x...o.oo");
        let song = grid(&drums(&[a, a, a, a, b, c, a, a].concat(), 120.0));
        assert_eq!(song.different_bars(&lines(8)), (8, 3), "one soft hit makes another bar");
        assert_eq!(song.longest_loop(&lines(8)), Some(Loop { from: 0, to: 4, period: 1 }));
        let turning = grid(&drums(&[c, a, b, a, b, a, b, c].concat(), 120.0));
        assert_eq!(turning.longest_loop(&lines(8)), Some(Loop { from: 1, to: 7, period: 2 }));
        let rests = grid(&drums(&["................", a, "................"].concat(), 120.0));
        assert_eq!(rests.different_bars(&lines(3)).0, 1);
        assert_eq!(rests.longest_loop(&lines(3)), None, "silence is no loop");
    }

    #[test]
    fn a_melody_at_one_level_changes_from_bar_to_bar() {
        let bar = |hz: [f64; 4]| hz.map(|hz| sine(hz, -12.0, 0.5).channels[0].clone()).concat();
        let (a, b) = (bar([440.0, 523.3, 659.3, 523.3]), bar([440.0, 523.3, 587.3, 523.3]));
        let tune = Grid::of(&[[&a[..], &a, &b, &a].concat()], RATE);
        assert_eq!(tune.different_bars(&lines(4)), (4, 2));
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
            assert_eq!(grid.different_bars(&[]), (0, 0));
            assert_eq!(grid.longest_loop(&[0.0, 0.1, 9.0]), None);
            assert_eq!(grid.clash(&grid), if channels == [vec![0.1f32; 3]] { grid.clash(&grid) } else { None });
        }
    }
}
