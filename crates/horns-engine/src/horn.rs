//! An instrument at the player's lips: takes a pitch and a breath, and works out what the model
//! needs for them.

use crate::brass::{Blow, Brass, Lips};
use crate::instrument::{tip_share, Body, Instrument};
use crate::reed::{Puff, Reed};
use crate::tuning::RATE;
use std::f64::consts::TAU;

/// Lowest pitch a fall reaches, in Hz.
const FLOOR_HZ: f64 = 26.0;
/// The brass sounds on the second resonance of its tube.
const PARTIAL: f64 = 2.0;

pub fn hz(semitone: f64) -> f64 {
    440.0 * ((semitone - 69.0) / 12.0).exp2()
}

enum Pipe {
    Brass(Brass, Lips),
    Reed(Reed),
}

/// What moves from sample to sample, in the units of the models.
#[derive(Clone, Copy, Debug, Default)]
struct Drive {
    mouth: f64,
    period: f64,
    /// Natural frequency of the lips or the reed.
    spring: f64,
    open: f64,
    /// Brass: how gently the lips close. Reed: losses of the horn.
    shade: f64,
    /// Brass: how far a crest runs ahead. Reed: share of the missing tip.
    form: f64,
}

impl Drive {
    fn each(&mut self, other: &Drive, f: impl Fn(f64, f64) -> f64) {
        for (a, b) in [
            (&mut self.mouth, other.mouth), (&mut self.period, other.period), (&mut self.spring, other.spring),
            (&mut self.open, other.open), (&mut self.shade, other.shade), (&mut self.form, other.form),
        ] {
            *a = f(*a, b);
        }
    }
}

pub struct Horn {
    pub what: &'static Instrument,
    pipe: Pipe,
    rate: f64,
    now: Drive,
    step: Drive,
}

impl Horn {
    pub fn new(what: &'static Instrument, rate: f64) -> Self {
        let pipe = match &what.body {
            Body::Brass { tube, lips, .. } => Pipe::Brass(Brass::new(tube, rate), *lips),
            Body::Reed { cone, .. } => Pipe::Reed(Reed::new(cone, rate)),
        };
        let mut horn = Self { what, pipe, rate, now: Drive::default(), step: Drive::default() };
        horn.jump(60.0, 0.0, 0.0);
        horn
    }

    /// Still air.
    pub fn reset(&mut self) {
        match &mut self.pipe {
            Pipe::Brass(b, _) => b.reset(),
            Pipe::Reed(r) => r.reset(),
        }
        (self.now.mouth, self.step) = (0.0, Drive::default());
    }

    /// The tongue stops the lips or the reed; the air in the horn goes on.
    pub fn tongue(&mut self) {
        match &mut self.pipe {
            Pipe::Brass(b, _) => b.tongue(),
            Pipe::Reed(r) => r.tongue(),
        }
    }

    fn drive(&self, pitch: f64, breath: f64, press: f64) -> Drive {
        let what = self.what;
        let rate = self.rate;
        let hz = hz(pitch).max(FLOOR_HZ);
        // The loops are a sample longer than their delay lines, and the tuning table knows them at
        // its own rate.
        let period = |count: f64| count / hz * rate + rate / RATE - 1.0;
        let mouth = what.mouth.at(breath) * press;
        match &what.body {
            Body::Brass { lip, open, steep, .. } => Drive {
                mouth,
                period: period(PARTIAL),
                spring: TAU * hz * lip / rate,
                open: *open,
                shade: what.gentle.at(breath),
                form: steep * rate,
            },
            Body::Reed { tip_hz, most, open, reed_hz, walls_hz, .. } => Drive {
                mouth,
                period: period(1.0),
                spring: TAU * reed_hz.at(breath) / rate,
                open: open.at(breath),
                // Low notes lose more on their way through all that tube.
                shade: 1.0 - (-TAU * walls_hz.at(breath) * (hz / 208.0).powf(0.7) / rate).exp(),
                form: tip_share(hz, *tip_hz, *most),
            },
        }
    }

    /// Goes to a pitch (in semitones, tuning already taken into account), a breath (0..=1 and a
    /// little over) and a share `press` of its pressure within the next `ticks` samples.
    pub fn aim(&mut self, pitch: f64, breath: f64, press: f64, ticks: usize) {
        let goal = self.drive(pitch, breath, press);
        self.step = goal;
        let share = 1.0 / ticks.max(1) as f64;
        let now = self.now;
        self.step.each(&now, |goal, now| (goal - now) * share);
    }

    /// Is there at once.
    pub fn jump(&mut self, pitch: f64, breath: f64, press: f64) {
        self.now = self.drive(pitch, breath, press);
        self.step = Drive::default();
    }

    /// One sample. `air`: turbulence in the slit, around 0.
    #[inline]
    pub fn tick(&mut self, air: f64) -> f64 {
        let step = self.step;
        self.now.each(&step, |now, step| now + step);
        let d = &self.now;
        match &mut self.pipe {
            Pipe::Brass(brass, lips) => {
                let blow = Blow { mouth: d.mouth, period: d.period, lips: d.spring, open: d.open, gentle: d.shade, air };
                brass.tick(&blow, lips, d.form)
            }
            Pipe::Reed(reed) => {
                reed.tick(&Puff { mouth: d.mouth, period: d.period, tip: d.form, open: d.open, reed: d.spring, walls: d.shade, air })
            }
        }
    }

    pub fn mouth(&self) -> f64 {
        self.now.mouth
    }
}
