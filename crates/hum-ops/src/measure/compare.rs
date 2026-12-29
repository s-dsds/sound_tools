//! What a stage adds to a sound: whatever is in the sound with it that an equaliser, however it moves, could not make of
//! the sound without it. New tones, that is: distortion, folded highs, noise.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use sample_ops::Sound;
use std::sync::Arc;

/// Name, and from and to in Hz.
pub const ADDED_BANDS: [(&str, f64, f64); 6] = [
    ("60-250 Hz", 60.0, 250.0),
    ("250-1k", 250.0, 1000.0),
    ("1-2k", 1000.0, 2000.0),
    ("2-5k", 2000.0, 5000.0),
    ("5-10k", 5000.0, 10_000.0),
    ("10-18k", 10_000.0, 18_000.0),
];
const WINDOW: usize = 2048;
/// Pieces that share one gain: about a third of a second. What changes faster counts as new.
const PIECES: usize = 16;
/// Bins that share one gain, at most: within a wide third octave an equaliser may be steep.
const NARROW: usize = 16;
/// The longest that one sound is looked for behind the other, in samples.
const FARTHEST: usize = 4096;
/// Samples that are looked at to find out how late one sound is.
const LOOK: usize = 1 << 16;
/// Third octaves up to 18 kHz, from 60 Hz.
const THIRDS: usize = 25;
/// A band this far below the whole sound is not heard, whatever is in it.
const UNHEARD: f64 = 70.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    /// New sound against all that is in the band, in dB. None for a band with nothing in it.
    pub bands: [Option<f64>; 6],
    /// All that is new against the whole sound.
    pub all: f64,
}

impl Added {
    /// None if there is too little of the sounds. `with` may be a little later or earlier than `without`.
    pub fn of(with: &Sound, without: &Sound) -> Option<Self> {
        let sides = with.channels.len().min(without.channels.len());
        if sides == 0 || with.sample_rate != without.sample_rate {
            return None;
        }
        let late = lateness(with, without);
        let (whole, part) = (late.floor() as i64, late - late.floor());
        let hop = WINDOW / 2;
        let frames = with.frames().min(without.frames());
        let groups = frames.saturating_sub(WINDOW) / hop / PIECES;
        if groups == 0 {
            return None;
        }
        let mut fft = Pair::new(part);
        let step = with.sample_rate / WINDOW as f64;
        let edge = |third: usize| ((60.0 * 2f64.powf(third as f64 / 3.0) / step).ceil() as usize).min(WINDOW / 2);
        let thirds: Vec<_> = (0..THIRDS).map(|third| (60.0 * 2f64.powf((third as f64 + 0.5) / 3.0), edge(third)..edge(third + 1))).collect();
        let (mut new, mut all) = ([0.0; 6], [0.0; 6]);
        for (a, b) in with.channels.iter().zip(&without.channels) {
            for group in 0..groups {
                let pieces: Vec<_> = (0..PIECES).map(|piece| fft.run(a, b, ((group * PIECES + piece) * hop) as i64, whole)).collect();
                for (hz, bins) in &thirds {
                    let Some(band) = ADDED_BANDS.iter().position(|(_, from, to)| (*from..*to).contains(hz)) else { continue };
                    for from in bins.clone().step_by(NARROW) {
                        let bins = from..(from + NARROW).min(bins.end);
                        let pairs = || pieces.iter().flat_map(|piece| &piece[bins.clone()]);
                        let (both, own) = pairs().fold((Complex::default(), 0.0), |(both, own), (a, b)| (both + a * b.conj(), own + b.norm_sqr()));
                        let gain = both / (own + 1e-20);
                        new[band] += pairs().map(|(a, b)| (a - gain * b).norm_sqr()).sum::<f64>();
                        all[band] += pairs().map(|(a, _)| a.norm_sqr()).sum::<f64>();
                    }
                }
            }
        }
        let (total, share) = (all.iter().sum::<f64>(), |new: f64, all: f64| 10.0 * (new / all.max(1e-30)).max(1e-15).log10());
        let heard = |band: usize| all[band] > total * 10f64.powf(-UNHEARD / 10.0) && total > 0.0;
        let bands = std::array::from_fn(|band| heard(band).then(|| share(new[band], all[band])));
        (total > 0.0).then(|| Self { bands, all: share(new.iter().sum(), total) })
    }

