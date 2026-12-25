//! Any recording to wavetable frames.
//!
//! Wavetable files are cut as they are. Recordings are followed in pitch and read one cycle at a
//! time, so every frame holds exactly one cycle whatever note was played, and the frames are
//! turned so that neighbours line up: mixing two of them never cancels.

use crate::fft::Fft;
use crate::table::{FRAME, MAX_FRAMES};
use dsp_kit::interp::Sinc;

/// How long one cycle is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cycle {
    /// A whole number of 2048-sample frames is a wavetable already; anything else is listened to.
    Auto,
    /// Frames of this many samples, as wavetable files have them.
    Frames(usize),
    /// The pitch is known (a rendered note).
    Hz(f64),
}

/// More than this is not listened to.
const MAX_SECONDS: f64 = 60.0;
/// The pitches looked for, in Hz.
const LOWEST: f64 = 24.0;
const HIGHEST: f64 = 2000.0;
/// How alike two neighbouring cycles must be (1 = the same) to call it a note.
const SURE: f32 = 0.6;
/// The end of a cycle is blended into what came before it over this share, so it closes.
const SEAM: f64 = 0.25;

/// Any mono recording to frames of [`FRAME`] samples, at most [`MAX_FRAMES`] and at least one.
///
/// A whole number of 2048-sample frames is cut as it is (for a file that says its frame size, see
/// [`frame_size`]); anything else is pitch-tracked and resampled so a frame holds one cycle, phases
/// aligned so morphing does not cancel.
pub fn from_audio(samples: &[f32], sample_rate: f64, cycle: Cycle) -> Vec<f32> {
    let rate = if sample_rate.is_finite() { sample_rate.clamp(1_000.0, 1_000_000.0) } else { 48_000.0 };
    let whole = !samples.is_empty() && samples.len() % FRAME == 0 && samples.len() <= FRAME * MAX_FRAMES;
    let clean = |s: &[f32]| -> Vec<f32> { s.iter().map(|v| if v.is_finite() { v.clamp(-1e6, 1e6) } else { 0.0 }).collect() };
    match cycle {
        _ if samples.is_empty() => vec![0.0; FRAME],
        Cycle::Auto if whole => clean(samples),
        Cycle::Frames(size) => {
            let size = size.clamp(2, 1 << 16);
            cut(&clean(&samples[..samples.len().min(size * MAX_FRAMES)]), size)
        }
        Cycle::Auto | Cycle::Hz(_) => {
            let audio = Audio::new(clean(&samples[..samples.len().min((rate * MAX_SECONDS) as usize)]));
            match cycle {
                Cycle::Hz(hz) if hz.is_finite() && hz > 0.0 => audio.known(rate / hz),
                _ => audio.followed(rate),
            }
        }
    }
}

