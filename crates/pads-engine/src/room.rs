//! The room: a small, natural-sounding drum room on the send bus.
//!
//! ```text
//! send ─ high-pass 100 Hz ─ low-pass (damp) ─ pre-delay ─┬─ 8 taps per side ────────────────── early ─┐
//!                                                         └─ 3 allpasses per side ─ 16-line FDN ─ late ─┴─▶ wet
//! ```
//!
//! * Early reflections: eight taps per side at irregular times, alternating in sign and reading
//!   both inputs, so the first 30 ms or so sound like walls rather than a smooth wash.
//! * Late reverberation: a feedback delay network of sixteen lines (5..23 ms at scale 1, with
//!   no simple ratios between them) mixed by a 16×16 Hadamard matrix, each line with a one-pole
//!   absorption filter set so that low frequencies die away in the decay time and high ones
//!   sooner, by the damping. The outputs are bent sign patterns of the lines, so no single loop
//!   comes back as a distinct echo, and each line's length wanders by about 0.1 ms at its own
//!   slow rate, which keeps the modes from ringing metallic.
//! * Size scales every time (taps, lines, pre-delay) from a booth to a large hall; it glides, so
//!   turning it while the room rings bends the tail's pitch a little instead of clicking.
//! * The late level is evened out over sizes and decays: a small, long room would otherwise be
//!   many times louder than a large, short one (its lines recirculate more often and longer).
//!   It keeps the default room's level, follows the size's line lengths, and lets long decays
//!   come out only a little louder overall (energy ∝ √decay).
//! * Everything that changes inside the room is updated on its own grid of frames, so its sound
//!   does not depend on how the host cuts the blocks.
//! * Once the input has been silent for a while and the tail is below -100 dBFS, everything is
//!   cleared and the room idles: the tail ends exactly, and starts the same next time.

use dsp_kit::delay::DelayLine;
use dsp_kit::filter::{one_pole_coef, OnePole, Svf, SvfCoefs};
use std::f64::consts::TAU;

const LINES: usize = 16;
/// FDN line lengths in ms at scale 1.
const LENGTHS_MS: [f64; LINES] =
    [5.31, 5.83, 6.47, 7.13, 7.81, 8.69, 9.53, 10.57, 11.59, 12.83, 14.09, 15.59, 17.11, 18.93, 20.83, 23.03];
/// Scale of every time at size 0, and its growth up to size 1.
const MIN_SCALE: f64 = 0.4;
const SCALE_RANGE: f64 = 1.6;
const MAX_SCALE: f64 = MIN_SCALE + SCALE_RANGE;
/// How long a size change takes to glide (time constant).
const SCALE_TIME: f64 = 0.1;
/// Pre-delay before the first reflection: this much plus `PRE_DELAY_SIZE_MS` × size.
const PRE_DELAY_MS: f64 = 2.0;
const PRE_DELAY_SIZE_MS: f64 = 10.0;
/// Line length modulation depth and rates.
const MOD_MS: f64 = 0.12;
/// Frames between corrections of the oscillators' drift.
const LFO_RENORM: usize = 1024;
const MOD_RATES: [f64; LINES] = [0.27, 0.34, 0.41, 0.47, 0.53, 0.61, 0.67, 0.73, 0.81, 0.89, 0.97, 1.03, 1.11, 1.19, 1.29, 1.41];
/// How the inputs feed the lines and the lines make the outputs: orthogonal bent sign patterns
/// (each sees every row of the mixing matrix equally). Were an output a row of the matrix, it
/// would be the very signal fed into one line, and that line's loop would come back as an echo.
const IN_SIGNS: [[f32; LINES]; 2] = [
    [1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0],
    [1.0, -1.0, -1.0, -1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0],
];
const OUT_SIGNS: [[f32; LINES]; 2] = [
    [1.0, 1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
];
const IN_GAIN: f32 = 0.5;
/// Late level at the reference size and decay (the defaults), where it was tuned by ear.
const LATE_GAIN: f64 = 0.25;
const REF_SCALE: f64 = MIN_SCALE + SCALE_RANGE * 0.4;
const REF_DECAY: f64 = 0.8;
/// Frames between updates of the absorption filters and the late level.
const COEF_FRAMES: usize = 16;
/// Early reflections per output side: (ms at scale 1 after the pre-delay, gain, input side).
const EARLY: [[(f64, f32, usize); 8]; 2] = [
    [(3.1, 0.80, 0), (5.3, -0.62, 1), (7.9, 0.55, 0), (10.6, 0.47, 1), (13.7, -0.41, 0), (17.2, 0.35, 1), (21.4, -0.29, 0), (26.3, 0.24, 1)],
    [(3.6, 0.78, 1), (4.7, -0.64, 0), (8.6, 0.53, 1), (11.3, 0.45, 0), (14.6, -0.40, 1), (18.1, 0.34, 0), (22.5, -0.28, 1), (27.9, 0.23, 0)],
];
const EARLY_GAIN: f32 = 0.45;
const EARLY_MAX_MS: f64 = 27.9;
/// Input diffusion: allpass delays per side in ms, and their gain.
const DIFFUSE_MS: [[f64; 3]; 2] = [[1.37, 2.83, 4.31], [1.61, 3.17, 4.79]];
const DIFFUSE_GAIN: f32 = 0.6;
const HIGH_PASS: f64 = 100.0;
/// Input low-pass at damp 0, falling by `LOW_PASS_OCTAVES` at damp 1.
const LOW_PASS: f64 = 14_000.0;
const LOW_PASS_OCTAVES: f64 = 2.2;
/// High frequencies die away this much faster than the decay time at damp 0, and at damp 1.
const HF_RATIO: [f64; 2] = [0.8, 0.15];
/// The tail is cleared below this level, once the input has been silent for `QUIET` s plus the
/// longest reflection.
const IDLE_LEVEL: f32 = 1e-5;
const QUIET: f64 = 0.05;

/// Room settings, plain values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RoomParams {
    /// 0..=1.
    pub size: f32,
    /// Seconds for the tail to fall by 60 dB, 0.1..=4.
    pub decay: f32,
    /// 0..=1.
    pub damp: f32,
}

