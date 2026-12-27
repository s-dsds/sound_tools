//! The two filters: a four-stage ladder that saturates where the feedback comes in, and a
//! two-pole state-variable one. Both are solved without a delay in the feedback, so they are in
//! tune up to the top and stay stable however fast the cutoff moves.

use std::f64::consts::PI;

/// By index in [`FILTERS`](crate::params::FILTERS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Off,
    #[default]
    Ladder24,
    Ladder12,
    Low,
    Band,
    High,
    Notch,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Off, Kind::Ladder24, Kind::Ladder12, Kind::Low, Kind::Band, Kind::High, Kind::Notch];

    fn is_ladder(self) -> bool {
        matches!(self, Kind::Ladder24 | Kind::Ladder12)
    }
}

/// tanh to within three parts in a hundred, and exactly 1 from 3 on.
#[inline]
pub fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let z = x * x;
    x * (27.0 + z) / (27.0 + 9.0 * z)
}

/// Feedback of the ladder at full resonance: over 4 it sings.
const LADDER_FEEDBACK: f32 = 4.4;
/// How loud a wave of 1 arrives at the ladder without drive.
const LADDER_LEVEL: f32 = 0.4;

/// What the filter is set to at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setting {
    /// tan(pi cutoff / rate).
    pub g: f32,
    /// Feedback of the ladder, damping of the other.
    k: f32,
    drive: f32,
    /// Gain that brings a driven sound back.
    makeup: f32,
}

impl Setting {
    /// `reso` and `drive` in 0..=1.
    pub fn new(kind: Kind, cutoff: f64, reso: f32, drive: f32, rate: f64) -> Self {
        let g = (PI * cutoff.clamp(12.0, 0.45 * rate) / rate).tan() as f32;
        let gain = 16f32.powf(drive.clamp(0.0, 1.0));
        let reso = reso.clamp(0.0, 1.0);
        if kind.is_ladder() {
            Self { g, k: LADDER_FEEDBACK * reso, drive: LADDER_LEVEL * gain, makeup: gain.powf(-0.7) / LADDER_LEVEL }
        } else {
            // From no peak at all to a Q of 30.
            Self { g, k: std::f32::consts::SQRT_2 * 0.0236f32.powf(reso), drive: gain, makeup: gain.powf(-0.7) }
        }
    }

    /// The way from here to `to`, in `n` steps.
    pub fn toward(&self, to: &Setting, n: usize) -> Setting {
        let step = |a: f32, b: f32| (b - a) / n as f32;
        Setting {
            g: step(self.g, to.g),
            k: step(self.k, to.k),
            drive: step(self.drive, to.drive),
            makeup: step(self.makeup, to.makeup),
        }
    }

    /// `n` steps at once.
    pub fn skip(&mut self, by: &Setting, n: usize) {
        let n = n as f32;
        self.g += n * by.g;
        self.k += n * by.k;
        self.drive += n * by.drive;
        self.makeup += n * by.makeup;
    }

    #[inline]
    fn step(&mut self, by: &Setting) {
        self.g += by.g;
        self.k += by.k;
        self.drive += by.drive;
        self.makeup += by.makeup;
    }
}

/// One channel of the filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    s: [f32; 4],
}

impl Filter {
    #[inline]
    pub fn ladder(&mut self, c: &Setting, x: f32, poles: usize) -> f32 {
        let keep = 1.0 / (1.0 + c.g);
        let part = c.g * keep;
        let [a, b, d, e] = self.s;
        let rest = keep * (e + part * (d + part * (b + part * a)));
        // Feedback thins the bottom out; half of that is put back.
        let x = c.drive * x * (1.0 + 0.5 * c.k);
        let mut y = soft((x - c.k * rest) / (1.0 + c.k * (part * part) * (part * part)));
        let mut second = 0.0;
        for (i, s) in self.s.iter_mut().enumerate() {
            let v = (y - *s) * part;
            y = v + *s;
            *s = y + v;
            if i == 1 {
                second = y;
            }
        }
        c.makeup * if poles == 4 { y } else { second }
    }

