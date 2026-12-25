//! What all strings end on. It gives way a little, more at the resonances of what it stands on: a
//! note there dies sooner, and the other strings ring along.
//!
//! The motion of the bridge and the pull of all strings are solved together at every sample, as
//! resistances meeting in one point, so whatever the strings do the bridge can only take energy
//! or give back what it took.

use std::f64::consts::TAU;

pub(crate) const MODES: usize = 8;

/// A resonance of the support, as felt at the bridge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub hz: f64,
    pub q: f64,
    /// Speed over force at the resonance (s/kg).
    pub admittance: f64,
}

const fn mode(hz: f64, q: f64, admittance: f64) -> Mode {
    Mode { hz, q, admittance }
}

/// What the bridge stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support {
    pub(crate) modes: [Mode; MODES],
    /// Direction in which it passes a pull on to what is heard, as an angle like that of a pluck.
    pub(crate) angle: f64,
    /// Direction of the string's motion it gives way to: 1 across the board (which rocks a bridge
    /// on two feet), 0 towards it (which bends a neck). The other one finds it stiff, and rings on
    /// after the first is gone. Being one of the two alone, its pull on the pitch is exactly known.
    pub(crate) gives: usize,
}

impl Support {
    /// The top of a double bass. Air near 60 Hz, the main top modes around 100 Hz, evenly spaced
    /// plate modes from 150 to 400 Hz (Askenfelt 1982, input admittance of six basses).
    pub const UPRIGHT: Support = Support {
        modes: [
            mode(46.0, 9.0, 0.0016),
            mode(62.0, 13.0, 0.0042),
            mode(98.0, 15.0, 0.0065),
            mode(113.0, 17.0, 0.0070),
            mode(161.0, 18.0, 0.0060),
            mode(212.0, 20.0, 0.0065),
            mode(273.0, 21.0, 0.0065),
            mode(348.0, 22.0, 0.0070),
        ],
        angle: 0.3,
        gives: 1,
    };
    /// A heavy plank with a neck. The end of the string that gives way in a solid body is the
    /// neck's (Fleischer 1999: 2-10 ms/kg on average, 30 at the worst); here both ends are one.
    pub const SOLID_BASS: Support = Support {
        modes: [
            mode(43.0, 22.0, 0.0010),
            mode(144.0, 25.0, 0.0022),
            mode(212.0, 20.0, 0.0012),
            mode(330.0, 20.0, 0.0012),
            mode(505.0, 20.0, 0.0012),
            mode(790.0, 14.0, 0.0010),
            mode(1250.0, 10.0, 0.0010),
            mode(2100.0, 7.0, 0.0010),
        ],
        angle: 0.9,
        gives: 0,
    };
    /// A guitar neck and body: light strings on it, and it gives way more.
    pub const SOLID_GUITAR: Support = Support {
        modes: [
            mode(118.0, 18.0, 0.004),
            mode(196.0, 22.0, 0.006),
            mode(287.0, 22.0, 0.005),
            mode(410.0, 20.0, 0.006),
            mode(605.0, 18.0, 0.006),
            mode(930.0, 14.0, 0.005),
            mode(1500.0, 10.0, 0.005),
            mode(2600.0, 7.0, 0.004),
        ],
        angle: 0.9,
        gives: 0,
    };
    /// A hollow body with a thin top: shorter, woodier notes.
    pub const HOLLOW: Support = Support {
        modes: [
            mode(104.0, 14.0, 0.012),
            mode(171.0, 16.0, 0.017),
            mode(232.0, 18.0, 0.015),
            mode(355.0, 18.0, 0.014),
            mode(520.0, 16.0, 0.013),
            mode(860.0, 12.0, 0.011),
            mode(1450.0, 8.0, 0.010),
            mode(2500.0, 6.0, 0.007),
        ],
        angle: 0.8,
        gives: 0,
    };

    /// Admittance (real, imaginary) at `hz`.
    pub(crate) fn at(&self, hz: f64) -> (f64, f64) {
        let (mut re, mut im) = (0.0, 0.0);
        for m in &self.modes {
            let x = m.q * (hz / m.hz - m.hz / hz);
            let g = m.admittance / (1.0 + x * x);
            re += g;
            im -= g * x;
        }
        (re, im)
    }

    /// How far (radians) a string of `resistance` comes back late from it at `hz`, moving in the
    /// direction that gives way.
    pub(crate) fn lag(&self, hz: f64, resistance: f64) -> f64 {
        let (re, im) = self.at(hz);
        let (a, b) = (re * resistance, im * resistance);
        // -(1 - y) / (1 + y)
        (b).atan2(1.0 - a) + b.atan2(1.0 + a)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Bridge {
    dt: f64,
    fall: [f64; MODES],
    pull: [f64; MODES],
    gain: [f64; MODES],
    speed: [f64; MODES],
    place: [f64; MODES],
    /// Sum of the gains: how much it gives way at once.
    at_once: f64,
}

impl Bridge {
    pub fn new(support: &Support, rate: f64) -> Self {
        let dt = 1.0 / rate;
        let mut b = Self {
            dt,
            fall: [0.0; MODES],
            pull: [0.0; MODES],
            gain: [0.0; MODES],
            speed: [0.0; MODES],
            place: [0.0; MODES],
            at_once: 0.0,
        };
        for (i, m) in support.modes.iter().enumerate() {
            let w = TAU * m.hz;
            let r = 1.0 / m.admittance;
            let mass = m.q * r / w;
            let k = mass * w * w;
            let d = 1.0 / (1.0 + dt * r / (2.0 * mass) + dt * dt * k / (4.0 * mass));
            b.fall[i] = d;
            b.pull[i] = d * dt * k / (2.0 * mass);
            b.gain[i] = d * dt / (2.0 * mass);
        }
        b.at_once = b.gain.iter().sum();
        b
    }

    /// `force`: what the strings would pull with if it stood still (N), `resistance`: of all of
    /// them together. Returns how far it moves in this sample.
    #[inline(always)]
    pub fn tick(&mut self, force: f64, resistance: f64) -> f64 {
        let mut still = [0.0; MODES];
        // Two sums side by side, for the sake of speed.
        let mut sums = [0.0; 2];
        for i in 0..MODES {
            still[i] = self.fall[i] * self.speed[i] - self.pull[i] * self.place[i];
            sums[i % 2] += still[i];
        }
        let sum = sums[0] + sums[1];
        let v = (sum + self.at_once * force) / (1.0 + self.at_once * resistance);
        let f = force - resistance * v;
        for i in 0..MODES {
            let s = still[i] + self.gain[i] * f;
            self.speed[i] = 2.0 * s - self.speed[i];
            self.place[i] += self.dt * s;
        }
        v * self.dt
    }

    pub fn clear(&mut self) {
        self.speed = [0.0; MODES];
        self.place = [0.0; MODES];
    }
    /// Greatest of the speeds, for telling whether anything still moves (m/s).
    pub fn motion(&self) -> f64 {
        self.speed.iter().map(|v| v.abs()).fold(0.0, f64::max) + self.place.iter().map(|v| v.abs()).fold(0.0, f64::max) * 300.0
    }
}