pub(crate) struct Room {
    sample_rate: f64,
    high_pass: [Svf; 2],
    high_pass_coefs: SvfCoefs,
    low_pass: [OnePole; 2],
    pre: [DelayLine; 2],
    diffusers: [[DelayLine; 3]; 2],
    diffuse_frames: [[usize; 3]; 2],
    lines: Vec<DelayLine>,
    /// Absorption filter state per line.
    absorb: [f32; LINES],
    /// Modulation oscillators (cos, sin) and their rotation per frame.
    lfo: [[f64; 2]; LINES],
    turn: [[f64; 2]; LINES],
    /// Frames since the oscillators were last brought back to unit length.
    lfo_age: usize,
    /// Absorption filter (pole, gain) per line and the late level, and the frames until they
    /// are next updated.
    absorb_coefs: [(f32, f32); LINES],
    late_gain: f32,
    coef_left: usize,
    scale: f64,
    /// Input frames since the last non-zero one.
    quiet: usize,
    /// Loudest value fed to the lines since the last update.
    window: f32,
    idle: bool,
}

impl Room {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate;
        let ms = |ms: f64| (ms * 1e-3 * sr).ceil() as usize;
        let pre_max = ms(PRE_DELAY_MS + PRE_DELAY_SIZE_MS + EARLY_MAX_MS * MAX_SCALE) + 4;
        let line_max = ms(LENGTHS_MS[LINES - 1] * MAX_SCALE + 2.0 * MOD_MS) + 4;
        let diffuse_frames = DIFFUSE_MS.map(|side| side.map(|d| ms(d).max(1)));
        let mut room = Self {
            sample_rate,
            high_pass: [Svf::default(); 2],
            high_pass_coefs: SvfCoefs::new(HIGH_PASS, 0.6, sr),
            low_pass: [OnePole::default(); 2],
            pre: [DelayLine::new(pre_max), DelayLine::new(pre_max)],
            diffusers: diffuse_frames.map(|side| side.map(DelayLine::new)),
            diffuse_frames,
            lines: (0..LINES).map(|_| DelayLine::new(line_max)).collect(),
            absorb: [0.0; LINES],
            lfo: [[1.0, 0.0]; LINES],
            turn: MOD_RATES.map(|rate| {
                let w = TAU * rate / sr;
                [w.cos(), w.sin()]
            }),
            lfo_age: 0,
            absorb_coefs: [(0.0, 0.0); LINES],
            late_gain: 0.0,
            coef_left: 0,
            scale: MIN_SCALE + 0.5 * SCALE_RANGE,
            quiet: 0,
            window: 0.0,
            idle: true,
        };
        room.clear();
        room
    }

    /// Whether the room is silent and has nothing left to ring.
    pub fn idle(&self) -> bool {
        self.idle
    }

    /// Silences the room at once.
    pub fn clear(&mut self) {
        for f in &mut self.high_pass {
            f.reset();
        }
        for f in &mut self.low_pass {
            f.reset();
        }
        for line in self.pre.iter_mut().chain(self.diffusers.iter_mut().flatten()).chain(self.lines.iter_mut()) {
            line.clear();
        }
        self.absorb = [0.0; LINES];
        for (k, lfo) in self.lfo.iter_mut().enumerate() {
            let phase = k as f64 * TAU / LINES as f64;
            *lfo = [phase.cos(), phase.sin()];
        }
        self.lfo_age = 0;
        self.coef_left = 0;
        self.window = 0.0;
        self.quiet = usize::MAX / 2;
        self.idle = true;
    }

    /// Writes the room's answer to `input` into `output` (all four as long). Returns false, with
    /// `output` untouched, when the room is idle and the input silent.
    pub fn process(&mut self, input: [&[f32]; 2], output: [&mut [f32]; 2], p: &RoomParams) -> bool {
        let [in_l, in_r] = input;
        let [out_l, out_r] = output;
        let n = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        let target = MIN_SCALE + SCALE_RANGE * f64::from(p.size.clamp(0.0, 1.0));
        let mut start = 0;
        if self.idle {
            // It wakes at the first sound, wherever that falls in the block.
            let Some(first) = (0..n).find(|&i| in_l[i] != 0.0 || in_r[i] != 0.0) else { return false };
            self.idle = false;
            self.scale = target;
            self.quiet = 0;
            out_l[..first].fill(0.0);
            out_r[..first].fill(0.0);
            start = first;
        }
        let sr = self.sample_rate;
        let damp = f64::from(p.damp.clamp(0.0, 1.0));
        let decay = f64::from(p.decay.clamp(0.1, 4.0));
        let low_pass = one_pole_coef(LOW_PASS * (-LOW_PASS_OCTAVES * damp).exp2(), sr);
        let hf_decay = decay * (HF_RATIO[0] + (HF_RATIO[1] - HF_RATIO[0]) * damp);
        let frames_per_ms = 1e-3 * sr;
        let scale_coef = dsp_kit::smooth::coef(SCALE_TIME, sr);
        let depth = MOD_MS * frames_per_ms;
        let late_norm = LATE_GAIN * (REF_DECAY / decay).powf(0.25);
        // The tail is over once the input has been silent for longer than the reflections
        // reach and what circulates is inaudible.
        let reach = ((PRE_DELAY_MS + PRE_DELAY_SIZE_MS + EARLY_MAX_MS * MAX_SCALE) * frames_per_ms + QUIET * sr) as usize;
        let mut level = 0.0f32;
        // Read positions, worked out again only when the size has moved.
        let mut at_scale = f64::NAN;
        let mut early_at = [[(0, 0.0f32); 8]; 2];
        let mut diffuse_at = [(0, 0.0f32); 2];
        let mut line_base = [0.0f64; LINES];
        for i in start..n {
            self.quiet = if in_l[i] == 0.0 && in_r[i] == 0.0 { self.quiet.saturating_add(1) } else { 0 };
            if self.coef_left == 0 {
                if self.quiet >= reach && self.window < IDLE_LEVEL {
                    self.clear();
                    out_l[i..n].fill(0.0);
                    out_r[i..n].fill(0.0);
                    return true;
                }
                self.window = 0.0;
            }
            self.scale = dsp_kit::smooth::follow(self.scale, target, scale_coef, 1e-9);
            let fs = self.scale * frames_per_ms;
            if self.coef_left == 0 {
                self.coef_left = COEF_FRAMES;
                // Absorption per line: a one-pole low-pass whose gain at 0 Hz makes the line
                // lose 60 dB in `decay` seconds, and at Nyquist in `hf_decay`.
                for (k, coefs) in self.absorb_coefs.iter_mut().enumerate() {
                    let length = LENGTHS_MS[k] * fs;
                    let low = 10f64.powf(-3.0 * length / (decay * sr));
                    let high = 10f64.powf(-3.0 * length / (hf_decay * sr));
                    let r = high / low;
                    let a = (1.0 - r) / (1.0 + r);
                    *coefs = (a as f32, (low * (1.0 - a)) as f32);
                }
                self.late_gain = (late_norm * (self.scale / REF_SCALE).sqrt()) as f32;
            }
            self.coef_left -= 1;
            if self.scale != at_scale {
                at_scale = self.scale;
                // The pre-delay follows the gliding size too.
                let size = (self.scale - MIN_SCALE) / SCALE_RANGE;
                let pre_delay = (PRE_DELAY_MS + PRE_DELAY_SIZE_MS * size) * frames_per_ms;
                for (at, taps) in early_at.iter_mut().zip(&EARLY) {
                    for (at, &(ms, _, from)) in at.iter_mut().zip(taps) {
                        *at = position(&self.pre[from], pre_delay + ms * fs);
                    }
                }
                for (at, line) in diffuse_at.iter_mut().zip(&self.pre) {
                    *at = position(line, pre_delay);
                }
                for (base, ms) in line_base.iter_mut().zip(LENGTHS_MS) {
                    *base = ms * fs;
                }
            }
            let mut x = [in_l[i], in_r[i]];
            for c in 0..2 {
                let high = self.high_pass[c].tick(&self.high_pass_coefs, x[c]).high;
                x[c] = self.low_pass[c].low(low_pass, high);
                self.pre[c].push(x[c]);
            }
            // Early reflections.
            let mut early = [0.0f32; 2];
            for (side, taps) in EARLY.iter().enumerate() {
                for (&(_, gain, from), &at) in taps.iter().zip(&early_at[side]) {
                    early[side] += gain * read_at(&self.pre[from], at);
                }
            }
            // Diffused input to the late part.
            let mut diffused = [0.0f32; 2];
            for c in 0..2 {
                let mut v = read_at(&self.pre[c], diffuse_at[c]);
                for (line, &d) in self.diffusers[c].iter_mut().zip(&self.diffuse_frames[c]) {
                    let delayed = line.tap(d);
                    let w = v + DIFFUSE_GAIN * delayed;
                    line.push(w);
                    v = delayed - DIFFUSE_GAIN * w;
                }
                diffused[c] = v;
            }
            // Late: read, absorb, mix, feed back.
            // Each step in its own loop over the lines, so the arithmetic ones run side by side.
            let mut d = [0.0f64; LINES];
            for k in 0..LINES {
                let [c, s] = self.lfo[k];
                let [tc, ts] = self.turn[k];
                self.lfo[k] = [c * tc - s * ts, s * tc + c * ts];
                d[k] = line_base[k] + depth * s;
            }
            let mut y = [0.0f32; LINES];
            for k in 0..LINES {
                y[k] = self.lines[k].read_cubic(d[k]);
            }
            for k in 0..LINES {
                let (a, b) = self.absorb_coefs[k];
                self.absorb[k] = b * y[k] + a * self.absorb[k];
                y[k] = self.absorb[k];
            }
            let mut late = [0.0f32; 2];
            for side in 0..2 {
                late[side] = self.late_gain * y.iter().zip(&OUT_SIGNS[side]).map(|(v, s)| v * s).sum::<f32>();
            }
            hadamard(&mut y);
            for k in 0..LINES {
                let v = y[k] + IN_GAIN * (IN_SIGNS[0][k] * diffused[0] + IN_SIGNS[1][k] * diffused[1]);
                level = level.max(v.abs());
                self.window = self.window.max(v.abs());
                self.lines[k].push(v);
            }
            out_l[i] = EARLY_GAIN * early[0] + late[0];
            out_r[i] = EARLY_GAIN * early[1] + late[1];
            // On a fixed grid, so the result does not depend on block sizes.
            self.lfo_age += 1;
            if self.lfo_age == LFO_RENORM {
                self.lfo_age = 0;
                for lfo in &mut self.lfo {
                    let norm = 1.0 / (lfo[0] * lfo[0] + lfo[1] * lfo[1]).sqrt();
                    lfo[0] *= norm;
                    lfo[1] *= norm;
                }
            }
        }
        for f in &mut self.high_pass {
            f.flush();
        }
        for f in &mut self.low_pass {
            f.flush();
        }
        for a in &mut self.absorb {
            if !(a.abs() >= 1e-25) {
                *a = 0.0;
            }
        }
        if !level.is_finite() {
            self.clear();
            out_l[..n].fill(0.0);
            out_r[..n].fill(0.0);
        }
        true
    }
}

