//! Building blocks the models share: a bank of decaying modes, noise, strike pulses, fades and
//! soft clipping. Everything here works on fixed arrays and never allocates.

use std::f64::consts::PI;

/// Frames between control updates (pitch bends, end-of-hit checks). Counted in frames from the
/// start of the hit, so the output does not depend on how the host splits its blocks.
pub(crate) const BLOCK: usize = 32;
/// Most modes one voice rings at once.
pub(crate) const MAX_MODES: usize = 160;
/// Highest mode, Hz: the same at every sample rate from 44.1 kHz up.
pub(crate) const TOP_HZ: f64 = 20_000.0;
const LANES: usize = 8;
const GROUPS: usize = MAX_MODES / LANES;
/// Below this (−90 dBFS) a hit is over.
pub(crate) const SILENCE: f32 = 3.2e-5;
/// ln(1000): a T60 of `t` seconds is a time constant of `t / LN_1000`.
pub(crate) const LN_1000: f64 = 6.907_755_278_982_137;
/// The sample rate noise levels are set for; other rates scale white noise so that filtered
/// noise keeps its level.
const REFERENCE_RATE: f64 = 48_000.0;

/// Per-frame factor of an exponential decay falling 60 dB in `t60` seconds.
pub(crate) fn decay_factor(t60: f64, sample_rate: f64) -> f32 {
    let frames = t60.max(1e-5) * sample_rate;
    (-LN_1000 / frames).exp() as f32
}

/// Per-frame factor of an exponential decay with time constant `tau` seconds.
pub(crate) fn tau_factor(tau: f64, sample_rate: f64) -> f32 {
    (-1.0 / (tau.max(1e-6) * sample_rate)).exp() as f32
}

/// Gain that keeps white noise filtered to a band at the same level at any sample rate.
pub(crate) fn noise_scale(sample_rate: f64) -> f32 {
    (sample_rate / REFERENCE_RATE).sqrt() as f32
}

/// Decibels to gain.
pub(crate) fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// Linear interpolation.
pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Equal-ratio interpolation between two positive values.
pub(crate) fn lerp_log(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t)
}

/// Smooth saturation: odd, slope 1 at zero, reaches ±1 at ±3 and stays there.
#[inline]
pub(crate) fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// The last stage of every voice: transparent below −3 dBFS, then bends smoothly towards
/// −0.2 dBFS so that no setting can clip. Anything not finite becomes silence.
#[inline]
pub(crate) fn ceiling(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    const TOP: f32 = 0.977;
    let a = x.abs();
    if a <= KNEE {
        x
    } else if a.is_finite() {
        (KNEE + (TOP - KNEE) * soft((a - KNEE) / (TOP - KNEE))).copysign(x)
    } else {
        0.0
    }
}

/// A 32-bit pseudo-random generator: plenty for noise, cheap, and the same sequence for the same
/// seed on every machine.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(hash(seed) | 1)
    }

    #[inline]
    pub fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform in -1..1.
    #[inline]
    pub fn noise(&mut self) -> f32 {
        (self.next() as i32) as f32 * (1.0 / 2_147_483_648.0)
    }

    /// Uniform in 0..1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

/// Scrambles a number into an unrelated one (lowbias32).
pub(crate) fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[derive(Clone, Copy, Default)]
struct Group {
    re: [f32; LANES],
    im: [f32; LANES],
    /// The per-frame rotation and decay, r·e^(iω).
    cr: [f32; LANES],
    ci: [f32; LANES],
    /// Gain of the strike input.
    a: [f32; LANES],
    /// Gain of the feed input.
    b: [f32; LANES],
}

/// A bank of decaying sinusoidal modes. Each mode is a complex one-pole resonator: a phasor that
/// turns by its frequency and shrinks by its decay every frame. Two inputs drive all modes, each
/// mode with its own gain: the strike (a short pulse or burst at the start of the hit) and the
/// feed (noise that keeps exciting the modes for as long as it lasts). The output is the sum of
/// the imaginary parts, so a struck mode starts at zero, in sine phase, without a click.
///
/// Changing a mode's frequency keeps its amplitude and phase, so pitch can bend freely.
pub(crate) struct Modes {
    groups: [Group; GROUPS],
    len: usize,
    /// Base angular frequency (radians per frame) and decay per frame of each mode, kept to
    /// recompute the rotations when the pitch bends.
    w: [f32; MAX_MODES],
    r: [f32; MAX_MODES],
    ratio: f32,
    /// Cosine and sine of each mode's rotation as bent, before any flutter.
    c0: [f32; MAX_MODES],
    s0: [f32; MAX_MODES],
    flutter: Flutter,
}

