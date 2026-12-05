//! Small filters: a state-variable filter that stays well behaved under fast modulation, a
//! one-pole low-pass and a DC blocker. All mono; use one per channel.

use std::f64::consts::{PI, TAU};

/// Coefficients of an [`Svf`]: cheap to copy, worth computing once per block when the cutoff
/// does not move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvfCoefs {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoefs {
    /// `cutoff` in Hz is clamped to 1 Hz..0.49 of the sample rate, `q` to 0.05..=1000; NaN
    /// counts as the lowest.
    pub fn new(cutoff: f64, q: f64, sample_rate: f64) -> Self {
        let cutoff = if cutoff.is_nan() { 1.0 } else { cutoff.clamp(1.0, 0.49 * sample_rate) };
        let q = if q.is_nan() { 0.05 } else { q.clamp(0.05, 1000.0) };
        let g = (PI * cutoff / sample_rate).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { k: k as f32, a1: a1 as f32, a2: a2 as f32, a3: a3 as f32 }
    }

    /// Damping, 1 / Q.
    pub fn k(&self) -> f32 {
        self.k
    }
}

/// The outputs of one [`Svf`] step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvfOut {
    pub low: f32,
    /// Band-pass with a gain of Q at the cutoff.
    pub band: f32,
    pub high: f32,
    k: f32,
}

impl SvfOut {
    /// Band-pass with unity gain at the cutoff.
    #[inline]
    pub fn band_unity(&self) -> f32 {
        self.k * self.band
    }

    #[inline]
    pub fn notch(&self) -> f32 {
        self.low + self.high
    }
}

/// Two-pole state-variable filter in its trapezoidal (zero-delay feedback) form: low-, band- and
/// high-pass at once, and stable however fast the cutoff moves.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    pub fn tick(&mut self, c: &SvfCoefs, x: f32) -> SvfOut {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        SvfOut { low: v2, band: v1, high: x - c.k * v1 - v2, k: c.k }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Zeroes state that has decayed to nothing (or blown up), so it never lingers as
    /// denormals or poisons later output. Cheap; call once per block.
    pub fn flush(&mut self) {
        self.ic1 = flushed(self.ic1);
        self.ic2 = flushed(self.ic2);
    }
}

/// Coefficient of a [`OnePole`] with its -3 dB point at `cutoff` Hz. A NaN cutoff lets
/// everything through.
pub fn one_pole_coef(cutoff: f64, sample_rate: f64) -> f32 {
    let x = TAU * cutoff / sample_rate;
    if x.is_nan() {
        return 1.0;
    }
    (1.0 - (-x.max(0.0)).exp()) as f32
}

/// One-pole low-pass; the high-pass is the input minus it.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    y: f32,
}

impl OnePole {
    #[inline]
    pub fn low(&mut self, coef: f32, x: f32) -> f32 {
        self.y += coef * (x - self.y);
        self.y
    }

    #[inline]
    pub fn high(&mut self, coef: f32, x: f32) -> f32 {
        x - self.low(coef, x)
    }

    pub fn reset(&mut self) {
        self.y = 0.0;
    }

    pub fn flush(&mut self) {
        self.y = flushed(self.y);
    }
}

/// Removes DC with a gentle high-pass (a pole just inside the unit circle).
#[derive(Clone, Copy, Debug)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    /// `cutoff` around 5..20 Hz.
    pub fn new(cutoff: f64, sample_rate: f64) -> Self {
        let r = (1.0 - TAU * cutoff / sample_rate).clamp(0.0, 1.0 - 1e-6);
        Self { r: if r.is_nan() { 0.995 } else { r as f32 }, x1: 0.0, y1: 0.0 }
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    pub fn flush(&mut self) {
        self.x1 = flushed(self.x1);
        self.y1 = flushed(self.y1);
    }
}

