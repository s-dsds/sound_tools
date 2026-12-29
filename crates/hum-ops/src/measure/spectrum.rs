//! What a sound is made of: bands, partials, and how alike its two sides are.

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

/// Name, and from and to in Hz.
pub const BANDS: [(&str, f64, f64); 5] = [
    ("sub 20-60 Hz", 20.0, 60.0),
    ("bass 60-250", 60.0, 250.0),
    ("low mid 250-1k", 250.0, 1000.0),
    ("high mid 1-4k", 1000.0, 4000.0),
    ("high 4-20k", 4000.0, 20_000.0),
];

/// Pieces this far below the mean of the others are pauses: they do not make a sound quieter than it is.
const GATE: f64 = -20.0;
const SILENCE: f64 = -90.0;

/// The mean power of a sound at each frequency while it sounds.
#[derive(Clone, Debug, Default)]
pub struct Spectrum {
    /// Hz between two values.
    step: f64,
    left: Vec<f64>,
    right: Vec<f64>,
    /// How much both sides go together at each frequency.
    both: Vec<f64>,
}

/// A tone in a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partial {
    pub hz: f64,
    /// dB, where a sine at full scale is 0.
    pub level: f64,
}

struct Piece {
    left: Vec<f64>,
    right: Vec<f64>,
    both: Vec<f64>,
    power: f64,
}

impl Spectrum {
    /// A mono sound counts as the same on both sides.
    pub fn of(channels: &[Vec<f32>], sample_rate: f64) -> Self {
        let Some(left) = channels.first() else { return Self::default() };
        let right = channels.get(1).unwrap_or(left);
        let frames = left.len().min(right.len());
        if frames == 0 || !(sample_rate > 0.0) {
            return Self::default();
        }
        // About 0.7 s: fine enough to tell the notes of a bass apart.
        let n = ((sample_rate * 0.5) as usize).next_power_of_two().clamp(1024, 1 << 17);
        let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
        let mut buffer = vec![Complex::default(); n];
        let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        let short = frames < n;
        let window: Vec<f32> = if short { edges(frames, sample_rate) } else { hann(n) };
        // A quarter of the window from piece to piece, from before the start to beyond the end: every sample counts alike.
        let hop = n / 4;
        let starts: Vec<isize> = if short { vec![0] } else { (1..(frames + n).div_ceil(hop)).map(|k| (k * hop) as isize - n as isize).collect() };
        let mut pieces: Vec<(f64, usize)> = Vec::new();
        let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
        let power_at = |start: isize| {
            let range = start.max(0) as usize..((start + n as isize).max(0) as usize).min(frames);
            let sum: f64 = range.clone().map(|i| f64::from(clean(left[i])).powi(2) + f64::from(clean(right[i])).powi(2)).sum();
            sum / 2.0 / range.len().max(1) as f64
        };
        for (k, start) in starts.iter().enumerate() {
            pieces.push((power_at(*start), k));
        }
        let sounding: Vec<f64> = pieces.iter().map(|piece| piece.0).filter(|power| super::level(*power) > SILENCE).collect();
        if sounding.is_empty() {
            return Self { step: sample_rate / n as f64, left: vec![0.0; n / 2], right: vec![0.0; n / 2], both: vec![0.0; n / 2] };
        }
        let gate = sounding.iter().sum::<f64>() / sounding.len() as f64 * 10f64.powf(GATE / 10.0);
        let mut sum = Piece { left: vec![0.0; n / 2], right: vec![0.0; n / 2], both: vec![0.0; n / 2], power: 0.0 };
        let mut inside = 0usize;
        for start in pieces.iter().filter(|piece| piece.0 >= gate && piece.0 > 0.0).map(|piece| starts[piece.1]) {
            for (i, out) in buffer.iter_mut().enumerate() {
                let at = start + i as isize;
                let w = window.get(i).copied().unwrap_or(0.0);
                *out = match usize::try_from(at) {
                    Ok(at) if at < frames => {
                        inside += 1;
                        sum.power += f64::from(w * w) * (f64::from(clean(left[at])).powi(2) + f64::from(clean(right[at])).powi(2));
                        Complex::new(clean(left[at]) * w, clean(right[at]) * w)
                    }
                    _ => Complex::default(),
                };
            }
            fft.process_with_scratch(&mut buffer, &mut scratch);
            // Both sides came out of one transform: the left is its even part, the right its odd one.
            for k in 1..n / 2 {
                let (a, b) = (buffer[k], buffer[n - k].conj());
                let (l, r) = ((a + b) * 0.5, (a - b) * Complex::new(0.0, -0.5));
                sum.left[k] += f64::from(l.norm_sqr());
                sum.right[k] += f64::from(r.norm_sqr());
                sum.both[k] += f64::from(l.re * r.re + l.im * r.im);
            }
        }
        // Scaled so that all of it is the mean square of the sound where it was looked at.
        let mean_window = window.iter().map(|w| f64::from(*w).powi(2)).sum::<f64>() / window.len().max(1) as f64;
        let mean_square = sum.power / (inside.max(1) as f64 * mean_window);
        let total: f64 = sum.left.iter().chain(&sum.right).sum();
        let scale = if total > 0.0 { mean_square / total } else { 0.0 };
        let scaled = |values: Vec<f64>| values.into_iter().map(|v| v * scale).collect();
        Self { step: sample_rate / n as f64, left: scaled(sum.left), right: scaled(sum.right), both: scaled(sum.both) }
    }

