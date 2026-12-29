//! What a stage adds to a sound: whatever is in the sound with it that a filter and a slow gain could not make of the sound
//! without it. New tones, that is: distortion, folded highs, noise.
//!
//! In two steps. First one filter for all of the sound, fine enough to follow how a split into bands turns the phase: see
//! [`line`]. Then, in short pieces, a gain for each narrow band that may move slowly.

mod line;

use line::Line;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use sample_ops::Sound;
use std::ops::Range;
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
/// Pieces that share one gain, which may grow or fall evenly: about a third of a second. What changes faster counts as new.
const PIECES: usize = 16;
/// The filter has the level already, so no gain is far from 1. One this high makes a sound of what is only the rounding of
/// numbers.
const HIGHEST: f64 = 8.0;
/// Bins that share one gain, at most: within a wide third octave a band that is held may end.
const NARROW: usize = 16;
/// The filter is learned in rounds: each one from what the rounds before left over.
const STEPS: usize = 16;
/// At most so many more, now with gains that move beside it.
const MORE: usize = 14;
const MORE_STEPS: usize = 2;
/// If a round leaves more than this of what was new in every band, it was the last.
const SETTLED: f64 = 0.95;
/// So little of a band is nothing: -90 dB.
const NOTHING: f64 = 1e-9;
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
        let frames = with.frames().min(without.frames());
        if groups(frames) == 0 {
            return None;
        }
        let mut line = Line::new(&with.channels, &without.channels, frames, lateness(with, without));
        let gains = |line: &Line| Gains::of(&with.channels, line.made(), line.counts(), with.sample_rate);
        let plain = gains(&line);
        // Whatever a filter and a gain did make in one of the rounds is not new.
        let (mut new, all) = (plain.new, plain.all);
        // From two sides: as if no gain moved, and as if the filter were a mere gain.
        for (aim, from) in [(with.channels.clone(), 0..frames), (plain.aim(&with.channels), plain.covered())] {
            line.forget();
            line.learn(&aim, from, STEPS);
            for round in 0..=MORE {
                let found = gains(&line);
                let is_done = round > 0 && (0..6).all(|band| found.new[band] >= new[band] * SETTLED);
                new = std::array::from_fn(|band| new[band].min(found.new[band]));
                if is_done || round == MORE || (0..6).all(|band| new[band] <= all[band] * NOTHING) {
                    break;
                }
                line.learn(&found.aim(&with.channels), found.covered(), MORE_STEPS);
            }
        }
        let (total, share) = (all.iter().sum::<f64>(), |new: f64, all: f64| 10.0 * (new / all.max(1e-30)).max(1e-15).log10());
        let heard = |band: usize| all[band] > total * 10f64.powf(-UNHEARD / 10.0) && total > 0.0;
        let bands = std::array::from_fn(|band| heard(band).then(|| share(new[band], all[band])));
        (total > 0.0).then(|| Self { bands, all: share(new.iter().sum(), total) })
    }

    /// The band with the largest share of new sound, in whole decibels: of several the lowest.
    pub fn most(&self) -> Option<(&'static str, f64)> {
        let bands = ADDED_BANDS.iter().zip(self.bands).filter_map(|(band, share)| Some((band.0, share?)));
        bands.rev().max_by(|a, b| a.1.round().total_cmp(&b.1.round()))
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

/// What a gain is made of: its middle, how it leans over the pieces, how it leans over the bins.
type Gain = [Complex<f64>; 3];

/// The slow gains that make of a filtered sound what comes nearest to the sound that it is to be.
struct Gains {
    made: Vec<Vec<f32>>,
    counts: Range<usize>,
    bands: Vec<(Option<usize>, Range<usize>)>,
    /// For each side, group of pieces and group of bins, one behind the other.
    gains: Vec<Gain>,
    /// The power of what is new, and of all there is.
    new: [f64; 6],
    all: [f64; 6],
}

impl Gains {
    fn of(with: &[Vec<f32>], made: Vec<Vec<f32>>, counts: Range<usize>, sample_rate: f64) -> Self {
        // Of a very short sound the ends count too.
        let counts = if groups(counts.len()) > 0 { counts } else { 0..made.first().map_or(0, Vec::len) };
        let bands = bands(sample_rate / WINDOW as f64);
        let mut fit = Self { made, counts, bands, gains: Vec::new(), new: [0.0; 6], all: [0.0; 6] };
        let stft = Stft::new();
        for (with, made) in with.iter().zip(&fit.made) {
            for group in 0..groups(fit.counts.len()) {
                let pieces: Vec<_> = (0..PIECES).map(|piece| stft.there(with, made, fit.counts.start + place(group, piece))).collect();
                for (band, bins) in &fit.bands {
                    let gain = Found::of(&pieces, bins.clone());
                    fit.gains.push(gain.gain);
                    if let Some(band) = *band {
                        fit.new[band] += gain.new;
                        fit.all[band] += gain.all;
                    }
                }
            }
        }
        fit
    }

    /// The samples for which there are gains.
    fn covered(&self) -> Range<usize> {
        self.counts.start..self.counts.start + place(groups(self.counts.len()), 0)
    }

    /// What the filter is to make: the sound without what a gain makes by moving. Where it stands still the filter can do it.
    fn aim(&self, with: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let (stft, width, groups) = (Stft::new(), self.bands.len(), groups(self.counts.len()));
        let mut aim = with.to_vec();
        for (side, ((with, made), aim)) in with.iter().zip(&self.made).zip(&mut aim).enumerate() {
            let gains = &self.gains[side * groups * width..][..groups * width];
            let mean = |band: usize| {
                let sum = gains.iter().skip(band).step_by(width).fold([Complex::default(); 3], |sum, gain| [0, 1, 2].map(|i| sum[i] + gain[i]));
                sum.map(|v| v / groups as f64)
            };
            let still: Vec<Gain> = (0..width).map(mean).collect();
            for group in 0..groups {
                let at = |piece: usize| self.counts.start + place(group, piece);
                let mut pieces: Vec<_> = (0..PIECES).map(|piece| stft.there(with, made, at(piece))).collect();
                for (nr, (_, bins)) in self.bands.iter().enumerate() {
                    let (gain, still) = (gains[group * width + nr], still[nr]);
                    let moving = [gain[0] - still[0], gain[1], gain[2] - still[2]];
                    for (piece, pairs) in pieces.iter_mut().enumerate() {
                        for (bin, (a, b)) in pairs[bins.clone()].iter_mut().enumerate() {
                            let leans = leans(piece, bin, bins.len());
                            *a = moving.iter().zip(leans).map(|(gain, lean)| gain * lean).sum::<Complex<f64>>() * *b;
                        }
                    }
                }
                for (nr, two) in pieces.chunks(2).enumerate() {
                    stft.back(two, |i, first, second| {
                        for (piece, v) in [(2 * nr, first), (2 * nr + 1, second)] {
                            if let Some(aim) = aim.get_mut(at(piece) + i) {
                                *aim -= v as f32;
                            }
                        }
                    });
                }
            }
        }
        aim
    }
}

/// Where a piece begins, from the first one.
fn place(group: usize, piece: usize) -> usize {
    (group * PIECES + piece) * (WINDOW / 2)
}

/// How many groups of pieces fit into so many samples.
fn groups(frames: usize) -> usize {
    frames.saturating_sub(WINDOW) / (WINDOW / 2) / PIECES
}

/// All bins, in groups that share a gain, with the band that they count for.
fn bands(step: f64) -> Vec<(Option<usize>, Range<usize>)> {
    let edge = |third: usize| ((60.0 * 2f64.powf(third as f64 / 3.0) / step).ceil() as usize).min(WINDOW / 2);
    let band = |third: usize| {
        let hz = 60.0 * 2f64.powf((third as f64 + 0.5) / 3.0);
        ADDED_BANDS.iter().position(|(_, from, to)| (*from..*to).contains(&hz))
    };
    let thirds = (0..THIRDS).map(|third| (band(third), edge(third)..edge(third + 1)));
    let all = std::iter::once((None, 0..edge(0))).chain(thirds).chain([(None, edge(THIRDS)..WINDOW / 2)]);
    all.flat_map(|(band, bins)| bins.clone().step_by(NARROW).map(move |from| (band, from..(from + NARROW).min(bins.end)))).collect()
}

/// The spectra of a piece of the sound with the stage, and of what a filter made of the one without.
type Pairs = Vec<(Complex<f64>, Complex<f64>)>;

/// How far a piece and a bin are from the middle of theirs, from -1 to 1.
fn leans(piece: usize, bin: usize, bins: usize) -> [f64; 3] {
    let middle = |i: usize, of: usize| (2 * i + 1) as f64 / of as f64 - 1.0;
    [1.0, middle(piece, PIECES), middle(bin, bins)]
}

struct Found {
    gain: Gain,
    new: f64,
    all: f64,
}

impl Found {
    /// The gain that makes of the second sounds in these bins what comes nearest to the first ones, by least squares.
    fn of(pieces: &[Pairs], bins: Range<usize>) -> Self {
        let (width, parts) = (bins.len(), if bins.len() >= 4 { 3 } else { 2 });
        let (mut all, mut gain, mut own) = (0.0, Gain::default(), [[0.0; 3]; 3]);
        for (piece, pairs) in pieces.iter().enumerate() {
            for (bin, (a, b)) in pairs[bins.clone()].iter().enumerate() {
                let (lean, both, square) = (leans(piece, bin, width), a * b.conj(), b.norm_sqr());
                all += a.norm_sqr();
                for i in 0..parts {
                    gain[i] += both * lean[i];
                    (0..=i).for_each(|j| own[i][j] += square * lean[i] * lean[j]);
                }
            }
        }
        // Cholesky, there and back.
        for i in 0..parts {
            let whole = own[i][i];
            for j in 0..=i {
                let rest = own[i][j] - (0..j).map(|k| own[i][k] * own[j][k]).sum::<f64>();
                own[i][j] = if i > j { rest * own[j][j] } else if rest > 1e-9 * whole { rest.sqrt().recip() } else { 0.0 };
            }
            gain[i] = (gain[i] - (0..i).map(|j| gain[j] * own[i][j]).sum::<Complex<f64>>()) * own[i][i];
        }
        for i in (0..parts).rev() {
            gain[i] = (gain[i] - (i + 1..parts).map(|j| gain[j] * own[j][i]).sum::<Complex<f64>>()) * own[i][i];
        }
        if gain[0].norm() > HIGHEST {
            gain = Gain::default();
        }
        let mut new = 0.0;
        for (piece, pairs) in pieces.iter().enumerate() {
            for (bin, (a, b)) in pairs[bins.clone()].iter().enumerate() {
                let lean = leans(piece, bin, width);
                new += (a - (0..parts).map(|i| gain[i] * lean[i]).sum::<Complex<f64>>() * b).norm_sqr();
            }
        }
        // The free numbers of the gain explain a little of any noise. Neighbours in time and among the bins are not wholly
        // others. Of many bins it is too little to matter.
        let others = PIECES as f64 / 1.055 * (1.0 + (width - 1) as f64 / 1.94);
        let free = if width < NARROW / 2 { parts as f64 } else { 0.0 };
        Self { gain, new: new / (1.0 - free / others), all }
    }
}

/// Short spectra of two sounds at a time, and back.
struct Stft {
    there: Arc<dyn Fft<f64>>,
    back: Arc<dyn Fft<f64>>,
    window: Vec<f64>,
}

impl Stft {
    fn new() -> Self {
        let (turn, mut planner) = (std::f64::consts::TAU / WINDOW as f64, FftPlanner::new());
        let window = (0..WINDOW).map(|i| 0.5 - 0.5 * (turn * i as f64).cos()).collect();
        Self { there: planner.plan_fft_forward(WINDOW), back: planner.plan_fft_inverse(WINDOW), window }
    }

    fn there(&self, a: &[f32], b: &[f32], at: usize) -> Pairs {
        let of = |x: &[f32], i: usize| x.get(i).filter(|v| v.is_finite()).map_or(0.0, |v| f64::from(*v));
        let mut both: Vec<_> = (at..).zip(&self.window).map(|(i, w)| Complex::new(of(a, i) * w, of(b, i) * w)).collect();
        self.there.process(&mut both);
        (0..WINDOW / 2).map(|k| line::apart(&both, k)).collect()
    }

    /// The first sounds of two pieces. The windows of pieces that follow each other add up to 1.
    fn back(&self, two: &[Pairs], mut put: impl FnMut(usize, f64, f64)) {
        let of = |nr: usize, k: usize| two.get(nr).map_or(Complex::default(), |pairs| pairs[k].0 / WINDOW as f64);
        let mut wave = vec![Complex::default(); WINDOW];
        for k in 1..WINDOW / 2 {
            let (a, b) = (of(0, k), of(1, k) * Complex::i());
            wave[k] = a + b;
            wave[WINDOW - k] = a.conj() - b.conj();
        }
        self.back.process(&mut wave);
        wave.iter().enumerate().for_each(|(i, v)| put(i, v.re, v.im));
    }
}

/// By about how many samples the first sound is later than the second, from their loudest stretch. The filter does the rest.
fn lateness(a: &Sound, b: &Sound) -> i64 {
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
    (-far..=far).max_by(|x, y| at(*x).abs().total_cmp(&at(*y).abs())).unwrap_or(0)
}

#[cfg(test)]
mod tests;
