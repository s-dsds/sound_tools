//! Sample rate, pitch by resampling, and bit depth.
//!
//! The converter is a Kaiser-windowed sinc (J. O. Smith, "Digital Audio Resampling", on the general
//! method) of 64 zero crossings a side: flat to 0.88 of the lower Nyquist frequency, with everything
//! above it more than 100 dB down.

use crate::{share, Cancelled, Channels, Progress, Sound};
use std::ops::Range;

/// Zero crossings of the kernel on each side.
const CROSSINGS: f64 = 64.0;
/// The middle of the transition band, and the window's shape: together they put the stop band's
/// beginning, 110 dB down, at the lower Nyquist frequency.
const CUTOFF: f64 = 0.944;
const BETA: f64 = 11.2;
/// Kernels per frame where they are interpolated, at the narrowest; enough to stay 110 dB down.
const PHASES: usize = 1024;
/// Most points a table of exact kernels may have.
const MAX_TABLE: usize = 1 << 21;
/// Frames of output worked out at a time.
const BLOCK: usize = 1 << 14;

/// What the converter finds beyond the ends of a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Edges {
    #[default]
    Silence,
    /// The other end: for a sound that is a loop from end to end, or one cycle of a wave.
    Loop,
}

/// Converts the sound to another sample rate; it keeps its pitch and length in time.
pub fn resample(sound: &mut Sound, sample_rate: f64, edges: Edges, progress: Progress) -> Result<(), Cancelled> {
    if !(sample_rate > 0.0) || !sample_rate.is_finite() || sample_rate == sound.sample_rate {
        return Ok(());
    }
    let range = sound.all();
    let frames = scaled(range.len(), sample_rate / sound.sample_rate);
    convert_range(sound, range, frames, sound.sample_rate / sample_rate, edges, progress)?;
    sound.sample_rate = sample_rate;
    Ok(())
}

/// Changes pitch and length together, like a record at another speed: `semitones` up is shorter.
/// Returns the range's new length. Inside a longer sound the piece still joins its surroundings.
pub fn change_pitch(
    sound: &mut Sound,
    range: Range<usize>,
    semitones: f64,
    edges: Edges,
    progress: Progress,
) -> Result<usize, Cancelled> {
    let range = sound.clamp(range);
    let speed = 2f64.powf(semitones.clamp(-96.0, 96.0) / 12.0);
    if !speed.is_finite() || speed == 1.0 {
        return Ok(range.len());
    }
    let frames = scaled(range.len(), 1.0 / speed);
    convert_range(sound, range, frames, speed, edges, progress)?;
    Ok(frames)
}

/// A length times a factor, but never nothing out of something.
fn scaled(frames: usize, by: f64) -> usize {
    ((frames as f64 * by).round() as usize).max(usize::from(frames > 0))
}

/// Puts `frames` frames read at `speed` in the place of the range.
pub(crate) fn convert_range(
    sound: &mut Sound,
    range: Range<usize>,
    frames: usize,
    speed: f64,
    edges: Edges,
    progress: Progress,
) -> Result<(), Cancelled> {
    let count = sound.channels.len().max(1) as f64;
    let reader = Reader::new(speed);
    let mut new = Vec::with_capacity(sound.channels.len());
    for (c, channel) in sound.channels.iter().enumerate() {
        let part = |p: f64| progress((c as f64 + p) / count);
        new.push(reader.read(channel, range.start, frames, edges, &part)?);
    }
    let whole = range == sound.all();
    for (channel, piece) in sound.channels.iter_mut().zip(new) {
        if whole {
            *channel = piece;
        } else {
            channel.splice(range.clone(), piece);
        }
    }
    sound.marks.rescale(range, frames);
    Ok(())
}

/// Reads a signal at one constant speed.
pub(crate) struct Reader {
    speed: f64,
    /// The speed as a ratio of whole numbers, where one phase after the other comes back exactly.
    ratio: Option<(u64, u64)>,
    /// Frames the kernel reaches to each side, and kernels per frame.
    reach: usize,
    phases: usize,
    /// `phases + 1` kernels of `2 · reach` points, for places between two frames.
    table: Vec<f32>,
}