    fn bins(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let bin = |hz: f64| ((hz / self.step.max(1e-9)).round() as usize).min(self.left.len());
        bin(from)..bin(to).max(bin(from))
    }

    /// Mean power of the two sides between two frequencies.
    pub fn power(&self, from: f64, to: f64) -> f64 {
        let bins = self.bins(from, to);
        (self.left[bins.clone()].iter().sum::<f64>() + self.right[bins].iter().sum::<f64>()) / 2.0
    }

    /// The same for narrow bands: values at the edges count for the part that is inside.
    pub fn density_power(&self, from: f64, to: f64) -> f64 {
        let (from, to) = (from / self.step.max(1e-9) + 0.5, to / self.step.max(1e-9) + 0.5);
        let bins = (from as usize).min(self.left.len())..(to.ceil() as usize).min(self.left.len());
        let share = |k: usize| ((k + 1) as f64).min(to) - (k as f64).max(from);
        bins.map(|k| share(k).max(0.0) * (self.left[k] + self.right[k]) / 2.0).sum()
    }

    /// How much of the sound between two frequencies is what the two sides do not have in common, 0 to 1. Two sides that
    /// have nothing to do with each other have a half.
    pub fn side_share(&self, from: f64, to: f64) -> Option<f64> {
        let bins = self.bins(from, to);
        let sum = |values: &[f64]| values[bins.clone()].iter().sum::<f64>();
        let all = sum(&self.left) + sum(&self.right);
        (super::level(all) > SILENCE).then(|| ((all - 2.0 * sum(&self.both)) / (2.0 * all)).clamp(0.0, 1.0))
    }

    /// The level of each of [`BANDS`], in dB.
    pub fn bands(&self) -> [f64; 5] {
        BANDS.map(|(_, from, to)| super::level(self.power(from, to)))
    }

    /// 1: both sides are the same. 0: they have nothing to do with each other. -1: one is the other upside down, and
    /// nothing is left in mono. None if one side is silent there.
    pub fn correlation(&self, from: f64, to: f64) -> Option<f64> {
        let bins = self.bins(from, to);
        let sum = |values: &[f64]| values[bins.clone()].iter().sum::<f64>();
        let (left, right) = (sum(&self.left), sum(&self.right));
        let quiet = |power: f64| super::level(power) < SILENCE;
        if quiet(left) || quiet(right) {
            return None;
        }
        Some((sum(&self.both) / (left * right).sqrt()).clamp(-1.0, 1.0))
    }

