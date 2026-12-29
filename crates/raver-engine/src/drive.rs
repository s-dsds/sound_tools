//! The distortion: hard clipping, folding and a soft, lopsided tube.
//!
//! Bending a wave makes partials far above what the sample rate can hold. It runs at twice the
//! rate, and instead of the bent value of each sample it takes the average of the curve between
//! two samples (from the curve's integral), which takes most of what would fold back away.
//!
//! [`Clean`] bends with the same curves at eight times the rate, which leaves next to nothing of it.

use crate::osc::SPAN;
use dsp_kit::clip::Curve;
use dsp_kit::fine_clip::FineClip;
use dsp_kit::oversample::{ratio_for, Oversampler};

/// By index in [`DRIVES`](crate::params::DRIVES).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Off,
    Clip,
    Fold,
    Tube,
}

/// Where the tube rests: off its middle, so it bends one side first.
const BIAS: f64 = 0.35;
/// tanh of that.
const REST: f64 = 0.3363755443363322;

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Off, Kind::Clip, Kind::Fold, Kind::Tube];

    /// What becomes of `x`. Never beyond 1.4 either way.
    pub fn bend(self, x: f64) -> f64 {
        match self {
            Kind::Off => x,
            Kind::Clip => x.clamp(-1.0, 1.0),
            Kind::Fold => (std::f64::consts::FRAC_PI_2 * x).sin(),
            Kind::Tube => (x + BIAS).tanh() - REST,
        }
    }

    /// Its integral.
    fn area(self, x: f64) -> f64 {
        match self {
            Kind::Off => 0.5 * x * x,
            Kind::Clip => {
                if x.abs() <= 1.0 {
                    0.5 * x * x
                } else {
                    x.abs() - 0.5
                }
            }
            Kind::Fold => -std::f64::consts::FRAC_2_PI * (std::f64::consts::FRAC_PI_2 * x).cos(),
            Kind::Tube => {
                let u = (x + BIAS).abs();
                u + (1.0 + (-2.0 * u).exp()).ln() - std::f64::consts::LN_2 - REST * x
            }
        }
    }
}

/// How the distortion is set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setting {
    pub kind: Kind,
    pub gain: f32,
    /// 0 straight, 1 bent.
    pub mix: f32,
    /// Gains under and over the middle.
    low: f32,
    high: f32,
    /// Coefficient of the filter that parts them.
    split: f32,
    /// How fast [`Clean`] follows a new gain or mix, per sample.
    ease: f32,
}

impl Setting {
    pub fn new(kind: Kind, drive_db: f32, tone: f32, mix: f32, rate: f64) -> Self {
        let tilt = |db: f32| 10f32.powf(tone * db / 20.0);
        // Turned dark, only the top goes; turned bright, half of it is a thinner bottom.
        let (low, high) = if tone < 0.0 { (1.0, tilt(20.0)) } else { (tilt(-7.0), tilt(7.0)) };
        let split = (1.0 - (-std::f64::consts::TAU * 1100.0 / rate).exp()) as f32;
        // Within a millisecond.
        let ease = (1.0 - (-1000.0 / rate).exp()) as f32;
        Self { kind, gain: 10f32.powf(drive_db / 20.0), mix, low, high, split, ease }
    }
}

/// One channel of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drive {
    last: f64,
    area: f64,
    dark: f32,
}

impl Drive {
    pub fn run(&mut self, c: &Setting, x: &mut [f32]) {
        if c.kind == Kind::Off {
            return;
        }
        // The kind may have changed since the last block.
        self.area = c.kind.area(self.last);
        for v in x {
            let next = f64::from(*v * c.gain);
            let area = c.kind.area(next);
            let step = next - self.last;
            let bent = if step.abs() < 1e-4 { c.kind.bend(0.5 * (next + self.last)) } else { (area - self.area) / step };
            (self.last, self.area) = (next, area);
            let y = bent as f32 * c.mix + *v * (1.0 - c.mix);
            self.dark += c.split * (y - self.dark);
            *v = c.low * self.dark + c.high * (y - self.dark);
        }
    }
}

/// One channel of it without the grit: the same curves at eight times the host's rate.
#[derive(Clone, Debug)]
pub struct Clean {
    over: Oversampler,
    clip: FineClip,
    /// The last samples going in, for the straight sound to come as late as the bent one.
    past: [f64; 3],
    gain: f32,
    mix: f32,
    dark: f32,
    running: bool,
}

impl Clean {
    /// Samples of `rate` from input to output: less than half a sample more than this,
    pub const WHOLE: usize = Oversampler::LATENCY;
    /// and rounded up.
    pub const LATENCY: usize = Self::WHOLE + 1;

