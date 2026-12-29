//! People who clap, and one who snaps two fingers.
//!
//! Everybody has hands of their own size, a place of their own and is as late as they are, another time at every clap. A
//! clap is not one knock: fingers, palms and the air between them come one after the other, and a wall nearby gives
//! some of it back.

use crate::bank::{Group, Lanes, Sound, FRAMES, LANES};
use crate::rng::Rng;
use crate::skin::Blow;

pub const PEOPLE: usize = 7;
/// Most knocks of one person in one clap, with what the wall gives back.
const KNOCKS: usize = 6;
/// Seconds between the first and the last to clap.
const APART: f32 = 0.022;
/// Seconds in which the rush of air of one knock falls to a third.
const RUSH: f32 = 0.0042;
const LOUD: f32 = 0.42;

/// When and how hard: seconds, force. Without force it does not happen.
pub type Knocks = [(f32, f32); KNOCKS];

/// What one person does in one clap. The first three are the hands, the others the wall.
pub fn knocks(person: usize, velocity: f32, vary: f32, rng: &mut Rng) -> Knocks {
    let mut out = [(0.0, 0.0); KNOCKS];
    // Somebody is on time. Hard claps are closer together.
    let late = if person == 0 { 0.0 } else { APART * rng.unit() * (1.15 - 0.25 * velocity) };
    let count = 1 + (rng.unit() * (1.6 + 1.0 * vary)) as usize;
    let count = count.min(3);
    let force = velocity.powf(1.4) * (1.0 + 0.45 * rng.both()) * if person == 0 { 0.85 } else { 1.0 };
    let wall = rng.between(0.003, 0.009);
    let mut at = late;
    for i in 0..count {
        // The last one is the palms and the loudest.
        let share = if i + 1 == count { 1.0 } else { rng.between(0.3, 0.65) };
        out[i] = (at, force * share);
        out[3 + i] = (at + wall, 0.26 * force * share);
        at += rng.between(0.0025, 0.0065);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Setting {
    pub tune: f32,
    pub people: usize,
    pub seed: u32,
}

#[derive(Clone, Copy)]
struct Person {
    hands: Group,
    loud: Lanes,
    knocks: Knocks,
    at: f32,
    /// The rush of air, the knock itself, how fast each fades, and how much of the noise is high.
    rush: f32,
    knock: f32,
    fades: [f32; 2],
    soft: f32,
    low: f32,
    rng: Rng,
}

impl Person {
    const NOBODY: Self = Self {
        hands: Group::SILENT,
        loud: [0.0; LANES],
        knocks: [(0.0, 0.0); KNOCKS],
        at: 0.0,
        rush: 0.0,
        knock: 0.0,
        fades: [0.0; 2],
        soft: 1.0,
        low: 0.0,
        rng: Rng::ZERO,
    };

    /// Narrow or wide notes of the hollow of two hands.
    fn shape(&mut self, notes: &[(f64, f64, f32)], rate: f64) {
        for (l, &(hz, narrow, loud)) in notes.iter().enumerate() {
            self.hands.tune(l, hz, 6.91 * narrow / (std::f64::consts::PI * hz), rate);
            // A narrow note keeps more of what it gets.
            self.loud[l] = loud * (hz / 1500.0 / narrow) as f32 * if l % 2 == 0 { 1.0 } else { -1.0 };
        }
    }

    fn go(&mut self, knocks: Knocks, v: f32, rush: f32, seed: u32, rate: f64) {
        (self.knocks, self.at) = (knocks, 0.0);
        self.fades = [(-1.0 / (rush * rate as f32)).exp(), (-1.0 / ((0.22e-3 - 0.14e-3 * v) * rate as f32)).exp()];
        self.soft = 1.0 - (-std::f32::consts::TAU * (2500.0 + 7500.0 * v) / rate as f32).exp();
        self.rng = Rng::new(seed);
        self.hands.wake();
    }

    fn control(&mut self) {
        if self.hands.awake() {
            for x in [&mut self.rush, &mut self.knock, &mut self.low] {
                if x.abs() < 1e-9 {
                    *x = 0.0;
                }
            }
            let coming = self.knocks.iter().any(|k| k.1 > 0.0) || self.rush > 1e-6;
            self.hands.look(coming);
        }
    }

    /// `noise` is how much of the rush of air there is beside the knock.
    fn run(&mut self, n: usize, noise: f32, rate: f64, out: &mut Sound) {
        if !self.hands.awake() {
            return;
        }
        let dt = 1.0 / rate as f32;
        // As loud at any rate: there is more noise in a second of a higher one.
        let noise = noise * (48_000.0 / rate as f32).sqrt();
        let mut drive = [[0.0; LANES]; FRAMES];
        for drive in &mut drive[..n] {
            self.at += dt;
            for k in self.knocks.iter_mut().filter(|k| k.1 > 0.0 && k.0 <= self.at) {
                self.rush += k.1;
                self.knock += k.1;
                k.1 = 0.0;
            }
            self.low += self.soft * (self.rng.both() * self.rush - self.low);
            let x = noise * self.low + self.knock * (1.0 - self.fades[1]);
            self.rush *= self.fades[0];
            self.knock *= self.fades[1];
            for l in 0..LANES {
                drive[l] = x * self.loud[l];
            }
        }
        self.hands.run(n, Some(&drive), out);
    }
}

/// How much rush of air there is against the knock.
const NOISE: f32 = 0.11;

pub struct Claps {
    rate: f64,
    setting: Option<Setting>,
    people: [Person; PEOPLE],
}

impl Claps {
    pub fn new(rate: f64) -> Self {
        Self { rate, setting: None, people: [Person::NOBODY; PEOPLE] }
    }

    pub fn rest(&mut self) {
        *self = Self::new(self.rate);
    }

    pub fn clap(&mut self, to: Setting, blow: &Blow) {
        if self.setting != Some(to) {
            self.setting = Some(to);
            let pitch = (f64::from(to.tune) / 12.0).exp2();
            let mut rng = Rng::new(to.seed ^ 0x3c1a);
            for (i, p) in self.people.iter_mut().enumerate() {
                // Small and large hands, spread so that no two are the same.
                let size = ((i as f64 * 0.618).fract() + 0.12 * f64::from(rng.both())).clamp(0.0, 1.0);
                let hz = 900.0 * (2400.0f64 / 900.0).powf(size) * pitch;
                let low = 620.0 * pitch.sqrt() * (1.0 + 0.3 * size);
                p.shape(&[(hz, 2.0, 1.0), (hz * 1.9, 2.0, 0.42), (hz * 3.3, 1.8, 0.26), (low, 1.5, 0.30)], self.rate);
                let side = 0.5 * (((i as f32 + 0.5) * 0.382).fract() * 2.0 - 1.0);
                p.hands.pan = [(1.0 - side).sqrt(), (1.0 + side).sqrt()];
            }
        }
        let v = blow.velocity.clamp(0.02, 1.0);
        let mut rng = Rng::new(blow.seed);
        let loud = LOUD / (to.people.max(1) as f32).sqrt();
        for (i, p) in self.people[..to.people.clamp(1, PEOPLE)].iter_mut().enumerate() {
            let knocks = knocks(i, v, blow.vary, &mut rng).map(|(at, force)| (at, force * loud));
            p.go(knocks, v, RUSH, rng.draw(), self.rate);
        }
    }

    pub fn control(&mut self) {
        self.people.iter_mut().for_each(Person::control);
    }

    pub fn awake(&self) -> usize {
        self.people.iter().filter(|p| p.hands.awake()).count()
    }

    pub fn run(&mut self, n: usize, out: &mut Sound) {
        self.people.iter_mut().for_each(|p| p.run(n, NOISE, self.rate, out));
    }
}

/// Two fingers: a short rub, then the middle one falls into the palm.
pub struct Snap {
    rate: f64,
    fingers: Person,
}

impl Snap {
    pub fn new(rate: f64) -> Self {
        Self { rate, fingers: Person::NOBODY }
    }

    pub fn rest(&mut self) {
        *self = Self::new(self.rate);
    }

    pub fn snap(&mut self, tune: f32, blow: &Blow) {
        let v = blow.velocity.clamp(0.02, 1.0);
        let mut rng = Rng::new(blow.seed);
        // The hollow of the hand is never quite the same.
        let hz = 1720.0 * f64::from(tune / 12.0).exp2() * (1.0 + 0.05 * f64::from(blow.vary * rng.both()));
        self.fingers.shape(&[(hz, 20.0, 5.0), (hz * 1.62, 13.0, 2.0), (hz * 2.55, 7.0, 0.9), (hz * 0.55, 3.0, 0.35)], self.rate);
        let force = 0.36 * v.powf(1.4);
        let mut knocks = [(0.0, 0.0); KNOCKS];
        let lands = 0.0035 + 0.001 * blow.vary * rng.both();
        knocks[0] = (0.0, 0.10 * force);
        knocks[1] = (lands, force);
        knocks[2] = (lands + rng.between(0.004, 0.007), 0.14 * force);
        self.fingers.go(knocks, v, 0.0016, rng.draw(), self.rate);
    }

    pub fn control(&mut self) {
        self.fingers.control();
    }

    pub fn awake(&self) -> usize {
        usize::from(self.fingers.hands.awake())
    }

    pub fn run(&mut self, n: usize, out: &mut Sound) {
        self.fingers.run(n, 0.6 * NOISE, self.rate, out);
    }
}