impl Reader {
    pub(crate) fn new(speed: f64) -> Self {
        // Reading faster than the sound was recorded, the kernel widens to keep out what would fold back.
        let widen = speed.max(1.0);
        let reach = (CROSSINGS * widen).ceil() as usize;
        let ratio = as_ratio(speed).filter(|r| r.1 as usize * 2 * reach <= MAX_TABLE);
        // A wider kernel is smoother from frame to frame and needs fewer phases.
        let phases = ratio.map_or(((PHASES as f64 / widen).ceil() as usize).max(4), |r| r.1 as usize);
        let points = 2 * reach;
        let mut table = Vec::with_capacity((phases + 1) * points);
        let mut kernel = vec![0.0f64; points];
        for phase in 0..=phases {
            let between = phase as f64 / phases as f64;
            for (i, k) in kernel.iter_mut().enumerate() {
                // The first point is the frame `reach - 1` before the place read.
                let t = (i as f64 - (reach as f64 - 1.0) - between) / widen;
                let r = t / CROSSINGS;
                let x = std::f64::consts::PI * t * CUTOFF;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                *k = sinc * bessel_i0(BETA * (1.0 - r * r).max(0.0).sqrt());
            }
            // Every kernel adds up to exactly one, or a constant would come out with a pattern.
            let sum: f64 = kernel.iter().sum();
            table.extend(kernel.iter().map(|k| (k / sum) as f32));
        }
        Self { speed, ratio, reach, phases, table }
    }

    /// `frames` frames of `x`, the first one from the place `start`.
    pub(crate) fn read(
        &self,
        x: &[f32],
        start: usize,
        frames: usize,
        edges: Edges,
        progress: Progress,
    ) -> Result<Vec<f32>, Cancelled> {
        let mut out = vec![0.0f32; frames];
        if x.is_empty() {
            return Ok(out);
        }
        let points = 2 * self.reach;
        let work = |at: usize, block: &mut [f32]| {
            let mut near = vec![0.0f32; points];
            let mut between = vec![0.0f32; points];
            for (i, out) in block.iter_mut().enumerate() {
                let n = (at + i) as u64;
                // The whole frame, the kernel before the place, and the way to the next kernel.
                let (whole, phase, rest) = match self.ratio {
                    Some((p, q)) => {
                        let place = u128::from(n) * u128::from(p);
                        ((place / u128::from(q)) as i64, (place % u128::from(q)) as usize, 0.0)
                    }
                    None => {
                        let place = n as f64 * self.speed;
                        let phase = place.fract() * self.phases as f64;
                        (place.floor() as i64, phase.floor() as usize, phase.fract() as f32)
                    }
                };
                let first = start as i64 + whole - (self.reach as i64 - 1);
                let kernel = &self.table[phase * points..][..points];
                let kernel = if rest == 0.0 {
                    kernel
                } else {
                    let next = &self.table[(phase + 1) * points..][..points];
                    between.iter_mut().zip(kernel.iter().zip(next)).for_each(|(b, (k, n))| *b = k + rest * (n - k));
                    &between
                };
                let inside = usize::try_from(first).ok().and_then(|f| x.get(f..f + points));
                let taps = inside.unwrap_or_else(|| {
                    for (j, v) in near.iter_mut().enumerate() {
                        let at = first + j as i64;
                        *v = match edges {
                            Edges::Loop => x[at.rem_euclid(x.len() as i64) as usize],
                            Edges::Silence => usize::try_from(at).ok().and_then(|at| x.get(at)).copied().unwrap_or(0.0),
                        };
                    }
                    &near
                });
                *out = dot(taps, kernel);
            }
        };
        share::fill(&mut out, BLOCK, &work, progress)?;
        Ok(out)
    }
}

/// The sum of the products, in lanes the compiler can turn into vector instructions.
pub(crate) fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 16];
    let (a16, b16) = (a.chunks_exact(16), b.chunks_exact(16));
    let rest: f32 = a16.remainder().iter().zip(b16.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a16.zip(b16) {
        for j in 0..16 {
            lanes[j] += a[j] * b[j];
        }
    }
    lanes.iter().sum::<f32>() + rest
}