    /// The strongest tones, the strongest first; each at least 30 dB below the first and a third of a tone apart.
    pub fn partials(&self, count: usize) -> Vec<Partial> {
        let power: Vec<f64> = self.left.iter().zip(&self.right).map(|(l, r)| (l + r) / 2.0).collect();
        let first = (20.0 / self.step.max(1e-9)).ceil() as usize;
        let mut found: Vec<Partial> = Vec::new();
        for k in first.max(2)..power.len().saturating_sub(2) {
            let v = power[k];
            if v <= 1e-12 || power[k - 1] > v || power[k + 1] >= v || power[k - 2] > v || power[k + 2] >= v {
                continue;
            }
            // The top of the parabola through the three highest values, in dB.
            let log = |v: f64| v.max(1e-20).ln();
            let (a, b, c) = (log(power[k - 1]), log(v), log(power[k + 1]));
            let bend = a - 2.0 * b + c;
            let shift = if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            let tone: f64 = power[k - 2..=k + 2].iter().sum();
            found.push(Partial { hz: (k as f64 + shift) * self.step, level: super::level(tone) });
        }
        found.sort_by(|a, b| b.level.total_cmp(&a.level));
        let mut kept: Vec<Partial> = Vec::new();
        for partial in found {
            let far = kept.iter().all(|other| (12.0 * (partial.hz / other.hz).log2()).abs() > 0.7);
            let loud = kept.first().is_none_or(|first| partial.level > first.level - 30.0);
            if kept.len() < count && far && loud {
                kept.push(partial);
            }
        }
        kept
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()) as f32).collect()
}

/// For a sound shorter than the window: all of it, with only its very ends rounded off. The start of a hit is most
/// of what there is to hear.
fn edges(frames: usize, sample_rate: f64) -> Vec<f32> {
    let (start, end) = (0.0005 * sample_rate, 0.005 * sample_rate);
    let ramp = |x: f64| (0.5 - 0.5 * (std::f64::consts::PI * x.clamp(0.0, 1.0)).cos()) as f32;
    (0..frames).map(|i| ramp((i as f64 + 1.0) / start) * ramp((frames - i) as f64 / end)).collect()
}