/// The slow wobble of every mode (see [`Modes::set_flutter`]): a phasor per mode turning at its
/// own rate, its rotation per control block, and the amplitude factor it last applied.
struct Flutter {
    amp: f32,
    freq: f32,
    re: [f32; MAX_MODES],
    im: [f32; MAX_MODES],
    c: [f32; MAX_MODES],
    s: [f32; MAX_MODES],
    last: [f32; MAX_MODES],
}

impl Flutter {
    const OFF: Self = Self {
        amp: 0.0,
        freq: 0.0,
        re: [1.0; MAX_MODES],
        im: [0.0; MAX_MODES],
        c: [1.0; MAX_MODES],
        s: [0.0; MAX_MODES],
        last: [1.0; MAX_MODES],
    };
}

impl Modes {
    pub fn new() -> Self {
        Self {
            groups: [Group::default(); GROUPS],
            len: 0,
            w: [0.0; MAX_MODES],
            r: [0.0; MAX_MODES],
            ratio: 1.0,
            c0: [1.0; MAX_MODES],
            s0: [0.0; MAX_MODES],
            flutter: Flutter::OFF,
        }
    }

    pub fn clear(&mut self) {
        let used = self.len.div_ceil(LANES);
        for g in &mut self.groups[..used] {
            *g = Group::default();
        }
        self.len = 0;
        self.ratio = 1.0;
        self.flutter.amp = 0.0;
        self.flutter.freq = 0.0;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// Adds a mode at `hz` ringing for `t60` seconds. `strike` scales the strike input: a pulse of
    /// unit area leaves the mode at that amplitude. `feed` scales the feed input so that unit
    /// white noise held on keeps the mode at about that RMS level, whatever its decay. Modes above
    /// [`TOP_HZ`] (inaudible, and missing at 44.1 kHz), too close to Nyquist, or beyond capacity
    /// are skipped.
    pub fn add(&mut self, hz: f64, t60: f64, strike: f32, feed: f32, sample_rate: f64) {
        if self.len >= MAX_MODES || !(hz > 0.0 && hz < TOP_HZ.min(0.46 * sample_rate)) {
            return;
        }
        let w = 2.0 * PI * hz / sample_rate;
        let r = f64::from(decay_factor(t60, sample_rate));
        let k = self.len;
        self.w[k] = w as f32;
        self.r[k] = r as f32;
        let g = &mut self.groups[k / LANES];
        let l = k % LANES;
        let ratio = f64::from(self.ratio);
        let (sin, cos) = (w * ratio).sin_cos();
        self.c0[k] = cos as f32;
        self.s0[k] = sin as f32;
        g.cr[l] = (r * cos) as f32;
        g.ci[l] = (r * sin) as f32;
        g.a[l] = strike;
        g.b[l] = feed * (1.0 - r * r).max(0.0).sqrt() as f32;
        g.re[l] = 0.0;
        g.im[l] = 0.0;
        self.len += 1;
    }

    /// Multiplies every frequency by `ratio` (relative to the frequencies the modes were added
    /// at). Modes pushed past Nyquist stop turning instead of folding back.
    pub fn bend(&mut self, ratio: f32) {
        if ratio == self.ratio {
            return;
        }
        self.ratio = ratio;
        for k in 0..self.len {
            let w = (self.w[k] * ratio).min(0.95 * std::f32::consts::PI);
            let (s, c) = w.sin_cos();
            self.c0[k] = c;
            self.s0[k] = s;
            let g = &mut self.groups[k / LANES];
            g.cr[k % LANES] = self.r[k] * c;
            g.ci[k % LANES] = self.r[k] * s;
        }
    }

    /// Makes every mode wobble slowly from now on, as the modes of a real plate trade energy:
    /// its amplitude by up to ±`amp` (a fraction) and its frequency by up to ±`freq` (a
    /// fraction), each at its own rate between `slow` and `fast` Hz and from its own phase, drawn
    /// from `rng`. Call once the modes are added; [`Modes::flutter`] moves it on.
    pub fn set_flutter(&mut self, amp: f32, freq: f32, slow: f64, fast: f64, rng: &mut Rng, sample_rate: f64) {
        let f = &mut self.flutter;
        f.amp = amp.clamp(0.0, 0.9);
        f.freq = freq.max(0.0);
        for k in 0..self.len {
            let rate = slow * (fast / slow).powf(f64::from(rng.unit()));
            let step = 2.0 * PI * rate * BLOCK as f64 / sample_rate;
            let phase = 2.0 * PI * f64::from(rng.unit());
            f.re[k] = phase.cos() as f32;
            f.im[k] = phase.sin() as f32;
            f.c[k] = step.cos() as f32;
            f.s[k] = step.sin() as f32;
            // Start each mode at the amplitude its wobble has now, so nothing jumps.
            f.last[k] = 1.0 + f.amp * f.im[k];
        }
    }

    /// Moves the wobble on by one control block (does nothing unless [`Modes::set_flutter`] was
    /// called for this hit).
    pub fn flutter(&mut self) {
        let f = &mut self.flutter;
        if f.amp == 0.0 && f.freq == 0.0 {
            return;
        }
        for k in 0..self.len {
            let re = f.re[k] * f.c[k] - f.im[k] * f.s[k];
            let im = f.re[k] * f.s[k] + f.im[k] * f.c[k];
            f.re[k] = re;
            f.im[k] = im;
            let a = 1.0 + f.amp * im;
            let m = a / f.last[k];
            f.last[k] = a;
            // A small turn added to the rotation, kept on the circle to second order.
            let d = f.freq * self.w[k] * self.ratio * re;
            let norm = self.r[k] * (1.0 - 0.5 * d * d);
            let g = &mut self.groups[k / LANES];
            let l = k % LANES;
            g.re[l] *= m;
            g.im[l] *= m;
            g.cr[l] = (self.c0[k] - d * self.s0[k]) * norm;
            g.ci[l] = (self.s0[k] + d * self.c0[k]) * norm;
        }
    }

    /// Runs the modes for `out.len()` frames (at most [`BLOCK`]), adding their sum to `out`.
    pub fn run(&mut self, strike: &[f32], feed: &[f32], out: &mut [f32]) {
        let n = out.len().min(BLOCK).min(strike.len()).min(feed.len());
        let mut acc = [[0.0f32; LANES]; BLOCK];
        let used = self.len.div_ceil(LANES);
        for g in &mut self.groups[..used] {
            let (mut re, mut im) = (g.re, g.im);
            for i in 0..n {
                let (s, f) = (strike[i], feed[i]);
                let a = &mut acc[i];
                for l in 0..LANES {
                    let r = re[l] * g.cr[l] - im[l] * g.ci[l] + g.a[l] * s + g.b[l] * f;
                    let m = re[l] * g.ci[l] + im[l] * g.cr[l];
                    re[l] = r;
                    im[l] = m;
                    a[l] += m;
                }
            }
            g.re = re;
            g.im = im;
        }
        for (o, a) in out[..n].iter_mut().zip(&acc) {
            *o += a.iter().sum::<f32>();
        }
    }

    /// An upper bound of what the modes can still put out. Zeroes modes that have died away so
    /// they never linger as denormals.
    pub fn level(&mut self) -> f32 {
        let used = self.len.div_ceil(LANES);
        let f = &self.flutter;
        let mut sum = 0.0f32;
        for (j, g) in self.groups[..used].iter_mut().enumerate() {
            for l in 0..LANES {
                let m = (g.re[l] * g.re[l] + g.im[l] * g.im[l]).sqrt();
                if m < 1e-12 || !m.is_finite() {
                    g.re[l] = 0.0;
                    g.im[l] = 0.0;
                } else {
                    // A wobbling mode may still grow back to the top of its wobble.
                    sum += if f.amp > 0.0 { m * (1.0 + f.amp) / f.last[j * LANES + l] } else { m };
                }
            }
        }
        sum
    }
}

/// One-pole lowpass with its own coefficient.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct OnePoleLow {
    y: f32,
    coef: f32,
}

