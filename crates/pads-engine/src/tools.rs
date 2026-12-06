//! Small building blocks shared by the voices, the pads and the main bus: the pan law, the
//! envelope fall, the saturators and a random number generator.

use std::f64::consts::{FRAC_PI_4, SQRT_2};

/// Gain of a level in dB; exactly 1 at 0 dB.
#[inline]
pub(crate) fn db(level: f32) -> f32 {
    if level == 0.0 {
        1.0
    } else {
        10f32.powf(level / 20.0)
    }
}

/// Equal-power pan with unity gain at the centre (so a centred sound is untouched and a sound
/// panned hard to one side is 3 dB louder there). `pan` is clamped to -1..=1.
#[inline]
pub(crate) fn pan_gains(pan: f32) -> [f32; 2] {
    if pan == 0.0 || pan.is_nan() {
        return [1.0, 1.0];
    }
    let theta = (f64::from(pan.clamp(-1.0, 1.0)) + 1.0) * FRAC_PI_4;
    [(SQRT_2 * theta.cos()) as f32, (SQRT_2 * theta.sin()) as f32]
}

/// Level the exponential part of a [`Fall`] reaches at its end (-60 dB), where it is pulled to 0.
const FALL_FLOOR: f64 = 1e-3;

/// A fall from 1 to 0 over a set number of frames, from a straight line (curve 0) to an
/// exponential fall (curve 1, -20 dB per third of the time). Stepped once per frame, so the
/// result does not depend on how frames are grouped into blocks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fall {
    /// Progress, 0..=1.
    x: f64,
    /// `FALL_FLOOR^x`.
    y: f64,
    dx: f64,
    k: f64,
    curve: f64,
}

impl Default for Fall {
    fn default() -> Self {
        Self { x: 0.0, y: 1.0, dx: 0.0, k: 1.0, curve: 0.0 }
    }
}

impl Fall {
    /// Sets the length (keeping the progress, so a change mid-fall does not jump) and shape.
    pub fn set(&mut self, frames: f64, curve: f32) {
        let frames = if frames.is_finite() { frames.max(1.0) } else { 1.0 };
        self.dx = 1.0 / frames;
        self.k = FALL_FLOOR.powf(self.dx);
        self.curve = f64::from(curve.clamp(0.0, 1.0));
    }

    pub fn restart(&mut self) {
        self.x = 0.0;
        self.y = 1.0;
    }

    pub fn done(&self) -> bool {
        // Summing `dx` can fall a hair short of 1.
        self.x >= 1.0 - 1e-9
    }

    /// Whether it has begun to fall.
    pub fn started(&self) -> bool {
        self.x > 0.0
    }

    /// The current value, then one frame on.
    #[inline]
    pub fn next(&mut self) -> f32 {
        let exp = (self.y - FALL_FLOOR) / (1.0 - FALL_FLOOR);
        let v = (1.0 - self.curve) * (1.0 - self.x) + self.curve * exp;
        self.x += self.dx;
        self.y *= self.k;
        v.max(0.0) as f32
    }
}

/// Inputs to the saturators are clamped to this, far past where anything changes.
const MAX_INPUT: f64 = 1.0e4;
/// Below this step between inputs, antialiased shapers use the plain curve at the midpoint.
const MIN_STEP: f64 = 1e-6;

/// Soft saturation: a cubic soft clipper (unity slope at 0, flat at ±1 from ±1.5) after a gain of
/// up to +24 dB, blended in gradually so the lowest settings are close to dry.
///
/// Antialiased to first order on the part of the curve that departs from a straight line only:
/// the difference between the input and the shaped signal is replaced by its mean between
/// consecutive inputs, so quiet signals keep their top end.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Saturator {
    last: [f64; 2],
}

/// Settings of a [`Saturator`] for one drive amount.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Drive {
    gain: f64,
    post: f64,
    wet: f32,
}

impl Drive {
    /// `amount` 0..=1; None when it does nothing.
    pub fn new(amount: f32) -> Option<Self> {
        if !(amount > 0.0) {
            return None;
        }
        let amount = amount.min(1.0);
        let gain = 10f64.powf(f64::from(amount) * 24.0 / 20.0);
        // Peaks come down a little as the drive goes up while the body comes up a lot.
        Some(Self { gain, post: gain.powf(-0.25), wet: (amount * 4.0).min(1.0) })
    }
}

impl Saturator {
    pub fn reset(&mut self) {
        self.last = [0.0; 2];
    }

    #[inline]
    pub fn tick(&mut self, channel: usize, x: f32, d: &Drive) -> f32 {
        let x = finite_or_zero(x);
        let u = finite(d.gain * f64::from(x));
        let last = std::mem::replace(&mut self.last[channel], u);
        // Only the residual is averaged, so on large jumps the sum can overshoot the curve's
        // range: it is held to it.
        let shaped = (u - adaa(u, last, cubic_residual, cubic_residual_integral)).clamp(-1.0, 1.0);
        x + d.wet * ((d.post * shaped) as f32 - x)
    }
}