#[inline]
fn flushed(v: f32) -> f32 {
    if v.is_finite() && v.abs() >= 1e-25 {
        v
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// Steady-state peak of each output for a sine at `freq`.
    fn gains(c: &SvfCoefs, freq: f64) -> [f32; 4] {
        let mut f = Svf::default();
        let mut peak = [0.0f32; 4];
        let n = (SR * 0.2) as usize;
        for i in 0..n {
            let x = (TAU * freq * i as f64 / SR).sin() as f32;
            let o = f.tick(c, x);
            if i > n / 2 {
                for (p, v) in peak.iter_mut().zip([o.low, o.band_unity(), o.high, o.notch()]) {
                    *p = p.max(v.abs());
                }
            }
        }
        peak
    }

    #[test]
    fn the_svf_responds_like_a_two_pole_filter() {
        let c = SvfCoefs::new(1000.0, std::f64::consts::FRAC_1_SQRT_2, SR);
        let [low, band, high, _] = gains(&c, 50.0);
        assert!((low - 1.0).abs() < 0.01 && high < 0.01 && band < 0.1, "{low} {band} {high}");
        let [low, band, high, notch] = gains(&c, 1000.0);
        assert!((low - 0.707).abs() < 0.01 && (high - 0.707).abs() < 0.01, "{low} {high}");
        assert!((band - 1.0).abs() < 0.01 && notch < 0.01, "{band} {notch}");
        // Two poles: 12 dB per octave, so about -24 dB two octaves past the cutoff.
        let [low, ..] = gains(&c, 4000.0);
        assert!((0.05..0.075).contains(&low), "{low}");
        // Resonance: a gain of Q at the cutoff.
        let c = SvfCoefs::new(1000.0, 8.0, SR);
        let [low, ..] = gains(&c, 1000.0);
        assert!((low - 8.0).abs() < 0.2, "{low}");
    }

    #[test]
    fn the_svf_stays_bounded_while_its_cutoff_jumps_every_sample() {
        let mut f = Svf::default();
        let mut seed = 1u32;
        let mut rand = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX)
        };
        let mut peak = 0.0f32;
        for i in 0..100_000 {
            let c = SvfCoefs::new(20.0 * 1000f64.powf(rand()), 0.5 + 20.0 * rand(), SR);
            let x = if (i / 50) % 2 == 0 { 1.0 } else { -1.0 };
            let o = f.tick(&c, x);
            peak = peak.max(o.low.abs()).max(o.band_unity().abs());
        }
        assert!(peak.is_finite() && peak < 100.0, "{peak}");
        // Garbage settings still give numbers.
        for (cutoff, q) in [(f64::NAN, 1.0), (1e9, 0.0), (-5.0, f64::INFINITY), (100.0, f64::NAN)] {
            let c = SvfCoefs::new(cutoff, q, SR);
            assert!(f.tick(&c, 0.5).low.is_finite());
        }
    }

    #[test]
    fn the_one_pole_is_3_db_down_at_its_cutoff() {
        let a = one_pole_coef(500.0, SR);
        let mut p = OnePole::default();
        let mut peak = 0.0f32;
        for i in 0..48_000 {
            let y = p.low(a, (TAU * 500.0 * i as f64 / SR).sin() as f32);
            if i > 24_000 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 0.707).abs() < 0.03, "{peak}");
        assert_eq!(one_pole_coef(f64::NAN, SR), 1.0);
        assert_eq!(one_pole_coef(-1.0, SR), 0.0);
    }

    #[test]
    fn the_dc_blocker_removes_offsets_and_keeps_the_rest() {
        let mut dc = DcBlocker::new(10.0, SR);
        let mut last = 0.0;
        let mut peak = 0.0f32;
        for i in 0..96_000 {
            let x = 0.5 + 0.25 * (TAU * 440.0 * i as f64 / SR).sin() as f32;
            last = dc.tick(x);
            if i > 48_000 {
                peak = peak.max(last.abs());
            }
        }
        assert!(last.abs() < 0.26 && (peak - 0.25).abs() < 0.01, "{peak}");
    }

    #[test]
    fn flushing_zeroes_tiny_and_broken_state() {
        let mut f = Svf { ic1: 1e-30, ic2: f32::NAN };
        f.flush();
        assert_eq!((f.ic1, f.ic2), (0.0, 0.0));
        let mut p = OnePole { y: 0.25 };
        p.flush();
        assert_eq!(p.y, 0.25);
    }
}