    /// `rate` is the one the samples come at.
    pub fn new(rate: f64) -> Self {
        // The oscillators' waves have edges as steep as the rate allows, and remains of folding just
        // under half of it, which no one hears until a curve mixes them down: only what is audible goes in.
        let over = Oversampler::rounding(ratio_for(rate), 0.08 + 20_200.0 / rate);
        Self { over, clip: FineClip::default(), past: [0.0; 3], gain: 1.0, mix: 1.0, dark: 0.0, running: false }
    }

    pub fn run(&mut self, c: &Setting, x: &mut [f32]) {
        if c.kind == Kind::Off {
            self.running = false;
            return;
        }
        if !self.running {
            // What it last heard is long over.
            self.over.reset();
            self.clip.reset();
            (self.past, self.dark, self.running) = ([0.0; 3], 0.0, true);
            (self.gain, self.mix) = (c.gain, c.mix);
        }
        let Self { over, clip, past, .. } = self;
        for v in x {
            self.gain += c.ease * (c.gain - self.gain);
            self.mix += c.ease * (c.mix - self.mix);
            let (gain, mix) = (f64::from(self.gain), f64::from(self.mix));
            let y = over.run(f64::from(*v), |x| {
                let bent = match c.kind {
                    Kind::Clip => clip.tick(Curve::Hard, gain * x),
                    Kind::Tube => clip.tick(Curve::Tube, gain * x),
                    kind => clip.average(gain * x, |x| kind.bend(x), |x| kind.area(x)),
                };
                // As late as the clipper, 2 1/4 samples, or the two would make a comb.
                let straight = 0.75 * past[1] + 0.25 * past[2];
                *past = [x, past[0], past[1]];
                mix * bent + (1.0 - mix) * straight
            }) as f32;
            self.dark += c.split * (y - self.dark);
            *v = c.low * self.dark + c.high * (y - self.dark);
        }
    }

    /// Goes on from where `other` is now. Does not allocate.
    pub fn follow(&mut self, other: &Self) {
        self.over.follow(&other.over);
        (self.clip, self.past, self.gain, self.mix) = (other.clip, other.past, other.gain, other.mix);
        (self.dark, self.running) = (other.dark, other.running);
    }

    /// Starts from silence the next time it runs.
    pub fn reset(&mut self) {
        self.running = false;
    }
}

/// From one quality to the other without a step: both run for a while, the new one unheard until it is in
/// motion, and then they change places.
#[derive(Clone, Copy, Debug, Default)]
pub struct Change {
    clean: bool,
    /// Samples until it is over, and those of them in which the two change places.
    left: usize,
    fade: usize,
}

impl Change {
    /// Seconds.
    const FADE: f64 = 0.005;
    /// Samples the new one gets to come into motion: twice the clean one's delay, for its filters ring as
    /// long after a beginning as before it, and some more.
    const WARM: usize = 3 * Clean::LATENCY;

    /// Whether [`Clean`] is to run, at `rate`; `now` if nothing sounds yet.
    pub fn aim(&mut self, clean: bool, rate: f64, now: bool) {
        if now {
            *self = Self { clean, left: 0, fade: (Self::FADE * rate) as usize };
        } else if clean != self.clean {
            // On the way already: back from where it is, for both are in motion.
            self.left = if self.left > 0 { self.fade - self.left.min(self.fade) } else { self.fade + Self::WARM };
            self.clean = clean;
        }
    }

    /// Whether [`Clean`] has a part in what is heard.
    pub fn is_clean(&self) -> bool {
        self.clean || self.left > 0
    }

    /// One channel. All get the same number of samples before [`Change::advance`].
    pub fn run(&self, c: &Setting, drive: &mut Drive, clean: &mut Clean, x: &mut [f32]) {
        if self.left == 0 {
            if self.clean {
                clean.run(c, x);
            } else {
                clean.reset();
                drive.run(c, x);
            }
            return;
        }
        for (n, x) in x.chunks_mut(SPAN).enumerate() {
            let mut other = [0.0; SPAN];
            let other = &mut other[..x.len()];
            other.copy_from_slice(x);
            drive.run(c, x);
            clean.run(c, other);
            for (i, (x, clean)) in x.iter_mut().zip(other).enumerate() {
                let old = self.left.saturating_sub(n * SPAN + i).min(self.fade) as f32 / self.fade.max(1) as f32;
                let old = old * old * (3.0 - 2.0 * old);
                let part = if self.clean { 1.0 - old } else { old };
                *x += part * (*clean - *x);
            }
        }
    }