/// `u` minus the cubic soft clipper of `u`.
#[inline]
fn cubic_residual(u: f64) -> f64 {
    let a = u.abs();
    if a <= 1.5 {
        4.0 / 27.0 * u * u * u
    } else {
        u - u.signum()
    }
}

/// An antiderivative of [`cubic_residual`].
#[inline]
fn cubic_residual_integral(u: f64) -> f64 {
    let a = u.abs();
    if a <= 1.5 {
        a * a * a * a / 27.0
    } else {
        0.5 * a * a - a + 0.5625
    }
}

/// `u` clamped to ±[`MAX_INPUT`]; NaN becomes 0.
#[inline]
fn finite(u: f64) -> f64 {
    if u.is_nan() {
        count_non_finite();
        0.0
    } else {
        u.clamp(-MAX_INPUT, MAX_INPUT)
    }
}

#[cfg(test)]
thread_local! {
    /// Non-finite values the guards replaced on this thread: tests check that none were needed.
    pub(crate) static NON_FINITE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline(always)]
fn count_non_finite() {
    #[cfg(test)]
    NON_FINITE.with(|n| n.set(n.get() + 1));
}

/// `x`, or 0 when it is not finite: the last guard before the output, which should never have
/// anything to do (tests count when it does).
#[inline]
pub(crate) fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        count_non_finite();
        0.0
    }
}

/// First-order antiderivative antialiasing: the mean of `f` between `last` and `u`.
#[inline]
fn adaa(u: f64, last: f64, f: fn(f64) -> f64, integral: fn(f64) -> f64) -> f64 {
    let step = u - last;
    if step.abs() > MIN_STEP {
        (integral(u) - integral(last)) / step
    } else {
        f(0.5 * (u + last))
    }
}

/// The main output's soft clipper: a gain of up to +15 dB into a curve that is a straight line
/// below its knee and bends smoothly to a ceiling of 1 (0 dBFS) above it. The knee comes down
/// from 1 to 0.6 over the first quarter of the amount. Antialiased like [`Saturator`]: below the
/// knee the signal passes untouched.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Clipper {
    last: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Clip {
    gain: f64,
    knee: f64,
}

impl Clip {
    /// `amount` 0..=1; None when it does nothing.
    pub fn new(amount: f32) -> Option<Self> {
        if !(amount > 0.0) {
            return None;
        }
        let amount = f64::from(amount.min(1.0));
        Some(Self { gain: 10f64.powf(amount * 15.0 / 20.0), knee: 1.0 - 0.4 * (4.0 * amount).min(1.0) })
    }
}

impl Clipper {
    pub fn reset(&mut self) {
        self.last = [0.0; 2];
    }

    /// Whether clipping silence would give silence from the first frame.
    pub fn at_rest(&self) -> bool {
        self.last == [0.0; 2]
    }

    #[inline]
    pub fn tick(&mut self, channel: usize, x: f32, c: &Clip) -> f32 {
        let u = finite(c.gain * f64::from(x));
        let last = std::mem::replace(&mut self.last[channel], u);
        let k = c.knee;
        if u.abs() <= k && last.abs() <= k {
            return u as f32;
        }
        let step = u - last;
        let residual = if step.abs() > MIN_STEP {
            (knee_residual_integral(u, k) - knee_residual_integral(last, k)) / step
        } else {
            knee_residual(0.5 * (u + last), k)
        };
        ((u - residual) as f32).clamp(-1.0, 1.0)
    }
}

/// `u` minus the knee curve of `u`: 0 below the knee.
#[inline]
fn knee_residual(u: f64, k: f64) -> f64 {
    let a = u.abs();
    if a <= k {
        return 0.0;
    }
    let w = 1.0 - k;
    if w <= 0.0 {
        return u - u.signum();
    }
    u.signum() * (a - k - w * ((a - k) / w).tanh())
}

/// An antiderivative of [`knee_residual`].
#[inline]
fn knee_residual_integral(u: f64, k: f64) -> f64 {
    let a = u.abs();
    if a <= k {
        return 0.0;
    }
    let w = 1.0 - k;
    let z = a - k;
    if w <= 0.0 {
        return 0.5 * z * z;
    }
    0.5 * z * z - w * w * log_cosh(z / w)
}

#[inline]
fn log_cosh(z: f64) -> f64 {
    let a = z.abs();
    a + (-2.0 * a).exp().ln_1p() - std::f64::consts::LN_2
}

