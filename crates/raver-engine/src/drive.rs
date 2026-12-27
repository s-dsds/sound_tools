//! The distortion: hard clipping, folding and a soft, lopsided tube.
//!
//! Bending a wave makes partials far above what the sample rate can hold. It runs at twice the
//! rate, and instead of the bent value of each sample it takes the average of the curve between
//! two samples (from the curve's integral), which takes most of what would fold back away.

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
}

impl Setting {
    pub fn new(kind: Kind, drive_db: f32, tone: f32, mix: f32, rate: f64) -> Self {
        let tilt = |db: f32| 10f32.powf(tone * db / 20.0);
        // Turned dark, only the top goes; turned bright, half of it is a thinner bottom.
        let (low, high) = if tone < 0.0 { (1.0, tilt(20.0)) } else { (tilt(-7.0), tilt(7.0)) };
        let split = (1.0 - (-std::f64::consts::TAU * 1100.0 / rate).exp()) as f32;
        Self { kind, gain: 10f32.powf(drive_db / 20.0), mix, low, high, split }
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