    #[inline]
    pub fn two_pole(&mut self, c: &Setting, x: f32, kind: Kind) -> f32 {
        // Pushed waves come in rounder; a sound left alone passes as it is.
        let x = if c.drive > 1.01 { 1.5 * soft(c.drive * x / 1.5) } else { x };
        let [s1, s2, ..] = self.s;
        let a = 1.0 / (1.0 + c.g * (c.g + c.k));
        let band = a * (s1 + c.g * (x - s2));
        let low = s2 + c.g * band;
        // The resonance rounds off by itself, so it can be turned up without running away.
        self.s[0] = 4.0 * soft((2.0 * band - s1) / 4.0);
        self.s[1] = 2.0 * low - s2;
        c.makeup
            * match kind {
                Kind::Low => low,
                Kind::Band => band * (0.5 + 0.5 * c.k),
                Kind::High => x - c.k * band - low,
                _ => x - c.k * band,
            }
    }

    /// Filters `x` in place while `c` moves by `by` each sample.
    pub fn run(&mut self, kind: Kind, mut c: Setting, by: &Setting, x: &mut [f32]) {
        match kind {
            Kind::Off => {}
            Kind::Ladder24 | Kind::Ladder12 => {
                let poles = if kind == Kind::Ladder24 { 4 } else { 2 };
                for x in x {
                    c.step(by);
                    *x = self.ladder(&c, *x, poles);
                }
            }
            _ => {
                for x in x {
                    c.step(by);
                    *x = self.two_pole(&c, *x, kind);
                }
            }
        }
    }
}

