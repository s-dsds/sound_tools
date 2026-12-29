//! A low-pass of 12 dB an octave without a peak, for the voices.

/// What one sample needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setting {
    g: f32,
}

const K: f32 = std::f32::consts::SQRT_2;

impl Setting {
    /// `cutoff` in Hz, brought under half the rate.
    pub fn new(cutoff: f64, rate: f64) -> Self {
        Self { g: (std::f64::consts::PI * (cutoff / rate).clamp(1e-5, 0.47)).tan() as f32 }
    }

    /// Part `u` (0..=1) of the way to `to`.
    #[inline(always)]
    pub fn toward(self, to: Self, u: f32) -> Self {
        Self { g: self.g + (to.g - self.g) * u }
    }
}

/// Two integrators solved together.
#[derive(Clone, Copy, Debug, Default)]
pub struct Low {
    band: f32,
    low: f32,
}

impl Low {
    /// As if `x` had been standing at its input for long, so that it can come in while a note sounds.
    pub fn settled(x: f32) -> Self {
        Self { band: 0.0, low: x }
    }

    #[inline(always)]
    pub fn next(&mut self, x: f32, s: Setting) -> f32 {
        let v3 = x - self.low;
        // Worked out anew for every sample: only so it stays calm however fast it is moved.
        let v1 = 1.0 / (1.0 + s.g * (s.g + K)) * (self.band + s.g * v3);
        let v2 = self.low + s.g * v1;
        self.band = 2.0 * v1 - self.band;
        self.low = 2.0 * v2 - self.low;
        v2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_calm_when_it_is_thrown_about() {
        let (mut f, low, high) = (Low::default(), Setting::new(60.0, 16_000.0), Setting::new(5e4, 16_000.0));
        for i in 0..100_000u32 {
            let u = (i % 32) as f32 / 32.0;
            let s = if i / 32 % 2 == 0 { low.toward(high, u) } else { high.toward(low, u) };
            let y = f.next(if i / 7 % 2 == 0 { 1.0 } else { -1.0 }, s);
            assert!(y.abs() < 10.0, "{i}: {y}");
        }
    }

    #[test]
    fn it_falls_by_twelve_db_an_octave_and_has_no_peak() {
        let level = |hz: f64| {
            let (mut f, s) = (Low::default(), Setting::new(1000.0, 96_000.0));
            let y: Vec<f32> = (0..96_000).map(|i| f.next((std::f64::consts::TAU * hz * f64::from(i) / 96_000.0).sin() as f32, s)).collect();
            20.0 * y[48_000..].iter().fold(0.0f32, |m, v| m.max(v.abs())).log10()
        };
        assert!(level(100.0).abs() < 0.05 && level(500.0) < 0.05);
        assert!((level(1000.0) + 3.0).abs() < 0.1, "{}", level(1000.0));
        assert!((level(4000.0) - level(8000.0) - 12.0).abs() < 0.8);
    }
}