impl OnePoleLow {
    pub fn new(cutoff: f64, sample_rate: f64) -> Self {
        Self { y: 0.0, coef: dsp_kit::filter::one_pole_coef(cutoff.min(0.45 * sample_rate), sample_rate) }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.y += self.coef * (x - self.y);
        self.y
    }

    /// Zeroes a state that has decayed to nothing, before it turns denormal.
    pub fn flush(&mut self) {
        if self.y.abs() < 1e-15 {
            self.y = 0.0;
        }
    }
}

/// One complex resonator on its own, for following a single mode sample by sample.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Resonator {
    pub re: f32,
    pub im: f32,
    w: f32,
    r: f32,
    cr: f32,
    ci: f32,
}

impl Resonator {
    pub fn new(hz: f64, t60: f64, sample_rate: f64) -> Self {
        let w = (2.0 * PI * hz / sample_rate).min(0.95 * PI);
        let r = f64::from(decay_factor(t60, sample_rate));
        Self { re: 0.0, im: 0.0, w: w as f32, r: r as f32, cr: (r * w.cos()) as f32, ci: (r * w.sin()) as f32 }
    }

    pub fn bend(&mut self, ratio: f32) {
        let (s, c) = (self.w * ratio).min(0.95 * std::f32::consts::PI).sin_cos();
        self.cr = self.r * c;
        self.ci = self.r * s;
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let r = self.re * self.cr - self.im * self.ci + x;
        self.im = self.re * self.ci + self.im * self.cr;
        self.re = r;
        self.im
    }