    pub fn advance(&mut self, samples: usize) {
        self.left = self.left.saturating_sub(samples);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f64 = 96_000.0;

    fn sine(hz: f64, size: f32) -> Vec<f32> {
        (0..96_000).map(|i| size * (TAU * hz * f64::from(i) / SR).sin() as f32).collect()
    }

    fn level(x: &[f32], hz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, y) in x.iter().enumerate() {
            let t = TAU * hz * i as f64 / SR;
            re += f64::from(*y) * t.cos();
            im += f64::from(*y) * t.sin();
        }
        20.0 * (2.0 * re.hypot(im) / x.len() as f64).max(1e-9).log10()
    }

    #[test]
    fn every_curve_has_its_own_integral_and_goes_through_nothing() {
        for kind in Kind::ALL {
            assert_eq!(kind.bend(0.0), 0.0, "{kind:?}");
            for i in -60..60 {
                let x = f64::from(i) * 0.11 + 0.003;
                let slope = (kind.area(x + 1e-5) - kind.area(x - 1e-5)) / 2e-5;
                assert!((slope - kind.bend(x)).abs() < 1e-4, "{kind:?} at {x}: {slope}, not {}", kind.bend(x));
            }
        }
    }

    #[test]
    fn nothing_that_goes_in_comes_out_beyond_its_bound() {
        for kind in [Kind::Clip, Kind::Fold, Kind::Tube] {
            for tone in [-1.0, 0.0] {
                let c = Setting::new(kind, 48.0, tone, 1.0, SR);
                let mut x = sine(97.0, 5.0);
                x[500] = 1e6;
                Drive::default().run(&c, &mut x);
                let top = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(top < 1.6, "{kind:?}: {top}");
                assert!(top > 0.4, "{kind:?} with its tone at {tone} is still there: {top}");
            }
        }
    }

    #[test]
    fn quiet_sounds_pass_and_loud_ones_grow_partials() {
        for kind in [Kind::Clip, Kind::Tube, Kind::Fold] {
            let c = Setting::new(kind, 0.0, 0.0, 1.0, SR);
            let mut quiet = sine(500.0, 0.01);
            Drive::default().run(&c, &mut quiet);
            assert!(level(&quiet, 1500.0) < level(&quiet, 500.0) - 50.0, "{kind:?}");
            let c = Setting::new(kind, 24.0, 0.0, 1.0, SR);
            let mut loud = sine(500.0, 0.8);
            Drive::default().run(&c, &mut loud);
            assert!(level(&loud, 1500.0) > level(&loud, 500.0) - 26.0, "{kind:?}");
        }
        let c = Setting::new(Kind::Tube, 12.0, 0.0, 1.0, SR);
        let mut x = sine(500.0, 0.8);
        Drive::default().run(&c, &mut x);
        assert!(level(&x, 1000.0) > -30.0, "a tube is lopsided: it has even partials");
    }

    #[test]
    fn what_folds_back_stays_far_down() {
        // 5 kHz hard clipped at 96 kHz: the 19th partial and up fold; 95 - 96 kHz lands at 1 kHz.
        let c = Setting::new(Kind::Clip, 30.0, 0.0, 1.0, SR);
        let mut x = sine(5000.0, 0.8);
        Drive::default().run(&c, &mut x);
        let top = level(&x, 5000.0);
        for hz in [1000.0, 11_000.0, 9000.0, 19_000.0] {
            assert!(level(&x, hz) < top - 42.0, "{hz} Hz is only {:.1} dB down", top - level(&x, hz));
        }
    }

    #[test]
    fn tone_tilts_and_mix_leaves_the_sound_alone_at_nothing() {
        let run = |tone, mix| {
            let mut x: Vec<f32> = sine(200.0, 0.3).iter().zip(sine(8000.0, 0.3)).map(|(a, b)| a + b).collect();
            Drive::default().run(&Setting::new(Kind::Clip, 0.0, tone, mix, SR), &mut x);
            level(&x, 8000.0) - level(&x, 200.0)
        };
        let (dark, straight, bright) = (run(-1.0, 1.0), run(0.0, 1.0), run(1.0, 1.0));
        assert!(dark < -12.0 && bright > 8.0 && straight.abs() < 1.0, "{dark} {straight} {bright}");
        let c = Setting::new(Kind::Clip, 40.0, 0.0, 0.0, SR);
        let mut x = sine(700.0, 0.5);
        Drive::default().run(&c, &mut x);
        assert!(x.iter().zip(sine(700.0, 0.5)).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
