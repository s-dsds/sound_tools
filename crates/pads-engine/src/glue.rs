//! Bus compression for the main output, from one "amount" control.
//!
//! ```text
//! detector   mean square of both sides over ~5 ms, in dB
//! curve      threshold -6 dB → -24 dB, ratio 1 → 4 as the amount goes 0 → 1, 6 dB soft knee
//! ballistics the gain reduction (in dB) follows the curve in ~10 ms, lets go in ~120 ms
//! make-up    40 % of the reduction a full-scale signal would get, so heavier settings stay
//!            about as loud
//! ```
//!
//! The amount glides (20 ms), so automating it does not step; at 0 the signal passes untouched.

const DETECT_TIME: f64 = 0.005;
const ATTACK_TIME: f64 = 0.010;
const RELEASE_TIME: f64 = 0.120;
const AMOUNT_TIME: f64 = 0.020;
const KNEE_DB: f64 = 6.0;
const MAKEUP: f64 = 0.4;

pub(crate) struct Glue {
    detect: f64,
    attack: f64,
    release: f64,
    glide: f64,
    /// Mean square of the input.
    power: f64,
    /// Gain reduction in dB, ≥ 0.
    reduction: f64,
    amount: f64,
    /// Most reduction in the last block, dB.
    pub peak_reduction: f32,
}

impl Glue {
    pub fn new(sample_rate: f64) -> Self {
        let coef = |t: f64| dsp_kit::smooth::coef(t, sample_rate);
        Self {
            detect: coef(DETECT_TIME),
            attack: coef(ATTACK_TIME),
            release: coef(RELEASE_TIME),
            glide: coef(AMOUNT_TIME),
            power: 0.0,
            reduction: 0.0,
            amount: 0.0,
            peak_reduction: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.power = 0.0;
        self.reduction = 0.0;
        self.amount = 0.0;
        self.peak_reduction = 0.0;
    }

    /// Compresses the block in place at `amount` (0..=1).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], amount: f32) {
        let target = f64::from(amount.clamp(0.0, 1.0));
        self.peak_reduction = 0.0;
        if self.amount == 0.0 && target == 0.0 {
            self.rest(left.len());
            return;
        }
        let mut peak = 0.0f64;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.amount = dsp_kit::smooth::follow(self.amount, target, self.glide, 1e-6);
            let a = self.amount;
            let threshold = -6.0 - 18.0 * a;
            let slope = 1.0 - 1.0 / (1.0 + 3.0 * a);
            let makeup = MAKEUP * -threshold * slope;
            let (x, y) = (f64::from(*l), f64::from(*r));
            let power = 0.5 * (x * x + y * y);
            self.power += (if power.is_finite() { power } else { 0.0 } - self.power) * self.detect;
            let over = 10.0 * (self.power + 1e-12).log10() - threshold;
            let wanted = if over <= -0.5 * KNEE_DB {
                0.0
            } else if over >= 0.5 * KNEE_DB {
                over * slope
            } else {
                slope * (over + 0.5 * KNEE_DB).powi(2) / (2.0 * KNEE_DB)
            };
            let k = if wanted > self.reduction { self.attack } else { self.release };
            self.reduction += (wanted - self.reduction) * k;
            peak = peak.max(self.reduction);
            let gain = 10f64.powf((makeup - self.reduction) / 20.0) as f32;
            *l *= gain;
            *r *= gain;
        }
        if self.power < 1e-30 {
            self.power = 0.0;
        }
        self.peak_reduction = peak as f32;
    }

    /// Lets `frames` of silence go by: the detector and the reduction fall as they would.
    pub fn rest(&mut self, frames: usize) {
        let n = frames.min(i32::MAX as usize) as i32;
        self.power *= (1.0 - self.detect).powi(n);
        self.reduction *= (1.0 - self.release).powi(n);
        if self.reduction < 1e-9 {
            self.reduction = 0.0;
        }
        if self.power < 1e-30 {
            self.power = 0.0;
        }
        self.peak_reduction = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn sine_burst(amplitude: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
        let x: Vec<f32> = (0..n).map(|i| amplitude * (i as f32 * 0.05).sin()).collect();
        (x.clone(), x)
    }

    #[test]
    fn a_loud_signal_is_turned_down_in_about_ten_ms_and_let_go_in_about_a_hundred() {
        let mut g = Glue::new(SR);
        let (mut l, mut r) = sine_burst(1.0, 24_000);
        g.amount = 1.0;
        g.process(&mut l, &mut r, 1.0);
        assert!(g.peak_reduction > 10.0, "{}", g.peak_reduction);
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak(&l[12_000..]) < 0.5, "{}", peak(&l[12_000..]));
        // Not instant: the start of the burst comes through louder than the rest.
        assert!(peak(&l[..240]) > 1.5 * peak(&l[12_000..]));
        // Silence: the reduction falls back.
        let before = g.reduction;
        g.rest((0.12 * SR) as usize);
        assert!(g.reduction < 0.45 * before && g.reduction > 0.2 * before, "{} -> {}", before, g.reduction);
    }

    #[test]
    fn at_zero_the_signal_passes_untouched() {
        let mut g = Glue::new(SR);
        let (mut l, mut r) = sine_burst(0.9, 4800);
        let (l0, r0) = (l.clone(), r.clone());
        g.process(&mut l, &mut r, 0.0);
        assert_eq!((l, r), (l0, r0));
        assert_eq!(g.peak_reduction, 0.0);
        let (mut l, mut r) = sine_burst(f32::NAN, 100);
        g.process(&mut l, &mut r, 0.5);
        let (mut l, mut r) = sine_burst(0.5, 1000);
        g.process(&mut l, &mut r, 0.5);
        assert!(l.iter().all(|v| v.is_finite()));
    }
}
