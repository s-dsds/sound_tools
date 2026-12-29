//! Lips on a brass tube: the trumpet and the trombone.
//!
//! Three things in a loop, after the published models of the instruments:
//!
//! * **The lips** are a mass on a spring that the pressure in the mouthpiece pulls shut and the
//!   mouth pushes open (an "outward striking" valve: Fletcher, "Autonomous vibration of simple
//!   pressure-controlled valves in gas flows", JASA 93, 1993; Adachi and Sato, "Trumpet sound
//!   simulation using a two-dimensional lip vibration model", JASA 99, 1996). The slit between them
//!   passes a jet, see [`crate::valve`].
//! * **The mouthpiece** is a cup (a spring of air) before a narrow throat (a plug of air). It rings
//!   near 850 Hz on a trumpet and lower on a trombone, and lifts the partials around it
//!   (Benade, "Fundamentals of Musical Acoustics", ch. 20).
//! * **The tube** is a delay there and back. The bell sends low notes back and lets high ones out,
//!   turning over about 1 kHz (Fletcher and Tarnopolsky, "Blowing pressure, power, and spectrum in
//!   trumpet playing", JASA 105, 1999: the radiated sound rises by 6 dB per octave against the
//!   pressure inside up to there, and follows it above). The flare of bell and mouthpiece pushes
//!   the odd resonances of a tube closed at one end up to a full harmonic series, except for the
//!   lowest one, which stays flat; an all-pass in the reflection does the same.
//!
//! What makes brass blare is none of these but the air itself: the crest of a loud wave travels
//! faster than its trough, so the front steepens on the way down the tube, up to a shock at
//! fortissimo (Hirschberg, Gilbert, Msallam and Wijnands, "Shock waves in trombones", JASA 99,
//! 1996). The wave going out through the bell is therefore read from the delay line earlier where
//! the pressure is higher. What it adds lies above the bell's turning point, where nothing comes
//! back, so the loop itself is left as it is and the pitch does not depend on it.

use crate::valve::flow;
use dsp_kit::delay::DelayLine;
use std::f64::consts::{PI, TAU};

/// What an instrument is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    /// Where the mouthpiece rings (for all but the highest notes), and its impedance against the
    /// tube's.
    pub cup_hz: f64,
    pub cup_z: f64,
    /// Resistance of the throat.
    pub throat: f64,
    /// Where the bell turns from mirror to window.
    pub bell_hz: f64,
    /// What is left of a wave after a trip there and back, and above where the walls take more.
    pub keep: f64,
    pub walls_hz: f64,
    /// Where the reflection turns over, in fundamentals of the tube: below it lies the flat lowest
    /// resonance.
    pub turn: f64,
}

/// What the player does at one moment. Times are in samples of the model.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    /// Pressure in the mouth; 1 is a strong forte.
    pub mouth: f64,
    /// Trip down the tube and back.
    pub period: f64,
    /// Natural frequency of the lips, as an angle per sample.
    pub lips: f64,
    /// How wide the lips stand open.
    pub open: f64,
    /// How gently the slit closes: lips that barely move never quite shut.
    pub gentle: f64,
    /// Where the mouthpiece rings, as an angle per sample.
    pub ring: f64,
    /// Turbulence in the slit, around 0.
    pub air: f64,
}

/// The lips themselves: how sharply they ring and how far the mouthpiece pulls them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lips {
    pub q: f64,
    pub pull: f64,
    /// Lips that touch lose more. How deep they must be pressed for all of it; at 0 it is there at
    /// once, and then the moment of touching falls on one sample or the next: the note never
    /// quite repeats, and noise fills the room between its partials.
    pub give: f64,
}

pub struct Brass {
    line: DelayLine,
    bell: f64,
    walls: f64,
    keep: f64,
    cup: f64,
    throat: f64,
    turn: f64,
    x: f64,
    v: f64,
    pressure: f64,
    stream: f64,
    mirror: [f64; 2],
    window: f64,
    flare: f64,
    wall: f64,
}

/// Lowest fundamental of a tube the delay line has room for.
const LONGEST_HZ: f64 = 12.0;

