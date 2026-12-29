//! A single reed on a cone: the saxophone.
//!
//! A cone cut off near its tip behaves, seen from the reed, like two cylinders side by side: one
//! as long as the horn, one as long as the piece that is missing. That is the same as a string
//! bowed at the point where the two meet, and like the string it falls into a two-valued motion:
//! the reed stands open most of the cycle and slams shut for the time a wave takes to the missing
//! tip and back (Ollivier, Dalmont and Kergomard, "Idealized models of reed woodwinds", Acta
//! Acustica 90, 2004; Kergomard and others, "Role of the resonator geometry on the pressure
//! spectrum of reed conical instruments", Acta Acustica 105, 2019). The missing piece is the same
//! for every fingering, so the gap it leaves in the spectrum stays in place while the notes move:
//! the instrument's voice.
//!
//! The reed is a damped spring that the pressure difference pushes shut, with a jet through the
//! slit ([`crate::valve`]). The open tone holes send low notes back and let high ones out above
//! about 760 Hz on a tenor (Chen, Smith and Wolfe, "Saxophone acoustics: introducing a compendium
//! of impedance and sound spectra", Acoustics Australia 37, 2009).

use crate::valve::flow;
use dsp_kit::delay::DelayLine;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// Where the open holes turn from mirror to window (for all but the highest notes).
    pub holes_hz: f64,
    /// What is left of a wave after a trip there and back.
    pub keep: f64,
    /// The missing tip is really the hollow of a mouthpiece, which answers less the higher it goes.
    pub tip_hz: f64,
}

/// What the player does at one moment. Times are in samples of the model.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Puff {
    /// Pressure in the mouth; at 1 it would hold the reed shut.
    pub mouth: f64,
    /// Trip down the whole cone, missing piece included, and back.
    pub period: f64,
    /// The missing piece as a share of the whole.
    pub tip: f64,
    /// How much the reed lets through when open.
    pub open: f64,
    /// Natural frequency of the reed under the lip, as an angle per sample.
    pub reed: f64,
    /// What the open holes send back: share of the way a one-pole filter goes per sample.
    pub holes: f64,
    /// Losses high up: share of the way a one-pole filter goes per sample.
    pub walls: f64,
    /// Turbulence in the slit, around 0.
    pub air: f64,
    /// How many samples a wave of pressure 1 gets ahead of itself on its way out, as in the brass
    /// (see [`crate::brass`]). It fills the gaps that the missing tip leaves in the spectrum.
    pub steep: f64,
}

/// The lip damps the reed well.
const REED_Q: f64 = 0.8;
/// Lowest note the delay lines have room for.
const LONGEST_HZ: f64 = 24.0;

pub struct Reed {
    horn: DelayLine,
    tip: DelayLine,
    keep: f64,
    x: f64,
    v: f64,
    pressure: f64,
    mirror: f64,
    wall: f64,
    cavity: f64,
    soft_tip: f64,
    window: f64,
}

impl Reed {
    pub fn new(cone: &Cone, sample_rate: f64) -> Self {
        let longest = (sample_rate / LONGEST_HZ) as usize;
        Self {
            horn: DelayLine::new(longest),
            tip: DelayLine::new(longest),
            keep: cone.keep,
            x: 0.0,
            v: 0.0,
            pressure: 0.0,
            mirror: 0.0,
            wall: 0.0,
            cavity: 0.0,
            window: 0.0,
            soft_tip: 1.0 - (-TAU * cone.tip_hz / sample_rate).exp(),
        }
    }

    /// Becomes another cone. The air in it stays as it is.
    pub fn fit(&mut self, cone: &Cone, sample_rate: f64) {
        self.keep = cone.keep;
        self.soft_tip = 1.0 - (-TAU * cone.tip_hz / sample_rate).exp();
    }

    /// Still air and the tongue on the reed.
    pub fn reset(&mut self) {
        self.horn.clear();
        self.tip.clear();
        (self.x, self.v, self.pressure, self.mirror, self.wall, self.cavity) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.window = 0.0;
    }

    /// The tongue closes the reed; the air in the horn goes on.
    pub fn tongue(&mut self) {
        (self.x, self.v) = (0.0, 0.0);
    }

    /// One sample; what comes out of the horn.
    #[inline]
    pub fn tick(&mut self, puff: &Puff) -> f64 {
        let short = puff.tip * puff.period;
        let far = f64::from(self.horn.read_cubic(puff.period - short));
        self.mirror += puff.holes * (far - self.mirror);
        let heard = if puff.steep > 0.0 { self.steepened(far, puff) } else { far - self.mirror };
        self.wall += puff.walls * (self.mirror - self.wall);
        let from_horn = -self.keep * self.wall;
        self.cavity += self.soft_tip * (f64::from(self.tip.read_cubic(short)) - self.cavity);
        let from_tip = -self.keep * self.cavity;

        let w = puff.reed;
        let rest = 1.0 - (puff.mouth - self.pressure);
        self.v += w * (w * (rest - self.x) - self.v / REED_Q);
        self.x += self.v;
        if self.x < 0.0 {
            // Shut flat on the mouthpiece.
            (self.x, self.v) = (0.0, 0.0);
        }
        // Two equal lines side by side are half the impedance of one.
        let u = flow(puff.open * self.x * (1.0 + puff.air), puff.mouth, from_horn + from_tip, 0.5);
        self.pressure = from_horn + from_tip + 0.5 * u;
        self.horn.push((self.pressure - from_horn) as f32);
        self.tip.push((self.pressure - from_tip) as f32);
        heard
    }

    /// What leaves the horn when the crests run ahead of the troughs. The loop does not hear of it.
    fn steepened(&mut self, far: f64, puff: &Puff) -> f64 {
        let way = puff.period - puff.tip * puff.period;
        let mut out = far;
        for _ in 0..2 {
            let ahead = (puff.steep * out).clamp(-0.3 * way, 0.3 * way);
            out = 0.5 * (out + f64::from(self.horn.read_linear(way - ahead)));
        }
        self.window += puff.holes * (out - self.window);
        out - self.window
    }

    /// Opening of the reed, 1 at rest.
    pub fn reed(&self) -> f64 {
        self.x
    }
}