/// The frame size a WAV file says it has, in the `clm ` chunk that wavetable editors write.
pub fn frame_size(file: &[u8]) -> Option<usize> {
    if file.get(..4)? != b"RIFF" || file.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12usize;
    loop {
        let size = u32::from_le_bytes(file.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        if file.get(at..at + 4)? == b"clm " {
            // "<!>2048 10000000 wavetable (...)"
            let end = at.checked_add(8)?.checked_add(size)?.min(file.len());
            let text = file.get(at + 8..end)?.strip_prefix(b"<!>")?;
            let digits: String = text.iter().take_while(|c| c.is_ascii_digit()).take(6).map(|c| char::from(*c)).collect();
            return digits.parse().ok().filter(|n| (2..=1 << 16).contains(n));
        }
        // Chunks are padded to even sizes.
        at = at.checked_add(8)?.checked_add(size)?.checked_add(size & 1)?;
    }
}

/// Frames of a known size, each stretched to [`FRAME`] samples as the closed cycle it is.
fn cut(samples: &[f32], size: usize) -> Vec<f32> {
    if size == FRAME {
        let mut out = samples.to_vec();
        out.resize(samples.len().div_ceil(FRAME) * FRAME, 0.0);
        return out;
    }
    let sinc = Sinc::new();
    let step = size as f64 / FRAME as f64;
    // Enough cycles on both sides for the widest kernel.
    let around = (13.0 * step.max(1.0) / size as f64).ceil() as usize + 1;
    let mut out = Vec::new();
    for frame in samples.chunks(size) {
        let mut one = frame.to_vec();
        one.resize(size, 0.0);
        let ring = [one.repeat(2 * around + 1)];
        out.extend((0..FRAME).map(|i| sinc.read(&ring, (around * size) as f64 + i as f64 * step, step)[0]));
    }
    out
}

struct Audio {
    sinc: Sinc,
    wave: [Vec<f32>; 1],
}

impl Audio {
    fn new(wave: Vec<f32>) -> Self {
        Self { sinc: Sinc::new(), wave: [wave] }
    }

    fn len(&self) -> f64 {
        self.wave[0].len() as f64
    }

    /// The cycle starting at `from`, `period` samples long, turned by `turn` 0..1 to the right.
    fn cycle(&self, from: f64, period: f64, turn: f64) -> Vec<f32> {
        let speed = period / FRAME as f64;
        let read = |at: f64| self.sinc.read(&self.wave, at, speed)[0];
        (0..FRAME)
            .map(|i| {
                let u = (i as f64 / FRAME as f64 - turn).rem_euclid(1.0);
                let v = read(from + u * period);
                let seam = (u - (1.0 - SEAM)) / SEAM;
                // At the very start there is nothing before the cycle to blend into.
                if seam <= 0.0 || from < SEAM * period {
                    return v;
                }
                let seam = (seam * seam * (3.0 - 2.0 * seam)) as f32;
                v + (read(from + (u - 1.0) * period) - v) * seam
            })
            .collect()
    }

    /// Start of the first cycle and room for later ones.
    fn span(&self, period: f64) -> (f64, f64) {
        let first = (SEAM * period).min((self.len() - period).max(0.0));
        (first, (self.len() - period - first).max(0.0))
    }

    /// Cycles of one known length, overlapping so that a short note still fills many frames. The
    /// phase follows from the time, so what moves in the sound keeps moving as it did.
    fn known(&self, period: f64) -> Vec<f32> {
        let period = period.clamp(2.0, self.len().max(2.0));
        let (first, room) = self.span(period);
        let frames = ((room / period * 6.0) as usize + 1).min(MAX_FRAMES);
        let step = room / (frames - 1).max(1) as f64;
        (0..frames)
            .flat_map(|k| {
                let from = first + k as f64 * step;
                self.cycle(from, period, (from / period).fract())
            })
            .collect()
    }

    /// Cycles of a note whose pitch has to be found, and may glide.
    fn followed(&self, rate: f64) -> Vec<f32> {
        let track = Track::new(&self.wave[0], rate);
        let (mut from, _) = self.span(track.at(0.0));
        let mut starts = Vec::new();
        loop {
            let period = track.at(from);
            if from + period > self.len() && !starts.is_empty() {
                break;
            }
            starts.push((from, period));
            from += period;
        }
        let frames = starts.len().min(MAX_FRAMES);
        let mut out: Vec<f32> = Vec::with_capacity(frames * FRAME);
        let mut line = LineUp::new();
        for k in 0..frames {
            let (from, period) = starts[k * (starts.len() - 1) / (frames - 1).max(1)];
            let mut cycle = self.cycle(from, period.min(self.len().max(2.0)), 0.0);
            let turn = line.turn(&cycle);
            cycle.rotate_left(turn);
            out.extend(cycle);
        }
        out
    }
}

/// Turns cycles so each lies on the one before it.
struct LineUp {
    fft: Fft,
    last: Option<Vec<[f64; 2]>>,
}

impl LineUp {
    fn new() -> Self {
        Self { fft: Fft::new(FRAME), last: None }
    }

    /// How many samples to turn `cycle` to the left.
    fn turn(&mut self, cycle: &[f32]) -> usize {
        let mut bins: Vec<[f64; 2]> = cycle.iter().map(|v| [f64::from(*v), 0.0]).collect();
        self.fft.run(&mut bins, false);
        bins[0] = [0.0; 2];
        let turn = match &self.last {
            // The first one starts like a sine: its fundamental crosses 0 going up.
            None => {
                let start = bins[1][0].atan2(-bins[1][1]) / std::f64::consts::TAU;
                (-start * FRAME as f64).round().rem_euclid(FRAME as f64) as usize % FRAME
            }
            Some(last) => {
                // The turn at which both have most in common: their cross-correlation's peak.
                let mut both: Vec<[f64; 2]> =
                    bins.iter().zip(last).map(|(a, b)| [a[0] * b[0] + a[1] * b[1], a[1] * b[0] - a[0] * b[1]]).collect();
                self.fft.run(&mut both, true);
                (0..FRAME).fold(0, |best, i| if both[i][0] > both[best][0] { i } else { best })
            }
        };
        for (h, v) in bins.iter_mut().enumerate() {
            let (s, c) = (std::f64::consts::TAU * ((h * turn) % FRAME) as f64 / FRAME as f64).sin_cos();
            *v = [v[0] * c - v[1] * s, v[0] * s + v[1] * c];
        }
        self.last = Some(bins);
        turn
    }
}

/// Cycle length over time.
struct Track {
    hop: f64,
    periods: Vec<f64>,
}

impl Track {
    fn new(wave: &[f32], rate: f64) -> Self {
        let longest = (rate / LOWEST).min(wave.len() as f64 / 2.0);
        let window = ((2.0 * longest) as usize).clamp(4, wave.len().max(4));
        let hop = (window / 4).max(wave.len() / 400).max(1);
        let fft = Fft::new((2 * window).next_power_of_two());
        let mut found: Vec<Option<f64>> = Vec::new();
        let mut from = 0;
        while from == 0 || from + window <= wave.len() {
            let part = &wave[from.min(wave.len())..(from + window).min(wave.len())];
            found.push(period(&fft, part, rate / HIGHEST, longest));
            from += hop;
        }
        let mut sure: Vec<f64> = found.iter().flatten().copied().collect();
        sure.sort_by(f64::total_cmp);
        // Nothing with a pitch: frames of the usual size, as they come.
        let Some(&usual) = sure.get(sure.len() / 2) else { return Self { hop: 1.0, periods: vec![FRAME as f64] } };
        let first = found.iter().flatten().next().copied().unwrap_or(usual);
        let mut last = settle(first, usual);
        let mut periods: Vec<f64> = found
            .iter()
            .map(|p| {
                // Where the note is unclear the last pitch goes on.
                last = p.map_or(last, |p| settle(p, last));
                last
            })
            .collect();
        // A single stray value among neighbours that agree is a mistake.
        for i in 1..periods.len().saturating_sub(1) {
            let (a, b, c) = (periods[i - 1], periods[i], periods[i + 1]);
            periods[i] = a.min(b).max(a.max(b).min(c));
        }
        Self { hop: hop as f64, periods }
    }

    /// Length of the cycle at sample `at`.
    fn at(&self, at: f64) -> f64 {
        // Values belong to the middle of their window, two hops in.
        let x = (at / self.hop - 1.5).clamp(0.0, (self.periods.len() - 1) as f64);
        let i = x as usize;
        let (a, b) = (self.periods[i], self.periods[(i + 1).min(self.periods.len() - 1)]);
        a + (b - a) * (x - i as f64)
    }
}

/// Trackers slip by an octave where a note changes colour; notes themselves glide.
fn settle(period: f64, near: f64) -> f64 {
    let octaves = (period / near).log2();
    if (octaves.abs() - octaves.abs().round()).abs() < 0.08 {
        period / octaves.round().exp2()
    } else {
        period
    }
}

/// The length of one cycle if the sound has any: the shortest shift that makes it nearly the same
/// again (McLeod's normalised difference).
fn period(fft: &Fft, part: &[f32], shortest: f64, longest: f64) -> Option<f64> {
    let peak = part.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-5 {
        return None;
    }
    let mean = part.iter().map(|v| f64::from(*v)).sum::<f64>() / part.len() as f64;
    let wave: Vec<f64> = part.iter().map(|v| (f64::from(*v) - mean) / f64::from(peak)).collect();
    let size = (2 * part.len()).next_power_of_two().max(4);
    let own;
    // Only the last window of a very short recording has another size.
    let fft = if wave.len() * 2 <= fft.size() { fft } else { own = Fft::new(size); &own };
    let mut bins = vec![[0.0; 2]; fft.size()];
    bins.iter_mut().zip(&wave).for_each(|(b, v)| b[0] = *v);
    fft.run(&mut bins, false);
    bins.iter_mut().for_each(|b| *b = [b[0] * b[0] + b[1] * b[1], 0.0]);
    fft.run(&mut bins, true);
    let scale = 1.0 / fft.size() as f64;
    let last = (longest as usize).min(wave.len().saturating_sub(2));
    let mut energy: f64 = 2.0 * wave.iter().map(|v| v * v).sum::<f64>();
    let mut alike = Vec::with_capacity(last + 2);
    for lag in 0..(last + 2).min(wave.len()) {
        alike.push((2.0 * bins[lag][0] * scale / energy.max(1e-12)) as f32);
        energy -= wave[lag].powi(2) + wave[wave.len() - 1 - lag].powi(2);
    }
    // Skip the peak at 0: the search starts where the likeness has gone below 0.
    let start = alike.iter().position(|v| *v < 0.0)?.max(shortest as usize).max(1);
    let hills: Vec<usize> = (start..alike.len().saturating_sub(1)).filter(|&i| alike[i] >= alike[i - 1] && alike[i] > alike[i + 1]).collect();
    let best = hills.iter().map(|&i| alike[i]).fold(0.0f32, f32::max);
    if best < SURE {
        return None;
    }
    let i = hills.into_iter().find(|&i| alike[i] >= 0.92 * best)?;
    let (a, b, c) = (f64::from(alike[i - 1]), f64::from(alike[i]), f64::from(alike[i + 1]));
    let bend = a - 2.0 * b + c;
    Some(i as f64 + if bend.abs() > 1e-12 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fft::analyse;

    /// Strengths of the first harmonics of a frame.
    fn harmonics(frame: &[f32]) -> Vec<f64> {
        let wave: Vec<f64> = frame.iter().map(|v| f64::from(*v)).collect();
        analyse(&Fft::new(FRAME), &wave, 9).iter().map(|v| v[0].hypot(v[1])).collect()
    }

    /// How alike neighbouring frames are at worst, 1 = the same.
    fn worst_step(frames: &[f32]) -> f64 {
        let list: Vec<&[f32]> = frames.chunks(FRAME).collect();
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| f64::from(a * b)).sum::<f64>();
        list.windows(2).map(|w| dot(w[0], w[1]) / (dot(w[0], w[0]) * dot(w[1], w[1])).sqrt()).fold(1.0, f64::min)
    }

    fn record(seconds: f64, rate: f64, wave: impl Fn(f64) -> f64, hz: impl Fn(f64) -> f64) -> Vec<f32> {
        let mut phase = 0.3;
        (0..(seconds * rate) as usize)
            .map(|i| {
                phase += hz(i as f64 / rate) / rate;
                wave(phase - f64::floor(phase)) as f32
            })
            .collect()
    }

    fn sine(p: f64) -> f64 {
        (p * std::f64::consts::TAU).sin()
    }

    fn saw(p: f64) -> f64 {
        0.8 - 1.6 * p
    }

    #[test]
    fn a_recorded_sine_gives_one_cycle_per_frame() {
        for (hz, rate) in [(43.7, 44_100.0), (110.3, 48_000.0), (437.0, 96_000.0)] {
            let frames = from_audio(&record(1.013, rate, sine, |_| hz), rate, Cycle::Auto);
            assert!(frames.len() >= 40 * FRAME, "{hz} Hz gave {} frames", frames.len() / FRAME);
            for frame in frames.chunks(FRAME) {
                let h = harmonics(frame);
                assert!(h[1] > 0.97 && h[2..].iter().all(|v| *v < 0.02), "{hz} Hz: {h:.3?}");
            }
            assert!(worst_step(&frames) > 0.999);
        }
    }

    #[test]
    fn a_recorded_saw_keeps_its_harmonics_and_frames_line_up() {
        let frames = from_audio(&record(1.5, 48_000.0, saw, |_| 55.4), 48_000.0, Cycle::Auto);
        for frame in frames.chunks(FRAME) {
            let h = harmonics(frame);
            for k in 2..9 {
                assert!((h[k] / h[1] * k as f64 - 1.0).abs() < 0.08, "harmonic {k}: {h:.3?}");
            }
        }
        assert!(worst_step(&frames) > 0.97, "{}", worst_step(&frames));
    }

    #[test]
    fn a_diving_note_is_followed() {
        let dive = |t: f64| 220.0 * 2f64.powf(-2.0 * t);
        let frames = from_audio(&record(1.0, 48_000.0, saw, dive), 48_000.0, Cycle::Auto);
        for (k, frame) in frames.chunks(FRAME).enumerate() {
            let h = harmonics(frame);
            assert!((h[2] / h[1] * 2.0 - 1.0).abs() < 0.2, "frame {k}: {h:.3?}");
        }
        assert!(worst_step(&frames) > 0.9);
    }

    #[test]
    fn a_note_of_known_pitch_fills_many_frames_that_move_as_it_did() {
        // The third harmonic fades in; the fundamental must stay where it is in every frame.
        let rate = 96_000.0;
        let note: Vec<f32> = (0..rate as usize)
            .map(|i| {
                let t = i as f64 / rate;
                (sine(43.65 * t) + t * sine(3.0 * 43.65 * t)) as f32
            })
            .collect();
        let frames = from_audio(&note, rate, Cycle::Hz(43.65));
        let count = frames.len() / FRAME;
        assert!(count > 200, "{count}");
        for (k, frame) in frames.chunks(FRAME).enumerate() {
            let h = harmonics(frame);
            assert!((h[1] - 1.0).abs() < 0.02 && (h[3] - k as f64 / count as f64).abs() < 0.05, "frame {k}: {h:.3?}");
            assert!(frame[0].abs() < 0.05, "frame {k} starts at {}", frame[0]);
        }
    }

    #[test]
    fn a_wavetable_file_is_cut_as_it_is() {
        let table: Vec<f32> = (0..5 * FRAME).map(|i| (i as f32 * 0.37).sin()).collect();
        assert_eq!(from_audio(&table, 44_100.0, Cycle::Auto), table);
        // Other frame sizes are stretched.
        let small: Vec<f32> = (0..3 * 600).map(|i| sine(i as f64 / 600.0) as f32).collect();
        let frames = from_audio(&small, 44_100.0, Cycle::Frames(600));
        assert_eq!(frames.len(), 3 * FRAME);
        for (i, v) in frames.iter().enumerate() {
            assert!((f64::from(*v) - sine(i as f64 / FRAME as f64)).abs() < 1e-3, "sample {i}");
        }
    }

    #[test]
    fn the_frame_size_is_read_from_the_file() {
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x03\0\0\0abc\0clm ".to_vec();
        let text = b"<!>1024 10000000 wavetable (www.example.com)";
        file.extend((text.len() as u32).to_le_bytes());
        file.extend(text);
        assert_eq!(frame_size(&file), Some(1024));
        for cut in 0..file.len() {
            let _ = frame_size(&file[..cut]);
        }
        assert_eq!(frame_size(b"RIFF\0\0\0\0WAVEfmt \xff\xff\xff\xff"), None);
    }

    #[test]
    fn junk_recordings_give_finite_frames() {
        let noise: Vec<f32> = (0..30_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 8e6 - 1.0).collect();
        let mut broken = noise.clone();
        broken.iter_mut().step_by(7).for_each(|v| *v = f32::NAN);
        broken.iter_mut().step_by(11).for_each(|v| *v = f32::INFINITY);
        let cases: [&[f32]; 10] =
            [&[], &[1.0], &[f32::NAN; 3], &[0.0; 5000], &[1e30; 4097], &noise, &broken, &[0.5; 17], &noise[..100], &noise[..2049]];
        for (k, samples) in cases.iter().enumerate() {
            for cycle in [
                Cycle::Auto,
                Cycle::Frames(0),
                Cycle::Frames(usize::MAX),
                Cycle::Frames(3),
                Cycle::Hz(f64::NAN),
                Cycle::Hz(0.0),
                Cycle::Hz(1e-9),
                Cycle::Hz(1e12),
                Cycle::Hz(50.0),
            ] {
                for rate in [48_000.0, 0.0, f64::NAN, 1e18] {
                    let frames = from_audio(samples, rate, cycle);
                    let count = frames.len() / FRAME;
                    assert!(frames.len() % FRAME == 0 && (1..=MAX_FRAMES).contains(&count), "case {k}, {cycle:?}, {rate}: {count}");
                    assert!(frames.iter().all(|v| v.is_finite()), "case {k}, {cycle:?}, {rate}");
                }
            }
        }
    }
}
