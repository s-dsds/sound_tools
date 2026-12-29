//! How fast lows, middles and highs die away, and the filter that makes a stretch of time do so.

use std::f64::consts::PI;

/// Seconds to fall by 60 dB in the middle, at the bottom and at the top, and Hz between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decay {
    pub mid: f64,
    pub low: f64,
    pub high: f64,
    pub low_at: f64,
    pub high_at: f64,
}

/// Octaves in which loudness is reckoned, Hz.
pub const BANDS: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// Gains of a stretch of time at the bottom, in the middle and at the top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gains {
    pub low: f64,
    pub mid: f64,
    pub high: f64,
}

impl Decay {
    /// What `seconds` leave of a sound.
    #[inline]
    pub fn gains(&self, seconds: f64) -> Gains {
        // -60 dB is 2^-9.966.
        let left = |t: f64| (-9.965_784_284_662_087 * seconds / t).exp2();
        Gains { low: left(self.low), mid: left(self.mid), high: left(self.high) }
    }

    /// The two poles, as the share of a step they go in one frame.
    pub fn poles(&self, sr: f64) -> [f64; 2] {
        [self.low_at, self.high_at].map(|hz| {
            let g = (PI * hz.min(0.45 * sr) / sr).tan();
            g / (1.0 + g)
        })
    }

    /// The power that `gains` let through at `hz`.
    pub fn power(&self, gains: &Gains, hz: f64, sr: f64) -> f64 {
        // A one-pole low-pass is 1 / (1 + j t); what it leaves is the high-pass.
        let t = |corner: f64| (PI * hz.min(0.49 * sr) / sr).tan() / (PI * corner.min(0.45 * sr) / sr).tan();
        let (a, b) = (t(self.low_at), t(self.high_at));
        let (low, high) = ([1.0 / (1.0 + a * a), -a / (1.0 + a * a)], [b * b / (1.0 + b * b), b / (1.0 + b * b)]);
        let (dl, dh) = (gains.low - gains.mid, gains.high - gains.mid);
        (gains.mid + dl * low[0] + dh * high[0]).powi(2) + (dl * low[1] + dh * high[1]).powi(2)
    }

    /// Seconds to fall by 60 dB at `hz`, for a sound that goes round once in `round` seconds.
    pub fn seconds(&self, hz: f64, round: f64, sr: f64) -> f64 {
        6.0 * round / -self.power(&self.gains(round), hz, sr).log10()
    }
}

/// The state of the two poles of one channel.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shelves([f64; 2]);

impl Shelves {
    /// Lows and highs against a middle of 1.
    #[inline]
    pub fn step(&mut self, poles: &[f64; 2], low: f64, high: f64, x: f64) -> f64 {
        let a = (x - self.0[0]) * poles[0];
        let bottom = self.0[0] + a;
        self.0[0] = bottom + a;
        let b = (x - self.0[1]) * poles[1];
        let under = self.0[1] + b;
        self.0[1] = under + b;
        x + (low - 1.0) * bottom + (high - 1.0) * (x - under)
    }

    #[inline]
    pub fn flush(&mut self) {
        self.0.iter_mut().filter(|v| !(v.abs() > 1e-30)).for_each(|v| *v = 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_setting_lets_a_round_gain() {
        for sr in [44_100.0, 96_000.0] {
            for mid in [0.15, 1.0, 12.0] {
                for low in [0.2, 0.9, 1.0, 1.3, 2.0] {
                    for high in [0.1, 0.55, 1.0] {
                        for (low_at, high_at) in [(60.0, 12_000.0), (250.0, 5000.0), (800.0, 1500.0)] {
                            let d = Decay { mid, low: mid * low, high: mid * high, low_at, high_at };
                            for seconds in [0.03, 0.16] {
                                let g = d.gains(seconds);
                                let most = (0..200).map(|i| d.power(&g, 20.0 * 1.035f64.powi(i), sr)).fold(0.0, f64::max);
                                assert!(most < 1.0, "{d:?}: {most}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_shelves_do_what_their_curve_says() {
        let sr = 48_000.0;
        let d = Decay { mid: 1.0, low: 1.4, high: 0.4, low_at: 250.0, high_at: 5000.0 };
        let g = d.gains(0.1);
        let poles = d.poles(sr);
        for hz in [60.0, 400.0, 3000.0, 12_000.0] {
            let mut s = Shelves::default();
            let mut sum = 0.0;
            for i in 0..96_000 {
                let y = s.step(&poles, g.low / g.mid, g.high / g.mid, (2.0 * PI * hz * f64::from(i) / sr).sin()) * g.mid;
                sum += if i >= 48_000 { y * y } else { 0.0 };
            }
            let got = 2.0 * sum / 48_000.0;
            assert!((got / d.power(&g, hz, sr) - 1.0).abs() < 1e-3, "{hz} Hz: {got}");
        }
    }
}