/// Share of the way a one-pole filter goes per sample.
fn share(hz: f64, sample_rate: f64) -> f64 {
    1.0 - (-TAU * hz / sample_rate).exp()
}

impl Brass {
    pub fn new(tube: &Tube, sample_rate: f64) -> Self {
        Self {
            line: DelayLine::new((sample_rate / LONGEST_HZ) as usize),
            bell: share(tube.bell_hz, sample_rate),
            walls: share(tube.walls_hz, sample_rate),
            keep: tube.keep,
            cup: tube.cup_z,
            throat: tube.throat,
            turn: tube.turn,
            x: 0.0,
            v: 0.0,
            pressure: 0.0,
            stream: 0.0,
            mirror: [0.0; 2],
            window: 0.0,
            flare: 0.0,
            wall: 0.0,
        }
    }

    /// Still air and lips closed by the tongue.
    pub fn reset(&mut self) {
        self.line.clear();
        (self.x, self.v, self.pressure, self.stream) = (0.0, 0.0, 0.0, 0.0);
        (self.mirror, self.window, self.flare, self.wall) = ([0.0; 2], 0.0, 0.0, 0.0);
    }

    /// The tongue closes the lips; the air in the tube goes on.
    pub fn tongue(&mut self) {
        (self.x, self.v) = (0.0, 0.0);
    }

    /// The tongue lets the lips go with a push: `push` openings per swing of the lips.
    pub fn push(&mut self, push: f64) {
        self.v = push;
    }

    /// One sample; what comes out of the bell. `steep` is how many samples a wave of pressure 1
    /// gets ahead of itself on its way out.
    #[inline]
    pub fn tick(&mut self, blow: &Blow, lips: &Lips, steep: f64) -> f64 {
        let far = f64::from(self.line.read_cubic(blow.period));
        // Down the tube once more, now with the crests ahead of the troughs. The value and the
        // time it left depend on each other; two rounds settle that well enough.
        let mut out = far;
        let most = 0.3 * blow.period;
        for _ in 0..2 {
            let ahead = (steep * out).clamp(-most, most);
            out = 0.5 * (out + f64::from(self.line.read_linear(blow.period - ahead)));
        }
        self.window += self.bell * (out - self.window);
        let heard = out - self.window;

        self.mirror[0] += self.bell * (far - self.mirror[0]);
        self.mirror[1] += self.bell * (self.mirror[0] - self.mirror[1]);
        let t = PI * self.turn / blow.period;
        let g = (t - 1.0) / (t + 1.0);
        let turned = g * self.mirror[1] + self.flare;
        self.flare = self.mirror[1] - g * turned;
        self.wall += self.walls * (-turned - self.wall);
        let back = self.keep * self.wall;

        // The player's muscles hold the lips against the steady pressure of the mouth, so only
        // what sounds in the cup moves them.
        let w = blow.lips;
        // Lips that touch are pressed together: stiffer, and they do not spring apart.
        let (pressed, damp) = if self.x < 0.0 {
            let depth = if lips.give > 0.0 { (-self.x / lips.give).min(1.0) } else { 1.0 };
            (2.0 * self.x, 1.0 + 3.0 * depth * depth * (3.0 - 2.0 * depth))
        } else {
            (0.0, 1.0)
        };
        let spring = self.x - 1.0 + pressed;
        self.v -= w * (w * (spring + lips.pull * self.pressure) + damp / lips.q * self.v);
        self.x += self.v;

        let slit = blow.open * 0.5 * (self.x + (self.x * self.x + blow.gentle * blow.gentle).sqrt()) * (1.0 + blow.air);
        let (cup, plug) = (blow.ring * self.cup, blow.ring / self.cup);
        let before = self.pressure - cup * self.stream;
        let u = flow(slit, blow.mouth, before, cup);
        self.pressure = before + cup * u;
        self.stream = (self.stream + plug * (self.pressure - 2.0 * back)) / (1.0 + plug * (1.0 + self.throat));
        self.line.push((back + self.stream) as f32);
        heard
    }

    /// The opening between the lips, 1 at rest.
    pub fn lips(&self) -> f64 {
        self.x
    }

    /// Pressure in the mouthpiece.
    pub fn cup(&self) -> f64 {
        self.pressure
    }
}