    /// Amplitude (roughly: the larger of the two parts plus half the smaller).
    #[inline]
    pub fn magnitude(&self) -> f32 {
        let (a, b) = (self.re.abs(), self.im.abs());
        a.max(b) + 0.5 * a.min(b)
    }
}

/// Half a sine `seconds` long with the given area: one force pulse.
#[derive(Clone, Copy, Debug, Default)]
struct HalfSine {
    i: u32,
    len: u32,
    step: f32,
    amp: f32,
}

impl HalfSine {
    fn new(seconds: f64, area: f32, sample_rate: f64) -> Self {
        // Exactly `seconds` long, sampled at the frames' centres, so that the pulse (and the
        // nulls of its spectrum) is the same at any sample rate rather than rounded to frames.
        let frames = (seconds * sample_rate).clamp(1.0, 8192.0);
        let len = (frames - 0.5).ceil().max(1.0) as u32;
        let step = PI / frames;
        // The sum of sin(step (i + 1/2)) over the frames.
        let sum = (f64::from(len) * step / 2.0).sin().powi(2) / (step / 2.0).sin();
        Self { i: 0, len, step: step as f32, amp: (f64::from(area) / sum) as f32 }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        if self.i < self.len {
            let v = self.amp * (self.step * (self.i as f32 + 0.5)).sin();
            self.i += 1;
            v
        } else {
            0.0
        }
    }
}

/// The force of a stick or beater on a skin, with unit area so the low modes it strikes ring
/// at the amplitude they are given whatever the contact time. Mostly half a sine `seconds` long:
/// shorter contact reaches higher modes, which is what makes hard hits bright. A real tip also
/// has a sharp edge as it first meets the head, so `edge` of the area comes as a pulse an eighth
/// as long; without it the smooth pulse would leave the upper modes almost silent.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pulse {
    body: HalfSine,
    edge: HalfSine,
}

impl Pulse {
    pub fn new(seconds: f64, area: f32, sample_rate: f64) -> Self {
        Self::with_edge(seconds, area, 0.0, sample_rate)
    }

    pub fn with_edge(seconds: f64, area: f32, edge: f32, sample_rate: f64) -> Self {
        let edge = edge.clamp(0.0, 1.0);
        Self {
            body: HalfSine::new(seconds, area * (1.0 - edge), sample_rate),
            edge: HalfSine::new(seconds / 8.0, area * edge, sample_rate),
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        self.body.next() + self.edge.next()
    }

    pub fn done(&self) -> bool {
        self.body.i >= self.body.len && self.edge.i >= self.edge.len
    }
}

/// An envelope that rises linearly for `attack` seconds then falls exponentially with time
/// constant `tau`. Starts at the given level.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Burst {
    level: f32,
    rise: f32,
    peak: f32,
    fall: f32,
    rising: bool,
}

impl Burst {
    pub fn new(peak: f32, attack: f64, tau: f64, sample_rate: f64) -> Self {
        let frames = (attack * sample_rate).max(1.0);
        Self { level: 0.0, rise: peak / frames as f32, peak, fall: tau_factor(tau, sample_rate), rising: true }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.rising {
            self.level += self.rise;
            if self.level >= self.peak {
                self.level = self.peak;
                self.rising = false;
            }
        } else {
            self.level *= self.fall;
            // Stop before the level sinks into denormals, which are slow to compute with.
            if self.level < 1e-15 {
                self.level = 0.0;
            }
        }
        self.level
    }