/// The nearest note with how far off it is, if that is worth a word: `A-2`, `A-2 +35c`. C-5 is middle C.
pub fn note_name(hz: f64) -> String {
    let key = 69.0 + 12.0 * (hz.max(1e-3) / 440.0).log2();
    if !(-0.5..119.5).contains(&key) {
        return "beyond the notes".to_owned();
    }
    let note = hum_song::Note::Key(key.round() as u8);
    let cents = ((key - key.round()) * 100.0).round();
    if cents.abs() < 10.0 { note.to_string() } else { format!("{note} {cents:+}c") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{drums, sine, RATE};

    #[track_caller]
    fn near(got: f64, want: f64, within: f64) {
        assert!((got - want).abs() <= within, "{got} instead of {want}");
    }

    fn noise(frames: usize, seed: u32) -> Vec<f32> {
        let mut seed = seed;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (f64::from(seed as i32) / 2_147_483_648.0) as f32
        };
        (0..frames).map(|_| next()).collect()
    }

    #[test]
    fn a_tone_reads_its_level_in_its_band_and_nothing_in_the_others() {
        for (hz, band) in [(40.0, 0), (110.0, 1), (440.0, 2), (2000.0, 3), (8000.0, 4)] {
            let bands = Spectrum::of(&sine(hz, -20.0, 3.0).channels, RATE).bands();
            near(bands[band], -20.0, 0.1);
            assert!((0..5).all(|other| other == band || bands[other] < -50.0), "{hz}: {bands:?}");
        }
    }

    #[test]
    fn pink_noise_has_as_much_in_every_octave() {
        // White noise through poles and zeros a factor of 4 apart falls by 3 dB per octave.
        let mut wave: Vec<f64> = noise(20 * 48_000, 7).into_iter().map(f64::from).collect();
        for k in 0..6 {
            let hz = 5.0 * 4f64.powi(k);
            let at = |hz: f64| (-std::f64::consts::TAU * hz / RATE).exp();
            let (pole, zero) = (at(hz), at(hz * 2.0));
            let (mut x1, mut y1) = (0.0, 0.0);
            wave.iter_mut().for_each(|v| {
                let y = *v - zero * x1 + pole * y1;
                (x1, y1) = (*v, y);
                *v = y * 0.8;
            });
        }
        let spectrum = Spectrum::of(&[wave.iter().map(|v| (*v * 0.02) as f32).collect()], RATE);
        let octaves: Vec<f64> = (0..8).map(|k| 40.0 * 2f64.powi(k)).map(|hz| super::super::level(spectrum.power(hz, 2.0 * hz))).collect();
        let mean = octaves.iter().sum::<f64>() / 8.0;
        assert!(octaves.iter().all(|octave| (octave - mean).abs() < 1.5), "{octaves:?}");
    }

    #[test]
    fn pauses_do_not_make_a_sound_quieter() {
        let mut sound = sine(440.0, -20.0, 5.0);
        sound.channels.iter_mut().for_each(|channel| channel.resize(channel.len() * 6, 0.0));
        near(Spectrum::of(&sound.channels, RATE).bands()[2], -20.0, 1.0);
    }

    #[test]
    fn the_strongest_partials_are_found_with_their_notes() {
        let (low, high) = (sine(110.0, -12.0, 2.0), sine(445.0, -18.0, 2.0));
        let wave: Vec<f32> = low.channels[0].iter().zip(&high.channels[0]).map(|(a, b)| a + b).collect();
        let partials = Spectrum::of(&[wave], RATE).partials(4);
        assert_eq!(partials.len(), 2, "{partials:?}");
        near(partials[0].hz, 110.0, 0.1);
        near(partials[0].level, -12.0, 0.2);
        near(partials[1].hz, 445.0, 0.1);
        near(partials[1].level, -18.0, 0.2);
        assert_eq!((note_name(partials[0].hz), note_name(partials[1].hz)), ("A-3".into(), "A-5 +20c".into()));
        assert_eq!(note_name(36.71), "D-2", "middle C is C-5");
    }

    #[test]
    fn a_short_hit_keeps_its_attack() {
        let hit = drums("-", 120.0);
        let short = Spectrum::of(&hit.channels, RATE).bands();
        assert!(short[4] > short[1] + 6.0, "a bright hit is bright: {short:?}");
        assert!(Spectrum::of(&drums("x", 120.0).channels, RATE).bands()[1] > -20.0);
    }

    #[test]
    fn correlation_tells_mono_from_wide_and_from_upside_down() {
        let (a, b) = (noise(96_000, 1), noise(96_000, 99));
        let upside: Vec<f32> = a.iter().map(|v| -v).collect();
        let of = |l: &Vec<f32>, r: &Vec<f32>| Spectrum::of(&[l.clone(), r.clone()], RATE).correlation(20.0, 20_000.0);
        near(of(&a, &a).unwrap(), 1.0, 1e-3);
        near(of(&a, &b).unwrap(), 0.0, 0.05);
        near(of(&a, &upside).unwrap(), -1.0, 1e-3);
        assert_eq!(of(&a, &vec![0.0; 96_000]), None);
        // Low tones alike, high ones not.
        let bass = &sine(60.0, -6.0, 2.0).channels[0];
        let mix = |x: &Vec<f32>| bass.iter().zip(x).map(|(a, b)| a + 0.1 * b).collect::<Vec<f32>>();
        let spectrum = Spectrum::of(&[mix(&a), mix(&b)], RATE);
        assert!(spectrum.correlation(20.0, 120.0).unwrap() > 0.99 && spectrum.correlation(1000.0, 9000.0).unwrap() < 0.2);
    }

    #[test]
    fn nothing_and_nonsense_give_silence() {
        for channels in [vec![], vec![vec![]], vec![vec![0.0; 100_000]], vec![vec![f32::NAN; 5000]], vec![vec![0.3], vec![]]] {
            let spectrum = Spectrum::of(&channels, RATE);
            assert!(spectrum.partials(3).is_empty() && spectrum.correlation(20.0, 120.0).is_none());
            assert!(spectrum.bands().iter().all(|band| *band < -90.0));
        }
        assert!(Spectrum::of(&[vec![0.5]], RATE).bands().iter().all(|band| band.is_finite()));
    }
}
