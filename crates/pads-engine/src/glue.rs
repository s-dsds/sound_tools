//! Bus compression for the main output, from one "amount" control.
//!
//! ```text
//! detector   mean square of both sides over ~5 ms, in dB
//! curve      threshold -6 dB → -24 dB, ratio 1 → 4 as the amount goes 0 → 1, 6 dB soft knee
//! ballistics the gain reduction (in dB) follows the curve in ~10 ms, lets go in ~120 ms
//! make-up    40 % of the reduction a full-scale signal would get, so heavier settings stay
//!            about as loud
//! guard      the same curve on the peak level (instant, falling over ~40 ms) takes back up to
//!            all of the make-up within a fraction of a millisecond: a hit out of silence comes
//!            through at about its own level instead of the make-up's +7 dB, while its tail and
//!            quiet parts are lifted
//! ```
//!
//! The slow reduction lags behind a hit by design, which keeps the hit's front and evens out
//! its body; without the guard the make-up would lift that front above where it came in. The
//! guard never reduces below unity by itself: it only cancels make-up.
//!
//! The amount glides (20 ms), so automating it does not step; at 0, once the reduction has let
//! go, the signal passes untouched. [`Glue::rest`] lets silent frames go by exactly as
//! processing silence would.

const DETECT_TIME: f64 = 0.005;
const ATTACK_TIME: f64 = 0.010;
const RELEASE_TIME: f64 = 0.120;
const AMOUNT_TIME: f64 = 0.020;
const GUARD_ATTACK_TIME: f64 = 0.0002;
const GUARD_RELEASE_TIME: f64 = 0.040;
const KNEE_DB: f64 = 6.0;
const MAKEUP: f64 = 0.4;
/// Detector powers below this (-120 dB) are silence.
const QUIET_POWER: f64 = 1e-12;
/// Reductions this close to where they head land there.
const SNAP_DB: f64 = 1e-6;

pub(crate) struct Glue {
    detect: f64,
    attack: f64,
    release: f64,
    glide: f64,
    guard_attack: f64,
    guard_release: f64,
    /// Mean square of the input.
    power: f64,
    /// Peak square of the input: jumps up, falls slowly.
    peak: f64,
    /// Gain reduction in dB, ≥ 0.
    reduction: f64,
    /// Make-up taken back by the guard, dB, ≥ 0.
    guard: f64,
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
            guard_attack: coef(GUARD_ATTACK_TIME),
            guard_release: coef(GUARD_RELEASE_TIME),
            power: 0.0,
            peak: 0.0,
            reduction: 0.0,
            guard: 0.0,
            amount: 0.0,
            peak_reduction: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.power = 0.0;
        self.peak = 0.0;
        self.reduction = 0.0;
        self.guard = 0.0;
        self.amount = 0.0;
        self.peak_reduction = 0.0;
    }

    /// Compresses the block in place at `amount` (0..=1).
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], amount: f32) {
        let target = target(amount);
        self.peak_reduction = 0.0;
        if target == 0.0 && self.settled(0.0) {
            // Off: the detectors start from silence when it is turned on again.
            self.power = 0.0;
            self.peak = 0.0;
            return;
        }
        let mut most = 0.0f64;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (x, y) = (f64::from(*l), f64::from(*r));
            let (power, peak) = (0.5 * (x * x + y * y), (x * x).max(y * y));
            let (power, peak) = if power.is_finite() { (power, peak) } else { (0.0, 0.0) };
            let gain_db = self.step(power, peak, target);
            most = most.max(self.reduction.max(self.guard));
            let gain = 10f64.powf(gain_db / 20.0) as f32;
            *l *= gain;
            *r *= gain;
        }
        self.peak_reduction = most as f32;
    }

    /// Lets `frames` of silence go by at `amount`, exactly as processing them would.
    pub fn rest(&mut self, frames: usize, amount: f32) {
        let target = target(amount);
        self.peak_reduction = 0.0;
        for _ in 0..frames {
            if self.settled(target) {
                break;
            }
            self.step(0.0, 0.0, target);
        }
        if target == 0.0 && self.settled(0.0) {
            self.power = 0.0;
            self.peak = 0.0;
        }
    }

    /// Whether more silence would change nothing: at `target == 0`, whether it is off.
    fn settled(&self, target: f64) -> bool {
        self.amount == target
            && self.reduction == 0.0
            && self.guard == 0.0
            && (target == 0.0 || (self.power == 0.0 && self.peak == 0.0))
    }

    /// One frame with input `power` (mean square) and `peak` (largest square) at a `target`
    /// amount: the new gain in dB.
    #[inline]
    fn step(&mut self, power: f64, peak: f64, target: f64) -> f64 {
        self.amount = dsp_kit::smooth::follow(self.amount, target, self.glide, 1e-6);
        let a = self.amount;
        let threshold = -6.0 - 18.0 * a;
        let slope = 1.0 - 1.0 / (1.0 + 3.0 * a);
        let makeup = MAKEUP * -threshold * slope;

        self.power += (power - self.power) * self.detect;
        if self.power < QUIET_POWER {
            self.power = 0.0;
        }
        let wanted = curve(level(self.power) - threshold, slope);
        let k = if wanted > self.reduction { self.attack } else { self.release };
        self.reduction = settle(self.reduction + (wanted - self.reduction) * k, wanted);

        self.peak = if peak >= self.peak { peak } else { self.peak + (peak - self.peak) * self.guard_release };
        if self.peak < QUIET_POWER {
            self.peak = 0.0;
        }
        let guarded = curve(level(self.peak) - threshold, slope).min(makeup);
        let k = if guarded > self.guard { self.guard_attack } else { self.guard_release };
        self.guard = settle(self.guard + (guarded - self.guard) * k, guarded);

        makeup - self.reduction.max(self.guard)
    }
}