/// Where [`DelayLine::read_linear`] reads for a delay of `d`: the whole delay and the fraction.
#[inline]
fn position(line: &DelayLine, d: f64) -> (usize, f32) {
    let d = if d >= 1.0 { d.min(line.max_delay() as f64) } else { 1.0 };
    let i = d as usize;
    (i, (d - i as f64) as f32)
}

/// [`DelayLine::read_linear`] at a [`position`].
#[inline]
fn read_at(line: &DelayLine, (i, f): (usize, f32)) -> f32 {
    let a = line.tap(i);
    if f == 0.0 {
        return a;
    }
    a + (line.tap(i + 1) - a) * f
}

/// The Hadamard transform, scaled to keep energy.
#[inline]
fn hadamard(x: &mut [f32; LINES]) {
    let mut h = 1;
    while h < LINES {
        for i in (0..LINES).step_by(2 * h) {
            for j in i..i + h {
                let (a, b) = (x[j], x[j + h]);
                x[j] = a + b;
                x[j + h] = a - b;
            }
        }
        h *= 2;
    }
    let norm = 1.0 / (LINES as f32).sqrt();
    for v in x.iter_mut() {
        *v *= norm;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// The room's answer to a click on both sides, until it idles (or `max` frames).
    fn impulse_response(p: RoomParams, sr: f64, max: usize) -> (Vec<f32>, Vec<f32>, bool) {
        let mut room = Room::new(sr);
        let block = 256;
        let (mut l, mut r) = (Vec::new(), Vec::new());
        let mut input = [vec![0.0f32; block], vec![0.0f32; block]];
        input[0][0] = 1.0;
        input[1][0] = 1.0;
        let mut out = [vec![0.0f32; block], vec![0.0f32; block]];
        while l.len() < max {
            let [ol, or] = &mut out;
            if !room.process([&input[0], &input[1]], [ol, or], &p) {
                return (l, r, true);
            }
            l.extend_from_slice(&out[0]);
            r.extend_from_slice(&out[1]);
            input[0][0] = 0.0;
            input[1][0] = 0.0;
        }
        (l, r, false)
    }

    /// Time for the energy still to come (Schroeder integral) to fall from -5 to -35 dB, doubled.
    fn t60(x: &[f32], sr: f64) -> f64 {
        let mut remaining: Vec<f64> = vec![0.0; x.len() + 1];
        for i in (0..x.len()).rev() {
            remaining[i] = remaining[i + 1] + f64::from(x[i]).powi(2);
        }
        let total = remaining[0];
        let at = |db: f64| remaining.iter().position(|&e| 10.0 * (e / total).log10() < db).unwrap();
        2.0 * (at(-35.0) - at(-5.0)) as f64 / sr
    }

    #[test]
    fn the_tail_lasts_about_the_decay_time_and_then_ends() {
        for decay in [0.3f32, 0.8, 2.0] {
            for size in [0.1f32, 0.5, 0.9] {
                let p = RoomParams { size, decay, damp: 0.5 };
                let (l, r, idle) = impulse_response(p, SR, (12.0 * SR) as usize);
                assert!(idle, "decay {decay} size {size} never ends");
                let both: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
                let measured = t60(&both, SR);
                assert!(
                    (measured / f64::from(decay) - 1.0).abs() < 0.3,
                    "decay {decay} size {size}: measured {measured:.3} s"
                );
                assert!(l.len() as f64 / SR < 2.0 * f64::from(decay) + 0.5, "{decay} {size}: ends after {} s", l.len() as f64 / SR);
                assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 1.0));
            }
        }
    }

    #[test]
    fn the_room_is_stereo_and_does_not_ring_at_one_pitch() {
        let p = RoomParams { size: 0.4, decay: 1.5, damp: 0.3 };
        let (l, r, _) = impulse_response(p, SR, (2.0 * SR) as usize);
        // Left and right differ: correlation well below 1.
        let window = &(4800..48_000);
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
        let corr = dot(&l[window.clone()], &r[window.clone()])
            / (dot(&l[window.clone()], &l[window.clone()]) * dot(&r[window.clone()], &r[window.clone()])).sqrt();
        assert!(corr.abs() < 0.3, "{corr}");
        // No strong period in the tail: its autocorrelation stays low past a few ms.
        for size in [0.1, 0.4, 0.9] {
            let (l, _, _) = impulse_response(RoomParams { size, ..p }, SR, (2.0 * SR) as usize);
            let tail = &l[9600..33_600];
            let energy = dot(tail, tail);
            let worst =
                (48..2400).map(|lag| dot(&tail[..tail.len() - lag], &tail[lag..]) / energy).fold(0.0f64, |m, c| m.max(c.abs()));
            assert!(worst < 0.2, "size {size}: {worst}");
        }
    }

    #[test]
    fn damping_darkens_the_tail() {
        let bright = impulse_response(RoomParams { size: 0.5, decay: 1.0, damp: 0.0 }, SR, 48_000).0;
        let dark = impulse_response(RoomParams { size: 0.5, decay: 1.0, damp: 1.0 }, SR, 48_000).0;
        // Share of the tail's energy in the top (first difference), 100..400 ms.
        let top = |x: &[f32]| {
            let x = &x[4800..19_200];
            let diff: f64 = x.windows(2).map(|w| f64::from(w[1] - w[0]).powi(2)).sum();
            diff / x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()
        };
        assert!(top(&dark) < 0.5 * top(&bright), "{} vs {}", top(&dark), top(&bright));
    }

    #[test]
    fn the_room_sounds_alike_at_other_sample_rates() {
        let p = RoomParams { size: 0.5, decay: 1.0, damp: 0.5 };
        for sr in [44_100.0, 96_000.0] {
            let (l, r, idle) = impulse_response(p, sr, (6.0 * sr) as usize);
            assert!(idle);
            let both: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
            let measured = t60(&both, sr);
            assert!((measured - 1.0).abs() < 0.3, "{sr}: {measured}");
        }
    }

    #[test]
    fn changing_the_size_glides_without_a_click() {
        // A steady low tone into the room, its size changed at a block boundary.
        for (from, to) in [(0.0f32, 1.0f32), (1.0, 0.0), (0.4, 0.45)] {
            let mut room = Room::new(SR);
            let block = 64;
            let mut p = RoomParams { size: from, decay: 0.8, damp: 0.5 };
            let (mut ol, mut or) = (vec![0.0f32; block], vec![0.0f32; block]);
            let mut wet = Vec::new();
            while wet.len() < 60_000 {
                if wet.len() == 48_000 {
                    p.size = to;
                }
                let at = wet.len();
                let input: Vec<f32> = (at..at + block).map(|k| 0.5 * (TAU * 60.0 * k as f64 / SR).sin() as f32).collect();
                room.process([&input, &input], [&mut ol, &mut or], &p);
                wet.extend_from_slice(&ol);
            }
            let step = |a: usize, b: usize| (a..b).map(|k| (wet[k + 1] - wet[k]).abs()).fold(0.0f32, f32::max);
            let (before, at) = (step(40_000, 47_990), step(47_990, 48_100));
            assert!(at < 1.5 * before, "size {from} -> {to}: steps of {before} before, {at} at the change");
        }
    }

    #[test]
    fn the_room_is_stable_and_ends_at_its_extremes() {
        for size in [0.0f32, 1.0] {
            for (decay, damp) in [(4.0f32, 0.0f32), (0.1, 1.0), (4.0, 1.0), (0.1, 0.0)] {
                let p = RoomParams { size, decay, damp };
                let (l, r, idle) = impulse_response(p, SR, (20.0 * SR) as usize);
                assert!(idle, "{p:?} never ends");
                assert!(l.iter().chain(&r).all(|v| v.is_finite() && v.abs() < 1.0), "{p:?}");
                assert!(l.len() as f64 / SR < 2.0 * f64::from(decay) + 0.6, "{p:?}: ends after {} s", l.len() as f64 / SR);
                if decay > 1.0 {
                    let both: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a + b).collect();
                    let measured = t60(&both, SR);
                    assert!((measured / f64::from(decay) - 1.0).abs() < 0.3, "{p:?}: measured {measured:.2} s");
                }
            }
        }
    }

    #[test]
    fn the_room_is_about_as_loud_at_any_size_and_decay() {
        let energy = |size: f32, decay: f32| {
            let (l, r, _) = impulse_response(RoomParams { size, decay, damp: 0.5 }, SR, (12.0 * SR) as usize);
            l.iter().chain(&r).map(|&v| f64::from(v).powi(2)).sum::<f64>()
        };
        let reference = energy(0.4, 0.8);
        for (size, decay) in [(0.0, 4.0), (1.0, 4.0), (0.0, 0.8), (1.0, 0.8), (0.0, 0.2), (1.0, 0.2), (0.4, 4.0), (0.4, 0.2)] {
            let db = 10.0 * (energy(size, decay) / reference).log10();
            assert!(db.abs() < 5.0, "size {size}, decay {decay}: {db:+.1} dB");
        }
    }
}
