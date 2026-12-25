//! A wavetable, stored as a ladder of band-limited copies.
//!
//! Level `k` holds the first `1024 >> k` harmonics in four times as many samples. Reading uses a
//! cubic B-spline: its images are far below what a plain cubic gives at this oversampling (about
//! -68 dB in the middle of a level), and because it is a plain smoothing filter its loss of highs
//! is known exactly and is undone once, in the stored samples.

use crate::fft::{analyse, synthesise, Fft};
use crate::quick::{floor, spline};

/// Samples in a frame.
pub const FRAME: usize = 2048;
pub const MAX_FRAMES: usize = 256;

const HARMONICS: usize = FRAME / 2;
pub(crate) const LEVELS: usize = 11;
/// Extra samples after each frame, so a four-point read never has to wrap.
const GUARD: usize = 4;
/// Where in a level's octave the fade to the next one starts (it ends at 2).
const FADE_FROM: f32 = 1.9;

struct Level {
    size: f32,
    stride: usize,
    /// `frames * stride` samples, shifted by one: index 0 is the sample before the start.
    data: Vec<f32>,
}

/// Band-limited versions of up to 256 frames, one per octave of pitch. Immutable.
pub struct Wavetable {
    name: String,
    frames: usize,
    levels: [Level; LEVELS],
}

/// Which frames to read and how to mix them; the same for all unison copies.
#[derive(Clone, Copy, Default)]
pub(crate) struct FramePos {
    a: u32,
    b: u32,
    mix: f32,
}

impl Wavetable {
    /// Any length; padded to whole frames, at most [`MAX_FRAMES`]. Each frame loses its DC.
    /// Loudness is evened for the whole table (peak 1), not per frame. Allocates.
    pub fn new(name: &str, samples: &[f32]) -> Self {
        let frames = samples.len().div_ceil(FRAME).clamp(1, MAX_FRAMES);
        let plan = Fft::new(FRAME);
        // Anything above this is junk, and would only cost precision when evened out.
        let clean = |v: &f32| if v.is_finite() { f64::from(v.clamp(-1e6, 1e6)) } else { 0.0 };
        let mut spectra: Vec<Vec<[f64; 2]>> = (0..frames)
            .map(|f| {
                let mut cycle: Vec<f64> = samples.iter().skip(f * FRAME).take(FRAME).map(clean).collect();
                cycle.resize(FRAME, 0.0);
                analyse(&plan, &cycle, HARMONICS)
            })
            .collect();
        let peak = spectra.iter().flat_map(|s| synthesise(&plan, s)).fold(0.0f64, |m, v| m.max(v.abs()));
        let scale = if peak > 1e-9 { 1.0 / peak } else { 0.0 };
        spectra.iter_mut().flatten().for_each(|v| *v = [v[0] * scale, v[1] * scale]);
        let levels = std::array::from_fn(|k| {
            let harmonics = HARMONICS >> k;
            let size = (4 * harmonics).max(64);
            let plan = Fft::new(size);
            let stride = size + GUARD;
            let mut data = Vec::with_capacity(frames * stride);
            for spectrum in &spectra {
                let kept: Vec<[f64; 2]> = spectrum
                    .iter()
                    .take(harmonics + 1)
                    .enumerate()
                    .map(|(h, v)| {
                        let x = std::f64::consts::PI * h as f64 / size as f64;
                        let loss = if h == 0 { 1.0 } else { (x.sin() / x).powi(4) };
                        [v[0] / loss, v[1] / loss]
                    })
                    .collect();
                let cycle = synthesise(&plan, &kept);
                data.extend((0..stride).map(|i| cycle[(i + size - 1) % size] as f32));
            }
            Level { size: size as f32, stride, data }
        });
        Self { name: name.to_string(), frames, levels }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Memory the samples take.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.data.len() * size_of::<f32>()).sum()
    }

    /// The wave at `pos` 0..=1 (interpolated between frames), for drawing.
    pub fn draw(&self, pos: f32, out: &mut [f32]) {
        let at = self.frame_pos(pos);
        let step = 1.0 / out.len().max(1) as f32;
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.read_level(0, at, i as f32 * step);
        }
    }

    pub(crate) fn frame_pos(&self, pos: f32) -> FramePos {
        let pos = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.0 };
        let last = self.frames - 1;
        let x = pos * last as f32;
        let a = (x as usize).min(last);
        FramePos { a: a as u32, b: (a + 1).min(last) as u32, mix: x - a as f32 }
    }

    /// The wave at `phase` (any value, it wraps), without harmonics that a read moving at `speed`
    /// cycles per sample could not hold.
    #[inline(always)]
    pub(crate) fn read(&self, at: FramePos, phase: f32, speed: f32) -> f32 {
        // Level k is right while speed * 1024 >> k stays below 0.5: the exponent of this number
        // is k, and its mantissa says how close the next level is.
        let x = (speed.abs() * 4096.0).max(1.0);
        let bits = x.to_bits();
        let level = ((bits >> 23) as usize).saturating_sub(127);
        let phase = wrap(phase);
        if level >= LEVELS - 1 {
            return self.read_level(LEVELS - 1, at, phase);
        }
        let mantissa = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
        let v = self.read_level(level, at, phase);
        if mantissa <= FADE_FROM {
            return v;
        }
        let fade = (mantissa - FADE_FROM) * (1.0 / (2.0 - FADE_FROM));
        v + (self.read_level(level + 1, at, phase) - v) * fade
    }

    /// `phase` must be 0..=1.
    #[inline(always)]
    fn read_level(&self, level: usize, at: FramePos, phase: f32) -> f32 {
        let level = &self.levels[level];
        let x = phase * level.size;
        let (whole, i) = floor(x);
        let t = x - whole;
        const SILENCE: [f32; 4] = [0.0; 4];
        let four = |frame: u32| {
            let start = frame as usize * level.stride + i.max(0) as usize;
            level.data.get(start..).and_then(|s| s.first_chunk::<4>()).unwrap_or(&SILENCE)
        };
        spline(four(at.a), four(at.b), at.mix, t)
    }
}

/// Into 0..=1 (1 itself only through rounding).
#[inline(always)]
pub(crate) fn wrap(x: f32) -> f32 {
    x - floor(x).0
}