/// The speed as a fraction of whole numbers that is exact to rounding, if there is a short one: by
/// its continued fraction.
fn as_ratio(speed: f64) -> Option<(u64, u64)> {
    let (mut p, mut q, mut p0, mut q0) = (1.0f64, 0.0f64, 0.0f64, 1.0f64);
    let mut x = speed;
    for _ in 0..24 {
        let whole = x.floor();
        (p, p0) = (whole * p + p0, p);
        (q, q0) = (whole * q + q0, q);
        if p > 1e9 || q > 1e5 {
            return None;
        }
        if (p / q - speed).abs() <= speed * 1e-15 {
            return Some((p as u64, q as u64));
        }
        x = 1.0 / (x - whole);
    }
    None
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-17 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// The noise that hides the steps of a lower bit depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Dither {
    /// Plain rounding: gritty on quiet sounds, which may be the point.
    None,
    /// Triangular noise of two steps: the error is steady noise that does not follow the sound.
    #[default]
    Triangular,
    /// The same with the error pushed towards high frequencies, where it is heard less.
    Shaped,
}

/// Rounds the range to the steps of `bits` (2 to 24), as the samplers of old stored it.
pub fn reduce_bits(sound: &mut Sound, range: Range<usize>, channels: Channels, bits: u32, dither: Dither) {
    let full = f64::from(1u32 << (bits.clamp(2, 24) - 1));
    for (c, channel) in sound.view_mut(range, channels).enumerate() {
        // Another noise on every channel, the same every time.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(c as u64 + 1);
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let mut owed = 0.0;
        for v in channel {
            let want = f64::from(*v) * full;
            let stepped = match dither {
                Dither::None => want.round(),
                Dither::Triangular => (want + noise() + noise()).round(),
                Dither::Shaped => {
                    let stepped = (want - owed + noise() + noise()).round();
                    // The error so far, held in bounds in case the sound clips.
                    owed = (stepped - (want - owed)).clamp(-2.0, 2.0);
                    stepped
                }
            };
            *v = (stepped.clamp(-full, full - 1.0) / full) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::*;
    use crate::{to_db, Marker};
    use std::f64::consts::TAU;

    fn go(_: f64) -> bool {
        true
    }

    fn at_rate(hz: f64, rate: f64, frames: usize) -> Vec<f32> {
        (0..frames).map(|i| (0.8 * (TAU * hz * i as f64 / rate).sin()) as f32).collect()
    }

    #[test]
    fn a_sine_keeps_its_frequency_level_and_phase_at_any_rate() {
        // Ratios of small numbers, of large ones, and one that is none.
        for (from, to) in [(44_100.0, 48_000.0), (48_000.0, 44_100.0), (44_100.0, 22_050.0), (8363.0, 44_100.0), (44_100.0, 44_100.0 / 1.234_567_891)] {
            for hz in [100.0, 1000.0, 0.4 * f64::min(from, to)] {
                let mut s = Sound::new(vec![at_rate(hz, from, 40_000)], from);
                resample(&mut s, to, Edges::Silence, &go).unwrap();
                assert_eq!(s.sample_rate, to);
                assert_eq!(s.frames(), (40_000.0 * to / from).round() as usize);
                let want = at_rate(hz, to, s.frames());
                let inner = 1000..s.frames() - 1000;
                let off = off_by(&s.channels[0][inner.clone()], &want[inner]);
                assert!(off < 1e-5, "{from} to {to} at {hz}: off by {off}");
            }
        }
    }

    #[test]
    fn images_and_aliases_stay_a_hundred_db_down() {
        // Up: the image of 9 kHz at 22.05 kHz is at 13.05 kHz.
        for speed_off in [0.0, 1e-7] {
            let mut s = Sound::new(vec![at_rate(9000.0, 22_050.0, 40_000)], 22_050.0);
            resample(&mut s, 44_100.0 * (1.0 + speed_off), Edges::Silence, &go).unwrap();
            let x = &s.channels[0][1000..79_000];
            for hz in [13_050.0, 22_050.0 - 4000.0, 5000.0] {
                let level = to_db(tone_at(x, hz, s.sample_rate).0 / 0.8);
                assert!(level < -100.0, "{hz} Hz at {level} dB");
            }
        }
        // Down: 13 kHz has no place at 22.05 kHz and would fold back to 9.05 kHz.
        for hz in [11_100.0, 13_000.0, 20_000.0] {
            let mut s = Sound::new(vec![at_rate(hz, 44_100.0, 40_000)], 44_100.0);
            resample(&mut s, 22_050.0, Edges::Silence, &go).unwrap();
            let left = to_db(rms(&s.channels[0][1000..19_000]) / 0.8);
            assert!(left < -95.0, "{hz} Hz leaves {left} dB");
        }
    }

    #[test]
    fn a_constant_stays_constant_and_a_looped_wave_has_no_seam() {
        let mut s = Sound::new(vec![vec![0.5; 5000]], 44_100.0);
        resample(&mut s, 48_000.0, Edges::Loop, &go).unwrap();
        assert!(s.channels[0].iter().all(|v| (v - 0.5).abs() < 1e-6));
        // One cycle of a wave, an octave down.
        let cycle = |n: usize| -> Vec<f32> { (0..n).map(|i| (TAU * i as f64 / n as f64).sin() as f32).collect() };
        let mut s = mono(cycle(64));
        assert_eq!(change_pitch(&mut s, 0..64, -12.0, Edges::Loop, &go), Ok(128));
        assert!(off_by(&s.channels[0], &cycle(128)) < 1e-5);
    }

    #[test]
    fn an_octave_up_is_half_as_long_and_twice_the_frequency() {
        let mut s = Sound::new(vec![sine(440.0, 0.5, 40_000), sine(440.0, 0.25, 40_000)], SR);
        s.marks.markers.push(Marker { frame: 20_000, name: String::new() });
        assert_eq!(change_pitch(&mut s, 0..40_000, 12.0, Edges::Silence, &go), Ok(20_000));
        assert_eq!((s.sample_rate, s.marks.markers[0].frame), (SR, 10_000));
        let x = &s.channels[0][500..19_500];
        assert!((pitch_near(x, 880.0, SR) - 880.0).abs() < 0.001);
        assert!((tone_at(x, 880.0, SR).0 - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_range_pitched_inside_a_sound_joins_what_is_around_it() {
        // A slow wave: no step at the joins larger than its own.
        let mut s = mono(sine(50.0, 0.5, 20_000));
        let frames = change_pitch(&mut s, 5000..9000, -7.0, Edges::Silence, &go).unwrap();
        assert_eq!(s.frames(), 16_000 + frames);
        let largest = s.channels[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(largest < 0.004, "{largest}");
    }

    #[test]
    fn nothing_and_next_to_nothing_can_be_converted_and_a_no_changes_nothing() {
        let mut s = mono(Vec::new());
        resample(&mut s, 96_000.0, Edges::Loop, &go).unwrap();
        assert_eq!(change_pitch(&mut s, 0..0, 5.0, Edges::Loop, &go), Ok(0));
        let mut s = mono(vec![0.5]);
        assert_eq!(change_pitch(&mut s, 0..1, 96.0, Edges::Silence, &go), Ok(1));
        assert_eq!(change_pitch(&mut s, 0..1, f64::NAN, Edges::Silence, &go), Ok(1));
        let before = mono(music(1, 50_000));
        let mut s = before.clone();
        assert_eq!(resample(&mut s, 96_000.0, Edges::Silence, &|_| false), Err(Cancelled));
        assert_eq!(s, before);
    }

    #[test]
    fn fewer_bits_leave_steps_and_the_dither_takes_the_sound_out_of_the_error() {
        // A tone of half a step at 8 bit: rounding alone cannot hold it.
        let tone = sine(1000.0, 0.45 / 128.0, 40_000);
        let run = |dither| {
            let mut s = mono(tone.clone());
            reduce_bits(&mut s, 0..40_000, Channels::ALL, 8, dither);
            assert!(s.channels[0].iter().all(|v| (v * 128.0).fract() == 0.0));
            s.channels.remove(0)
        };
        assert!(run(Dither::None).iter().all(|v| *v == 0.0));
        for dither in [Dither::Triangular, Dither::Shaped] {
            let level = tone_at(&run(dither), 1000.0, SR).0;
            assert!((level * 128.0 - 0.45).abs() < 0.05, "{dither:?}: {level}");
        }
        // The shaped error has less at low frequencies.
        let low = |x: Vec<f32>| {
            let error: Vec<f32> = x.iter().zip(&tone).map(|(a, b)| a - b).collect();
            rms(&error.chunks(32).map(|c| c.iter().sum::<f32>() / 32.0).collect::<Vec<_>>())
        };
        assert!(low(run(Dither::Shaped)) < 0.4 * low(run(Dither::Triangular)));
        let mut s = mono(vec![1.0, -1.0, 0.3]);
        reduce_bits(&mut s, 0..2, Channels::ALL, 2, Dither::None);
        assert_eq!(s.channels[0], [0.5, -1.0, 0.3]);
    }
}