    /// The level now; for end-of-hit checks.
    pub fn level(&self) -> f32 {
        if self.rising {
            self.peak
        } else {
            self.level
        }
    }
}

/// The fade of a choke: two one-pole lowpasses in series falling from 1 to 0, so the fade starts
/// gently (no corner, no click) and still reaches −90 dB quickly.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fade {
    g1: f32,
    g2: f32,
    k: f32,
}

impl Default for Fade {
    fn default() -> Self {
        Self { g1: 1.0, g2: 1.0, k: 0.0 }
    }
}

impl Fade {
    /// Fades to −60 dB in about `seconds` (−90 dB about half as long again). A second call only
    /// ever speeds the fade up.
    pub fn start(&mut self, seconds: f64, sample_rate: f64) {
        // With two equal poles the level is e^-x (1 + x), x = t / tau: -60 dB near x = 9.2.
        let tau = (seconds / 9.2).max(1e-4);
        let k = (1.0 - (-1.0 / (tau * sample_rate)).exp()) as f32;
        self.k = self.k.max(k);
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        self.g1 -= self.k * self.g1;
        self.g2 += self.k * (self.g1 - self.g2);
        self.g2
    }

    pub fn gain(&self) -> f32 {
        self.g2
    }
}

/// Bessel function of the first kind, J_m(x), by its power series. Accurate for the arguments
/// a drum head needs (x up to about 20).
pub(crate) fn bessel_j(m: u32, x: f64) -> f64 {
    let half = x / 2.0;
    let mut term = 1.0;
    for k in 1..=m {
        term *= half / f64::from(k);
    }
    let mut sum = term;
    let q = -half * half;
    for k in 1..60 {
        term *= q / (f64::from(k) * f64::from(k + m));
        sum += term;
        if term.abs() < 1e-14 * sum.abs().max(1e-30) {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_struck_mode_rings_at_its_frequency_and_decays_by_its_t60() {
        let sr = 48_000.0;
        let mut modes = Modes::new();
        modes.add(1000.0, 0.5, 1.0, 0.0, sr);
        let mut strike = [0.0f32; BLOCK];
        strike[0] = 1.0;
        let zero = [0.0f32; BLOCK];
        let mut out = vec![];
        for b in 0..1500 {
            let mut block = [0.0f32; BLOCK];
            modes.run(if b == 0 { &strike } else { &zero }, &zero, &mut block);
            out.extend_from_slice(&block);
        }
        // Zero crossings over the first 0.1 s: 2 per cycle.
        let crossings = out[..4800].windows(2).filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0)).count();
        assert!((199..=201).contains(&crossings), "{crossings}");
        let peak = |a: usize| out[a..a + 480].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let fall = 20.0 * (peak(24_000) / peak(0)).log10();
        assert!((fall + 60.0).abs() < 1.0, "{fall}");
    }

    #[test]
    fn a_pulse_has_unit_area_whatever_its_length() {
        for seconds in [1e-6, 0.0005, 0.003, 0.02] {
            let mut p = Pulse::new(seconds, 1.0, 44_100.0);
            let mut sum = 0.0;
            while !p.done() {
                sum += p.next();
            }
            assert!((sum - 1.0).abs() < 1e-4, "{seconds}: {sum}");
        }
    }

    #[test]
    fn bessel_zeros_are_where_the_membrane_modes_say() {
        assert!(bessel_j(0, 2.4048).abs() < 1e-4);
        assert!(bessel_j(1, 3.8317).abs() < 1e-4);
        assert!(bessel_j(2, 5.1356).abs() < 1e-4);
        assert!(bessel_j(0, 14.9309).abs() < 1e-4);
        assert!((bessel_j(0, 0.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_ceiling_never_reaches_full_scale() {
        for x in [0.5f32, 0.7, 0.9, 1.0, 2.0, 100.0, f32::INFINITY] {
            let y = ceiling(x);
            assert!(y < 1.0 && y >= 0.0, "{x} {y}");
        }
        assert_eq!(ceiling(0.3), 0.3);
        assert_eq!(ceiling(f32::NAN), 0.0);
    }
}