/// Gain of the filter at `hz` for quiet sounds, for drawing: `cutoff` in Hz, `reso` in 0..=1.
pub fn response(kind: Kind, cutoff: f64, reso: f32, hz: f64) -> f64 {
    let w = hz / cutoff;
    let c = Setting::new(kind, 1000.0, reso, 0.0, 96_000.0);
    let k = f64::from(c.k);
    // Complex numbers by hand: one stage of the ladder is 1 / (1 + iw).
    let one = (1.0, w);
    let times = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let size = |a: (f64, f64)| a.0.hypot(a.1);
    match kind {
        Kind::Off => 1.0,
        Kind::Ladder24 | Kind::Ladder12 => {
            let two = times(one, one);
            let four = times(two, two);
            let top = if kind == Kind::Ladder24 { 1.0 } else { size(two) };
            (1.0 + 0.5 * k) * top / size((four.0 + k, four.1)).max(1e-3)
        }
        _ => {
            let bottom = size((1.0 - w * w, k * w)).max(1e-6);
            let top = match kind {
                Kind::Low => 1.0,
                Kind::Band => w * (0.5 + 0.5 * k),
                Kind::High => w * w,
                _ => (1.0 - w * w).abs(),
            };
            top / bottom
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f64 = 96_000.0;

    /// Gain at `hz` for a sine of size `size`.
    fn gain(kind: Kind, cutoff: f64, reso: f32, drive: f32, hz: f64, size: f32) -> f64 {
        let c = Setting::new(kind, cutoff, reso, drive, SR);
        let still = c.toward(&c, 1);
        let mut f = Filter::default();
        let mut x: Vec<f32> = (0..48_000).map(|i| size * (TAU * hz * i as f64 / SR).sin() as f32).collect();
        f.run(kind, c, &still, &mut x);
        let (mut re, mut im) = (0.0, 0.0);
        let turns = (hz * 0.25).floor() / hz * SR;
        for (i, y) in x[24_000..24_000 + turns as usize].iter().enumerate() {
            let t = TAU * hz * i as f64 / SR;
            re += f64::from(*y) * t.cos();
            im += f64::from(*y) * t.sin();
        }
        2.0 * re.hypot(im) / turns / f64::from(size)
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1e-9).log10()
    }

    #[test]
    fn the_cutoff_is_where_it_says_at_every_frequency() {
        for hz in [50.0, 400.0, 3000.0, 14_000.0] {
            let at = |kind| db(gain(kind, hz, 0.0, 0.0, hz, 0.01));
            assert!((at(Kind::Low) + 3.0).abs() < 0.2, "low {}", at(Kind::Low));
            assert!((at(Kind::High) + 3.0).abs() < 0.2, "high {}", at(Kind::High));
            assert!((at(Kind::Ladder24) + 12.04).abs() < 0.3, "ladder {}", at(Kind::Ladder24));
            assert!((at(Kind::Ladder12) + 6.02).abs() < 0.3, "ladder {}", at(Kind::Ladder12));
            assert!(at(Kind::Notch) < -40.0, "notch {}", at(Kind::Notch));
        }
        let slope = db(gain(Kind::Ladder24, 200.0, 0.0, 0.0, 3200.0, 0.1)) - db(gain(Kind::Ladder24, 200.0, 0.0, 0.0, 1600.0, 0.1));
        assert!((slope + 24.0).abs() < 1.0, "{slope} dB an octave");
    }

    #[test]
    fn the_resonance_peaks_at_the_cutoff_and_the_drawing_tells_the_truth() {
        for kind in [Kind::Ladder24, Kind::Low, Kind::Band] {
            let at = |hz| gain(kind, 1000.0, 0.8, 0.0, hz, 0.001);
            assert!(at(1000.0) > 1.3 * at(850.0) && at(1000.0) > 1.3 * at(1180.0), "{kind:?}");
            assert!(db(at(1000.0) / gain(kind, 1000.0, 0.2, 0.0, 1000.0, 0.001)) > 8.0, "{kind:?}");
        }
        for kind in Kind::ALL {
            for (reso, hz) in [(0.0, 500.0), (0.5, 1000.0), (0.7, 1400.0), (0.3, 4000.0)] {
                let (drawn, real) = (response(kind, 1000.0, reso, hz), gain(kind, 1000.0, reso, 0.0, hz, 0.001));
                assert!((db(drawn).max(-40.0) - db(real).max(-40.0)).abs() < 0.8, "{kind:?} {reso} {hz}: drawn {drawn:.3}, real {real:.3}");
            }
        }
    }

    #[test]
    fn the_ladder_sings_at_its_cutoff_and_nothing_runs_away() {
        for kind in [Kind::Ladder24, Kind::Low, Kind::Band, Kind::High, Kind::Notch, Kind::Ladder12] {
            for cutoff in [30.0, 1000.0, 40_000.0] {
                let c = Setting::new(kind, cutoff, 1.0, 1.0, SR);
                let still = c.toward(&c, 1);
                let mut f = Filter::default();
                let mut x: Vec<f32> = (0..48_000).map(|i| if i / 200 % 2 == 0 { 3.0 } else { -3.0 }).collect();
                f.run(kind, c, &still, &mut x);
                assert!(x.iter().all(|y| y.abs() < 12.0), "{kind:?} at {cutoff}");
            }
        }
        // Left alone after a tick, the ladder goes on at 1000 Hz.
        let c = Setting::new(Kind::Ladder24, 1000.0, 1.0, 0.0, SR);
        let still = c.toward(&c, 1);
        let mut f = Filter::default();
        let mut x = vec![0.0f32; 96_000];
        x[0] = 1.0;
        f.run(Kind::Ladder24, c, &still, &mut x);
        let tail = &x[48_000..];
        let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((490..=510).contains(&crossings), "{crossings} turns in half a second");
        assert!(tail.iter().fold(0.0f32, |m, y| m.max(y.abs())) > 0.2);
    }

    #[test]
    fn drive_makes_a_quiet_sound_dirty_and_not_much_louder() {
        let third = |drive| {
            let c = Setting::new(Kind::Ladder24, 8000.0, 0.0, drive, SR);
            let still = c.toward(&c, 1);
            let mut x: Vec<f32> = (0..9600).map(|i| (TAU * 200.0 * f64::from(i) / SR).sin() as f32).collect();
            Filter::default().run(Kind::Ladder24, c, &still, &mut x);
            let at = |hz: f64| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, y) in x[4800..].iter().enumerate() {
                    let t = TAU * hz * i as f64 / SR;
                    re += f64::from(*y) * t.cos();
                    im += f64::from(*y) * t.sin();
                }
                re.hypot(im) / 2400.0
            };
            (at(600.0) / at(200.0), at(200.0))
        };
        let (clean, soft) = third(0.0);
        let (dirty, loud) = third(1.0);
        assert!(clean < 0.02 && dirty > 0.15, "{clean} {dirty}");
        assert!(loud / soft < 1.6 && loud / soft > 0.3, "{soft} {loud}");
    }
}