fn target(amount: f32) -> f64 {
    f64::from(if amount > 0.0 { amount.min(1.0) } else { 0.0 })
}

/// A power in dB.
#[inline]
fn level(power: f64) -> f64 {
    10.0 * (power + QUIET_POWER).log10()
}

/// Gain reduction in dB for a level `over` dB above the threshold.
#[inline]
fn curve(over: f64, slope: f64) -> f64 {
    if over <= -0.5 * KNEE_DB {
        0.0
    } else if over >= 0.5 * KNEE_DB {
        over * slope
    } else {
        slope * (over + 0.5 * KNEE_DB).powi(2) / (2.0 * KNEE_DB)
    }
}

#[inline]
fn settle(value: f64, target: f64) -> f64 {
    if (value - target).abs() < SNAP_DB {
        target
    } else {
        value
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

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn a_loud_signal_is_turned_down_in_about_ten_ms_and_let_go_in_about_a_hundred() {
        let mut g = Glue::new(SR);
        let (mut l, mut r) = sine_burst(1.0, 24_000);
        g.amount = 1.0;
        g.process(&mut l, &mut r, 1.0);
        assert!(g.peak_reduction > 10.0, "{}", g.peak_reduction);
        assert!(peak(&l[12_000..]) < 0.5, "{}", peak(&l[12_000..]));
        // Not instant: the start of the burst comes through louder than the rest.
        assert!(peak(&l[..240]) > 1.5 * peak(&l[12_000..]));
        // Silence: the reduction falls back.
        let before = g.reduction;
        g.rest((0.12 * SR) as usize, 1.0);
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

    #[test]
    fn resting_is_exactly_processing_silence_and_moves_the_amount_too() {
        // Loud, then silence at another amount, by rest or by processing zeros in odd pieces.
        let mut a = Glue::new(SR);
        let mut b = Glue::new(SR);
        for g in [&mut a, &mut b] {
            let (mut l, mut r) = sine_burst(0.8, 4000);
            g.process(&mut l, &mut r, 1.0);
        }
        let mut left = 200_000;
        while left > 0 {
            let n = left.min(1237);
            a.rest(n, 0.4);
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            b.process(&mut l, &mut r, 0.4);
            assert!(l.iter().chain(&r).all(|&v| v == 0.0));
            left -= n;
        }
        let state = |g: &Glue| [g.power, g.peak, g.reduction, g.guard, g.amount];
        assert_eq!(state(&a), state(&b));
        assert_eq!(a.amount, f64::from(0.4f32));
        assert_eq!(state(&a)[..4], [0.0; 4]);
        // Turned off while resting: the next signal passes untouched, no make-up left over.
        a.rest(100_000, 0.0);
        let (mut l, mut r) = sine_burst(0.5, 2000);
        let l0 = l.clone();
        a.process(&mut l, &mut r, 0.0);
        assert_eq!(l, l0);
    }

    #[test]
    fn the_make_up_does_not_lift_a_hit_out_of_silence_but_lifts_quiet_parts() {
        let mut g = Glue::new(SR);
        g.amount = 1.0;
        // A 0.5 burst of 120 Hz after silence: about its own level, not +7 dB.
        let burst: Vec<f32> = (0..9600).map(|i| 0.5 * (std::f64::consts::TAU * 120.0 * i as f64 / SR).sin() as f32).collect();
        let (mut l, mut r) = (burst.clone(), burst);
        g.process(&mut l, &mut r, 1.0);
        assert!(peak(&l) < 0.5 * 10f32.powf(1.0 / 20.0), "{}", peak(&l));
        // Quiet material still gets most of the make-up (7.2 dB at amount 1).
        let mut g = Glue::new(SR);
        g.amount = 1.0;
        let quiet: Vec<f32> = (0..48_000).map(|i| 0.02 * (std::f64::consts::TAU * 200.0 * i as f64 / SR).sin() as f32).collect();
        let (mut l, mut r) = (quiet.clone(), quiet);
        g.process(&mut l, &mut r, 1.0);
        let gain_db = 20.0 * (peak(&l[24_000..]) / 0.02).log10();
        assert!(gain_db > 6.0 && gain_db < 7.3, "{gain_db}");
    }
}