    /// The band with the largest share of new sound.
    pub fn most(&self) -> Option<(&'static str, f64)> {
        let bands = ADDED_BANDS.iter().zip(self.bands).filter_map(|(band, share)| Some((band.0, share?)));
        bands.max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// `60-250 Hz -18 | 250-1k -15 | ... dB, in all -16 dB`
    pub fn words(&self) -> String {
        let show = |share: Option<f64>| match share {
            None => "-".to_owned(),
            Some(share) if share < -90.0 => "none".to_owned(),
            Some(share) => format!("{:.0}", share.round() + 0.0),
        };
        let bands: Vec<_> = ADDED_BANDS.iter().zip(self.bands).map(|(band, share)| format!("{} {}", band.0, show(share))).collect();
        format!("{} dB, in all {}", bands.join(" | "), show(Some(self.all)))
    }
}

/// Two sounds through one transform.
struct Pair {
    fft: Arc<dyn Fft<f64>>,
    window: Vec<f64>,
    /// Turns the second sound so that it is later by a part of a sample.
    turns: Vec<Complex<f64>>,
}

impl Pair {
    fn new(part: f64) -> Self {
        let turn = std::f64::consts::TAU / WINDOW as f64;
        Self {
            fft: FftPlanner::new().plan_fft_forward(WINDOW),
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * (turn * i as f64).cos()).collect(),
            turns: (0..WINDOW / 2).map(|k| Complex::from_polar(1.0, -turn * k as f64 * part)).collect(),
        }
    }

    fn run(&mut self, a: &[f32], b: &[f32], at: i64, late: i64) -> Vec<(Complex<f64>, Complex<f64>)> {
        let of = |x: &[f32], i: i64| usize::try_from(i).ok().and_then(|i| x.get(i)).filter(|v| v.is_finite()).map_or(0.0, |v| f64::from(*v));
        let mut both: Vec<_> = (at..).zip(&self.window).map(|(i, w)| Complex::new(of(a, i) * w, of(b, i - late) * w)).collect();
        self.fft.process(&mut both);
        let pair = |k: usize| {
            let (x, y) = (both[k], both[(WINDOW - k) % WINDOW].conj());
            ((x + y) * 0.5, (x - y) * Complex::new(0.0, -0.5) * self.turns[k])
        };
        (0..WINDOW / 2).map(pair).collect()
    }
}

/// By how many samples the first sound is later than the second, from their loudest stretch.
fn lateness(a: &Sound, b: &Sound) -> f64 {
    let frames = a.frames().min(b.frames());
    let length = frames.min(LOOK);
    let power = |from: usize| a.channels.iter().flat_map(|x| &x[from..from + length]).step_by(7).map(|v| f64::from(*v).powi(2)).sum::<f64>();
    let from = (0..=frames - length).step_by(LOOK / 2).max_by(|x, y| power(*x).total_cmp(&power(*y))).unwrap_or(0);
    let n = (length + FARTHEST).next_power_of_two().max(2);
    let mut planner = FftPlanner::<f64>::new();
    let mut wave = vec![Complex::default(); n];
    for (i, out) in wave.iter_mut().enumerate().take(length) {
        let sum = |x: &Sound| x.channels.iter().map(|side| f64::from(side[from + i])).filter(|v| v.is_finite()).sum::<f64>();
        *out = Complex::new(sum(a), sum(b));
    }
    planner.plan_fft_forward(n).process(&mut wave);
    let mut like: Vec<Complex<f64>> = (0..n)
        .map(|k| {
            let (x, y) = (wave[k], wave[(n - k) % n].conj());
            // The highs say more exactly when something is than the lows.
            (x + y) * ((x - y) * Complex::new(0.0, -1.0)).conj() * k.min(n - k) as f64
        })
        .collect();
    planner.plan_fft_inverse(n).process(&mut like);
    let at = |lag: i64| like[lag.rem_euclid(n as i64) as usize].re;
    let far = FARTHEST.min(n / 2 - 1) as i64;
    let best = (-far..=far).max_by(|x, y| at(*x).abs().total_cmp(&at(*y).abs())).unwrap_or(0);
    let (left, middle, right) = (at(best - 1), at(best), at(best + 1));
    let bend = left - 2.0 * middle + right;
    let part = if bend.abs() > 1e-12 * middle.abs() { (0.5 * (left - right) / bend).clamp(-0.5, 0.5) } else { 0.0 };
    // The top of the parabola is not that exact: what is a hair off a sample is on it.
    if part.abs() < 0.02 { best as f64 } else { best as f64 + part }
}