/// A small, fast, seedable random number generator (xorshift64*).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// Uniform in -1..1.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        (f64::from(self.next_u32()) / f64::from(u32::MAX) * 2.0 - 1.0) as f32
    }

    /// Uniform in 0..=1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (f64::from(self.next_u32()) / f64::from(u32::MAX)) as f32
    }

    /// Uniform in 0..n (n > 0).
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        ((u64::from(self.next_u32()) * n as u64) >> 32) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pan_law_is_unity_in_the_centre_and_equal_power_elsewhere() {
        assert_eq!(pan_gains(0.0), [1.0, 1.0]);
        assert_eq!(pan_gains(f32::NAN), [1.0, 1.0]);
        for p in [-1.0f32, -0.5, 0.3, 1.0, 7.0] {
            let [l, r] = pan_gains(p);
            assert!((l * l + r * r - 2.0).abs() < 1e-5, "{p}");
        }
        assert!(pan_gains(-1.0)[1].abs() < 1e-7 && pan_gains(1.0)[0].abs() < 1e-7);
        assert_eq!(db(0.0), 1.0);
        assert!((db(-6.0) - 0.501).abs() < 1e-3);
    }

    #[test]
    fn a_fall_goes_from_one_to_zero_in_its_time_with_its_curve() {
        for curve in [0.0, 0.5, 1.0] {
            let mut f = Fall::default();
            f.set(1000.0, curve);
            let values: Vec<f32> = (0..1000).map(|_| f.next()).collect();
            assert!(f.done(), "{curve}");
            assert_eq!(values[0], 1.0);
            assert!(values.windows(2).all(|w| w[1] <= w[0]), "{curve}: monotonic");
            assert!(values[999] < 0.002, "{curve}: {}", values[999]);
            let third = values[333];
            let want = (1.0 - curve) * 0.667 + curve * 0.1;
            assert!((third - want).abs() < 0.01, "{curve}: {third} vs {want}");
        }
        // Lengthening mid-fall continues from where it is.
        let mut f = Fall::default();
        f.set(100.0, 0.0);
        for _ in 0..50 {
            f.next();
        }
        f.set(1000.0, 0.0);
        assert!((f.next() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_saturator_is_close_to_dry_when_barely_on_and_bounded_when_driven() {
        assert!(Drive::new(0.0).is_none() && Drive::new(f32::NAN).is_none());
        let light = Drive::new(0.01).unwrap();
        let mut s = Saturator::default();
        let mut worst = 0.0f32;
        for i in 0..1000 {
            let x = (i as f32 * 0.05).sin() * 0.5;
            worst = worst.max((s.tick(0, x, &light) - x).abs());
        }
        assert!(worst < 0.02, "{worst}");
        let hard = Drive::new(1.0).unwrap();
        for i in 0..1000 {
            let x = (i as f32 * 0.37).sin() * 3.0;
            let y = s.tick(1, x, &hard);
            assert!(y.is_finite() && y.abs() <= 1.0, "{y}");
        }
        assert!(s.tick(0, f32::INFINITY, &hard).is_finite());
    }

    #[test]
    fn the_clipper_is_transparent_below_its_knee_and_never_passes_full_scale() {
        let clip = Clip::new(0.5).unwrap();
        let mut c = Clipper::default();
        let quiet = 0.5 / clip.gain as f32;
        for i in 0..100 {
            let x = (i as f32 * 0.3).sin() * quiet;
            assert_eq!(c.tick(0, x, &clip), (clip.gain * f64::from(x)) as f32);
        }
        for i in 0..1000 {
            let x = (i as f32 * 0.3).sin() * 4.0;
            let y = c.tick(0, x, &clip);
            assert!(y.abs() <= 1.0, "{y}");
        }
        assert!(Clip::new(0.0).is_none());
        // The residual's antiderivative matches it.
        for k in [0.6, 0.9, 1.0] {
            for i in 0..50 {
                let u = 0.3 + i as f64 * 0.1;
                let h = 1e-5;
                let slope = (knee_residual_integral(u + h, k) - knee_residual_integral(u - h, k)) / (2.0 * h);
                assert!((slope - knee_residual(u, k)).abs() < 1e-5, "{k} {u}");
            }
        }
        for i in 0..50 {
            let u = -3.0 + i as f64 * 0.13;
            let h = 1e-5;
            let slope = (cubic_residual_integral(u + h) - cubic_residual_integral(u - h)) / (2.0 * h);
            assert!((slope - cubic_residual(u)).abs() < 1e-5, "{u}");
        }
    }

    #[test]
    fn the_random_generator_spreads_evenly_and_repeats_from_its_seed() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        let mut counts = [0usize; 5];
        for _ in 0..5000 {
            let v = a.below(5);
            assert_eq!(v, b.below(5));
            counts[v] += 1;
            let x = a.bipolar();
            assert!((-1.0..=1.0).contains(&x));
            b.bipolar();
        }
        assert!(counts.iter().all(|&c| (800..1200).contains(&c)), "{counts:?}");
    }
}