#[cfg(test)]
mod tests {
    use super::super::tilt::tests::noise;
    use super::*;
    use crate::pool::stage::{sine, RATE};

    fn map(sound: &Sound, change: impl Fn(f32) -> f32) -> Sound {
        Sound::new(sound.channels.iter().map(|side| side.iter().map(|v| change(*v)).collect()).collect(), RATE)
    }

    #[test]
    fn another_gain_a_delay_and_an_equaliser_add_nothing_and_a_bent_wave_does() {
        let plain = Sound::new(noise(-4.0, 5.0), RATE);
        assert!(Added::of(&plain, &plain).unwrap().all < -90.0);
        assert!(Added::of(&map(&plain, |v| -0.3 * v), &plain).unwrap().all < -90.0);
        let mut late = plain.clone();
        late.channels.iter_mut().for_each(|side| side.splice(0..0, [0.0; 137]).for_each(drop));
        let added = Added::of(&late, &plain).unwrap();
        assert!(added.all < -60.0, "{added:?}");
        // Half a sample later, and a little duller: the mean of two neighbours.
        let mut mean = plain.clone();
        mean.channels.iter_mut().zip(&plain.channels).for_each(|(out, x)| (1..x.len()).for_each(|i| out[i] = 0.5 * (x[i] + x[i - 1])));
        let added = Added::of(&mean, &plain).unwrap();
        assert!(added.all < -45.0 && added.bands[..5].iter().all(|band| band.unwrap() < -28.0), "{added:?}");
        let bent = Added::of(&map(&plain, |v| (8.0 * v).tanh()), &plain).unwrap();
        assert!(bent.all > -20.0 && bent.most().unwrap().1 > -15.0, "{bent:?}");
    }

    #[test]
    fn the_third_harmonic_of_a_tone_is_read_as_what_it_is() {
        let tone = sine(1000.0, -6.0, 4.0);
        for (third, shown) in [(0.1, "in all -20"), (0.01, "in all -40")] {
            // cos 3x is 4 cos^3 x - 3 cos x, and the same for the sine but for a sign.
            let bent = map(&tone, |v| { let x = f64::from(v) * 10f64.powf(0.3); (0.5 * (x + third * (3.0 * x - 4.0 * x.powi(3)))) as f32 });
            let added = Added::of(&bent, &tone).unwrap();
            assert!(added.words().ends_with(shown), "{}", added.words());
            assert_eq!(added.most().map(|band| band.0), Some("2-5k"));
            assert_eq!(added.bands[0], None, "nothing is in the bass");
        }
    }

    #[test]
    fn too_little_sound_and_nonsense_do_no_harm() {
        for channels in [vec![], vec![vec![]], vec![vec![0.5]; 2], vec![vec![f32::NAN; 40_000]; 2], vec![vec![0.0; 40_000]; 2]] {
            let sound = Sound::new(channels, RATE);
            assert_eq!(Added::of(&sound, &sound), None);
        }
    }
}
